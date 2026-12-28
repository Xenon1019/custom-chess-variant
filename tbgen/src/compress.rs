use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;

use vanguard::tb::format::{compute_header_fnv64, FNV1A_OFFSET_BASIS};
use vanguard::tb::probe::{LoadedTable, TbSource};
use vanguard::tb::{
    compress_lz4_block, fnv1a_64, MaterialKey, TableFileHeader, TableKind, BLOCK_RAW_SIZE,
    FLAG_HAS_DTZ_OVERFLOW, FLAG_HAS_PAWNS, FLAG_LZ4_BLOCKS, FLAG_SYMMETRIC_STM_FOLDED, HEADER_LEN,
    TB_FORMAT_VERSION,
};

use crate::dtm::SolvedDtmTable;
use crate::retrograde::SolvedTable;

#[derive(Copy, Clone, Debug)]
pub struct WrittenFiles {
    pub wdl_bytes: u64,
    pub dtz_bytes: u64,
}

pub fn table_file_path(dir: &Path, key: MaterialKey, kind: TableKind) -> PathBuf {
    dir.join(format!("{}.{}", key.canonical_name(), kind.extension()))
}

/// Returns true iff both `.vtbw` and `.vtbd` exist in `dir` and pass full header + payload FNV-1a verification.
pub fn table_files_valid(dir: &Path, key: MaterialKey) -> bool {
    for kind in [TableKind::Wdl, TableKind::Dtz] {
        if !single_file_valid(dir, key, kind) {
            return false;
        }
    }
    true
}

/// Returns true iff `.vtbm` exists in `dir` and passes full header + payload FNV-1a verification.
pub fn dtm_file_valid(dir: &Path, key: MaterialKey) -> bool {
    single_file_valid(dir, key, TableKind::Dtm)
}

fn single_file_valid(dir: &Path, key: MaterialKey, kind: TableKind) -> bool {
    let path = table_file_path(dir, key, kind);
    let Ok(file) = File::open(&path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    let src = TbSource::File {
        file,
        len: meta.len(),
    };
    let Ok(loaded) = LoadedTable::from_source(src, kind, 0, true) else {
        return false;
    };
    loaded.header.key == key
}

/// Compresses and atomically writes `.vtbm` for `solved` into `dir`.
pub fn write_solved_dtm_table(
    dir: &Path,
    solved: &SolvedDtmTable,
    threads: usize,
) -> io::Result<u64> {
    fs::create_dir_all(dir)?;
    let dtm_path = table_file_path(dir, solved.key, TableKind::Dtm);
    write_single_file(
        &dtm_path,
        solved.key,
        TableKind::Dtm,
        solved.num_states,
        &solved.dtm_u8,
        &solved.dtm_overflow,
        threads,
    )
}

/// Compresses and atomically writes `.vtbw` and `.vtbd` for `solved` into `dir`.
pub fn write_solved_table(
    dir: &Path,
    solved: &SolvedTable,
    threads: usize,
) -> io::Result<WrittenFiles> {
    fs::create_dir_all(dir)?;

    let wdl_path = table_file_path(dir, solved.key, TableKind::Wdl);
    let dtz_path = table_file_path(dir, solved.key, TableKind::Dtz);

    let wdl_bytes = write_single_file(
        &wdl_path,
        solved.key,
        TableKind::Wdl,
        solved.num_states,
        &solved.packed_wdl,
        &[],
        threads,
    )?;

    let dtz_bytes = write_single_file(
        &dtz_path,
        solved.key,
        TableKind::Dtz,
        solved.num_states,
        &solved.dtz_u8,
        &solved.dtz_overflow,
        threads,
    )?;

    Ok(WrittenFiles {
        wdl_bytes,
        dtz_bytes,
    })
}

fn write_single_file(
    path: &Path,
    key: MaterialKey,
    kind: TableKind,
    num_states: u64,
    raw_data: &[u8],
    overflow: &[(u64, u16)],
    threads: usize,
) -> io::Result<u64> {
    let block_size = BLOCK_RAW_SIZE as usize;
    let num_blocks = raw_data.len().div_ceil(block_size);
    let threads = threads.max(1);

    // Compress 16 KiB blocks in parallel.
    let mut blocks: Vec<Vec<u8>> = vec![Vec::new(); num_blocks];
    let blocks_per_thread = num_blocks.div_ceil(threads).max(1);

    thread::scope(|scope| {
        for (tid, out_chunk) in blocks.chunks_mut(blocks_per_thread).enumerate() {
            let b_start = tid * blocks_per_thread;
            scope.spawn(move || {
                for (i, slot) in out_chunk.iter_mut().enumerate() {
                    let b = b_start + i;
                    let lo = b * block_size;
                    let hi = (lo + block_size).min(raw_data.len());
                    let slice = &raw_data[lo..hi];
                    match compress_lz4_block(slice) {
                        Some(comp) => *slot = comp,
                        None => *slot = slice.to_vec(),
                    }
                }
            });
        }
    });

    let mut flags = FLAG_LZ4_BLOCKS;
    if key.is_symmetric() {
        flags |= FLAG_SYMMETRIC_STM_FOLDED;
    }
    if key.has_pawns() {
        flags |= FLAG_HAS_PAWNS;
    }
    if !overflow.is_empty() {
        flags |= FLAG_HAS_DTZ_OVERFLOW;
    }

    let offset_table_bytes = (num_blocks + 1) * 8;
    let payload_start = (HEADER_LEN + offset_table_bytes) as u64;

    let mut offsets_raw = Vec::with_capacity(offset_table_bytes);
    let mut cur_off = payload_start;
    offsets_raw.extend_from_slice(&cur_off.to_le_bytes());

    let mut payload_fnv = FNV1A_OFFSET_BASIS;
    for blk in &blocks {
        payload_fnv = fnv1a_64(payload_fnv, blk);
        cur_off += blk.len() as u64;
        offsets_raw.extend_from_slice(&cur_off.to_le_bytes());
    }

    let mut overflow_raw = Vec::with_capacity(overflow.len() * 10);
    for &(idx, dtz) in overflow {
        overflow_raw.extend_from_slice(&idx.to_le_bytes());
        overflow_raw.extend_from_slice(&dtz.to_le_bytes());
    }
    if !overflow_raw.is_empty() {
        payload_fnv = fnv1a_64(payload_fnv, &overflow_raw);
    }

    let mut header = TableFileHeader {
        kind,
        version: TB_FORMAT_VERSION,
        flags,
        key,
        block_raw_size: BLOCK_RAW_SIZE,
        num_states,
        raw_bytes: raw_data.len() as u64,
        num_blocks: num_blocks as u32,
        overflow_entries: overflow.len() as u32,
        header_fnv64: 0,
        payload_fnv64: payload_fnv,
    };

    let prefix48 = &header.to_bytes()[0..48];
    header.header_fnv64 = compute_header_fnv64(prefix48, &offsets_raw);

    let tmp_path = path.with_extension(format!("{}.tmp", kind.extension()));
    {
        let mut file = File::create(&tmp_path)?;
        file.write_all(&header.to_bytes())?;
        file.write_all(&offsets_raw)?;
        for blk in &blocks {
            file.write_all(blk)?;
        }
        if !overflow_raw.is_empty() {
            file.write_all(&overflow_raw)?;
        }
        file.sync_all()?;
    }
    fs::rename(&tmp_path, path)?;

    let total_len = cur_off + overflow_raw.len() as u64;
    Ok(total_len)
}
