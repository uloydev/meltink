# Installation & First Run

Status: Draft. Owner: TL. Target: **install → first run in < 5 min** (PRD metric).

## 1. Supported platforms

| OS | Arch | Status |
| --- | --- | --- |
| Linux | x86_64, aarch64 | Tier 1 |
| macOS | x86_64, arm64 | Tier 1 |
| Windows | x86_64 | Tier 1 (WSL2 recommended for dev) |

Single static binary; no runtime deps (SQLite bundled).

## 2. Install

### Prebuilt binary (primary)
```sh
# macOS / Linux
curl -fsSL https://get.meltink.dev | sh
# or download from releases and put `meltink` on PATH
```

### Cargo (from source)
```sh
cargo install meltink-cli --locked
```

### Docker (serve mode)
```sh
docker run -p 3000:3000 -v "$PWD":/project -w /project ghcr.io/meltink/meltink:0.1 serve --bind 0.0.0.0:3000 --token $T
```

Verify:
```sh
meltink --version
```

## 3. First run (5-minute path)

```sh
meltink init my-automations --mode durable
cd my-automations
meltink test                      # run the sample fixtures
meltink run stripe-onboarding --payload @examples/stripe.json --follow
meltink dev                       # open the Studio canvas at http://127.0.0.1:3000
```

Expected: `init` scaffolds a working 3-node sample; `test` is green; `dev` shows the canvas.

## 4. Toolchain (only for plugin authors)

Building wasm plugins requires the pinned toolchain (Spike D):
```sh
rustup target add wasm32-wasip3
cargo install cargo-component wasm-tools
```
See `09-plugin-authoring.md`. End users do **not** need Rust.

## 5. Upgrade

```sh
meltink backup --out backups/pre-upgrade.db
# replace binary
meltink migrate --storage        # or auto on next serve
meltink --version
```
See `18-ops-runbook.md` for rollback.

## 6. Uninstall

```sh
rm "$(command -v meltink)"
# project data lives in <project>/.meltink/ — remove per project
```

## 7. Troubleshooting install

| Symptom | Fix |
| --- | --- |
| `meltink: command not found` | Add install dir to `PATH`. |
| macOS "unidentified developer" | `xattr -d com.apple.quarantine $(command -v meltink)`. |
| GLIBC error on old Linux | Use the `musl` static build variant. |
| `wasm32-wasip3` target missing | `rustup target add wasm32-wasip3` (plugin authors only). |
