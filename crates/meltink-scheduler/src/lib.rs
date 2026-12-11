//! Execution engine. Stream mode runs a bounded-channel DAG over the frozen
//! node contract. Contract: `docs/13-durable-execution-semantics.md`,
//! `docs/06-graph-ir-and-logicpatch.md`.

use std::collections::BTreeMap;

pub mod durable;
pub mod lockfile;
pub mod webhook;
use std::path::{Path, PathBuf};

use meltink_core::{ErrorKind, GraphIr, Join, Mode, Overflow, RetryPolicy};
use meltink_runtime::Runtime;
use meltink_runtime::bindings::meltink::engine::runtime::ExecutionMeta;
use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;
use meltink_runtime::run::NodeOutput;
use meltink_scripting::Bindings;

/// Errors from scheduling.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SchedulerError {
    /// The workflow is not stream mode (durable lands in Phase 2).
    #[error("durable mode is not supported yet")]
    DurableNotSupported,
    /// A node references a plugin that could not be resolved.
    #[error("no plugin artifact for '{0}'")]
    UnknownPlugin(String),
    /// A runtime error while executing a node.
    #[error("node '{node}': {source}")]
    Node {
        /// Node id.
        node: String,
        /// Underlying runtime error.
        #[source]
        source: meltink_runtime::RuntimeError,
    },
    /// The execution was cancelled (graceful shutdown).
    #[error("execution cancelled")]
    Cancelled,
    /// A per-item failure with no `error` edge to dead-letter it (fail closed).
    #[error("node '{node}' item failed ({kind}): {message}")]
    ItemFailed {
        /// Node id.
        node: String,
        /// Error kind.
        kind: String,
        /// Message.
        message: String,
    },
    /// An edge exceeded its buffer and the overflow policy is `fail`.
    #[error("node '{node}' inbound from '{from}' overflowed (fail policy)")]
    Overflow {
        /// Consumer node.
        node: String,
        /// Upstream node.
        from: String,
    },
}

/// Resolve a `uses` id (e.g. `core/log@0.1.0`) to a `.wasm` path.
pub trait PluginResolver {
    /// Return the component path for a `uses` string, if known.
    fn resolve(&self, uses: &str) -> Option<PathBuf>;
}

/// A resolver that maps built-in `core/*` nodes to artifacts under a plugins dir.
#[derive(Debug, Clone)]
pub struct DirResolver {
    /// Root directory containing per-node build output.
    pub plugins_dir: PathBuf,
}

impl PluginResolver for DirResolver {
    fn resolve(&self, uses: &str) -> Option<PathBuf> {
        let name = uses.split('@').next().unwrap_or(uses);
        let (crate_dir, wasm) = match name {
            "core/log" => ("node-log", "node_log.wasm"),
            "core/switch" => ("node-switch", "node_switch.wasm"),
            "core/http" => ("node-http", "node_http.wasm"),
            "core/code-js" => ("node-code-js", "node_code_js.wasm"),
            "core/json" => ("node-json", "node_json.wasm"),
            "core/emit" => ("node-emit", "node_emit.wasm"),
            "core/template" => ("node-template", "node_template.wasm"),
            "core/dedupe" => ("node-dedupe", "node_dedupe.wasm"),
            "core/filter" => ("node-filter", "node_filter.wasm"),
            "core/delay" => ("node-delay", "node_delay.wasm"),
            "core/assert" => ("node-assert", "node_assert.wasm"),
            "core/slack" => ("node-slack", "node_slack.wasm"),
            "core/discord" => ("node-discord", "node_discord.wasm"),
            "core/llm" => ("node-llm", "node_llm.wasm"),
            "core/set" => ("node-set", "node_set.wasm"),
            "core/csv" => ("node-csv", "node_csv.wasm"),
            "core/text" => ("node-text", "node_text.wasm"),
            "core/embeddings" => ("node-embeddings", "node_embeddings.wasm"),
            "core/vector-upsert" => ("node-vector-upsert", "node_vector_upsert.wasm"),
            "core/rate-limit" => ("node-rate-limit", "node_rate_limit.wasm"),
            _ => return None,
        };
        let per = self
            .plugins_dir
            .join(crate_dir)
            .join("target/wasm32-wasip3/debug")
            .join(wasm);
        if per.exists() {
            return Some(per);
        }
        // Fallback: shared target dir used to conserve disk across plugins.
        let shared = self
            .plugins_dir
            .join(".shared-target/wasm32-wasip3/debug")
            .join(wasm);
        shared.exists().then_some(shared)
    }
}

/// Run a stream-mode workflow over the given initial items (from the trigger).
///
/// Nodes execute in topological order; each node consumes the items emitted on
/// the ports its inbound edges reference, and its outputs are stored per port.
///
/// # Errors
/// Returns [`SchedulerError`] if a plugin is missing, the workflow is durable,
/// or a node fails.
pub async fn run_stream(
    graph: &GraphIr,
    resolver: &dyn PluginResolver,
    config: RuntimeConfig,
    initial: Vec<Item>,
) -> Result<BTreeMap<(String, String), Vec<Item>>, SchedulerError> {
    run_stream_with_cancel(graph, resolver, config, initial, None).await
}

/// Run a stream-mode workflow with an optional cancellation flag. The flag is
/// checked between nodes; when set, the run stops with
/// [`SchedulerError::Cancelled`] (graceful shutdown, T3.8).
///
/// # Errors
/// See [`run_stream`].
pub async fn run_stream_with_cancel(
    graph: &GraphIr,
    resolver: &dyn PluginResolver,
    config: RuntimeConfig,
    initial: Vec<Item>,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
) -> Result<BTreeMap<(String, String), Vec<Item>>, SchedulerError> {
    if graph.mode == Mode::Durable {
        return Err(SchedulerError::DurableNotSupported);
    }

    let runtime = Runtime::new(config).map_err(|e| SchedulerError::Node {
        node: "<runtime>".into(),
        source: e,
    })?;

    // Outputs keyed by (node_id, port).
    let mut outputs: BTreeMap<(String, String), Vec<Item>> = BTreeMap::new();
    // Seed the trigger's outputs.
    outputs.insert((graph.trigger.id.clone(), "out".into()), initial);

    // Topological order: trigger first, then nodes (GraphIr guarantees order).
    for node in &graph.nodes {
        // Assemble inputs from inbound edges (merge/zip + per-edge overflow).
        let inputs = assemble_inputs(graph, node, &outputs)?;
        if let Some(cancel) = &cancel
            && cancel.load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(SchedulerError::Cancelled);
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
            execution_id: format!("exec-{}", graph.name),
            node_id: node.id.clone(),
            attempt: 1,
        };
        // Dispatch-time interpolation (ADR-09): evaluate {{ ... }} against the
        // single input item, if exactly one is present.
        let effective_config = if inputs.len() == 1 {
            let bindings = Bindings {
                item: item_to_json(&inputs[0]),
                exec: serde_json::json!({
                    "workflow-id": graph.name,
                    "execution-id": format!("exec-{}", graph.name),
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
            inputs,
            &graph.settings.retry_policy,
        )
        .await
        .map_err(|e| SchedulerError::Node {
            node: node.id.clone(),
            source: e,
        })?;

        for o in out {
            match o {
                NodeOutput::Item { port, item } => {
                    outputs
                        .entry((node.id.clone(), port))
                        .or_default()
                        .push(item);
                }
                NodeOutput::Error(e) => {
                    // Per-item error (docs/08): dead-letter on "error" if an
                    // error edge exists; otherwise fail closed (T4.1/T4.3).
                    let dead_letter = Item {
                        id: e.item_id.clone().unwrap_or_else(|| "err".into()),
                        idempotency_key: e.item_id.clone().unwrap_or_else(|| "err".into()),
                        content_type: "application/json".into(),
                        payload: format!(
                            "{{\"kind\":\"{:?}\",\"message\":{}}}",
                            e.kind,
                            serde_json::to_string(&e.message).unwrap_or_default()
                        )
                        .into_bytes(),
                        headers: Vec::new(),
                    };
                    let has_error_edge = graph
                        .edges
                        .iter()
                        .any(|edge| edge.from == node.id && edge.port.as_deref() == Some("error"));
                    if has_error_edge {
                        outputs
                            .entry((node.id.clone(), "error".into()))
                            .or_default()
                            .push(dead_letter);
                    } else {
                        return Err(SchedulerError::ItemFailed {
                            node: node.id.clone(),
                            kind: format!("{:?}", e.kind),
                            message: e.message,
                        });
                    }
                }
            }
        }
    }

    Ok(outputs)
}

/// Run a node with the workflow retry policy applied per item. Retryable and
/// rate-limited errors are retried with exponential backoff; other errors are
/// returned immediately for dead-letter/fail-closed handling (docs/08).
pub(crate) async fn run_with_retry(
    instance: &mut meltink_runtime::Instance,
    meta: ExecutionMeta,
    config_json: Vec<u8>,
    inputs: Vec<Item>,
    policy: &RetryPolicy,
) -> Result<Vec<NodeOutput>, meltink_runtime::RuntimeError> {
    let max = policy.max_attempts.max(1);
    let mut attempt: u32 = 1;
    loop {
        let mut m = meta.clone();
        m.attempt = attempt;
        let out = instance
            .run_execute(m, config_json.clone(), inputs.clone())
            .await?;

        // If every result is a retryable/rate-limited error and we can retry, do so.
        let all_retryable = !out.is_empty()
            && out.iter().all(|o| match o {
                NodeOutput::Error(e) => retryable(map_kind(&e.kind), &policy.retry_on),
                NodeOutput::Item { .. } => false,
            });

        if all_retryable && attempt < max {
            let backoff =
                policy.initial_backoff_ms as f64 * policy.multiplier.powi((attempt - 1) as i32);
            let ms = backoff.min(30_000.0) as u64;
            if ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            }
            attempt += 1;
            continue;
        }
        return Ok(out);
    }
}

/// Map the runtime's error kind to the core taxonomy.
pub(crate) fn map_kind(k: &meltink_runtime::host::ErrorKind) -> ErrorKind {
    use meltink_runtime::host::ErrorKind as R;
    match k {
        R::Retryable => ErrorKind::Retryable,
        R::RateLimited => ErrorKind::RateLimited,
        R::AuthFailed => ErrorKind::AuthFailed,
        R::InvalidConfig => ErrorKind::InvalidConfig,
        R::Fatal => ErrorKind::Fatal,
    }
}

/// Whether an error kind is retried by this policy.
fn retryable(kind: ErrorKind, retry_on: &[ErrorKind]) -> bool {
    matches!(kind, ErrorKind::Retryable | ErrorKind::RateLimited) && retry_on.contains(&kind)
}

/// Assemble a node's inbound items from its edges, honoring `join` (merge/zip)
/// and per-edge overflow. Merge concatenates in edge order; zip pairs per-port
/// FIFO up to the shortest stream.
pub(crate) fn assemble_inputs(
    graph: &GraphIr,
    node: &meltink_core::NodeIr,
    outputs: &BTreeMap<(String, String), Vec<Item>>,
) -> Result<Vec<Item>, SchedulerError> {
    let cap = graph.settings.default_buffer_size;
    let overflow = node.overflow.unwrap_or(graph.settings.default_overflow);

    // Per-edge item vectors, in declared edge order.
    let mut per_edge: Vec<Vec<Item>> = Vec::new();
    for edge in graph.edges.iter().filter(|e| e.to == node.id) {
        let port = edge.port.clone().unwrap_or_else(|| "out".into());
        let mut items = outputs
            .get(&(edge.from.clone(), port))
            .cloned()
            .unwrap_or_default();
        items = apply_overflow(items, overflow, cap, &node.id, &edge.from)?;
        per_edge.push(items);
    }

    match node.join.unwrap_or(Join::Merge) {
        Join::Merge => Ok(per_edge.into_iter().flatten().collect()),
        Join::Zip => {
            let mut out = Vec::new();
            let mut idx = 0usize;
            loop {
                let mut row = Vec::with_capacity(per_edge.len());
                for items in &per_edge {
                    match items.get(idx) {
                        Some(it) => row.push(it.clone()),
                        None => return Ok(out), // shortest stream ends zip
                    }
                }
                out.extend(row);
                idx += 1;
            }
        }
    }
}

/// Alias used by the durable module.
pub(crate) fn assemble_inputs_for(
    graph: &GraphIr,
    node: &meltink_core::NodeIr,
    outputs: &BTreeMap<(String, String), Vec<Item>>,
) -> Result<Vec<Item>, SchedulerError> {
    assemble_inputs(graph, node, outputs)
}

/// Apply an overflow policy to an edge's item list of bounded capacity `cap`.
fn apply_overflow(
    mut items: Vec<Item>,
    policy: Overflow,
    cap: usize,
    node: &str,
    from: &str,
) -> Result<Vec<Item>, SchedulerError> {
    if cap == 0 || items.len() <= cap {
        return Ok(items);
    }
    match policy {
        Overflow::Backpressure => Ok(items), // unbounded in batch mode; no loss
        Overflow::DropNewest => {
            items.truncate(cap);
            Ok(items)
        }
        Overflow::DropOldest => {
            let drop = items.len() - cap;
            items.drain(0..drop);
            Ok(items)
        }
        Overflow::Fail => Err(SchedulerError::Overflow {
            node: node.to_string(),
            from: from.to_string(),
        }),
    }
}

/// Convert an `Item` into the `$item` JSON shape expressions see.
pub(crate) fn item_to_json(item: &Item) -> serde_json::Value {
    let body: serde_json::Value = if item.content_type.contains("json") {
        serde_json::from_slice(&item.payload).unwrap_or(serde_json::Value::Null)
    } else {
        serde_json::Value::String(String::from_utf8_lossy(&item.payload).to_string())
    };
    let headers: serde_json::Map<String, serde_json::Value> = item
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
        .collect();
    serde_json::json!({
        "id": item.id,
        "content-type": item.content_type,
        "body": body,
        "headers": headers,
    })
}

/// Convenience: default plugins directory (workspace `plugins/`).
#[must_use]
pub fn default_plugins_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins")
}
