# ADR-03 — Dual-Mode Execution

- Status: Proposed
- Date: 2026-12-08
- Deciders: TL

## Context

High-throughput pipes (LLM, webhook glue) must run at wire speed without DB write amplification. Multi-day workflows must survive restarts and support data pinning/replay. One execution model cannot serve both well.

## Decision

Support `mode: stream` (ephemeral Tokio channels, no persistence) and `mode: durable` (SQLite checkpointed event log). Both live in `meltink-scheduler` behind a common `NodeExecutor` trait.

## Alternatives considered

- **Durable-only** — safe but slow (checkpoint every boundary). Rejected for high-throughput.
- **Stream-only** — fast but loses runs on restart. Rejected for multi-day workflows.

## Consequences

- Positive: right tool per workload; shared executor trait.
- Negative: two execution paths to build and test; durable delivery semantics (see ADR-07) apply only to durable mode.
- `mode` must be explicit (fail closed if omitted).
