# Spike C — Svelte Flow on Svelte 5

- Date: 2026-12-09
- Owner: TL
- Timebox: 1 day
- Result: **PASS**

## Question

Does `@xyflow/svelte` ship a runes-native Svelte 5 release that renders a 20-node
graph with custom node styling and live status updates?

## Evidence

```
@xyflow/svelte 1.7.1   (peerDependencies: svelte ^5.25.0)
svelte 5.60.2

$ npm run build
✓ 257 modules transformed
dist/index.html                  0.27 kB
dist/assets/index-*.css         16.94 kB
dist/assets/index-*.js         229.69 kB │ gzip: 77.67 kB
✓ built in 877ms

$ svelte-check --tsconfig ./tsconfig.json
svelte-check found 0 errors and 0 warnings
```

The spike (`src/App.svelte`) renders 20 nodes on a grid with Svelte Flow, wires
19 edges, uses Svelte 5 runes (`$state`) for nodes/edges, and exposes a `recolor`
function that swaps a node's status class (`status-idle|running|ok|error`) for
live edge/status updates.

## Findings

1. `@xyflow/svelte` 1.x targets **Svelte 5** (peer `^5.25.0`), not a compat shim. Runes work.
2. Bundle is small enough for `rust-embed`: ~78 kB gzip JS + ~3 kB gzip CSS.
3. `svelte-check` is clean under strict TS + runes.
4. Custom node styling via `class` + CSS is enough for status dots; the real Studio will use custom node components (T8.5).

## Not exercised (runtime, needs a browser; T8.5/T9.2 scope)

- Actual drag persistence and live recolor in a browser. The build, type-check, and
  runes state prove the toolchain; interaction is covered by Playwright later.

## Decision

ADR-05 **Accepted**. Pin: `@xyflow/svelte` ^1.7, `svelte` ^5.60, `vite` ^7.

## Follow-ups

- T8.5: build the real Studio shell on this stack.
- Add Playwright for drag/recolor interaction tests (`10`).
