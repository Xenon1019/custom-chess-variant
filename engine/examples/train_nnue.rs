//! Pure-Rust trainer for Vanguard's quantized incremental NNUE (`768 -> 64x2 -> 1`, CReLU).
//! Generates self-play positions labeled with HCE search + game outcome, trains with mini-batch
//! Adam in WDL sigmoid space, and exports `assets/vanguard.nnue`.

use std::fs;
use std::path::Path;
use std::time::Instant;

use vanguard::nnue::{
    feature_index, NnueNet, HIDDEN_SIZE, INPUT_SIZE, OUTPUT_INPUT_SIZE, QA, QB, SCALE,
};
use vanguard::variant::STARTPOS_FEN;
use vanguard::{
    evaluate_hce, Color, EvalMode, GameStatus, Piece, Position, SearchLimits, Searcher,
    MATE_THRESHOLD,
};

const SEED_FENS: &[&str] = &[
    STARTPOS_FEN,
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
];

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }

    fn next_f32_signed(&mut self) -> f32 {
        ((self.next_u64() as f64 / u64::MAX as f64) * 2.0 - 1.0) as f32
    }
}

#[derive(Clone)]
struct Sample {
    us_feats: Vec<u16>,
    them_feats: Vec<u16>,
    hce_cp: i32,
    target_wdl: f32,
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn extract_features(pos: &Position) -> (Vec<u16>, Vec<u16>) {
    let us = pos.side_to_move();
    let them = us.opposite();
    let mut us_feats = Vec::with_capacity(32);
    let mut them_feats = Vec::with_capacity(32);
    for color in Color::ALL {
        for piece in Piece::ALL {
            for sq in pos.color_piece_occupancy(color, piece) {
                us_feats.push(feature_index(us, color, piece, sq) as u16);
                them_feats.push(feature_index(them, color, piece, sq) as u16);
            }
        }
    }
    (us_feats, them_feats)
}

fn generate_dataset(target_samples: usize, rng: &mut Rng) -> Vec<Sample> {
    let mut searcher = Searcher::new(16);
    searcher.set_eval_mode(EvalMode::Hce);
    let limits = SearchLimits {
        max_depth: Some(2),
        ..Default::default()
    };

    let mut samples = Vec::with_capacity(target_samples);
    let mut games = 0usize;

    // 1. Always include seed positions.
    for fen in SEED_FENS {
        let pos = Position::from_fen(fen).expect("seed FEN valid");
        let hce_cp = evaluate_hce(&pos).clamp(-1500, 1500);
        let (us_feats, them_feats) = extract_features(&pos);
        samples.push(Sample {
            us_feats,
            them_feats,
            hce_cp,
            target_wdl: sigmoid(hce_cp as f32 / SCALE as f32),
        });
    }

    // 2. Generate self-play games with random opening walks.
    while samples.len() < target_samples {
        let seed_fen = SEED_FENS[games % SEED_FENS.len()];
        let mut pos = Position::from_fen(seed_fen).expect("seed FEN valid");
        games += 1;

        let random_plies = if games.is_multiple_of(5) {
            0
        } else {
            1 + rng.next_usize(6)
        };
        for _ in 0..random_plies {
            if pos.game_status() != GameStatus::Ongoing {
                break;
            }
            let legal = pos.legal_moves();
            let mv = legal[rng.next_usize(legal.len())];
            pos.make_move(mv);
        }

        struct PendingSample {
            us_feats: Vec<u16>,
            them_feats: Vec<u16>,
            stm: Color,
            hce_cp: i32,
            search_cp: i32,
        }
        let mut game_buf: Vec<PendingSample> = Vec::new();
        for _ in 0..110 {
            let status = pos.game_status();
            if status != GameStatus::Ongoing {
                break;
            }
            let us = pos.side_to_move();
            let in_check = pos.is_in_check(us);
            let res = searcher.search(&pos, &limits);
            let Some(mv) = res.best_move else {
                break;
            };

            if !in_check
                && !mv.is_capture()
                && !mv.is_promotion()
                && res.score.abs() < MATE_THRESHOLD
            {
                let hce_cp = evaluate_hce(&pos).clamp(-1500, 1500);
                let search_cp = res.score.clamp(-1500, 1500);
                let (us_feats, them_feats) = extract_features(&pos);
                game_buf.push(PendingSample {
                    us_feats,
                    them_feats,
                    stm: us,
                    hce_cp,
                    search_cp,
                });
            }
            pos.make_move(mv);
        }

        let white_outcome = match pos.game_status() {
            GameStatus::Checkmate { winner } | GameStatus::Stalemate { winner } => match winner {
                Color::White => 1.0f32,
                Color::Black => 0.0f32,
            },
            GameStatus::Draw(_) | GameStatus::Ongoing => 0.5f32,
        };

        for ps in game_buf {
            let pov_outcome = match ps.stm {
                Color::White => white_outcome,
                Color::Black => 1.0 - white_outcome,
            };
            let target_wdl =
                0.8 * sigmoid(ps.search_cp as f32 / SCALE as f32) + 0.2 * pov_outcome;
            samples.push(Sample {
                us_feats: ps.us_feats,
                them_feats: ps.them_feats,
                hce_cp: ps.hce_cp,
                target_wdl,
            });
            if samples.len() >= target_samples {
                break;
            }
        }
    }

    // Fisher-Yates shuffle.
    for i in (1..samples.len()).rev() {
        let j = rng.next_usize(i + 1);
        samples.swap(i, j);
    }

    println!(
        "Generated {} samples from {} games",
        samples.len(),
        games
    );
    samples
}

#[derive(Copy, Clone)]
struct AdamCfg {
    lr: f32,
    beta1: f32,
    beta2: f32,
    bc1: f32,
    bc2: f32,
    eps: f32,
}

fn adam_step(param: &mut f32, m: &mut f32, v: &mut f32, grad: f32, cfg: AdamCfg) {
    *m = cfg.beta1 * *m + (1.0 - cfg.beta1) * grad;
    *v = cfg.beta2 * *v + (1.0 - cfg.beta2) * grad * grad;
    let m_hat = *m / cfg.bc1;
    let v_hat = *v / cfg.bc2;
    *param -= cfg.lr * m_hat / (v_hat.sqrt() + cfg.eps);
}

fn main() {
    let start = Instant::now();
    let mut rng = Rng(0x5641_4E47_5541_5244);

    let target_samples = 45_000usize;
    let samples = generate_dataset(target_samples, &mut rng);

    let val_count = (samples.len() / 20).max(500);
    let train_count = samples.len() - val_count;
    let (train, val) = samples.split_at(train_count);

    let n_fw = INPUT_SIZE * HIDDEN_SIZE;
    let n_fb = HIDDEN_SIZE;
    let n_ow = OUTPUT_INPUT_SIZE;

    let mut fw = vec![0.0f32; n_fw];
    let mut fb = vec![0.0f32; n_fb];
    let mut ow = vec![0.0f32; n_ow];
    let mut ob = 0.0f32;

    let fw_scale = (2.0 / 32.0f32).sqrt() * 0.25;
    for w in &mut fw {
        *w = rng.next_f32_signed() * fw_scale;
    }
    let ow_scale = (1.0 / OUTPUT_INPUT_SIZE as f32).sqrt();
    for w in &mut ow {
        *w = rng.next_f32_signed() * ow_scale;
    }

    let mut m_fw = vec![0.0f32; n_fw];
    let mut v_fw = vec![0.0f32; n_fw];
    let mut m_fb = vec![0.0f32; n_fb];
    let mut v_fb = vec![0.0f32; n_fb];
    let mut m_ow = vec![0.0f32; n_ow];
    let mut v_ow = vec![0.0f32; n_ow];
    let mut m_ob = 0.0f32;
    let mut v_ob = 0.0f32;

    let mut g_fw = vec![0.0f32; n_fw];
    let mut g_fb = vec![0.0f32; n_fb];
    let mut g_ow = vec![0.0f32; n_ow];
    let mut g_ob: f32;

    let epochs = 24usize;
    let batch_size = 256usize;
    let lr_start = 0.008f32;
    let lr_end = 0.001f32;
    let beta1 = 0.9f32;
    let beta2 = 0.999f32;
    let eps = 1e-8f32;

    let mut step = 0u64;
    let mut order: Vec<usize> = (0..train.len()).collect();

    let mut h_us = [0.0f32; HIDDEN_SIZE];
    let mut h_them = [0.0f32; HIDDEN_SIZE];

    for epoch in 1..=epochs {
        for i in (1..order.len()).rev() {
            let j = rng.next_usize(i + 1);
            order.swap(i, j);
        }

        let t = (epoch - 1) as f32 / (epochs - 1).max(1) as f32;
        let lr = lr_start * (1.0 - t) + lr_end * t;
        let mut train_loss = 0.0f64;

        for chunk in order.chunks(batch_size) {
            g_fw.fill(0.0);
            g_fb.fill(0.0);
            g_ow.fill(0.0);
            g_ob = 0.0;

            let inv_b = 1.0 / chunk.len() as f32;
            for &idx in chunk {
                let s = &train[idx];
                h_us.copy_from_slice(&fb);
                h_them.copy_from_slice(&fb);

                for &fi in &s.us_feats {
                    let base = fi as usize * HIDDEN_SIZE;
                    for j in 0..HIDDEN_SIZE {
                        h_us[j] += fw[base + j];
                    }
                }
                for &fi in &s.them_feats {
                    let base = fi as usize * HIDDEN_SIZE;
                    for j in 0..HIDDEN_SIZE {
                        h_them[j] += fw[base + j];
                    }
                }

                let mut raw = ob;
                for j in 0..HIDDEN_SIZE {
                    let a_u = h_us[j].clamp(0.0, 1.0);
                    let a_t = h_them[j].clamp(0.0, 1.0);
                    raw += a_u * ow[j] + a_t * ow[HIDDEN_SIZE + j];
                }

                let pred = sigmoid(raw);
                let diff = pred - s.target_wdl;
                train_loss += (diff * diff) as f64;
                let d_raw = 2.0 * diff * pred * (1.0 - pred) * inv_b;

                g_ob += d_raw;
                for j in 0..HIDDEN_SIZE {
                    let u = h_us[j];
                    let t_val = h_them[j];
                    let a_u = u.clamp(0.0, 1.0);
                    let a_t = t_val.clamp(0.0, 1.0);
                    g_ow[j] += d_raw * a_u;
                    g_ow[HIDDEN_SIZE + j] += d_raw * a_t;

                    let d_u = if u > 0.0 && u < 1.0 {
                        d_raw * ow[j]
                    } else {
                        0.0
                    };
                    let d_t = if t_val > 0.0 && t_val < 1.0 {
                        d_raw * ow[HIDDEN_SIZE + j]
                    } else {
                        0.0
                    };
                    g_fb[j] += d_u + d_t;

                    if d_u != 0.0 {
                        for &fi in &s.us_feats {
                            g_fw[fi as usize * HIDDEN_SIZE + j] += d_u;
                        }
                    }
                    if d_t != 0.0 {
                        for &fi in &s.them_feats {
                            g_fw[fi as usize * HIDDEN_SIZE + j] += d_t;
                        }
                    }
                }
            }

            step += 1;
            let cfg = AdamCfg {
                lr,
                beta1,
                beta2,
                bc1: 1.0 - beta1.powi(step as i32),
                bc2: 1.0 - beta2.powi(step as i32),
                eps,
            };

            for i in 0..n_fw {
                if g_fw[i] != 0.0 || m_fw[i] != 0.0 {
                    adam_step(&mut fw[i], &mut m_fw[i], &mut v_fw[i], g_fw[i], cfg);
                }
            }
            for i in 0..n_fb {
                adam_step(&mut fb[i], &mut m_fb[i], &mut v_fb[i], g_fb[i], cfg);
            }
            for i in 0..n_ow {
                adam_step(&mut ow[i], &mut m_ow[i], &mut v_ow[i], g_ow[i], cfg);
            }
            adam_step(&mut ob, &mut m_ob, &mut v_ob, g_ob, cfg);
        }

        let mut val_loss = 0.0f64;
        for s in val {
            h_us.copy_from_slice(&fb);
            h_them.copy_from_slice(&fb);
            for &fi in &s.us_feats {
                let base = fi as usize * HIDDEN_SIZE;
                for j in 0..HIDDEN_SIZE {
                    h_us[j] += fw[base + j];
                }
            }
            for &fi in &s.them_feats {
                let base = fi as usize * HIDDEN_SIZE;
                for j in 0..HIDDEN_SIZE {
                    h_them[j] += fw[base + j];
                }
            }
            let mut raw = ob;
            for j in 0..HIDDEN_SIZE {
                raw += h_us[j].clamp(0.0, 1.0) * ow[j]
                    + h_them[j].clamp(0.0, 1.0) * ow[HIDDEN_SIZE + j];
            }
            let diff = sigmoid(raw) - s.target_wdl;
            val_loss += (diff * diff) as f64;
        }

        if epoch == 1 || epoch.is_multiple_of(4) || epoch == epochs {
            println!(
                "Epoch {epoch:2}/{epochs} | lr={lr:.5} | train_mse={:.6} | val_mse={:.6}",
                train_loss / train.len() as f64,
                val_loss / val.len() as f64
            );
        }
    }

    // Quantize to i16 (QA=128, QB=64, SCALE=400).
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
    for j in 0..OUTPUT_INPUT_SIZE {
        let q = (ow[j] * QB as f32).round();
        net.out_weights[j] = q.clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    }
    net.out_bias = (ob * (QA as i32 * QB as i32) as f32)
        .round()
        .clamp(i16::MIN as f32, i16::MAX as f32) as i16;

    // Measure quantized NNUE vs HCE MAE on validation split.
    let mut mae_cp = 0.0f64;
    for s in val {
        let mut w_acc = net.feat_bias;
        let mut b_acc = net.feat_bias;
        for &fi in &s.us_feats {
            for j in 0..HIDDEN_SIZE {
                w_acc[j] = w_acc[j].wrapping_add(net.feat_weights[fi as usize][j]);
            }
        }
        for &fi in &s.them_feats {
            for j in 0..HIDDEN_SIZE {
                b_acc[j] = b_acc[j].wrapping_add(net.feat_weights[fi as usize][j]);
            }
        }
        let mut sum: i32 = net.out_bias as i32;
        for j in 0..HIDDEN_SIZE {
            sum += w_acc[j].clamp(0, QA) as i32 * net.out_weights[j] as i32;
            sum += b_acc[j].clamp(0, QA) as i32 * net.out_weights[HIDDEN_SIZE + j] as i32;
        }
        let pred_cp = ((sum as i64 * SCALE as i64) / (QA as i64 * QB as i64)) as i32;
        mae_cp += (pred_cp - s.hce_cp).abs() as f64;
    }
    println!(
        "Quantized NNUE vs HCE val MAE: {:.1} cp",
        mae_cp / val.len() as f64
    );

    let out_path = Path::new("assets/vanguard.nnue");
    let bytes = net.to_bytes();
    fs::write(out_path, &bytes).expect("write assets/vanguard.nnue");
    let _reloaded = NnueNet::from_bytes(&bytes).expect("reload quantized NNUE");
    println!(
        "Exported {} ({} bytes) in {:.2}s",
        out_path.display(),
        bytes.len(),
        start.elapsed().as_secs_f64()
    );
}
