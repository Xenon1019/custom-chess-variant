#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use crate::board::Position;
use crate::moves::Move;
use crate::search::MATE_THRESHOLD;
use crate::types::{Color, Piece, Square};

pub const DEFAULT_EVAL_FILE: &str = "assets/vanguard.nnue";

pub const INPUT_SIZE: usize = 768;
pub const HIDDEN_SIZE: usize = 128;
pub const OUTPUT_INPUT_SIZE: usize = HIDDEN_SIZE * 2;
pub const OUTPUT_BUCKETS: usize = 8;
pub const QA: i16 = 128;
pub const QB: i16 = 64;
pub const SCALE: i16 = 400;
/// Maximum allowed magnitude for quantized output weights (`i16`).
pub const OUT_WEIGHT_MAX: i16 = 1024;

const _: () = assert!(HIDDEN_SIZE.is_multiple_of(16));
const _: () = assert!(HIDDEN_SIZE == 128);

const MAGIC: &[u8; 4] = b"VGNN";
const VERSION: u32 = 2;
const HEADER_LEN: usize = 4 + 4 + 2 + 2 + 2 + 2 + 2 + 2; // 20 bytes
const WEIGHTS_I16_COUNT: usize =
    INPUT_SIZE * HIDDEN_SIZE + HIDDEN_SIZE + OUTPUT_BUCKETS * OUTPUT_INPUT_SIZE + OUTPUT_BUCKETS;
pub const EXPECTED_FILE_LEN: usize = HEADER_LEN + WEIGHTS_I16_COUNT * 2;

/// Maps total piece count (`2..=32`) to a material-phase output bucket in `0..OUTPUT_BUCKETS`.
#[inline]
pub const fn output_bucket(piece_count: u32) -> usize {
    let b = (piece_count.saturating_sub(2) / 4) as usize;
    if b >= OUTPUT_BUCKETS {
        OUTPUT_BUCKETS - 1
    } else {
        b
    }
}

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
    pub out_weights: [[i16; OUTPUT_INPUT_SIZE]; OUTPUT_BUCKETS],
    pub out_bias: [i16; OUTPUT_BUCKETS],
}

impl NnueNet {
    pub fn zeroed() -> Self {
        Self {
            feat_weights: boxed_feat_weights(),
            feat_bias: [0i16; HIDDEN_SIZE],
            out_weights: [[0i16; OUTPUT_INPUT_SIZE]; OUTPUT_BUCKETS],
            out_bias: [0i16; OUTPUT_BUCKETS],
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let path_ref = path.as_ref();
        let bytes = std::fs::read(path_ref)
            .map_err(|e| format!("failed to read '{}': {e}", path_ref.display()))?;
        Self::from_bytes(&bytes)
            .map_err(|e| format!("invalid NNUE '{}': {e}", path_ref.display()))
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
        let output_buckets = read_u16(bytes, 12) as usize;
        let qa = read_i16(bytes, 14);
        let qb = read_i16(bytes, 16);
        let scale = read_i16(bytes, 18);

        if version != VERSION
            || input_size != INPUT_SIZE
            || hidden_size != HIDDEN_SIZE
            || output_buckets != OUTPUT_BUCKETS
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
        let mut out_weights = [[0i16; OUTPUT_INPUT_SIZE]; OUTPUT_BUCKETS];
        for bucket in &mut out_weights {
            for w in bucket.iter_mut() {
                let val = read_i16(bytes, offset);
                if !(-OUT_WEIGHT_MAX..=OUT_WEIGHT_MAX).contains(&val) {
                    return Err("NNUE output weight out of safe range");
                }
                *w = val;
                offset += 2;
            }
        }
        let mut out_bias = [0i16; OUTPUT_BUCKETS];
        for b in &mut out_bias {
            *b = read_i16(bytes, offset);
            offset += 2;
        }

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
        out.extend_from_slice(&(OUTPUT_BUCKETS as u16).to_le_bytes());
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
        for bucket in &self.out_weights {
            for &w in bucket {
                out.extend_from_slice(&w.to_le_bytes());
            }
        }
        for &b in &self.out_bias {
            out.extend_from_slice(&b.to_le_bytes());
        }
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

#[inline]
fn scale_output(dot: i64, out_bias: i16) -> i32 {
    let qa2 = QA as i64 * QA as i64;
    let total = dot + out_bias as i64 * qa2;
    let raw = ((total * SCALE as i64) / (qa2 * QB as i64)) as i32;
    raw.clamp(-MATE_THRESHOLD + 1, MATE_THRESHOLD - 1)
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
    pub fn evaluate(&self, net: &NnueNet, side_to_move: Color, piece_count: u32) -> i32 {
        let (us_acc, them_acc) = match side_to_move {
            Color::White => (&self.white, &self.black),
            Color::Black => (&self.black, &self.white),
        };
        let bucket = output_bucket(piece_count);
        let dot = screlu_dot(us_acc, them_acc, &net.out_weights[bucket]);
        scale_output(dot, net.out_bias[bucket])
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
fn screlu_dot_scalar(
    us_acc: &[i16; HIDDEN_SIZE],
    them_acc: &[i16; HIDDEN_SIZE],
    out_weights: &[i16; OUTPUT_INPUT_SIZE],
) -> i64 {
    let mut sum = 0i64;
    for i in 0..HIDDEN_SIZE {
        let u = us_acc[i].clamp(0, QA) as i64;
        let t = them_acc[i].clamp(0, QA) as i64;
        sum += (u * u) * out_weights[i] as i64;
        sum += (t * t) * out_weights[HIDDEN_SIZE + i] as i64;
    }
    sum
}

#[cfg(target_arch = "x86_64")]
mod simd_x86 {
    use std::arch::x86_64::*;

    use super::{
        feature_index, output_bucket, scale_output, Accumulator, NnueNet, HIDDEN_SIZE,
        OUTPUT_INPUT_SIZE, QA,
    };
    use crate::board::Position;
    use crate::types::{Color, Piece};

    #[inline]
    #[target_feature(enable = "avx2")]
    unsafe fn hsum_epi32_to_i64(acc: __m256i) -> i64 {
        let mut lanes = [0i32; 8];
        _mm256_storeu_si256(lanes.as_mut_ptr() as *mut __m256i, acc);
        lanes[0] as i64
            + lanes[1] as i64
            + lanes[2] as i64
            + lanes[3] as i64
            + lanes[4] as i64
            + lanes[5] as i64
            + lanes[6] as i64
            + lanes[7] as i64
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    unsafe fn collect_perspective_feats(pos: &Position, perspective: Color) -> ([u16; 32], usize) {
        let mut feats = [0u16; 32];
        let mut len = 0usize;
        for color in Color::ALL {
            for piece in Piece::ALL {
                for sq in pos.color_piece_occupancy(color, piece) {
                    if len < 32 {
                        feats[len] = feature_index(perspective, color, piece, sq) as u16;
                        len += 1;
                    }
                }
            }
        }
        (feats, len)
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    unsafe fn accumulate_perspective_regs(
        net: &NnueNet,
        feats: &[u16],
    ) -> [__m256i; 8] {
        let bp = net.feat_bias.as_ptr();
        let mut r = [
            _mm256_loadu_si256(bp as *const __m256i),
            _mm256_loadu_si256(bp.add(16) as *const __m256i),
            _mm256_loadu_si256(bp.add(32) as *const __m256i),
            _mm256_loadu_si256(bp.add(48) as *const __m256i),
            _mm256_loadu_si256(bp.add(64) as *const __m256i),
            _mm256_loadu_si256(bp.add(80) as *const __m256i),
            _mm256_loadu_si256(bp.add(96) as *const __m256i),
            _mm256_loadu_si256(bp.add(112) as *const __m256i),
        ];

        for &fi in feats {
            let wp = net.feat_weights[fi as usize].as_ptr();
            r[0] = _mm256_add_epi16(r[0], _mm256_loadu_si256(wp as *const __m256i));
            r[1] = _mm256_add_epi16(r[1], _mm256_loadu_si256(wp.add(16) as *const __m256i));
            r[2] = _mm256_add_epi16(r[2], _mm256_loadu_si256(wp.add(32) as *const __m256i));
            r[3] = _mm256_add_epi16(r[3], _mm256_loadu_si256(wp.add(48) as *const __m256i));
            r[4] = _mm256_add_epi16(r[4], _mm256_loadu_si256(wp.add(64) as *const __m256i));
            r[5] = _mm256_add_epi16(r[5], _mm256_loadu_si256(wp.add(80) as *const __m256i));
            r[6] = _mm256_add_epi16(r[6], _mm256_loadu_si256(wp.add(96) as *const __m256i));
            r[7] = _mm256_add_epi16(r[7], _mm256_loadu_si256(wp.add(112) as *const __m256i));
        }
        r
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    unsafe fn screlu_accum_half_regs(
        acc: &mut __m256i,
        r: &[__m256i; 8],
        ow_ptr: *const i16,
    ) {
        let zero = _mm256_setzero_si256();
        let qa = _mm256_set1_epi16(QA);
        for (k, &v) in r.iter().enumerate() {
            let c = _mm256_min_epi16(_mm256_max_epi16(v, zero), qa);
            let sq = _mm256_mullo_epi16(c, c);
            let w = _mm256_loadu_si256(ow_ptr.add(k * 16) as *const __m256i);
            *acc = _mm256_add_epi32(*acc, _mm256_madd_epi16(sq, w));
        }
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn refresh_avx2(net: &NnueNet, pos: &Position) -> Accumulator {
        let (wf, wlen) = collect_perspective_feats(pos, Color::White);
        let (bf, blen) = collect_perspective_feats(pos, Color::Black);

        let mut acc = Accumulator::default();
        let w = accumulate_perspective_regs(net, &wf[..wlen]);
        let wp = acc.white.as_mut_ptr();
        for (k, &reg) in w.iter().enumerate() {
            _mm256_storeu_si256(wp.add(k * 16) as *mut __m256i, reg);
        }

        let b = accumulate_perspective_regs(net, &bf[..blen]);
        let bp = acc.black.as_mut_ptr();
        for (k, &reg) in b.iter().enumerate() {
            _mm256_storeu_si256(bp.add(k * 16) as *mut __m256i, reg);
        }
        acc
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn evaluate_pos_avx2(net: &NnueNet, pos: &Position) -> i32 {
        let stm = pos.side_to_move();
        let bucket = output_bucket(pos.occupancy().count());
        let ow_ptr = net.out_weights[bucket].as_ptr();

        let (us_feats, us_len) = collect_perspective_feats(pos, stm);
        let (them_feats, them_len) = collect_perspective_feats(pos, stm.opposite());

        let mut acc = _mm256_setzero_si256();
        let us_regs = accumulate_perspective_regs(net, &us_feats[..us_len]);
        screlu_accum_half_regs(&mut acc, &us_regs, ow_ptr);

        let them_regs = accumulate_perspective_regs(net, &them_feats[..them_len]);
        screlu_accum_half_regs(&mut acc, &them_regs, ow_ptr.add(HIDDEN_SIZE));

        scale_output(hsum_epi32_to_i64(acc), net.out_bias[bucket])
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
    pub unsafe fn screlu_dot_avx2(
        us_acc: &[i16; HIDDEN_SIZE],
        them_acc: &[i16; HIDDEN_SIZE],
        out_weights: &[i16; OUTPUT_INPUT_SIZE],
    ) -> i64 {
        let zero = _mm256_setzero_si256();
        let qa = _mm256_set1_epi16(QA);
        let mut acc = _mm256_setzero_si256();

        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let u = _mm256_loadu_si256(us_acc.as_ptr().add(i) as *const __m256i);
            let uc = _mm256_min_epi16(_mm256_max_epi16(u, zero), qa);
            let usq = _mm256_mullo_epi16(uc, uc);
            let uw = _mm256_loadu_si256(out_weights.as_ptr().add(i) as *const __m256i);
            acc = _mm256_add_epi32(acc, _mm256_madd_epi16(usq, uw));

            let t = _mm256_loadu_si256(them_acc.as_ptr().add(i) as *const __m256i);
            let tc = _mm256_min_epi16(_mm256_max_epi16(t, zero), qa);
            let tsq = _mm256_mullo_epi16(tc, tc);
            let tw = _mm256_loadu_si256(
                out_weights.as_ptr().add(HIDDEN_SIZE + i) as *const __m256i,
            );
            acc = _mm256_add_epi32(acc, _mm256_madd_epi16(tsq, tw));

            i += 16;
        }

        hsum_epi32_to_i64(acc)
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
    pub unsafe fn screlu_dot_sse2(
        us_acc: &[i16; HIDDEN_SIZE],
        them_acc: &[i16; HIDDEN_SIZE],
        out_weights: &[i16; OUTPUT_INPUT_SIZE],
    ) -> i64 {
        let zero = _mm_setzero_si128();
        let qa = _mm_set1_epi16(QA);
        let mut acc = _mm_setzero_si128();

        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let u = _mm_loadu_si128(us_acc.as_ptr().add(i) as *const __m128i);
            let uc = _mm_min_epi16(_mm_max_epi16(u, zero), qa);
            let usq = _mm_mullo_epi16(uc, uc);
            let uw = _mm_loadu_si128(out_weights.as_ptr().add(i) as *const __m128i);
            acc = _mm_add_epi32(acc, _mm_madd_epi16(usq, uw));

            let t = _mm_loadu_si128(them_acc.as_ptr().add(i) as *const __m128i);
            let tc = _mm_min_epi16(_mm_max_epi16(t, zero), qa);
            let tsq = _mm_mullo_epi16(tc, tc);
            let tw = _mm_loadu_si128(
                out_weights.as_ptr().add(HIDDEN_SIZE + i) as *const __m128i,
            );
            acc = _mm_add_epi32(acc, _mm_madd_epi16(tsq, tw));

            i += 8;
        }

        let mut lanes = [0i32; 4];
        _mm_storeu_si128(lanes.as_mut_ptr() as *mut __m128i, acc);
        lanes[0] as i64 + lanes[1] as i64 + lanes[2] as i64 + lanes[3] as i64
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
    pub unsafe fn screlu_dot_neon(
        us_acc: &[i16; HIDDEN_SIZE],
        them_acc: &[i16; HIDDEN_SIZE],
        out_weights: &[i16; OUTPUT_INPUT_SIZE],
    ) -> i64 {
        let zero = vdupq_n_s16(0);
        let qa = vdupq_n_s16(QA);
        let mut acc = vdupq_n_s32(0);

        let mut i = 0usize;
        while i < HIDDEN_SIZE {
            let u = vld1q_s16(us_acc.as_ptr().add(i));
            let uc = vminq_s16(vmaxq_s16(u, zero), qa);
            let usq = vmulq_s16(uc, uc);
            let uw = vld1q_s16(out_weights.as_ptr().add(i));
            acc = vmlal_s16(acc, vget_low_s16(usq), vget_low_s16(uw));
            acc = vmlal_s16(acc, vget_high_s16(usq), vget_high_s16(uw));

            let t = vld1q_s16(them_acc.as_ptr().add(i));
            let tc = vminq_s16(vmaxq_s16(t, zero), qa);
            let tsq = vmulq_s16(tc, tc);
            let tw = vld1q_s16(out_weights.as_ptr().add(HIDDEN_SIZE + i));
            acc = vmlal_s16(acc, vget_low_s16(tsq), vget_low_s16(tw));
            acc = vmlal_s16(acc, vget_high_s16(tsq), vget_high_s16(tw));

            i += 8;
        }

        vgetq_lane_s32::<0>(acc) as i64
            + vgetq_lane_s32::<1>(acc) as i64
            + vgetq_lane_s32::<2>(acc) as i64
            + vgetq_lane_s32::<3>(acc) as i64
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
fn screlu_dot(
    us_acc: &[i16; HIDDEN_SIZE],
    them_acc: &[i16; HIDDEN_SIZE],
    out_weights: &[i16; OUTPUT_INPUT_SIZE],
) -> i64 {
    #[cfg(target_arch = "x86_64")]
    {
        #[cfg(target_feature = "avx2")]
        unsafe {
            return simd_x86::screlu_dot_avx2(us_acc, them_acc, out_weights);
        }
        #[cfg(not(target_feature = "avx2"))]
        {
            if std::arch::is_x86_feature_detected!("avx2") {
                unsafe { simd_x86::screlu_dot_avx2(us_acc, them_acc, out_weights) }
            } else {
                unsafe { simd_x86::screlu_dot_sse2(us_acc, them_acc, out_weights) }
            }
        }
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        simd_neon::screlu_dot_neon(us_acc, them_acc, out_weights)
    }
    #[cfg(not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        screlu_dot_scalar(us_acc, them_acc, out_weights)
    }
}

static DEFAULT_NET_BYTES: &[u8] = include_bytes!("../assets/vanguard.nnue");
static DEFAULT_NET: OnceLock<Arc<NnueNet>> = OnceLock::new();

#[inline]
fn embedded_net() -> NnueNet {
    NnueNet::from_bytes(DEFAULT_NET_BYTES).expect("embedded assets/vanguard.nnue must be valid")
}

/// Loads the default NNUE network from disk if present at a standard location.
/// Returns `Ok(None)` when no default file exists on disk.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_default_net_from_disk() -> Result<Option<Arc<NnueNet>>, String> {
    let mut candidates: Vec<PathBuf> = vec![PathBuf::from(DEFAULT_EVAL_FILE)];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(DEFAULT_EVAL_FILE));
        }
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join(DEFAULT_EVAL_FILE));

    for path in candidates {
        if path.is_file() {
            return NnueNet::from_file(&path).map(|net| Some(Arc::new(net)));
        }
    }
    Ok(None)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_default_net() -> Arc<NnueNet> {
    match load_default_net_from_disk() {
        Ok(Some(net)) => net,
        Ok(None) => Arc::new(embedded_net()),
        Err(err) => {
            eprintln!("warning: {err}; falling back to embedded NNUE");
            Arc::new(embedded_net())
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn load_default_net() -> Arc<NnueNet> {
    Arc::new(embedded_net())
}

#[inline]
pub fn default_net() -> &'static NnueNet {
    DEFAULT_NET.get_or_init(load_default_net).as_ref()
}

#[inline]
pub fn default_net_arc() -> Arc<NnueNet> {
    Arc::clone(DEFAULT_NET.get_or_init(load_default_net))
}

/// Evaluates `pos` from scratch using the provided NNUE network.
#[inline]
pub fn evaluate_with_net(net: &NnueNet, pos: &Position) -> i32 {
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
    Accumulator::refresh_fallback(net, pos).evaluate(
        net,
        pos.side_to_move(),
        pos.occupancy().count(),
    )
}

/// Evaluates `pos` from scratch using the default NNUE network.
#[inline]
pub fn evaluate(pos: &Position) -> i32 {
    evaluate_with_net(default_net(), pos)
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
    fn output_bucket_bounds() {
        assert_eq!(output_bucket(0), 0);
        assert_eq!(output_bucket(2), 0);
        assert_eq!(output_bucket(5), 0);
        assert_eq!(output_bucket(6), 1);
        assert_eq!(output_bucket(29), 6);
        assert_eq!(output_bucket(30), 7);
        assert_eq!(output_bucket(32), 7);
        assert_eq!(output_bucket(64), 7);
    }

    #[test]
    fn from_bytes_rejects_out_of_range_output_weights() {
        let mut net = NnueNet::zeroed();
        net.out_weights[0][0] = OUT_WEIGHT_MAX;
        assert!(NnueNet::from_bytes(&net.to_bytes()).is_ok());

        net.out_weights[0][0] = OUT_WEIGHT_MAX + 1;
        assert!(NnueNet::from_bytes(&net.to_bytes()).is_err());

        net.out_weights[0][0] = -(OUT_WEIGHT_MAX + 1);
        assert!(NnueNet::from_bytes(&net.to_bytes()).is_err());
    }

    #[test]
    fn simd_kernels_match_scalar_bit_exact() {
        let prev = pattern_array(1);
        let sub1 = pattern_array(2);
        let sub2 = pattern_array(3);
        let add = pattern_array(4);

        let mut out_w = [0i16; OUTPUT_INPUT_SIZE];
        for (i, w) in out_w.iter_mut().enumerate() {
            let v = ((i as i32 * 131 - 500) % (OUT_WEIGHT_MAX as i32 * 2 + 1)) - OUT_WEIGHT_MAX as i32;
            *w = v as i16;
        }
        out_w[0] = -OUT_WEIGHT_MAX;
        out_w[1] = OUT_WEIGHT_MAX;
        out_w[HIDDEN_SIZE] = OUT_WEIGHT_MAX;
        out_w[HIDDEN_SIZE + 1] = -OUT_WEIGHT_MAX;

        // Dispatched/fallback kernels vs scalar.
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

        let dot_ref = screlu_dot_scalar(&prev, &sub1, &out_w);
        assert_eq!(screlu_dot(&prev, &sub1, &out_w), dot_ref);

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
                assert_eq!(simd_x86::screlu_dot_sse2(&prev, &sub1, &out_w), dot_ref);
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
                    assert_eq!(simd_x86::screlu_dot_avx2(&prev, &sub1, &out_w), dot_ref);
                }
                assert_eq!(a_add, d_add_ref);
                assert_eq!(a_sa, d_sa_ref);
                assert_eq!(a_ssa, d_ssa_ref);
            }
        }

        // Verify parity against scalar across a populated synthetic net on real positions.
        let mut net = NnueNet::zeroed();
        for (fi, row) in net.feat_weights.iter_mut().enumerate() {
            for (j, w) in row.iter_mut().enumerate() {
                *w = ((fi * 17 + j * 31) % 41) as i16 - 20;
            }
        }
        for (j, b) in net.feat_bias.iter_mut().enumerate() {
            *b = (j % 19) as i16 - 9;
        }
        for (b, bucket) in net.out_weights.iter_mut().enumerate() {
            for (j, w) in bucket.iter_mut().enumerate() {
                *w = ((b * 13 + j * 7) % 101) as i16 - 50;
            }
            net.out_bias[b] = (b as i16) * 3 - 10;
        }

        for fen in [
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1",
            "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
            "r2qk2r/pp1n1ppp/2p1pn2/3p4/2PP4/2N2N2/PP2PPPP/R1BKQ2R w - - 0 1",
            "3n4/1PP1P1Pk/8/8/8/8/1p1p1p2/K2N4 w - - 0 1",
            "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
        ] {
            let pos = Position::from_fen(fen).unwrap();
            let piece_count = pos.occupancy().count();
            let bucket = output_bucket(piece_count);
            let acc = Accumulator::refresh_fallback(&net, &pos);
            let (us_acc, them_acc) = match pos.side_to_move() {
                Color::White => (&acc.white, &acc.black),
                Color::Black => (&acc.black, &acc.white),
            };
            assert_eq!(
                screlu_dot(us_acc, them_acc, &net.out_weights[bucket]),
                screlu_dot_scalar(us_acc, them_acc, &net.out_weights[bucket]),
                "screlu_dot mismatch on {fen}"
            );
            #[cfg(target_arch = "x86_64")]
            if std::arch::is_x86_feature_detected!("avx2") {
                let fallback_eval = acc.evaluate(&net, pos.side_to_move(), piece_count);
                unsafe {
                    assert_eq!(
                        simd_x86::refresh_avx2(&net, &pos),
                        acc,
                        "refresh_avx2 mismatch on {fen}"
                    );
                    assert_eq!(
                        simd_x86::evaluate_pos_avx2(&net, &pos),
                        fallback_eval,
                        "evaluate_pos_avx2 mismatch on {fen}"
                    );
                }
            }
        }
    }
}
