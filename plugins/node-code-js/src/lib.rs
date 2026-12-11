//! `core/code-js` action node: run user JavaScript in a sandboxed engine
//! (quickjs-oxide, compiled to wasm). No host eval, no network, no FS.
//!
//! Contract: `docs/04-node-catalog.md`. The source receives `item` (JSON object)
//! and returns either a replacement item or `{ port, item }`.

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

struct CodeJs;

fn port(name: &str) -> PortSpec {
    PortSpec { name: name.into(), label: name.into(), description: None }
}

#[derive(serde::Deserialize)]
struct Config {
    source: String,
    #[serde(default)]
    #[allow(dead_code)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    #[allow(dead_code)]
    memory_bytes: Option<u64>,
}

impl Guest for CodeJs {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/code-js".into(),
            version: "0.1.0".into(),
            display_name: "Code (JS)".into(),
            config_schema_json: r#"{"type":"object","required":["source"],"properties":{"source":{"type":"string"},"timeout_ms":{"type":"integer","minimum":1},"memory_bytes":{"type":"integer","minimum":16777216}}}"#.into(),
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
        let config: Config = serde_json::from_slice(&config_json).map_err(|e| NodeError {
            kind: ErrorKind::InvalidConfig,
            message: format!("core/code-js: bad config: {e}"),
            retry_after_ms: None,
            item_id: None,
        })?;
        runtime::log(LogLevel::Debug, "core/code-js executing", None);

        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() {
                    break;
                }
                for item in items {
                    let out = run_one(&config.source, item);
                    let _ = tx.write(vec![out]).await;
                }
            }
        });
        Ok(rx)
    }
}

fn run_one(source: &str, item: Item) -> Result<RoutedItem, NodeError> {
    use quickjs_oxide::engine::api::core::{Runtime, Value};

    let item_json = item_json(&item);
    let program = format!(
        "(function(){{ var item = {item_json}; var __r = (function(){{ {source} }})(); \
         return JSON.stringify(__r === undefined ? null : __r); }})()"
    );

    let runtime = Runtime::new();
    let context = runtime.new_context().map_err(|e| NodeError {
        kind: ErrorKind::Fatal,
        message: format!("core/code-js: context: {e:?}"),
        retry_after_ms: None,
        item_id: Some(item.id.clone()),
    })?;

    let value = context.eval(&program).map_err(|e| NodeError {
        kind: ErrorKind::Fatal,
        message: format!("core/code-js: {e:?}"),
        retry_after_ms: None,
        item_id: Some(item.id.clone()),
    })?;

    let json = match value {
        Value::String(s) => s.to_utf8_lossy(),
        Value::Null | Value::Undefined => "null".to_string(),
        other => format!("{other:?}"),
    };

    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);

    // Accept either a replacement item or { port, item }.
    let (port, payload) = if parsed.get("port").is_some() && parsed.get("item").is_some() {
        let p = parsed["port"].as_str().unwrap_or("out").to_string();
        (p, parsed["item"].clone())
    } else {
        ("out".to_string(), parsed)
    };

    Ok(RoutedItem {
        port,
        data: Item {
            id: item.id,
            idempotency_key: item.idempotency_key,
            content_type: "application/json".into(),
            payload: serde_json::to_vec(&payload).unwrap_or_default(),
            headers: item.headers,
        },
    })
}

fn item_json(item: &Item) -> String {
    let body: serde_json::Value = if item.content_type.contains("json") {
        serde_json::from_slice(&item.payload).unwrap_or(serde_json::Value::Null)
    } else {
        serde_json::Value::String(String::from_utf8_lossy(&item.payload).to_string())
    };
    serde_json::json!({
        "id": item.id,
        "content-type": item.content_type,
        "body": body,
    })
    .to_string()
}

export!(CodeJs);
