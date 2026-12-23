# HANDOFF — Vanguard

- **Status**: Core Phases 1–6 COMPLETE (+ post-v1 UCI `MultiPV` & `EvalFile` runtime NNUE loading) + GUI Phases G0–G5 COMPLETE (v1 Web/PWA GUI + post-v1 features ready: gameplay modes incl. Engine vs Engine, Analysis Mode w/ MultiPV & nested variation trees, Visual Board Editor, PGN export w/ RAV, lazy Lichess piece sets, chess clocks, linear/branched move history, end banners, Rules modal, keyboard shortcuts, dark-first polish, 4 board themes, Web Audio SFX + mute toggle, `localStorage` persistence & WASM-validated recovery, offline PWA packaging & icons, `VITE_BASE` subpath portability).
- **Canonical Rules**: [AGENTS.md](AGENTS.md)
- **User Guide & GUI Integration**: [README.md](README.md)
- **Design**: [engine/ARCHITECTURE.md](engine/ARCHITECTURE.md) · [gui/ARCHITECTURE.md](gui/ARCHITECTURE.md)
- **GUI Docs & Scripts**: [gui/SPEC.md](gui/SPEC.md), [gui/UI_DESIGN.md](gui/UI_DESIGN.md), [gui/TODO.md](gui/TODO.md), [gui/README.md](gui/README.md), `gui/design/`, `gui/scripts/{versions.env,setup-tools.sh,build-wasm.sh,test-wasm-node.mjs,generate-icons.py,verify-pwa-dist.mjs,piece-sets.config.json,import-piece-sets.mjs}`
- **Benchmarks**: Always run `cargo run --manifest-path engine/Cargo.toml --release --example bench` after major performance-relevant changes; compare against and update [engine/BENCHMARKS.md](engine/BENCHMARKS.md).
- **Engine Modules**: `engine/src/{variant,types,moves,attacks,zobrist,board,fen,movegen,san,perft,nnue,eval,tt,time,search,bench,sprt,uci,lib,main}.rs`, `engine/assets/vanguard.nnue`, `engine/examples/{perft,selfplay,bench,sprt,train_nnue}.rs`
- **Oracle & Tests**: `engine/tools/{perft_oracle,uci_test}.py`, `engine/tests/{phase1_core,phase2_movegen_san,phase2_perft,phase3_search_eval,bench_smoke,sprt_smoke,phase4_uci,phase5_hardening,phase6_search_nnue}.rs`, `gui/wasm/tests/variant_bridge.rs`, `gui/web/src/**/__tests__/*.{ts,tsx}`.
- **Next**: Code review & post-v1 backlogs in [engine/TODO.md](engine/TODO.md) and [gui/TODO.md](gui/TODO.md).
