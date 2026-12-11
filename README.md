# Meltink

**Durable webhook & AI pipelines that survive restarts, live in your repo, run as one binary, and keep your data yours.**

Meltink is a git-native automation engine: workflows are `.meltink.yaml` files in your repo, executed by a single Rust binary. Stream mode runs at wire speed; durable mode checkpoints to SQLite and survives `kill -9`. Plugins are sandboxed WASI 0.3 components; outbound HTTP is guarded by a per-node egress allowlist and SSRF blocklist.

> Status: v0.1 core engine complete (stream + durable core, HTTP server, read-only Studio). Two-way editing and 25-30 launch nodes are Phase 2. See `docs/02-mvp-scope.md`.

## Quickstart

```sh
# Build the binary and the built-in plugins
cargo build --workspace
for p in node-log node-switch node-http node-code-js node-json node-emit; do
  (cd plugins/$p && cargo build --target wasm32-wasip3)
done

# Validate a workflow
./target/debug/meltink validate examples/stripe-onboarding.meltink.yaml \
  --allow api.clearbit.com --allow api.stripe.com

# Run the walking skeleton
./target/debug/meltink run examples/walking-skeleton.meltink.yaml --payload '{"hello":"world"}'

# Run fixtures
./target/debug/meltink test tests/walking.test.yaml

# Pin plugin digests
./target/debug/meltink plugin lock
```

## What works today

| Area | Status |
| --- | --- |
| YAML → GraphIR + DAG validation | done |
| Wasmtime WASI 0.3 host (async streams) | done |
| `meltink:engine` contract (host-provided HTTP, expr, credentials, state) | done |
| Scheduler: topological DAG, merge/zip, overflow, retry, dead-letter, cancel | done |
| Built-in nodes: `core/log`, `core/switch`, `core/http`, `core/code-js`, `core/json`, `core/emit` | done |
| SSRF + egress guards, HMAC webhook verify + dedup | done |
| `meltink validate` / `run` / `test` / `plugin lock` | done |
| Durable mode (SQLite checkpoints, resume, wait) | done (core) |
| HTTP server (`serve`/`dev`): REST + WS + embedded Studio | done |
| Studio canvas (Svelte Flow): render + live graph updates | done (read-only) |
| Launch nodes | 20 (log, switch, http, code-js, json, emit, template, dedupe, filter, delay, assert, set, slack, discord, llm, csv, text, embeddings, vector-upsert, rate-limit) |
| Two-way canvas editing (LogicPatch write-back + rev-conflict) | done (core); inspector form pending |

## Layout

```
crates/            Rust workspace (core, runtime, scheduler, scripting, storage, test, cli)
plugins/           WASI 0.3 component plugins (node-*)
wit/               Frozen engine contract (meltink:engine@0.1.0)
examples/          Example workflows
tests/             Fixture files (*.test.yaml)
docs/              Full doc set (start at docs/00-index.md)
```

## Docs

- `docs/00-index.md` — map of the doc set.
- `docs/01-prd.md` — product and positioning.
- `docs/30-implementation-plan.md` — build plan and gates.
- `docs/33-task-backlog.md` — live task tracker.
- `AGENTS.md` — instructions for AI agents working in this repo.

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check
cargo test --workspace
wasm-tools component wit wit/
```

See `docs/31-coding-guidelines.md` (Rust) and `docs/32-studio-guidelines.md` (TS/Svelte).

## License

Apache-2.0. See `LICENSE`.
