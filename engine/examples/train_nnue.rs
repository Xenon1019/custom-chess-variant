//! Multi-threaded zero-dependency NNUE v2 pipeline for Vanguard (`768 -> 128x2 -> 8`, SCReLU).
//!
//! Modes:
//!   --init-empty <path>   Write a zero-initialized VGNN v2 file for bootstrapping.
//!   --gen <out.bin>       Generate self-play positions (VGD2 binary format).
//!   --train <in.bin>      Train with multi-threaded mini-batch SCReLU AdamW (repeatable).

use std::env;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use vanguard::nnue::{
    feature_index, output_bucket, NnueNet, HIDDEN_SIZE, INPUT_SIZE, OUTPUT_BUCKETS,
    OUTPUT_INPUT_SIZE, OUT_WEIGHT_MAX, QA, QB, SCALE,
};
use vanguard::variant::STARTPOS_FEN;
use vanguard::{
    evaluate_hce, Color, EvalMode, GameStatus, Piece, Position, SearchLimits, Searcher, Square,
    MATE_THRESHOLD,
};

const DATA_MAGIC: &[u8; 4] = b"VGD2";
const OW_FLOAT_MAX: f32 = 15.5;

const DIVERSE_SEEDS: &[&str] = &[
    "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
    "r2qk2r/pp1n1ppp/2p1pn2/3p4/2PP4/2N2N2/PP2PPPP/R1BKQ2R w - - 0 1",
    "r2qk2r/ppp2ppp/8/8/8/8/PPP2PPP/R2QK2R w - - 0 1",
    "4k3/3n4/4n3/2N5/3N4/8/8/4K3 w - - 0 1",
    "4k3/8/3p1p2/2P1P1p1/3P1P2/8/8/4K3 w - - 0 1",
    "3n4/1PP1P1Pk/8/8/8/8/1p1p1p2/K2N4 w - - 0 1",
    "4r2k/8/8/3n4/4P3/2N5/5P2/4K3 w - - 0 1",
    "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
    "7k/8/3P4/8/8/8/8/K7 w - - 0 1",
    "7k/8/1P6/8/8/8/8/K7 w - - 0 1",
    "7k/8/8/8/8/8/8/K3Q3 w - - 0 1",
    "7k/8/8/8/8/8/8/K3R3 w - - 0 1",
    "7k/8/8/8/8/8/8/K4B2 w - - 0 1",
    "7k/8/8/8/3N4/8/8/K7 w - - 0 1",
    "7k/8/8/3P4/2PNP3/3P4/8/K7 w - - 0 1",
    "7k/8/8/8/8/8/PPP2PPP/K2Q3R w - - 0 1",
    "7k/ppp2ppp/8/8/8/8/8/K2Q3R w - - 0 1",
    "7k/7p/5K1P/8/8/8/8/8 w - - 0 1",
];

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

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

    #[inline]
    fn next_f32_signed(&mut self) -> f32 {
        ((self.next_u64() as f64 / u64::MAX as f64) * 2.0 - 1.0) as f32
    }
}

#[derive(Clone)]
struct PackedSample {
    stm: u8,
    bucket: u8,
    /// `0` = Black win, `1` = Draw, `2` = White win.
    outcome_white: u8,
    /// Search score from side-to-move's perspective in centipawns.
    search_cp: i16,
    num_pieces: u8,
    /// Each entry encodes `(color << 9) | (piece << 6) | sq`.
    pieces: [u16; 32],
}

impl PackedSample {
    fn from_pos(pos: &Position, search_cp: i32) -> Self {
        let mut pieces = [0u16; 32];
        let mut n = 0usize;
        for color in Color::ALL {
            for piece in Piece::ALL {
                for sq in pos.color_piece_occupancy(color, piece) {
                    if n < 32 {
                        pieces[n] = ((color.index() as u16) << 9)
                            | ((piece.index() as u16) << 6)
                            | (sq.raw() as u16);
                        n += 1;
                    }
                }
            }
        }
        Self {
            stm: pos.side_to_move().index() as u8,
            bucket: output_bucket(n as u32) as u8,
            outcome_white: 1,
            search_cp: search_cp.clamp(-2000, 2000) as i16,
            num_pieces: n as u8,
            pieces,
        }
    }

    fn write_to(&self, w: &mut impl Write) -> std::io::Result<()> {
        let hdr = [
            self.stm,
            self.bucket,
            self.outcome_white,
            self.num_pieces,
        ];
        w.write_all(&hdr)?;
        w.write_all(&self.search_cp.to_le_bytes())?;
        let mut buf = [0u8; 64];
        let n = self.num_pieces as usize;
        for i in 0..n {
            let b = self.pieces[i].to_le_bytes();
            buf[i * 2] = b[0];
            buf[i * 2 + 1] = b[1];
        }
        w.write_all(&buf[..n * 2])
    }

    fn read_from(r: &mut impl Read) -> std::io::Result<Self> {
        let mut hdr = [0u8; 6];
        r.read_exact(&mut hdr)?;
        let n = hdr[3] as usize;
        if n > 32 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "sample piece count > 32",
            ));
        }
        let mut pbuf = [0u8; 64];
        r.read_exact(&mut pbuf[..n * 2])?;
        let mut pieces = [0u16; 32];
        for i in 0..n {
            pieces[i] = u16::from_le_bytes([pbuf[i * 2], pbuf[i * 2 + 1]]);
        }
        Ok(Self {
            stm: hdr[0],
            bucket: hdr[1],
            outcome_white: hdr[2],
            search_cp: i16::from_le_bytes([hdr[4], hdr[5]]),
            num_pieces: hdr[3],
            pieces,
        })
    }

    #[inline]
    fn extract_features(
        &self,
        flip_h: bool,
        us_out: &mut [u16; 32],
        them_out: &mut [u16; 32],
    ) -> usize {
        let us = if self.stm == 0 {
            Color::White
        } else {
            Color::Black
        };
        let them = us.opposite();
        let n = self.num_pieces as usize;
        let flip_mask = if flip_h { 7u8 } else { 0u8 };
        for i in 0..n {
            let code = self.pieces[i];
            let pcolor = if (code >> 9) == 0 {
                Color::White
            } else {
                Color::Black
            };
            let piece = Piece::ALL[((code >> 6) & 0x7) as usize];
            let raw_sq = ((code & 0x3F) as u8) ^ flip_mask;
            let sq = Square::from_index(raw_sq).expect("valid square");
            us_out[i] = feature_index(us, pcolor, piece, sq) as u16;
            them_out[i] = feature_index(them, pcolor, piece, sq) as u16;
        }
        n
    }
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn default_threads() -> usize {
    thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

fn default_out_path() -> PathBuf {
    let p1 = Path::new("assets/vanguard.nnue");
    if p1.parent().is_some_and(|d| d.exists()) {
        p1.to_path_buf()
    } else {
        PathBuf::from("engine/assets/vanguard.nnue")
    }
}

// ---------------------------------------------------------------------------
// Mode 1: --gen (multi-threaded self-play data generation)
// ---------------------------------------------------------------------------

struct GenConfig {
    out_path: PathBuf,
    target_samples: usize,
    depth: Option<u32>,
    nodes: Option<u64>,
    subsample: u32,
    eval_mode: EvalMode,
    threads: usize,
    seed: u64,
    open_min: u32,
    open_max: u32,
}

fn run_gen(cfg: &GenConfig) {
    let start = Instant::now();
    let collected = AtomicUsize::new(0);
    let total_games = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel::<Vec<PackedSample>>();

    let mut writer = BufWriter::new(
        File::create(&cfg.out_path)
            .unwrap_or_else(|e| panic!("failed to create {}: {e}", cfg.out_path.display())),
    );
    writer.write_all(DATA_MAGIC).expect("write magic");
    writer.write_all(&0u64.to_le_bytes()).expect("write placeholder count");

    let mut written = 0usize;
    let mut bucket_counts = [0u64; OUTPUT_BUCKETS];

    println!(
        "Generating {} samples (depth={:?}, nodes={:?}, subsample={}, eval={:?}, threads={}, open_plies={}..={}) -> {}",
        cfg.target_samples,
        cfg.depth,
        cfg.nodes,
        cfg.subsample,
        cfg.eval_mode,
        cfg.threads,
        cfg.open_min,
        cfg.open_max,
        cfg.out_path.display()
    );

    thread::scope(|scope| {
        for tid in 0..cfg.threads {
            let tx = tx.clone();
            let collected = &collected;
            let total_games = &total_games;
            scope.spawn(move || {
                let mut rng = Rng::new(cfg.seed ^ ((tid as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)));
                let mut searcher = Searcher::new(8);
                searcher.set_eval_mode(cfg.eval_mode);
                let limits = SearchLimits {
                    max_depth: cfg.depth,
                    max_nodes: cfg.nodes,
                    ..Default::default()
                };

                let mut game_buf: Vec<PackedSample> = Vec::with_capacity(128);
                let mut batch: Vec<PackedSample> = Vec::with_capacity(2048);

                loop {
                    if collected.load(Ordering::Relaxed) >= cfg.target_samples {
                        break;
                    }
                    let gid = total_games.fetch_add(1, Ordering::Relaxed);
                    searcher.clear();
                    game_buf.clear();

                    // 90% organic startpos walks; 10% diverse seed positions.
                    let (mut pos, rand_plies) = if !gid.is_multiple_of(10) {
                        let span = (cfg.open_max.saturating_sub(cfg.open_min) + 1) as usize;
                        let plies = cfg.open_min + rng.next_usize(span) as u32;
                        (Position::startpos(), plies)
                    } else {
                        let fen = DIVERSE_SEEDS[(gid / 10) % DIVERSE_SEEDS.len()];
                        let plies = 1 + rng.next_usize(4) as u32;
                        (Position::from_fen(fen).expect("seed FEN valid"), plies)
                    };

                    for _ in 0..rand_plies {
                        if pos.game_status() != GameStatus::Ongoing {
                            break;
                        }
                        let legal = pos.legal_moves();
                        if legal.is_empty() {
                            break;
                        }
                        let mv = legal[rng.next_usize(legal.len())];
                        pos.make_move(mv);
                    }

                    let mut resign_w = 0u32;
                    let mut resign_b = 0u32;
                    let mut draw_plies = 0u32;
                    let mut quiet_seen = 0u32;
                    let mut adj_outcome: Option<u8> = None;

                    for _ in 0..150 {
                        if pos.game_status() != GameStatus::Ongoing {
                            break;
                        }
                        let us = pos.side_to_move();
                        let in_check = pos.is_in_check(us);
                        let res = searcher.search(&pos, &limits);
                        let Some(mv) = res.best_move else {
                            break;
                        };

                        let white_cp = match us {
                            Color::White => res.score,
                            Color::Black => -res.score,
                        };
                        if white_cp >= 900 {
                            resign_w += 1;
                            resign_b = 0;
                        } else if white_cp <= -900 {
                            resign_b += 1;
                            resign_w = 0;
                        } else {
                            resign_w = 0;
                            resign_b = 0;
                        }
                        if resign_w >= 4 {
                            adj_outcome = Some(2);
                            break;
                        }
                        if resign_b >= 4 {
                            adj_outcome = Some(0);
                            break;
                        }

                        if pos.fullmove_number() >= 40
                            && pos.halfmove_clock() >= 4
                            && res.score.abs() < MATE_THRESHOLD
                            && white_cp.abs() <= 12
                        {
                            draw_plies += 1;
                            if draw_plies >= 8 {
                                adj_outcome = Some(1);
                                break;
                            }
                        } else {
                            draw_plies = 0;
                        }

                        if !in_check
                            && !mv.is_capture()
                            && !mv.is_promotion()
                            && res.score.abs() < MATE_THRESHOLD
                        {
                            let keep = cfg.subsample <= 1
                                || (quiet_seen.wrapping_add(gid as u32))
                                    .is_multiple_of(cfg.subsample);
                            quiet_seen += 1;
                            if keep {
                                game_buf.push(PackedSample::from_pos(&pos, res.score));
                            }
                        }
                        pos.make_move(mv);
                    }

                    let outcome_white = adj_outcome.unwrap_or_else(|| match pos.game_status() {
                        GameStatus::Checkmate { winner } | GameStatus::Stalemate { winner } => {
                            match winner {
                                Color::White => 2,
                                Color::Black => 0,
                            }
                        }
                        GameStatus::Draw(_) | GameStatus::Ongoing => 1,
                    });

                    for mut s in game_buf.drain(..) {
                        s.outcome_white = outcome_white;
                        batch.push(s);
                    }

                    if batch.len() >= 1024 {
                        let n = batch.len();
                        collected.fetch_add(n, Ordering::Relaxed);
                        let chunk = std::mem::replace(&mut batch, Vec::with_capacity(2048));
                        if tx.send(chunk).is_err() {
                            break;
                        }
                    }
                }

                if !batch.is_empty() {
                    collected.fetch_add(batch.len(), Ordering::Relaxed);
                    let _ = tx.send(batch);
                }
            });
        }
        drop(tx);

        for chunk in rx {
            for s in chunk {
                if written >= cfg.target_samples {
                    break;
                }
                s.write_to(&mut writer).expect("write sample");
                bucket_counts[s.bucket as usize] += 1;
                written += 1;
            }
            if written.is_multiple_of(50_000) || written == cfg.target_samples {
                let elapsed = start.elapsed().as_secs_f64();
                let sps = if elapsed > 0.0 {
                    written as f64 / elapsed
                } else {
                    0.0
                };
                println!(
                    "  generated {written}/{} samples ({sps:.0} samples/s, {} games)",
                    cfg.target_samples,
                    total_games.load(Ordering::Relaxed)
                );
            }
        }
    });

    writer.flush().expect("flush dataset");
    drop(writer);

    // Patch final sample count in header.
    let mut f = fs::OpenOptions::new()
        .write(true)
        .open(&cfg.out_path)
        .expect("reopen dataset to patch count");
    use std::io::{Seek, SeekFrom};
    f.seek(SeekFrom::Start(4)).expect("seek count");
    f.write_all(&(written as u64).to_le_bytes())
        .expect("patch count");
    f.flush().expect("flush count");

    let elapsed = start.elapsed().as_secs_f64();
    println!(
        "Done: {written} samples from {} games in {elapsed:.2}s ({:.0} samples/s)",
        total_games.load(Ordering::Relaxed),
        written as f64 / elapsed.max(1e-6)
    );
    println!("Buckets: {bucket_counts:?}");
}

// ---------------------------------------------------------------------------
// Mode 2: --train (multi-threaded mini-batch SCReLU AdamW)
// ---------------------------------------------------------------------------

struct TrainConfig {
    data_paths: Vec<PathBuf>,
    out_path: PathBuf,
    epochs: usize,
    batch_size: usize,
    lr_start: f32,
    lr_end: f32,
    wd: f32,
    wdl_lambda: f32,
    threads: usize,
    seed: u64,
}

fn load_datasets_split(paths: &[PathBuf]) -> (Vec<PackedSample>, Vec<PackedSample>) {
    let mut train = Vec::new();
    let mut val = Vec::new();
    let per_file_val_cap = 25_000usize / paths.len().max(1);
    for path in paths {
        let mut reader = BufReader::new(
            File::open(path).unwrap_or_else(|e| panic!("failed to open {}: {e}", path.display())),
        );
        let mut magic = [0u8; 4];
        reader.read_exact(&mut magic).expect("read magic");
        if &magic != DATA_MAGIC {
            panic!("invalid dataset magic in {}", path.display());
        }
        let mut cbuf = [0u8; 8];
        reader.read_exact(&mut cbuf).expect("read count");
        let count = u64::from_le_bytes(cbuf) as usize;
        let mut file_samples = Vec::with_capacity(count);
        for _ in 0..count {
            file_samples.push(PackedSample::read_from(&mut reader).expect("read sample"));
        }
        // Tail of each file is game-disjoint from the prefix since --gen writes game-by-game.
        let v_n = (count / 20).clamp(500, per_file_val_cap).min(count / 2);
        let split_at = count - v_n;
        val.extend(file_samples.drain(split_at..));
        train.extend(file_samples);
        println!(
            "Loaded {count} samples from {} (train={split_at}, val={v_n})",
            path.display()
        );
    }
    (train, val)
}

struct GradBuf {
    fw: Vec<f32>,
    fb: Vec<f32>,
    ow: Vec<f32>,
    ob: [f32; OUTPUT_BUCKETS],
    loss: f64,
}

impl GradBuf {
    fn new() -> Self {
        Self {
            fw: vec![0.0; INPUT_SIZE * HIDDEN_SIZE],
            fb: vec![0.0; HIDDEN_SIZE],
            ow: vec![0.0; OUTPUT_BUCKETS * OUTPUT_INPUT_SIZE],
            ob: [0.0; OUTPUT_BUCKETS],
            loss: 0.0,
        }
    }

    fn zero(&mut self) {
        self.fw.fill(0.0);
        self.fb.fill(0.0);
        self.ow.fill(0.0);
        self.ob = [0.0; OUTPUT_BUCKETS];
        self.loss = 0.0;
    }
}

#[derive(Copy, Clone)]
struct AdamW {
    lr: f32,
    beta1: f32,
    beta2: f32,
    bc1: f32,
    bc2: f32,
    eps: f32,
    wd: f32,
}

#[inline]
fn adamw_step(param: &mut f32, m: &mut f32, v: &mut f32, grad: f32, cfg: AdamW) {
    *m = cfg.beta1 * *m + (1.0 - cfg.beta1) * grad;
    *v = cfg.beta2 * *v + (1.0 - cfg.beta2) * grad * grad;
    let m_hat = *m / cfg.bc1;
    let v_hat = *v / cfg.bc2;
    *param -= cfg.lr * (m_hat / (v_hat.sqrt() + cfg.eps) + cfg.wd * *param);
}

#[inline]
fn sample_target(s: &PackedSample, wdl_lambda: f32) -> f32 {
    let outcome_white = s.outcome_white as f32 * 0.5;
    let outcome_stm = if s.stm == 0 {
        outcome_white
    } else {
        1.0 - outcome_white
    };
    let search_wdl = sigmoid(s.search_cp as f32 / SCALE as f32);
    wdl_lambda * search_wdl + (1.0 - wdl_lambda) * outcome_stm
}

struct NetWeights<'a> {
    fw: &'a [f32],
    fb: &'a [f32],
    ow: &'a [f32],
    ob: &'a [f32; OUTPUT_BUCKETS],
}

fn eval_batch_grads(
    samples: &[PackedSample],
    indices: &[usize],
    w: NetWeights<'_>,
    inv_b: f32,
    wdl_lambda: f32,
    grad: &mut GradBuf,
) {
    let NetWeights { fw, fb, ow, ob } = w;
    let mut us_feats = [0u16; 32];
    let mut them_feats = [0u16; 32];
    let mut h_us = [0.0f32; HIDDEN_SIZE];
    let mut h_them = [0.0f32; HIDDEN_SIZE];
    let mut a_us = [0.0f32; HIDDEN_SIZE];
    let mut a_them = [0.0f32; HIDDEN_SIZE];

    for &idx in indices {
        let s = &samples[idx];
        let b = s.bucket as usize;
        let ow_base = b * OUTPUT_INPUT_SIZE;
        let target = sample_target(s, wdl_lambda);

        // Exact horizontal-flip augmentation: both original and mirrored (sq ^ 7) views.
        for flip_h in [false, true] {
            let n = s.extract_features(flip_h, &mut us_feats, &mut them_feats);

            h_us.copy_from_slice(fb);
            h_them.copy_from_slice(fb);
            for &fi in &us_feats[..n] {
                let base = fi as usize * HIDDEN_SIZE;
                for j in 0..HIDDEN_SIZE {
                    h_us[j] += fw[base + j];
                }
            }
            for &fi in &them_feats[..n] {
                let base = fi as usize * HIDDEN_SIZE;
                for j in 0..HIDDEN_SIZE {
                    h_them[j] += fw[base + j];
                }
            }

            let mut raw = ob[b];
            for j in 0..HIDDEN_SIZE {
                let cu = h_us[j].clamp(0.0, 1.0);
                let ct = h_them[j].clamp(0.0, 1.0);
                let au = cu * cu;
                let at = ct * ct;
                a_us[j] = au;
                a_them[j] = at;
                raw += au * ow[ow_base + j] + at * ow[ow_base + HIDDEN_SIZE + j];
            }

            let pred = sigmoid(raw);
            let diff = pred - target;
            grad.loss += (diff * diff) as f64;

            let d_raw = 2.0 * diff * pred * (1.0 - pred) * inv_b;
            grad.ob[b] += d_raw;

            for j in 0..HIDDEN_SIZE {
                let ow_u = ow[ow_base + j];
                let ow_t = ow[ow_base + HIDDEN_SIZE + j];
                grad.ow[ow_base + j] += d_raw * a_us[j];
                grad.ow[ow_base + HIDDEN_SIZE + j] += d_raw * a_them[j];

                let u = h_us[j];
                let t = h_them[j];
                let d_u = if u > 0.0 && u < 1.0 {
                    d_raw * ow_u * 2.0 * u
                } else {
                    0.0
                };
                let d_t = if t > 0.0 && t < 1.0 {
                    d_raw * ow_t * 2.0 * t
                } else {
                    0.0
                };

                grad.fb[j] += d_u + d_t;
                if d_u != 0.0 {
                    for &fi in &us_feats[..n] {
                        grad.fw[fi as usize * HIDDEN_SIZE + j] += d_u;
                    }
                }
                if d_t != 0.0 {
                    for &fi in &them_feats[..n] {
                        grad.fw[fi as usize * HIDDEN_SIZE + j] += d_t;
                    }
                }
            }
        }
    }
}

fn eval_float_pos(
    pos: &Position,
    fw: &[f32],
    fb: &[f32],
    ow: &[f32],
    ob: &[f32; OUTPUT_BUCKETS],
) -> i32 {
    let s = PackedSample::from_pos(pos, 0);
    let mut us_feats = [0u16; 32];
    let mut them_feats = [0u16; 32];
    let n = s.extract_features(false, &mut us_feats, &mut them_feats);
    let b = s.bucket as usize;
    let ow_base = b * OUTPUT_INPUT_SIZE;

    let mut h_us = [0.0f32; HIDDEN_SIZE];
    let mut h_them = [0.0f32; HIDDEN_SIZE];
    h_us.copy_from_slice(fb);
    h_them.copy_from_slice(fb);
    for &fi in &us_feats[..n] {
        let base = fi as usize * HIDDEN_SIZE;
        for j in 0..HIDDEN_SIZE {
            h_us[j] += fw[base + j];
        }
    }
    for &fi in &them_feats[..n] {
        let base = fi as usize * HIDDEN_SIZE;
        for j in 0..HIDDEN_SIZE {
            h_them[j] += fw[base + j];
        }
    }
    let mut raw = ob[b];
    for j in 0..HIDDEN_SIZE {
        let cu = h_us[j].clamp(0.0, 1.0);
        let ct = h_them[j].clamp(0.0, 1.0);
        raw += (cu * cu) * ow[ow_base + j] + (ct * ct) * ow[ow_base + HIDDEN_SIZE + j];
    }
    (raw * SCALE as f32).round() as i32
}

fn eval_quantized_sample(net: &NnueNet, s: &PackedSample) -> i32 {
    let mut us_feats = [0u16; 32];
    let mut them_feats = [0u16; 32];
    let n = s.extract_features(false, &mut us_feats, &mut them_feats);
    let b = s.bucket as usize;

    let mut us_acc = net.feat_bias;
    let mut them_acc = net.feat_bias;
    for &fi in &us_feats[..n] {
        let row = &net.feat_weights[fi as usize];
        for j in 0..HIDDEN_SIZE {
            us_acc[j] = us_acc[j].wrapping_add(row[j]);
        }
    }
    for &fi in &them_feats[..n] {
        let row = &net.feat_weights[fi as usize];
        for j in 0..HIDDEN_SIZE {
            them_acc[j] = them_acc[j].wrapping_add(row[j]);
        }
    }
    let mut dot = 0i64;
    let ow = &net.out_weights[b];
    for j in 0..HIDDEN_SIZE {
        let u = us_acc[j].clamp(0, QA) as i64;
        let t = them_acc[j].clamp(0, QA) as i64;
        dot += (u * u) * ow[j] as i64 + (t * t) * ow[HIDDEN_SIZE + j] as i64;
    }
    let qa2 = QA as i64 * QA as i64;
    let total = dot + net.out_bias[b] as i64 * qa2;
    ((total * SCALE as i64) / (qa2 * QB as i64)) as i32
}

fn run_train(cfg: &TrainConfig) {
    let start = Instant::now();
    let mut rng = Rng::new(cfg.seed);

    let (train, val) = load_datasets_split(&cfg.data_paths);
    let train_count = train.len();
    let val_count = val.len();
    if train_count + val_count < 1000 {
        panic!("dataset too small ({} samples)", train_count + val_count);
    }

    println!(
        "Training SCReLU 768->{HIDDEN_SIZE}x2->{OUTPUT_BUCKETS} (horiz-flip aug, game-disjoint val): train={train_count} (x2={} views) val={val_count} epochs={} batch={} lr={}->{} wd={} lambda={} threads={}",
        train_count * 2, cfg.epochs, cfg.batch_size, cfg.lr_start, cfg.lr_end, cfg.wd, cfg.wdl_lambda, cfg.threads
    );

    let n_fw = INPUT_SIZE * HIDDEN_SIZE;
    let n_fb = HIDDEN_SIZE;
    let n_ow = OUTPUT_BUCKETS * OUTPUT_INPUT_SIZE;

    let mut fw = vec![0.0f32; n_fw];
    let mut fb = vec![0.0f32; n_fb];
    let mut ow = vec![0.0f32; n_ow];
    let mut ob = [0.0f32; OUTPUT_BUCKETS];

    let fw_scale = (2.0 / 32.0f32).sqrt() * 0.2;
    for w in &mut fw {
        *w = rng.next_f32_signed() * fw_scale;
    }
    let ow_scale = (1.0 / OUTPUT_INPUT_SIZE as f32).sqrt();
    for w in &mut ow {
        *w = rng.next_f32_signed() * ow_scale;
    }

    let mut best_val_mse = f64::INFINITY;
    let mut best_epoch = 0usize;
    let mut best_fw = fw.clone();
    let mut best_fb = fb.clone();
    let mut best_ow = ow.clone();
    let mut best_ob = ob;

    let mut m_fw = vec![0.0f32; n_fw];
    let mut v_fw = vec![0.0f32; n_fw];
    let mut m_fb = vec![0.0f32; n_fb];
    let mut v_fb = vec![0.0f32; n_fb];
    let mut m_ow = vec![0.0f32; n_ow];
    let mut v_ow = vec![0.0f32; n_ow];
    let mut m_ob = [0.0f32; OUTPUT_BUCKETS];
    let mut v_ob = [0.0f32; OUTPUT_BUCKETS];

    let mut g_total = GradBuf::new();
    let mut order: Vec<usize> = (0..train.len()).collect();
    let mut step = 0u64;
    let n_threads = cfg.threads.max(1);

    for epoch in 1..=cfg.epochs {
        for i in (1..order.len()).rev() {
            let j = rng.next_usize(i + 1);
            order.swap(i, j);
        }

        // Cosine LR schedule.
        let t = (epoch - 1) as f32 / cfg.epochs.saturating_sub(1).max(1) as f32;
        let cos_t = 0.5 * (1.0 + (std::f32::consts::PI * t).cos());
        let lr = cfg.lr_end + (cfg.lr_start - cfg.lr_end) * cos_t;

        let mut train_loss = 0.0f64;

        for chunk in order.chunks(cfg.batch_size) {
            let inv_b = 1.0 / (2 * chunk.len()) as f32;
            g_total.zero();

            if n_threads == 1 || chunk.len() < 256 {
                eval_batch_grads(
                    &train,
                    chunk,
                    NetWeights {
                        fw: &fw,
                        fb: &fb,
                        ow: &ow,
                        ob: &ob,
                    },
                    inv_b,
                    cfg.wdl_lambda,
                    &mut g_total,
                );
            } else {
                let per_t = chunk.len().div_ceil(n_threads);
                let train_r = &train;
                let partials: Vec<GradBuf> = thread::scope(|scope| {
                    let mut handles = Vec::with_capacity(n_threads);
                    for sub in chunk.chunks(per_t) {
                        let fw_r = &fw;
                        let fb_r = &fb;
                        let ow_r = &ow;
                        let ob_r = &ob;
                        let lam = cfg.wdl_lambda;
                        handles.push(scope.spawn(move || {
                            let mut local = GradBuf::new();
                            eval_batch_grads(
                                train_r,
                                sub,
                                NetWeights {
                                    fw: fw_r,
                                    fb: fb_r,
                                    ow: ow_r,
                                    ob: ob_r,
                                },
                                inv_b,
                                lam,
                                &mut local,
                            );
                            local
                        }));
                    }
                    handles.into_iter().map(|h| h.join().unwrap()).collect()
                });

                for p in partials {
                    g_total.loss += p.loss;
                    for i in 0..n_fw {
                        g_total.fw[i] += p.fw[i];
                    }
                    for i in 0..n_fb {
                        g_total.fb[i] += p.fb[i];
                    }
                    for i in 0..n_ow {
                        g_total.ow[i] += p.ow[i];
                    }
                    for b in 0..OUTPUT_BUCKETS {
                        g_total.ob[b] += p.ob[b];
                    }
                }
            }

            train_loss += g_total.loss;
            step += 1;
            let opt = AdamW {
                lr,
                beta1: 0.9,
                beta2: 0.999,
                bc1: 1.0 - 0.9f32.powi(step as i32),
                bc2: 1.0 - 0.999f32.powi(step as i32),
                eps: 1e-8,
                wd: cfg.wd,
            };

            for i in 0..n_fw {
                if g_total.fw[i] != 0.0 || m_fw[i] != 0.0 {
                    adamw_step(&mut fw[i], &mut m_fw[i], &mut v_fw[i], g_total.fw[i], opt);
                }
            }
            for i in 0..n_fb {
                adamw_step(&mut fb[i], &mut m_fb[i], &mut v_fb[i], g_total.fb[i], opt);
            }
            for i in 0..n_ow {
                adamw_step(&mut ow[i], &mut m_ow[i], &mut v_ow[i], g_total.ow[i], opt);
                ow[i] = ow[i].clamp(-OW_FLOAT_MAX, OW_FLOAT_MAX);
            }
            for b in 0..OUTPUT_BUCKETS {
                adamw_step(&mut ob[b], &mut m_ob[b], &mut v_ob[b], g_total.ob[b], opt);
            }
        }

        // Evaluate game-disjoint validation MSE every epoch and checkpoint best weights.
        let mut val_loss = 0.0f64;
        let mut us_feats = [0u16; 32];
        let mut them_feats = [0u16; 32];
        let mut h_us = [0.0f32; HIDDEN_SIZE];
        let mut h_them = [0.0f32; HIDDEN_SIZE];

        for s in &val {
            let n = s.extract_features(false, &mut us_feats, &mut them_feats);
            let b = s.bucket as usize;
            let ow_base = b * OUTPUT_INPUT_SIZE;
            h_us.copy_from_slice(&fb);
            h_them.copy_from_slice(&fb);
            for &fi in &us_feats[..n] {
                let base = fi as usize * HIDDEN_SIZE;
                for j in 0..HIDDEN_SIZE {
                    h_us[j] += fw[base + j];
                }
            }
            for &fi in &them_feats[..n] {
                let base = fi as usize * HIDDEN_SIZE;
                for j in 0..HIDDEN_SIZE {
                    h_them[j] += fw[base + j];
                }
            }
            let mut raw = ob[b];
            for j in 0..HIDDEN_SIZE {
                let cu = h_us[j].clamp(0.0, 1.0);
                let ct = h_them[j].clamp(0.0, 1.0);
                raw += (cu * cu) * ow[ow_base + j] + (ct * ct) * ow[ow_base + HIDDEN_SIZE + j];
            }
            let diff = sigmoid(raw) - sample_target(s, cfg.wdl_lambda);
            val_loss += (diff * diff) as f64;
        }
        let val_mse = val_loss / val.len() as f64;
        let improved = val_mse < best_val_mse;
        if improved {
            best_val_mse = val_mse;
            best_epoch = epoch;
            best_fw.copy_from_slice(&fw);
            best_fb.copy_from_slice(&fb);
            best_ow.copy_from_slice(&ow);
            best_ob = ob;
        }

        if epoch == 1 || epoch.is_multiple_of(5) || epoch == cfg.epochs || improved {
            println!(
                "Epoch {epoch:2}/{:<2} | lr={lr:.5} | train_mse={:.6} | val_mse={:.6}{}",
                cfg.epochs,
                train_loss / (train.len() * 2) as f64,
                val_mse,
                if improved { " *" } else { "" }
            );
        }
    }

    println!(
        "Restoring best validation checkpoint from epoch {best_epoch} (val_mse={best_val_mse:.6})"
    );
    let fw = best_fw;
    let fb = best_fb;
    let ow = best_ow;
    let ob = best_ob;

    // Quantize to VGNN v2 i16 format.
    let mut net = NnueNet::zeroed();
    for fi in 0..INPUT_SIZE {
        for j in 0..HIDDEN_SIZE {
            let q = (fw[fi * HIDDEN_SIZE + j] * QA as f32).round();
            net.feat_weights[fi][j] = q.clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        }
    }
    for j in 0..HIDDEN_SIZE {
        let q = (fb[j] * QA as f32).round();
        net.feat_bias[j] = q.clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    }
    for b in 0..OUTPUT_BUCKETS {
        for j in 0..OUTPUT_INPUT_SIZE {
            let q = (ow[b * OUTPUT_INPUT_SIZE + j] * QB as f32).round();
            net.out_weights[b][j] =
                q.clamp(-(OUT_WEIGHT_MAX as f32), OUT_WEIGHT_MAX as f32) as i16;
        }
        let qb = (ob[b] * QB as f32).round();
        net.out_bias[b] = qb.clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    }

    // Validate float-vs-quantized MAE and quantized-vs-search MAE.
    let mut fq_mae = 0.0f64;
    let mut label_mae = 0.0f64;
    let mut us_feats = [0u16; 32];
    let mut them_feats = [0u16; 32];
    let mut h_us = [0.0f32; HIDDEN_SIZE];
    let mut h_them = [0.0f32; HIDDEN_SIZE];

    for s in &val {
        let n = s.extract_features(false, &mut us_feats, &mut them_feats);
        let b = s.bucket as usize;
        let ow_base = b * OUTPUT_INPUT_SIZE;
        h_us.copy_from_slice(&fb);
        h_them.copy_from_slice(&fb);
        for &fi in &us_feats[..n] {
            let base = fi as usize * HIDDEN_SIZE;
            for j in 0..HIDDEN_SIZE {
                h_us[j] += fw[base + j];
            }
        }
        for &fi in &them_feats[..n] {
            let base = fi as usize * HIDDEN_SIZE;
            for j in 0..HIDDEN_SIZE {
                h_them[j] += fw[base + j];
            }
        }
        let mut raw = ob[b];
        for j in 0..HIDDEN_SIZE {
            let cu = h_us[j].clamp(0.0, 1.0);
            let ct = h_them[j].clamp(0.0, 1.0);
            raw += (cu * cu) * ow[ow_base + j] + (ct * ct) * ow[ow_base + HIDDEN_SIZE + j];
        }
        let float_cp = (raw * SCALE as f32).round() as i32;
        let quant_cp = eval_quantized_sample(&net, s);
        fq_mae += (quant_cp - float_cp).abs() as f64;
        label_mae += (quant_cp - s.search_cp as i32).abs() as f64;
    }

    println!(
        "Float vs Quantized MAE: {:.2} cp | Unseen-game Quantized vs search_cp MAE: {:.1} cp",
        fq_mae / val.len() as f64,
        label_mae / val.len() as f64
    );

    // Expanded sanity table: symmetry, opening material-drop deltas, and endgame ladder.
    let sp_w = Position::from_fen(STARTPOS_FEN).unwrap();
    let sp_q = eval_quantized_sample(&net, &PackedSample::from_pos(&sp_w, 0));
    let sp_f = eval_float_pos(&sp_w, &fw, &fb, &ow, &ob);
    let sp_h = evaluate_hce(&sp_w);
    println!("  Sanity startpos w : quant={sp_q:>5} float={sp_f:>5} hce={sp_h:>5}");
    for (name, fen, show_delta) in [
        ("startpos b", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR b - - 0 1", false),
        ("-d2P", "rnbqkbnr/pppppppp/8/8/8/8/PPP1PPPP/RNBKQBNR w - - 0 1", true),
        ("-Nb1", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/R1BKQBNR w - - 0 1", true),
        ("-Bc1", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RN1KQBNR w - - 0 1", true),
        ("-Ra1", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/1NBKQBNR w - - 0 1", true),
        ("-Qe1", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBK1BNR w - - 0 1", true),
        ("K vs K", "7k/8/8/8/8/8/8/K7 w - - 0 1", false),
        ("K+P vs K", "7k/8/8/8/8/4P3/8/K7 w - - 0 1", false),
        ("K+N vs K", "7k/8/8/8/3N4/8/8/K7 w - - 0 1", false),
        ("K+B vs K", "7k/8/8/8/8/8/8/K4B2 w - - 0 1", false),
        ("K+R vs K", "7k/8/8/8/8/8/8/K3R3 w - - 0 1", false),
        ("K+Q vs K", "7k/8/8/8/8/8/8/K3Q3 w - - 0 1", false),
    ] {
        let pos = Position::from_fen(fen).unwrap();
        let s = PackedSample::from_pos(&pos, 0);
        let q = eval_quantized_sample(&net, &s);
        let f = eval_float_pos(&pos, &fw, &fb, &ow, &ob);
        let h = evaluate_hce(&pos);
        if show_delta {
            println!(
                "  Sanity {:<10} : quant={q:>5} float={f:>5} hce={h:>5}  (delta_q={:+5}, delta_h={:+5})",
                name,
                q - sp_q,
                h - sp_h
            );
        } else {
            println!("  Sanity {:<10} : quant={q:>5} float={f:>5} hce={h:>5}", name);
        }
    }

    let bytes = net.to_bytes();
    fs::write(&cfg.out_path, &bytes)
        .unwrap_or_else(|e| panic!("failed to write {}: {e}", cfg.out_path.display()));
    let _reloaded = NnueNet::from_bytes(&bytes).expect("reload quantized VGNN v2");
    println!(
        "Exported {} ({} bytes) in {:.2}s",
        cfg.out_path.display(),
        bytes.len(),
        start.elapsed().as_secs_f64()
    );
}

// ---------------------------------------------------------------------------
// CLI parsing
// ---------------------------------------------------------------------------

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "\
Vanguard NNUE v2 Pipeline (768 -> {HIDDEN_SIZE}x2 -> {OUTPUT_BUCKETS}, SCReLU)

Usage:
  train_nnue --init-empty <path>
  train_nnue --gen <out.bin> [--samples N] [--depth D | --nodes N] [--subsample K] [--eval hce|nnue] [--threads T] [--seed S] [--open-min A] [--open-max B]
  train_nnue --train <in.bin> [--train <in2.bin> ...] [--out path] [--epochs E] [--batch-size B] [--lr F] [--lr-end F] [--wd F] [--wdl-lambda F] [--threads T] [--seed S]"
        );
        return;
    }

    let mut init_empty: Option<PathBuf> = None;
    let mut gen_out: Option<PathBuf> = None;
    let mut train_ins: Vec<PathBuf> = Vec::new();
    let mut out_path = default_out_path();
    let mut target_samples = 400_000usize;
    let mut depth: Option<u32> = None;
    let mut nodes: Option<u64> = None;
    let mut subsample = 1u32;
    let mut eval_mode = EvalMode::Hce;
    let mut threads = default_threads();
    let mut seed = 0x5641_4E47_5541_5244u64;
    let mut open_min = 6u32;
    let mut open_max = 10u32;
    let mut epochs = 30usize;
    let mut batch_size = 8192usize;
    let mut lr_start = 0.005f32;
    let mut lr_end = 0.0002f32;
    let mut wd = 1e-4f32;
    let mut wdl_lambda = 0.95f32;

    let mut i = 0usize;
    while i < args.len() {
        let flag = args[i].as_str();
        let next = |idx: &mut usize| -> String {
            *idx += 1;
            args.get(*idx).cloned().unwrap_or_else(|| {
                eprintln!("missing value for {flag}");
                process::exit(2);
            })
        };
        match flag {
            "--init-empty" => init_empty = Some(PathBuf::from(next(&mut i))),
            "--gen" => gen_out = Some(PathBuf::from(next(&mut i))),
            "--train" => train_ins.push(PathBuf::from(next(&mut i))),
            "--out" => out_path = PathBuf::from(next(&mut i)),
            "--samples" => target_samples = next(&mut i).parse().expect("valid --samples"),
            "--depth" => depth = Some(next(&mut i).parse().expect("valid --depth")),
            "--nodes" => nodes = Some(next(&mut i).parse().expect("valid --nodes")),
            "--subsample" => subsample = next(&mut i).parse::<u32>().expect("valid --subsample").max(1),
            "--eval" => match next(&mut i).to_ascii_lowercase().as_str() {
                "hce" => eval_mode = EvalMode::Hce,
                "nnue" => eval_mode = EvalMode::Nnue,
                other => {
                    eprintln!("invalid --eval '{other}' (expected hce|nnue)");
                    process::exit(2);
                }
            },
            "--threads" => threads = next(&mut i).parse::<usize>().expect("valid --threads").max(1),
            "--seed" => seed = next(&mut i).parse().expect("valid --seed"),
            "--open-min" => open_min = next(&mut i).parse().expect("valid --open-min"),
            "--open-max" => open_max = next(&mut i).parse().expect("valid --open-max"),
            "--epochs" => epochs = next(&mut i).parse().expect("valid --epochs"),
            "--batch-size" => batch_size = next(&mut i).parse().expect("valid --batch-size"),
            "--lr" => lr_start = next(&mut i).parse().expect("valid --lr"),
            "--lr-end" => lr_end = next(&mut i).parse().expect("valid --lr-end"),
            "--wd" => wd = next(&mut i).parse().expect("valid --wd"),
            "--wdl-lambda" => wdl_lambda = next(&mut i).parse().expect("valid --wdl-lambda"),
            other => {
                eprintln!("unknown argument: {other}");
                process::exit(2);
            }
        }
        i += 1;
    }

    if let Some(path) = init_empty {
        let bytes = NnueNet::zeroed().to_bytes();
        fs::write(&path, &bytes).expect("write empty VGNN v2");
        println!("Initialized empty VGNN v2 at {} ({} bytes)", path.display(), bytes.len());
        return;
    }

    if let Some(out) = gen_out {
        let use_depth = if depth.is_none() && nodes.is_none() {
            Some(4)
        } else {
            depth
        };
        run_gen(&GenConfig {
            out_path: out,
            target_samples,
            depth: use_depth,
            nodes,
            subsample,
            eval_mode,
            threads,
            seed,
            open_min,
            open_max: open_max.max(open_min),
        });
        return;
    }

    if !train_ins.is_empty() {
        run_train(&TrainConfig {
            data_paths: train_ins,
            out_path,
            epochs,
            batch_size,
            lr_start,
            lr_end,
            wd,
            wdl_lambda,
            threads,
            seed,
        });
        return;
    }

    eprintln!("error: specify --init-empty, --gen, or --train");
    process::exit(2);
}
