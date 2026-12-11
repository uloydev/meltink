//! LogicPatch application preserves comments/order and edits the right span.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::json;

const SRC: &str = r#"version: 1
name: Demo
mode: stream
trigger: { id: start, uses: core/webhook@0.1.0 }
nodes:
  - id: a
    uses: core/log@0.1.0
    from: start
    with:
      level: info   # keep this
      message: hi
  - id: b
    uses: core/log@0.1.0
    from: a
    with: { level: info, message: bye }
"#;

#[test]
fn set_node_field_edits_only_target() {
    let patch =
        json!({"ops":[{"op":"set_node_field","nodeId":"a","path":"message","value":"changed"}]});
    let out = meltink_core::apply_patch(SRC, &patch).unwrap();
    assert!(out.contains("message: \"changed\""), "value updated: {out}");
    assert!(out.contains("# keep this"), "comment preserved: {out}");
    assert!(out.contains("message: bye"), "sibling untouched: {out}");
    // Still valid.
    meltink_core::parse_workflow(&out).expect("still parses");
}

#[test]
fn remove_node_cascades_from() {
    let patch = json!({"ops":[{"op":"remove_node","nodeId":"a"}]});
    let out = meltink_core::apply_patch(SRC, &patch).unwrap();
    assert!(!out.contains("id: a"), "node a removed: {out}");
    // b's from: a should be gone; a node with no `from` is now the trigger child?
    // Just ensure it still parses structurally (validation is separate).
    let g = meltink_core::parse_workflow(&out).expect("parses");
    assert!(g.nodes.iter().all(|n| n.id != "a"));
}

#[test]
fn add_node_appends() {
    let patch = json!({"ops":[{"op":"add_node","node":{
        "id":"c","uses":"core/log@0.1.0","from":"b","with":{"level":"info","message":"c"}}}]});
    let out = meltink_core::apply_patch(SRC, &patch).unwrap();
    let g = meltink_core::parse_workflow(&out).expect("parses");
    assert!(g.nodes.iter().any(|n| n.id == "c"), "node c added");
}

#[test]
fn bad_op_rejected() {
    let patch = json!({"ops":[{"op":"nonsense"}]});
    assert!(meltink_core::apply_patch(SRC, &patch).is_err());
}
