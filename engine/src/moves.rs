use std::fmt;

use crate::types::{Piece, Square};

/// Compact 16-bit move encoding:
/// - bits 0..6:   from square (0..63)
/// - bits 6..12:  to square (0..63)
/// - bit 12:      is_capture
/// - bit 13:      is_promotion
/// - bits 14..15: promotion piece (0=N, 1=B, 2=R, 3=Q; always 0 when not promoting)
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Move(u16);

const FLAG_CAPTURE: u16 = 1 << 12;
const FLAG_PROMO: u16 = 1 << 13;
const PROMO_SHIFT: u16 = 14;

impl Move {
    pub const NONE: Move = Move(0);

    #[inline]
    pub const fn new_quiet(from: Square, to: Square) -> Move {
        Move((from.raw() as u16) | ((to.raw() as u16) << 6))
    }

    #[inline]
    pub const fn new_capture(from: Square, to: Square) -> Move {
        Move((from.raw() as u16) | ((to.raw() as u16) << 6) | FLAG_CAPTURE)
    }

    /// # Panics
    /// Panics if `promo` is `Piece::Pawn` or `Piece::King`.
    #[inline]
    pub const fn new_promotion(from: Square, to: Square, promo: Piece) -> Move {
        let code = encode_promo(promo);
        Move((from.raw() as u16) | ((to.raw() as u16) << 6) | FLAG_PROMO | (code << PROMO_SHIFT))
    }

    /// # Panics
    /// Panics if `promo` is `Piece::Pawn` or `Piece::King`.
    #[inline]
    pub const fn new_capture_promotion(from: Square, to: Square, promo: Piece) -> Move {
        let code = encode_promo(promo);
        Move(
            (from.raw() as u16)
                | ((to.raw() as u16) << 6)
                | FLAG_CAPTURE
                | FLAG_PROMO
                | (code << PROMO_SHIFT),
        )
    }

    #[inline]
    pub const fn raw(self) -> u16 {
        self.0
    }

    #[inline]
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn from(self) -> Square {
        Square::from_index_unchecked((self.0 & 0x3F) as u8)
    }

    #[inline]
    pub const fn to(self) -> Square {
        Square::from_index_unchecked(((self.0 >> 6) & 0x3F) as u8)
    }

    #[inline]
    pub const fn is_capture(self) -> bool {
        (self.0 & FLAG_CAPTURE) != 0
    }

    #[inline]
    pub const fn is_promotion(self) -> bool {
        (self.0 & FLAG_PROMO) != 0
    }

    #[inline]
    pub const fn promotion_piece(self) -> Option<Piece> {
        if !self.is_promotion() {
            return None;
        }
        Some(match (self.0 >> PROMO_SHIFT) & 0x3 {
            0 => Piece::Knight,
            1 => Piece::Bishop,
            2 => Piece::Rook,
            3 => Piece::Queen,
            _ => unreachable!(),
        })
    }

    /// Formats move in UCI coordinate notation, always including the explicit promotion suffix.
    pub fn to_uci(self) -> String {
        if let Some(promo) = self.promotion_piece() {
            format!("{}{}{}", self.from(), self.to(), promo.to_lower_char())
        } else {
            format!("{}{}", self.from(), self.to())
        }
    }
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_uci())
    }
}

#[inline]
const fn encode_promo(piece: Piece) -> u16 {
    match piece {
        Piece::Knight => 0,
        Piece::Bishop => 1,
        Piece::Rook => 2,
        Piece::Queen => 3,
        Piece::Pawn | Piece::King => panic!("invalid promotion piece"),
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ParsedUciMove {
    pub from: Square,
    pub to: Square,
    pub promotion: Option<Piece>,
}

/// Parses raw UCI coordinate syntax (`e2e4`, `a7a8r`, or bare promotion `a7a8`).
/// Rule validation against the destination file happens via `variant::resolve_uci_promotion`.
pub fn parse_uci_move_syntax(s: &str) -> Result<ParsedUciMove, String> {
    if !s.is_ascii() {
        return Err(format!("invalid non-ASCII UCI move: '{s}'"));
    }
    let bytes = s.as_bytes();
    if bytes.len() != 4 && bytes.len() != 5 {
        return Err(format!("invalid UCI move length: '{s}'"));
    }
    let from = Square::from_algebraic(&s[0..2])
        .ok_or_else(|| format!("invalid origin square in '{s}'"))?;
    let to = Square::from_algebraic(&s[2..4])
        .ok_or_else(|| format!("invalid destination square in '{s}'"))?;
    let promotion = if bytes.len() == 5 {
        let ch = bytes[4] as char;
        let p = Piece::from_promo_char(ch)
            .ok_or_else(|| format!("invalid promotion piece '{ch}' in '{s}'"))?;
        Some(p)
    } else {
        None
    };
    Ok(ParsedUciMove {
        from,
        to,
        promotion,
    })
}
