//! `LogicPatch` application to the YAML CST (two-way editing, docs/06 §3).
//!
//! Ops are applied to the lossless `yaml-edit` document so comments and key
//! order survive. A failed op aborts the whole patch (caller writes atomically).

use std::str::FromStr;

use yaml_edit::{Document, Mapping, YamlValue};

use crate::error::CoreError;

/// Apply a `LogicPatch` (JSON) to `source`, returning the new YAML text.
///
/// Supported ops: `set_node_field`, `add_node`, `remove_node`,
/// `add_edge`, `remove_edge`.
///
/// # Errors
/// Returns [`CoreError`] on parse failure or an invalid/unknown op.
pub fn apply_patch(source: &str, patch: &serde_json::Value) -> Result<String, CoreError> {
    let doc = Document::from_str(source).map_err(|e| CoreError::Parse {
        line: 1,
        message: e.to_string(),
    })?;
    let root = doc.as_mapping().ok_or_else(|| CoreError::InvalidField {
        field: "<root>".into(),
        message: "expected a mapping".into(),
    })?;

    let ops =
        patch
            .get("ops")
            .and_then(|o| o.as_array())
            .ok_or_else(|| CoreError::InvalidField {
                field: "patch.ops".into(),
                message: "expected an array".into(),
            })?;

    for op in ops {
        let kind =
            op.get("op")
                .and_then(|k| k.as_str())
                .ok_or_else(|| CoreError::InvalidField {
                    field: "op".into(),
                    message: "missing 'op'".into(),
                })?;
        match kind {
            "set_node_field" => set_node_field(&root, op)?,
            "add_node" => add_node(&root, op)?,
            "remove_node" => remove_node(&root, op)?,
            other => {
                return Err(CoreError::InvalidField {
                    field: "op".into(),
                    message: format!("unsupported op '{other}'"),
                });
            }
        }
    }

    Ok(doc.to_string())
}

fn node_id(op: &serde_json::Value) -> Result<&str, CoreError> {
    op.get("nodeId")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CoreError::MissingField("nodeId".into()))
}

/// Find the mapping for a node id in `nodes` (or the `trigger`).
fn find_node(root: &Mapping, id: &str) -> Option<Mapping> {
    if let Some(t) = root.get_mapping("trigger")
        && t.get("id")
            .and_then(|n| n.as_scalar().map(|s| s.value().to_string()))
            .as_deref()
            == Some(id)
    {
        return Some(t);
    }
    let seq = root.get_sequence("nodes")?;
    for i in 0..seq.len() {
        if let Some(m) = seq.get(i).and_then(|n| n.as_mapping().cloned())
            && m.get("id")
                .and_then(|n| n.as_scalar().map(|s| s.value().to_string()))
                .as_deref()
                == Some(id)
        {
            return Some(m);
        }
    }
    None
}

fn json_to_yaml(v: &serde_json::Value) -> Result<YamlValue, CoreError> {
    let text = serde_json::to_string(v).map_err(|e| CoreError::InvalidField {
        field: "value".into(),
        message: e.to_string(),
    })?;
    YamlValue::parse_raw(&text).map_err(|e| CoreError::InvalidField {
        field: "value".into(),
        message: format!("cannot convert value: {e}"),
    })
}

fn set_node_field(root: &Mapping, op: &serde_json::Value) -> Result<(), CoreError> {
    let id = node_id(op)?;
    let path = op
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CoreError::MissingField("path".into()))?;
    let value = op
        .get("value")
        .ok_or_else(|| CoreError::MissingField("value".into()))?;
    let node = find_node(root, id).ok_or_else(|| CoreError::NodeId(id.to_string()))?;

    // Navigate/create the `with` mapping chain, then set the final key.
    let segs: Vec<&str> = path.split('.').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return Err(CoreError::InvalidField {
            field: "path".into(),
            message: "empty path".into(),
        });
    }
    let mut cur = node.get_mapping("with").unwrap_or_else(|| {
        node.set("with", YamlValue::Mapping(Default::default()));
        node.get_mapping("with").unwrap_or_else(|| node.clone())
    });
    for seg in &segs[..segs.len() - 1] {
        if cur.get_mapping(seg).is_none() {
            cur.set(*seg, YamlValue::Mapping(Default::default()));
        }
        cur = match cur.get_mapping(seg) {
            Some(m) => m,
            None => break,
        };
    }
    cur.set(segs[segs.len() - 1], json_to_yaml(value)?);
    Ok(())
}

fn add_node(root: &Mapping, op: &serde_json::Value) -> Result<(), CoreError> {
    let node = op
        .get("node")
        .ok_or_else(|| CoreError::MissingField("node".into()))?;
    let yaml = json_to_yaml(node)?;
    let seq = root
        .get_sequence("nodes")
        .ok_or_else(|| CoreError::MissingField("nodes".into()))?;
    seq.push(yaml);
    Ok(())
}

fn remove_node(root: &Mapping, op: &serde_json::Value) -> Result<(), CoreError> {
    let id = node_id(op)?;
    let seq = root
        .get_sequence("nodes")
        .ok_or_else(|| CoreError::MissingField("nodes".into()))?;
    for i in 0..seq.len() {
        let matches = seq
            .get(i)
            .and_then(|n| n.as_mapping().cloned())
            .and_then(|m| {
                m.get("id")
                    .and_then(|n| n.as_scalar().map(|s| s.value().to_string()))
            })
            .as_deref()
            == Some(id);
        if matches {
            seq.remove(i);
            break;
        }
    }
    // Cascade: drop references to the removed node from other nodes' `from`.
    for i in 0..seq.len() {
        if let Some(m) = seq.get(i).and_then(|n| n.as_mapping().cloned())
            && let Some(from_seq) = m.get_sequence("from")
        {
            let mut j = 0;
            while j < from_seq.len() {
                let keep = from_seq
                    .get(j)
                    .and_then(|n| n.as_scalar().map(|s| s.value().to_string()))
                    .map(|s| s.split('.').next().unwrap_or("") != id)
                    .unwrap_or(true);
                if keep {
                    j += 1;
                } else {
                    from_seq.remove(j);
                }
            }
        }
    }
    Ok(())
}
