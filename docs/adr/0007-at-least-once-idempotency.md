# ADR-07 — At-Least-Once Delivery + Idempotency Keys

- Status: Proposed
- Date: 2026-12-08
- Deciders: TL

## Context

Durable mode checkpoints a node boundary and then dispatches downstream. Checkpoint write and downstream dispatch cannot be one atomic step across the wasm boundary. Exactly-once is therefore unattainable in this architecture.

## Decision

Durable mode guarantees **at-least-once** delivery per node boundary. Every item carries a stable `idempotency_key`; side-effecting nodes MUST dedupe on it. The host records dispatches in a `deliveries` table and acks on downstream success; pending deliveries are replayed on resume.

## Alternatives considered

- **Exactly-once via distributed transaction** — impossible across the boundary; rejected.
- **At-most-once (drop on crash)** — loses items; rejected.

## Consequences

- Positive: honest, achievable contract; zero lost items.
- Negative: duplicates possible; nodes own dedup responsibility.
- **Requires:** `idempotency_key` in WIT `item`; `deliveries` table; resume replay of unacked deliveries.
