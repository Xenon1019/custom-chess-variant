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

const _: () = assert!(HIDDEN_SIZE.is_multiple_of(16));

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

#[repr(C, align(32))]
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

#[repr(C, align(32))]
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
        #[cfg(target_arch = "x86_64")]
        {
            #[cfg(target_feature = "avx2")]
            unsafe {
                return simd_x86::refresh_avx2(net, pos);
            }
            #[cfg(not(target_feature = "avx2"))]
            if std::arch::is_x86_feature_detected!("avx2") {
                unsafe {
                    return simd_x86::refresh_avx2(net, pos);
                }
            }
        }
        Self::refresh_fallback(net, pos)
    }

    fn refresh_fallback(net: &NnueNet, pos: &Position) -> Self {
        let mut acc = Self {
            white: net.feat_bias,
            black: net.feat_bias,
        };
        for color in Color::ALL {
            for piece in Piece::ALL {
                for sq in pos.color_piece_occupancy(color, piece) {
                    let w_row = &net.feat_weights[feature_index(Color::White, color, piece, sq)];
                    let b_row = &net.feat_weights[feature_index(Color::Black, color, piece, sq)];
                    vec_add_inplace_fallback(&mut acc.white, w_row);
                    vec_add_inplace_fallback(&mut acc.black, b_row);
                }
            }
        }
        acc
    }

    /// Computes the post-move accumulator directly into `self` from `prev` in a single fused pass.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn apply_move_from(
        &mut self,
        net: &NnueNet,
        prev: &Self,
        us: Color,
        moved_piece: Piece,
        mv: Move,
        captured: Option<Piece>,
    ) {
        let from = mv.from();
        let to = mv.to();
        let placed = mv.promotion_piece().unwrap_or(moved_piece);

        let w_sub = &net.feat_weights[feature_index(Color::White, us, moved_piece, from)];
        let b_sub = &net.feat_weights[feature_index(Color::Black, us, moved_piece, from)];
        let w_add = &net.feat_weights[feature_index(Color::White, us, placed, to)];
        let b_add = &net.feat_weights[feature_index(Color::Black, us, placed, to)];

        if let Some(cap) = captured {
            let them = us.opposite();
            let w_cap = &net.feat_weights[feature_index(Color::White, them, cap, to)];
            let b_cap = &net.feat_weights[feature_index(Color::Black, them, cap, to)];
            #[cfg(target_arch = "x86_64")]
            {
                #[cfg(target_feature = "avx2")]
                unsafe {
                    simd_x86::apply_capture_both_avx2(
                        self, prev, w_sub, b_sub, w_cap, b_cap, w_add, b_add,
                    );
                    return;
                }
                #[cfg(not(target_feature = "avx2"))]
                if std::arch::is_x86_feature_detected!("avx2") {
                    unsafe {
                        simd_x86::apply_capture_both_avx2(
                            self, prev, w_sub, b_sub, w_cap, b_cap, w_add, b_add,
                        );
                    }
                    return;
                }
            }
            vec_sub_sub_add_fallback(&mut self.white, &prev.white, w_sub, w_cap, w_add);
            vec_sub_sub_add_fallback(&mut self.black, &prev.black, b_sub, b_cap, b_add);
        } else {
            #[cfg(target_arch = "x86_64")]
            {
                #[cfg(target_feature = "avx2")]
                unsafe {
                    simd_x86::apply_quiet_both_avx2(self, prev, w_sub, b_sub, w_add, b_add);
                    return;
                }
                #[cfg(not(target_feature = "avx2"))]
                if std::arch::is_x86_feature_detected!("avx2") {
                    unsafe {
                        simd_x86::apply_quiet_both_avx2(self, prev, w_sub, b_sub, w_add, b_add);
                    }
                    return;
                }
            }
            vec_sub_add_fallback(&mut self.white, &prev.white, w_sub, w_add);
            vec_sub_add_fallback(&mut self.black, &prev.black, b_sub, b_add);
        }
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
        let mut acc = Self::default();
        acc.apply_move_from(net, prev, us, moved_piece, mv, captured);
        acc
    }

    #[inline]
    pub fn evaluate(&self, net: &NnueNet, side_to_move: Color) -> i32 {
        let (us_acc, them_acc) = match side_to_move {
            Color::White => (&self.white, &self.black),
            Color::Black => (&self.black, &self.white),
        };
        let sum = net.out_bias as i32 + crelu_dot(us_acc, them_acc, &net.out_weights);
        let raw = ((sum as i64 * SCALE as i64) / (QA as i64 * QB as i64)) as i32;
        raw.clamp(-MATE_THRESHOLD + 1, MATE_THRESHOLD - 1)
    }
}

// ---------------------------------------------------------------------------
// Scalar reference kernels & explicit SIMD dispatch (AVX2 / SSE2 / NEON)
// ---------------------------------------------------------------------------

#[cfg(any(
    test,
    not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    ))
))]
#[inline]
fn vec_add_inplace_scalar(dst: &mut [i16; HIDDEN_SIZE], add: &[i16; HIDDEN_SIZE]) {
    for i in 0..HIDDEN_SIZE {
        dst[i] = dst[i].wrapping_add(add[i]);
    }
}

#[cfg(any(
    test,
    not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    ))
))]
#[inline]
fn vec_sub_add_scalar(
    dst: &mut [i16; HIDDEN_SIZE],
    prev: &[i16; HIDDEN_SIZE],
    sub: &[i16; HIDDEN_SIZE],
    add: &[i16; HIDDEN_SIZE],
) {
    for i in 0..HIDDEN_SIZE {
        dst[i] = prev[i].wrapping_sub(sub[i]).wrapping_add(add[i]);
    }
}

#[cfg(any(
    test,
    not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    ))
))]
#[inline]
fn vec_sub_sub_add_scalar(
    dst: &mut [i16; HIDDEN_SIZE],
    prev: &[i16; HIDDEN_SIZE],
    sub1: &[i16; HIDDEN_SIZE],
    sub2: &[i16; HIDDEN_SIZE],
    add: &[i16; HIDDEN_SIZE],
) {
    for i in 0..HIDDEN_SIZE {
        dst[i] = prev[i]
            .wrapping_sub(sub1[i])
            .wrapping_sub(sub2[i])
            .wrapping_add(add[i]);
    }
}

#[cfg(any(
    test,
    not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    ))
))]
#[inline]
fn crelu_dot_scalar(
    us_acc: &[i16; HIDDEN_SIZE],
    them_acc: &[i16; HIDDEN_SIZE],
    out_weights: &[i16; OUTPUT_INPUT_SIZE],
) -> i32 {
    let mut sum = 0i32;
    for i in 0..HIDDEN_SIZE {
        let u = us_acc[i].clamp(0, QA) as i32;
        let t = them_acc[i].clamp(0, QA) as i32;
        sum += u * out_weights[i] as i32;
        sum += t * out_weights[HIDDEN_SIZE + i] as i32;
    }
    sum
}

#[cfg(target_arch = "x86_64")]
mod simd_x86 {
    use std::arch::x86_64::*;

    use super::{
        feature_index, Accumulator, NnueNet, HIDDEN_SIZE, MATE_THRESHOLD, OUTPUT_INPUT_SIZE, QA,
        QB, SCALE,
    };
    use crate::board::Position;
    use crate::types::{Color, Piece};

    #[target_feature(enable = "avx2")]
    unsafe fn refresh_regs_avx2(net: &NnueNet, pos: &Position) -> ([__m256i; 4], [__m256i; 4]) {
        let bias_ptr = net.feat_bias.as_ptr();
        let mut w = [
            _mm256_loadu_si256(bias_ptr as *const __m256i),
            _mm256_loadu_si256(bias_ptr.add(16) as *const __m256i),
            _mm256_loadu_si256(bias_ptr.add(32) as *const __m256i),
            _mm256_loadu_si256(bias_ptr.add(48) as *const __m256i),
        ];
        let mut b = w;

        for color in Color::ALL {
            for piece in Piece::ALL {
                for sq in pos.color_piece_occupancy(color, piece) {
                    let w_ptr = net.feat_weights[feature_index(Color::White, color, piece, sq)]
                        .as_ptr();
                    let b_ptr = net.feat_weights[feature_index(Color::Black, color, piece, sq)]
                        .as_ptr();
                    w[0] = _mm256_add_epi16(w[0], _mm256_loadu_si256(w_ptr as *const __m256i));
                    w[1] = _mm256_add_epi16(
                        w[1],
                        _mm256_loadu_si256(w_ptr.add(16) as *const __m256i),
                    );
                    w[2] = _mm256_add_epi16(
                        w[2],
                        _mm256_loadu_si256(w_ptr.add(32) as *const __m256i),
                    );
                    w[3] = _mm256_add_epi16(
                        w[3],
                        _mm256_loadu_si256(w_ptr.add(48) as *const __m256i),
                    );

                    b[0] = _mm256_add_epi16(b[0], _mm256_loadu_si256(b_ptr as *const __m256i));
                    b[1] = _mm256_add_epi16(
                        b[1],
                        _mm256_loadu_si256(b_ptr.add(16) as *const __m256i),
                    );
                    b[2] = _mm256_add_epi16(
                        b[2],
                        _mm256_loadu_si256(b_ptr.add(32) as *const __m256i),
                    );
                    b[3] = _mm256_add_epi16(
                        b[3],
                        _mm256_loadu_si256(b_ptr.add(48) as *const __m256i),
                    );
                }
            }
        }
        (w, b)
    }

    #[target_feature(enable = "avx2")]
    unsafe fn crelu_dot_regs_avx2(
        u: [__m256i; 4],
        t: [__m256i; 4],
        out_weights: &[i16; OUTPUT_INPUT_SIZE],
    ) -> i32 {
        let zero = _mm256_setzero_si256();
        let qa = _mm256_set1_epi16(QA);
        let ow_ptr = out_weights.as_ptr();
        let mut acc = _mm256_setzero_si256();

        let u0 = _mm256_min_epi16(_mm256_max_epi16(u[0], zero), qa);
        let u1 = _mm256_min_epi16(_mm256_max_epi16(u[1], zero), qa);
        let u2 = _mm256_min_epi16(_mm256_max_epi16(u[2], zero), qa);
        let u3 = _mm256_min_epi16(_mm256_max_epi16(u[3], zero), qa);
        acc = _mm256_add_epi32(
            acc,
            _mm256_madd_epi16(u0, _mm256_loadu_si256(ow_ptr as *const __m256i)),
        );
        acc = _mm256_add_epi32(
            acc,
            _mm256_madd_epi16(u1, _mm256_loadu_si256(ow_ptr.add(16) as *const __m256i)),
        );
        acc = _mm256_add_epi32(
            acc,
            _mm256_madd_epi16(u2, _mm256_loadu_si256(ow_ptr.add(32) as *const __m256i)),
        );
        acc = _mm256_add_epi32(
            acc,
            _mm256_madd_epi16(u3, _mm256_loadu_si256(ow_ptr.add(48) as *const __m256i)),
        );

        let t0 = _mm256_min_epi16(_mm256_max_epi16(t[0], zero), qa);
        let t1 = _mm256_min_epi16(_mm256_max_epi16(t[1], zero), qa);
        let t2 = _mm256_min_epi16(_mm256_max_epi16(t[2], zero), qa);
        let t3 = _mm256_min_epi16(_mm256_max_epi16(t[3], zero), qa);
        acc = _mm256_add_epi32(
            acc,
            _mm256_madd_epi16(t0, _mm256_loadu_si256(ow_ptr.add(64) as *const __m256i)),
        );
        acc = _mm256_add_epi32(
            acc,
            _mm256_madd_epi16(t1, _mm256_loadu_si256(ow_ptr.add(80) as *const __m256i)),
        );
        acc = _mm256_add_epi32(
            acc,
            _mm256_madd_epi16(t2, _mm256_loadu_si256(ow_ptr.add(96) as *const __m256i)),
        );
        acc = _mm256_add_epi32(
            acc,
            _mm256_madd_epi16(t3, _mm256_loadu_si256(ow_ptr.add(112) as *const __m256i)),
        );

        let hi = _mm256_extracti128_si256::<1>(acc);
        let lo = _mm256_castsi256_si128(acc);
        let sum4 = _mm_add_epi32(lo, hi);
        let sum2 = _mm_add_epi32(sum4, _mm_shuffle_epi32::<0b01_00_11_10>(sum4));
        let sum1 = _mm_add_epi32(sum2, _mm_shuffle_epi32::<0b10_11_00_01>(sum2));
        _mm_cvtsi128_si32(sum1)
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn refresh_avx2(net: &NnueNet, pos: &Position) -> Accumulator {
        let (w, b) = refresh_regs_avx2(net, pos);
        let mut acc = Accumulator::default();
        let wp = acc.white.as_mut_ptr();
        let bp = acc.black.as_mut_ptr();
        _mm256_storeu_si256(wp as *mut __m256i, w[0]);
        _mm256_storeu_si256(wp.add(16) as *mut __m256i, w[1]);
        _mm256_storeu_si256(wp.add(32) as *mut __m256i, w[2]);
        _mm256_storeu_si256(wp.add(48) as *mut __m256i, w[3]);
        _mm256_storeu_si256(bp as *mut __m256i, b[0]);
        _mm256_storeu_si256(bp.add(16) as *mut __m256i, b[1]);
        _mm256_storeu_si256(bp.add(32) as *mut __m256i, b[2]);
        _mm256_storeu_si256(bp.add(48) as *mut __m256i, b[3]);
        acc
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn evaluate_pos_avx2(net: &NnueNet, pos: &Position) -> i32 {
        let (w, b) = refresh_regs_avx2(net, pos);
        let (u, t) = match pos.side_to_move() {
            Color::White => (w, b),
            Color::Black => (b, w),
        };
        let sum = net.out_bias as i32 + crelu_dot_regs_avx2(u, t, &net.out_weights);
        let raw = ((sum as i64 * SCALE as i64) / (QA as i64 * QB as i64)) as i32;
        raw.clamp(-MATE_THRESHOLD + 1, MATE_THRESHOLD - 1)
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn apply_quiet_both_avx2(
        dst: &mut Accumulator,
        prev: &Accumulator,
        w_sub: &[i16; HIDDEN_SIZE],
        b_sub: &[i16; HIDDEN_SIZE],
        w_add: &[i16; HIDDEN_SIZE],
        b_add: &[i16; HIDDEN_SIZE],
    ) {
        vec_sub_add_avx2(&mut dst.white, &prev.white, w_sub, w_add);
        vec_sub_add_avx2(&mut dst.black, &prev.black, b_sub, b_add);
    }

    #[target_feature(enable = "avx2")]
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn apply_capture_both_avx2(
        dst: &mut Accumulator,
        prev: &Accumulator,
        w_sub: &[i16; HIDDEN_SIZE],
        b_sub: &[i16; HIDDEN_SIZE],
        w_cap: &[i16; HIDDEN_SIZE],
        b_cap: &[i16; HIDDEN_SIZE],
        w_add: &[i16; HIDDEN_SIZE],
        b_add: &[i16; HIDDEN_SIZE],
    ) {
        vec_sub_sub_add_avx2(&mut dst.white, &prev.white, w_sub, w_cap, w_add);
        vec_sub_sub_add_avx2(&mut dst.black, &prev.black, b_sub, b_cap, b_add);
    }

    #[cfg(test)]
    #[target_feature(enable = "avx2")]
    pub unsafe fn vec_add_inplace_avx2(dst: &mut [i16; HIDDEN_SIZE], add: &[i16; HIDDEN_SIZE]) {
        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let d = _mm256_loadu_si256(dst.as_ptr().add(i) as *const __m256i);
            let a = _mm256_loadu_si256(add.as_ptr().add(i) as *const __m256i);
            _mm256_storeu_si256(dst.as_mut_ptr().add(i) as *mut __m256i, _mm256_add_epi16(d, a));
            i += 16;
        }
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn vec_sub_add_avx2(
        dst: &mut [i16; HIDDEN_SIZE],
        prev: &[i16; HIDDEN_SIZE],
        sub: &[i16; HIDDEN_SIZE],
        add: &[i16; HIDDEN_SIZE],
    ) {
        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let p = _mm256_loadu_si256(prev.as_ptr().add(i) as *const __m256i);
            let s = _mm256_loadu_si256(sub.as_ptr().add(i) as *const __m256i);
            let a = _mm256_loadu_si256(add.as_ptr().add(i) as *const __m256i);
            let out = _mm256_add_epi16(_mm256_sub_epi16(p, s), a);
            _mm256_storeu_si256(dst.as_mut_ptr().add(i) as *mut __m256i, out);
            i += 16;
        }
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn vec_sub_sub_add_avx2(
        dst: &mut [i16; HIDDEN_SIZE],
        prev: &[i16; HIDDEN_SIZE],
        sub1: &[i16; HIDDEN_SIZE],
        sub2: &[i16; HIDDEN_SIZE],
        add: &[i16; HIDDEN_SIZE],
    ) {
        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let p = _mm256_loadu_si256(prev.as_ptr().add(i) as *const __m256i);
            let s1 = _mm256_loadu_si256(sub1.as_ptr().add(i) as *const __m256i);
            let s2 = _mm256_loadu_si256(sub2.as_ptr().add(i) as *const __m256i);
            let a = _mm256_loadu_si256(add.as_ptr().add(i) as *const __m256i);
            let out = _mm256_add_epi16(_mm256_sub_epi16(_mm256_sub_epi16(p, s1), s2), a);
            _mm256_storeu_si256(dst.as_mut_ptr().add(i) as *mut __m256i, out);
            i += 16;
        }
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn crelu_dot_avx2(
        us_acc: &[i16; HIDDEN_SIZE],
        them_acc: &[i16; HIDDEN_SIZE],
        out_weights: &[i16; OUTPUT_INPUT_SIZE],
    ) -> i32 {
        let zero = _mm256_setzero_si256();
        let qa = _mm256_set1_epi16(QA);
        let mut acc = _mm256_setzero_si256();

        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let u = _mm256_loadu_si256(us_acc.as_ptr().add(i) as *const __m256i);
            let uc = _mm256_min_epi16(_mm256_max_epi16(u, zero), qa);
            let uw = _mm256_loadu_si256(out_weights.as_ptr().add(i) as *const __m256i);
            acc = _mm256_add_epi32(acc, _mm256_madd_epi16(uc, uw));

            let t = _mm256_loadu_si256(them_acc.as_ptr().add(i) as *const __m256i);
            let tc = _mm256_min_epi16(_mm256_max_epi16(t, zero), qa);
            let tw = _mm256_loadu_si256(
                out_weights.as_ptr().add(HIDDEN_SIZE + i) as *const __m256i,
            );
            acc = _mm256_add_epi32(acc, _mm256_madd_epi16(tc, tw));

            i += 16;
        }

        let hi = _mm256_extracti128_si256::<1>(acc);
        let lo = _mm256_castsi256_si128(acc);
        let sum4 = _mm_add_epi32(lo, hi);
        let sum2 = _mm_add_epi32(sum4, _mm_shuffle_epi32::<0b01_00_11_10>(sum4));
        let sum1 = _mm_add_epi32(sum2, _mm_shuffle_epi32::<0b10_11_00_01>(sum2));
        _mm_cvtsi128_si32(sum1)
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub unsafe fn vec_add_inplace_sse2(dst: &mut [i16; HIDDEN_SIZE], add: &[i16; HIDDEN_SIZE]) {
        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let d = _mm_loadu_si128(dst.as_ptr().add(i) as *const __m128i);
            let a = _mm_loadu_si128(add.as_ptr().add(i) as *const __m128i);
            _mm_storeu_si128(dst.as_mut_ptr().add(i) as *mut __m128i, _mm_add_epi16(d, a));
            i += 8;
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub unsafe fn vec_sub_add_sse2(
        dst: &mut [i16; HIDDEN_SIZE],
        prev: &[i16; HIDDEN_SIZE],
        sub: &[i16; HIDDEN_SIZE],
        add: &[i16; HIDDEN_SIZE],
    ) {
        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let p = _mm_loadu_si128(prev.as_ptr().add(i) as *const __m128i);
            let s = _mm_loadu_si128(sub.as_ptr().add(i) as *const __m128i);
            let a = _mm_loadu_si128(add.as_ptr().add(i) as *const __m128i);
            let out = _mm_add_epi16(_mm_sub_epi16(p, s), a);
            _mm_storeu_si128(dst.as_mut_ptr().add(i) as *mut __m128i, out);
            i += 8;
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub unsafe fn vec_sub_sub_add_sse2(
        dst: &mut [i16; HIDDEN_SIZE],
        prev: &[i16; HIDDEN_SIZE],
        sub1: &[i16; HIDDEN_SIZE],
        sub2: &[i16; HIDDEN_SIZE],
        add: &[i16; HIDDEN_SIZE],
    ) {
        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let p = _mm_loadu_si128(prev.as_ptr().add(i) as *const __m128i);
            let s1 = _mm_loadu_si128(sub1.as_ptr().add(i) as *const __m128i);
            let s2 = _mm_loadu_si128(sub2.as_ptr().add(i) as *const __m128i);
            let a = _mm_loadu_si128(add.as_ptr().add(i) as *const __m128i);
            let out = _mm_add_epi16(_mm_sub_epi16(_mm_sub_epi16(p, s1), s2), a);
            _mm_storeu_si128(dst.as_mut_ptr().add(i) as *mut __m128i, out);
            i += 8;
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub unsafe fn crelu_dot_sse2(
        us_acc: &[i16; HIDDEN_SIZE],
        them_acc: &[i16; HIDDEN_SIZE],
        out_weights: &[i16; OUTPUT_INPUT_SIZE],
    ) -> i32 {
        let zero = _mm_setzero_si128();
        let qa = _mm_set1_epi16(QA);
        let mut acc = _mm_setzero_si128();

        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let u = _mm_loadu_si128(us_acc.as_ptr().add(i) as *const __m128i);
            let uc = _mm_min_epi16(_mm_max_epi16(u, zero), qa);
            let uw = _mm_loadu_si128(out_weights.as_ptr().add(i) as *const __m128i);
            acc = _mm_add_epi32(acc, _mm_madd_epi16(uc, uw));

            let t = _mm_loadu_si128(them_acc.as_ptr().add(i) as *const __m128i);
            let tc = _mm_min_epi16(_mm_max_epi16(t, zero), qa);
            let tw = _mm_loadu_si128(
                out_weights.as_ptr().add(HIDDEN_SIZE + i) as *const __m128i,
            );
            acc = _mm_add_epi32(acc, _mm_madd_epi16(tc, tw));

            i += 8;
        }

        let sum2 = _mm_add_epi32(acc, _mm_shuffle_epi32::<0b01_00_11_10>(acc));
        let sum1 = _mm_add_epi32(sum2, _mm_shuffle_epi32::<0b10_11_00_01>(sum2));
        _mm_cvtsi128_si32(sum1)
    }
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod simd_neon {
    use std::arch::aarch64::*;

    use super::{HIDDEN_SIZE, OUTPUT_INPUT_SIZE, QA};

    #[inline]
    pub unsafe fn vec_add_inplace_neon(dst: &mut [i16; HIDDEN_SIZE], add: &[i16; HIDDEN_SIZE]) {
        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let d = vld1q_s16(dst.as_ptr().add(i));
            let a = vld1q_s16(add.as_ptr().add(i));
            vst1q_s16(dst.as_mut_ptr().add(i), vaddq_s16(d, a));
            i += 8;
        }
    }

    #[inline]
    pub unsafe fn vec_sub_add_neon(
        dst: &mut [i16; HIDDEN_SIZE],
        prev: &[i16; HIDDEN_SIZE],
        sub: &[i16; HIDDEN_SIZE],
        add: &[i16; HIDDEN_SIZE],
    ) {
        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let p = vld1q_s16(prev.as_ptr().add(i));
            let s = vld1q_s16(sub.as_ptr().add(i));
            let a = vld1q_s16(add.as_ptr().add(i));
            vst1q_s16(dst.as_mut_ptr().add(i), vaddq_s16(vsubq_s16(p, s), a));
            i += 8;
        }
    }

    #[inline]
    pub unsafe fn vec_sub_sub_add_neon(
        dst: &mut [i16; HIDDEN_SIZE],
        prev: &[i16; HIDDEN_SIZE],
        sub1: &[i16; HIDDEN_SIZE],
        sub2: &[i16; HIDDEN_SIZE],
        add: &[i16; HIDDEN_SIZE],
    ) {
        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let p = vld1q_s16(prev.as_ptr().add(i));
            let s1 = vld1q_s16(sub1.as_ptr().add(i));
            let s2 = vld1q_s16(sub2.as_ptr().add(i));
            let a = vld1q_s16(add.as_ptr().add(i));
            vst1q_s16(
                dst.as_mut_ptr().add(i),
                vaddq_s16(vsubq_s16(vsubq_s16(p, s1), s2), a),
            );
            i += 8;
        }
    }

    #[inline]
    pub unsafe fn crelu_dot_neon(
        us_acc: &[i16; HIDDEN_SIZE],
        them_acc: &[i16; HIDDEN_SIZE],
        out_weights: &[i16; OUTPUT_INPUT_SIZE],
    ) -> i32 {
        let zero = vdupq_n_s16(0);
        let qa = vdupq_n_s16(QA);
        let mut acc = vdupq_n_s32(0);

        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let u = vld1q_s16(us_acc.as_ptr().add(i));
            let uc = vminq_s16(vmaxq_s16(u, zero), qa);
            let uw = vld1q_s16(out_weights.as_ptr().add(i));
            acc = vmlal_s16(acc, vget_low_s16(uc), vget_low_s16(uw));
            acc = vmlal_s16(acc, vget_high_s16(uc), vget_high_s16(uw));

            let t = vld1q_s16(them_acc.as_ptr().add(i));
            let tc = vminq_s16(vmaxq_s16(t, zero), qa);
            let tw = vld1q_s16(out_weights.as_ptr().add(HIDDEN_SIZE + i));
            acc = vmlal_s16(acc, vget_low_s16(tc), vget_low_s16(tw));
            acc = vmlal_s16(acc, vget_high_s16(tc), vget_high_s16(tw));

            i += 8;
        }

        vaddvq_s32(acc)
    }
}

#[inline]
fn vec_add_inplace_fallback(dst: &mut [i16; HIDDEN_SIZE], add: &[i16; HIDDEN_SIZE]) {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        simd_x86::vec_add_inplace_sse2(dst, add)
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        simd_neon::vec_add_inplace_neon(dst, add)
    }
    #[cfg(not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        vec_add_inplace_scalar(dst, add)
    }
}

#[inline]
fn vec_sub_add_fallback(
    dst: &mut [i16; HIDDEN_SIZE],
    prev: &[i16; HIDDEN_SIZE],
    sub: &[i16; HIDDEN_SIZE],
    add: &[i16; HIDDEN_SIZE],
) {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        simd_x86::vec_sub_add_sse2(dst, prev, sub, add)
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        simd_neon::vec_sub_add_neon(dst, prev, sub, add)
    }
    #[cfg(not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        vec_sub_add_scalar(dst, prev, sub, add)
    }
}

#[inline]
fn vec_sub_sub_add_fallback(
    dst: &mut [i16; HIDDEN_SIZE],
    prev: &[i16; HIDDEN_SIZE],
    sub1: &[i16; HIDDEN_SIZE],
    sub2: &[i16; HIDDEN_SIZE],
    add: &[i16; HIDDEN_SIZE],
) {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        simd_x86::vec_sub_sub_add_sse2(dst, prev, sub1, sub2, add)
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        simd_neon::vec_sub_sub_add_neon(dst, prev, sub1, sub2, add)
    }
    #[cfg(not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        vec_sub_sub_add_scalar(dst, prev, sub1, sub2, add)
    }
}

#[inline]
fn crelu_dot(
    us_acc: &[i16; HIDDEN_SIZE],
    them_acc: &[i16; HIDDEN_SIZE],
    out_weights: &[i16; OUTPUT_INPUT_SIZE],
) -> i32 {
    #[cfg(target_arch = "x86_64")]
    {
        #[cfg(target_feature = "avx2")]
        unsafe {
            return simd_x86::crelu_dot_avx2(us_acc, them_acc, out_weights);
        }
        #[cfg(not(target_feature = "avx2"))]
        {
            if std::arch::is_x86_feature_detected!("avx2") {
                unsafe { simd_x86::crelu_dot_avx2(us_acc, them_acc, out_weights) }
            } else {
                unsafe { simd_x86::crelu_dot_sse2(us_acc, them_acc, out_weights) }
            }
        }
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        simd_neon::crelu_dot_neon(us_acc, them_acc, out_weights)
    }
    #[cfg(not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        crelu_dot_scalar(us_acc, them_acc, out_weights)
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
    #[cfg(target_arch = "x86_64")]
    {
        #[cfg(target_feature = "avx2")]
        unsafe {
            return simd_x86::evaluate_pos_avx2(net, pos);
        }
        #[cfg(not(target_feature = "avx2"))]
        if std::arch::is_x86_feature_detected!("avx2") {
            unsafe {
                return simd_x86::evaluate_pos_avx2(net, pos);
            }
        }
    }
    Accumulator::refresh_fallback(net, pos).evaluate(net, pos.side_to_move())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern_array(seed: i16) -> [i16; HIDDEN_SIZE] {
        let edges = [
            i16::MIN,
            i16::MAX,
            -1,
            0,
            1,
            QA - 1,
            QA,
            QA + 1,
            -128,
            127,
            -5000,
            5000,
        ];
        let mut out = [0i16; HIDDEN_SIZE];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = if i < edges.len() {
                edges[i]
            } else {
                ((i as i32 * 97 + seed as i32 * 31) % 600 - 300) as i16
            };
        }
        out
    }

    #[test]
    fn simd_kernels_match_scalar_bit_exact() {
        let prev = pattern_array(1);
        let sub1 = pattern_array(2);
        let sub2 = pattern_array(3);
        let add = pattern_array(4);

        let mut out_w = [0i16; OUTPUT_INPUT_SIZE];
        for (i, w) in out_w.iter_mut().enumerate() {
            *w = ((i as i32 * 131 - 5000) % 20_000 - 10_000) as i16;
        }
        out_w[0] = i16::MIN;
        out_w[1] = i16::MAX;
        out_w[HIDDEN_SIZE] = i16::MAX;
        out_w[HIDDEN_SIZE + 1] = i16::MIN;

        // Dispatched kernels vs scalar.
        let mut d_add_ref = prev;
        let mut d_add_got = prev;
        vec_add_inplace_scalar(&mut d_add_ref, &add);
        vec_add_inplace_fallback(&mut d_add_got, &add);
        assert_eq!(d_add_got, d_add_ref);

        let mut d_sa_ref = [0i16; HIDDEN_SIZE];
        let mut d_sa_got = [0i16; HIDDEN_SIZE];
        vec_sub_add_scalar(&mut d_sa_ref, &prev, &sub1, &add);
        vec_sub_add_fallback(&mut d_sa_got, &prev, &sub1, &add);
        assert_eq!(d_sa_got, d_sa_ref);

        let mut d_ssa_ref = [0i16; HIDDEN_SIZE];
        let mut d_ssa_got = [0i16; HIDDEN_SIZE];
        vec_sub_sub_add_scalar(&mut d_ssa_ref, &prev, &sub1, &sub2, &add);
        vec_sub_sub_add_fallback(&mut d_ssa_got, &prev, &sub1, &sub2, &add);
        assert_eq!(d_ssa_got, d_ssa_ref);

        let dot_ref = crelu_dot_scalar(&prev, &sub1, &out_w);
        assert_eq!(crelu_dot(&prev, &sub1, &out_w), dot_ref);

        // Explicitly verify both SSE2 and AVX2 on x86_64.
        #[cfg(target_arch = "x86_64")]
        {
            let mut s_add = prev;
            let mut s_sa = [0i16; HIDDEN_SIZE];
            let mut s_ssa = [0i16; HIDDEN_SIZE];
            unsafe {
                simd_x86::vec_add_inplace_sse2(&mut s_add, &add);
                simd_x86::vec_sub_add_sse2(&mut s_sa, &prev, &sub1, &add);
                simd_x86::vec_sub_sub_add_sse2(&mut s_ssa, &prev, &sub1, &sub2, &add);
                assert_eq!(simd_x86::crelu_dot_sse2(&prev, &sub1, &out_w), dot_ref);
            }
            assert_eq!(s_add, d_add_ref);
            assert_eq!(s_sa, d_sa_ref);
            assert_eq!(s_ssa, d_ssa_ref);

            if std::arch::is_x86_feature_detected!("avx2") {
                let mut a_add = prev;
                let mut a_sa = [0i16; HIDDEN_SIZE];
                let mut a_ssa = [0i16; HIDDEN_SIZE];
                unsafe {
                    simd_x86::vec_add_inplace_avx2(&mut a_add, &add);
                    simd_x86::vec_sub_add_avx2(&mut a_sa, &prev, &sub1, &add);
                    simd_x86::vec_sub_sub_add_avx2(&mut a_ssa, &prev, &sub1, &sub2, &add);
                    assert_eq!(simd_x86::crelu_dot_avx2(&prev, &sub1, &out_w), dot_ref);
                }
                assert_eq!(a_add, d_add_ref);
                assert_eq!(a_sa, d_sa_ref);
                assert_eq!(a_ssa, d_ssa_ref);
            }
        }

        // Verify parity against scalar across default_net() on real positions.
        let net = default_net();
        for fen in [
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1",
            "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
            "r2qk2r/pp1n1ppp/2p1pn2/3p4/2PP4/2N2N2/PP2PPPP/R1BKQ2R w - - 0 1",
            "3n4/1PP1P1Pk/8/8/8/8/1p1p1p2/K2N4 w - - 0 1",
            "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
        ] {
            let pos = Position::from_fen(fen).unwrap();
            let acc = Accumulator::refresh(net, &pos);
            let (us_acc, them_acc) = match pos.side_to_move() {
                Color::White => (&acc.white, &acc.black),
                Color::Black => (&acc.black, &acc.white),
            };
            assert_eq!(
                crelu_dot(us_acc, them_acc, &net.out_weights),
                crelu_dot_scalar(us_acc, them_acc, &net.out_weights),
                "crelu_dot mismatch on {fen}"
            );
            #[cfg(target_arch = "x86_64")]
            if std::arch::is_x86_feature_detected!("avx2") {
                let fallback_acc = Accumulator::refresh_fallback(net, &pos);
                let fallback_eval = fallback_acc.evaluate(net, pos.side_to_move());
                unsafe {
                    assert_eq!(
                        simd_x86::refresh_avx2(net, &pos),
                        fallback_acc,
                        "refresh_avx2 mismatch on {fen}"
                    );
                    assert_eq!(
                        simd_x86::evaluate_pos_avx2(net, &pos),
                        fallback_eval,
                        "evaluate_pos_avx2 mismatch on {fen}"
                    );
                }
            }
        }
    }
}
