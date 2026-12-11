# ADR-05 — Svelte 5 + Svelte Flow

- Status: Accepted (Spike C PASS, 2026-12-09)
- Date: 2026-12-08
- Deciders: TL, Design

## Context

Studio must embed in a single binary and handle high-frequency live edge/token updates over WebSocket without VDOM overhead. Bundle size matters (embedded UI).

## Decision

Build Studio in Svelte 5 (runes) + Svelte Flow, compiled to static assets embedded via `rust-embed`.

## Alternatives considered

- **React Flow** — larger ecosystem, larger bundle, React runtime. Fallback if Svelte Flow lacks Svelte 5 support.
- **Custom canvas** — too much work for MVP.

## Consequences

- Positive: small bundle; runes handle live updates efficiently.
- Negative: smaller third-party node component ecosystem than React Flow.
- **Gate:** Spike C must confirm `@xyflow/svelte` ships a runes-native Svelte 5 release, not a compat shim.
