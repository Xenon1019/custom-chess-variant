---
name: perft-verify
description: Use when verifying move generation by comparing Rust perft/divide counts against the independent Python oracle (engine/tools/perft_oracle.py).
---

# Perft Verification Runbook

1. Build release binary or run perft test target (`cargo test --manifest-path engine/Cargo.toml --release perft`).
2. Run `python3 engine/tools/perft_oracle.py --fen "<FEN>" --depth <N> --divide`.
3. Compare total node count and per-move `divide` counts against Rust output.
4. On mismatch, bisect by applying the differing move and running `--divide` at `depth - 1` until the single failing position is isolated.
5. Check `AGENTS.md` rules first: knight attack asymmetry, 2-square blockers, pseudo-legal mandatory pawn captures, and file-specific promotions.
