# Vanguard Endgame Tablebases & Endgame Strength — Walkthrough

## Summary of Changes

### 1. Shared Zero-Dependency Tablebase Core (`engine/src/tb/`)
- [mod.rs](engine/src/tb/mod.rs): 5-state 50-move-aware `Wdl` (`Loss`, `BlessedLoss`, `Draw`, `CursedWin`, `Win`), `DtzProbe`, `TbError`, and disjoint score constants (`TB_THRESHOLD = 26_000`, `TB_WIN_SCORE = 27_000`, `TB_CURSED_SCORE = 5`).
- [index.rs](engine/src/tb/index.rs): Canonical `MaterialKey` (3–5 men), 8-fold $D_4$ king-pair folding (`462` pairs) for pawnless tables, 2-fold horizontal folding (`1,806` pairs) for pawn tables, combinatorial sub-indexing (`C(64, k)`, `C(48, k)`), pawn-slice major ordering by remaining promotion steps $S$ (closed under quiet moves & symmetry), and allocation-free `DecodedState::to_position()`.
- [format.rs](engine/src/tb/format.rs) & [codec.rs](engine/src/tb/codec.rs): 64-byte `VTBW`/`VTBD` headers with FNV-1a integrity hashes, base-5 WDL packing (`3` states/byte), DTZ50 `u8` + sorted `>= 255` overflow trailer, and a safe zero-dependency 16 KiB LZ4 block encoder/decoder.
- [probe.rs](engine/src/tb/probe.rs): WASM-ready `TbSource::Memory` + safe non-WASM `FileExt::read_exact_at` / `seek_read`, 32 MiB striped block cache (`64 × 32` ways), automatic RAM preload for 3–4 men `.vtbw`, and Stockfish-style Stage 1 `filter_root_moves` (DTZ50 + repetition demotion + 50-move awareness + WDL-only fallback).

### 2. Standalone Generator & Forward Bellman Verifier (`tbgen/`)
- [Cargo.toml](tbgen/Cargo.toml): Standalone zero-external-dep crate depending only on `vanguard = { path = "../engine" }`.
- [dag.rs](tbgen/src/dag.rs): Topological enumeration of all `145` canonical 3–5 men tables and capture + deterministic file-promotion (`a/h=R, b/g=N, c/f=B, d/e=Q`) dependencies.
- [unmove.rs](tbgen/src/unmove.rs): Variant-exact quiet non-pawn predecessor enumeration using `attacks::knight_attackers_to` for Rule 3 asymmetric knights, verified exhaustively against forward `Position::legal_moves()`.
- [retrograde.rs](tbgen/src/retrograde.rs): Multi-threaded (`std::thread::scope`) slice-by-slice 2-phase 50-move retrograde solver enforcing Rule 8 (`!has_legal_moves()` before `is_insufficient_material()`) and Rule 7 mandatory pawn captures.
- [compress.rs](tbgen/src/compress.rs), [verify.rs](tbgen/src/verify.rs), [main.rs](tbgen/src/main.rs): Don't-care smoothing, parallel LZ4 block compression, atomic `.tmp -> sync_all -> rename` resumable writes, independent forward Bellman verification via `Position::legal_moves()`, and `generate` / `verify` / `probe` / `stats` CLI.

### 3. Engine Integration & Non-TB Endgame Upgrades (`engine/src/`)
- [tt.rs](engine/src/tt.rs): Ply-adjusts scores above `TB_THRESHOLD = 26_000` (keeping `score_to_mate_moves` strictly at `MATE_THRESHOLD = 28_000`).
- [eval.rs](engine/src/eval.rs) & [nnue.rs](engine/src/nnue.rs): Clamped static eval to `±25,999`, added NNUE bare-king mop-up fallback outside TB coverage, and smooth `halfmove_clock >= 50` eval decay.
- [search.rs](engine/src/search.rs): Stockfish two-stage root DTZ50 filtering + lowered-cardinality Stage 2 search, sparse in-tree `halfmove_clock == 0` WDL probing, `tb_hits` telemetry, and NMP reduced verification search in `non_pawn_piece_count <= 2 || depth >= 10` nodes.
- [uci.rs](engine/src/uci.rs): `SyzygyPath`, `SyzygyProbeDepth`, `SyzygyProbeLimit`, `Syzygy50MoveRule` (with `Tablebase*` aliases in `setoption`) and `tbhits` in UCI `info`.

---

## Local Table Generation & Verification Results

### Generated Tables in Gitignored `tb/` (`145` tables total — Complete 3–5 Men Set)
| Tier | Tables | WDL Size | DTZ Size | Total Disk | Build + Verify Time | Verification |
|---|---:|---:|---:|---:|---:|---|
| **3-men** | 5 | `0.03 MB` | `0.08 MB` | `0.11 MB` | ~`0.4 s` | **100% FULL Bellman** (0 errors) |
| **4-men** | 30 | `18.74 MB` | `51.26 MB` | `70.01 MB` | ~`93.0 s` | **100% FULL Bellman** (~123.7M valid states, 0 errors) |
| **5-men** | 110 | `4,510.99 MB` | `11,419.60 MB` | `15,930.59 MB` | ~`3.5 hrs` (`6C/12T`) | **SAMPLE Bellman** (all 110 tables verified, 0 errors) |
| **TOTAL (3–5 men)** | **145** (`290` files) | **`4,529.76 MB`** (`4.42 GiB`) | **`11,470.94 MB`** (`11.20 GiB`) | **`16,000.70 MB`** (`15.63 GiB`) | Peak RSS **`~0.94 GiB`** | All 145 tables verified |

### Quality Gates & Benchmarks
- **Clippy (`-D warnings`)**: Clean across `engine`, `tbgen`, and `gui/wasm`.
- **Tests**:
  - `cargo test --manifest-path engine/Cargo.toml`: All unit & Phase 1–7 suites pass (including [phase7_tablebase.rs](engine/tests/phase7_tablebase.rs)).
  - `cargo test --manifest-path tbgen/Cargo.toml --release`: All `dag`, exhaustive 3-men `unmove` isomorphism, and [end_to_end_tb.rs](tbgen/tests/end_to_end_tb.rs) tests pass.
  - `python3 engine/tools/uci_test.py --bin engine/target/release/vanguard`: All 12 protocol & stdout hygiene checks pass (`Syzygy*` options, `tbhits`, `stderr` diagnostics).
- **WASM Compatibility**: `./gui/scripts/build-wasm.sh` produced `473,798`-byte `vanguard_wasm_bg.wasm`; 10/10 `gui/wasm` bridge tests and `node gui/scripts/test-wasm-node.mjs` passed.
- **Engine Benchmarks (`bench`)**:
  - NNUE (default): `92,838` nodes (**−2.5%**) · `15.10 ms` · **`6.15M NPS`** (up from `5.97M NPS`), `checksum=134000000`.
  - HCE (`--hce`): `134,860` nodes · `25.37 ms` · **`5.31M NPS`** (up from `4.97M NPS`), `checksum=107950000`.
- **Endgame Gauntlet (`sprt`, 20 games, 5k nodes, 10 4–5 piece positions)**:
  - `Vanguard-TB` vs `Vanguard-NoTB`: **`10 / 5 / 5` (`62.50%`), `+88.74 ± 58.06 Elo`, `LOS 99.92%`**, `0` forfeits.
- **Probe Spot-Checks (`tbgen probe`)**:
  - `KNNvK` (`7k/8/5K2/4NN2/8/8/8/8 w - - 0 1`): `WDL=Win DTZ50=3 plies`, optimal `f5h6`.
  - `KBvKP` stalemate-capture (`k7/2p5/1K6/4B3/8/8/8/8 w - - 0 1`): `WDL=Win DTZ50=1 plies`, optimal `e5c7`.
  - `KNNPvK` (`7k/8/5K2/4NN2/3P4/8/8/8 w - - 0 1`): `WDL=Win DTZ50=1 plies`, optimal `d4d5`.
  - `KRPvKR` (`8/8/3k4/8/3P4/3K4/4R3/5r2 w - - 0 1`): `WDL=Draw DTZ50=0 plies`.
  - `KPPvKP` (`8/8/3k4/3p4/3P4/2PK4/8/8 w - - 0 1`): `WDL=Win DTZ50=1 plies`, optimal `c3c4`.

---

## Rebuilding / Verifying the Full 5-Men Set Locally

All 145 tables (3–5 men) are now generated in gitignored `tb/`. To re-verify checksums and Bellman consistency or resume a fresh build on another machine:

```bash
# Resumable build (skips tables with valid header + payload FNV-1a checksums)
cargo run --manifest-path tbgen/Cargo.toml --release -- generate --out tb --max-men 5

# Verify checksums + Bellman consistency on generated tables
cargo run --manifest-path tbgen/Cargo.toml --release -- verify --dir tb --sample 250000
```
