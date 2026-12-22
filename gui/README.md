# Vanguard GUI

Cross-platform Web/PWA + Rust WASM interface for Vanguard (`custom-variant`). See [SPEC.md](SPEC.md) for v1 scope, [UI_DESIGN.md](UI_DESIGN.md) (and `design/` mockups) for layout & theme tokens, and [TODO.md](TODO.md) for phase progress.

## Prerequisites & Workspace-Local Setup

Installed on host: `rustup`/`cargo` and `node`/`npm`.

Install the `wasm32-unknown-unknown` target (in `~/.rustup`) and workspace-local `wasm-bindgen-cli` (into `gui/.tools/linux/bin/`):

```bash
./gui/scripts/setup-tools.sh
```

## Build & Verify Commands

```bash
# Phase G0+: verify core vanguard compiles cleanly for wasm32
./gui/scripts/build-wasm.sh --check

# Phase G1+: build vanguard-wasm and emit bindings to gui/web/src/wasm-pkg/
./gui/scripts/build-wasm.sh
cargo clippy --manifest-path gui/wasm/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path gui/wasm/Cargo.toml
node gui/scripts/test-wasm-node.mjs

# Phase G2+: web frontend (run from gui/web so .npmrc resolves cache inside gui/.tools/npm-cache)
cd gui/web && npm install
cd ../..
npm --prefix gui/web run dev        # local server (accessible from WSL & Windows localhost)
npm --prefix gui/web run typecheck
npm --prefix gui/web run lint
npm --prefix gui/web run test
npm --prefix gui/web run build
npm --prefix gui/web run preview
```

## Clean Uninstall (Workspace Tooling)

```bash
rm -rf gui/.tools gui/web/node_modules
# Optional: rustup target remove wasm32-unknown-unknown
```
