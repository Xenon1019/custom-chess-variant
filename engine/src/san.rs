use std::error::Error;
use std::fmt;

use crate::board::Position;
use crate::movegen::{self, MoveList};
use crate::moves::Move;
use crate::types::{Color, File, Piece, Rank, Square};
use crate::variant;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SanError {
    EmptyInput,
    CastlingNotAllowed,
    InvalidSyntax(String),
    InvalidPromotion(String),
    MissingPromotion,
    InvalidCheckSuffix,
    IllegalMove(String),
    AmbiguousMove(String),
}

impl fmt::Display for SanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SanError::EmptyInput => f.write_str("empty SAN move"),
            SanError::CastlingNotAllowed => f.write_str("castling is prohibited in Vanguard"),
            SanError::InvalidSyntax(s) => write!(f, "invalid SAN syntax: '{s}'"),
            SanError::InvalidPromotion(s) => write!(f, "invalid SAN promotion: '{s}'"),
            SanError::MissingPromotion => f.write_str("missing promotion suffix in SAN move"),
            SanError::InvalidCheckSuffix => f.write_str("check/mate suffix does not match position"),
            SanError::IllegalMove(s) => write!(f, "illegal SAN move: '{s}'"),
            SanError::AmbiguousMove(s) => write!(f, "ambiguous SAN move: '{s}'"),
        }
    }
}

impl Error for SanError {}

impl Position {
    pub fn format_san(&self, mv: Move) -> Result<String, SanError> {
        format_san(self, mv)
    }

    pub fn parse_san(&self, input: &str) -> Result<Move, SanError> {
        parse_san(self, input)
    }
}

/// Formats a legal move in Standard Algebraic Notation (SAN).
///
/// Uses `+` for check, `#` for checkmate, and no suffix for stalemate.
/// Disambiguation reflects actual Vanguard legal moves (blocked knights do not disambiguate).
pub fn format_san(pos: &Position, mv: Move) -> Result<String, SanError> {
    let legal = pos.legal_moves();
    format_san_with_legal(pos, mv, &legal)
}

/// Formats a legal move in SAN using a precomputed list of legal moves for `pos`.
///
/// Avoids regenerating legal moves when formatting multiple moves from the same position.
pub fn format_san_with_legal(
    pos: &Position,
    mv: Move,
    legal: &MoveList,
) -> Result<String, SanError> {
    if !legal.contains(mv) {
        return Err(SanError::IllegalMove(mv.to_uci()));
    }

    let (us, piece) = pos
        .piece_at(mv.from())
        .ok_or_else(|| SanError::IllegalMove(mv.to_uci()))?;

    let mut out = String::with_capacity(8);

    if piece == Piece::Pawn {
        if mv.is_capture() {
            out.push(mv.from().file().to_char());
            out.push('x');
        }
        out.push(mv.to().file().to_char());
        out.push(mv.to().rank().to_char());
        if let Some(promo) = mv.promotion_piece() {
            out.push('=');
            out.push(promo.to_char(Color::White));
        }
    } else {
        out.push(piece.to_char(Color::White));

        let mut same_piece_exists = false;
        let mut same_file = false;
        let mut same_rank = false;

        for &other in legal {
            if other.to() == mv.to()
                && other.from() != mv.from()
                && pos.piece_at(other.from()) == Some((us, piece))
            {
                same_piece_exists = true;
                if other.from().file() == mv.from().file() {
                    same_file = true;
                }
                if other.from().rank() == mv.from().rank() {
                    same_rank = true;
                }
            }
        }

        if same_piece_exists {
            if !same_file {
                out.push(mv.from().file().to_char());
            } else if !same_rank {
                out.push(mv.from().rank().to_char());
            } else {
                out.push(mv.from().file().to_char());
                out.push(mv.from().rank().to_char());
            }
        }

        if mv.is_capture() {
            out.push('x');
        }
        out.push(mv.to().file().to_char());
        out.push(mv.to().rank().to_char());
    }

    let mut next = pos.clone_board_only();
    next.make_move(mv);
    let opp = next.side_to_move();
    if next.is_in_check(opp) {
        if !movegen::has_legal_moves(&mut next) {
            out.push('#');
        } else {
            out.push('+');
        }
    }

    Ok(out)
}

/// Parses a Standard Algebraic Notation (SAN) move against the legal moves of `pos`.
///
/// Rejects castling, wrong/missing promotion suffixes, invalid check/mate suffixes
/// (including `#`/`+` on stalemate), and ambiguous moves.
pub fn parse_san(pos: &Position, input: &str) -> Result<Move, SanError> {
    let trimmed = input.trim_ascii();
    if trimmed.is_empty() {
        return Err(SanError::EmptyInput);
    }
    if !trimmed.is_ascii() {
        return Err(SanError::InvalidSyntax(trimmed.to_string()));
    }

    let (body, suffix) = if let Some(rest) = trimmed.strip_suffix('#') {
        (rest, Some('#'))
    } else if let Some(rest) = trimmed.strip_suffix('+') {
        (rest, Some('+'))
    } else {
        (trimmed, None)
    };

    if body.is_empty() {
        return Err(SanError::InvalidSyntax(trimmed.to_string()));
    }

    if matches!(body, "O-O" | "O-O-O" | "0-0" | "0-0-0") {
        return Err(SanError::CastlingNotAllowed);
    }

    let (core, promo) = if let Some(eq_idx) = body.find('=') {
        if eq_idx + 2 != body.len() {
            return Err(SanError::InvalidPromotion(trimmed.to_string()));
        }
        let promo_ch = body.as_bytes()[eq_idx + 1] as char;
        let promo_piece = match promo_ch {
            'N' => Piece::Knight,
            'B' => Piece::Bishop,
            'R' => Piece::Rook,
            'Q' => Piece::Queen,
            _ => return Err(SanError::InvalidPromotion(trimmed.to_string())),
        };
        (&body[..eq_idx], Some(promo_piece))
    } else {
        (body, None)
    };

    if core.len() < 2 {
        return Err(SanError::InvalidSyntax(trimmed.to_string()));
    }

    let bytes = core.as_bytes();
    let (piece, rest) = match bytes[0] {
        b'N' => (Piece::Knight, &core[1..]),
        b'B' => (Piece::Bishop, &core[1..]),
        b'R' => (Piece::Rook, &core[1..]),
        b'Q' => (Piece::Queen, &core[1..]),
        b'K' => (Piece::King, &core[1..]),
        b'a'..=b'h' => (Piece::Pawn, core),
        _ => return Err(SanError::InvalidSyntax(trimmed.to_string())),
    };

    if piece != Piece::Pawn && promo.is_some() {
        return Err(SanError::InvalidPromotion(trimmed.to_string()));
    }

    if rest.len() < 2 {
        return Err(SanError::InvalidSyntax(trimmed.to_string()));
    }

    let to_str = &rest[rest.len() - 2..];
    let to = Square::from_algebraic(to_str)
        .ok_or_else(|| SanError::InvalidSyntax(trimmed.to_string()))?;

    let prefix = &rest[..rest.len() - 2];
    let (explicit_capture, disambig) = if let Some(stripped) = prefix.strip_suffix('x') {
        (true, stripped)
    } else {
        if prefix.contains('x') {
            return Err(SanError::InvalidSyntax(trimmed.to_string()));
        }
        (false, prefix)
    };

    let (disambig_file, disambig_rank) = if piece == Piece::Pawn {
        if explicit_capture {
            if disambig.len() != 1 {
                return Err(SanError::InvalidSyntax(trimmed.to_string()));
            }
            let f = parse_file_byte(disambig.as_bytes()[0])
                .ok_or_else(|| SanError::InvalidSyntax(trimmed.to_string()))?;
            (Some(f), None)
        } else {
            if !disambig.is_empty() {
                return Err(SanError::InvalidSyntax(trimmed.to_string()));
            }
            (None, None)
        }
    } else {
        match disambig.as_bytes() {
            [] => (None, None),
            [f] => {
                if let Some(file) = parse_file_byte(*f) {
                    (Some(file), None)
                } else if let Some(rank) = parse_rank_byte(*f) {
                    (None, Some(rank))
                } else {
                    return Err(SanError::InvalidSyntax(trimmed.to_string()));
                }
            }
            [f, r] => {
                let file = parse_file_byte(*f)
                    .ok_or_else(|| SanError::InvalidSyntax(trimmed.to_string()))?;
                let rank = parse_rank_byte(*r)
                    .ok_or_else(|| SanError::InvalidSyntax(trimmed.to_string()))?;
                (Some(file), Some(rank))
            }
            _ => return Err(SanError::InvalidSyntax(trimmed.to_string())),
        }
    };

    let us = pos.side_to_move();
    if piece == Piece::Pawn && to.rank() == variant::pawn_promotion_rank(us) {
        let Some(p) = promo else {
            return Err(SanError::MissingPromotion);
        };
        if variant::resolve_uci_promotion(to.file(), Some(p)).is_err() {
            return Err(SanError::InvalidPromotion(trimmed.to_string()));
        }
    } else if promo.is_some() {
        return Err(SanError::InvalidPromotion(trimmed.to_string()));
    }

    let legal = pos.legal_moves();
    let mut matched: Option<Move> = None;

    for &mv in &legal {
        if mv.to() != to {
            continue;
        }
        if mv.is_capture() != explicit_capture {
            continue;
        }
        if mv.promotion_piece() != promo {
            continue;
        }
        if pos.piece_at(mv.from()) != Some((us, piece)) {
            continue;
        }
        if let Some(f) = disambig_file {
            if mv.from().file() != f {
                continue;
            }
        }
        if let Some(r) = disambig_rank {
            if mv.from().rank() != r {
                continue;
            }
        }
        if matched.is_some() {
            return Err(SanError::AmbiguousMove(trimmed.to_string()));
        }
        matched = Some(mv);
    }

    let mv = matched.ok_or_else(|| SanError::IllegalMove(trimmed.to_string()))?;

    if let Some(suf) = suffix {
        let mut next = pos.clone_board_only();
        next.make_move(mv);
        let opp = next.side_to_move();
        let in_check = next.is_in_check(opp);
        let has_moves = movegen::has_legal_moves(&mut next);
        let valid = match suf {
            '#' => in_check && !has_moves,
            '+' => in_check && has_moves,
            _ => false,
        };
        if !valid {
            return Err(SanError::InvalidCheckSuffix);
        }
    }

    Ok(mv)
}

#[inline]
fn parse_file_byte(b: u8) -> Option<File> {
    if (b'a'..=b'h').contains(&b) {
        File::from_index(b - b'a')
    } else {
        None
    }
}

#[inline]
fn parse_rank_byte(b: u8) -> Option<Rank> {
    if (b'1'..=b'8').contains(&b) {
        Rank::from_index(b - b'1')
    } else {
        None
    }
}
