# Vanguard GUI — Specification (v1)

Design specification for the cross-platform Vanguard GUI. Canonical variant rules live in [../AGENTS.md](../AGENTS.md) and are not duplicated here.

## Overview & Target Platforms

- **Windows**: Runs in any modern browser (via local server) and installs as a standalone offline **Desktop PWA** in Chrome/Edge (completely outside WSL).
- **WSL**: Runs via local dev/preview server (`localhost` forwards seamlessly from WSL2 to Windows browsers; no WSLg required).
- **Android**: Deployed as static HTTPS files (e.g., GitHub Pages / Cloudflare Pages) and installed as a 100% offline **PWA**.

## Architecture & Tech Stack

- **Frontend (`gui/web/`)**: Vite + TypeScript + React + Tailwind CSS + `vite-plugin-pwa` (offline caching & install manifest).
- **WASM Wrapper (`gui/wasm/`)**: Thin `wasm-bindgen` crate (`vanguard-wasm`) depending on core `vanguard` via path (`path = "../../engine"`), executing inside a dedicated Web Worker.
- **Pluggable Backend**: UI talks exclusively through a TypeScript `EngineAdapter` interface so a native PC backend (local server or Tauri v2) can plug in later without changing UI components.
- **Zero-Dep Core Invariant**: Core `vanguard` lives in its own standalone crate (`engine/`) with zero external dependencies, with a tiny `wasm32`-safe clock hook in `engine/src/time.rs` (since `std::time::Instant::now()` panics on `wasm32-unknown-unknown`).

## Web Worker Execution & Cancellation (No COOP/COEP)

- Search runs off the main thread in a dedicated Web Worker.
- Live `on_info` updates (depth, score, nodes, NPS, PV) stream via standard `postMessage`.
- Mid-search abort/cancel works on any static HTTPS host **without** `SharedArrayBuffer` or COOP/COEP headers via fast Worker termination/restart (`engine/assets/vanguard.nnue` is ~201 KB).

## Repository Layout

| Path | Purpose |
|---|---|
| `gui/SPEC.md` | This specification |
| `gui/wasm/` | `vanguard-wasm` Rust/WASM crate (depends on `../../engine`) |
| `gui/web/` | Vite + TypeScript + React + Tailwind CSS PWA |

## v1 Game & Study Modes

1. **Play vs Vanguard**: Side selection (White / Black / Random), optional chess clocks (`Unlimited`, `3+2`, `5+0`, `10+5`, custom), engine strength presets (`Fast` / `Medium` / `Strong`), manual Depth / Movetime controls, and `NNUE` / `HCE` toggle.
2. **Pass-and-Play**: Local 2-player game on PC or phone with optional chess clocks.
3. **Analysis Mode**: Live eval bar, `MultiPV` lines (`1..5` selector, persisted, anchored to line 1), ranked board arrows with hover highlight, click-to-play first PV move, and FEN import/export.

## Board UX, Variant Handling & Controls

- **Minimal/clean board**: Standard legal-move dots only (no extra variant overlays), board coordinates (`a–h` / `1–8`), last-move highlight, and in-check king highlight.
- **End-of-game & Rules**: Distinct banners for **Checkmate** vs **Stalemate (Loss)** vs **Draw** (threefold / 50-move / insufficient material), plus a collapsible **Rules** modal summarizing [../AGENTS.md](../AGENTS.md).
- **Interactions**: Click-to-move and drag-and-drop (unified pointer events for mouse & touch), smooth piece slides, Resign / New Game / Flip Board buttons.
- **Keyboard Shortcuts**: `Left` / `Right` / `Home` / `End` for move history, `Up` / `Down` to cycle sibling variations in Analysis Mode, `F` to flip board, `Space` to toggle analysis.

## Move History, Visual Style & Persistence

- **Move List**: Nested variation trees in Analysis Mode (branching from any ply, Promote/Delete controls, `↑`/`↓` sibling cycling, PGN RAV export, WASM-validated persistence with linear fallback); linear history in gameplay modes (forking replaces the tail). Click any move or use arrow keys to navigate, Undo/Takeback, `SAN` / `UCI` notation toggle (backed by `vanguard::format_san` / `parse_san`), and FEN + move-list copy/paste.
- **Visual Style**: Dark-first modern chess UI (Lichess-inspired), crisp Staunton SVG pieces, board theme switcher, and toggleable sound effects.
- **Persistence**: `localStorage` for user settings and auto-resume of the last game.

## Deferred Beyond v1

- Engine vs Engine mode
- Visual Board Editor
- Native PC bridge / Tauri v2 wrapper

## Toolchain Prerequisites

- Rust target: `rustup target add wasm32-unknown-unknown`
- WASM bundler: `wasm-pack`
- Node.js (`npm` or `pnpm`)
