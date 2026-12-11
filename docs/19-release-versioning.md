# Release & Versioning Policy

Status: Draft. Owner: TL.

## 1. Versions in play

| Version | Where | Bumps |
| --- | --- | --- |
| `engine_version` | `meltink.toml` | Feature/behavior changes |
| `schema_version` | DB `schema_version` table | Storage migrations |
| WIT package `meltink:engine@X.Y.Z` | `wit/meltink-engine.wit` | ABI changes |
| Workflow `version` | `.meltink.yaml` | Workflow schema changes |
| Plugin versions | `meltink.toml` / `meltink.lock` | Per-plugin |

## 2. Semver

- **MAJOR** — breaking: WIT ABI, workflow schema, CLI flags, storage schema (no auto-migrate).
- **MINOR** — additive: new nodes, new WIT funcs (backward compatible), new config fields.
- **PATCH** — fixes, no contract change.

## 3. Compatibility matrix

| Engine | WIT | Workflow schema | Storage schema |
| --- | --- | --- | --- |
| 0.1.x | 0.1.0 | 1 | 1 |
| 0.2.x | 0.1.0 | 1 | 2 |
| 1.0.0 | 1.0.0 | 1 | 3 |

Rule: engine supports its own WIT major and the immediately prior workflow schema (with migration). Storage migrations are forward-only.

## 4. Migrations

- Workflow schema: `meltink migrate --workflows` rewrites `.meltink.yaml` to the current version (CST-preserving).
- Storage: automatic on startup; backup first; forward-only.
- WIT: plugin authors rebuild against the new package; `meltink.lock` re-pins.

## 5. Deprecation

- Deprecations announced one MINOR before removal.
- Removed only in a MAJOR.
- Deprecation warnings logged + shown in `meltink dev`.

## 6. Release process

1. Update `CHANGELOG.md`.
2. Bump versions (engine/schema/WIT as needed).
3. Run full CI + fixtures + e2e.
4. Tag `vX.Y.Z`; publish binaries (Linux/macOS/Windows).
5. Attach checksums + `meltink.lock` schema note.

## 7. Pre-release channels

- `alpha` — spikes/incomplete.
- `beta` — feature-complete, testing.
- `stable` — released.

## 8. v0.x caveat

Pre-1.0 MINOR may include breaking changes with notice. Pin versions in production until 1.0.
