# Studio Guidelines (TypeScript + Svelte)

Status: Draft. Owner: TL + Design. Normative for `studio/`. Companion: `31-coding-guidelines.md` (Rust). UX intent: `16-studio-ux-spec.md`.

> Enforcement first. Rules that a tool can check (strict TS, lint, format) fail CI. Rules about interaction and accessibility are review obligations marked `[review]`.

## 1. TypeScript

- `strict: true`. `noUncheckedIndexedAccess`, `noImplicitOverride`, `exactOptionalPropertyTypes` on.
- **No `any`.** Use `unknown` and narrow. `@ts-expect-error` requires a comment explaining why.
- Shared message types (`GraphIR`, `LayoutFile`, `LogicPatch`, WS envelopes) are imported from one module generated or hand-synced from `06-graph-ir-and-logicpatch.md` and `07-api-reference.md`. **Single source of truth:** never redefine a wire type in two places.
- Prefer discriminated unions for events; exhaust with a `never` check.

```ts
type ServerEvent =
  | { type: "graph.loaded"; workflow: string; rev: string; graph: GraphIR; layout: LayoutFile }
  | { type: "graph.patch_rejected"; workflow: string; reason: "rev_mismatch" | "invalid_graph"; baseRev: string }
  | { type: "graph.error"; workflow: string; message: string; line?: number };

function handle(e: ServerEvent): void {
  switch (e.type) {
    case "graph.loaded": return onLoaded(e);
    case "graph.patch_rejected": return onRejected(e);
    case "graph.error": return onError(e);
    default: { const _never: never = e; return _never; }
  }
}
```

**Enforcement:** `tsconfig` strict flags, `svelte-check`, ESLint `@typescript-eslint/no-explicit-any`.

## 2. Svelte 5 runes

- Prefer runes: `$state`, `$derived`, `$effect`, `$props`.
- Local component state is `$state`. Stores only for state shared across the tree or across routes.
- No reactive loops: an `$effect` must not write state it also reads without a guard.
- `$derived` for computed values; never recompute in markup.

**Enforcement:** ESLint Svelte plugin, review. `[review]`

## 3. Component structure

- Presentational components take typed `$props()` and render. Container components own data and effects.
- No business logic or data fetching in markup. Extract to a function or module.
- One concern per component; if a file passes ~200 lines, split.
- Props are typed; no implicit `any` props.

**Enforcement:** `svelte-check`, review. `[review]`

## 4. State and WebSocket

- One WS client module owns connect, reconnect (exponential backoff), and message dispatch.
- Envelopes typed from `07-api-reference.md`. Unknown message types are logged and ignored, never crash.
- Conflict handling: on `graph.patch_rejected`, show the modal from `16` and reload the snapshot. Never silently drop a user edit.
- Debounce layout writes (300 ms) and logic patches client-side (`06`).

**Enforcement:** review, Playwright sync test. `[review]`

## 5. Performance

- Live tap stream must not re-render the whole canvas per item. Throttle/batch, and virtualize the run drawer list.
- Canvas updates batched per animation frame.
- No heavy work in `$effect` on the hot path; move to a worker if needed.

**Enforcement:** review, latency budget (`23`). `[review]`

## 6. Accessibility

- Follow `16-studio-ux-spec.md` §7 and the antislop-human rules: keyboard reachable, visible focus, contrast >= 4.5:1 text / 3:1 UI, status not by color alone, respect `prefers-reduced-motion`.
- No `outline: none` without a replacement focus indicator.
- Every interactive control has an accessible name.

**Enforcement:** `[review]`; axe check in Playwright where feasible.

## 7. Testing

- Playwright smoke per `10-testing-strategy.md`: render GraphIR + layout, drag persists, live status recolor, conflict modal.
- Component tests for non-trivial logic (patch building, conflict resolution).
- No snapshot-only tests for interactive behavior.

**Enforcement:** CI Playwright job.

## 8. Styling

- Design tokens for color, spacing, radius. No magic hex or px scattered in components.
- Respect the palette limits in `16` (2-3 core colors + 1 accent).
- Both themes (if shipped) must pass contrast; a broken mode is a defect.

**Enforcement:** review; token lint if adopted. `[review]`

## 9. Tooling

| Tool | Purpose |
| --- | --- |
| `tsconfig.json` (strict) | Type safety. |
| ESLint + `eslint-plugin-svelte` | Rune and a11y lint. |
| `svelte-check` | Type + template errors. |
| Prettier | Formatting (`--check` in CI). |
| Playwright | E2E smoke. |

**Enforcement:** CI `studio` job runs `svelte-check`, `eslint`, `prettier --check`, `playwright test`.
