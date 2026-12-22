# Architecture — Vanguard

Design decisions only. Variant rules live in [AGENTS.md](AGENTS.md).

- **Crate Layout**: Zero-dependency Rust `lib` (`src/lib.rs`) + thin UCI `bin` (`src/main.rs`). Keeps core engine embeddable by a future GUI crate.
- **Board Representation**: Hybrid **bitboards** (`pieces: [Bitboard; 6]`, `colors: [Bitboard; 2]`) + **64-square mailbox** (`[Option<(Color, Piece)>; 64]`). Bitboards make attack queries, knight path checks, and future eval fast; the mailbox gives O(1) piece lookup for captures and `make`/`unmake`.
- **Variant Isolation**: `src/variant.rs` centralizes engine/variant metadata, `STARTPOS_FEN`, `KNIGHT_STEPS`, and destination-file promotion helpers.
- **Asymmetric Knight Attack Tables**: Because knight moves are orthogonal 2-then-1, `origin -> target` and `target -> origin` check different intermediate squares. `src/attacks.rs` precomputes two separate `const` tables:
  - `KNIGHT_MOVES_FROM[64]` for move generation (`knight_attacks(origin, occ)`).
  - `KNIGHT_ATTACKERS_TO[64]` for check/attack detection (`knight_attackers_to(target, occ)`).
- **Sliding Attacks**: Precomputed 8-direction rays with `lsb`/`msb` blocker masking behind `bishop_attacks` / `rook_attacks` / `queen_attacks`. Magic bitboards can replace the internals later with no API change.
- **Move Encoding**: Compact `u16` — `from` (bits 0..6), `to` (bits 6..12), `is_capture` (12), `is_promo` (13), `promo_piece` (14..15: `0=N, 1=B, 2=R, 3=Q`).
- **Move Generation & Legality**: Fixed-capacity stack `MoveList` (`MAX_MOVES = 256`) in `src/movegen.rs`. Legality uses full `make_move`/`unmake_move` + `is_in_check` rather than standard-chess pin masks so discovered and blocked orthogonal 2-then-1 knight checks are always exact.
- **SAN & Perft**: `src/san.rs` exposes `format_san()`/`parse_san()` (plus `Position` methods) derived strictly from legal moves (blocked knights never disambiguate; stalemate emits no suffix). `src/perft.rs` provides `perft`/`divide` (with `examples/perft.rs` CLI), cross-checked against independent `tools/perft_oracle.py`.
- **Evaluation**: `src/eval.rs` implements a color-symmetric tapered MG/EG evaluator (`MAX_PHASE = 24`) with no-castling king safety/PST, file-weighted passed pawns, knight mobility rewarding unblocked 2-square lanes, mandatory-capture pawn-vs-pawn trap penalty, and endgame mop-up.
- **Search, TT & Time**: `src/search.rs` uses iterative deepening negamax PVS + quiescence search (check extensions, exact Rule 8 draw/terminal priority, never stands pat on stalemate), lazy move ordering (TT, MVV-LVA/promo, killers, aged history), triangular PV, and `SearchInfo` callbacks. `src/tt.rs` packs 2-bit bound + 6-bit generation with ply-normalized mate/loss scores; `src/time.rs` manages soft/hard clock limits, `movetime`, `max_nodes`, and atomic stop flags.
- **Benchmarking**: `src/bench.rs` provides a 12-position deterministic suite (`BENCH_POSITIONS`) with search, perft, and eval runners scoped under `vanguard::bench::*` (keeping the GUI-facing crate root clean), paired with the `examples/bench.rs` CLI.
- **UCI Interface**: `src/uci.rs` (`UciEngine<W>`, `MoveNotation`) runs searches on a dedicated worker thread returning ownership of `Searcher` via `JoinHandle<Searcher>`. `isready` writes `readyok` directly through the shared `Arc<Mutex<W>>` without blocking on search; `stop`/`quit` set `stop_flag` and join cleanly. `position` validates fully on a scratch `Position` before committing. `src/main.rs` is a thin wrapper calling `vanguard::uci::run_stdio()`.
- **Hashing**: Deterministic SplitMix64 `const fn` Zobrist keys (`piece[2][6][64]` + `side_to_move`). No castling or EP keys.
