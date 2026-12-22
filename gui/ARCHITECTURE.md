# Architecture — Vanguard GUI

GUI-specific architecture notes. Canonical variant rules live in [../AGENTS.md](../AGENTS.md) and product scope lives in [SPEC.md](SPEC.md).

- **Workspace Isolation**: Core `vanguard` lives in its own standalone crate at `engine/` (zero external dependencies); `gui/wasm/` (`vanguard-wasm`) depends on `vanguard` by path (`../../engine`) and `gui/web/` uses workspace-local `npm` cache (`gui/.tools/npm-cache`).
- **WASM-Safe Core Clock (`engine/src/time.rs`)**: `SearchLimits::clock_ms: Option<ClockFn>` (`fn() -> u64`) lets `TimeManager` use `Instant::now()` on native (zero overhead) and an injected JS millisecond clock (`js_sys::Date::now`) on `wasm32-unknown-unknown` without runtime panics.
- **`vanguard-wasm` Bridge (`gui/wasm/`)**: Exposes `inspect_position(start_fen, uci_moves)`, `parse_move_sequence`, and `WasmSearcher` (with per-search `multiPv` streaming and `pvLines` output, always reset cleanly on single-PV searches). Replays `start_fen + uci_moves` into `Position` so Zobrist threefold repetition, normalized FENs, SAN (`format_san`/`parse_san`), and stalemate-as-loss match core `vanguard` identically.
- **Pluggable Engine Boundary (`gui/web/src/engine/`)**: UI components communicate strictly through the TypeScript `EngineAdapter` interface so a future native PC adapter (local server or Tauri v2) can replace `WasmWorkerAdapter` without UI changes.
- **Dual-Path Worker & Cancellation (No COOP/COEP)**:
  - Fast rule/legality queries run synchronously via a lightweight non-searching rules WASM instance so pointer/drag UX has zero search-blocking latency.
  - Engine search runs in a dedicated Web Worker, streaming `SearchInfo` per depth via `postMessage` tagged with a monotonic `requestId` to drop stale replies.
  - Mid-search abort terminates and respawns the Worker (~201 KB embedded NNUE reloads in milliseconds), avoiding `SharedArrayBuffer` / COOP-COEP headers.
- **State, Persistence & PWA (`gui/web/`)**: Pure `gameReducer` timeline + `useChessClock` (`performance.now()`), versioned `localStorage` persistence validated through `vanguard-wasm` on boot, inline default `classic` SVGs + synthesized Web Audio SFX (zero external CDNs), and `vite-plugin-pwa` precaching with env-configurable `VITE_BASE` (default `./`). Optional piece sets are fetched & SVGO-optimized via `npm run pieces:sync` (`gui/scripts/{piece-sets.config.json,import-piece-sets.mjs}`), emitted as isolated `assets/piece-set-<id>-<hash>.js` data-URI chunks excluded from precache, and runtime-cached via Workbox `CacheFirst` (`vanguard-piece-sets-v1`).
