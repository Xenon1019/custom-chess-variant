# HANDOFF — Vanguard

- **Status**: Phase 3 COMPLETE (all debug/release tests, clippy `-D warnings`, release build, self-play sanity games, `search-eval-analyst` review, and dual audits green).
- **Canonical Rules**: [AGENTS.md](AGENTS.md)
- **Design**: [ARCHITECTURE.md](ARCHITECTURE.md)
- **Core Modules**: `src/{variant,types,moves,attacks,zobrist,board,fen,movegen,san,perft,eval,tt,time,search,bench,lib,main}.rs`, `examples/{perft,selfplay,bench}.rs`
- **Oracle & Tests**: `tools/perft_oracle.py`, `tests/phase1_core.rs`, `tests/phase2_movegen_san.rs`, `tests/phase2_perft.rs`, `tests/phase3_search_eval.rs`, `tests/bench_smoke.rs`.
- **Benchmarks**: Always run `cargo run --release --example bench` after major performance-relevant changes; compare against and update [BENCHMARKS.md](BENCHMARKS.md).
- **Self-Play Sanity**: ~4.0–4.2M NPS (release, depth 4); Game 1/2 converted cleanly to `Stalemate { winner: Black }` (ply 130, `h1=R`).
- **Next**: Phase 4 — async UCI interface in `src/main.rs` (or `src/uci.rs`), `MoveNotation` (`UCI`/`SAN`/`Both`), `tools/uci_test.py` verification.
