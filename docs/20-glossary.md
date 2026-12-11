# Glossary

Terse shared vocabulary. Keep alphabetical.

- **action node** — wasm component exporting the `action` world (`describe` + `execute`).
- **at-least-once** — durable delivery guarantee; duplicates possible, neutralized by idempotency (ADR-07).
- **backpressure** — an edge policy where the router blocks on a full downstream channel (slowest-consumer-wins).
- **checkpoint** — persisted node-boundary output row in `checkpoints`.
- **CST** — concrete syntax tree; preserves comments/order for YAML round-trip.
- **dead-letter** — the reserved `"error"` port carrying non-retried item errors.
- **delivery** — a recorded dispatch of an item to a node, keyed by `idempotency_key`, in `deliveries`.
- **durable mode** — `mode: durable`; SQLite checkpointed, survives restarts.
- **egress allowlist** — per-node host allowlist enforced before DNS (ADR-08).
- **execution** — one run of a workflow; identified by `execution_id`.
- **expression** — `{{ ... }}` JSONata snippet, host-evaluated (ADR-09).
- **GraphIR** — compiled, validated, topologically ordered graph (`06-graph-ir-and-logicpatch.md`).
- **idempotency_key** — stable per-item key for dedup across retries/resume.
- **item** — the unit of data flowing between nodes (`item` in WIT).
- **layout** — `.layout/<name>.layout.json`; canvas geometry.
- **LogicPatch** — typed CST edit ops from the canvas.
- **node-spec** — node metadata from `describe` (ports, config schema, egress).
- **overflow policy** — behavior when a node's inbound channel is full: `backpressure` | `drop-oldest` | `drop-newest` | `fail`. Authored per consumer node; each edge inherits `target.overflow ?? settings.default_overflow`.
- **pin** — override a node's input with fixed data for replay/debug.
- **port** — named output of a node; items are tagged with `port`.
- **rev** — SHA-256 of `.meltink.yaml`; used for conflict detection.
- **routed-item** — `{ port, data }`; the output unit of action nodes.
- **scope** — `node_state` scope: `execution` or `workflow`.
- **spike** — timeboxed Week-0 proof-of-concept (`03-spike-plan.md`).
- **stream mode** — `mode: stream`; ephemeral Tokio channels, no persistence.
- **tap** — sampled live item preview streamed to the Studio run drawer.
- **trigger node** — wasm component exporting the `trigger` world.
- **vault alias** — `$cred.<alias>` reference resolved host-side.
- **WaitForWebhook** — `core/wait` webhook mode; parks execution until `POST /api/resume/<token>`.
- **WASI 0.3** — the only supported component ABI in MVP (spike-gated).
