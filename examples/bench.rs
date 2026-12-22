use std::env;
use std::process;

use vanguard::bench::{run_eval_bench_with_mode, run_perft_bench, run_search_bench_with_mode};
use vanguard::EvalMode;

fn main() {
    let mut mode = "all".to_string();
    let mut depth: u32 = 5;
    let mut hash_mb: usize = 16;
    let mut eval_iters: u64 = 50_000;
    let mut quiet = false;
    let mut eval_mode = EvalMode::Nnue;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mode" => {
                mode = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --mode");
                    process::exit(2);
                });
            }
            "--depth" => {
                let raw = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --depth");
                    process::exit(2);
                });
                depth = raw.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --depth: {raw}");
                    process::exit(2);
                });
            }
            "--hash" => {
                let raw = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --hash");
                    process::exit(2);
                });
                hash_mb = raw.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --hash: {raw}");
                    process::exit(2);
                });
            }
            "--eval-iters" => {
                let raw = args.next().unwrap_or_else(|| {
                    eprintln!("missing value for --eval-iters");
                    process::exit(2);
                });
                eval_iters = raw.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --eval-iters: {raw}");
                    process::exit(2);
                });
            }
            "--quiet" => quiet = true,
            "--hce" => eval_mode = EvalMode::Hce,
            "--nnue" => eval_mode = EvalMode::Nnue,
            other => {
                eprintln!("unknown argument: {other}");
                process::exit(2);
            }
        }
    }

    if !matches!(mode.as_str(), "all" | "search" | "perft" | "eval") {
        eprintln!("invalid --mode '{mode}' (expected all|search|perft|eval)");
        process::exit(2);
    }
    if depth < 1 {
        eprintln!("invalid --depth '{depth}' (must be >= 1)");
        process::exit(2);
    }
    if !(1..=1024).contains(&hash_mb) {
        eprintln!("invalid --hash '{hash_mb}' (must be in 1..=1024)");
        process::exit(2);
    }
    if eval_iters < 1 {
        eprintln!("invalid --eval-iters '{eval_iters}' (must be >= 1)");
        process::exit(2);
    }

    if cfg!(debug_assertions) {
        eprintln!("warning: running in debug mode; use `cargo run --release --example bench` for accurate timings.");
    }

    let eval_label = match eval_mode {
        EvalMode::Nnue => "NNUE",
        EvalMode::Hce => "HCE",
    };

    if mode == "all" || mode == "search" {
        let s = run_search_bench_with_mode(depth, hash_mb, eval_mode);
        println!("=== Search Bench (depth={depth}, hash={hash_mb}MB, eval={eval_label}) ===");
        if !quiet {
            println!(
                "{:<16} {:<7} {:>7} {:>10} {:>9} {:>12}",
                "Position", "Best", "Score", "Nodes", "Time(ms)", "NPS"
            );
            for e in &s.entries {
                let best = e.best_move.map_or_else(|| "-".to_string(), |m| m.to_uci());
                println!(
                    "{:<16} {:<7} {:>7} {:>10} {:>9.2} {:>12}",
                    e.name,
                    best,
                    e.score,
                    e.nodes,
                    e.time_us as f64 / 1000.0,
                    e.nps()
                );
            }
        }
        println!(
            "Search Total: nodes={} time_ms={:.2} nps={}",
            s.total_nodes,
            s.total_time_us as f64 / 1000.0,
            s.nps
        );
    }

    if mode == "all" || mode == "perft" {
        let p = run_perft_bench();
        println!("\n=== Perft Bench ===");
        if !quiet {
            println!(
                "{:<16} {:>5} {:>12} {:>9} {:>12}",
                "Position", "Depth", "Nodes", "Time(ms)", "NPS"
            );
            for e in &p.entries {
                println!(
                    "{:<16} {:>5} {:>12} {:>9.2} {:>12}",
                    e.name,
                    e.depth,
                    e.nodes,
                    e.time_us as f64 / 1000.0,
                    e.nps()
                );
            }
        }
        println!(
            "Perft Total: nodes={} time_ms={:.2} nps={}",
            p.total_nodes,
            p.total_time_us as f64 / 1000.0,
            p.nps
        );
    }

    if mode == "all" || mode == "eval" {
        let e = run_eval_bench_with_mode(eval_iters, eval_mode);
        println!("\n=== Eval Bench ({eval_label}) ===");
        println!(
            "Eval Total: positions={} iters={} evals={} time_ms={:.2} evals_per_sec={} ns_per_eval={:.1} checksum={}",
            e.positions,
            e.iterations,
            e.total_evals,
            e.elapsed_us as f64 / 1000.0,
            e.evals_per_sec,
            e.ns_per_eval,
            e.checksum
        );
    }
}
