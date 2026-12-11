//! Proves dispatch-time interpolation reaches the guest: build the effective
//! config with meltink-scripting, run node-log, assert its logged message.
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
use meltink_scripting::{Bindings, interpolate_value};

fn wasm() -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/node-log/target/wasm32-wasip3/debug/node_log.wasm");
    p.exists().then_some(p)
}

#[tokio::test]
async fn interpolated_message_reaches_guest() {
    let Some(path) = wasm() else {
        eprintln!("skipping: node-log wasm not built");
        return;
    };
    let rt = Runtime::new(RuntimeConfig::default()).unwrap();
    let comp = rt.load_component(&path).unwrap();
    let mut inst = rt.instantiate(&comp).await.unwrap();

    let item = Item {
        id: "t1".into(),
        idempotency_key: "t1".into(),
        content_type: "application/json".into(),
        payload: br#"{"name":"Ada"}"#.to_vec(),
        headers: vec![],
    };
    let bindings = Bindings {
        item: serde_json::json!({"id":"t1","body":{"name":"Ada"}}),
        exec: serde_json::Value::Null,
        state: serde_json::Value::Null,
    };
    let cfg = serde_json::json!({"level":"info","message":"hi {{ $item.body.name }}"});
    let effective = interpolate_value(&cfg, &bindings).unwrap();
    assert_eq!(effective["message"], serde_json::json!("hi Ada"));
    let config_json = serde_json::to_vec(&effective).unwrap();

    let meta = ExecutionMeta {
        workflow_id: "w".into(),
        execution_id: "e".into(),
        node_id: "log".into(),
        attempt: 1,
    };
    let _ = inst
        .run_execute(meta, config_json, vec![item])
        .await
        .unwrap();
    let logs = inst.take_logs();
    assert!(
        logs.iter().any(|l| l.message == "hi Ada"),
        "expected interpolated message in logs, got {logs:?}"
    );
}
