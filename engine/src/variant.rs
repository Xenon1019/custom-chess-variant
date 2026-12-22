use crate::types::{Bitboard, Color, File, GameStatus, Piece, Rank};

pub const ENGINE_NAME: &str = "Vanguard";
pub const ENGINE_VERSION: &str = "0.1.0";
pub const ENGINE_AUTHOR: &str = "Vanguard Authors";
pub const VARIANT_NAME: &str = "custom-variant";

/// Modified starting position: White King on d1, White Queen on e1; Black unchanged.
pub const STARTPOS_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1";

/// `(step1, step2, dest)` offsets for orthogonal 2-then-1 knight movement.
pub type KnightStep = ((i8, i8), (i8, i8), (i8, i8));

/// Orthogonal 2-then-1 knight step triples: `(step1, step2, dest)`.
/// Both `origin + step1` and `origin + step2` must be empty for the move to be legal.
pub const KNIGHT_STEPS: [KnightStep; 8] = [
    ((1, 0), (2, 0), (2, 1)),
    ((1, 0), (2, 0), (2, -1)),
    ((-1, 0), (-2, 0), (-2, 1)),
    ((-1, 0), (-2, 0), (-2, -1)),
    ((0, 1), (0, 2), (1, 2)),
    ((0, 1), (0, 2), (-1, 2)),
    ((0, -1), (0, -2), (1, -2)),
    ((0, -1), (0, -2), (-1, -2)),
];

/// Symmetric destination-file pawn promotion mapping for both colors.
#[inline]
pub const fn promotion_piece_for_file(file: File) -> Piece {
    match file {
        File::A | File::H => Piece::Rook,
        File::B | File::G => Piece::Knight,
        File::C | File::F => Piece::Bishop,
        File::D | File::E => Piece::Queen,
    }
}

/// Validates a UCI promotion request against the destination file rule.
/// `None` (bare move) auto-infers the file's piece; mismatched or invalid pieces return `Err`.
pub fn resolve_uci_promotion(
    dest_file: File,
    requested: Option<Piece>,
) -> Result<Piece, &'static str> {
    let expected = promotion_piece_for_file(dest_file);
    match requested {
        None => Ok(expected),
        Some(p) if p == expected => Ok(expected),
        Some(Piece::King) => Err("promotion to king is illegal"),
        Some(Piece::Pawn) => Err("promotion to pawn is illegal"),
        Some(_) => Err("promotion piece does not match destination file"),
    }
}

/// Forward rank step for pawns: `+1` for White, `-1` for Black (no double push).
#[inline]
pub const fn pawn_push_direction(color: Color) -> i8 {
    match color {
        Color::White => 1,
        Color::Black => -1,
    }
}

/// Back rank on which a pawn of `color` promotes.
#[inline]
pub const fn pawn_promotion_rank(color: Color) -> Rank {
    match color {
        Color::White => Rank::R8,
        Color::Black => Rank::R1,
    }
}

/// Per-pawn mandatory capture rule (pseudo-legal trigger): a pawn may push only if it attacks no enemy piece.
#[inline]
pub const fn pawn_can_push(has_pseudo_legal_capture: bool) -> bool {
    !has_pseudo_legal_capture
}

/// Bitboard form of the per-pawn mandatory capture rule: returns only pawns that attack no enemy piece.
#[inline]
pub const fn filter_pushable_pawns(pawns: Bitboard, pawns_with_capture: Bitboard) -> Bitboard {
    Bitboard(pawns.0 & !pawns_with_capture.0)
}

/// Terminal game status when `side_to_move` has no legal moves (stalemate also loses in Vanguard).
#[inline]
pub const fn status_when_no_legal_moves(side_to_move: Color, in_check: bool) -> GameStatus {
    let winner = side_to_move.opposite();
    if in_check {
        GameStatus::Checkmate { winner }
    } else {
        GameStatus::Stalemate { winner }
    }
}
