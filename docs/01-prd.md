# Meltink — Product Requirements Document (PRD)

Status: Draft for review. Owner: PM. Supersedes: nothing. Companion to `../draft-doc.md`.

## 1. Positioning (the one line that matters)

> **Meltink is durable webhook & AI pipelines that survive restarts, live in your repo, run as one binary, and keep your data yours.**

"Git-native workflow engine with a canvas" is the *how*, not the pitch. The wedge is **durability + ownership** (crash-safe runs, your SQLite, your git, one binary). The canvas is a feature. Full positioning, category, and go-to-market: `28-gtm-and-positioning.md`.

## 1a. What it is (mechanics)

You define automation in version-controlled YAML (`.meltink.yaml`), run it from a single binary, and optionally edit the same workflow visually on a canvas — without leaving the repo. Two execution modes: `stream` (wire-speed, ephemeral) and `durable` (checkpointed, survives `kill -9`).

## 2. Problem

Automation tools force a bad trade:

- **Visual/low-code tools** (Zapier, n8n, Make) hide logic in a SaaS database. Diffs are meaningless, review is impossible, and you cannot run them offline or own the data. Durable, multi-day, human-in-the-loop flows are weak or bolt-on.
- **Code frameworks** (Temporal, Airflow, custom scripts) are reviewable and durable but need a cluster, an SDK, and have no canvas or live data inspection.

Teams want **durable, code-reviewable automation that runs locally or single-node, with their data on their disk**.

## 3. Target users

| Persona | Description | Primary need |
| --- | --- | --- |
| **Git-native platform engineer** *(beachhead)* | Small infra/devops team owning internal integrations; already lives in git + terminal | Durable, reviewable automation, data stays in-house, no cluster |
| **Solo dev / indie hacker** | Builds personal automations (LLM pipes, webhook glue) | Fast local start, no infra, single binary |
| **Automation engineer** | Migrating off n8n/Zapier | Visual editing + version control together |

Primary MVP persona: the **git-native platform engineer**. One beachhead, not three. The other personas are beneficiaries, not the target for the first 100 users.

## 4. Jobs to be done

1. "When a webhook fires, enrich the payload, route it by condition, and act — reliably."
2. "I want multi-day waits to survive a restart — an approval that waits three days must not vanish on a reboot."
3. "I want my automation in git so I can review, diff, and roll back."
4. "I want to see the data flowing through each step while I build, not guess."
5. "I don't want to hand a SaaS my webhook secrets or payloads."

## 5. Top use cases (MVP)

1. **Durable approval flow (the hero)** — receive request → `WaitForWebhook` for approval → branch on response, surviving restarts and `kill -9`. *This is the wedge; lead all demos with it.*
2. **Stripe onboarding pipe** — webhook → enrich customer (HTTP) → route by company size → log/notify. (Canonical linear demo; see `draft-doc.md` §3.2.)
3. **LLM content pipeline** — webhook/trigger → transform → call LLM HTTP → route/format → emit.

## 6. Value propositions

- **Git-native:** logic in `.meltink.yaml`, canvas in `.layout.json`. Clean PR diffs.
- **Single binary:** `meltink dev` / `meltink serve`. Embedded Studio UI. Data on local disk (SQLite).
- **Streaming + durable in one engine:** pick per workflow (`mode: stream` vs `durable`).
- **Sandboxed plugins:** WASI 0.3 components; credentials stay host-side.
- **Offline testable:** `meltink test` with mocked HTTP/clock/credentials, fast in CI.

## 7. Success metrics

| Metric | Target (v0.1) | Target (v0.2) |
| --- | --- | --- |
| **Time to first durable approval** (install → resume survives `kill -9`) | — | **< 10 min** (hero metric) |
| Time to first run (install → `meltink run` demo) | < 5 min | < 3 min |
| `meltink test` suite latency (10 mocked cases) | < 100 ms | < 100 ms |
| Idle RAM (single binary) | — | < 30 MB |
| Canvas ↔ disk sync latency | — | < 15 ms |
| Durable crash recovery (zero lost items) | — | verified by kill -9 test |
| Binary size | — | single static binary, embedded UI |

Adoption metrics (post-launch, informational): GitHub stars, demo video views, issues opened, plugin authors. **Primary early signal:** 10 design partners running the durable-approval flow on a real workflow before v0.1 (`28-gtm-and-positioning.md`).

## 8. Non-goals (explicit, MVP)

- **Not multi-tenant SaaS.** Single binary, single node, local disk. No hosted offering in v0.1–v0.2.
- **Not a general programming language.** Declarative nodes + limited `{{ }}` expressions + optional JS node. Not "write anything".
- **Not Postgres/distributed.** SQLite only; Postgres is Phase 3 behind a trait.
- **Not a plugin marketplace.** Built-in nodes only; plugin *authoring* supported, discovery not.
- **Not WASI 0.2 compatible.** wasip3 only (spike-gated). No 0.2 shim.
- **Not a visual debugger for arbitrary code.** Live tap + replay for *workflow* data only.
- **Not exactly-once.** At-least-once + idempotency keys (ADR-07).

## 9. Competitive framing

| | Visual only (n8n/Zapier) | Code only (Temporal) | Meltink |
| --- | --- | --- | --- |
| Reviewable in git | ✗ | ✓ | ✓ |
| Canvas editing | ✓ | ✗ | ✓ |
| Local/offline, one binary | ✗ | ✗ (cluster) | ✓ |
| Live data inspection | ✓ | ✗ | ✓ |
| **Durable waits that survive `kill -9`** | weak/bolt-on | ✓ | ✓ |
| Data ownership | SaaS | yours | yours |
| Sandboxed plugins (WASI) | ✗ | ✗ | ✓ |

The row that matters is **durable waits + git + one binary**. Each rival has two of the three; nobody has all three.

## 10. Assumptions & risks

- **Assumption:** users accept YAML as the source of truth (canvas is a view/editor of it).
- **Risk:** WASI 0.3 async ABI not stable in Rust/Wasmtime 46 → ADR-01 reopens (see `03-spike-plan.md`).
- **Risk:** comment-preserving YAML round-trip unreliable → write-back limited (ADR-02).
- **Risk:** 8-week estimate unrealistic → 14-week plan, two-way editing cuttable.

## 11. Resolved product decisions

- **Default `mode`:** must be explicit (`stream` or `durable`); omitting it fails validation (fail closed). Decided.
- **`meltink test` scope:** MVP requirement — it is the CI story. Decided.
- **Launch demo artifact:** the 30-second **`kill -9` durable-approval resume** video (hero). The VS Code ↔ Svelte Flow live-sync video is secondary. Decided.
- **Beachhead persona:** git-native platform engineer. Decided (`28-gtm-and-positioning.md`).
- **Install path:** single static binary; see `27-installation.md`. Decided.

Remaining open (non-blocking, tracked as issues): telemetry opt-in UX, default demo workflow content.
