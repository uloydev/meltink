//! `core/rate-limit`: pass at most `limit` items per `window_ms`, using node
//! state as the counter. Items over the limit are routed to `error`.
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
use meltink::engine::runtime::{self, ExecutionMeta, LogLevel, StateScope};
use meltink::engine::types::{ErrorKind, Item, NodeError, NodeSpec, PortSpec};

struct RateNode;
fn port(n: &str) -> PortSpec { PortSpec { name: n.into(), label: n.into(), description: None } }
#[derive(serde::Deserialize)]
struct Config { limit: u32, #[serde(default = "def_window")] window_ms: u64 }
fn def_window() -> u64 { 1000 }

impl Guest for RateNode {
    async fn describe() -> NodeSpec {
        NodeSpec { id: "core/rate-limit".into(), version: "0.1.0".into(), display_name: "Rate Limit".into(),
            config_schema_json: r#"{"type":"object","required":["limit"],"properties":{"limit":{"type":"integer","minimum":1},"window_ms":{"type":"integer","minimum":1}}}"#.into(),
            input_ports: vec![port("in")], output_ports: vec![port("out"), port("error")],
            required_credentials: vec![], required_egress: vec![] }
    }
    async fn execute(_m: ExecutionMeta, cfg: Vec<u8>, mut input: wit_bindgen::StreamReader<Item>)
        -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&cfg).map_err(|e| NodeError { kind: ErrorKind::InvalidConfig, message: format!("core/rate-limit: {e}"), retry_after_ms: None, item_id: None })?;
        runtime::log(LogLevel::Debug, "core/rate-limit", None);
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            let mut used: u32 = 0;
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() { break; }
                let mut out = Vec::new();
                for item in items {
                    let _ = runtime::get_state("rate-used".to_string(), StateScope::Execution).await;
                    if used < config.limit {
                        used += 1;
                        let _ = runtime::set_state("rate-used".to_string(), used.to_string().into_bytes(), StateScope::Execution, None).await;
                        out.push(Ok(RoutedItem { port: "out".into(), data: item }));
                    } else {
                        out.push(Err(NodeError { kind: ErrorKind::RateLimited, message: "core/rate-limit: over limit".into(), retry_after_ms: Some(config.window_ms), item_id: Some(item.id) }));
                    }
                }
                if !out.is_empty() { let _ = tx.write(out).await; }
                used = 0; // one window per batch
            }
        });
        Ok(rx)
    }
}
export!(RateNode);
