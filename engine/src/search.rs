use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use crate::attacks;
use crate::board::Position;
use crate::eval::{self, EvalMode};
use crate::movegen::{self, MoveList};
use crate::moves::Move;
use crate::nnue::{self, Accumulator, NnueNet};
use crate::tb::{TablebaseSet, Wdl, TB_CURSED_SCORE, TB_THRESHOLD, TB_WIN_SCORE};
use crate::time::{SearchLimits, TimeManager};
use crate::tt::{Bound, TranspositionTable};
use crate::types::{Bitboard, Color, Piece, Square};

pub const INF: i32 = 30_000;
pub const MATE_SCORE: i32 = 29_000;
pub const MATE_THRESHOLD: i32 = 28_000;
pub const MAX_PLY: usize = 128;
pub const MAX_MULTI_PV: usize = 256;

const DEFAULT_MAX_DEPTH: u32 = 64;
const MAX_CHECK_EXT_PLY: u32 = 24;
const ABORT_CHECK_MASK: u64 = 2047;

const HISTORY_MAX: i32 = 250_000;

const ASPIRATION_WINDOW: i32 = 35;
const ASPIRATION_MAX_DELTA: i32 = 1000;
const RFP_MAX_DEPTH: u32 = 3;
const RFP_MARGIN_PER_DEPTH: i32 = 120;
const NMP_MIN_DEPTH: u32 = 3;
const LMR_MIN_DEPTH: u32 = 3;
const LMR_MIN_MOVE_INDEX: u32 = 4;
const QSEARCH_DELTA_MARGIN: i32 = 200;
const SEE_KING_VALUE: i32 = 20_000;
const MVV_LVA_KING_ATTACKER: i32 = 1_000;

#[inline]
const fn see_piece_value(piece: Piece) -> i32 {
    match piece {
        Piece::King => SEE_KING_VALUE,
        _ => eval::piece_value_mg(piece),
    }
}

fn lmr_table() -> &'static [[u32; 64]; 64] {
    static TABLE: OnceLock<[[u32; 64]; 64]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [[0u32; 64]; 64];
        for (d, row) in t.iter_mut().enumerate().skip(1) {
            for (m, cell) in row.iter_mut().enumerate().skip(1) {
                let r = (0.75 + (d as f64).ln() * (m as f64).ln() / 2.25) as u32;
                *cell = r.max(1);
            }
        }
        t
    })
}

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

#[inline]
fn apply_root_tb_score(search_score: i32, root_tb_score: Option<i32>) -> i32 {
    if search_score.abs() >= MATE_THRESHOLD {
        search_score
    } else {
        root_tb_score.unwrap_or(search_score)
    }
}

/// Vanguard-exact Static Exchange Evaluation (SEE) in centipawns.
/// Always uses `attacks::knight_attackers_to` to respect orthogonal 2-then-1 asymmetry and x-ray unblocking.
pub fn see(pos: &Position, mv: Move) -> i32 {
    if !mv.is_capture() && !mv.is_promotion() {
        return 0;
    }

    let target = mv.to();
    let from = mv.from();
    let Some((us, moved_piece)) = pos.piece_at(from) else {
        return 0;
    };

    let victim_value = if mv.is_capture() {
        pos.piece_at(target)
            .map(|(_, p)| see_piece_value(p))
            .unwrap_or(0)
    } else {
        0
    };

    let mut gain = [0i32; 32];
    let mut depth = 0usize;
    gain[0] = victim_value;
    let mut active_piece = moved_piece;
    if let Some(promo) = mv.promotion_piece() {
        gain[0] += see_piece_value(promo) - see_piece_value(Piece::Pawn);
        active_piece = promo;
    }

    let mut occ = pos.occupancy();
    occ.clear(from);
    if mv.is_capture() {
        occ.clear(target);
    }

    let mut side = us.opposite();

    loop {
        if depth + 1 >= gain.len() {
            break;
        }
        let Some((atk_piece, atk_sq)) = least_valuable_attacker(pos, target, side, occ) else {
            break;
        };

        depth += 1;
        gain[depth] = see_piece_value(active_piece) - gain[depth - 1];
        if (-gain[depth - 1]).max(gain[depth]) < 0 {
            break;
        }

        occ.clear(atk_sq);
        active_piece = atk_piece;
        side = side.opposite();
    }

    while depth > 0 {
        depth -= 1;
        gain[depth] = -((-gain[depth]).max(gain[depth + 1]));
    }
    gain[0]
}

#[inline]
fn least_valuable_attacker(
    pos: &Position,
    target: Square,
    attacker: Color,
    occ: Bitboard,
) -> Option<(Piece, Square)> {
    let atk_occ = pos.color_occupancy(attacker) & occ;

    let pawns = attacks::pawn_attacks(attacker.opposite(), target)
        & atk_occ
        & pos.piece_occupancy(Piece::Pawn);
    if let Some(sq) = pawns.lsb() {
        return Some((Piece::Pawn, sq));
    }

    // Reverse knight table handles orthogonal 2-then-1 asymmetry and x-rays as `occ` shrinks.
    let knights =
        attacks::knight_attackers_to(target, occ) & atk_occ & pos.piece_occupancy(Piece::Knight);
    if let Some(sq) = knights.lsb() {
        return Some((Piece::Knight, sq));
    }

    let diag = attacks::bishop_attacks(target, occ);
    let bishops = diag & atk_occ & pos.piece_occupancy(Piece::Bishop);
    if let Some(sq) = bishops.lsb() {
        return Some((Piece::Bishop, sq));
    }

    let ortho = attacks::rook_attacks(target, occ);
    let rooks = ortho & atk_occ & pos.piece_occupancy(Piece::Rook);
    if let Some(sq) = rooks.lsb() {
        return Some((Piece::Rook, sq));
    }

    let queens = (diag | ortho) & atk_occ & pos.piece_occupancy(Piece::Queen);
    if let Some(sq) = queens.lsb() {
        return Some((Piece::Queen, sq));
    }

    let kings = attacks::king_attacks(target) & atk_occ & pos.piece_occupancy(Piece::King);
    if let Some(sq) = kings.lsb() {
        return Some((Piece::King, sq));
    }

    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PvLine {
    pub multipv: u32,
    pub score: i32,
    pub pv: Vec<Move>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchInfo {
    pub depth: u32,
    pub seldepth: u32,
    pub multipv: u32,
    pub score: i32,
    pub nodes: u64,
    pub time_ms: u64,
    pub nps: u64,
    pub hashfull: u32,
    pub tb_hits: u64,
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
    pub tb_hits: u64,
    pub pv: Vec<Move>,
    pub pv_lines: Vec<PvLine>,
}

#[derive(Clone, Debug)]
struct RootMove {
    mv: Move,
    score: i32,
    prev_score: i32,
    pv: Vec<Move>,
}

fn boxed_history() -> Box<[[[i32; 64]; 64]; 2]> {
    vec![[[0i32; 64]; 64]; 2]
        .into_boxed_slice()
        .try_into()
        .expect("history box length matches 2")
}

fn boxed_pv_table() -> Box<[[Move; MAX_PLY]; MAX_PLY]> {
    vec![[Move::NONE; MAX_PLY]; MAX_PLY]
        .into_boxed_slice()
        .try_into()
        .expect("pv_table box length matches MAX_PLY")
}

#[derive(Copy, Clone, Debug, Default)]
enum AccDelta {
    #[default]
    Null,
    Move {
        us: Color,
        moved_piece: Piece,
        mv: Move,
        captured: Option<Piece>,
    },
}

struct AccStack {
    accs: Box<[Accumulator; MAX_PLY + 2]>,
    deltas: Box<[AccDelta; MAX_PLY + 2]>,
    computed: [bool; MAX_PLY + 2],
}

impl AccStack {
    fn new() -> Self {
        Self {
            accs: vec![Accumulator::default(); MAX_PLY + 2]
                .into_boxed_slice()
                .try_into()
                .expect("acc_stack accs length matches MAX_PLY + 2"),
            deltas: vec![AccDelta::default(); MAX_PLY + 2]
                .into_boxed_slice()
                .try_into()
                .expect("acc_stack deltas length matches MAX_PLY + 2"),
            computed: [false; MAX_PLY + 2],
        }
    }

    #[inline]
    fn reset_root(&mut self, net: &NnueNet, pos: &Position) {
        self.accs[0] = Accumulator::refresh(net, pos);
        self.computed.fill(false);
        self.computed[0] = true;
    }

    #[cfg(test)]
    fn set_computed(&mut self, ply: usize, acc: Accumulator) {
        self.accs[ply] = acc;
        self.computed[ply] = true;
    }

    #[inline]
    fn push_move(
        &mut self,
        ply: usize,
        us: Color,
        moved_piece: Piece,
        mv: Move,
        captured: Option<Piece>,
    ) {
        self.deltas[ply + 1] = AccDelta::Move {
            us,
            moved_piece,
            mv,
            captured,
        };
        self.computed[ply + 1] = false;
    }

    #[inline]
    fn push_null(&mut self, ply: usize) {
        self.deltas[ply + 1] = AccDelta::Null;
        self.computed[ply + 1] = false;
    }

    #[inline]
    fn ensure_computed(&mut self, net: &NnueNet, ply: usize) {
        if self.computed[ply] {
            return;
        }
        let mut anc = ply;
        while anc > 0 && !self.computed[anc] {
            anc -= 1;
        }
        debug_assert!(self.computed[anc]);
        for p in anc..ply {
            match self.deltas[p + 1] {
                AccDelta::Null => {
                    self.accs[p + 1] = self.accs[p];
                }
                AccDelta::Move {
                    us,
                    moved_piece,
                    mv,
                    captured,
                } => {
                    let (left, right) = self.accs.split_at_mut(p + 1);
                    right[0].apply_move_from(net, &left[p], us, moved_piece, mv, captured);
                }
            }
            self.computed[p + 1] = true;
        }
    }
}

pub struct Searcher {
    tt: TranspositionTable,
    killers: [[Move; 2]; MAX_PLY],
    history: Box<[[[i32; 64]; 64]; 2]>,
    stop_flag: Arc<AtomicBool>,
    nodes: u64,
    seldepth: u32,
    aborted: bool,
    pv_table: Box<[[Move; MAX_PLY]; MAX_PLY]>,
    pv_len: [usize; MAX_PLY],
    eval_mode: EvalMode,
    multi_pv: usize,
    nnue_net: Arc<NnueNet>,
    acc_stack: Box<AccStack>,
    tb: Option<Arc<TablebaseSet>>,
    tb_probe_depth: u32,
    tb_probe_limit: u32,
    tb_50_move_rule: bool,
    tb_hits: u64,
    effective_tree_tb_limit: u32,
    use_root_filter: bool,
    root_allowed_moves: MoveList,
}

impl Searcher {
    pub fn new(hash_mb: usize) -> Self {
        Self::with_stop_flag(hash_mb, Arc::new(AtomicBool::new(false)))
    }

    pub fn with_stop_flag(hash_mb: usize, stop_flag: Arc<AtomicBool>) -> Self {
        Self {
            tt: TranspositionTable::new_mb(hash_mb),
            killers: [[Move::NONE; 2]; MAX_PLY],
            history: boxed_history(),
            stop_flag,
            nodes: 0,
            seldepth: 0,
            aborted: false,
            pv_table: boxed_pv_table(),
            pv_len: [0; MAX_PLY],
            eval_mode: EvalMode::default(),
            multi_pv: 1,
            nnue_net: nnue::default_net_arc(),
            acc_stack: Box::new(AccStack::new()),
            tb: None,
            tb_probe_depth: 1,
            tb_probe_limit: 5,
            tb_50_move_rule: true,
            tb_hits: 0,
            effective_tree_tb_limit: 0,
            use_root_filter: false,
            root_allowed_moves: MoveList::new(),
        }
    }

    pub fn set_tablebases(&mut self, tb: Option<Arc<TablebaseSet>>) {
        self.tb = tb;
        self.tt.clear();
    }

    #[inline]
    pub fn set_tb_probe_depth(&mut self, depth: u32) {
        self.tb_probe_depth = depth.clamp(1, 64);
    }

    #[inline]
    pub fn set_tb_probe_limit(&mut self, limit: u32) {
        let clamped = limit.min(5);
        if self.tb_probe_limit != clamped {
            self.tb_probe_limit = clamped;
            self.tt.clear();
        }
    }

    #[inline]
    pub fn set_tb_50_move_rule(&mut self, enabled: bool) {
        if self.tb_50_move_rule != enabled {
            self.tb_50_move_rule = enabled;
            self.tt.clear();
        }
    }

    #[inline]
    pub fn nnue_net(&self) -> &NnueNet {
        self.nnue_net.as_ref()
    }

    /// Replaces the active NNUE network and clears the transposition table so stale scores do not
    /// mix across networks.
    pub fn set_nnue_net(&mut self, net: Arc<NnueNet>) {
        self.nnue_net = net;
        self.tt.clear();
    }

    #[inline]
    pub fn multi_pv(&self) -> usize {
        self.multi_pv
    }

    #[inline]
    pub fn set_multi_pv(&mut self, count: usize) {
        self.multi_pv = count.clamp(1, MAX_MULTI_PV);
    }

    #[inline]
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop_flag)
    }

    #[inline]
    pub fn eval_mode(&self) -> EvalMode {
        self.eval_mode
    }

    #[inline]
    pub fn set_eval_mode(&mut self, mode: EvalMode) {
        if self.eval_mode != mode {
            self.eval_mode = mode;
            self.tt.clear();
        }
    }

    pub fn clear(&mut self) {
        self.tt.clear();
        self.killers = [[Move::NONE; 2]; MAX_PLY];
        for side in self.history.iter_mut() {
            for from in side.iter_mut() {
                from.fill(0);
            }
        }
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
        self.tb_hits = 0;
        self.use_root_filter = false;
        self.root_allowed_moves.clear();
        // Age history scores so ordering stays responsive across moves in a game.
        for side in self.history.iter_mut() {
            for from in side.iter_mut() {
                for entry in from.iter_mut() {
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
                tb_hits: 0,
                pv: Vec::new(),
                pv_lines: Vec::new(),
            };
        }

        // Stockfish Stage 1: root DTZ50/WDL filtering when root position is within TB cardinality.
        let configured_tb_limit = self
            .tb
            .as_ref()
            .map(|t| t.max_men().min(self.tb_probe_limit))
            .unwrap_or(0);
        self.effective_tree_tb_limit = configured_tb_limit;

        let root_pieces = root_pos.occupancy().count();
        let mut single_tb_root_move = false;
        let mut root_tb_score: Option<i32> = None;
        if root_pieces <= configured_tb_limit {
            if let Some(tb) = &self.tb {
                if let Some(filter) =
                    tb.filter_root_moves(&mut root_pos, &root_moves, self.tb_50_move_rule)
                {
                    self.tb_hits += filter.probes;
                    root_tb_score = Some(filter.root_score());
                    root_moves = filter.filtered_moves;
                    // Stage 2: lower in-tree WDL cardinality strictly below root piece count so
                    // search resolves shortest actual mates and clean PVs among optimal moves.
                    self.effective_tree_tb_limit = root_pieces.saturating_sub(1);
                    self.use_root_filter = true;
                    self.root_allowed_moves = root_moves.clone();
                    single_tb_root_move = root_moves.len() == 1;
                }
            }
        }

        if self.eval_mode == EvalMode::Nnue {
            self.acc_stack
                .reset_root(self.nnue_net.as_ref(), &root_pos);
        }

        let tm = TimeManager::new(limits, root_pos.side_to_move(), Arc::clone(&self.stop_flag));
        let max_depth = limits
            .max_depth
            .unwrap_or(DEFAULT_MAX_DEPTH)
            .clamp(1, (MAX_PLY - 1) as u32);

        let effective_multi_pv = self.multi_pv.min(root_moves.len());
        if effective_multi_pv > 1 {
            return self.search_multipv(
                &mut root_pos,
                &root_moves,
                effective_multi_pv,
                max_depth,
                limits,
                root_tb_score,
                &tm,
                &mut on_info,
            );
        }

        let mut best_move = root_moves[0];
        let mut best_score: i32 = 0;
        let mut reported_score: i32 = root_tb_score.unwrap_or(0);
        let mut completed_depth = 0u32;
        let mut best_pv = vec![best_move];

        // If stop is already requested before starting depth 1, return a legal fallback move.
        if self.stop_flag.load(Ordering::Relaxed) {
            return SearchResult {
                best_move: Some(best_move),
                score: reported_score,
                depth: 0,
                seldepth: 0,
                nodes: 0,
                time_ms: tm.elapsed_ms(),
                tb_hits: self.tb_hits,
                pv: best_pv.clone(),
                pv_lines: vec![PvLine {
                    multipv: 1,
                    score: reported_score,
                    pv: best_pv,
                }],
            };
        }

        for depth in 1..=max_depth {
            if depth > 1 && tm.should_stop_before_next_depth(self.nodes) {
                break;
            }

            let score = if depth >= 4 && best_score.abs() < TB_THRESHOLD {
                let mut delta = ASPIRATION_WINDOW;
                let mut alpha = (best_score - delta).max(-INF);
                let mut beta = (best_score + delta).min(INF);
                loop {
                    let s = self.negamax(&mut root_pos, depth, 0, alpha, beta, true, true, &tm);
                    if self.aborted {
                        break s;
                    }
                    if s <= alpha {
                        delta *= 2;
                        if delta > ASPIRATION_MAX_DELTA {
                            alpha = -INF;
                            beta = INF;
                        } else {
                            alpha = (best_score - delta).max(-INF);
                        }
                    } else if s >= beta {
                        delta *= 2;
                        if delta > ASPIRATION_MAX_DELTA {
                            alpha = -INF;
                            beta = INF;
                        } else {
                            beta = (best_score + delta).min(INF);
                        }
                    } else {
                        break s;
                    }
                }
            } else {
                self.negamax(&mut root_pos, depth, 0, -INF, INF, true, true, &tm)
            };

            if self.aborted {
                break;
            }

            let pv_len = self.pv_len[0];
            if pv_len > 0 {
                best_move = self.pv_table[0][0];
                best_pv = self.pv_table[0][..pv_len].to_vec();
            }
            best_score = score;
            reported_score = apply_root_tb_score(score, root_tb_score);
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
                multipv: 1,
                score: reported_score,
                nodes: self.nodes,
                time_ms,
                nps,
                hashfull: self.tt.hashfull_permille(),
                tb_hits: self.tb_hits,
                pv: best_pv.clone(),
            });

            // Stop early on forced mate/loss or single surviving TB root move in timed mode.
            if !limits.infinite
                && limits.max_depth.is_none()
                && (best_score.abs() >= MATE_THRESHOLD
                    || (single_tb_root_move && limits.max_nodes.is_none()))
            {
                break;
            }
        }

        SearchResult {
            best_move: Some(best_move),
            score: reported_score,
            depth: completed_depth,
            seldepth: self.seldepth,
            nodes: self.nodes,
            time_ms: tm.elapsed_ms(),
            tb_hits: self.tb_hits,
            pv: best_pv.clone(),
            pv_lines: vec![PvLine {
                multipv: 1,
                score: reported_score,
                pv: best_pv,
            }],
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn search_multipv<F>(
        &mut self,
        root_pos: &mut Position,
        root_moves: &MoveList,
        effective_multi_pv: usize,
        max_depth: u32,
        limits: &SearchLimits,
        root_tb_score: Option<i32>,
        tm: &TimeManager,
        on_info: &mut F,
    ) -> SearchResult
    where
        F: FnMut(&SearchInfo),
    {
        let root_hash = root_pos.hash();
        let root_us = root_pos.side_to_move();
        let root_in_check = root_pos.is_in_check(root_us);
        let tt_move = self
            .tt
            .probe(root_hash, 0)
            .map(|e| e.best_move)
            .unwrap_or(Move::NONE);

        let mut scored_moves: Vec<(i32, Move)> = Vec::with_capacity(root_moves.len());
        let us_idx = root_us.index();
        for &mv in root_moves {
            let order_score = if mv == tt_move {
                i32::MAX
            } else if mv.is_capture() || mv.is_promotion() {
                if mv.is_promotion() || see(root_pos, mv) >= 0 {
                    1_000_000 + score_tactical_move(root_pos, mv)
                } else {
                    -1_000_000 + score_tactical_move(root_pos, mv)
                }
            } else {
                self.history[us_idx][mv.from().index()][mv.to().index()]
            };
            scored_moves.push((order_score, mv));
        }
        scored_moves.sort_by_key(|a| std::cmp::Reverse(a.0));

        let mut root_entries: Vec<RootMove> = scored_moves
            .into_iter()
            .map(|(_, mv)| RootMove {
                mv,
                score: 0,
                prev_score: 0,
                pv: vec![mv],
            })
            .collect();

        let mut best_lines: Vec<PvLine> = root_entries
            .iter()
            .take(effective_multi_pv)
            .enumerate()
            .map(|(idx, e)| PvLine {
                multipv: (idx + 1) as u32,
                score: root_tb_score.unwrap_or(e.score),
                pv: e.pv.clone(),
            })
            .collect();

        if self.stop_flag.load(Ordering::Relaxed) {
            return SearchResult {
                best_move: Some(best_lines[0].pv[0]),
                score: best_lines[0].score,
                depth: 0,
                seldepth: 0,
                nodes: 0,
                time_ms: tm.elapsed_ms(),
                tb_hits: self.tb_hits,
                pv: best_lines[0].pv.clone(),
                pv_lines: best_lines,
            };
        }

        let mut completed_depth = 0u32;

        for depth in 1..=max_depth {
            if depth > 1 && tm.should_stop_before_next_depth(self.nodes) {
                break;
            }

            for entry in &mut root_entries {
                entry.prev_score = entry.score;
            }

            let mut completed_pvs_in_depth = 0usize;
            for pv_idx in 0..effective_multi_pv {
                let prev = root_entries[pv_idx].prev_score;
                let (score, best_idx, best_pv) = if depth >= 4 && prev.abs() < TB_THRESHOLD {
                    let mut delta = ASPIRATION_WINDOW;
                    let mut alpha = (prev - delta).max(-INF);
                    let mut beta = (prev + delta).min(INF);
                    loop {
                        let (s, idx, pv) = self.search_root_multipv(
                            root_pos,
                            &root_entries,
                            pv_idx,
                            depth,
                            alpha,
                            beta,
                            root_in_check,
                            tm,
                        );
                        if self.aborted {
                            break (0, pv_idx, Vec::new());
                        }
                        if s <= alpha {
                            delta *= 2;
                            if delta > ASPIRATION_MAX_DELTA {
                                alpha = -INF;
                                beta = INF;
                            } else {
                                alpha = (prev - delta).max(-INF);
                            }
                        } else if s >= beta {
                            if idx != pv_idx {
                                root_entries.swap(pv_idx, idx);
                            }
                            delta *= 2;
                            if delta > ASPIRATION_MAX_DELTA {
                                alpha = -INF;
                                beta = INF;
                            } else {
                                beta = (prev + delta).min(INF);
                            }
                        } else {
                            break (s, idx, pv);
                        }
                    }
                } else {
                    self.search_root_multipv(
                        root_pos,
                        &root_entries,
                        pv_idx,
                        depth,
                        -INF,
                        INF,
                        root_in_check,
                        tm,
                    )
                };

                if self.aborted {
                    break;
                }

                root_entries[best_idx].score = score;
                root_entries[best_idx].pv = if best_pv.is_empty() {
                    vec![root_entries[best_idx].mv]
                } else {
                    best_pv
                };
                if best_idx > pv_idx {
                    root_entries[pv_idx..=best_idx].rotate_right(1);
                }
                // Maintain monotonic non-increasing order across selected lines immediately.
                root_entries[0..=pv_idx].sort_by_key(|a| std::cmp::Reverse(a.score));

                // Only pv_idx == 0 represents the global best over all legal moves at root.
                if pv_idx == 0 {
                    let ext_depth = if root_in_check { depth + 1 } else { depth };
                    self.tt.store(
                        root_hash,
                        root_entries[0].mv,
                        root_entries[0].score,
                        ext_depth as u8,
                        Bound::Exact,
                        0,
                    );
                }
                completed_pvs_in_depth += 1;
            }

            if self.aborted {
                if completed_depth == 0 && completed_pvs_in_depth > 0 {
                    best_lines = root_entries
                        .iter()
                        .take(completed_pvs_in_depth)
                        .enumerate()
                        .map(|(idx, e)| PvLine {
                            multipv: (idx + 1) as u32,
                            score: apply_root_tb_score(e.score, root_tb_score),
                            pv: e.pv.clone(),
                        })
                        .collect();
                }
                break;
            }

            completed_depth = depth;
            best_lines = root_entries
                .iter()
                .take(effective_multi_pv)
                .enumerate()
                .map(|(idx, e)| PvLine {
                    multipv: (idx + 1) as u32,
                    score: apply_root_tb_score(e.score, root_tb_score),
                    pv: e.pv.clone(),
                })
                .collect();

            let time_ms = tm.elapsed_ms();
            let nps = self
                .nodes
                .saturating_mul(1000)
                .checked_div(time_ms)
                .unwrap_or(self.nodes);
            let hashfull = self.tt.hashfull_permille();

            for line in &best_lines {
                on_info(&SearchInfo {
                    depth,
                    seldepth: self.seldepth,
                    multipv: line.multipv,
                    score: line.score,
                    nodes: self.nodes,
                    time_ms,
                    nps,
                    hashfull,
                    tb_hits: self.tb_hits,
                    pv: line.pv.clone(),
                });
            }

            if !limits.infinite
                && limits.max_depth.is_none()
                && root_entries
                    .iter()
                    .take(effective_multi_pv)
                    .all(|e| e.score.abs() >= MATE_THRESHOLD)
            {
                break;
            }
        }

        SearchResult {
            best_move: Some(best_lines[0].pv[0]),
            score: best_lines[0].score,
            depth: completed_depth,
            seldepth: self.seldepth,
            nodes: self.nodes,
            time_ms: tm.elapsed_ms(),
            tb_hits: self.tb_hits,
            pv: best_lines[0].pv.clone(),
            pv_lines: best_lines,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn search_root_multipv(
        &mut self,
        pos: &mut Position,
        root_entries: &[RootMove],
        pv_idx: usize,
        depth: u32,
        mut alpha: i32,
        beta: i32,
        in_check: bool,
        tm: &TimeManager,
    ) -> (i32, usize, Vec<Move>) {
        self.pv_len[0] = 0;
        self.nodes += 1;
        if (self.nodes & ABORT_CHECK_MASK) == 0 && tm.should_abort(self.nodes) {
            self.aborted = true;
            return (0, pv_idx, Vec::new());
        }

        let us = pos.side_to_move();
        let ext_depth = if in_check { depth + 1 } else { depth };
        let lmr = lmr_table();

        let mut best_score = -INF;
        let mut best_idx = pv_idx;
        let mut best_pv = Vec::new();
        let mut quiet_tried = [Move::NONE; movegen::MAX_MOVES];
        let mut quiet_count = 0usize;

        for (i, entry) in root_entries.iter().enumerate().skip(pv_idx) {
            let mv = entry.mv;
            let moved_piece = if self.eval_mode == EvalMode::Nnue {
                pos.piece_at(mv.from()).map(|(_, p)| p)
            } else {
                None
            };

            let undo = pos.make_move(mv);
            if let Some(mp) = moved_piece {
                self.acc_stack.push_move(0, us, mp, mv, undo.captured);
            }

            let move_num = (i - pv_idx + 1) as u32;
            let is_quiet = !mv.is_capture() && !mv.is_promotion();
            let gives_check = pos.is_in_check(us.opposite());

            let s = if move_num == 1 {
                -self.negamax(pos, ext_depth - 1, 1, -beta, -alpha, true, true, tm)
            } else {
                let mut reduction = 0u32;
                if ext_depth >= LMR_MIN_DEPTH
                    && move_num >= LMR_MIN_MOVE_INDEX
                    && !in_check
                    && !gives_check
                    && is_quiet
                    && mv != self.killers[0][0]
                    && mv != self.killers[0][1]
                {
                    let d_idx = (ext_depth as usize).min(63);
                    let m_idx = (move_num as usize).min(63);
                    reduction = lmr[d_idx][m_idx].min(ext_depth.saturating_sub(2));
                }

                let mut score = -self.negamax(
                    pos,
                    ext_depth - 1 - reduction,
                    1,
                    -alpha - 1,
                    -alpha,
                    false,
                    true,
                    tm,
                );
                if !self.aborted && reduction > 0 && score > alpha {
                    score = -self.negamax(
                        pos,
                        ext_depth - 1,
                        1,
                        -alpha - 1,
                        -alpha,
                        false,
                        true,
                        tm,
                    );
                }
                if !self.aborted && score > alpha && score < beta {
                    score = -self.negamax(pos, ext_depth - 1, 1, -beta, -alpha, true, true, tm);
                }
                score
            };

            pos.unmake_move(mv, undo);

            if self.aborted {
                return (0, best_idx, best_pv);
            }

            if s > best_score {
                best_score = s;
                best_idx = i;
                if s > alpha || move_num == 1 {
                    let child_len = self.pv_len[1].min(MAX_PLY - 1);
                    let mut pv = Vec::with_capacity(child_len + 1);
                    pv.push(mv);
                    pv.extend_from_slice(&self.pv_table[1][..child_len]);
                    best_pv = pv;
                }
                if s > alpha {
                    alpha = s;
                    if alpha >= beta {
                        if is_quiet {
                            self.record_killer(0, mv);
                            self.update_history_gravity(
                                us.index(),
                                mv,
                                &quiet_tried[..quiet_count],
                                ext_depth,
                            );
                        }
                        break;
                    }
                }
            }

            if is_quiet && quiet_count < quiet_tried.len() {
                quiet_tried[quiet_count] = mv;
                quiet_count += 1;
            }
        }

        (best_score, best_idx, best_pv)
    }

    #[inline]
    fn eval_node(&mut self, pos: &Position, ply: usize) -> i32 {
        let raw = match self.eval_mode {
            EvalMode::Nnue => {
                self.acc_stack.ensure_computed(self.nnue_net.as_ref(), ply);
                #[cfg(debug_assertions)]
                debug_assert_eq!(
                    self.acc_stack.accs[ply],
                    Accumulator::refresh(self.nnue_net.as_ref(), pos)
                );
                self.acc_stack.accs[ply].evaluate(
                    self.nnue_net.as_ref(),
                    pos.side_to_move(),
                    pos.occupancy().count(),
                )
            }
            EvalMode::Hce => eval::evaluate_hce(pos),
        };
        let in_tb_range = self.effective_tree_tb_limit >= 3
            && pos.occupancy().count() <= self.effective_tree_tb_limit;
        eval::apply_endgame_adjustments(pos, raw, self.eval_mode, in_tb_range)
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
        allow_null: bool,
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
            return self.eval_node(pos, ply_idx);
        }

        let us = pos.side_to_move();
        let Some(legality) = movegen::LegalityInfo::compute(pos) else {
            return -MATE_SCORE + ply as i32;
        };
        let in_check = legality.in_check;

        // Rule 8 draw/terminal priority: mate/stalemate overrides 50-move and insufficient material.
        if ply > 0 {
            if pos.repetition_count() >= 2 {
                return 0;
            }
            if pos.is_fifty_move_draw() || pos.is_insufficient_material() {
                if !movegen::has_legal_moves_with_info(pos, &legality) {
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

        // In-tree WDL tablebase probing (immediately after zeroing moves for exact 50m alignment).
        if ply > 0 && pos.halfmove_clock() == 0 && self.effective_tree_tb_limit >= 3 {
            let piece_count = pos.occupancy().count();
            if piece_count <= self.effective_tree_tb_limit
                && (depth >= self.tb_probe_depth || piece_count < self.effective_tree_tb_limit)
            {
                if let Some(tb) = &self.tb {
                    if let Some(raw_wdl) = tb.probe_wdl(pos) {
                        self.tb_hits += 1;
                        let wdl = raw_wdl.apply_50_move_rule(self.tb_50_move_rule);
                        let (tb_score, bound) = match wdl {
                            Wdl::Win => (TB_WIN_SCORE - ply as i32, Bound::Lower),
                            Wdl::Loss => (-TB_WIN_SCORE + ply as i32, Bound::Upper),
                            Wdl::CursedWin => (TB_CURSED_SCORE, Bound::Exact),
                            Wdl::BlessedLoss => (-TB_CURSED_SCORE, Bound::Exact),
                            Wdl::Draw => (0, Bound::Exact),
                        };
                        let should_cutoff = match bound {
                            Bound::Exact => true,
                            Bound::Lower => tb_score >= beta,
                            Bound::Upper => tb_score <= alpha,
                            Bound::None => false,
                        };
                        if should_cutoff {
                            self.tt.store(
                                hash,
                                Move::NONE,
                                tb_score,
                                (MAX_PLY - 1) as u8,
                                bound,
                                ply,
                            );
                            return tb_score;
                        }
                        if !is_pv && bound == Bound::Lower && tb_score > alpha {
                            alpha = tb_score;
                        }
                    }
                }
            }
        }

        // Guarded RFP & NMP: disable in low-material endgames for stalemate-as-loss/zugzwang safety.
        let non_pawn_cnt = pos.non_pawn_piece_count(us);
        let can_prune =
            !is_pv && !in_check && beta.abs() < TB_THRESHOLD && non_pawn_cnt >= 2;
        if can_prune {
            let static_eval = self.eval_node(pos, ply_idx);
            let try_rfp =
                depth <= RFP_MAX_DEPTH && static_eval - RFP_MARGIN_PER_DEPTH * depth as i32 >= beta;
            let try_nmp = allow_null && depth >= NMP_MIN_DEPTH && static_eval >= beta;

            if try_rfp || try_nmp {
                // In Vanguard stalemate is a loss, so verify a legal move exists before pruning.
                if !movegen::has_legal_moves_with_info(pos, &legality) {
                    return -MATE_SCORE + ply as i32;
                }
                if try_rfp {
                    return static_eval;
                }

                let reduction = 2 + u32::from(depth >= 6);
                let next_depth = depth.saturating_sub(1 + reduction);
                let null_undo = pos.make_null_move();
                if self.eval_mode == EvalMode::Nnue {
                    self.acc_stack.push_null(ply_idx);
                }
                let score = -self.negamax(
                    pos,
                    next_depth,
                    ply + 1,
                    -beta,
                    -beta + 1,
                    false,
                    false,
                    tm,
                );
                pos.unmake_null_move(null_undo);

                if self.aborted {
                    return 0;
                }
                if score >= beta {
                    let clamped = if score >= TB_THRESHOLD { beta } else { score };
                    // Verification search in 2-piece endgames or deep nodes prevents Vanguard zugzwang blunders.
                    if non_pawn_cnt <= 2 || depth >= 10 {
                        let verify = self.negamax(
                            pos,
                            next_depth,
                            ply,
                            beta - 1,
                            beta,
                            false,
                            false,
                            tm,
                        );
                        if self.aborted {
                            return 0;
                        }
                        if verify >= beta {
                            return clamped;
                        }
                    } else {
                        return clamped;
                    }
                }
            }
        }

        let mut picker = MovePicker::new(tt_move, self.killers[ply_idx][0], self.killers[ply_idx][1]);
        let orig_alpha = alpha;
        let mut best_move = Move::NONE;
        let mut best_score = -INF;
        let mut legal_count = 0u32;
        let mut quiet_tried = [Move::NONE; movegen::MAX_MOVES];
        let mut quiet_count = 0usize;
        let lmr = lmr_table();

        while let Some(mv) = picker.next(pos, &self.history) {
            if ply == 0 && self.use_root_filter && !self.root_allowed_moves.as_slice().contains(&mv)
            {
                continue;
            }
            if !movegen::is_legal_move(pos, mv, &legality) {
                continue;
            }
            let moved_piece = if self.eval_mode == EvalMode::Nnue {
                pos.piece_at(mv.from()).map(|(_, p)| p)
            } else {
                None
            };

            let undo = pos.make_move(mv);
            if let Some(mp) = moved_piece {
                self.acc_stack
                    .push_move(ply_idx, us, mp, mv, undo.captured);
            }
            legal_count += 1;

            let is_quiet = !mv.is_capture() && !mv.is_promotion();
            let gives_check = pos.is_in_check(us.opposite());

            let score = if legal_count == 1 {
                -self.negamax(pos, depth - 1, ply + 1, -beta, -alpha, is_pv, true, tm)
            } else {
                let mut reduction = 0u32;
                if !is_pv
                    && depth >= LMR_MIN_DEPTH
                    && legal_count >= LMR_MIN_MOVE_INDEX
                    && !in_check
                    && !gives_check
                    && is_quiet
                    && mv != self.killers[ply_idx][0]
                    && mv != self.killers[ply_idx][1]
                {
                    let d_idx = (depth as usize).min(63);
                    let m_idx = (legal_count as usize).min(63);
                    reduction = lmr[d_idx][m_idx].min(depth.saturating_sub(2));
                }

                let mut s = -self.negamax(
                    pos,
                    depth - 1 - reduction,
                    ply + 1,
                    -alpha - 1,
                    -alpha,
                    false,
                    true,
                    tm,
                );
                if !self.aborted && reduction > 0 && s > alpha {
                    s = -self.negamax(
                        pos,
                        depth - 1,
                        ply + 1,
                        -alpha - 1,
                        -alpha,
                        false,
                        true,
                        tm,
                    );
                }
                if !self.aborted && is_pv && s > alpha && s < beta {
                    s = -self.negamax(pos, depth - 1, ply + 1, -beta, -alpha, true, true, tm);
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
                        if is_quiet {
                            self.record_killer(ply_idx, mv);
                            self.update_history_gravity(
                                us.index(),
                                mv,
                                &quiet_tried[..quiet_count],
                                depth,
                            );
                        }
                        break;
                    }
                }
            }

            if is_quiet && quiet_count < quiet_tried.len() {
                quiet_tried[quiet_count] = mv;
                quiet_count += 1;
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
            return self.eval_node(pos, ply_idx);
        }

        let us = pos.side_to_move();
        let Some(legality) = movegen::LegalityInfo::compute(pos) else {
            return -MATE_SCORE + ply as i32;
        };
        let in_check = legality.in_check;

        if pos.repetition_count() >= 2 {
            return 0;
        }
        if pos.is_fifty_move_draw() || pos.is_insufficient_material() {
            if !movegen::has_legal_moves_with_info(pos, &legality) {
                return -MATE_SCORE + ply as i32;
            }
            return 0;
        }

        let mut stand_pat = 0i32;
        if !in_check {
            // Confirm at least one legal move exists before standing pat (stalemate is a loss!).
            if !movegen::has_legal_moves_with_info(pos, &legality) {
                return -MATE_SCORE + ply as i32;
            }

            stand_pat = self.eval_node(pos, ply_idx);
            if stand_pat >= beta {
                return stand_pat;
            }
            if stand_pat > alpha {
                alpha = stand_pat;
            }
        }

        let mut pseudo = MoveList::new();
        if in_check {
            movegen::generate_pseudo_legal_moves(pos, &mut pseudo);
        } else {
            movegen::generate_tactical_moves(pos, &mut pseudo);
        }

        let mut scores = [0i32; movegen::MAX_MOVES];
        let search_count = pseudo.len();
        let moves = pseudo.as_mut_slice();
        for i in 0..search_count {
            scores[i] = score_tactical_move(pos, moves[i]);
        }

        let mut legal_count = 0u32;
        for i in 0..search_count {
            let mv = pick_best_move(moves, &mut scores, i, search_count);

            if !in_check && !mv.is_promotion() {
                if mv.is_capture() {
                    let victim_val = pos
                        .piece_at(mv.to())
                        .map(|(_, p)| eval::piece_value_mg(p))
                        .unwrap_or(0);
                    if stand_pat + victim_val + QSEARCH_DELTA_MARGIN < alpha {
                        continue;
                    }
                }
                if see(pos, mv) < 0 {
                    continue;
                }
            }

            if !movegen::is_legal_move(pos, mv, &legality) {
                continue;
            }

            let moved_piece = if self.eval_mode == EvalMode::Nnue {
                pos.piece_at(mv.from()).map(|(_, p)| p)
            } else {
                None
            };

            let undo = pos.make_move(mv);
            if let Some(mp) = moved_piece {
                self.acc_stack
                    .push_move(ply_idx, us, mp, mv, undo.captured);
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
    fn record_killer(&mut self, ply: usize, mv: Move) {
        if self.killers[ply][0] != mv {
            self.killers[ply][1] = self.killers[ply][0];
            self.killers[ply][0] = mv;
        }
    }

    #[inline]
    fn update_history_gravity(&mut self, color: usize, best_mv: Move, tried: &[Move], depth: u32) {
        let bonus = (depth * depth) as i32;
        apply_history_delta(
            &mut self.history[color][best_mv.from().index()][best_mv.to().index()],
            bonus,
        );
        for &mv in tried {
            apply_history_delta(
                &mut self.history[color][mv.from().index()][mv.to().index()],
                -bonus,
            );
        }
    }

    #[inline]
    fn update_pv(&mut self, ply: usize, mv: Move) {
        self.pv_table[ply][0] = mv;
        let child_len = self.pv_len[ply + 1].min(MAX_PLY.saturating_sub(ply + 1));
        for i in 0..child_len {
            self.pv_table[ply][i + 1] = self.pv_table[ply + 1][i];
        }
        self.pv_len[ply] = child_len + 1;
    }
}

#[inline]
fn apply_history_delta(entry: &mut i32, bonus: i32) {
    let clamped = bonus.clamp(-HISTORY_MAX, HISTORY_MAX);
    let decay = (*entry as i64 * clamped.abs() as i64) / HISTORY_MAX as i64;
    *entry = (*entry + clamped - decay as i32).clamp(-HISTORY_MAX, HISTORY_MAX);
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
            .map(|(_, p)| match p {
                Piece::King => MVV_LVA_KING_ATTACKER,
                _ => eval::piece_value_mg(p),
            })
            .unwrap_or(0);
        score += victim * 16 - attacker;
    }
    if let Some(promo) = mv.promotion_piece() {
        score += eval::piece_value_mg(promo) * 8;
    }
    score
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum PickerStage {
    TtMove,
    GenTacticals,
    GoodTacticals,
    Killer1,
    Killer2,
    GenQuiets,
    Quiets,
    BadTacticals,
    Done,
}

/// Staged move generator & picker: tries `tt_move`, then good tacticals (`SEE >= 0`),
/// killers, history-ordered quiets, and finally bad captures without eager movegen/SEE work.
struct MovePicker {
    stage: PickerStage,
    tt_move: Move,
    killer1: Move,
    killer2: Move,
    list: MoveList,
    scores: [i32; movegen::MAX_MOVES],
    idx: usize,
    bad_captures: [Move; movegen::MAX_MOVES],
    bad_len: usize,
    bad_idx: usize,
}

impl MovePicker {
    #[inline]
    fn new(tt_move: Move, killer1: Move, killer2: Move) -> Self {
        Self {
            stage: PickerStage::TtMove,
            tt_move,
            killer1,
            killer2,
            list: MoveList::new(),
            scores: [0; movegen::MAX_MOVES],
            idx: 0,
            bad_captures: [Move::NONE; movegen::MAX_MOVES],
            bad_len: 0,
            bad_idx: 0,
        }
    }

    #[inline]
    fn next(&mut self, pos: &Position, history: &[[[i32; 64]; 64]; 2]) -> Option<Move> {
        loop {
            match self.stage {
                PickerStage::TtMove => {
                    self.stage = PickerStage::GenTacticals;
                    if !self.tt_move.is_none() && movegen::is_pseudo_legal(pos, self.tt_move) {
                        return Some(self.tt_move);
                    }
                }
                PickerStage::GenTacticals => {
                    movegen::generate_tactical_moves(pos, &mut self.list);
                    let len = self.list.len();
                    for i in 0..len {
                        let mv = self.list[i];
                        self.scores[i] = if mv == self.tt_move {
                            i32::MIN
                        } else {
                            score_tactical_move(pos, mv)
                        };
                    }
                    self.idx = 0;
                    self.stage = PickerStage::GoodTacticals;
                }
                PickerStage::GoodTacticals => {
                    let len = self.list.len();
                    while self.idx < len {
                        let mv = pick_best_move(
                            self.list.as_mut_slice(),
                            &mut self.scores,
                            self.idx,
                            len,
                        );
                        let score = self.scores[self.idx];
                        self.idx += 1;
                        if score == i32::MIN || mv == self.tt_move {
                            continue;
                        }
                        if mv.is_promotion() || see(pos, mv) >= 0 {
                            return Some(mv);
                        }
                        if self.bad_len < movegen::MAX_MOVES {
                            self.bad_captures[self.bad_len] = mv;
                            self.bad_len += 1;
                        }
                    }
                    self.stage = PickerStage::Killer1;
                }
                PickerStage::Killer1 => {
                    self.stage = PickerStage::Killer2;
                    let k = self.killer1;
                    if !k.is_none()
                        && k != self.tt_move
                        && !k.is_capture()
                        && !k.is_promotion()
                        && movegen::is_pseudo_legal(pos, k)
                    {
                        return Some(k);
                    }
                }
                PickerStage::Killer2 => {
                    self.stage = PickerStage::GenQuiets;
                    let k = self.killer2;
                    if !k.is_none()
                        && k != self.tt_move
                        && k != self.killer1
                        && !k.is_capture()
                        && !k.is_promotion()
                        && movegen::is_pseudo_legal(pos, k)
                    {
                        return Some(k);
                    }
                }
                PickerStage::GenQuiets => {
                    movegen::generate_quiet_moves(pos, &mut self.list);
                    let us = pos.side_to_move().index();
                    let len = self.list.len();
                    for i in 0..len {
                        let mv = self.list[i];
                        self.scores[i] = if mv == self.tt_move
                            || mv == self.killer1
                            || mv == self.killer2
                        {
                            i32::MIN
                        } else {
                            history[us][mv.from().index()][mv.to().index()]
                        };
                    }
                    self.idx = 0;
                    self.stage = PickerStage::Quiets;
                }
                PickerStage::Quiets => {
                    let len = self.list.len();
                    while self.idx < len {
                        let mv = pick_best_move(
                            self.list.as_mut_slice(),
                            &mut self.scores,
                            self.idx,
                            len,
                        );
                        let score = self.scores[self.idx];
                        self.idx += 1;
                        if score == i32::MIN {
                            continue;
                        }
                        return Some(mv);
                    }
                    self.bad_idx = 0;
                    self.stage = PickerStage::BadTacticals;
                }
                PickerStage::BadTacticals => {
                    if self.bad_idx < self.bad_len {
                        let mv = self.bad_captures[self.bad_idx];
                        self.bad_idx += 1;
                        return Some(mv);
                    }
                    self.stage = PickerStage::Done;
                }
                PickerStage::Done => return None,
            }
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negamax_rfp_and_nmp_do_not_prune_stalemated_non_pv_node() {
        // Black is stalemated with 3 non-pawn pieces (Bf8, Ng8, Nh7) and +885 cp material.
        // Depths 1..=3 exercise RFP; depth 4 (above RFP_MAX_DEPTH) exercises NMP.
        let mut pos = Position::from_fen("5bnk/4p1pn/4P1Pp/7P/8/8/8/K7 b - - 0 1").unwrap();
        assert_eq!(pos.non_pawn_piece_count(Color::Black), 3);

        for mode in [EvalMode::Nnue, EvalMode::Hce] {
            for depth in 1..=4 {
                let mut searcher = Searcher::new(1);
                searcher.set_eval_mode(mode);
                if mode == EvalMode::Nnue {
                    searcher
                        .acc_stack
                        .set_computed(1, Accumulator::refresh(searcher.nnue_net.as_ref(), &pos));
                }
                let tm = TimeManager::new(
                    &SearchLimits::default(),
                    pos.side_to_move(),
                    searcher.stop_flag(),
                );
                let beta = 100;
                let score = searcher.negamax(&mut pos, depth, 1, beta - 1, beta, false, true, &tm);
                assert_eq!(
                    score,
                    -MATE_SCORE + 1,
                    "mode={mode:?}, depth={depth} falsely pruned stalemated node (got {score})"
                );
            }
        }
    }
}
