use crate::board::Position;
use crate::movegen::{self, MoveList};
use crate::moves::Move;

/// Counts legal move sequences of length `depth` from `pos`.
/// Stops only at `depth == 0` (1) or zero legal moves (0); ignores draw rules.
pub fn perft(pos: &mut Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let mut moves = MoveList::new();
    movegen::generate_legal_moves(pos, &mut moves);
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut nodes = 0u64;
    for mv in moves {
        let undo = pos.make_move(mv);
        nodes += perft(pos, depth - 1);
        pos.unmake_move(mv, undo);
    }
    nodes
}

/// Returns per-root-move perft counts sorted ascending by UCI move string.
pub fn divide(pos: &mut Position, depth: u32) -> Vec<(Move, u64)> {
    if depth == 0 {
        return Vec::new();
    }
    let mut moves = MoveList::new();
    movegen::generate_legal_moves(pos, &mut moves);
    let mut out = Vec::with_capacity(moves.len());
    for mv in moves {
        let undo = pos.make_move(mv);
        let count = perft(pos, depth - 1);
        pos.unmake_move(mv, undo);
        out.push((mv, count));
    }
    out.sort_by_cached_key(|a| a.0.to_uci());
    out
}
