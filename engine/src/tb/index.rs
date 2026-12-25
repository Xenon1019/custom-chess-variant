use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, OnceLock, RwLock};

use crate::board::Position;
use crate::types::{Color, Piece, Square};
use crate::zobrist;

/// Maximum supported total men (including both Kings).
pub const MAX_TB_MEN: u32 = 5;

const NON_PAWN_SPECS: [(Color, Piece); 8] = [
    (Color::White, Piece::Queen),
    (Color::White, Piece::Rook),
    (Color::White, Piece::Bishop),
    (Color::White, Piece::Knight),
    (Color::Black, Piece::Queen),
    (Color::Black, Piece::Rook),
    (Color::Black, Piece::Bishop),
    (Color::Black, Piece::Knight),
];

/// Canonical material signature for 3..=5-men endgames (excluding the two Kings).
/// Layout: `[WQ, WR, WB, WN, WP, BQ, BR, BB, BN, BP]`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialKey {
    pub counts: [u8; 10],
}

impl MaterialKey {
    /// Builds a canonical `MaterialKey` from White and Black non-king piece counts `[Q, R, B, N, P]`.
    /// Returns `(key, color_flipped)` where `color_flipped` is true when Black's side was promoted to White.
    pub fn from_side_counts(w: [u8; 5], b: [u8; 5]) -> Option<(Self, bool)> {
        let w_sum: u8 = w.iter().sum();
        let b_sum: u8 = b.iter().sum();
        let total = w_sum.checked_add(b_sum)?;
        if total == 0 || total as u32 + 2 > MAX_TB_MEN {
            return None;
        }
        let flip = (b_sum, b) > (w_sum, w);
        let (cw, cb) = if flip { (b, w) } else { (w, b) };
        Some((
            Self {
                counts: [
                    cw[0], cw[1], cw[2], cw[3], cw[4], cb[0], cb[1], cb[2], cb[3], cb[4],
                ],
            },
            flip,
        ))
    }

    /// Reconstructs a `MaterialKey` from raw `[u8; 10]` header counts after validating canonical order.
    pub fn from_raw_counts(counts: [u8; 10]) -> Option<Self> {
        let w = [counts[0], counts[1], counts[2], counts[3], counts[4]];
        let b = [counts[5], counts[6], counts[7], counts[8], counts[9]];
        let (key, flipped) = Self::from_side_counts(w, b)?;
        if flipped {
            None
        } else {
            Some(key)
        }
    }

    #[inline]
    pub const fn white_counts(&self) -> [u8; 5] {
        [
            self.counts[0],
            self.counts[1],
            self.counts[2],
            self.counts[3],
            self.counts[4],
        ]
    }

    #[inline]
    pub const fn black_counts(&self) -> [u8; 5] {
        [
            self.counts[5],
            self.counts[6],
            self.counts[7],
            self.counts[8],
            self.counts[9],
        ]
    }

    #[inline]
    pub const fn non_king_count(&self) -> u32 {
        (self.counts[0]
            + self.counts[1]
            + self.counts[2]
            + self.counts[3]
            + self.counts[4]
            + self.counts[5]
            + self.counts[6]
            + self.counts[7]
            + self.counts[8]
            + self.counts[9]) as u32
    }

    #[inline]
    pub const fn men(&self) -> u32 {
        self.non_king_count() + 2
    }

    #[inline]
    pub const fn white_pawns(&self) -> u8 {
        self.counts[4]
    }

    #[inline]
    pub const fn black_pawns(&self) -> u8 {
        self.counts[9]
    }

    #[inline]
    pub const fn total_pawns(&self) -> u8 {
        self.counts[4] + self.counts[9]
    }

    #[inline]
    pub const fn has_pawns(&self) -> bool {
        self.total_pawns() > 0
    }

    #[inline]
    pub const fn is_symmetric(&self) -> bool {
        self.counts[0] == self.counts[5]
            && self.counts[1] == self.counts[6]
            && self.counts[2] == self.counts[7]
            && self.counts[3] == self.counts[8]
            && self.counts[4] == self.counts[9]
    }

    /// Canonical filename stem (e.g. `KQvK`, `KQRvKP`, `KPPvKP`).
    pub fn canonical_name(&self) -> String {
        const LETTERS: [char; 5] = ['Q', 'R', 'B', 'N', 'P'];
        let mut s = String::with_capacity(8);
        s.push('K');
        for (i, &ch) in LETTERS.iter().enumerate() {
            for _ in 0..self.counts[i] {
                s.push(ch);
            }
        }
        s.push('v');
        s.push('K');
        for (i, &ch) in LETTERS.iter().enumerate() {
            for _ in 0..self.counts[5 + i] {
                s.push(ch);
            }
        }
        s
    }

    /// Parses a material table name such as `KQRvKP` (canonicalizes either orientation).
    pub fn from_name(name: &str) -> Option<Self> {
        let (lhs, rhs) = name.split_once('v')?;
        let w = parse_side_spec(lhs)?;
        let b = parse_side_spec(rhs)?;
        let (key, _) = Self::from_side_counts(w, b)?;
        Some(key)
    }

    /// Extracts the canonical `MaterialKey` and whether the position must be color-flipped.
    /// When material is symmetric and Black is to move, color-flip is requested so `stm` is folded to White.
    pub fn from_position(pos: &Position) -> Option<(Self, bool)> {
        let total = pos.occupancy().count();
        if !(3..=MAX_TB_MEN).contains(&total) {
            return None;
        }
        if pos.color_piece_occupancy(Color::White, Piece::King).count() != 1
            || pos.color_piece_occupancy(Color::Black, Piece::King).count() != 1
        {
            return None;
        }
        let w = [
            pos.color_piece_occupancy(Color::White, Piece::Queen).count() as u8,
            pos.color_piece_occupancy(Color::White, Piece::Rook).count() as u8,
            pos.color_piece_occupancy(Color::White, Piece::Bishop).count() as u8,
            pos.color_piece_occupancy(Color::White, Piece::Knight).count() as u8,
            pos.color_piece_occupancy(Color::White, Piece::Pawn).count() as u8,
        ];
        let b = [
            pos.color_piece_occupancy(Color::Black, Piece::Queen).count() as u8,
            pos.color_piece_occupancy(Color::Black, Piece::Rook).count() as u8,
            pos.color_piece_occupancy(Color::Black, Piece::Bishop).count() as u8,
            pos.color_piece_occupancy(Color::Black, Piece::Knight).count() as u8,
            pos.color_piece_occupancy(Color::Black, Piece::Pawn).count() as u8,
        ];
        let (key, mut flip) = Self::from_side_counts(w, b)?;
        if key.is_symmetric() && pos.side_to_move() == Color::Black {
            flip = true;
        }
        Some((key, flip))
    }
}

impl fmt::Display for MaterialKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical_name())
    }
}

fn parse_side_spec(s: &str) -> Option<[u8; 5]> {
    let mut chars = s.chars();
    if chars.next()? != 'K' {
        return None;
    }
    let mut counts = [0u8; 5];
    for ch in chars {
        match ch {
            'Q' => counts[0] += 1,
            'R' => counts[1] += 1,
            'B' => counts[2] += 1,
            'N' => counts[3] += 1,
            'P' => counts[4] += 1,
            _ => return None,
        }
    }
    Some(counts)
}

// ============================================================================
// Symmetry & King-Pair Tables
// ============================================================================

#[inline]
const fn apply_d4(t: usize, sq: u8) -> u8 {
    let mut f = sq & 7;
    let mut r = sq >> 3;
    if (t & 1) != 0 {
        f = 7 - f;
    }
    if (t & 2) != 0 {
        r = 7 - r;
    }
    if (t & 4) != 0 {
        return f * 8 + r;
    }
    r * 8 + f
}

const fn build_d4_sq() -> [[u8; 64]; 8] {
    let mut table = [[0u8; 64]; 8];
    let mut t = 0usize;
    while t < 8 {
        let mut sq = 0u8;
        while sq < 64 {
            table[t][sq as usize] = apply_d4(t, sq);
            sq += 1;
        }
        t += 1;
    }
    table
}

pub const D4_SQ: [[u8; 64]; 8] = build_d4_sq();

#[inline]
const fn kings_adjacent_or_equal(a: u8, b: u8) -> bool {
    let df = (a & 7).abs_diff(b & 7);
    let dr = (a >> 3).abs_diff(b >> 3);
    df <= 1 && dr <= 1
}

struct KingPairTable {
    to_idx: [u16; 4096],
    from_idx: Vec<(u8, u8)>,
}

fn pawnless_king_table() -> &'static KingPairTable {
    static TABLE: OnceLock<KingPairTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut to_idx = [u16::MAX; 4096];
        let mut from_idx = Vec::with_capacity(462);
        for wk in 0u8..64 {
            let wf = wk & 7;
            let wr = wk >> 3;
            if !(wr <= wf && wf < 4) {
                continue;
            }
            for bk in 0u8..64 {
                if kings_adjacent_or_equal(wk, bk) {
                    continue;
                }
                if wr == wf && (bk >> 3) > (bk & 7) {
                    continue;
                }
                let idx = from_idx.len() as u16;
                to_idx[(wk as usize) * 64 + (bk as usize)] = idx;
                from_idx.push((wk, bk));
            }
        }
        debug_assert_eq!(from_idx.len(), 462);
        KingPairTable { to_idx, from_idx }
    })
}

fn pawn_king_table() -> &'static KingPairTable {
    static TABLE: OnceLock<KingPairTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut to_idx = [u16::MAX; 4096];
        let mut from_idx = Vec::with_capacity(1806);
        for wk in 0u8..64 {
            if (wk & 7) >= 4 {
                continue;
            }
            for bk in 0u8..64 {
                if kings_adjacent_or_equal(wk, bk) {
                    continue;
                }
                let idx = from_idx.len() as u16;
                to_idx[(wk as usize) * 64 + (bk as usize)] = idx;
                from_idx.push((wk, bk));
            }
        }
        debug_assert_eq!(from_idx.len(), 1806);
        KingPairTable { to_idx, from_idx }
    })
}

// ============================================================================
// Combinatorial Number System (k in 1..=3, n in {48, 64})
// ============================================================================

const fn build_binom() -> [[u32; 4]; 65] {
    let mut c = [[0u32; 4]; 65];
    let mut n = 0usize;
    while n <= 64 {
        c[n][0] = 1;
        let mut k = 1usize;
        while k <= 3 {
            if k <= n {
                c[n][k] = c[n - 1][k - 1] + c[n - 1][k];
            }
            k += 1;
        }
        n += 1;
    }
    c
}

const BINOM: [[u32; 4]; 65] = build_binom();

#[inline]
fn comb_radix(n: usize, k: usize) -> u32 {
    BINOM[n][k]
}

#[inline]
fn rank_comb(sorted: &[u8]) -> u32 {
    match sorted.len() {
        0 => 0,
        1 => sorted[0] as u32,
        2 => sorted[0] as u32 + BINOM[sorted[1] as usize][2],
        3 => {
            sorted[0] as u32
                + BINOM[sorted[1] as usize][2]
                + BINOM[sorted[2] as usize][3]
        }
        _ => unreachable!("at most 3 identical pieces in <= 5-men TB"),
    }
}

#[inline]
fn unrank_comb(mut rank: u32, n: usize, k: usize, out: &mut [u8; 3]) {
    for i in (1..=k).rev() {
        // Largest x in (i-1)..n with BINOM[x][i] <= rank.
        let mut lo = i - 1;
        let mut hi = n;
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if BINOM[mid][i] <= rank {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        out[i - 1] = lo as u8;
        rank -= BINOM[lo][i];
    }
}

// ============================================================================
// Pawn Tuple Tables Ordered by Remaining Promotion Steps S
// ============================================================================

#[derive(Copy, Clone, Debug)]
struct PawnTuple {
    wp_sqs: [u8; 3], // values in 0..48 (board sq = val + 8)
    bp_sqs: [u8; 3],
}

struct PawnTupleTable {
    wp: u8,
    bp: u8,
    bp_radix: u32,
    tuples: Vec<PawnTuple>,
    to_idx: Vec<u32>,
    /// `(s_level, tuple_start, tuple_end)` ranges in ascending `s_level` order.
    s_tuple_ranges: Vec<(u8, u32, u32)>,
}

impl PawnTupleTable {
    fn build(wp: u8, bp: u8) -> Self {
        let wp_radix = comb_radix(48, wp as usize);
        let bp_radix = comb_radix(48, bp as usize);
        let mut raw_entries: Vec<(u8, u32, u32, PawnTuple)> = Vec::new();

        for wi in 0..wp_radix {
            let mut w_sqs = [0u8; 3];
            unrank_comb(wi, 48, wp as usize, &mut w_sqs);
            let mut w_mask = 0u64;
            let mut w_s = 0u8;
            for &psq in &w_sqs[..wp as usize] {
                w_mask |= 1u64 << psq;
                w_s += 6 - (psq >> 3);
            }
            for bi in 0..bp_radix {
                let mut b_sqs = [0u8; 3];
                unrank_comb(bi, 48, bp as usize, &mut b_sqs);
                let mut overlap = false;
                let mut b_s = 0u8;
                for &psq in &b_sqs[..bp as usize] {
                    if (w_mask & (1u64 << psq)) != 0 {
                        overlap = true;
                        break;
                    }
                    b_s += 1 + (psq >> 3);
                }
                if overlap {
                    continue;
                }
                let s_level = w_s + b_s;
                raw_entries.push((
                    s_level,
                    wi,
                    bi,
                    PawnTuple {
                        wp_sqs: w_sqs,
                        bp_sqs: b_sqs,
                    },
                ));
            }
        }

        raw_entries.sort_unstable_by_key(|&(s, wi, bi, _)| (s, wi, bi));

        let mut to_idx = vec![u32::MAX; (wp_radix as usize) * (bp_radix as usize)];
        let mut tuples = Vec::with_capacity(raw_entries.len());
        let mut s_tuple_ranges: Vec<(u8, u32, u32)> = Vec::new();

        for (idx, (s_level, wi, bi, tup)) in raw_entries.into_iter().enumerate() {
            let idx_u32 = idx as u32;
            to_idx[(wi as usize) * (bp_radix as usize) + (bi as usize)] = idx_u32;
            tuples.push(tup);
            match s_tuple_ranges.last_mut() {
                Some(last) if last.0 == s_level => last.2 = idx_u32 + 1,
                _ => s_tuple_ranges.push((s_level, idx_u32, idx_u32 + 1)),
            }
        }

        Self {
            wp,
            bp,
            bp_radix,
            tuples,
            to_idx,
            s_tuple_ranges,
        }
    }

    #[inline]
    fn encode(&self, w_sorted: &[u8], b_sorted: &[u8]) -> Option<u32> {
        let wi = rank_comb(w_sorted);
        let bi = rank_comb(b_sorted);
        let idx = self.to_idx[(wi as usize) * (self.bp_radix as usize) + (bi as usize)];
        if idx == u32::MAX {
            None
        } else {
            Some(idx)
        }
    }
}

type PawnTableCache = RwLock<HashMap<(u8, u8), Arc<PawnTupleTable>>>;

fn pawn_tuple_table(wp: u8, bp: u8) -> Arc<PawnTupleTable> {
    static CACHE: OnceLock<PawnTableCache> = OnceLock::new();
    let map = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(guard) = map.read() {
        if let Some(t) = guard.get(&(wp, bp)) {
            return Arc::clone(t);
        }
    }
    let built = Arc::new(PawnTupleTable::build(wp, bp));
    if let Ok(mut guard) = map.write() {
        return Arc::clone(guard.entry((wp, bp)).or_insert(built));
    }
    built
}

// ============================================================================
// Table Layout & Bijective Position Encoding / Decoding
// ============================================================================

#[derive(Copy, Clone, Debug)]
struct NonPawnGroup {
    color: Color,
    piece: Piece,
    count: u8,
    radix: u64,
}

/// Complete indexing layout for one canonical `MaterialKey`.
pub struct TableLayout {
    pub key: MaterialKey,
    pub has_pawns: bool,
    pub num_stm: u64,
    pub num_king_pairs: u64,
    pub non_pawn_radix: u64,
    pub num_pawn_tuples: u64,
    pub num_states: u64,
    groups: Vec<NonPawnGroup>,
    pawn_table: Option<Arc<PawnTupleTable>>,
    /// Contiguous state-index ranges `(s_level, start_idx, end_idx)` in solving order.
    pub slice_ranges: Vec<(u8, u64, u64)>,
}

impl TableLayout {
    fn build(key: MaterialKey) -> Self {
        let has_pawns = key.has_pawns();
        let num_stm = if key.is_symmetric() { 1 } else { 2 };
        let num_king_pairs = if has_pawns { 1806 } else { 462 };

        let mut groups = Vec::with_capacity(3);
        let mut non_pawn_radix = 1u64;
        for &(color, piece) in &NON_PAWN_SPECS {
            let slot = match (color, piece) {
                (Color::White, Piece::Queen) => 0,
                (Color::White, Piece::Rook) => 1,
                (Color::White, Piece::Bishop) => 2,
                (Color::White, Piece::Knight) => 3,
                (Color::Black, Piece::Queen) => 5,
                (Color::Black, Piece::Rook) => 6,
                (Color::Black, Piece::Bishop) => 7,
                (Color::Black, Piece::Knight) => 8,
                _ => unreachable!(),
            };
            let count = key.counts[slot];
            if count > 0 {
                let radix = comb_radix(64, count as usize) as u64;
                non_pawn_radix *= radix;
                groups.push(NonPawnGroup {
                    color,
                    piece,
                    count,
                    radix,
                });
            }
        }

        let per_pawn_tuple = num_king_pairs * non_pawn_radix * num_stm;
        let (pawn_table, num_pawn_tuples, slice_ranges) = if has_pawns {
            let pt = pawn_tuple_table(key.white_pawns(), key.black_pawns());
            let num_tuples = pt.tuples.len() as u64;
            let ranges = pt
                .s_tuple_ranges
                .iter()
                .map(|&(s, t0, t1)| (s, t0 as u64 * per_pawn_tuple, t1 as u64 * per_pawn_tuple))
                .collect();
            (Some(pt), num_tuples, ranges)
        } else {
            (None, 1, vec![(0, 0, per_pawn_tuple)])
        };

        let num_states = num_pawn_tuples * per_pawn_tuple;
        Self {
            key,
            has_pawns,
            num_stm,
            num_king_pairs,
            non_pawn_radix,
            num_pawn_tuples,
            num_states,
            groups,
            pawn_table,
            slice_ranges,
        }
    }

    #[inline]
    fn encode_non_pawns_from_slice(&self, group_sqs: &[([u8; 3], usize)]) -> u64 {
        let mut acc = 0u64;
        for (i, g) in self.groups.iter().enumerate() {
            let (mut sqs, len) = group_sqs[i];
            sort_small(&mut sqs[..len]);
            let r = rank_comb(&sqs[..len]) as u64;
            acc = acc * g.radix + r;
        }
        acc
    }

    /// Encodes a canonicalized (already color-oriented) board into its exact table index.
    pub fn encode_canonical_pos(&self, pos: &Position, color_flip: bool) -> Option<u64> {
        let flip_sq = |sq: Square| -> u8 {
            if color_flip {
                sq.raw() ^ 56
            } else {
                sq.raw()
            }
        };
        let eff_color = |c: Color| -> Color {
            if color_flip {
                c.opposite()
            } else {
                c
            }
        };

        let wk = flip_sq(pos.king_square(eff_color(Color::White))?);
        let bk = flip_sq(pos.king_square(eff_color(Color::Black))?);
        let stm = if color_flip {
            pos.side_to_move().opposite()
        } else {
            pos.side_to_move()
        };
        let stm_idx = if self.num_stm == 1 {
            debug_assert_eq!(stm, Color::White);
            0u64
        } else {
            stm.index() as u64
        };

        if self.has_pawns {
            let mirror = (wk & 7) >= 4;
            let xform = |sq: u8| -> u8 {
                if mirror {
                    sq ^ 7
                } else {
                    sq
                }
            };
            let twk = xform(wk);
            let tbk = xform(bk);
            let king_pair = pawn_king_table().to_idx[(twk as usize) * 64 + (tbk as usize)];
            if king_pair == u16::MAX {
                return None;
            }

            let mut wp_sqs = [0u8; 3];
            let mut wp_len = 0usize;
            for sq in pos.color_piece_occupancy(eff_color(Color::White), Piece::Pawn) {
                let s = xform(flip_sq(sq));
                if !(8..56).contains(&s) {
                    return None;
                }
                wp_sqs[wp_len] = s - 8;
                wp_len += 1;
            }
            sort_small(&mut wp_sqs[..wp_len]);

            let mut bp_sqs = [0u8; 3];
            let mut bp_len = 0usize;
            for sq in pos.color_piece_occupancy(eff_color(Color::Black), Piece::Pawn) {
                let s = xform(flip_sq(sq));
                if !(8..56).contains(&s) {
                    return None;
                }
                bp_sqs[bp_len] = s - 8;
                bp_len += 1;
            }
            sort_small(&mut bp_sqs[..bp_len]);

            let pt = self.pawn_table.as_ref()?;
            let pawn_idx = pt.encode(&wp_sqs[..wp_len], &bp_sqs[..bp_len])? as u64;

            let mut group_sqs = [([0u8; 3], 0usize); 3];
            for (gi, g) in self.groups.iter().enumerate() {
                let mut len = 0usize;
                for sq in pos.color_piece_occupancy(eff_color(g.color), g.piece) {
                    group_sqs[gi].0[len] = xform(flip_sq(sq));
                    len += 1;
                }
                group_sqs[gi].1 = len;
            }
            let non_pawn_idx = self.encode_non_pawns_from_slice(&group_sqs);
            let idx = ((pawn_idx * self.num_king_pairs + king_pair as u64) * self.non_pawn_radix
                + non_pawn_idx)
                * self.num_stm
                + stm_idx;
            Some(idx)
        } else {
            let mut raw_groups = [([0u8; 3], 0usize); 3];
            for (gi, g) in self.groups.iter().enumerate() {
                let mut len = 0usize;
                for sq in pos.color_piece_occupancy(eff_color(g.color), g.piece) {
                    raw_groups[gi].0[len] = flip_sq(sq);
                    len += 1;
                }
                raw_groups[gi].1 = len;
            }

            let kt = pawnless_king_table();
            let mut best = u64::MAX;
            for d4 in &D4_SQ {
                let twk = d4[wk as usize];
                let tbk = d4[bk as usize];
                let king_pair = kt.to_idx[(twk as usize) * 64 + (tbk as usize)];
                if king_pair == u16::MAX {
                    continue;
                }
                let mut x_groups = [([0u8; 3], 0usize); 3];
                for gi in 0..self.groups.len() {
                    let len = raw_groups[gi].1;
                    for j in 0..len {
                        x_groups[gi].0[j] = d4[raw_groups[gi].0[j] as usize];
                    }
                    x_groups[gi].1 = len;
                }
                let non_pawn_idx = self.encode_non_pawns_from_slice(&x_groups);
                let idx = (king_pair as u64 * self.non_pawn_radix + non_pawn_idx) * self.num_stm
                    + stm_idx;
                if idx < best {
                    best = idx;
                }
            }
            if best == u64::MAX {
                None
            } else {
                Some(best)
            }
        }
    }
}

#[inline]
fn sort_small(slice: &mut [u8]) {
    match slice.len() {
        0 | 1 => {}
        2 => {
            if slice[0] > slice[1] {
                slice.swap(0, 1);
            }
        }
        3 => {
            if slice[0] > slice[1] {
                slice.swap(0, 1);
            }
            if slice[1] > slice[2] {
                slice.swap(1, 2);
            }
            if slice[0] > slice[1] {
                slice.swap(0, 1);
            }
        }
        _ => slice.sort_unstable(),
    }
}

/// Returns the cached `TableLayout` for a canonical `MaterialKey`.
pub fn table_layout(key: MaterialKey) -> Arc<TableLayout> {
    static CACHE: OnceLock<RwLock<HashMap<MaterialKey, Arc<TableLayout>>>> = OnceLock::new();
    let map = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(guard) = map.read() {
        if let Some(layout) = guard.get(&key) {
            return Arc::clone(layout);
        }
    }
    let built = Arc::new(TableLayout::build(key));
    if let Ok(mut guard) = map.write() {
        return Arc::clone(guard.entry(key).or_insert(built));
    }
    built
}

/// Encodes any valid 3..=5-men `Position` into `(canonical_key, state_index)`.
/// Note: WDL and DTZ are ALWAYS stored from the moving side's perspective and must NOT be negated on color-flip.
pub fn encode_position(pos: &Position) -> Option<(MaterialKey, u64)> {
    let (key, color_flip) = MaterialKey::from_position(pos)?;
    let layout = table_layout(key);
    let idx = layout.encode_canonical_pos(pos, color_flip)?;
    Some((key, idx))
}

/// Decoded board coordinates for a single tablebase index slot.
#[derive(Copy, Clone, Debug)]
pub struct DecodedState {
    pub wk: Square,
    pub bk: Square,
    pub pieces: [(Color, Piece, Square); 3],
    pub num_pieces: usize,
    pub stm: Color,
    /// False if a pawnless diagonal-king mirror slot is not the canonical minimum index.
    pub is_canonical: bool,
}

impl DecodedState {
    /// Materializes a `Position` directly without FEN parsing.
    /// Returns `None` if squares collide, if a diagonal-king slot is non-canonical,
    /// or if the side not to move is currently in check (unreachable state).
    pub fn to_position(&self) -> Option<Position> {
        if !self.is_canonical {
            return None;
        }
        let mut pos = Position::empty();
        pos.put_piece(Color::White, Piece::King, self.wk);
        if pos.piece_at(self.bk).is_some() {
            return None;
        }
        pos.put_piece(Color::Black, Piece::King, self.bk);
        for &(color, piece, sq) in &self.pieces[..self.num_pieces] {
            if pos.piece_at(sq).is_some() {
                return None;
            }
            pos.put_piece(color, piece, sq);
        }
        pos.side_to_move = self.stm;
        if self.stm == Color::Black {
            pos.hash ^= zobrist::side_key();
        }
        if pos.is_in_check(self.stm.opposite()) {
            return None;
        }
        Some(pos)
    }
}

/// Decodes a table index back into its piece coordinates.
pub fn decode_state(layout: &TableLayout, index: u64) -> DecodedState {
    debug_assert!(index < layout.num_states);
    let mut rem = index;
    let stm = if layout.num_stm == 1 {
        Color::White
    } else {
        let s = (rem & 1) as u8;
        rem >>= 1;
        if s == 0 {
            Color::White
        } else {
            Color::Black
        }
    };

    let mut non_pawn_rem = rem % layout.non_pawn_radix;
    rem /= layout.non_pawn_radix;

    let king_pair_idx = (rem % layout.num_king_pairs) as usize;
    let pawn_tuple_idx = (rem / layout.num_king_pairs) as usize;

    let (wk_u8, bk_u8) = if layout.has_pawns {
        pawn_king_table().from_idx[king_pair_idx]
    } else {
        pawnless_king_table().from_idx[king_pair_idx]
    };

    let mut pieces = [(Color::White, Piece::Pawn, Square::ALL[0]); 3];
    let mut num_pieces = 0usize;

    // Decode non-pawn groups in reverse mixed-radix order.
    let mut group_sqs = [([0u8; 3], 0usize); 3];
    let orig_non_pawn_idx = non_pawn_rem;
    for gi in (0..layout.groups.len()).rev() {
        let g = layout.groups[gi];
        let r = (non_pawn_rem % g.radix) as u32;
        non_pawn_rem /= g.radix;
        let mut sqs = [0u8; 3];
        unrank_comb(r, 64, g.count as usize, &mut sqs);
        group_sqs[gi] = (sqs, g.count as usize);
        for &sq in &sqs[..g.count as usize] {
            pieces[num_pieces] = (g.color, g.piece, Square::from_index_unchecked(sq));
            num_pieces += 1;
        }
    }

    if let Some(pt) = &layout.pawn_table {
        let tup = pt.tuples[pawn_tuple_idx];
        for &psq in &tup.wp_sqs[..pt.wp as usize] {
            pieces[num_pieces] = (
                Color::White,
                Piece::Pawn,
                Square::from_index_unchecked(psq + 8),
            );
            num_pieces += 1;
        }
        for &psq in &tup.bp_sqs[..pt.bp as usize] {
            pieces[num_pieces] = (
                Color::Black,
                Piece::Pawn,
                Square::from_index_unchecked(psq + 8),
            );
            num_pieces += 1;
        }
    }

    // Check diagonal-king transpose canonicality for pawnless tables.
    let mut is_canonical = true;
    if !layout.has_pawns && (wk_u8 & 7) == (wk_u8 >> 3) && (bk_u8 & 7) == (bk_u8 >> 3) {
        // Main-diagonal transpose is `t = 4`.
        let mut t_groups = [([0u8; 3], 0usize); 3];
        for gi in 0..layout.groups.len() {
            let len = group_sqs[gi].1;
            for j in 0..len {
                t_groups[gi].0[j] = D4_SQ[4][group_sqs[gi].0[j] as usize];
            }
            t_groups[gi].1 = len;
        }
        let transposed_idx = layout.encode_non_pawns_from_slice(&t_groups);
        if transposed_idx < orig_non_pawn_idx {
            is_canonical = false;
        }
    }

    DecodedState {
        wk: Square::from_index_unchecked(wk_u8),
        bk: Square::from_index_unchecked(bk_u8),
        pieces,
        num_pieces,
        stm,
        is_canonical,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transform_pos_d4(pos: &Position, t: usize) -> Position {
        let mut out = Position::empty();
        for sq in Square::ALL {
            if let Some((c, p)) = pos.piece_at(sq) {
                let nsq = Square::from_index_unchecked(D4_SQ[t][sq.index()]);
                out.put_piece(c, p, nsq);
            }
        }
        out.side_to_move = pos.side_to_move();
        if out.side_to_move == Color::Black {
            out.hash ^= zobrist::side_key();
        }
        out
    }

    fn flip_pos_file(pos: &Position) -> Position {
        let mut out = Position::empty();
        for sq in Square::ALL {
            if let Some((c, p)) = pos.piece_at(sq) {
                out.put_piece(c, p, Square::from_index_unchecked(sq.raw() ^ 7));
            }
        }
        out.side_to_move = pos.side_to_move();
        if out.side_to_move == Color::Black {
            out.hash ^= zobrist::side_key();
        }
        out
    }

    fn flip_pos_color(pos: &Position) -> Position {
        let mut out = Position::empty();
        for sq in Square::ALL {
            if let Some((c, p)) = pos.piece_at(sq) {
                out.put_piece(c.opposite(), p, Square::from_index_unchecked(sq.raw() ^ 56));
            }
        }
        out.side_to_move = pos.side_to_move().opposite();
        if out.side_to_move == Color::Black {
            out.hash ^= zobrist::side_key();
        }
        out
    }

    #[test]
    fn exact_king_pair_and_peak_table_sizes() {
        assert_eq!(pawnless_king_table().from_idx.len(), 462);
        assert_eq!(pawn_king_table().from_idx.len(), 1806);

        let kqrpvk = MaterialKey::from_name("KQRPvK").unwrap();
        let layout = table_layout(kqrpvk);
        assert_eq!(layout.num_states, 48 * 1806 * 64 * 64 * 2);
        assert_eq!(layout.num_states, 710_148_096);
        assert_eq!(layout.slice_ranges.len(), 6);

        let kqrbvk = MaterialKey::from_name("KQRBvK").unwrap();
        let layout_pl = table_layout(kqrbvk);
        assert_eq!(layout_pl.num_states, 462 * 64 * 64 * 64 * 2);
        assert_eq!(layout_pl.num_states, 242_221_056);
    }

    #[test]
    fn exhaustive_roundtrip_3men_tables() {
        for name in ["KQvK", "KRvK", "KBvK", "KNvK", "KPvK"] {
            let key = MaterialKey::from_name(name).unwrap();
            let layout = table_layout(key);
            let mut valid = 0u64;
            for idx in 0..layout.num_states {
                let decoded = decode_state(&layout, idx);
                if let Some(pos) = decoded.to_position() {
                    valid += 1;
                    let (ek, eidx) = encode_position(&pos).expect("valid pos must encode");
                    assert_eq!(ek, key);
                    assert_eq!(eidx, idx, "roundtrip mismatch on {name} idx={idx}");
                }
            }
            assert!(valid > 0);
        }
    }

    #[test]
    fn strided_roundtrip_and_symmetry_invariance_4_and_5_men() {
        for name in ["KPPvK", "KPvKP", "KQvKQ", "KQRBvK", "KQRPvK", "KPPvKP"] {
            let key = MaterialKey::from_name(name).unwrap();
            let layout = table_layout(key);
            let stride = (layout.num_states / 2048).max(1);
            let mut checked = 0usize;
            let mut idx = 0u64;
            while idx < layout.num_states {
                let decoded = decode_state(&layout, idx);
                if let Some(pos) = decoded.to_position() {
                    checked += 1;
                    let (ek, eidx) = encode_position(&pos).expect("encode");
                    assert_eq!((ek, eidx), (key, idx));

                    // Color-flip invariance (even on asymmetric & symmetric tables!)
                    let cf = flip_pos_color(&pos);
                    assert_eq!(encode_position(&cf), Some((key, idx)));

                    if key.has_pawns() {
                        let ff = flip_pos_file(&pos);
                        assert_eq!(encode_position(&ff), Some((key, idx)));
                    } else {
                        for t in 0..8 {
                            let sym = transform_pos_d4(&pos, t);
                            assert_eq!(encode_position(&sym), Some((key, idx)));
                        }
                    }
                }
                idx += stride;
            }
            assert!(checked > 100, "too few valid states sampled for {name}");
        }
    }

    #[test]
    fn diagonal_king_tie_breaking_is_canonical() {
        // Both kings on main diagonal: a1 (0) and c3 (18); Queen on a2 (8) vs b1 (1).
        let p1 = Position::from_fen("8/8/8/8/8/2k5/Q7/K7 w - - 0 1").unwrap();
        let p2 = Position::from_fen("8/8/8/8/8/2k5/8/KQ6 w - - 0 1").unwrap();
        assert_eq!(encode_position(&p1), encode_position(&p2));
        let (key, idx) = encode_position(&p1).unwrap();
        let layout = table_layout(key);
        let pos = decode_state(&layout, idx).to_position().unwrap();
        assert_eq!(encode_position(&pos), Some((key, idx)));
    }
}
