//! `core/dedupe`: drop items whose id was already seen in this execution.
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
use std::collections::BTreeSet;

struct DedupeNode;
fn port(n: &str) -> PortSpec { PortSpec { name: n.into(), label: n.into(), description: None } }

impl Guest for DedupeNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/dedupe".into(), version: "0.1.0".into(), display_name: "Dedupe".into(),
            config_schema_json: r#"{"type":"object","properties":{}}"#.into(),
            input_ports: vec![port("in")], output_ports: vec![port("out"), port("error")],
            required_credentials: vec![], required_egress: vec![],
        }
    }
    async fn execute(_m: ExecutionMeta, _cfg: Vec<u8>, mut input: wit_bindgen::StreamReader<Item>)
        -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        runtime::log(LogLevel::Debug, "core/dedupe", None);
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            let mut seen: BTreeSet<String> = BTreeSet::new();
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() { break; }
                let mut out = Vec::new();
                for item in items {
                    if seen.insert(item.id.clone()) {
                        out.push(Ok(RoutedItem { port: "out".into(), data: item }));
                    }
                }
                if !out.is_empty() { let _ = tx.write(out).await; }
            }
        });
        Ok(rx)
    }
}
export!(DedupeNode);
