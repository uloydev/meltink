//! `core/filter`: keep items where `when` (host-evaluated JSONata) is truthy.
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
use meltink::engine::runtime::{self, ExecutionMeta, LogLevel};
use meltink::engine::types::{ErrorKind, Item, NodeError, NodeSpec, PortSpec};
use meltink::engine::expr;

struct FilterNode;
fn port(n: &str) -> PortSpec { PortSpec { name: n.into(), label: n.into(), description: None } }
#[derive(serde::Deserialize)]
struct Config { when: String }

impl Guest for FilterNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/filter".into(), version: "0.1.0".into(), display_name: "Filter".into(),
            config_schema_json: r#"{"type":"object","required":["when"],"properties":{"when":{"type":"string"}}}"#.into(),
            input_ports: vec![port("in")], output_ports: vec![port("out"), port("error")],
            required_credentials: vec![], required_egress: vec![],
        }
    }
    async fn execute(_m: ExecutionMeta, cfg: Vec<u8>, mut input: wit_bindgen::StreamReader<Item>)
        -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&cfg).map_err(|e| NodeError { kind: ErrorKind::InvalidConfig, message: format!("core/filter: {e}"), retry_after_ms: None, item_id: None })?;
        runtime::log(LogLevel::Debug, "core/filter", None);
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() { break; }
                let mut out = Vec::new();
                for item in items {
                    let data = item_json(&item);
                    match expr::eval(&config.when, &data) {
                        Ok(r) => {
                            let v: serde_json::Value = serde_json::from_str(&r).unwrap_or(serde_json::Value::Null);
                            if truthy(&v) { out.push(Ok(RoutedItem { port: "out".into(), data: item })); }
                        }
                        Err(e) => out.push(Err(NodeError { kind: ErrorKind::Fatal, message: format!("core/filter: {e}"), retry_after_ms: None, item_id: Some(item.id.clone()) })),
                    }
                }
                if !out.is_empty() { let _ = tx.write(out).await; }
            }
        });
        Ok(rx)
    }
}

fn item_json(item: &Item) -> String {
    let body: serde_json::Value = if item.content_type.contains("json") {
        serde_json::from_slice(&item.payload).unwrap_or(serde_json::Value::Null)
    } else { serde_json::Value::String(String::from_utf8_lossy(&item.payload).to_string()) };
    serde_json::json!({"id": item.id, "content-type": item.content_type, "body": body}).to_string()
}
fn truthy(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Bool(b) => *b, serde_json::Value::Null => false,
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        serde_json::Value::String(s) => !s.is_empty(),
        serde_json::Value::Array(a) => !a.is_empty(),
        serde_json::Value::Object(o) => !o.is_empty(),
    }
}
export!(FilterNode);
