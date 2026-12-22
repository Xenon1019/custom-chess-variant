use std::env;
use std::process;

use vanguard::variant::STARTPOS_FEN;
use vanguard::{format_san, parse_san, Color, GameStatus, Position, SearchLimits, Searcher};

const DIVERSE_FENS: [&str; 4] = [
    STARTPOS_FEN,
    "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
    "r2qk2r/pp1n1ppp/2p1pn2/3p4/2PP4/2N2N2/PP2PPPP/R1BKQ2R w - - 0 1",
    "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
];

fn main() {
    let mut games: u32 = 2;
    let mut depth: Option<u32> = Some(4);
    let mut movetime: Option<u64> = None;
    let mut max_plies: u32 = 160;
    let mut custom_fen: Option<String> = None;
    let mut diverse = false;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--games" => {
                let raw = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --games");
                    process::exit(2);
                });
                games = raw.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --games: {raw}");
                    process::exit(2);
                });
            }
            "--depth" => {
                let raw = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --depth");
                    process::exit(2);
                });
                depth = Some(raw.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --depth: {raw}");
                    process::exit(2);
                }));
                movetime = None;
            }
            "--movetime" => {
                let raw = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --movetime");
                    process::exit(2);
                });
                movetime = Some(raw.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --movetime: {raw}");
                    process::exit(2);
                }));
                depth = None;
            }
            "--max-plies" => {
                let raw = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --max-plies");
                    process::exit(2);
                });
                max_plies = raw.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --max-plies: {raw}");
                    process::exit(2);
                });
            }
            "--fen" => {
                let raw = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --fen");
                    process::exit(2);
                });
                custom_fen = Some(raw);
            }
            "--diverse" => diverse = true,
            other => {
                eprintln!("unknown argument: {other}");
                process::exit(2);
            }
        }
    }

    let limits = SearchLimits {
        max_depth: depth,
        movetime_ms: movetime,
        ..Default::default()
    };

    for g in 1..=games {
        let start_fen = if let Some(ref fen) = custom_fen {
            fen.as_str()
        } else if diverse {
            DIVERSE_FENS[((g - 1) as usize) % DIVERSE_FENS.len()]
        } else {
            STARTPOS_FEN
        };
        let mut pos = Position::from_fen(start_fen).unwrap_or_else(|e| {
            eprintln!("invalid start FEN '{start_fen}': {e}");
            process::exit(2);
        });

        let mut white = Searcher::new(16);
        let mut black = Searcher::new(16);
        let mut san_moves = Vec::new();
        let mut total_nodes = 0u64;
        let mut total_ms = 0u64;

        for ply in 0..max_plies {
            if pos.game_status() != GameStatus::Ongoing {
                break;
            }
            let searcher = match pos.side_to_move() {
                Color::White => &mut white,
                Color::Black => &mut black,
            };
            let res = searcher.search(&pos, &limits);
            total_nodes += res.nodes;
            total_ms += res.time_ms;
            let Some(mv) = res.best_move else {
                break;
            };
            if !pos.legal_moves().contains(mv) {
                eprintln!("Game {g} ply {ply}: illegal best_move {}", mv.to_uci());
                process::exit(1);
            }
            let san = format_san(&pos, mv).unwrap_or_else(|e| {
                eprintln!("Game {g} ply {ply}: SAN format error for {}: {e}", mv.to_uci());
                process::exit(1);
            });
            match parse_san(&pos, &san) {
                Ok(parsed) if parsed == mv => {}
                Ok(other) => {
                    eprintln!(
                        "Game {g} ply {ply}: SAN round-trip mismatch '{san}': got {} expected {}",
                        other.to_uci(),
                        mv.to_uci()
                    );
                    process::exit(1);
                }
                Err(e) => {
                    eprintln!("Game {g} ply {ply}: SAN parse error for '{san}': {e}");
                    process::exit(1);
                }
            }
            san_moves.push(san);
            pos.make_move(mv);
        }

        let avg_nps = total_nodes
            .saturating_mul(1000)
            .checked_div(total_ms)
            .unwrap_or(total_nodes);
        println!(
            "Game {g}: status={:?} plies={} nodes={} time_ms={} avg_nps={}",
            pos.game_status(),
            san_moves.len(),
            total_nodes,
            total_ms,
            avg_nps
        );
        println!("  Moves: {}", san_moves.join(" "));
    }
}
