# Plugin Authoring Guide

Status: Draft. Owner: TL. How to build, sign, and package a WASI 0.3 plugin for Meltink.

## 1. What a plugin is

A WebAssembly **component** exporting either:
- `action` world (action nodes) — `describe` + `execute`, or
- `trigger` world (trigger nodes) — `describe` + `subscribe` + `on-webhook`.

WIT contract: `wit/meltink-engine.wit` (`draft-doc.md` §4). Target: `wasm32-wasip3`.

## 2. Prerequisites

```toml
# rust-toolchain.toml (pin per Spike D)
[toolchain]
channel = "stable"
targets = ["wasm32-wasip3"]
components = ["rustfmt", "clippy"]
```

Tools: `cargo-component` or `wit-bindgen`, `wasm-tools`.

## 3. Minimal action plugin (Rust)

```rust
// Cargo.toml
// [lib] crate-type = ["cdylib"]
// [dependencies] wit-bindgen = "..."

wit_bindgen::generate!({ path: "../../wit/meltink-engine.wit", world: "action-node" });

struct MyNode;

impl Guest for MyNode {
    fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/my-node".into(),
            version: "0.1.0".into(),
            display_name: "My Node".into(),
            config_schema_json: r#"{"type":"object","properties":{"greeting":{"type":"string"}}}"#.into(),
            input_ports: vec![port("in")],
            output_ports: vec![port("out"), port("error")],
            required_credentials: vec![],
            required_egress: vec![],
        }
    }

    async fn execute(meta: ExecutionMeta, config: Vec<u8>, input: StreamReader<Item>)
        -> Result<StreamProducer<Result<RoutedItem, NodeError>>, NodeError>
    {
        // read items from `input`, produce routed items on `"out"`
        todo!()
    }
}

export!(MyNode);
```

## 4. Rules

- `describe` must exactly match `docs/04-node-catalog.md`.
- `execute` returns items tagged with a declared `port`.
- Per-item failures go in the inner `result`, not the outer.
- Never hold raw credentials longer than needed; secrets arrive via `credentials.get-secret`.
- Declare every egress host in `required_egress`; undeclared hosts are rejected.
- No filesystem, no raw sockets; only imported host capabilities.

## 5. Build

```sh
cargo component build --release --target wasm32-wasip3
wasm-tools component wit target/wasm32-wasip3/release/my_node.wasm   # validate
wasm-tools validate --features component-model target/wasm32-wasip3/release/my_node.wasm
```

## 6. Package & pin

1. Place artifact under `plugins/node-my-node/node_my_node.wasm`.
2. Add to `meltink.toml` `[plugins]` with version.
3. Generate lock entry:
```sh
meltink plugin lock   # writes SHA-256 into meltink.lock
```
```toml
# meltink.lock
[[plugin]]
name = "core/my-node"
version = "0.1.0"
sha256 = "…"
```
4. `meltink serve` refuses mismatched digests; `meltink dev` warns and offers `--reinstall`.

## 7. Local dev loop

```sh
meltink dev --watch-plugins   # rebuild + reload on artifact change
meltink test tests/my-node.test.yaml
```

## 8. Testing

Add a fixture (`docs/10-testing-strategy.md`). Mock HTTP/clock/credentials via `meltink-test` host mocks.

## 9. QuickJS plugin note

`core/code-js` embeds QuickJS compiled to wasm. User JS runs **inside** that wasm sandbox — never host-evaluated. See `05-expression-language.md` for why host interpolation is JSONata, not JS.

## 10. Checklist before publishing

- [ ] `describe` matches catalog.
- [ ] Config JSON Schema validates sample configs.
- [ ] Ports declared; `"error"` handled.
- [ ] Egress declared; credentials minimal.
- [ ] Digest pinned in `meltink.lock`.
- [ ] Fixture added and green.
- [ ] License compatible (`docs/22-third-party-licensing.md`).
