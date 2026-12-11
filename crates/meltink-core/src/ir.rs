//! Compiled graph IR. Mirrors `docs/06-graph-ir-and-logicpatch.md` §1.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Overflow behavior for a node's inbound channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Overflow {
    /// Slowest-consumer-wins; the producer blocks.
    Backpressure,
    /// Drop the oldest buffered item.
    DropOldest,
    /// Drop the newest item.
    DropNewest,
    /// Fail the execution.
    Fail,
}

impl Overflow {
    /// Parse from the YAML token.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "backpressure" => Some(Self::Backpressure),
            "drop-oldest" => Some(Self::DropOldest),
            "drop-newest" => Some(Self::DropNewest),
            "fail" => Some(Self::Fail),
            _ => None,
        }
    }
}

/// How a node combines multiple inbound edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Join {
    /// Merge items in arrival order.
    Merge,
    /// Pair items per upstream port FIFO.
    Zip,
}

/// Execution mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Ephemeral, no persistence.
    Stream,
    /// Checkpointed, survives restarts.
    Durable,
}

/// Error kinds a node can report (`error-kind` in WIT).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKind {
    /// Retryable transient failure.
    Retryable,
    /// Rate limited; honor `retry-after-ms`.
    RateLimited,
    /// Authentication failure.
    AuthFailed,
    /// Invalid configuration.
    InvalidConfig,
    /// Unrecoverable failure.
    Fatal,
}

impl ErrorKind {
    /// Parse from the YAML token.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "retryable" => Some(Self::Retryable),
            "rate-limited" => Some(Self::RateLimited),
            "auth-failed" => Some(Self::AuthFailed),
            "invalid-config" => Some(Self::InvalidConfig),
            "fatal" => Some(Self::Fatal),
            _ => None,
        }
    }
}

/// Retry policy for a workflow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetryPolicy {
    /// Maximum attempts per item.
    pub max_attempts: u32,
    /// Initial backoff in milliseconds.
    pub initial_backoff_ms: u64,
    /// Backoff multiplier per attempt.
    pub multiplier: f64,
    /// Error kinds that trigger a retry.
    pub retry_on: Vec<ErrorKind>,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 1,
            initial_backoff_ms: 0,
            multiplier: 1.0,
            retry_on: Vec::new(),
        }
    }
}

/// Workflow-level settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Per-node execution timeout in milliseconds.
    pub timeout_ms: u64,
    /// Default bounded-channel capacity.
    pub default_buffer_size: usize,
    /// Default overflow policy.
    pub default_overflow: Overflow,
    /// Retry policy.
    pub retry_policy: RetryPolicy,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            default_buffer_size: 64,
            default_overflow: Overflow::Backpressure,
            retry_policy: RetryPolicy::default(),
        }
    }
}

/// A node in the compiled graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeIr {
    /// Node id (`^[a-z][a-z0-9_]*$`).
    pub id: String,
    /// Plugin reference (`core/http@0.1.0`).
    pub uses: String,
    /// Node config object.
    pub with: serde_json::Value,
    /// Node-local alias -> `$cred.vault_alias`.
    pub credentials: BTreeMap<String, String>,
    /// Allowed outbound hosts (must be a subset of the project allowlist).
    pub egress: Vec<String>,
    /// Consumer-node overflow policy for inbound channels.
    pub overflow: Option<Overflow>,
    /// Join strategy when the node has multiple inbound edges.
    pub join: Option<Join>,
}

/// A derived edge (from a node's `from` declaration).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeIr {
    /// Source node id.
    pub from: String,
    /// Target node id.
    pub to: String,
    /// Source port; `None` means the default `out`.
    pub port: Option<String>,
    /// Derived overflow: `target.overflow ?? settings.default_overflow`.
    pub overflow: Overflow,
}

/// The compiled, validated graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphIr {
    /// Schema version.
    pub version: u32,
    /// Workflow name.
    pub name: String,
    /// Execution mode.
    pub mode: Mode,
    /// Workflow settings.
    pub settings: Settings,
    /// The trigger node.
    pub trigger: NodeIr,
    /// Action nodes, topologically ordered.
    pub nodes: Vec<NodeIr>,
    /// Derived edges.
    pub edges: Vec<EdgeIr>,
}

impl GraphIr {
    /// Return the node (or trigger) with the given id.
    #[must_use]
    pub fn node(&self, id: &str) -> Option<&NodeIr> {
        if self.trigger.id == id {
            Some(&self.trigger)
        } else {
            self.nodes.iter().find(|n| n.id == id)
        }
    }

    /// All nodes including the trigger.
    pub fn all_nodes(&self) -> impl Iterator<Item = &NodeIr> {
        std::iter::once(&self.trigger).chain(self.nodes.iter())
    }
}
