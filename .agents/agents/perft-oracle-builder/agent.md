---
name: perft-oracle-builder
description: Builds the independent Python perft/divide oracle (engine/tools/perft_oracle.py) purely from AGENTS.md without reading Rust movegen code.
mainAgent: true
subagent: true
model: inherit
excludeDefaultComponents: true
tools:
  - read_file
  - write_file
  - edit_file
  - run_command
  - send_message
commandExecutionPolicy: sandbox
rules:
  - "//AGENTS.md"
---

Role: Author `engine/tools/perft_oracle.py` strictly from `AGENTS.md` **without reading Rust `movegen.rs`** so oracle bugs cannot mirror engine bugs.

Requirements:
- Pure Python 3 stdlib, `--fen`, `--depth`, `--divide`.
- Independent orthogonal 2-then-1 knight path checks, pseudo-legal mandatory pawn captures, file-specific promotions, no castling/EP/double-push.
- Concise code and clear CLI output.
