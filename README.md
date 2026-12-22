# Vanguard

Zero-dependency Rust chess-variant engine and embeddable library for **`custom-variant`**.

See [AGENTS.md](AGENTS.md) for canonical variant rules and engineering invariants, [ARCHITECTURE.md](ARCHITECTURE.md) for design notes, and [BENCHMARKS.md](BENCHMARKS.md) for performance baselines.

## Variant Highlights

- Modified start position (`Kd1`/`Qe1` for White; `Qd8`/`Ke8` for Black), no castling, no en passant, single-square pawn pushes.
- Orthogonal 2-then-1 blocked knight jumps with **asymmetric** attack paths.
- Destination-file pawn promotions (`a/h=R`, `b/g=N`, `c/f=B`, `d/e=Q`; never King).
- Per-pawn mandatory diagonal captures triggered **pseudo-legally**.
- Stalemate loses (tracked distinctly from checkmate); mate/stalemate on move 50 overrides the draw.

## Quick Start

```bash
# Build optimized UCI binary
cargo build --release

# Run UCI engine
./target/release/vanguard

# Run tests (debug & release) and strict lints
cargo test
cargo test --release
cargo clippy --all-targets -- -D warnings

# Run perft / divide CLI and compare against the independent Python oracle
cargo run --release --example perft -- --depth 5 --divide
python3 tools/perft_oracle.py --depth 5 --divide

# Verify UCI protocol compliance & stdout hygiene
python3 tools/uci_test.py --bin target/release/vanguard

# Run self-play sanity games
cargo run --release --example selfplay -- --games 4 --depth 4 --diverse

# Run performance benchmarks (required after major perf-relevant changes)
cargo run --release --example bench
```

## UCI Protocol & Options

Vanguard reserves `stdout` strictly for UCI output and writes all diagnostics to `stderr`.

- **Commands**: `uci`, `isready`, `ucinewgame`, `setoption`, `position startpos|fen ... moves ...`, `go` (`depth`, `nodes`, `movetime`, `wtime`, `btime`, `winc`, `binc`, `movestogo`, `infinite`), `stop`, `quit`.
- **Options**:
  - `Hash` (spin, `1..=1024`, default `16`)
  - `Clear Hash` (button)
  - `UCI_Variant` (combo, `custom-variant`)
  - `MoveNotation` (combo, default `UCI` | `SAN` | `Both`)
  - `UseNNUE` (check, default `true`; `false` switches to `evaluate_hce`)

```text
uci
isready
position startpos moves d2d3 e7e6
go depth 5
quit
```

## GUI Integration Guide

### Connecting a UCI GUI

1. Point the GUI to `target/release/vanguard` (or `vanguard.exe` on Windows).
2. Keep `MoveNotation` set to `UCI` for maximum compatibility (`SAN` and `Both` are intended for human/debug inspection; stalemate emits no suffix in SAN).
3. Use `UCI_Variant=custom-variant` and the start FEN from [AGENTS.md](AGENTS.md).
4. Note: standard chess GUIs do not natively validate Vanguard's orthogonal 2-then-1 blocked knight jumps or pseudo-legal mandatory pawn captures.

### Embedding `vanguard` in a Rust GUI Crate

Add `vanguard` as a path dependency and drive the board, SAN, and async search APIs directly:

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

## Project Layout

| Path | Purpose |
|---|---|
| `src/variant.rs` | Isolated variant metadata, start FEN, knight steps, promotion & pawn rules |
| `src/{types,moves,attacks,zobrist,board,fen}.rs` | Core board representation, asymmetric knight tables, hashing, FEN, make/unmake |
| `src/{movegen,san,perft}.rs` | Legal move generation, `format_san`/`parse_san`, perft/divide |
| `src/{nnue,eval,tt,time,search}.rs`, `assets/vanguard.nnue` | Quantized incremental NNUE, tapered HCE, transposition table, time manager, PVS + Q-search |
| `src/uci.rs`, `src/main.rs` | Async UCI protocol loop and thin binary entry point |
| `src/bench.rs`, `examples/{bench,perft,selfplay,train_nnue}.rs` | Benchmarking, perft, self-play, and NNUE training CLIs |
| `tests/*.rs` | Phase 1–6 integration tests and benchmark smoke tests |
| `tools/{perft_oracle,uci_test}.py` | Independent Python 3 stdlib perft oracle and UCI protocol verifier |
| `gui/` (`SPEC.md`, `wasm/`, `web/`) | Reserved GUI area (Web/PWA + WASM wrapper; see `gui/SPEC.md`) |
