//! `core/set`: set content-type / headers / body from config (transform).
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
use meltink::engine::runtime::ExecutionMeta;
use meltink::engine::types::{ErrorKind, Item, NodeError, NodeSpec, PortSpec};

struct SetNode;
fn port(n: &str) -> PortSpec { PortSpec { name: n.into(), label: n.into(), description: None } }
#[derive(serde::Deserialize)]
struct Config { #[serde(default)] content_type: Option<String>, #[serde(default)] headers: std::collections::BTreeMap<String, String>, #[serde(default)] body: Option<serde_json::Value> }

impl Guest for SetNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/set".into(), version: "0.1.0".into(), display_name: "Set".into(),
            config_schema_json: r#"{"type":"object","properties":{"content_type":{"type":"string"},"headers":{"type":"object"},"body":{}}}"#.into(),
            input_ports: vec![port("in")], output_ports: vec![port("out"), port("error")],
            required_credentials: vec![], required_egress: vec![],
        }
    }
    async fn execute(_m: ExecutionMeta, cfg: Vec<u8>, mut input: wit_bindgen::StreamReader<Item>)
        -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&cfg).map_err(|e| NodeError { kind: ErrorKind::InvalidConfig, message: format!("core/set: {e}"), retry_after_ms: None, item_id: None })?;
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() { break; }
                let out: Vec<_> = items.into_iter().map(|item| {
                    let payload = match &config.body { Some(v) => serde_json::to_vec(v).unwrap_or_default(), None => item.payload.clone() };
                    let ct = config.content_type.clone().unwrap_or(item.content_type);
                    let mut headers = item.headers;
                    for (k, v) in &config.headers { headers.push((k.clone(), v.clone())); }
                    Ok(RoutedItem { port: "out".into(), data: Item { id: item.id, idempotency_key: item.idempotency_key, content_type: ct, payload, headers } })
                }).collect();
                let _ = tx.write(out).await;
            }
        });
        Ok(rx)
    }
}
export!(SetNode);
