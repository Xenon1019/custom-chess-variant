use std::env;
use std::process;

use vanguard::{format_san, GameStatus, Position, SearchLimits, Searcher};

fn main() {
    let mut games: u32 = 2;
    let mut depth: Option<u32> = Some(4);
    let mut movetime: Option<u64> = None;
    let mut max_plies: u32 = 160;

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
        let mut white = Searcher::new(16);
        let mut black = Searcher::new(16);
        let mut pos = Position::startpos();
        let mut san_moves = Vec::new();
        let mut total_nodes = 0u64;
        let mut total_ms = 0u64;

        for ply in 0..max_plies {
            if pos.game_status() != GameStatus::Ongoing {
                break;
            }
            let searcher = if ply % 2 == 0 {
                &mut white
            } else {
                &mut black
            };
            let res = searcher.search(&pos, &limits);
            total_nodes += res.nodes;
            total_ms += res.time_ms;
            let Some(mv) = res.best_move else {
                break;
            };
            let san = format_san(&pos, mv).unwrap_or_else(|e| {
                eprintln!("SAN error for {}: {e}", mv.to_uci());
                mv.to_uci()
            });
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
