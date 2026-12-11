# Meltink — Pre-Development Technical Documentation

| Metadata | Specification |
| --- | --- |
| **Project** | Meltink (Git-Native Durable Automation Engine) |
| **Document Status** | Pre-Spike Draft (MVP v0.1–v0.2). Coding blocked behind §11 Spike Gate. |
| **License** | Apache 2.0 |
| **Core Stack** | Rust (Edition 2024), Tokio, Wasmtime 46+, WASI 0.3.x, SQLite (WAL), Axum, Svelte 5, Svelte Flow, JSONata (`jsonata-rs`) |
| **Target Distribution** | Single static binary (`meltink`) with embedded Studio UI (`rust-embed`) |

> **Read this first.** ADR-01 (WASI 0.3-only) is a *bet*, not yet a proven decision. §11 defines three spikes (toolchain, YAML CST, Svelte Flow) that must pass before any MVP code is written. If a spike fails, the corresponding ADR is reopened. This document is a design contract, not a frozen spec.
>
> **Full doc set:** see [`docs/00-index.md`](docs/00-index.md) for the PRD, scope cut line, spike plan, node catalog, API reference, durable semantics, security runbook, ADR log, and the kickoff gate.

---

## 1. Architecture Decision Records (ADRs)

| ADR | Decision | Rationale | Trade-Off Accepted |
| --- | --- | --- | --- |
| **ADR-01: WASI 0.3-Only MVP (Spike-Gated)** | Target `wasi:http@0.3` and `wasi:clocks@0.3` exclusively; defer WASI 0.2 fallback to v0.4+. | Eliminates `wasi:io/poll` shims and dual-ABI loader complexity; gives native `async`, `stream`, and `future` across node boundaries. | Early Tier-1 compiled plugins are Rust-first (`wasm32-wasip3`); non-Rust SaaS logic relies on inline QuickJS and declarative HTTP nodes. **Gated by Spike A (§11):** if async-lifted streams/futures on exports are nightly-only or unsupported in Wasmtime 46, this ADR is reopened and the wasip2 poll-shim path is un-deferred. |
| **ADR-02: Git-Native Split Files** | Store workflow logic in `.meltink.yaml` and canvas geometry in `.layout/<name>.layout.json`. | Keeps PR diffs clean and human-reviewable; dragging nodes on the canvas never pollutes logic commits. | Requires a bidirectional sync engine and a **comment/order-preserving** YAML CST. `serde_yaml` is unmaintained; use `saphyr` (CST). **Gated by Spike B (§11).** |
| **ADR-03: Dual-Mode Execution** | Support explicit `mode: stream` (ephemeral Tokio channels) and `mode: durable` (SQLite checkpointed event log). | High-throughput LLM/webhook pipes run at wire speed without DB write amplification; multi-day workflows survive restarts and support data pinning. | Two execution paths inside `meltink-scheduler` sharing a common `NodeExecutor` trait. |
| **ADR-04: Single Tagged Output Stream** | Action nodes return a stream of `routed-item`, where each item carries a `port: string` tag. | Unifies linear transforms, `If/Switch` routers, and `"error"` dead-letter ports under one signature. | Router fan-out must inspect `port` per item; backpressure policy must be explicit per edge (§3.2, §4). |
| **ADR-05: Svelte 5 + Svelte Flow** | Build Studio UI in Svelte 5 + Svelte Flow, compiled to static assets embedded in `meltink-cli`. | Small bundle size keeps the single binary lean; Svelte 5 runes handle high-frequency live edge/token WebSocket updates without VDOM overhead. | Smaller third-party node ecosystem than React Flow. **Gated by Spike C (§11):** confirm `@xyflow/svelte` ships a runes-native Svelte 5 release, not a compat shim. |
| **ADR-06: Alias-Only Credentials** | Workflows reference `$cred.<vault-alias>`; host resolves secrets and performs OAuth refresh outside Wasm. | Compromised or untrusted Wasm plugins never touch raw OAuth client secrets or refresh tokens. | Host must maintain a credential vault and OAuth refresh worker (§7.4). Alias-only limits *read* scope, not egress — see ADR-08. |
| **ADR-07: At-Least-Once Delivery + Idempotency Keys** | Durable mode guarantees at-least-once delivery per node boundary. Every item carries a stable `idempotency_key`; side-effecting nodes MUST dedupe on it. | Checkpoint write and downstream dispatch cannot be one atomic step across the Wasm boundary; exactly-once is unattainable here. At-least-once + idempotency is the honest, achievable contract. | Nodes own dedup responsibility; host supplies a `deliveries` table and the key (§5, §7.3). |
| **ADR-08: Per-Node Egress Allowlist** | Each node declares allowed outbound hosts in `.meltink.yaml`; `meltink-runtime` rejects any `wasi:http` request to a non-allowlisted host. | Alias-only credentials prevent secret *read* escalation but not *exfiltration*: a pinned-but-malicious plugin can read a declared secret and POST it to any public host. Egress allowlist closes that hole. | Workflow authors must enumerate egress hosts; `meltink dev` suggests them from a dry run. |
| **ADR-09: Host-Side Deterministic Interpolation** | `{{ ... }}` expressions are evaluated host-side by `meltink-scripting` using JSONata (no JS eval, no host QuickJS). JS logic runs only inside the `node-code-js` wasm plugin. | Deterministic, side-effect-free interpolation in the trusted host; keeps untrusted JS sandboxed in Wasm. Resolves the scheduler/scripting dependency ambiguity. | `meltink-scheduler` now depends on `meltink-scripting` for interpolation (§8). Expression language is JSONata subset, not arbitrary JS. |

---

## 2. System Architecture & Runtime Boundaries

Meltink runs as a single binary in local development (`meltink dev`) and single-node production (`meltink serve`), with clean trait boundaries to split the Control Plane and Stateless Workers later.

### 2.1 Core Subsystems

1. **Ingestion & Trigger Layer (`meltink-cli` / Axum):** Terminates inbound HTTP webhooks, verifies signatures, dedupes on delivery id, routes them to trigger Wasm components (`trigger.on-webhook`), and manages long-lived polling triggers (`trigger.subscribe`) with graceful shutdown futures.
2. **Compiler & Validator (`meltink-core`):** Parses `.meltink.yaml` into a typed Graph IR, validates DAG acyclicity via Kahn's algorithm, resolves `$cred.*` aliases, validates node configs against each plugin's `node-spec` JSON Schema, and validates declared egress hosts against a policy file.
3. **Scheduler (`meltink-scheduler`):**
   * *Stream Mode:* Allocates one bounded `tokio::sync::mpsc::channel` per node (and one per upstream port on Merge/Zip nodes to prevent diamond deadlocks), spawns each node in a `JoinSet`, applies per-edge overflow policy (§3.2), and taps sampled payloads asynchronously to the UI/log store.
   * *Durable Mode:* Persists each node boundary output to SQLite WAL before dispatching downstream, writes a delivery row keyed by `idempotency_key`, and on `Wait(duration)` or `WaitForWebhook` writes a resume row to `timers` and drops the Wasmtime `Store` immediately.
   * *Interpolation:* Evaluates `{{ ... }}` node config fields via `meltink-scripting` (JSONata) at dispatch time, before handing config to the guest.
4. **Sandbox Runtime (`meltink-runtime`):** Instantiates pre-compiled Wasmtime `Component` artifacts per execution (AOT cache in `.meltink/cache/`), bridges Tokio channels to WASI 0.3 `StreamProducer` / `StreamReader`, enforces memory/CPU limits, intercepts `wasi:http` for SSRF + egress-allowlist filtering and OpenTelemetry tracing.
5. **Studio & Sync Engine (`meltink-cli` + `studio/`):** Watches `workflows/` via `notify`, pushes graph diffs over WebSockets to Svelte Flow, and writes canvas mutations back to `.meltink.yaml` (logic) and `.layout/*.layout.json` (coordinates).

### 2.2 Concurrency, Limits & Shutdown

Declared in the project manifest `[limits]` (§3.1) and enforced by the scheduler:

| Limit | Default | Enforcement |
| --- | --- | --- |
| `max_concurrent_executions` | 64 | Scheduler admission queue; excess executions wait, not reject. |
| `max_items_in_flight` | 10_000 | Global semaphore across all bounded channels; blocks producers. |
| `max_total_memory_bytes` | 512 MiB | Sum of `StoreLimits` across live stores; admission blocks new executions past threshold. |

Limits are **independent caps**: effective capacity is whichever binds first. `max_items_in_flight` bounds concurrency; `max_total_memory_bytes` bounds aggregate memory. With a 64 KiB average item, 10_000 items ≈ 640 MiB, so the byte cap usually binds first — that is expected, not a contradiction. Nodes with large stores (e.g. `core/code-js`) raise their own `memory_bytes`, which counts against the aggregate cap.
| `max_execution_duration_ms` | 0 (unbounded in stream, required in durable) | Epoch interruption (§7.1). |

Graceful shutdown: on `SIGTERM`, stop accepting triggers, drain in-flight channels up to `shutdown_grace_ms` (default 10s), checkpoint any `durable` boundary reached, then abort remaining stores.

---

## 3. Core Specifications & File Schemas

### 3.1 Project Manifest (`meltink.toml`)

```toml
[project]
name = "acme-automations"
engine_version = "0.1"
schema_version = 1

[storage]
driver = "sqlite"
path = ".meltink/state.db"
busy_timeout_ms = 5000
synchronous = "NORMAL"

[limits]
max_concurrent_executions = 64
max_items_in_flight = 10000
max_total_memory_bytes = 536870912
shutdown_grace_ms = 10000

[egress]
# Hosts a workflow may reach. Per-node overrides narrow this list, never widen it.
allow = ["api.clearbit.com", "api.stripe.com"]

[retention]
# GC defaults (see docs/15-data-handling-privacy.md).
checkpoint_days = 7
log_days = 7
inbound_dedup_hours = 72      # >= 3 days to cover Stripe retry window
fired_timer_hours = 1

[plugins]
"core/http" = "0.1.0"
"core/switch" = "0.1.0"
"core/code-js" = "0.1.0"
"core/webhook" = "0.1.0"
"core/log" = "0.1.0"

[plugins.builtin]
# Host-implemented nodes: not wasm artifacts, no digest in meltink.lock.
"core/wait" = "0.1.0"
```

### 3.2 Workflow Definition (`workflows/<name>.meltink.yaml`)

```yaml
version: 1
name: Stripe Onboarding
mode: durable # "stream" | "durable"

settings:
  timeout_ms: 30000
  default_buffer_size: 64
  default_overflow: backpressure # "backpressure" | "drop-oldest" | "drop-newest" | "fail"
  retry_policy:
    max_attempts: 3
    initial_backoff_ms: 500
    multiplier: 2.0
    retry_on: [retryable, rate-limited] # error-kinds; honors retry-after-ms when present

trigger:
  id: on_checkout
  uses: core/webhook@0.1.0
  # Trigger nodes may declare credentials (host resolves them; HMAC is host-side).
  credentials:
    webhook_secret: $cred.stripe_webhook_secret
  with:
    path: /hooks/stripe
    method: POST
    verify:
      scheme: hmac-sha256
      secret: webhook_secret # node-local alias from `credentials`
      signature_header: Stripe-Signature
      tolerance_secs: 300
    dedup:
      header: Stripe-Idempotency-Key # replays within retention are no-ops
      ttl_hours: 72                  # optional; default from [retention].inbound_dedup_hours

nodes:
  - id: enrich_customer
    uses: core/http@0.1.0
    from: on_checkout
    credentials:
      api_key: $cred.clearbit_key # guest sees alias "api_key"
    egress: ["api.clearbit.com"]
    with:
      method: GET
      url: 'https://api.clearbit.com/v2/people/find?email={{ $item.body.email }}'

  - id: route_tier
    uses: core/switch@0.1.0
    from: enrich_customer
    with:
      # Ordered list: first matching `when` wins. Evaluated in-node per item (NOT host interpolation).
      cases:
        - name: enterprise
          when: '$item.body.company.employees >= 500'
        - name: smb
          when: 'true' # explicit catch-all; unmatched items go to "error" if no case matches

  - id: log_enterprise
    uses: core/log@0.1.0
    from: route_tier.enterprise
    overflow: drop-oldest # consumer-node policy for its inbound channel(s); may drop rather than stall
    with:
      level: info
      message: 'Enterprise signup: {{ $item.body.company.name }}'

  # Multi-input fan-in: `from` may be a list. Default join = merge (arrival order);
  # `join: zip` pairs items per upstream port FIFO.
  - id: aggregate
    uses: core/log@0.1.0
    from: [log_enterprise, route_tier.smb]
    join: merge
    with:
      level: debug
      message: 'fan-in: {{ $item.id }}'
```

**Edge / overflow model.** Edges are implicit: a node's `from` (string or list) declares its inbound edges; `from: node.port` selects a source port. `overflow` is a **consumer-node** property applied to all its inbound channels; each `EdgeIR.overflow` is derived as `target.overflow ?? settings.default_overflow`. `join` selects merge (default) or zip when a node has multiple inbound edges.

### 3.3 Canvas Layout Sidecar (`workflows/.layout/<name>.layout.json`)

```json
{
  "version": 1,
  "viewport": { "x": 120, "y": 40, "zoom": 0.9 },
  "nodes": {
    "on_checkout": { "x": 0, "y": 120 },
    "enrich_customer": { "x": 300, "y": 120 },
    "route_tier": { "x": 600, "y": 120 },
    "log_enterprise": { "x": 920, "y": 40 }
  },
  "notes": [
    { "id": "note_1", "x": 280, "y": 240, "text": "Rate-limited to 60 req/min" }
  ]
}
```

### 3.4 Offline Test Fixture (`tests/<name>.test.yaml`)

```yaml
workflow: ../workflows/stripe-onboarding.meltink.yaml

cases:
  - name: routes enterprise customer to log_enterprise
    trigger_payload:
      body: { email: "cto@acme.com" }
    mocks:
      enrich_customer:
        http:
          status: 200
          body: { company: { name: "Acme Corp", employees: 1200 } }
    assertions:
      - node: route_tier
        port: enterprise
        count: 1
      - node: log_enterprise
        called: true
```

### 3.5 Interpolation Language (`{{ ... }}`)

* Evaluated host-side by `meltink-scripting` using **JSONata** (`jsonata-rs`). No JS eval on the host.
* Context bindings: `$item` (current item: `id`, `content-type`, `body` (parsed if JSON), `headers`), `$exec` (execution meta), `$state` (read-only node state snapshot).
* A field is a template if it is a string containing `{{ ... }}`; the whole-string form (`"{{ expr }}"`) preserves the expression's native type (number, bool, object), while interpolated substrings coerce to string.
* Determinism: JSONata has no side effects or clock/random access; same input yields same output.
* Compile-time validation: every `{{ }}` is parsed and type-checked at workflow load; syntax errors fail `meltink dev`/`meltink test` immediately.

---

## 4. WIT Contract (`wit/meltink-engine.wit`)

MVP contract for WASI 0.3-only plugins. The frozen contract is the file `wit/meltink-engine.wit` (validated with `wasm-tools component wit wit/`). It is the single normative source; do not duplicate it here.

Key points (see the file for the full WIT):

* Two error channels are disjoint: the **outer `result`** is a setup failure (no items produced); the **inner `result` per item** is a per-item failure. A clean stream end is success, and the scheduler treats a premature stream end without success as a failure (closes the mid-stream silent-loss bug).
* Action nodes: `execute(meta, config-json, input: stream<item>) -> result<stream<result<routed-item, node-error>>, node-error>`.
* Trigger nodes: `subscribe(meta, config-json, cancel: future<u32>)` and `on-webhook(meta, config-json, req)`.
* **HTTP is host-provided** (`interface http { fetch: async func(...) }`), not `wasi:http` — see ADR-10. Guests never touch sockets; the host enforces egress + SSRF.
* Clocks: `wasi:clocks/monotonic-clock@0.3.0` and `wasi:clocks/system-clock@0.3.0` (0.3 renamed `wall-clock` to `system-clock`).

> **Spike A verified (2026-12-09):** `stream`/`future` exports compile on stable Rust + `wasm32-wasip3` and instantiate in Wasmtime 51 (`spike/wasip3-abi/`). `wasi:http@0.3.0` does not exist, so HTTP is host-provided (ADR-10).

---

## 5. Storage Schema (SQLite WAL — `meltink-storage`)

Behind a `StorageBackend` Rust trait so Postgres can be added in Phase 3 without changing scheduler logic.

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;
PRAGMA wal_autocheckpoint = 1000;

-- Migration/version marker.
CREATE TABLE schema_version (
    version INTEGER NOT NULL
);

CREATE TABLE executions (
    id TEXT PRIMARY KEY,
    workflow_name TEXT NOT NULL,
    workflow_hash TEXT NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('stream', 'durable')),
    status TEXT NOT NULL CHECK (status IN ('running', 'waiting', 'completed', 'failed', 'cancelled')),
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    error_json TEXT
);

CREATE TABLE checkpoints (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    execution_id TEXT NOT NULL REFERENCES executions(id) ON DELETE CASCADE,
    node_id TEXT NOT NULL,
    port TEXT NOT NULL,
    item_id TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    content_type TEXT NOT NULL,
    payload BLOB NOT NULL,
    headers_json TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE(execution_id, node_id, port, item_id)
);

-- Delivery log: at-least-once + idempotency (ADR-07). A node boundary dispatch
-- is recorded here; replays consult this to avoid duplicate side effects.
CREATE TABLE deliveries (
    execution_id TEXT NOT NULL REFERENCES executions(id) ON DELETE CASCADE,
    node_id TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    dispatched_at INTEGER NOT NULL,
    acked_at INTEGER,
    PRIMARY KEY (execution_id, node_id, idempotency_key)
);

-- Inbound webhook dedup (trigger retries). trigger_id = trigger node id.
-- expires_at defaults to received_at + [retention].inbound_dedup_hours (72h, covers Stripe 3-day retries);
-- per-trigger override via dedup.ttl_hours.
CREATE TABLE inbound_dedup (
    trigger_id TEXT NOT NULL,
    dedup_key TEXT NOT NULL,
    execution_id TEXT NOT NULL,
    received_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    PRIMARY KEY (trigger_id, dedup_key)
);

CREATE TABLE timers (
    id TEXT PRIMARY KEY,
    execution_id TEXT NOT NULL REFERENCES executions(id) ON DELETE CASCADE,
    node_id TEXT NOT NULL,
    wake_at INTEGER,                 -- Unix ms for duration waits
    resume_token TEXT UNIQUE,        -- Non-null for WaitForWebhook resumes
    state TEXT NOT NULL CHECK (state IN ('pending', 'fired', 'cancelled')),
    -- exactly one of wake_at / resume_token
    CHECK ((wake_at IS NOT NULL) <> (resume_token IS NOT NULL))
);

-- node_state: scope-keyed. scope_key = execution_id for execution scope,
-- '' (empty) for workflow scope. Prevents cross-execution clobbering.
CREATE TABLE node_state (
    scope TEXT NOT NULL CHECK (scope IN ('execution', 'workflow')),
    scope_key TEXT NOT NULL,
    node_id TEXT NOT NULL,
    key TEXT NOT NULL,
    value BLOB NOT NULL,
    expires_at INTEGER,
    PRIMARY KEY (scope, scope_key, node_id, key)
);

CREATE INDEX idx_checkpoints_exec_node ON checkpoints(execution_id, node_id);
CREATE INDEX idx_timers_pending_wake ON timers(state, wake_at) WHERE state = 'pending';
CREATE INDEX idx_node_state_expiry ON node_state(expires_at) WHERE expires_at IS NOT NULL;
CREATE INDEX idx_inbound_dedup_expiry ON inbound_dedup(expires_at);
```

**Maintenance jobs** (run by a scheduler background task every 30s):

* Delete `timers` rows in state `fired`/`cancelled` older than `fired_retention` (default 1h).
* Delete `node_state` rows past `expires_at`.
* Delete `inbound_dedup` rows past `expires_at` (default 72h retention, covers Stripe 3-day retries).
* `PRAGMA wal_checkpoint(TRUNCATE)` when WAL exceeds a size threshold.

**Connection pooling:** one writer connection (serialized) + a small read pool (4) for UI queries, both `busy_timeout=5000`.

**Durable delivery protocol:** write `checkpoints` + `deliveries` rows in one transaction → dispatch downstream → mark `acked_at` on downstream success. Crash between write and ack replays the delivery; downstream nodes dedupe via `idempotency_key`.

---

## 6. Two-Way Sync Protocol (`meltink dev` ↔ Svelte Flow)

Served over a single WebSocket endpoint: `ws://127.0.0.1:3000/api/ws/sync`. Binds `127.0.0.1` by default; `meltink serve --bind <addr>` requires `--token` and refuses non-loopback bind without it (§7.5).

### 6.1 Typed Contracts (schemas referenced by §6.2)

```ts
// Compiled graph, produced by meltink-core from .meltink.yaml.
type GraphIR = {
  version: 1;
  name: string;
  mode: "stream" | "durable";
  trigger: NodeIR;
  nodes: NodeIR[]; // topologically ordered
  edges: EdgeIR[];
};
type NodeIR = { id: string; uses: string; with: Record<string, unknown>; credentials: Record<string, string>; egress: string[] };
type EdgeIR = { from: string; to: string; port?: string; overflow: "backpressure" | "drop-oldest" | "drop-newest" | "fail" };

// Canvas geometry (mirrors §3.3).
type LayoutFile = { version: 1; viewport: { x: number; y: number; zoom: number }; nodes: Record<string, { x: number; y: number }>; notes: { id: string; x: number; y: number; text: string }[] };

// Logic edits as typed ops on CST paths (NOT JSON Patch: must preserve comments/order).
type LogicPatch = { ops: LogicOp[] };
type LogicOp =
  | { op: "add_node"; node: NodeIR }
  | { op: "remove_node"; nodeId: string }
  | { op: "set_node_field"; nodeId: string; path: string; value: unknown }
  | { op: "add_edge"; edge: EdgeIR }
  | { op: "remove_edge"; from: string; to: string; port?: string };
```

### 6.2 Message Envelope

```ts
// Server -> Studio
type ServerEvent =
  | { type: "graph.loaded"; workflow: string; rev: string; graph: GraphIR; layout: LayoutFile }
  | { type: "graph.error"; workflow: string; message: string; line?: number }
  | { type: "exec.started"; executionId: string; workflow: string }
  | { type: "exec.item_tapped"; executionId: string; fromNode: string; port: string; itemPreview: unknown; count: number }
  | { type: "exec.node_status"; executionId: string; nodeId: string; status: "running" | "ok" | "error"; durationMs?: number }
  | { type: "exec.finished"; executionId: string; status: "completed" | "failed" };

// Studio -> Server
type ClientCommand =
  | { type: "graph.patch_logic"; workflow: string; baseRev: string; patch: LogicPatch }
  | { type: "graph.save_layout"; workflow: string; layout: LayoutFile }
  | { type: "exec.trigger_manual"; workflow: string; payload: unknown; pinnedInputs?: Record<string, unknown> }
  | { type: "exec.cancel"; executionId: string };
```

### 6.3 Conflict & Loop Prevention

* **Revision Hashing (`rev`):** SHA-256 of `.meltink.yaml`. If `baseRev` ≠ current disk hash when `graph.patch_logic` arrives, reject and send a fresh `graph.loaded` snapshot.
* **Echo Suppression:** when `meltink-cli` writes a canvas patch to disk, it records the resulting SHA-256 in a short-lived ignore set so `notify` does not re-broadcast the server's own write.
* **Debounced Layout Writes:** Svelte Flow drag events debounce 300ms before emitting `graph.save_layout`.
* **Patch application:** each `LogicOp` is applied to the `saphyr` CST by node id, preserving comments and key order; a failed op aborts the whole patch (atomic write via temp file + rename).

---

## 7. Security & Threat Model

### 7.1 Resource Limits

| Threat | Mitigation |
| --- | --- |
| **Memory Exhaustion (OOM)** | `StoreLimitsBuilder::new().memory_size(64 * 1024 * 1024)` per store (configurable per workflow), plus global `max_total_memory_bytes` admission (§2.2). |
| **Infinite CPU Loops** | `Config::epoch_interruption(true)`; background Tokio ticker increments epoch every 10ms. Each store sets `set_epoch_deadline(epoch_ticks_for(timeout))` per call so a node cannot overrun by more than one epoch tick; on deadline, the call traps and the item yields `node-error{kind:retryable}` or aborts per retry policy. |

### 7.2 SSRF & Egress

* **Egress allowlist (ADR-08):** reject any request whose host is not in `[egress].allow` ∩ `node.egress`. Checked before DNS.
* **Post-DNS validation:** resolve DNS first, validate every resolved `IpAddr`, connect directly to the validated IP (no re-resolve). Block: loopback `127.0.0.0/8`, `::1`; link-local `169.254.0.0/16`, `fe80::/10`; RFC1918 `10/8`, `172.16/12`, `192.168/16`; CGNAT `100.64/10`; `0.0.0.0/8`, `192.0.0.0/24`; multicast `224/4`, `ff00::/8`; unspecified `::`; and **IPv4-mapped IPv6** (`::ffff:0:0/96`, unwrap to v4 and re-check).
* **Redirects:** disabled by default (`max_redirects = 0`). If enabled, each hop is re-validated (allowlist + post-DNS) and the host must be in the allowlist.
* **DNS rebinding:** validated IP is pinned for the connection; TTL ignored for the request lifetime.

### 7.3 Credential & Secret Handling

* Guest nodes receive secrets only for aliases declared in `node.credentials`. `get-secret("api_key")` resolves through the node-local map `api_key → $cred.clearbit_key` to the vault entry `clearbit_key`. Undeclared aliases return `cred-error::unauthorized`.
* Credential vault (MVP): OS keyring via `keyring` crate, or encrypted file (age) fallback. Secrets never logged; `fields-json` is scrubbed against known secret values before persistence.
* OAuth refresh runs in a host worker; guests receive only short-lived `oauth-token` records.

### 7.4 Webhook Authenticity & Idempotency

* `core/webhook` supports `verify.scheme = hmac-sha256` with `secret`, `signature_header`, and `tolerance_secs` (replay window). Invalid signature → `401`, no execution.
* `dedup.header` records the inbound event id in `inbound_dedup`; a replay within retention returns the original `execution_id` and produces no new run.

### 7.5 Studio & API Exposure

* `meltink dev` binds `127.0.0.1` only.
* `meltink serve --bind <addr>` requires `--token`; WS and REST reject requests lacking the bearer token. Non-loopback bind without a token is refused at startup.

### 7.6 Supply Chain

* `meltink.lock` pins exact SHA-256 digests of every `.wasm` plugin artifact and the resolved `engine_version`/`schema_version`:

```toml
# meltink.lock
[[plugin]]
name = "core/http"
version = "0.1.0"
sha256 = "…"
[[plugin]]
name = "core/switch"
version = "0.1.0"
sha256 = "…"
```

* `meltink-runtime` refuses to load a mismatched digest in `serve` mode; `dev` warns and offers `--reinstall`.

---

## 8. Repository Layout & Crate Dependency Graph

```text
meltink/
├── Cargo.toml                  # Workspace root
├── wit/
│   └── meltink-engine.wit      # meltink:engine@0.1.0
├── crates/
│   ├── meltink-core/           # Graph IR, saphyr YAML CST, Kahn validator, egress policy
│   ├── meltink-storage/        # StorageBackend trait + SQLite WAL implementation
│   ├── meltink-runtime/        # Wasmtime 46+ WASI 0.3 host, SSRF + egress guard, quotas, AOT cache
│   ├── meltink-scripting/      # JSONata {{ expr }} engine (host-side, no JS eval)
│   ├── meltink-scheduler/      # Tokio streaming DAG + durable checkpoint runner + interpolation
│   ├── meltink-test/           # Host mock implementations for `meltink test`
│   └── meltink-cli/            # Binary: CLI commands, Axum server, WS sync, rust-embed
├── plugins/
│   ├── node-webhook/           # WASI 0.3 trigger-node (+ HMAC verify, dedup)
│   ├── node-http/              # WASI 0.3 action-node
│   ├── node-switch/            # WASI 0.3 action-node
│   ├── node-code-js/           # Wraps QuickJS compiled to wasm
│   └── node-log/               # Structured logger action-node
└── studio/                     # Svelte 5 + Svelte Flow + Vite (static build -> dist/)
```

**Strict Dependency Rules (Prevent Circular Crates):**

* `meltink-core` depends on nothing internal.
* `meltink-storage`, `meltink-runtime`, and `meltink-scripting` depend only on `meltink-core`.
* `meltink-scheduler` depends on `meltink-core`, `meltink-storage`, `meltink-runtime`, **and `meltink-scripting`** (interpolation, ADR-09).
* `meltink-test` depends on `meltink-core`, `meltink-runtime`, and `meltink-scheduler`.
* `meltink-cli` wires all crates together and embeds `studio/dist`.

---

## 9. Execution Plan (Spike-Gated, ~14 Weeks)

### Week 0 — Spike Gate (1–2 weeks, blocks everything)

Run §11 spikes A, B, C. Produce a throwaway proof-of-concept per spike. **No MVP code merges until each passes or the corresponding ADR is revised.**

### Phase 1: Core Engine & CLI Testing (Weeks 1–5 — Target: `v0.1.0`)

* **Week 1 — Foundation:** Cargo workspace, finalize `meltink-engine.wit`, `meltink-core` YAML CST parser + Kahn validator + interpolation type-check + unit tests.
* **Week 2 — WASI 0.3 Host:** `meltink-runtime` with Wasmtime `bindgen!`, `StoreLimits`, epoch deadlines, AOT cache, post-DNS SSRF + egress filter. Build `node-log` and `node-switch`.
* **Week 3 — Streaming Scheduler & Scripting:** bounded-channel DAG runner with per-edge overflow policy, cancellation, graceful shutdown. Build `node-http`, `node-webhook` (HMAC + dedup), `meltink-scripting` (JSONata).
* **Week 4 — Delivery Semantics & Test Runner:** `idempotency_key` plumbing end-to-end; `meltink-test` host mocks (HTTP, clock, credentials); `meltink run` / `meltink test`.
* **Week 5 — Hardening + v0.1 Exit:** fuzz the validator, cover mid-stream error handling, wire `meltink.lock`.
* **v0.1 Exit Criteria:** 5-node workflow runs end-to-end via `meltink run`; 10 mocked tests in CI under 100ms; a node that emits N items then errors is correctly reported as failed (not completed).

### Phase 2: Durability, Studio & Sync (Weeks 6–13 — Target: `v0.2.0`)

* **Week 6 — Durable Storage:** SQLite WAL backend, migrations, `deliveries`/`inbound_dedup`, maintenance jobs, connection pooling.
* **Week 7 — Durable Scheduler:** checkpoint + dispatch + ack protocol, `core/wait` timer resume loop, `POST /api/resume/<token>` ingress.
* **Week 8 — Sync Server & Shell:** Axum API + `notify` watcher + WS protocol + token auth. Svelte Flow shell rendering GraphIR + layout.
* **Week 9 — Read-Only Studio:** live payload tap drawer, node status, manual trigger with pinned inputs, single-node replay.
* **Week 10 — Two-Way Editing:** CST write-back via `LogicPatch`, echo suppression, conflict rejection.
* **Week 11 — Inspector & Data Pinning:** node inspector, data pinning UI, layout persistence polish.
* **Week 12 — Packaging & Perf:** embed `studio/dist`, single-binary footprint (<30MB idle), AOT cache warmup, quickstart docs.
* **Week 13 — Buffer / Launch:** bugfix, 30s VS Code ↔ Svelte Flow demo.
* **v0.2 Exit Criteria:** edits sync bidirectionally in <15ms; `kill -9` mid-workflow in `durable` mode resumes with zero lost items and no duplicate side effects (verified via idempotency-key dedup test).

> **Scope note:** the original 8-week estimate is not credible for async WASI 0.3 host + dual execution + CST bidirectional sync + live tap. If timeline is fixed, cut Week 10–11 (two-way editing) to a read-only v0.2 and ship write-back in v0.3.

---

## 10. Observability

* **Host spans:** `execution`, `node`, `wasm_call`, `http_request` (OpenTelemetry via `tracing` + `tracing-opentelemetry`).
* **Trace propagation:** W3C `traceparent` injected into outbound `wasi:http` requests; inbound webhook `traceparent` honored.
* **Guest tracing:** guests emit via `runtime.log` with `fields-json`; host attaches span context. No OTel ABI in guest for MVP.
* **Metrics (Prometheus `/metrics`):** executions started/completed/failed, items in flight, channel depth per edge, checkpoint writes/sec, timer backlog, memory per store.

---

## 11. Spike Gate (Go/No-Go before coding)

| Spike | Question | Pass criteria | On fail |
| --- | --- | --- | --- |
| **A — WASI 0.3 ABI** | Does stable (not nightly) Rust + Wasmtime 46 compile a component exporting `async func(...) -> result<stream<result<...>>, node-error>` with `stream` params and `future<u32>` params, and call it from a host with `wasi:http@0.3`? | A toy component runs: takes a stream in, yields tagged items out, honors cancel future, calls a mocked `wasi:http` client. | Reopen ADR-01; un-defer wasip2 poll-shim path; extend timeline. |
| **B — YAML CST** | Can `saphyr` parse `.meltink.yaml` → edit one node field → serialize with comments and key order intact, byte-stable on no-op? | Round-trip no-op is byte-identical; a `set_node_field` op changes exactly the intended span. | Switch to a custom minimal-YAML writer, or accept comment loss with a UI warning; reopen ADR-02. |
| **C — Svelte Flow** | Does `@xyflow/svelte` ship a runes-native Svelte 5 release that renders a 20-node graph with custom node components and live edge updates? | Demo canvas renders GraphIR + layout, drag persists, live `node_status` colors update. | Reopen ADR-05 (React Flow fallback) or pin Svelte 4. |
| **D — Toolchain pin** | Confirm `wasm32-wasip3` target, `wit-bindgen`, `wasm-tools` versions that interoperate with the chosen Wasmtime. | CI builds a wasip3 plugin and loads it in the host. | Pin versions explicitly in a `rust-toolchain.toml`; adjust ADR-01 scope. |

---

## 12. Pre-Development Checklist

* **Spike Gate (§11) passed or ADRs revised.**
* Reserve repo/crate names (`meltink`, `meltink-core`, `meltink-runtime`, …); Apache 2.0 `LICENSE`.
* CI: `cargo test`, `wasm32-wasip3` plugin builds, WIT validation (`wasm-tools component wit`), Studio build (`vite build`), schema-migration test.
* `rust-toolchain.toml` pinning the exact channel/targets proven in Spike D.
* Studio build pipeline: Bun + Vite + `@xyflow/svelte` → single static `dist/`.
* Credential vault backend chosen (keyring vs age) and documented.
* Retention defaults are set in `meltink.toml [retention]` (§3.1): `fired_timer_hours = 1`, `inbound_dedup_hours = 72`.
