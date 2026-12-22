# Architecture — Vanguard

Design decisions only. Variant rules live in [AGENTS.md](AGENTS.md).

- **Crate Layout**: Zero-dependency Rust `lib` (`src/lib.rs`) + thin UCI `bin` (`src/main.rs`). Keeps core engine embeddable by a future GUI crate.
- **Board Representation**: Hybrid **bitboards** (`pieces: [Bitboard; 6]`, `colors: [Bitboard; 2]`) + **64-square mailbox** (`[Option<(Color, Piece)>; 64]`). Bitboards make attack queries, knight path checks, and future eval fast; the mailbox gives O(1) piece lookup for captures and `make`/`unmake`.
- **Variant Isolation**: `src/variant.rs` centralizes engine/variant metadata, `STARTPOS_FEN`, `KNIGHT_STEPS`, and destination-file promotion helpers.
- **Asymmetric Knight Attack Tables**: Because knight moves are orthogonal 2-then-1, `origin -> target` and `target -> origin` check different intermediate squares. `src/attacks.rs` precomputes two separate `const` tables:
  - `KNIGHT_MOVES_FROM[64]` for move generation (`knight_attacks(origin, occ)`).
  - `KNIGHT_ATTACKERS_TO[64]` for check/attack detection (`knight_attackers_to(target, occ)`).
- **Sliding Attacks**: Precomputed 8-direction rays with `lsb`/`msb` blocker masking behind `bishop_attacks` / `rook_attacks` / `queen_attacks`. Magic bitboards can replace the internals later with no API change.
- **Move Encoding**: Compact `u16` — `from` (bits 0..6), `to` (bits 6..12), `is_capture` (12), `is_promo` (13), `promo_piece` (14..15: `0=N, 1=B, 2=R, 3=Q`).
- **Hashing**: Deterministic SplitMix64 `const fn` Zobrist keys (`piece[2][6][64]` + `side_to_move`). No castling or EP keys.
