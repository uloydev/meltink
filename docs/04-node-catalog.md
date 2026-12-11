# Node Catalog (v1)

Status: Draft. Owner: TL. Authoritative contract for built-in nodes. Every node's `node-spec` (returned by `describe`) must match this doc. Schemas are JSON Schema draft 2020-12.

## Launch node set (target 25–30)

A 5-node demo is not an ecosystem. The v0.1 launch set (deeply specified below for the core five; the rest follow the same pattern):

**Core (spec'd here):** `core/webhook`, `core/http`, `core/switch`, `core/log`, `core/code-js`, `core/wait`.
**Data:** `core/json` (path/extract/merge), `core/csv`, `core/template`, `core/dedupe`, `core/rate-limit`, `core/retry`.
**Integration:** `core/smtp`, `core/slack`, `core/discord`, `core/postgres`, `core/s3`.
**AI:** `core/llm` ([OI]/Anthropic HTTP), `core/embeddings`, `core/vector-upsert`.
**Control:** `core/cron` (trigger), `core/subworkflow`, `core/form-approval`, `core/delay`.
**Sink:** `core/emit` (terminal), `core/assert` (test-only).

Rule: every node added here must have a config schema, declared ports, `required-egress`/`required-credentials`, and a fixture. Out-quality n8n on the durable/webhook/AI axis; do not chase its 400-connector count.

## Common conventions
- `with` = config object (validated against `config-schema-json`).
- `from` = upstream node id, or a list of ids for fan-in; `from: node.port` selects a port.
- `join` = `merge` (default) or `zip` when a node has multiple inbound edges.
- `credentials` = node-local alias → `$cred.vault_alias` map.
- `egress` = allowed outbound hosts (∩ project allowlist).
- `overflow` = consumer-node policy for inbound channels: `backpressure` (default) | `drop-oldest` | `drop-newest` | `fail`.
- Ports: `"out"` for linear nodes; `"error"` is reserved for per-item dead-letter.

---

## core/webhook (trigger)

`world trigger-node`. Source of executions.

> **HMAC verification is host-side**, in the ingestion layer (`draft-doc.md` §2.1, §7.4), *before* the wasm trigger is invoked. The trigger receives an already-verified request. The `verify.secret` is a **node-local credential alias** resolved by the host from `trigger.credentials`; it is never passed into the guest.

Config:
```json
{
  "type": "object",
  "required": ["path", "method"],
  "properties": {
    "path": { "type": "string", "pattern": "^/" },
    "method": { "enum": ["GET", "POST", "PUT", "PATCH", "DELETE"] },
    "verify": {
      "type": "object",
      "properties": {
        "scheme": { "enum": ["hmac-sha256"] },
        "secret": { "type": "string", "description": "node-local alias from trigger.credentials" },
        "signature_header": { "type": "string" },
        "tolerance_secs": { "type": "integer", "minimum": 0 }
      },
      "required": ["scheme", "secret", "signature_header"]
    },
    "dedup": {
      "type": "object",
      "properties": {
        "header": { "type": "string" },
        "ttl_hours": { "type": "integer", "minimum": 1, "description": "default from [retention].inbound_dedup_hours" }
      }
    }
  }
}
```

Output ports: `"out"` (accepted items).
Behavior: host verifies HMAC over raw body before dispatch; rejects invalid with `401` (no execution). Host records `dedup.header` value in `inbound_dedup` (keyed by trigger id); a replay within TTL returns the original `execution_id`, no new run.
Errors: `invalid-config` (bad path/method), `auth-failed` (bad signature, host-generated).

---

## core/http (action)

`world action-node`. Outbound HTTP via the host-provided `meltink:engine/http` interface (ADR-10), which enforces egress + SSRF host-side.

Config:
```json
{
  "type": "object",
  "required": ["method", "url"],
  "properties": {
    "method": { "enum": ["GET", "POST", "PUT", "PATCH", "DELETE"] },
    "url": { "type": "string" },
    "headers": { "type": "object", "additionalProperties": { "type": "string" } },
    "body": {},
    "timeout_ms": { "type": "integer", "minimum": 1 },
    "max_redirects": { "type": "integer", "minimum": 0, "default": 0 },
    "idempotency": {
      "type": "object",
      "properties": { "header": { "type": "string", "default": "Idempotency-Key" } },
      "description": "On mutating methods (POST/PUT/PATCH/DELETE), the node forwards item.idempotency-key in this header so host replay is safe (ADR-07)."
    }
  }
}
```

Output ports: `"out"`, `"error"`.
Behavior: URL supports `{{ }}` interpolation; **the egress check runs on the post-interpolation URL host** (allowlisted or rejected pre-flight). Response item payload = body; `content-type` set from response. **Idempotency:** for mutating methods, the outbound request carries `item.idempotency-key` in the `idempotency.header` (default `Idempotency-Key`); a durable replay therefore de-duplicates at the remote if it honors the header. For remotes that ignore it, treat the node as at-least-once.
Errors: `rate-limited` (429, honors `Retry-After` → `retry-after-ms`), `retryable` (5xx, network), `auth-failed` (401/403), `fatal` (4xx other).

---

## core/switch (action)

`world action-node`. Routes items by per-item JSONata condition.

Config:
```json
{
  "type": "object",
  "required": ["cases"],
  "properties": {
    "cases": {
      "type": "array",
      "minItems": 1,
      "items": {
        "type": "object",
        "required": ["name", "when"],
        "properties": {
          "name": { "type": "string", "pattern": "^[a-z][a-z0-9_]*$" },
          "when": { "type": "string", "description": "JSONata boolean expression, evaluated per item" }
        }
      },
      "description": "Ordered list; first truthy `when` wins. Order is authoritative (do not rely on map key order)."
    }
  }
}
```

Output ports: one per `case.name`, plus `"error"`.
Behavior:
- Cases are evaluated **in-node, per item**, in list order; first truthy `when` emits the item on that case's port.
- `when` values are **not** host-interpolated (`{{ }}` does not apply here) — they are JSONata expressions the node evaluates against `$item`.
- **No match:** item is emitted on `"error"` with `node-error{kind: fatal, message: "no case matched"}` if an `"error"` edge is connected; otherwise the execution fails (fail-closed). No silent drop.
- **Name rules:** `case.name` must match `^[a-z][a-z0-9_]*$` and must not collide with reserved port names (`out`, `error`, `default`, `timeout`). Validated at load.
Errors: `invalid-config` (bad expression, invalid/reserved/duplicate name).

---

## core/log (action)

`world action-node`. Structured logging.

Config:
```json
{
  "type": "object",
  "required": ["level", "message"],
  "properties": {
    "level": { "enum": ["debug", "info", "warn", "error"] },
    "message": { "type": "string" },
    "fields": { "type": "object" }
  }
}
```

Output ports: `"out"` (pass-through).
Behavior: `message`/`fields` support `{{ }}`; emits via `runtime.log`; host scrubs known secret values before persisting.

---

## core/code-js (action)

`world action-node`. Wraps QuickJS compiled to wasm. Runs user JS in-guest.

Config:
```json
{
  "type": "object",
  "required": ["source"],
  "properties": {
    "source": { "type": "string", "description": "JS body. Receives `item`, returns item or {port, item}." },
    "timeout_ms": { "type": "integer", "minimum": 1 },
    "memory_bytes": { "type": "integer", "minimum": 16777216, "default": 268435456, "description": "Per-store limit; QuickJS needs more than the 64MB global default." }
  }
}
```

Output ports: `"out"`, `"error"`.
Behavior: JS runs inside the wasm sandbox (not host eval). Return `{ port, item }` to route; return `item` to emit on `"out"`. No network/FS access. Default store limit **256 MB** (not 64 MB) because the QuickJS runtime and heap live inside the store; this counts against `max_total_memory_bytes`.
Errors: `invalid-config` (syntax), `fatal` (thrown), `retryable` (timeout).

---

## core/wait (builtin, durable only)

Host-implemented node (not a wasm artifact; no digest in `meltink.lock`).

Config:
```json
{
  "type": "object",
  "oneOf": [
    { "required": ["duration_ms"] },
    { "required": ["webhook"] }
  ],
  "properties": {
    "duration_ms": { "type": "integer", "minimum": 0 },
    "webhook": {
      "type": "object",
      "properties": {
        "expires_ms": { "type": "integer" },
        "expose_state_key": { "type": "string", "description": "If set, the resume URL is written to execution state under this key." }
      }
    }
  }
}
```

Output ports: `"waiting"` (webhook mode: emits `{ resume_url, resume_token, expires_at }` before parking), `"out"` (resumed payload, or timer fired), `"timeout"` (webhook expiry).

Behavior:
- **Token is host-generated**, high-entropy (≥128-bit, base64url). It is **never** user-supplied (prevents capability-URL guessing).
- `duration_ms`: write `timers` row (`wake_at`), drop the Wasmtime `Store`; on wake, resume.
- `webhook`: generate token, write `timers` row (`resume_token`), emit the `"waiting"` item, dispatch it downstream, **then** park (after the waiting item is acked). Resume via `POST /api/resume/<token>`; the posted body becomes the `"out"` item. If `expose_state_key` is set, the URL is also written to execution state.
- **Barrier:** no in-flight items are lost; all upstream items reach the wait boundary before it parks.
Errors: `invalid-config`; in stream mode this node is rejected at load.

---

## Port naming rules

- `"out"` — default single output.
- `"error"` — reserved dead-letter port; carries `node-error` payloads (see `08-error-model-and-retry.md`).
- Router nodes (`core/switch`) expose one port per `case.name`.
- Port names are `^[a-z][a-z0-9_]*$`.

## Adding a node

1. Implement `describe` + `execute` per `../wit/meltink-engine.wit`.
2. Add config JSON Schema (draft 2020-12) matching this doc.
3. Declare `required-credentials` and `required-egress` in `node-spec`.
4. Add a test fixture under `tests/` (see `10-testing-strategy.md`).
5. Pin digest in `meltink.lock`.
