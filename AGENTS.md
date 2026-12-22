# Vanguard — Workspace Rules

Single source of truth for variant rules and engineering invariants. Reference this file instead of repeating rules elsewhere.

## Variant Rules (`custom-variant`)
1. **Start FEN**: `rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1` (White `Kd1`/`Qe1`; Black `Qd8`/`Ke8`).
2. **Castling**: Prohibited. Normalize valid input FEN castling tokens (`-` or non-duplicate `KQkq`) to `-`; always serialize as `-`.
3. **Knight**: Orthogonal 2-then-1 ONLY (8 standard targets; unique 2-square intermediate path; both intermediate squares must be empty). **Attack relation is asymmetric** (`a1->c2` uses `{b1,c1}`, `c2->a1` uses `{b2,a2}`). Never use `knight_attacks(target, occ)` for attacker checks — use `knight_attackers_to(target, occ)`.
4. **Promotion**: By destination file (both colors): `a/h=R, b/g=N, c/f=B, d/e=Q`; never King. UCI input accepts exact suffix or bare move (auto-inferred), rejects wrong suffix; output always emits explicit suffix.
5. **Pawn Push**: Max 1 square forward (no initial double push).
6. **En Passant**: Prohibited. Normalize valid input FEN EP tokens (`-` or `[a-h][36]`) to `-`; always serialize as `-`.
7. **Mandatory Pawn Captures**: Per-pawn only, **pseudo-legal trigger** — if an individual pawn attacks any enemy piece diagonally, it cannot push forward even if that capture is illegal (pin/check). Other pieces/pawns remain free to move.
8. **Endgames & Draws**: No legal moves always loses (checkmate and stalemate both lose; tracked distinctly internally). Draws: threefold repetition, 50-move rule (mate/stalemate on move 50 overrides draw), FIDE insufficient material (`K vs K`, `K+B vs K`, `K+N vs K`, same-color `K+B vs K+B`).
9. **SAN**: UCI combo option `MoveNotation` (`UCI` [default] | `SAN` | `Both`). Suffixes: `+` check, `#` checkmate, none for stalemate. UCI input is coordinate-only; Rust lib exposes `format_san()` and `parse_san()`.

## Engineering Invariants
- Zero external Rust dependencies.
- `stdout` is reserved strictly for UCI; diagnostics go to `stderr`.
- Zero warnings: `cargo clippy --manifest-path engine/Cargo.toml --all-targets -- -D warnings` must pass.
- Isolate variant rules in `engine/src/variant.rs`; do not duplicate rule logic across modules.
- Run `cargo test --manifest-path engine/Cargo.toml` after every significant change. Never claim placeholders are complete.
- **Run benchmarks (`cargo run --manifest-path engine/Cargo.toml --release --example bench`) after every major performance-relevant change** (`attacks`, `board`, `movegen`, `eval`, `search`, `tt`); compare against [engine/BENCHMARKS.md](engine/BENCHMARKS.md) and update the baseline when kept.
- **Minimize token usage**: keep docs, responses, and subagent context concise; avoid duplicating content across files.
- **GUI rules**: Read [gui/AGENTS.md](gui/AGENTS.md) before editing `gui/wasm/` or `gui/web/`.

## Read Budget & Token Discipline
- **Search before reading**: Use `rg -n` / `grep` to locate exact symbols and line numbers first; read bounded `StartLine`/`EndLine` slices instead of full large files (`search.rs`, `App.tsx`, `App.test.tsx`).
- **Strict read scope**: Only read the target file and direct callers/types required by the edit; skip unrelated modules, tests, and docs unless an error or dependency requires them.
- **Batch & target verification**: Batch independent reads/edits in one turn; run targeted tests during iteration (e.g., `cargo test --test <suite>`, `vitest run <file>`) before running full verification suites on final changes.
- **Subagent restraint**: Skip reviewer/audit subagents on small or single-file edits unless requested; use a read-only subagent for broad cross-file discovery so raw dumps stay out of the main thread.
