//! `core/text`: string operation on the item body (trim/lower/upper/replace/prefix/suffix).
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

struct TextNode;
fn port(n: &str) -> PortSpec { PortSpec { name: n.into(), label: n.into(), description: None } }
#[derive(serde::Deserialize)]
struct Config { op: String, #[serde(default)] find: String, #[serde(default)] replace: String }

impl Guest for TextNode {
    async fn describe() -> NodeSpec {
        NodeSpec { id: "core/text".into(), version: "0.1.0".into(), display_name: "Text".into(),
            config_schema_json: r#"{"type":"object","required":["op"],"properties":{"op":{"enum":["trim","lower","upper","replace","prefix","suffix"]},"find":{"type":"string"},"replace":{"type":"string"}}}"#.into(),
            input_ports: vec![port("in")], output_ports: vec![port("out"), port("error")],
            required_credentials: vec![], required_egress: vec![] }
    }
    async fn execute(_m: ExecutionMeta, cfg: Vec<u8>, mut input: wit_bindgen::StreamReader<Item>)
        -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&cfg).map_err(|e| NodeError { kind: ErrorKind::InvalidConfig, message: format!("core/text: {e}"), retry_after_ms: None, item_id: None })?;
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() { break; }
                let out: Vec<_> = items.into_iter().map(|item| {
                    let s = String::from_utf8_lossy(&item.payload).to_string();
                    let r = match config.op.as_str() {
                        "trim" => s.trim().to_string(),
                        "lower" => s.to_lowercase(),
                        "upper" => s.to_uppercase(),
                        "replace" => s.replace(&config.find, &config.replace),
                        "prefix" => format!("{}{}", config.replace, s),
                        "suffix" => format!("{}{}", s, config.replace),
                        _ => s,
                    };
                    Ok(RoutedItem { port: "out".into(), data: Item { id: item.id, idempotency_key: item.idempotency_key, content_type: item.content_type, payload: r.into_bytes(), headers: item.headers } })
                }).collect();
                let _ = tx.write(out).await;
            }
        });
        Ok(rx)
    }
}
export!(TextNode);
