# Meltink — Pre-Development Technical Documentation

| Metadata | Specification |
| --- | --- |
| **Project** | Meltink (Git-Native Streaming Workflow Engine) |
| **Document Status** | Pre-Development Freeze (MVP v0.1–v0.2) |
| **License** | Apache 2.0 |
| **Core Stack** | Rust (Edition 2024), Tokio, Wasmtime 46+, WASI 0.3.x, SQLite (WAL), Axum, Svelte 5, Svelte Flow |
| **Target Distribution** | Single static binary (`meltink`) with embedded Studio UI (`rust-embed`) |

---

## 1. Architecture Decision Records (ADRs)

| ADR | Decision | Rationale | Trade-Off Accepted |
| --- | --- | --- | --- |
| **ADR-01: WASI 0.3-Only MVP** | Target `wasi:http@0.3` and `wasi:clocks@0.3` exclusively; defer WASI 0.2 fallback to v0.4+. | Eliminates `wasi:io/poll` shims and dual-ABI loader complexity; gives native `async`, `stream`, and `future` across every node boundary. | Early Tier-1 compiled plugins are Rust-first (`wasm32-wasip3`); non-Rust SaaS logic relies on inline QuickJS and declarative HTTP nodes. |
| **ADR-02: Git-Native Split Files** | Store workflow logic in `.meltink.yaml` and canvas geometry in `.layout/<name>.layout.json`. | Keeps PR diffs clean and human-reviewable; dragging nodes on the canvas never pollutes logic commits. | Requires a bidirectional sync engine and comment-preserving YAML serialization in `meltink dev`. |
| **ADR-03: Dual-Mode Execution** | Support explicit `mode: stream` (ephemeral Tokio channels) and `mode: durable` (SQLite checkpointed event log). | High-throughput LLM/webhook pipes run at wire speed without DB write amplification; multi-day workflows survive restarts and support data pinning. | Two execution paths inside `meltink-scheduler` sharing a common `NodeExecutor` trait. |
| **ADR-04: Single Tagged Output Stream** | Action nodes return `stream<routed-item>` where each item carries a `port: string` tag. | Unifies linear transforms, `If/Switch` routers, and `"error"` dead-letter ports under one WASI signature with clean backpressure. | Router task must inspect `port` per item and fan out via `Arc<Item>` clones. |
| **ADR-05: Svelte 5 + Svelte Flow** | Build Studio UI in Svelte 5 + Svelte Flow, compiled to static assets embedded in `meltink-cli`. | Small bundle size keeps the single binary lean; Svelte 5 runes handle high-frequency live edge/token WebSocket updates without VDOM overhead. | Smaller third-party node component ecosystem than React Flow. |
| **ADR-06: Alias-Only Credentials** | Workflows reference `$cred.<alias>`; host resolves secrets and performs OAuth refresh outside Wasm. | Compromised or untrusted Wasm plugins never touch raw OAuth client secrets or refresh tokens. | Host must maintain a credential vault and OAuth refresh worker. |

---

## 2. System Architecture & Runtime Boundaries

Meltink runs as a single binary in local development (`meltink dev`) and single-node production (`meltink serve`), with clean trait boundaries to split the Control Plane and Stateless Workers later.

### 2.1 Core Subsystems

1. **Ingestion & Trigger Layer (`meltink-cli` / Axum):** Terminates inbound HTTP webhooks, routes them to trigger Wasm components (`trigger.on-webhook`), and manages long-lived polling triggers (`trigger.subscribe`) with graceful shutdown futures.
2. **Compiler & Validator (`meltink-core`):** Parses `.meltink.yaml` into a typed Graph IR, validates DAG acyclicity via Kahn's algorithm, resolves `$cred.*` aliases, and validates node configs against each plugin's `node-spec` JSON Schema.
3. **Scheduler (`meltink-scheduler`):**
* *Stream Mode:* Allocates one bounded `tokio::sync::mpsc::channel` per node (and one per upstream port on Merge/Zip nodes to prevent diamond deadlocks), spawns each node in a `JoinSet`, and taps sampled payloads asynchronously to the UI/log store.
* *Durable Mode:* Persists each node boundary output to SQLite WAL before dispatching downstream. On `Wait(duration)` or `WaitForWebhook`, writes a resume row to `timers` and drops the Wasmtime `Store` immediately.


4. **Sandbox Runtime (`meltink-runtime`):** Instantiates pre-compiled Wasmtime `Component` artifacts per execution, bridges Tokio channels to WASI 0.3 `StreamProducer` / `StreamReader`, enforces memory/CPU limits, and intercepts `wasi:http` for SSRF filtering and OpenTelemetry tracing.
5. **Studio & Sync Engine (`meltink-cli` + `studio/`):** Watches `workflows/` via `notify`, pushes graph diffs over WebSockets to Svelte Flow, and writes canvas mutations back to `.meltink.yaml` (logic) and `.layout/*.layout.json` (coordinates).

---

## 3. Core Specifications & File Schemas

### 3.1 Project Manifest (`meltink.toml`)

```toml
[project]
name = "acme-automations"
engine_version = "0.1"

[storage]
driver = "sqlite"
path = ".meltink/state.db"

[plugins]
"core/http" = "0.1.0"
"core/switch" = "0.1.0"
"core/code-js" = "0.1.0"
"core/webhook" = "0.1.0"
"core/log" = "0.1.0"

```

### 3.2 Workflow Definition (`workflows/<name>.meltink.yaml`)

```yaml
version: 1
name: Stripe Onboarding
mode: durable # "stream" | "durable"

settings:
  timeout_ms: 30000
  default_buffer_size: 64
  retry_policy:
    max_attempts: 3
    initial_backoff_ms: 500
    multiplier: 2.0

trigger:
  id: on_checkout
  uses: core/webhook@0.1.0
  with:
    path: /hooks/stripe
    method: POST

nodes:
  - id: enrich_customer
    uses: core/http@0.1.0
    from: on_checkout
    credentials:
      api_key: $cred.clearbit_key
    with:
      method: GET
      url: "https://api.clearbit.com/v2/people/find?email={{ $item.body.email }}"

  - id: route_tier
    uses: core/switch@0.1.0
    from: enrich_customer
    with:
      cases:
        enterprise: "{{ $item.body.company.employees >= 500 }}"
        default: true

  - id: log_enterprise
    uses: core/log@0.1.0
    from: route_tier.enterprise
    with:
      level: info
      message: "Enterprise signup: {{ $item.body.company.name }}"

```

### 3.3 Canvas Layout Sidecar (`workflows/.layout/<name>.layout.json`)

```json
{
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

---

## 4. WIT Contract (`wit/meltink-engine.wit`)

Locked MVP contract for WASI 0.3-only plugins:

```wit
package meltink:engine@0.1.0;

interface types {
  record item {
    id: string,
    content-type: string,
    payload: list<u8>,
    headers: list<tuple<string, string>>,
  }

  record routed-item {
    port: string,
    data: item,
  }

  enum error-kind { retryable, rate-limited, auth-failed, invalid-config, fatal }

  record node-error {
    kind: error-kind,
    message: string,
    retry-after-ms: option<u64>,
    item-id: option<string>,
  }

  record port-spec { name: string, label: string, description: option<string> }

  record node-spec {
    id: string,
    version: string,
    display-name: string,
    config-schema-json: string,
    input-ports: list<port-spec>,
    output-ports: list<port-spec>,
    required-credentials: list<string>,
  }
}

interface credentials {
  enum cred-error { not-found, unauthorized, refresh-failed }
  record oauth-token { access-token: string, token-type: string, expires-at-unix: option<u64> }

  get-secret: async func(alias: string) -> result<string, cred-error>;
  get-oauth-token: async func(alias: string) -> result<oauth-token, cred-error>;
}

interface runtime {
  enum log-level { debug, info, warn, error }
  record execution-meta { workflow-id: string, execution-id: string, node-id: string, attempt: u32 }

  log: func(level: log-level, message: string, fields-json: option<string>);
  get-state: async func(key: string) -> result<option<list<u8>>, string>;
  set-state: async func(key: string, value: list<u8>, ttl-seconds: option<u64>) -> result<_, string>;
}

interface action {
  use types.{item, routed-item, node-error, node-spec};
  use runtime.{execution-meta};

  describe: func() -> node-spec;
  execute: async func(
    meta: execution-meta,
    config-json: list<u8>,
    input: stream<item>,
  ) -> result<stream<routed-item>, node-error>;
}

interface trigger {
  use types.{item, node-error, node-spec};
  use runtime.{execution-meta};

  record webhook-request { method: string, path: string, headers: list<tuple<string, string>>, body: list<u8> }
  record webhook-response { status: u16, headers: list<tuple<string, string>>, body: list<u8> }

  describe: func() -> node-spec;
  subscribe: async func(meta: execution-meta, config-json: list<u8>, cancel: future) -> result<stream<item>, node-error>;
  on-webhook: async func(meta: execution-meta, config-json: list<u8>, req: webhook-request) -> result<tuple<webhook-response, list<item>>, node-error>;
}

world base-capabilities {
  import runtime;
  import credentials;
  import wasi:http/client@0.3.0;
  import wasi:clocks/monotonic-clock@0.3.0;
  import wasi:clocks/wall-clock@0.3.0;
}

world action-node { include base-capabilities; export action; }
world trigger-node { include base-capabilities; export trigger; }

```

---

## 5. Storage Schema (SQLite WAL — `meltink-storage`)

Designed behind a `StorageBackend` Rust trait so Postgres can be added in Phase 3 without changing scheduler logic.

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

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
    content_type TEXT NOT NULL,
    payload BLOB NOT NULL,
    headers_json TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE(execution_id, node_id, port, item_id)
);

CREATE TABLE timers (
    id TEXT PRIMARY KEY,
    execution_id TEXT NOT NULL REFERENCES executions(id) ON DELETE CASCADE,
    node_id TEXT NOT NULL,
    wake_at INTEGER,                 -- Unix ms for duration waits
    resume_token TEXT UNIQUE,        -- Non-null for WaitForWebhook resumes
    state TEXT NOT NULL CHECK (state IN ('pending', 'fired', 'cancelled'))
);

CREATE TABLE node_state (
    workflow_name TEXT NOT NULL,
    node_id TEXT NOT NULL,
    key TEXT NOT NULL,
    value BLOB NOT NULL,
    expires_at INTEGER,
    PRIMARY KEY (workflow_name, node_id, key)
);

CREATE INDEX idx_checkpoints_exec_node ON checkpoints(execution_id, node_id);
CREATE INDEX idx_timers_pending_wake ON timers(state, wake_at) WHERE state = 'pending';

```

---

## 6. Two-Way Sync Protocol (`meltink dev` ↔ Svelte Flow)

Served over a single WebSocket endpoint: `ws://127.0.0.1:3000/api/ws/sync`.

### 6.1 Message Envelope (TypeScript Contract for `studio/`)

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

### 6.2 Conflict & Loop Prevention

* **Revision Hashing (`rev`):** Computed as the SHA-256 hash of `.meltink.yaml`. If `baseRev` does not match the current disk hash when a `graph.patch_logic` arrives, the server rejects the patch and sends a fresh `graph.loaded` snapshot.
* **Echo Suppression:** When `meltink-cli` writes a canvas patch to disk, it records the resulting SHA-256 hash in a short-lived ignore set so `notify` does not re-broadcast the server's own write back to the browser.
* **Debounced Layout Writes:** Svelte Flow node drag events debounce 300ms on the client before emitting `graph.save_layout`, preventing disk thrashing during drag operations.

---

## 7. Security & Threat Model

| Threat Vector | Host Mitigation in `meltink-runtime` |
| --- | --- |
| **Memory Exhaustion (OOM)** | Every Wasmtime `Store` attaches `StoreLimitsBuilder::new().memory_size(64 * 1024 * 1024)` (64MB default, configurable per workflow). |
| **Infinite CPU Loops** | Enable `Config::epoch_interruption(true)` with a background Tokio ticker incrementing the engine epoch every 10ms; stores yield asynchronously and abort when execution timeout expires. |
| **SSRF & DNS Rebinding** | Custom `wasi:http/client` host hook resolves DNS first, validates the resolved `IpAddr` is **not** loopback (`127.0.0.0/8`, `::1`), link-local (`169.254.0.0/16`, `fe80::/10`), or RFC1918 private space, and connects directly to the validated socket IP. |
| **Credential Exfiltration** | Guest nodes only receive secrets for aliases explicitly declared in `node.credentials` inside `.meltink.yaml`. Undeclared aliases return `cred-error::unauthorized`. |
| **Supply-Chain Tampering** | `meltink.lock` pins exact SHA-256 digests of every `.wasm` plugin binary; `meltink-runtime` refuses to load mismatched artifacts in `serve` mode. |

---

## 8. Repository Layout & Crate Dependency Graph

```text
meltink/
├── Cargo.toml                  # Workspace root
├── wit/
│   └── meltink-engine.wit      # meltink:engine@0.1.0
├── crates/
│   ├── meltink-core/           # Zero runtime deps: Graph IR, YAML CST, Kahn validator
│   ├── meltink-storage/        # StorageBackend trait + SQLite WAL implementation
│   ├── meltink-runtime/        # Wasmtime 46+ WASI 0.3 host, SSRF guard, quotas
│   ├── meltink-scripting/      # Embedded QuickJS Wasm + {{ expr }} engine
│   ├── meltink-scheduler/      # Tokio streaming DAG + durable checkpoint runner
│   ├── meltink-test/           # Host mock implementations for `meltink test`
│   └── meltink-cli/            # Binary: CLI commands, Axum server, WS sync, rust-embed
├── plugins/
│   ├── node-webhook/           # WASI 0.3 trigger-node
│   ├── node-http/              # WASI 0.3 action-node
│   ├── node-switch/            # WASI 0.3 action-node
│   ├── node-code-js/           # Wraps QuickJS runtime
│   └── node-log/               # Structured logger action-node
└── studio/                     # Svelte 5 + Svelte Flow + Vite (static build -> dist/)

```

**Strict Dependency Rules (Prevent Circular Crates):**

* `meltink-core` depends on nothing internal.
* `meltink-storage`, `meltink-runtime`, and `meltink-scripting` depend only on `meltink-core`.
* `meltink-scheduler` depends on `meltink-core`, `meltink-storage`, and `meltink-runtime`.
* `meltink-test` depends on `meltink-core`, `meltink-runtime`, and `meltink-scheduler`.
* `meltink-cli` wires all crates together and embeds `studio/dist`.

---

## 9. 8-Week MVP Execution Plan

### Phase 1: Core Engine & CLI Testing (Weeks 1–4 — Target: `v0.1.0`)

* **Week 1 — Foundation:** Initialize Cargo workspace, finalize `meltink-engine.wit`, implement `meltink-core` YAML parser + Kahn DAG validator + unit tests.
* **Week 2 — WASI 0.3 Host:** Implement `meltink-runtime` with Wasmtime 46+ `bindgen!`, `StoreLimits`, epoch interruption, and post-DNS SSRF HTTP filter. Build `node-log` and `node-switch` in `plugins/`.
* **Week 3 — Streaming Scheduler & Scripting:** Implement `meltink-scheduler` bounded-channel DAG runner with multi-port fan-out and cancellation. Build `node-http`, `node-webhook`, and `meltink-scripting` (`{{ expr }}` + QuickJS).
* **Week 4 — Offline Test Runner:** Implement `meltink-test` host mocks (HTTP, clock, credentials) and CLI commands `meltink run` and `meltink test`.
* **v0.1 Exit Criteria:** A 5-node workflow executes end-to-end via `meltink run`, and 10 mocked unit tests execute in GitHub Actions in under 100ms.

### Phase 2: Svelte Flow Studio & Durability (Weeks 5–8 — Target: `v0.2.0`)

* **Week 5 — Durable Storage & Checkpointing:** Implement `meltink-storage` SQLite WAL backend, `mode: durable` checkpointing in `meltink-scheduler`, and `core/wait` timer resume loop.
* **Week 6 — Sync Server & Svelte Flow Shell:** Build Axum API + `notify` file watcher + WebSocket sync protocol in `meltink-cli`. Scaffold `studio/` in Svelte 5 + Svelte Flow rendering `.meltink.yaml` + `.layout.json`.
* **Week 7 — Two-Way Editing & Inspector:** Implement CST YAML write-back on canvas edits, live payload tap drawer, data pinning, and single-node replay.
* **Week 8 — Packaging & Launch Polish:** Embed `studio/dist` via `rust-embed`, verify single-binary RAM footprint (less than 30MB idle), write quickstart docs, and record the 30-second VS Code ↔ Svelte Flow launch demo.
* **v0.2 Exit Criteria:** Edits sync bidirectionally between VS Code and Svelte Flow in under 15ms; killing the binary mid-workflow (`kill -9`) in `durable` mode resumes cleanly on restart with zero lost items.

---

## 10. Pre-Development Checklist (Day-1 Blockers to Clear)

* Verify local toolchain: Rust nightly/stable supporting `wasm32-wasip3` target, `wasmtime` 46+, `wit-bindgen`, and `wasm-tools`.
* Confirm `studio/` build pipeline: Node/Bun + Vite + `@xyflow/svelte` (Svelte 5 compatible release) outputting a single static `dist/` directory.
* Reserve repo/crate names (`meltink`, `meltink-core`, `meltink-runtime`, etc.) and set up Apache 2.0 `LICENSE` + CI workflow (`.github/workflows/ci.yml` running `cargo test` + `wasm32-wasip3` plugin builds).
