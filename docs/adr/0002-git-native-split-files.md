# ADR-02 — Git-Native Split Files (yaml-edit CST)

- Status: Accepted (Spike B PASS, 2026-12-09; saphyr rejected, yaml-edit chosen)
- Date: 2026-12-08
- Deciders: TL

## Context

Workflow logic must be reviewable in git (clean diffs). Canvas geometry (node positions) changes constantly and must not pollute logic commits. Two-way editing requires rewriting `.meltink.yaml` without destroying comments or key order.

## Decision

Store logic in `.meltink.yaml` and canvas geometry in `.layout/<name>.layout.json`. Use `yaml-edit` (lossless rowan CST) to parse/serialize YAML so comments and ordering are preserved across `LogicPatch` edits. `saphyr` was evaluated and rejected: it has no comment preservation.

## Alternatives considered

- **Single JSON file** — no comments, noisy diffs. Rejected.
- **`serde_yaml`** — archived/unmaintained, loses comments. Rejected.
- **`saphyr`** — has an `annotated` module but no comment-preserving emitter; comments dropped on round-trip. Rejected (Spike B).
- **Embed geometry in YAML** — drag pollutes logic commits. Rejected.

## Consequences

- Positive: clean PR diffs; canvas drags never touch logic.
- Negative: depends on a reliable CST; requires bidirectional sync + echo suppression.
- **Gate:** if Spike B fails, fall back to a minimal custom writer or restrict write-back to layout (read-only logic in Studio).
