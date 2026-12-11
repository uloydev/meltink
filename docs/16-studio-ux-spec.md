# Studio UX Spec

Status: Draft. Owner: PM + Design. Implementation: Svelte 5 + Svelte Flow.

## 1. Screens

1. **Workflow list** — workflows in the project, mode badge (stream/durable), last run status.
2. **Canvas** — the main editor: nodes, edges, trigger, minimap, viewport.
3. **Inspector** — right panel: selected node config, credentials, egress, ports.
4. **Run drawer** — bottom panel: live tap, node status, execution timeline.
5. **Test panel** — run fixtures, show pass/fail per case.

## 2. Canvas

- Nodes: title, `uses` badge, port handles (named), status dot (idle/running/ok/error).
- Edges: labeled by port; overflow policy shown on hover; animated when items flow.
- Trigger node pinned at left; DAG laid left→right.
- Minimap + zoom controls; `fit` button.
- Drag persists to `.layout.json` (debounced 300 ms); never writes logic.

## 3. Live execution

- On `exec.started`: canvas enters run mode; nodes get status dots.
- `exec.node_status` → recolor node; show `durationMs`.
- `exec.item_tapped` → increment edge counter; push truncated preview to run drawer.
- `exec.finished` → banner: completed/failed; failed node highlighted.

## 4. Inspector

- Config form generated from the node's `config-schema-json`.
- Fields with `{{ }}` show a hint + "expression" toggle.
- Credentials: alias dropdown (never shows secret value).
- Egress: chips; add/remove hosts.
- Edits produce `LogicPatch` ops (debounced); conflict (rev mismatch) shows a "reload" prompt.

## 5. States

| State | UI |
| --- | --- |
| Loading | skeleton canvas |
| Empty | "No workflows. Create one." |
| Graph error | inline banner with `line`, click scrolls to YAML (opens VS Code via deep link) |
| Conflict | modal: "Workflow changed on disk. Reload?" (from `graph.patch_rejected reason: rev_mismatch`) |
| Invalid edit | toast: "Edit rejected: <detail>" + revert canvas (from `graph.patch_rejected reason: invalid_graph`) |
| Node error | node red; run drawer shows error-kind + message |

## 6. Interactions

- Add node: palette (grouped by category) → drop → connects from selected node.
- Delete node: removes node + its edges (confirm).
- Reconnect edge: drag handle; changing `port` re-validates.
- Manual run: "Run" button → payload editor (JSON) + pinned-inputs toggle.

## 7. Accessibility (antislop-human)

- Keyboard: tab order through palette/inspector; Enter to add; Esc to cancel.
- Focus visible on all controls; nodes focusable.
- Contrast ≥ 4.5:1 for text, ≥ 3:1 for UI borders/status dots.
- Status not by color alone: dot + icon + label.
- Respect `prefers-reduced-motion` (disable edge animation).

## 8. Responsiveness

- Desktop-first (canvas needs width). Min supported width 1024px.
- Panels collapse to drawers under 1280px.

## 9. Non-goals (v0.2)

- Multi-user collaboration/cursors.
- Mobile editing.
- Inline JS editor (code node edited as text field only).

## 10. Two-way editing (conditional)

If shipped (see `02-mvp-scope.md` cut line): canvas edits → `LogicPatch` → CST write-back → `rev` broadcast. If cut: Studio is read-only render + tap + replay.
