# HANDOFF — Vanguard

- **Status**: Phases 1–5 + Advanced Search/Pruning & Trained Incremental NNUE COMPLETE (all debug/release tests, clippy `-D warnings`, release build, `tools/uci_test.py`, benchmarks, and triple reviews green).
- **Canonical Rules**: [AGENTS.md](AGENTS.md)
- **User Guide & GUI Integration**: [README.md](README.md)
- **Design**: [ARCHITECTURE.md](ARCHITECTURE.md)
- **GUI Spec**: [gui/SPEC.md](gui/SPEC.md) (reserved layout: `gui/{wasm,web}/`)
- **Benchmarks**: Always run `cargo run --release --example bench` after major performance-relevant changes; compare against and update [BENCHMARKS.md](BENCHMARKS.md).
- **Core Modules**: `src/{variant,types,moves,attacks,zobrist,board,fen,movegen,san,perft,nnue,eval,tt,time,search,bench,uci,lib,main}.rs`, `assets/vanguard.nnue`, `examples/{perft,selfplay,bench,train_nnue}.rs`
- **Oracle & Tests**: `tools/{perft_oracle,uci_test}.py`, `tests/{phase1_core,phase2_movegen_san,phase2_perft,phase3_search_eval,bench_smoke,phase4_uci,phase5_hardening,phase6_search_nnue}.rs`.
- **Next**: Backlog items in [TODO.md](TODO.md) (magic bitboards, staged move ordering & lazy NNUE sync, SPRT match harness, search/TT/time heuristics, NNUE v2, UCI MultiPV, Lazy SMP, and dedicated GUI crate).
