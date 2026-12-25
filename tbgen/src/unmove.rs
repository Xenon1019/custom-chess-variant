use vanguard::attacks;
use vanguard::board::Position;
use vanguard::tb::{DecodedState, TableLayout};
use vanguard::types::{Bitboard, Color, Piece, Square};

/// Enumerates deduplicated canonical local indices (relative to `slice_start`) of all valid
/// board positions `P` inside `[slice_start, slice_end)` that have a legal quiet non-pawn
/// move `P -> Q`.
///
/// Enforces Vanguard Rule 3 (asymmetric orthogonal 2-then-1 knights via `knight_attackers_to`).
/// Pawn pushes are zeroing moves resolved forward from slice `S` to `S - 1`, so `unmove` only
/// generates non-pawn quiet predecessors.
pub fn quiet_predecessors(
    layout: &TableLayout,
    slice_start: u64,
    slice_end: u64,
    q_decoded: &DecodedState,
    q_pos: &Position,
    out: &mut Vec<u32>,
) {
    out.clear();
    let occ_q = q_pos.occupancy();
    let mover = q_decoded.stm.opposite();
    let opp = q_decoded.stm;

    let p_flip = layout.key.is_symmetric() && mover == Color::Black;

    // 1. Unmove `mover`'s King.
    let (mover_king, opp_king) = match mover {
        Color::White => (q_decoded.wk, q_decoded.bk),
        Color::Black => (q_decoded.bk, q_decoded.wk),
    };
    let forbidden_king_zone = attacks::king_attacks(opp_king) | opp_king.bit();
    let king_origins = attacks::king_attacks(mover_king) & !occ_q & !forbidden_king_zone;
    for orig in king_origins {
        let mut p_dec = *q_decoded;
        match mover {
            Color::White => p_dec.wk = orig,
            Color::Black => p_dec.bk = orig,
        }
        p_dec.stm = mover;
        p_dec.is_canonical = true;
        if let Some(p_pos) = p_dec.to_position() {
            if let Some(idx) = layout.encode_canonical_pos(&p_pos, p_flip) {
                debug_assert!(
                    idx >= slice_start && idx < slice_end,
                    "quiet king unmove escaped S-slice: {idx} not in {slice_start}..{slice_end}"
                );
                out.push((idx - slice_start) as u32);
            }
        }
    }

    // 2. Unmove each non-pawn piece belonging to `mover`.
    for pi in 0..q_decoded.num_pieces {
        let (c, pc, dest) = q_decoded.pieces[pi];
        if c != mover || pc == Piece::Pawn {
            continue;
        }
        let occ_without_dest = Bitboard(occ_q.0 ^ dest.bit().0);
        let origins = match pc {
            Piece::Rook => attacks::rook_attacks(dest, occ_q) & !occ_q,
            Piece::Bishop => attacks::bishop_attacks(dest, occ_q) & !occ_q,
            Piece::Queen => attacks::queen_attacks(dest, occ_q) & !occ_q,
            // Rule 3: asymmetric 2-then-1 knight reverse lookup MUST use `knight_attackers_to`!
            Piece::Knight => attacks::knight_attackers_to(dest, occ_without_dest) & !occ_q,
            Piece::Pawn | Piece::King => unreachable!(),
        };

        for orig in origins {
            let mut p_dec = *q_decoded;
            p_dec.pieces[pi] = (c, pc, orig);
            p_dec.stm = mover;
            p_dec.is_canonical = true;
            if let Some(p_pos) = p_dec.to_position() {
                if let Some(idx) = layout.encode_canonical_pos(&p_pos, p_flip) {
                    debug_assert!(
                        idx >= slice_start && idx < slice_end,
                        "quiet piece unmove escaped S-slice: {idx} not in {slice_start}..{slice_end}"
                    );
                    out.push((idx - slice_start) as u32);
                }
            }
        }
    }

    let _ = opp;
    out.sort_unstable();
    out.dedup();
}

/// Helper for tests: collects deduplicated quiet non-pawn successor local indices from `p_pos`.
pub fn quiet_successors_forward(
    layout: &TableLayout,
    slice_start: u64,
    slice_end: u64,
    p_pos: &mut Position,
    out: &mut Vec<u32>,
) {
    out.clear();
    let legal = p_pos.legal_moves();
    for &mv in legal.as_slice() {
        if mv.is_capture() || mv.is_promotion() {
            continue;
        }
        let Some((_, pc)) = p_pos.piece_at(mv.from()) else {
            continue;
        };
        if pc == Piece::Pawn {
            continue;
        }
        let undo = p_pos.make_move(mv);
        let flip = layout.key.is_symmetric() && p_pos.side_to_move() == Color::Black;
        let idx = layout
            .encode_canonical_pos(p_pos, flip)
            .expect("quiet successor must encode");
        debug_assert!(idx >= slice_start && idx < slice_end);
        out.push((idx - slice_start) as u32);
        p_pos.unmake_move(mv, undo);
    }
    out.sort_unstable();
    out.dedup();
}

#[allow(dead_code)]
#[inline]
fn _square_touch(_: Square) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use vanguard::tb::{decode_state, table_layout, MaterialKey};

    fn assert_graph_isomorphism(table_name: &str) {
        let key = MaterialKey::from_name(table_name).unwrap();
        let layout = table_layout(key);

        for &(_s, start, end) in &layout.slice_ranges {
            let mut fwd_edges: HashSet<(u32, u32)> = HashSet::new();
            let mut rev_edges: HashSet<(u32, u32)> = HashSet::new();
            let mut buf = Vec::with_capacity(64);

            for gidx in start..end {
                let local = (gidx - start) as u32;
                let dec = decode_state(&layout, gidx);
                let Some(mut pos) = dec.to_position() else {
                    continue;
                };
                quiet_successors_forward(&layout, start, end, &mut pos, &mut buf);
                for &q in &buf {
                    fwd_edges.insert((local, q));
                }
                quiet_predecessors(&layout, start, end, &dec, &pos, &mut buf);
                for &p in &buf {
                    rev_edges.insert((p, local));
                }
            }

            assert_eq!(
                fwd_edges.len(),
                rev_edges.len(),
                "edge count mismatch on {table_name}"
            );
            assert_eq!(
                fwd_edges, rev_edges,
                "forward vs unmove edge mismatch on {table_name}"
            );
        }
    }

    #[test]
    fn exhaustive_unmove_isomorphism_all_3men() {
        for name in ["KQvK", "KRvK", "KBvK", "KNvK", "KPvK"] {
            assert_graph_isomorphism(name);
        }
    }
}
