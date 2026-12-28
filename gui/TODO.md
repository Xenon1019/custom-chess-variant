# TODO — Vanguard GUI

Specification: [SPEC.md](SPEC.md) · Architecture: [ARCHITECTURE.md](ARCHITECTURE.md) · Core Engine Backlog: [../engine/TODO.md](../engine/TODO.md)

## Phases (G0–G5)

- [x] **Phase G0**: Workspace-local `wasm32` toolchain (`gui/scripts/`), core `engine/src/time.rs` `ClockFn` hook, GUI docs (`gui/{TODO,ARCHITECTURE,README}.md`)
- [x] **Phase G1**: `gui/wasm/` (`vanguard-wasm`) crate (`inspect_position`, `parse_move_sequence`, `WasmSearcher`) + variant bridge tests + Node WASM parity smoke test
- [x] **Phase G2**: Lock `gui/UI_DESIGN.md` (desktop & Android wireframes/themes + `gui/design/` mockups) -> `gui/web/` scaffold, `EngineAdapter`, Web Worker (`requestId` + fast-restart abort), interactive Board & Staunton SVGs
- [x] **Phase G3**: Play vs Vanguard, Pass-and-Play, Analysis Mode (eval bar, best-move arrow, PV, FEN I/O), chess clocks, linear move history (`SAN`/`UCI`), Checkmate vs Stalemate-Loss vs Draw banners, Rules modal, keyboard shortcuts
- [x] **Phase G4**: Dark-first polish, 4 board themes, Web Audio SFX + mute toggle, `localStorage` persistence & recovery, Android portrait layout tuning
- [x] **Phase G5**: Offline PWA packaging (`vite-plugin-pwa`), `VITE_BASE` portability (`./` + subpath), app icons, static HTTPS deployment & offline verification

## Bug Fixes

- [x] Fix mobile page auto-scroll on move (`MoveList` `scrollIntoView` scrolls document viewport instead of only the move list container)
- [x] Fix Analysis Mode evaluation box resizing as depths/PVs update (lock PV container height, non-wrapping stats row, and fixed-width score slots)

## Code Review Backlog

### High (Gameplay & Accessibility)
- [x] `[High]` Prevent history navigation in timed `play_ai` from freezing and flagging the engine clock (`gui/web/src/App.tsx`, `useEngineController.ts`)
- [x] `[High]` Make `Board` keyboard-operable (`Enter`/`Space` + arrow navigation, roving `tabIndex`) and fix ARIA `role="grid"` / `row` / `gridcell` structure (`gui/web/src/components/Board/Board.tsx`)

### Medium (Variant Fidelity, Offline PWA, Clocks, WASM Bridge & UX)
- [x] Show terminal outcome (`1-0` / `0-1` / `0.00`) in `AnalysisPanel` header and skip `staticEval` on terminal positions, matching `EvalBar` on stalemate-losses (`AnalysisPanel.tsx`, `useEngineController.ts`)
- [x] Remove `skipWaiting: true` (or use `registerType: 'prompt'`) so mid-session SW cache cleanup cannot break offline Worker respawn (`gui/web/vite.config.ts`)
- [x] Fix Undo/fork after clock timeout immediately re-flagging at `0:00.0` (`gameReducer.ts`, `useChessClock.ts`, `App.tsx`)
- [x] Guard `FenMoveIO` adapter prop with `adapterReady ? adapterRef.current : null` (`App.tsx`)
- [x] Eliminate 10 Hz `keydown` listener churn during timed games by stabilizing/destructuring `engine` and `clock` callbacks (`App.tsx`, `useChessClock.ts`, `useEngineController.ts`)
- [x] Use local string draft state for numeric depth/movetime inputs so backspace editing doesn't clamp on every keystroke (`GameSettingsPanel.tsx`, `NewGameModal.tsx`)
- [x] Add modal focus management: initial focus, focus trap, and focus restoration on close (`RulesModal.tsx`, `NewGameModal.tsx`)
- [x] Add board click-to-deselect and `!event.isPrimary || drag` multi-touch guard (`Board.tsx`)
- [x] Optimize `gui/wasm/src/bridge.rs` (avoid O(N²) `legal_moves()` in `inspect_position` via `format_san_with_legal`; skip SAN replay in `static_eval`/`search`) + add terminal-search & `parse_move_sequence` edge-case tests (`gui/wasm/tests/variant_bridge.rs`)
- [x] Prefer monotonic `performance.now()` (with `Date.now()` fallback) in `wasm_now_ms` (`gui/wasm/src/lib.rs`)

### Low / Polish
- [x] Add clipboard fallback (`execCommand('copy')` / error notice) for non-HTTPS LAN previews (`FenMoveIO.tsx`)
- [x] Darken `--accent` and `--status-draw` slightly to meet WCAG AA 4.5:1 for 12px text (`index.css`, `GameStatusBanner.tsx`)
- [x] Add missing ARIA (`aria-pressed`, `aria-label` on `∞`/custom inputs, `aria-controls`/`tabpanel`), `focus-visible` rings, and 44px mobile hit targets (`NewGameModal.tsx`, `RulesModal.tsx`, `App.tsx`)
- [x] Keep desktop `EvalBar` flush with board on wide-short viewports (`App.tsx`)
- [x] Ignore `Space` shortcut on terminal positions (`useKeyboardShortcuts.ts`, `App.tsx`)
- [x] Keep `GameStatusBanner` `aria-live="polite"` container mounted across ongoing/terminal transitions (`GameStatusBanner.tsx`)
- [x] Clamp upper bounds & reconcile preset in `sanitizeTimeControl` (`persistence.ts`), and skip forward slide animation when stepping backward in history (`Board.tsx`)

## Post-v1 Completed

- [x] Captured pieces & material difference bar (`gui/web/src/state/material.ts`, `PlayerBar.tsx`)
- [x] Pass-and-Play auto-flip toggle (`gameReducer.ts`, `persistence.ts`, `GameSettingsPanel.tsx`)
- [x] Premoves in Play vs Vanguard (`Board.tsx`, `boardThemes.ts`, `App.tsx`, validated via `vanguard-wasm` `legalMoves`)
- [x] PWA "Update available — Reload" prompt (`gui/web/src/hooks/usePwaUpdate.ts`, `App.tsx`)
- [x] `MultiPV` analysis lines UI (`1..5` lines selector, White-anchored eval bar, ranked board arrows, hover highlight, click-to-play, persisted count; `gui/wasm/`, `gui/web/src/{engine,state,hooks,components}/`)
- [x] Lazy-loaded SVGO-optimized Lichess piece sets (`chessnut`, `spatial`, `fantasy`, `celtic`, `kiwen-suwi` + inline `classic` fallback; repeatable `pieces:sync` pipeline, isolated `<img>` data-URI chunks, Workbox `CacheFirst` runtime caching; `gui/scripts/{piece-sets.config.json,import-piece-sets.mjs}`, `gui/web/src/theme/pieceSets/`)
- [x] PGN export: copy PGN text and download `.pgn` file with Vanguard headers (`Variant`, `SetUp`, `FEN`, `TimeControl`, `Termination`) and SAN movetext (`gui/web/src/state/pgn.ts`, `gui/web/src/components/FenMoveIO.tsx`)
- [x] Visual Board Editor: interactive palette/move/erase/drag editor modal with presets, metadata inputs, and live `vanguard-wasm` validation (`gui/web/src/state/boardEditor.ts`, `gui/web/src/components/BoardEditorModal.tsx`)
- [x] Engine vs Engine mode (`ai_vs_ai`): isolated per-side TT slots (`8 MB` each), Start/Pause/Step/Swap Sides/Move Delay, live telemetry & EvalBar (`gui/web/src/engine/engine.worker.ts`, `gui/web/src/components/EngineMatchPanel.tsx`, `gui/web/src/hooks/useEngineController.ts`)
- [x] Nested variation trees (Analysis Mode): immutable tree + derived `moves`/`viewPly` current-line projection, per-leaf WASM SAN caching, indented inline MoveList with Promote/Delete controls, `↑`/`↓` sibling cycling, backward-compatible WASM-validated persistence with linear fallback, and PGN RAV export (`gui/web/src/state/{variationTree,treeSan,gameReducer,persistence,pgn}.ts`, `gui/web/src/components/MoveList.tsx`, `gui/web/src/hooks/useKeyboardShortcuts.ts`, `gui/web/src/App.tsx`)
- [x] Endgame tablebases in Web/PWA: built-in precached 3-men WDL+DTZ+DTM (`gui/web/public/tb3/`, ~250 KB) + local `tb/` folder streaming (`.vtbw`/`.vtbd`/`.vtbm`, 3–5 men, up to 16 GB) via Web Worker `FileReaderSync` over `engine::tb::RandomAccessRead`/`TbSource::Custom`, Chromium IndexedDB directory handle persistence/reconnect, auto re-sync on Worker respawn, `AnalysisPanel` TB WDL/DTM (`M<N>`)/DTZ badge & `tbHits`, and `+M<N>`/`+TB`/`-TB` score formatting (`engine/src/tb/probe.rs`, `gui/wasm/src/{bridge,lib}.rs`, `gui/web/src/{engine,state,hooks,components}/`)

## Deferred GUI Backlog (Post-v1)

- PGN variation import (RAV)
- Native PC `EngineAdapter` backend (local bridge or Tauri v2)
