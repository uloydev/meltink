//! `core/emit` action node: terminal sink. Passes items to the `out` port and
//! logs a completion count. Used to mark a workflow's output boundary.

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

struct EmitNode;

fn port(name: &str) -> PortSpec {
    PortSpec { name: name.into(), label: name.into(), description: None }
}

impl Guest for EmitNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/emit".into(),
            version: "0.1.0".into(),
            display_name: "Emit".into(),
            config_schema_json: r#"{"type":"object","properties":{}}"#.into(),
            input_ports: vec![port("in")],
            output_ports: vec![port("out")],
            required_credentials: vec![],
            required_egress: vec![],
        }
    }

    async fn execute(
        _meta: ExecutionMeta,
        _config_json: Vec<u8>,
        mut input: wit_bindgen::StreamReader<Item>,
    ) -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            let mut total = 0usize;
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() {
                    break;
                }
                total += items.len();
                let out: Vec<Result<RoutedItem, NodeError>> = items
                    .into_iter()
                    .map(|item| Ok(RoutedItem { port: "out".into(), data: item }))
                    .collect();
                let _ = tx.write(out).await;
            }
            runtime::log(LogLevel::Info, &format!("core/emit: {total} items"), None);
        });
        Ok(rx)
    }
}

export!(EmitNode);
