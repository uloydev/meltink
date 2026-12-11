# Meltink Documentation Index

Status: Pre-Development. This index maps the full doc set required before development kickoff. The technical spec lives in `../draft-doc.md`; these docs expand it and fill the product/process gaps.

**Document status convention.** Every doc header reads `Status: Draft` until the kickoff gate passes, at which point the TL flips the docs named in the gate to `Status: Frozen` in a single "freeze" commit. `Draft` = editable; `Frozen` = change requires an RFC (`25-rfc-template.md`). Freezing is a deliberate act, not a side effect of writing.

## Reading order for a new contributor

1. `01-prd.md` — what we are building and why (positioning first).
2. `28-gtm-and-positioning.md` — who it is for, the wedge, how it reaches them.
3. `02-mvp-scope.md` — what ships in v0.1/v0.2 and what does not.
4. `30-implementation-plan.md` — the ordered build plan and gates.
5. `33-task-backlog.md` — the trackable task list (start here when picking work).
6. `03-spike-plan.md` — the go/no-go gate before any code.
6. `04-node-catalog.md` — the built-in nodes and their contracts.
7. `06-graph-ir-and-logicpatch.md` — the compiled graph + edit protocol.
8. `13-durable-execution-semantics.md` — the delivery guarantee.
9. `PROOF.md` — the claims we can reproduce.

## Doc set

| # | Doc | Tier | Owner | Purpose |
| --- | --- | --- | --- | --- |
| 00 | `00-index.md` | — | TL | This map. |
| 01 | `01-prd.md` | 0 | PM | Users, jobs, use cases, metrics, non-goals. |
| 02 | `02-mvp-scope.md` | 0 | PM+TL | In/out cut line per version. |
| 03 | `03-spike-plan.md` | 0 | TL | Week-0 spikes, evidence, go/no-go. |
| 04 | `04-node-catalog.md` | 0 | TL | Built-in node specs, ports, errors. |
| 05 | `05-expression-language.md` | 0 | TL | `{{ }}` JSONata subset + bindings. |
| 06 | `06-graph-ir-and-logicpatch.md` | 1 | TL | GraphIR, LogicPatch, CST ops, rev/echo. |
| 07 | `07-api-reference.md` | 1 | TL | REST + WS endpoints, auth. |
| 08 | `08-error-model-and-retry.md` | 1 | TL | error-kind matrix, retry, dead-letter. |
| 09 | `09-plugin-authoring.md` | 1 | TL | Build/sign/package a wasm plugin. |
| 10 | `10-testing-strategy.md` | 1 | TL | Test pyramid, fixtures, CI. |
| 11 | `11-contribution-guide.md` | 1 | TL | Standards, branches, PR checklist. |
| 12 | `12-storage-backend-trait.md` | 1 | TL | Storage trait, migrations, Postgres path. |
| 13 | `13-durable-execution-semantics.md` | 2 | TL | Checkpoint/dispatch/ack, at-least-once. |
| 14 | `14-security-runbook.md` | 2 | TL+Sec | Threat model, secrets, incidents. |
| 15 | `15-data-handling-privacy.md` | 2 | PM+TL | Retention, PII, delete path. |
| 16 | `16-studio-ux-spec.md` | 2 | PM+Design | Screens, flows, states, a11y. |
| 17 | `17-observability-slo.md` | 2 | TL | Metrics, traces, dashboards, alerts. |
| 18 | `18-ops-runbook.md` | 2 | TL | Deploy, backup/restore, DR, upgrade. |
| 19 | `19-release-versioning.md` | 2 | TL | Semver, compat matrix, migrations. |
| 20 | `20-glossary.md` | — | TL | Shared vocabulary. |
| 21 | `21-roadmap-v0.3-plus.md` | — | PM | Post-MVP direction. |
| 22 | `22-third-party-licensing.md` | — | TL | Dependency + license policy. |
| 23 | `23-performance-budget.md` | — | TL | Latency/RAM/throughput targets. |
| 24 | `24-adr-process.md` | — | TL | How ADRs are added/superseded. |
| 25 | `25-rfc-template.md` | — | TL | Template for post-freeze changes. |
| 26 | `26-cli-reference.md` | 1 | TL | All CLI commands, flags, exit codes. |
| 27 | `27-installation.md` | 0 | TL | Install paths, first-run, upgrade. |
| 28 | `28-gtm-and-positioning.md` | 0 | PM | Category, wedge, channels, pricing, 3-week demand test. |
| 29 | `29-open-standard.md` | — | TL | Publish the spec, keep the runtime (ecosystem seed). |
| 30 | `30-implementation-plan.md` | 0 | TL | Ordered build plan: spikes → v0.1 → v0.2, gates, critical path. |
| 31 | `31-coding-guidelines.md` | 0 | TL | Rust standards, enforcement-first (rustfmt/clippy/deny). |
| 32 | `32-studio-guidelines.md` | 0 | TL+Design | TS + Svelte 5 + Svelte Flow standards. |
| 33 | `33-task-backlog.md` | 0 | PM | Trackable tasks (S0.x, T<week>.<n>), status, acceptance. |
| — | `PROOF.md` | 1 | TL | Reproducible claims: crash, size, latency, security. No benchmark, no claim. |

## Kickoff gate (must be true before Week 1 code)

- [ ] `01-prd.md` reviewed and accepted by PM (open questions resolved).
- [ ] `02-mvp-scope.md` cut line signed off.
- [ ] `03-spike-plan.md` spikes A–D passed (or ADRs reopened).
- [ ] `04-node-catalog.md` v1 nodes frozen (schemas present).
- [ ] `05-expression-language.md` subset frozen.
- [ ] `06-graph-ir-and-logicpatch.md` schemas frozen.
- [ ] `24-adr-process.md` adopted; `draft-doc.md` ADRs migrated into ADR log.
- [ ] `31-coding-guidelines.md` + `32-studio-guidelines.md` merged; CI `lint` job green.
- [ ] TL freeze commit flips gated docs from `Draft` to `Frozen`.
