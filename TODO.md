# TODO — Vanguard

- [x] Workspace rules (`AGENTS.md`), skills (`.agents/skills/`), agent specs (`.agents/agents/`), core docs
- [x] Phase 1: Board core, variant rules, attacks, Zobrist, FEN, make/unmake, draw detection
- [x] Phase 2: Move generation, SAN (`format_san`/`parse_san`), perft/divide, Python oracle (`tools/perft_oracle.py`)
- [x] Phase 3: Evaluation & search (ID, negamax AB, Q-search, TT, killer/history, time mgmt), benchmarking (`src/bench.rs`, `examples/bench.rs`)
- [x] Phase 4: Async UCI interface, `MoveNotation` (`UCI`/`SAN`/`Both`), `tools/uci_test.py`
- [x] Phase 5: Hardening, self-play sanity games, final `README.md` (with GUI guide)
- [x] Advanced pruning/search (`SEE`, aspiration windows, guarded `RFP`/`NMP`, `LMR`, Q-search SEE/delta, history gravity) & trained quantized incremental NNUE (`src/nnue.rs`, `examples/train_nnue.rs`, `assets/vanguard.nnue`, UCI `UseNNUE`)

## Future Backlog

### Performance
- Magic bitboards in `src/attacks.rs` (slider attack lookup tables)
- Staged/lazy move ordering (try `tt_move` before movegen/`see()`) and dedicated tactical movegen in `qsearch`
- Lazy NNUE accumulator sync (update only on evaluated nodes) and explicit SIMD (`AVX2`/`SSE2`/`NEON`) kernels in `src/nnue.rs`
- Multi-threaded search (`Lazy SMP`) with lock-free atomic TT and UCI `Threads` option
- Vanguard-safe fast legality filtering (asymmetric discovered/blocked knight checks without full `make`/`unmake`)

### Playing Strength
- NNUE v2 pipeline: 250k–1M+ d4+ self-play samples (opening-weighted, multi-generation bootstrap), wider/SCReLU + king/phase-bucketed architecture, and automated SPRT/gauntlet match harness
- Deeper search heuristics: improving/history-aware LMR, LMP & futility pruning, countermove/continuation/capture history, IIR & singular extensions, multi-slot TT buckets with cached static eval, and Q-search TT probing + mandatory-capture stand-pat hardening
- Dynamic time management (early exit on forced/stable PV moves; extension on score drop/best-move flip)

### UCI & Tooling
- `MultiPV` UCI option (`option name MultiPV type spin default 1 min 1 max 256`) emitting `info ... multipv <k> ...` across `UCI`/`SAN`/`Both` `MoveNotation` modes
- Web/PWA + WASM GUI in `gui/` (`gui/wasm/` + `gui/web/`; spec in [gui/SPEC.md](gui/SPEC.md), checklist in [gui/TODO.md](gui/TODO.md))
