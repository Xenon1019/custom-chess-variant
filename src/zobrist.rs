use crate::board::Position;
use crate::types::{Color, Piece, Square};

struct ZobristKeys {
    pieces: [[[u64; 64]; 6]; 2],
    side_to_move: u64,
}

const fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

const fn init_keys() -> ZobristKeys {
    let mut seed: u64 = 0x5641_4E47_5541_5244; // "VANGUARD"
    let mut pieces = [[[0u64; 64]; 6]; 2];
    let mut c = 0usize;
    while c < 2 {
        let mut p = 0usize;
        while p < 6 {
            let mut sq = 0usize;
            while sq < 64 {
                pieces[c][p][sq] = splitmix64(&mut seed);
                sq += 1;
            }
            p += 1;
        }
        c += 1;
    }
    let side_to_move = splitmix64(&mut seed);
    ZobristKeys {
        pieces,
        side_to_move,
    }
}

static KEYS: ZobristKeys = init_keys();

#[inline]
pub fn piece_key(color: Color, piece: Piece, sq: Square) -> u64 {
    KEYS.pieces[color.index()][piece.index()][sq.index()]
}

#[inline]
pub fn side_key() -> u64 {
    KEYS.side_to_move
}

pub fn compute_hash(pos: &Position) -> u64 {
    let mut h = 0u64;
    for sq_idx in 0..64u8 {
        let sq = Square::from_index_unchecked(sq_idx);
        if let Some((color, piece)) = pos.piece_at(sq) {
            h ^= piece_key(color, piece, sq);
        }
    }
    if pos.side_to_move() == Color::Black {
        h ^= side_key();
    }
    h
}
