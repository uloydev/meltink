//! `core/json` get/set behavior through the scheduler.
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
    .resolve("core/json@0.1.0")
    .is_some()
}

#[tokio::test]
async fn json_get_extracts_path() {
    if !built() {
        eprintln!("skipping: node-json wasm not built");
        return;
    }
    let wf = r#"
version: 1
name: jsonget
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - id: pick
    uses: core/json@0.1.0
    from: start
    with: { path: "company.name", op: get }
"#;
    let graph = meltink_core::parse_workflow(wf).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let item = Item {
        id: "i".into(),
        idempotency_key: "i".into(),
        content_type: "application/json".into(),
        payload: br#"{"company":{"name":"Acme"}}"#.to_vec(),
        headers: vec![],
    };
    let out = run_stream(&graph, &resolver, RuntimeConfig::default(), vec![item])
        .await
        .unwrap();
    let items = out.get(&("pick".to_string(), "out".to_string())).unwrap();
    assert_eq!(items[0].payload, br#""Acme""#.to_vec());
}
