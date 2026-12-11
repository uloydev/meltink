#[cfg(test)]
mod tests {
    const SRC: &str = r#"version: 1
name: Stripe Onboarding
mode: durable # stream | durable

# trigger comment
trigger:
  id: on_checkout
  uses: core/webhook@0.1.0
  with:
    path: /hooks/stripe   # inline
    method: POST

nodes:
  - id: enrich_customer
    uses: core/http@0.1.0
    from: on_checkout
    with:
      method: GET
      url: 'https://api.clearbit.com/v2/people/find?email={{ $item.body.email }}'
"#;

    #[test]
    fn roundtrip_is_byte_identical() {
        use std::str::FromStr;
        let doc = yaml_edit::Document::from_str(SRC).expect("parse");
        assert_eq!(doc.to_string(), SRC, "no-op round-trip must be byte-identical");
    }
}

#[cfg(test)]
mod edit_tests {
    const SRC: &str = "nodes:\n  - id: enrich\n    with:\n      method: GET   # keep me\n";

    #[test]
    fn edit_changes_only_target_line() {
        use std::str::FromStr;
        let doc = yaml_edit::Document::from_str(SRC).unwrap();
        let root = doc.as_mapping().unwrap();
        let nodes = root.get_sequence("nodes").unwrap();
        let node0 = nodes.get(0).unwrap();
        let node0m = node0.as_mapping().unwrap();
        let with = node0m.get_mapping("with").unwrap();
        with.set("method", "POST");
        let out = doc.to_string();
        assert!(out.contains("method: POST"), "method updated: {out}");
        assert!(out.contains("# keep me"), "inline comment preserved: {out}");
        assert!(out.contains("id: enrich"), "sibling preserved: {out}");
    }
}
