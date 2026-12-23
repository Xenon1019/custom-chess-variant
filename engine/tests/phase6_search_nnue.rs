use std::io;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vanguard::nnue::{default_net, Accumulator, NnueNet, EXPECTED_FILE_LEN};
use vanguard::search::see;
use vanguard::{
    evaluate, evaluate_hce, Color, EvalMode, GameStatus, Move, Position, SearchLimits, Searcher,
    Square, UciEngine, MATE_THRESHOLD,
};

#[derive(Clone)]
struct SharedBuf(Arc<Mutex<Vec<u8>>>);

impl io::Write for SharedBuf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn wait_for_bestmoves(data: &Arc<Mutex<Vec<u8>>>, expected: usize) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let count = {
            let raw = String::from_utf8(data.lock().unwrap().clone()).unwrap();
            raw.lines().filter(|l| l.starts_with("bestmove ")).count()
        };
        if count >= expected {
            return;
        }
        thread::sleep(Duration::from_millis(2));
    }
    panic!("timed out waiting for {expected} bestmove line(s)");
}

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
    let flipped_side = if parts[1] == "w" { "b" } else { "w" };
    format!(
        "{} {flipped_side} {} {} {} {}",
        ranks.join("/"),
        parts[2],
        parts[3],
        parts[4],
        parts[5]
    )
}

#[test]
fn see_respects_vanguard_knight_asymmetry_and_chains() {
    // 1. Asymmetric blocked knight: White Nc3xe4 -> {d3,e3} empty; Black ne4->c3 blocked by c4=p.
    // Re-take by Black on e4? No defender -> winning knight capture.
    let pos = Position::from_fen("7k/8/8/8/2p1n3/2N5/8/K7 w - - 0 1").unwrap();
    let mv = pos.parse_uci_move("c3e4").unwrap();
    assert_eq!(see(&pos, mv), 275);

    // 2. Losing queen capture into pawn-defended pawn.
    let pos = Position::from_fen("7k/4p3/3p4/8/8/8/8/K2Q4 w - - 0 1").unwrap();
    let mv = pos.parse_uci_move("d1d6").unwrap();
    assert!(see(&pos, mv) < 0, "Qxd6 defended by pe7 should be losing SEE");

    // 3. Asymmetric knight defense: White Qxf7 -> Black nf6->f7? No, put black knight on d8 -> f7 uses {e8,f8} (empty).
    let open_kdef = Position::from_fen("3n3k/5p2/8/8/8/8/8/K4Q2 w - - 0 1").unwrap();
    assert!(see(&open_kdef, open_kdef.parse_uci_move("f1f7").unwrap()) < 0);

    // Block {e8,f8} with e8=r? Wait e8 is own piece; d8->f7 uses {e8,f8}. Blocking e8 disables nd8 defense.
    let blocked_kdef = Position::from_fen("3nr2k/5p2/8/8/8/8/8/K4Q2 w - - 0 1").unwrap();
    assert!(see(&blocked_kdef, blocked_kdef.parse_uci_move("f1f7").unwrap()) > 0);

    // 4. Promotion SEE is strongly positive.
    let promo = Position::from_fen("7k/3P4/8/8/8/8/8/K7 w - - 0 1").unwrap();
    let pmv = promo.parse_uci_move("d7d8q").unwrap();
    assert!(see(&promo, pmv) > 700);
}

#[test]
fn nnue_loader_symmetry_and_incremental_accumulator() {
    let net = default_net();
    assert_eq!(net.to_bytes().len(), EXPECTED_FILE_LEN);

    // Rejects wrong length and wrong magic.
    assert!(NnueNet::from_bytes(&[]).is_err());
    let mut bad_magic = net.to_bytes();
    bad_magic[0] = b'X';
    assert!(NnueNet::from_bytes(&bad_magic).is_err());

    // Exact color symmetry across positions.
    let fens = [
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1",
        "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
        "4k3/3n4/4n3/2N5/3N4/8/8/4K3 w - - 0 1",
        "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
    ];
    for fen in fens {
        let pos = Position::from_fen(fen).unwrap();
        let flipped = Position::from_fen(&flip_fen_colors(fen)).unwrap();
        assert_eq!(evaluate(&pos), evaluate(&flipped), "NNUE symmetry for {fen}");
    }

    // Incremental accumulator matches full refresh across a 40-ply game + null moves.
    let mut pos = Position::startpos();
    let mut acc = Accumulator::refresh(net, &pos);
    let mut searcher = Searcher::new(8);
    searcher.set_eval_mode(EvalMode::Hce);
    for _ in 0..40 {
        if pos.game_status() != GameStatus::Ongoing {
            break;
        }
        let null_undo = pos.make_null_move();
        assert_eq!(acc, Accumulator::refresh(net, &pos));
        pos.unmake_null_move(null_undo);

        let res = searcher.search(
            &pos,
            &SearchLimits {
                max_depth: Some(2),
                ..Default::default()
            },
        );
        let mv = res.best_move.unwrap();
        let (_, moved_piece) = pos.piece_at(mv.from()).unwrap();
        let captured = pos.piece_at(mv.to()).map(|(_, p)| p);
        let us = pos.side_to_move();
        pos.make_move(mv);
        acc = Accumulator::apply_move(net, &acc, us, moved_piece, mv, captured);
        assert_eq!(acc, Accumulator::refresh(net, &pos));
    }

    // Trained NNUE distinguishes clear material advantages.
    let equal = Position::from_fen("7k/8/8/8/8/8/8/K7 w - - 0 1").unwrap();
    let rook = Position::from_fen("7k/8/8/8/8/8/8/K3R3 w - - 0 1").unwrap();
    let queen = Position::from_fen("7k/8/8/8/8/8/8/K3Q3 w - - 0 1").unwrap();
    assert!(evaluate(&queen) > evaluate(&rook));
    assert!(evaluate(&rook) > evaluate(&equal));
    assert!(evaluate_hce(&queen) > evaluate_hce(&rook));
}

#[test]
fn advanced_search_stalemate_safety_and_modes() {
    let limits_d3 = SearchLimits {
        max_depth: Some(3),
        ..Default::default()
    };
    let limits_d5 = SearchLimits {
        max_depth: Some(5),
        ..Default::default()
    };

    for mode in [EvalMode::Nnue, EvalMode::Hce] {
        let mut s = Searcher::new(16);
        s.set_eval_mode(mode);

        // Stalemate-in-1 (K+B vs K) still beats insufficient material.
        let kb_s1 = Position::from_fen("4B2k/8/6K1/8/8/8/8/8 w - - 0 1").unwrap();
        let res = s.search(&kb_s1, &limits_d3);
        assert_eq!(res.best_move.unwrap().to_uci(), "e8f7", "mode={mode:?}");
        assert!(res.score >= MATE_THRESHOLD, "mode={mode:?}");

        // Stalemate-in-2 still found with NMP/RFP guarded off.
        let s2 = Position::from_fen("1k6/8/PK1N4/8/8/8/8/8 w - - 0 1").unwrap();
        let res = s.search(&s2, &limits_d5);
        assert_eq!(res.best_move.unwrap().to_uci(), "a6a7", "mode={mode:?}");
        assert!(res.score >= MATE_THRESHOLD, "mode={mode:?}");

        // Aspiration window path on startpos at depth 6.
        let start = Position::startpos();
        let res = s.search(
            &start,
            &SearchLimits {
                max_depth: Some(6),
                ..Default::default()
            },
        );
        assert_eq!(res.depth, 6);
        assert!(res.best_move.is_some());
    }
}

#[test]
fn uci_use_nnue_option_toggle() {
    let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
    let data = Arc::clone(&buf.0);
    let mut engine = UciEngine::new(buf);

    engine.handle_line("uci");
    engine.handle_line("setoption name UseNNUE value true");
    engine.handle_line("position startpos");
    engine.handle_line("go depth 4");
    wait_for_bestmoves(&data, 1);

    engine.handle_line("setoption name UseNNUE value false");
    engine.handle_line("go depth 4");
    wait_for_bestmoves(&data, 2);
    engine.handle_line("quit");
    engine.shutdown();

    let raw = String::from_utf8(data.lock().unwrap().clone()).unwrap();
    assert!(raw.lines().any(|l| l == "option name UseNNUE type check default true"));
    assert_eq!(raw.lines().filter(|l| l.starts_with("bestmove ")).count(), 2);
}

#[test]
fn see_king_defender_attacker_and_qsearch_not_pruned() {
    // 1. Supported capture onto a King-defended square must be winning (+95), not negative.
    let supported = Position::from_fen("8/8/3k4/4p3/8/8/4Q3/K3R3 w - - 0 1").unwrap();
    let mv = supported.parse_uci_move("e2e5").unwrap();
    assert_eq!(see(&supported, mv), 95);

    // Supported capture by higher-value attacker onto King-defended square:
    // After 1. Rxe5, Black's Qe7xe5 (supported by Re8, against White Kf5) has SEE = +500.
    // Under the King=>0 bug, SEE(e7e5) = -420.
    let qsearch_pos = Position::from_fen("4r2k/4q3/8/4pK2/4R3/8/8/1Q6 w - - 0 1").unwrap();
    assert!(!qsearch_pos.is_in_check(Color::White));
    let mut after_rxe5 = qsearch_pos.clone();
    let rxe5 = after_rxe5.parse_uci_move("e4e5").unwrap();
    after_rxe5.make_move(rxe5);
    let qxe5 = after_rxe5.parse_uci_move("e7e5").unwrap();
    assert_eq!(see(&after_rxe5, qxe5), 500);

    // 2. Unsupported capture onto a King-defended square must be losing SEE.
    let unsupported = Position::from_fen("8/8/3k4/4p3/8/8/4Q3/K7 w - - 0 1").unwrap();
    let u_mv = unsupported.parse_uci_move("e2e5").unwrap();
    assert!(see(&unsupported, u_mv) < 0);

    // 3. King captures undefended pawn -> +95.
    let k_free = Position::from_fen("k7/8/8/4p3/4K3/8/8/8 w - - 0 1").unwrap();
    let k_mv = k_free.parse_uci_move("e4e5").unwrap();
    assert_eq!(see(&k_free, k_mv), 95);

    // 4. King captures defended pawn (pseudo-legal move passed directly to SEE) -> strongly negative.
    let k_def = Position::from_fen("k3r3/8/8/4p3/4K3/8/8/8 w - - 0 1").unwrap();
    let illegal_k_mv = Move::new_capture(
        Square::from_algebraic("e4").unwrap(),
        Square::from_algebraic("e5").unwrap(),
    );
    assert!(see(&k_def, illegal_k_mv) < -10_000);
}

#[test]
fn qsearch_does_not_prune_king_defended_supported_capture() {
    // White is not in check so depth=1 enters qsearch at ply=1 after 1. Rxe5.
    // Under the King=>0 bug, Black's supported Qe7xe5 has SEE=-420 and is pruned in qsearch,
    // causing depth=1 to blunder e4e5.
    let qsearch_pos = Position::from_fen("4r2k/4q3/8/4pK2/4R3/8/8/1Q6 w - - 0 1").unwrap();
    assert!(!qsearch_pos.is_in_check(Color::White));

    for mode in [EvalMode::Nnue, EvalMode::Hce] {
        let mut s = Searcher::new(16);
        s.set_eval_mode(mode);
        let res = s.search(
            &qsearch_pos,
            &SearchLimits {
                max_depth: Some(1),
                ..Default::default()
            },
        );
        assert_ne!(
            res.best_move.unwrap().to_uci(),
            "e4e5",
            "mode={mode:?} blundered Rxe5 into supported Qxe5 at depth=1 (score={})",
            res.score
        );
    }
}

#[test]
fn stalemate_loss_guard_with_non_pawn_pieces() {
    // Direct stalemated cage: Black has 3 non-pawn pieces (Bf8, Ng8, Nh7) and +885 cp material.
    let stalemated =
        Position::from_fen("5bnk/4p1pn/4P1Pp/7P/8/8/8/K7 b - - 0 1").unwrap();
    assert_eq!(
        stalemated.game_status(),
        GameStatus::Stalemate {
            winner: Color::White
        }
    );
    assert_eq!(stalemated.non_pawn_piece_count(Color::Black), 3);

    // Material-sacrifice stalemate-in-2 (equal B+2N): 1. d5b3 forces Vanguard mandatory capture
    // 1... a4xb3 (leaving Black +335 cp ahead), then 2. Kb1 stalemates Black's 3 non-pawn pieces
    // at ply=3 in a non-PV negamax node where RFP/NMP would fire without the legality guard.
    let s2_sac = Position::from_fen("5bnk/4p1pn/4P1Pp/3B3P/p7/8/1P6/K5NN w - - 0 1").unwrap();
    let mut check_line = s2_sac.clone();
    let bb3 = check_line.parse_uci_move("d5b3").unwrap();
    check_line.make_move(bb3);
    let black_replies: Vec<String> = check_line
        .legal_moves()
        .iter()
        .map(|m| m.to_uci())
        .collect();
    assert_eq!(black_replies, vec!["a4b3"]);
    let axb3 = check_line.parse_uci_move("a4b3").unwrap();
    check_line.make_move(axb3);
    let kb1 = check_line.parse_uci_move("a1b1").unwrap();
    check_line.make_move(kb1);
    assert_eq!(
        check_line.game_status(),
        GameStatus::Stalemate {
            winner: Color::White
        }
    );
    assert_eq!(check_line.non_pawn_piece_count(Color::Black), 3);

    for mode in [EvalMode::Nnue, EvalMode::Hce] {
        let mut s = Searcher::new(16);
        s.set_eval_mode(mode);

        let res = s.search(
            &stalemated,
            &SearchLimits {
                max_depth: Some(4),
                ..Default::default()
            },
        );
        assert_eq!(res.best_move, None, "mode={mode:?}");
        assert!(res.score <= -MATE_THRESHOLD, "mode={mode:?}");

        // Stalemate-in-1 (White to move): e5e6 traps Black's 3 non-pawn pieces.
        let s1 = Position::from_fen("5bnk/4p1pn/6Pp/4P2P/8/8/8/RK6 w - - 0 1").unwrap();
        let res_s1 = s.search(
            &s1,
            &SearchLimits {
                max_depth: Some(4),
                ..Default::default()
            },
        );
        assert_eq!(
            res_s1.best_move.unwrap().to_uci(),
            "e5e6",
            "mode={mode:?}"
        );
        assert!(res_s1.score >= MATE_THRESHOLD, "mode={mode:?}");

        // Material-sacrifice stalemate-in-2 (White to move): must find forced stalemate-in-2 at depth=4.
        let res_s2 = s.search(
            &s2_sac,
            &SearchLimits {
                max_depth: Some(4),
                ..Default::default()
            },
        );
        assert!(
            res_s2.score >= MATE_THRESHOLD,
            "mode={mode:?}, best={}, score={}",
            res_s2.best_move.map(|m| m.to_uci()).unwrap_or_default(),
            res_s2.score
        );
    }
}

#[test]
fn searcher_struct_is_heap_boxed_and_small() {
    assert!(
        std::mem::size_of::<Searcher>() <= 4096,
        "Searcher size was {} bytes",
        std::mem::size_of::<Searcher>()
    );
}

#[test]
fn nnue_from_file_evaluate_with_net_and_searcher_swap() {
    use std::sync::Arc;
    use vanguard::nnue::{evaluate_with_net, DEFAULT_EVAL_FILE};

    assert_eq!(DEFAULT_EVAL_FILE, "assets/vanguard.nnue");
    assert!(NnueNet::from_file("nonexistent_vanguard_file.nnue").is_err());

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp_valid = std::env::temp_dir().join(format!("vanguard_net_ok_{nonce}.nnue"));
    let temp_bad = std::env::temp_dir().join(format!("vanguard_net_bad_{nonce}.nnue"));

    let zeroed = NnueNet::zeroed();
    std::fs::write(&temp_valid, zeroed.to_bytes()).unwrap();
    std::fs::write(&temp_bad, b"BAD!").unwrap();

    let loaded = NnueNet::from_file(&temp_valid).expect("valid temp NNUE must load");
    let bad_res = NnueNet::from_file(&temp_bad);

    let _ = std::fs::remove_file(&temp_valid);
    let _ = std::fs::remove_file(&temp_bad);

    assert!(bad_res.is_err());

    let pos = Position::startpos();
    assert_eq!(evaluate_with_net(&loaded, &pos), 0);
    assert_ne!(evaluate_with_net(default_net(), &pos), 0);

    let mut searcher = Searcher::new(16);
    searcher.set_eval_mode(EvalMode::Nnue);
    let limits = SearchLimits {
        max_depth: Some(1),
        ..Default::default()
    };
    let default_score = searcher.search(&pos, &limits).score;
    assert_ne!(default_score, 0);

    searcher.set_nnue_net(Arc::new(loaded));
    let swapped_score = searcher.search(&pos, &limits).score;
    assert_eq!(swapped_score, 0);
}
