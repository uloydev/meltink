//! Error types for `meltink-core`.

/// Errors produced while parsing, compiling, or validating a workflow.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CoreError {
    /// The YAML document could not be parsed.
    #[error("yaml parse error at line {line}: {message}")]
    Parse {
        /// 1-based line number.
        line: usize,
        /// Human-readable message.
        message: String,
    },

    /// A required field is missing.
    #[error("missing required field: {0}")]
    MissingField(String),

    /// A field has the wrong type or value.
    #[error("invalid field {field}: {message}")]
    InvalidField {
        /// Field path (e.g. `nodes[0].id`).
        field: String,
        /// Why it is invalid.
        message: String,
    },

    /// Two nodes share an id, or ids are malformed.
    #[error("duplicate or invalid node id: {0}")]
    NodeId(String),

    /// An edge references an unknown node or port.
    #[error("edge {from} -> {to}{port} references an unknown node or port")]
    BadEdge {
        /// Source node id.
        from: String,
        /// Target node id.
        to: String,
        /// Port suffix (`.port`), empty if none.
        port: String,
    },

    /// The graph contains a cycle.
    #[error("graph contains a cycle")]
    Cyclic,

    /// A node is unreachable from the trigger.
    #[error("node '{0}' is unreachable from the trigger")]
    Unreachable(String),

    /// An expression failed a structural check.
    #[error("invalid expression in {field}: {message}")]
    Expression {
        /// Field path.
        field: String,
        /// Why it is invalid.
        message: String,
    },

    /// A node declares egress not permitted by the project allowlist.
    #[error("node '{node}' egress host '{host}' is not in the project allowlist")]
    EgressDenied {
        /// Node id.
        node: String,
        /// Offending host.
        host: String,
    },

    /// A node's `from` list is invalid for the declared join.
    #[error("node '{0}': zip join requires >=2 distinct-port inbound edges")]
    BadJoin(String),
}
