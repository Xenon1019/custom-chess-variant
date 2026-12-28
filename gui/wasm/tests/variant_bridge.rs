use std::sync::atomic::{AtomicU64, Ordering};

use vanguard::variant::STARTPOS_FEN;
use vanguard_wasm::bridge::{
    inspect_position, parse_move_sequence, startpos_fen, static_eval, GameStatusDto, SearchEngine,
    SearchLimitsDto,
};

#[test]
fn startpos_and_fen_normalization() {
    assert_eq!(startpos_fen(), STARTPOS_FEN);
    let snap = inspect_position(STARTPOS_FEN, &[]).unwrap();
    assert_eq!(snap.fen, STARTPOS_FEN);
    assert_eq!(snap.side_to_move, "w");
    assert_eq!(snap.in_check_square, None);
    assert_eq!(snap.status, GameStatusDto::Ongoing);

    // Modified startpos: Kd1 (sq 3), Qe1 (sq 4); knights are blocked by pawns, so only 8 pawn pushes.
    assert_eq!(snap.board[3].as_ref().unwrap().piece, "k");
    assert_eq!(snap.board[3].as_ref().unwrap().color, "w");
    assert_eq!(snap.board[4].as_ref().unwrap().piece, "q");
    assert_eq!(snap.board[4].as_ref().unwrap().color, "w");
    assert_eq!(snap.legal_moves.len(), 8);

    // Castling & EP tokens in valid input FEN normalize to '- -'.
    let norm = inspect_position(
        "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBKQBNR b KQkq e3 0 1",
        &[],
    )
    .unwrap();
    assert_eq!(
        norm.fen,
        "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBKQBNR b - - 0 1"
    );
}

#[test]
fn asymmetric_knight_checks_and_blocking() {
    // Black knight on a2 checks White king on c3 only if {b2, c2} are empty.
    // Unblocked path a2->b2->c2->c3 => White king on c3 (sq 18) is in check.
    let check_fen = "4k3/8/8/8/8/2K5/n7/8 w - - 0 1";
    let check_snap = inspect_position(check_fen, &[]).unwrap();
    assert_eq!(check_snap.in_check_square, Some(18));

    // Blocking b2 with a Black pawn removes the check from a2 -> c3.
    let blocked_fen = "4k3/8/8/8/8/2K5/np6/8 w - - 0 1";
    let blocked_snap = inspect_position(blocked_fen, &[]).unwrap();
    assert_eq!(blocked_snap.in_check_square, None);

    // Reverse direction asymmetry: White knight on c3 vs Black king on a2 uses {b3, a3}.
    // With b2/c2 occupied by White pawns, c3->a2 is still check because {b3, a3} are empty!
    let reverse_fen = "4K3/8/8/8/8/2N5/kPP5/8 b - - 0 1";
    let reverse_snap = inspect_position(reverse_fen, &[]).unwrap();
    assert_eq!(reverse_snap.in_check_square, Some(8));
}

#[test]
fn pseudo_legal_mandatory_pawn_capture_blocks_push_even_when_capture_is_illegal() {
    // White Ka1, pawn d4, Black rook h4 (pinning d4? Wait: h4->a4 doesn't pin d4 to a1).
    // Pin d4 to a1 diagonally: Black bishop on g7, White pawn on d4 attacks Black knight on c5,
    // while Ka1 is on the a1-g7 diagonal. Pawn on d4 has pseudo-legal capture d4xc5 (illegal due to pin),
    // so it CANNOT push d4-d5, while Ka1 remains free to move.
    let fen = "4k3/6b1/8/2n5/3P4/8/8/K7 w - - 0 1";
    let snap = inspect_position(fen, &[]).unwrap();
    let d4_moves: Vec<&str> = snap
        .legal_moves
        .iter()
        .filter(|m| m.from == 27) // d4
        .map(|m| m.uci.as_str())
        .collect();
    assert!(
        d4_moves.is_empty(),
        "pinned pawn with pseudo-legal capture must not push: {d4_moves:?}"
    );
    assert!(
        !snap.legal_moves.is_empty(),
        "king on a1 still has legal moves"
    );
}

#[test]
fn destination_file_promotions_and_bare_uci_inference() {
    let fen = "8/PPPPPPPP/8/8/7k/8/8/K7 w - - 0 1";
    let snap = inspect_position(fen, &[]).unwrap();
    let expected = [
        ("a7a8r", "r"),
        ("b7b8n", "n"),
        ("c7c8b", "b"),
        ("d7d8q", "q"),
        ("e7e8q", "q"),
        ("f7f8b", "b"),
        ("g7g8n", "n"),
        ("h7h8r", "r"),
    ];
    for (uci, piece) in expected {
        let found = snap
            .legal_moves
            .iter()
            .find(|m| m.uci == uci)
            .unwrap_or_else(|| panic!("missing promo {uci}"));
        assert!(found.is_promo);
        assert_eq!(found.promo_piece, Some(piece));
    }

    // Bare promotion move is auto-inferred and serialized with explicit suffix.
    let bare = inspect_position(fen, &["a7a8".to_string()]).unwrap();
    assert_eq!(bare.history_uci, vec!["a7a8r"]);
    assert_eq!(bare.history_san[0], "a8=R");

    // Wrong promotion suffix is rejected.
    let err = inspect_position(fen, &["a7a8q".to_string()]).unwrap_err();
    assert!(!err.is_empty());
}

#[test]
fn distinct_checkmate_stalemate_loss_and_draws_and_repetition_replay() {
    // Stalemate is a loss in Vanguard (NOT a draw) and emits no suffix in SAN.
    let pre_stalemate = inspect_position("7k/8/6K1/8/8/8/5Q2/8 w - - 0 1", &[]).unwrap();
    let qf7 = pre_stalemate
        .legal_moves
        .iter()
        .find(|m| m.uci == "f2f7")
        .unwrap();
    assert_eq!(qf7.san, "Qf7");
    let stalemate_fen = "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1";
    let sm = inspect_position(stalemate_fen, &[]).unwrap();
    assert_eq!(sm.status, GameStatusDto::StalemateLoss { winner: "w" });

    // Checkmate overrides 50-move draw at halfmove clock 100.
    let mate_50_fen = "7k/6Q1/5K2/8/8/8/8/8 b - - 100 60";
    let mate = inspect_position(mate_50_fen, &[]).unwrap();
    assert_eq!(mate.status, GameStatusDto::Checkmate { winner: "w" });

    // Insufficient material (same-color K+B vs K+B).
    let insuff_fen = "7k/6b1/8/8/8/8/1B6/K7 w - - 0 1";
    let insuff = inspect_position(insuff_fen, &[]).unwrap();
    assert_eq!(
        insuff.status,
        GameStatusDto::Draw {
            reason: "insufficient_material"
        }
    );

    // Threefold repetition preserved across move replay.
    let rep_fen = "4k3/8/8/8/8/8/8/4K2R w - - 0 1";
    let seq = [
        "h1g1", "e8d8", "g1h1", "d8e8", "h1g1", "e8d8", "g1h1", "d8e8",
    ]
    .into_iter()
    .map(str::to_string)
    .collect::<Vec<_>>();
    let rep = inspect_position(rep_fen, &seq).unwrap();
    assert_eq!(
        rep.status,
        GameStatusDto::Draw {
            reason: "threefold"
        }
    );
}

#[test]
fn parse_move_sequence_handles_san_uci_pgn_and_rejects_castling() {
    let parsed = parse_move_sequence(
        STARTPOS_FEN,
        "1. d3 {center} e6 2. e3 d7d6 ; uci move\n 1/2-1/2",
    )
    .unwrap();
    assert_eq!(parsed.uci_moves, vec!["d2d3", "e7e6", "e2e3", "d7d6"]);
    assert_eq!(parsed.san_moves, vec!["d3", "e6", "e3", "d6"]);

    let castling_err =
        parse_move_sequence("r3k2r/8/8/8/8/8/8/R2QK2R w - - 0 1", "O-O").unwrap_err();
    assert!(castling_err.contains("ply 1"));
}

#[test]
fn search_engine_streams_pv_uses_clock_and_toggles_eval_mode() {
    static FAKE_NOW: AtomicU64 = AtomicU64::new(100);
    fn clock() -> u64 {
        FAKE_NOW.load(Ordering::Relaxed)
    }

    let mut engine = SearchEngine::new(Some(8));
    let mut infos = Vec::new();
    let res = engine
        .search(
            STARTPOS_FEN,
            &["d2d3".to_string()],
            &SearchLimitsDto {
                max_depth: Some(3),
                ..Default::default()
            },
            true,
            Some(clock),
            1,
            |info| infos.push(info.clone()),
        )
        .unwrap();

    assert_eq!(res.depth, 3);
    assert!(res.best_move_uci.is_some());
    assert!(res.best_move_san.is_some());
    assert_eq!(res.pv_uci.len(), res.pv_san.len());
    assert_eq!(res.pv_lines.len(), 1);
    assert_eq!(res.pv_lines[0].multipv, 1);
    assert!(!infos.is_empty());
    assert_eq!(infos.last().unwrap().depth, 3);
    assert_eq!(infos.last().unwrap().multipv, 1);

    // Mate-in-1 detection and HCE toggle (Kg6 covers h7/g7; b7 pawn prevents stalemate-in-1).
    let mate_in_1 = "7k/1p6/6K1/8/8/8/Q7/8 w - - 0 1";
    let m1 = engine
        .search(
            mate_in_1,
            &[],
            &SearchLimitsDto {
                max_depth: Some(2),
                ..Default::default()
            },
            false,
            Some(clock),
            1,
            |_| {},
        )
        .unwrap();
    assert_eq!(m1.mate_moves, Some(1));
    assert_eq!(m1.best_move_uci.as_deref(), Some("a2a8"));
    assert_eq!(m1.best_move_san.as_deref(), Some("Qa8#"));

    // Static eval parity between NNUE and HCE returns finite scores.
    let nnue_val = static_eval(STARTPOS_FEN, &[], true).unwrap();
    let hce_val = static_eval(STARTPOS_FEN, &[], false).unwrap();
    assert!(nnue_val.abs() < 2000 && hce_val.abs() < 2000);
}

#[test]
fn search_on_terminal_positions_returns_no_move() {
    let mut engine = SearchEngine::new(Some(8));
    let terminal_fens = [
        "7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", // checkmate
        "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", // stalemate loss
        "7k/8/6K1/8/8/8/8/8 w - - 0 1",   // draw (insufficient material)
    ];

    for fen in terminal_fens {
        let res = engine
            .search(
                fen,
                &[],
                &SearchLimitsDto {
                    max_depth: Some(2),
                    ..Default::default()
                },
                true,
                None,
                1,
                |_| {},
            )
            .unwrap();
        assert_eq!(res.best_move_uci, None, "expected no move for {fen}");
        assert_eq!(res.best_move_san, None, "expected no SAN move for {fen}");
        assert!(res.pv_uci.is_empty(), "expected empty PV for {fen}");
        assert!(res.pv_san.is_empty(), "expected empty PV SAN for {fen}");
        assert!(res.pv_lines.is_empty(), "expected empty pv_lines for {fen}");
    }
}

#[test]
fn search_engine_supports_multipv_and_resets_to_single_pv() {
    let mut engine = SearchEngine::new(Some(8));
    let mut infos = Vec::new();
    let res = engine
        .search(
            STARTPOS_FEN,
            &[],
            &SearchLimitsDto {
                max_depth: Some(3),
                ..Default::default()
            },
            true,
            None,
            3,
            |info| infos.push(info.clone()),
        )
        .unwrap();

    assert_eq!(res.depth, 3);
    assert_eq!(res.pv_lines.len(), 3);
    let ranks: Vec<u32> = res.pv_lines.iter().map(|l| l.multipv).collect();
    assert_eq!(ranks, vec![1, 2, 3]);

    let first_moves: std::collections::HashSet<&str> = res
        .pv_lines
        .iter()
        .map(|l| {
            assert_eq!(l.pv_uci.len(), l.pv_san.len());
            assert!(!l.pv_uci.is_empty());
            l.pv_uci[0].as_str()
        })
        .collect();
    assert_eq!(first_moves.len(), 3, "MultiPV root moves must be distinct");

    for pair in res.pv_lines.windows(2) {
        assert!(
            pair[0].score_cp >= pair[1].score_cp,
            "MultiPV scores must be non-increasing: {:?}",
            res.pv_lines
        );
    }

    let depth3_ranks: Vec<u32> = infos
        .iter()
        .filter(|i| i.depth == 3)
        .map(|i| i.multipv)
        .collect();
    assert_eq!(depth3_ranks, vec![1, 2, 3]);

    // Single legal move position (Ka1+Pb2 vs Kb3 -> only a1b1) clamps MultiPV=3 down to 1 line.
    let one_move_fen = "8/8/8/8/8/1k6/1P6/K7 w - - 0 1";
    let one_move_snap = inspect_position(one_move_fen, &[]).unwrap();
    assert_eq!(one_move_snap.legal_moves.len(), 1);
    let clamped = engine
        .search(
            one_move_fen,
            &[],
            &SearchLimitsDto {
                max_depth: Some(2),
                ..Default::default()
            },
            true,
            None,
            3,
            |_| {},
        )
        .unwrap();
    assert_eq!(clamped.pv_lines.len(), 1);
    assert_eq!(clamped.pv_lines[0].multipv, 1);

    // Subsequent single-PV search on same SearchEngine must not leak MultiPV=3.
    let reset = engine
        .search(
            STARTPOS_FEN,
            &[],
            &SearchLimitsDto {
                max_depth: Some(2),
                ..Default::default()
            },
            true,
            None,
            1,
            |_| {},
        )
        .unwrap();
    assert_eq!(reset.pv_lines.len(), 1);
    assert_eq!(reset.pv_lines[0].multipv, 1);
}

#[test]
fn parse_move_sequence_handles_edge_cases() {
    // Empty / whitespace / comments / result token only.
    let empty = parse_move_sequence(STARTPOS_FEN, "  {comment}\n; line comment\n1-0  ").unwrap();
    assert!(empty.uci_moves.is_empty());
    assert!(empty.san_moves.is_empty());

    // Nested brace comments and NAG annotations.
    let nested =
        parse_move_sequence(STARTPOS_FEN, "1. d3!? {outer {inner} end} e6!!").unwrap();
    assert_eq!(nested.uci_moves, vec!["d2d3", "e7e6"]);
    assert_eq!(nested.san_moves, vec!["d3", "e6"]);

    // Black move-number prefix from a black-to-move FEN.
    let black_fen = "rnbqkbnr/pppppppp/8/8/8/3P4/PPP1PPPP/RNBKQBNR b - - 0 1";
    let black_seq = parse_move_sequence(black_fen, "1...d6 2. e3").unwrap();
    assert_eq!(black_seq.uci_moves, vec!["d7d6", "e2e3"]);
    assert_eq!(black_seq.san_moves, vec!["d6", "e3"]);

    // Illegal move mid-sequence reports ply 2.
    let err = parse_move_sequence(STARTPOS_FEN, "1. d3 e1e8").unwrap_err();
    assert!(err.contains("ply 2"), "unexpected error: {err}");
}

#[test]
fn tablebase_custom_source_probe_and_search_hits() {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use vanguard::tb::{RandomAccessRead, TableKind, TablebaseSet, TbError, TbSource};
    use vanguard_wasm::bridge::{probe_tablebase, tb_status};

    struct SliceReader(Box<[u8]>);
    impl RandomAccessRead for SliceReader {
        fn len(&self) -> u64 {
            self.0.len() as u64
        }
        fn read_exact_at(&self, offset: u64, dst: &mut [u8]) -> Result<(), TbError> {
            let s = offset as usize;
            let e = s + dst.len();
            if e > self.0.len() {
                return Err(TbError::InvalidBlock("oob"));
            }
            dst.copy_from_slice(&self.0[s..e]);
            Ok(())
        }
    }

    let tb_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web/public/tb3");
    let wdl = fs::read(tb_dir.join("KQvK.vtbw")).unwrap().into_boxed_slice();
    let dtz = fs::read(tb_dir.join("KQvK.vtbd")).unwrap().into_boxed_slice();
    let dtm = fs::read(tb_dir.join("KQvK.vtbm")).unwrap().into_boxed_slice();

    let tb = Arc::new(
        TablebaseSet::from_sources(
            vec![
                (TableKind::Wdl, TbSource::Memory(wdl)),
                (TableKind::Dtz, TbSource::Custom(Box::new(SliceReader(dtz)))),
                (TableKind::Dtm, TbSource::Custom(Box::new(SliceReader(dtm)))),
            ],
            true,
        )
        .unwrap(),
    );

    let status = tb_status(Some(tb.as_ref()));
    assert!(status.loaded);
    assert_eq!(status.max_men, 3);
    assert_eq!(status.wdl_tables, 1);
    assert_eq!(status.dtz_tables, 1);
    assert_eq!(status.dtm_tables, 1);

    let fen = "8/8/8/4k3/8/5K2/3Q4/8 w - - 0 1";
    let probe = probe_tablebase(tb.as_ref(), fen, &[]).unwrap().unwrap();
    assert_eq!(probe.wdl, "win");
    assert!(probe.dtz.is_some());
    let dtm_plies = probe.dtm.expect("expected 50m-safe DTM from KQvK.vtbm");
    assert!(!probe.optimal_moves_uci.is_empty());

    let mut engine = SearchEngine::new(Some(4));
    engine.set_tablebases(Some(Arc::clone(&tb)));
    let res = engine
        .search(
            fen,
            &[],
            &SearchLimitsDto {
                max_depth: Some(2),
                ..Default::default()
            },
            true,
            None,
            1,
            |_| {},
        )
        .unwrap();
    assert!(res.best_move_uci.is_some());
    assert!(res.tb_hits > 0, "expected TB hits in WASM SearchEngine");
    assert_eq!(res.mate_moves, Some((dtm_plies as i32 + 1) / 2));
}
