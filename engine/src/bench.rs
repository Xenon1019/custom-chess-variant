use std::hint::black_box;
use std::time::Instant;

use crate::board::Position;
use crate::eval::{evaluate_with_mode, EvalMode};
use crate::moves::Move;
use crate::perft::perft;
use crate::search::Searcher;
use crate::time::SearchLimits;
use crate::variant::STARTPOS_FEN;

#[derive(Copy, Clone, Debug)]
pub struct BenchPosition {
    pub name: &'static str,
    pub fen: &'static str,
    pub perft_depth: u32,
}

/// Curated 12-position Vanguard suite spanning opening, knight tangles, mandatory captures,
/// promotion races, pins, no-castling king safety, tactics, and endgames.
pub const BENCH_POSITIONS: [BenchPosition; 12] = [
    BenchPosition {
        name: "startpos",
        fen: STARTPOS_FEN,
        perft_depth: 5,
    },
    BenchPosition {
        name: "open_knights",
        fen: "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
        perft_depth: 4,
    },
    BenchPosition {
        name: "knight_tangle",
        fen: "4k3/3n4/4n3/2N5/3N4/8/8/4K3 w - - 0 1",
        perft_depth: 4,
    },
    BenchPosition {
        name: "pawn_chain",
        fen: "4k3/8/3p1p2/2P1P1p1/3P1P2/8/8/4K3 w - - 0 1",
        perft_depth: 4,
    },
    BenchPosition {
        name: "promo_race",
        fen: "3n4/1PP1P1Pk/8/8/8/8/1p1p1p2/K2N4 w - - 0 1",
        perft_depth: 4,
    },
    BenchPosition {
        name: "pin_mand_cap",
        fen: "4r2k/8/8/3n4/4P3/2N5/5P2/4K3 w - - 0 1",
        perft_depth: 4,
    },
    BenchPosition {
        name: "middlegame",
        fen: "r2qk2r/pp1n1ppp/2p1pn2/3p4/2PP4/2N2N2/PP2PPPP/R1BKQ2R w - - 0 1",
        perft_depth: 4,
    },
    BenchPosition {
        name: "endgame",
        fen: "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
        perft_depth: 4,
    },
    BenchPosition {
        name: "king_safety",
        fen: "r2qk2r/ppp2ppp/8/8/8/8/PPP2PPP/R2QK2R w - - 0 1",
        perft_depth: 4,
    },
    BenchPosition {
        name: "knight_disc",
        fen: "8/8/8/8/8/2k5/1R5q/KN6 w - - 0 1",
        perft_depth: 4,
    },
    BenchPosition {
        name: "promo_tactic",
        fen: "7k/P3P1pp/8/6K1/4b3/8/8/8 w - - 0 1",
        perft_depth: 4,
    },
    BenchPosition {
        name: "mating_attack",
        fen: "1r5k/1p3Ppp/8/5K2/8/8/Q7/R7 w - - 0 1",
        perft_depth: 4,
    },
];

#[derive(Clone, Debug)]
pub struct SearchBenchEntry {
    pub name: &'static str,
    pub best_move: Option<Move>,
    pub score: i32,
    pub depth: u32,
    pub nodes: u64,
    pub time_us: u64,
}

impl SearchBenchEntry {
    #[inline]
    pub fn nps(&self) -> u64 {
        calc_nps(self.nodes, self.time_us)
    }
}

#[derive(Clone, Debug)]
pub struct SearchBenchSummary {
    pub entries: Vec<SearchBenchEntry>,
    pub total_nodes: u64,
    pub total_time_us: u64,
    pub nps: u64,
}

#[derive(Clone, Debug)]
pub struct PerftBenchEntry {
    pub name: &'static str,
    pub depth: u32,
    pub nodes: u64,
    pub time_us: u64,
}

impl PerftBenchEntry {
    #[inline]
    pub fn nps(&self) -> u64 {
        calc_nps(self.nodes, self.time_us)
    }
}

#[derive(Clone, Debug)]
pub struct PerftBenchSummary {
    pub entries: Vec<PerftBenchEntry>,
    pub total_nodes: u64,
    pub total_time_us: u64,
    pub nps: u64,
}

#[derive(Clone, Debug)]
pub struct EvalBenchSummary {
    pub positions: usize,
    pub iterations: u64,
    pub total_evals: u64,
    pub elapsed_us: u64,
    pub evals_per_sec: u64,
    pub ns_per_eval: f64,
    pub checksum: i64,
}

#[inline]
fn calc_nps(nodes: u64, time_us: u64) -> u64 {
    if time_us == 0 {
        return 0;
    }
    ((nodes as u128 * 1_000_000) / time_us as u128).min(u64::MAX as u128) as u64
}

/// Runs deterministic fixed-depth search across `BENCH_POSITIONS`, clearing TT/history between positions.
pub fn run_search_bench(depth: u32, hash_mb: usize) -> SearchBenchSummary {
    run_search_bench_with_mode(depth, hash_mb, EvalMode::default())
}

/// Runs deterministic fixed-depth search across `BENCH_POSITIONS` using the requested `EvalMode`.
pub fn run_search_bench_with_mode(
    depth: u32,
    hash_mb: usize,
    mode: EvalMode,
) -> SearchBenchSummary {
    let mut searcher = Searcher::new(hash_mb);
    searcher.set_eval_mode(mode);
    let limits = SearchLimits {
        max_depth: Some(depth.max(1)),
        ..Default::default()
    };

    let mut entries = Vec::with_capacity(BENCH_POSITIONS.len());
    let mut total_nodes = 0u64;
    let mut total_time_us = 0u64;

    for bp in &BENCH_POSITIONS {
        let pos = Position::from_fen(bp.fen).expect("built-in bench FEN must be valid");
        searcher.clear();
        let start = Instant::now();
        let res = searcher.search(&pos, &limits);
        let time_us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);

        total_nodes += res.nodes;
        total_time_us += time_us;
        entries.push(SearchBenchEntry {
            name: bp.name,
            best_move: res.best_move,
            score: res.score,
            depth: res.depth,
            nodes: res.nodes,
            time_us,
        });
    }

    let nps = calc_nps(total_nodes, total_time_us);
    SearchBenchSummary {
        entries,
        total_nodes,
        total_time_us,
        nps,
    }
}

/// Runs perft across `BENCH_POSITIONS` using each position's configured `perft_depth`.
pub fn run_perft_bench() -> PerftBenchSummary {
    run_perft_bench_max_depth(u32::MAX)
}

/// Runs perft across `BENCH_POSITIONS`, capping each position's depth at `max_depth`.
pub fn run_perft_bench_max_depth(max_depth: u32) -> PerftBenchSummary {
    let mut entries = Vec::with_capacity(BENCH_POSITIONS.len());
    let mut total_nodes = 0u64;
    let mut total_time_us = 0u64;

    for bp in &BENCH_POSITIONS {
        let depth = bp.perft_depth.min(max_depth);
        let mut pos = Position::from_fen(bp.fen).expect("built-in bench FEN must be valid");
        let start = Instant::now();
        let nodes = perft(&mut pos, depth);
        let time_us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);

        total_nodes += nodes;
        total_time_us += time_us;
        entries.push(PerftBenchEntry {
            name: bp.name,
            depth,
            nodes,
            time_us,
        });
    }

    let nps = calc_nps(total_nodes, total_time_us);
    PerftBenchSummary {
        entries,
        total_nodes,
        total_time_us,
        nps,
    }
}

/// Evaluates all `BENCH_POSITIONS` `iterations` times and reports throughput.
pub fn run_eval_bench(iterations: u64) -> EvalBenchSummary {
    run_eval_bench_with_mode(iterations, EvalMode::default())
}

/// Evaluates all `BENCH_POSITIONS` `iterations` times using the requested `EvalMode`.
pub fn run_eval_bench_with_mode(iterations: u64, mode: EvalMode) -> EvalBenchSummary {
    let iterations = iterations.max(1);
    let positions: Vec<Position> = BENCH_POSITIONS
        .iter()
        .map(|bp| Position::from_fen(bp.fen).expect("built-in bench FEN must be valid"))
        .collect();

    let mut checksum = 0i64;
    let start = Instant::now();
    for _ in 0..iterations {
        for pos in &positions {
            let score = black_box(evaluate_with_mode(black_box(pos), mode));
            checksum = checksum.wrapping_add(score as i64);
        }
    }
    let elapsed = start.elapsed();
    let elapsed_ns = elapsed.as_nanos();
    let elapsed_us = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
    let total_evals = (positions.len() as u64).saturating_mul(iterations);
    let evals_per_sec = (total_evals as u128 * 1_000_000_000)
        .checked_div(elapsed_ns)
        .map_or(0, |v| v.min(u64::MAX as u128) as u64);
    let ns_per_eval = if total_evals > 0 {
        elapsed_ns as f64 / total_evals as f64
    } else {
        0.0
    };

    EvalBenchSummary {
        positions: positions.len(),
        iterations,
        total_evals,
        elapsed_us,
        evals_per_sec,
        ns_per_eval,
        checksum,
    }
}
