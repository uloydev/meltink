# Error Model & Retry Policy

Status: Draft. Owner: TL. Companion to the WIT `node-error` and scheduler.

## 1. Two error channels

| Channel | Where | Meaning | Scheduler action |
| --- | --- | --- | --- |
| **Outer `result`** (`execute`/`subscribe` returns `Err(node-error)`) | Stream setup | Failure before any item produced (bad config, store not ready). | Fail the node; apply retry policy against the node as a whole. |
| **Inner `result` per item** (`stream<result<routed-item, node-error>>`) | Per item | One item failed; stream may continue. | Route to retry/dead-letter per item; do not fail siblings. |
| **Premature stream end** (stream closes without success sentinel) | End of stream | Node died mid-stream. | Treat as node failure (`fatal`); do **not** checkpoint as completed. |

This closes the mid-stream silent-loss bug: a clean end is success only if the stream completed normally.

## 2. error-kind taxonomy

| kind | Retryable | Typical source | Default action |
| --- | --- | --- | --- |
| `retryable` | Yes | 5xx, network blip, timeout | Retry with backoff. |
| `rate-limited` | Yes (honor `retry-after-ms`) | 429 | Wait `retry-after-ms`, then retry. |
| `auth-failed` | No | 401/403, bad credential | Dead-letter `"error"` port; do not retry. |
| `invalid-config` | No | Schema violation, bad expression | Fail node at setup. |
| `fatal` | No | Unrecoverable, thrown, unexpected | Dead-letter `"error"` port; fail node if no error edge. |

## 3. Retry policy

From workflow `settings.retry_policy`:
```yaml
retry_policy:
  max_attempts: 3
  initial_backoff_ms: 500
  multiplier: 2.0
  retry_on: [retryable, rate-limited]
```

- Only `error-kind`s in `retry_on` are retried.
- Backoff: `initial_backoff_ms * multiplier^(attempt-1)`, capped at `max_backoff_ms` (default 30_000), with ±20% jitter.
- `retry-after-ms` (when present) overrides computed backoff for that attempt.
- `attempt` is passed in `execution-meta`; guests may use it for their own logic.

## 4. Dead-letter (`"error"` port)

- Per-item errors not retried are emitted on the node's `"error"` port if an edge is connected.
- Payload: `{ item-id, kind, message, attempt, retry-after-ms? }`.
- If no `"error"` edge is connected, a non-retryable item error fails the execution (fail-closed).

## 5. Idempotency interaction

- Retries and resume replays reuse the same `idempotency_key` per item.
- Side-effecting nodes MUST dedupe on `idempotency_key` (ADR-07). The host records dispatches in `deliveries`; downstream success marks `acked_at`.

## 6. Timeouts

- `settings.timeout_ms` bounds a single node execution attempt (epoch deadline, `draft-doc.md` §7.1).
- On timeout: item yields `node-error{kind: retryable}` (or `fatal` if attempts exhausted).
- Execution-level timeout (`max_execution_duration_ms`) aborts all live stores.

## 7. Retry vs stream mode

- `stream` mode: retries happen in-process; no persistence, so a crash loses retries (acceptable — stream mode is ephemeral).
- `durable` mode: each attempt is checkpointed; resume replays unacked deliveries.

## 8. Worked example

`enrich_customer` returns 429 with `Retry-After: 2`.
1. `core/http` maps 429 → `node-error{kind: rate-limited, retry-after-ms: 2000}`.
2. Scheduler sees `rate-limited ∈ retry_on`; waits 2000 ms (jittered).
3. Attempt 2 succeeds → item emitted on `"out"`.
4. If attempts exhaust → item routed to `"error"` port (or execution fails if none).
