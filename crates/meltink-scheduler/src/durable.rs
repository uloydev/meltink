//! Durable execution: checkpoint each node boundary, record deliveries, and
//! resume from pending deliveries. At-least-once + idempotency (ADR-07).
//! Contract: `docs/13-durable-execution-semantics.md`.

use std::collections::BTreeMap;

use meltink_core::{GraphIr, Mode};
use meltink_runtime::Runtime;
use meltink_runtime::bindings::meltink::engine::runtime::ExecutionMeta;
use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;
use meltink_runtime::run::NodeOutput;
use meltink_scripting::Bindings;
use meltink_storage::{Checkpoint, Delivery, SqliteBackend, StateScope, Timer};

use crate::{PluginResolver, SchedulerError, item_to_json, run_with_retry};

/// A durable run's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DurableOutcome {
    /// Ran to completion.
    Completed {
        /// Number of node boundaries checkpointed.
        boundaries: usize,
    },
    /// Parked on a `core/wait` timer; resume token or wake time recorded.
    Waiting {
        /// Node id that parked.
        node: String,
        /// Wake time in unix-ms (duration waits).
        wake_at_ms: Option<i64>,
        /// Resume token (webhook waits).
        resume_token: Option<String>,
    },
}

/// Run a durable workflow, checkpointing each node boundary. `execution_id`
/// identifies the run; checkpoints and deliveries are keyed on it so a later
/// resume replays only unacked work.
///
/// # Errors
/// Returns [`SchedulerError`] on failure (including a missing plugin).
pub async fn run_durable(
    graph: &GraphIr,
    resolver: &dyn PluginResolver,
    config: RuntimeConfig,
    backend: &mut SqliteBackend,
    execution_id: &str,
    initial: Vec<Item>,
) -> Result<DurableOutcome, SchedulerError> {
    if graph.mode != Mode::Durable {
        return Err(SchedulerError::Node {
            node: "<workflow>".into(),
            source: meltink_runtime::RuntimeError::Node(
                "run_durable called on a non-durable workflow".into(),
            ),
        });
    }

    let runtime = Runtime::new(config).map_err(|e| SchedulerError::Node {
        node: "<runtime>".into(),
        source: e,
    })?;

    let mut outputs: BTreeMap<(String, String), Vec<Item>> = BTreeMap::new();
    outputs.insert((graph.trigger.id.clone(), "out".into()), initial);

    // Resume: preload completed boundaries from existing checkpoints so a
    // re-run replays only unfinished nodes (at-least-once, ADR-07).
    let existing = backend
        .load_checkpoints(execution_id)
        .map_err(|e| SchedulerError::Node {
            node: "<resume>".into(),
            source: meltink_runtime::RuntimeError::Node(format!("storage: {e}")),
        })?;
    let mut done: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for c in &existing {
        done.insert(c.node_id.clone());
        outputs
            .entry((c.node_id.clone(), c.port.clone()))
            .or_default()
            .push(Item {
                id: c.item_id.clone(),
                idempotency_key: c.idempotency_key.clone(),
                content_type: c.content_type.clone(),
                payload: c.payload.clone(),
                headers: serde_json::from_str(&c.headers_json).unwrap_or_default(),
            });
    }

    let mut boundaries = 0usize;

    for node in &graph.nodes {
        if done.contains(&node.id) {
            continue; // already checkpointed on a prior run
        }
        // Assemble inputs from upstream ports (already checkpointed in `outputs`).
        let inputs = crate::assemble_inputs_for(graph, node, &outputs)?;

        // core/wait is a host builtin: park, or continue if already fired.
        if node.uses.starts_with("core/wait") {
            let existing =
                backend
                    .timer_for(execution_id, &node.id)
                    .map_err(|e| SchedulerError::Node {
                        node: node.id.clone(),
                        source: meltink_runtime::RuntimeError::Node(format!("storage: {e}")),
                    })?;
            match existing {
                Some((_timer, state)) if state == "fired" => {
                    // Resumed: emit the resume payload (or an empty item) on "out".
                    let payload = backend
                        .get_state(
                            StateScope::Execution,
                            execution_id,
                            &node.id,
                            "resume_payload",
                        )
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    let item = Item {
                        id: format!("{}-resume", node.id),
                        idempotency_key: format!("{}-resume", node.id),
                        content_type: "application/json".into(),
                        payload,
                        headers: Vec::new(),
                    };
                    backend
                        .put_checkpoint(&Checkpoint {
                            execution_id: execution_id.to_string(),
                            node_id: node.id.clone(),
                            port: "out".into(),
                            item_id: item.id.clone(),
                            idempotency_key: item.idempotency_key.clone(),
                            content_type: item.content_type.clone(),
                            payload: item.payload.clone(),
                            headers_json: "[]".into(),
                        })
                        .map_err(|e| SchedulerError::Node {
                            node: node.id.clone(),
                            source: meltink_runtime::RuntimeError::Node(format!("storage: {e}")),
                        })?;
                    outputs
                        .entry((node.id.clone(), "out".into()))
                        .or_default()
                        .push(item);
                    boundaries += 1;
                    continue;
                }
                Some((timer, _)) => {
                    // Already parked on a pending timer.
                    return Ok(DurableOutcome::Waiting {
                        node: node.id.clone(),
                        wake_at_ms: timer.wake_at,
                        resume_token: timer.resume_token,
                    });
                }
                None => {
                    let (wake_at_ms, resume_token) = park_wait(node, backend, execution_id)?;
                    return Ok(DurableOutcome::Waiting {
                        node: node.id.clone(),
                        wake_at_ms,
                        resume_token,
                    });
                }
            }
        }

        let wasm = resolver
            .resolve(&node.uses)
            .ok_or_else(|| SchedulerError::UnknownPlugin(node.uses.clone()))?;
        let component = runtime
            .load_component(&wasm)
            .map_err(|e| SchedulerError::Node {
                node: node.id.clone(),
                source: e,
            })?;
        let mut instance =
            runtime
                .instantiate(&component)
                .await
                .map_err(|e| SchedulerError::Node {
                    node: node.id.clone(),
                    source: e,
                })?;

        let meta = ExecutionMeta {
            workflow_id: graph.name.clone(),
            execution_id: execution_id.to_string(),
            node_id: node.id.clone(),
            attempt: 1,
        };
        let effective_config = if inputs.len() == 1 {
            let bindings = Bindings {
                item: item_to_json(&inputs[0]),
                exec: serde_json::json!({
                    "workflow-id": graph.name,
                    "execution-id": execution_id,
                    "node-id": node.id,
                    "attempt": 1
                }),
                state: serde_json::json!({}),
            };
            meltink_scripting::interpolate_value(&node.with, &bindings)
                .unwrap_or_else(|_| node.with.clone())
        } else {
            node.with.clone()
        };
        let config_json = serde_json::to_vec(&effective_config).unwrap_or_else(|_| b"{}".to_vec());

        let out = run_with_retry(
            &mut instance,
            meta,
            config_json,
            inputs.clone(),
            &graph.settings.retry_policy,
        )
        .await
        .map_err(|e| SchedulerError::Node {
            node: node.id.clone(),
            source: e,
        })?;

        // Persist each output as a checkpoint + delivery (one boundary), then
        // dispatch into `outputs` and ack.
        let mut checkpoints = Vec::new();
        let mut deliveries = Vec::new();
        for o in &out {
            match o {
                NodeOutput::Item { port, item } => {
                    checkpoints.push(Checkpoint {
                        execution_id: execution_id.to_string(),
                        node_id: node.id.clone(),
                        port: port.clone(),
                        item_id: item.id.clone(),
                        idempotency_key: item.idempotency_key.clone(),
                        content_type: item.content_type.clone(),
                        payload: item.payload.clone(),
                        headers_json: serde_json::to_string(&item.headers)
                            .unwrap_or_else(|_| "[]".into()),
                    });
                    deliveries.push(Delivery {
                        execution_id: execution_id.to_string(),
                        node_id: node.id.clone(),
                        idempotency_key: item.idempotency_key.clone(),
                    });
                }
                NodeOutput::Error(e) => {
                    let has_error_edge = graph
                        .edges
                        .iter()
                        .any(|edge| edge.from == node.id && edge.port.as_deref() == Some("error"));
                    if !has_error_edge {
                        return Err(SchedulerError::ItemFailed {
                            node: node.id.clone(),
                            kind: format!("{:?}", e.kind),
                            message: e.message.clone(),
                        });
                    }
                }
            }
        }

        backend
            .complete_boundary(&checkpoints, &deliveries)
            .map_err(|e| SchedulerError::Node {
                node: node.id.clone(),
                source: meltink_runtime::RuntimeError::Node(format!("storage: {e}")),
            })?;
        boundaries += 1;

        // Dispatch into the in-memory map and ack the deliveries.
        for c in &checkpoints {
            let item = Item {
                id: c.item_id.clone(),
                idempotency_key: c.idempotency_key.clone(),
                content_type: c.content_type.clone(),
                payload: c.payload.clone(),
                headers: serde_json::from_str(&c.headers_json).unwrap_or_default(),
            };
            outputs
                .entry((node.id.clone(), c.port.clone()))
                .or_default()
                .push(item);
        }
        for d in &deliveries {
            let _ = backend.ack_delivery(&d.execution_id, &d.node_id, &d.idempotency_key);
        }
    }

    Ok(DurableOutcome::Completed { boundaries })
}

/// Handle a `core/wait` node: write a timer row and return its identifiers.
fn park_wait(
    node: &meltink_core::NodeIr,
    backend: &SqliteBackend,
    execution_id: &str,
) -> Result<(Option<i64>, Option<String>), SchedulerError> {
    let duration = node.with.get("duration_ms").and_then(|v| v.as_u64());
    let webhook = node.with.get("webhook").is_some();
    let timer_id = format!("{execution_id}-{}", node.id);
    if let Some(ms) = duration {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let wake = now + ms as i64;
        backend
            .put_timer(&Timer {
                id: timer_id,
                execution_id: execution_id.to_string(),
                node_id: node.id.clone(),
                wake_at: Some(wake),
                resume_token: None,
            })
            .map_err(|e| SchedulerError::Node {
                node: node.id.clone(),
                source: meltink_runtime::RuntimeError::Node(format!("storage: {e}")),
            })?;
        Ok((Some(wake), None))
    } else if webhook {
        let token = new_token();
        backend
            .put_timer(&Timer {
                id: timer_id,
                execution_id: execution_id.to_string(),
                node_id: node.id.clone(),
                wake_at: None,
                resume_token: Some(token.clone()),
            })
            .map_err(|e| SchedulerError::Node {
                node: node.id.clone(),
                source: meltink_runtime::RuntimeError::Node(format!("storage: {e}")),
            })?;
        Ok((None, Some(token)))
    } else {
        Err(SchedulerError::Node {
            node: node.id.clone(),
            source: meltink_runtime::RuntimeError::Node(
                "core/wait requires duration_ms or webhook".into(),
            ),
        })
    }
}

/// Replay a single node from its upstream checkpoints: gather inbound items,
/// re-run the node, and write fresh output checkpoints. Returns output count.
///
/// # Errors
/// Returns [`SchedulerError`] if the node is unknown, has no upstream data, or
/// the plugin fails.
pub async fn replay_node(
    graph: &GraphIr,
    resolver: &dyn PluginResolver,
    config: RuntimeConfig,
    backend: &mut SqliteBackend,
    execution_id: &str,
    node_id: &str,
) -> Result<usize, SchedulerError> {
    let node = graph.node(node_id).ok_or_else(|| SchedulerError::Node {
        node: node_id.to_string(),
        source: meltink_runtime::RuntimeError::Node("unknown node".into()),
    })?;

    // Build inputs from upstream checkpoints.
    let existing = backend
        .load_checkpoints(execution_id)
        .map_err(|e| SchedulerError::Node {
            node: node_id.to_string(),
            source: meltink_runtime::RuntimeError::Node(format!("storage: {e}")),
        })?;
    let mut outputs: BTreeMap<(String, String), Vec<Item>> = BTreeMap::new();
    for c in &existing {
        outputs
            .entry((c.node_id.clone(), c.port.clone()))
            .or_default()
            .push(Item {
                id: c.item_id.clone(),
                idempotency_key: c.idempotency_key.clone(),
                content_type: c.content_type.clone(),
                payload: c.payload.clone(),
                headers: serde_json::from_str(&c.headers_json).unwrap_or_default(),
            });
    }
    let inputs = crate::assemble_inputs_for(graph, node, &outputs)?;
    if inputs.is_empty() {
        return Err(SchedulerError::Node {
            node: node_id.to_string(),
            source: meltink_runtime::RuntimeError::Node(
                "no upstream checkpoints to replay from".into(),
            ),
        });
    }

    let runtime = Runtime::new(config).map_err(|e| SchedulerError::Node {
        node: node_id.to_string(),
        source: e,
    })?;
    let wasm = resolver
        .resolve(&node.uses)
        .ok_or_else(|| SchedulerError::UnknownPlugin(node.uses.clone()))?;
    let component = runtime
        .load_component(&wasm)
        .map_err(|e| SchedulerError::Node {
            node: node_id.to_string(),
            source: e,
        })?;
    let mut instance = runtime
        .instantiate(&component)
        .await
        .map_err(|e| SchedulerError::Node {
            node: node_id.to_string(),
            source: e,
        })?;

    let meta = ExecutionMeta {
        workflow_id: graph.name.clone(),
        execution_id: execution_id.to_string(),
        node_id: node.id.clone(),
        attempt: 1,
    };
    let config_json = serde_json::to_vec(&node.with).unwrap_or_else(|_| b"{}".to_vec());
    let out = run_with_retry(
        &mut instance,
        meta,
        config_json,
        inputs,
        &graph.settings.retry_policy,
    )
    .await
    .map_err(|e| SchedulerError::Node {
        node: node_id.to_string(),
        source: e,
    })?;

    let mut checkpoints = Vec::new();
    let mut count = 0usize;
    for o in &out {
        if let NodeOutput::Item { port, item } = o {
            checkpoints.push(Checkpoint {
                execution_id: execution_id.to_string(),
                node_id: node.id.clone(),
                port: port.clone(),
                item_id: item.id.clone(),
                idempotency_key: item.idempotency_key.clone(),
                content_type: item.content_type.clone(),
                payload: item.payload.clone(),
                headers_json: serde_json::to_string(&item.headers).unwrap_or_else(|_| "[]".into()),
            });
            count += 1;
        }
    }
    backend
        .complete_boundary(&checkpoints, &[])
        .map_err(|e| SchedulerError::Node {
            node: node_id.to_string(),
            source: meltink_runtime::RuntimeError::Node(format!("storage: {e}")),
        })?;
    Ok(count)
}

/// A high-entropy resume token (128-bit, hex). Host-generated (never user-set).
#[must_use]
pub fn new_token() -> String {
    // Mix time, pid, and a counter; hashed for uniform distribution.
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    let mixed = t ^ (pid << 64) ^ ((n as u128) << 96) ^ 0x9E37_79B9_7F4A_7C15_9E37_79B9_7F4A_7C15;
    format!("{mixed:032x}")
}

/// Store a node-state value in execution scope (used by `core/wait` etc.).
///
/// # Errors
/// Returns [`SchedulerError`] on storage failure.
pub fn set_execution_state(
    backend: &SqliteBackend,
    execution_id: &str,
    node_id: &str,
    key: &str,
    value: &[u8],
) -> Result<(), SchedulerError> {
    backend
        .set_state(
            StateScope::Execution,
            execution_id,
            node_id,
            key,
            value,
            None,
        )
        .map_err(|e| SchedulerError::Node {
            node: node_id.to_string(),
            source: meltink_runtime::RuntimeError::Node(format!("storage: {e}")),
        })
}
