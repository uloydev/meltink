//! `core/json` action node: extract or set a dotted path in the item body.
//!
//! Config: `{ "path": "a.b.c", "op": "get" | "set", "value": <json> }`.
//! `get` replaces the body with the value at `path`; `set` writes `value` at
//! `path` and passes the body through.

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

struct JsonNode;

fn port(name: &str) -> PortSpec {
    PortSpec { name: name.into(), label: name.into(), description: None }
}

#[derive(serde::Deserialize)]
struct Config {
    path: String,
    #[serde(default = "default_op")]
    op: String,
    #[serde(default)]
    value: serde_json::Value,
}

fn default_op() -> String {
    "get".into()
}

impl Guest for JsonNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/json".into(),
            version: "0.1.0".into(),
            display_name: "JSON".into(),
            config_schema_json: r#"{"type":"object","required":["path"],"properties":{"path":{"type":"string"},"op":{"enum":["get","set"]},"value":{}}}"#.into(),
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
            message: format!("core/json: bad config: {e}"),
            retry_after_ms: None,
            item_id: None,
        })?;

        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() {
                    break;
                }
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(apply(&config, item));
                }
                let _ = tx.write(out).await;
            }
        });
        Ok(rx)
    }
}

fn apply(config: &Config, item: Item) -> Result<RoutedItem, NodeError> {
    let mut body: serde_json::Value =
        serde_json::from_slice(&item.payload).unwrap_or(serde_json::Value::Null);
    let result = match config.op.as_str() {
        "set" => {
            set_path(&mut body, &config.path, config.value.clone());
            body
        }
        _ => get_path(&body, &config.path).cloned().unwrap_or(serde_json::Value::Null),
    };
    Ok(RoutedItem {
        port: "out".into(),
        data: Item {
            id: item.id,
            idempotency_key: item.idempotency_key,
            content_type: "application/json".into(),
            payload: serde_json::to_vec(&result).unwrap_or_default(),
            headers: item.headers,
        },
    })
}

fn get_path<'a>(v: &'a serde_json::Value, path: &str) -> Option<&'a serde_json::Value> {
    let mut cur = v;
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        cur = cur.get(seg)?;
    }
    Some(cur)
}

fn set_path(v: &mut serde_json::Value, path: &str, value: serde_json::Value) {
    let segs: Vec<&str> = path.split('.').filter(|s| !s.is_empty()).collect();
    let mut cur = v;
    for (i, seg) in segs.iter().enumerate() {
        if i + 1 == segs.len() {
            if let serde_json::Value::Object(m) = cur {
                m.insert((*seg).to_string(), value);
            }
            return;
        }
        if !cur.is_object() {
            *cur = serde_json::json!({});
        }
        cur = cur
            .as_object_mut()
            .unwrap()
            .entry((*seg).to_string())
            .or_insert(serde_json::Value::Null);
    }
}

export!(JsonNode);
