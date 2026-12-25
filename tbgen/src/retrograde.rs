use std::sync::atomic::{AtomicI8, AtomicU16, AtomicU64, AtomicU8, Ordering};
use std::thread;

use vanguard::movegen::{self, MoveList};
use vanguard::tb::{decode_state, table_layout, MaterialKey, TableLayout, TablebaseSet, Wdl};
use vanguard::types::{Color, Piece};

use crate::unmove::quiet_predecessors;

const WDL_UNDECIDED: i8 = 127;
const WDL_INVALID: i8 = -128;

/// Solved raw results for one canonical table before LZ4 block compression.
pub struct SolvedTable {
    pub key: MaterialKey,
    pub num_states: u64,
    /// Packed base-5 WDL bytes (3 states per byte, already smoothed over invalid slots).
    pub packed_wdl: Vec<u8>,
    /// Smoothed DTZ50 byte array (`0..=254`, with `255` indicating lookup in `dtz_overflow`).
    pub dtz_u8: Vec<u8>,
    /// Sorted `(state_idx, dtz)` entries for rare states with `dtz >= 255`.
    pub dtz_overflow: Vec<(u64, u16)>,
    pub stats: SolveStats,
}

#[derive(Copy, Clone, Debug, Default)]
pub struct SolveStats {
    pub valid_states: u64,
    pub wins: u64,
    pub cursed_wins: u64,
    pub draws: u64,
    pub blessed_losses: u64,
    pub losses: u64,
    pub max_dtz: u16,
}

struct AtomicBitset {
    words: Vec<AtomicU64>,
}

impl AtomicBitset {
    fn new(bits: usize) -> Self {
        let len = bits.div_ceil(64);
        let mut words = Vec::with_capacity(len);
        for _ in 0..len {
            words.push(AtomicU64::new(0));
        }
        Self { words }
    }

    #[inline]
    fn set(&self, idx: usize) {
        self.words[idx >> 6].fetch_or(1u64 << (idx & 63), Ordering::Relaxed);
    }

    fn clear_all(&self) {
        for w in &self.words {
            w.store(0, Ordering::Relaxed);
        }
    }

    fn is_empty(&self) -> bool {
        self.words.iter().all(|w| w.load(Ordering::Relaxed) == 0)
    }

    fn or_from(&self, other: &AtomicBitset) {
        for (dst, src) in self.words.iter().zip(other.words.iter()) {
            let v = src.load(Ordering::Relaxed);
            if v != 0 {
                dst.fetch_or(v, Ordering::Relaxed);
            }
        }
    }
}

#[inline]
fn read_packed_wdl(packed: &[u8], idx: u64) -> Wdl {
    const POW5: [u8; 3] = [1, 5, 25];
    let byte = packed[(idx / 3) as usize];
    let sub = (idx % 3) as usize;
    Wdl::from_packed_u8((byte / POW5[sub]) % 5).expect("valid packed WDL")
}

/// Solves one canonical table (`3..=5` men) using slice-by-slice multi-threaded 2-phase retrograde analysis.
pub fn solve_table(
    key: MaterialKey,
    child_tables: &TablebaseSet,
    threads: usize,
) -> SolvedTable {
    let layout = table_layout(key);
    let num_states = layout.num_states;
    let threads = threads.max(1);

    let mut packed_wdl = vec![0u8; num_states.div_ceil(3) as usize];
    let mut dtz_u8 = vec![0u8; num_states as usize];
    let mut dtz_overflow: Vec<(u64, u16)> = Vec::new();
    let mut stats = SolveStats::default();

    let mut last_valid_wdl = Wdl::Draw;
    let mut last_valid_dtz: u8 = 0;

    // Reusable per-slice workspace (allocated to max slice length across all S-levels).
    let max_slice_len = layout
        .slice_ranges
        .iter()
        .map(|&(_, s, e)| (e - s) as usize)
        .max()
        .unwrap_or(0);

    let wdl: Vec<AtomicI8> = (0..max_slice_len)
        .map(|_| AtomicI8::new(WDL_UNDECIDED))
        .collect();
    let dtz: Vec<AtomicU16> = (0..max_slice_len).map(|_| AtomicU16::new(0)).collect();
    let rem_quiet: Vec<AtomicU8> = (0..max_slice_len).map(|_| AtomicU8::new(0)).collect();
    let mut best_zero: Vec<i8> = vec![-3; max_slice_len];

    let mut win_curr = AtomicBitset::new(max_slice_len);
    let mut win_next = AtomicBitset::new(max_slice_len);
    let mut loss_curr = AtomicBitset::new(max_slice_len);
    let mut loss_next = AtomicBitset::new(max_slice_len);
    let loss_at_0 = AtomicBitset::new(max_slice_len);
    let loss_at_1 = AtomicBitset::new(max_slice_len);
    let loss_at_100 = AtomicBitset::new(max_slice_len);
    let blessed_at_101 = AtomicBitset::new(max_slice_len);

    for &(_s_level, slice_start, slice_end) in &layout.slice_ranges {
        let slice_len = (slice_end - slice_start) as usize;

        // Reset slice workspace in parallel.
        reset_slice(
            slice_len,
            threads,
            &wdl,
            &dtz,
            &rem_quiet,
            &mut best_zero,
        );
        win_curr.clear_all();
        win_next.clear_all();
        loss_curr.clear_all();
        loss_next.clear_all();
        loss_at_0.clear_all();
        loss_at_1.clear_all();
        loss_at_100.clear_all();
        blessed_at_101.clear_all();

        // ------------------------------------------------------------------
        // Pass 1: Parallel Forward Seed
        // ------------------------------------------------------------------
        let packed_ro: &[u8] = &packed_wdl;
        let bz_chunks = best_zero[..slice_len].chunks_mut(slice_len.div_ceil(threads).max(1));
        let chunk_size = slice_len.div_ceil(threads).max(1);

        thread::scope(|scope| {
            for (tid, bz_chunk) in bz_chunks.enumerate() {
                let start_local = tid * chunk_size;
                let wdl_ref = &wdl;
                let dtz_ref = &dtz;
                let rem_ref = &rem_quiet;
                let loss0_ref = &loss_at_0;
                let win1_ref = &win_curr;
                let loss1_ref = &loss_at_1;
                let layout_ref = &layout;

                scope.spawn(move || {
                    let mut legal = MoveList::new();
                    let mut quiet_targets: Vec<u32> = Vec::with_capacity(64);
                    for (offset, bz_slot) in bz_chunk.iter_mut().enumerate() {
                        let local = start_local + offset;
                        let gidx = slice_start + local as u64;
                        let dec = decode_state(layout_ref, gidx);
                        let Some(mut pos) = dec.to_position() else {
                            wdl_ref[local].store(WDL_INVALID, Ordering::Relaxed);
                            continue;
                        };

                        legal.clear();
                        movegen::generate_legal_moves(&mut pos, &mut legal);

                        // Rule 8 precedence: 0 legal moves loses BEFORE insufficient material draw.
                        if legal.is_empty() {
                            wdl_ref[local].store(Wdl::Loss as i8, Ordering::Relaxed);
                            dtz_ref[local].store(0, Ordering::Relaxed);
                            loss0_ref.set(local);
                            continue;
                        }
                        if pos.is_insufficient_material() {
                            wdl_ref[local].store(Wdl::Draw as i8, Ordering::Relaxed);
                            dtz_ref[local].store(0, Ordering::Relaxed);
                            continue;
                        }

                        let mut best_z: i8 = -3;
                        quiet_targets.clear();

                        for &mv in legal.as_slice() {
                            let moved_piece = pos.piece_at(mv.from()).expect("legal move piece").1;
                            let is_cap_or_promo = mv.is_capture() || mv.is_promotion();
                            let is_pawn_push = !is_cap_or_promo && moved_piece == Piece::Pawn;

                            let undo = pos.make_move(mv);

                            if is_cap_or_promo || is_pawn_push {
                                let child_wdl = if !pos.has_legal_moves() {
                                    Wdl::Loss
                                } else if pos.is_insufficient_material() {
                                    Wdl::Draw
                                } else if is_pawn_push {
                                    let flip = layout_ref.key.is_symmetric()
                                        && pos.side_to_move() == Color::Black;
                                    let cidx = layout_ref
                                        .encode_canonical_pos(&pos, flip)
                                        .expect("pawn push successor must encode");
                                    debug_assert!(cidx < slice_start);
                                    read_packed_wdl(packed_ro, cidx)
                                } else {
                                    child_tables.probe_wdl(&pos).unwrap_or_else(|| {
                                        panic!(
                                            "missing child table while solving {} for {}",
                                            layout_ref.key,
                                            pos.to_fen()
                                        )
                                    })
                                };
                                let m_wdl = child_wdl.negate() as i8;
                                if m_wdl > best_z {
                                    best_z = m_wdl;
                                }
                            } else {
                                let flip = layout_ref.key.is_symmetric()
                                    && pos.side_to_move() == Color::Black;
                                let cidx = layout_ref
                                    .encode_canonical_pos(&pos, flip)
                                    .expect("quiet non-pawn successor must encode");
                                debug_assert!(cidx >= slice_start && cidx < slice_end);
                                quiet_targets.push((cidx - slice_start) as u32);
                            }

                            pos.unmake_move(mv, undo);
                        }

                        quiet_targets.sort_unstable();
                        quiet_targets.dedup();
                        let q_count = quiet_targets.len() as u8;

                        *bz_slot = best_z;
                        rem_ref[local].store(q_count, Ordering::Relaxed);

                        if best_z == Wdl::Win as i8 {
                            wdl_ref[local].store(Wdl::Win as i8, Ordering::Relaxed);
                            dtz_ref[local].store(1, Ordering::Relaxed);
                            win1_ref.set(local);
                        } else if q_count == 0 {
                            if best_z == Wdl::Loss as i8 {
                                wdl_ref[local].store(Wdl::Loss as i8, Ordering::Relaxed);
                                dtz_ref[local].store(1, Ordering::Relaxed);
                                loss1_ref.set(local);
                            } else if best_z == Wdl::Draw as i8 {
                                wdl_ref[local].store(Wdl::Draw as i8, Ordering::Relaxed);
                                dtz_ref[local].store(0, Ordering::Relaxed);
                            }
                            // `best_z == ±1` with `q_count == 0` stays UNDECIDED until Phase B seed.
                        }
                    }
                });
            }
        });

        // ------------------------------------------------------------------
        // Pass 2: Phase A (50-Move-Valid Win/Loss BFS, ply = 0 -> 1..=100)
        // ------------------------------------------------------------------
        // Propagate `loss_at_0` (checkmate/stalemate at dtz=0) -> `Win` at dtz=1 (merges into `win_curr`).
        propagate_losses_to_wins(
            &layout,
            slice_start,
            slice_end,
            threads,
            &loss_at_0,
            &win_curr,
            &wdl,
            &dtz,
            Wdl::Win as i8,
            1,
        );
        // `loss_curr` at ply=1 starts with `loss_at_1`.
        loss_curr.or_from(&loss_at_1);

        for ply in 1u16..=100 {
            let has_wins = !win_curr.is_empty();
            let has_losses = !loss_curr.is_empty();
            if !has_wins && !has_losses {
                break;
            }

            // A1: Propagate `Win` at `ply` -> decrement `rem_quiet` of predecessors -> `Loss` at `ply + 1` (or `BlessedLoss` at 101).
            if has_wins {
                let target_loss_frontier = if ply < 100 {
                    &loss_next
                } else {
                    &blessed_at_101
                };
                propagate_wins_phase_a(
                    &layout,
                    slice_start,
                    slice_end,
                    threads,
                    &win_curr,
                    target_loss_frontier,
                    &wdl,
                    &dtz,
                    &rem_quiet,
                    &best_zero,
                    ply,
                );
            }

            // A2: Propagate `Loss` at `ply` -> `Win` at `ply + 1` (if `ply < 100`).
            if has_losses {
                if ply < 100 {
                    propagate_losses_to_wins(
                        &layout,
                        slice_start,
                        slice_end,
                        threads,
                        &loss_curr,
                        &win_next,
                        &wdl,
                        &dtz,
                        Wdl::Win as i8,
                        ply + 1,
                    );
                } else {
                    loss_at_100.or_from(&loss_curr);
                }
            }

            std::mem::swap(&mut win_curr, &mut win_next);
            win_next.clear_all();
            std::mem::swap(&mut loss_curr, &mut loss_next);
            loss_next.clear_all();
        }

        // ------------------------------------------------------------------
        // Pass 3: Phase B (CursedWin / BlessedLoss Unlimited-Move BFS)
        // ------------------------------------------------------------------
        win_curr.clear_all();
        win_next.clear_all();
        loss_curr.clear_all();
        loss_next.clear_all();

        // Seed `d = 1` CursedWin & BlessedLoss states in parallel.
        thread::scope(|scope| {
            let word_chunk = slice_len.div_ceil(threads).max(1);
            for tid in 0..threads {
                let lo = tid * word_chunk;
                if lo >= slice_len {
                    break;
                }
                let hi = (lo + word_chunk).min(slice_len);
                let wdl_ref = &wdl;
                let dtz_ref = &dtz;
                let rem_ref = &rem_quiet;
                let bz_ref = &best_zero;
                let win_ref = &win_curr;
                let loss_ref = &loss_curr;

                scope.spawn(move || {
                    for i in lo..hi {
                        let cur = wdl_ref[i].load(Ordering::Relaxed);
                        if cur == Wdl::CursedWin as i8 && dtz_ref[i].load(Ordering::Relaxed) == 1 {
                            win_ref.set(i);
                        } else if cur == Wdl::BlessedLoss as i8
                            && dtz_ref[i].load(Ordering::Relaxed) == 1
                        {
                            loss_ref.set(i);
                        } else if cur == WDL_UNDECIDED {
                            let bz = bz_ref[i];
                            if bz == Wdl::CursedWin as i8 {
                                wdl_ref[i].store(Wdl::CursedWin as i8, Ordering::Relaxed);
                                dtz_ref[i].store(1, Ordering::Relaxed);
                                win_ref.set(i);
                            } else if rem_ref[i].load(Ordering::Relaxed) == 0
                                && bz == Wdl::BlessedLoss as i8
                            {
                                wdl_ref[i].store(Wdl::BlessedLoss as i8, Ordering::Relaxed);
                                dtz_ref[i].store(1, Ordering::Relaxed);
                                loss_ref.set(i);
                            }
                        }
                    }
                });
            }
        });

        let has_loss100 = !loss_at_100.is_empty();
        let has_blessed101 = !blessed_at_101.is_empty();
        let mut d: u16 = 1;
        loop {
            if d == 101 {
                if has_loss100 {
                    propagate_losses_to_wins(
                        &layout,
                        slice_start,
                        slice_end,
                        threads,
                        &loss_at_100,
                        &win_curr,
                        &wdl,
                        &dtz,
                        Wdl::CursedWin as i8,
                        101,
                    );
                }
                if has_blessed101 {
                    loss_curr.or_from(&blessed_at_101);
                }
            }

            let has_w = !win_curr.is_empty();
            let has_l = !loss_curr.is_empty();

            if !has_w && !has_l {
                if d < 101 && (has_loss100 || has_blessed101) {
                    d = 101;
                    continue;
                }
                break;
            }

            if has_w {
                propagate_wins_phase_b(
                    &layout,
                    slice_start,
                    slice_end,
                    threads,
                    &win_curr,
                    &loss_next,
                    &wdl,
                    &dtz,
                    &rem_quiet,
                    &best_zero,
                    d,
                );
            }
            if has_l {
                propagate_losses_to_wins(
                    &layout,
                    slice_start,
                    slice_end,
                    threads,
                    &loss_curr,
                    &win_next,
                    &wdl,
                    &dtz,
                    Wdl::CursedWin as i8,
                    d.saturating_add(1),
                );
            }

            std::mem::swap(&mut win_curr, &mut win_next);
            win_next.clear_all();
            std::mem::swap(&mut loss_curr, &mut loss_next);
            loss_next.clear_all();
            d = d.saturating_add(1);
        }

        // ------------------------------------------------------------------
        // Finalize Slice -> Smooth & Pack into Whole-Table Buffers
        // ------------------------------------------------------------------
        const POW5: [u8; 3] = [1, 5, 25];
        for local in 0..slice_len {
            let gidx = slice_start + local as u64;
            let raw = wdl[local].load(Ordering::Relaxed);
            let (out_wdl, out_dtz_u8) = if raw == WDL_INVALID {
                (last_valid_wdl, last_valid_dtz)
            } else {
                let final_wdl = if raw == WDL_UNDECIDED {
                    Wdl::Draw
                } else {
                    Wdl::from_i8(raw).expect("valid WDL value")
                };
                let final_dtz = if final_wdl == Wdl::Draw {
                    0u16
                } else {
                    dtz[local].load(Ordering::Relaxed)
                };

                stats.valid_states += 1;
                match final_wdl {
                    Wdl::Win => stats.wins += 1,
                    Wdl::CursedWin => stats.cursed_wins += 1,
                    Wdl::Draw => stats.draws += 1,
                    Wdl::BlessedLoss => stats.blessed_losses += 1,
                    Wdl::Loss => stats.losses += 1,
                }
                if final_dtz > stats.max_dtz {
                    stats.max_dtz = final_dtz;
                }

                last_valid_wdl = final_wdl;
                let dtz_byte = if final_wdl == Wdl::Draw {
                    last_valid_dtz
                } else if final_dtz >= 255 {
                    dtz_overflow.push((gidx, final_dtz));
                    255u8
                } else {
                    let b = final_dtz as u8;
                    last_valid_dtz = b;
                    b
                };
                (final_wdl, dtz_byte)
            };

            let byte_pos = (gidx / 3) as usize;
            let sub = (gidx % 3) as usize;
            packed_wdl[byte_pos] += out_wdl.to_packed_u8() * POW5[sub];
            dtz_u8[gidx as usize] = out_dtz_u8;
        }
    }

    // Pad trailing unused base-5 slots in the final WDL byte with `Draw` (2).
    let rem_slots = (num_states % 3) as usize;
    if rem_slots != 0 {
        const POW5: [u8; 3] = [1, 5, 25];
        let last_byte = packed_wdl.last_mut().unwrap();
        for &p in &POW5[rem_slots..3] {
            *last_byte += Wdl::Draw.to_packed_u8() * p;
        }
    }

    SolvedTable {
        key,
        num_states,
        packed_wdl,
        dtz_u8,
        dtz_overflow,
        stats,
    }
}

fn reset_slice(
    slice_len: usize,
    threads: usize,
    wdl: &[AtomicI8],
    dtz: &[AtomicU16],
    rem_quiet: &[AtomicU8],
    best_zero: &mut [i8],
) {
    let chunk = slice_len.div_ceil(threads).max(1);
    thread::scope(|scope| {
        for (tid, bz_chunk) in best_zero[..slice_len].chunks_mut(chunk).enumerate() {
            let start = tid * chunk;
            let wdl_ref = &wdl[start..start + bz_chunk.len()];
            let dtz_ref = &dtz[start..start + bz_chunk.len()];
            let rem_ref = &rem_quiet[start..start + bz_chunk.len()];
            scope.spawn(move || {
                for i in 0..bz_chunk.len() {
                    wdl_ref[i].store(WDL_UNDECIDED, Ordering::Relaxed);
                    dtz_ref[i].store(0, Ordering::Relaxed);
                    rem_ref[i].store(0, Ordering::Relaxed);
                    bz_chunk[i] = -3;
                }
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn propagate_losses_to_wins(
    layout: &TableLayout,
    slice_start: u64,
    slice_end: u64,
    threads: usize,
    loss_frontier: &AtomicBitset,
    win_next: &AtomicBitset,
    wdl: &[AtomicI8],
    dtz: &[AtomicU16],
    target_wdl: i8,
    target_dtz: u16,
) {
    let slice_len = (slice_end - slice_start) as usize;
    let num_words = slice_len.div_ceil(64);
    let words_per_thread = num_words.div_ceil(threads).max(1);

    thread::scope(|scope| {
        for tid in 0..threads {
            let w_start = tid * words_per_thread;
            if w_start >= num_words {
                break;
            }
            let w_end = (w_start + words_per_thread).min(num_words);
            scope.spawn(move || {
                let mut preds = Vec::with_capacity(64);
                for (offset, atom) in loss_frontier.words[w_start..w_end].iter().enumerate() {
                    let wi = w_start + offset;
                    let mut word = atom.load(Ordering::Relaxed);
                    while word != 0 {
                        let bit = word.trailing_zeros() as usize;
                        word &= word - 1;
                        let local_q = (wi << 6) + bit;
                        if local_q >= slice_len {
                            break;
                        }
                        let dec = decode_state(layout, slice_start + local_q as u64);
                        let Some(q_pos) = dec.to_position() else {
                            continue;
                        };
                        quiet_predecessors(layout, slice_start, slice_end, &dec, &q_pos, &mut preds);
                        for &p in &preds {
                            let pi = p as usize;
                            if wdl[pi].load(Ordering::Relaxed) == WDL_UNDECIDED
                                && wdl[pi]
                                    .compare_exchange(
                                        WDL_UNDECIDED,
                                        target_wdl,
                                        Ordering::AcqRel,
                                        Ordering::Relaxed,
                                    )
                                    .is_ok()
                            {
                                dtz[pi].store(target_dtz, Ordering::Relaxed);
                                win_next.set(pi);
                            }
                        }
                    }
                }
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn propagate_wins_phase_a(
    layout: &TableLayout,
    slice_start: u64,
    slice_end: u64,
    threads: usize,
    win_frontier: &AtomicBitset,
    loss_next: &AtomicBitset,
    wdl: &[AtomicI8],
    dtz: &[AtomicU16],
    rem_quiet: &[AtomicU8],
    best_zero: &[i8],
    ply: u16,
) {
    let slice_len = (slice_end - slice_start) as usize;
    let num_words = slice_len.div_ceil(64);
    let words_per_thread = num_words.div_ceil(threads).max(1);

    thread::scope(|scope| {
        for tid in 0..threads {
            let w_start = tid * words_per_thread;
            if w_start >= num_words {
                break;
            }
            let w_end = (w_start + words_per_thread).min(num_words);
            scope.spawn(move || {
                let mut preds = Vec::with_capacity(64);
                for (offset, atom) in win_frontier.words[w_start..w_end].iter().enumerate() {
                    let wi = w_start + offset;
                    let mut word = atom.load(Ordering::Relaxed);
                    while word != 0 {
                        let bit = word.trailing_zeros() as usize;
                        word &= word - 1;
                        let local_q = (wi << 6) + bit;
                        if local_q >= slice_len {
                            break;
                        }
                        let dec = decode_state(layout, slice_start + local_q as u64);
                        let Some(q_pos) = dec.to_position() else {
                            continue;
                        };
                        quiet_predecessors(layout, slice_start, slice_end, &dec, &q_pos, &mut preds);
                        for &p in &preds {
                            let pi = p as usize;
                            if wdl[pi].load(Ordering::Acquire) != WDL_UNDECIDED {
                                continue;
                            }
                            let prev = rem_quiet[pi].fetch_sub(1, Ordering::AcqRel);
                            if prev == 1 {
                                let bz = best_zero[pi];
                                if bz == Wdl::Draw as i8 {
                                    wdl[pi].store(Wdl::Draw as i8, Ordering::Release);
                                    dtz[pi].store(0, Ordering::Relaxed);
                                } else if bz == Wdl::CursedWin as i8 {
                                    wdl[pi].store(Wdl::CursedWin as i8, Ordering::Release);
                                    dtz[pi].store(1, Ordering::Relaxed);
                                } else if bz == Wdl::BlessedLoss as i8 {
                                    wdl[pi].store(Wdl::BlessedLoss as i8, Ordering::Release);
                                    dtz[pi].store(1, Ordering::Relaxed);
                                } else if ply < 100 {
                                    dtz[pi].store(ply + 1, Ordering::Relaxed);
                                    wdl[pi].store(Wdl::Loss as i8, Ordering::Release);
                                    loss_next.set(pi);
                                } else {
                                    dtz[pi].store(101, Ordering::Relaxed);
                                    wdl[pi].store(Wdl::BlessedLoss as i8, Ordering::Release);
                                    loss_next.set(pi);
                                }
                            }
                        }
                    }
                }
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn propagate_wins_phase_b(
    layout: &TableLayout,
    slice_start: u64,
    slice_end: u64,
    threads: usize,
    win_frontier: &AtomicBitset,
    loss_next: &AtomicBitset,
    wdl: &[AtomicI8],
    dtz: &[AtomicU16],
    rem_quiet: &[AtomicU8],
    best_zero: &[i8],
    d: u16,
) {
    let slice_len = (slice_end - slice_start) as usize;
    let num_words = slice_len.div_ceil(64);
    let words_per_thread = num_words.div_ceil(threads).max(1);

    thread::scope(|scope| {
        for tid in 0..threads {
            let w_start = tid * words_per_thread;
            if w_start >= num_words {
                break;
            }
            let w_end = (w_start + words_per_thread).min(num_words);
            scope.spawn(move || {
                let mut preds = Vec::with_capacity(64);
                for (offset, atom) in win_frontier.words[w_start..w_end].iter().enumerate() {
                    let wi = w_start + offset;
                    let mut word = atom.load(Ordering::Relaxed);
                    while word != 0 {
                        let bit = word.trailing_zeros() as usize;
                        word &= word - 1;
                        let local_q = (wi << 6) + bit;
                        if local_q >= slice_len {
                            break;
                        }
                        let dec = decode_state(layout, slice_start + local_q as u64);
                        let Some(q_pos) = dec.to_position() else {
                            continue;
                        };
                        quiet_predecessors(layout, slice_start, slice_end, &dec, &q_pos, &mut preds);
                        for &p in &preds {
                            let pi = p as usize;
                            if wdl[pi].load(Ordering::Acquire) != WDL_UNDECIDED {
                                continue;
                            }
                            let prev = rem_quiet[pi].fetch_sub(1, Ordering::AcqRel);
                            if prev == 1 {
                                let bz = best_zero[pi];
                                if bz == Wdl::Draw as i8 {
                                    wdl[pi].store(Wdl::Draw as i8, Ordering::Release);
                                    dtz[pi].store(0, Ordering::Relaxed);
                                } else {
                                    dtz[pi].store(d.saturating_add(1), Ordering::Relaxed);
                                    wdl[pi].store(Wdl::BlessedLoss as i8, Ordering::Release);
                                    loss_next.set(pi);
                                }
                            }
                        }
                    }
                }
            });
        }
    });
}
