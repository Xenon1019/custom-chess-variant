# Vanguard

Zero-dependency Rust chess-variant engine (`engine/`) and offline-capable Web/PWA + WASM GUI (`gui/`) for **`custom-variant`**.

See [AGENTS.md](AGENTS.md) for canonical variant rules and engineering invariants, [engine/ARCHITECTURE.md](engine/ARCHITECTURE.md) and [gui/ARCHITECTURE.md](gui/ARCHITECTURE.md) for architecture notes, and [engine/BENCHMARKS.md](engine/BENCHMARKS.md) for performance baselines.

## Variant Highlights

- Modified start position (`Kd1`/`Qe1` for White; `Qd8`/`Ke8` for Black), no castling, no en passant, single-square pawn pushes.
- Orthogonal 2-then-1 blocked knight jumps with **asymmetric** attack paths.
- Destination-file pawn promotions (`a/h=R`, `b/g=N`, `c/f=B`, `d/e=Q`; never King).
- Per-pawn mandatory diagonal captures triggered **pseudo-legally**.
- Stalemate loses (tracked distinctly from checkmate); mate/stalemate on move 50 overrides the draw.

## Project Layout

| Path | Purpose |
|---|---|
| `engine/` | Zero-dependency Rust crate (`vanguard`): library, UCI binary, NNUE weights (`assets/vanguard.nnue`), runtime tablebase prober (`src/tb/`), examples, tests, Python verification tools (`tools/`), and engine docs (`ARCHITECTURE.md`, `BENCHMARKS.md`, `TODO.md`) |
| `tbgen/` | Standalone zero-dependency Rust crate (`tbgen`): multi-threaded retrograde generator, LZ4 packer, and forward Bellman verifier for 3–5 men Vanguard `.vtbw`/`.vtbd` and `.vtbm` (DTM) tablebases (depends only on `../engine`) |
| `gui/` | Cross-platform Web/PWA GUI: Rust WASM bridge (`gui/wasm/`), React + Vite + Tailwind PWA (`gui/web/`), build/verification scripts (`gui/scripts/`), and GUI docs (`SPEC.md`, `UI_DESIGN.md`, `ARCHITECTURE.md`, `TODO.md`, `README.md`) |
| `AGENTS.md` | Canonical variant rules and repository engineering invariants |
| `HANDOFF.md` | Current project status and module index |

---

## Prerequisites & Installation

### 1. Core Engine Prerequisites
- **Rust toolchain** (`rustup` + `cargo`, stable)
- **Python 3** (standard library only — used by `engine/tools/perft_oracle.py` and `engine/tools/uci_test.py`)

No external Rust crates or setup steps are required to build or test `engine/`.

### 2. GUI Prerequisites (WASM + Web/PWA)
- **Node.js** (v20+ / v22 recommended) and `npm`

Install the `wasm32-unknown-unknown` Rust target (in `~/.rustup`), workspace-local `wasm-bindgen-cli` (into `gui/.tools/linux/bin/`), and frontend npm packages (cached inside `gui/.tools/npm-cache/`):

```bash
# Install wasm32 target and workspace-local wasm-bindgen-cli
./gui/scripts/setup-tools.sh

# Install frontend dependencies (run inside gui/web so .npmrc resolves local cache)
cd gui/web && npm install && cd ../..
```

To cleanly uninstall workspace-local GUI tooling:

```bash
rm -rf gui/.tools gui/web/node_modules
# Optional: rustup target remove wasm32-unknown-unknown
```

---

## Building

### Engine (Native UCI Binary)

```bash
cargo build --manifest-path engine/Cargo.toml --release
# Output: engine/target/release/vanguard
```

*(You can also `cd engine` and run plain `cargo ...` commands directly.)*

### GUI (WASM Bridge + Web/PWA)

```bash
# 1. Build vanguard-wasm and emit bindings to gui/web/src/wasm-pkg/
./gui/scripts/build-wasm.sh            # release WASM build (use --dev for debug, --check for core wasm32 check)

# 2. Run local dev server (accessible from WSL & Windows localhost)
npm --prefix gui/web run dev

# 3. Build production offline PWA bundle into gui/web/dist/
npm --prefix gui/web run build
npm --prefix gui/web run preview       # preview production PWA locally

# Optional: build for a subpath static HTTPS host (e.g. GitHub Pages project site)
VITE_BASE=/chess-variant/ npm --prefix gui/web run build
```

---

## Testing & Verification

### Engine Tests, Lints & Protocol Checks

```bash
# Unit & integration tests (debug & release) and strict clippy lints
cargo test --manifest-path engine/Cargo.toml
cargo test --manifest-path engine/Cargo.toml --release
cargo clippy --manifest-path engine/Cargo.toml --all-targets -- -D warnings

# Perft / divide cross-check against independent Python oracle
cargo run --manifest-path engine/Cargo.toml --release --example perft -- --depth 5 --divide
python3 engine/tools/perft_oracle.py --depth 5 --divide

# End-to-end UCI protocol compliance & stdout hygiene
cargo build --manifest-path engine/Cargo.toml --release
python3 engine/tools/uci_test.py --bin engine/target/release/vanguard

# Self-play sanity games
cargo run --manifest-path engine/Cargo.toml --release --example selfplay -- --games 4 --depth 4 --diverse

# SPRT / gauntlet strength testing (built-in or UCI binaries)
cargo run --manifest-path engine/Cargo.toml --release --example sprt -- --engine-a builtin:nnue --engine-b builtin:hce --nodes 5000 --max-games 40 --concurrency 2 --no-sprt

# Performance benchmark suite (run after major perf-relevant engine changes)
cargo run --manifest-path engine/Cargo.toml --release --example bench

# Endgame tablebase generator tests, clippy & local 3-4m / 5m generation (outputs to gitignored tb/)
cargo clippy --manifest-path tbgen/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path tbgen/Cargo.toml --release
cargo run --manifest-path tbgen/Cargo.toml --release -- generate --out tb --max-men 4 --verify full  # 35 WDL/DTZ tables, ~70 MB, ~1.5 min
cargo run --manifest-path tbgen/Cargo.toml --release -- generate --out tb --max-men 4 --dtm          # 35 DTM (.vtbm) tables, ~70 MB, ~1.5 min
cargo run --manifest-path tbgen/Cargo.toml --release -- generate --out tb --max-men 5                # 145 tables, ~16.0 GB (~4.5 GB WDL + ~11.5 GB DTZ), ~3.5 hrs on 6C/12T (<1 GiB RAM)
cargo run --manifest-path tbgen/Cargo.toml --release -- stats --dir tb
cargo run --manifest-path tbgen/Cargo.toml --release -- probe --dir tb --fen "7k/8/5K2/4NN2/8/8/8/8 w - - 0 1"
```

### WASM & Web GUI Tests

```bash
# Core wasm32 compatibility & WASM wrapper lints/tests
./gui/scripts/build-wasm.sh --check
./gui/scripts/build-wasm.sh
cargo clippy --manifest-path gui/wasm/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path gui/wasm/Cargo.toml
node gui/scripts/test-wasm-node.mjs

# Frontend typecheck, lint, unit tests, production build & offline PWA audit
npm --prefix gui/web run typecheck
npm --prefix gui/web run lint
npm --prefix gui/web run test
npm --prefix gui/web run build
npm --prefix gui/web run verify:pwa

# Subpath PWA verification (matches GitHub Pages workflow)
VITE_BASE=/chess-variant/ npm --prefix gui/web run build
node gui/scripts/verify-pwa-dist.mjs --base /chess-variant/
```

---

## Running & Integration

### UCI Engine CLI

Vanguard reserves `stdout` strictly for UCI output and writes all diagnostics to `stderr`.

```bash
./engine/target/release/vanguard
```

- **Commands**: `uci`, `isready`, `ucinewgame`, `setoption`, `position startpos|fen ... moves ...`, `go` (`depth`, `nodes`, `movetime`, `wtime`, `btime`, `winc`, `binc`, `movestogo`, `infinite`), `stop`, `quit`.
- **Options**:
  - `Hash` (spin, `1..=1024`, default `16`)
  - `Clear Hash` (button)
  - `UCI_Variant` (combo, `custom-variant`)
  - `MoveNotation` (combo, default `UCI` | `SAN` | `Both`)
  - `UseNNUE` (check, default `true`; `false` switches to `evaluate_hce`)
  - `EvalFile` (string, default `assets/vanguard.nnue`; loads a custom `.nnue` file at runtime, falling back to the embedded default when absent)
  - `MultiPV` (spin, `1..=256`, default `1`)
  - `SyzygyPath` (string, default `<empty>`, `:`-separated on Unix / `;`-separated on Windows; also accepts `TablebasePath` alias)
  - `SyzygyProbeDepth` (spin, `1..=64`, default `1`; alias `TablebaseProbeDepth`)
  - `SyzygyProbeLimit` (spin, `0..=5`, default `5`; alias `TablebaseProbeLimit`)
  - `Syzygy50MoveRule` (check, default `true`; alias `Tablebase50MoveRule`)

```text
uci
isready
position startpos moves d2d3 e7e6
go depth 5
quit
```

### Offline Web/PWA Deployment

- Deploy `gui/web/dist/` to any static HTTPS host (GitHub Pages, Cloudflare Pages, Netlify) — **no COOP/COEP headers required** (`SharedArrayBuffer` is not used).
- Open over HTTPS (or `http://localhost` via `npm --prefix gui/web run preview`) and choose **Install Vanguard** (desktop Chrome/Edge) or **Add to Home screen / Install app** (Android Chrome).
- Regenerate local icons/favicon (zero external deps): `python3 gui/scripts/generate-icons.py`.
- Sync/optimize optional lazy-loaded Lichess piece sets (`gui/scripts/piece-sets.config.json`): `npm --prefix gui/web run pieces:sync`.

### Embedding `vanguard` in Another Rust Crate

Add `vanguard` as a path dependency (`vanguard = { path = "../engine" }`):

```rust
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use vanguard::{format_san, parse_san, Position, SearchLimits, Searcher};

let mut pos = Position::startpos();
let legal = pos.legal_moves();
let mv = pos.parse_uci_move("d2d3").unwrap();
assert!(legal.contains(mv));

let san = format_san(&pos, mv).unwrap();
assert_eq!(parse_san(&pos, &san).unwrap(), mv);
pos.make_move(mv);

let stop = Arc::new(AtomicBool::new(false));
let mut searcher = Searcher::with_stop_flag(16, Arc::clone(&stop));
let result = searcher.search_with_callback(
    &pos,
    &SearchLimits { max_depth: Some(5), ..Default::default() },
    |info| { let _ = info.depth; },
);
let _status = pos.game_status();
let _best = result.best_move;
```

Benchmarking utilities live under `vanguard::bench::*` (kept off the crate root so the GUI-facing API stays minimal).
