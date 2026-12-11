# ADR-09 — Host-Side Deterministic Interpolation (JSONata)

- Status: Proposed
- Date: 2026-12-08
- Deciders: TL

## Context

Node configs use `{{ ... }}` interpolation (`url`, `message`, `switch` cases). Running arbitrary JS on the host is a security risk and makes `meltink-scheduler` depend on a JS engine. The crate graph otherwise places JS only inside the wasm `node-code-js` plugin.

## Decision

Evaluate `{{ ... }}` host-side in `meltink-scripting` using **JSONata** (`jsonata-rs`). No JS eval on the host. Arbitrary JS runs only inside the `node-code-js` wasm plugin. `meltink-scheduler` depends on `meltink-scripting`.

## Alternatives considered

- **Host QuickJS eval** — powerful but unsafe and heavy; rejected for host.
- **No interpolation** — forces every transform through a JS node; rejected (ergonomics).

## Consequences

- Positive: deterministic, side-effect-free interpolation in the trusted host; JS stays sandboxed.
- Negative: expression language is a JSONata subset, not arbitrary JS; documented in `05-expression-language.md`.
- Adds `meltink-scripting` to the scheduler's dependency set.
