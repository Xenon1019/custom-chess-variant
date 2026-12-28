pub mod codec;
pub mod format;
pub mod index;
pub mod probe;

use std::fmt;

pub use codec::{
    compress_lz4_block, decompress_lz4_block, pack_wdl_base5, unpack_wdl_byte,
};
pub use format::{
    fnv1a_64, TableFileHeader, TableKind, BLOCK_RAW_SIZE, FLAG_HAS_DTZ_OVERFLOW, FLAG_HAS_PAWNS,
    FLAG_LZ4_BLOCKS, FLAG_SYMMETRIC_STM_FOLDED, HEADER_LEN, MAGIC_DTM, MAGIC_DTZ, MAGIC_WDL,
    TB_FORMAT_VERSION,
};
pub use index::{
    decode_state, encode_position, table_layout, DecodedState, MaterialKey, TableLayout,
};
pub use probe::{RandomAccessRead, RootTbFilter, TablebaseSet, TbSource};

/// Score assigned to a tablebase win at ply 0 (kept strictly below `MATE_THRESHOLD = 28_000`).
pub const TB_WIN_SCORE: i32 = 27_000;
/// Boundary above which scores are treated as ply-dependent TB/mate distances in TT.
pub const TB_THRESHOLD: i32 = 26_000;
/// Small centipawn nudge for cursed wins / blessed losses when the 50-move rule is active.
pub const TB_CURSED_SCORE: i32 = 5;

/// `.vtbm` raw byte encoding for drawn positions.
pub const DTM_DRAW_U8: u8 = 0;
/// `.vtbm` raw byte sentinel indicating lookup in the sorted overflow trailer (`dtm >= 254`).
pub const DTM_OVERFLOW_U8: u8 = 255;

/// 5-state 50-move-aware Win/Draw/Loss outcome from the side-to-move's perspective.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i8)]
pub enum Wdl {
    Loss = -2,
    BlessedLoss = -1,
    Draw = 0,
    CursedWin = 1,
    Win = 2,
}

impl Wdl {
    #[inline]
    pub const fn negate(self) -> Wdl {
        match self {
            Wdl::Loss => Wdl::Win,
            Wdl::BlessedLoss => Wdl::CursedWin,
            Wdl::Draw => Wdl::Draw,
            Wdl::CursedWin => Wdl::BlessedLoss,
            Wdl::Win => Wdl::Loss,
        }
    }

    #[inline]
    pub const fn to_packed_u8(self) -> u8 {
        match self {
            Wdl::Loss => 0,
            Wdl::BlessedLoss => 1,
            Wdl::Draw => 2,
            Wdl::CursedWin => 3,
            Wdl::Win => 4,
        }
    }

    #[inline]
    pub const fn from_packed_u8(v: u8) -> Option<Wdl> {
        match v {
            0 => Some(Wdl::Loss),
            1 => Some(Wdl::BlessedLoss),
            2 => Some(Wdl::Draw),
            3 => Some(Wdl::CursedWin),
            4 => Some(Wdl::Win),
            _ => None,
        }
    }

    #[inline]
    pub const fn from_i8(v: i8) -> Option<Wdl> {
        match v {
            -2 => Some(Wdl::Loss),
            -1 => Some(Wdl::BlessedLoss),
            0 => Some(Wdl::Draw),
            1 => Some(Wdl::CursedWin),
            2 => Some(Wdl::Win),
            _ => None,
        }
    }

    /// Maps cursed wins / blessed losses to decisive outcomes when 50-move rule is disabled.
    #[inline]
    pub const fn apply_50_move_rule(self, rule50: bool) -> Wdl {
        if rule50 {
            self
        } else {
            match self {
                Wdl::CursedWin => Wdl::Win,
                Wdl::BlessedLoss => Wdl::Loss,
                other => other,
            }
        }
    }
}

/// Combined WDL + DTZ50 probe result (DTZ is in plies to next zeroing move / mate / stalemate).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DtzProbe {
    pub wdl: Wdl,
    pub dtz: u16,
}

/// Pure Distance-to-Mate probe result (`wdl` is `Win`, `Draw`, or `Loss`; `dtm` is plies to checkmate/stalemate-loss).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DtmProbe {
    pub wdl: Wdl,
    pub dtm: u16,
}

impl DtmProbe {
    /// Constructs a decisive `DtmProbe` from its exact ply count (odd = Win, even = Loss).
    #[inline]
    pub const fn from_decisive_dtm(dtm: u16) -> Self {
        let wdl = if dtm & 1 == 1 { Wdl::Win } else { Wdl::Loss };
        Self { wdl, dtm }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TbError {
    Io(String),
    InvalidHeader(&'static str),
    CorruptChecksum(&'static str),
    InvalidBlock(&'static str),
    UnsupportedFormat(String),
}

impl fmt::Display for TbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TbError::Io(msg) => write!(f, "tablebase I/O error: {msg}"),
            TbError::InvalidHeader(msg) => write!(f, "invalid tablebase header: {msg}"),
            TbError::CorruptChecksum(msg) => write!(f, "tablebase checksum mismatch: {msg}"),
            TbError::InvalidBlock(msg) => write!(f, "invalid tablebase block: {msg}"),
            TbError::UnsupportedFormat(msg) => write!(f, "unsupported tablebase format: {msg}"),
        }
    }
}

impl std::error::Error for TbError {}
