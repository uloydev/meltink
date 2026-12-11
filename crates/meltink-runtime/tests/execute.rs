//! End-to-end execute test: feed items through node-log.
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
        .join("../../plugins/node-log/target/wasm32-wasip3/debug/node_log.wasm");
    p.exists().then_some(p)
}

fn item(id: &str) -> Item {
    Item {
        id: id.into(),
        idempotency_key: id.into(),
        content_type: "application/json".into(),
        payload: format!("{{\"id\":\"{id}\"}}").into_bytes(),
        headers: vec![],
    }
}

#[tokio::test]
async fn log_passes_items_through() {
    let Some(path) = wasm() else {
        eprintln!("skipping: node-log wasm not built");
        return;
    };
    let runtime = Runtime::new(RuntimeConfig::default()).unwrap();
    let component = runtime.load_component(&path).unwrap();
    let mut inst = runtime.instantiate(&component).await.unwrap();

    let meta = ExecutionMeta {
        workflow_id: "w".into(),
        execution_id: "e".into(),
        node_id: "log".into(),
        attempt: 1,
    };
    let inputs = vec![item("a"), item("b"), item("c")];
    let out = inst
        .run_execute(meta, b"{}".to_vec(), inputs)
        .await
        .unwrap();
    let logs = inst.take_logs();
    eprintln!("LOGS: {logs:?}");

    assert_eq!(out.len(), 3, "expected 3 outputs, got {out:?}");
    for o in &out {
        match o {
            NodeOutput::Item { port, item } => {
                assert_eq!(port, "out");
                assert!(item.id == "a" || item.id == "b" || item.id == "c");
            }
            NodeOutput::Error(e) => panic!("unexpected error: {e:?}"),
        }
    }
}
