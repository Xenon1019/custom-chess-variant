# BENCHMARKS — Vanguard

Single source of truth for performance baselines.

> **Required**: Always run `cargo run --manifest-path engine/Cargo.toml --release --example bench` (or `cargo run --release --example bench` from `engine/`) after every major performance-relevant change (`attacks`, `board`, `movegen`, `eval`, `nnue`, `search`, `tt`). Compare nodes, NPS, and eval throughput against the latest baseline below, and update this file whenever a change lands.

## Baseline History

| Build | Date | Search (`d5`, 16 MB TT) | Perft (12 positions) | Eval (`12 × 50,000`) |
|---|---|---|---|---|
| Phase 3 + bench (HCE, no pruning) | 2026-12-21 | `243,909` nodes · `50.46 ms` · **4.83M NPS** | `1,211,387` nodes · `38.95 ms` · **31.10M NPS** | `600,000` evals · `65.31 ms` · **9.19M evals/s** (`108.9 ns/eval`, `checksum=107950000`) |
| **Phase 6: Adv Search + HCE (`--hce`)** | 2026-12-21 | `134,547` nodes (**−44.8%**) · `32.04 ms` (**1.57× faster**) · **4.20M NPS** | `1,211,387` nodes · `42.83 ms` · **28.28M NPS** | `600,000` evals · `70.17 ms` · **8.55M evals/s** (`116.9 ns/eval`, `checksum=107950000`) |
| **Phase 6: Adv Search + NNUE (default)** | 2026-12-21 | `132,526` nodes (**−45.7%**) · `25.68 ms` (**1.96× faster**) · **5.16M NPS** | `1,211,387` nodes · `42.44 ms` · **28.54M NPS** | `600,000` evals · `46.21 ms` · **12.99M evals/s** (`77.0 ns/eval`, `checksum=132800000`) |
| **P0 Fixes + HCE (`--hce`)** | 2026-12-22 | `135,190` nodes · `31.83 ms` · **4.25M NPS** | `1,211,387` nodes · `40.53 ms` · **29.89M NPS** | `600,000` evals · `66.39 ms` · **9.04M evals/s** (`110.7 ns/eval`, `checksum=107950000`) |
| **P0 Fixes + NNUE (default)** | 2026-12-22 | `130,116` nodes · `24.64 ms` · **5.28M NPS** | `1,211,387` nodes · `40.71 ms` · **29.76M NPS** | `600,000` evals · `42.83 ms` · **14.01M evals/s** (`71.4 ns/eval`, `checksum=132800000`) |
| **Option A Hardening + HCE (`--hce`)** | 2026-12-22 | `135,348` nodes · `34.27 ms` · **3.95M NPS** | `1,211,387` nodes · `45.47 ms` · **26.64M NPS** | `600,000` evals · `74.32 ms` · **8.07M evals/s** (`123.9 ns/eval`, `checksum=107950000`) |
| **Option A Hardening + NNUE (default)** | 2026-12-22 | `130,116` nodes · `25.49 ms` · **5.10M NPS** | `1,211,387` nodes · `43.28 ms` · **27.99M NPS** | `600,000` evals · `53.77 ms` · **11.16M evals/s** (`89.6 ns/eval`, `checksum=132800000`) |
| **P1: Magic + FastLegality + MovePicker + HCE (`--hce`)** | 2026-12-22 | `134,815` nodes · `26.80 ms` (**1.28× faster**) · **5.03M NPS** (**+27.4%**) | `1,211,387` nodes · `12.13 ms` (**3.75× faster**) · **99.87M NPS** | `600,000` evals · `68.68 ms` · **8.74M evals/s** (`114.5 ns/eval`, `checksum=107950000`) |
| **P1: Magic + FastLegality + MovePicker + NNUE (default)** | 2026-12-22 | `136,341` nodes · `19.89 ms` (**1.28× faster**) · **6.86M NPS** (**+34.4%**) | `1,211,387` nodes · `12.51 ms` (**3.46× faster**) · **96.83M NPS** | `600,000` evals · `54.43 ms` · **11.02M evals/s** (`90.7 ns/eval`, `checksum=132800000`) |
| **P2: Lazy NNUE + SIMD + HCE (`--hce`)** | 2026-12-22 | `134,815` nodes · `26.12 ms` · **5.16M NPS** (**+2.6%**) | `1,211,387` nodes · `11.72 ms` · **103.39M NPS** | `600,000` evals · `67.01 ms` · **8.95M evals/s** (`111.7 ns/eval`, `checksum=107950000`) |
| **P2: Lazy NNUE + SIMD + NNUE (default)** | 2026-12-22 | `136,341` nodes · `19.12 ms` · **7.13M NPS** (**+4.0%**) | `1,211,387` nodes · `11.41 ms` · **106.13M NPS** | `600,000` evals · `27.29 ms` (**2.00× faster**) · **21.98M evals/s** (`45.5 ns/eval`, `checksum=132800000`) |
| **NNUE v2 (SCReLU 128×2→8) + HCE (`--hce`)** | 2026-12-22 | `134,815` nodes · `27.15 ms` · **4.97M NPS** | `1,211,387` nodes · `13.60 ms` · **89.07M NPS** | `600,000` evals · `77.63 ms` · **7.73M evals/s** (`129.4 ns/eval`, `checksum=107950000`) |
| **NNUE v2 (SCReLU 128×2→8) + NNUE (default)** | 2026-12-22 | `95,186` nodes (**−30.2%**) · `15.94 ms` (**1.20× faster**) · **5.97M NPS** | `1,211,387` nodes · `13.71 ms` · **88.37M NPS** | `600,000` evals · `79.03 ms` · **7.59M evals/s** (`131.7 ns/eval`, `checksum=134000000`) |
| **Tablebases + Endgame Upgrades + HCE (`--hce`)** | 2026-12-25 | `134,860` nodes · `25.37 ms` · **5.31M NPS** | `1,211,387` nodes · `12.86 ms` · **94.23M NPS** | `600,000` evals · `70.41 ms` · **8.52M evals/s** (`117.3 ns/eval`, `checksum=107950000`) |
| **Tablebases + Endgame Upgrades + NNUE (default)** | 2026-12-25 | `92,838` nodes (**−2.5%**) · `15.10 ms` (**1.06× faster**) · **6.15M NPS** | `1,211,387` nodes · `12.44 ms` · **97.38M NPS** | `600,000` evals · `72.06 ms` · **8.33M evals/s** (`120.1 ns/eval`, `checksum=134000000`) |

> Note: NNUE v2 eval throughput above is measured *from scratch* (`nnue::evaluate`, register-resident 8-YMM AVX2 SCReLU `768 -> 128x2 -> 8`); during search it runs lazily and incrementally via `AccStack`. Deeper `d7` NNUE v2 search (64 MB TT): `579,000` nodes (**−34.6%** vs v1's `885,812`) · **`93.42 ms`** (**1.45× faster**) · `6.20M NPS`.
> SPRT strength vs HCE (`3+0.03`, 100 games): **`85/11/4` (90.50%, `+391.57 ± 105.31 Elo`, `LOS 100.00%`, Ptn `[0, 1, 3, 10, 36]`)**; fixed `10k` nodes (80 games): **`61/6/13` (80.00%, `+240.82 ± 97.64 Elo`, `LOS 100.00%`)**.

## Usage

Run from `engine/` (or pass `--manifest-path engine/Cargo.toml` from repo root):

```bash
cargo run --release --example bench
cargo run --release --example bench -- --hce
cargo run --release --example bench -- --mode search --depth 7 --hash 64
cargo run --release --example bench -- --mode perft --quiet
cargo run --release --example bench -- --mode eval --eval-iters 200000
```
