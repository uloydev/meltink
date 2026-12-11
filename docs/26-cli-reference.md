# CLI Reference

Status: Draft. Owner: TL. Binary: `meltink`. All commands operate on the project rooted at the nearest `meltink.toml` (or `--dir`).

## Global flags

| Flag | Meaning |
| --- | --- |
| `--dir <path>` | Project root (default: walk up to `meltink.toml`). |
| `-v/--verbose` | Increase log verbosity (repeatable). |
| `--json` | Machine-readable output. |
| `-h/--help`, `-V/--version` | Help / version. |

Exit codes: `0` ok, `1` runtime error, `2` usage error, `3` validation error, `4` conflict.

## Commands

### `meltink init`
Scaffold a project: `meltink.toml`, `workflows/`, `tests/`, `.meltink/`, sample workflow.
Flags: `--name <name>`, `--mode stream|durable`.

### `meltink dev`
Run the sync server + Studio + file watcher for local editing.
Flags: `--port <p>` (default 3000), `--watch-plugins`, `--open`.
Behavior: binds `127.0.0.1`, watches `workflows/`, serves embedded Studio, WS at `/api/ws/sync`.

### `meltink serve`
Production single-node server.
Flags: `--bind <addr>` (default `127.0.0.1:3000`), `--token <secret>` (required for non-loopback), `--disable-egress`, `--foreground`.
Behavior: refuses non-loopback bind without `--token`; refuses digest mismatch (fail closed).

### `meltink run <workflow>`
Execute a workflow once.
Flags: `--payload <json|@file>`, `--pin <node>=<json>`, `--mode <stream|durable>` (override), `--follow`.
Prints execution id; `--follow` streams status until terminal.

### `meltink test [files...]`
Run offline fixtures (`tests/*.test.yaml`).
Flags: `--filter <substr>`, `--json`, `--no-color`.
Exit `3` if any case fails. Uses mocked HTTP/clock/credentials (see `10-testing-strategy.md`).

### `meltink validate`
Validate workflows + GraphIR without running.
Flags: `--workflow <name>`.
Exit `3` on validation error; prints line/column.

### `meltink plugin`
- `meltink plugin add <name>@<ver>` — register in `meltink.toml`.
- `meltink plugin lock` — compute/refresh `meltink.lock` digests.
- `meltink plugin list` — list installed + digests.

### `meltink cred`
- `meltink cred set <alias>` — store a secret (prompts; never echoes).
- `meltink cred rm <alias>`.
- `meltink cred list` — aliases only (no values).

### `meltink backup --out <file>`
Online SQLite backup (safe under WAL). See `18-ops-runbook.md`.

### `meltink restore --from <file>`
Restore `state.db` (server must be stopped).

### `meltink gc`
Purge data.
Flags: `--execution <id>`, `--all --older-than <dur>`, `--dry-run`.

### `meltink export --execution <id>`
Dump execution data as JSON (GDPR export). See `15-data-handling-privacy.md`.

### `meltink migrate`
- `meltink migrate --storage` — apply DB migrations (also runs on startup).
- `meltink migrate --workflows` — rewrite `.meltink.yaml` to current schema (CST-preserving).

### `meltink executions`
- `meltink executions list [--workflow <n>] [--status <s>]`.
- `meltink executions show <id>`.
- `meltink executions cancel <id>`.
- `meltink executions replay <id> --node <nodeId>`.

## Environment variables

| Var | Effect |
| --- | --- |
| `MELTINK_DIR` | Default project root. |
| `MELTINK_TOKEN` | Default `--token`. |
| `MELTINK_TELEMETRY` | `1` enables opt-in telemetry (default off). |
| `RUST_LOG` | Log filter (tracing). |

## Config precedence

CLI flag > env var > `meltink.toml` > built-in default. Secrets are read from the vault only, never from env in production.
