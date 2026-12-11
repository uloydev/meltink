//! idempotency_key is assigned once at the trigger and carried unchanged.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr
)]

use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;
use meltink_scheduler::{DirResolver, PluginResolver, default_plugins_dir, run_stream};

fn built() -> bool {
    DirResolver {
        plugins_dir: default_plugins_dir(),
    }
    .resolve("core/log@0.1.0")
    .is_some()
}

#[tokio::test]
async fn key_carried_across_nodes() {
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    let wf = r#"
version: 1
name: idem
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: a, uses: core/log@0.1.0, from: start, with: { level: info, message: "a" } }
  - { id: b, uses: core/log@0.1.0, from: a, with: { level: info, message: "b" } }
"#;
    let graph = meltink_core::parse_workflow(wf).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let key = "stable-key-123";
    let item = Item {
        id: "i1".into(),
        idempotency_key: key.into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers: vec![],
    };
    let out = run_stream(&graph, &resolver, RuntimeConfig::default(), vec![item])
        .await
        .unwrap();
    for node in ["a", "b"] {
        let items = out.get(&(node.to_string(), "out".to_string())).unwrap();
        assert_eq!(items[0].idempotency_key, key, "node {node} changed the key");
    }
}
