# Coding Guidelines (Rust)

Status: Draft. Owner: TL. Normative for every Rust crate and plugin. Companion: `32-studio-guidelines.md` (TypeScript/Svelte). Process rules stay in `11-contribution-guide.md`.

> **Enforcement first.** Every rule a tool can check lives in config (`rustfmt.toml`, `clippy.toml`, `deny.toml`, workspace lints) and fails CI. Prose explains only what tools cannot check. A rule with no enforcement and no reviewer is a wish.

Each section ends with a **Rule -> Enforcement** line. If a rule has no enforcement, it is a review obligation and is marked `[review]`.

## 1. Principles

- **Correctness, then clarity, then cleverness.** A fast wrong answer is a bug.
- **Frozen contracts are law.** WIT, GraphIR, LogicPatch, storage schema (`draft-doc.md` §4, §5; `06`). Change only via RFC (`25-rfc-template.md`) and ADR (`24`).
- **Security by default.** Untrusted input is validated at the boundary. Guests are hostile (`14-security-runbook.md`).
- **Small PRs, one logical change.** Review is the quality gate that tools cannot replace.
- **Comments explain *why*.** Never restate the code.

**Enforcement:** PR checklist (`11`), review. `[review]`

## 2. Toolchain and format

- Use the pinned `rust-toolchain.toml` (Spike D). Stable only. Nightly features are forbidden outside the `cargo-fuzz` job.
- `cargo fmt` with `rustfmt.toml` is normative. Never hand-format against it.
- Edition 2024.

**Enforcement:** `cargo fmt --check`, `rustup show` in CI.

## 3. Errors

- `thiserror` in library crates. `anyhow` only at binary edges (`meltink-cli` `main`, examples).
- **No `unwrap()`, `expect()`, or `panic!()` in library code paths.** Tests, benches, examples, and `main` bootstrap may use them.
- Add context with `?` plus a `context`/`map_err` where the raw error is unclear.
- One error enum per crate, `#[non_exhaustive]` on public ones.
- Guest failures map to the WIT `node-error` taxonomy (`08-error-model-and-retry.md`), never a Rust panic across the wasm boundary.

```rust
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("workflow parse failed at line {line}: {message}")]
    Parse { line: usize, message: String },
    #[error("graph is cyclic")]
    Cyclic,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
```

**Enforcement:** workspace lints `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::todo`, `clippy::unimplemented` at `deny` for lib targets; `allow` in `#[cfg(test)]`, `benches/`, `examples/`.

Workspace lint block (applied when `Cargo.toml` exists, task T1.1):

```toml
[workspace.lints.clippy]
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
print_stdout = "deny"
print_stderr = "deny"
```

## 4. Async and Tokio

- **Never block the runtime.** SQLite, filesystem, CPU-heavy work goes to `spawn_blocking`.
- Bounded channels only (`tokio::sync::mpsc::channel(n)`); unbounded is forbidden outside tests.
- Task lifecycle via `JoinSet` or `CancellationToken`. **No detached `tokio::spawn`** without an owned shutdown path.
- Every await path that talks to the outside world has a timeout (epoch deadline for wasm, `tokio::time::timeout` for I/O).
- Honor `shutdown_grace_ms` on `SIGTERM` (`draft-doc.md` §2.2).

**Enforcement:** `clippy::disallowed-methods` bans `std::thread::sleep`; review for detached tasks and missing timeouts. `[review]`

## 5. Concurrency

- Channels have one owner and one direction. Document producer and consumer.
- Fan-out shares `Arc<Item>`, never clones payloads (`draft-doc.md` §3.2).
- **Never hold a lock across `.await`.** `std::sync::Mutex` is banned in async paths; use `tokio::sync::Mutex` or prove the guard is dropped first.
- One database writer connection; reads use the read pool (`12-storage-backend-trait.md`).
- State the backpressure policy per edge (`backpressure` / `drop-*` / `fail`).

**Enforcement:** `clippy::disallowed-types` bans `std::sync::Mutex`; review for lock-across-await. `[review]`

## 6. Wasmtime host (`meltink-runtime`)

- One `Store` per execution. Drop it on `Wait` to free memory (`13`).
- `StoreLimits` on every store (64 MB default; `core/code-js` 256 MB).
- `set_epoch_deadline` per call so a node cannot overrun its timeout by more than one epoch tick.
- AOT cache under `.meltink/cache/`; never recompile on the hot path.
- Host imports are minimal and audited (`wit/meltink-engine.wit`). No panic may cross the wasm boundary: convert to `node-error`.
- SSRF and egress checks live here, not in the guest (`14`).

**Enforcement:** integration tests (`PROOF.md` §6), review. `[review]`

## 7. Storage (`meltink-storage`)

- Parameterized SQL only. String-built SQL is a bug.
- Multi-write operations use a transaction. Boundary completion uses `complete_boundary` (atomic, `12`).
- Migrations are forward-only, numbered, applied in a transaction; failure aborts startup.
- No `SELECT *`; name columns.

**Enforcement:** review; migration tests (`10`). `[review]`

## 8. Security

- No secrets in source, tests, fixtures, or logs. Use `$cred.*` aliases and the host scrubber (`14`).
- Validate untrusted input at the boundary (webhook body, config, guest output).
- `unsafe` requires a `// SAFETY:` comment stating the invariant and a security review. Prefer none.
- New egress hosts or capability imports require security review.

**Enforcement:** `clippy::undocumented_unsafe_blocks` at `deny`; secret-scrubber tests; review. `[review]`

## 9. API and naming

- Follow the Rust API guidelines. Public items get doc comments (`///`).
- `#[must_use]` on builders and pure functions whose result is easy to drop.
- Module layout mirrors crate boundaries (`draft-doc.md` §8). No circular module deps.
- Prefer `&str`/`&[T]` parameters, owned return types.

**Enforcement:** `#![warn(missing_docs)]` on public crates; `clippy::must_use_candidate` warn. `[review]`

## 10. Logging and tracing

- `tracing` only. `println!`, `eprintln!`, `dbg!` are banned (`clippy.toml`).
- Structured fields, not string formatting: `info!(execution_id = %id, "started")`.
- Correct levels: `error` (needs a human), `warn` (degraded), `info` (lifecycle), `debug` (diagnostics), `trace` (hot loop).
- No PII or secrets in fields. Span names match `17-observability-slo.md`.

**Enforcement:** `clippy.toml` `disallowed-methods`; `print_stdout`/`print_stderr`/`dbg_macro` deny.

## 11. Testing

- Test naming: `fn <behavior>_<condition>_<expected>()` or table-driven with a named case.
- Deterministic: no real network, clock, or randomness. Inject mocks (`10-testing-strategy.md`).
- Every fixed bug gets a regression test.
- Integration tests live in `tests/`; unit tests inline in `#[cfg(test)]`.

**Enforcement:** `cargo test --workspace` in CI; coverage targets (`10`). `[review]`

## 12. Dependencies

- Minimize. Each new dep needs a license/audit check (`22`).
- No git dependencies without review. No wildcard versions.
- `cargo deny check` is a required CI gate.

**Enforcement:** `deny.toml` (`cargo deny check`).

## 13. Performance

- Respect the budgets in `23-performance-budget.md`. A regression over 15% fails CI.
- No allocations in hot loops where a borrow works. Benchmark before optimizing.
- Measure with the `benches/` suite, not intuition.

**Enforcement:** bench CI job; review. `[review]`

## 14. WIT and frozen contracts

- WIT changes are additive within a major; removals bump the package major (`19`).
- Generated bindings are never hand-edited.
- Any change to `wit/meltink-engine.wit`, GraphIR, or storage schema needs an RFC (`25`).

**Enforcement:** `wasm-tools component wit` validation; review. `[review]`

## 15. YAML and IR

- Writes are CST-preserving (`saphyr`); never reserialize to drop comments (`ADR-02`).
- Serialization is deterministic: stable key order, no floating timestamps.
- `LogicPatch` application is atomic and validated before write (`06`).

**Enforcement:** round-trip tests (`PROOF.md`); review. `[review]`

## Quick reference: config files

| File | Purpose |
| --- | --- |
| `rustfmt.toml` | Formatting (normative). |
| `clippy.toml` | Disallowed methods/types, MSRV. |
| `deny.toml` | Licenses, advisories, bans, sources. |
| `.editorconfig` | EOL, whitespace, indent. |
| Workspace `Cargo.toml` `[workspace.lints]` | Lint levels (applied at T1.1). |
