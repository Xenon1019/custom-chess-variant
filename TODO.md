# TODO — Vanguard

- [x] Workspace rules (`AGENTS.md`), skills (`.agents/skills/`), agent specs (`.agents/agents/`), core docs
- [x] Phase 1: Board core, variant rules, attacks, Zobrist, FEN, make/unmake, draw detection
- [x] Phase 2: Move generation, SAN (`format_san`/`parse_san`), perft/divide, Python oracle (`tools/perft_oracle.py`)
- [x] Phase 3: Evaluation & search (ID, negamax AB, Q-search, TT, killer/history, time mgmt), benchmarking (`src/bench.rs`, `examples/bench.rs`)
- [x] Phase 4: Async UCI interface, `MoveNotation` (`UCI`/`SAN`/`Both`), `tools/uci_test.py`
- [ ] Phase 5: Hardening, self-play sanity games, final `README.md` (with GUI guide)

## Future Backlog
- Magic bitboards in `src/attacks.rs`
- Dedicated GUI crate consuming `vanguard` lib API
- Advanced pruning/search & NNUE evaluation (after correctness is proven)
