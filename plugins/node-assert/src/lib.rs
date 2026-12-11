//! `core/assert`: fail the run if `when` (JSONata) is not truthy. Test-only.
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

struct AssertNode;
fn port(n: &str) -> PortSpec { PortSpec { name: n.into(), label: n.into(), description: None } }
#[derive(serde::Deserialize)]
struct Config { when: String, #[serde(default)] message: Option<String> }

impl Guest for AssertNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/assert".into(), version: "0.1.0".into(), display_name: "Assert".into(),
            config_schema_json: r#"{"type":"object","required":["when"],"properties":{"when":{"type":"string"},"message":{"type":"string"}}}"#.into(),
            input_ports: vec![port("in")], output_ports: vec![port("out"), port("error")],
            required_credentials: vec![], required_egress: vec![],
        }
    }
    async fn execute(_m: ExecutionMeta, cfg: Vec<u8>, mut input: wit_bindgen::StreamReader<Item>)
        -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&cfg).map_err(|e| NodeError { kind: ErrorKind::InvalidConfig, message: format!("core/assert: {e}"), retry_after_ms: None, item_id: None })?;
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() { break; }
                let mut out = Vec::new();
                for item in items {
                    let body: serde_json::Value = if item.content_type.contains("json") { serde_json::from_slice(&item.payload).unwrap_or(serde_json::Value::Null) } else { serde_json::Value::Null };
                    let data = serde_json::json!({"id": item.id, "body": body}).to_string();
                    let ok = match expr::eval(&config.when, &data) { Ok(r) => serde_json::from_str::<serde_json::Value>(&r).map(|v| v.as_bool().unwrap_or(false)).unwrap_or(false), Err(_) => false };
                    if ok {
                        out.push(Ok(RoutedItem { port: "out".into(), data: item }));
                    } else {
                        out.push(Err(NodeError { kind: ErrorKind::Fatal, message: config.message.clone().unwrap_or_else(|| format!("assert failed: {}", config.when)), retry_after_ms: None, item_id: Some(item.id.clone()) }));
                    }
                }
                if !out.is_empty() { let _ = tx.write(out).await; }
            }
        });
        Ok(rx)
    }
}
export!(AssertNode);
