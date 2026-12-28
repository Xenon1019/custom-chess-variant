use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tbgen::compress::{write_solved_dtm_table, write_solved_table};
use tbgen::dag::{direct_dependencies, topological_closure};
use tbgen::dtm::solve_dtm_table;
use tbgen::retrograde::solve_table;
use tbgen::verify::{verify_dtm_table_bellman, verify_table_bellman};
use vanguard::tb::{MaterialKey, TablebaseSet, Wdl};
use vanguard::{score_to_mate_moves, GameStatus, Position, SearchLimits, Searcher};

fn temp_tb_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "vanguard_tb_e2e_{tag}_{}_{}",
        std::process::id(),
        nanos
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn build_tables(dir: &Path, names: &[&str]) -> Arc<TablebaseSet> {
    let targets: Vec<MaterialKey> = names
        .iter()
        .map(|n| MaterialKey::from_name(n).unwrap())
        .collect();
    let plan = topological_closure(&targets);
    for key in plan {
        let deps = direct_dependencies(key);
        let child_tb = if deps.is_empty() {
            TablebaseSet::empty()
        } else {
            TablebaseSet::open_paths(dir.to_str().unwrap()).unwrap()
        };
        let solved = solve_table(key, &child_tb, 4);
        write_solved_table(dir, &solved, 4).unwrap();
    }
    Arc::new(TablebaseSet::open_paths(dir.to_str().unwrap()).unwrap())
}

#[test]
fn end_to_end_3men_conversion_repetition_50m_and_wdl_fallback() {
    let dir = temp_tb_dir("3men");
    let tb = build_tables(&dir, &["KQvK", "KRvK", "KBvK", "KNvK", "KPvK"]);

    // 1. Exhaustive Bellman verification on all 5 3-men tables.
    for name in ["KQvK", "KRvK", "KBvK", "KNvK", "KPvK"] {
        let key = MaterialKey::from_name(name).unwrap();
        let summary = verify_table_bellman(key, &tb, None, 4).expect("Bellman check must pass");
        assert!(summary.exhaustive);
        assert!(summary.checked_valid_states > 40_000);
    }

    // 2. KBvK 0-legal-move stalemate position is Loss (attacker won), whereas 1+-move KBvK is Draw!
    // White Kb6, Bc7 vs Black Ka8 (Black to move: a7/b7 attacked by Kb6, b8 attacked by Bc7 -> stalemate loss!)
    let kbvk_stale = Position::from_fen("k7/2B5/1K6/8/8/8/8/8 b - - 0 1").unwrap();
    assert_eq!(tb.probe_wdl(&kbvk_stale), Some(Wdl::Loss));
    assert_eq!(tb.probe_dtz(&kbvk_stale).unwrap().dtz, 0);

    let kbvk_draw = Position::from_fen("k7/2B5/1K6/8/8/8/8/8 w - - 0 1").unwrap();
    assert_eq!(tb.probe_wdl(&kbvk_draw), Some(Wdl::Draw));

    // 3. Play out KRvK to forced mate/stalemate with TB loaded (guaranteed win < 40 plies!).
    let mut pos = Position::from_fen("8/8/8/4k3/8/8/8/K6R w - - 0 1").unwrap();
    let mut searcher = Searcher::new(4);
    searcher.set_tablebases(Some(Arc::clone(&tb)));
    let mut plies = 0;
    while pos.game_status() == GameStatus::Ongoing && plies < 60 {
        let res = searcher.search(
            &pos,
            &SearchLimits {
                max_depth: Some(3),
                ..SearchLimits::default()
            },
        );
        let mv = res.best_move.expect("must have move");
        assert!(res.tb_hits > 0);
        pos.make_move(mv);
        plies += 1;
    }
    assert!(
        matches!(
            pos.game_status(),
            GameStatus::Checkmate {
                winner: vanguard::Color::White
            } | GameStatus::Stalemate {
                winner: vanguard::Color::White
            }
        ),
        "KRvK must convert to White win, got {:?} after {plies} plies",
        pos.game_status()
    );

    // 4. Root repetition avoidance: create a position with a prior history occurrence,
    // verify root filter demotes the repeating move and still wins.
    let mut rep_pos = Position::from_fen("7k/8/5K2/8/8/8/3R4/8 w - - 0 1").unwrap();
    let m1 = rep_pos.parse_uci_move("d2d3").unwrap();
    rep_pos.make_move(m1);
    let m2 = rep_pos.parse_uci_move("h8h7").unwrap();
    rep_pos.make_move(m2);
    let m3 = rep_pos.parse_uci_move("d3d2").unwrap();
    rep_pos.make_move(m3);
    let m4 = rep_pos.parse_uci_move("h7h8").unwrap();
    rep_pos.make_move(m4);
    let legal = rep_pos.legal_moves();
    let filter = tb
        .filter_root_moves(&mut rep_pos, &legal, true)
        .expect("root filter");
    assert_eq!(filter.best_wdl, Wdl::Win);
    assert!(
        !filter.filtered_moves.as_slice().contains(&m1),
        "repeating move d2d3 must be demoted from Win tier"
    );

    // 5. 50-move clock urgency: at halfmove_clock=98 with Kc2+Pd2 vs Ke4,
    // only the defended pawn push d2d3 zeroes the clock and wins before ply 100.
    let mut hmc_pos = Position::from_fen("8/8/8/8/4k3/8/2KP4/8 w - - 98 50").unwrap();
    assert_eq!(tb.probe_wdl(&hmc_pos), Some(Wdl::Win));
    let hmc_legal = hmc_pos.legal_moves();
    let hmc_filter = tb
        .filter_root_moves(&mut hmc_pos, &hmc_legal, true)
        .expect("hmc root filter");
    assert_eq!(hmc_filter.best_wdl, Wdl::Win);
    for &mv in hmc_filter.filtered_moves.as_slice() {
        assert_eq!(
            hmc_pos.piece_at(mv.from()).unwrap().1,
            vanguard::Piece::Pawn,
            "at hmc=96 only zeroing pawn push beats 50m clock, got {}",
            mv.to_uci()
        );
    }

    // 6. WDL-only fallback: remove .vtbd files and confirm root filtering still works cleanly.
    for entry in fs::read_dir(&dir).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) == Some("vtbd") {
            fs::remove_file(p).unwrap();
        }
    }
    let wdl_only = Arc::new(TablebaseSet::open_paths(dir.to_str().unwrap()).unwrap());
    assert_eq!(wdl_only.dtz_table_count(), 0);
    assert_eq!(wdl_only.wdl_table_count(), 5);
    let mut p_fb = Position::from_fen("8/8/8/4k3/8/8/8/K6Q w - - 0 1").unwrap();
    let l_fb = p_fb.legal_moves();
    let fb = wdl_only
        .filter_root_moves(&mut p_fb, &l_fb, true)
        .expect("WDL-only fallback must succeed");
    assert_eq!(fb.best_wdl, Wdl::Win);
    assert!(!fb.filtered_moves.is_empty());

    // 7. In-tree WDL probe from a 4-man position capturing into loaded 3-men TB.
    let mut s_tree = Searcher::new(2);
    s_tree.set_tablebases(Some(Arc::clone(&tb)));
    let pos_4m = Position::from_fen("8/8/8/4k3/4r3/8/4Q3/K7 w - - 0 1").unwrap();
    let res_4m = s_tree.search(
        &pos_4m,
        &SearchLimits {
            max_depth: Some(3),
            ..SearchLimits::default()
        },
    );
    assert!(
        res_4m.tb_hits > 0,
        "expected in-tree 3-man WDL probes after capture from 4-man position"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn end_to_end_3men_dtm_generation_verification_and_mate_reporting() {
    let dir = temp_tb_dir("3men_dtm");
    let names = ["KQvK", "KRvK", "KBvK", "KNvK", "KPvK"];
    let targets: Vec<MaterialKey> = names
        .iter()
        .map(|n| MaterialKey::from_name(n).unwrap())
        .collect();
    let plan = topological_closure(&targets);

    for key in plan {
        let deps = direct_dependencies(key);
        let child_tb = if deps.is_empty() {
            TablebaseSet::empty()
        } else {
            TablebaseSet::open_paths(dir.to_str().unwrap()).unwrap()
        };
        let solved = solve_table(key, &child_tb, 4);
        write_solved_table(&dir, &solved, 4).unwrap();
        let solved_dtm = solve_dtm_table(key, &child_tb, 4);
        write_solved_dtm_table(&dir, &solved_dtm, 4).unwrap();
    }

    let tb = Arc::new(TablebaseSet::open_paths(dir.to_str().unwrap()).unwrap());
    assert_eq!(tb.dtm_table_count(), 5);

    // 1. Exhaustive forward Bellman check on all 5 3-men .vtbm tables.
    for name in names {
        let key = MaterialKey::from_name(name).unwrap();
        let summary =
            verify_dtm_table_bellman(key, &tb, None, 4).expect("DTM Bellman check must pass");
        assert!(summary.exhaustive);
        assert!(summary.checked_valid_states > 40_000);
    }

    // 2. KBvK stalemate (0 legal moves) is Loss in 0, non-stalemate is Draw.
    let kbvk_stale = Position::from_fen("k7/2B5/1K6/8/8/8/8/8 b - - 0 1").unwrap();
    let p_stale = tb.probe_dtm(&kbvk_stale).unwrap();
    assert_eq!(p_stale.wdl, Wdl::Loss);
    assert_eq!(p_stale.dtm, 0);

    let kbvk_draw = Position::from_fen("k7/2B5/1K6/8/8/8/8/8 w - - 0 1").unwrap();
    assert_eq!(tb.probe_dtm(&kbvk_draw).unwrap().wdl, Wdl::Draw);

    // 3. KRvK at depth 1 immediately reports exact mate-in-N from DTM and finishes in exact DTM plies.
    let mut pos = Position::from_fen("8/8/8/4k3/8/8/8/K6R w - - 0 1").unwrap();
    let expected_dtm = tb.probe_dtm(&pos).unwrap();
    assert_eq!(expected_dtm.wdl, Wdl::Win);
    let expected_mate = (expected_dtm.dtm as i32 + 1) / 2;

    let mut searcher = Searcher::new(4);
    searcher.set_tablebases(Some(Arc::clone(&tb)));
    let first = searcher.search(
        &pos,
        &SearchLimits {
            max_depth: Some(1),
            ..SearchLimits::default()
        },
    );
    assert_eq!(score_to_mate_moves(first.score), Some(expected_mate));

    let mut plies = 0u16;
    while pos.game_status() == GameStatus::Ongoing && plies < 100 {
        let res = searcher.search(
            &pos,
            &SearchLimits {
                max_depth: Some(1),
                ..SearchLimits::default()
            },
        );
        let mv = res.best_move.expect("must have move");
        pos.make_move(mv);
        plies += 1;
    }
    assert_eq!(plies, expected_dtm.dtm);
    assert!(matches!(
        pos.game_status(),
        GameStatus::Checkmate {
            winner: vanguard::Color::White
        } | GameStatus::Stalemate {
            winner: vanguard::Color::White
        }
    ));

    let _ = fs::remove_dir_all(&dir);
}
