# ADR-04 — Single Tagged Output Stream

- Status: Proposed
- Date: 2026-12-08
- Deciders: TL

## Context

Nodes range from linear transforms to routers (`If/Switch`) to error dead-letter paths. Giving each a different output signature multiplies host-side plumbing.

## Decision

Every action node returns a stream of `routed-item { port, data }`. The `port` tag unifies transforms, routers, and the reserved `"error"` dead-letter port under one signature. Per-item errors are carried inside the stream as `result<routed-item, node-error>`; premature stream end without success is treated as node failure.

## Alternatives considered

- **Typed multi-output per node** — clean types, heavy host plumbing per node shape. Rejected.
- **Separate error channel** — two streams to multiplex; rejected in favor of tagged items + inner result.

## Consequences

- Positive: one contract for all nodes; clean backpressure.
- Negative: router must inspect `port` per item and fan out `Arc<Item>` clones; backpressure policy must be explicit per edge (`backpressure`/`drop-*`/`fail`) to avoid head-of-line blocking.
