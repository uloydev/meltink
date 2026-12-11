//! Parse `.meltink.yaml` (via the lossless `yaml-edit` CST) into a [`GraphIr`].
//!
//! Compilation and validation are separate: this module only reads structure.

use std::collections::BTreeMap;
use std::str::FromStr;

use yaml_edit::{Document, Mapping, YamlNode};

use crate::error::CoreError;
use crate::ir::{EdgeIr, ErrorKind, GraphIr, Join, Mode, NodeIr, Overflow, RetryPolicy, Settings};

/// Parse a workflow from YAML source into an unvalidated [`GraphIr`].
///
/// # Errors
/// Returns [`CoreError`] if the YAML is malformed or a required field is missing
/// or the wrong type.
pub fn parse_workflow(src: &str) -> Result<GraphIr, CoreError> {
    let doc = Document::from_str(src).map_err(|e| CoreError::Parse {
        line: 1,
        message: e.to_string(),
    })?;
    let root = doc.as_mapping().ok_or_else(|| CoreError::InvalidField {
        field: "<root>".into(),
        message: "expected a mapping".into(),
    })?;

    let version = root
        .get("version")
        .and_then(|n| scalar(&n))
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1);

    let name = req_str(&root, "name", "<root>")?;

    let mode = match req_str(&root, "mode", "<root>")?.as_str() {
        "stream" => Mode::Stream,
        "durable" => Mode::Durable,
        other => {
            return Err(CoreError::InvalidField {
                field: "mode".into(),
                message: format!("expected 'stream' or 'durable', got '{other}'"),
            });
        }
    };

    let settings = parse_settings(root.get_mapping("settings"))?;

    let trigger_map = root
        .get_mapping("trigger")
        .ok_or_else(|| CoreError::MissingField("trigger".into()))?;
    let trigger = parse_node(&trigger_map, "trigger", true)?;

    let nodes_seq = root
        .get_sequence("nodes")
        .ok_or_else(|| CoreError::MissingField("nodes".into()))?;

    let mut nodes = Vec::with_capacity(nodes_seq.len());
    let mut edges = Vec::new();

    for i in 0..nodes_seq.len() {
        let node_map = nodes_seq
            .get(i)
            .and_then(|n| n.as_mapping().cloned())
            .ok_or_else(|| CoreError::InvalidField {
                field: format!("nodes[{i}]"),
                message: "expected a mapping".into(),
            })?;
        let node = parse_node(&node_map, &format!("nodes[{i}]"), false)?;

        let overflow = node.overflow.unwrap_or(settings.default_overflow);
        for src in read_from(&node_map)? {
            let (from, port) = split_port(&src);
            edges.push(EdgeIr {
                from: from.to_string(),
                to: node.id.clone(),
                port,
                overflow,
            });
        }
        nodes.push(node);
    }

    Ok(GraphIr {
        version,
        name,
        mode,
        settings,
        trigger,
        nodes,
        edges,
    })
}

fn parse_settings(m: Option<Mapping>) -> Result<Settings, CoreError> {
    let Some(m) = m else {
        return Ok(Settings::default());
    };
    let mut s = Settings::default();
    if let Some(v) = m.get("timeout_ms").and_then(|n| scalar(&n)) {
        s.timeout_ms = v.parse().map_err(|_| CoreError::InvalidField {
            field: "settings.timeout_ms".into(),
            message: "expected integer".into(),
        })?;
    }
    if let Some(v) = m.get("default_buffer_size").and_then(|n| scalar(&n)) {
        s.default_buffer_size = v.parse().map_err(|_| CoreError::InvalidField {
            field: "settings.default_buffer_size".into(),
            message: "expected integer".into(),
        })?;
    }
    if let Some(v) = m.get("default_overflow").and_then(|n| scalar(&n)) {
        s.default_overflow = Overflow::parse(&v).ok_or_else(|| CoreError::InvalidField {
            field: "settings.default_overflow".into(),
            message: format!("unknown overflow '{v}'"),
        })?;
    }
    if let Some(rp) = m.get_mapping("retry_policy") {
        s.retry_policy = parse_retry(&rp)?;
    }
    Ok(s)
}

fn parse_retry(m: &Mapping) -> Result<RetryPolicy, CoreError> {
    let mut p = RetryPolicy::default();
    if let Some(v) = m.get("max_attempts").and_then(|n| scalar(&n)) {
        p.max_attempts = v.parse().map_err(|_| CoreError::InvalidField {
            field: "retry_policy.max_attempts".into(),
            message: "expected integer".into(),
        })?;
    }
    if let Some(v) = m.get("initial_backoff_ms").and_then(|n| scalar(&n)) {
        p.initial_backoff_ms = v.parse().map_err(|_| CoreError::InvalidField {
            field: "retry_policy.initial_backoff_ms".into(),
            message: "expected integer".into(),
        })?;
    }
    if let Some(v) = m.get("multiplier").and_then(|n| scalar(&n)) {
        p.multiplier = v.parse().map_err(|_| CoreError::InvalidField {
            field: "retry_policy.multiplier".into(),
            message: "expected number".into(),
        })?;
    }
    if let Some(seq) = m.get_sequence("retry_on") {
        for i in 0..seq.len() {
            let tok =
                seq.get(i)
                    .and_then(|n| scalar(&n))
                    .ok_or_else(|| CoreError::InvalidField {
                        field: "retry_policy.retry_on".into(),
                        message: "expected list of error kinds".into(),
                    })?;
            let kind = ErrorKind::parse(&tok).ok_or_else(|| CoreError::InvalidField {
                field: "retry_policy.retry_on".into(),
                message: format!("unknown error kind '{tok}'"),
            })?;
            p.retry_on.push(kind);
        }
    }
    Ok(p)
}

fn parse_node(m: &Mapping, path: &str, is_trigger: bool) -> Result<NodeIr, CoreError> {
    let id = req_str(m, "id", path)?;
    if !is_valid_id(&id) {
        return Err(CoreError::NodeId(id));
    }
    let uses = req_str(m, "uses", path)?;

    let with = m
        .get("with")
        .map(|n| to_json(&n))
        .unwrap_or(serde_json::Value::Null);

    let mut credentials = BTreeMap::new();
    if let Some(cm) = m.get_mapping("credentials") {
        for key in cm.keys() {
            let Some(k) = key.as_scalar().map(|s| s.value().to_string()) else {
                continue;
            };
            if let Some(val) = cm.get(k.as_str()).and_then(|n| scalar(&n)) {
                credentials.insert(k, val);
            }
        }
    }

    let mut egress = Vec::new();
    if let Some(seq) = m.get_sequence("egress") {
        for i in 0..seq.len() {
            if let Some(h) = seq.get(i).and_then(|n| scalar(&n)) {
                egress.push(h);
            }
        }
    }

    let overflow = match m.get("overflow").and_then(|n| scalar(&n)) {
        Some(tok) => Some(
            Overflow::parse(&tok).ok_or_else(|| CoreError::InvalidField {
                field: format!("{path}.overflow"),
                message: format!("unknown overflow '{tok}'"),
            })?,
        ),
        None => None,
    };

    let join = match m.get("join").and_then(|n| scalar(&n)) {
        Some(tok) => Some(match tok.as_str() {
            "merge" => Join::Merge,
            "zip" => Join::Zip,
            other => {
                return Err(CoreError::InvalidField {
                    field: format!("{path}.join"),
                    message: format!("expected 'merge' or 'zip', got '{other}'"),
                });
            }
        }),
        None => None,
    };

    let _ = is_trigger;
    Ok(NodeIr {
        id,
        uses,
        with,
        credentials,
        egress,
        overflow,
        join,
    })
}

/// Read a node's `from` declaration as a list of `node` or `node.port` strings.
fn read_from(m: &Mapping) -> Result<Vec<String>, CoreError> {
    match m.get("from") {
        None => Ok(Vec::new()),
        Some(node) => {
            if let Some(s) = scalar(&node) {
                Ok(vec![s])
            } else if let Some(seq) = node.as_sequence() {
                let mut out = Vec::with_capacity(seq.len());
                for i in 0..seq.len() {
                    let s = seq.get(i).and_then(|n| scalar(&n)).ok_or_else(|| {
                        CoreError::InvalidField {
                            field: "from".into(),
                            message: "expected string or list of strings".into(),
                        }
                    })?;
                    out.push(s);
                }
                Ok(out)
            } else {
                Err(CoreError::InvalidField {
                    field: "from".into(),
                    message: "expected string or list of strings".into(),
                })
            }
        }
    }
}

fn split_port(s: &str) -> (&str, Option<String>) {
    match s.split_once('.') {
        Some((node, port)) => (node, Some(port.to_string())),
        None => (s, None),
    }
}

fn req_str(m: &Mapping, key: &str, path: &str) -> Result<String, CoreError> {
    m.get(key)
        .and_then(|n| scalar(&n))
        .ok_or_else(|| CoreError::MissingField(format!("{path}.{key}")))
}

fn scalar(n: &YamlNode) -> Option<String> {
    n.as_scalar().map(|s| unquote(&s.value()))
}

/// Strip matching surrounding quotes that a scalar's raw text may carry.
fn unquote(v: &str) -> String {
    let bytes = v.as_bytes();
    if bytes.len() >= 2 {
        let (a, b) = (bytes[0], bytes[bytes.len() - 1]);
        if (a == b'"' && b == b'"') || (a == b'\'' && b == b'\'') {
            return v[1..v.len() - 1].to_string();
        }
    }
    v.to_string()
}

/// Convert a YAML node into a `serde_json::Value` (for node `with` config).
fn to_json(n: &YamlNode) -> serde_json::Value {
    use serde_json::Value;
    if let Some(s) = n.as_scalar() {
        let raw = s.value();
        let quoted = raw.len() >= 2
            && ((raw.starts_with('"') && raw.ends_with('"'))
                || (raw.starts_with('\'') && raw.ends_with('\'')));
        let v = unquote(&raw);
        if quoted {
            return Value::String(v);
        }
        if let Ok(b) = v.parse::<bool>() {
            return Value::Bool(b);
        }
        if let Ok(i) = v.parse::<i64>() {
            return Value::from(i);
        }
        if let Ok(f) = v.parse::<f64>()
            && v.contains('.')
        {
            return Value::from(f);
        }
        return Value::String(v);
    }
    if let Some(seq) = n.as_sequence() {
        let mut arr = Vec::with_capacity(seq.len());
        for i in 0..seq.len() {
            if let Some(item) = seq.get(i) {
                arr.push(to_json(&item));
            }
        }
        return Value::Array(arr);
    }
    if let Some(m) = n.as_mapping() {
        let mut obj = serde_json::Map::new();
        for key in m.keys() {
            let Some(k) = key.as_scalar().map(|s| s.value().to_string()) else {
                continue;
            };
            if let Some(val) = m.get(k.as_str()) {
                obj.insert(k, to_json(&val));
            }
        }
        return Value::Object(obj);
    }
    Value::Null
}

fn is_valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}
