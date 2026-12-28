use std::sync::atomic::{AtomicU16, AtomicU64, AtomicU8, Ordering};
use std::thread;

use vanguard::movegen::{self, MoveList};
use vanguard::tb::{
    decode_state, table_layout, DtmProbe, MaterialKey, TableLayout, TablebaseSet, Wdl,
    DTM_DRAW_U8, DTM_OVERFLOW_U8,
};
use vanguard::types::{Color, Piece};

use crate::unmove::quiet_predecessors;

const DTM_UNDECIDED: u16 = u16::MAX;
const DTM_INVALID: u16 = u16::MAX - 1;
const DTM_DRAW: u16 = u16::MAX - 2;

const ZERO_NONE: u16 = 0;
const ZERO_DRAW: u16 = u16::MAX;

/// Solved pure Distance-to-Mate results for one canonical table before LZ4 block compression.
pub struct SolvedDtmTable {
    pub key: MaterialKey,
    pub num_states: u64,
    /// Encoded DTM byte array (`0` = Draw, `1..=254` = `dtm + 1`, `255` = lookup in `dtm_overflow`).
    pub dtm_u8: Vec<u8>,
    /// Sorted `(state_idx, dtm)` entries for rare states with `dtm >= 254`.
    pub dtm_overflow: Vec<(u64, u16)>,
    pub stats: DtmSolveStats,
}

#[derive(Copy, Clone, Debug, Default)]
pub struct DtmSolveStats {
    pub valid_states: u64,
    pub wins: u64,
    pub draws: u64,
    pub losses: u64,
    pub max_dtm: u16,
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
}

#[inline]
fn read_solved_dtm(dtm_u8: &[u8], overflow: &[(u64, u16)], idx: u64) -> DtmProbe {
    let raw = dtm_u8[idx as usize];
    match raw {
        DTM_DRAW_U8 => DtmProbe {
            wdl: Wdl::Draw,
            dtm: 0,
        },
        DTM_OVERFLOW_U8 => {
            let pos = overflow
                .binary_search_by_key(&idx, |&(k, _)| k)
                .expect("overflow entry must exist for DTM_OVERFLOW_U8");
            DtmProbe::from_decisive_dtm(overflow[pos].1)
        }
        v => DtmProbe::from_decisive_dtm((v - 1) as u16),
    }
}

/// Solves one canonical table (`3..=5` men) for exact pure Distance-to-Mate (`.vtbm`)
/// using slice-by-slice multi-threaded retrograde BFS.
pub fn solve_dtm_table(
    key: MaterialKey,
    child_tables: &TablebaseSet,
    threads: usize,
) -> SolvedDtmTable {
    let layout = table_layout(key);
    let num_states = layout.num_states;
    let threads = threads.max(1);

    let mut dtm_u8 = vec![0u8; num_states as usize];
    let mut dtm_overflow: Vec<(u64, u16)> = Vec::new();
    let mut stats = DtmSolveStats::default();
    let mut last_valid_byte: u8 = DTM_DRAW_U8;

    let max_slice_len = layout
        .slice_ranges
        .iter()
        .map(|&(_, s, e)| (e - s) as usize)
        .max()
        .unwrap_or(0);

    let state: Vec<AtomicU16> = (0..max_slice_len)
        .map(|_| AtomicU16::new(DTM_UNDECIDED))
        .collect();
    let rem_quiet: Vec<AtomicU8> = (0..max_slice_len).map(|_| AtomicU8::new(0)).collect();
    let mut zero_bound: Vec<u16> = vec![ZERO_NONE; max_slice_len];

    let mut curr = AtomicBitset::new(max_slice_len);
    let mut next = AtomicBitset::new(max_slice_len);

    for &(_s_level, slice_start, slice_end) in &layout.slice_ranges {
        let slice_len = (slice_end - slice_start) as usize;

        reset_slice_dtm(slice_len, threads, &state, &rem_quiet, &mut zero_bound);
        curr.clear_all();
        next.clear_all();

        // ------------------------------------------------------------------
        // Pass 1: Parallel Forward Seed
        // ------------------------------------------------------------------
        let dtm_ro: &[u8] = &dtm_u8;
        let overflow_ro: &[(u64, u16)] = &dtm_overflow;
        let chunk_size = slice_len.div_ceil(threads).max(1);

        let thread_counts: Vec<Vec<u32>> = thread::scope(|scope| {
            let mut handles = Vec::with_capacity(threads);
            for (tid, zb_chunk) in zero_bound[..slice_len].chunks_mut(chunk_size).enumerate() {
                let start_local = tid * chunk_size;
                let state_ref = &state;
                let rem_ref = &rem_quiet;
                let curr_ref = &curr;
                let layout_ref = &layout;

                handles.push(scope.spawn(move || {
                    let mut legal = MoveList::new();
                    let mut quiet_targets: Vec<u32> = Vec::with_capacity(64);
                    let mut local_counts: Vec<u32> = Vec::new();

                    for (offset, zb_slot) in zb_chunk.iter_mut().enumerate() {
                        let local = start_local + offset;
                        let gidx = slice_start + local as u64;
                        let dec = decode_state(layout_ref, gidx);
                        let Some(mut pos) = dec.to_position() else {
                            state_ref[local].store(DTM_INVALID, Ordering::Relaxed);
                            continue;
                        };

                        legal.clear();
                        movegen::generate_legal_moves(&mut pos, &mut legal);

                        // Rule 8 precedence: 0 legal moves loses BEFORE insufficient material draw.
                        if legal.is_empty() {
                            state_ref[local].store(0, Ordering::Relaxed);
                            curr_ref.set(local);
                            continue;
                        }
                        if pos.is_insufficient_material() {
                            state_ref[local].store(DTM_DRAW, Ordering::Relaxed);
                            continue;
                        }

                        let mut min_win_zero = u16::MAX;
                        let mut max_loss_zero = 0u16;
                        let mut has_draw_zero = false;
                        quiet_targets.clear();

                        for &mv in legal.as_slice() {
                            let moved_piece = pos.piece_at(mv.from()).expect("legal move piece").1;
                            let is_cap_or_promo = mv.is_capture() || mv.is_promotion();
                            let is_pawn_push = !is_cap_or_promo && moved_piece == Piece::Pawn;

                            let undo = pos.make_move(mv);

                            if is_cap_or_promo || is_pawn_push {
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
                                } else if is_pawn_push {
                                    let flip = layout_ref.key.is_symmetric()
                                        && pos.side_to_move() == Color::Black;
                                    let cidx = layout_ref
                                        .encode_canonical_pos(&pos, flip)
                                        .expect("pawn push successor must encode");
                                    debug_assert!(cidx < slice_start);
                                    read_solved_dtm(dtm_ro, overflow_ro, cidx)
                                } else {
                                    child_tables.probe_dtm(&pos).unwrap_or_else(|| {
                                        panic!(
                                            "missing child DTM table while solving {} for {}",
                                            layout_ref.key,
                                            pos.to_fen()
                                        )
                                    })
                                };

                                match child.wdl {
                                    Wdl::Loss => {
                                        let d = child.dtm.saturating_add(1);
                                        if d < min_win_zero {
                                            min_win_zero = d;
                                        }
                                    }
                                    Wdl::Draw => {
                                        has_draw_zero = true;
                                    }
                                    Wdl::Win => {
                                        let d = child.dtm.saturating_add(1);
                                        if d > max_loss_zero {
                                            max_loss_zero = d;
                                        }
                                    }
                                    _ => unreachable!("DTM WDL must be Win, Draw, or Loss"),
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
                        rem_ref[local].store(q_count, Ordering::Relaxed);

                        let zb = if min_win_zero < u16::MAX {
                            min_win_zero
                        } else if has_draw_zero {
                            ZERO_DRAW
                        } else if max_loss_zero > 0 {
                            max_loss_zero
                        } else {
                            ZERO_NONE
                        };
                        *zb_slot = zb;

                        if q_count == 0 && zb == ZERO_DRAW {
                            state_ref[local].store(DTM_DRAW, Ordering::Relaxed);
                        } else if zb != ZERO_NONE && zb != ZERO_DRAW {
                            let idx = zb as usize;
                            if idx >= local_counts.len() {
                                local_counts.resize(idx + 1, 0);
                            }
                            local_counts[idx] += 1;
                        }
                    }

                    local_counts
                }));
            }

            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        let max_len = thread_counts.iter().map(Vec::len).max().unwrap_or(0);
        let mut scheduled_counts = vec![0u32; max_len];
        for lc in thread_counts {
            for (i, c) in lc.into_iter().enumerate() {
                scheduled_counts[i] += c;
            }
        }
        let max_scheduled_ply = scheduled_counts
            .iter()
            .rposition(|&c| c > 0)
            .unwrap_or(0) as u16;

        // ------------------------------------------------------------------
        // Pass 2: Ply-by-ply Exact DTM Retrograde BFS
        // ------------------------------------------------------------------
        let mut ply: u16 = 0;
        loop {
            assert!(ply < DTM_DRAW, "DTM exceeded u16 encoding range for {key}");

            let has_scheduled = (ply as usize) < scheduled_counts.len()
                && scheduled_counts[ply as usize] > 0;

            if ply & 1 == 0 {
                // Even ply: Loss frontier (checkmate/stalemate-loss in `ply` plies).
                if ply > 0 && has_scheduled {
                    inject_scheduled_losses(
                        slice_len,
                        threads,
                        ply,
                        &zero_bound,
                        &rem_quiet,
                        &state,
                        &curr,
                    );
                }
                if curr.is_empty() && ply >= max_scheduled_ply {
                    break;
                }
                if !curr.is_empty() {
                    propagate_losses_dtm(
                        &layout,
                        slice_start,
                        slice_end,
                        threads,
                        &curr,
                        &next,
                        &state,
                        ply + 1,
                    );
                }
            } else {
                // Odd ply: Win frontier (forced win in `ply` plies).
                if has_scheduled {
                    inject_scheduled_wins(
                        slice_len,
                        threads,
                        ply,
                        &zero_bound,
                        &state,
                        &curr,
                    );
                }
                if curr.is_empty() && ply >= max_scheduled_ply {
                    break;
                }
                if !curr.is_empty() {
                    propagate_wins_dtm(
                        &layout,
                        slice_start,
                        slice_end,
                        threads,
                        &curr,
                        &next,
                        &state,
                        &rem_quiet,
                        &zero_bound,
                        ply,
                    );
                }
            }

            std::mem::swap(&mut curr, &mut next);
            next.clear_all();
            ply += 1;
        }

        // ------------------------------------------------------------------
        // Finalize Slice -> Smooth & Pack into Whole-Table Buffers
        // ------------------------------------------------------------------
        for (local, st_atom) in state.iter().enumerate().take(slice_len) {
            let gidx = slice_start + local as u64;
            let raw = st_atom.load(Ordering::Relaxed);
            let out_byte = match raw {
                DTM_INVALID => last_valid_byte,
                DTM_UNDECIDED | DTM_DRAW => {
                    stats.valid_states += 1;
                    stats.draws += 1;
                    last_valid_byte = DTM_DRAW_U8;
                    DTM_DRAW_U8
                }
                d => {
                    stats.valid_states += 1;
                    if d & 1 == 1 {
                        stats.wins += 1;
                    } else {
                        stats.losses += 1;
                    }
                    if d > stats.max_dtm {
                        stats.max_dtm = d;
                    }
                    if d >= 254 {
                        dtm_overflow.push((gidx, d));
                        DTM_OVERFLOW_U8
                    } else {
                        let b = (d + 1) as u8;
                        last_valid_byte = b;
                        b
                    }
                }
            };
            dtm_u8[gidx as usize] = out_byte;
        }
    }

    SolvedDtmTable {
        key,
        num_states,
        dtm_u8,
        dtm_overflow,
        stats,
    }
}

fn reset_slice_dtm(
    slice_len: usize,
    threads: usize,
    state: &[AtomicU16],
    rem_quiet: &[AtomicU8],
    zero_bound: &mut [u16],
) {
    let chunk = slice_len.div_ceil(threads).max(1);
    thread::scope(|scope| {
        for (tid, zb_chunk) in zero_bound[..slice_len].chunks_mut(chunk).enumerate() {
            let start = tid * chunk;
            let state_ref = &state[start..start + zb_chunk.len()];
            let rem_ref = &rem_quiet[start..start + zb_chunk.len()];
            scope.spawn(move || {
                for i in 0..zb_chunk.len() {
                    state_ref[i].store(DTM_UNDECIDED, Ordering::Relaxed);
                    rem_ref[i].store(0, Ordering::Relaxed);
                    zb_chunk[i] = ZERO_NONE;
                }
            });
        }
    });
}

fn inject_scheduled_losses(
    slice_len: usize,
    threads: usize,
    ply: u16,
    zero_bound: &[u16],
    rem_quiet: &[AtomicU8],
    state: &[AtomicU16],
    curr: &AtomicBitset,
) {
    let chunk = slice_len.div_ceil(threads).max(1);
    thread::scope(|scope| {
        for (tid, zb_chunk) in zero_bound[..slice_len].chunks(chunk).enumerate() {
            let start = tid * chunk;
            let state_ref = &state[start..start + zb_chunk.len()];
            let rem_ref = &rem_quiet[start..start + zb_chunk.len()];
            scope.spawn(move || {
                for (i, &zb) in zb_chunk.iter().enumerate() {
                    if zb == ply
                        && rem_ref[i].load(Ordering::Relaxed) == 0
                        && state_ref[i].load(Ordering::Relaxed) == DTM_UNDECIDED
                    {
                        state_ref[i].store(ply, Ordering::Relaxed);
                        curr.set(start + i);
                    }
                }
            });
        }
    });
}

fn inject_scheduled_wins(
    slice_len: usize,
    threads: usize,
    ply: u16,
    zero_bound: &[u16],
    state: &[AtomicU16],
    curr: &AtomicBitset,
) {
    let chunk = slice_len.div_ceil(threads).max(1);
    thread::scope(|scope| {
        for (tid, zb_chunk) in zero_bound[..slice_len].chunks(chunk).enumerate() {
            let start = tid * chunk;
            let state_ref = &state[start..start + zb_chunk.len()];
            scope.spawn(move || {
                for (i, &zb) in zb_chunk.iter().enumerate() {
                    if zb == ply && state_ref[i].load(Ordering::Relaxed) == DTM_UNDECIDED {
                        state_ref[i].store(ply, Ordering::Relaxed);
                        curr.set(start + i);
                    }
                }
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn propagate_losses_dtm(
    layout: &TableLayout,
    slice_start: u64,
    slice_end: u64,
    threads: usize,
    loss_frontier: &AtomicBitset,
    win_next: &AtomicBitset,
    state: &[AtomicU16],
    target_ply: u16,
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
                            if state[pi].load(Ordering::Relaxed) == DTM_UNDECIDED
                                && state[pi]
                                    .compare_exchange(
                                        DTM_UNDECIDED,
                                        target_ply,
                                        Ordering::AcqRel,
                                        Ordering::Relaxed,
                                    )
                                    .is_ok()
                            {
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
fn propagate_wins_dtm(
    layout: &TableLayout,
    slice_start: u64,
    slice_end: u64,
    threads: usize,
    win_frontier: &AtomicBitset,
    loss_next: &AtomicBitset,
    state: &[AtomicU16],
    rem_quiet: &[AtomicU8],
    zero_bound: &[u16],
    ply: u16,
) {
    let slice_len = (slice_end - slice_start) as usize;
    let num_words = slice_len.div_ceil(64);
    let words_per_thread = num_words.div_ceil(threads).max(1);
    let next_ply = ply + 1;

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
                            if state[pi].load(Ordering::Acquire) != DTM_UNDECIDED {
                                continue;
                            }
                            let prev = rem_quiet[pi].fetch_sub(1, Ordering::AcqRel);
                            if prev == 1 {
                                let zb = zero_bound[pi];
                                if zb == ZERO_DRAW {
                                    state[pi].store(DTM_DRAW, Ordering::Release);
                                } else if zb == ZERO_NONE || zb <= next_ply {
                                    // Losing distance is `max(next_ply, max_loss_zero)`.
                                    // Note: odd `zb` (winning zero move) would already have been injected
                                    // at `zb <= ply`, or will be injected later if `zb > next_ply`.
                                    if zb == ZERO_NONE || (zb & 1 == 0 && zb <= next_ply) {
                                        state[pi].store(next_ply, Ordering::Release);
                                        loss_next.set(pi);
                                    }
                                }
                                // If `zb` is an even ply > next_ply, it stays UNDECIDED until `inject_scheduled_losses` at `ply = zb`.
                                // If `zb` is an odd ply > next_ply, it stays UNDECIDED until `inject_scheduled_wins` at `ply = zb`.
                            }
                        }
                    }
                }
            });
        }
    });
}
