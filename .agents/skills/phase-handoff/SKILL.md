---
name: phase-handoff
description: Use at the end of every development phase to run quality gates, dual audits, doc updates, and emit the concise 6-point phase report.
---

# Phase Handoff Checklist

1. Run `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`, and (when performance-sensitive code changed) `cargo run --release --example bench`.
2. Invoke `variant-rules-auditor` and `code-reviewer` in parallel on the phase's files.
3. Fix all confirmed issues and re-run step 1 until clean.
4. Update `ARCHITECTURE.md` (only if design changed), `BENCHMARKS.md` (if benchmarks were re-run for a landed change), `TODO.md`, and `HANDOFF.md` concisely — no rule duplication (`AGENTS.md` is canonical).
5. Deliver a concise 6-point report: Implemented, Architectural Decisions, Files Created/Modified, Tests & Results, Remaining Issues, Next Phase.
