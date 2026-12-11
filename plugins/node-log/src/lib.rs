//! `core/log` action node: pass items through, emitting a structured log line.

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
use meltink::engine::types::{Item, NodeError, NodeSpec, PortSpec};

struct LogNode;

fn port(name: &str) -> PortSpec {
    PortSpec {
        name: name.to_string(),
        label: name.to_string(),
        description: None,
    }
}

impl Guest for LogNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/log".into(),
            version: "0.1.0".into(),
            display_name: "Log".into(),
            config_schema_json: r#"{"type":"object","required":["level","message"],"properties":{"level":{"enum":["debug","info","warn","error"]},"message":{"type":"string"},"fields":{"type":"object"}}}"#.into(),
            input_ports: vec![port("in")],
            output_ports: vec![port("out"), port("error")],
            required_credentials: vec![],
            required_egress: vec![],
        }
    }

    async fn execute(
        _meta: ExecutionMeta,
        config_json: Vec<u8>,
        mut input: wit_bindgen::StreamReader<Item>,
    ) -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let message = parse_message(&config_json);
        let level = parse_level(&config_json);
        runtime::log(level, &message, None);

        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (result, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() {
                    let _ = result;
                    break;
                }
                let out: Vec<Result<RoutedItem, NodeError>> = items
                    .into_iter()
                    .map(|item| Ok(RoutedItem { port: "out".into(), data: item }))
                    .collect();
                let _ = tx.write(out).await;
            }
        });
        Ok(rx)
    }
}

fn parse_level(cfg: &[u8]) -> LogLevel {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(cfg) else {
        return LogLevel::Info;
    };
    match v.get("level").and_then(|l| l.as_str()) {
        Some("debug") => LogLevel::Debug,
        Some("warn") => LogLevel::Warn,
        Some("error") => LogLevel::Error,
        _ => LogLevel::Info,
    }
}

fn parse_message(cfg: &[u8]) -> String {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(cfg) else {
        return "core/log executed".into();
    };
    v.get("message")
        .and_then(|m| m.as_str())
        .unwrap_or("core/log executed")
        .to_string()
}

export!(LogNode);
