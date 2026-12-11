//! Durable execution: boundaries checkpointed, delivery recorded/acked.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr
)]

use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;
use meltink_scheduler::durable::{DurableOutcome, run_durable};
use meltink_scheduler::{DirResolver, PluginResolver, default_plugins_dir};
use meltink_storage::SqliteBackend;

fn built() -> bool {
    DirResolver {
        plugins_dir: default_plugins_dir(),
    }
    .resolve("core/log@0.1.0")
    .is_some()
}

const WF: &str = r#"
version: 1
name: dur
mode: durable
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: a, uses: core/log@0.1.0, from: start, with: { level: info, message: "a" } }
  - { id: b, uses: core/log@0.1.0, from: a, with: { level: info, message: "b" } }
"#;

#[tokio::test]
async fn durable_run_checkpoints_and_completes() {
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    let graph = meltink_core::parse_workflow(WF).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let mut backend = SqliteBackend::open_in_memory().unwrap();
    let item = Item {
        id: "i".into(),
        idempotency_key: "i".into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers: vec![],
    };
    let out = run_durable(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        &mut backend,
        "exec-1",
        vec![item],
    )
    .await
    .unwrap();
    assert_eq!(out, DurableOutcome::Completed { boundaries: 2 });
    // All deliveries acked => none pending.
    assert!(backend.pending_deliveries("exec-1").unwrap().is_empty());
}

#[tokio::test]
async fn durable_wait_parks_with_token() {
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    let wf = r#"
version: 1
name: durwait
mode: durable
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - id: w
    uses: core/wait@0.1.0
    from: start
    with: { webhook: {} }
"#;
    let graph = meltink_core::parse_workflow(wf).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let mut backend = SqliteBackend::open_in_memory().unwrap();
    let item = Item {
        id: "i".into(),
        idempotency_key: "i".into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers: vec![],
    };
    let out = run_durable(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        &mut backend,
        "exec-2",
        vec![item],
    )
    .await
    .unwrap();
    match out {
        DurableOutcome::Waiting { resume_token, .. } => {
            let token = resume_token.expect("webhook wait yields a token");
            assert_eq!(token.len(), 32, "128-bit hex token");
        }
        other => panic!("expected Waiting, got {other:?}"),
    }
}

#[tokio::test]
async fn resume_skips_completed_nodes() {
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    let graph = meltink_core::parse_workflow(WF).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let mut backend = SqliteBackend::open_in_memory().unwrap();
    let item = Item {
        id: "i".into(),
        idempotency_key: "i".into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers: vec![],
    };
    // First run completes and checkpoints both nodes.
    let first = run_durable(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        &mut backend,
        "exec-r",
        vec![item.clone()],
    )
    .await
    .unwrap();
    assert_eq!(first, DurableOutcome::Completed { boundaries: 2 });
    // Second run with the same execution id skips all completed boundaries.
    let second = run_durable(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        &mut backend,
        "exec-r",
        vec![item],
    )
    .await
    .unwrap();
    assert_eq!(second, DurableOutcome::Completed { boundaries: 0 });
}

#[tokio::test]
async fn parked_token_can_be_claimed_once() {
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    let wf = r#"
version: 1
name: durclaim
mode: durable
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: w, uses: core/wait@0.1.0, from: start, with: { webhook: {} } }
"#;
    let graph = meltink_core::parse_workflow(wf).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let mut backend = SqliteBackend::open_in_memory().unwrap();
    let item = Item {
        id: "i".into(),
        idempotency_key: "i".into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers: vec![],
    };
    let out = run_durable(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        &mut backend,
        "exec-c",
        vec![item],
    )
    .await
    .unwrap();
    let token = match out {
        DurableOutcome::Waiting { resume_token, .. } => resume_token.unwrap(),
        _ => panic!(),
    };
    assert!(matches!(
        backend.claim_resume(&token).unwrap(),
        meltink_storage::ResumeOutcome::Claimed(_)
    ));
    assert_eq!(
        backend.claim_resume(&token).unwrap(),
        meltink_storage::ResumeOutcome::AlreadyFired
    );
}

#[tokio::test]
async fn wait_continuation_completes_after_resume() {
    if !built() {
        eprintln!("skipping: node-log wasm not built");
        return;
    }
    let wf = r#"
version: 1
name: durcont
mode: durable
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - { id: a, uses: core/log@0.1.0, from: start, with: { level: info, message: "a" } }
  - { id: w, uses: core/wait@0.1.0, from: a, with: { webhook: {} } }
  - { id: b, uses: core/log@0.1.0, from: w, with: { level: info, message: "b" } }
"#;
    let graph = meltink_core::parse_workflow(wf).unwrap();
    let resolver = DirResolver {
        plugins_dir: default_plugins_dir(),
    };
    let mut backend = SqliteBackend::open_in_memory().unwrap();
    let item = Item {
        id: "i".into(),
        idempotency_key: "i".into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers: vec![],
    };

    // First run parks at the wait.
    let first = run_durable(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        &mut backend,
        "exec-cont",
        vec![item],
    )
    .await
    .unwrap();
    let token = match first {
        DurableOutcome::Waiting { resume_token, .. } => resume_token.unwrap(),
        _ => panic!("expected Waiting"),
    };

    // Claim the token, set the resume payload, re-run: it should continue to b.
    assert!(matches!(
        backend.claim_resume(&token).unwrap(),
        meltink_storage::ResumeOutcome::Claimed(_)
    ));
    backend
        .set_state(
            meltink_storage::StateScope::Execution,
            "exec-cont",
            "w",
            "resume_payload",
            br#"{"approved":true}"#,
            None,
        )
        .unwrap();
    let second = run_durable(
        &graph,
        &resolver,
        RuntimeConfig::default(),
        &mut backend,
        "exec-cont",
        Vec::new(),
    )
    .await
    .unwrap();
    assert_eq!(
        second,
        DurableOutcome::Completed { boundaries: 2 },
        "should run wait-continuation + b"
    );
}
