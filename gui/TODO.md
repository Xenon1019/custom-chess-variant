# TODO — Vanguard GUI

Specification: [SPEC.md](SPEC.md) · Architecture: [ARCHITECTURE.md](ARCHITECTURE.md) · Core Engine Backlog: [../TODO.md](../TODO.md)

## Phases (G0–G5)

- [x] **Phase G0**: Workspace-local `wasm32` toolchain (`gui/scripts/`), core `src/time.rs` `ClockFn` hook, GUI docs (`gui/{TODO,ARCHITECTURE,README}.md`)
- [x] **Phase G1**: `gui/wasm/` (`vanguard-wasm`) crate (`inspect_position`, `parse_move_sequence`, `WasmSearcher`) + variant bridge tests + Node WASM parity smoke test
- [x] **Phase G2**: Lock `gui/UI_DESIGN.md` (desktop & Android wireframes/themes + `gui/design/` mockups) -> `gui/web/` scaffold, `EngineAdapter`, Web Worker (`requestId` + fast-restart abort), interactive Board & Staunton SVGs
- [x] **Phase G3**: Play vs Vanguard, Pass-and-Play, Analysis Mode (eval bar, best-move arrow, PV, FEN I/O), chess clocks, linear move history (`SAN`/`UCI`), Checkmate vs Stalemate-Loss vs Draw banners, Rules modal, keyboard shortcuts
- [x] **Phase G4**: Dark-first polish, 4 board themes, Web Audio SFX + mute toggle, `localStorage` persistence & recovery, Android portrait layout tuning
- [x] **Phase G5**: Offline PWA packaging (`vite-plugin-pwa`), `VITE_BASE` portability (`./` + subpath), app icons, static HTTPS deployment & offline verification

## Bug Fixes

- [x] Fix mobile page auto-scroll on move (`MoveList` `scrollIntoView` scrolls document viewport instead of only the move list container)
- [x] Fix Analysis Mode evaluation box resizing as depths/PVs update (lock PV container height, non-wrapping stats row, and fixed-width score slots)

## Deferred GUI Backlog (Post-v1)

- Engine vs Engine mode (e.g., NNUE vs HCE)
- Visual Board Editor
- `MultiPV` analysis lines UI (once `MultiPV` lands in core `vanguard`)
- Nested variation trees
- Premoves in Play vs Vanguard
- Captured pieces & material difference bar
- Pass-and-Play auto-flip toggle
- Native PC `EngineAdapter` backend (local bridge or Tauri v2)
