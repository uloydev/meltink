# Contribution Guide

Status: Draft. Owner: TL.

## 1. Ground rules

- Read `00-index.md` → `01-prd.md` → `02-mvp-scope.md` before contributing.
- Respect crate boundaries (`draft-doc.md` §8). No cycles. `meltink-core` has zero internal deps.
- No `unwrap()`/`expect()` in runtime paths without a comment justifying it; prefer typed errors.
- No secrets in code, tests, or fixtures. Use `$cred.*` aliases.

## 2. Toolchain

Use the pinned `rust-toolchain.toml` (Spike D). Do not bump the toolchain without an ADR.

## 3. Branches & commits

- Branch: `<type>/<short-slug>` (`feat/`, `fix/`, `docs/`, `refactor/`, `chore/`).
- Commits: Conventional Commits (`feat(core): add kahn validator`).
- Keep PRs focused; one logical change per PR.

## 4. PR checklist

- [ ] `cargo fmt --check` clean.
- [ ] `cargo clippy --workspace -- -D warnings` clean.
- [ ] `cargo deny check` clean.
- [ ] `cargo test --workspace` green.
- [ ] Studio: `svelte-check`, `eslint`, `prettier --check` clean (if `studio/` touched).
- [ ] New behavior has tests (`10-testing-strategy.md`).
- [ ] Style matches `31-coding-guidelines.md` / `32-studio-guidelines.md`.
- [ ] Public API/IR/WIT changes documented and ADR/RFC updated.
- [ ] No new dependency without `22-third-party-licensing.md` sign-off.
- [ ] Fixtures updated for behavior changes.

## 5. Code style

Code style is defined in dedicated guidelines, not here:

- **Rust:** `31-coding-guidelines.md` (normative; backed by `rustfmt.toml`, `clippy.toml`, `deny.toml`, workspace lints).
- **Studio (TS/Svelte):** `32-studio-guidelines.md` (backed by `tsconfig`, ESLint, `svelte-check`, Prettier).

Those docs are enforcement-first: every tool-checkable rule fails CI. This guide keeps process only (branches, commits, PR flow). If a style question is not answered there, it is a review decision, not a new rule.

## 6. Crate ownership

| Crate | Owner | Reviewers |
| --- | --- | --- |
| `meltink-core` | TL | TL |
| `meltink-runtime` | TL | TL + Security |
| `meltink-scheduler` | TL | TL |
| `meltink-storage` | TL | TL |
| `meltink-scripting` | TL | TL |
| `meltink-test` | TL | TL |
| `meltink-cli` | TL | TL |
| `studio/` | Design+TL | TL |

## 7. Changing frozen contracts

GraphIR, WIT, LogicPatch, and storage schema are frozen. Changes require an RFC (`25-rfc-template.md`) + ADR entry, and a migration/compat plan.

## 8. Documentation

- Update the relevant `docs/*.md` in the same PR as the behavior change.
- ADRs live in the ADR log (`24-adr-process.md`); do not edit accepted ADRs, supersede them.

## 9. Security

- Report vulnerabilities privately (see `14-security-runbook.md`).
- Never log secret values; use the host scrubber.
- New egress or capability imports require security review.
