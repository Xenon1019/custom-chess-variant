use crate::tb::{MaterialKey, TbError};

pub const MAGIC_WDL: [u8; 4] = *b"VTBW";
pub const MAGIC_DTZ: [u8; 4] = *b"VTBD";
pub const MAGIC_DTM: [u8; 4] = *b"VTBM";
pub const TB_FORMAT_VERSION: u16 = 1;
pub const HEADER_LEN: usize = 64;
pub const BLOCK_RAW_SIZE: u32 = 16_384;

pub const FLAG_SYMMETRIC_STM_FOLDED: u16 = 1 << 0;
pub const FLAG_HAS_PAWNS: u16 = 1 << 1;
pub const FLAG_LZ4_BLOCKS: u16 = 1 << 2;
pub const FLAG_HAS_DTZ_OVERFLOW: u16 = 1 << 3;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TableKind {
    Wdl = 0,
    Dtz = 1,
    Dtm = 2,
}

impl TableKind {
    #[inline]
    pub const fn magic(self) -> [u8; 4] {
        match self {
            TableKind::Wdl => MAGIC_WDL,
            TableKind::Dtz => MAGIC_DTZ,
            TableKind::Dtm => MAGIC_DTM,
        }
    }

    #[inline]
    pub const fn extension(self) -> &'static str {
        match self {
            TableKind::Wdl => "vtbw",
            TableKind::Dtz => "vtbd",
            TableKind::Dtm => "vtbm",
        }
    }
}

/// 64-byte little-endian binary header for `.vtbw` and `.vtbd` files.
///
/// Layout:
/// - `0..4`:   magic (`VTBW` or `VTBD`)
/// - `4..6`:   version (`u16`)
/// - `6..8`:   flags (`u16`)
/// - `8..18`:  material counts `[u8; 10]`
/// - `18..20`: reserved (`[0u8; 2]`)
/// - `20..24`: `block_raw_size` (`u32`, `16_384`)
/// - `24..32`: `num_states` (`u64`)
/// - `32..40`: `raw_bytes` (`u64`)
/// - `40..44`: `num_blocks` (`u32`)
/// - `44..48`: `overflow_entries` (`u32`)
/// - `48..56`: `header_fnv64` (`u64`: FNV-1a over `bytes[0..48]` + block offset table)
/// - `56..64`: `payload_fnv64` (`u64`: FNV-1a over compressed block payload + overflow trailer)
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TableFileHeader {
    pub kind: TableKind,
    pub version: u16,
    pub flags: u16,
    pub key: MaterialKey,
    pub block_raw_size: u32,
    pub num_states: u64,
    pub raw_bytes: u64,
    pub num_blocks: u32,
    pub overflow_entries: u32,
    pub header_fnv64: u64,
    pub payload_fnv64: u64,
}

impl TableFileHeader {
    pub fn to_bytes(&self) -> [u8; HEADER_LEN] {
        let mut buf = [0u8; HEADER_LEN];
        buf[0..4].copy_from_slice(&self.kind.magic());
        buf[4..6].copy_from_slice(&self.version.to_le_bytes());
        buf[6..8].copy_from_slice(&self.flags.to_le_bytes());
        buf[8..18].copy_from_slice(&self.key.counts);
        buf[20..24].copy_from_slice(&self.block_raw_size.to_le_bytes());
        buf[24..32].copy_from_slice(&self.num_states.to_le_bytes());
        buf[32..40].copy_from_slice(&self.raw_bytes.to_le_bytes());
        buf[40..44].copy_from_slice(&self.num_blocks.to_le_bytes());
        buf[44..48].copy_from_slice(&self.overflow_entries.to_le_bytes());
        buf[48..56].copy_from_slice(&self.header_fnv64.to_le_bytes());
        buf[56..64].copy_from_slice(&self.payload_fnv64.to_le_bytes());
        buf
    }

    pub fn from_bytes(buf: &[u8]) -> Result<Self, TbError> {
        if buf.len() < HEADER_LEN {
            return Err(TbError::InvalidHeader("file shorter than 64-byte header"));
        }
        let kind = match &buf[0..4] {
            b"VTBW" => TableKind::Wdl,
            b"VTBD" => TableKind::Dtz,
            b"VTBM" => TableKind::Dtm,
            _ => return Err(TbError::InvalidHeader("unrecognized magic bytes")),
        };
        let version = u16::from_le_bytes([buf[4], buf[5]]);
        if version != TB_FORMAT_VERSION {
            return Err(TbError::UnsupportedFormat(format!(
                "version {version} (expected {TB_FORMAT_VERSION})"
            )));
        }
        let flags = u16::from_le_bytes([buf[6], buf[7]]);
        let mut counts = [0u8; 10];
        counts.copy_from_slice(&buf[8..18]);
        let key = MaterialKey::from_raw_counts(counts)
            .ok_or(TbError::InvalidHeader("invalid or non-canonical material counts"))?;
        let block_raw_size = u32::from_le_bytes([buf[20], buf[21], buf[22], buf[23]]);
        if block_raw_size == 0 || !block_raw_size.is_power_of_two() || block_raw_size > 65_536 {
            return Err(TbError::InvalidHeader("invalid block_raw_size"));
        }
        let num_states = u64::from_le_bytes(buf[24..32].try_into().unwrap());
        let raw_bytes = u64::from_le_bytes(buf[32..40].try_into().unwrap());
        let num_blocks = u32::from_le_bytes(buf[40..44].try_into().unwrap());
        let overflow_entries = u32::from_le_bytes(buf[44..48].try_into().unwrap());
        let header_fnv64 = u64::from_le_bytes(buf[48..56].try_into().unwrap());
        let payload_fnv64 = u64::from_le_bytes(buf[56..64].try_into().unwrap());

        let expected_blocks = raw_bytes.div_ceil(block_raw_size as u64);
        if expected_blocks != num_blocks as u64 {
            return Err(TbError::InvalidHeader("num_blocks mismatch with raw_bytes"));
        }
        if kind == TableKind::Wdl && overflow_entries != 0 {
            return Err(TbError::InvalidHeader("WDL file cannot have overflow entries"));
        }

        Ok(Self {
            kind,
            version,
            flags,
            key,
            block_raw_size,
            num_states,
            raw_bytes,
            num_blocks,
            overflow_entries,
            header_fnv64,
            payload_fnv64,
        })
    }

    #[inline]
    pub const fn offset_table_bytes(&self) -> usize {
        (self.num_blocks as usize + 1) * 8
    }

    #[inline]
    pub const fn overflow_table_bytes(&self) -> u64 {
        (self.overflow_entries as u64) * 10
    }

    #[inline]
    pub fn raw_block_len(&self, block_idx: u32) -> usize {
        debug_assert!(block_idx < self.num_blocks);
        let start = (block_idx as u64) * (self.block_raw_size as u64);
        let remaining = self.raw_bytes.saturating_sub(start);
        remaining.min(self.block_raw_size as u64) as usize
    }
}

/// 64-bit FNV-1a hash (incremental update supported).
#[inline]
pub fn fnv1a_64(init: u64, bytes: &[u8]) -> u64 {
    let mut h = init;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

pub const FNV1A_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;

/// Computes `header_fnv64` over the first 48 header bytes followed by the raw offset table bytes.
pub fn compute_header_fnv64(header_prefix_48: &[u8], offset_table_bytes: &[u8]) -> u64 {
    let h = fnv1a_64(FNV1A_OFFSET_BASIS, header_prefix_48);
    fnv1a_64(h, offset_table_bytes)
}
