//! Error semantics: dead-letter to "error", fail-closed without an error edge.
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
    .resolve("core/switch@0.1.0")
    .is_some()
}

fn item(id: &str) -> Item {
    Item {
        id: id.into(),
        idempotency_key: id.into(),
        content_type: "application/json".into(),
        payload: b"{\"body\":{}}".to_vec(),
        headers: vec![],
    }
}

// switch with no matching case emits a per-item error.
const NO_MATCH_NO_ERR_EDGE: &str = r#"
version: 1
name: nomatch
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - id: sw
    uses: core/switch@0.1.0
    from: start
    with:
      cases:
        - { name: yes, when: "false" }
"#;

const NO_MATCH_WITH_ERR_EDGE: &str = r#"
version: 1
name: nomatch2
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - id: sw
    uses: core/switch@0.1.0
    from: start
    with:
      cases:
        - { name: yes, when: "false" }
  - id: sink
    uses: core/log@0.1.0
    from: sw.error
    with: { level: error, message: "caught" }
"#;

#[tokio::test]
async fn no_error_edge_fails_closed() {
    if !built() {
        eprintln!("skipping: node-switch wasm not built");
        return;
    }
    let graph = meltink_core::parse_workflow(NO_MATCH_NO_ERR_EDGE).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let err = run_stream(&graph, &resolver, RuntimeConfig::default(), vec![item("1")])
        .await
        .unwrap_err();
    assert!(
        matches!(err, meltink_scheduler::SchedulerError::ItemFailed { .. }),
        "got {err:?}"
    );
}

#[tokio::test]
async fn error_edge_dead_letters() {
    if !built() {
        eprintln!("skipping: node-switch wasm not built");
        return;
    }
    let graph = meltink_core::parse_workflow(NO_MATCH_WITH_ERR_EDGE).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let out = run_stream(&graph, &resolver, RuntimeConfig::default(), vec![item("1")])
        .await
        .unwrap();
    let err_items = out
        .get(&("sw".to_string(), "error".to_string()))
        .map(Vec::len)
        .unwrap_or(0);
    assert_eq!(err_items, 1, "expected one dead-lettered item, out={out:?}");
    let sink = out
        .get(&("sink".to_string(), "out".to_string()))
        .map(Vec::len)
        .unwrap_or(0);
    assert_eq!(sink, 1, "error edge should carry the dead letter to sink");
}
