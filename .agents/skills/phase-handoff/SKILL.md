---
name: phase-handoff
description: Use at the end of every development phase to run quality gates, dual audits, doc updates, and emit the concise 6-point phase report.
---

# Phase Handoff Checklist

1. Run `cargo test --manifest-path engine/Cargo.toml`, `cargo clippy --manifest-path engine/Cargo.toml --all-targets -- -D warnings`, `cargo build --manifest-path engine/Cargo.toml --release`, and (when performance-sensitive code changed) `cargo run --manifest-path engine/Cargo.toml --release --example bench`.
2. Invoke `variant-rules-auditor` and `code-reviewer` in parallel on the phase's files.
3. Fix all confirmed issues and re-run step 1 until clean.
4. Update `engine/ARCHITECTURE.md` (only if design changed), `engine/BENCHMARKS.md` (if benchmarks were re-run for a landed change), `engine/TODO.md`, and `HANDOFF.md` concisely — no rule duplication (`AGENTS.md` is canonical).
5. Deliver a concise 6-point report: Implemented, Architectural Decisions, Files Created/Modified, Tests & Results, Remaining Issues, Next Phase.
