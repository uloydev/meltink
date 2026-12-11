//! SQLite WAL storage for Meltink durable mode.
//!
//! Implements the schema and semantics in `draft-doc.md` §5 and
//! `docs/12-storage-backend-trait.md`: checkpoints, deliveries (at-least-once +
//! idempotency), timers (atomic claim), scoped node state, and inbound dedup.

use rusqlite::{Connection, OptionalExtension, params};

/// Errors from the storage layer.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StorageError {
    /// Underlying SQLite error.
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// Scope of a node-state entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateScope {
    /// Scoped to one execution (`scope_key` = execution id).
    Execution,
    /// Shared across executions of a workflow (`scope_key` = "").
    Workflow,
}

impl StateScope {
    fn as_str(self) -> &'static str {
        match self {
            StateScope::Execution => "execution",
            StateScope::Workflow => "workflow",
        }
    }
}

/// Outcome of atomically claiming a resume token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeOutcome {
    /// Claimed and transitioned `pending` -> `fired`; the caller resumes.
    Claimed(Timer),
    /// No such token (unknown or expired).
    NotFound,
    /// Already claimed; the caller returns 409.
    AlreadyFired,
}

/// A timer row (`core/wait`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timer {
    /// Timer id.
    pub id: String,
    /// Execution id.
    pub execution_id: String,
    /// Node id.
    pub node_id: String,
    /// Unix-ms wake time (duration waits).
    pub wake_at: Option<i64>,
    /// Resume token (webhook waits).
    pub resume_token: Option<String>,
}

/// A node-boundary checkpoint row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    /// Execution id.
    pub execution_id: String,
    /// Node id.
    pub node_id: String,
    /// Output port.
    pub port: String,
    /// Item id.
    pub item_id: String,
    /// Stable idempotency key.
    pub idempotency_key: String,
    /// Content type.
    pub content_type: String,
    /// Payload bytes.
    pub payload: Vec<u8>,
    /// Headers as JSON text.
    pub headers_json: String,
}

/// A delivery row (at-least-once + idempotency).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    /// Execution id.
    pub execution_id: String,
    /// Node id.
    pub node_id: String,
    /// Idempotency key.
    pub idempotency_key: String,
}

/// SQLite storage backend (single writer connection; WAL mode).
pub struct SqliteBackend {
    conn: Connection,
}

impl SqliteBackend {
    /// Open (or create) a database at `path` and apply pragmas + migrations.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn open(path: &str) -> Result<Self, StorageError> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// Open an in-memory database (tests).
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, StorageError> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_millis(5000))?;
        let backend = Self { conn };
        backend.migrate()?;
        Ok(backend)
    }

    /// Apply forward-only migrations (idempotent).
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn migrate(&self) -> Result<(), StorageError> {
        self.conn.execute_batch(SCHEMA)?;
        let v: i64 = self
            .conn
            .query_row("SELECT version FROM schema_version LIMIT 1", [], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or(0);
        if v < SCHEMA_VERSION {
            self.conn.execute(
                "UPDATE schema_version SET version = ?1",
                params![SCHEMA_VERSION],
            )?;
        }
        Ok(())
    }

    /// The current schema version.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn schema_version(&self) -> Result<i64, StorageError> {
        Ok(self
            .conn
            .query_row("SELECT version FROM schema_version LIMIT 1", [], |r| {
                r.get(0)
            })?)
    }

    /// Insert a checkpoint.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn put_checkpoint(&self, c: &Checkpoint) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO checkpoints
             (execution_id, node_id, port, item_id, idempotency_key, content_type, payload, headers_json, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8, strftime('%s','now')*1000)
             ON CONFLICT(execution_id, node_id, port, item_id) DO NOTHING",
            params![
                c.execution_id, c.node_id, c.port, c.item_id, c.idempotency_key,
                c.content_type, c.payload, c.headers_json
            ],
        )?;
        Ok(())
    }

    /// Load all checkpoints for an execution (for resume).
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn load_checkpoints(&self, execution_id: &str) -> Result<Vec<Checkpoint>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT execution_id, node_id, port, item_id, idempotency_key, content_type, payload, headers_json
             FROM checkpoints WHERE execution_id = ?1 ORDER BY id",
        )?;
        let rows = stmt
            .query_map(params![execution_id], |r| {
                Ok(Checkpoint {
                    execution_id: r.get(0)?,
                    node_id: r.get(1)?,
                    port: r.get(2)?,
                    item_id: r.get(3)?,
                    idempotency_key: r.get(4)?,
                    content_type: r.get(5)?,
                    payload: r.get(6)?,
                    headers_json: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Atomically write checkpoints and delivery rows in one transaction.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure (rolled back).
    pub fn complete_boundary(
        &mut self,
        checkpoints: &[Checkpoint],
        deliveries: &[Delivery],
    ) -> Result<(), StorageError> {
        let tx = self.conn.transaction()?;
        for c in checkpoints {
            tx.execute(
                "INSERT INTO checkpoints
                 (execution_id, node_id, port, item_id, idempotency_key, content_type, payload, headers_json, created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8, strftime('%s','now')*1000)
                 ON CONFLICT(execution_id, node_id, port, item_id) DO NOTHING",
                params![
                    c.execution_id, c.node_id, c.port, c.item_id, c.idempotency_key,
                    c.content_type, c.payload, c.headers_json
                ],
            )?;
        }
        for d in deliveries {
            tx.execute(
                "INSERT INTO deliveries (execution_id, node_id, idempotency_key, dispatched_at)
                 VALUES (?1,?2,?3, strftime('%s','now')*1000)
                 ON CONFLICT(execution_id, node_id, idempotency_key) DO NOTHING",
                params![d.execution_id, d.node_id, d.idempotency_key],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Mark a delivery acked.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn ack_delivery(
        &self,
        execution_id: &str,
        node_id: &str,
        key: &str,
    ) -> Result<(), StorageError> {
        self.conn.execute(
            "UPDATE deliveries SET acked_at = strftime('%s','now')*1000
             WHERE execution_id = ?1 AND node_id = ?2 AND idempotency_key = ?3",
            params![execution_id, node_id, key],
        )?;
        Ok(())
    }

    /// List pending (unacked) deliveries for an execution.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn pending_deliveries(&self, execution_id: &str) -> Result<Vec<Delivery>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT execution_id, node_id, idempotency_key FROM deliveries
             WHERE execution_id = ?1 AND acked_at IS NULL",
        )?;
        let rows = stmt
            .query_map(params![execution_id], |r| {
                Ok(Delivery {
                    execution_id: r.get(0)?,
                    node_id: r.get(1)?,
                    idempotency_key: r.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Insert a timer.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn put_timer(&self, t: &Timer) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO timers (id, execution_id, node_id, wake_at, resume_token, state)
             VALUES (?1,?2,?3,?4,?5,'pending')",
            params![t.id, t.execution_id, t.node_id, t.wake_at, t.resume_token],
        )?;
        Ok(())
    }

    /// Fetch the timer for an (execution, node) pair with its state, if any.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn timer_for(
        &self,
        execution_id: &str,
        node_id: &str,
    ) -> Result<Option<(Timer, String)>, StorageError> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, execution_id, node_id, wake_at, resume_token, state FROM timers
                 WHERE execution_id = ?1 AND node_id = ?2",
                params![execution_id, node_id],
                |r| Ok((map_timer(r)?, r.get::<_, String>(5)?)),
            )
            .optional()?)
    }

    /// Atomically claim the earliest due timer (pending -> fired).
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn claim_due_timer(&mut self, now_ms: i64) -> Result<Option<Timer>, StorageError> {
        let tx = self.conn.transaction()?;
        let row: Option<Timer> = tx
            .query_row(
                "SELECT id, execution_id, node_id, wake_at, resume_token FROM timers
                 WHERE state = 'pending' AND wake_at IS NOT NULL AND wake_at <= ?1
                 ORDER BY wake_at LIMIT 1",
                params![now_ms],
                map_timer,
            )
            .optional()?;
        if let Some(t) = &row {
            tx.execute(
                "UPDATE timers SET state = 'fired' WHERE id = ?1 AND state = 'pending'",
                params![t.id],
            )?;
        }
        tx.commit()?;
        Ok(row)
    }

    /// Atomically claim a resume token.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn claim_resume(&mut self, token: &str) -> Result<ResumeOutcome, StorageError> {
        let tx = self.conn.transaction()?;
        let row: Option<(Timer, String)> = tx
            .query_row(
                "SELECT id, execution_id, node_id, wake_at, resume_token, state FROM timers
                 WHERE resume_token = ?1",
                params![token],
                |r| Ok((map_timer(r)?, r.get::<_, String>(5)?)),
            )
            .optional()?;
        let outcome = match row {
            None => ResumeOutcome::NotFound,
            Some((t, state)) if state == "pending" => {
                tx.execute(
                    "UPDATE timers SET state = 'fired' WHERE id = ?1 AND state = 'pending'",
                    params![t.id],
                )?;
                ResumeOutcome::Claimed(t)
            }
            Some(_) => ResumeOutcome::AlreadyFired,
        };
        tx.commit()?;
        Ok(outcome)
    }

    /// Get a node-state value.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn get_state(
        &self,
        scope: StateScope,
        scope_key: &str,
        node_id: &str,
        key: &str,
    ) -> Result<Option<Vec<u8>>, StorageError> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM node_state
                 WHERE scope = ?1 AND scope_key = ?2 AND node_id = ?3 AND key = ?4",
                params![scope.as_str(), scope_key, node_id, key],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Set a node-state value.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn set_state(
        &self,
        scope: StateScope,
        scope_key: &str,
        node_id: &str,
        key: &str,
        value: &[u8],
        ttl_seconds: Option<u64>,
    ) -> Result<(), StorageError> {
        let expires: Option<i64> = ttl_seconds.map(|s| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            now + (s as i64) * 1000
        });
        self.conn.execute(
            "INSERT INTO node_state (scope, scope_key, node_id, key, value, expires_at)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(scope, scope_key, node_id, key) DO UPDATE SET value = excluded.value, expires_at = excluded.expires_at",
            params![scope.as_str(), scope_key, node_id, key, value, expires],
        )?;
        Ok(())
    }

    /// Record an inbound webhook dedup key. Returns the existing execution id on
    /// replay (within TTL), or `None` if new.
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn record_inbound(
        &self,
        trigger_id: &str,
        dedup_key: &str,
        execution_id: &str,
        ttl_seconds: u64,
    ) -> Result<Option<String>, StorageError> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let existing: Option<String> = self
            .conn
            .query_row(
                "SELECT execution_id FROM inbound_dedup
                 WHERE trigger_id = ?1 AND dedup_key = ?2 AND expires_at > ?3",
                params![trigger_id, dedup_key, now],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(e) = existing {
            return Ok(Some(e));
        }
        self.conn.execute(
            "INSERT INTO inbound_dedup (trigger_id, dedup_key, execution_id, received_at, expires_at)
             VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(trigger_id, dedup_key) DO UPDATE SET execution_id = excluded.execution_id, received_at = excluded.received_at, expires_at = excluded.expires_at",
            params![trigger_id, dedup_key, execution_id, now, now + (ttl_seconds as i64) * 1000],
        )?;
        Ok(None)
    }

    /// Garbage-collect expired rows. Returns counts (state, dedup, timers).
    ///
    /// # Errors
    /// Returns [`StorageError::Sqlite`] on failure.
    pub fn gc(&self, now_ms: i64) -> Result<(usize, usize, usize), StorageError> {
        let state = self.conn.execute(
            "DELETE FROM node_state WHERE expires_at IS NOT NULL AND expires_at <= ?1",
            params![now_ms],
        )?;
        let dedup = self.conn.execute(
            "DELETE FROM inbound_dedup WHERE expires_at <= ?1",
            params![now_ms],
        )?;
        let timers = self
            .conn
            .execute("DELETE FROM timers WHERE state IN ('fired','cancelled') AND (wake_at IS NULL OR wake_at <= ?1)", params![now_ms - 3_600_000])?;
        Ok((state, dedup, timers))
    }
}

fn map_timer(r: &rusqlite::Row<'_>) -> rusqlite::Result<Timer> {
    Ok(Timer {
        id: r.get(0)?,
        execution_id: r.get(1)?,
        node_id: r.get(2)?,
        wake_at: r.get(3)?,
        resume_token: r.get(4)?,
    })
}

const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL);
INSERT INTO schema_version (version) SELECT 0 WHERE NOT EXISTS (SELECT 1 FROM schema_version);

CREATE TABLE IF NOT EXISTS checkpoints (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    execution_id TEXT NOT NULL,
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

CREATE TABLE IF NOT EXISTS deliveries (
    execution_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    dispatched_at INTEGER NOT NULL,
    acked_at INTEGER,
    PRIMARY KEY (execution_id, node_id, idempotency_key)
);

CREATE TABLE IF NOT EXISTS inbound_dedup (
    trigger_id TEXT NOT NULL,
    dedup_key TEXT NOT NULL,
    execution_id TEXT NOT NULL,
    received_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    PRIMARY KEY (trigger_id, dedup_key)
);

CREATE TABLE IF NOT EXISTS timers (
    id TEXT PRIMARY KEY,
    execution_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    wake_at INTEGER,
    resume_token TEXT UNIQUE,
    state TEXT NOT NULL CHECK (state IN ('pending','fired','cancelled')),
    CHECK ((wake_at IS NOT NULL) <> (resume_token IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS node_state (
    scope TEXT NOT NULL CHECK (scope IN ('execution','workflow')),
    scope_key TEXT NOT NULL,
    node_id TEXT NOT NULL,
    key TEXT NOT NULL,
    value BLOB NOT NULL,
    expires_at INTEGER,
    PRIMARY KEY (scope, scope_key, node_id, key)
);
"#;
