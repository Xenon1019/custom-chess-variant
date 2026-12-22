use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use vanguard::tt::Bound;
use vanguard::{
    evaluate, score_to_mate_moves, Move, Position, SearchLimits, Searcher, Square,
    TranspositionTable, MATE_SCORE, MATE_THRESHOLD,
};

fn flip_fen_colors(fen: &str) -> String {
    let parts: Vec<&str> = fen.split_whitespace().collect();
    let ranks: Vec<String> = parts[0]
        .split('/')
        .rev()
        .map(|r| {
            r.chars()
                .map(|c| {
                    if c.is_ascii_uppercase() {
                        c.to_ascii_lowercase()
                    } else if c.is_ascii_lowercase() {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    }
                })
                .collect()
        })
        .collect();
    let flipped_board = ranks.join("/");
    let flipped_side = if parts[1] == "w" { "b" } else { "w" };
    format!(
        "{flipped_board} {flipped_side} {} {} {} {}",
        parts[2], parts[3], parts[4], parts[5]
    )
}

#[test]
fn eval_color_symmetry() {
    let fens = [
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1",
        "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
        "4k3/3n4/4n3/2N5/3N4/8/8/4K3 w - - 0 1",
        "r2qk2r/pp1n1ppp/2p1pn2/3p4/2PP4/2N2N2/PP2PPPP/R1BKQ2R w - - 0 1",
        "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
    ];
    for fen in fens {
        let pos = Position::from_fen(fen).unwrap();
        let flipped = Position::from_fen(&flip_fen_colors(fen)).unwrap();
        assert_eq!(evaluate(&pos), evaluate(&flipped), "symmetry for {fen}");
    }
}

#[test]
fn eval_variant_heuristics() {
    // Material: extra queen > extra rook > equal.
    let equal = Position::from_fen("7k/8/8/8/8/8/8/K7 w - - 0 1").unwrap();
    let rook = Position::from_fen("7k/8/8/8/8/8/8/K3R3 w - - 0 1").unwrap();
    let queen = Position::from_fen("7k/8/8/8/8/8/8/K3Q3 w - - 0 1").unwrap();
    assert!(evaluate(&queen) > evaluate(&rook));
    assert!(evaluate(&rook) > evaluate(&equal));

    // Passed pawn on d-file (promotes to Q) > b-file (promotes to N).
    let d_passer = Position::from_fen("7k/8/3P4/8/8/8/8/K7 w - - 0 1").unwrap();
    let b_passer = Position::from_fen("7k/8/1P6/8/8/8/8/K7 w - - 0 1").unwrap();
    assert!(evaluate(&d_passer) > evaluate(&b_passer));

    // Unblocked knight > heavily blocked knight.
    let open_n = Position::from_fen("7k/8/8/8/3N4/8/8/K7 w - - 0 1").unwrap();
    let blocked_n = Position::from_fen("7k/8/8/3P4/2PNP3/3P4/8/K7 w - - 0 1").unwrap();
    let open_n_diff = evaluate(&open_n) - evaluate(&equal);
    let blocked_n_diff = evaluate(&blocked_n) - evaluate(&Position::from_fen("7k/8/8/3P4/2P1P3/3P4/8/K7 w - - 0 1").unwrap());
    assert!(open_n_diff > blocked_n_diff);

    // Sheltered king on back rank > exposed forward king in MG (HCE).
    let safe_k = Position::from_fen("r2qk2r/ppp2ppp/8/8/8/8/PPP2PPP/R2QK2R w - - 0 1").unwrap();
    let exposed_k = Position::from_fen("r2qk2r/ppp2ppp/8/8/3K4/8/PPP2PPP/R2Q3R w - - 0 1").unwrap();
    assert!(
        vanguard::evaluate_hce(&safe_k) > vanguard::evaluate_hce(&exposed_k),
        "safe={} exposed={}",
        vanguard::evaluate_hce(&safe_k),
        vanguard::evaluate_hce(&exposed_k)
    );
}

#[test]
fn transposition_table_bounds_mate_normalization_and_lifecycle() {
    let mut tt = TranspositionTable::new_mb(1);
    let mv = Move::new_quiet(
        Square::from_algebraic("e2").unwrap(),
        Square::from_algebraic("e3").unwrap(),
    );

    // Normal score stored and retrieved across plies unchanged.
    tt.store(0x1111, mv, 125, 4, Bound::Exact, 2);
    let p = tt.probe(0x1111, 5).unwrap();
    assert_eq!(p.best_move, mv);
    assert_eq!(p.score, 125);
    assert_eq!(p.depth, 4);
    assert_eq!(p.bound, Bound::Exact);

    // Winning mate score normalized by ply.
    let mate_at_ply_4 = MATE_SCORE - 4;
    tt.store(0x2222, mv, mate_at_ply_4, 6, Bound::Lower, 4);
    let p_ply_2 = tt.probe(0x2222, 2).unwrap();
    assert_eq!(p_ply_2.score, MATE_SCORE - 2);
    assert_eq!(p_ply_2.bound, Bound::Lower);

    // Losing mate score normalized by ply.
    let loss_at_ply_3 = -MATE_SCORE + 3;
    tt.store(0x3333, mv, loss_at_ply_3, 5, Bound::Upper, 3);
    let p_ply_6 = tt.probe(0x3333, 6).unwrap();
    assert_eq!(p_ply_6.score, -MATE_SCORE + 6);
    assert_eq!(p_ply_6.bound, Bound::Upper);

    // Preserves best move if same key stored with Move::NONE.
    tt.store(0x1111, Move::NONE, 140, 5, Bound::Exact, 0);
    assert_eq!(tt.probe(0x1111, 0).unwrap().best_move, mv);

    // Clear and resize.
    tt.clear();
    assert!(tt.probe(0x1111, 0).is_none());
    tt.resize_mb(2);
    assert_eq!(tt.hashfull_permille(), 0);
}

#[test]
fn tactical_puzzles_mate_stalemate_and_variant_rules() {
    let mut searcher = Searcher::new(16);

    // 1a. Mate-in-1
    let m1 = Position::from_fen("7k/4K1pp/8/8/8/8/8/R7 w - - 0 1").unwrap();
    let res = searcher.search(
        &m1,
        &SearchLimits {
            max_depth: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move.unwrap().to_uci(), "a1a8", "res={res:?}");
    assert!(res.score >= MATE_THRESHOLD);
    assert_eq!(score_to_mate_moves(res.score), Some(1));

    // 1b. Mate-in-2
    let m2 = Position::from_fen("1r5k/1p3Ppp/8/5K2/8/8/Q7/R7 w - - 0 1").unwrap();
    let res = searcher.search(
        &m2,
        &SearchLimits {
            max_depth: Some(5),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move.unwrap().to_uci(), "a2a8", "res={res:?}");
    assert!(res.score >= MATE_THRESHOLD);

    // 2a. Stalemate-in-1 (winning in Vanguard)
    let s1 = Position::from_fen("7k/8/5KP1/8/8/8/8/8 w - - 0 1").unwrap();
    let res = searcher.search(
        &s1,
        &SearchLimits {
            max_depth: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move.unwrap().to_uci(), "f6f7");
    assert!(res.score >= MATE_THRESHOLD);

    // 2b. Stalemate-in-2
    let s2 = Position::from_fen("1k6/8/PK1N4/8/8/8/8/8 w - - 0 1").unwrap();
    let res = searcher.search(
        &s2,
        &SearchLimits {
            max_depth: Some(5),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move.unwrap().to_uci(), "a6a7");
    assert!(res.score >= MATE_THRESHOLD);

    // 3. K+B vs K stalemate-in-1 beats FIDE insufficient material draw.
    let kb_s1 = Position::from_fen("4B2k/8/6K1/8/8/8/8/8 w - - 0 1").unwrap();
    let res = searcher.search(
        &kb_s1,
        &SearchLimits {
            max_depth: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move.unwrap().to_uci(), "e8f7");
    assert!(res.score >= MATE_THRESHOLD);

    // 4a. Mate on move 50 (halfmove_clock = 99 -> 100) overrides 50-move draw.
    let m50 = Position::from_fen("7k/4K1pp/8/8/8/8/8/R7 w - - 99 50").unwrap();
    let res = searcher.search(
        &m50,
        &SearchLimits {
            max_depth: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move.unwrap().to_uci(), "a1a8", "res={res:?}");
    assert!(res.score >= MATE_THRESHOLD);

    // 4b. Stalemate on move 50 overrides both 50-move draw and insufficient material.
    let s50 = Position::from_fen("4B2k/8/6K1/8/8/8/8/8 w - - 99 50").unwrap();
    let res = searcher.search(
        &s50,
        &SearchLimits {
            max_depth: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move.unwrap().to_uci(), "e8f7");
    assert!(res.score >= MATE_THRESHOLD);

    // 5. Knight discovered check winning the Queen.
    let kt = Position::from_fen("8/8/8/8/8/2k5/1R5q/KN6 w - - 0 1").unwrap();
    let res = searcher.search(
        &kt,
        &SearchLimits {
            max_depth: Some(4),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move.unwrap().to_uci(), "b2h2");
    assert!(res.score > 300);

    // 6. Mandatory pawn capture trap stalemate-in-1 (either b5b6 or a1a6 wins immediately).
    let trap = Position::from_fen("k7/p1K5/8/1P6/8/8/8/R7 w - - 0 1").unwrap();
    let res = searcher.search(
        &trap,
        &SearchLimits {
            max_depth: Some(3),
            ..Default::default()
        },
    );
    let mv = res.best_move.unwrap().to_uci();
    assert!(mv == "b5b6" || mv == "a1a6", "unexpected move {mv}");
    assert!(res.score >= MATE_THRESHOLD);

    // 7. File-based promotion tactic: e7e8q mates while a7a8r drops rook.
    let promo = Position::from_fen("7k/P3P1pp/8/6K1/4b3/8/8/8 w - - 0 1").unwrap();
    let res = searcher.search(
        &promo,
        &SearchLimits {
            max_depth: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move.unwrap().to_uci(), "e7e8q");
    assert!(res.score >= MATE_THRESHOLD);
}

#[test]
fn winning_side_avoids_repetition_draw() {
    let mut pos = Position::from_fen("7k/8/8/8/8/8/8/K3Q3 w - - 0 1").unwrap();
    // Play a cycle so repetition awaits if White returns to e1.
    for uci in ["e1e2", "h8g8", "e2e1", "g8h8"] {
        let mv = pos.parse_uci_move(uci).unwrap();
        pos.make_move(mv);
    }
    let mut searcher = Searcher::new(8);
    let res = searcher.search(
        &pos,
        &SearchLimits {
            max_depth: Some(4),
            ..Default::default()
        },
    );
    assert!(res.score > 500, "should avoid repeating when winning a Queen");
}

#[test]
fn time_node_stop_limits_and_terminal_positions() {
    let pos = Position::startpos();
    let mut searcher = Searcher::new(8);

    // max_nodes stops near limit.
    let res = searcher.search(
        &pos,
        &SearchLimits {
            max_nodes: Some(5000),
            ..Default::default()
        },
    );
    assert!(res.best_move.is_some());
    assert!(pos.legal_moves().contains(res.best_move.unwrap()));
    assert!(res.nodes <= 12_000, "overshot max_nodes: {}", res.nodes);

    // movetime_ms completes promptly.
    let start = Instant::now();
    let res = searcher.search(
        &pos,
        &SearchLimits {
            movetime_ms: Some(120),
            ..Default::default()
        },
    );
    assert!(res.best_move.is_some());
    assert!(start.elapsed() < Duration::from_millis(1000));

    // Pre-set stop flag returns legal fallback move immediately.
    let flag = Arc::new(AtomicBool::new(true));
    let mut stopped = Searcher::with_stop_flag(8, Arc::clone(&flag));
    let res = stopped.search(
        &pos,
        &SearchLimits {
            infinite: true,
            ..Default::default()
        },
    );
    assert!(res.best_move.is_some());
    assert!(pos.legal_moves().contains(res.best_move.unwrap()));

    // Concurrent stop flag aborts infinite search cleanly.
    flag.store(false, Ordering::Relaxed);
    let flag2 = Arc::clone(&flag);
    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(60));
        flag2.store(true, Ordering::Relaxed);
    });
    let res = stopped.search(
        &pos,
        &SearchLimits {
            infinite: true,
            ..Default::default()
        },
    );
    handle.join().unwrap();
    assert!(res.best_move.is_some());
    assert!(pos.legal_moves().contains(res.best_move.unwrap()));

    // Terminal position returns None.
    let mate = Position::from_fen("7k/6Q1/5K2/8/8/8/8/8 b - - 0 1").unwrap();
    let res = searcher.search(
        &mate,
        &SearchLimits {
            max_depth: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(res.best_move, None);
    assert_eq!(res.score, -MATE_SCORE);
}

#[test]
fn search_callback_reports_monotonic_depths() {
    let pos = Position::startpos();
    let mut searcher = Searcher::new(8);
    let mut depths = Vec::new();
    let res = searcher.search_with_callback(
        &pos,
        &SearchLimits {
            max_depth: Some(4),
            ..Default::default()
        },
        |info| {
            depths.push(info.depth);
            assert!(!info.pv.is_empty());
        },
    );
    assert_eq!(depths, vec![1, 2, 3, 4]);
    assert_eq!(res.depth, 4);
    assert!(!res.pv.is_empty());
    assert_eq!(res.best_move, Some(res.pv[0]));
}

#[test]
fn custom_clock_drives_time_limits_deterministically() {
    use std::sync::atomic::AtomicU64;
    use vanguard::time::TimeManager;
    use vanguard::Color;

    static FAKE_NOW: AtomicU64 = AtomicU64::new(1000);
    fn fake_clock() -> u64 {
        FAKE_NOW.load(Ordering::Relaxed)
    }

    FAKE_NOW.store(1000, Ordering::Relaxed);
    let stop = Arc::new(AtomicBool::new(false));
    let limits = SearchLimits {
        movetime_ms: Some(110),
        clock_ms: Some(fake_clock),
        ..Default::default()
    };
    let tm = TimeManager::new(&limits, Color::White, Arc::clone(&stop));
    assert_eq!(tm.elapsed_ms(), 0);
    assert!(!tm.should_abort(0));
    assert!(!tm.should_stop_before_next_depth(0));

    FAKE_NOW.store(1050, Ordering::Relaxed);
    assert_eq!(tm.elapsed_ms(), 50);
    assert!(!tm.should_abort(0));

    // Hard limit for movetime=110 is 110 - 10 = 100 ms.
    FAKE_NOW.store(1100, Ordering::Relaxed);
    assert_eq!(tm.elapsed_ms(), 100);
    assert!(tm.should_abort(0));
    assert!(tm.should_stop_before_next_depth(0));

    // Clock rollback saturates to 0 rather than underflowing.
    FAKE_NOW.store(500, Ordering::Relaxed);
    assert_eq!(tm.elapsed_ms(), 0);
    assert!(!tm.should_abort(0));

    // Soft vs hard limit under wtime_ms (3025ms, movestogo=30 => soft=100ms, hard=300ms).
    FAKE_NOW.store(2000, Ordering::Relaxed);
    let clock_tm = TimeManager::new(
        &SearchLimits {
            wtime_ms: Some(3025),
            movestogo: Some(30),
            clock_ms: Some(fake_clock),
            ..Default::default()
        },
        Color::White,
        Arc::clone(&stop),
    );
    FAKE_NOW.store(2150, Ordering::Relaxed);
    assert!(clock_tm.should_stop_before_next_depth(0));
    assert!(!clock_tm.should_abort(0));
    FAKE_NOW.store(2300, Ordering::Relaxed);
    assert!(clock_tm.should_abort(0));

    // Search respects injected clock and finishes cleanly when clock advances in callback.
    FAKE_NOW.store(5000, Ordering::Relaxed);
    let pos = Position::startpos();
    let mut searcher = Searcher::new(8);
    let res = searcher.search_with_callback(
        &pos,
        &SearchLimits {
            movetime_ms: Some(60),
            clock_ms: Some(fake_clock),
            ..Default::default()
        },
        |info| {
            if info.depth >= 2 {
                FAKE_NOW.store(5100, Ordering::Relaxed);
            }
        },
    );
    assert!(res.best_move.is_some());
    assert!(res.depth >= 2);
    assert!(pos.legal_moves().contains(res.best_move.unwrap()));
}

#[test]
fn multipv_distinct_sorted_lines_nnue_and_hce() {
    use std::collections::HashSet;
    use vanguard::EvalMode;

    let fens = [
        Position::startpos().to_fen(),
        "7k/P3P1pp/8/6K1/4b3/8/8/8 w - - 0 1".to_string(),
    ];

    for mode in [EvalMode::Nnue, EvalMode::Hce] {
        for fen in &fens {
            let pos = Position::from_fen(fen).unwrap();
            let legal = pos.legal_moves();
            let mut searcher = Searcher::new(8);
            searcher.set_eval_mode(mode);
            searcher.set_multi_pv(3);
            assert_eq!(searcher.multi_pv(), 3);

            let mut by_depth: std::collections::BTreeMap<u32, Vec<u32>> =
                std::collections::BTreeMap::new();
            let res = searcher.search_with_callback(
                &pos,
                &SearchLimits {
                    max_depth: Some(4),
                    ..Default::default()
                },
                |info| {
                    by_depth.entry(info.depth).or_default().push(info.multipv);
                },
            );

            assert_eq!(res.pv_lines.len(), 3, "mode={mode:?} fen={fen}");
            assert_eq!(res.best_move, Some(res.pv_lines[0].pv[0]));
            assert_eq!(res.score, res.pv_lines[0].score);
            assert_eq!(res.pv, res.pv_lines[0].pv);

            let mut seen = HashSet::new();
            for (idx, line) in res.pv_lines.iter().enumerate() {
                assert_eq!(line.multipv, (idx + 1) as u32);
                assert!(!line.pv.is_empty());
                assert!(legal.contains(line.pv[0]));
                assert!(seen.insert(line.pv[0]), "duplicate root move in {res:?}");
                if idx > 0 {
                    assert!(
                        res.pv_lines[idx - 1].score >= line.score,
                        "scores not sorted descending: {:?}",
                        res.pv_lines
                    );
                }
            }

            assert_eq!(by_depth.get(&4).map(Vec::as_slice), Some(&[1, 2, 3][..]));
        }
    }
}

#[test]
fn multipv_clamps_to_legal_moves_and_terminal() {
    // Forced mandatory-capture/escape position with only 2 legal moves: Ka1->b1 or Ka1->b2.
    // Pinned pawn on d4 attacks Nc5 (pseudo-legal mandatory capture), so it cannot push!
    let forced_fen = "4k3/6b1/8/2n5/3P4/8/8/K7 w - - 0 1";
    let pos = Position::from_fen(forced_fen).unwrap();
    let legal_count = pos.legal_moves().len();
    assert!(legal_count < 5, "expected < 5 legal moves, got {legal_count}");

    let mut searcher = Searcher::new(4);
    searcher.set_multi_pv(5);
    let res = searcher.search(
        &pos,
        &SearchLimits {
            max_depth: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(res.pv_lines.len(), legal_count);

    // Terminal checkmate and stalemate-loss return empty pv_lines.
    for term_fen in [
        "7k/6Q1/5K2/8/8/8/8/8 b - - 0 1",
        "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1",
    ] {
        let tpos = Position::from_fen(term_fen).unwrap();
        let tres = searcher.search(
            &tpos,
            &SearchLimits {
                max_depth: Some(2),
                ..Default::default()
            },
        );
        assert_eq!(tres.best_move, None);
        assert!(tres.pv_lines.is_empty());
    }
}

#[test]
fn multipv_one_matches_default_single_pv() {
    let pos = Position::startpos();
    let limits = SearchLimits {
        max_depth: Some(4),
        ..Default::default()
    };

    let mut s_default = Searcher::new(8);
    let r_default = s_default.search(&pos, &limits);

    let mut s_one = Searcher::new(8);
    s_one.set_multi_pv(1);
    let r_one = s_one.search(&pos, &limits);

    assert_eq!(r_one.best_move, r_default.best_move);
    assert_eq!(r_one.score, r_default.score);
    assert_eq!(r_one.nodes, r_default.nodes);
    assert_eq!(r_one.pv_lines.len(), 1);
    assert_eq!(r_one.pv_lines[0].multipv, 1);
}
