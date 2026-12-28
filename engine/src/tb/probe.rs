use std::collections::HashMap;
use std::sync::Mutex;

#[cfg(not(target_arch = "wasm32"))]
use std::fs::{self, File};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use crate::board::Position;
use crate::movegen::MoveList;
use crate::moves::Move;
use crate::search::{MATE_SCORE, MATE_THRESHOLD};
use crate::tb::codec::{decompress_lz4_block, unpack_wdl_byte};
use crate::tb::format::{
    compute_header_fnv64, fnv1a_64, TableFileHeader, TableKind, BLOCK_RAW_SIZE,
    FNV1A_OFFSET_BASIS, HEADER_LEN,
};
use crate::tb::index::{table_layout, MaterialKey};
use crate::tb::{
    DtmProbe, DtzProbe, TbError, Wdl, DTM_DRAW_U8, DTM_OVERFLOW_U8, TB_CURSED_SCORE, TB_THRESHOLD,
    TB_WIN_SCORE,
};
use crate::types::Piece;

/// Maximum decompressed block cache size (~32 MiB = 2,048 * 16 KiB blocks).
const CACHE_SETS: usize = 64;
const CACHE_WAYS: usize = 32;

/// Random-access byte source trait enabling host-provided streaming backends (e.g. Web Worker `FileReaderSync`).
pub trait RandomAccessRead: Send + Sync {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn read_exact_at(&self, offset: u64, dst: &mut [u8]) -> Result<(), TbError>;
}

/// Backing storage for one `.vtbw` or `.vtbd` table.
pub enum TbSource {
    /// Full file bytes held in RAM (cross-platform including `wasm32`; auto-used for 3-4 men WDL).
    Memory(Box<[u8]>),
    /// Host-provided synchronous random-access reader (cross-platform including `wasm32`).
    Custom(Box<dyn RandomAccessRead>),
    /// Random-access OS file handle (`read_exact_at` on Unix, `seek_read` on Windows).
    #[cfg(not(target_arch = "wasm32"))]
    File {
        #[cfg(any(unix, windows))]
        file: File,
        #[cfg(not(any(unix, windows)))]
        file: Mutex<File>,
        len: u64,
    },
}

impl TbSource {
    #[inline]
    pub fn len(&self) -> u64 {
        match self {
            TbSource::Memory(bytes) => bytes.len() as u64,
            TbSource::Custom(reader) => reader.len(),
            #[cfg(not(target_arch = "wasm32"))]
            TbSource::File { len, .. } => *len,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn read_exact_at(&self, offset: u64, dst: &mut [u8]) -> Result<(), TbError> {
        let end = offset
            .checked_add(dst.len() as u64)
            .ok_or(TbError::InvalidBlock("offset overflow"))?;
        if end > self.len() {
            return Err(TbError::InvalidBlock("read past end of tablebase file"));
        }
        match self {
            TbSource::Memory(bytes) => {
                dst.copy_from_slice(&bytes[offset as usize..end as usize]);
                Ok(())
            }
            TbSource::Custom(reader) => reader.read_exact_at(offset, dst),
            #[cfg(all(not(target_arch = "wasm32"), unix))]
            TbSource::File { file, .. } => {
                use std::os::unix::fs::FileExt;
                file.read_exact_at(dst, offset)
                    .map_err(|e| TbError::Io(e.to_string()))
            }
            #[cfg(all(not(target_arch = "wasm32"), windows))]
            TbSource::File { file, .. } => {
                use std::os::windows::fs::FileExt;
                let mut pos = 0usize;
                while pos < dst.len() {
                    let n = file
                        .seek_read(&mut dst[pos..], offset + pos as u64)
                        .map_err(|e| TbError::Io(e.to_string()))?;
                    if n == 0 {
                        return Err(TbError::Io("unexpected EOF in seek_read".to_string()));
                    }
                    pos += n;
                }
                Ok(())
            }
            #[cfg(all(not(target_arch = "wasm32"), not(any(unix, windows))))]
            TbSource::File { file, .. } => {
                use std::io::{Read, Seek, SeekFrom};
                let mut guard = file.lock().map_err(|_| TbError::Io("file lock poisoned".into()))?;
                guard
                    .seek(SeekFrom::Start(offset))
                    .map_err(|e| TbError::Io(e.to_string()))?;
                guard
                    .read_exact(dst)
                    .map_err(|e| TbError::Io(e.to_string()))
            }
        }
    }
}

/// Parsed and validated `.vtbw` or `.vtbd` table handle.
pub struct LoadedTable {
    pub header: TableFileHeader,
    offsets: Box<[u64]>,
    overflow: Box<[(u64, u16)]>,
    source: TbSource,
    slot_id: u16,
}

impl LoadedTable {
    pub fn from_source(
        source: TbSource,
        expected_kind: TableKind,
        slot_id: u16,
        verify_payload: bool,
    ) -> Result<Self, TbError> {
        let mut hdr_bytes = [0u8; HEADER_LEN];
        source.read_exact_at(0, &mut hdr_bytes)?;
        let header = TableFileHeader::from_bytes(&hdr_bytes)?;
        if header.kind != expected_kind {
            return Err(TbError::InvalidHeader("unexpected table kind"));
        }

        let layout = table_layout(header.key);
        if header.num_states != layout.num_states {
            return Err(TbError::InvalidHeader("num_states mismatch with table layout"));
        }
        let expected_raw = match expected_kind {
            TableKind::Wdl => layout.num_states.div_ceil(3),
            TableKind::Dtz | TableKind::Dtm => layout.num_states,
        };
        if header.raw_bytes != expected_raw {
            return Err(TbError::InvalidHeader("raw_bytes mismatch with table layout"));
        }

        let off_bytes_len = header.offset_table_bytes();
        let mut off_raw = vec![0u8; off_bytes_len];
        source.read_exact_at(HEADER_LEN as u64, &mut off_raw)?;

        let calc_hdr_fnv = compute_header_fnv64(&hdr_bytes[0..48], &off_raw);
        if calc_hdr_fnv != header.header_fnv64 {
            return Err(TbError::CorruptChecksum("header/offset table FNV-1a mismatch"));
        }

        let num_offsets = header.num_blocks as usize + 1;
        let mut offsets = Vec::with_capacity(num_offsets);
        let payload_start = (HEADER_LEN + off_bytes_len) as u64;
        for &chunk in off_raw.as_chunks::<8>().0 {
            offsets.push(u64::from_le_bytes(chunk));
        }
        if offsets.first().copied() != Some(payload_start) {
            return Err(TbError::InvalidHeader("first block offset mismatch"));
        }
        let payload_end = *offsets.last().unwrap();
        let overflow_bytes = header.overflow_table_bytes();
        let expected_file_len = payload_end
            .checked_add(overflow_bytes)
            .ok_or(TbError::InvalidHeader("file length overflow"))?;
        if expected_file_len != source.len() {
            return Err(TbError::InvalidHeader("file size mismatch with offset table"));
        }
        for w in offsets.windows(2) {
            if w[1] < w[0] {
                return Err(TbError::InvalidHeader("non-monotonic block offsets"));
            }
        }

        let mut overflow = Vec::with_capacity(header.overflow_entries as usize);
        if header.overflow_entries > 0 {
            let mut ov_raw = vec![0u8; overflow_bytes as usize];
            source.read_exact_at(payload_end, &mut ov_raw)?;
            for &chunk in ov_raw.as_chunks::<10>().0 {
                let idx = u64::from_le_bytes(chunk[0..8].try_into().unwrap());
                let dtz = u16::from_le_bytes([chunk[8], chunk[9]]);
                overflow.push((idx, dtz));
            }
        }

        if verify_payload {
            let mut hash = FNV1A_OFFSET_BASIS;
            let mut pos = payload_start;
            let mut buf = vec![0u8; 65_536];
            while pos < expected_file_len {
                let take = ((expected_file_len - pos) as usize).min(buf.len());
                source.read_exact_at(pos, &mut buf[..take])?;
                hash = fnv1a_64(hash, &buf[..take]);
                pos += take as u64;
            }
            if hash != header.payload_fnv64 {
                return Err(TbError::CorruptChecksum("payload FNV-1a mismatch"));
            }
        }

        Ok(Self {
            header,
            offsets: offsets.into_boxed_slice(),
            overflow: overflow.into_boxed_slice(),
            source,
            slot_id,
        })
    }

    fn read_block(&self, block_idx: u32, dst: &mut [u8]) -> Result<usize, TbError> {
        let b = block_idx as usize;
        if b >= self.header.num_blocks as usize {
            return Err(TbError::InvalidBlock("block_idx out of range"));
        }
        let start = self.offsets[b];
        let end = self.offsets[b + 1];
        let comp_len = (end - start) as usize;
        let raw_len = self.header.raw_block_len(block_idx);
        if comp_len == raw_len {
            self.source.read_exact_at(start, &mut dst[..raw_len])?;
            return Ok(raw_len);
        }
        let mut comp_buf = vec![0u8; comp_len];
        self.source.read_exact_at(start, &mut comp_buf)?;
        let decoded = decompress_lz4_block(&comp_buf, &mut dst[..raw_len])?;
        if decoded != raw_len {
            return Err(TbError::InvalidBlock("LZ4 decoded length mismatch"));
        }
        Ok(raw_len)
    }

    #[inline]
    fn lookup_overflow_u16(&self, state_idx: u64) -> Option<u16> {
        self.overflow
            .binary_search_by_key(&state_idx, |&(idx, _)| idx)
            .ok()
            .map(|pos| self.overflow[pos].1)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct CacheTag {
    slot_id: u16,
    kind: TableKind,
    block_idx: u32,
}

struct CacheEntry {
    tag: Option<CacheTag>,
    data: Box<[u8]>,
}

struct CacheSet {
    entries: Vec<CacheEntry>,
    next_victim: usize,
}

impl CacheSet {
    fn new() -> Self {
        let mut entries = Vec::with_capacity(CACHE_WAYS);
        for _ in 0..CACHE_WAYS {
            entries.push(CacheEntry {
                tag: None,
                data: Vec::new().into_boxed_slice(),
            });
        }
        Self {
            entries,
            next_victim: 0,
        }
    }
}

struct BlockCache {
    sets: Vec<Mutex<CacheSet>>,
}

impl BlockCache {
    fn new() -> Self {
        let mut sets = Vec::with_capacity(CACHE_SETS);
        for _ in 0..CACHE_SETS {
            sets.push(Mutex::new(CacheSet::new()));
        }
        Self { sets }
    }

    fn read_byte(&self, table: &LoadedTable, byte_offset: u64) -> Result<u8, TbError> {
        let block_size = table.header.block_raw_size as u64;
        let block_idx = (byte_offset / block_size) as u32;
        let in_block = (byte_offset % block_size) as usize;
        let kind = table.header.kind;
        let tag = CacheTag {
            slot_id: table.slot_id,
            kind,
            block_idx,
        };
        let set_idx = ((block_idx as usize)
            .wrapping_mul(31)
            .wrapping_add(table.slot_id as usize)
            .wrapping_add((kind as usize) * 17))
            % CACHE_SETS;

        // Fast path: check cache hit.
        if let Ok(guard) = self.sets[set_idx].lock() {
            for entry in &guard.entries {
                if entry.tag == Some(tag) {
                    return Ok(entry.data[in_block]);
                }
            }
        }

        // Cache miss: decompress outside the set mutex so other threads stay unblocked.
        let mut buf = vec![0u8; BLOCK_RAW_SIZE as usize];
        let raw_len = table.read_block(block_idx, &mut buf)?;
        let val = buf[in_block];
        buf.truncate(raw_len);

        if let Ok(mut guard) = self.sets[set_idx].lock() {
            // Avoid inserting a duplicate if another thread raced us.
            for entry in &guard.entries {
                if entry.tag == Some(tag) {
                    return Ok(val);
                }
            }
            let victim = guard.next_victim;
            guard.next_victim = (victim + 1) % CACHE_WAYS;
            guard.entries[victim] = CacheEntry {
                tag: Some(tag),
                data: buf.into_boxed_slice(),
            };
        }
        Ok(val)
    }
}

struct TablePair {
    layout: std::sync::Arc<crate::tb::index::TableLayout>,
    wdl: Option<LoadedTable>,
    dtz: Option<LoadedTable>,
    dtm: Option<LoadedTable>,
}

/// Collection of loaded `.vtbw` (WDL), `.vtbd` (DTZ50), and optional `.vtbm` (DTM) tables with a shared 32 MiB block cache.
pub struct TablebaseSet {
    tables: HashMap<MaterialKey, TablePair>,
    max_wdl_men: u32,
    max_dtz_men: u32,
    max_dtm_men: u32,
    cache: BlockCache,
}

/// Outcome of Stockfish-style Stage 1 root DTZ50/WDL/DTM move filtering.
#[derive(Clone, Debug)]
pub struct RootTbFilter {
    pub filtered_moves: MoveList,
    pub best_wdl: Wdl,
    pub best_dtz: Option<u16>,
    pub best_dtm: Option<u16>,
    pub probes: u64,
}

impl RootTbFilter {
    /// Maps the proven root TB outcome into the search score space.
    /// Emits exact mate scores (`MATE_SCORE - dtm` / `-MATE_SCORE + dtm`) when a 50-move-safe
    /// DTM is available; otherwise stays strictly inside `(TB_THRESHOLD, MATE_THRESHOLD)`.
    pub fn root_score(&self) -> i32 {
        const MAX_DTZ_PENALTY: i32 = TB_WIN_SCORE - TB_THRESHOLD - 1;
        const MAX_MATE_PLIES: u16 = (MATE_SCORE - MATE_THRESHOLD) as u16;
        if let Some(dtm) = self.best_dtm {
            if dtm <= MAX_MATE_PLIES {
                match self.best_wdl {
                    Wdl::Win => return MATE_SCORE - i32::from(dtm),
                    Wdl::Loss => return -MATE_SCORE + i32::from(dtm),
                    _ => {}
                }
            }
        }
        let pen = i32::from(self.best_dtz.unwrap_or(0)).min(MAX_DTZ_PENALTY);
        match self.best_wdl {
            Wdl::Win => TB_WIN_SCORE - pen,
            Wdl::Loss => -TB_WIN_SCORE + pen,
            Wdl::CursedWin => TB_CURSED_SCORE,
            Wdl::BlessedLoss => -TB_CURSED_SCORE,
            Wdl::Draw => 0,
        }
    }
}

impl TablebaseSet {
    pub fn empty() -> Self {
        Self {
            tables: HashMap::new(),
            max_wdl_men: 0,
            max_dtz_men: 0,
            max_dtm_men: 0,
            cache: BlockCache::new(),
        }
    }

    /// Loads tablebase sources (in-memory or custom streaming readers; cross-platform including `wasm32`).
    pub fn from_sources(
        sources: Vec<(TableKind, TbSource)>,
        verify_payload: bool,
    ) -> Result<Self, TbError> {
        let mut set = Self::empty();
        let mut next_slot = 0u16;
        for (kind, source) in sources {
            let loaded = LoadedTable::from_source(source, kind, next_slot, verify_payload)?;
            next_slot = next_slot.wrapping_add(1);
            set.insert_loaded(loaded);
        }
        Ok(set)
    }

    /// Loads in-memory `.vtbw` / `.vtbd` byte buffers (cross-platform including `wasm32`).
    pub fn from_memory_buffers(
        buffers: Vec<(TableKind, Box<[u8]>)>,
        verify_payload: bool,
    ) -> Result<Self, TbError> {
        let sources = buffers
            .into_iter()
            .map(|(kind, bytes)| (kind, TbSource::Memory(bytes)))
            .collect();
        Self::from_sources(sources, verify_payload)
    }

    fn insert_loaded(&mut self, loaded: LoadedTable) {
        let key = loaded.header.key;
        let men = key.men();
        let entry = self.tables.entry(key).or_insert_with(|| TablePair {
            layout: table_layout(key),
            wdl: None,
            dtz: None,
            dtm: None,
        });
        match loaded.header.kind {
            TableKind::Wdl => {
                self.max_wdl_men = self.max_wdl_men.max(men);
                entry.wdl = Some(loaded);
            }
            TableKind::Dtz => {
                self.max_dtz_men = self.max_dtz_men.max(men);
                entry.dtz = Some(loaded);
            }
            TableKind::Dtm => {
                self.max_dtm_men = self.max_dtm_men.max(men);
                entry.dtm = Some(loaded);
            }
        }
    }

    /// Opens all `.vtbw` and `.vtbd` files across one or more directories separated by `:` (Unix) or `;` (Windows).
    /// Automatically preloads 3–4 men `.vtbw` tables into RAM for zero-syscall probing.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_paths(path_list: &str) -> Result<Self, TbError> {
        let sep = if cfg!(windows) { ';' } else { ':' };
        let mut set = Self::empty();
        let mut next_slot = 0u16;

        for raw_dir in path_list.split(sep) {
            let dir = raw_dir.trim();
            if dir.is_empty() || dir == "<empty>" {
                continue;
            }
            let path = Path::new(dir);
            if !path.is_dir() {
                return Err(TbError::Io(format!("directory not found: '{dir}'")));
            }
            let entries = fs::read_dir(path).map_err(|e| TbError::Io(e.to_string()))?;
            for entry in entries {
                let entry = entry.map_err(|e| TbError::Io(e.to_string()))?;
                let fpath = entry.path();
                if !fpath.is_file() {
                    continue;
                }
                let ext = match fpath.extension().and_then(|e| e.to_str()) {
                    Some(e) => e,
                    None => continue,
                };
                let kind = match ext {
                    "vtbw" => TableKind::Wdl,
                    "vtbd" => TableKind::Dtz,
                    "vtbm" => TableKind::Dtm,
                    _ => continue,
                };
                let stem = match fpath.file_stem().and_then(|s| s.to_str()) {
                    Some(s) => s,
                    None => continue,
                };
                let Some(key) = MaterialKey::from_name(stem) else {
                    continue;
                };

                // Preload 3–4 men WDL tables and 3-men DTM tables into RAM for zero-syscall probing.
                let preload = (kind == TableKind::Wdl && key.men() <= 4)
                    || (kind == TableKind::Dtm && key.men() <= 3);
                let source = if preload {
                    let bytes = fs::read(&fpath).map_err(|e| TbError::Io(e.to_string()))?;
                    TbSource::Memory(bytes.into_boxed_slice())
                } else {
                    let file = File::open(&fpath).map_err(|e| TbError::Io(e.to_string()))?;
                    let len = file
                        .metadata()
                        .map_err(|e| TbError::Io(e.to_string()))?
                        .len();
                    #[cfg(any(unix, windows))]
                    {
                        TbSource::File { file, len }
                    }
                    #[cfg(not(any(unix, windows)))]
                    {
                        TbSource::File {
                            file: Mutex::new(file),
                            len,
                        }
                    }
                };

                let loaded = LoadedTable::from_source(source, kind, next_slot, false)?;
                next_slot = next_slot.wrapping_add(1);
                set.insert_loaded(loaded);
            }
        }
        Ok(set)
    }

    #[inline]
    pub fn max_men(&self) -> u32 {
        self.max_wdl_men
    }

    #[inline]
    pub fn max_dtz_men(&self) -> u32 {
        self.max_dtz_men
    }

    #[inline]
    pub fn max_dtm_men(&self) -> u32 {
        self.max_dtm_men
    }

    #[inline]
    pub fn wdl_table_count(&self) -> usize {
        self.tables.values().filter(|p| p.wdl.is_some()).count()
    }

    #[inline]
    pub fn dtz_table_count(&self) -> usize {
        self.tables.values().filter(|p| p.dtz.is_some()).count()
    }

    #[inline]
    pub fn dtm_table_count(&self) -> usize {
        self.tables.values().filter(|p| p.dtm.is_some()).count()
    }

    pub fn has_wdl(&self, key: MaterialKey) -> bool {
        self.tables.get(&key).is_some_and(|p| p.wdl.is_some())
    }

    pub fn has_dtz(&self, key: MaterialKey) -> bool {
        self.tables.get(&key).is_some_and(|p| p.dtz.is_some())
    }

    pub fn has_dtm(&self, key: MaterialKey) -> bool {
        self.tables.get(&key).is_some_and(|p| p.dtm.is_some())
    }

    /// Probes raw WDL for an encoded `(MaterialKey, state_idx)` pair.
    pub fn probe_wdl_raw(&self, key: MaterialKey, state_idx: u64) -> Option<Wdl> {
        let table = self.tables.get(&key)?.wdl.as_ref()?;
        let byte_pos = state_idx / 3;
        let sub = (state_idx % 3) as usize;
        let byte = self.cache.read_byte(table, byte_pos).ok()?;
        unpack_wdl_byte(byte, sub)
    }

    /// Probes raw DTZ50 ply count for an encoded `(MaterialKey, state_idx)` pair.
    pub fn probe_dtz_raw(&self, key: MaterialKey, state_idx: u64) -> Option<u16> {
        let table = self.tables.get(&key)?.dtz.as_ref()?;
        let raw = self.cache.read_byte(table, state_idx).ok()?;
        if raw == 255 {
            table.lookup_overflow_u16(state_idx)
        } else {
            Some(raw as u16)
        }
    }

    /// Probes raw pure Distance-to-Mate for an encoded `(MaterialKey, state_idx)` pair.
    pub fn probe_dtm_raw(&self, key: MaterialKey, state_idx: u64) -> Option<DtmProbe> {
        let table = self.tables.get(&key)?.dtm.as_ref()?;
        let raw = self.cache.read_byte(table, state_idx).ok()?;
        match raw {
            DTM_DRAW_U8 => Some(DtmProbe {
                wdl: Wdl::Draw,
                dtm: 0,
            }),
            DTM_OVERFLOW_U8 => table
                .lookup_overflow_u16(state_idx)
                .map(DtmProbe::from_decisive_dtm),
            v => Some(DtmProbe::from_decisive_dtm((v - 1) as u16)),
        }
    }

    /// Probes pure Distance-to-Mate for a position (from `pos.side_to_move()`'s perspective).
    pub fn probe_dtm(&self, pos: &Position) -> Option<DtmProbe> {
        let total = pos.occupancy().count();
        if total == 2 {
            return Some(DtmProbe {
                wdl: Wdl::Draw,
                dtm: 0,
            });
        }
        if total > self.max_dtm_men {
            return None;
        }
        let (key, color_flip) = MaterialKey::from_position(pos)?;
        let pair = self.tables.get(&key)?;
        let table = pair.dtm.as_ref()?;
        let state_idx = pair.layout.encode_canonical_pos(pos, color_flip)?;
        let raw = self.cache.read_byte(table, state_idx).ok()?;
        match raw {
            DTM_DRAW_U8 => Some(DtmProbe {
                wdl: Wdl::Draw,
                dtm: 0,
            }),
            DTM_OVERFLOW_U8 => table
                .lookup_overflow_u16(state_idx)
                .map(DtmProbe::from_decisive_dtm),
            v => Some(DtmProbe::from_decisive_dtm((v - 1) as u16)),
        }
    }

    /// Probes 5-state WDL for a position (from `pos.side_to_move()`'s perspective).
    pub fn probe_wdl(&self, pos: &Position) -> Option<Wdl> {
        let total = pos.occupancy().count();
        if total == 2 {
            return Some(Wdl::Draw);
        }
        if total > self.max_wdl_men {
            return None;
        }
        let (key, color_flip) = MaterialKey::from_position(pos)?;
        let pair = self.tables.get(&key)?;
        let table = pair.wdl.as_ref()?;
        let state_idx = pair.layout.encode_canonical_pos(pos, color_flip)?;
        let byte = self.cache.read_byte(table, state_idx / 3).ok()?;
        unpack_wdl_byte(byte, (state_idx % 3) as usize)
    }

    /// Probes combined 5-state WDL and DTZ50 ply count for a position.
    pub fn probe_dtz(&self, pos: &Position) -> Option<DtzProbe> {
        let total = pos.occupancy().count();
        if total == 2 {
            return Some(DtzProbe {
                wdl: Wdl::Draw,
                dtz: 0,
            });
        }
        if total > self.max_wdl_men {
            return None;
        }
        let (key, color_flip) = MaterialKey::from_position(pos)?;
        let pair = self.tables.get(&key)?;
        let wdl_table = pair.wdl.as_ref()?;
        let state_idx = pair.layout.encode_canonical_pos(pos, color_flip)?;
        let byte = self.cache.read_byte(wdl_table, state_idx / 3).ok()?;
        let wdl = unpack_wdl_byte(byte, (state_idx % 3) as usize)?;
        let dtz = if wdl == Wdl::Draw {
            0
        } else {
            let dtz_table = pair.dtz.as_ref()?;
            let raw = self.cache.read_byte(dtz_table, state_idx).ok()?;
            if raw == 255 {
                dtz_table.lookup_overflow_u16(state_idx)?
            } else {
                raw as u16
            }
        };
        Some(DtzProbe { wdl, dtz })
    }

    /// Stockfish-style Stage 1 root DTZ50/WDL move filtering.
    ///
    /// Probes all legal root moves, demotes winning moves that repeat game history to draws,
    /// accounts for the current `halfmove_clock` against the 50-move rule, and returns the
    /// filtered optimal root moves so Stage 2 search can find shortest mates / clean PVs
    /// without ever playing a suboptimal root move.
    pub fn filter_root_moves(
        &self,
        root_pos: &mut Position,
        legal: &MoveList,
        rule50: bool,
    ) -> Option<RootTbFilter> {
        if legal.is_empty() {
            return None;
        }
        let root_pieces = root_pos.occupancy().count();
        if root_pieces > self.max_wdl_men || root_pieces < 3 {
            return None;
        }

        let root_hmc = root_pos.halfmove_clock() as u32;
        let mut probes = 0u64;
        let mut have_all_dtz = true;
        let mut have_all_dtm = self.max_dtm_men >= root_pieces;

        #[derive(Copy, Clone)]
        struct Candidate {
            mv: Move,
            tier: Wdl,
            root_dtz: u16,
            root_dtm: Option<u16>,
            zeroing: bool,
        }

        let mut cands = Vec::with_capacity(legal.len());

        for &mv in legal.as_slice() {
            let moved_piece = root_pos.piece_at(mv.from())?.1;
            let zeroing =
                mv.is_capture() || mv.is_promotion() || moved_piece == Piece::Pawn;

            let undo = root_pos.make_move(mv);

            let cand = if !root_pos.has_legal_moves() {
                // Immediate checkmate or stalemate win in 1 ply (Rule 8 overrides 50m/insufficient).
                Candidate {
                    mv,
                    tier: Wdl::Win,
                    root_dtz: 1,
                    root_dtm: Some(1),
                    zeroing: true,
                }
            } else if root_pos.is_insufficient_material()
                || (rule50 && root_pos.is_fifty_move_draw())
            {
                Candidate {
                    mv,
                    tier: Wdl::Draw,
                    root_dtz: 0,
                    root_dtm: Some(0),
                    zeroing,
                }
            } else if root_pos.repetition_count() >= 2 {
                // Demote any repetition-causing move to Draw (never blunder a win by repeating).
                Candidate {
                    mv,
                    tier: Wdl::Draw,
                    root_dtz: 0,
                    root_dtm: Some(0),
                    zeroing,
                }
            } else {
                let child_wdl = match self.probe_wdl(root_pos) {
                    Some(w) => {
                        probes += 1;
                        w
                    }
                    None => {
                        root_pos.unmake_move(mv, undo);
                        return None;
                    }
                };
                let child_dtz_opt = self.probe_dtz(root_pos).map(|p| p.dtz);
                if child_dtz_opt.is_none() {
                    have_all_dtz = false;
                }
                let root_dtm = if have_all_dtm {
                    match self.probe_dtm(root_pos) {
                        Some(p) => {
                            probes += 1;
                            Some(if p.wdl == Wdl::Draw {
                                0
                            } else {
                                p.dtm.saturating_add(1)
                            })
                        }
                        None => {
                            have_all_dtm = false;
                            None
                        }
                    }
                } else {
                    None
                };
                let child_dtz = child_dtz_opt.unwrap_or(0);
                let raw_wdl = child_wdl.negate().apply_50_move_rule(rule50);

                let (tier, root_dtz) = if zeroing {
                    let d = if raw_wdl == Wdl::Draw { 0 } else { 1 };
                    (raw_wdl, d)
                } else if !have_all_dtz {
                    (raw_wdl, child_dtz.saturating_add(1))
                } else {
                    let next_dtz = child_dtz.saturating_add(1);
                    if !rule50 {
                        (raw_wdl, next_dtz)
                    } else {
                        match raw_wdl {
                            Wdl::Win => {
                                if root_hmc + next_dtz as u32 <= 100 {
                                    (Wdl::Win, next_dtz)
                                } else {
                                    (Wdl::CursedWin, next_dtz)
                                }
                            }
                            Wdl::Loss => {
                                if root_hmc + next_dtz as u32 <= 100 {
                                    (Wdl::Loss, next_dtz)
                                } else {
                                    (Wdl::BlessedLoss, next_dtz)
                                }
                            }
                            other => (other, next_dtz),
                        }
                    }
                };

                Candidate {
                    mv,
                    tier,
                    root_dtz,
                    root_dtm,
                    zeroing,
                }
            };

            root_pos.unmake_move(mv, undo);
            cands.push(cand);
        }

        let best_wdl = cands.iter().map(|c| c.tier).max()?;
        let mut filtered = MoveList::new();

        // 50-move-safe DTM root filtering when .vtbm tables cover the root position.
        if have_all_dtm {
            match best_wdl {
                Wdl::Win => {
                    let mut min_dtm: Option<u16> = None;
                    let mut valid = true;
                    for c in &cands {
                        if c.tier == Wdl::Win {
                            match c.root_dtm {
                                Some(d) if d >= 1 && (d & 1) == 1 => {
                                    min_dtm = Some(min_dtm.map_or(d, |m| m.min(d)));
                                }
                                _ => {
                                    valid = false;
                                    break;
                                }
                            }
                        }
                    }
                    if let Some(d) = min_dtm.filter(|_| valid) {
                        if !rule50 || root_hmc + u32::from(d) <= 100 {
                            for c in &cands {
                                if c.tier == Wdl::Win && c.root_dtm == Some(d) {
                                    filtered.push(c.mv);
                                }
                            }
                            let best_dtz = if have_all_dtz {
                                cands
                                    .iter()
                                    .filter(|c| c.tier == Wdl::Win && c.root_dtm == Some(d))
                                    .map(|c| c.root_dtz)
                                    .min()
                            } else {
                                None
                            };
                            if !filtered.is_empty() {
                                return Some(RootTbFilter {
                                    filtered_moves: filtered,
                                    best_wdl,
                                    best_dtz,
                                    best_dtm: Some(d),
                                    probes,
                                });
                            }
                        }
                    }
                }
                Wdl::Loss => {
                    let mut max_dtm: Option<u16> = None;
                    let mut valid = true;
                    for c in &cands {
                        if c.tier == Wdl::Loss {
                            match c.root_dtm {
                                Some(d) if d >= 2 && (d & 1) == 0 => {
                                    max_dtm = Some(max_dtm.map_or(d, |m| m.max(d)));
                                }
                                _ => {
                                    valid = false;
                                    break;
                                }
                            }
                        }
                    }
                    if let Some(d) = max_dtm.filter(|_| valid) {
                        if !rule50 || root_hmc + u32::from(d) <= 100 {
                            for c in &cands {
                                if c.tier == Wdl::Loss && c.root_dtm == Some(d) {
                                    filtered.push(c.mv);
                                }
                            }
                            let best_dtz = if have_all_dtz {
                                cands
                                    .iter()
                                    .filter(|c| c.tier == Wdl::Loss && c.root_dtm == Some(d))
                                    .map(|c| c.root_dtz)
                                    .max()
                            } else {
                                None
                            };
                            if !filtered.is_empty() {
                                return Some(RootTbFilter {
                                    filtered_moves: filtered,
                                    best_wdl,
                                    best_dtz,
                                    best_dtm: Some(d),
                                    probes,
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if !have_all_dtz {
            // WDL-only fallback: keep moves achieving `best_wdl`; on Win prefer zeroing moves if any.
            let has_zero_win = best_wdl == Wdl::Win
                && cands.iter().any(|c| c.tier == Wdl::Win && c.zeroing);
            for c in &cands {
                if c.tier == best_wdl && (!has_zero_win || c.zeroing) {
                    filtered.push(c.mv);
                }
            }
            return Some(RootTbFilter {
                filtered_moves: filtered,
                best_wdl,
                best_dtz: None,
                best_dtm: None,
                probes,
            });
        }

        let best_dtz = match best_wdl {
            Wdl::Win => {
                let min_dtz = cands
                    .iter()
                    .filter(|c| c.tier == Wdl::Win)
                    .map(|c| c.root_dtz)
                    .min()?;
                for c in &cands {
                    if c.tier == Wdl::Win && c.root_dtz == min_dtz {
                        filtered.push(c.mv);
                    }
                }
                Some(min_dtz)
            }
            Wdl::CursedWin => {
                let has_zero = cands.iter().any(|c| c.tier == Wdl::CursedWin && c.zeroing);
                let min_dtz = cands
                    .iter()
                    .filter(|c| c.tier == Wdl::CursedWin)
                    .map(|c| c.root_dtz)
                    .min()?;
                for c in &cands {
                    if c.tier == Wdl::CursedWin
                        && ((has_zero && c.zeroing) || (!has_zero && c.root_dtz == min_dtz))
                    {
                        filtered.push(c.mv);
                    }
                }
                Some(min_dtz)
            }
            Wdl::Draw => {
                for c in &cands {
                    if c.tier == Wdl::Draw {
                        filtered.push(c.mv);
                    }
                }
                Some(0)
            }
            Wdl::BlessedLoss => {
                let max_dtz = cands
                    .iter()
                    .filter(|c| c.tier == Wdl::BlessedLoss)
                    .map(|c| c.root_dtz)
                    .max();
                for c in &cands {
                    if c.tier == Wdl::BlessedLoss {
                        filtered.push(c.mv);
                    }
                }
                max_dtz
            }
            Wdl::Loss => {
                let max_dtz = cands
                    .iter()
                    .filter(|c| c.tier == Wdl::Loss)
                    .map(|c| c.root_dtz)
                    .max()?;
                for c in &cands {
                    if c.tier == Wdl::Loss && c.root_dtz == max_dtz {
                        filtered.push(c.mv);
                    }
                }
                Some(max_dtz)
            }
        };

        if filtered.is_empty() {
            return None;
        }
        Some(RootTbFilter {
            filtered_moves: filtered,
            best_wdl,
            best_dtz,
            best_dtm: None,
            probes,
        })
    }
}
