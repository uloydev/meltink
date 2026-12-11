# Implementation Plan (v0.1 → v0.2)

Status: Draft. Owner: TL. Normative companions: `draft-doc.md`, `02-mvp-scope.md`, `03-spike-plan.md`, `13-durable-execution-semantics.md`, `PROOF.md`.

This is the build plan: ordered tasks, dependencies, acceptance checks, and gates. If a task is not here, it is not in scope (see `02-mvp-scope.md`).

> **Task tracking:** `33-task-backlog.md` is the live tracker (status per task, same IDs). Update it when a task changes state.

## 0. Guiding decisions

1. **Walking skeleton first.** End of Week 2, one node (`core/log`) must run through the *entire* stack (`meltink run workflow.meltink.yaml`). Then widen. Layer-by-layer without a working end-to-end path hides integration risk.
2. **Spike gate is real.** No MVP code merges before §1 passes or the ADR is superseded.
3. **Vertical slices per node.** Each node ships: WIT impl → config schema → fixture → egress/cred declaration → `meltink.lock` pin. No half-nodes.
4. **Contracts frozen before consumers.** WIT (`wit/`), GraphIR (`06`), storage schema (`draft-doc.md` §5) frozen at their milestone gate.
5. **Proofs are tasks, not afterthoughts.** `PROOF.md` scripts are built alongside the feature they prove.
6. **Demand test runs in parallel** with Week 0–3 (`28-gtm-and-positioning.md` §6). Code and validation proceed together.

## 1. Week 0 — Spike Gate (blocks all code)

Parallelizable. Timebox each 1–3 days. Reports per `03-spike-plan.md`.

| ID | Task | Deliverable | Pass check |
| --- | --- | --- | --- |
| S0.1 | Repo scaffold | `Cargo.toml` workspace, `crates/`, `plugins/`, `studio/`, `wit/`, `rust-toolchain.toml`, `LICENSE`, CI stub | `cargo build --workspace` (empty crates) green |
| S0.2 | Spike A — WASI 0.3 ABI | `spike/wasip3-abi/` toy component + host harness | stream in/out, `future<u32>` cancel, mocked `wasi:http`, epoch trap |
| S0.3 | Spike B — YAML CST | `spike/yaml-cst/` with `saphyr` round-trip | no-op byte-identical; field edit isolated |
| S0.4 | Spike C — Svelte Flow | `spike/studio/` canvas demo | 20 nodes render, drag persists, live recolor |
| S0.5 | Spike D — toolchain pin | `rust-toolchain.toml` + `spike/` CI job | wasip3 plugin builds + loads in host |
| S0.6 | WIT v0 freeze | `wit/meltink-engine.wit` final for MVP | `wasm-tools component wit` validates |
| S0.7 | Demand test kickoff | landing + demo script + 20-outreach list | ≥3 design partners by end of Week 3 |
| S0.8 | Coding guidelines + lint tooling | `docs/31-coding-guidelines.md`, `docs/32-studio-guidelines.md`, `rustfmt.toml`, `clippy.toml`, `deny.toml`, `.editorconfig`, `.github/workflows/lint.yml`; `11` §5 points to 31/32 | lint CI green on scaffold; bad-PR gates trip |

**Gate G0:** S0.2–S0.5 PASS or ADRs superseded; S0.6 frozen; **S0.8 merged (lint CI green)**; `draft-doc.md` ADRs migrated to `docs/adr/` and marked Accepted.

## 2. Phase 1 — v0.1 core engine (Weeks 1–5)

### Milestone M1 — Foundation (Week 1)

| ID | Task | Crate | Depends | Acceptance |
| --- | --- | --- | --- | --- |
| T1.1 | Workspace + crate skeletons + strict dep rules | workspace | S0.1 | `cargo tree` respects `draft-doc.md` §8; no cycles |
| T1.2 | `meltink-core`: `.meltink.yaml` → CST via `saphyr` | core | S0.3 | parses example; preserves comments |
| T1.3 | GraphIR compile (nodes/edges/from-list/join) | core | T1.2 | produces `GraphIR` per `06` §1 |
| T1.4 | Kahn acyclicity + invariants (reachability, port existence, join rules) | core | T1.3 | unit tests for each invariant; fuzz target stub |
| T1.5 | Expression binding validation (parse + `$header`/binding existence) | core+scripting | T1.3 | bad expr → load error with line/col |
| T1.6 | Egress policy validation (node ⊆ project allowlist) | core | T1.3 | undeclared host → validation error |
| T1.7 | `meltink validate` CLI | cli | T1.4 | exit 3 on invalid, prints line/col |

**Gate M1:** `meltink validate` passes on example, fails correctly on broken fixtures; GraphIR schema matches `06`.

### Milestone M2 — Runtime + walking skeleton (Week 2)

| ID | Task | Crate | Depends | Acceptance |
| --- | --- | --- | --- | --- |
| T2.1 | `meltink-runtime`: Wasmtime engine, `bindgen!` for `action-node` | runtime | S0.2, S0.6 | loads a component, calls `describe` |
| T2.2 | `StoreLimits` (64MB default, per-node override) + `max_total_memory_bytes` admission | runtime | T2.1 | OOM test trips limit |
| T2.3 | Epoch interruption (10ms ticker, per-call deadline) | runtime | T2.1 | infinite-loop component traps within budget |
| T2.4 | AOT cache (`.meltink/cache/`) | runtime | T2.1 | second load < 5ms |
| T2.5 | SSRF guard (post-DNS, full blocklist incl. IPv4-mapped) | runtime | T2.1 | `ssrf` test green |
| T2.6 | Egress allowlist enforcement (pre-DNS) | runtime | T2.5 | non-allowlisted rejected |
| T2.7 | `wasi:http` host hook (pinned IP, no redirects default) | runtime | T2.5 | redirect disabled; hop revalidation when enabled |
| T2.8 | `core/log` plugin (WIT action) | plugins | T2.1 | passes-through, logs via `runtime.log` |
| T2.9 | `core/switch` plugin (ordered cases, per-item JSONata, no-match→error) | plugins | T2.8 | matches `04`; reserved-name validation |
| T2.10 | Scheduler skeleton: linear DAG, one bounded channel/node | scheduler | T2.1 | runs `log` chain |
| T2.11 | **Walking skeleton**: `meltink run` trigger→log→log | cli | T2.10, T1.7 | end-to-end, prints execution id |

**Gate M2 (critical):** `meltink run examples/walking-skeleton.meltink.yaml` executes a 2-node chain end-to-end. This is the integration truth test.

### Milestone M3 — Streaming breadth + scripting (Week 3)

| ID | Task | Crate | Depends | Acceptance |
| --- | --- | --- | --- | --- |
| T3.1 | `meltink-scripting`: JSONata engine + bindings (`$item`, `$exec`, `$state`, `$header`) | scripting | T1.5 | `05` examples eval correctly |
| T3.2 | Dispatch-time interpolation (whole-string vs substring, native type) | scheduler | T3.1 | type-preservation tests |
| T3.3 | `core/http` (interpolation, egress on post-interp host, `Idempotency-Key` on mutating) | plugins | T2.7, T3.2 | `04` errors mapped; header forwarded |
| T3.4 | `core/webhook` trigger (host-side HMAC + dedup) | plugins+cli | T2.1 | bad HMAC→401; replay→no new run |
| T3.5 | `core/code-js` (QuickJS wasm, 256MB store) | plugins | T2.2 | JS in sandbox; no net/fs |
| T3.6 | Per-edge overflow policy (`backpressure`/`drop-*`/`fail`) + fan-out `Arc<Item>` | scheduler | T2.10 | lossy branch never stalls fast branch |
| T3.7 | Multi-input merge/zip (`from: [..]`, `join`) | scheduler | T3.6 | zip pairs FIFO; merge arrival-order |
| T3.8 | Cancellation + graceful shutdown (`shutdown_grace_ms`) | scheduler | T2.10 | SIGTERM drains; no leaks |

**Gate M3:** 5-node stream workflow (webhook→http→switch→log→emit) runs; overflow and mid-stream-error semantics verified.

### Milestone M4 — Delivery semantics + test runner (Week 4)

| ID | Task | Crate | Depends | Acceptance |
| --- | --- | --- | --- | --- |
| T4.1 | Mid-stream error = failure (inner `result`, premature end → fatal) | scheduler | T3.6 | regression test #1 (`10` §5) green |
| T4.2 | Retry policy (`retry_on`, backoff, `retry-after-ms`, jitter) | scheduler | T4.1 | worked example `08` §8 |
| T4.3 | Dead-letter `"error"` port + fail-closed if none | scheduler | T4.1 | non-retried item → error port |
| T4.4 | `idempotency_key` assigned once at trigger, carried | core+scheduler | T1.3 | stable across nodes/replay |
| T4.5 | `meltink-test`: host mocks (HTTP/clock/credentials/state) | test | T3.3 | deterministic fixtures |
| T4.6 | Fixture runner + assertions (`node/port/count/called`) | test | T4.5 | `draft-doc.md` §3.4 fixture passes |
| T4.7 | `meltink test` + `meltink run` CLI (flags per `26`) | cli | T4.6 | exit 3 on failure; `--json` |
| T4.8 | `meltink.lock` generation + digest pinning (`serve` fail-closed) | cli | S0.1 | mismatch refused in serve |

**Gate M4:** 10 mocked fixtures < 100ms in CI; `PROOF.md` crash/idempotency rows have scripts.

### Milestone M5 — Hardening + v0.1 exit (Week 5)

| ID | Task | Depends | Acceptance |
| --- | --- | --- | --- |
| T5.1 | Fuzz validator + expression engine (`cargo-fuzz`) | T1.4, T3.1 | no panics on corpus |
| T5.2 | Security tests: SSRF full blocklist, egress, HMAC replay | T2.5, T2.6, T3.4 | `PROOF.md` §6 green |
| T5.3 | Perf budgets in CI (`23`): dispatch, cold start, test latency | M4 | regressions >15% fail |
| T5.4 | Launch node set: data/integration/AI/control/sink (`04`) | M3 | each node has schema+fixture+pin |
| T5.5 | v0.1 docs: quickstart, node reference, `PROOF.md` populated | all | `27` first-run works |

**v0.1 EXIT:** 5-node workflow via `meltink run`; 10 fixtures <100ms; mid-stream error reported failed; `PROOF.md` green for stream claims.

## 3. Phase 2 — Durability + Studio (Weeks 6–13)

### Milestone M6 — Storage (Week 6)

| ID | Task | Crate | Acceptance |
| --- | --- | --- | --- |
| T6.1 | `StorageBackend` trait + `ResumeOutcome` (`12`) | storage | compiles; matches trait |
| T6.2 | SQLite WAL impl + pragmas + writer/read pool | storage | `draft-doc.md` §5 schema |
| T6.3 | Migrations + `schema_version` (forward-only, tx) | storage | migrate up; rollback on fail |
| T6.4 | `complete_boundary` (checkpoint+delivery atomic) | storage | atomicity test |
| T6.5 | `claim_due_timer` / `claim_resume` atomic | storage | no double-fire under concurrency |
| T6.6 | `deliveries` + `inbound_dedup` + GC jobs | storage | `PROOF.md` dedup row |

### Milestone M7 — Durable scheduler (Week 7)

| ID | Task | Depends | Acceptance |
| --- | --- | --- | --- |
| T7.1 | Checkpoint/dispatch/ack loop (`13`) | M6 | crash matrix `PROOF.md` §3 |
| T7.2 | Resume protocol on startup (replay pending deliveries) | T7.1 | kill -9 resumes, zero lost |
| T7.3 | `core/wait` builtin (duration + webhook, barrier, host-generated token) | T7.1 | `04` wait semantics |
| T7.4 | `POST /api/resume/<token>` ingress (capability auth, 409 on replay) | T7.3 | resume exactly once |
| T7.5 | Idempotency end-to-end (no duplicate side effects) | T7.2 | `PROOF.md` §2 hero green |

**Gate M7:** `kill -9` mid-approval resumes cleanly; hero `PROOF.md` demo passes.

### Milestone M8 — Sync server + Studio shell (Week 8)

| ID | Task | Depends | Acceptance |
| --- | --- | --- | --- |
| T8.1 | Axum API (`07`): workflows, executions list/show, run, cancel, metrics | M7 | `07` endpoints respond |
| T8.2 | `notify` watcher + `rev` hashing + echo suppression | T8.1 | no write→reload loop |
| T8.3 | WS `/api/ws/sync` (`06`/`07` envelopes, `graph.patch_rejected`) | T8.2 | conflict + invalid-graph handled |
| T8.4 | Token auth + localhost bind default | T8.1 | non-loopback w/o token refused |
| T8.5 | Svelte 5 + Svelte Flow shell renders GraphIR + layout | S0.4 | 20-node render |

### Milestone M9 — Read-only Studio (Week 9)

| T9.1 | Live payload tap drawer (sampled, truncated) | T8.3 | tap streams |
| T9.2 | Node status colors + run drawer | T9.1 | live recolor |
| T9.3 | Manual trigger + pinned inputs + single-node replay | T8.1 | replay works |
| T9.4 | `rust-embed` studio build into binary | T8.5 | single binary serves UI |

### Milestone M10 — Two-way editing (Week 10, CONDITIONAL)

Cut first if timeline slips (`02`). T10.1 `LogicPatch` CST write-back (atomic, cascade); T10.2 echo/conflict UX; T10.3 inspector edits.

### Milestone M11 — Inspector + pinning (Week 11, CONDITIONAL)

T11.1 schema-driven inspector; T11.2 data pinning UI; T11.3 layout persistence polish.

### Milestone M12 — Packaging + perf (Week 12)

T12.1 embed final assets, binary size <25MB; T12.2 idle RSS <30MB; T12.3 AOT warmup; T12.4 quickstart + demo video (hero kill-9).

### Milestone M13 — Buffer + launch (Week 13)

T13.1 bugfix; T13.2 Show HN + r/selfhosted + Rust/DevOps posts; T13.3 awesome-* PRs; T13.4 design-partner feedback folded into v0.3 backlog.

**v0.2 EXIT:** bidirectional sync <15ms (if two-way shipped); kill -9 durable resume zero-lost + no duplicate side effects; `PROOF.md` fully green.

## 4. Dependency graph (critical path)

```
S0.2 ─┬─> T2.1 ─> T2.2..T2.7 ─┐
S0.3 ─┼─> T1.2 ─> T1.3 ─> T1.4 ┤
S0.6 ─┘                        ├─> T2.10 ─> T2.11 (SKELETON)
                                │
T1.5 ─> T3.1 ─> T3.2 ─> T3.3 ──┼─> T3.6 ─> T4.1 ─> T4.4
                                │
S0.4 ─────────────────────────┴─> (studio track, W8+)

T4.4 ─> M6 ─> M7 ─> M8 ─> M9 ─> [M10,M11] ─> M12 ─> M13
```

Critical path: **Spike A → runtime → scheduler skeleton → durable loop**. Studio is parallel, cuttable.

## 5. Parallel tracks

| Track | Owner | Weeks | Output |
| --- | --- | --- | --- |
| Engine (above) | TL | 0–13 | binary |
| Demand/GTM | PM | 0–3 | 10 design partners, landing, demo |
| Studio | Design+TL | 8–11 | canvas (cuttable) |
| Docs/Proof | TL | continuous | `PROOF.md`, node refs, quickstart |

## 6. Risk register & decision points

| Risk | Trigger | Decision point | Mitigation |
| --- | --- | --- | --- |
| Spike A fails | no stable async streams | G0 | supersede ADR-01, wasip2 path, +3–4wk |
| CST unreliable | round-trip breaks | G0 | custom writer or layout-only write-back |
| Svelte Flow incompatible | no Svelte 5 release | G0 | React Flow fallback / Svelte 4 |
| Timeline slips | M8 late | end W9 | cut M10/M11 (read-only v0.2) |
| Demand weak | <3 design partners W3 | end W3 | re-pitch wedge or pause |
| Durable correctness | crash matrix red | M7 | block v0.2 until green |

## 7. First 10 concrete tasks (start here)

1. S0.1 scaffold workspace + `rust-toolchain.toml` + CI stub.
2. S0.2 Spike A (highest risk — do first).
3. S0.3 Spike B in parallel.
4. S0.4 Spike C in parallel.
5. S0.5 pin toolchain from D.
6. S0.6 freeze WIT after A.
7. S0.7 landing + outreach list (PM, parallel).
8. T1.1 crate skeletons + dep-rule check.
9. T1.2 core CST parse.
10. T1.3 GraphIR compile.

## 8. Definition of done (every task)

- Code + tests (unit/integration per `10`) merged.
- Acceptance check in this plan passes in CI.
- Relevant `docs/*.md` updated in same PR.
- `PROOF.md` row updated if the task makes a claim.
- No new dep without `22` sign-off; no frozen-contract change without RFC.
