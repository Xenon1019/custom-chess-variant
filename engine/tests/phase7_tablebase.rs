use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vanguard::eval::{self, EvalMode};
use vanguard::tb::format::{compute_header_fnv64, FNV1A_OFFSET_BASIS};
use vanguard::tb::{
    compress_lz4_block, fnv1a_64, pack_wdl_base5, table_layout, DtmProbe, MaterialKey,
    RandomAccessRead, RootTbFilter, TableFileHeader, TableKind, TablebaseSet, TbError, TbSource,
    Wdl, BLOCK_RAW_SIZE, DTM_OVERFLOW_U8, FLAG_HAS_DTZ_OVERFLOW, FLAG_LZ4_BLOCKS, HEADER_LEN,
    TB_FORMAT_VERSION, TB_THRESHOLD, TB_WIN_SCORE,
};
use vanguard::movegen::MoveList;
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

#[test]
fn root_tb_filter_score_reported_on_win_draw_and_real_mate() {
    let key = MaterialKey::from_name("KQvK").unwrap();
    let layout = table_layout(key);
    let n = layout.num_states as usize;
    // Child states (Black to move) are marked Loss so White's root moves negate to Win.
    let raw_wdl_child_loss = pack_wdl_base5(&vec![Wdl::Loss; n]);
    let raw_dtz_35 = vec![35u8; n];
    let wdl_win_bytes = build_memory_table(key, TableKind::Wdl, &raw_wdl_child_loss);
    let dtz_35_bytes = build_memory_table(key, TableKind::Dtz, &raw_dtz_35);

    let tb_win_dtz = Arc::new(
        TablebaseSet::from_memory_buffers(
            vec![
                (TableKind::Wdl, wdl_win_bytes.clone()),
                (TableKind::Dtz, dtz_35_bytes),
            ],
            true,
        )
        .expect("valid WDL+DTZ TB"),
    );

    let non_mate_pos = Position::from_fen("8/8/8/4k3/8/5K2/3Q4/8 w - - 0 1").unwrap();
    let mut searcher = Searcher::new(1);
    searcher.set_tablebases(Some(Arc::clone(&tb_win_dtz)));

    let mut info_scores = Vec::new();
    let res = searcher.search_with_callback(
        &non_mate_pos,
        &SearchLimits {
            max_depth: Some(2),
            ..SearchLimits::default()
        },
        |info| info_scores.push(info.score),
    );
    let expected_win_score = TB_WIN_SCORE - 36;
    assert_eq!(res.score, expected_win_score);
    assert!((TB_THRESHOLD..MATE_THRESHOLD).contains(&res.score));
    assert_eq!(score_to_mate_moves(res.score), None);
    assert!(!info_scores.is_empty());
    assert!(info_scores.iter().all(|&s| s == expected_win_score));

    // MultiPV reports the root TB score across all lines.
    searcher.set_multi_pv(3);
    let mpv_res = searcher.search(
        &non_mate_pos,
        &SearchLimits {
            max_depth: Some(2),
            ..SearchLimits::default()
        },
    );
    assert_eq!(mpv_res.score, expected_win_score);
    assert!(!mpv_res.pv_lines.is_empty());
    assert!(mpv_res
        .pv_lines
        .iter()
        .all(|l| l.score == expected_win_score));

    // Real mate takes precedence over TB root score.
    searcher.set_multi_pv(1);
    let mate1_pos = Position::from_fen("7k/5Q2/6K1/8/8/8/8/8 w - - 0 1").unwrap();
    let mate_res = searcher.search(
        &mate1_pos,
        &SearchLimits {
            max_depth: Some(2),
            ..SearchLimits::default()
        },
    );
    assert_eq!(mate_res.score, MATE_SCORE - 1);
    assert_eq!(score_to_mate_moves(mate_res.score), Some(1));

    // WDL-only TB reports TB_WIN_SCORE when DTZ is absent.
    let tb_wdl_only = Arc::new(
        TablebaseSet::from_memory_buffers(vec![(TableKind::Wdl, wdl_win_bytes)], true)
            .expect("valid WDL-only TB"),
    );
    searcher.set_tablebases(Some(tb_wdl_only));
    let wdl_only_res = searcher.search(
        &non_mate_pos,
        &SearchLimits {
            max_depth: Some(2),
            ..SearchLimits::default()
        },
    );
    assert_eq!(wdl_only_res.score, TB_WIN_SCORE);

    // Draw TB overrides heuristic +900 cp evaluation with 0.
    let raw_wdl_draw = pack_wdl_base5(&vec![Wdl::Draw; n]);
    let wdl_draw_bytes = build_memory_table(key, TableKind::Wdl, &raw_wdl_draw);
    let tb_draw = Arc::new(
        TablebaseSet::from_memory_buffers(vec![(TableKind::Wdl, wdl_draw_bytes)], true)
            .expect("valid Draw TB"),
    );
    searcher.set_tablebases(Some(tb_draw));
    let draw_res = searcher.search(
        &non_mate_pos,
        &SearchLimits {
            max_depth: Some(2),
            ..SearchLimits::default()
        },
    );
    assert_eq!(draw_res.score, 0);

    // Extreme DTZ clamps strictly inside (TB_THRESHOLD, MATE_THRESHOLD).
    let extreme_win = RootTbFilter {
        filtered_moves: MoveList::new(),
        best_wdl: Wdl::Win,
        best_dtz: Some(5000),
        best_dtm: None,
        probes: 1,
    };
    assert_eq!(extreme_win.root_score(), TB_THRESHOLD + 1);
    let extreme_loss = RootTbFilter {
        filtered_moves: MoveList::new(),
        best_wdl: Wdl::Loss,
        best_dtz: Some(5000),
        best_dtm: None,
        probes: 1,
    };
    assert_eq!(extreme_loss.root_score(), -(TB_THRESHOLD + 1));
}

fn build_memory_table_with_overflow(
    key: MaterialKey,
    kind: TableKind,
    raw: &[u8],
    overflow: &[(u64, u16)],
) -> Box<[u8]> {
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
    let mut overflow_raw = Vec::with_capacity(overflow.len() * 10);
    for &(idx, val) in overflow {
        overflow_raw.extend_from_slice(&idx.to_le_bytes());
        overflow_raw.extend_from_slice(&val.to_le_bytes());
    }
    if !overflow_raw.is_empty() {
        payload_fnv = fnv1a_64(payload_fnv, &overflow_raw);
    }
    let mut flags = FLAG_LZ4_BLOCKS;
    if !overflow.is_empty() {
        flags |= FLAG_HAS_DTZ_OVERFLOW;
    }
    let mut hdr = TableFileHeader {
        kind,
        version: TB_FORMAT_VERSION,
        flags,
        key,
        block_raw_size: BLOCK_RAW_SIZE,
        num_states: layout.num_states,
        raw_bytes: raw.len() as u64,
        num_blocks: num_blocks as u32,
        overflow_entries: overflow.len() as u32,
        header_fnv64: 0,
        payload_fnv64: payload_fnv,
    };
    let prefix = hdr.to_bytes();
    hdr.header_fnv64 = compute_header_fnv64(&prefix[0..48], &offsets_raw);

    let mut out = Vec::with_capacity(cur as usize + overflow_raw.len());
    out.extend_from_slice(&hdr.to_bytes());
    out.extend_from_slice(&offsets_raw);
    for blk in &blocks {
        out.extend_from_slice(blk);
    }
    if !overflow_raw.is_empty() {
        out.extend_from_slice(&overflow_raw);
    }
    out.into_boxed_slice()
}

#[test]
fn dtm_table_probing_root_mate_score_and_50m_safety() {
    let key = MaterialKey::from_name("KQvK").unwrap();
    let layout = table_layout(key);
    let n = layout.num_states as usize;

    // Child states (Black to move) are Loss in 44 plies -> White root moves are Win in 45 plies (mate +23).
    let raw_wdl_child_loss = pack_wdl_base5(&vec![Wdl::Loss; n]);
    let raw_dtz_35 = vec![35u8; n];
    let mut raw_dtm = vec![45u8; n]; // raw = dtm + 1 => dtm = 44 (even = Loss)
    let overflow_idx = 0u64;
    raw_dtm[overflow_idx as usize] = DTM_OVERFLOW_U8;
    let overflow = vec![(overflow_idx, 300u16)];

    let wdl_bytes = build_memory_table(key, TableKind::Wdl, &raw_wdl_child_loss);
    let dtz_bytes = build_memory_table(key, TableKind::Dtz, &raw_dtz_35);
    let dtm_bytes = build_memory_table_with_overflow(key, TableKind::Dtm, &raw_dtm, &overflow);

    // Corrupted .vtbm payload must be rejected when verify_payload = true.
    let mut bad_dtm = dtm_bytes.clone();
    let last = bad_dtm.len() - 1;
    bad_dtm[last] ^= 0xAA;
    assert!(TablebaseSet::from_memory_buffers(vec![(TableKind::Dtm, bad_dtm)], true).is_err());

    let tb = Arc::new(
        TablebaseSet::from_memory_buffers(
            vec![
                (TableKind::Wdl, wdl_bytes),
                (TableKind::Dtz, dtz_bytes),
                (TableKind::Dtm, dtm_bytes),
            ],
            true,
        )
        .expect("valid WDL+DTZ+DTM TB"),
    );
    assert_eq!(tb.dtm_table_count(), 1);
    assert_eq!(tb.max_dtm_men(), 3);
    assert!(tb.has_dtm(key));
    assert_eq!(
        tb.probe_dtm_raw(key, overflow_idx),
        Some(DtmProbe {
            wdl: Wdl::Loss,
            dtm: 300
        })
    );

    let pos = Position::from_fen("8/8/8/4k3/8/5K2/3Q4/8 w - - 0 1").unwrap();
    let mut searcher = Searcher::new(1);
    searcher.set_tablebases(Some(Arc::clone(&tb)));
    let res = searcher.search(
        &pos,
        &SearchLimits {
            max_depth: Some(2),
            ..SearchLimits::default()
        },
    );
    assert_eq!(res.score, MATE_SCORE - 45);
    assert_eq!(score_to_mate_moves(res.score), Some(23));

    // At hmc=60: 60 + 45 = 105 > 100 (unsafe for DTM under 50m rule), while 60 + 36 = 96 <= 100 (DTZ safe).
    let pos_hmc60 = Position::from_fen("8/8/8/4k3/8/5K2/3Q4/8 w - - 60 40").unwrap();
    let res_hmc60 = searcher.search(
        &pos_hmc60,
        &SearchLimits {
            max_depth: Some(2),
            ..SearchLimits::default()
        },
    );
    assert_eq!(res_hmc60.score, TB_WIN_SCORE - 36);
    assert_eq!(score_to_mate_moves(res_hmc60.score), None);

    // With 50-move rule disabled, DTM mate score is emitted even at hmc=60.
    searcher.set_tb_50_move_rule(false);
    let res_no50 = searcher.search(
        &pos_hmc60,
        &SearchLimits {
            max_depth: Some(2),
            ..SearchLimits::default()
        },
    );
    assert_eq!(res_no50.score, MATE_SCORE - 45);
    assert_eq!(score_to_mate_moves(res_no50.score), Some(23));
}
