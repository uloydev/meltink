# Data Handling & Privacy

Status: Draft. Owner: PM + TL.

## 1. Principles

- **Data stays local.** Single binary, SQLite on disk. No telemetry by default.
- **Minimize.** Only persist what durability and debugging require.
- **User-controlled retention.** Operators set retention windows.

## 2. What we store

| Data | Where | Contains PII? | Retention |
| --- | --- | --- | --- |
| Workflow definitions | `.meltink.yaml` | maybe (URLs, messages) | user's git |
| Layout | `.layout/*.json` | no | user's git |
| Execution metadata | `executions` | no | configurable |
| Checkpoints | `checkpoints` | **yes** (payloads) | `checkpoint_retention` (default: until execution completes + 7d) |
| Deliveries | `deliveries` | ids only | with execution |
| Timers | `timers` | no | fired + 1h |
| Node state | `node_state` | maybe | TTL or execution end |
| Inbound dedup | `inbound_dedup` | key only | 24h default |
| Logs / tap | log store | **yes** | sampled, `log_retention` (default 7d) |

## 3. PII handling

- Payloads in checkpoints and tap previews may contain PII. Tap previews are truncated (default 1 KiB) and sampled.
- Secret values are scrubbed before any persistence.
- No payloads leave the machine unless the workflow itself sends them (egress allowlist controls where).

## 4. Delete path

- `meltink gc --execution <id>` deletes checkpoints, deliveries, timers, state for that execution.
- `meltink gc --all --older-than <dur>` bulk purge.
- Deleting a workflow does not delete its execution history automatically; explicit purge required.
- GC respects foreign keys (`ON DELETE CASCADE`).

## 5. GDPR / data-subject requests

Operator responsibilities (Meltink is self-hosted):
1. Locate data by execution id or workflow.
2. Export via `meltink export --execution <id>` (JSON dump).
3. Delete via `meltink gc --execution <id>`.

Documented in `18-ops-runbook.md`.

## 6. Telemetry

- **None by default.** Optional anonymous crash reports, opt-in, off unless `MELTINK_TELEMETRY=1`.
- If enabled: no payloads, no secrets, no workflow names; only panic backtraces + version.

## 7. Backups

- Backups contain checkpoints (PII). Treat backup files as sensitive; encrypt at rest.
- See `18-ops-runbook.md` for backup/restore.

## 8. Retention defaults (single source of truth: `meltink.toml [retention]`, `draft-doc.md` §3.1)

```toml
[retention]
checkpoint_days = 7        # after execution completion
log_days = 7
inbound_dedup_hours = 72   # >= 3 days to cover Stripe retry window
fired_timer_hours = 1
```

Per-trigger override: `core/webhook` `dedup.ttl_hours`. See `04-node-catalog.md`.
