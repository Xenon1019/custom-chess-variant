use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;

use vanguard::movegen::{self, MoveList};
use vanguard::tb::{decode_state, table_layout, DtmProbe, MaterialKey, TablebaseSet, Wdl};
use vanguard::types::Piece;

#[derive(Clone, Debug)]
pub struct VerifySummary {
    pub key: MaterialKey,
    pub checked_valid_states: u64,
    pub exhaustive: bool,
}

/// Independently verifies a generated table against Vanguard's exact forward Bellman equations
/// using ONLY `vanguard::Position`, `movegen::generate_legal_moves`, and `TablebaseSet`.
///
/// If `sample_limit` is `None`, checks 100% of all states in the table.
/// If `sample_limit` is `Some(n)`, checks a deterministic coprime stride covering `~n` states.
pub fn verify_table_bellman(
    key: MaterialKey,
    tb: &TablebaseSet,
    sample_limit: Option<u64>,
    threads: usize,
) -> Result<VerifySummary, String> {
    let layout = table_layout(key);
    let num_states = layout.num_states;
    let threads = threads.max(1);

    let (stride, exhaustive) = match sample_limit {
        None => (1u64, true),
        Some(n) if n == 0 || n >= num_states => (1u64, true),
        Some(n) => {
            let mut s = (num_states / n).max(1);
            // Make stride odd to avoid aliasing with stm bit.
            if s.is_multiple_of(2) {
                s += 1;
            }
            (s, false)
        }
    };

    let total_steps = num_states.div_ceil(stride);
    let steps_per_thread = total_steps.div_ceil(threads as u64).max(1);
    let checked = AtomicU64::new(0);
    let first_err: Mutex<Option<String>> = Mutex::new(None);

    thread::scope(|scope| {
        for tid in 0..threads {
            let step_lo = tid as u64 * steps_per_thread;
            if step_lo >= total_steps {
                break;
            }
            let step_hi = (step_lo + steps_per_thread).min(total_steps);
            let layout_ref = &layout;
            let checked_ref = &checked;
            let err_ref = &first_err;

            scope.spawn(move || {
                let mut legal = MoveList::new();
                let mut local_checked = 0u64;

                for step in step_lo..step_hi {
                    if err_ref.lock().unwrap().is_some() {
                        break;
                    }
                    let idx = step * stride;
                    if idx >= num_states {
                        break;
                    }
                    let dec = decode_state(layout_ref, idx);
                    let Some(mut pos) = dec.to_position() else {
                        continue;
                    };

                    local_checked += 1;
                    let Some(got_wdl) = tb.probe_wdl_raw(key, idx) else {
                        *err_ref.lock().unwrap() =
                            Some(format!("{key} idx={idx}: missing WDL entry"));
                        break;
                    };
                    let got_dtz = if got_wdl == Wdl::Draw {
                        0
                    } else {
                        match tb.probe_dtz_raw(key, idx) {
                            Some(d) => d,
                            None => {
                                *err_ref.lock().unwrap() =
                                    Some(format!("{key} idx={idx}: missing DTZ entry"));
                                break;
                            }
                        }
                    };

                    legal.clear();
                    movegen::generate_legal_moves(&mut pos, &mut legal);

                    let (exp_wdl, exp_dtz) = if legal.is_empty() {
                        (Wdl::Loss, 0u16)
                    } else if pos.is_insufficient_material() {
                        (Wdl::Draw, 0u16)
                    } else {
                        let mut best_wdl = Wdl::Loss;
                        let mut min_win_dtz = u16::MAX;
                        let mut min_cursed_dtz = u16::MAX;
                        let mut max_loss_dtz = 0u16;
                        let mut max_blessed_dtz = 0u16;

                        for &mv in legal.as_slice() {
                            let moved_piece = pos.piece_at(mv.from()).unwrap().1;
                            let zeroing =
                                mv.is_capture() || mv.is_promotion() || moved_piece == Piece::Pawn;

                            let undo = pos.make_move(mv);
                            let (c_wdl, c_dtz) = if !pos.has_legal_moves() {
                                (Wdl::Loss, 0u16)
                            } else if pos.is_insufficient_material() {
                                (Wdl::Draw, 0u16)
                            } else {
                                let p = match tb.probe_dtz(&pos) {
                                    Some(p) => p,
                                    None => {
                                        let fen = pos.to_fen();
                                        pos.unmake_move(mv, undo);
                                        *err_ref.lock().unwrap() = Some(format!(
                                            "{key} idx={idx}: missing child probe for {fen}"
                                        ));
                                        return;
                                    }
                                };
                                (p.wdl, p.dtz)
                            };
                            pos.unmake_move(mv, undo);

                            let raw_wdl = c_wdl.negate();
                            let (m_wdl, m_dtz) = if zeroing {
                                let d = if raw_wdl == Wdl::Draw { 0 } else { 1 };
                                (raw_wdl, d)
                            } else {
                                let next_d = c_dtz.saturating_add(1);
                                match raw_wdl {
                                    Wdl::Win => {
                                        if next_d <= 100 {
                                            (Wdl::Win, next_d)
                                        } else {
                                            (Wdl::CursedWin, next_d)
                                        }
                                    }
                                    Wdl::Loss => {
                                        if next_d <= 100 {
                                            (Wdl::Loss, next_d)
                                        } else {
                                            (Wdl::BlessedLoss, next_d)
                                        }
                                    }
                                    other => (other, next_d),
                                }
                            };

                            if m_wdl > best_wdl {
                                best_wdl = m_wdl;
                            }
                            match m_wdl {
                                Wdl::Win => min_win_dtz = min_win_dtz.min(m_dtz),
                                Wdl::CursedWin => min_cursed_dtz = min_cursed_dtz.min(m_dtz),
                                Wdl::Loss => max_loss_dtz = max_loss_dtz.max(m_dtz),
                                Wdl::BlessedLoss => max_blessed_dtz = max_blessed_dtz.max(m_dtz),
                                Wdl::Draw => {}
                            }
                        }

                        let d = match best_wdl {
                            Wdl::Win => min_win_dtz,
                            Wdl::CursedWin => min_cursed_dtz,
                            Wdl::Draw => 0,
                            Wdl::BlessedLoss => max_blessed_dtz,
                            Wdl::Loss => max_loss_dtz,
                        };
                        (best_wdl, d)
                    };

                    if got_wdl != exp_wdl || got_dtz != exp_dtz {
                        *err_ref.lock().unwrap() = Some(format!(
                            "Bellman mismatch in {key} idx={idx} fen='{}': got ({got_wdl:?}, dtz={got_dtz}), expected ({exp_wdl:?}, dtz={exp_dtz})",
                            pos.to_fen()
                        ));
                        break;
                    }
                }

                checked_ref.fetch_add(local_checked, Ordering::Relaxed);
            });
        }
    });

    if let Some(err) = first_err.into_inner().unwrap() {
        return Err(err);
    }

    Ok(VerifySummary {
        key,
        checked_valid_states: checked.load(Ordering::Relaxed),
        exhaustive,
    })
}

/// Independently verifies a generated `.vtbm` DTM table against Vanguard's exact forward Bellman equations.
pub fn verify_dtm_table_bellman(
    key: MaterialKey,
    tb: &TablebaseSet,
    sample_limit: Option<u64>,
    threads: usize,
) -> Result<VerifySummary, String> {
    let layout = table_layout(key);
    let num_states = layout.num_states;
    let threads = threads.max(1);

    let (stride, exhaustive) = match sample_limit {
        None => (1u64, true),
        Some(n) if n == 0 || n >= num_states => (1u64, true),
        Some(n) => {
            let mut s = (num_states / n).max(1);
            if s.is_multiple_of(2) {
                s += 1;
            }
            (s, false)
        }
    };

    let total_steps = num_states.div_ceil(stride);
    let steps_per_thread = total_steps.div_ceil(threads as u64).max(1);
    let checked = AtomicU64::new(0);
    let first_err: Mutex<Option<String>> = Mutex::new(None);

    thread::scope(|scope| {
        for tid in 0..threads {
            let step_lo = tid as u64 * steps_per_thread;
            if step_lo >= total_steps {
                break;
            }
            let step_hi = (step_lo + steps_per_thread).min(total_steps);
            let layout_ref = &layout;
            let checked_ref = &checked;
            let err_ref = &first_err;

            scope.spawn(move || {
                let mut legal = MoveList::new();
                let mut local_checked = 0u64;

                for step in step_lo..step_hi {
                    if err_ref.lock().unwrap().is_some() {
                        break;
                    }
                    let idx = step * stride;
                    if idx >= num_states {
                        break;
                    }
                    let dec = decode_state(layout_ref, idx);
                    let Some(mut pos) = dec.to_position() else {
                        continue;
                    };

                    local_checked += 1;
                    let Some(got) = tb.probe_dtm_raw(key, idx) else {
                        *err_ref.lock().unwrap() =
                            Some(format!("{key} idx={idx}: missing DTM entry"));
                        break;
                    };

                    legal.clear();
                    movegen::generate_legal_moves(&mut pos, &mut legal);

                    let expected = if legal.is_empty() {
                        DtmProbe {
                            wdl: Wdl::Loss,
                            dtm: 0,
                        }
                    } else if pos.is_insufficient_material() {
                        DtmProbe {
                            wdl: Wdl::Draw,
                            dtm: 0,
                        }
                    } else {
                        let mut min_win = u16::MAX;
                        let mut has_draw = false;
                        let mut max_loss = 0u16;

                        for &mv in legal.as_slice() {
                            let undo = pos.make_move(mv);
                            let child = if !pos.has_legal_moves() {
                                DtmProbe {
                                    wdl: Wdl::Loss,
                                    dtm: 0,
                                }
                            } else if pos.is_insufficient_material() {
                                DtmProbe {
                                    wdl: Wdl::Draw,
                                    dtm: 0,
                                }
                            } else {
                                match tb.probe_dtm(&pos) {
                                    Some(p) => p,
                                    None => {
                                        let fen = pos.to_fen();
                                        pos.unmake_move(mv, undo);
                                        *err_ref.lock().unwrap() = Some(format!(
                                            "{key} idx={idx}: missing child DTM probe for {fen}"
                                        ));
                                        return;
                                    }
                                }
                            };
                            pos.unmake_move(mv, undo);

                            match child.wdl {
                                Wdl::Loss => {
                                    min_win = min_win.min(child.dtm.saturating_add(1));
                                }
                                Wdl::Draw => {
                                    has_draw = true;
                                }
                                Wdl::Win => {
                                    max_loss = max_loss.max(child.dtm.saturating_add(1));
                                }
                                _ => unreachable!(),
                            }
                        }

                        if min_win < u16::MAX {
                            DtmProbe {
                                wdl: Wdl::Win,
                                dtm: min_win,
                            }
                        } else if has_draw {
                            DtmProbe {
                                wdl: Wdl::Draw,
                                dtm: 0,
                            }
                        } else {
                            DtmProbe {
                                wdl: Wdl::Loss,
                                dtm: max_loss,
                            }
                        }
                    };

                    if got != expected {
                        *err_ref.lock().unwrap() = Some(format!(
                            "DTM Bellman mismatch in {key} idx={idx} fen='{}': got {got:?}, expected {expected:?}",
                            pos.to_fen()
                        ));
                        break;
                    }
                }

                checked_ref.fetch_add(local_checked, Ordering::Relaxed);
            });
        }
    });

    if let Some(err) = first_err.into_inner().unwrap() {
        return Err(err);
    }

    Ok(VerifySummary {
        key,
        checked_valid_states: checked.load(Ordering::Relaxed),
        exhaustive,
    })
}
