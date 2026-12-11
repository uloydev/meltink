//! `core/csv`: parse a CSV body into one item per row (header row -> object keys).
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

struct CsvNode;
fn port(n: &str) -> PortSpec { PortSpec { name: n.into(), label: n.into(), description: None } }
#[derive(serde::Deserialize)]
struct Config { #[serde(default = "def_delim")] delimiter: String }
fn def_delim() -> String { ",".into() }

impl Guest for CsvNode {
    async fn describe() -> NodeSpec {
        NodeSpec { id: "core/csv".into(), version: "0.1.0".into(), display_name: "CSV".into(),
            config_schema_json: r#"{"type":"object","properties":{"delimiter":{"type":"string"}}}"#.into(),
            input_ports: vec![port("in")], output_ports: vec![port("out"), port("error")],
            required_credentials: vec![], required_egress: vec![] }
    }
    async fn execute(_m: ExecutionMeta, cfg: Vec<u8>, mut input: wit_bindgen::StreamReader<Item>)
        -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&cfg).unwrap_or(Config { delimiter: ",".into() });
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() { break; }
                let mut out = Vec::new();
                for item in items {
                    out.extend(parse_csv(&item, &config.delimiter));
                }
                if !out.is_empty() { let _ = tx.write(out).await; }
            }
        });
        Ok(rx)
    }
}

fn parse_csv(item: &Item, delim: &str) -> Vec<Result<RoutedItem, NodeError>> {
    let text = String::from_utf8_lossy(&item.payload).to_string();
    let mut lines = text.lines();
    let Some(header) = lines.next() else { return vec![]; };
    let cols: Vec<&str> = header.split(delim).map(|s| s.trim()).collect();
    let mut out = Vec::new();
    for (i, line) in lines.enumerate() {
        let vals: Vec<&str> = line.split(delim).map(|s| s.trim()).collect();
        let mut obj = serde_json::Map::new();
        for (c, v) in cols.iter().zip(vals.iter()) {
            obj.insert((*c).to_string(), serde_json::Value::String((*v).to_string()));
        }
        out.push(Ok(RoutedItem {
            port: "out".into(),
            data: Item { id: format!("{}-row{}", item.id, i), idempotency_key: format!("{}-row{}", item.idempotency_key, i),
                content_type: "application/json".into(), payload: serde_json::to_vec(&obj).unwrap_or_default(), headers: item.headers.clone() },
        }));
    }
    out
}
export!(CsvNode);
