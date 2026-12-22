use std::ops::{Deref, Index};

use crate::attacks;
use crate::board::Position;
use crate::moves::{parse_uci_move_syntax, Move};
use crate::types::{Bitboard, Piece, Square};
use crate::variant;

/// Upper bound on moves in any reachable Vanguard position.
pub const MAX_MOVES: usize = 256;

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
        debug_assert!(self.len < MAX_MOVES, "MoveList overflow");
        self.moves[self.len] = mv;
        self.len += 1;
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

#[inline]
fn emit_piece_moves(from: Square, targets: Bitboard, enemy_occ: Bitboard, list: &mut MoveList) {
    let captures = targets & enemy_occ;
    for to in captures {
        list.push(Move::new_capture(from, to));
    }
    let quiets = targets & !enemy_occ;
    for to in quiets {
        list.push(Move::new_quiet(from, to));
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
    list.clear();

    let us = pos.side_to_move();
    let them = us.opposite();
    let own_occ = pos.color_occupancy(us);
    let enemy_occ = pos.color_occupancy(them);
    let all_occ = pos.occupancy();
    let not_own = !own_occ;

    let push_dr = variant::pawn_push_direction(us);
    let promo_rank = variant::pawn_promotion_rank(us);

    for from in pos.color_piece_occupancy(us, Piece::Pawn) {
        let cap_targets = attacks::pawn_attacks(us, from) & enemy_occ;
        let has_capture = cap_targets.is_not_empty();
        if has_capture {
            for to in cap_targets {
                if to.rank() == promo_rank {
                    let promo = variant::promotion_piece_for_file(to.file());
                    list.push(Move::new_capture_promotion(from, to, promo));
                } else {
                    list.push(Move::new_capture(from, to));
                }
            }
        }
        if variant::pawn_can_push(has_capture) {
            if let Some(to) = from.try_offset(0, push_dr) {
                if !all_occ.contains(to) {
                    if to.rank() == promo_rank {
                        let promo = variant::promotion_piece_for_file(to.file());
                        list.push(Move::new_promotion(from, to, promo));
                    } else {
                        list.push(Move::new_quiet(from, to));
                    }
                }
            }
        }
    }

    for from in pos.color_piece_occupancy(us, Piece::Knight) {
        let targets = attacks::knight_attacks(from, all_occ) & not_own;
        emit_piece_moves(from, targets, enemy_occ, list);
    }

    for from in pos.color_piece_occupancy(us, Piece::Bishop) {
        let targets = attacks::bishop_attacks(from, all_occ) & not_own;
        emit_piece_moves(from, targets, enemy_occ, list);
    }

    for from in pos.color_piece_occupancy(us, Piece::Rook) {
        let targets = attacks::rook_attacks(from, all_occ) & not_own;
        emit_piece_moves(from, targets, enemy_occ, list);
    }

    for from in pos.color_piece_occupancy(us, Piece::Queen) {
        let targets = attacks::queen_attacks(from, all_occ) & not_own;
        emit_piece_moves(from, targets, enemy_occ, list);
    }

    if let Some(from) = pos.king_square(us) {
        let targets = attacks::king_attacks(from) & not_own;
        emit_piece_moves(from, targets, enemy_occ, list);
    }
}

/// Generates all legal moves for the side to move, clearing `list` first.
///
/// Uses full make/unmake + `is_in_check` rather than standard-chess pin masks because
/// Vanguard knights can deliver discovered checks and be blocked on intermediate squares.
pub fn generate_legal_moves(pos: &mut Position, list: &mut MoveList) {
    let mut pseudo = MoveList::new();
    generate_pseudo_legal_moves(pos, &mut pseudo);
    list.clear();

    let us = pos.side_to_move();
    for mv in pseudo {
        let undo = pos.make_move(mv);
        let legal = !pos.is_in_check(us);
        pos.unmake_move(mv, undo);
        if legal {
            list.push(mv);
        }
    }
}

/// Returns `true` if the side to move has at least one legal move (early exit).
pub fn has_legal_moves(pos: &mut Position) -> bool {
    let mut pseudo = MoveList::new();
    generate_pseudo_legal_moves(pos, &mut pseudo);

    let us = pos.side_to_move();
    for mv in pseudo {
        let undo = pos.make_move(mv);
        let legal = !pos.is_in_check(us);
        pos.unmake_move(mv, undo);
        if legal {
            return true;
        }
    }
    false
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
        let expected =
            variant::resolve_uci_promotion(parsed.to.file(), parsed.promotion).map_err(str::to_string)?;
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
