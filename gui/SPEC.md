# Vanguard GUI — Specification (v1)

Design specification for the cross-platform Vanguard GUI. Canonical variant rules live in [../AGENTS.md](../AGENTS.md) and are not duplicated here.

## Overview & Target Platforms

- **Windows**: Runs in any modern browser (via local server) and installs as a standalone offline **Desktop PWA** in Chrome/Edge (completely outside WSL).
- **WSL**: Runs via local dev/preview server (`localhost` forwards seamlessly from WSL2 to Windows browsers; no WSLg required).
- **Android**: Deployed as static HTTPS files (e.g., GitHub Pages / Cloudflare Pages) and installed as a 100% offline **PWA**.

## Architecture & Tech Stack

- **Frontend (`gui/web/`)**: Vite + TypeScript + React + Tailwind CSS + `vite-plugin-pwa` (offline caching & install manifest).
- **WASM Wrapper (`gui/wasm/`)**: Thin `wasm-bindgen` crate (`vanguard-wasm`) depending on core `vanguard` via path (`path = "../.."`), executing inside a dedicated Web Worker.
- **Pluggable Backend**: UI talks exclusively through a TypeScript `EngineAdapter` interface so a native PC backend (local server or Tauri v2) can plug in later without changing UI components.
- **Zero-Dep Core Invariant**: Root `Cargo.toml` excludes `gui/` via `[workspace] exclude = ["gui"]` so core `vanguard` remains strictly zero-dependency. Core will only need a tiny `wasm32`-safe clock hook in `src/time.rs` (since `std::time::Instant::now()` panics on `wasm32-unknown-unknown`).

## Web Worker Execution & Cancellation (No COOP/COEP)

- Search runs off the main thread in a dedicated Web Worker.
- Live `on_info` updates (depth, score, nodes, NPS, PV) stream via standard `postMessage`.
- Mid-search abort/cancel works on any static HTTPS host **without** `SharedArrayBuffer` or COOP/COEP headers via fast Worker termination/restart (`assets/vanguard.nnue` is ~98 KB).

## Repository Layout

| Path | Purpose |
|---|---|
| `gui/SPEC.md` | This specification |
| `gui/wasm/` | `vanguard-wasm` Rust/WASM crate (excluded from root Cargo workspace) |
| `gui/web/` | Vite + TypeScript + React + Tailwind CSS PWA |

## v1 Game & Study Modes

1. **Play vs Vanguard**: Side selection (White / Black / Random), optional chess clocks (`Unlimited`, `3+2`, `5+0`, `10+5`, custom), engine strength presets (`Fast` / `Medium` / `Strong`), manual Depth / Movetime controls, and `NNUE` / `HCE` toggle.
2. **Pass-and-Play**: Local 2-player game on PC or phone with optional chess clocks.
3. **Analysis Mode**: Live eval bar, best-move arrow, single-PV line (UI structured to accommodate `MultiPV` once added to core `vanguard`), and FEN import/export.

## Board UX, Variant Handling & Controls

- **Minimal/clean board**: Standard legal-move dots only (no extra variant overlays), board coordinates (`a–h` / `1–8`), last-move highlight, and in-check king highlight.
- **End-of-game & Rules**: Distinct banners for **Checkmate** vs **Stalemate (Loss)** vs **Draw** (threefold / 50-move / insufficient material), plus a collapsible **Rules** modal summarizing [../AGENTS.md](../AGENTS.md).
- **Interactions**: Click-to-move and drag-and-drop (unified pointer events for mouse & touch), smooth piece slides, Resign / New Game / Flip Board buttons.
- **Keyboard Shortcuts**: `Left` / `Right` / `Home` / `End` for move history, `F` to flip board, `Space` to toggle analysis.

## Move History, Visual Style & Persistence

- **Move List**: Linear history — click any ply or use arrow keys to step back/forward, Undo/Takeback, playing from an earlier ply forks/replaces the tail, `SAN` / `UCI` notation toggle (backed by `vanguard::format_san` / `parse_san`), and FEN + move-list copy/paste.
- **Visual Style**: Dark-first modern chess UI (Lichess-inspired), crisp Staunton SVG pieces, board theme switcher, and toggleable sound effects.
- **Persistence**: `localStorage` for user settings and auto-resume of the last game.

## Deferred Beyond v1

- Engine vs Engine mode
- Visual Board Editor
- `MultiPV` engine support (until added to core `vanguard`)
- Nested variation trees
- Premoves
- Captured pieces / material difference bar
- Pass-and-Play auto-flip toggle
- Native PC bridge / Tauri v2 wrapper

## Toolchain Prerequisites

- Rust target: `rustup target add wasm32-unknown-unknown`
- WASM bundler: `wasm-pack`
- Node.js (`npm` or `pnpm`)
