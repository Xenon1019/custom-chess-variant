# HANDOFF — Vanguard

- **Status**: Core Phases 1–6 COMPLETE + GUI Phases G0–G1 COMPLETE (`gui/wasm/` `vanguard-wasm` wrapper crate, `.wasm` build, and Node parity verified).
- **Canonical Rules**: [AGENTS.md](AGENTS.md)
- **User Guide & GUI Integration**: [README.md](README.md)
- **Design**: [ARCHITECTURE.md](ARCHITECTURE.md)
- **GUI Docs & Scripts**: [gui/SPEC.md](gui/SPEC.md), [gui/ARCHITECTURE.md](gui/ARCHITECTURE.md), [gui/TODO.md](gui/TODO.md), [gui/README.md](gui/README.md), `gui/scripts/{versions.env,setup-tools.sh,build-wasm.sh,test-wasm-node.mjs}`
- **Benchmarks**: Always run `cargo run --release --example bench` after major performance-relevant changes; compare against and update [BENCHMARKS.md](BENCHMARKS.md).
- **Core Modules**: `src/{variant,types,moves,attacks,zobrist,board,fen,movegen,san,perft,nnue,eval,tt,time,search,bench,uci,lib,main}.rs`, `assets/vanguard.nnue`, `examples/{perft,selfplay,bench,train_nnue}.rs`
- **Oracle & Tests**: `tools/{perft_oracle,uci_test}.py`, `tests/{phase1_core,phase2_movegen_san,phase2_perft,phase3_search_eval,bench_smoke,phase4_uci,phase5_hardening,phase6_search_nnue}.rs`, `gui/wasm/tests/variant_bridge.rs`.
- **Next**: GUI **Phase G2** (lock `gui/UI_DESIGN.md` wireframes & themes with user, then scaffold `gui/web/`, `EngineAdapter`, Web Worker, and interactive Board; see [gui/TODO.md](gui/TODO.md)), plus core backlog items in [TODO.md](TODO.md).
