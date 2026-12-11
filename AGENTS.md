# AGENTS.md

Instructions for AI coding agents working in this repository. Read this first, then the docs it points to. Human contributors: see `docs/11-contribution-guide.md`.

## What this project is

**Meltink** — a git-native durable automation engine. Single Rust binary (`meltink`) with an embedded Svelte 5 + Svelte Flow Studio. Workflows are `.meltink.yaml` in the repo; durable mode checkpoints to SQLite and survives `kill -9`.

One-line positioning (use it when writing copy): **durable webhook & AI pipelines that survive restarts, live in your repo, run as one binary, and keep your data yours.**

## Current state (read before acting)

- **Pre-development.** Docs and tooling exist; **no Rust code yet**. `Cargo.toml`, `crates/`, `plugins/`, `studio/` are not created.
- The next code task is **S0.1 (scaffold)** in `docs/33-task-backlog.md`.
- Not a git repo yet (`git init` not run).
- Do not invent structure that contradicts `docs/30-implementation-plan.md` or `draft-doc.md` §8.

## Read order

1. `docs/00-index.md` — doc map.
2. `docs/01-prd.md` — what and why (positioning).
3. `docs/02-mvp-scope.md` — what is in/out per version.
4. `docs/33-task-backlog.md` — the live task list; pick work here.
5. `docs/30-implementation-plan.md` — ordered plan, gates, critical path.
6. `docs/31-coding-guidelines.md` (Rust) and `docs/32-studio-guidelines.md` (TS/Svelte) — how to write code.
7. `draft-doc.md` — the technical spec (architecture, WIT, schemas). Normative for contracts.

## Non-negotiable rules

- **Frozen contracts are law:** WIT (`draft-doc.md` §4), GraphIR/LogicPatch (`docs/06`), storage schema (`draft-doc.md` §5), API (`docs/07`). Change only via RFC (`docs/25-rfc-template.md`) + ADR (`docs/24-adr-process.md`).
- **Security by default:** guests are untrusted; validate at boundaries; egress allowlist + SSRF (`docs/14-security-runbook.md`); never log secrets or PII.
- **Enforcement-first code style:** follow `31`/`32`; the configs (`rustfmt.toml`, `clippy.toml`, `deny.toml`, `.editorconfig`) are normative.
- **Durable semantics:** at-least-once + idempotency keys, never exactly-once (`docs/13`, ADR-07).
- **Scope discipline:** if a task is not in `02-mvp-scope.md` / `33-task-backlog.md`, it is out of scope. Ask before adding features.

## Environment

- Rust pinned by `rust-toolchain.toml`: **1.100.1**, targets `x86_64-unknown-linux-gnu` + `wasm32-wasip3`, components rustfmt + clippy.
- Tooling installed: `wasm-tools` 1.264.0, `cargo-component` 0.21.1.
- PATH: cargo via `~/.cargo/env` (sourced by `~/.zshenv`). In non-login shells, `export PATH="$HOME/.cargo/bin:$PATH"` first.

## Commands (once scaffolded)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check
cargo test --workspace
cargo build --workspace
cargo build --target wasm32-wasip3 -p <plugin>   # plugin builds
wasm-tools component wit wit/meltink-engine.wit  # WIT validation
```

Studio (when `studio/` exists): `bun install`, `bun run check`, `bun run lint`, `bun run format:check`.

CI: `.github/workflows/lint.yml` runs the Rust and Studio lint jobs.

## Task workflow

- Work from `docs/33-task-backlog.md`. One task = one PR. Use the task ID (`S0.1`, `T1.1`) in the branch and PR title.
- Definition of done: acceptance check in the plan passes in CI, tests added (`docs/10`), relevant docs updated in the same PR, `docs/PROOF.md` row updated if the task makes a claim.
- Update task status in `33-task-backlog.md` in the same PR.

## Conventions

- Commits: Conventional Commits (`feat(core): add kahn validator`). Branches: `<type>/<short-slug>`.
- Crate boundaries (`draft-doc.md` §8) are enforced; `meltink-core` has zero internal deps.
- No new dependency without license/audit sign-off (`docs/22`); `cargo deny` gates it.
- Comments explain *why*, not *what*. No `println!`/`dbg!`; use `tracing`.
- No `unwrap`/`expect`/`panic` in library paths (tests/benches/examples exempt).

## When unsure

- Contract or architecture question → `draft-doc.md` + relevant `docs/` file; do not guess.
- Product/scope question → `docs/01-prd.md`, `docs/02-mvp-scope.md`.
- Security question → `docs/14-security-runbook.md`.
- A gap in the docs is itself a finding: note it and, if it blocks work, add a task rather than improvising a contract.
