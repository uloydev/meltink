# Ops Runbook

Status: Draft. Owner: TL.

## 1. Deploy

Single static binary. No runtime deps beyond the OS.

```sh
meltink serve --bind 127.0.0.1:3000            # local
meltink serve --bind 0.0.0.0:3000 --token $T   # remote (token required)
```

Layout on disk:
```
project/
├── meltink.toml
├── meltink.lock
├── workflows/*.meltink.yaml
├── workflows/.layout/*.json
├── tests/*.test.yaml
└── .meltink/
    ├── state.db          # SQLite WAL
    ├── cache/            # AOT wasm cache
    └── logs/
```

## 2. Startup checks

`meltink serve` refuses to start if:
- `meltink.lock` digest mismatch (fail closed).
- DB migration fails.
- Non-loopback bind without `--token`.
- Plugin artifact missing.

## 3. Backup

```sh
meltink backup --out backups/state-$(date +%F).db
```
- Uses SQLite online backup API (safe under WAL).
- Backups contain checkpoint payloads (PII) — encrypt at rest.
- Schedule: before every upgrade; daily otherwise.

## 4. Restore

```sh
meltink restore --from backups/state-2026-12-01.db
```
- Stop server first. Restore replaces `state.db`; WAL/SHM removed.
- Verify `schema_version` matches binary; migrate if needed.

## 5. Upgrade

1. Backup.
2. Stop server.
3. Replace binary.
4. Start — migrations run automatically; on failure, roll back and restore backup.
5. Verify `/readyz`.

Downgrade is not supported across schema versions; restore the backup instead.

## 6. Disaster recovery (durable state)

- Durable executions resume from checkpoints on restart.
- If DB is lost: restore from backup; executions not in the backup are unrecoverable.
- RPO = backup interval; RTO = restore time + resume.

## 7. Graceful shutdown

- `SIGTERM`: stop triggers, drain up to `shutdown_grace_ms` (10s), checkpoint durable boundaries, abort stores.
- `SIGKILL`: durable resumes on restart; stream runs lost.

## 8. Maintenance

- GC runs every 30s (timers, state, dedup, WAL checkpoint).
- Manual purge: `meltink gc --execution <id>` / `--all --older-than <dur>`.
- Rotate secrets: `meltink cred set <alias>`.

## 9. Troubleshooting

| Symptom | Check |
| --- | --- |
| Executions stuck `waiting` | timer backlog; resume token consumed? |
| High memory | wasm memory metric; per-node limits |
| `401` on webhooks | HMAC secret / header mismatch |
| `409` on patch | `baseRev` stale; reload Studio |
| Plugin load refused | `meltink.lock` digest mismatch |
| DB locked | `busy_timeout`; writer contention |

## 10. Log locations

- `.meltink/logs/` by default; stdout in `--foreground`.
- Secrets scrubbed; safe to ship to aggregation.
