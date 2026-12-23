//! Zero-dependency, multi-threaded SPRT and gauntlet match harness for Vanguard.
//!
//! Uses paired color-reversed openings, exact pentanomial GSPRT LLR (Fishtest /
//! regularized empirical MLE), two-sided resign/draw adjudication, Vanguard
//! stalemate-as-loss enforcement, and supports both in-process `Searcher`
//! engines and external UCI subprocesses.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::board::Position;
use crate::eval::{evaluate_hce, EvalMode};
use crate::san::format_san;
use crate::search::{Searcher, MATE_SCORE, MATE_THRESHOLD};
use crate::time::SearchLimits;
use crate::types::{Color, DrawReason, GameStatus};
use crate::variant::VARIANT_NAME;

/// Normalized pentanomial pair scores `[LL, LD, DW/WL, WD, WW]` from Engine A's perspective.
const PENTANOMIAL_SCORES: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// 95% two-sided normal quantile.
const Z_95: f64 = 1.959_963_984_540_054;

/// Grace margin in milliseconds for OS scheduling jitter in clock time controls.
pub const CLOCK_GRACE_MS: u64 = 50;

/// Default SplitMix64 seed for opening generation and shuffling.
pub const DEFAULT_SEED: u64 = 0x5641_4E47_5541_5244;

/// Non-clock safety timeout for UCI subprocess reads on `go movetime`.
const MOVETIME_TIMEOUT_PAD_MS: u64 = 10_000;

/// Non-clock safety timeout for UCI subprocess reads on `go depth` / `go nodes`.
const FIXED_SEARCH_TIMEOUT_MS: u64 = 120_000;

/// Timeout for UCI startup/newgame handshakes (`uciok`, `readyok`).
const HANDSHAKE_TIMEOUT_MS: u64 = 15_000;

// ---------------------------------------------------------------------------
// Statistical engine (pentanomial GSPRT, Elo, 95% CI, LOS)
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SprtConfig {
    pub elo0: f64,
    pub elo1: f64,
    pub alpha: f64,
    pub beta: f64,
}

impl Default for SprtConfig {
    fn default() -> Self {
        Self {
            elo0: 0.0,
            elo1: 10.0,
            alpha: 0.05,
            beta: 0.05,
        }
    }
}

impl SprtConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.elo0.is_finite() || !self.elo1.is_finite() {
            return Err("SPRT elo0 and elo1 must be finite".to_string());
        }
        if self.elo0 >= self.elo1 {
            return Err(format!(
                "SPRT requires elo0 < elo1 (got {} >= {})",
                self.elo0, self.elo1
            ));
        }
        if !self.alpha.is_finite() || !(self.alpha > 0.0 && self.alpha < 0.5) {
            return Err(format!(
                "SPRT alpha must be in (0, 0.5) (got {})",
                self.alpha
            ));
        }
        if !self.beta.is_finite() || !(self.beta > 0.0 && self.beta < 0.5) {
            return Err(format!("SPRT beta must be in (0, 0.5) (got {})", self.beta));
        }
        Ok(())
    }

    #[inline]
    pub fn lower_bound(&self) -> f64 {
        (self.beta / (1.0 - self.alpha)).ln()
    }

    #[inline]
    pub fn upper_bound(&self) -> f64 {
        ((1.0 - self.beta) / self.alpha).ln()
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SprtStatus {
    Continue,
    AcceptH1,
    AcceptH0,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GameResult {
    WinA,
    Draw,
    LossA,
}

impl GameResult {
    /// Half-points for Engine A in `{0, 1, 2}`.
    #[inline]
    pub const fn half_points_a(self) -> usize {
        match self {
            GameResult::LossA => 0,
            GameResult::Draw => 1,
            GameResult::WinA => 2,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ForfeitReason {
    Time,
    Illegal,
    Crash,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ForfeitCounts {
    pub time: u64,
    pub illegal: u64,
    pub crash: u64,
}

impl ForfeitCounts {
    #[inline]
    pub fn record(&mut self, reason: ForfeitReason) {
        match reason {
            ForfeitReason::Time => self.time += 1,
            ForfeitReason::Illegal => self.illegal += 1,
            ForfeitReason::Crash => self.crash += 1,
        }
    }

    #[inline]
    pub const fn total(self) -> u64 {
        self.time + self.illegal + self.crash
    }
}

/// Counts of `[LL, LD, DW/WL, WD, WW]` from Engine A's perspective.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct PentanomialCounts {
    pub counts: [u64; 5],
}

impl PentanomialCounts {
    #[inline]
    pub fn record_pair(&mut self, game1: GameResult, game2: GameResult) {
        let idx = game1.half_points_a() + game2.half_points_a();
        self.counts[idx] += 1;
    }

    #[inline]
    pub fn total_pairs(&self) -> u64 {
        self.counts.iter().sum()
    }

    #[inline]
    pub const fn as_array(&self) -> [u64; 5] {
        self.counts
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SprtStats {
    pub pentanomial: PentanomialCounts,
    pub wins_a: u64,
    pub losses_a: u64,
    pub draws: u64,
    pub forfeits_a: ForfeitCounts,
    pub forfeits_b: ForfeitCounts,
}

impl SprtStats {
    pub fn record_pair(&mut self, g1: &GameRecord, g2: &GameRecord) {
        for g in [g1, g2] {
            match g.result {
                GameResult::WinA => self.wins_a += 1,
                GameResult::Draw => self.draws += 1,
                GameResult::LossA => self.losses_a += 1,
            }
            if let GameTermination::Forfeit { reason, loser_is_a } = g.termination {
                if loser_is_a {
                    self.forfeits_a.record(reason);
                } else {
                    self.forfeits_b.record(reason);
                }
            }
        }
        self.pentanomial.record_pair(g1.result, g2.result);
    }

    #[inline]
    pub fn games(&self) -> u64 {
        self.wins_a + self.losses_a + self.draws
    }

    #[inline]
    pub fn score_ratio(&self) -> f64 {
        let n = self.pentanomial.total_pairs();
        if n == 0 {
            return 0.5;
        }
        let sum: f64 = self
            .pentanomial
            .counts
            .iter()
            .zip(PENTANOMIAL_SCORES.iter())
            .map(|(&c, &s)| c as f64 * s)
            .sum();
        sum / n as f64
    }

    /// Computes `(mean, se)` from unregularized pentanomial counts.
    fn mean_and_se(&self) -> (f64, f64) {
        let n = self.pentanomial.total_pairs();
        if n == 0 {
            return (0.5, 0.0);
        }
        let n_f = n as f64;
        let mean = self.score_ratio();
        let var: f64 = self
            .pentanomial
            .counts
            .iter()
            .zip(PENTANOMIAL_SCORES.iter())
            .map(|(&c, &s)| {
                let d = s - mean;
                c as f64 * d * d
            })
            .sum::<f64>()
            / n_f;
        let se = (var / n_f).sqrt();
        (mean, se)
    }

    /// Point estimate of Elo difference (A - B). Returns `None` at 0% or 100% score.
    pub fn elo(&self) -> Option<f64> {
        elo_from_score(self.score_ratio())
    }

    /// Half-width of the 95% confidence interval in Elo, if strictly inside `(0, 1)`.
    pub fn elo_error_95(&self) -> Option<f64> {
        let n = self.pentanomial.total_pairs();
        if n == 0 {
            return None;
        }
        let (mean, se) = self.mean_and_se();
        if se == 0.0 {
            return None;
        }
        let p_lo = mean - Z_95 * se;
        let p_hi = mean + Z_95 * se;
        let e_lo = elo_from_score(p_lo)?;
        let e_hi = elo_from_score(p_hi)?;
        Some((e_hi - e_lo) * 0.5)
    }

    /// Likelihood of superiority `P(true_score > 0.5)`.
    pub fn los(&self) -> f64 {
        let n = self.pentanomial.total_pairs();
        if n == 0 {
            return 0.5;
        }
        let (mean, se) = self.mean_and_se();
        if se == 0.0 {
            return if mean > 0.5 {
                1.0
            } else if mean < 0.5 {
                0.0
            } else {
                0.5
            };
        }
        let z = (mean - 0.5) / (se * std::f64::consts::SQRT_2);
        0.5 * (1.0 + erf(z))
    }

    /// Exact pentanomial GSPRT log-likelihood ratio using regularized empirical MLE.
    pub fn llr(&self, cfg: &SprtConfig) -> f64 {
        let n = self.pentanomial.total_pairs();
        if n == 0 {
            return 0.0;
        }

        // Regularize zero counts with 0.5 so all probabilities are strictly positive
        // and every mu in (0, 1) lies strictly inside the convex hull of scores.
        let mut p = [0.0f64; 5];
        let mut sum_p = 0.0f64;
        for (i, &c) in self.pentanomial.counts.iter().enumerate() {
            let v = (c as f64).max(0.5);
            p[i] = v;
            sum_p += v;
        }
        for v in &mut p {
            *v /= sum_p;
        }

        let mu0 = logistic_score(cfg.elo0);
        let mu1 = logistic_score(cfg.elo1);
        let l0 = solve_empirical_lambda(&p, mu0);
        let l1 = solve_empirical_lambda(&p, mu1);

        let mut delta_ll = 0.0f64;
        for i in 0..5 {
            let d0 = 1.0 + l0 * (PENTANOMIAL_SCORES[i] - mu0);
            let d1 = 1.0 + l1 * (PENTANOMIAL_SCORES[i] - mu1);
            delta_ll += p[i] * (d0 / d1).ln();
        }
        n as f64 * delta_ll
    }

    pub fn sprt_status(&self, cfg: &SprtConfig) -> SprtStatus {
        let llr = self.llr(cfg);
        if llr >= cfg.upper_bound() {
            SprtStatus::AcceptH1
        } else if llr <= cfg.lower_bound() {
            SprtStatus::AcceptH0
        } else {
            SprtStatus::Continue
        }
    }
}

#[inline]
pub fn logistic_score(elo: f64) -> f64 {
    1.0 / (1.0 + 10.0f64.powf(-elo / 400.0))
}

#[inline]
pub fn elo_from_score(p: f64) -> Option<f64> {
    if !p.is_finite() || p <= 0.0 || p >= 1.0 {
        None
    } else {
        Some(-400.0 * ((1.0 / p) - 1.0).log10())
    }
}

/// Solves `sum_i p_i * (s_i - mu) / (1 + lambda * (s_i - mu)) = 0` via bisection.
fn solve_empirical_lambda(p: &[f64; 5], mu: f64) -> f64 {
    let f = |lambda: f64| -> f64 {
        let mut s = 0.0f64;
        for i in 0..5 {
            let diff = PENTANOMIAL_SCORES[i] - mu;
            s += p[i] * diff / (1.0 + lambda * diff);
        }
        s
    };

    let lo_bound = -1.0 / (1.0 - mu);
    let hi_bound = 1.0 / mu;

    let mut eps = 1e-12f64;
    let mut lo = lo_bound * (1.0 - eps);
    let mut hi = hi_bound * (1.0 - eps);

    // Guard extreme skewness where regularized mass near 0/1 pushes lambda close to boundary.
    while (f(lo) <= 0.0 || f(hi) >= 0.0) && eps > 1e-15 {
        eps *= 0.1;
        lo = lo_bound * (1.0 - eps);
        hi = hi_bound * (1.0 - eps);
    }

    for _ in 0..64 {
        let mid = 0.5 * (lo + hi);
        let val = f(mid);
        if val == 0.0 {
            return mid;
        }
        if val > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Error function via Abramowitz & Stegun 7.1.26 (max absolute error ~1.5e-7).
#[inline]
pub fn erf(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * ax);
    let poly = (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t
        - 0.284_496_736)
        * t
        + 0.254_829_592)
        * t;
    sign * (1.0 - poly * (-ax * ax).exp())
}

// ---------------------------------------------------------------------------
// Deterministic SplitMix64 PRNG & opening suite
// ---------------------------------------------------------------------------

struct SplitMix64(u64);

impl SplitMix64 {
    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    fn next_usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }
}

#[derive(Clone, Debug)]
pub struct OpeningBook {
    fens: Vec<String>,
}

impl OpeningBook {
    /// Creates an opening book from an explicit slice of FEN strings, validating each is ongoing.
    pub fn from_fens(fens: &[&str]) -> Result<Self, String> {
        if fens.is_empty() {
            return Err("opening book cannot be empty".to_string());
        }
        let mut validated = Vec::with_capacity(fens.len());
        for (idx, raw) in fens.iter().enumerate() {
            let fen = normalize_epd_or_fen(raw)
                .map_err(|e| format!("opening #{}: {e}", idx + 1))?;
            let pos = Position::from_fen(&fen)
                .map_err(|e| format!("opening #{} invalid FEN '{fen}': {e}", idx + 1))?;
            if pos.game_status() != GameStatus::Ongoing {
                return Err(format!(
                    "opening #{} is not an ongoing position: '{fen}'",
                    idx + 1
                ));
            }
            validated.push(pos.to_fen());
        }
        Ok(Self { fens: validated })
    }

    /// Generates `count` unique, ongoing, balanced Vanguard openings via random legal walks.
    pub fn generate(count: usize, plies: u32, seed: u64, max_abs_eval: i32) -> Self {
        let count = count.max(1);
        if plies == 0 {
            return Self {
                fens: vec![Position::startpos().to_fen()],
            };
        }

        let mut rng = SplitMix64(seed);
        let mut fens = Vec::with_capacity(count);
        let mut seen = HashSet::with_capacity(count * 2);

        let max_attempts = count.saturating_mul(120).max(500);
        let mut attempts = 0usize;
        let mut strict_limit = count.saturating_mul(40).max(200);

        while fens.len() < count && attempts < max_attempts {
            attempts += 1;
            let mut pos = Position::startpos();
            let mut ok = true;

            for _ in 0..plies {
                if pos.game_status() != GameStatus::Ongoing {
                    ok = false;
                    break;
                }
                let legal = pos.legal_moves();
                if legal.is_empty() {
                    ok = false;
                    break;
                }
                let mv = legal[rng.next_usize(legal.len())];
                pos.make_move(mv);
            }

            if !ok || pos.game_status() != GameStatus::Ongoing {
                continue;
            }
            if attempts <= strict_limit && evaluate_hce(&pos).abs() > max_abs_eval {
                continue;
            }
            // Relax balance filter if a tight eval threshold stalls generation.
            if attempts == strict_limit && fens.len() < count / 2 {
                strict_limit = 0;
            }
            if seen.insert(pos.hash()) {
                fens.push(pos.to_fen());
            }
        }

        if fens.is_empty() {
            fens.push(Position::startpos().to_fen());
        }
        Self { fens }
    }

    /// Loads an opening book from a FEN/EPD file (skipping blank lines and `#` comments).
    /// Deterministically shuffles entries when `seed != 0`.
    pub fn from_file(path: &Path, seed: u64) -> Result<Self, String> {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("failed to read opening book '{}': {e}", path.display()))?;
        let mut fens = Vec::new();
        for (line_idx, raw_line) in content.lines().enumerate() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let fen = normalize_epd_or_fen(trimmed)
                .map_err(|e| format!("{}:{}: {e}", path.display(), line_idx + 1))?;
            let pos = Position::from_fen(&fen).map_err(|e| {
                format!(
                    "{}:{}: invalid FEN '{fen}': {e}",
                    path.display(),
                    line_idx + 1
                )
            })?;
            if pos.game_status() != GameStatus::Ongoing {
                return Err(format!(
                    "{}:{}: position is not ongoing: '{fen}'",
                    path.display(),
                    line_idx + 1
                ));
            }
            fens.push(pos.to_fen());
        }

        if fens.is_empty() {
            return Err(format!(
                "opening book '{}' contained no valid positions",
                path.display()
            ));
        }

        if seed != 0 {
            let mut rng = SplitMix64(seed);
            for i in (1..fens.len()).rev() {
                let j = rng.next_usize(i + 1);
                fens.swap(i, j);
            }
        }

        Ok(Self { fens })
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.fens.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.fens.is_empty()
    }

    #[inline]
    pub fn fen_for_pair(&self, pair_idx: usize) -> &str {
        &self.fens[pair_idx % self.fens.len()]
    }
}

/// Accepts 4-field EPD (appending `0 1`) or 6+ field FEN/EPD (keeping the first 6 fields).
fn normalize_epd_or_fen(line: &str) -> Result<String, String> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() == 4 {
        Ok(format!(
            "{} {} {} {} 0 1",
            parts[0], parts[1], parts[2], parts[3]
        ))
    } else if parts.len() >= 6 {
        Ok(parts[..6].join(" "))
    } else {
        Err(format!(
            "expected 4-field EPD or 6-field FEN, got {} fields",
            parts.len()
        ))
    }
}

// ---------------------------------------------------------------------------
// Time controls, adjudication, and engine specs
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TimeControl {
    Clock { base_ms: u64, inc_ms: u64 },
    MoveTime(u64),
    Depth(u32),
    Nodes(u64),
}

impl TimeControl {
    /// Parses `<base_sec>+<inc_sec>` (e.g. `10+0.1` or `2+0.02`).
    pub fn parse_clock(spec: &str) -> Result<Self, String> {
        let (base_str, inc_str) = spec
            .split_once('+')
            .ok_or_else(|| format!("invalid --tc '{spec}' (expected <base>+<inc>)"))?;
        if inc_str.contains('+') {
            return Err(format!("invalid --tc '{spec}' (expected single '+')"));
        }
        let base_s = parse_nonneg_seconds(base_str, "base", spec)?;
        let inc_s = parse_nonneg_seconds(inc_str, "increment", spec)?;
        let base_ms = (base_s * 1000.0).round() as u64;
        let inc_ms = (inc_s * 1000.0).round() as u64;
        if base_ms == 0 && inc_ms == 0 {
            return Err(format!("invalid --tc '{spec}': base and increment cannot both be 0"));
        }
        Ok(TimeControl::Clock { base_ms, inc_ms })
    }
}

fn parse_nonneg_seconds(raw: &str, label: &str, full: &str) -> Result<f64, String> {
    let val: f64 = raw
        .parse()
        .map_err(|_| format!("invalid {label} in --tc '{full}': '{raw}'"))?;
    if !val.is_finite() || val < 0.0 {
        return Err(format!("invalid {label} in --tc '{full}': must be >= 0"));
    }
    if val > 86_400.0 {
        return Err(format!("invalid {label} in --tc '{full}': exceeds 86400s"));
    }
    Ok(val)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct AdjudicationConfig {
    pub resign_cp: Option<i32>,
    pub resign_moves: u32,
    pub draw_movenumber: Option<u32>,
    pub draw_movecount: u32,
    pub draw_cp: i32,
    pub max_plies: u32,
}

impl Default for AdjudicationConfig {
    fn default() -> Self {
        Self {
            resign_cp: Some(600),
            resign_moves: 4,
            draw_movenumber: Some(40),
            draw_movecount: 8,
            draw_cp: 15,
            max_plies: 300,
        }
    }
}

#[derive(Clone, Debug)]
pub enum EngineSpec {
    Builtin {
        name: String,
        eval_mode: EvalMode,
        hash_mb: usize,
    },
    Uci {
        name: String,
        path: PathBuf,
        hash_mb: usize,
        options: Vec<(String, String)>,
        verbose_stderr: bool,
    },
}

impl EngineSpec {
    pub fn name(&self) -> &str {
        match self {
            EngineSpec::Builtin { name, .. } | EngineSpec::Uci { name, .. } => name,
        }
    }

    /// Parses `builtin:nnue`, `builtin:hce`, or an executable path for a UCI engine.
    pub fn parse(
        raw: &str,
        name_override: Option<String>,
        hash_mb: usize,
        options: Vec<(String, String)>,
        verbose_stderr: bool,
    ) -> Self {
        if raw.eq_ignore_ascii_case("builtin:nnue") {
            EngineSpec::Builtin {
                name: name_override.unwrap_or_else(|| "builtin:nnue".to_string()),
                eval_mode: EvalMode::Nnue,
                hash_mb,
            }
        } else if raw.eq_ignore_ascii_case("builtin:hce") {
            EngineSpec::Builtin {
                name: name_override.unwrap_or_else(|| "builtin:hce".to_string()),
                eval_mode: EvalMode::Hce,
                hash_mb,
            }
        } else {
            let path = PathBuf::from(raw);
            let default_name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| raw.to_string());
            EngineSpec::Uci {
                name: name_override.unwrap_or(default_name),
                path,
                hash_mb,
                options,
                verbose_stderr,
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct MatchConfig {
    pub engine_a: EngineSpec,
    pub engine_b: EngineSpec,
    pub time_control: TimeControl,
    pub sprt: Option<SprtConfig>,
    pub max_pairs: usize,
    pub concurrency: usize,
    pub book: OpeningBook,
    pub adjudication: AdjudicationConfig,
    pub pgn_path: Option<PathBuf>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GameTermination {
    Checkmate,
    Stalemate,
    Draw(DrawReason),
    ResignAdjudication,
    DrawAdjudication,
    MaxPlies,
    Forfeit {
        reason: ForfeitReason,
        loser_is_a: bool,
    },
}

#[derive(Clone, Debug)]
pub struct GameRecord {
    pub pair_idx: usize,
    pub game_in_pair: u8,
    pub engine_a_is_white: bool,
    pub opening_fen: String,
    pub result: GameResult,
    pub termination: GameTermination,
    pub plies: u32,
    pub san_moves: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct PairRecord {
    pub pair_idx: usize,
    pub game1: GameRecord,
    pub game2: GameRecord,
}

#[derive(Clone, Debug)]
pub struct MatchSummary {
    pub stats: SprtStats,
    pub status: SprtStatus,
    pub llr: Option<f64>,
    pub elapsed: Duration,
    pub completed_pairs: usize,
}

// ---------------------------------------------------------------------------
// Player abstraction: Builtin Searcher & long-lived UCI subprocess
// ---------------------------------------------------------------------------

struct MoveResponse {
    best_move_uci: Option<String>,
    /// Score from side-to-move's perspective in centipawns (mate converted to ±MATE_SCORE).
    score_cp: Option<i32>,
    elapsed_ms: u64,
    forfeit: Option<ForfeitReason>,
}

struct BuiltinPlayer {
    searcher: Searcher,
}

impl BuiltinPlayer {
    fn new(eval_mode: EvalMode, hash_mb: usize) -> Self {
        let mut searcher = Searcher::new(hash_mb);
        searcher.set_eval_mode(eval_mode);
        Self { searcher }
    }

    fn new_game(&mut self) {
        self.searcher.clear();
    }

    fn search_move(&mut self, pos: &Position, limits: &SearchLimits) -> MoveResponse {
        let start = Instant::now();
        let res = self.searcher.search(pos, limits);
        let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        MoveResponse {
            best_move_uci: res.best_move.map(|m| m.to_uci()),
            score_cp: Some(res.score),
            elapsed_ms,
            forfeit: None,
        }
    }
}

struct UciPlayer {
    path: PathBuf,
    hash_mb: usize,
    options: Vec<(String, String)>,
    verbose_stderr: bool,
    child: Option<Child>,
    stdin: Option<BufWriter<ChildStdin>>,
    rx: Option<Receiver<std::io::Result<String>>>,
    reader_thread: Option<JoinHandle<()>>,
}

impl UciPlayer {
    fn spawn(
        path: PathBuf,
        hash_mb: usize,
        options: Vec<(String, String)>,
        verbose_stderr: bool,
    ) -> Result<Self, String> {
        let mut player = Self {
            path,
            hash_mb,
            options,
            verbose_stderr,
            child: None,
            stdin: None,
            rx: None,
            reader_thread: None,
        };
        player.start_process()?;
        Ok(player)
    }

    fn start_process(&mut self) -> Result<(), String> {
        self.shutdown_process();

        let stderr_cfg = if self.verbose_stderr {
            Stdio::inherit()
        } else {
            Stdio::null()
        };

        let mut child = Command::new(&self.path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr_cfg)
            .spawn()
            .map_err(|e| format!("failed to spawn UCI engine '{}': {e}", self.path.display()))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| format!("failed to open stdin for '{}'", self.path.display()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| format!("failed to open stdout for '{}'", self.path.display()))?;

        let (tx, rx) = mpsc::channel();
        let reader_thread = thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = String::new();
            loop {
                buf.clear();
                match reader.read_line(&mut buf) {
                    Ok(0) => break,
                    Ok(_) => {
                        let line = buf.trim_end_matches(&['\r', '\n'][..]).to_string();
                        if tx.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        break;
                    }
                }
            }
        });

        self.child = Some(child);
        self.stdin = Some(BufWriter::new(stdin));
        self.rx = Some(rx);
        self.reader_thread = Some(reader_thread);

        self.send_line("uci")?;
        self.wait_for_token("uciok", Duration::from_millis(HANDSHAKE_TIMEOUT_MS))?;

        let has_hash_override = self
            .options
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("hash"));
        if !has_hash_override {
            self.send_line(&format!("setoption name Hash value {}", self.hash_mb))?;
        }
        for (name, val) in self.options.clone() {
            if val.is_empty() {
                self.send_line(&format!("setoption name {name}"))?;
            } else {
                self.send_line(&format!("setoption name {name} value {val}"))?;
            }
        }

        self.send_line("isready")?;
        self.wait_for_token("readyok", Duration::from_millis(HANDSHAKE_TIMEOUT_MS))?;
        Ok(())
    }

    fn shutdown_process(&mut self) {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = writeln!(stdin, "quit");
            let _ = stdin.flush();
            drop(stdin);
        }
        if let Some(mut child) = self.child.take() {
            let deadline = Instant::now() + Duration::from_millis(500);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if Instant::now() < deadline => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    _ => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                }
            }
        }
        self.rx.take();
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
    }

    fn send_line(&mut self, line: &str) -> Result<(), String> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err("UCI stdin unavailable".to_string());
        };
        writeln!(stdin, "{line}")
            .and_then(|()| stdin.flush())
            .map_err(|e| format!("failed to write '{line}' to UCI engine: {e}"))
    }

    fn wait_for_token(&self, expected: &str, timeout: Duration) -> Result<(), String> {
        let deadline = Instant::now() + timeout;
        let Some(rx) = self.rx.as_ref() else {
            return Err("UCI stdout receiver unavailable".to_string());
        };
        loop {
            let remain = deadline.saturating_duration_since(Instant::now());
            if remain.is_zero() {
                return Err(format!("timed out waiting for '{expected}'"));
            }
            match rx.recv_timeout(remain) {
                Ok(Ok(line)) => {
                    if line.split_whitespace().next() == Some(expected) {
                        return Ok(());
                    }
                }
                Ok(Err(e)) => return Err(format!("UCI stdout read error: {e}")),
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!("timed out waiting for '{expected}'"))
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(format!("UCI engine exited before '{expected}'"))
                }
            }
        }
    }

    fn ensure_alive(&mut self) -> Result<(), String> {
        let exited = match self.child.as_mut() {
            Some(c) => !matches!(c.try_wait(), Ok(None)),
            None => true,
        };
        if exited {
            self.start_process()?;
        }
        Ok(())
    }

    fn new_game(&mut self) -> Result<(), String> {
        self.ensure_alive()?;
        if self.send_line("ucinewgame").is_err()
            || self.send_line("isready").is_err()
            || self
                .wait_for_token("readyok", Duration::from_millis(HANDSHAKE_TIMEOUT_MS))
                .is_err()
        {
            self.start_process()?;
            self.send_line("ucinewgame")?;
            self.send_line("isready")?;
            self.wait_for_token("readyok", Duration::from_millis(HANDSHAKE_TIMEOUT_MS))?;
        }
        Ok(())
    }

    fn search_move(
        &mut self,
        opening_fen: &str,
        uci_moves: &[String],
        limits: &SearchLimits,
        timeout: Duration,
    ) -> MoveResponse {
        let start = Instant::now();
        let pos_cmd = if uci_moves.is_empty() {
            format!("position fen {opening_fen}")
        } else {
            format!("position fen {opening_fen} moves {}", uci_moves.join(" "))
        };
        let go_cmd = format_go_command(limits);

        if self.send_line(&pos_cmd).is_err() || self.send_line(&go_cmd).is_err() {
            self.shutdown_process();
            return MoveResponse {
                best_move_uci: None,
                score_cp: None,
                elapsed_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
                forfeit: Some(ForfeitReason::Crash),
            };
        }

        let deadline = start + timeout;
        let mut exact_score: Option<i32> = None;
        let mut fallback_score: Option<i32> = None;

        let Some(rx) = self.rx.as_ref() else {
            self.shutdown_process();
            return MoveResponse {
                best_move_uci: None,
                score_cp: None,
                elapsed_ms: 0,
                forfeit: Some(ForfeitReason::Crash),
            };
        };

        loop {
            let remain = deadline.saturating_duration_since(Instant::now());
            if remain.is_zero() {
                let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                self.shutdown_process();
                return MoveResponse {
                    best_move_uci: None,
                    score_cp: exact_score.or(fallback_score),
                    elapsed_ms,
                    forfeit: Some(ForfeitReason::Time),
                };
            }
            match rx.recv_timeout(remain) {
                Ok(Ok(line)) => {
                    let mut tokens = line.split_whitespace();
                    match tokens.next() {
                        Some("info") => {
                            if let Some((score, is_exact)) = parse_uci_info_score(tokens) {
                                if is_exact {
                                    exact_score = Some(score);
                                } else {
                                    fallback_score = Some(score);
                                }
                            }
                        }
                        Some("bestmove") => {
                            let mv = tokens.next().map(|s| s.to_string());
                            let elapsed_ms =
                                u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                            return MoveResponse {
                                best_move_uci: mv,
                                score_cp: exact_score.or(fallback_score),
                                elapsed_ms,
                                forfeit: None,
                            };
                        }
                        _ => {}
                    }
                }
                Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => {
                    let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                    self.shutdown_process();
                    return MoveResponse {
                        best_move_uci: None,
                        score_cp: exact_score.or(fallback_score),
                        elapsed_ms,
                        forfeit: Some(ForfeitReason::Crash),
                    };
                }
                Err(RecvTimeoutError::Timeout) => {
                    let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                    self.shutdown_process();
                    return MoveResponse {
                        best_move_uci: None,
                        score_cp: exact_score.or(fallback_score),
                        elapsed_ms,
                        forfeit: Some(ForfeitReason::Time),
                    };
                }
            }
        }
    }
}

impl Drop for UciPlayer {
    fn drop(&mut self) {
        self.shutdown_process();
    }
}

fn format_go_command(limits: &SearchLimits) -> String {
    let mut parts = vec!["go".to_string()];
    if let Some(d) = limits.max_depth {
        parts.push("depth".to_string());
        parts.push(d.to_string());
    }
    if let Some(n) = limits.max_nodes {
        parts.push("nodes".to_string());
        parts.push(n.to_string());
    }
    if let Some(mt) = limits.movetime_ms {
        parts.push("movetime".to_string());
        parts.push(mt.to_string());
    }
    if let Some(wt) = limits.wtime_ms {
        parts.push("wtime".to_string());
        parts.push(wt.to_string());
    }
    if let Some(bt) = limits.btime_ms {
        parts.push("btime".to_string());
        parts.push(bt.to_string());
    }
    if let Some(wi) = limits.winc_ms {
        parts.push("winc".to_string());
        parts.push(wi.to_string());
    }
    if let Some(bi) = limits.binc_ms {
        parts.push("binc".to_string());
        parts.push(bi.to_string());
    }
    parts.join(" ")
}

/// Parses `score cp <x>` or `score mate <m>` from an `info` line after the `info` token.
/// Returns `(score_cp, is_exact)` where `is_exact` is `false` for `lowerbound`/`upperbound`.
fn parse_uci_info_score<'a>(mut tokens: impl Iterator<Item = &'a str>) -> Option<(i32, bool)> {
    let mut score: Option<i32> = None;
    let mut is_exact = true;
    while let Some(tok) = tokens.next() {
        if tok == "score" {
            match tokens.next() {
                Some("cp") => {
                    if let Some(v) = tokens.next().and_then(|s| s.parse::<i32>().ok()) {
                        score = Some(v);
                    }
                }
                Some("mate") => {
                    if let Some(m) = tokens.next().and_then(|s| s.parse::<i32>().ok()) {
                        let s = if m > 0 {
                            MATE_SCORE - (2 * m - 1)
                        } else if m < 0 {
                            -MATE_SCORE + (2 * (-m))
                        } else {
                            0
                        };
                        score = Some(s);
                    }
                }
                _ => {}
            }
        } else if tok == "lowerbound" || tok == "upperbound" {
            is_exact = false;
        }
    }
    score.map(|s| (s, is_exact))
}

enum Player {
    Builtin(Box<BuiltinPlayer>),
    Uci(Box<UciPlayer>),
}

impl Player {
    fn from_spec(spec: &EngineSpec) -> Result<Self, String> {
        match spec {
            EngineSpec::Builtin {
                eval_mode, hash_mb, ..
            } => Ok(Player::Builtin(Box::new(BuiltinPlayer::new(
                *eval_mode, *hash_mb,
            )))),
            EngineSpec::Uci {
                path,
                hash_mb,
                options,
                verbose_stderr,
                ..
            } => Ok(Player::Uci(Box::new(UciPlayer::spawn(
                path.clone(),
                *hash_mb,
                options.clone(),
                *verbose_stderr,
            )?))),
        }
    }

    fn new_game(&mut self) -> Result<(), String> {
        match self {
            Player::Builtin(p) => {
                p.new_game();
                Ok(())
            }
            Player::Uci(p) => p.new_game(),
        }
    }

    fn search_move(
        &mut self,
        pos: &Position,
        opening_fen: &str,
        uci_moves: &[String],
        limits: &SearchLimits,
        timeout: Duration,
    ) -> MoveResponse {
        match self {
            Player::Builtin(p) => p.search_move(pos, limits),
            Player::Uci(p) => p.search_move(opening_fen, uci_moves, limits, timeout),
        }
    }
}

// ---------------------------------------------------------------------------
// Game loop & multi-threaded match runner
// ---------------------------------------------------------------------------

#[inline]
fn color_result(winner: Color, engine_a_is_white: bool) -> GameResult {
    let a_color = if engine_a_is_white {
        Color::White
    } else {
        Color::Black
    };
    if winner == a_color {
        GameResult::WinA
    } else {
        GameResult::LossA
    }
}

struct GameSpec<'a> {
    pair_idx: usize,
    game_in_pair: u8,
    engine_a_is_white: bool,
    opening_fen: &'a str,
    tc: TimeControl,
    adj: AdjudicationConfig,
    record_san: bool,
}

fn play_game(
    player_a: &mut Player,
    player_b: &mut Player,
    spec: GameSpec<'_>,
) -> Result<GameRecord, String> {
    let GameSpec {
        pair_idx,
        game_in_pair,
        engine_a_is_white,
        opening_fen,
        tc,
        adj,
        record_san,
    } = spec;
    player_a.new_game()?;
    player_b.new_game()?;

    let mut pos = Position::from_fen(opening_fen)
        .map_err(|e| format!("invalid opening FEN '{opening_fen}': {e}"))?;
    let mut uci_moves: Vec<String> = Vec::new();
    let mut san_moves: Vec<String> = Vec::new();

    let (mut wtime_ms, mut btime_ms, inc_ms) = match tc {
        TimeControl::Clock { base_ms, inc_ms } => (base_ms as i64, base_ms as i64, inc_ms),
        _ => (0, 0, 0),
    };

    let mut resign_white_plies = 0u32;
    let mut resign_black_plies = 0u32;
    let mut draw_plies = 0u32;
    let resign_threshold = adj.resign_moves.saturating_mul(2);
    let draw_threshold = adj.draw_movecount.saturating_mul(2);

    let (result, termination) = loop {
        match pos.game_status() {
            GameStatus::Checkmate { winner } => {
                break (
                    color_result(winner, engine_a_is_white),
                    GameTermination::Checkmate,
                );
            }
            GameStatus::Stalemate { winner } => {
                break (
                    color_result(winner, engine_a_is_white),
                    GameTermination::Stalemate,
                );
            }
            GameStatus::Draw(reason) => {
                break (GameResult::Draw, GameTermination::Draw(reason));
            }
            GameStatus::Ongoing => {}
        }

        if uci_moves.len() as u32 >= adj.max_plies {
            break (GameResult::Draw, GameTermination::MaxPlies);
        }

        let stm = pos.side_to_move();
        let active_is_a = match stm {
            Color::White => engine_a_is_white,
            Color::Black => !engine_a_is_white,
        };
        let active_player = if active_is_a {
            &mut *player_a
        } else {
            &mut *player_b
        };

        let (limits, timeout) = match tc {
            TimeControl::Clock { .. } => {
                let rem_w = wtime_ms.max(1) as u64;
                let rem_b = btime_ms.max(1) as u64;
                let rem_active = if stm == Color::White { rem_w } else { rem_b };
                (
                    SearchLimits {
                        wtime_ms: Some(rem_w),
                        btime_ms: Some(rem_b),
                        winc_ms: Some(inc_ms),
                        binc_ms: Some(inc_ms),
                        ..Default::default()
                    },
                    Duration::from_millis(rem_active.saturating_add(CLOCK_GRACE_MS + 25)),
                )
            }
            TimeControl::MoveTime(ms) => (
                SearchLimits {
                    movetime_ms: Some(ms),
                    ..Default::default()
                },
                Duration::from_millis(ms.saturating_add(MOVETIME_TIMEOUT_PAD_MS)),
            ),
            TimeControl::Depth(d) => (
                SearchLimits {
                    max_depth: Some(d),
                    ..Default::default()
                },
                Duration::from_millis(FIXED_SEARCH_TIMEOUT_MS),
            ),
            TimeControl::Nodes(n) => (
                SearchLimits {
                    max_nodes: Some(n),
                    ..Default::default()
                },
                Duration::from_millis(FIXED_SEARCH_TIMEOUT_MS),
            ),
        };

        let resp = active_player.search_move(&pos, opening_fen, &uci_moves, &limits, timeout);

        if let Some(reason) = resp.forfeit {
            let winner = stm.opposite();
            break (
                color_result(winner, engine_a_is_white),
                GameTermination::Forfeit {
                    reason,
                    loser_is_a: active_is_a,
                },
            );
        }

        if let TimeControl::Clock { .. } = tc {
            let rem = if stm == Color::White {
                &mut wtime_ms
            } else {
                &mut btime_ms
            };
            *rem -= resp.elapsed_ms as i64;
            if *rem < -(CLOCK_GRACE_MS as i64) {
                let winner = stm.opposite();
                break (
                    color_result(winner, engine_a_is_white),
                    GameTermination::Forfeit {
                        reason: ForfeitReason::Time,
                        loser_is_a: active_is_a,
                    },
                );
            }
            *rem = (*rem).max(0) + inc_ms as i64;
        }

        let Some(mv_str) = resp.best_move_uci else {
            let winner = stm.opposite();
            break (
                color_result(winner, engine_a_is_white),
                GameTermination::Forfeit {
                    reason: ForfeitReason::Illegal,
                    loser_is_a: active_is_a,
                },
            );
        };

        let Ok(mv) = pos.parse_uci_move(&mv_str) else {
            let winner = stm.opposite();
            break (
                color_result(winner, engine_a_is_white),
                GameTermination::Forfeit {
                    reason: ForfeitReason::Illegal,
                    loser_is_a: active_is_a,
                },
            );
        };

        if record_san {
            if let Ok(san) = format_san(&pos, mv) {
                san_moves.push(san);
            } else {
                san_moves.push(mv.to_uci());
            }
        }
        uci_moves.push(mv.to_uci());
        pos.make_move(mv);

        // Two-sided resign and draw adjudication based on White-signed score.
        if let Some(score_stm) = resp.score_cp {
            let white_score = match stm {
                Color::White => score_stm,
                Color::Black => -score_stm,
            };

            if let Some(resign_cp) = adj.resign_cp {
                if white_score >= resign_cp {
                    resign_white_plies += 1;
                    resign_black_plies = 0;
                } else if white_score <= -resign_cp {
                    resign_black_plies += 1;
                    resign_white_plies = 0;
                } else {
                    resign_white_plies = 0;
                    resign_black_plies = 0;
                }

                if resign_threshold > 0 && pos.game_status() == GameStatus::Ongoing {
                    if resign_white_plies >= resign_threshold {
                        break (
                            color_result(Color::White, engine_a_is_white),
                            GameTermination::ResignAdjudication,
                        );
                    }
                    if resign_black_plies >= resign_threshold {
                        break (
                            color_result(Color::Black, engine_a_is_white),
                            GameTermination::ResignAdjudication,
                        );
                    }
                }
            }

            if let Some(draw_movenumber) = adj.draw_movenumber {
                let quiet_enough = pos.fullmove_number() >= draw_movenumber
                    && pos.halfmove_clock() >= 4
                    && score_stm.abs() < MATE_THRESHOLD
                    && white_score.abs() <= adj.draw_cp;
                if quiet_enough {
                    draw_plies += 1;
                } else {
                    draw_plies = 0;
                }
                if draw_threshold > 0
                    && draw_plies >= draw_threshold
                    && pos.game_status() == GameStatus::Ongoing
                {
                    break (GameResult::Draw, GameTermination::DrawAdjudication);
                }
            }
        } else {
            resign_white_plies = 0;
            resign_black_plies = 0;
            draw_plies = 0;
        }
    };

    Ok(GameRecord {
        pair_idx,
        game_in_pair,
        engine_a_is_white,
        opening_fen: opening_fen.to_string(),
        result,
        termination,
        plies: uci_moves.len() as u32,
        san_moves,
    })
}

/// Formats a single completed game as PGN with Vanguard variant headers and FEN.
pub fn format_pgn_game(
    game: &GameRecord,
    name_a: &str,
    name_b: &str,
) -> String {
    let (white, black) = if game.engine_a_is_white {
        (name_a, name_b)
    } else {
        (name_b, name_a)
    };
    let pgn_result = match (game.result, game.engine_a_is_white) {
        (GameResult::Draw, _) => "1/2-1/2",
        (GameResult::WinA, true) | (GameResult::LossA, false) => "1-0",
        (GameResult::WinA, false) | (GameResult::LossA, true) => "0-1",
    };
    let term = match game.termination {
        GameTermination::Checkmate => "checkmate",
        GameTermination::Stalemate => "stalemate-loss",
        GameTermination::Draw(DrawReason::ThreefoldRepetition) => "threefold repetition",
        GameTermination::Draw(DrawReason::FiftyMoveRule) => "50-move rule",
        GameTermination::Draw(DrawReason::InsufficientMaterial) => "insufficient material",
        GameTermination::ResignAdjudication => "resign adjudication",
        GameTermination::DrawAdjudication => "draw adjudication",
        GameTermination::MaxPlies => "max plies",
        GameTermination::Forfeit {
            reason: ForfeitReason::Time,
            ..
        } => "time forfeit",
        GameTermination::Forfeit {
            reason: ForfeitReason::Illegal,
            ..
        } => "illegal move",
        GameTermination::Forfeit {
            reason: ForfeitReason::Crash,
            ..
        } => "engine crash",
    };

    let mut out = String::new();
    out.push_str(&format!("[Event \"Vanguard SPRT Pair {}\"]\n", game.pair_idx + 1));
    out.push_str(&format!("[Variant \"{VARIANT_NAME}\"]\n"));
    out.push_str(&format!("[Round \"{}.{}\"]\n", game.pair_idx + 1, game.game_in_pair));
    out.push_str(&format!("[White \"{}\"]\n", white.replace('"', "'")));
    out.push_str(&format!("[Black \"{}\"]\n", black.replace('"', "'")));
    out.push_str(&format!("[Result \"{pgn_result}\"]\n"));
    out.push_str("[SetUp \"1\"]\n");
    out.push_str(&format!("[FEN \"{}\"]\n", game.opening_fen));
    out.push_str(&format!("[Termination \"{term}\"]\n\n"));

    let mut col = 0usize;
    for (i, san) in game.san_moves.iter().enumerate() {
        let token = if i % 2 == 0 {
            format!("{}. {san}", i / 2 + 1)
        } else {
            san.clone()
        };
        if col > 0 && col + 1 + token.len() > 80 {
            out.push('\n');
            col = 0;
        } else if col > 0 {
            out.push(' ');
            col += 1;
        }
        out.push_str(&token);
        col += token.len();
    }
    if col > 0 {
        out.push(' ');
    }
    out.push_str(pgn_result);
    out.push_str("\n\n");
    out
}

/// Runs a paired color-reversed match across `config.concurrency` worker threads.
/// Only completed pairs are folded into pentanomial statistics.
pub fn run_match<F>(config: &MatchConfig, mut on_progress: F) -> Result<MatchSummary, String>
where
    F: FnMut(&SprtStats, SprtStatus, Option<f64>, usize),
{
    if config.max_pairs == 0 {
        return Err("max_pairs must be >= 1".to_string());
    }
    if config.concurrency == 0 {
        return Err("concurrency must be >= 1".to_string());
    }
    if let Some(ref sprt) = config.sprt {
        sprt.validate()?;
    }

    let mut pgn_writer = match config.pgn_path {
        Some(ref path) => {
            let file = File::create(path)
                .map_err(|e| format!("failed to create PGN '{}': {e}", path.display()))?;
            Some(BufWriter::new(file))
        }
        None => None,
    };
    let record_san = pgn_writer.is_some();

    let start = Instant::now();
    let next_pair = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let workers = config.concurrency.min(config.max_pairs);

    let mut stats = SprtStats::default();
    let mut status = SprtStatus::Continue;
    let mut last_llr = config.sprt.as_ref().map(|_| 0.0);
    let mut completed_pairs = 0usize;
    let mut worker_err: Option<String> = None;

    thread::scope(|scope| {
        let (tx, rx) = mpsc::channel::<Result<PairRecord, String>>();

        for _ in 0..workers {
            let tx = tx.clone();
            let next_pair = &next_pair;
            let stop = &stop;
            let engine_a_spec = &config.engine_a;
            let engine_b_spec = &config.engine_b;
            let book = &config.book;
            let tc = config.time_control;
            let adj = config.adjudication;
            let max_pairs = config.max_pairs;

            scope.spawn(move || {
                let mut player_a = match Player::from_spec(engine_a_spec) {
                    Ok(p) => p,
                    Err(e) => {
                        stop.store(true, Ordering::SeqCst);
                        let _ = tx.send(Err(e));
                        return;
                    }
                };
                let mut player_b = match Player::from_spec(engine_b_spec) {
                    Ok(p) => p,
                    Err(e) => {
                        stop.store(true, Ordering::SeqCst);
                        let _ = tx.send(Err(e));
                        return;
                    }
                };

                loop {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let pair_idx = next_pair.fetch_add(1, Ordering::SeqCst);
                    if pair_idx >= max_pairs {
                        break;
                    }
                    let opening_fen = book.fen_for_pair(pair_idx);

                    let g1 = match play_game(
                        &mut player_a,
                        &mut player_b,
                        GameSpec {
                            pair_idx,
                            game_in_pair: 1,
                            engine_a_is_white: true,
                            opening_fen,
                            tc,
                            adj,
                            record_san,
                        },
                    ) {
                        Ok(g) => g,
                        Err(e) => {
                            stop.store(true, Ordering::SeqCst);
                            let _ = tx.send(Err(e));
                            return;
                        }
                    };

                    let g2 = match play_game(
                        &mut player_a,
                        &mut player_b,
                        GameSpec {
                            pair_idx,
                            game_in_pair: 2,
                            engine_a_is_white: false,
                            opening_fen,
                            tc,
                            adj,
                            record_san,
                        },
                    ) {
                        Ok(g) => g,
                        Err(e) => {
                            stop.store(true, Ordering::SeqCst);
                            let _ = tx.send(Err(e));
                            return;
                        }
                    };

                    if tx
                        .send(Ok(PairRecord {
                            pair_idx,
                            game1: g1,
                            game2: g2,
                        }))
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        drop(tx);

        for msg in rx {
            match msg {
                Ok(pair) => {
                    stats.record_pair(&pair.game1, &pair.game2);
                    completed_pairs += 1;

                    if let Some(writer) = pgn_writer.as_mut() {
                        let p1 = format_pgn_game(
                            &pair.game1,
                            config.engine_a.name(),
                            config.engine_b.name(),
                        );
                        let p2 = format_pgn_game(
                            &pair.game2,
                            config.engine_a.name(),
                            config.engine_b.name(),
                        );
                        let _ = writer.write_all(p1.as_bytes());
                        let _ = writer.write_all(p2.as_bytes());
                    }

                    if let Some(ref sprt_cfg) = config.sprt {
                        let llr = stats.llr(sprt_cfg);
                        last_llr = Some(llr);
                        if llr >= sprt_cfg.upper_bound() {
                            status = SprtStatus::AcceptH1;
                            stop.store(true, Ordering::SeqCst);
                        } else if llr <= sprt_cfg.lower_bound() {
                            status = SprtStatus::AcceptH0;
                            stop.store(true, Ordering::SeqCst);
                        }
                    }

                    if completed_pairs >= config.max_pairs {
                        stop.store(true, Ordering::SeqCst);
                    }

                    on_progress(&stats, status, last_llr, completed_pairs);
                }
                Err(e) => {
                    stop.store(true, Ordering::SeqCst);
                    if worker_err.is_none() {
                        worker_err = Some(e);
                    }
                }
            }
        }
    });

    if let Some(writer) = pgn_writer.as_mut() {
        writer
            .flush()
            .map_err(|e| format!("failed to flush PGN output: {e}"))?;
    }

    if let Some(err) = worker_err {
        return Err(err);
    }

    Ok(MatchSummary {
        stats,
        status,
        llr: last_llr,
        elapsed: start.elapsed(),
        completed_pairs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erf_accuracy_at_key_points() {
        let cases = [
            (0.0, 0.0),
            (1.0, 0.842_700_79),
            (-1.0, -0.842_700_79),
            (2.0, 0.995_322_27),
            (-2.0, -0.995_322_27),
            (5.0, 0.999_999_999_998),
            (-5.0, -0.999_999_999_998),
        ];
        for (x, expected) in cases {
            let got = erf(x);
            assert!(
                (got - expected).abs() < 1e-6,
                "erf({x}) = {got}, expected {expected}"
            );
        }
    }

    #[test]
    fn sprt_stats_zero_pairs() {
        let stats = SprtStats::default();
        let cfg = SprtConfig::default();
        assert_eq!(stats.llr(&cfg), 0.0);
        assert_eq!(stats.sprt_status(&cfg), SprtStatus::Continue);
        assert_eq!(stats.los(), 0.5);
        assert_eq!(stats.score_ratio(), 0.5);
        assert_eq!(stats.elo(), Some(0.0));
        assert_eq!(stats.elo_error_95(), None);
    }

    #[test]
    fn sprt_llr_accepts_h1_on_strong_positive() {
        let cfg = SprtConfig::default();
        let stats = SprtStats {
            pentanomial: PentanomialCounts {
                counts: [2, 8, 25, 45, 70],
            },
            wins_a: 193,
            losses_a: 20,
            draws: 87,
            ..Default::default()
        };
        let llr = stats.llr(&cfg);
        assert!(llr > cfg.upper_bound(), "expected LLR > upper, got {llr}");
        assert_eq!(stats.sprt_status(&cfg), SprtStatus::AcceptH1);
        assert!(stats.elo().unwrap() > 100.0);
        assert!(stats.los() > 0.99);
        assert!(stats.elo_error_95().unwrap() > 0.0);
    }

    #[test]
    fn sprt_llr_accepts_h0_on_strong_negative() {
        let cfg = SprtConfig::default();
        let stats = SprtStats {
            pentanomial: PentanomialCounts {
                counts: [60, 40, 25, 5, 2],
            },
            wins_a: 15,
            losses_a: 185,
            draws: 64,
            ..Default::default()
        };
        let llr = stats.llr(&cfg);
        assert!(llr < cfg.lower_bound(), "expected LLR < lower, got {llr}");
        assert_eq!(stats.sprt_status(&cfg), SprtStatus::AcceptH0);
        assert!(stats.elo().unwrap() < -100.0);
        assert!(stats.los() < 0.01);
    }

    #[test]
    fn sprt_llr_neutral_50pct_trends_negative_for_0_10() {
        let cfg = SprtConfig {
            elo0: 0.0,
            elo1: 10.0,
            alpha: 0.05,
            beta: 0.05,
        };
        let s_small = SprtStats {
            pentanomial: PentanomialCounts {
                counts: [10, 20, 40, 20, 10],
            },
            ..Default::default()
        };
        let s_large = SprtStats {
            pentanomial: PentanomialCounts {
                counts: [100, 200, 400, 200, 100],
            },
            ..Default::default()
        };
        let l1 = s_small.llr(&cfg);
        let l2 = s_large.llr(&cfg);
        assert!(l1 < 0.0, "expected negative LLR at 50% for (0, 10), got {l1}");
        assert!(l2 < l1, "expected LLR to grow more negative as N grows: {l2} vs {l1}");
    }

    #[test]
    fn sprt_llr_exact_symmetry_and_extreme_counts_finite() {
        let sym_cfg = SprtConfig {
            elo0: -5.0,
            elo1: 5.0,
            alpha: 0.05,
            beta: 0.05,
        };
        let sym_stats = SprtStats {
            pentanomial: PentanomialCounts {
                counts: [20, 30, 50, 30, 20],
            },
            ..Default::default()
        };
        let llr_sym = sym_stats.llr(&sym_cfg);
        assert!(llr_sym.abs() < 1e-9, "expected symmetric LLR 0.0, got {llr_sym}");

        let cfg = SprtConfig::default();
        for extreme in [
            [0, 0, 50, 0, 0],
            [0, 0, 0, 0, 50],
            [50, 0, 0, 0, 0],
            [0, 0, 0, 0, 1000],
            [1000, 0, 0, 0, 0],
        ] {
            let st = SprtStats {
                pentanomial: PentanomialCounts { counts: extreme },
                ..Default::default()
            };
            let llr = st.llr(&cfg);
            assert!(llr.is_finite(), "non-finite LLR for {extreme:?}: {llr}");
            assert!(st.los().is_finite(), "non-finite LOS for {extreme:?}");
        }
    }

    #[test]
    fn time_control_parser_valid_and_invalid() {
        assert_eq!(
            TimeControl::parse_clock("10+0.1").unwrap(),
            TimeControl::Clock {
                base_ms: 10_000,
                inc_ms: 100
            }
        );
        assert_eq!(
            TimeControl::parse_clock("0.5+0.05").unwrap(),
            TimeControl::Clock {
                base_ms: 500,
                inc_ms: 50
            }
        );
        assert_eq!(
            TimeControl::parse_clock("0+0.1").unwrap(),
            TimeControl::Clock {
                base_ms: 0,
                inc_ms: 100
            }
        );
        for bad in ["10", "10+0.1+0.2", "-1+0.1", "1+-0.1", "0+0", "abc+1", "NaN+1", "inf+0"] {
            assert!(TimeControl::parse_clock(bad).is_err(), "expected error for '{bad}'");
        }
    }

    #[test]
    fn opening_generator_is_deterministic_and_ongoing() {
        let a = OpeningBook::generate(12, 6, 42, 200);
        let b = OpeningBook::generate(12, 6, 42, 200);
        assert_eq!(a.len(), 12);
        assert_eq!(a.fens, b.fens);

        let mut unique = HashSet::new();
        for fen in &a.fens {
            let pos = Position::from_fen(fen).expect("generated FEN must be valid");
            assert_eq!(pos.game_status(), GameStatus::Ongoing);
            assert!(unique.insert(pos.hash()), "duplicate opening generated: {fen}");
        }
    }

    #[test]
    fn opening_book_loader_handles_epd_fen_comments_and_errors() {
        let dir = std::env::temp_dir().join(format!("vanguard_sprt_book_{}", std::process::id()));
        let path = dir.join("openings.epd");
        fs::create_dir_all(&dir).unwrap();
        let content = "\
# Comment line

rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1
r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - -
";
        fs::write(&path, content).unwrap();
        let book = OpeningBook::from_file(&path, 123).unwrap();
        assert_eq!(book.len(), 2);

        let bad_path = dir.join("bad.epd");
        fs::write(&bad_path, "invalid fen line\n").unwrap();
        assert!(OpeningBook::from_file(&bad_path, 0).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_uci_score_prefers_exact_over_bounds() {
        let exact = parse_uci_info_score("depth 5 score cp 42 pv d2d3".split_whitespace());
        assert_eq!(exact, Some((42, true)));

        let bound =
            parse_uci_info_score("depth 5 score cp 100 lowerbound pv d2d3".split_whitespace());
        assert_eq!(bound, Some((100, false)));

        let mate_win = parse_uci_info_score("depth 5 score mate 3 pv d2d3".split_whitespace());
        assert_eq!(mate_win, Some((MATE_SCORE - 5, true)));

        let mate_loss = parse_uci_info_score("depth 5 score mate -2 pv d2d3".split_whitespace());
        assert_eq!(mate_loss, Some((-MATE_SCORE + 4, true)));
    }
}
