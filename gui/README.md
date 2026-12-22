# Vanguard GUI

Cross-platform Web/PWA + Rust WASM interface for Vanguard (`custom-variant`). See [../README.md](../README.md) for full repository setup/build/test commands, [SPEC.md](SPEC.md) for v1 scope, [UI_DESIGN.md](UI_DESIGN.md) (and `design/` mockups) for layout & theme tokens, and [TODO.md](TODO.md) for phase progress.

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
npm --prefix gui/web run verify:pwa # verify manifest, icons, SW precache, base, zero CDN/COOP-COEP
npm --prefix gui/web run pieces:sync # fetch & SVGO-optimize piece sets from gui/scripts/piece-sets.config.json
npm --prefix gui/web run preview

# Subpath static HTTPS build (e.g. GitHub Pages project site)
VITE_BASE=/chess-variant/ npm --prefix gui/web run build
node gui/scripts/verify-pwa-dist.mjs --base /chess-variant/
```

## Offline PWA & Static HTTPS Hosting

- Regenerate app icons & favicon locally (zero external deps): `python3 gui/scripts/generate-icons.py`.
- Deploy `gui/web/dist/` to any static HTTPS host (GitHub Pages, Cloudflare Pages, Netlify) — **no COOP/COEP headers required** (`SharedArrayBuffer` is not used).
- `manifest.webmanifest`, Service Worker (`sw.js`), `vanguard_wasm_bg-*.wasm`, worker, JS/CSS, default inline `classic` pieces, and icons are all precached for 100% offline use.
- Optional Lichess piece sets (`assets/piece-set-*.js`, configured in `gui/scripts/piece-sets.config.json` and attributed in `gui/web/src/theme/pieceSets/LICENSES.md`) are excluded from initial precache, lazy-loaded on selection, and runtime-cached via Workbox `CacheFirst` (`vanguard-piece-sets-v1`) with `classic` fallback when offline.
- **Install**: Open over HTTPS (or `http://localhost` via `npm --prefix gui/web run preview`) and choose **Install Vanguard** (Chrome/Edge desktop) or **Add to Home screen / Install app** (Android Chrome).

## Clean Uninstall (Workspace Tooling)

```bash
rm -rf gui/.tools gui/web/node_modules
# Optional: rustup target remove wasm32-unknown-unknown
```
