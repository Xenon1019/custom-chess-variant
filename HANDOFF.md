# HANDOFF — Vanguard

- **Status**: Phase 4 COMPLETE (all debug/release tests, clippy `-D warnings`, release build, `tools/uci_test.py`, and dual audits green).
- **Canonical Rules**: [AGENTS.md](AGENTS.md)
- **Design**: [ARCHITECTURE.md](ARCHITECTURE.md)
- **Core Modules**: `src/{variant,types,moves,attacks,zobrist,board,fen,movegen,san,perft,eval,tt,time,search,bench,uci,lib,main}.rs`, `examples/{perft,selfplay,bench}.rs`
- **Oracle & Tests**: `tools/{perft_oracle,uci_test}.py`, `tests/phase1_core.rs`, `tests/phase2_movegen_san.rs`, `tests/phase2_perft.rs`, `tests/phase3_search_eval.rs`, `tests/bench_smoke.rs`, `tests/phase4_uci.rs`.
- **Benchmarks**: Always run `cargo run --release --example bench` after major performance-relevant changes; compare against and update [BENCHMARKS.md](BENCHMARKS.md).
- **Next**: Phase 5 — hardening, self-play sanity games, final `README.md` (with GUI integration guide).
