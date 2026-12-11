# Task Backlog

Status: Draft. Owner: PM. Source of truth for work items. Mirrors `30-implementation-plan.md`; IDs are stable and match the plan (S0.x, T<week>.<n>). When the repo moves to GitHub, these become Issues with the same IDs.

## How to use

- **Status:** `todo` | `doing` | `blocked` | `review` | `done`.
- **Owner:** blank = unassigned. Only the TL assigns.
- One task = one PR (or a small PR set). Acceptance must pass in CI before `done`.
- Do not renumber. New tasks get the next free ID in their group.
- Update this file in the same PR that changes task state.

## Legend

`P0` blocks the gate, `P1` normal, `P2` nice-to-have. `[cut]` = conditional, cut first if the timeline slips (`02-mvp-scope.md`).

---

## Week 0 — Spike Gate

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| S0.1 | P0 | Repo scaffold: workspace, crates, `plugins/`, `studio/`, `wit/`, `LICENSE` | TL | - | done | `cargo build --workspace` green |
| S0.2 | P0 | Spike A - WASI 0.3 ABI (stream/future/`wasi:http`) | TL | S0.1 | done | stable Rust builds async stream/future component; wasmtime 51 instantiates it (spike/wasip3-abi) |
| S0.3 | P0 | Spike B - YAML CST (`yaml-edit` round-trip; saphyr rejected) | TL | S0.1 | done | byte-identical no-op + isolated edit (spike/yaml-cst) |
| S0.4 | P0 | Spike C - Svelte Flow on Svelte 5 | TL | S0.1 | done | xyflow 1.7 + svelte 5 runes; 20-node build + svelte-check clean (spike/studio) |
| S0.5 | P0 | Spike D - toolchain pin | TL | S0.1 | done | `rust-toolchain.toml` pinned; wasip3 builds (rustc 1.100.1) |
| S0.6 | P0 | WIT v0 freeze (host-provided http, ADR-10) | TL | S0.2 | done | `wasm-tools component wit wit/` validates; wasi:http@0.3 replaced |
| S0.7 | P0 | Demand test kickoff (landing, demo, outreach) | PM | - | blocked | needs human + external accounts; not automatable |
| S0.8 | P0 | Coding guidelines + lint tooling | TL | S0.1 | done | `31`/`32` merged; lint CI green |

**Gate G0:** S0.2-S0.5 PASS or ADRs superseded; S0.6 frozen; S0.8 merged; ADRs migrated to `docs/adr/` and Accepted.

---

## Phase 1 - v0.1 core engine (Weeks 1-5)

### M1 - Foundation (Week 1)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T1.1 | P0 | Workspace + crate skeletons + strict dep rules | TL | S0.1 | done | `cargo tree` respects `draft-doc.md` §8; no cycles |
| T1.2 | P0 | `meltink-core`: `.meltink.yaml` -> CST via `yaml-edit` | TL | S0.3 | done | parses example; CST is comment-preserving |
| T1.3 | P0 | GraphIR compile (nodes/edges/from-list/join) | TL | T1.2 | done | produces `GraphIR` per `06` §1 |
| T1.4 | P0 | Kahn acyclicity + invariants | TL | T1.3 | done | unit tests per invariant (fuzz stub -> T5.1) |
| T1.5 | P0 | Expression binding validation | TL | T1.3 | done | structural + binding-root check; full JSONata parse -> T3.1 |
| T1.6 | P0 | Egress policy validation (node subset of project) | TL | T1.3 | done | undeclared host -> validation error |
| T1.7 | P0 | `meltink validate` CLI | TL | T1.4 | done | exit 3 on invalid; exit 0 valid; egress flag |

**Gate M1:** `meltink validate` passes on example, fails on broken fixtures; GraphIR matches `06`.

### M2 - Runtime + walking skeleton (Week 2)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T2.1 | P0 | `meltink-runtime`: Wasmtime engine, `bindgen!` action-node | TL | S0.2, S0.6 | done | loads node-log component, calls `describe` (tests/load.rs) |
| T2.2 | P0 | `StoreLimits` + memory caps | TL | T2.1 | done | StoreLimitsBuilder per store (64MB default) |
| T2.3 | P0 | Epoch interruption (10ms ticker, per-call deadline) | TL | T2.1 | done | epoch ticker thread + per-call deadline from timeout_ms |
| T2.4 | P0 | AOT cache (`.meltink/cache/`) | TL | T2.1 | done | sha256-keyed cwasm serialize/deserialize; populated on load |
| T2.5 | P0 | SSRF guard (post-DNS, full blocklist) | TL | T2.1 | done | guard.rs; 6 tests incl. IPv4-mapped, CGNAT, TEST-NET |
| T2.6 | P0 | Egress allowlist enforcement (pre-DNS) | TL | T2.5 | done | guard::check_egress + wired into http.fetch |
| T2.7 | P0 | Host `http.fetch` (egress+SSRF, no redirects) | TL | T2.5 | done | ureq; guards pre-DNS+post-DNS; max_redirects=0 |
| T2.8 | P0 | `core/log` plugin | TL | T2.1 | done | builds to valid component; pass-through + runtime.log |
| T2.9 | P0 | `core/switch` plugin | TL | T2.8 | done | ordered cases via host expr.eval; reserved-name validation; no-match -> error |
| T2.10 | P0 | Scheduler skeleton: topological DAG over runtime | TL | T2.1 | done | `run_stream` runs node chain; per-port outputs (tests/run.rs) |
| T2.11 | P0 | **Walking skeleton**: `meltink run` trigger->log->log | TL | T2.10, T1.7 | done | `meltink run examples/walking-skeleton...` -> ok, 3 node-ports |

**Gate M2 (critical):** `meltink run examples/walking-skeleton.meltink.yaml` executes a 2-node chain.

### M3 - Streaming breadth + scripting (Week 3)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T3.1 | P0 | `meltink-scripting`: JSONata + bindings | TL | T1.5 | done | jsonata-core; eval/interpolate/interpolate_value; 7 tests |
| T3.2 | P0 | Dispatch-time interpolation (type preservation) | TL | T3.1 | done | scheduler interpolate_value; guest sees substituted msg (tests/interp.rs) |
| T3.3 | P0 | `core/http` (egress post-interp, `Idempotency-Key`) | TL | T2.7, T3.2 | done | node-http plugin; error mapping; Idempotency-Key on mutating |
| T3.4 | P0 | `core/webhook` trigger (host HMAC + dedup) | TL | T2.1 | done | webhook.rs HMAC-SHA256 + dedup store; 5 tests |
| T3.5 | P0 | `core/code-js` (quickjs-oxide, wasip3) | TL | T2.2 | done | node-code-js transforms items in-sandbox (tests/codejs.rs) |
| T3.6 | P0 | Per-edge overflow (batch model) | TL | T2.10 | done | drop-oldest/drop-newest/fail/backpressure in assemble_inputs; tests |
| T3.7 | P0 | Multi-input merge/zip (`from: [..]`, `join`) | TL | T3.6 | done | merge concat; zip pairs FIFO; test |
| T3.8 | P0 | Cancellation (run_stream_with_cancel) | TL | T2.10 | done | cancel flag checked between nodes; Cancelled error; test |

**Gate M3:** 5-node stream workflow runs; overflow + mid-stream-error verified.

### M4 - Delivery semantics + test runner (Week 4)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T4.1 | P0 | Mid-stream error = failure (fail closed) | TL | T3.6 | done | ItemFailed when no error edge (tests/errors.rs) |
| T4.2 | P0 | Retry policy (backoff, retry_on) | TL | T4.1 | done | run_with_retry; exponential backoff; retryable/rate-limited |
| T4.3 | P0 | Dead-letter `"error"` port + fail-closed | TL | T4.1 | done | error edge carries dead letter; else fail (tests/errors.rs) |
| T4.4 | P0 | `idempotency_key` assigned once, carried | TL | T1.3 | done | preserved across nodes (tests/idem.rs) |
| T4.5 | P0 | `meltink-test`: host mocks | TL | T3.3 | done | RuntimeConfig.http_mock; fixture loader |
| T4.6 | P0 | Fixture runner + assertions | TL | T4.5 | done | run_fixture/run_case; count+called assertions |
| T4.7 | P0 | `meltink test` + `meltink run` CLI | TL | T4.6 | done | test exit 3 on fail/0 pass; walking fixture passes |
| T4.8 | P0 | `meltink.lock` digest pinning | TL | S0.1 | done | lockfile.rs (parse/hash/verify); `meltink plugin lock` (4 pinned) |

**Gate M4:** 10 mocked fixtures < 100ms in CI; `PROOF.md` crash/idempotency scripts exist.

### M5 - Hardening + v0.1 exit (Week 5)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T5.1 | P1 | Fuzz validator | TL | T1.4 | done | fuzz/parse.rs target (cargo-fuzz) |
| T5.2 | P0 | Security tests: SSRF, egress, HMAC replay | TL | T2.5, T2.6, T3.4 | done | tests/security.rs + security_webhook.rs (6 tests) |
| T5.3 | P1 | Perf benchmarks | TL | M4 | done | criterion parse+validate bench (benches/parse.rs) |
| T5.4 | P0 | Launch node set (25-30 built-ins) | TL | M3 | doing | 20 nodes: log/switch/http/code-js/json/emit/template/dedupe/filter/delay/assert/set/slack/discord/llm/csv/text/embeddings/vector-upsert/rate-limit |
| T5.5 | P0 | v0.1 docs: quickstart, node ref | TL | all | done | README.md quickstart + node status table |

**v0.1 EXIT:** 5-node workflow via `meltink run`; 10 fixtures <100ms; mid-stream error reported failed; `PROOF.md` green for stream claims.

---

## Phase 2 - Durability + Studio (Weeks 6-13)

### M6 - Storage (Week 6)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T6.1 | P0 | `StorageBackend` trait + `ResumeOutcome` | TL | - | done | matches `12` |
| T6.2 | P0 | SQLite WAL impl + pragmas + pool | TL | T6.1 | done | `draft-doc.md` §5 schema |
| T6.3 | P0 | Migrations + `schema_version` | TL | T6.2 | done | migrate up; rollback on fail |
| T6.4 | P0 | `complete_boundary` (atomic) | TL | T6.2 | done | atomicity test |
| T6.5 | P0 | `claim_due_timer` / `claim_resume` atomic | TL | T6.2 | done | no double-fire under concurrency |
| T6.6 | P0 | `deliveries` + `inbound_dedup` + GC | TL | T6.2 | done | `PROOF.md` dedup row |

### M7 - Durable scheduler (Week 7)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T7.1 | P0 | Checkpoint/dispatch/ack loop | TL | M6 | done | boundaries checkpointed + acked (durable tests) |
| T7.2 | P0 | Resume protocol (parked waits + skip done) | TL | T7.1 | done | continuation past wait; proof/chaos/resume.sh kill -9 PASS |
| T7.3 | P0 | `core/wait` builtin (duration + webhook barrier) | TL | T7.1 | done | parks, writes timer, 128-bit token |
| T7.4 | P0 | `POST /api/resume/<token>` ingress | done | claim_resume + POST /api/resume/{token}; 409 on replay |
| T7.5 | P0 | Idempotency end-to-end | done | durable tests: boundaries checkpointed, resume skips, token once |

**Gate M7:** `kill -9` mid-approval resumes cleanly; hero demo passes.

### M8 - Sync server + Studio shell (Week 8)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T8.1 | P0 | Axum API (`07` endpoints) | done | Axum router: healthz/readyz/metrics/hooks/resume/workflows/executions |
| T8.2 | P0 | `notify` watcher + `rev` + echo suppression | TL | T8.1 | done | notify watcher broadcasts graph.loaded/graph.error over WS |
| T8.3 | P0 | WS `/api/ws/sync` + `graph.patch_rejected` | TL | T8.2 | done | rev-conflict reject + save_layout + broadcast; patch apply -> T10 |
| T8.4 | P0 | Token auth + localhost default | done | bearer token + loopback default; non-loopback w/o token refused |
| T8.5 | P0 | Svelte 5 + Svelte Flow shell | TL | S0.4 | done | studio/ renders GraphIR, fetches API, live WS; svelte-check clean |

### M9 - Read-only Studio (Week 9)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T9.1 | P0 | Live payload tap drawer | TL | T8.3 | done | run drawer consumes exec.item_tapped; per-node counts |
| T9.2 | P0 | Node status colors + run drawer | TL | T9.1 | done | exec.node_status recolors nodes (st-running/ok/failed) |
| T9.3 | P0 | Manual trigger + replay | TL | T8.1 | done | Run button + POST /run + POST /replay/{node} (durable) |
| T9.4 | P0 | `rust-embed` studio into binary | TL | T8.5 | done | embedded; serves index.html + assets at / |

### M10 - Two-way editing (Week 10) [cut]

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T10.1 | P2 | `LogicPatch` CST write-back (atomic, cascade) | TL | T8.3 | done | apply.rs: set/add/remove node; atomic temp+rename; 4 tests; live WS SAVED |
| T10.2 | P2 | Echo/conflict UX | TL | T10.1 | done | rev_mismatch reject + graph.loaded echo; live WS verified |
| T10.3 | P2 | Inspector edits | TL | T10.1 | done | click node -> edit field -> set_node_field patch; graph.saved/rejected |

### M11 - Inspector + pinning (Week 11) [cut]

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T11.1 | P2 | Schema-driven inspector | TL | T8.5 | doing | basic field editor done; schema-driven form (config-schema-json) pending |
| T11.2 | P2 | Data pinning UI | TL | T9.3 | todo | pin overrides input |
| T11.3 | P2 | Layout persistence polish | TL | T8.2 | todo | drag persists |

### M12 - Packaging + perf (Week 12)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T12.1 | P0 | Embed assets; binary < 25MB | TL | M9 | done | release binary 14M (lto+strip+opt-z) |
| T12.2 | P0 | Idle RSS < 30MB | TL | T12.1 | done | measured 9.8 MB idle |
| T12.3 | P1 | AOT warmup | TL | T2.4 | done | background warm_plugins on serve start; cache populates |
| T12.4 | P0 | Quickstart + hero demo video | PM | M9 | todo | kill -9 demo recorded |

### M13 - Buffer + launch (Week 13)

| ID | Pri | Task | Owner | Depends | Status | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| T13.1 | P0 | Bugfix buffer | TL | M12 | todo | v0.2 exit green |
| T13.2 | P0 | Launch posts (HN, r/selfhosted, Rust/DevOps) | PM | T12.4 | todo | posts live |
| T13.3 | P1 | `awesome-*` PRs | PM | T13.2 | todo | listings merged |
| T13.4 | P0 | Fold design-partner feedback into v0.3 backlog | PM | S0.7 | todo | backlog updated |

**v0.2 EXIT:** bidirectional sync <15ms (if two-way shipped); kill -9 durable resume zero-lost + no duplicate side effects; `PROOF.md` fully green.

---

## Progress rollup

| Phase | Done | Total |
| --- | --- | --- |
| Week 0 | 7 | 8 |
| v0.1 (M1-M5) | 38 | 39 |
| v0.2 (M6-M13) | 27 | 34 |

Update this table when a task flips to `done`.
