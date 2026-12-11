# Storage Backend Trait

Status: Draft. Owner: TL. `meltink-storage` exposes a trait so Postgres can be added in Phase 3 without touching the scheduler.

## 1. Trait surface

```rust
#[async_trait]
pub trait StorageBackend: Send + Sync {
    // Executions
    async fn create_execution(&self, e: NewExecution) -> Result<ExecutionId>;
    async fn get_execution(&self, id: &ExecutionId) -> Result<Option<Execution>>;
    async fn set_execution_status(&self, id: &ExecutionId, s: ExecStatus, err: Option<Json>) -> Result<()>;

    // Checkpoints (node boundary output)
    async fn put_checkpoint(&self, c: Checkpoint) -> Result<()>;
    async fn load_checkpoints(&self, exec: &ExecutionId, node: &NodeId) -> Result<Vec<Checkpoint>>;

    // Deliveries (at-least-once + idempotency, ADR-07)
    async fn record_delivery(&self, d: Delivery) -> Result<bool>; // false = already present
    async fn ack_delivery(&self, exec: &ExecutionId, node: &NodeId, key: &IdempotencyKey) -> Result<()>;
    async fn pending_deliveries(&self, exec: &ExecutionId) -> Result<Vec<Delivery>>;

    // Atomic boundary completion: checkpoint(s) + delivery record(s) in ONE transaction.
    // The scheduler MUST use this (not the separate methods) to close a boundary.
    async fn complete_boundary(&self, checkpoints: Vec<Checkpoint>, deliveries: Vec<Delivery>) -> Result<()>;

    // Timers (Wait / WaitForWebhook). Claiming is atomic: a row transitions
    // pending -> fired exactly once, so concurrent callers cannot double-fire.
    async fn put_timer(&self, t: Timer) -> Result<()>;
    async fn claim_due_timer(&self, now_ms: i64) -> Result<Option<Timer>>;         // atomic select+transition
    async fn claim_resume(&self, token: &str) -> Result<ResumeOutcome>;            // Claimed | NotFound | AlreadyFired

    // Node state (scoped)
    async fn get_state(&self, scope: StateScope, scope_key: &str, node: &NodeId, key: &str) -> Result<Option<Vec<u8>>>;
    async fn set_state(&self, scope: StateScope, scope_key: &str, node: &NodeId, key: &str, value: Vec<u8>, ttl_s: Option<u64>) -> Result<()>;

    // Inbound dedup
    async fn record_inbound(&self, trigger: &str, key: &str, exec: &ExecutionId, ttl_s: u64) -> Result<Option<ExecutionId>>;

    // Maintenance
    async fn gc(&self, now_ms: i64) -> Result<GcReport>;
    async fn migrate(&self) -> Result<()>;
}

pub enum ResumeOutcome {
    Claimed(Timer),   // transitioned pending -> fired; caller resumes
    NotFound,         // unknown/expired token
    AlreadyFired,     // already claimed; caller returns 409
}
```

## 2. SQLite implementation notes

- WAL mode, `synchronous=NORMAL`, `busy_timeout=5000`, `wal_autocheckpoint=1000` (`draft-doc.md` §5).
- One writer connection (serialized) + small read pool (4) for UI.
- `complete_boundary` does checkpoint inserts + delivery upserts in one transaction (`INSERT ... ON CONFLICT DO NOTHING` for deliveries).
- `claim_due_timer` = `UPDATE timers SET state='fired' WHERE state='pending' AND wake_at<=? RETURNING *` inside a tx (SQLite ≥3.35 `RETURNING`; else `SELECT ...` then conditional `UPDATE` with `WHERE state='pending'`).
- `claim_resume` = same pattern on `resume_token`; returns `AlreadyFired` when the row exists but is not `pending`.
- GC job every 30 s: expired `node_state`, expired `inbound_dedup`, old `fired`/`cancelled` timers, WAL truncate above threshold.

## 3. Migrations

- `schema_version` table holds current integer version.
- Migrations are forward-only SQL files in `crates/meltink-storage/migrations/NNN_name.sql`.
- `migrate()` applies pending migrations in a transaction; failure rolls back and aborts startup.
- Backups taken before migration (see `18-ops-runbook.md`).

## 4. Postgres path (Phase 3)

- Same trait; a `PgBackend` implements it.
- JSON columns map to `jsonb`; BLOBs to `bytea`; `ON CONFLICT` semantics match.
- Timer due-query uses `FOR UPDATE SKIP LOCKED` for multi-worker.
- No scheduler changes required — this is the whole point of the trait.

## 5. Concurrency invariants

- A checkpoint is written before downstream dispatch; a delivery is acked after downstream success.
- Crash between write and ack ⇒ delivery replayed; downstream dedupes on `idempotency_key`.
- `resume_token` is UNIQUE; claiming is atomic — a second `claim_resume` returns `AlreadyFired` → `409`.
- `claim_due_timer` is atomic: a timer fires at most once even with multiple scheduler loops.

## 6. Testing

See `10-testing-strategy.md` §4: migrations up/down, checkpoint idempotency, timer XOR, dedup, GC.
