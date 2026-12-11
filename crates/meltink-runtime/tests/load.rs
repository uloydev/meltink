//! Runtime integration tests: load the `node-log` component and call `describe`.
// Tests may use unwrap/expect/panic (docs/31-coding-guidelines.md section 3).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr
)]

use std::path::PathBuf;

use meltink_runtime::Runtime;
use meltink_runtime::host::RuntimeConfig;

fn node_log_wasm() -> Option<PathBuf> {
    // Built by `cargo build --target wasm32-wasip3 -p node-log` (see AGENTS.md).
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/node-log/target/wasm32-wasip3/debug/node_log.wasm");
    p.exists().then_some(p)
}

#[tokio::test]
async fn loads_component_and_describes() {
    let Some(path) = node_log_wasm() else {
        eprintln!("skipping: node-log wasm not built");
        return;
    };

    let runtime = Runtime::new(RuntimeConfig::default()).expect("runtime");
    let component = runtime.load_component(&path).expect("load");
    let mut instance = runtime.instantiate(&component).await.expect("instantiate");

    let spec = instance.describe().await.expect("describe");
    assert_eq!(spec.id, "core/log");
    assert_eq!(spec.output_ports.len(), 2);
    assert!(spec.output_ports.iter().any(|p| p.name == "out"));
    assert!(spec.output_ports.iter().any(|p| p.name == "error"));
}
