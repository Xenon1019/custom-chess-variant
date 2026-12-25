use crate::attacks;
use crate::board::Position;
use crate::nnue;
use crate::tb::TB_THRESHOLD;
use crate::types::{Bitboard, Color, File, Piece, Square};
use crate::variant;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum EvalMode {
    #[default]
    Nnue,
    Hce,
}

const MAX_PHASE: i32 = 24;
const PHASE_WEIGHTS: [i32; 6] = [0, 1, 1, 2, 4, 0];

const MG_MATERIAL: [i32; 6] = [95, 275, 335, 500, 920, 0];
const EG_MATERIAL: [i32; 6] = [115, 310, 340, 525, 960, 0];

const BISHOP_PAIR_MG: i32 = 30;
const BISHOP_PAIR_EG: i32 = 40;
const TEMPO_BONUS: i32 = 10;

const DOUBLED_PAWN_PENALTY: i32 = -12;
const ISOLATED_PAWN_PENALTY: i32 = -12;
const MANDATORY_TRAP_PENALTY: i32 = -6;

const ROOK_OPEN_FILE_BONUS: i32 = 20;
const ROOK_SEMI_OPEN_FILE_BONUS: i32 = 10;

const KING_SHIELD_BONUS: i32 = 12;
const KING_OPEN_FILE_PENALTY: i32 = -22;
const KING_ADJ_OPEN_FILE_PENALTY: i32 = -12;

/// Middle-game piece value used for MVV-LVA move ordering in search.
#[inline]
pub const fn piece_value_mg(piece: Piece) -> i32 {
    MG_MATERIAL[piece.index()]
}

// Piece-square tables written from White's perspective with rank 8 at row 0, rank 1 at row 7.
// Index with `(sq.raw() ^ 56)` for White and `sq.raw()` for Black for exact symmetry.

#[rustfmt::skip]
const PAWN_MG_PST: [i32; 64] = [
     0,   0,   0,   0,   0,   0,   0,   0, // rank 8
    55,  30,  45,  80,  80,  45,  30,  55, // rank 7 (weighted d/e > a/h > c/f > b/g)
    32,  16,  24,  48,  48,  24,  16,  32, // rank 6
    18,  10,  16,  30,  30,  16,  10,  18, // rank 5
     6,   4,  10,  22,  22,  10,   4,   6, // rank 4
     0,   0,   6,  12,  12,   6,   0,   0, // rank 3
     0,   0,   0,  -8,  -8,   0,   0,   0, // rank 2
     0,   0,   0,   0,   0,   0,   0,   0, // rank 1
];

#[rustfmt::skip]
const PAWN_EG_PST: [i32; 64] = [
     0,   0,   0,   0,   0,   0,   0,   0,
    90,  55,  70, 120, 120,  70,  55,  90,
    55,  32,  42,  72,  72,  42,  32,  55,
    30,  18,  24,  42,  42,  24,  18,  30,
    14,   8,  12,  20,  20,  12,   8,  14,
     4,   2,   4,   8,   8,   4,   2,   4,
     0,   0,   0,   0,   0,   0,   0,   0,
     0,   0,   0,   0,   0,   0,   0,   0,
];

#[rustfmt::skip]
const KNIGHT_MG_PST: [i32; 64] = [
    -45, -35, -25, -25, -25, -25, -35, -45,
    -35, -15,   0,   5,   5,   0, -15, -35,
    -25,   5,  15,  20,  20,  15,   5, -25,
    -25,  10,  20,  25,  25,  20,  10, -25,
    -25,   5,  18,  22,  22,  18,   5, -25,
    -25,   2,  12,  16,  16,  12,   2, -25,
    -35, -15,  -2,   2,   2,  -2, -15, -35,
    -45, -35, -25, -25, -25, -25, -35, -45,
];

#[rustfmt::skip]
const KNIGHT_EG_PST: [i32; 64] = [
    -40, -28, -18, -14, -14, -18, -28, -40,
    -28, -12,   0,   4,   4,   0, -12, -28,
    -18,   2,  12,  16,  16,  12,   2, -18,
    -14,   4,  16,  22,  22,  16,   4, -14,
    -14,   4,  16,  22,  22,  16,   4, -14,
    -18,   2,  12,  16,  16,  12,   2, -18,
    -28, -12,   0,   4,   4,   0, -12, -28,
    -40, -28, -18, -14, -14, -18, -28, -40,
];

#[rustfmt::skip]
const BISHOP_MG_PST: [i32; 64] = [
    -20, -10, -10, -10, -10, -10, -10, -20,
    -10,   0,   0,   0,   0,   0,   0, -10,
    -10,   0,   8,  12,  12,   8,   0, -10,
    -10,   6,  10,  14,  14,  10,   6, -10,
    -10,   2,  12,  14,  14,  12,   2, -10,
    -10,  10,  10,  10,  10,  10,  10, -10,
    -10,   6,   0,   0,   0,   0,   6, -10,
    -20, -10, -10, -10, -10, -10, -10, -20,
];

#[rustfmt::skip]
const BISHOP_EG_PST: [i32; 64] = [
    -18, -10, -10, -10, -10, -10, -10, -18,
    -10,  -2,   2,   2,   2,   2,  -2, -10,
    -10,   2,   8,  10,  10,   8,   2, -10,
    -10,   4,  10,  14,  14,  10,   4, -10,
    -10,   4,  10,  14,  14,  10,   4, -10,
    -10,   2,   8,  10,  10,   8,   2, -10,
    -10,  -2,   2,   2,   2,   2,  -2, -10,
    -18, -10, -10, -10, -10, -10, -10, -18,
];

#[rustfmt::skip]
const ROOK_MG_PST: [i32; 64] = [
     0,   0,   4,   8,   8,   4,   0,   0,
    10,  16,  16,  16,  16,  16,  16,  10,
    -4,   0,   0,   0,   0,   0,   0,  -4,
    -4,   0,   0,   0,   0,   0,   0,  -4,
    -4,   0,   0,   0,   0,   0,   0,  -4,
    -4,   0,   0,   0,   0,   0,   0,  -4,
    -4,   0,   0,   0,   0,   0,   0,  -4,
     0,   0,   2,   8,   8,   2,   0,   0,
];

#[rustfmt::skip]
const ROOK_EG_PST: [i32; 64] = [
     2,   4,   6,   8,   8,   6,   4,   2,
     8,  12,  12,  12,  12,  12,  12,   8,
     0,   2,   2,   2,   2,   2,   2,   0,
     0,   0,   0,   0,   0,   0,   0,   0,
     0,   0,   0,   0,   0,   0,   0,   0,
     0,   0,   0,   0,   0,   0,   0,   0,
    -4,  -2,   0,   0,   0,   0,  -2,  -4,
    -4,  -2,   0,   0,   0,   0,  -2,  -4,
];

#[rustfmt::skip]
const QUEEN_MG_PST: [i32; 64] = [
    -20, -10, -10,  -5,  -5, -10, -10, -20,
    -10,   0,   0,   0,   0,   0,   0, -10,
    -10,   0,   5,   5,   5,   5,   0, -10,
     -5,   0,   5,   8,   8,   5,   0,  -5,
     -5,   0,   5,   8,   8,   5,   0,  -5,
    -10,   0,   5,   5,   5,   5,   0, -10,
    -10,   0,   0,   0,   0,   0,   0, -10,
    -20, -10, -10,  -5,  -5, -10, -10, -20,
];

#[rustfmt::skip]
const QUEEN_EG_PST: [i32; 64] = [
    -20, -10, -10,  -5,  -5, -10, -10, -20,
    -10,   0,   2,   2,   2,   2,   0, -10,
    -10,   2,   8,   8,   8,   8,   2, -10,
     -5,   2,   8,  12,  12,   8,   2,  -5,
     -5,   2,   8,  12,  12,   8,   2,  -5,
    -10,   2,   8,   8,   8,   8,   2, -10,
    -10,   0,   2,   2,   2,   2,   0, -10,
    -20, -10, -10,  -5,  -5, -10, -10, -20,
];

// No-castling King MG PST: reward back-rank shelter (c1..f1, b1/g1), penalize forward exposure.
#[rustfmt::skip]
const KING_MG_PST: [i32; 64] = [
    -55, -50, -45, -45, -45, -45, -50, -55,
    -50, -45, -40, -40, -40, -40, -45, -50,
    -40, -35, -30, -30, -30, -30, -35, -40,
    -30, -25, -20, -20, -20, -20, -25, -30,
    -20, -15, -12, -12, -12, -12, -15, -20,
    -12,  -8,  -6,  -6,  -6,  -6,  -8, -12,
      2,   8,  10,   6,   6,  10,   8,   2,
      4,  14,  18,  20,  20,  18,  14,   4,
];

#[rustfmt::skip]
const KING_EG_PST: [i32; 64] = [
    -40, -25, -15, -10, -10, -15, -25, -40,
    -25,  -5,   5,  10,  10,   5,  -5, -25,
    -15,   5,  18,  24,  24,  18,   5, -15,
    -10,  10,  24,  32,  32,  24,  10, -10,
    -10,  10,  24,  32,  32,  24,  10, -10,
    -15,   5,  18,  24,  24,  18,   5, -15,
    -25,  -5,   5,  10,  10,   5,  -5, -25,
    -40, -25, -15, -10, -10, -15, -25, -40,
];

const FILE_MASKS: [Bitboard; 8] = {
    let mut masks = [Bitboard::EMPTY; 8];
    let mut f = 0usize;
    while f < 8 {
        masks[f] = Bitboard(0x0101_0101_0101_0101u64 << f);
        f += 1;
    }
    masks
};

#[inline]
const fn pst_index(color: Color, sq: Square) -> usize {
    match color {
        Color::White => (sq.raw() ^ 56) as usize,
        Color::Black => sq.raw() as usize,
    }
}

#[inline]
const fn pst_scores(color: Color, piece: Piece, sq: Square) -> (i32, i32) {
    let idx = pst_index(color, sq);
    match piece {
        Piece::Pawn => (PAWN_MG_PST[idx], PAWN_EG_PST[idx]),
        Piece::Knight => (KNIGHT_MG_PST[idx], KNIGHT_EG_PST[idx]),
        Piece::Bishop => (BISHOP_MG_PST[idx], BISHOP_EG_PST[idx]),
        Piece::Rook => (ROOK_MG_PST[idx], ROOK_EG_PST[idx]),
        Piece::Queen => (QUEEN_MG_PST[idx], QUEEN_EG_PST[idx]),
        Piece::King => (KING_MG_PST[idx], KING_EG_PST[idx]),
    }
}

#[inline]
const fn promo_file_passed_scale(file: File) -> i32 {
    match variant::promotion_piece_for_file(file) {
        Piece::Queen => 125,
        Piece::Rook => 105,
        Piece::Bishop => 95,
        Piece::Knight => 85,
        Piece::Pawn | Piece::King => 100,
    }
}

#[inline]
fn passed_pawn_bonus(color: Color, sq: Square, enemy_pawns: Bitboard) -> (i32, i32) {
    const PASSED_MG: [i32; 8] = [0, 5, 10, 20, 38, 65, 105, 0];
    const PASSED_EG: [i32; 8] = [0, 10, 16, 30, 55, 95, 150, 0];

    let f = sq.file().index();
    let r = sq.rank().index();
    let mut adj_files = FILE_MASKS[f];
    if f > 0 {
        adj_files |= FILE_MASKS[f - 1];
    }
    if f < 7 {
        adj_files |= FILE_MASKS[f + 1];
    }

    let front_mask = match color {
        Color::White => {
            if r >= 7 {
                Bitboard::EMPTY
            } else {
                Bitboard(!0u64 << ((r + 1) * 8))
            }
        }
        Color::Black => {
            if r == 0 {
                Bitboard::EMPTY
            } else {
                Bitboard((1u64 << (r * 8)) - 1)
            }
        }
    };

    if (enemy_pawns & adj_files & front_mask).is_not_empty() {
        return (0, 0);
    }

    let rel_rank = match color {
        Color::White => r,
        Color::Black => 7 - r,
    };
    let scale = promo_file_passed_scale(sq.file());
    (
        (PASSED_MG[rel_rank] * scale) / 100,
        (PASSED_EG[rel_rank] * scale) / 100,
    )
}

#[inline]
fn pawn_attack_map(color: Color, pawns: Bitboard) -> Bitboard {
    let mut map = Bitboard::EMPTY;
    for sq in pawns {
        map |= attacks::pawn_attacks(color, sq);
    }
    map
}

#[inline]
const fn center_manhattan_dist(sq: Square) -> i32 {
    let f = sq.file().index() as i32;
    let r = sq.rank().index() as i32;
    let df = if f >= 4 { f - 4 } else { 3 - f };
    let dr = if r >= 4 { r - 4 } else { 3 - r };
    df + dr
}

#[inline]
const fn manhattan_dist(a: Square, b: Square) -> i32 {
    let df = a.file().index() as i32 - b.file().index() as i32;
    let dr = a.rank().index() as i32 - b.rank().index() as i32;
    df.abs() + dr.abs()
}

fn eval_king_safety(
    pos: &Position,
    color: Color,
    own_pawns: Bitboard,
    enemy_pawns: Bitboard,
) -> i32 {
    let Some(ksq) = pos.king_square(color) else {
        return 0;
    };
    let mut score = 0i32;
    let push_dr = variant::pawn_push_direction(color);
    let enemy = color.opposite();

    // Friendly pawn shield directly ahead of the king (crucial with no castling).
    if let Some(shield_rank) = ksq.try_offset(0, push_dr).map(Square::rank) {
        let kf = ksq.file().index() as i8;
        for df in -1..=1i8 {
            let nf = kf + df;
            if (0..8).contains(&nf) {
                let f = File::from_index(nf as u8).expect("valid file");
                let shield_sq = Square::from_coords(f, shield_rank);
                if own_pawns.contains(shield_sq) {
                    score += KING_SHIELD_BONUS;
                }
            }
        }
    }

    // Open-file danger when opponent retains major pieces.
    let enemy_majors = pos.color_piece_occupancy(enemy, Piece::Queen)
        | pos.color_piece_occupancy(enemy, Piece::Rook);
    if enemy_majors.is_not_empty() {
        let kf = ksq.file().index() as i8;
        for df in -1..=1i8 {
            let nf = kf + df;
            if (0..8).contains(&nf) {
                let fmask = FILE_MASKS[nf as usize];
                if (own_pawns & fmask).is_empty() {
                    let pen = if df == 0 {
                        KING_OPEN_FILE_PENALTY
                    } else {
                        KING_ADJ_OPEN_FILE_PENALTY
                    };
                    score += if (enemy_pawns & fmask).is_empty() {
                        pen
                    } else {
                        pen / 2
                    };
                }
            }
        }
    }

    score
}

/// Evaluates `pos` statically using the default NNUE evaluator (centipawns, side-to-move POV).
#[inline]
pub fn evaluate(pos: &Position) -> i32 {
    nnue::evaluate(pos)
}

/// Evaluates `pos` statically using the requested evaluation mode.
#[inline]
pub fn evaluate_with_mode(pos: &Position, mode: EvalMode) -> i32 {
    match mode {
        EvalMode::Nnue => nnue::evaluate(pos),
        EvalMode::Hce => evaluate_hce(pos),
    }
}

/// Hand-crafted tapered MG/EG evaluation in centipawns from `pos.side_to_move()`'s perspective.
pub fn evaluate_hce(pos: &Position) -> i32 {
    let occ = pos.occupancy();
    let mut mg = [0i32; 2];
    let mut eg = [0i32; 2];
    let mut phase = 0i32;
    let mut non_pawn_phase = [0i32; 2];

    let pawns = [
        pos.color_piece_occupancy(Color::White, Piece::Pawn),
        pos.color_piece_occupancy(Color::Black, Piece::Pawn),
    ];
    let pawn_atks = [
        pawn_attack_map(Color::White, pawns[0]),
        pawn_attack_map(Color::Black, pawns[1]),
    ];

    for color in Color::ALL {
        let ci = color.index();
        let opp = color.opposite();
        let oi = opp.index();
        let own_occ = pos.color_occupancy(color);
        let not_own = !own_occ;

        for piece in Piece::ALL {
            let pi = piece.index();
            let bb = pos.color_piece_occupancy(color, piece);
            for sq in bb {
                mg[ci] += MG_MATERIAL[pi];
                eg[ci] += EG_MATERIAL[pi];
                let (pmg, peg) = pst_scores(color, piece, sq);
                mg[ci] += pmg;
                eg[ci] += peg;

                let pw = PHASE_WEIGHTS[pi];
                phase += pw;
                non_pawn_phase[ci] += pw;

                match piece {
                    Piece::Pawn => {
                        let fmask = FILE_MASKS[sq.file().index()];
                        if (pawns[ci] & fmask).count() > 1 {
                            mg[ci] += DOUBLED_PAWN_PENALTY;
                            eg[ci] += DOUBLED_PAWN_PENALTY;
                        }
                        let mut adj = Bitboard::EMPTY;
                        let fi = sq.file().index();
                        if fi > 0 {
                            adj |= FILE_MASKS[fi - 1];
                        }
                        if fi < 7 {
                            adj |= FILE_MASKS[fi + 1];
                        }
                        if (pawns[ci] & adj).is_empty() {
                            mg[ci] += ISOLATED_PAWN_PENALTY;
                            eg[ci] += ISOLATED_PAWN_PENALTY;
                        }
                        let (pp_mg, pp_eg) = passed_pawn_bonus(color, sq, pawns[oi]);
                        mg[ci] += pp_mg;
                        eg[ci] += pp_eg;

                        // Mandatory-capture trap awareness: penalize only when a pawn attacks a
                        // pawn-defended enemy pawn (never penalize capturing a higher-value piece).
                        let pawn_caps = attacks::pawn_attacks(color, sq) & pawns[oi];
                        if pawn_caps.is_not_empty() && (pawn_caps & pawn_atks[oi]).is_not_empty() {
                            mg[ci] += MANDATORY_TRAP_PENALTY;
                            eg[ci] += MANDATORY_TRAP_PENALTY;
                        }
                    }
                    Piece::Knight => {
                        let mob = (attacks::knight_attacks(sq, occ) & not_own).count() as i32;
                        mg[ci] += (mob - 3) * 5;
                        eg[ci] += (mob - 3) * 4;
                    }
                    Piece::Bishop => {
                        let mob = (attacks::bishop_attacks(sq, occ) & not_own).count() as i32;
                        mg[ci] += (mob - 6) * 4;
                        eg[ci] += (mob - 6) * 4;
                    }
                    Piece::Rook => {
                        let mob = (attacks::rook_attacks(sq, occ) & not_own).count() as i32;
                        mg[ci] += (mob - 7) * 2;
                        eg[ci] += (mob - 7) * 3;
                        let fmask = FILE_MASKS[sq.file().index()];
                        if (pawns[ci] & fmask).is_empty() {
                            let bonus = if (pawns[oi] & fmask).is_empty() {
                                ROOK_OPEN_FILE_BONUS
                            } else {
                                ROOK_SEMI_OPEN_FILE_BONUS
                            };
                            mg[ci] += bonus;
                            eg[ci] += bonus / 2;
                        }
                    }
                    Piece::Queen => {
                        let mob = (attacks::queen_attacks(sq, occ) & not_own).count() as i32;
                        mg[ci] += (mob - 14) * 2;
                        eg[ci] += (mob - 14) * 2;
                    }
                    Piece::King => {}
                }
            }
        }

        if pos.color_piece_occupancy(color, Piece::Bishop).count() >= 2 {
            mg[ci] += BISHOP_PAIR_MG;
            eg[ci] += BISHOP_PAIR_EG;
        }

        mg[ci] += eval_king_safety(pos, color, pawns[ci], pawns[oi]);
    }

    let mg_score = mg[0] - mg[1];
    let mut eg_score = eg[0] - eg[1];

    // Mop-up bonus in winning low-material endgames (supports mate & stalemate-as-loss).
    if let (Some(wk), Some(bk)) = (pos.king_square(Color::White), pos.king_square(Color::Black)) {
        if eg_score >= 200 && non_pawn_phase[1] <= 2 {
            eg_score += center_manhattan_dist(bk) * 10 + (14 - manhattan_dist(wk, bk)) * 4;
        } else if eg_score <= -200 && non_pawn_phase[0] <= 2 {
            eg_score -= center_manhattan_dist(wk) * 10 + (14 - manhattan_dist(wk, bk)) * 4;
        }
    }

    let clamped_phase = phase.min(MAX_PHASE);
    let eg_phase = MAX_PHASE - clamped_phase;
    let white_score = (mg_score * clamped_phase + eg_score * eg_phase) / MAX_PHASE;

    let side_score = match pos.side_to_move() {
        Color::White => white_score,
        Color::Black => -white_score,
    };

    (side_score + TEMPO_BONUS).clamp(-TB_THRESHOLD + 1, TB_THRESHOLD - 1)
}

/// Applies non-tablebase endgame adjustments to a side-to-move static evaluation:
/// 1. Bare-king mop-up fallback in NNUE mode when outside loaded tablebase coverage.
/// 2. Smooth 50-move rule decay when `halfmove_clock >= 50` to encourage progress.
#[inline]
pub fn apply_endgame_adjustments(
    pos: &Position,
    stm_score: i32,
    mode: EvalMode,
    in_tb_range: bool,
) -> i32 {
    let mut score = stm_score;

    if mode == EvalMode::Nnue && !in_tb_range && score.abs() >= 250 {
        let us = pos.side_to_move();
        let winner = if score > 0 { us } else { us.opposite() };
        let loser = winner.opposite();
        if pos.color_occupancy(loser).count() == 1 {
            if let (Some(wk), Some(bk)) =
                (pos.king_square(Color::White), pos.king_square(Color::Black))
            {
                let loser_king = match loser {
                    Color::White => wk,
                    Color::Black => bk,
                };
                let bonus =
                    center_manhattan_dist(loser_king) * 12 + (14 - manhattan_dist(wk, bk)) * 5;
                if winner == us {
                    score += bonus;
                } else {
                    score -= bonus;
                }
            }
        }
    }

    let hmc = pos.halfmove_clock() as i32;
    if hmc >= 50 {
        let scale = 120 - hmc.min(100);
        score = (score * scale) / 70;
    }

    score.clamp(-TB_THRESHOLD + 1, TB_THRESHOLD - 1)
}
