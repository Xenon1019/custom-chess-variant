//! CLI runner for Vanguard's zero-dependency SPRT / gauntlet match harness.

use std::env;
use std::path::PathBuf;
use std::process;

use vanguard::sprt::{
    run_match, AdjudicationConfig, EngineSpec, MatchConfig, OpeningBook, SprtConfig, SprtStats,
    SprtStatus, TimeControl, DEFAULT_SEED,
};

fn print_usage() {
    println!(
        "\
Vanguard SPRT / Gauntlet Match Harness

Usage:
  cargo run --release --example sprt -- [OPTIONS]

Engines:
  --engine-a <spec>          Path to UCI binary, builtin:nnue, or builtin:hce (default: builtin:nnue)
  --engine-b <spec>          Path to UCI binary, builtin:nnue, or builtin:hce (default: builtin:hce)
  --name-a <name>            Display name for Engine A
  --name-b <name>            Display name for Engine B
  --option-a <Name=Value>    UCI setoption for Engine A (repeatable)
  --option-b <Name=Value>    UCI setoption for Engine B (repeatable)
  --hash <mb>                Hash size in MB for both engines, 1..=1024 (default: 16)

Time control (mutually exclusive; default: --tc 5+0.05):
  --tc <base>+<inc>          Clock in seconds, e.g. 10+0.1 or 2+0.02
  --movetime <ms>            Fixed move time in milliseconds
  --depth <d>                Fixed search depth
  --nodes <n>                Fixed node count

SPRT / Gauntlet:
  --elo0 <f64>               H0 Elo bound (default: 0.0)
  --elo1 <f64>               H1 Elo bound (default: 10.0)
  --alpha <f64>              Type I error bound in (0, 0.5) (default: 0.05)
  --beta <f64>               Type II error bound in (0, 0.5) (default: 0.05)
  --no-sprt                  Fixed-length gauntlet (play all --max-games)
  --max-games <n>            Maximum games (even; odd rounded up to next pair) (default: 400)

Openings & Adjudication:
  --book <path>              Optional FEN/EPD opening book file
  --open-plies <n>           Random walk plies for built-in generator (default: 6)
  --seed <u64>               PRNG seed for opening generation/shuffling (default: {DEFAULT_SEED})
  --resign-cp <cp>           Resign threshold in centipawns (default: 600)
  --resign-moves <n>         Consecutive full moves per side above threshold (default: 4)
  --no-resign                Disable resign adjudication
  --draw-movenumber <m>      Earliest fullmove number for draw adjudication (default: 40)
  --draw-movecount <c>       Consecutive full moves within draw threshold (default: 8)
  --draw-cp <cp>             Draw adjudication threshold in centipawns (default: 15)
  --no-draw                  Disable draw adjudication
  --max-plies <n>            Maximum plies per game before adjudicating draw (default: 300)

Execution & Output:
  --concurrency, -c <n>      Number of parallel worker threads (default: 1)
  --report-interval <pairs>  Print progress every N completed pairs (default: 5)
  --pgn <path>               Write completed games to a PGN file
  --verbose-stderr           Forward UCI child stderr instead of suppressing
  --help, -h                 Show this help message"
    );
}

fn die(msg: &str) -> ! {
    eprintln!("error: {msg}");
    process::exit(2);
}

fn next_val(flag: &str, args: &mut impl Iterator<Item = String>) -> String {
    args.next()
        .unwrap_or_else(|| die(&format!("missing value for {flag}")))
}

fn parse_num<T: std::str::FromStr>(flag: &str, raw: &str) -> T {
    raw.parse::<T>()
        .unwrap_or_else(|_| die(&format!("invalid value for {flag}: '{raw}'")))
}

fn parse_option_kv(flag: &str, raw: &str) -> (String, String) {
    if let Some((k, v)) = raw.split_once('=') {
        let key = k.trim();
        if key.is_empty() {
            die(&format!("empty option name in {flag} '{raw}'"));
        }
        (key.to_string(), v.trim().to_string())
    } else {
        let key = raw.trim();
        if key.is_empty() {
            die(&format!("empty option name in {flag} '{raw}'"));
        }
        (key.to_string(), String::new())
    }
}

fn fmt_elo(stats: &SprtStats) -> String {
    match (stats.elo(), stats.elo_error_95()) {
        (Some(elo), Some(err)) => format!("{elo:+.2} ± {err:.2}"),
        (Some(elo), None) => format!("{elo:+.2}"),
        (None, _) => {
            if stats.score_ratio() >= 0.5 {
                "+inf".to_string()
            } else {
                "-inf".to_string()
            }
        }
    }
}

fn status_label(status: SprtStatus, sprt_enabled: bool) -> &'static str {
    if !sprt_enabled {
        return "Gauntlet";
    }
    match status {
        SprtStatus::Continue => "Continue",
        SprtStatus::AcceptH1 => "H1 accepted (Engine A stronger)",
        SprtStatus::AcceptH0 => "H0 accepted (no gain >= elo1)",
    }
}

fn main() {
    let mut engine_a_raw = "builtin:nnue".to_string();
    let mut engine_b_raw = "builtin:hce".to_string();
    let mut name_a: Option<String> = None;
    let mut name_b: Option<String> = None;
    let mut options_a: Vec<(String, String)> = Vec::new();
    let mut options_b: Vec<(String, String)> = Vec::new();
    let mut hash_mb: usize = 16;

    let mut tc_opt: Option<TimeControl> = None;
    let mut sprt_enabled = true;
    let mut sprt_cfg = SprtConfig::default();
    let mut max_games: usize = 400;

    let mut book_path: Option<PathBuf> = None;
    let mut open_plies: u32 = 6;
    let mut seed: u64 = DEFAULT_SEED;
    let mut adj = AdjudicationConfig::default();

    let mut concurrency: usize = 1;
    let mut report_interval: usize = 5;
    let mut pgn_path: Option<PathBuf> = None;
    let mut verbose_stderr = false;

    let mut set_tc = |new_tc: TimeControl| {
        if tc_opt.is_some() {
            die("time control flags (--tc, --movetime, --depth, --nodes) are mutually exclusive");
        }
        tc_opt = Some(new_tc);
    };

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                print_usage();
                return;
            }
            "--engine-a" => engine_a_raw = next_val(&arg, &mut args),
            "--engine-b" => engine_b_raw = next_val(&arg, &mut args),
            "--name-a" => name_a = Some(next_val(&arg, &mut args)),
            "--name-b" => name_b = Some(next_val(&arg, &mut args)),
            "--option-a" => {
                let raw = next_val(&arg, &mut args);
                options_a.push(parse_option_kv(&arg, &raw));
            }
            "--option-b" => {
                let raw = next_val(&arg, &mut args);
                options_b.push(parse_option_kv(&arg, &raw));
            }
            "--hash" => {
                let raw = next_val(&arg, &mut args);
                hash_mb = parse_num(&arg, &raw);
            }
            "--tc" => {
                let raw = next_val(&arg, &mut args);
                let tc = TimeControl::parse_clock(&raw).unwrap_or_else(|e| die(&e));
                set_tc(tc);
            }
            "--movetime" => {
                let raw = next_val(&arg, &mut args);
                let ms: u64 = parse_num(&arg, &raw);
                if ms == 0 {
                    die("--movetime must be >= 1");
                }
                set_tc(TimeControl::MoveTime(ms));
            }
            "--depth" => {
                let raw = next_val(&arg, &mut args);
                let d: u32 = parse_num(&arg, &raw);
                if d == 0 {
                    die("--depth must be >= 1");
                }
                set_tc(TimeControl::Depth(d));
            }
            "--nodes" => {
                let raw = next_val(&arg, &mut args);
                let n: u64 = parse_num(&arg, &raw);
                if n == 0 {
                    die("--nodes must be >= 1");
                }
                set_tc(TimeControl::Nodes(n));
            }
            "--elo0" => {
                let raw = next_val(&arg, &mut args);
                sprt_cfg.elo0 = parse_num(&arg, &raw);
            }
            "--elo1" => {
                let raw = next_val(&arg, &mut args);
                sprt_cfg.elo1 = parse_num(&arg, &raw);
            }
            "--alpha" => {
                let raw = next_val(&arg, &mut args);
                sprt_cfg.alpha = parse_num(&arg, &raw);
            }
            "--beta" => {
                let raw = next_val(&arg, &mut args);
                sprt_cfg.beta = parse_num(&arg, &raw);
            }
            "--no-sprt" => sprt_enabled = false,
            "--max-games" => {
                let raw = next_val(&arg, &mut args);
                max_games = parse_num(&arg, &raw);
            }
            "--book" => book_path = Some(PathBuf::from(next_val(&arg, &mut args))),
            "--open-plies" => {
                let raw = next_val(&arg, &mut args);
                open_plies = parse_num(&arg, &raw);
            }
            "--seed" => {
                let raw = next_val(&arg, &mut args);
                seed = parse_num(&arg, &raw);
            }
            "--resign-cp" => {
                let raw = next_val(&arg, &mut args);
                let cp: i32 = parse_num(&arg, &raw);
                if cp <= 0 {
                    die("--resign-cp must be > 0");
                }
                adj.resign_cp = Some(cp);
            }
            "--resign-moves" => {
                let raw = next_val(&arg, &mut args);
                adj.resign_moves = parse_num(&arg, &raw);
            }
            "--no-resign" => adj.resign_cp = None,
            "--draw-movenumber" => {
                let raw = next_val(&arg, &mut args);
                adj.draw_movenumber = Some(parse_num(&arg, &raw));
            }
            "--draw-movecount" => {
                let raw = next_val(&arg, &mut args);
                adj.draw_movecount = parse_num(&arg, &raw);
            }
            "--draw-cp" => {
                let raw = next_val(&arg, &mut args);
                let cp: i32 = parse_num(&arg, &raw);
                if cp < 0 {
                    die("--draw-cp must be >= 0");
                }
                adj.draw_cp = cp;
            }
            "--no-draw" => adj.draw_movenumber = None,
            "--max-plies" => {
                let raw = next_val(&arg, &mut args);
                let mp: u32 = parse_num(&arg, &raw);
                if mp == 0 {
                    die("--max-plies must be >= 1");
                }
                adj.max_plies = mp;
            }
            "--concurrency" | "-c" => {
                let raw = next_val(&arg, &mut args);
                concurrency = parse_num(&arg, &raw);
            }
            "--report-interval" => {
                let raw = next_val(&arg, &mut args);
                report_interval = parse_num(&arg, &raw);
            }
            "--pgn" => pgn_path = Some(PathBuf::from(next_val(&arg, &mut args))),
            "--verbose-stderr" => verbose_stderr = true,
            other => die(&format!("unknown argument '{other}' (try --help)")),
        }
    }

    if !(1..=1024).contains(&hash_mb) {
        die(&format!("invalid --hash '{hash_mb}' (must be in 1..=1024)"));
    }
    if max_games == 0 {
        die("--max-games must be >= 1");
    }
    if concurrency == 0 {
        die("--concurrency must be >= 1");
    }
    if report_interval == 0 {
        die("--report-interval must be >= 1");
    }
    if sprt_enabled {
        if let Err(e) = sprt_cfg.validate() {
            die(&e);
        }
    }

    let max_pairs = if max_games % 2 == 1 {
        eprintln!(
            "note: --max-games {max_games} is odd; rounding up to {} games ({} pairs)",
            max_games + 1,
            max_games.div_ceil(2)
        );
        max_games.div_ceil(2)
    } else {
        max_games / 2
    };

    if cfg!(debug_assertions) {
        eprintln!("warning: running in debug mode; use `cargo run --release --example sprt` for accurate timings.");
    }

    let time_control = tc_opt.unwrap_or(TimeControl::Clock {
        base_ms: 5_000,
        inc_ms: 50,
    });

    let book = match book_path {
        Some(ref path) => OpeningBook::from_file(path, seed).unwrap_or_else(|e| die(&e)),
        None => OpeningBook::generate(max_pairs.min(2000), open_plies, seed, 200),
    };

    let engine_a = EngineSpec::parse(&engine_a_raw, name_a, hash_mb, options_a, verbose_stderr);
    let engine_b = EngineSpec::parse(&engine_b_raw, name_b, hash_mb, options_b, verbose_stderr);

    println!(
        "=== Vanguard SPRT Harness ===\nA: {}  vs  B: {}\nTC: {:?}  Hash: {}MB  Concurrency: {}  Max: {} games ({} pairs)\nBook: {} positions ({})",
        engine_a.name(),
        engine_b.name(),
        time_control,
        hash_mb,
        concurrency,
        max_pairs * 2,
        max_pairs,
        book.len(),
        if book_path.is_some() { "file" } else { "generated" }
    );
    if sprt_enabled {
        println!(
            "SPRT: elo0={:.2} elo1={:.2} alpha={:.3} beta={:.3} bounds=[{:.2}, {:.2}]",
            sprt_cfg.elo0,
            sprt_cfg.elo1,
            sprt_cfg.alpha,
            sprt_cfg.beta,
            sprt_cfg.lower_bound(),
            sprt_cfg.upper_bound()
        );
    } else {
        println!("Mode: Fixed-length gauntlet (--no-sprt)");
    }

    let config = MatchConfig {
        engine_a,
        engine_b,
        time_control,
        sprt: if sprt_enabled { Some(sprt_cfg) } else { None },
        max_pairs,
        concurrency,
        book,
        adjudication: adj,
        pgn_path,
    };

    let lower = sprt_cfg.lower_bound();
    let upper = sprt_cfg.upper_bound();

    let summary = run_match(&config, |stats, status, llr, pairs| {
        if pairs % report_interval == 0 || status != SprtStatus::Continue || pairs == max_pairs {
            let ptn = stats.pentanomial.as_array();
            let llr_str = match llr {
                Some(v) => format!(" LLR={v:+.2} [{lower:.2}, {upper:.2}]"),
                None => String::new(),
            };
            println!(
                "Pairs {pairs:>4}/{max_pairs:<4} | Games {:>4} | W/D/L {}/{}/{} | Score {:>5.1}% | Elo {} | LOS {:>5.1}% | Ptn {:?}{llr_str}",
                stats.games(),
                stats.wins_a,
                stats.draws,
                stats.losses_a,
                stats.score_ratio() * 100.0,
                fmt_elo(stats),
                stats.los() * 100.0,
                ptn,
            );
        }
    })
    .unwrap_or_else(|e| {
        eprintln!("match error: {e}");
        process::exit(1);
    });

    let elapsed_s = summary.elapsed.as_secs_f64();
    let gps = if elapsed_s > 0.0 {
        summary.stats.games() as f64 / elapsed_s
    } else {
        0.0
    };
    let s = &summary.stats;
    println!("\n=== Final Summary ===");
    println!("Games:        {} ({} pairs)", s.games(), summary.completed_pairs);
    println!("WDL (A):      {} / {} / {}", s.wins_a, s.draws, s.losses_a);
    println!("Score (A):    {:.2}%", s.score_ratio() * 100.0);
    println!("Elo (A-B):    {}", fmt_elo(s));
    println!("LOS:          {:.2}%", s.los() * 100.0);
    println!(
        "Pentanomial:  {:?}  [LL, LD, DD/WL, WD, WW]",
        s.pentanomial.as_array()
    );
    if let Some(llr) = summary.llr {
        println!("LLR:          {llr:+.3}  [{lower:.2}, {upper:.2}]");
    }
    println!("Verdict:      {}", status_label(summary.status, sprt_enabled));
    println!(
        "Forfeits A:   total={} (time={}, illegal={}, crash={})",
        s.forfeits_a.total(),
        s.forfeits_a.time,
        s.forfeits_a.illegal,
        s.forfeits_a.crash
    );
    println!(
        "Forfeits B:   total={} (time={}, illegal={}, crash={})",
        s.forfeits_b.total(),
        s.forfeits_b.time,
        s.forfeits_b.illegal,
        s.forfeits_b.crash
    );
    println!("Elapsed:      {elapsed_s:.2}s ({gps:.2} games/s)");
}
