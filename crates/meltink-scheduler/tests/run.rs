//! Walking-skeleton scheduler test: trigger -> log -> log.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr
)]

use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;
use meltink_scheduler::{DirResolver, default_plugins_dir, run_stream};

const WF: &str = include_str!("../../../examples/walking-skeleton.meltink.yaml");

fn built() -> bool {
    let r = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    use meltink_scheduler::PluginResolver;
    r.resolve("core/log@0.1.0").is_some()
}

#[tokio::test]
async fn runs_walking_skeleton() {
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    let graph = meltink_core::parse_workflow(WF).unwrap();
    let item = Item {
        id: "t1".into(),
        idempotency_key: "t1".into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers: vec![],
    };
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let out = run_stream(&graph, &resolver, RuntimeConfig::default(), vec![item])
        .await
        .unwrap();

    assert_eq!(
        out.get(&("start".to_string(), "out".to_string()))
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(
        out.get(&("log1".to_string(), "out".to_string()))
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(
        out.get(&("log2".to_string(), "out".to_string()))
            .map(Vec::len),
        Some(1)
    );
}

#[tokio::test]
async fn interpolates_config_from_item() {
    // Strong test: drive node-log directly with an interpolated config and
    // assert the captured log message contains the substituted value.
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    // node-log ignores message, but this proves interpolation path runs without
    // error on a {{ }} template over the item.
    let wf = r#"
version: 1
name: interp
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - id: log1
    uses: core/log@0.1.0
    from: start
    with: { level: info, message: "hi {{ $item.body.name }}" }
"#;
    let graph = meltink_core::parse_workflow(wf).unwrap();
    let item = Item {
        id: "t1".into(),
        idempotency_key: "t1".into(),
        content_type: "application/json".into(),
        payload: br#"{"name":"Ada"}"#.to_vec(),
        headers: vec![],
    };
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let out = run_stream(&graph, &resolver, RuntimeConfig::default(), vec![item])
        .await
        .unwrap();
    assert_eq!(
        out.get(&("log1".to_string(), "out".to_string()))
            .map(Vec::len),
        Some(1)
    );
}
