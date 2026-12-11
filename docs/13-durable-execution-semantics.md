# Durable Execution Semantics

Status: Draft. Owner: TL. The riskiest contract in the system. Freeze before Week 6.

## 1. Guarantee

Durable mode provides **at-least-once delivery per node boundary** (ADR-07). It does **not** provide exactly-once. Side-effecting nodes MUST dedupe on `idempotency_key`.

## 2. Item lifecycle

```
trigger → item (idempotency_key assigned ONCE here, immutable thereafter)
  → node executes → checkpoint written (checkpoints table)
  → delivery recorded (deliveries table)  ── same transaction (complete_boundary)
  → dispatch downstream
  → downstream finishes the item → ack_delivery (acked_at set)
```

Crash between dispatch and ack ⇒ on resume, `pending_deliveries` are replayed; downstream dedupes.

## 3. idempotency_key

- **Assigned exactly once, at item creation in the trigger**, from `(execution_id, trigger_item_seq)`. It is **carried unchanged through every node** (it is a field on `item`, not recomputed).
- Therefore it is **stable per logical item across nodes, retries, fan-out, and resume** — the same value a node sees on first attempt is what it sees on replay.
- Exposed to guests as `item.idempotency-key`.
- Side-effecting nodes (payment, email, external write) must key their dedup on it. `core/http` forwards it as `Idempotency-Key` on mutating methods (see `04-node-catalog.md`).

> Note: `deliveries` is keyed `(execution_id, node_id, idempotency_key)` — the *same* key with a different `node_id` is a distinct delivery. That is correct: it tracks "item X reached node Y," not "item X exists."

## 4. Checkpointing & the ack unit

- Each node boundary output is persisted before downstream dispatch.
- A checkpoint row: `(execution_id, node_id, port, item_id, idempotency_key, content_type, payload, headers_json, created_at)`.
- Checkpoint write + delivery record are one transaction (`complete_boundary`, `12-storage-backend-trait.md`).
- **Ack unit = (input item × node).** A delivery row exists per item that entered a node. It is acked only after that node has fully processed the item — i.e. every output item derived from it has been checkpointed and dispatched to its downstream edges. Multi-port emit from one input item is one delivery, acked when all its outputs are out.

## 5. Wait semantics

`core/wait` (durable only) is a **barrier**:
- `duration_ms`: write `timers` row (`wake_at`), drop the Wasmtime `Store`. On wake, resume from the checkpoint before the wait.
- `webhook`: host generates a high-entropy token, writes a `timers` row (`resume_token`), emits `{ resume_url, resume_token }` on the `"waiting"` port and dispatches it, **then** parks. `POST /api/resume/<token>` supplies the output item on `"out"` and resumes.
- Barrier ⇒ no in-flight items are lost; all upstream items reach the wait boundary before it parks.
- Timer claiming is atomic (`claim_due_timer`/`claim_resume`); a token resumes at most once.

## 6. Resume protocol

On startup, for each execution in `waiting`/`running` (interrupted):
1. Load checkpoints for the last completed boundary.
2. Load `pending_deliveries`; replay them (idempotent downstream).
3. If parked on a timer, re-arm; if on a webhook, wait for resume token.
4. Continue until completion or next wait.

## 7. Crash recovery guarantees

| Crash point | Outcome |
| --- | --- |
| Before checkpoint write | Boundary re-executes from prior checkpoint. |
| After checkpoint, before dispatch | Delivery is pending ⇒ replayed on resume. |
| After dispatch, before ack | Delivery pending ⇒ replayed; downstream dedupes. |
| During Wait park | Timer row exists ⇒ re-armed on resume. |
| After resume token consumed | `fired` state ⇒ no double-resume; second POST ⇒ 409. |

Result: **zero lost items**; duplicates possible but neutralized by idempotency.

## 8. Stream mode contrast

- No persistence. Channels only. Crash loses the run.
- No retries across restarts; in-process retries only.
- Use for high-throughput ephemeral pipes (LLM/webhook glue).

## 9. Concurrency & ordering

- Items within one execution may be processed concurrently across nodes; ordering is not guaranteed beyond per-node FIFO of its input channel.
- A node that needs ordering must key on `idempotency_key` or use `state`.

## 10. Cancellation

- Cancel sets execution `cancelled`; in-flight stores are aborted; pending deliveries are not replayed; timers set `cancelled`.
- A cancelled execution is terminal; replay of a single node is still allowed via `/replay/{nodeId}`.

## 11. Test obligations

See `10-testing-strategy.md` §5: durable crash (`kill -9`), idempotency dedup, timer XOR, resume-token 409.
