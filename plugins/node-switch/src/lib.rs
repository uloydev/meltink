//! `core/switch` action node: route each item by ordered JSONata conditions.
//!
//! Conditions are evaluated by the host (`meltink:engine/expr`, ADR-11). The
//! first truthy `when` wins; unmatched items go to the `error` port (no silent
//! drop). See `docs/04-node-catalog.md`.

wit_bindgen::generate!({
    path: "../../wit",
    world: "action-node",
    pub_export_macro: true,
    with: {
        "wasi:clocks/types@0.3.0": generate,
        "wasi:clocks/monotonic-clock@0.3.0": generate,
        "wasi:clocks/system-clock@0.3.0": generate,
    },
});

use exports::meltink::engine::action::{Guest, RoutedItem};
use meltink::engine::expr;
use meltink::engine::runtime::{self, ExecutionMeta, LogLevel};
use meltink::engine::types::{ErrorKind, Item, NodeError, NodeSpec, PortSpec};

const RESERVED: &[&str] = &["out", "error", "default", "timeout"];

struct SwitchNode;

fn port(name: &str) -> PortSpec {
    PortSpec {
        name: name.to_string(),
        label: name.to_string(),
        description: None,
    }
}

#[derive(serde::Deserialize)]
struct Case {
    name: String,
    when: String,
}

#[derive(serde::Deserialize)]
struct Config {
    cases: Vec<Case>,
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

impl Guest for SwitchNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/switch".into(),
            version: "0.1.0".into(),
            display_name: "Switch".into(),
            config_schema_json: r#"{"type":"object","required":["cases"],"properties":{"cases":{"type":"array","minItems":1,"items":{"type":"object","required":["name","when"],"properties":{"name":{"type":"string"},"when":{"type":"string"}}}}}}"#.into(),
            input_ports: vec![port("in")],
            // Declared ports are static here; real case ports come from config.
            output_ports: vec![port("error")],
            required_credentials: vec![],
            required_egress: vec![],
        }
    }

    async fn execute(
        _meta: ExecutionMeta,
        config_json: Vec<u8>,
        mut input: wit_bindgen::StreamReader<Item>,
    ) -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&config_json).map_err(|e| NodeError {
            kind: ErrorKind::InvalidConfig,
            message: format!("core/switch: bad config: {e}"),
            retry_after_ms: None,
            item_id: None,
        })?;

        // Validate case names up front (fail closed at setup).
        for c in &config.cases {
            if !valid_name(&c.name) {
                return Err(NodeError {
                    kind: ErrorKind::InvalidConfig,
                    message: format!("core/switch: invalid case name '{}'", c.name),
                    retry_after_ms: None,
                    item_id: None,
                });
            }
            if RESERVED.contains(&c.name.as_str()) {
                return Err(NodeError {
                    kind: ErrorKind::InvalidConfig,
                    message: format!("core/switch: reserved case name '{}'", c.name),
                    retry_after_ms: None,
                    item_id: None,
                });
            }
        }

        runtime::log(LogLevel::Debug, "core/switch executing", None);

        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() {
                    break;
                }
                let mut out: Vec<Result<RoutedItem, NodeError>> = Vec::with_capacity(items.len());
                for item in items {
                    out.push(route(&config, item));
                }
                let _ = tx.write(out).await;
            }
        });
        Ok(rx)
    }
}

fn route(config: &Config, item: Item) -> Result<RoutedItem, NodeError> {
    let data = item_data_json(&item);
    for case in &config.cases {
        match expr::eval(&case.when, &data) {
            Ok(result) => {
                let value: serde_json::Value =
                    serde_json::from_str(&result).unwrap_or(serde_json::Value::Null);
                if truthy(&value) {
                    return Ok(RoutedItem {
                        port: case.name.clone(),
                        data: item,
                    });
                }
            }
            Err(e) => {
                return Err(NodeError {
                    kind: ErrorKind::Fatal,
                    message: format!("core/switch: case '{}' failed: {e}", case.name),
                    retry_after_ms: None,
                    item_id: Some(item.id.clone()),
                });
            }
        }
    }
    // No match: dead-letter, never silent-drop.
    Err(NodeError {
        kind: ErrorKind::Fatal,
        message: "core/switch: no case matched".into(),
        retry_after_ms: None,
        item_id: Some(item.id.clone()),
    })
}

/// Build the `$item` JSON the host evaluates against.
fn item_data_json(item: &Item) -> String {
    let body: serde_json::Value = match item.content_type.as_str() {
        ct if ct.contains("json") => {
            serde_json::from_slice(&item.payload).unwrap_or(serde_json::Value::Null)
        }
        _ => serde_json::Value::String(String::from_utf8_lossy(&item.payload).to_string()),
    };
    let headers: serde_json::Map<String, serde_json::Value> = item
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
        .collect();
    let obj = serde_json::json!({
        "id": item.id,
        "content-type": item.content_type,
        "body": body,
        "headers": headers,
    });
    obj.to_string()
}

fn truthy(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Null => false,
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        serde_json::Value::String(s) => !s.is_empty(),
        serde_json::Value::Array(a) => !a.is_empty(),
        serde_json::Value::Object(o) => !o.is_empty(),
    }
}

export!(SwitchNode);
