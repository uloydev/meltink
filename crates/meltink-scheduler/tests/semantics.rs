//! Merge/zip join semantics, overflow policies, and cancellation.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;
use meltink_scheduler::{
    DirResolver, PluginResolver, default_plugins_dir, run_stream, run_stream_with_cancel,
};

fn built() -> bool {
    DirResolver {
        plugins_dir: default_plugins_dir(),
    }
    .resolve("core/log@0.1.0")
    .is_some()
}

fn item(id: &str) -> Item {
    Item {
        id: id.into(),
        idempotency_key: id.into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers: vec![],
    }
}

const ZIP_WF: &str = r#"
version: 1
name: zip
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - id: a
    uses: core/log@0.1.0
    from: start
    with: { level: info, message: "a" }
  - id: b
    uses: core/log@0.1.0
    from: start
    with: { level: info, message: "b" }
  - id: zipped
    uses: core/log@0.1.0
    from: [a, b]
    join: zip
    with: { level: info, message: "z" }
"#;

#[tokio::test]
async fn zip_pairs_ports() {
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    let graph = meltink_core::parse_workflow(ZIP_WF).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let out = run_stream(&graph, &resolver, RuntimeConfig::default(), vec![item("1")])
        .await
        .unwrap();
    // one item on each of a/b -> zip yields 2 (one pair of 2 items)
    let zipped = out
        .get(&("zipped".to_string(), "out".to_string()))
        .map(Vec::len)
        .unwrap_or(0);
    assert_eq!(zipped, 2, "zip of 1+1 should yield 2 items");
}

#[tokio::test]
async fn drop_newest_overflow_caps_items() {
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    // default_buffer_size=1, send 3 items -> drop-newest keeps 1.
    let wf = r#"
version: 1
name: overflow
mode: stream
settings: { default_buffer_size: 1, default_overflow: drop-newest }
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - id: sink
    uses: core/log@0.1.0
    from: start
    overflow: drop-newest
    with: { level: info, message: "s" }
"#;
    let graph = meltink_core::parse_workflow(wf).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let out = run_stream(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        vec![item("1"), item("2"), item("3")],
    )
    .await
    .unwrap();
    let sink = out
        .get(&("sink".to_string(), "out".to_string()))
        .map(Vec::len)
        .unwrap_or(0);
    assert_eq!(sink, 1, "drop-newest with cap 1 keeps 1 item");
}

#[tokio::test]
async fn fail_overflow_errors() {
    let wf = r#"
version: 1
name: failov
mode: stream
settings: { default_buffer_size: 1, default_overflow: fail }
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - id: sink
    uses: core/log@0.1.0
    from: start
    overflow: fail
    with: { level: info, message: "s" }
"#;
    let graph = meltink_core::parse_workflow(wf).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let err = run_stream(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        vec![item("1"), item("2")],
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err, meltink_scheduler::SchedulerError::Overflow { .. }),
        "got {err:?}"
    );
}

#[tokio::test]
async fn cancellation_stops_run() {
    let graph = meltink_core::parse_workflow(ZIP_WF).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let cancel = Arc::new(AtomicBool::new(true)); // pre-cancelled
    let err = run_stream_with_cancel(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        vec![item("1")],
        Some(cancel),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err, meltink_scheduler::SchedulerError::Cancelled),
        "got {err:?}"
    );
    let _ = Ordering::SeqCst;
}
