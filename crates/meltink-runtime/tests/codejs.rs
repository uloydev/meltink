//! `core/code-js` runs user JS in-sandbox and transforms items.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr
)]

use std::path::PathBuf;

use meltink_runtime::Runtime;
use meltink_runtime::bindings::meltink::engine::runtime::ExecutionMeta;
use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;
use meltink_runtime::run::NodeOutput;

fn wasm() -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/node-code-js/target/wasm32-wasip3/debug/node_code_js.wasm");
    p.exists().then_some(p)
}

#[tokio::test]
async fn js_transforms_item() {
    let Some(path) = wasm() else {
        eprintln!("skipping: node-code-js wasm not built");
        return;
    };
    let rt = Runtime::new(RuntimeConfig::default()).unwrap();
    let comp = rt.load_component(&path).unwrap();
    let mut inst = rt.instantiate(&comp).await.unwrap();

    let item = Item {
        id: "i1".into(),
        idempotency_key: "i1".into(),
        content_type: "application/json".into(),
        payload: br#"{"n":21}"#.to_vec(),
        headers: vec![],
    };
    let cfg = br#"{"source":"return { doubled: item.body.n * 2 };"}"#.to_vec();
    let meta = ExecutionMeta {
        workflow_id: "w".into(),
        execution_id: "e".into(),
        node_id: "js".into(),
        attempt: 1,
    };
    let out = inst.run_execute(meta, cfg, vec![item]).await.unwrap();
    let item_out = out.iter().find_map(|o| match o {
        NodeOutput::Item { port, item } => Some((port.clone(), item.clone())),
        _ => None,
    });
    let (port, out_item) = item_out.expect("one output item");
    assert_eq!(port, "out");
    let body: serde_json::Value = serde_json::from_slice(&out_item.payload).unwrap();
    assert_eq!(body["doubled"], serde_json::json!(42));
}
