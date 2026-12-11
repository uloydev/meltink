//! Expression engine integration tests.
// Tests may use unwrap/expect/panic (docs/31-coding-guidelines.md section 3).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meltink_scripting::{Bindings, eval, interpolate, interpolate_value};
use serde_json::json;

fn b() -> Bindings {
    Bindings {
        item: json!({ "body": { "company": { "name": "Acme", "employees": 1200 }, "email": "cto@acme.com" } }),
        exec: json!({ "execution-id": "e1", "node-id": "n1" }),
        state: json!({}),
    }
}

#[test]
fn comparison_returns_bool() {
    assert_eq!(
        eval("$item.body.company.employees >= 500", &b()).unwrap(),
        json!(true)
    );
}

#[test]
fn path_returns_value() {
    assert_eq!(
        eval("$item.body.company.name", &b()).unwrap(),
        json!("Acme")
    );
}

#[test]
fn whole_template_preserves_type() {
    assert_eq!(
        interpolate("{{ $item.body.company.employees }}", &b()).unwrap(),
        json!(1200)
    );
}

#[test]
fn mixed_template_coerces_to_string() {
    assert_eq!(
        interpolate("Signup: {{ $item.body.company.name }}", &b()).unwrap(),
        json!("Signup: Acme")
    );
}

#[test]
fn literal_passthrough() {
    assert_eq!(
        interpolate("no expressions here", &b()).unwrap(),
        json!("no expressions here")
    );
}

#[test]
fn interpolates_nested_config() {
    let cfg = json!({
        "url": "https://x/{{ $item.body.email }}",
        "n": "{{ $item.body.company.employees }}",
        "nested": { "list": ["a", "{{ $item.body.company.name }}"] }
    });
    let out = interpolate_value(&cfg, &b()).unwrap();
    assert_eq!(out["url"], json!("https://x/cto@acme.com"));
    assert_eq!(out["n"], json!(1200));
    assert_eq!(out["nested"]["list"][1], json!("Acme"));
}

#[test]
fn parse_error_surfaces() {
    assert!(eval("$item.body.company.employees >=", &b()).is_err());
}
