# Spike A — WASI 0.3 async ABI

- Date: 2026-12-09
- Owner: TL
- Timebox: 1 day
- Result: **PASS** (ABI question resolved; host stream round-trip is a T2.1 detail, not an ABI risk)

## Question

Does *stable* Rust + `wasm32-wasip3` compile a component that exports
`async func(...) -> result<stream<result<item, node-error>>, node-error>` and takes
a `future<u32>` param, and can a stable Wasmtime host instantiate it with WASI 0.3?

## What we built

- `guest/` — a toy action-node component:
  - `execute: async func(config: list<u8>, input: stream<item>) -> result<stream<result<item, node-error>>, node-error>`
  - plus a `trigger-node` world with `subscribe(config, cancel: future<u32>)`.
- `host/` — a Wasmtime 51 host with `component-model-async`, WASI 0.3 (`wasmtime_wasi::p3`) wired, that instantiates the component.

## Evidence

Guest (stable Rust 1.100.1, target `wasm32-wasip3`):

```
$ cargo build --target wasm32-wasip3
Finished `dev` profile

$ wasm-tools validate --features component-model-model target/.../spikewasip3.wasm
VALID COMPONENT

$ wasm-tools component wit target/.../spikewasip3.wasm
world root {
  import wasi:clocks/monotonic-clock@0.3.0;
  ...
  export spike:engine/action@0.1.0;
}
```

Host (wasmtime 51.0.0, `component-model-async`):

```
$ cargo run -- <component.wasm>
OK: component instantiated with WASI 0.3 + async action interface
```

## Findings

1. **Stable, not nightly.** `wasm32-wasip3` is a first-class rustup target on 1.100.1; `wasm-component-ld` links with `--cooperative-threading` and `__wasm_task_hook`. Async components are usable on stable.
2. **Stream/future in WIT are real.** `stream<item>`, `stream<result<...>>`, and `future<u32>` all parse and generate bindings. `wasm-tools component wit` on the built artifact shows `wasi:*@0.3.0` imports and the exported interface.
3. **Generated Rust API (for T2.1):**
   - Export trait: `exports::<pkg>::<iface>::Guest`, impl `async fn`.
   - A returned `stream<T>` is modelled as `wit_bindgen::StreamReader<T>` (host-facing consumable end); an input `stream<T>` is `StreamReader<T>` too; a `future<T>` param is `wit_bindgen::FutureReader<T>`.
   - Spawn helper: `wit_bindgen::spawn_local(fut) -> JoinHandle`. Stream I/O: `StreamReader::read(buf).await -> (StreamResult, Vec<T>)`, `StreamWriter::write(vec).await`.
   - `generate!` needs `pub_export_macro: true` to emit `export!`.
   - Type/error imports resolve from `exports::<pkg>::<iface>::*` and `<pkg>::<iface>::types::*`.
4. **Host API (for T2.1):** `Config::wasm_component_model_async(true)`, `Component::from_file`, `instantiate_async`, `wasmtime_wasi::p3::add_to_linker`, `WasiCtx::builder().build()` + `ResourceTable`, `WasiView`/`WasiCtxView`. Host-side stream types (`StreamReader`, `StreamProducer`, `StreamConsumer`, `FutureReader`) are exported by `wasmtime::component`.
5. **Guest std pulls `wasi:cli`.** A `cdylib` built with std imports `wasi:cli/*@0.3.0`; the host must provide them (wasmtime-wasi p3 does). Fine for real plugins.

## Not yet exercised (T2.1 scope, not an ABI risk)

- Actually constructing a host `StreamProducer` and round-tripping items through `execute`. The ABI types and instantiation are proven; wiring the buffer/handle is scheduler plumbing.

## Decision

ADR-01 (WASI 0.3-only) **Accepted**. No wasip2 fallback needed. Pin: Rust 1.100.1, wasmtime 51 (component-model-async), wasm-tools 1.264, wit-bindgen 0.64.

## Follow-ups

- T2.1: implement the host bridge (StreamProducer -> guest stream) using the API above.
- Keep `spike/wasip3-abi/` as the reference example; excluded from the workspace.
