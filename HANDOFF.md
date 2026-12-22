# HANDOFF — Vanguard

- **Status**: Core Phases 1–6 COMPLETE + GUI Phases G0–G2 COMPLETE (`gui/web/` Vite/React/TS/Tailwind scaffold, `EngineAdapter` + Web Worker, interactive `Board` + Staunton SVGs, locked `gui/UI_DESIGN.md` & mockups).
- **Canonical Rules**: [AGENTS.md](AGENTS.md)
- **User Guide & GUI Integration**: [README.md](README.md)
- **Design**: [ARCHITECTURE.md](ARCHITECTURE.md)
- **GUI Docs & Scripts**: [gui/SPEC.md](gui/SPEC.md), [gui/UI_DESIGN.md](gui/UI_DESIGN.md), [gui/ARCHITECTURE.md](gui/ARCHITECTURE.md), [gui/TODO.md](gui/TODO.md), [gui/README.md](gui/README.md), `gui/design/`, `gui/scripts/{versions.env,setup-tools.sh,build-wasm.sh,test-wasm-node.mjs}`
- **Benchmarks**: Always run `cargo run --release --example bench` after major performance-relevant changes; compare against and update [BENCHMARKS.md](BENCHMARKS.md).
- **Core Modules**: `src/{variant,types,moves,attacks,zobrist,board,fen,movegen,san,perft,nnue,eval,tt,time,search,bench,uci,lib,main}.rs`, `assets/vanguard.nnue`, `examples/{perft,selfplay,bench,train_nnue}.rs`
- **Oracle & Tests**: `tools/{perft_oracle,uci_test}.py`, `tests/{phase1_core,phase2_movegen_san,phase2_perft,phase3_search_eval,bench_smoke,phase4_uci,phase5_hardening,phase6_search_nnue}.rs`, `gui/wasm/tests/variant_bridge.rs`, `gui/web/src/**/__tests__/*.{ts,tsx}`.
- **Next**: GUI **Phase G3** (Play vs Vanguard, Pass-and-Play, Analysis Mode with eval bar/arrow/PV/FEN I/O, chess clocks, linear move history, end banners, Rules modal, keyboard shortcuts; see [gui/TODO.md](gui/TODO.md)), plus core backlog items in [TODO.md](TODO.md).
