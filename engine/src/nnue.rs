use std::sync::OnceLock;

use crate::board::Position;
use crate::moves::Move;
use crate::search::MATE_THRESHOLD;
use crate::types::{Color, Piece, Square};

pub const INPUT_SIZE: usize = 768;
pub const HIDDEN_SIZE: usize = 64;
pub const OUTPUT_INPUT_SIZE: usize = HIDDEN_SIZE * 2;
pub const QA: i16 = 128;
pub const QB: i16 = 64;
pub const SCALE: i16 = 400;

const MAGIC: &[u8; 4] = b"VGNN";
const VERSION: u32 = 1;
const HEADER_LEN: usize = 4 + 4 + 2 + 2 + 2 + 2 + 2; // 18 bytes
const WEIGHTS_I16_COUNT: usize = INPUT_SIZE * HIDDEN_SIZE + HIDDEN_SIZE + OUTPUT_INPUT_SIZE + 1;
pub const EXPECTED_FILE_LEN: usize = HEADER_LEN + WEIGHTS_I16_COUNT * 2;

/// Maps a piece to its perspective-relative feature index in `0..768`.
/// Black vertically mirrors ranks (`sq.raw() ^ 56`) so evaluations are exactly color-symmetric.
#[inline]
pub const fn feature_index(
    perspective: Color,
    piece_color: Color,
    piece: Piece,
    sq: Square,
) -> usize {
    let rel_color = if (piece_color as u8) == (perspective as u8) {
        0usize
    } else {
        1usize
    };
    let rel_sq = match perspective {
        Color::White => sq.raw() as usize,
        Color::Black => (sq.raw() ^ 56) as usize,
    };
    rel_color * 384 + piece.index() * 64 + rel_sq
}

fn boxed_feat_weights() -> Box<[[i16; HIDDEN_SIZE]; INPUT_SIZE]> {
    vec![[0i16; HIDDEN_SIZE]; INPUT_SIZE]
        .into_boxed_slice()
        .try_into()
        .expect("feat_weights len matches INPUT_SIZE")
}

#[derive(Clone, Debug)]
pub struct NnueNet {
    pub feat_weights: Box<[[i16; HIDDEN_SIZE]; INPUT_SIZE]>,
    pub feat_bias: [i16; HIDDEN_SIZE],
    pub out_weights: [i16; OUTPUT_INPUT_SIZE],
    pub out_bias: i16,
}

impl NnueNet {
    pub fn zeroed() -> Self {
        Self {
            feat_weights: boxed_feat_weights(),
            feat_bias: [0i16; HIDDEN_SIZE],
            out_weights: [0i16; OUTPUT_INPUT_SIZE],
            out_bias: 0,
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() != EXPECTED_FILE_LEN {
            return Err("invalid NNUE file length");
        }
        if &bytes[0..4] != MAGIC {
            return Err("invalid NNUE magic header");
        }
        let version = read_u32(bytes, 4);
        let input_size = read_u16(bytes, 8) as usize;
        let hidden_size = read_u16(bytes, 10) as usize;
        let qa = read_i16(bytes, 12);
        let qb = read_i16(bytes, 14);
        let scale = read_i16(bytes, 16);

        if version != VERSION
            || input_size != INPUT_SIZE
            || hidden_size != HIDDEN_SIZE
            || qa != QA
            || qb != QB
            || scale != SCALE
        {
            return Err("incompatible NNUE architecture or quantization parameters");
        }

        let mut offset = HEADER_LEN;
        let mut feat_weights = boxed_feat_weights();
        for row in feat_weights.iter_mut() {
            for w in row.iter_mut() {
                *w = read_i16(bytes, offset);
                offset += 2;
            }
        }
        let mut feat_bias = [0i16; HIDDEN_SIZE];
        for b in &mut feat_bias {
            *b = read_i16(bytes, offset);
            offset += 2;
        }
        let mut out_weights = [0i16; OUTPUT_INPUT_SIZE];
        for w in &mut out_weights {
            *w = read_i16(bytes, offset);
            offset += 2;
        }
        let out_bias = read_i16(bytes, offset);

        Ok(Self {
            feat_weights,
            feat_bias,
            out_weights,
            out_bias,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(EXPECTED_FILE_LEN);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(INPUT_SIZE as u16).to_le_bytes());
        out.extend_from_slice(&(HIDDEN_SIZE as u16).to_le_bytes());
        out.extend_from_slice(&QA.to_le_bytes());
        out.extend_from_slice(&QB.to_le_bytes());
        out.extend_from_slice(&SCALE.to_le_bytes());
        for row in self.feat_weights.iter() {
            for &w in row {
                out.extend_from_slice(&w.to_le_bytes());
            }
        }
        for &b in &self.feat_bias {
            out.extend_from_slice(&b.to_le_bytes());
        }
        for &w in &self.out_weights {
            out.extend_from_slice(&w.to_le_bytes());
        }
        out.extend_from_slice(&self.out_bias.to_le_bytes());
        out
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Accumulator {
    pub white: [i16; HIDDEN_SIZE],
    pub black: [i16; HIDDEN_SIZE],
}

impl Default for Accumulator {
    fn default() -> Self {
        Self {
            white: [0i16; HIDDEN_SIZE],
            black: [0i16; HIDDEN_SIZE],
        }
    }
}

impl Accumulator {
    pub fn refresh(net: &NnueNet, pos: &Position) -> Self {
        let mut acc = Self {
            white: net.feat_bias,
            black: net.feat_bias,
        };
        for color in Color::ALL {
            for piece in Piece::ALL {
                for sq in pos.color_piece_occupancy(color, piece) {
                    acc.add_feature(net, color, piece, sq);
                }
            }
        }
        acc
    }

    #[inline]
    pub fn apply_move(
        net: &NnueNet,
        prev: &Self,
        us: Color,
        moved_piece: Piece,
        mv: Move,
        captured: Option<Piece>,
    ) -> Self {
        let mut acc = *prev;
        let from = mv.from();
        let to = mv.to();
        acc.sub_feature(net, us, moved_piece, from);
        if let Some(cap) = captured {
            acc.sub_feature(net, us.opposite(), cap, to);
        }
        let placed = mv.promotion_piece().unwrap_or(moved_piece);
        acc.add_feature(net, us, placed, to);
        acc
    }

    #[inline]
    fn add_feature(&mut self, net: &NnueNet, piece_color: Color, piece: Piece, sq: Square) {
        let w_row = &net.feat_weights[feature_index(Color::White, piece_color, piece, sq)];
        let b_row = &net.feat_weights[feature_index(Color::Black, piece_color, piece, sq)];
        for i in 0..HIDDEN_SIZE {
            self.white[i] = self.white[i].wrapping_add(w_row[i]);
            self.black[i] = self.black[i].wrapping_add(b_row[i]);
        }
    }

    #[inline]
    fn sub_feature(&mut self, net: &NnueNet, piece_color: Color, piece: Piece, sq: Square) {
        let w_row = &net.feat_weights[feature_index(Color::White, piece_color, piece, sq)];
        let b_row = &net.feat_weights[feature_index(Color::Black, piece_color, piece, sq)];
        for i in 0..HIDDEN_SIZE {
            self.white[i] = self.white[i].wrapping_sub(w_row[i]);
            self.black[i] = self.black[i].wrapping_sub(b_row[i]);
        }
    }

    #[inline]
    pub fn evaluate(&self, net: &NnueNet, side_to_move: Color) -> i32 {
        let (us_acc, them_acc) = match side_to_move {
            Color::White => (&self.white, &self.black),
            Color::Black => (&self.black, &self.white),
        };
        let mut sum: i32 = net.out_bias as i32;
        for i in 0..HIDDEN_SIZE {
            let u = us_acc[i].clamp(0, QA) as i32;
            let t = them_acc[i].clamp(0, QA) as i32;
            sum += u * net.out_weights[i] as i32;
            sum += t * net.out_weights[HIDDEN_SIZE + i] as i32;
        }
        let raw = ((sum as i64 * SCALE as i64) / (QA as i64 * QB as i64)) as i32;
        raw.clamp(-MATE_THRESHOLD + 1, MATE_THRESHOLD - 1)
    }
}

static DEFAULT_NET_BYTES: &[u8] = include_bytes!("../assets/vanguard.nnue");
static DEFAULT_NET: OnceLock<NnueNet> = OnceLock::new();

#[inline]
pub fn default_net() -> &'static NnueNet {
    DEFAULT_NET.get_or_init(|| {
        NnueNet::from_bytes(DEFAULT_NET_BYTES).expect("embedded assets/vanguard.nnue must be valid")
    })
}

/// Evaluates `pos` from scratch using the embedded default NNUE network.
#[inline]
pub fn evaluate(pos: &Position) -> i32 {
    let net = default_net();
    Accumulator::refresh(net, pos).evaluate(net, pos.side_to_move())
}

#[inline]
fn read_u16(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([bytes[off], bytes[off + 1]])
}

#[inline]
fn read_i16(bytes: &[u8], off: usize) -> i16 {
    i16::from_le_bytes([bytes[off], bytes[off + 1]])
}

#[inline]
fn read_u32(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}
