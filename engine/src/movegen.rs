use std::ops::{Deref, Index};

use crate::attacks;
use crate::board::Position;
use crate::moves::{parse_uci_move_syntax, Move};
use crate::types::{Bitboard, Color, Piece, Square};
use crate::variant;

/// Upper bound on moves in any reachable Vanguard position.
pub const MAX_MOVES: usize = 256;

const FILE_A: u64 = 0x0101_0101_0101_0101;
const FILE_H: u64 = 0x8080_8080_8080_8080;
const RANK_1: u64 = 0x0000_0000_0000_00FF;
const RANK_8: u64 = 0xFF00_0000_0000_0000;

/// Stack-allocated move buffer with fixed capacity.
#[derive(Clone, Debug)]
pub struct MoveList {
    moves: [Move; MAX_MOVES],
    len: usize,
}

impl Default for MoveList {
    fn default() -> Self {
        Self::new()
    }
}

impl MoveList {
    #[inline]
    pub const fn new() -> Self {
        Self {
            moves: [Move::NONE; MAX_MOVES],
            len: 0,
        }
    }

    #[inline]
    pub fn push(&mut self, mv: Move) {
        if self.len < MAX_MOVES {
            self.moves[self.len] = mv;
            self.len += 1;
        }
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
    }

    #[inline]
    pub fn as_slice(&self) -> &[Move] {
        &self.moves[..self.len]
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [Move] {
        &mut self.moves[..self.len]
    }

    #[inline]
    pub fn contains(&self, mv: Move) -> bool {
        self.as_slice().contains(&mv)
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Move> {
        self.as_slice().iter()
    }
}

impl Deref for MoveList {
    type Target = [Move];

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl Index<usize> for MoveList {
    type Output = Move;

    #[inline]
    fn index(&self, index: usize) -> &Self::Output {
        &self.as_slice()[index]
    }
}

impl<'a> IntoIterator for &'a MoveList {
    type Item = &'a Move;
    type IntoIter = std::slice::Iter<'a, Move>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

pub struct MoveListIntoIter {
    list: MoveList,
    pos: usize,
}

impl Iterator for MoveListIntoIter {
    type Item = Move;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.pos < self.list.len {
            let mv = self.list.moves[self.pos];
            self.pos += 1;
            Some(mv)
        } else {
            None
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.list.len - self.pos;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for MoveListIntoIter {}

impl IntoIterator for MoveList {
    type Item = Move;
    type IntoIter = MoveListIntoIter;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        MoveListIntoIter { list: self, pos: 0 }
    }
}

/// Precomputed Vanguard-safe fast legality data for the side to move.
///
/// Standard chess pin masks alone are unsound in Vanguard because moving a piece off a square
/// can unblock an enemy knight's orthogonal 2-then-1 path to the king. `sensitive` is the union
/// of slider-pinned own pieces and own pieces sitting on enemy knight blocker masks.
#[derive(Copy, Clone, Debug)]
pub struct LegalityInfo {
    pub ksq: Square,
    pub in_check: bool,
    pub sensitive: Bitboard,
}

impl LegalityInfo {
    #[inline]
    pub fn compute(pos: &Position) -> Option<Self> {
        let us = pos.side_to_move();
        let them = us.opposite();
        let ksq = pos.king_square(us)?;
        let in_check = pos.is_square_attacked_by(ksq, them);

        if in_check {
            return Some(Self {
                ksq,
                in_check: true,
                sensitive: Bitboard(!0u64),
            });
        }

        let own_occ = pos.color_occupancy(us);
        let enemy_occ = pos.color_occupancy(them);
        let queens = pos.piece_occupancy(Piece::Queen);
        let enemy_diag = enemy_occ & (pos.piece_occupancy(Piece::Bishop) | queens);
        let enemy_ortho = enemy_occ & (pos.piece_occupancy(Piece::Rook) | queens);
        let enemy_knights = enemy_occ & pos.piece_occupancy(Piece::Knight);

        let mut slider_pinned = 0u64;
        let candidates = (attacks::bishop_attacks(ksq, enemy_occ) & enemy_diag)
            | (attacks::rook_attacks(ksq, enemy_occ) & enemy_ortho);
        for pinner in candidates {
            let between_own = attacks::between_bb(ksq, pinner) & own_occ;
            if between_own.count() == 1 {
                slider_pinned |= between_own.0;
            }
        }

        let knight_blockers = attacks::knight_blockers_to(ksq, enemy_knights) & own_occ;

        Some(Self {
            ksq,
            in_check: false,
            sensitive: Bitboard(slider_pinned | knight_blockers.0),
        })
    }
}

/// Exact Vanguard legality test for a pseudo-legal move without mutating `pos`.
#[inline]
pub fn is_legal_move(pos: &Position, mv: Move, info: &LegalityInfo) -> bool {
    let from = mv.from();
    if !info.in_check && from != info.ksq && !info.sensitive.contains(from) {
        return true;
    }
    let to = mv.to();
    let them = pos.side_to_move().opposite();
    let occ_after = (pos.occupancy() ^ from.bit()) | to.bit();
    let king_target = if from == info.ksq { to } else { info.ksq };
    !pos.is_square_attacked_by_with_occ(king_target, them, occ_after, !to.bit())
}

#[inline]
fn emit_pawn_captures(mut targets: Bitboard, delta: i8, promo_rank: u64, list: &mut MoveList) {
    let mut promos = Bitboard(targets.0 & promo_rank);
    while let Some(to) = promos.pop_lsb() {
        let from = Square::from_index_unchecked((to.raw() as i8 - delta) as u8);
        let promo = variant::promotion_piece_for_file(to.file());
        list.push(Move::new_capture_promotion(from, to, promo));
    }
    targets.0 &= !promo_rank;
    while let Some(to) = targets.pop_lsb() {
        let from = Square::from_index_unchecked((to.raw() as i8 - delta) as u8);
        list.push(Move::new_capture(from, to));
    }
}

#[inline]
fn emit_pawn_pushes<const TACTICAL: bool, const QUIET: bool>(
    pushes: u64,
    delta: i8,
    promo_rank: u64,
    list: &mut MoveList,
) {
    if TACTICAL {
        let mut promos = Bitboard(pushes & promo_rank);
        while let Some(to) = promos.pop_lsb() {
            let from = Square::from_index_unchecked((to.raw() as i8 - delta) as u8);
            let promo = variant::promotion_piece_for_file(to.file());
            list.push(Move::new_promotion(from, to, promo));
        }
    }
    if QUIET {
        let mut quiets = Bitboard(pushes & !promo_rank);
        while let Some(to) = quiets.pop_lsb() {
            let from = Square::from_index_unchecked((to.raw() as i8 - delta) as u8);
            list.push(Move::new_quiet(from, to));
        }
    }
}

#[inline]
fn emit_piece_moves<const TACTICAL: bool, const QUIET: bool>(
    from: Square,
    targets: Bitboard,
    enemy_occ: Bitboard,
    list: &mut MoveList,
) {
    if TACTICAL {
        let captures = targets & enemy_occ;
        for to in captures {
            list.push(Move::new_capture(from, to));
        }
    }
    if QUIET {
        let quiets = targets & !enemy_occ;
        for to in quiets {
            list.push(Move::new_quiet(from, to));
        }
    }
}

#[inline]
fn pawn_capture_and_push_bitboards(
    us: Color,
    pawns: u64,
    enemy_occ: u64,
    all_occ: u64,
) -> (u64, u64, u64, i8, i8, i8, u64) {
    match us {
        Color::White => {
            let cap_left = ((pawns & !FILE_A) << 7) & enemy_occ;
            let cap_right = ((pawns & !FILE_H) << 9) & enemy_occ;
            let forced = (cap_left >> 7) | (cap_right >> 9);
            let pushable = variant::filter_pushable_pawns(Bitboard(pawns), Bitboard(forced)).0;
            let pushes = (pushable << 8) & !all_occ;
            (cap_left, cap_right, pushes, 7, 9, 8, RANK_8)
        }
        Color::Black => {
            let cap_left = ((pawns & !FILE_A) >> 9) & enemy_occ;
            let cap_right = ((pawns & !FILE_H) >> 7) & enemy_occ;
            let forced = (cap_left << 9) | (cap_right << 7);
            let pushable = variant::filter_pushable_pawns(Bitboard(pawns), Bitboard(forced)).0;
            let pushes = (pushable >> 8) & !all_occ;
            (cap_left, cap_right, pushes, -9, -7, -8, RANK_1)
        }
    }
}

fn generate_moves_inner<const TACTICAL: bool, const QUIET: bool>(
    pos: &Position,
    list: &mut MoveList,
) {
    list.clear();

    let us = pos.side_to_move();
    let them = us.opposite();
    let own_occ = pos.color_occupancy(us);
    let enemy_occ = pos.color_occupancy(them);
    let all_occ = pos.occupancy();
    let target_mask = if TACTICAL && QUIET {
        !own_occ
    } else if TACTICAL {
        enemy_occ
    } else {
        !all_occ
    };

    let pawns = pos.color_piece_occupancy(us, Piece::Pawn).0;
    if pawns != 0 {
        let (cap_left, cap_right, pushes, dl, dr, dp, promo_rank) =
            pawn_capture_and_push_bitboards(us, pawns, enemy_occ.0, all_occ.0);
        if TACTICAL {
            emit_pawn_captures(Bitboard(cap_left), dl, promo_rank, list);
            emit_pawn_captures(Bitboard(cap_right), dr, promo_rank, list);
        }
        emit_pawn_pushes::<TACTICAL, QUIET>(pushes, dp, promo_rank, list);
    }

    for from in pos.color_piece_occupancy(us, Piece::Knight) {
        let targets = attacks::knight_attacks(from, all_occ) & target_mask;
        emit_piece_moves::<TACTICAL, QUIET>(from, targets, enemy_occ, list);
    }

    for from in pos.color_piece_occupancy(us, Piece::Bishop) {
        let targets = attacks::bishop_attacks(from, all_occ) & target_mask;
        emit_piece_moves::<TACTICAL, QUIET>(from, targets, enemy_occ, list);
    }

    for from in pos.color_piece_occupancy(us, Piece::Rook) {
        let targets = attacks::rook_attacks(from, all_occ) & target_mask;
        emit_piece_moves::<TACTICAL, QUIET>(from, targets, enemy_occ, list);
    }

    for from in pos.color_piece_occupancy(us, Piece::Queen) {
        let targets = attacks::queen_attacks(from, all_occ) & target_mask;
        emit_piece_moves::<TACTICAL, QUIET>(from, targets, enemy_occ, list);
    }

    if let Some(from) = pos.king_square(us) {
        let targets = attacks::king_attacks(from) & target_mask;
        emit_piece_moves::<TACTICAL, QUIET>(from, targets, enemy_occ, list);
    }
}

/// Generates all pseudo-legal moves for the side to move, clearing `list` first.
///
/// Enforces Vanguard movement rules:
/// - No castling, no en passant, single-square pawn push only.
/// - Per-pawn pseudo-legal mandatory capture trigger (evaluated before legality filtering).
/// - Destination-file promotion mapping for both colors.
/// - Orthogonal 2-then-1 blocked knight jumps.
pub fn generate_pseudo_legal_moves(pos: &Position, list: &mut MoveList) {
    generate_moves_inner::<true, true>(pos, list);
}

/// Generates all pseudo-legal tactical moves (captures and promotions), clearing `list` first.
pub fn generate_tactical_moves(pos: &Position, list: &mut MoveList) {
    generate_moves_inner::<true, false>(pos, list);
}

/// Generates all pseudo-legal quiet moves (non-captures, non-promotions), clearing `list` first.
pub fn generate_quiet_moves(pos: &Position, list: &mut MoveList) {
    generate_moves_inner::<false, true>(pos, list);
}

/// Returns `true` if `mv` is pseudo-legal in `pos` under Vanguard rules.
/// Safe to call with stale TT or killer moves from unrelated positions.
pub fn is_pseudo_legal(pos: &Position, mv: Move) -> bool {
    if mv.is_none() {
        return false;
    }
    let from = mv.from();
    let to = mv.to();
    if from == to {
        return false;
    }

    let us = pos.side_to_move();
    let them = us.opposite();
    let Some((color, piece)) = pos.piece_at(from) else {
        return false;
    };
    if color != us {
        return false;
    }

    if mv.is_capture() {
        match pos.piece_at(to) {
            Some((tc, _)) if tc == them => {}
            _ => return false,
        }
    } else if pos.piece_at(to).is_some() {
        return false;
    }

    let all_occ = pos.occupancy();
    if piece == Piece::Pawn {
        let promo_rank = variant::pawn_promotion_rank(us);
        if to.rank() == promo_rank {
            if !mv.is_promotion()
                || mv.promotion_piece() != Some(variant::promotion_piece_for_file(to.file()))
            {
                return false;
            }
        } else if mv.is_promotion() {
            return false;
        }

        let enemy_occ = pos.color_occupancy(them);
        let cap_targets = attacks::pawn_attacks(us, from) & enemy_occ;
        if mv.is_capture() {
            cap_targets.contains(to)
        } else {
            variant::pawn_can_push(cap_targets.is_not_empty())
                && from.try_offset(0, variant::pawn_push_direction(us)) == Some(to)
        }
    } else {
        if mv.is_promotion() {
            return false;
        }
        let targets = match piece {
            Piece::Knight => attacks::knight_attacks(from, all_occ),
            Piece::Bishop => attacks::bishop_attacks(from, all_occ),
            Piece::Rook => attacks::rook_attacks(from, all_occ),
            Piece::Queen => attacks::queen_attacks(from, all_occ),
            Piece::King => attacks::king_attacks(from),
            Piece::Pawn => unreachable!(),
        };
        targets.contains(to)
    }
}

/// Generates all legal moves for the side to move, clearing `list` first.
///
/// Uses Vanguard-safe fast legality (`slider_pinned | knight_blockers`) with zero `make`/`unmake`.
pub fn generate_legal_moves(pos: &mut Position, list: &mut MoveList) {
    let mut pseudo = MoveList::new();
    generate_pseudo_legal_moves(pos, &mut pseudo);
    list.clear();

    let Some(info) = LegalityInfo::compute(pos) else {
        return;
    };
    for mv in pseudo {
        if is_legal_move(pos, mv, &info) {
            list.push(mv);
        }
    }
}

/// Returns `true` if the side to move has at least one legal move, without filling a `MoveList`.
pub fn has_legal_moves_with_info(pos: &Position, info: &LegalityInfo) -> bool {
    let us = pos.side_to_move();
    let them = us.opposite();
    let own_occ = pos.color_occupancy(us);
    let enemy_occ = pos.color_occupancy(them);
    let all_occ = pos.occupancy();
    let not_own = !own_occ;
    let fast_unpinned = !info.in_check;

    let pawns = pos.color_piece_occupancy(us, Piece::Pawn).0;
    if pawns != 0 {
        let (cap_left, cap_right, pushes, dl, dr, dp, _) =
            pawn_capture_and_push_bitboards(us, pawns, enemy_occ.0, all_occ.0);
        for (mut bb, delta) in [(cap_left, dl), (cap_right, dr)] {
            while bb != 0 {
                let to_idx = bb.trailing_zeros() as u8;
                bb &= bb - 1;
                let from = Square::from_index_unchecked((to_idx as i8 - delta) as u8);
                let to = Square::from_index_unchecked(to_idx);
                if (fast_unpinned && !info.sensitive.contains(from))
                    || is_legal_move(pos, Move::new_capture(from, to), info)
                {
                    return true;
                }
            }
        }
        let mut pb = pushes;
        while pb != 0 {
            let to_idx = pb.trailing_zeros() as u8;
            pb &= pb - 1;
            let from = Square::from_index_unchecked((to_idx as i8 - dp) as u8);
            let to = Square::from_index_unchecked(to_idx);
            if (fast_unpinned && !info.sensitive.contains(from))
                || is_legal_move(pos, Move::new_quiet(from, to), info)
            {
                return true;
            }
        }
    }

    for piece in [Piece::Knight, Piece::Bishop, Piece::Rook, Piece::Queen] {
        for from in pos.color_piece_occupancy(us, piece) {
            let targets = match piece {
                Piece::Knight => attacks::knight_attacks(from, all_occ),
                Piece::Bishop => attacks::bishop_attacks(from, all_occ),
                Piece::Rook => attacks::rook_attacks(from, all_occ),
                Piece::Queen => attacks::queen_attacks(from, all_occ),
                _ => unreachable!(),
            } & not_own;
            if targets.is_empty() {
                continue;
            }
            if fast_unpinned && !info.sensitive.contains(from) {
                return true;
            }
            for to in targets {
                let mv = if enemy_occ.contains(to) {
                    Move::new_capture(from, to)
                } else {
                    Move::new_quiet(from, to)
                };
                if is_legal_move(pos, mv, info) {
                    return true;
                }
            }
        }
    }

    let kfrom = info.ksq;
    for to in attacks::king_attacks(kfrom) & not_own {
        let mv = if enemy_occ.contains(to) {
            Move::new_capture(kfrom, to)
        } else {
            Move::new_quiet(kfrom, to)
        };
        if is_legal_move(pos, mv, info) {
            return true;
        }
    }

    false
}

/// Returns `true` if the side to move has at least one legal move (early exit).
pub fn has_legal_moves(pos: &mut Position) -> bool {
    let Some(info) = LegalityInfo::compute(pos) else {
        return false;
    };
    has_legal_moves_with_info(pos, &info)
}

/// Parses and validates a UCI coordinate move against the legal moves of `pos`.
/// Accepts bare promotion moves (auto-inferred by destination file) or exact suffixes; rejects wrong suffixes.
pub fn resolve_uci_move(pos: &Position, s: &str) -> Result<Move, String> {
    let parsed = parse_uci_move_syntax(s)?;
    let us = pos.side_to_move();

    let Some((color, piece)) = pos.piece_at(parsed.from) else {
        return Err(format!("no piece on origin square '{}'", parsed.from));
    };
    if color != us {
        return Err(format!(
            "piece on '{}' does not belong to {us:?}",
            parsed.from
        ));
    }

    let is_promo = piece == Piece::Pawn && parsed.to.rank() == variant::pawn_promotion_rank(us);
    let legal = pos.legal_moves();

    if is_promo {
        let expected = variant::resolve_uci_promotion(parsed.to.file(), parsed.promotion)
            .map_err(str::to_string)?;
        legal
            .iter()
            .copied()
            .find(|m| {
                m.from() == parsed.from
                    && m.to() == parsed.to
                    && m.promotion_piece() == Some(expected)
            })
            .ok_or_else(|| format!("illegal move: '{s}'"))
    } else {
        if parsed.promotion.is_some() {
            return Err("promotion suffix on non-promotion move".to_string());
        }
        legal
            .iter()
            .copied()
            .find(|m| m.from() == parsed.from && m.to() == parsed.to && !m.is_promotion())
            .ok_or_else(|| format!("illegal move: '{s}'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn naive_legal_moves(pos: &mut Position) -> HashSet<Move> {
        let mut pseudo = MoveList::new();
        generate_pseudo_legal_moves(pos, &mut pseudo);
        let us = pos.side_to_move();
        let mut out = HashSet::new();
        for mv in pseudo {
            let undo = pos.make_move(mv);
            if !pos.is_in_check(us) {
                out.insert(mv);
            }
            pos.unmake_move(mv, undo);
        }
        out
    }

    const TEST_FENS: &[&str] = &[
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1",
        "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
        "4k3/3n4/4n3/2N5/3N4/8/8/4K3 w - - 0 1",
        "4r2k/8/8/3n4/4P3/8/8/4K3 w - - 0 1",
        "7k/8/8/8/8/3n4/R7/4K3 w - - 0 1",
        "7k/8/8/b7/8/1n6/2P5/4K3 w - - 0 1",
        "7k/8/8/8/2p1n3/2N5/8/K7 w - - 0 1",
        "8/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1",
        "nnnnnnnn/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1",
        "K6k/8/8/8/8/8/pppppppp/NNNNNNNN b - - 0 1",
        "5bnk/4p1pn/4P1Pp/7P/8/8/8/K7 b - - 0 1",
        "7k/6Q1/5K2/8/8/8/8/8 b - - 0 1",
        "7k/8/5KQ1/8/8/8/8/8 b - - 0 1",
        "8/8/8/8/8/2k5/1R5q/KN6 w - - 0 1",
        "r2qk2r/pp1n1ppp/2p1pn2/3p4/2PP4/2N2N2/PP2PPPP/R1BKQ2R w - - 0 1",
        "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
    ];

    #[test]
    fn fast_legality_tactical_split_and_has_legal_match_naive() {
        for fen in TEST_FENS {
            let mut pos = Position::from_fen(fen).unwrap();
            let naive = naive_legal_moves(&mut pos);

            let mut fast = MoveList::new();
            generate_legal_moves(&mut pos, &mut fast);
            let fast_set: HashSet<Move> = fast.iter().copied().collect();
            assert_eq!(fast_set, naive, "legal mismatch on {fen}");
            assert_eq!(fast.len(), naive.len(), "dup legal moves on {fen}");

            let info = LegalityInfo::compute(&pos).unwrap();
            assert_eq!(
                has_legal_moves_with_info(&pos, &info),
                !naive.is_empty(),
                "has_legal_moves mismatch on {fen}"
            );

            // Disjoint partition check: tactical + quiet == pseudo-legal.
            let mut all_p = MoveList::new();
            let mut tac = MoveList::new();
            let mut qui = MoveList::new();
            generate_pseudo_legal_moves(&pos, &mut all_p);
            generate_tactical_moves(&pos, &mut tac);
            generate_quiet_moves(&pos, &mut qui);

            let all_set: HashSet<Move> = all_p.iter().copied().collect();
            let tac_set: HashSet<Move> = tac.iter().copied().collect();
            let qui_set: HashSet<Move> = qui.iter().copied().collect();
            assert!(tac_set.is_disjoint(&qui_set), "overlap on {fen}");
            assert_eq!(
                tac_set.union(&qui_set).copied().collect::<HashSet<_>>(),
                all_set,
                "partition mismatch on {fen}"
            );

            for &mv in &all_p {
                assert!(is_pseudo_legal(&pos, mv), "rejected {mv} on {fen}");
            }
        }
    }

    #[test]
    fn is_pseudo_legal_rejects_rule_violations() {
        // Mandatory pawn capture forbids pushing e4->e5 when e4 attacks d5.
        let mand = Position::from_fen("7k/8/8/3p4/4P3/8/8/K7 w - - 0 1").unwrap();
        let e4 = Square::from_algebraic("e4").unwrap();
        let e5 = Square::from_algebraic("e5").unwrap();
        let d5 = Square::from_algebraic("d5").unwrap();
        assert!(!is_pseudo_legal(&mand, Move::new_quiet(e4, e5)));
        assert!(is_pseudo_legal(&mand, Move::new_capture(e4, d5)));

        // Blocked knight jump (a1->c2 blocked by b1).
        let kn = Position::from_fen("7k/8/8/8/8/8/8/NB5K w - - 0 1").unwrap();
        let a1 = Square::from_algebraic("a1").unwrap();
        let c2 = Square::from_algebraic("c2").unwrap();
        assert!(!is_pseudo_legal(&kn, Move::new_quiet(a1, c2)));

        // Wrong promotion file (a7->a8 must promote to Rook, not Queen).
        let pr = Position::from_fen("7k/P7/8/8/8/8/8/K7 w - - 0 1").unwrap();
        let a7 = Square::from_algebraic("a7").unwrap();
        let a8 = Square::from_algebraic("a8").unwrap();
        assert!(is_pseudo_legal(&pr, Move::new_promotion(a7, a8, Piece::Rook)));
        assert!(!is_pseudo_legal(&pr, Move::new_promotion(a7, a8, Piece::Queen)));
        assert!(!is_pseudo_legal(&pr, Move::new_quiet(a7, a8)));
    }
}