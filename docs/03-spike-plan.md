# Spike Plan (Week 0 Go/No-Go Gate)

Status: Draft. Owner: TL. **No MVP code merges until each spike passes or its ADR is revised.**

Each spike is a throwaway proof-of-concept with a written report (template below). Timebox: 1–3 days each, run in parallel where possible.

## Spike A — WASI 0.3 async ABI

**Question.** Does *stable* Rust (not nightly) + the chosen Wasmtime (46+) compile and host a component that:
- exports `async func(meta, config, input: stream<item>) -> result<stream<result<routed-item, node-error>>, node-error>`;
- accepts a `future<u32>` cancel param on a trigger export;
- imports and calls `wasi:http/client@0.3.0`?

**Pass criteria.**
- A toy component takes a stream in, yields tagged `routed-item`s out, honors the cancel future, and performs a mocked `wasi:http` call.
- Host side bridges Tokio channels to `StreamProducer`/`StreamReader` with backpressure.
- Epoch interruption traps an infinite loop.

**Evidence.** Repo `spike/wasip3-abi/` with `rust-toolchain.toml`, component source, host harness, and a README showing the exact commands + output.

**On fail.** Reopen ADR-01. Un-defer the wasip2 poll-shim path. Extend timeline. Record decision in `24-adr-process.md`.

## Spike B — YAML CST round-trip

**Question.** Can `saphyr` parse `.meltink.yaml`, edit one node field by node id, and serialize with comments and key order preserved — byte-identical on a no-op edit?

**Pass criteria.**
- No-op round-trip is byte-identical on the full example workflow.
- A `set_node_field` op changes exactly the intended span; comments elsewhere intact.
- Handles the `switch` cases map and quoted JSONata strings.

**Evidence.** `spike/yaml-cst/` with fixtures (input, expected output, diff) and a property test that round-trips 100 generated workflows.

**On fail.** Options: (a) minimal custom YAML writer for the known schema; (b) accept comment loss with a UI warning; (c) restrict write-back to layout only. Reopen ADR-02.

## Spike C — Svelte Flow on Svelte 5

**Question.** Does `@xyflow/svelte` ship a runes-native Svelte 5 release that renders a 20-node graph with custom node components and live edge/status updates?

**Pass criteria.**
- Canvas renders a GraphIR + layout sidecar.
- Drag persists node positions; a `node_status` event recolors nodes live.
- Custom node component shows a port badge and a status dot.

**Evidence.** `spike/studio/` with `package.json`, the canvas component, and a screenshot.

**On fail.** Reopen ADR-05: evaluate React Flow (React island) or pin Svelte 4.

## Spike D — Toolchain pin

**Question.** Which exact versions of `wasm32-wasip3` target, `wit-bindgen`, `wasm-tools`, and Wasmtime interoperate?

**Pass criteria.**
- CI builds a wasip3 plugin and loads it in the host binary.
- `rust-toolchain.toml` pins channel + target; reproducible build.

**Evidence.** `.github/workflows/spike.yml` green on the pinned toolchain; `rust-toolchain.toml` committed.

**On fail.** Narrow ADR-01 scope (e.g., wasip3 for Rust plugins only), adjust timeline.

## Spike report template

```md
# Spike <A|B|C|D> — <title>

- Date:
- Owner:
- Timebox: <days>
- Result: PASS | FAIL | PARTIAL

## Question
<restate>

## What we built
<link to spike/<dir>, key files>

## Evidence
<commands + output, screenshots, CI link>

## Findings
<what worked, what did not, surprises>

## Decision
<ADR confirmed / ADR revised / blocked — link ADR entry>

## Follow-ups
<items that become Week 1+ tasks>
```

## Gate checklist (copy into the kickoff issue)

- [ ] Spike A report: PASS or ADR-01 revised.
- [ ] Spike B report: PASS or ADR-02 revised.
- [ ] Spike C report: PASS or ADR-05 revised.
- [ ] Spike D report: PASS; `rust-toolchain.toml` committed.
- [ ] ADR log updated with outcomes.
