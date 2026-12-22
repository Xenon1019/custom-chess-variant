use std::sync::OnceLock;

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

const BISHOP_DIRS: [(i8, i8); 4] = [(1, 1), (-1, 1), (1, -1), (-1, -1)];
const ROOK_DIRS: [(i8, i8); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];

// Precomputed collision-free fancy magic multipliers (5,248 bishop + 102,400 rook entries).
// Attack tables themselves are built lazily at runtime in `OnceLock` to keep WASM binaries tiny.
const BISHOP_TABLE_SIZE: usize = 5248;
const ROOK_TABLE_SIZE: usize = 102_400;

const BISHOP_MAGICS: [u64; 64] = [
    0x0002100208010021, 0x0e30020204042a02, 0xd044011222010008, 0x8011040081201000,
    0x0002021080040202, 0x0014410840000800, 0xc01a010461043900, 0x0280820890010800,
    0x00206850040841c0, 0x0008080208004911, 0x422089241b020044, 0xa2000e0a02001000,
    0x0300285840400824, 0x0240011012110480, 0x2000030818020a00, 0x0000c0420a500209,
    0x1010014204080090, 0x2028085009a80090, 0x0048020102042200, 0x1012000422020000,
    0x0801000820080210, 0x0000402a08200400, 0x0013000288013001, 0x010b000020882400,
    0x5220111006940808, 0x5010880490020080, 0x0008180004022020, 0x0f02008208008002,
    0x0801001085004001, 0x0010202001008820, 0x0081087002080402, 0x400c088401104100,
    0x0850486101081221, 0x0001104240900410, 0x0050808580100c00, 0x4029080800020a00,
    0x0040050011650040, 0x002d100302818040, 0x0002060414024420, 0x00020202001a4450,
    0x6002080240130809, 0x4004112410000202, 0x0282030402010100, 0x8800012018010501,
    0x8040a06008820101, 0x1042909101011600, 0x0012100922040900, 0x0404082041004040,
    0x0004016108201050, 0x00002c0108081220, 0x0018010041504001, 0x0c000c0205040040,
    0x60080210c2020000, 0x0000102001210003, 0x44a0041044832000, 0x41082801085201a4,
    0x0012004a00a42000, 0x01c2020046083420, 0x0124400080480800, 0x0001011800411080,
    0x40240920a8030411, 0x00e0000504080a04, 0x2000202244080488, 0x1108901000802080,
];

const ROOK_MAGICS: [u64; 64] = [
    0x0200102080460100, 0x4040100020004004, 0x0880081000802005, 0x0480100008000481,
    0x0200082002001004, 0x0500020100040008, 0x4100020000810004, 0x4080024a8002a500,
    0x0160800080204000, 0x0000804000200080, 0x0090802000100084, 0x1000808010000800,
    0x0029800802800400, 0x8006000402000810, 0x0002002801248200, 0x0001003205804100,
    0x201120800c80c008, 0x0c00868020084000, 0x0000110020084100, 0x00020a0042002010,
    0x0004110004080100, 0x4400808004000200, 0x0422004080400100, 0x0081420000408104,
    0x2080401080002089, 0x0010004040002000, 0x0010002020080400, 0x0010002100081100,
    0x028a002200041008, 0x4124000202001008, 0x0204028400110830, 0xa840404200010084,
    0x1080002000400049, 0x0000400080802004, 0x0000200080801000, 0x0010048010800800,
    0x8001019085000800, 0x0402000812001065, 0x0002c20104001008, 0x1002008042000401,
    0x0940804000218010, 0x2000400020008080, 0x0c00110020010040, 0x0006c0a00a020010,
    0x0214000800048080, 0x2002010408020010, 0x1000020110040008, 0x0100042040820001,
    0x2900800020c01380, 0x4031004a04802200, 0x0001822000100480, 0x0002041020084200,
    0x2800080004008280, 0x0000040002008080, 0x0000900208014400, 0x4001000082004100,
    0x0401001020800041, 0x1823048040001021, 0x0200402000090011, 0x1803002004081001,
    0x1002001108200402, 0x0802000801100402, 0xc610480102103084, 0x4108002480441102,
];

#[derive(Copy, Clone, Debug, Default)]
struct MagicEntry {
    mask: u64,
    magic: u64,
    offset: u32,
    shift: u8,
}

type BbMatrix = Box<[[Bitboard; 64]; 64]>;

struct MagicTables {
    bishop_entries: [MagicEntry; 64],
    bishop_attacks: Box<[u64]>,
    rook_entries: [MagicEntry; 64],
    rook_attacks: Box<[u64]>,
    between: BbMatrix,
    line: BbMatrix,
}

fn slider_mask(sq: Square, dirs: &[(i8, i8); 4]) -> u64 {
    let mut mask = 0u64;
    for &(df, dr) in dirs {
        let mut cur = sq;
        while let Some(next) = cur.try_offset(df, dr) {
            if next.try_offset(df, dr).is_some() {
                mask |= next.bit().0;
            }
            cur = next;
        }
    }
    mask
}

fn slider_attacks_slow(sq: Square, occ: u64, dirs: &[(i8, i8); 4]) -> u64 {
    let mut att = 0u64;
    for &(df, dr) in dirs {
        let mut cur = sq;
        while let Some(next) = cur.try_offset(df, dr) {
            let b = next.bit().0;
            att |= b;
            if (occ & b) != 0 {
                break;
            }
            cur = next;
        }
    }
    att
}

fn init_slider_table(
    magics: &[u64; 64],
    dirs: &[(i8, i8); 4],
    total_size: usize,
) -> ([MagicEntry; 64], Box<[u64]>) {
    let mut entries = [MagicEntry::default(); 64];
    let mut attacks = vec![0u64; total_size].into_boxed_slice();
    let mut offset = 0usize;

    for sq in Square::ALL {
        let mask = slider_mask(sq, dirs);
        let bits = mask.count_ones();
        let shift = (64 - bits) as u8;
        let size = 1usize << bits;
        let magic = magics[sq.index()];

        entries[sq.index()] = MagicEntry {
            mask,
            magic,
            offset: offset as u32,
            shift,
        };

        let mut sub = 0u64;
        loop {
            let idx = offset + ((sub.wrapping_mul(magic)) >> shift) as usize;
            let att = slider_attacks_slow(sq, sub, dirs);
            debug_assert!(attacks[idx] == 0 || attacks[idx] == att, "magic collision");
            attacks[idx] = att;
            sub = sub.wrapping_sub(mask) & mask;
            if sub == 0 {
                break;
            }
        }

        offset += size;
    }

    debug_assert_eq!(offset, total_size);
    (entries, attacks)
}

fn boxed_bb_matrix() -> BbMatrix {
    vec![[Bitboard::EMPTY; 64]; 64]
        .into_boxed_slice()
        .try_into()
        .expect("bb matrix length matches 64")
}

fn build_between_and_line() -> (BbMatrix, BbMatrix) {
    let mut between = boxed_bb_matrix();
    let mut line = boxed_bb_matrix();

    for a in Square::ALL {
        let af = a.file() as i8;
        let ar = a.rank() as i8;
        for b in Square::ALL {
            if a == b {
                continue;
            }
            let df_raw = b.file() as i8 - af;
            let dr_raw = b.rank() as i8 - ar;
            let is_aligned = df_raw == 0 || dr_raw == 0 || df_raw.abs() == dr_raw.abs();
            if !is_aligned {
                continue;
            }
            let df = df_raw.signum();
            let dr = dr_raw.signum();

            // Squares strictly between `a` and `b`.
            let mut btw = 0u64;
            let mut cur = a;
            while let Some(next) = cur.try_offset(df, dr) {
                if next == b {
                    break;
                }
                btw |= next.bit().0;
                cur = next;
            }
            between[a.index()][b.index()] = Bitboard(btw);

            // Full line passing through `a` and `b`.
            let mut ln = a.bit().0;
            let mut fwd = a;
            while let Some(next) = fwd.try_offset(df, dr) {
                ln |= next.bit().0;
                fwd = next;
            }
            let mut bwd = a;
            while let Some(prev) = bwd.try_offset(-df, -dr) {
                ln |= prev.bit().0;
                bwd = prev;
            }
            line[a.index()][b.index()] = Bitboard(ln);
        }
    }

    (between, line)
}

fn magic_tables() -> &'static MagicTables {
    static MAGIC_TABLES: OnceLock<Box<MagicTables>> = OnceLock::new();
    MAGIC_TABLES.get_or_init(|| {
        let (bishop_entries, bishop_attacks) =
            init_slider_table(&BISHOP_MAGICS, &BISHOP_DIRS, BISHOP_TABLE_SIZE);
        let (rook_entries, rook_attacks) =
            init_slider_table(&ROOK_MAGICS, &ROOK_DIRS, ROOK_TABLE_SIZE);
        let (between, line) = build_between_and_line();
        Box::new(MagicTables {
            bishop_entries,
            bishop_attacks,
            rook_entries,
            rook_attacks,
            between,
            line,
        })
    })
}

static KNIGHT_MOVES_FROM: [KnightTable; 64] = build_knight_moves_from();
static KNIGHT_ATTACKERS_TO: [KnightTable; 64] = build_knight_attackers_to();
static KING_ATTACKS: [Bitboard; 64] = build_king_attacks();
static PAWN_ATTACKS: [[Bitboard; 64]; 2] = build_pawn_attacks();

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

/// Union of 2-square intermediate blocker masks for all `enemy_knights` geometrically aimed at `target`.
/// Used for Vanguard-safe fast legality checks (moving off any square here can unblock a knight check).
#[inline]
pub fn knight_blockers_to(target: Square, enemy_knights: Bitboard) -> Bitboard {
    let table = &KNIGHT_ATTACKERS_TO[target.index()];
    let mut mask = 0u64;
    for entry in &table.entries[..table.len] {
        if enemy_knights.contains(entry.sq) {
            mask |= entry.blockers.0;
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
pub fn between_bb(a: Square, b: Square) -> Bitboard {
    magic_tables().between[a.index()][b.index()]
}

#[inline]
pub fn line_bb(a: Square, b: Square) -> Bitboard {
    magic_tables().line[a.index()][b.index()]
}

#[inline]
pub fn bishop_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    let tables = magic_tables();
    let entry = tables.bishop_entries[sq.index()];
    let idx = entry.offset as usize
        + (((occ.0 & entry.mask).wrapping_mul(entry.magic)) >> entry.shift) as usize;
    Bitboard(tables.bishop_attacks[idx])
}

#[inline]
pub fn rook_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    let tables = magic_tables();
    let entry = tables.rook_entries[sq.index()];
    let idx = entry.offset as usize
        + (((occ.0 & entry.mask).wrapping_mul(entry.magic)) >> entry.shift) as usize;
    Bitboard(tables.rook_attacks[idx])
}

#[inline]
pub fn queen_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    bishop_attacks(sq, occ) | rook_attacks(sq, occ)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_bitboards_match_ray_reference_exhaustively() {
        let mut bishop_checks = 0usize;
        let mut rook_checks = 0usize;

        for sq in Square::ALL {
            let b_mask = slider_mask(sq, &BISHOP_DIRS);
            let mut sub = 0u64;
            loop {
                let got = bishop_attacks(sq, Bitboard(sub)).0;
                let expected = slider_attacks_slow(sq, sub, &BISHOP_DIRS);
                assert_eq!(got, expected, "bishop mismatch at {sq} occ={sub:#x}");
                bishop_checks += 1;
                sub = sub.wrapping_sub(b_mask) & b_mask;
                if sub == 0 {
                    break;
                }
            }

            let r_mask = slider_mask(sq, &ROOK_DIRS);
            let mut sub = 0u64;
            loop {
                let got = rook_attacks(sq, Bitboard(sub)).0;
                let expected = slider_attacks_slow(sq, sub, &ROOK_DIRS);
                assert_eq!(got, expected, "rook mismatch at {sq} occ={sub:#x}");
                rook_checks += 1;
                sub = sub.wrapping_sub(r_mask) & r_mask;
                if sub == 0 {
                    break;
                }
            }
        }

        assert_eq!(bishop_checks, BISHOP_TABLE_SIZE);
        assert_eq!(rook_checks, ROOK_TABLE_SIZE);
    }

    #[test]
    fn between_line_and_knight_blockers_are_exact() {
        let a1 = Square::from_algebraic("a1").unwrap();
        let d4 = Square::from_algebraic("d4").unwrap();
        let b2 = Square::from_algebraic("b2").unwrap();
        let c3 = Square::from_algebraic("c3").unwrap();
        let c2 = Square::from_algebraic("c2").unwrap();

        assert_eq!(between_bb(a1, d4), b2.bit() | c3.bit());
        assert_eq!(between_bb(a1, c2), Bitboard::EMPTY);
        assert!(line_bb(a1, d4).contains(a1));
        assert!(line_bb(a1, d4).contains(d4));
        assert_eq!(line_bb(a1, c2), Bitboard::EMPTY);

        // Asymmetric knight blocker check: c2 -> a1 uses {b2, a2}, NOT {b1, c1}.
        let a2 = Square::from_algebraic("a2").unwrap();
        assert_eq!(knight_blockers_to(a1, c2.bit()), b2.bit() | a2.bit());
        // Reverse: a1 -> c2 uses {b1, c1}.
        let b1 = Square::from_algebraic("b1").unwrap();
        let c1 = Square::from_algebraic("c1").unwrap();
        assert_eq!(knight_blockers_to(c2, a1.bit()), b1.bit() | c1.bit());
    }
}