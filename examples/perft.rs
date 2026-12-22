use std::env;
use std::process;

use vanguard::variant::STARTPOS_FEN;
use vanguard::{divide, perft, Position};

fn main() {
    let mut fen = STARTPOS_FEN.to_string();
    let mut depth: u32 = 1;
    let mut show_divide = false;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fen" => {
                fen = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --fen");
                    process::exit(2);
                });
            }
            "--depth" => {
                let raw = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --depth");
                    process::exit(2);
                });
                depth = raw.parse::<u32>().unwrap_or_else(|_| {
                    eprintln!("invalid depth: {raw}");
                    process::exit(2);
                });
            }
            "--divide" => show_divide = true,
            other => {
                eprintln!("unknown argument: {other}");
                process::exit(2);
            }
        }
    }

    let mut pos = Position::from_fen(&fen).unwrap_or_else(|err| {
        eprintln!("invalid FEN: {err}");
        process::exit(2);
    });

    if show_divide {
        let rows = divide(&mut pos, depth);
        let mut total = 0u64;
        for (mv, count) in rows {
            println!("{}: {}", mv.to_uci(), count);
            total += count;
        }
        println!("Total: {total}");
    } else {
        let total = perft(&mut pos, depth);
        println!("Total: {total}");
    }
}
