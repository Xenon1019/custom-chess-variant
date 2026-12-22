# BENCHMARKS — Vanguard

Single source of truth for performance baselines.

> **Required**: Always run `cargo run --manifest-path engine/Cargo.toml --release --example bench` (or `cargo run --release --example bench` from `engine/`) after every major performance-relevant change (`attacks`, `board`, `movegen`, `eval`, `nnue`, `search`, `tt`). Compare nodes, NPS, and eval throughput against the latest baseline below, and update this file whenever a change lands.

## Baseline History

| Build | Date | Search (`d5`, 16 MB TT) | Perft (12 positions) | Eval (`12 × 50,000`) |
|---|---|---|---|---|
| Phase 3 + bench (HCE, no pruning) | 2026-12-21 | `243,909` nodes · `50.46 ms` · **4.83M NPS** | `1,211,387` nodes · `38.95 ms` · **31.10M NPS** | `600,000` evals · `65.31 ms` · **9.19M evals/s** (`108.9 ns/eval`, `checksum=107950000`) |
| **Phase 6: Adv Search + HCE (`--hce`)** | 2026-12-21 | `134,547` nodes (**−44.8%**) · `32.04 ms` (**1.57× faster**) · **4.20M NPS** | `1,211,387` nodes · `42.83 ms` · **28.28M NPS** | `600,000` evals · `70.17 ms` · **8.55M evals/s** (`116.9 ns/eval`, `checksum=107950000`) |
| **Phase 6: Adv Search + NNUE (default)** | 2026-12-21 | `132,526` nodes (**−45.7%**) · `25.68 ms` (**1.96× faster**) · **5.16M NPS** | `1,211,387` nodes · `42.44 ms` · **28.54M NPS** | `600,000` evals · `46.21 ms` · **12.99M evals/s** (`77.0 ns/eval`, `checksum=132800000`) |

> Note: NNUE eval throughput above is measured *from scratch* (`Accumulator::refresh`); during search it runs incrementally on `acc_stack`, boosting search NPS by **+22.9%** over HCE + Adv Search.

## Usage

Run from `engine/` (or pass `--manifest-path engine/Cargo.toml` from repo root):

```bash
cargo run --release --example bench
cargo run --release --example bench -- --hce
cargo run --release --example bench -- --mode search --depth 7 --hash 64
cargo run --release --example bench -- --mode perft --quiet
cargo run --release --example bench -- --mode eval --eval-iters 200000
```
