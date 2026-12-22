use std::error::Error;
use std::fmt;

use crate::board::Position;
use crate::types::{Color, File, Piece, Rank, Square};
use crate::zobrist;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FenError {
    WrongFieldCount(usize),
    WrongRankCount(usize),
    WrongFileCount { rank: u8, count: u8 },
    InvalidPieceChar(char),
    PawnOnBackRank(Square),
    InvalidKingCount { color: Color, count: u32 },
    TooManyPieces { color: Color, count: u32 },
    InvalidSideToMove(String),
    InvalidCastlingField(String),
    InvalidEnPassantField(String),
    InvalidHalfmoveClock(String),
    InvalidFullmoveNumber(String),
    OpponentInCheck,
}

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FenError::WrongFieldCount(n) => write!(f, "expected 6 FEN fields, got {n}"),
            FenError::WrongRankCount(n) => write!(f, "expected 8 ranks, got {n}"),
            FenError::WrongFileCount { rank, count } => {
                write!(f, "rank {rank} has {count} files instead of 8")
            }
            FenError::InvalidPieceChar(c) => write!(f, "invalid piece character '{c}'"),
            FenError::PawnOnBackRank(sq) => write!(f, "pawn cannot occupy back rank square {sq}"),
            FenError::InvalidKingCount { color, count } => {
                write!(f, "{color:?} must have exactly 1 king, got {count}")
            }
            FenError::TooManyPieces { color, count } => {
                write!(f, "{color:?} has too many pieces ({count} > 16)")
            }
            FenError::InvalidSideToMove(s) => write!(f, "invalid side to move '{s}'"),
            FenError::InvalidCastlingField(s) => write!(f, "invalid castling field '{s}'"),
            FenError::InvalidEnPassantField(s) => write!(f, "invalid en passant field '{s}'"),
            FenError::InvalidHalfmoveClock(s) => write!(f, "invalid halfmove clock '{s}'"),
            FenError::InvalidFullmoveNumber(s) => write!(f, "invalid fullmove number '{s}'"),
            FenError::OpponentInCheck => write!(f, "non-moving side's king is already in check"),
        }
    }
}

impl Error for FenError {}

impl Position {
    /// Parses a FEN string into a validated `Position`.
    /// Castling and en passant fields are syntax-checked and silently normalized to `-`.
    pub fn from_fen(fen: &str) -> Result<Position, FenError> {
        let fields: Vec<&str> = fen.split_whitespace().collect();
        if fields.len() != 6 {
            return Err(FenError::WrongFieldCount(fields.len()));
        }

        let mut pos = Position::empty();
        let ranks: Vec<&str> = fields[0].split('/').collect();
        if ranks.len() != 8 {
            return Err(FenError::WrongRankCount(ranks.len()));
        }

        for (r_idx, rank_str) in ranks.iter().enumerate() {
            let rank = Rank::from_index((7 - r_idx) as u8).expect("rank index 0..8");
            let mut file_idx = 0u8;
            for ch in rank_str.chars() {
                if let Some(skip) = ch.to_digit(10) {
                    if skip == 0 || skip > 8 {
                        return Err(FenError::InvalidPieceChar(ch));
                    }
                    file_idx = file_idx.saturating_add(skip as u8);
                    if file_idx > 8 {
                        return Err(FenError::WrongFileCount {
                            rank: 8 - r_idx as u8,
                            count: file_idx,
                        });
                    }
                } else if let Some((color, piece)) = Piece::from_fen_char(ch) {
                    if file_idx >= 8 {
                        return Err(FenError::WrongFileCount {
                            rank: 8 - r_idx as u8,
                            count: file_idx.saturating_add(1),
                        });
                    }
                    let file = File::from_index(file_idx).expect("file index 0..8");
                    let sq = Square::from_coords(file, rank);
                    if piece == Piece::Pawn && (rank == Rank::R1 || rank == Rank::R8) {
                        return Err(FenError::PawnOnBackRank(sq));
                    }
                    pos.put_piece(color, piece, sq);
                    file_idx += 1;
                } else {
                    return Err(FenError::InvalidPieceChar(ch));
                }
            }
            if file_idx != 8 {
                return Err(FenError::WrongFileCount {
                    rank: 8 - r_idx as u8,
                    count: file_idx,
                });
            }
        }

        for color in Color::ALL {
            let kcount = pos.color_piece_occupancy(color, Piece::King).count();
            if kcount != 1 {
                return Err(FenError::InvalidKingCount {
                    color,
                    count: kcount,
                });
            }
            let total = pos.color_occupancy(color).count();
            if total > 16 {
                return Err(FenError::TooManyPieces {
                    color,
                    count: total,
                });
            }
        }

        pos.side_to_move = match fields[1] {
            "w" => Color::White,
            "b" => Color::Black,
            other => return Err(FenError::InvalidSideToMove(other.to_string())),
        };

        validate_castling_syntax(fields[2])?;
        validate_ep_syntax(fields[3])?;

        if !is_ascii_digits(fields[4]) {
            return Err(FenError::InvalidHalfmoveClock(fields[4].to_string()));
        }
        pos.halfmove_clock = fields[4]
            .parse::<u16>()
            .map_err(|_| FenError::InvalidHalfmoveClock(fields[4].to_string()))?;

        if !is_ascii_digits(fields[5]) {
            return Err(FenError::InvalidFullmoveNumber(fields[5].to_string()));
        }
        pos.fullmove_number = fields[5]
            .parse::<u32>()
            .map_err(|_| FenError::InvalidFullmoveNumber(fields[5].to_string()))?;
        if pos.fullmove_number == 0 {
            return Err(FenError::InvalidFullmoveNumber(fields[5].to_string()));
        }

        if pos.is_in_check(pos.side_to_move.opposite()) {
            return Err(FenError::OpponentInCheck);
        }

        pos.hash = zobrist::compute_hash(&pos);
        pos.history.clear();
        Ok(pos)
    }

    /// Serializes position to FEN; castling and en passant fields are always `-`.
    pub fn to_fen(&self) -> String {
        let mut placement = String::with_capacity(64);
        for &rank in Rank::ALL.iter().rev() {
            let mut empty = 0u8;
            for &file in &File::ALL {
                let sq = Square::from_coords(file, rank);
                if let Some((color, piece)) = self.piece_at(sq) {
                    if empty > 0 {
                        placement.push((b'0' + empty) as char);
                        empty = 0;
                    }
                    placement.push(piece.to_char(color));
                } else {
                    empty += 1;
                }
            }
            if empty > 0 {
                placement.push((b'0' + empty) as char);
            }
            if rank != Rank::R1 {
                placement.push('/');
            }
        }
        let stm = match self.side_to_move {
            Color::White => 'w',
            Color::Black => 'b',
        };
        format!(
            "{placement} {stm} - - {} {}",
            self.halfmove_clock, self.fullmove_number
        )
    }
}

fn is_ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn validate_castling_syntax(field: &str) -> Result<(), FenError> {
    if field == "-" {
        return Ok(());
    }
    let mut seen = 0u8;
    for ch in field.chars() {
        let bit = match ch {
            'K' => 1,
            'Q' => 2,
            'k' => 4,
            'q' => 8,
            _ => return Err(FenError::InvalidCastlingField(field.to_string())),
        };
        if (seen & bit) != 0 {
            return Err(FenError::InvalidCastlingField(field.to_string()));
        }
        seen |= bit;
    }
    Ok(())
}

fn validate_ep_syntax(field: &str) -> Result<(), FenError> {
    if field == "-" {
        return Ok(());
    }
    let bytes = field.as_bytes();
    if bytes.len() == 2 && (b'a'..=b'h').contains(&bytes[0]) && (bytes[1] == b'3' || bytes[1] == b'6')
    {
        Ok(())
    } else {
        Err(FenError::InvalidEnPassantField(field.to_string()))
    }
}
