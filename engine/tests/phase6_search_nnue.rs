use std::io;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vanguard::nnue::{default_net, Accumulator, NnueNet, EXPECTED_FILE_LEN};
use vanguard::search::see;
use vanguard::{
    evaluate, evaluate_hce, EvalMode, GameStatus, Position, SearchLimits, Searcher, UciEngine,
    MATE_THRESHOLD,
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
