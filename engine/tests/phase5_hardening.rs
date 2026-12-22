use std::io;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vanguard::variant::STARTPOS_FEN;
use vanguard::{format_san, parse_san, GameStatus, Position, SearchLimits, Searcher, UciEngine};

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

#[test]
fn malformed_fen_and_san_never_panic() {
    let bad_fens = [
        "",
        "   ",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1 extra",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR x - - 0 1",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w KK - 0 1",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - e4 0 1",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - z3 0 1",
        "pnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 0",
        "rnbq1bnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKKBNR w - - 0 1",
        "7k/6pp/5K2/8/8/8/8/R7 b - - 0 1",
        "♞♞♞ w - - 0 1",
    ];
    for fen in bad_fens {
        assert!(Position::from_fen(fen).is_err(), "expected err for '{fen}'");
    }

    let pos = Position::startpos();
    let bad_sans = [
        "",
        "   ",
        "O-O",
        "O-O-O",
        "0-0",
        "0-0-0",
        "e4",
        "e3+",
        "e3#",
        "a8=Q",
        "d8=K",
        "=",
        "x",
        "+",
        "#",
        "Qe1e2x",
        "♟e3",
        "ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ",
    ];
    for san in bad_sans {
        assert!(parse_san(&pos, san).is_err(), "expected err for '{san}'");
    }
}

#[test]
fn uci_hardening_and_rapid_commands() {
    let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
    let data = Arc::clone(&buf.0);
    let mut engine = UciEngine::new(buf);

    let commands = [
        "",
        "   ",
        "bogus command",
        "stop",
        "stop",
        "setoption",
        "setoption name",
        "setoption name Hash value 0",
        "setoption name Hash value 99999",
        "setoption name Hash value notanumber",
        "setoption name MoveNotation value bogus",
        "setoption name UCI_Variant value standard",
        "setoption name UnknownOpt value 1",
        "position",
        "position fen 8/8/8",
        "position startpos moves d2d3 z9z9",
        "go depth abc",
        "go nodes -1",
        "go movetime xyz",
        "go infinite",
        "ucinewgame",
        "position startpos moves d2d3 e7e6",
        "go depth 2",
        "quit",
    ];

    let mut expected_bestmoves = 0usize;
    for cmd in commands {
        let keep_going = engine.handle_line(cmd);
        if cmd == "go depth 2" {
            expected_bestmoves += 1;
            wait_for_bestmoves(&data, expected_bestmoves);
        }
        if !keep_going {
            break;
        }
    }
    engine.shutdown();

    let raw = String::from_utf8(data.lock().unwrap().clone()).unwrap();
    for line in raw.lines() {
        assert!(
            line.starts_with("id ")
                || line.starts_with("option ")
                || line == "uciok"
                || line == "readyok"
                || line.starts_with("info ")
                || line.starts_with("bestmove "),
            "non-UCI stdout line: '{line}'"
        );
    }
    assert!(raw.lines().any(|l| l.starts_with("bestmove ")));
}

#[test]
fn selfplay_invariants_across_diverse_positions() {
    let start_fens = [
        STARTPOS_FEN,
        "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
        "r2qk2r/pp1n1ppp/2p1pn2/3p4/2PP4/2N2N2/PP2PPPP/R1BKQ2R w - - 0 1",
        "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
    ];
    let limits = SearchLimits {
        max_depth: Some(3),
        ..Default::default()
    };

    for (game_idx, fen) in start_fens.iter().enumerate() {
        let mut pos = Position::from_fen(fen).unwrap();
        let mut white = Searcher::new(8);
        let mut black = Searcher::new(8);

        for ply in 0..80 {
            if pos.game_status() != GameStatus::Ongoing {
                break;
            }
            let searcher = if ply % 2 == 0 {
                &mut white
            } else {
                &mut black
            };
            let res = searcher.search(&pos, &limits);
            let mv = res.best_move.expect("ongoing position must yield best_move");
            assert!(
                pos.legal_moves().contains(mv),
                "game {game_idx} ply {ply}: illegal best_move {}",
                mv.to_uci()
            );

            // Every PV move must be sequentially legal.
            let mut pv_pos = pos.clone();
            for &pv_mv in &res.pv {
                assert!(
                    pv_pos.legal_moves().contains(pv_mv),
                    "game {game_idx} ply {ply}: illegal PV move {}",
                    pv_mv.to_uci()
                );
                pv_pos.make_move(pv_mv);
            }

            // SAN & UCI round-trips must agree.
            let san = format_san(&pos, mv).unwrap();
            assert_eq!(parse_san(&pos, &san).unwrap(), mv);
            assert_eq!(pos.parse_uci_move(&mv.to_uci()).unwrap(), mv);

            pos.make_move(mv);

            // FEN serialization round-trip preserves exact Zobrist hash.
            let reloaded = Position::from_fen(&pos.to_fen()).unwrap();
            assert_eq!(
                reloaded.hash(),
                pos.hash(),
                "game {game_idx} ply {ply}: hash mismatch after FEN round-trip"
            );
        }
    }
}
