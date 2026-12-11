//! Integration tests for parse + validate.
// Tests may use unwrap/expect/panic (docs/31-coding-guidelines.md section 3).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meltink_core::{Mode, Overflow, parse_workflow, validate, validate_all};

const EXAMPLE: &str = include_str!("../../../examples/stripe-onboarding.meltink.yaml");

fn allow() -> Vec<String> {
    vec!["api.clearbit.com".into(), "api.stripe.com".into()]
}

#[test]
fn parses_example_workflow() {
    let g = parse_workflow(EXAMPLE).expect("parse");
    assert_eq!(g.name, "Stripe Onboarding");
    assert_eq!(g.mode, Mode::Durable);
    assert_eq!(g.trigger.id, "on_checkout");
    assert_eq!(g.nodes.len(), 3);
    assert_eq!(g.nodes[0].id, "enrich_customer");
    // from: route_tier.enterprise -> port "enterprise"
    let edge = g
        .edges
        .iter()
        .find(|e| e.to == "log_enterprise")
        .expect("edge");
    assert_eq!(edge.from, "route_tier");
    assert_eq!(edge.port.as_deref(), Some("enterprise"));
    // per-node overflow overrides default for that edge
    assert_eq!(edge.overflow, Overflow::DropOldest);
}

#[test]
fn validates_example_workflow() {
    let g = parse_workflow(EXAMPLE).expect("parse");
    validate(&g, &allow()).expect("valid");
}

#[test]
fn detects_cycle() {
    let src = r#"
version: 1
name: cyc
mode: stream
trigger: { id: t, uses: core/webhook@0.1.0 }
nodes:
  - { id: a, uses: core/log@0.1.0, from: b }
  - { id: b, uses: core/log@0.1.0, from: a }
"#;
    let g = parse_workflow(src).expect("parse");
    let errs = validate_all(&g, &[]);
    assert!(
        errs.iter()
            .any(|e| matches!(e, meltink_core::CoreError::Cyclic)),
        "expected cyclic error, got {errs:?}"
    );
}

#[test]
fn detects_unknown_edge() {
    let src = r#"
version: 1
name: bad
mode: stream
trigger: { id: t, uses: core/webhook@0.1.0 }
nodes:
  - { id: a, uses: core/log@0.1.0, from: does_not_exist }
"#;
    let g = parse_workflow(src).expect("parse");
    let errs = validate_all(&g, &[]);
    assert!(
        errs.iter()
            .any(|e| matches!(e, meltink_core::CoreError::BadEdge { .. })),
        "expected bad edge, got {errs:?}"
    );
}

#[test]
fn detects_egress_denied() {
    let src = r#"
version: 1
name: egress
mode: stream
trigger: { id: t, uses: core/webhook@0.1.0 }
nodes:
  - id: a
    uses: core/http@0.1.0
    from: t
    egress: ["evil.example.com"]
    with: { method: GET, url: "https://evil.example.com" }
"#;
    let g = parse_workflow(src).expect("parse");
    let errs = validate_all(&g, &allow());
    assert!(
        errs.iter()
            .any(|e| matches!(e, meltink_core::CoreError::EgressDenied { .. })),
        "expected egress denied, got {errs:?}"
    );
}

#[test]
fn detects_bad_expression() {
    let src = r#"
version: 1
name: expr
mode: stream
trigger: { id: t, uses: core/webhook@0.1.0 }
nodes:
  - id: a
    uses: core/log@0.1.0
    from: t
    with: { level: info, message: "hi {{ $item.body.name" }
"#;
    let g = parse_workflow(src).expect("parse");
    let errs = validate_all(&g, &[]);
    assert!(
        errs.iter()
            .any(|e| matches!(e, meltink_core::CoreError::Expression { .. })),
        "expected expression error, got {errs:?}"
    );
}

#[test]
fn detects_unknown_binding() {
    let src = r#"
version: 1
name: expr2
mode: stream
trigger: { id: t, uses: core/webhook@0.1.0 }
nodes:
  - id: a
    uses: core/log@0.1.0
    from: t
    with: { level: info, message: "{{ $itemz.body }}" }
"#;
    let g = parse_workflow(src).expect("parse");
    let errs = validate_all(&g, &[]);
    assert!(
        errs.iter()
            .any(|e| matches!(e, meltink_core::CoreError::Expression { .. })),
        "expected unknown binding error, got {errs:?}"
    );
}

#[test]
fn rejects_missing_mode() {
    let src = r#"
version: 1
name: nomode
trigger: { id: t, uses: core/webhook@0.1.0 }
nodes: []
"#;
    assert!(
        parse_workflow(src).is_err(),
        "mode is required (fail closed)"
    );
}
