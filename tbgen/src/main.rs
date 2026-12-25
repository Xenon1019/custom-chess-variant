use std::env;
use std::path::{Path, PathBuf};
use std::process;
use std::thread;
use std::time::Instant;

use tbgen::compress::{table_file_path, table_files_valid, write_solved_table};
use tbgen::dag::{all_tables_up_to, direct_dependencies, topological_closure};
use tbgen::retrograde::solve_table;
use tbgen::verify::verify_table_bellman;
use vanguard::board::Position;
use vanguard::tb::{MaterialKey, TableKind, TablebaseSet};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum VerifyMode {
    Auto,
    Full,
    Sample,
    None,
}

fn default_threads() -> usize {
    thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}

fn usage() {
    eprintln!(
        "Vanguard Tablebase Generator (tbgen)\n\
         \n\
         USAGE:\n\
           tbgen generate --out <DIR> [--max-men 3|4|5] [--tables CSV] [--threads N]\n\
                          [--verify auto|full|sample|none] [--sample-size 250000] [--force]\n\
           tbgen verify   --dir <DIR> [--tables CSV] [--threads N] [--sample N]\n\
           tbgen probe    --dir <DIR> --fen \"<FEN>\"\n\
           tbgen stats    --dir <DIR>"
    );
}

fn parse_table_csv(csv: &str) -> Result<Vec<MaterialKey>, String> {
    let mut keys = Vec::new();
    for raw in csv.split(',') {
        let tok = raw.trim();
        if tok.is_empty() {
            continue;
        }
        let key = MaterialKey::from_name(tok)
            .ok_or_else(|| format!("invalid table name: '{tok}'"))?;
        keys.push(key);
    }
    if keys.is_empty() {
        return Err("empty --tables list".to_string());
    }
    Ok(keys)
}

fn cmd_generate(args: &[String]) -> Result<(), String> {
    let mut out_dir: Option<PathBuf> = None;
    let mut max_men: u32 = 4;
    let mut explicit_tables: Option<Vec<MaterialKey>> = None;
    let mut threads = default_threads();
    let mut verify_mode = VerifyMode::Auto;
    let mut sample_size: u64 = 250_000;
    let mut force = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                out_dir = Some(PathBuf::from(args.get(i).ok_or("--out requires path")?));
            }
            "--max-men" => {
                i += 1;
                max_men = args
                    .get(i)
                    .ok_or("--max-men requires 3|4|5")?
                    .parse::<u32>()
                    .map_err(|_| "invalid --max-men")?;
                if !(3..=5).contains(&max_men) {
                    return Err("--max-men must be 3, 4, or 5".to_string());
                }
            }
            "--tables" => {
                i += 1;
                explicit_tables = Some(parse_table_csv(
                    args.get(i).ok_or("--tables requires CSV")?,
                )?);
            }
            "--threads" => {
                i += 1;
                threads = args
                    .get(i)
                    .ok_or("--threads requires N")?
                    .parse::<usize>()
                    .map_err(|_| "invalid --threads")?
                    .max(1);
            }
            "--verify" => {
                i += 1;
                verify_mode = match args
                    .get(i)
                    .ok_or("--verify requires auto|full|sample|none")?
                    .as_str()
                {
                    "auto" => VerifyMode::Auto,
                    "full" => VerifyMode::Full,
                    "sample" => VerifyMode::Sample,
                    "none" => VerifyMode::None,
                    other => return Err(format!("invalid --verify mode: '{other}'")),
                };
            }
            "--sample-size" => {
                i += 1;
                sample_size = args
                    .get(i)
                    .ok_or("--sample-size requires N")?
                    .parse::<u64>()
                    .map_err(|_| "invalid --sample-size")?;
            }
            "--force" => force = true,
            other => return Err(format!("unknown generate flag: '{other}'")),
        }
        i += 1;
    }

    let out_dir = out_dir.ok_or("missing required --out <DIR>")?;
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;

    let plan = match explicit_tables {
        Some(targets) => topological_closure(&targets),
        None => all_tables_up_to(max_men),
    };

    let total_start = Instant::now();
    println!(
        "tbgen: building {} table(s) into '{}' using {} thread(s)",
        plan.len(),
        out_dir.display(),
        threads
    );

    for (idx, &key) in plan.iter().enumerate() {
        if !force && table_files_valid(&out_dir, key) {
            println!(
                "[{:>3}/{}] {:<8} skipped (valid on disk)",
                idx + 1,
                plan.len(),
                key.canonical_name()
            );
            continue;
        }

        // Load only direct dependencies (plus self-siblings already on disk) for minimal RAM footprint.
        let deps = direct_dependencies(key);
        let child_tb = load_subset(&out_dir, &deps, false)?;

        let t0 = Instant::now();
        let solved = solve_table(key, &child_tb, threads);
        let solve_s = t0.elapsed().as_secs_f64();
        drop(child_tb);

        let t1 = Instant::now();
        let written =
            write_solved_table(&out_dir, &solved, threads).map_err(|e| e.to_string())?;
        let write_s = t1.elapsed().as_secs_f64();
        let st = solved.stats;
        drop(solved);

        let sample_opt = match verify_mode {
            VerifyMode::None => None,
            VerifyMode::Full => Some(None),
            VerifyMode::Sample => Some(Some(sample_size)),
            VerifyMode::Auto => {
                if key.men() <= 4 {
                    Some(None)
                } else {
                    Some(Some(sample_size))
                }
            }
        };

        let verify_msg = if let Some(limit) = sample_opt {
            let tv = Instant::now();
            let mut verify_keys = deps;
            verify_keys.push(key);
            let verify_tb = load_subset(&out_dir, &verify_keys, true)?;
            let summary = verify_table_bellman(key, &verify_tb, limit, threads)?;
            format!(
                "verify={} ({} states, {:.2}s)",
                if summary.exhaustive { "FULL" } else { "SAMPLE" },
                summary.checked_valid_states,
                tv.elapsed().as_secs_f64()
            )
        } else {
            "verify=SKIP".to_string()
        };

        println!(
            "[{:>3}/{}] {:<8} valid={:<9} W={:<8} CW={:<5} D={:<8} BL={:<5} L={:<8} maxDTZ={:<3} wdl={:.1}KB dtz={:.1}KB solve={:.2}s io={:.2}s {}",
            idx + 1,
            plan.len(),
            key.canonical_name(),
            st.valid_states,
            st.wins,
            st.cursed_wins,
            st.draws,
            st.blessed_losses,
            st.losses,
            st.max_dtz,
            written.wdl_bytes as f64 / 1024.0,
            written.dtz_bytes as f64 / 1024.0,
            solve_s,
            write_s,
            verify_msg
        );
    }

    println!(
        "tbgen: completed {} table(s) in {:.2}s",
        plan.len(),
        total_start.elapsed().as_secs_f64()
    );
    Ok(())
}

fn load_subset(dir: &Path, keys: &[MaterialKey], include_dtz: bool) -> Result<TablebaseSet, String> {
    let mut buffers = Vec::new();
    for &key in keys {
        let wdl_path = table_file_path(dir, key, TableKind::Wdl);
        let bytes = std::fs::read(&wdl_path)
            .map_err(|e| format!("failed to read {}: {e}", wdl_path.display()))?;
        buffers.push((TableKind::Wdl, bytes.into_boxed_slice()));
        if include_dtz {
            let dtz_path = table_file_path(dir, key, TableKind::Dtz);
            let bytes = std::fs::read(&dtz_path)
                .map_err(|e| format!("failed to read {}: {e}", dtz_path.display()))?;
            buffers.push((TableKind::Dtz, bytes.into_boxed_slice()));
        }
    }
    TablebaseSet::from_memory_buffers(buffers, false).map_err(|e| e.to_string())
}

fn cmd_verify(args: &[String]) -> Result<(), String> {
    let mut dir: Option<PathBuf> = None;
    let mut explicit_tables: Option<Vec<MaterialKey>> = None;
    let mut threads = default_threads();
    let mut sample: Option<u64> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                i += 1;
                dir = Some(PathBuf::from(args.get(i).ok_or("--dir requires path")?));
            }
            "--tables" => {
                i += 1;
                explicit_tables = Some(parse_table_csv(
                    args.get(i).ok_or("--tables requires CSV")?,
                )?);
            }
            "--threads" => {
                i += 1;
                threads = args
                    .get(i)
                    .ok_or("--threads requires N")?
                    .parse::<usize>()
                    .map_err(|_| "invalid --threads")?
                    .max(1);
            }
            "--sample" => {
                i += 1;
                sample = Some(
                    args.get(i)
                        .ok_or("--sample requires N")?
                        .parse::<u64>()
                        .map_err(|_| "invalid --sample")?,
                );
            }
            other => return Err(format!("unknown verify flag: '{other}'")),
        }
        i += 1;
    }

    let dir = dir.ok_or("missing required --dir <DIR>")?;
    let tb = TablebaseSet::open_paths(dir.to_str().ok_or("invalid UTF-8 path")?)
        .map_err(|e| e.to_string())?;

    let targets: Vec<MaterialKey> = match explicit_tables {
        Some(t) => t,
        None => all_tables_up_to(5)
            .into_iter()
            .filter(|k| tb.has_wdl(*k) && tb.has_dtz(*k))
            .collect(),
    };

    for key in targets {
        if !table_files_valid(&dir, key) {
            return Err(format!("checksum validation failed for {key}"));
        }
        let t0 = Instant::now();
        let summary = verify_table_bellman(key, &tb, sample, threads)?;
        println!(
            "OK {:<8} {} checked={} ({:.2}s)",
            key.canonical_name(),
            if summary.exhaustive { "FULL" } else { "SAMPLE" },
            summary.checked_valid_states,
            t0.elapsed().as_secs_f64()
        );
    }
    Ok(())
}

fn cmd_probe(args: &[String]) -> Result<(), String> {
    let mut dir: Option<PathBuf> = None;
    let mut fen: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                i += 1;
                dir = Some(PathBuf::from(args.get(i).ok_or("--dir requires path")?));
            }
            "--fen" => {
                i += 1;
                fen = Some(args.get(i).ok_or("--fen requires FEN")?.clone());
            }
            other => return Err(format!("unknown probe flag: '{other}'")),
        }
        i += 1;
    }

    let dir = dir.ok_or("missing --dir")?;
    let fen = fen.ok_or("missing --fen")?;
    let mut pos = Position::from_fen(&fen).map_err(|e| e.to_string())?;
    let tb = TablebaseSet::open_paths(dir.to_str().ok_or("invalid UTF-8 path")?)
        .map_err(|e| e.to_string())?;

    let probe = tb.probe_dtz(&pos);
    println!("FEN: {}", pos.to_fen());
    match probe {
        Some(p) => println!("TB:  WDL={:?} DTZ50={} plies", p.wdl, p.dtz),
        None => println!("TB:  not found (max_men={})", tb.max_men()),
    }
    let legal = pos.legal_moves();
    if let Some(filter) = tb.filter_root_moves(&mut pos, &legal, true) {
        let moves: Vec<String> = filter
            .filtered_moves
            .as_slice()
            .iter()
            .map(|m| m.to_uci())
            .collect();
        println!(
            "Root optimal ({:?}, {} probes): {}",
            filter.best_wdl,
            filter.probes,
            moves.join(" ")
        );
    }
    Ok(())
}

fn cmd_stats(args: &[String]) -> Result<(), String> {
    let mut dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                i += 1;
                dir = Some(PathBuf::from(args.get(i).ok_or("--dir requires path")?));
            }
            other => return Err(format!("unknown stats flag: '{other}'")),
        }
        i += 1;
    }
    let dir = dir.ok_or("missing --dir")?;
    let mut counts = [0usize; 6];
    let mut wdl_bytes = [0u64; 6];
    let mut dtz_bytes = [0u64; 6];

    for key in all_tables_up_to(5) {
        let wp = table_file_path(&dir, key, TableKind::Wdl);
        let dp = table_file_path(&dir, key, TableKind::Dtz);
        if wp.is_file() || dp.is_file() {
            let m = key.men() as usize;
            counts[m] += 1;
            if let Ok(md) = std::fs::metadata(&wp) {
                wdl_bytes[m] += md.len();
            }
            if let Ok(md) = std::fs::metadata(&dp) {
                dtz_bytes[m] += md.len();
            }
        }
    }

    let mut total_tables = 0usize;
    let mut total_wdl = 0u64;
    let mut total_dtz = 0u64;
    for m in 3..=5 {
        if counts[m] > 0 {
            println!(
                "{m}-men: {:>3} tables | WDL: {:>8.2} MB | DTZ: {:>8.2} MB | Total: {:>8.2} MB",
                counts[m],
                wdl_bytes[m] as f64 / (1024.0 * 1024.0),
                dtz_bytes[m] as f64 / (1024.0 * 1024.0),
                (wdl_bytes[m] + dtz_bytes[m]) as f64 / (1024.0 * 1024.0),
            );
            total_tables += counts[m];
            total_wdl += wdl_bytes[m];
            total_dtz += dtz_bytes[m];
        }
    }
    println!(
        "TOTAL: {:>3} tables | WDL: {:>8.2} MB | DTZ: {:>8.2} MB | Total: {:>8.2} MB",
        total_tables,
        total_wdl as f64 / (1024.0 * 1024.0),
        total_dtz as f64 / (1024.0 * 1024.0),
        (total_wdl + total_dtz) as f64 / (1024.0 * 1024.0),
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        usage();
        process::exit(2);
    }
    let res = match args[1].as_str() {
        "generate" => cmd_generate(&args[2..]),
        "verify" => cmd_verify(&args[2..]),
        "probe" => cmd_probe(&args[2..]),
        "stats" => cmd_stats(&args[2..]),
        "-h" | "--help" | "help" => {
            usage();
            Ok(())
        }
        other => Err(format!("unknown subcommand: '{other}'")),
    };
    if let Err(err) = res {
        eprintln!("tbgen error: {err}");
        process::exit(1);
    }
}
