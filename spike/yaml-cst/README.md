# Spike B — YAML CST round-trip

- Date: 2026-12-09
- Owner: TL
- Timebox: 1 day
- Result: **PASS** — but with `yaml-edit`, not `saphyr`.

## Question

Can we parse `.meltink.yaml`, edit one node field, and serialize with comments and
key order preserved, byte-identical on a no-op edit?

## Finding: saphyr cannot do it

`saphyr` 0.4.1 has an `annotated` module but **no comment preservation and no
emitter for it**; `YamlEmitter` drops comments. Using saphyr would violate ADR-02.

## What we used: `yaml-edit` 0.3.6

`yaml-edit` is a lossless (rowan-based CST) YAML 1.2 parser/editor. Apache-2.0,
rust 1.70+. It preserves comments, inline comments, and ordering, and supports
in-place edits by path.

## Evidence

`cargo test` in `spike/yaml-cst/`:

```
test tests::roundtrip_is_byte_identical ... ok
test edit_tests::edit_changes_only_target_line ... ok
test result: ok. 2 passed
```

- No-op round-trip is **byte-identical** on a workflow with block and inline
  comments.
- Editing `nodes[0].with.method` to `POST` changes only that line; the inline
  comment (`# keep me`), sibling keys, and structure survive.

API used:

```rust
use std::str::FromStr;
let doc = yaml_edit::Document::from_str(src)?;   // lossless CST
let root = doc.as_mapping().unwrap();
let nodes = root.get_sequence("nodes").unwrap();
let node0 = nodes.get(0).unwrap().as_mapping().unwrap();
node0.get_mapping("with").unwrap().set("method", "POST");
assert_eq!(doc.to_string(), expected);
```

## Decision

ADR-02 **Accepted**, amended: use **`yaml-edit`**, not `saphyr`. This supersedes
the "saphyr CST" wording in ADR-02 and `draft-doc.md`/`31` where it names saphyr.

## Follow-ups

- T1.2/T1.3: build the GraphIR compiler on `yaml-edit`'s CST.
- T10.1: `LogicPatch` application uses `Document::set` / mapping ops; atomic write via temp+rename.
- Watch `yaml-edit` maturity (0.3.x); pin the version; it is the single point of CST risk.
