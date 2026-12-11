# Third-Party & Licensing Policy

Status: Draft. Owner: TL. Project license: Apache 2.0.

## 1. Allowed licenses

| License | Allowed | Notes |
| --- | --- | --- |
| MIT, Apache-2.0, BSD-2/3, ISC | Yes | Default acceptable. |
| MPL-2.0 | Yes (file-level copyleft) | Keep modifications to those files open. |
| LGPL-2.1/3.0 | With review | Dynamic linking only; no static bundling into binary without sign-off. |
| GPL/AGPL | No | Incompatible with Apache-2.0 distribution. |
| Unknown/proprietary | No | Require explicit approval + license text. |

## 2. Key dependencies (verify licenses at adoption)

| Dep | Use | License (verify) |
| --- | --- | --- |
| `tokio` | async runtime | MIT |
| `wasmtime` | wasm host | Apache-2.0 WITH LLVM-exception |
| `axum` | HTTP server | MIT |
| `saphyr` | YAML CST | MIT/Apache (verify) |
| `jsonata-rs` | expression engine | MIT/Apache (verify) |
| `rusqlite` / `sqlx` | SQLite | MIT/Apache |
| `rust-embed` | embed assets | MIT |
| `notify` | fs watcher | MIT/Apache |
| `keyring` | secret storage | MIT/Apache |
| `age` | encrypted file fallback | BSD-3 |
| `quickjs` (wasm) | JS node | MIT (verify wasm port) |
| `@xyflow/svelte` | canvas | MIT |
| `svelte` | UI | MIT |

Action: each dependency added to `deny.toml` and checked in CI (`cargo-deny`).

## 3. `cargo-deny` config (CI gate)

- `licenses`: allow list above.
- `bans`: no GPL/AGPL; warn on duplicate crates.
- `advisories`: fail on RustSec advisories.
- `sources`: crates.io only (no git deps without review).

## 4. Contribution licensing

- Contributions under Apache-2.0 (inbound = outbound). No CLA required for MVP; add DCO sign-off.
- `LICENSE` + `NOTICE` maintained.

## 5. Vendored / forked code

- Must retain original license headers.
- Document fork reason + upstream link in `docs/`.
- Security patches tracked.

## 6. Binary distribution

- Static binary bundles Apache-2.0 code + deps; include `NOTICE` with third-party attributions.
- Wasm plugins bundled separately keep their own licenses in `meltink.lock` metadata.
