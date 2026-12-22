---
name: gui-phase-handoff
description: Use at the end of every GUI development phase (G0–G5) to run WASM/web quality gates, dual audits, doc updates, and emit the concise 6-point phase report.
---

# GUI Phase Handoff Checklist

1. Run applicable automated quality gates:
   - If `engine/src/` or `gui/wasm/` changed, run the `wasm-build-verify` checklist.
   - If `gui/web/` exists, run `npm --prefix gui/web run typecheck && npm --prefix gui/web run lint && npm --prefix gui/web run test && npm --prefix gui/web run build`.
2. Invoke `wasm-bridge-auditor` and `gui-reviewer` in parallel on the phase's changed files (also invoke `code-reviewer` and `variant-rules-auditor` if `engine/src/` changed).
3. Fix all confirmed issues and re-run step 1 until green.
4. Update `gui/TODO.md`, `gui/ARCHITECTURE.md` (if design changed), `gui/README.md` (if commands changed), and `HANDOFF.md` concisely — never duplicate rules from `AGENTS.md` or `gui/SPEC.md`.
5. Deliver a concise 6-point report: Implemented, Architectural Decisions, Files Created/Modified, Tests & Results, Remaining Issues, Next Phase.
