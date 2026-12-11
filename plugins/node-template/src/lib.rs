//! `core/template`: replace the item body with a rendered template string.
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

struct TemplateNode;
fn port(n: &str) -> PortSpec { PortSpec { name: n.into(), label: n.into(), description: None } }

#[derive(serde::Deserialize)]
struct Config { template: String, #[serde(default = "def_ct")] content_type: String }
fn def_ct() -> String { "text/plain".into() }

impl Guest for TemplateNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/template".into(), version: "0.1.0".into(), display_name: "Template".into(),
            config_schema_json: r#"{"type":"object","required":["template"],"properties":{"template":{"type":"string"},"content_type":{"type":"string"}}}"#.into(),
            input_ports: vec![port("in")], output_ports: vec![port("out"), port("error")],
            required_credentials: vec![], required_egress: vec![],
        }
    }
    async fn execute(_m: ExecutionMeta, cfg: Vec<u8>, mut input: wit_bindgen::StreamReader<Item>)
        -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&cfg).map_err(|e| NodeError { kind: ErrorKind::InvalidConfig, message: format!("core/template: {e}"), retry_after_ms: None, item_id: None })?;
        runtime::log(LogLevel::Debug, "core/template", None);
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() { break; }
                let out: Vec<_> = items.into_iter().map(|item| Ok(RoutedItem {
                    port: "out".into(),
                    data: Item { id: item.id, idempotency_key: item.idempotency_key, content_type: config.content_type.clone(), payload: config.template.clone().into_bytes(), headers: item.headers },
                })).collect();
                let _ = tx.write(out).await;
            }
        });
        Ok(rx)
    }
}
export!(TemplateNode);
