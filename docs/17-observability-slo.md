# Observability & SLO

Status: Draft. Owner: TL.

## 1. Tracing

- OpenTelemetry via `tracing` + `tracing-opentelemetry`.
- Spans: `execution`, `node`, `wasm_call`, `http_request`, `checkpoint_write`, `delivery`.
- W3C `traceparent` injected into outbound `wasi:http`; inbound webhook `traceparent` honored.
- Guest tracing: `runtime.log` with `fields-json`; host attaches span context. No OTel ABI in guest for MVP.

## 2. Metrics (Prometheus `/metrics`)

| Metric | Type | Labels |
| --- | --- | --- |
| `meltink_executions_total` | counter | `workflow`, `mode`, `status` |
| `meltink_execution_duration_seconds` | histogram | `workflow`, `mode` |
| `meltink_items_in_flight` | gauge | — |
| `meltink_edge_channel_depth` | gauge | `workflow`, `from`, `to`, `port` |
| `meltink_edge_dropped_total` | counter | `workflow`, `edge`, `policy` |
| `meltink_checkpoint_writes_total` | counter | `workflow` |
| `meltink_timer_backlog` | gauge | `state` |
| `meltink_wasm_memory_bytes` | gauge | `workflow`, `node` |
| `meltink_ssrf_blocked_total` | counter | `reason` |
| `meltink_egress_denied_total` | counter | `host` |
| `meltink_auth_failures_total` | counter | `surface` |

## 3. Logs

- Structured JSON via `tracing`. Levels: debug/info/warn/error.
- Secret scrubber applied to all fields.
- Execution logs correlated by `execution-id`.

## 4. Dashboards

1. **Executions** — rate, success ratio, p50/p95 duration.
2. **Backpressure** — channel depth per edge, drop rate.
3. **Durability** — checkpoint writes/sec, timer backlog, pending deliveries.
4. **Security** — SSRF blocks, egress denials, auth failures.
5. **Resources** — wasm memory, idle RSS.

## 5. Alerts

| Alert | Condition | Severity |
| --- | --- | --- |
| High failure rate | `executions_total{status=failed}` > 5% over 5m | warn |
| Timer backlog | `timer_backlog` > 1000 for 10m | warn |
| Pending deliveries stuck | pending > 0 for 15m | critical |
| SSRF spike | `ssrf_blocked_total` rate > 10/min | warn |
| Egress denied | any sustained | warn |
| Digest mismatch | any load refusal | critical |
| Memory pressure | `wasm_memory_bytes` sum > 80% cap | warn |

## 6. SLOs (single-node)

| SLO | Target |
| --- | --- |
| Execution start latency (webhook → first node) | p95 < 50 ms |
| Canvas sync latency | p95 < 15 ms |
| Durable resume after crash | < 5 s |
| Idle RSS | < 30 MB |
| `meltink test` (10 cases) | < 100 ms |

## 7. Health endpoints

- `GET /healthz` — process alive.
- `GET /readyz` — DB migrated, watcher running, plugins loaded.
