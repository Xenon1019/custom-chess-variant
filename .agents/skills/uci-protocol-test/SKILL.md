---
name: uci-protocol-test
description: Use when verifying the Vanguard UCI interface, MoveNotation modes, async stop handling, and stdout hygiene using engine/tools/uci_test.py.
---

# UCI Protocol Test Runbook

1. Build the engine: `cargo build --manifest-path engine/Cargo.toml --release`.
2. Run `python3 engine/tools/uci_test.py --bin engine/target/release/vanguard`.
3. Verify: `uciok`/`readyok` handshakes, `position startpos|fen ... moves ...`, bare/exact/rejected promotions, `MoveNotation` (`UCI`/`SAN`/`Both`), async `stop` returning a legal `bestmove`, and zero non-UCI lines on `stdout`.
4. Fix any protocol violation before moving to the next phase; diagnostics belong on `stderr`.
