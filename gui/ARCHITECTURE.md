# Architecture — Vanguard GUI

GUI-specific architecture notes. Canonical variant rules live in [../AGENTS.md](../AGENTS.md) and product scope lives in [SPEC.md](SPEC.md).

- **Workspace Isolation**: Root `Cargo.toml` excludes `gui/` (`[workspace] exclude = ["gui"]`). Core `vanguard` keeps zero external dependencies; `gui/wasm/` (`vanguard-wasm`) depends on `vanguard` by path (`../..`) and `gui/web/` uses workspace-local `npm` cache (`gui/.tools/npm-cache`).
- **WASM-Safe Core Clock (`src/time.rs`)**: `SearchLimits::clock_ms: Option<ClockFn>` (`fn() -> u64`) lets `TimeManager` use `Instant::now()` on native (zero overhead) and an injected JS millisecond clock (`js_sys::Date::now`) on `wasm32-unknown-unknown` without runtime panics.
- **`vanguard-wasm` Bridge (`gui/wasm/`)**: Exposes `inspect_position(start_fen, uci_moves)`, `parse_move_sequence`, and `WasmSearcher`. Replays `start_fen + uci_moves` into `Position` so Zobrist threefold repetition, normalized FENs, SAN (`format_san`/`parse_san`), and stalemate-as-loss match core `vanguard` identically.
- **Pluggable Engine Boundary (`gui/web/src/engine/`)**: UI components communicate strictly through the TypeScript `EngineAdapter` interface so a future native PC adapter (local server or Tauri v2) can replace `WasmWorkerAdapter` without UI changes.
- **Dual-Path Worker & Cancellation (No COOP/COEP)**:
  - Fast rule/legality queries run synchronously via a lightweight non-searching rules WASM instance so pointer/drag UX has zero search-blocking latency.
  - Engine search runs in a dedicated Web Worker, streaming `SearchInfo` per depth via `postMessage` tagged with a monotonic `requestId` to drop stale replies.
  - Mid-search abort terminates and respawns the Worker (~98 KB embedded NNUE reloads in milliseconds), avoiding `SharedArrayBuffer` / COOP-COEP headers.
- **State, Persistence & PWA (`gui/web/`)**: Pure `gameReducer` timeline + `useChessClock` (`performance.now()`), versioned `localStorage` persistence validated through `vanguard-wasm` on boot, inline SVGs + synthesized Web Audio SFX (zero external CDNs), and `vite-plugin-pwa` precaching with env-configurable `VITE_BASE` (default `./`).
