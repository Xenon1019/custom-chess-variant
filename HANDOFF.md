# HANDOFF — Vanguard

- **Status**: Phase 1 COMPLETE (all tests, clippy `-D warnings`, release build, and dual audits green).
- **Canonical Rules**: [AGENTS.md](AGENTS.md)
- **Design**: [ARCHITECTURE.md](ARCHITECTURE.md)
- **Core Modules**: `src/{variant,types,moves,attacks,zobrist,board,fen,lib,main}.rs`
- **Agents**: `.agents/agents/` (Antigravity custom agent format; 3 read-only live subagents defined: `variant-testcase-architect`, `variant-rules-auditor`, `code-reviewer`; `perft-oracle-builder` & `search-eval-analyst` ready for Phases 2–3).
- **Next**: Phase 2 — implement `src/movegen.rs`, `src/san.rs`, `src/perft.rs`, invoke `perft-oracle-builder` for `tools/perft_oracle.py`, and verify perft/divide.
