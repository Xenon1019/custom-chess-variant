use std::mem::size_of;

use crate::moves::Move;
use crate::search::MATE_THRESHOLD;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Bound {
    None = 0,
    Exact = 1,
    Lower = 2,
    Upper = 3,
}

impl Bound {
    #[inline]
    const fn from_u8(v: u8) -> Bound {
        match v & 0x3 {
            1 => Bound::Exact,
            2 => Bound::Lower,
            3 => Bound::Upper,
            _ => Bound::None,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TTProbe {
    pub best_move: Move,
    pub score: i32,
    pub depth: u8,
    pub bound: Bound,
}

#[derive(Copy, Clone, Debug, Default)]
struct TTEntry {
    key: u64,
    best_move: Move,
    score: i16,
    depth: u8,
    /// Bits 0..2 = `Bound`, bits 2..8 = generation (0..63).
    flags: u8,
}

impl TTEntry {
    #[inline]
    const fn bound(self) -> Bound {
        Bound::from_u8(self.flags)
    }

    #[inline]
    const fn generation(self) -> u8 {
        self.flags >> 2
    }

    #[inline]
    const fn pack_flags(bound: Bound, generation: u8) -> u8 {
        (bound as u8) | ((generation & 0x3F) << 2)
    }
}

pub struct TranspositionTable {
    entries: Vec<TTEntry>,
    mask: usize,
    generation: u8,
}

impl TranspositionTable {
    pub fn new_mb(mb: usize) -> Self {
        let count = compute_entry_count(mb);
        Self {
            entries: vec![TTEntry::default(); count],
            mask: count - 1,
            generation: 0,
        }
    }

    pub fn resize_mb(&mut self, mb: usize) {
        let count = compute_entry_count(mb);
        self.entries = vec![TTEntry::default(); count];
        self.mask = count - 1;
        self.generation = 0;
    }

    pub fn clear(&mut self) {
        self.entries.fill(TTEntry::default());
        self.generation = 0;
    }

    #[inline]
    pub fn new_search(&mut self) {
        self.generation = (self.generation + 1) & 0x3F;
    }

    /// Approximate table fill ratio in permille (0..=1000) from the first 1000 entries.
    pub fn hashfull_permille(&self) -> u32 {
        let sample = self.entries.len().min(1000);
        if sample == 0 {
            return 0;
        }
        let used = self.entries[..sample]
            .iter()
            .filter(|e| e.bound() != Bound::None && e.generation() == self.generation)
            .count();
        ((used * 1000) / sample) as u32
    }

    #[inline]
    pub fn probe(&self, hash: u64, ply: u32) -> Option<TTProbe> {
        let entry = self.entries[(hash as usize) & self.mask];
        if entry.bound() == Bound::None || entry.key != hash {
            return None;
        }
        Some(TTProbe {
            best_move: entry.best_move,
            score: score_from_tt(entry.score as i32, ply),
            depth: entry.depth,
            bound: entry.bound(),
        })
    }

    #[inline]
    pub fn store(
        &mut self,
        hash: u64,
        best_move: Move,
        score: i32,
        depth: u8,
        bound: Bound,
        ply: u32,
    ) {
        let idx = (hash as usize) & self.mask;
        let existing = self.entries[idx];

        let same_key = existing.bound() != Bound::None && existing.key == hash;
        let replace = existing.bound() == Bound::None
            || existing.generation() != self.generation
            || bound == Bound::Exact
            || depth >= existing.depth;

        if !replace {
            return;
        }

        let stored_move = if !best_move.is_none() {
            best_move
        } else if same_key {
            existing.best_move
        } else {
            Move::NONE
        };

        self.entries[idx] = TTEntry {
            key: hash,
            best_move: stored_move,
            score: score_to_tt(score, ply) as i16,
            depth,
            flags: TTEntry::pack_flags(bound, self.generation),
        };
    }
}

#[inline]
fn compute_entry_count(mb: usize) -> usize {
    let clamped_mb = mb.clamp(1, 1024);
    let bytes = clamped_mb * 1024 * 1024;
    let raw = (bytes / size_of::<TTEntry>()).max(1024);
    let pow2 = raw.next_power_of_two();
    if pow2 > raw {
        (pow2 >> 1).max(1024)
    } else {
        pow2
    }
}

#[inline]
const fn score_to_tt(score: i32, ply: u32) -> i32 {
    if score >= MATE_THRESHOLD {
        score + ply as i32
    } else if score <= -MATE_THRESHOLD {
        score - ply as i32
    } else {
        score
    }
}

#[inline]
const fn score_from_tt(score: i32, ply: u32) -> i32 {
    if score >= MATE_THRESHOLD {
        score - ply as i32
    } else if score <= -MATE_THRESHOLD {
        score + ply as i32
    } else {
        score
    }
}
