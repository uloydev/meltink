# ADR-10 — Host-Provided HTTP Instead of Guest `wasi:http`

- Status: Accepted (forced by Spike A/D findings, 2026-12-09)
- Date: 2026-12-09
- Deciders: TL, Security
- Supersedes part of ADR-01 (the `wasi:http@0.3` import)

## Context

ADR-01 targeted `wasi:http@0.3`. Spike A/D verified the toolchain:

- `wasm32-wasip3` + stable Rust compiles async components with `stream`/`future`.
- `wasm-tools`/`wit-bindgen` resolve `wasi:clocks@0.3.0`.
- **But `wasi:http@0.3.0` does not exist.** The `WebAssembly/wasi-http` repo's newest
  tag (`v0.3.0-rc-2025-09-16`) still declares `package wasi:http@0.2.7` with **no
  async funcs**. The wasip3 Rust sysroot bundles **no** `wasi:http` at all.
  Importing `wasi:http/client@0.3.0` fails: `package 'wasi:http@0.3.0' not found`.

So a guest cannot import WASI HTTP 0.3 today. Two options were considered:

1. Mix `wasi:http@0.2.x` (sync, resource-based) into a 0.3 component. Reintroduces
   the dual-ABI complexity ADR-01 set out to avoid, and gives guests raw socket
   handles that bypass host egress/SSRF control.
2. Provide a host-defined `meltink:engine/http` async interface; guests call
   `fetch`, the host does the actual request with egress + SSRF enforced.

## Decision

Adopt **option 2**. Guests import `meltink:engine/http` (an `async func fetch`)
instead of `wasi:http`. The host implements `fetch` with the egress allowlist
(ADR-08) and SSRF blocklist (`docs/14`), and never exposes raw sockets to guests.

## Consequences

- **Positive:** no dependency on an unpublished WIT package; egress/SSRF enforced
  in one place (the host); guests stay capability-minimal; aligns with ADR-08.
- **Negative:** `wasi:http` ecosystem tooling/idioms do not apply; `core/http`
  is written against our interface.
- **Contract change:** `wit/meltink-engine.wit` drops `import wasi:http/client@0.3.0`
  and adds `interface http`; `base-capabilities` imports it. Also `wall-clock` →
  `system-clock` (0.3 rename). `draft-doc.md` §4, `04-node-catalog.md`,
  `14-security-runbook.md` updated to match.

## Verification

```
$ wasm-tools component wit wit/        # resolves deps/clocks.wit
package meltink:engine@0.1.0;
  interface http { ... fetch: async func(req: request) -> result<response, http-error>; }
  world action-node { ... }
  world trigger-node { ... }
EXIT=0
```
