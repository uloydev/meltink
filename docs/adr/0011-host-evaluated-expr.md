# ADR-11 — Host-Evaluated Expressions (`meltink:engine/expr`)

- Status: Accepted (2026-12-09)
- Date: 2026-12-09
- Deciders: TL
- Extends: ADR-09 (host-side JSONata)

## Context

`core/switch` evaluates a JSONata condition **per item** (`docs/04`). The frozen
WIT had no expression facility, so the guest would need a JSONata engine inside
every plugin. Attempting that (Spike: `jsonata-core` 2.3.2 on `wasm32-wasip3`)
**fails to link** (`wasm-tools`/LLD failure), and would bloat each plugin by a
full expression engine regardless.

ADR-09 already establishes that expressions are evaluated host-side with JSONata,
deterministically, with no JS. The gap is that guests had no way to ask the host
to evaluate one.

## Decision

Add a host interface `meltink:engine/expr`:

```wit
interface expr {
  eval: func(source: string, data-json: string) -> result<string, string>;
}
```

- `source` is a JSONata expression.
- `data-json` is the JSON text of the current item (guest serializes it).
- Returns the result as JSON text, or an error string.

The host evaluates with `jsonata-core` (already used by `meltink-scripting`),
with the documented bindings (`$item`, `$exec`, `$state`).

## Consequences

- **Positive:** one expression engine, host-side (consistent with ADR-09); guests
  stay small; per-item routing works; no JS in the guest.
- **Negative:** `core/switch` serializes each item to JSON for evaluation (cost
  bounded by item size); one more host round-trip per condition.
- **Contract:** `base-capabilities` now imports `expr`. `wit/meltink-engine.wit`
  updated; still validates with `wasm-tools component wit wit/`.
