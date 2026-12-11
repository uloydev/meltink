# MVP Scope & Cut Line

Status: Draft. Owner: PM + TL. This is the authoritative in/out list. If it is not here, it is out.

Legend: **IN** = committed, **LATER** = designed but not built, **OUT** = not planned.

## v0.1.0 — Core engine + CLI (target end of Week 5)

| Capability | Status | Notes |
| --- | --- | --- |
| Cargo workspace, crate skeleton | IN | `draft-doc.md` §8 |
| `meltink-core`: YAML CST parse, Graph IR, Kahn validator | IN | `saphyr` (spike-gated) |
| `{{ }}` interpolation (JSONata, host-side) | IN | `05-expression-language.md` |
| `meltink-runtime`: Wasmtime host, StoreLimits, epoch deadlines | IN | WASI 0.3 (spike A) |
| Post-DNS SSRF filter + egress allowlist | IN | `14-security-runbook.md` |
| AOT compile cache | IN | `.meltink/cache/` |
| `meltink-scheduler`: stream mode DAG runner | IN | per-edge overflow policy |
| Per-edge overflow policy (backpressure/drop/fail) | IN | |
| `node-log`, `node-switch`, `node-http`, `node-webhook` | IN | `04-node-catalog.md` |
| Launch node set: 25–30 built-ins (see `04-node-catalog.md`) | IN | ecosystem moat; 5 nodes is a demo |
| `node-webhook` HMAC verify + inbound dedup | IN | security-critical |
| `meltink-scripting`: JSONata engine | IN | |
| `meltink-test`: HTTP/clock/cred mocks | IN | |
| `meltink run`, `meltink test` CLI | IN | |
| `meltink.lock` digest pinning | IN | |
| Mid-stream error → failure semantics | IN | ADR-04 / §4 |
| `node-code-js` (QuickJS) | IN | wraps wasm QuickJS |
| Durable mode | OUT of v0.1 | Week 6+ |
| Studio / canvas | OUT of v0.1 | Week 8+ |

**v0.1 exit criteria:** 5-node workflow runs end-to-end via `meltink run`; 10 mocked tests in CI < 100 ms; a node that emits N items then errors is reported failed, not completed.

## v0.2.0 — Durability + Studio (target end of Week 13)

| Capability | Status | Notes |
| --- | --- | --- |
| `meltink-storage`: SQLite WAL backend + migrations | IN | `12-storage-backend-trait.md` |
| `mode: durable` checkpoint/dispatch/ack | IN | `13-durable-execution-semantics.md` |
| `deliveries` + `inbound_dedup` tables | IN | |
| `core/wait` (duration + WaitForWebhook) | IN | builtin node |
| `POST /api/resume/<token>` ingress | IN | `07-api-reference.md` |
| Maintenance jobs (timer/state/dedup GC) | IN | |
| Axum API + `notify` watcher + WS sync | IN | |
| WS token auth; localhost bind default | IN | |
| Svelte 5 + Svelte Flow shell (read-only render) | IN | |
| Live payload tap drawer | IN | |
| Manual trigger with pinned inputs | IN | |
| Single-node replay | IN | |
| CST write-back via `LogicPatch` (two-way editing) | **CONDITIONAL** | cut first if timeline slips |
| Node inspector + data pinning UI | **CONDITIONAL** | |
| Embedded `studio/dist` via `rust-embed` | IN | |
| Idle RAM < 30 MB | IN | `23-performance-budget.md` |

**v0.2 exit criteria:** edits sync bidirectionally < 15 ms (if two-way shipped); `kill -9` mid-workflow in durable mode resumes with zero lost items and no duplicate side effects (idempotency test).

## The cut line (if timeline is fixed)

Ship v0.2 **read-only Studio** (render + tap + replay) and defer to v0.3:

- CST two-way editing (`LogicPatch` write-back)
- Node inspector editing
- Data pinning UI

Rationale: read-only canvas + live tap already delivers the "see data flowing" job. Write-back is the riskiest sync surface and the easiest to defer.

## Designed but explicitly LATER

| Capability | Target |
| --- | --- |
| WASI 0.2 fallback loader | v0.4+ |
| Postgres backend | Phase 3 (v0.5+) |
| Control plane / stateless worker split | Phase 3 |
| Plugin registry / marketplace | post-v0.3 |
| Multi-tenant hosting | out of scope |
| Auth beyond bearer token | post-v0.2 |
| Exactly-once delivery | not planned (ADR-07) |

## Cross-cutting commitments for all versions

- Apache 2.0 license.
- Single static binary.
- Git-native split files (`.meltink.yaml` + `.layout.json`).
- Alias-only credentials; no raw secrets in guest.
- At-least-once + idempotency keys for durable mode.
