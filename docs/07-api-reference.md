# API Reference (REST + WebSocket)

Status: Draft. Owner: TL. Default bind: `127.0.0.1:3000`. Non-loopback bind requires `--token`.

## Authentication

- `meltink dev`: localhost only, no token.
- `meltink serve --bind <addr>`: requires `--token <secret>`. All REST and WS requests must send `Authorization: Bearer <token>`. Missing/invalid → `401`. Startup refuses non-loopback bind without a token.
- **Exception — `POST /api/resume/{token}`:** exempt from Bearer auth. The path token *is* the capability secret: host-generated, ≥128-bit, high-entropy, single-use. It is rate-limited (per-IP) and expires with its timer. This is the one endpoint an external system calls without the operator token.

## REST endpoints

### `POST /hooks/{path}` — webhook trigger ingress
- Matches `trigger.with.path`. Body = raw bytes.
- HMAC verified if `verify` configured; invalid → `401`.
- Deduped via `dedup.header`; replay → `202` with original `execution_id`, no new run.
- Response: `202 Accepted` `{ "executionId": "..." }` or `{ "duplicate": true, "executionId": "..." }`.

### `POST /api/resume/{token}` — durable webhook resume
- Resumes a `core/wait` webhook wait identified by `timers.resume_token`.
- Body = resume payload (becomes the wait node's output item).
- `404` if token unknown/expired/fired; `409` if already resumed.

### `POST /api/workflows/{name}/run` — manual trigger
```json
{ "payload": { "body": { "email": "cto@acme.com" } }, "pinnedInputs": { "enrich_customer": { "company": { "employees": 1200 } } } }
```
- Starts an execution. `pinnedInputs` overrides specific node outputs (for replay/debug).
- Response `202` `{ "executionId": "..." }`.

### `GET /api/executions` — list executions
- Query: `workflow`, `status`, `limit` (default 50), `before` (cursor).
- Response: `{ "executions": [ { id, workflow, mode, status, startedAt, finishedAt } ], "nextCursor": "..." }`.

### `GET /api/executions/{id}` — execution status
```json
{ "id": "...", "workflow": "stripe-onboarding", "mode": "durable", "status": "running", "startedAt": 1700000000, "finishedAt": null, "error": null }
```

### `POST /api/executions/{id}/cancel`
- Cancels a running/waiting execution. `200` on success, `404` unknown, `409` terminal.

### `POST /api/executions/{id}/replay/{nodeId}`
- Re-runs a single node from its last checkpoint. `202`.

### `GET /api/workflows` / `GET /api/workflows/{name}`
- List / fetch GraphIR + layout. `{ "rev": "...", "graph": GraphIR, "layout": LayoutFile }`.

### `GET /metrics`
- Prometheus exposition (see `17-observability-slo.md`).

## WebSocket — `/api/ws/sync`

Single endpoint for graph sync + execution telemetry. Message envelopes defined in `draft-doc.md` §6.2 and `06-graph-ir-and-logicpatch.md`.

### Server → Studio
| Type | Payload |
| --- | --- |
| `graph.loaded` | `{ workflow, rev, graph, layout }` |
| `graph.patch_rejected` | `{ workflow, reason: "rev_mismatch" \| "invalid_graph", baseRev, currentRev?, detail? }` |
| `graph.error` | `{ workflow, message, line? }` |
| `exec.started` | `{ executionId, workflow }` |
| `exec.item_tapped` | `{ executionId, fromNode, port, itemPreview, count }` |
| `exec.node_status` | `{ executionId, nodeId, status, durationMs? }` |
| `exec.finished` | `{ executionId, status }` |

### Studio → Server
| Type | Payload |
| --- | --- |
| `graph.patch_logic` | `{ workflow, baseRev, patch }` |
| `graph.save_layout` | `{ workflow, layout }` |
| `exec.trigger_manual` | `{ workflow, payload, pinnedInputs? }` |
| `exec.cancel` | `{ executionId }` |

## Error responses

Uniform shape:
```json
{ "error": { "code": "invalid_patch", "message": "baseRev mismatch", "detail": { "expected": "...", "got": "..." } } }
```

| HTTP | code | When |
| --- | --- | --- |
| 400 | `invalid_request` | Malformed body. |
| 401 | `unauthorized` | Bad/missing token or webhook signature. |
| 404 | `not_found` | Unknown workflow/execution/token. |
| 409 | `conflict` | `baseRev` mismatch; already-resumed; terminal execution. |
| 422 | `invalid_workflow` | Graph validation failed. |
| 429 | `rate_limited` | Trigger rate cap hit. |

## Versioning

API is versioned by path prefix in future (`/api/v1/...`). MVP is unversioned but treated as v1; breaking changes require a new prefix.
