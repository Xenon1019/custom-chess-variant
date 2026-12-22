# HANDOFF — Vanguard

- **Status**: Phase 2 COMPLETE (all debug/release tests, clippy `-D warnings`, release build, oracle cross-verification, and dual audits green).
- **Canonical Rules**: [AGENTS.md](AGENTS.md)
- **Design**: [ARCHITECTURE.md](ARCHITECTURE.md)
- **Core Modules**: `src/{variant,types,moves,attacks,zobrist,board,fen,movegen,san,perft,lib,main}.rs`, `examples/perft.rs`
- **Oracle & Tests**: `tools/perft_oracle.py` (pure stdlib Python, built independently from `AGENTS.md`), `tests/phase1_core.rs`, `tests/phase2_movegen_san.rs`, `tests/phase2_perft.rs`.
- **Verified Perft**: Startpos d1=8, d2=64, d3=728, d4=8,236, d5=124,795 (exact match with Python oracle).
- **Next**: Phase 3 — evaluation & search (iterative deepening, negamax alpha-beta, quiescence search, transposition table, killer/history heuristics, time management) + `search-eval-analyst` review.
