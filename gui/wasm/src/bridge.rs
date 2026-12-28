use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vanguard::tb::{TablebaseSet, Wdl};
use vanguard::variant::STARTPOS_FEN;
use vanguard::{
    evaluate_with_mode, format_san, format_san_with_legal, parse_san, score_to_mate_moves, ClockFn,
    Color, DrawReason, EvalMode, GameStatus, Move, Piece, Position, SearchLimits, Searcher, Square,
};

const DEFAULT_HASH_MB: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PieceDto {
    pub color: &'static str,
    pub piece: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegalMoveDto {
    pub uci: String,
    pub san: String,
    pub from: u8,
    pub to: u8,
    pub is_capture: bool,
    pub is_promo: bool,
    pub promo_piece: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GameStatusDto {
    Ongoing,
    Checkmate { winner: &'static str },
    StalemateLoss { winner: &'static str },
    Draw { reason: &'static str },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionSnapshotDto {
    pub fen: String,
    pub board: Vec<Option<PieceDto>>,
    pub side_to_move: &'static str,
    pub in_check_square: Option<u8>,
    pub status: GameStatusDto,
    pub legal_moves: Vec<LegalMoveDto>,
    pub history_uci: Vec<String>,
    pub history_san: Vec<String>,
    pub halfmove_clock: u16,
    pub fullmove_number: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedMovesDto {
    pub start_fen: String,
    pub uci_moves: Vec<String>,
    pub san_moves: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchLimitsDto {
    pub max_depth: Option<u32>,
    pub max_nodes: Option<u64>,
    pub movetime_ms: Option<u64>,
    pub wtime_ms: Option<u64>,
    pub btime_ms: Option<u64>,
    pub winc_ms: Option<u64>,
    pub binc_ms: Option<u64>,
    pub movestogo: Option<u32>,
    #[serde(default)]
    pub infinite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PvLineDto {
    pub multipv: u32,
    pub score_cp: i32,
    pub mate_moves: Option<i32>,
    pub pv_uci: Vec<String>,
    pub pv_san: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchInfoDto {
    pub depth: u32,
    pub seldepth: u32,
    pub multipv: u32,
    pub score_cp: i32,
    pub mate_moves: Option<i32>,
    pub nodes: u64,
    pub time_ms: u64,
    pub nps: u64,
    pub hashfull: u32,
    pub tb_hits: u64,
    pub pv_uci: Vec<String>,
    pub pv_san: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultDto {
    pub best_move_uci: Option<String>,
    pub best_move_san: Option<String>,
    pub score_cp: i32,
    pub mate_moves: Option<i32>,
    pub depth: u32,
    pub seldepth: u32,
    pub nodes: u64,
    pub time_ms: u64,
    pub tb_hits: u64,
    pub pv_uci: Vec<String>,
    pub pv_san: Vec<String>,
    pub pv_lines: Vec<PvLineDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TbStatusDto {
    pub loaded: bool,
    pub max_men: u32,
    pub wdl_tables: usize,
    pub dtz_tables: usize,
    pub dtm_tables: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TbProbeDto {
    pub wdl: &'static str,
    pub dtz: Option<u16>,
    pub dtm: Option<u16>,
    pub optimal_moves_uci: Vec<String>,
    pub optimal_moves_san: Vec<String>,
}

#[inline]
const fn wdl_str(wdl: Wdl) -> &'static str {
    match wdl {
        Wdl::Win => "win",
        Wdl::CursedWin => "cursed_win",
        Wdl::Draw => "draw",
        Wdl::BlessedLoss => "blessed_loss",
        Wdl::Loss => "loss",
    }
}

pub fn tb_status(tb: Option<&TablebaseSet>) -> TbStatusDto {
    match tb {
        Some(set) => {
            let wdl_tables = set.wdl_table_count();
            let dtz_tables = set.dtz_table_count();
            let dtm_tables = set.dtm_table_count();
            TbStatusDto {
                loaded: wdl_tables > 0,
                max_men: set.max_men(),
                wdl_tables,
                dtz_tables,
                dtm_tables,
            }
        }
        None => TbStatusDto {
            loaded: false,
            max_men: 0,
            wdl_tables: 0,
            dtz_tables: 0,
            dtm_tables: 0,
        },
    }
}

pub fn probe_tablebase(
    tb: &TablebaseSet,
    start_fen: &str,
    uci_moves: &[String],
) -> Result<Option<TbProbeDto>, String> {
    let mut pos = replay_position_board(start_fen, uci_moves)?;
    if pos.game_status() != GameStatus::Ongoing {
        return Ok(None);
    }
    let pieces = pos.occupancy().count();
    if pieces < 3 || pieces > tb.max_men() {
        return Ok(None);
    }
    let Some(wdl) = tb.probe_wdl(&pos) else {
        return Ok(None);
    };
    let dtz = tb.probe_dtz(&pos).map(|p| p.dtz);
    let legal = pos.legal_moves();
    let (dtm, optimal_moves_uci, optimal_moves_san) =
        if let Some(filter) = tb.filter_root_moves(&mut pos, &legal, true) {
            let mut uci = Vec::with_capacity(filter.filtered_moves.len());
            let mut san = Vec::with_capacity(filter.filtered_moves.len());
            for &mv in filter.filtered_moves.as_slice() {
                uci.push(mv.to_uci());
                san.push(format_san_with_legal(&pos, mv, &legal).unwrap_or_else(|_| mv.to_uci()));
            }
            (filter.best_dtm, uci, san)
        } else {
            (None, Vec::new(), Vec::new())
        };
    Ok(Some(TbProbeDto {
        wdl: wdl_str(wdl),
        dtz,
        dtm,
        optimal_moves_uci,
        optimal_moves_san,
    }))
}

#[inline]
const fn color_str(c: Color) -> &'static str {
    match c {
        Color::White => "w",
        Color::Black => "b",
    }
}

#[inline]
const fn piece_str(p: Piece) -> &'static str {
    match p {
        Piece::Pawn => "p",
        Piece::Knight => "n",
        Piece::Bishop => "b",
        Piece::Rook => "r",
        Piece::Queen => "q",
        Piece::King => "k",
    }
}

#[inline]
const fn status_to_dto(status: GameStatus) -> GameStatusDto {
    match status {
        GameStatus::Ongoing => GameStatusDto::Ongoing,
        GameStatus::Checkmate { winner } => GameStatusDto::Checkmate {
            winner: color_str(winner),
        },
        GameStatus::Stalemate { winner } => GameStatusDto::StalemateLoss {
            winner: color_str(winner),
        },
        GameStatus::Draw(reason) => GameStatusDto::Draw {
            reason: match reason {
                DrawReason::ThreefoldRepetition => "threefold",
                DrawReason::FiftyMoveRule => "fifty_move",
                DrawReason::InsufficientMaterial => "insufficient_material",
            },
        },
    }
}

#[inline]
pub fn startpos_fen() -> String {
    STARTPOS_FEN.to_string()
}

/// Replays `start_fen` and `uci_moves` into a `Position` while preserving full Zobrist history
/// without formatting SAN strings.
pub fn replay_position_board(start_fen: &str, uci_moves: &[String]) -> Result<Position, String> {
    let mut pos = Position::from_fen(start_fen).map_err(|e| format!("invalid FEN: {e}"))?;

    for (idx, raw) in uci_moves.iter().enumerate() {
        let mv = pos
            .parse_uci_move(raw.trim())
            .map_err(|e| format!("move {} ('{raw}'): {e}", idx + 1))?;
        pos.make_move(mv);
    }

    Ok(pos)
}

/// Replays `start_fen` and `uci_moves` into a `Position` while preserving full Zobrist history.
pub fn replay_position(
    start_fen: &str,
    uci_moves: &[String],
) -> Result<(Position, Vec<String>, Vec<String>), String> {
    let mut pos = Position::from_fen(start_fen).map_err(|e| format!("invalid FEN: {e}"))?;
    let mut history_uci = Vec::with_capacity(uci_moves.len());
    let mut history_san = Vec::with_capacity(uci_moves.len());

    for (idx, raw) in uci_moves.iter().enumerate() {
        let mv = pos
            .parse_uci_move(raw.trim())
            .map_err(|e| format!("move {} ('{raw}'): {e}", idx + 1))?;
        let san = format_san(&pos, mv)
            .map_err(|e| format!("move {} ('{raw}') SAN error: {e}", idx + 1))?;
        history_uci.push(mv.to_uci());
        history_san.push(san);
        pos.make_move(mv);
    }

    Ok((pos, history_uci, history_san))
}

pub fn inspect_position(
    start_fen: &str,
    uci_moves: &[String],
) -> Result<PositionSnapshotDto, String> {
    let (pos, history_uci, history_san) = replay_position(start_fen, uci_moves)?;

    let mut board = Vec::with_capacity(64);
    for sq in Square::ALL {
        board.push(pos.piece_at(sq).map(|(c, p)| PieceDto {
            color: color_str(c),
            piece: piece_str(p),
        }));
    }

    let us = pos.side_to_move();
    let in_check_square = if pos.is_in_check(us) {
        pos.king_square(us).map(|sq| sq.raw())
    } else {
        None
    };

    let legal = pos.legal_moves();
    let mut legal_moves = Vec::with_capacity(legal.len());
    for &mv in &legal {
        let san = format_san_with_legal(&pos, mv, &legal)
            .map_err(|e| format!("failed to format legal move {}: {e}", mv.to_uci()))?;
        legal_moves.push(LegalMoveDto {
            uci: mv.to_uci(),
            san,
            from: mv.from().raw(),
            to: mv.to().raw(),
            is_capture: mv.is_capture(),
            is_promo: mv.is_promotion(),
            promo_piece: mv.promotion_piece().map(piece_str),
        });
    }

    Ok(PositionSnapshotDto {
        fen: pos.to_fen(),
        board,
        side_to_move: color_str(us),
        in_check_square,
        status: status_to_dto(pos.game_status()),
        legal_moves,
        history_uci,
        history_san,
        halfmove_clock: pos.halfmove_clock(),
        fullmove_number: pos.fullmove_number(),
    })
}

/// Parses a whitespace-separated SAN or UCI move list (including numbered PGN text) from `start_fen`.
pub fn parse_move_sequence(start_fen: &str, text: &str) -> Result<ParsedMovesDto, String> {
    let mut pos = Position::from_fen(start_fen).map_err(|e| format!("invalid FEN: {e}"))?;
    let normalized_start = pos.to_fen();
    let cleaned = strip_comments(text);

    let mut uci_moves = Vec::new();
    let mut san_moves = Vec::new();

    for raw_tok in cleaned.split_whitespace() {
        if is_result_token(raw_tok) {
            continue;
        }
        let stripped = strip_move_number_prefix(raw_tok);
        if stripped.is_empty() {
            continue;
        }
        let tok = stripped.trim_end_matches(['!', '?']);
        if tok.is_empty() {
            continue;
        }

        let ply_num = uci_moves.len() + 1;
        let mv = parse_san(&pos, tok)
            .or_else(|san_err| {
                pos.parse_uci_move(tok)
                    .map_err(|uci_err| format!("{san_err} / {uci_err}"))
            })
            .map_err(|e| format!("ply {ply_num} ('{tok}'): {e}"))?;

        let san = format_san(&pos, mv)
            .map_err(|e| format!("ply {ply_num} ('{tok}') SAN error: {e}"))?;
        uci_moves.push(mv.to_uci());
        san_moves.push(san);
        pos.make_move(mv);
    }

    Ok(ParsedMovesDto {
        start_fen: normalized_start,
        uci_moves,
        san_moves,
    })
}

pub fn static_eval(start_fen: &str, uci_moves: &[String], use_nnue: bool) -> Result<i32, String> {
    let pos = replay_position_board(start_fen, uci_moves)?;
    let mode = if use_nnue {
        EvalMode::Nnue
    } else {
        EvalMode::Hce
    };
    Ok(evaluate_with_mode(&pos, mode))
}

pub struct SearchEngine {
    searcher: Searcher,
}

impl SearchEngine {
    pub fn new(hash_mb: Option<usize>) -> Self {
        let clamped = hash_mb.unwrap_or(DEFAULT_HASH_MB).clamp(1, 256);
        Self {
            searcher: Searcher::new(clamped),
        }
    }

    pub fn clear_hash(&mut self) {
        self.searcher.clear();
    }

    pub fn set_eval_mode(&mut self, use_nnue: bool) {
        self.searcher.set_eval_mode(if use_nnue {
            EvalMode::Nnue
        } else {
            EvalMode::Hce
        });
    }

    pub fn set_multi_pv(&mut self, count: usize) {
        self.searcher.set_multi_pv(count);
    }

    pub fn set_tablebases(&mut self, tb: Option<Arc<TablebaseSet>>) {
        self.searcher.set_tablebases(tb);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn search<F>(
        &mut self,
        start_fen: &str,
        uci_moves: &[String],
        limits_dto: &SearchLimitsDto,
        use_nnue: bool,
        clock_ms: Option<ClockFn>,
        multi_pv: usize,
        mut on_info: F,
    ) -> Result<SearchResultDto, String>
    where
        F: FnMut(&SearchInfoDto),
    {
        let pos = replay_position_board(start_fen, uci_moves)?;
        self.set_eval_mode(use_nnue);
        self.set_multi_pv(multi_pv.max(1));
        match pos.game_status() {
            GameStatus::Ongoing => {}
            GameStatus::Draw(_) => {
                return Ok(SearchResultDto {
                    best_move_uci: None,
                    best_move_san: None,
                    score_cp: 0,
                    mate_moves: None,
                    depth: 0,
                    seldepth: 0,
                    nodes: 0,
                    time_ms: 0,
                    tb_hits: 0,
                    pv_uci: Vec::new(),
                    pv_san: Vec::new(),
                    pv_lines: Vec::new(),
                });
            }
            GameStatus::Checkmate { .. } | GameStatus::Stalemate { .. } => {
                let score_cp = -vanguard::MATE_SCORE;
                return Ok(SearchResultDto {
                    best_move_uci: None,
                    best_move_san: None,
                    score_cp,
                    mate_moves: score_to_mate_moves(score_cp),
                    depth: 0,
                    seldepth: 0,
                    nodes: 0,
                    time_ms: 0,
                    tb_hits: 0,
                    pv_uci: Vec::new(),
                    pv_san: Vec::new(),
                    pv_lines: Vec::new(),
                });
            }
        }

        let limits = SearchLimits {
            max_depth: limits_dto.max_depth,
            max_nodes: limits_dto.max_nodes,
            movetime_ms: limits_dto.movetime_ms,
            wtime_ms: limits_dto.wtime_ms,
            btime_ms: limits_dto.btime_ms,
            winc_ms: limits_dto.winc_ms,
            binc_ms: limits_dto.binc_ms,
            movestogo: limits_dto.movestogo,
            infinite: limits_dto.infinite,
            clock_ms,
        };

        let result = self.searcher.search_with_callback(&pos, &limits, |info| {
            let (pv_uci, pv_san) = format_pv(&pos, &info.pv);
            let dto = SearchInfoDto {
                depth: info.depth,
                seldepth: info.seldepth,
                multipv: info.multipv,
                score_cp: info.score,
                mate_moves: score_to_mate_moves(info.score),
                nodes: info.nodes,
                time_ms: info.time_ms,
                nps: info.nps,
                hashfull: info.hashfull,
                tb_hits: info.tb_hits,
                pv_uci,
                pv_san,
            };
            on_info(&dto);
        });

        let best_move_uci = result.best_move.map(Move::to_uci);
        let best_move_san = result.best_move.and_then(|mv| format_san(&pos, mv).ok());
        let pv_lines: Vec<PvLineDto> = result
            .pv_lines
            .iter()
            .map(|line| {
                let (pv_uci, pv_san) = format_pv(&pos, &line.pv);
                PvLineDto {
                    multipv: line.multipv,
                    score_cp: line.score,
                    mate_moves: score_to_mate_moves(line.score),
                    pv_uci,
                    pv_san,
                }
            })
            .collect();
        let (pv_uci, pv_san) = if let Some(first) = pv_lines.first() {
            (first.pv_uci.clone(), first.pv_san.clone())
        } else {
            format_pv(&pos, &result.pv)
        };

        Ok(SearchResultDto {
            best_move_uci,
            best_move_san,
            score_cp: result.score,
            mate_moves: score_to_mate_moves(result.score),
            depth: result.depth,
            seldepth: result.seldepth,
            nodes: result.nodes,
            time_ms: result.time_ms,
            tb_hits: result.tb_hits,
            pv_uci,
            pv_san,
            pv_lines,
        })
    }
}

fn format_pv(pos: &Position, pv: &[Move]) -> (Vec<String>, Vec<String>) {
    let mut uci = Vec::with_capacity(pv.len());
    let mut san = Vec::with_capacity(pv.len());
    let mut scratch = pos.clone();

    for &mv in pv {
        let Ok(san_str) = format_san(&scratch, mv) else {
            break;
        };
        uci.push(mv.to_uci());
        san.push(san_str);
        scratch.make_move(mv);
    }

    (uci, san)
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut brace_depth = 0u32;
    let mut in_line_comment = false;

    for ch in text.chars() {
        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
                out.push(' ');
            }
            continue;
        }
        if brace_depth > 0 {
            if ch == '}' {
                brace_depth -= 1;
                out.push(' ');
            } else if ch == '{' {
                brace_depth += 1;
            }
            continue;
        }
        match ch {
            '{' => brace_depth += 1,
            ';' => in_line_comment = true,
            _ => out.push(ch),
        }
    }
    out
}

#[inline]
fn is_result_token(tok: &str) -> bool {
    matches!(tok, "1-0" | "0-1" | "1/2-1/2" | "*")
}

fn strip_move_number_prefix(tok: &str) -> &str {
    let bytes = tok.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i < bytes.len() && bytes[i] == b'.' {
        while i < bytes.len() && bytes[i] == b'.' {
            i += 1;
        }
        return &tok[i..];
    }
    tok
}
