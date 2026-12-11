# Roadmap v0.3+

Status: Draft. Owner: PM. Post-MVP direction; not commitments.

> **The 100/10 arc (see `28-gtm-and-positioning.md`, `29-open-standard.md`):** every phase below feeds one of five compounding flywheels — open standard, ecosystem, git virality, embedding, trust. Linear feature work that feeds none of them is deprioritized.

## v0.3 — Editing completeness
- Two-way editing if cut from v0.2 (CST write-back, inspector edits, data pinning UI).
- Node inspector polish; expression preview.
- `meltink export --execution` (GDPR export).
- Improved retry UX in Studio.

## v0.4 — ABI breadth
- WASI 0.2 fallback loader (un-deferred poll-shim path) for non-Rust ecosystems.
- Tier-2 plugin languages (Go/TS via component toolchains).
- Plugin config UI generation from schema (already) + validation preview.

## v0.5 — Storage scale
- Postgres backend behind `StorageBackend` trait.
- Multi-worker with `FOR UPDATE SKIP LOCKED` timer claiming.
- Larger checkpoint payloads (object store reference instead of inline BLOB).

## v0.6 — Control plane / worker split
- Stateless workers; control plane owns DB.
- Horizontal fan-out of durable executions.
- Worker health + placement.

## Post-v0.6 (exploratory)
- Plugin registry / marketplace (signed, digest-pinned).
- Sub-workflow composition.
- Scheduled triggers (cron) as a built-in trigger.
- Multi-tenant hosting (separate product; conflicts with local-first ethos — evaluate).
- Exactly-once for a restricted node class (transactional outbox) — only if a real use case demands it.

## Explicitly deferred forever (unless re-decided)
- Multi-tenant SaaS in the single binary.
- Arbitrary host-eval JS (security).
- WASI 0.1.

## Sequencing rationale

Durability + Studio land in v0.2 (risk first). ABI breadth (v0.4) only after the wasip3 core is proven in the wild. Storage scale (v0.5) only when single-node SQLite is a real bottleneck.
