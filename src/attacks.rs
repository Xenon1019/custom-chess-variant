use crate::types::{Bitboard, Color, Square};
use crate::variant::KNIGHT_STEPS;

/// Entry in directional knight tables: target/origin square plus its 2-square blocker mask.
/// For `KNIGHT_MOVES_FROM[origin]`: `sq` is the destination; `blockers` are `{origin+s1, origin+s2}`.
/// For `KNIGHT_ATTACKERS_TO[target]`: `sq` is the attacker origin; `blockers` are `{origin+s1, origin+s2}`.
#[derive(Copy, Clone, Debug)]
struct KnightEntry {
    sq: Square,
    blockers: Bitboard,
}

#[derive(Copy, Clone, Debug)]
struct KnightTable {
    entries: [KnightEntry; 8],
    len: usize,
}

const EMPTY_KNIGHT_ENTRY: KnightEntry = KnightEntry {
    sq: Square::from_index_unchecked(0),
    blockers: Bitboard::EMPTY,
};

const fn build_knight_moves_from() -> [KnightTable; 64] {
    let mut table = [KnightTable {
        entries: [EMPTY_KNIGHT_ENTRY; 8],
        len: 0,
    }; 64];
    let mut idx = 0u8;
    while idx < 64 {
        let origin = Square::from_index_unchecked(idx);
        let mut len = 0usize;
        let mut s = 0usize;
        while s < 8 {
            let (step1, step2, dest_off) = KNIGHT_STEPS[s];
            if let (Some(i1), Some(i2), Some(dest)) = (
                origin.try_offset(step1.0, step1.1),
                origin.try_offset(step2.0, step2.1),
                origin.try_offset(dest_off.0, dest_off.1),
            ) {
                let blockers = Bitboard(i1.bit().0 | i2.bit().0);
                table[idx as usize].entries[len] = KnightEntry { sq: dest, blockers };
                len += 1;
            }
            s += 1;
        }
        table[idx as usize].len = len;
        idx += 1;
    }
    table
}

/// Builds the **reverse** knight attack table.
/// Because orthogonal 2-then-1 is asymmetric (`a1->c2` checks `{b1,c1}`, `c2->a1` checks `{b2,a2}`),
/// attack/check queries MUST use this table rather than `KNIGHT_MOVES_FROM`.
const fn build_knight_attackers_to() -> [KnightTable; 64] {
    let mut table = [KnightTable {
        entries: [EMPTY_KNIGHT_ENTRY; 8],
        len: 0,
    }; 64];
    let mut idx = 0u8;
    while idx < 64 {
        let target = Square::from_index_unchecked(idx);
        let mut len = 0usize;
        let mut s = 0usize;
        while s < 8 {
            let (step1, step2, dest_off) = KNIGHT_STEPS[s];
            if let Some(origin) = target.try_offset(-dest_off.0, -dest_off.1) {
                if let (Some(i1), Some(i2)) = (
                    origin.try_offset(step1.0, step1.1),
                    origin.try_offset(step2.0, step2.1),
                ) {
                    let blockers = Bitboard(i1.bit().0 | i2.bit().0);
                    table[idx as usize].entries[len] = KnightEntry {
                        sq: origin,
                        blockers,
                    };
                    len += 1;
                }
            }
            s += 1;
        }
        table[idx as usize].len = len;
        idx += 1;
    }
    table
}

const fn build_king_attacks() -> [Bitboard; 64] {
    const DIRS: [(i8, i8); 8] = [
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ];
    let mut table = [Bitboard::EMPTY; 64];
    let mut idx = 0u8;
    while idx < 64 {
        let sq = Square::from_index_unchecked(idx);
        let mut mask = 0u64;
        let mut d = 0usize;
        while d < 8 {
            if let Some(t) = sq.try_offset(DIRS[d].0, DIRS[d].1) {
                mask |= t.bit().0;
            }
            d += 1;
        }
        table[idx as usize] = Bitboard(mask);
        idx += 1;
    }
    table
}

const fn build_pawn_attacks() -> [[Bitboard; 64]; 2] {
    let mut table = [[Bitboard::EMPTY; 64]; 2];
    let mut idx = 0u8;
    while idx < 64 {
        let sq = Square::from_index_unchecked(idx);
        let mut w = 0u64;
        if let Some(t) = sq.try_offset(-1, 1) {
            w |= t.bit().0;
        }
        if let Some(t) = sq.try_offset(1, 1) {
            w |= t.bit().0;
        }
        let mut b = 0u64;
        if let Some(t) = sq.try_offset(-1, -1) {
            b |= t.bit().0;
        }
        if let Some(t) = sq.try_offset(1, -1) {
            b |= t.bit().0;
        }
        table[Color::White.index()][idx as usize] = Bitboard(w);
        table[Color::Black.index()][idx as usize] = Bitboard(b);
        idx += 1;
    }
    table
}

/// Direction indices for `RAYS`:
/// Positive rays (use `lsb`): 0=N, 1=E, 2=NE, 3=NW
/// Negative rays (use `msb`): 4=S, 5=W, 6=SE, 7=SW
const RAY_DIRS: [(i8, i8); 8] = [
    (0, 1),
    (1, 0),
    (1, 1),
    (-1, 1),
    (0, -1),
    (-1, 0),
    (1, -1),
    (-1, -1),
];

const fn build_rays() -> [[Bitboard; 64]; 8] {
    let mut table = [[Bitboard::EMPTY; 64]; 8];
    let mut dir = 0usize;
    while dir < 8 {
        let (df, dr) = RAY_DIRS[dir];
        let mut idx = 0u8;
        while idx < 64 {
            let mut cur = Square::from_index_unchecked(idx);
            let mut mask = 0u64;
            while let Some(next) = cur.try_offset(df, dr) {
                mask |= next.bit().0;
                cur = next;
            }
            table[dir][idx as usize] = Bitboard(mask);
            idx += 1;
        }
        dir += 1;
    }
    table
}

static KNIGHT_MOVES_FROM: [KnightTable; 64] = build_knight_moves_from();
static KNIGHT_ATTACKERS_TO: [KnightTable; 64] = build_knight_attackers_to();
static KING_ATTACKS: [Bitboard; 64] = build_king_attacks();
static PAWN_ATTACKS: [[Bitboard; 64]; 2] = build_pawn_attacks();
static RAYS: [[Bitboard; 64]; 8] = build_rays();

/// Legal knight destination squares from `origin` given board occupancy.
/// Do NOT use this to test whether `origin` is attacked by a knight; use `knight_attackers_to`.
#[inline]
pub fn knight_attacks(origin: Square, occ: Bitboard) -> Bitboard {
    let table = &KNIGHT_MOVES_FROM[origin.index()];
    let mut mask = 0u64;
    for entry in &table.entries[..table.len] {
        if (entry.blockers & occ).is_empty() {
            mask |= entry.sq.bit().0;
        }
    }
    Bitboard(mask)
}

/// Squares from which an enemy knight can legally attack `target` given board occupancy.
#[inline]
pub fn knight_attackers_to(target: Square, occ: Bitboard) -> Bitboard {
    let table = &KNIGHT_ATTACKERS_TO[target.index()];
    let mut mask = 0u64;
    for entry in &table.entries[..table.len] {
        if (entry.blockers & occ).is_empty() {
            mask |= entry.sq.bit().0;
        }
    }
    Bitboard(mask)
}

#[inline]
pub fn king_attacks(sq: Square) -> Bitboard {
    KING_ATTACKS[sq.index()]
}

#[inline]
pub fn pawn_attacks(color: Color, sq: Square) -> Bitboard {
    PAWN_ATTACKS[color.index()][sq.index()]
}

#[inline]
fn ray_attacks_pos(dir: usize, sq: Square, occ: Bitboard) -> Bitboard {
    let ray = RAYS[dir][sq.index()];
    let blockers = ray & occ;
    if let Some(first) = blockers.lsb() {
        ray ^ RAYS[dir][first.index()]
    } else {
        ray
    }
}

#[inline]
fn ray_attacks_neg(dir: usize, sq: Square, occ: Bitboard) -> Bitboard {
    let ray = RAYS[dir][sq.index()];
    let blockers = ray & occ;
    if let Some(first) = blockers.msb() {
        ray ^ RAYS[dir][first.index()]
    } else {
        ray
    }
}

#[inline]
pub fn bishop_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    ray_attacks_pos(2, sq, occ)
        | ray_attacks_pos(3, sq, occ)
        | ray_attacks_neg(6, sq, occ)
        | ray_attacks_neg(7, sq, occ)
}

#[inline]
pub fn rook_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    ray_attacks_pos(0, sq, occ)
        | ray_attacks_pos(1, sq, occ)
        | ray_attacks_neg(4, sq, occ)
        | ray_attacks_neg(5, sq, occ)
}

#[inline]
pub fn queen_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    bishop_attacks(sq, occ) | rook_attacks(sq, occ)
}
