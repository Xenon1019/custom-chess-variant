use std::fs;
use std::path::PathBuf;

use vanguard::sprt::{
    run_match, AdjudicationConfig, EngineSpec, MatchConfig, OpeningBook, SprtStatus, TimeControl,
};
use vanguard::EvalMode;

#[test]
fn builtin_paired_match_with_pgn_and_concurrency() {
    let pgn_path = std::env::temp_dir().join(format!(
        "vanguard_sprt_builtin_{}.pgn",
        std::process::id()
    ));
    let _ = fs::remove_file(&pgn_path);

    let config = MatchConfig {
        engine_a: EngineSpec::Builtin {
            name: "nnue".to_string(),
            eval_mode: EvalMode::Nnue,
            hash_mb: 4,
        },
        engine_b: EngineSpec::Builtin {
            name: "hce".to_string(),
            eval_mode: EvalMode::Hce,
            hash_mb: 4,
        },
        time_control: TimeControl::Depth(2),
        sprt: None,
        max_pairs: 2,
        concurrency: 2,
        book: OpeningBook::generate(2, 4, 101, 200),
        adjudication: AdjudicationConfig::default(),
        pgn_path: Some(pgn_path.clone()),
    };

    let mut progress_calls = 0usize;
    let summary = run_match(&config, |stats, status, llr, pairs| {
        progress_calls += 1;
        assert_eq!(status, SprtStatus::Continue);
        assert!(llr.is_none());
        assert_eq!(stats.games(), (pairs * 2) as u64);
    })
    .expect("builtin match should succeed");

    assert_eq!(progress_calls, 2);
    assert_eq!(summary.completed_pairs, 2);
    assert_eq!(summary.stats.games(), 4);
    assert_eq!(summary.stats.pentanomial.total_pairs(), 2);
    assert_eq!(summary.stats.forfeits_a.total(), 0);
    assert_eq!(summary.stats.forfeits_b.total(), 0);

    let pgn = fs::read_to_string(&pgn_path).expect("PGN file should exist");
    let _ = fs::remove_file(&pgn_path);
    assert_eq!(pgn.matches("[Variant \"custom-variant\"]").count(), 4);
    assert_eq!(pgn.matches("[SetUp \"1\"]").count(), 4);
}

#[test]
fn uci_subprocess_match_clean_handshake_and_shutdown() {
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_vanguard"));

    let config = MatchConfig {
        engine_a: EngineSpec::Uci {
            name: "uci-nnue".to_string(),
            path: bin.clone(),
            hash_mb: 4,
            options: vec![("UseNNUE".to_string(), "true".to_string())],
            verbose_stderr: false,
        },
        engine_b: EngineSpec::Uci {
            name: "uci-hce".to_string(),
            path: bin,
            hash_mb: 4,
            options: vec![("UseNNUE".to_string(), "false".to_string())],
            verbose_stderr: false,
        },
        time_control: TimeControl::Depth(2),
        sprt: None,
        max_pairs: 2,
        concurrency: 2,
        book: OpeningBook::generate(2, 4, 202, 200),
        adjudication: AdjudicationConfig::default(),
        pgn_path: None,
    };

    let summary = run_match(&config, |_, _, _, _| {}).expect("UCI subprocess match should succeed");

    assert_eq!(summary.completed_pairs, 2);
    assert_eq!(summary.stats.games(), 4);
    assert_eq!(summary.stats.pentanomial.total_pairs(), 2);
    assert_eq!(summary.stats.forfeits_a.total(), 0);
    assert_eq!(summary.stats.forfeits_b.total(), 0);
}

#[test]
fn stalemate_loss_is_adjudicated_as_win_not_draw() {
    // White has Kf6 + Ph6 vs Black Kh8 + Ph7.
    // 1. Kf7 leaves Black with no legal moves and NOT in check -> Stalemate-loss (White wins).
    // No checkmate exists for White on this board.
    let fen = "7k/7p/5K1P/8/8/8/8/8 w - - 0 1";
    let book = OpeningBook::from_fens(&[fen]).expect("stalemate test FEN must be ongoing");

    let config = MatchConfig {
        engine_a: EngineSpec::Builtin {
            name: "a".to_string(),
            eval_mode: EvalMode::Nnue,
            hash_mb: 1,
        },
        engine_b: EngineSpec::Builtin {
            name: "b".to_string(),
            eval_mode: EvalMode::Hce,
            hash_mb: 1,
        },
        time_control: TimeControl::Depth(2),
        sprt: None,
        max_pairs: 1,
        concurrency: 1,
        book,
        adjudication: AdjudicationConfig {
            resign_cp: None,
            draw_movenumber: None,
            max_plies: 4,
            ..Default::default()
        },
        pgn_path: None,
    };

    let pgn_path = std::env::temp_dir().join(format!(
        "vanguard_sprt_stalemate_{}.pgn",
        std::process::id()
    ));
    let _ = fs::remove_file(&pgn_path);
    let mut cfg_pgn = config;
    cfg_pgn.pgn_path = Some(pgn_path.clone());

    let summary = run_match(&cfg_pgn, |_, _, _, _| {}).expect("stalemate match should succeed");
    let pgn = fs::read_to_string(&pgn_path).expect("PGN should exist");
    let _ = fs::remove_file(&pgn_path);

    // White wins both color-reversed games via stalemate-loss: 1 win, 1 loss, 0 draws for A.
    assert_eq!(summary.stats.wins_a, 1, "expected 1 win for A, PGN:\n{pgn}");
    assert_eq!(summary.stats.losses_a, 1, "expected 1 loss for A, PGN:\n{pgn}");
    assert_eq!(summary.stats.draws, 0, "stalemate must NOT be scored as draw, PGN:\n{pgn}");
    assert_eq!(summary.stats.pentanomial.as_array(), [0, 0, 1, 0, 0]);
    assert_eq!(
        pgn.matches("[Termination \"stalemate-loss\"]").count(),
        2,
        "expected both games to terminate by stalemate-loss, PGN:\n{pgn}"
    );
}
