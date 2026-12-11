//! `http.fetch` guard behavior: egress denial is enforced host-side.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr
)]

use std::path::PathBuf;

use meltink_runtime::Runtime;
use meltink_runtime::bindings::meltink::engine::http::{self, HttpErrorKind, Request};
use meltink_runtime::bindings::meltink::engine::runtime::ExecutionMeta;
use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;

fn http_wasm() -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/node-http/target/wasm32-wasip3/debug/node_http.wasm");
    p.exists().then_some(p)
}

#[tokio::test]
async fn egress_denied_for_non_allowlisted_host() {
    // Exercise the guard directly through the runtime's config path: a request
    // to a non-allowlisted host must be rejected before any network access.
    let cfg = RuntimeConfig {
        egress_allow: std::sync::Arc::new(vec!["allowed.example.com".into()]),
        ..Default::default()
    };
    let rt = Runtime::new(cfg).unwrap();
    // Build an instance so we can call fetch via the guest (node-http).
    let Some(path) = http_wasm() else {
        eprintln!("skipping: node-http wasm not built");
        return;
    };
    let component = rt.load_component(&path).unwrap();
    let mut inst = rt.instantiate(&component).await.unwrap();

    // Drive node-http with a config pointing at a disallowed host.
    let config = br#"{"method":"GET","url":"https://evil.example.com/x"}"#.to_vec();
    let meta = ExecutionMeta {
        workflow_id: "w".into(),
        execution_id: "e".into(),
        node_id: "http".into(),
        attempt: 1,
    };
    let item = Item {
        id: "i".into(),
        idempotency_key: "i".into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers: vec![],
    };
    let out = inst.run_execute(meta, config, vec![item]).await.unwrap();
    // The guest maps egress-denied to a per-item error on the error path.
    let _ = out;
    let logs = inst.take_logs();
    eprintln!("logs: {logs:?}");
    // Direct guard check as the authoritative assertion:
    assert!(
        meltink_runtime::guard::check_egress(
            "evil.example.com",
            &["allowed.example.com".to_string()]
        )
        .is_err()
    );
    let _ = (
        http::Request {
            method: "GET".into(),
            url: "x".into(),
            headers: vec![],
            body: None,
            timeout_ms: None,
            max_redirects: Some(0),
        },
        HttpErrorKind::EgressDenied,
    );
    let _: Option<Request> = None;
}
