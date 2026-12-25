use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vanguard::eval::{self, EvalMode};
use vanguard::tb::format::{compute_header_fnv64, FNV1A_OFFSET_BASIS};
use vanguard::tb::{
    compress_lz4_block, fnv1a_64, pack_wdl_base5, table_layout, MaterialKey, RandomAccessRead,
    TableFileHeader, TableKind, TablebaseSet, TbError, TbSource, Wdl, BLOCK_RAW_SIZE,
    FLAG_LZ4_BLOCKS, HEADER_LEN, TB_FORMAT_VERSION, TB_THRESHOLD, TB_WIN_SCORE,
};
use vanguard::tt::{Bound, TranspositionTable};
use vanguard::{
    score_to_mate_moves, Move, Position, SearchLimits, Searcher, UciEngine, MATE_SCORE,
    MATE_THRESHOLD,
};

#[derive(Clone, Default)]
struct SharedBuf(Arc<Mutex<Vec<u8>>>);

impl Write for SharedBuf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn build_memory_table(key: MaterialKey, kind: TableKind, raw: &[u8]) -> Box<[u8]> {
    let layout = table_layout(key);
    let block_size = BLOCK_RAW_SIZE as usize;
    let num_blocks = raw.len().div_ceil(block_size);
    let mut blocks = Vec::with_capacity(num_blocks);
    for b in 0..num_blocks {
        let lo = b * block_size;
        let hi = (lo + block_size).min(raw.len());
        let slice = &raw[lo..hi];
        blocks.push(compress_lz4_block(slice).unwrap_or_else(|| slice.to_vec()));
    }
    let off_bytes = (num_blocks + 1) * 8;
    let mut cur = (HEADER_LEN + off_bytes) as u64;
    let mut offsets_raw = Vec::with_capacity(off_bytes);
    offsets_raw.extend_from_slice(&cur.to_le_bytes());
    let mut payload_fnv = FNV1A_OFFSET_BASIS;
    for blk in &blocks {
        payload_fnv = fnv1a_64(payload_fnv, blk);
        cur += blk.len() as u64;
        offsets_raw.extend_from_slice(&cur.to_le_bytes());
    }
    let mut hdr = TableFileHeader {
        kind,
        version: TB_FORMAT_VERSION,
        flags: FLAG_LZ4_BLOCKS,
        key,
        block_raw_size: BLOCK_RAW_SIZE,
        num_states: layout.num_states,
        raw_bytes: raw.len() as u64,
        num_blocks: num_blocks as u32,
        overflow_entries: 0,
        header_fnv64: 0,
        payload_fnv64: payload_fnv,
    };
    let prefix = hdr.to_bytes();
    hdr.header_fnv64 = compute_header_fnv64(&prefix[0..48], &offsets_raw);

    let mut out = Vec::with_capacity(cur as usize);
    out.extend_from_slice(&hdr.to_bytes());
    out.extend_from_slice(&offsets_raw);
    for blk in &blocks {
        out.extend_from_slice(blk);
    }
    out.into_boxed_slice()
}

#[test]
fn tt_ply_adjusts_tb_scores_without_confusing_mate_scores() {
    let mut tt = TranspositionTable::new_mb(1);
    let hash = 0xDEAD_BEEF_CAFE_BABEu64;
    let tb_score_at_ply4 = TB_WIN_SCORE - 4;
    assert!((TB_THRESHOLD..MATE_THRESHOLD).contains(&tb_score_at_ply4));
    assert_eq!(score_to_mate_moves(tb_score_at_ply4), None);

    tt.store(hash, Move::NONE, tb_score_at_ply4, 10, Bound::Lower, 4);
    let probed_at_ply12 = tt.probe(hash, 12).expect("TT hit");
    assert_eq!(probed_at_ply12.score, TB_WIN_SCORE - 12);
    assert_eq!(score_to_mate_moves(probed_at_ply12.score), None);

    // Real mate still reports mate moves accurately.
    let mate_at_ply3 = MATE_SCORE - 3;
    assert_eq!(score_to_mate_moves(mate_at_ply3), Some(2));
}

#[test]
fn nnue_bare_king_mop_up_and_fifty_move_decay() {
    // Cornered Black king vs centered Black king in bare-king KQ vs K.
    let corner = Position::from_fen("7k/8/5K2/8/8/8/3Q4/8 w - - 0 1").unwrap();
    let center = Position::from_fen("8/8/8/4k3/8/5K2/3Q4/8 w - - 0 1").unwrap();

    let adj_corner = eval::apply_endgame_adjustments(&corner, 900, EvalMode::Nnue, false);
    let adj_center = eval::apply_endgame_adjustments(&center, 900, EvalMode::Nnue, false);
    assert!(
        adj_corner > adj_center,
        "bare-king mop-up should prefer cornered enemy king: corner={adj_corner} vs center={adj_center}"
    );
    // Suppressed when inside TB range.
    assert_eq!(
        eval::apply_endgame_adjustments(&corner, 900, EvalMode::Nnue, true),
        900
    );

    // 50-move rule decay starts at halfmove_clock >= 50.
    let fresh = Position::from_fen("8/8/8/4k3/8/5K2/3Q4/8 w - - 49 40").unwrap();
    let stale = Position::from_fen("8/8/8/4k3/8/5K2/3Q4/8 w - - 90 60").unwrap();
    let s_fresh = eval::apply_endgame_adjustments(&fresh, 600, EvalMode::Hce, false);
    let s_stale = eval::apply_endgame_adjustments(&stale, 600, EvalMode::Hce, false);
    assert_eq!(s_fresh, 600);
    assert!(s_stale < 300 && s_stale > 0, "expected decay, got {s_stale}");
}

#[test]
fn memory_tablebase_checksum_validation_and_probing() {
    let key = MaterialKey::from_name("KQvK").unwrap();
    let layout = table_layout(key);
    let raw_wdl = pack_wdl_base5(&vec![Wdl::Win; layout.num_states as usize]);
    let wdl_bytes = build_memory_table(key, TableKind::Wdl, &raw_wdl);

    // Corrupt a payload byte -> must reject when verify_payload = true.
    let mut bad = wdl_bytes.clone();
    let last = bad.len() - 1;
    bad[last] ^= 0x55;
    assert!(TablebaseSet::from_memory_buffers(vec![(TableKind::Wdl, bad)], true).is_err());

    // Valid load probes cleanly and integrates into Searcher.
    let tb = Arc::new(
        TablebaseSet::from_memory_buffers(vec![(TableKind::Wdl, wdl_bytes)], true)
            .expect("valid memory TB"),
    );
    assert_eq!(tb.max_men(), 3);
    assert_eq!(tb.wdl_table_count(), 1);

    let pos = Position::from_fen("8/8/8/4k3/8/5K2/3Q4/8 w - - 0 1").unwrap();
    assert_eq!(tb.probe_wdl(&pos), Some(Wdl::Win));

    let mut searcher = Searcher::new(1);
    searcher.set_tablebases(Some(tb));
    let res = searcher.search(
        &pos,
        &SearchLimits {
            max_depth: Some(2),
            ..SearchLimits::default()
        },
    );
    assert!(res.best_move.is_some());
    assert!(res.tb_hits > 0, "expected root TB hits");
}

#[test]
fn uci_advertises_syzygy_options_aliases_and_tbhits() {
    let buf = SharedBuf::default();
    let mut engine = UciEngine::new(buf.clone());

    assert!(engine.handle_line("uci"));
    assert!(engine.handle_line("setoption name TablebaseProbeDepth value 2"));
    assert!(engine.handle_line("setoption name TablebaseProbeLimit value 4"));
    assert!(engine.handle_line("setoption name Tablebase50MoveRule value false"));
    assert!(engine.handle_line("setoption name SyzygyPath value <empty>"));
    assert!(engine.handle_line("position startpos"));
    assert!(engine.handle_line("go depth 2"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let ready = {
            let raw = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
            raw.lines().any(|l| l.starts_with("bestmove "))
        };
        if ready {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    engine.shutdown();

    let output = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    assert!(output.contains("option name SyzygyPath type string default <empty>"));
    assert!(output.contains("option name SyzygyProbeDepth type spin default 1 min 1 max 64"));
    assert!(output.contains("option name SyzygyProbeLimit type spin default 5 min 0 max 5"));
    assert!(output.contains("option name Syzygy50MoveRule type check default true"));
    assert!(output.contains(" tbhits 0 "), "missing tbhits in: {output}");
}

struct VecReader(Box<[u8]>);

impl RandomAccessRead for VecReader {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_exact_at(&self, offset: u64, dst: &mut [u8]) -> Result<(), TbError> {
        let start = offset as usize;
        let end = start + dst.len();
        if end > self.0.len() {
            return Err(TbError::InvalidBlock("out of bounds"));
        }
        dst.copy_from_slice(&self.0[start..end]);
        Ok(())
    }
}

#[test]
fn custom_random_access_source_matches_memory_source() {
    let key = MaterialKey::from_name("KQvK").unwrap();
    let layout = table_layout(key);
    let raw_wdl = pack_wdl_base5(&vec![Wdl::Win; layout.num_states as usize]);
    let wdl_bytes = build_memory_table(key, TableKind::Wdl, &raw_wdl);

    let mem_tb =
        TablebaseSet::from_memory_buffers(vec![(TableKind::Wdl, wdl_bytes.clone())], true).unwrap();
    let custom_tb = TablebaseSet::from_sources(
        vec![(TableKind::Wdl, TbSource::Custom(Box::new(VecReader(wdl_bytes))))],
        true,
    )
    .unwrap();

    let pos = Position::from_fen("8/8/8/4k3/8/5K2/3Q4/8 w - - 0 1").unwrap();
    assert_eq!(custom_tb.max_men(), mem_tb.max_men());
    assert_eq!(custom_tb.wdl_table_count(), mem_tb.wdl_table_count());
    assert_eq!(custom_tb.probe_wdl(&pos), mem_tb.probe_wdl(&pos));
    assert_eq!(custom_tb.probe_wdl(&pos), Some(Wdl::Win));
}
