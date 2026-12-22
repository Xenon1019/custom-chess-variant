# Vanguard GUI — Directory Rules

GUI-specific engineering invariants for `gui/wasm/` and `gui/web/`. Canonical variant rules live in [../AGENTS.md](../AGENTS.md) and product scope lives in [SPEC.md](SPEC.md); do not duplicate either here.

## Invariants
- **Single source of truth for rules**: Never reimplement Vanguard movement, mandatory pawn captures, asymmetric knight paths, destination-file promotions, stalemate-as-loss, SAN, or FEN normalization in TypeScript/React — delegate exclusively to `vanguard-wasm`.
- **Pluggable backend boundary**: UI components must communicate with the engine strictly through the TypeScript `EngineAdapter` interface; never import generated `wasm-pkg` directly from UI components.
- **No COOP/COEP dependency**: Never require `SharedArrayBuffer` or special HTTP headers. Stream live search info via standard Worker `postMessage` and cancel mid-search via fast Worker restart.
- **100% offline PWA**: Zero external CDN fonts, icons, images, scripts, or audio files. Core assets and default inline pieces bundle locally and precache via the Service Worker; optional piece sets bundle locally as lazy `piece-set-*.js` chunks excluded from precache and runtime-cached via Workbox `CacheFirst` with inline `classic` fallback.
- **Workspace-local tooling & 0-dep core**: Core `vanguard` stays strictly zero external dependencies. Keep `wasm-bindgen-cli` (`gui/.tools/linux/bin/`) and `npm` packages/cache (`gui/web/node_modules/`, `gui/.tools/npm-cache/`) workspace-local (only the `wasm32-unknown-unknown` target lives in `~/.rustup`).
- **Board hygiene**: Follow [SPEC.md](SPEC.md) — minimal/clean board (legal dots only, no extra variant overlays), distinct Checkmate vs Stalemate (Loss) vs Draw banners, and concise docs.
