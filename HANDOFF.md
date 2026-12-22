# HANDOFF — Vanguard

- **Status**: Phases 1–5 COMPLETE (all debug/release tests, clippy `-D warnings`, release build, `tools/perft_oracle.py`, `tools/uci_test.py`, self-play sanity games, benchmarks, and dual audits green).
- **Canonical Rules**: [AGENTS.md](AGENTS.md)
- **User Guide & GUI Integration**: [README.md](README.md)
- **Design**: [ARCHITECTURE.md](ARCHITECTURE.md)
- **Benchmarks**: Always run `cargo run --release --example bench` after major performance-relevant changes; compare against and update [BENCHMARKS.md](BENCHMARKS.md).
- **Core Modules**: `src/{variant,types,moves,attacks,zobrist,board,fen,movegen,san,perft,eval,tt,time,search,bench,uci,lib,main}.rs`, `examples/{perft,selfplay,bench}.rs`
- **Oracle & Tests**: `tools/{perft_oracle,uci_test}.py`, `tests/{phase1_core,phase2_movegen_san,phase2_perft,phase3_search_eval,bench_smoke,phase4_uci,phase5_hardening}.rs`.
- **Next**: Commit Phase 5; then pursue [TODO.md](TODO.md) backlog items (magic bitboards, dedicated GUI crate, advanced search pruning/SEE/NNUE) as desired.
