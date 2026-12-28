# TODO — Vanguard

- [x] Workspace rules (`AGENTS.md`), skills (`.agents/skills/`), agent specs (`.agents/agents/`), core docs
- [x] Phase 1: Board core, variant rules, attacks, Zobrist, FEN, make/unmake, draw detection
- [x] Phase 2: Move generation, SAN (`format_san`/`parse_san`), perft/divide, Python oracle (`tools/perft_oracle.py`)
- [x] Phase 3: Evaluation & search (ID, negamax AB, Q-search, TT, killer/history, time mgmt), benchmarking (`src/bench.rs`, `examples/bench.rs`)
- [x] Phase 4: Async UCI interface, `MoveNotation` (`UCI`/`SAN`/`Both`), `tools/uci_test.py`
- [x] Phase 5: Hardening, self-play sanity games, final `README.md` (with GUI guide)
- [x] Advanced pruning/search (`SEE`, aspiration windows, guarded `RFP`/`NMP`, `LMR`, Q-search SEE/delta, history gravity) & trained quantized incremental NNUE (`src/nnue.rs`, `examples/train_nnue.rs`, `assets/vanguard.nnue`, UCI `UseNNUE`)

## Code Review Backlog

### Critical / High (Search Correctness)
- [x] `[Critical]` Fix `see()` evaluating `Piece::King` as `0` (`src/search.rs`, `src/eval.rs`): use a dedicated `see_piece_value` (`King => 20_000`) and fix King MVV-LVA penalty in `score_tactical_move`; add regression test & re-benchmark
- [x] `[High]` Guard `negamax` RFP & NMP against Vanguard stalemate-as-loss (`src/search.rs`): verify `movegen::has_legal_moves(pos)` before returning cutoffs when `static_eval` triggers; add `>= 2` non-pawn stalemate test & re-benchmark

### Medium (Hardening, Protocol, WASM Safety)
- [x] Fix `u8` overflow panic in `Position::from_fen` on `>= 32` skip digits followed by a piece (`src/fen.rs`)
- [x] Guard against 256-entry `MoveList` overflow on constructed FENs with excessive pieces/queens (`src/fen.rs`, `src/movegen.rs`)
- [x] Fix `u64` multiplication/addition overflow in `TimeManager::new` on large UCI `winc`/`binc` (`src/time.rs`)
- [x] Fix UCI `go infinite` emitting `bestmove` before `stop` on trivial endgames (`src/uci.rs`) + add protocol test (`tests/phase4_uci.rs`)
- [x] Gate `pub mod bench` (and `pub mod uci`) behind `#[cfg(not(target_arch = "wasm32"))]` (`src/lib.rs`)

### Low / Polish & Tests
- [x] Box `Searcher::history` and `Searcher::pv_table` to cut ~67 KB stack footprint (`src/search.rs`)
- [x] Reject leading `'+'` in FEN halfmove/fullmove fields (`src/fen.rs`)
- [x] Tighten public invariants: add `Square::ALL` & make `Square::from_index_unchecked` `pub(crate)`, store `NnueNet::feat_weights` as a fixed-size boxed array, document panics (`src/types.rs`, `src/moves.rs`, `src/nnue.rs`)
- [x] Minor cleanups: `update_pv` slice bound (`src/search.rs`), `evaluate_hce` clamp & `QUEEN_MG_PST` symmetry (`src/eval.rs`), `format_pv_san` `clone_board_only` (`src/uci.rs`), `divide` `sort_by_cached_key` (`src/perft.rs`), `examples/selfplay.rs` `pos.side_to_move()` indexing, `examples/train_nnue.rs` `is_multiple_of` consistency
- [x] Add hardening & regression tests covering the items above (`tests/phase4_uci.rs`, `tests/phase5_hardening.rs`, `tests/phase6_search_nnue.rs`)
- [x] Add per-piece SAN disambiguation tests (Knight file/rank/full/capture/Black, Bishop file/rank/full, Queen file/rank, ambiguous-input rejection) (`tests/phase2_movegen_san.rs`)

## Post-v1 Completed

- [x] P1 Performance: Fancy magic bitboards (`OnceLock` runtime tables, `engine/src/attacks.rs`), bulk bitboard pawn movegen + tactical/quiet split + `is_pseudo_legal` + Vanguard-safe fast legality (`slider_pinned | knight_blockers`, `engine/src/movegen.rs`), staged `MovePicker` & tactical `qsearch` (`engine/src/search.rs`)
- [x] SPRT / Gauntlet match harness: zero-dep multi-threaded paired-opening runner with exact pentanomial GSPRT LLR, Elo/CI/LOS, built-in & UCI subprocess players, adjudication, opening generator/EPD loader, and PGN output (`engine/src/sprt.rs`, `engine/examples/sprt.rs`, `engine/tests/sprt_smoke.rs`)
- [x] P2 Performance: Lazy heap-boxed NNUE `AccStack` (`engine/src/search.rs`), 32-byte-aligned `NnueNet`/`Accumulator`, fused `apply_move_from`, and explicit SIMD kernels (whole-operation `AVX2`, inline `SSE2`, `NEON`, scalar fallback for `wasm32`, `engine/src/nnue.rs`)
- [x] NNUE v2: `768 -> 128x2 -> 8` SCReLU `VGNN` v2 (`200,996` B) with multi-threaded `VGD2` self-play generator + AdamW pipeline (horizontal-flip aug, game-disjoint val, best-val checkpointing) trained across 2 generations (1.2M samples / 34,864 games); SPRT vs HCE **`+391.57 ± 105.31 Elo`** (`3+0.03`, `85/11/4`, `LOS 100%`) and **`+240.82 ± 97.64 Elo`** (`10k` nodes, `61/6/13`) (`engine/src/nnue.rs`, `engine/examples/train_nnue.rs`, `engine/assets/vanguard.nnue`)
- [x] Endgame Tablebases (3–5 men WDL + DTZ50, 3–4 men DTM) & Endgame Upgrades: zero-dep `engine/src/tb/` prober (base-5 WDL, `VTBD` DTZ50, `VTBM` pure DTM, 16 KiB LZ4 blocks, 32 MiB striped cache, `18.8 MB` 3–4m WDL + `0.1 MB` 3m DTM RAM preload, WASM-ready `TbSource`), standalone `tbgen/` multi-threaded slice-by-slice retrograde generator & forward Bellman verifier (complete `145`-table 3–5 men WDL/DTZ set + `35`-table 3–4 men `.vtbm` DTM set generated & verified locally in `tb/`: `4.53 GB` WDL + `11.47 GB` DTZ + `70.2 MB` DTM = `16.07 GB`, peak RSS `~0.94 GiB`), Stockfish two-stage root DTM/DTZ50 filtering + in-tree WDL probing + 50-move-safe root `mate N`/`±(TB_WIN_SCORE - dtz)` score reporting, `Syzygy*`/`Tablebase*` UCI options + `info tbhits`, plus NNUE bare-king mop-up fallback, `halfmove_clock >= 50` eval decay, and NMP zugzwang verification (`engine/src/{tb/,tt,eval,nnue,search,uci}.rs`, `tbgen/`, `engine/tests/phase7_tablebase.rs`)

## Future Backlog

### Performance
- Multi-threaded search (`Lazy SMP`) with lock-free atomic TT and UCI `Threads` option

### Playing Strength
- Deeper search heuristics: improving/history-aware LMR, LMP & futility pruning, countermove/continuation/capture history, IIR & singular extensions, multi-slot TT buckets with cached static eval, and Q-search TT probing + mandatory-capture stand-pat hardening
- Dynamic time management (early exit on forced/stable PV moves; extension on score drop/best-move flip)

### UCI & Tooling
- [x] `MultiPV` UCI option (`option name MultiPV type spin default 1 min 1 max 256`) emitting `info ... multipv <k> ...` across `UCI`/`SAN`/`Both` `MoveNotation` modes (`engine/src/search.rs`, `engine/src/uci.rs`)
- [x] `EvalFile` UCI option (`option name EvalFile type string default assets/vanguard.nnue`): loads a custom `.nnue` at runtime, falls back to the embedded default net, load errors go to `stderr` (`engine/src/nnue.rs`, `engine/src/search.rs`, `engine/src/uci.rs`)
- Web/PWA + WASM GUI in `../gui/` (`gui/wasm/` + `gui/web/`; spec in [../gui/SPEC.md](../gui/SPEC.md), checklist in [../gui/TODO.md](../gui/TODO.md))
