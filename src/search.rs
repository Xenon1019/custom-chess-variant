use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::board::Position;
use crate::eval;
use crate::movegen::{self, MoveList};
use crate::moves::Move;
use crate::time::{SearchLimits, TimeManager};
use crate::tt::{Bound, TranspositionTable};

pub const INF: i32 = 30_000;
pub const MATE_SCORE: i32 = 29_000;
pub const MATE_THRESHOLD: i32 = 28_000;
pub const MAX_PLY: usize = 128;

const DEFAULT_MAX_DEPTH: u32 = 64;
const MAX_CHECK_EXT_PLY: u32 = 24;
const ABORT_CHECK_MASK: u64 = 2047;

const SCORE_TT_MOVE: i32 = 1_000_000;
const SCORE_CAPTURE_BASE: i32 = 500_000;
const SCORE_KILLER_1: i32 = 400_000;
const SCORE_KILLER_2: i32 = 390_000;
const HISTORY_MAX: i32 = 250_000;

/// Converts a mate/forced-loss score into full moves to mate (`> 0` winning, `< 0` losing).
#[inline]
pub const fn score_to_mate_moves(score: i32) -> Option<i32> {
    if score >= MATE_THRESHOLD {
        let plies = MATE_SCORE - score;
        Some((plies + 1) / 2)
    } else if score <= -MATE_THRESHOLD {
        let plies = MATE_SCORE + score;
        Some(-((plies + 1) / 2))
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchInfo {
    pub depth: u32,
    pub seldepth: u32,
    pub score: i32,
    pub nodes: u64,
    pub time_ms: u64,
    pub nps: u64,
    pub hashfull: u32,
    pub pv: Vec<Move>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub best_move: Option<Move>,
    pub score: i32,
    pub depth: u32,
    pub seldepth: u32,
    pub nodes: u64,
    pub time_ms: u64,
    pub pv: Vec<Move>,
}

pub struct Searcher {
    tt: TranspositionTable,
    killers: [[Move; 2]; MAX_PLY],
    history: [[[i32; 64]; 64]; 2],
    stop_flag: Arc<AtomicBool>,
    nodes: u64,
    seldepth: u32,
    aborted: bool,
    pv_table: [[Move; MAX_PLY]; MAX_PLY],
    pv_len: [usize; MAX_PLY],
}

impl Searcher {
    pub fn new(hash_mb: usize) -> Self {
        Self::with_stop_flag(hash_mb, Arc::new(AtomicBool::new(false)))
    }

    pub fn with_stop_flag(hash_mb: usize, stop_flag: Arc<AtomicBool>) -> Self {
        Self {
            tt: TranspositionTable::new_mb(hash_mb),
            killers: [[Move::NONE; 2]; MAX_PLY],
            history: [[[0; 64]; 64]; 2],
            stop_flag,
            nodes: 0,
            seldepth: 0,
            aborted: false,
            pv_table: [[Move::NONE; MAX_PLY]; MAX_PLY],
            pv_len: [0; MAX_PLY],
        }
    }

    #[inline]
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop_flag)
    }

    pub fn clear(&mut self) {
        self.tt.clear();
        self.killers = [[Move::NONE; 2]; MAX_PLY];
        self.history = [[[0; 64]; 64]; 2];
    }

    pub fn resize_hash_mb(&mut self, mb: usize) {
        self.tt.resize_mb(mb);
    }

    pub fn search(&mut self, pos: &Position, limits: &SearchLimits) -> SearchResult {
        self.search_with_callback(pos, limits, |_| {})
    }

    pub fn search_with_callback<F>(
        &mut self,
        pos: &Position,
        limits: &SearchLimits,
        mut on_info: F,
    ) -> SearchResult
    where
        F: FnMut(&SearchInfo),
    {
        self.tt.new_search();
        self.nodes = 0;
        self.seldepth = 0;
        self.aborted = false;
        self.pv_len = [0; MAX_PLY];
        // Age history scores so ordering stays responsive across moves in a game.
        for side in &mut self.history {
            for from in side {
                for entry in from {
                    *entry /= 2;
                }
            }
        }

        let mut root_pos = pos.clone();
        let mut root_moves = MoveList::new();
        movegen::generate_legal_moves(&mut root_pos, &mut root_moves);

        if root_moves.is_empty() {
            return SearchResult {
                best_move: None,
                score: -MATE_SCORE,
                depth: 0,
                seldepth: 0,
                nodes: 0,
                time_ms: 0,
                pv: Vec::new(),
            };
        }

        let tm = TimeManager::new(limits, root_pos.side_to_move(), Arc::clone(&self.stop_flag));
        let max_depth = limits
            .max_depth
            .unwrap_or(DEFAULT_MAX_DEPTH)
            .clamp(1, (MAX_PLY - 1) as u32);

        let mut best_move = root_moves[0];
        let mut best_score = 0;
        let mut completed_depth = 0u32;
        let mut best_pv = vec![best_move];

        // If stop is already requested before starting depth 1, return a legal fallback move.
        if self.stop_flag.load(Ordering::Relaxed) {
            return SearchResult {
                best_move: Some(best_move),
                score: 0,
                depth: 0,
                seldepth: 0,
                nodes: 0,
                time_ms: tm.elapsed_ms(),
                pv: best_pv,
            };
        }

        for depth in 1..=max_depth {
            if depth > 1 && tm.should_stop_before_next_depth(self.nodes) {
                break;
            }

            let score = self.negamax(&mut root_pos, depth, 0, -INF, INF, true, &tm);
            if self.aborted {
                break;
            }

            let pv_len = self.pv_len[0];
            if pv_len > 0 {
                best_move = self.pv_table[0][0];
                best_pv = self.pv_table[0][..pv_len].to_vec();
            }
            best_score = score;
            completed_depth = depth;

            let time_ms = tm.elapsed_ms();
            let nps = self
                .nodes
                .saturating_mul(1000)
                .checked_div(time_ms)
                .unwrap_or(self.nodes);

            on_info(&SearchInfo {
                depth,
                seldepth: self.seldepth,
                score,
                nodes: self.nodes,
                time_ms,
                nps,
                hashfull: self.tt.hashfull_permille(),
                pv: best_pv.clone(),
            });

            // Stop early on forced mate/loss unless fixed depth or infinite mode was requested.
            if !limits.infinite
                && limits.max_depth.is_none()
                && best_score.abs() >= MATE_THRESHOLD
            {
                break;
            }

            if self.aborted {
                break;
            }
        }

        SearchResult {
            best_move: Some(best_move),
            score: best_score,
            depth: completed_depth,
            seldepth: self.seldepth,
            nodes: self.nodes,
            time_ms: tm.elapsed_ms(),
            pv: best_pv,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn negamax(
        &mut self,
        pos: &mut Position,
        mut depth: u32,
        ply: u32,
        mut alpha: i32,
        beta: i32,
        is_pv: bool,
        tm: &TimeManager,
    ) -> i32 {
        let ply_idx = ply as usize;
        self.pv_len[ply_idx] = 0;

        if ply > self.seldepth {
            self.seldepth = ply;
        }

        self.nodes += 1;
        if (self.nodes & ABORT_CHECK_MASK) == 0 && tm.should_abort(self.nodes) {
            self.aborted = true;
            return 0;
        }

        if ply_idx >= MAX_PLY - 1 {
            return eval::evaluate(pos);
        }

        let us = pos.side_to_move();
        let in_check = pos.is_in_check(us);

        // Rule 8 draw/terminal priority: mate/stalemate overrides 50-move and insufficient material.
        if ply > 0 {
            if pos.repetition_count() >= 2 {
                return 0;
            }
            if pos.is_fifty_move_draw() || pos.is_insufficient_material() {
                if !movegen::has_legal_moves(pos) {
                    return -MATE_SCORE + ply as i32;
                }
                return 0;
            }
        }

        if in_check && ply < MAX_CHECK_EXT_PLY {
            depth += 1;
        }

        if depth == 0 {
            return self.qsearch(pos, ply, alpha, beta, tm);
        }

        let hash = pos.hash();
        let mut tt_move = Move::NONE;
        if let Some(entry) = self.tt.probe(hash, ply) {
            tt_move = entry.best_move;
            if ply > 0 && !is_pv && entry.depth as u32 >= depth {
                match entry.bound {
                    Bound::Exact => return entry.score,
                    Bound::Lower if entry.score >= beta => return entry.score,
                    Bound::Upper if entry.score <= alpha => return entry.score,
                    _ => {}
                }
            }
        }

        let mut pseudo = MoveList::new();
        movegen::generate_pseudo_legal_moves(pos, &mut pseudo);

        let mut scores = [0i32; movegen::MAX_MOVES];
        let count = pseudo.len();
        for i in 0..count {
            scores[i] = self.score_move(pos, pseudo[i], tt_move, ply_idx);
        }
        let moves = pseudo.as_mut_slice();

        let orig_alpha = alpha;
        let mut best_move = Move::NONE;
        let mut best_score = -INF;
        let mut legal_count = 0u32;

        for i in 0..count {
            let mv = pick_best_move(moves, &mut scores, i, count);
            let undo = pos.make_move(mv);
            if pos.is_in_check(us) {
                pos.unmake_move(mv, undo);
                continue;
            }
            legal_count += 1;

            let score = if legal_count == 1 {
                -self.negamax(pos, depth - 1, ply + 1, -beta, -alpha, is_pv, tm)
            } else {
                let mut s = -self.negamax(pos, depth - 1, ply + 1, -alpha - 1, -alpha, false, tm);
                if !self.aborted && s > alpha && s < beta {
                    s = -self.negamax(pos, depth - 1, ply + 1, -beta, -alpha, true, tm);
                }
                s
            };

            pos.unmake_move(mv, undo);

            if self.aborted {
                return 0;
            }

            if score > best_score {
                best_score = score;
                best_move = mv;

                if score > alpha {
                    alpha = score;
                    self.update_pv(ply_idx, mv);

                    if alpha >= beta {
                        if !mv.is_capture() && !mv.is_promotion() {
                            self.record_killer(ply_idx, mv);
                            self.record_history(us.index(), mv, depth);
                        }
                        break;
                    }
                }
            }
        }

        // No legal moves always loses in Vanguard (both checkmate and stalemate).
        if legal_count == 0 {
            return -MATE_SCORE + ply as i32;
        }

        let bound = if best_score <= orig_alpha {
            Bound::Upper
        } else if best_score >= beta {
            Bound::Lower
        } else {
            Bound::Exact
        };
        self.tt
            .store(hash, best_move, best_score, depth as u8, bound, ply);

        best_score
    }

    fn qsearch(
        &mut self,
        pos: &mut Position,
        ply: u32,
        mut alpha: i32,
        beta: i32,
        tm: &TimeManager,
    ) -> i32 {
        let ply_idx = ply as usize;
        if ply > self.seldepth {
            self.seldepth = ply;
        }

        self.nodes += 1;
        if (self.nodes & ABORT_CHECK_MASK) == 0 && tm.should_abort(self.nodes) {
            self.aborted = true;
            return 0;
        }

        if ply_idx >= MAX_PLY - 1 {
            return eval::evaluate(pos);
        }

        if pos.repetition_count() >= 2 {
            return 0;
        }
        if pos.is_fifty_move_draw() || pos.is_insufficient_material() {
            if !movegen::has_legal_moves(pos) {
                return -MATE_SCORE + ply as i32;
            }
            return 0;
        }

        let us = pos.side_to_move();
        let in_check = pos.is_in_check(us);

        let mut pseudo = MoveList::new();
        movegen::generate_pseudo_legal_moves(pos, &mut pseudo);
        let count = pseudo.len();

        if !in_check {
            // Confirm at least one legal move exists before standing pat (stalemate is a loss!).
            let mut has_legal = false;
            for &mv in pseudo.iter() {
                let undo = pos.make_move(mv);
                let legal = !pos.is_in_check(us);
                pos.unmake_move(mv, undo);
                if legal {
                    has_legal = true;
                    break;
                }
            }
            if !has_legal {
                return -MATE_SCORE + ply as i32;
            }

            let stand_pat = eval::evaluate(pos);
            if stand_pat >= beta {
                return stand_pat;
            }
            if stand_pat > alpha {
                alpha = stand_pat;
            }
        }

        let mut scores = [0i32; movegen::MAX_MOVES];
        let mut search_count = 0usize;
        let moves = pseudo.as_mut_slice();

        for i in 0..count {
            let mv = moves[i];
            if !in_check && !mv.is_capture() && !mv.is_promotion() {
                continue;
            }
            moves[search_count] = mv;
            scores[search_count] = score_tactical_move(pos, mv);
            search_count += 1;
        }

        let mut legal_count = 0u32;
        for i in 0..search_count {
            let mv = pick_best_move(moves, &mut scores, i, search_count);
            let undo = pos.make_move(mv);
            if pos.is_in_check(us) {
                pos.unmake_move(mv, undo);
                continue;
            }
            legal_count += 1;

            let score = -self.qsearch(pos, ply + 1, -beta, -alpha, tm);
            pos.unmake_move(mv, undo);

            if self.aborted {
                return 0;
            }

            if score >= beta {
                return score;
            }
            if score > alpha {
                alpha = score;
            }
        }

        if in_check && legal_count == 0 {
            return -MATE_SCORE + ply as i32;
        }

        alpha
    }

    #[inline]
    fn score_move(&self, pos: &Position, mv: Move, tt_move: Move, ply: usize) -> i32 {
        if mv == tt_move {
            return SCORE_TT_MOVE;
        }
        if mv.is_capture() || mv.is_promotion() {
            return SCORE_CAPTURE_BASE + score_tactical_move(pos, mv);
        }
        if mv == self.killers[ply][0] {
            return SCORE_KILLER_1;
        }
        if mv == self.killers[ply][1] {
            return SCORE_KILLER_2;
        }
        let us = pos.side_to_move().index();
        self.history[us][mv.from().index()][mv.to().index()].min(HISTORY_MAX)
    }

    #[inline]
    fn record_killer(&mut self, ply: usize, mv: Move) {
        if self.killers[ply][0] != mv {
            self.killers[ply][1] = self.killers[ply][0];
            self.killers[ply][0] = mv;
        }
    }

    #[inline]
    fn record_history(&mut self, color: usize, mv: Move, depth: u32) {
        let bonus = (depth * depth) as i32;
        let entry = &mut self.history[color][mv.from().index()][mv.to().index()];
        *entry = (*entry + bonus).min(HISTORY_MAX);
    }

    #[inline]
    fn update_pv(&mut self, ply: usize, mv: Move) {
        self.pv_table[ply][0] = mv;
        let child_len = self.pv_len[ply + 1].min(MAX_PLY - ply - 2);
        for i in 0..child_len {
            self.pv_table[ply][i + 1] = self.pv_table[ply + 1][i];
        }
        self.pv_len[ply] = child_len + 1;
    }
}

#[inline]
fn score_tactical_move(pos: &Position, mv: Move) -> i32 {
    let mut score = 0i32;
    if mv.is_capture() {
        let victim = pos
            .piece_at(mv.to())
            .map(|(_, p)| eval::piece_value_mg(p))
            .unwrap_or(0);
        let attacker = pos
            .piece_at(mv.from())
            .map(|(_, p)| eval::piece_value_mg(p))
            .unwrap_or(0);
        score += victim * 16 - attacker;
    }
    if let Some(promo) = mv.promotion_piece() {
        score += eval::piece_value_mg(promo) * 8;
    }
    score
}

#[inline]
fn pick_best_move(moves: &mut [Move], scores: &mut [i32], start: usize, len: usize) -> Move {
    let mut best = start;
    let mut best_score = scores[start];
    for (j, &s) in scores.iter().enumerate().take(len).skip(start + 1) {
        if s > best_score {
            best = j;
            best_score = s;
        }
    }
    if best != start {
        moves.swap(start, best);
        scores.swap(start, best);
    }
    moves[start]
}
