use std::io;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vanguard::{MoveNotation, UciEngine};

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

fn wait_for_bestmoves(data: &Arc<Mutex<Vec<u8>>>, expected_count: usize) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let count = {
            let raw = String::from_utf8(data.lock().unwrap().clone()).unwrap();
            raw.lines().filter(|l| l.starts_with("bestmove ")).count()
        };
        if count >= expected_count {
            return;
        }
        thread::sleep(Duration::from_millis(2));
    }
    panic!("timed out waiting for {expected_count} bestmove line(s)");
}

fn run_session(commands: &[&str]) -> Vec<String> {
    let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
    let data = Arc::clone(&buf.0);
    let mut engine = UciEngine::new(buf);
    let mut bestmoves_seen = 0usize;

    for cmd in commands {
        let is_go = cmd.starts_with("go ");
        let keep_going = engine.handle_line(cmd);
        if is_go {
            bestmoves_seen += 1;
            wait_for_bestmoves(&data, bestmoves_seen);
        }
        if !keep_going {
            break;
        }
    }
    engine.shutdown();

    let raw = String::from_utf8(data.lock().unwrap().clone()).unwrap();
    let lines: Vec<String> = raw.lines().map(ToString::to_string).collect();
    for line in &lines {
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
    lines
}

#[test]
fn uci_handshake_and_options() {
    let lines = run_session(&["uci", "isready", "quit"]);
    assert!(lines.iter().any(|l| l.starts_with("id name Vanguard")));
    assert!(lines.iter().any(|l| l.starts_with("id author ")));
    assert!(lines.iter().any(|l| l.contains("option name Hash")));
    assert!(lines.iter().any(|l| l.contains("option name Clear Hash")));
    assert!(lines.iter().any(|l| l.contains("option name UCI_Variant")));
    assert!(lines
        .iter()
        .any(|l| l.contains("option name MoveNotation")));
    assert!(lines
        .iter()
        .any(|l| l == "option name UseNNUE type check default true"));
    assert!(lines
        .iter()
        .any(|l| l == "option name EvalFile type string default assets/vanguard.nnue"));
    assert!(lines
        .iter()
        .any(|l| l == "option name MultiPV type spin default 1 min 1 max 256"));
    assert!(lines.iter().any(|l| l == "uciok"));
    assert!(lines.iter().any(|l| l == "readyok"));
}

#[test]
fn uci_move_notation_modes_and_stalemate_suffix() {
    let promo_fen = "7k/P3P1pp/8/6K1/4b3/8/8/8 w - - 0 1";
    let stale_fen = "7k/8/5K2/6Q1/8/8/8/8 w - - 0 1";

    // UCI (default)
    let uci_lines = run_session(&[
        &format!("position fen {promo_fen}"),
        "go depth 3",
        &format!("position fen {stale_fen}"),
        "go depth 3",
        "quit",
    ]);
    assert!(uci_lines.iter().any(|l| l == "bestmove e7e8q"));
    assert!(uci_lines.iter().any(|l| l == "bestmove g5g6"));

    // SAN (stalemate must have NO suffix)
    let san_lines = run_session(&[
        "setoption name MoveNotation value SAN",
        &format!("position fen {promo_fen}"),
        "go depth 3",
        &format!("position fen {stale_fen}"),
        "go depth 3",
        "quit",
    ]);
    assert!(san_lines.iter().any(|l| l == "bestmove e8=Q#"));
    assert!(san_lines.iter().any(|l| l == "bestmove Qg6"));

    // Both
    let both_lines = run_session(&[
        "setoption name MoveNotation value Both",
        &format!("position fen {promo_fen}"),
        "go depth 3",
        "quit",
    ]);
    assert!(both_lines
        .iter()
        .any(|l| l.starts_with("info string pv_san ")));
    assert!(both_lines
        .iter()
        .any(|l| l == "info string bestmove_san e8=Q#"));
    assert!(both_lines.iter().any(|l| l == "bestmove e7e8q"));
}

#[test]
fn uci_position_validation_terminal_and_resilience() {
    let lines = run_session(&[
        "unknowncmd foo",
        "setoption name Hash value 0",
        "setoption name Hash value 32",
        "setoption name Clear Hash",
        "setoption name MoveNotation value invalid",
        "position fen rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w KQkq e3 0 1 moves d2d3",
        "position fen 8/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1 moves a7a8q",
        "position fen 7k/6Q1/5K2/8/8/8/8/8 b - - 0 1",
        "go depth 3",
        "ucinewgame",
        "isready",
        "quit",
    ]);
    assert!(lines.iter().any(|l| l == "bestmove 0000"));
    assert_eq!(lines.last().map(String::as_str), Some("readyok"));
    assert_eq!(MoveNotation::default(), MoveNotation::Uci);
}

#[test]
fn uci_go_infinite_waits_for_stop_on_trivial_endgame() {
    let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
    let data = Arc::clone(&buf.0);
    let mut engine = UciEngine::new(buf);

    engine.handle_line("uci");
    engine.handle_line("position fen 4B2k/8/6K1/8/8/8/8/8 w - - 0 1");
    engine.handle_line("go infinite");
    thread::sleep(Duration::from_millis(30));
    engine.handle_line("isready");

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut saw_readyok = false;
    while Instant::now() < deadline {
        let raw = String::from_utf8(data.lock().unwrap().clone()).unwrap();
        if raw.lines().any(|l| l == "readyok") {
            saw_readyok = true;
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(saw_readyok, "expected readyok during go infinite");

    let before_stop = String::from_utf8(data.lock().unwrap().clone()).unwrap();
    assert!(
        !before_stop.lines().any(|l| l.starts_with("bestmove ")),
        "go infinite emitted bestmove before stop:\n{before_stop}"
    );

    engine.handle_line("stop");
    wait_for_bestmoves(&data, 1);
    engine.shutdown();

    let after_stop = String::from_utf8(data.lock().unwrap().clone()).unwrap();
    assert!(
        after_stop.lines().any(|l| l == "bestmove e8f7"),
        "expected bestmove e8f7 after stop:\n{after_stop}"
    );
}

#[test]
fn uci_multipv_across_notation_modes_and_validation() {
    let default_lines = run_session(&["position startpos", "go depth 3", "quit"]);
    let default_info: Vec<&str> = default_lines
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("info depth "))
        .collect();
    assert!(!default_info.is_empty());
    assert!(
        default_info.iter().all(|l| !l.contains(" multipv ")),
        "default MultiPV=1 must omit multipv tag: {default_info:?}"
    );

    let promo_fen = "7k/P3P1pp/8/6K1/4b3/8/8/8 w - - 0 1";
    for notation in ["UCI", "SAN", "Both"] {
        let lines = run_session(&[
            "setoption name MultiPV value 0",
            "setoption name MultiPV value 257",
            "setoption name MultiPV value 3",
            &format!("setoption name MoveNotation value {notation}"),
            &format!("position fen {promo_fen}"),
            "go depth 3",
            "quit",
        ]);

        let d3_lines: Vec<&str> = lines
            .iter()
            .map(String::as_str)
            .filter(|l| l.starts_with("info depth 3 ") && l.contains(" multipv "))
            .collect();
        assert_eq!(
            d3_lines.len(),
            3,
            "notation={notation}: expected 3 depth-3 multipv lines, got {d3_lines:?}"
        );
        assert!(d3_lines[0].contains(" multipv 1 "));
        assert!(d3_lines[1].contains(" multipv 2 "));
        assert!(d3_lines[2].contains(" multipv 3 "));

        let pv1_first = d3_lines[0]
            .split(" pv ")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .expect("missing pv on multipv 1");
        let bestmove = lines
            .iter()
            .find_map(|l| l.strip_prefix("bestmove "))
            .expect("missing bestmove");
        assert_eq!(bestmove, pv1_first, "notation={notation}");

        if notation == "Both" {
            let pv_san_count = lines
                .iter()
                .filter(|l| l.starts_with("info string pv_san "))
                .count();
            assert!(pv_san_count >= 3, "expected paired pv_san lines");
        }
    }

    let reset_lines = run_session(&[
        "setoption name MultiPV value 3",
        "setoption name MultiPV value 1",
        "position startpos",
        "go depth 3",
        "quit",
    ]);
    let reset_info: Vec<&str> = reset_lines
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("info depth "))
        .collect();
    assert!(!reset_info.is_empty());
    assert!(
        reset_info.iter().all(|l| !l.contains(" multipv ")),
        "reset MultiPV=1 must omit multipv tag: {reset_info:?}"
    );
}

fn parse_info_cp(lines: &[String], depth: u32) -> i32 {
    let prefix = format!("info depth {depth} ");
    let line = lines
        .iter()
        .find(|l| l.starts_with(&prefix) && l.contains(" score cp "))
        .unwrap_or_else(|| panic!("missing depth {depth} cp line in {lines:?}"));
    let after = line.split(" score cp ").nth(1).unwrap();
    after.split_whitespace().next().unwrap().parse().unwrap()
}

#[test]
fn uci_eval_file_loading_validation_and_reset() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp_path = std::env::temp_dir().join(format!("vanguard eval test {nonce}.nnue"));
    std::fs::write(&temp_path, vanguard::nnue::NnueNet::zeroed().to_bytes()).unwrap();
    let temp_str = temp_path.to_str().unwrap().to_string();
    let quoted_temp = format!("\"{temp_str}\"");

    // 1. Default net produces non-zero score; loading temp file with spaces swaps to zeroed net.
    let default_lines = run_session(&["position startpos", "go depth 1", "quit"]);
    let default_cp = parse_info_cp(&default_lines, 1);
    assert_ne!(default_cp, 0, "expected non-zero default NNUE eval");

    let custom_lines = run_session(&[
        &format!("setoption name EvalFile value {temp_str}"),
        "position startpos",
        "go depth 1",
        // Missing file must leave the loaded zeroed net active without crashing.
        "setoption name EvalFile value nonexistent_vanguard_net.nnue",
        "position startpos",
        "go depth 1",
        // Resetting via <empty> restores the default net.
        "setoption name EvalFile value <empty>",
        "position startpos",
        "go depth 1",
        // Quoted path with spaces works too.
        &format!("setoption name EvalFile value {quoted_temp}"),
        "position startpos",
        "go depth 1",
        // Resetting via default path string restores the default net.
        "setoption name EvalFile value assets/vanguard.nnue",
        "position startpos",
        "go depth 1",
        "quit",
    ]);

    let depth1_cps: Vec<i32> = custom_lines
        .iter()
        .filter(|l| l.starts_with("info depth 1 ") && l.contains(" score cp "))
        .map(|l| {
            l.split(" score cp ")
                .nth(1)
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .parse::<i32>()
                .unwrap()
        })
        .collect();

    let _ = std::fs::remove_file(&temp_path);

    assert_eq!(depth1_cps.len(), 5, "got {custom_lines:?}");
    assert_eq!(depth1_cps[0], 0, "custom zeroed net should score 0");
    assert_eq!(depth1_cps[1], 0, "failed EvalFile must retain previous net");
    assert_eq!(depth1_cps[2], default_cp, "<empty> must restore default net");
    assert_eq!(depth1_cps[3], 0, "quoted EvalFile path with spaces must load");
    assert_eq!(
        depth1_cps[4], default_cp,
        "default EvalFile path must restore default net"
    );
}
