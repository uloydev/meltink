//! `core/vector-upsert`: POST the item body as JSON to an API and return the JSON response.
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
use meltink::engine::http;
use meltink::engine::runtime::{self, ExecutionMeta, LogLevel};
use meltink::engine::types::{ErrorKind, Item, NodeError, NodeSpec, PortSpec};

struct Node;
fn port(n: &str) -> PortSpec { PortSpec { name: n.into(), label: n.into(), description: None } }
#[derive(serde::Deserialize)]
struct Config { url: String, #[serde(default)] model: Option<String>, #[serde(default)] field: Option<String> }

impl Guest for Node {
    async fn describe() -> NodeSpec {
        NodeSpec { id: "core/vector-upsert".into(), version: "0.1.0".into(), display_name: "Vector Upsert".into(),
            config_schema_json: r#"{"type":"object","required":["url"],"properties":{"url":{"type":"string"},"field":{"type":"string"},"model":{"type":"string"}}}"#.into(),
            input_ports: vec![port("in")], output_ports: vec![port("out"), port("error")],
            required_credentials: vec![], required_egress: vec![] }
    }
    async fn execute(_m: ExecutionMeta, cfg: Vec<u8>, mut input: wit_bindgen::StreamReader<Item>)
        -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&cfg).map_err(|e| NodeError { kind: ErrorKind::InvalidConfig, message: format!("core/vector-upsert: {e}"), retry_after_ms: None, item_id: None })?;
        runtime::log(LogLevel::Debug, "core/vector-upsert", None);
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() { break; }
                let mut out = Vec::new();
                for item in items {
                    let body = build_body(&item, &config);
                    let req = http::Request { method: "POST".into(), url: config.url.clone(), headers: vec![("content-type".into(),"application/json".into())], body: Some(body), timeout_ms: Some(30000), max_redirects: Some(0) };
                    match http::fetch(req).await {
                        Ok(resp) => out.push(Ok(RoutedItem { port: "out".into(), data: Item { id: item.id, idempotency_key: item.idempotency_key, content_type: "application/json".into(), payload: resp.body, headers: resp.headers } })),
                        Err(e) => out.push(Err(NodeError { kind: map(&e.kind), message: e.message, retry_after_ms: e.retry_after_ms, item_id: Some(item.id) })),
                    }
                }
                if !out.is_empty() { let _ = tx.write(out).await; }
            }
        });
        Ok(rx)
    }
}
fn build_body(item: &Item, config: &Config) -> Vec<u8> {
    let v: serde_json::Value = serde_json::from_slice(&item.payload).unwrap_or(serde_json::Value::Null);
    let mut obj = serde_json::Map::new();
    if let Some(f) = &config.field { obj.insert(f.clone(), v.clone()); } else { obj.insert("input".into(), v.clone()); }
    if let Some(m) = &config.model { obj.insert("model".into(), serde_json::Value::String(m.clone())); }
    serde_json::to_vec(&serde_json::Value::Object(obj)).unwrap_or_default()
}
fn map(k: &http::HttpErrorKind) -> ErrorKind { use http::HttpErrorKind as H;
    match k { H::Retryable => ErrorKind::Retryable, H::RateLimited => ErrorKind::RateLimited, H::AuthFailed => ErrorKind::AuthFailed, H::InvalidConfig => ErrorKind::InvalidConfig, _ => ErrorKind::Fatal } }
export!(Node);
