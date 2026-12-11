//! template / dedupe / filter / assert behavior through the scheduler.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr
)]

use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;
use meltink_scheduler::{DirResolver, PluginResolver, default_plugins_dir, run_stream};

fn have(uses: &str) -> bool {
    DirResolver {
        plugins_dir: default_plugins_dir(),
    }
    .resolve(uses)
    .is_some()
}
fn item(id: &str, body: &str) -> Item {
    Item {
        id: id.into(),
        idempotency_key: id.into(),
        content_type: "application/json".into(),
        payload: body.as_bytes().to_vec(),
        headers: vec![],
    }
}

#[tokio::test]
async fn dedupe_drops_repeats() {
    if !have("core/dedupe@0.1.0") {
        eprintln!("skip");
        return;
    }
    let wf = r#"
version: 1
name: dedup
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: d, uses: core/dedupe@0.1.0, from: start }
"#;
    let g = meltink_core::parse_workflow(wf).unwrap();
    let r = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let out = run_stream(
        &g,
        &r,
        RuntimeConfig::default(),
        vec![item("a", "{}"), item("a", "{}"), item("b", "{}")],
    )
    .await
    .unwrap();
    let n = out
        .get(&("d".to_string(), "out".to_string()))
        .map(Vec::len)
        .unwrap_or(0);
    assert_eq!(n, 2, "dedupe keeps a,b only");
}

#[tokio::test]
async fn filter_keeps_matching() {
    if !have("core/filter@0.1.0") {
        eprintln!("skip");
        return;
    }
    let wf = r#"
version: 1
name: filt
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: f, uses: core/filter@0.1.0, from: start, with: { when: "$item.body.n >= 10" } }
"#;
    let g = meltink_core::parse_workflow(wf).unwrap();
    let r = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let out = run_stream(
        &g,
        &r,
        RuntimeConfig::default(),
        vec![item("a", r#"{"n":5}"#), item("b", r#"{"n":20}"#)],
    )
    .await
    .unwrap();
    let n = out
        .get(&("f".to_string(), "out".to_string()))
        .map(Vec::len)
        .unwrap_or(0);
    assert_eq!(n, 1, "only n>=10 kept");
}

#[tokio::test]
async fn template_replaces_body() {
    if !have("core/template@0.1.0") {
        eprintln!("skip");
        return;
    }
    let wf = r#"
version: 1
name: tmpl
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: t, uses: core/template@0.1.0, from: start, with: { template: "hello world" } }
"#;
    let g = meltink_core::parse_workflow(wf).unwrap();
    let r = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let out = run_stream(&g, &r, RuntimeConfig::default(), vec![item("a", "{}")])
        .await
        .unwrap();
    let items = out.get(&("t".to_string(), "out".to_string())).unwrap();
    assert_eq!(items[0].payload, b"hello world".to_vec());
}

#[tokio::test]
async fn assert_fails_run_when_false() {
    if !have("core/assert@0.1.0") {
        eprintln!("skip");
        return;
    }
    let wf = r#"
version: 1
name: asrt
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: a, uses: core/assert@0.1.0, from: start, with: { when: "false" } }
"#;
    let g = meltink_core::parse_workflow(wf).unwrap();
    let r = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let err = run_stream(&g, &r, RuntimeConfig::default(), vec![item("a", "{}")])
        .await
        .unwrap_err();
    assert!(
        matches!(err, meltink_scheduler::SchedulerError::ItemFailed { .. }),
        "got {err:?}"
    );
}

#[tokio::test]
async fn set_overrides_content_type_and_body() {
    if !have("core/set@0.1.0") {
        eprintln!("skip");
        return;
    }
    let wf = r#"
version: 1
name: setn
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: s, uses: core/set@0.1.0, from: start, with: { content_type: "text/plain", body: "fixed" } }
"#;
    let g = meltink_core::parse_workflow(wf).unwrap();
    let r = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let out = run_stream(&g, &r, RuntimeConfig::default(), vec![item("a", "{}")])
        .await
        .unwrap();
    let items = out.get(&("s".to_string(), "out".to_string())).unwrap();
    assert_eq!(items[0].content_type, "text/plain");
    assert_eq!(items[0].payload, b"\"fixed\"".to_vec());
}

#[tokio::test]
async fn csv_splits_rows() {
    if !have("core/csv@0.1.0") {
        eprintln!("skip");
        return;
    }
    let wf = r#"
version: 1
name: csvn
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: c, uses: core/csv@0.1.0, from: start, with: {} }
"#;
    let g = meltink_core::parse_workflow(wf).unwrap();
    let r = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let mut it = item("a", "name,city\nAda,London\nGrace,NYC");
    it.content_type = "text/csv".into();
    let out = run_stream(&g, &r, RuntimeConfig::default(), vec![it])
        .await
        .unwrap();
    let items = out.get(&("c".to_string(), "out".to_string())).unwrap();
    assert_eq!(items.len(), 2, "two data rows");
    let row0: serde_json::Value = serde_json::from_slice(&items[0].payload).unwrap();
    assert_eq!(row0["name"], serde_json::json!("Ada"));
    assert_eq!(row0["city"], serde_json::json!("London"));
}

#[tokio::test]
async fn text_uppercases() {
    if !have("core/text@0.1.0") {
        eprintln!("skip");
        return;
    }
    let wf = r#"
version: 1
name: textn
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: t, uses: core/text@0.1.0, from: start, with: { op: upper } }
"#;
    let g = meltink_core::parse_workflow(wf).unwrap();
    let r = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let mut it = item("a", "hello");
    it.content_type = "text/plain".into();
    let out = run_stream(&g, &r, RuntimeConfig::default(), vec![it])
        .await
        .unwrap();
    let items = out.get(&("t".to_string(), "out".to_string())).unwrap();
    assert_eq!(items[0].payload, b"HELLO".to_vec());
}
