use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::board::Position;
use crate::eval::EvalMode;
use crate::moves::Move;
use crate::nnue::{self, NnueNet, DEFAULT_EVAL_FILE};
use crate::san::format_san;
use crate::search::{score_to_mate_moves, SearchInfo, Searcher, MAX_MULTI_PV};
use crate::tb::TablebaseSet;
use crate::time::SearchLimits;
use crate::variant::{ENGINE_AUTHOR, ENGINE_NAME, ENGINE_VERSION, VARIANT_NAME};

const DEFAULT_HASH_MB: usize = 16;
const DEFAULT_MULTI_PV: usize = 1;
const DEFAULT_TB_PROBE_DEPTH: u32 = 1;
const DEFAULT_TB_PROBE_LIMIT: u32 = 5;
const DEFAULT_TB_50_MOVE_RULE: bool = true;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum MoveNotation {
    #[default]
    Uci,
    San,
    Both,
}

/// Runs the Vanguard UCI loop over standard input and standard output.
pub fn run_stdio() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut engine = UciEngine::new(stdout);
    engine.run_loop(stdin.lock());
}

pub struct UciEngine<W: Write + Send + 'static> {
    pos: Position,
    searcher: Option<Searcher>,
    hash_mb: usize,
    eval_mode: EvalMode,
    eval_file: String,
    nnue_net: Arc<NnueNet>,
    multi_pv: usize,
    tb_set: Option<Arc<TablebaseSet>>,
    tb_probe_depth: u32,
    tb_probe_limit: u32,
    tb_50_move_rule: bool,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<Searcher>>,
    notation: MoveNotation,
    out: Arc<Mutex<W>>,
}

impl<W: Write + Send + 'static> UciEngine<W> {
    pub fn new(writer: W) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let eval_mode = EvalMode::default();
        let nnue_net = nnue::default_net_arc();
        let mut searcher = Searcher::with_stop_flag(DEFAULT_HASH_MB, Arc::clone(&stop_flag));
        searcher.set_eval_mode(eval_mode);
        searcher.set_nnue_net(Arc::clone(&nnue_net));
        searcher.set_multi_pv(DEFAULT_MULTI_PV);
        searcher.set_tb_probe_depth(DEFAULT_TB_PROBE_DEPTH);
        searcher.set_tb_probe_limit(DEFAULT_TB_PROBE_LIMIT);
        searcher.set_tb_50_move_rule(DEFAULT_TB_50_MOVE_RULE);
        Self {
            pos: Position::startpos(),
            searcher: Some(searcher),
            hash_mb: DEFAULT_HASH_MB,
            eval_mode,
            eval_file: DEFAULT_EVAL_FILE.to_string(),
            nnue_net,
            multi_pv: DEFAULT_MULTI_PV,
            tb_set: None,
            tb_probe_depth: DEFAULT_TB_PROBE_DEPTH,
            tb_probe_limit: DEFAULT_TB_PROBE_LIMIT,
            tb_50_move_rule: DEFAULT_TB_50_MOVE_RULE,
            stop_flag,
            worker: None,
            notation: MoveNotation::default(),
            out: Arc::new(Mutex::new(writer)),
        }
    }

    /// Runs the command loop until `quit` or EOF, always shutting down any active worker.
    pub fn run_loop<R: BufRead>(&mut self, mut reader: R) {
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if !self.handle_line(&line) {
                        break;
                    }
                }
                Err(err) => {
                    eprintln!("uci read error: {err}");
                    break;
                }
            }
        }
        self.shutdown();
    }

    /// Stops any active search and joins its worker thread.
    pub fn shutdown(&mut self) {
        if let Some(handle) = self.worker.take() {
            self.stop_flag.store(true, Ordering::SeqCst);
            match handle.join() {
                Ok(searcher) => self.searcher = Some(searcher),
                Err(_) => {
                    eprintln!("search worker panicked; recreating searcher");
                    let mut searcher =
                        Searcher::with_stop_flag(self.hash_mb, Arc::clone(&self.stop_flag));
                    searcher.set_eval_mode(self.eval_mode);
                    searcher.set_nnue_net(Arc::clone(&self.nnue_net));
                    searcher.set_multi_pv(self.multi_pv);
                    searcher.set_tablebases(self.tb_set.as_ref().map(Arc::clone));
                    searcher.set_tb_probe_depth(self.tb_probe_depth);
                    searcher.set_tb_probe_limit(self.tb_probe_limit);
                    searcher.set_tb_50_move_rule(self.tb_50_move_rule);
                    self.searcher = Some(searcher);
                }
            }
        }
    }

    /// Handles a single UCI line. Returns `false` on `quit`, `true` otherwise.
    pub fn handle_line(&mut self, line: &str) -> bool {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return true;
        }
        let mut tokens = trimmed.split_whitespace();
        let Some(cmd) = tokens.next() else {
            return true;
        };

        match cmd {
            "uci" => self.cmd_uci(),
            "isready" => self.cmd_isready(),
            "ucinewgame" => self.cmd_ucinewgame(),
            "setoption" => self.cmd_setoption(trimmed["setoption".len()..].trim()),
            "position" => self.cmd_position(tokens),
            "go" => self.cmd_go(tokens),
            "stop" => self.shutdown(),
            "quit" => {
                self.shutdown();
                return false;
            }
            other => eprintln!("unknown UCI command: {other}"),
        }
        true
    }

    fn emit(&self, msg: &str) {
        write_line(&self.out, msg);
    }

    fn cmd_uci(&self) {
        let lines = [
            format!("id name {ENGINE_NAME} {ENGINE_VERSION}"),
            format!("id author {ENGINE_AUTHOR}"),
            format!("option name Hash type spin default {DEFAULT_HASH_MB} min 1 max 1024"),
            "option name Clear Hash type button".to_string(),
            format!("option name UCI_Variant type combo default {VARIANT_NAME} var {VARIANT_NAME}"),
            "option name MoveNotation type combo default UCI var UCI var SAN var Both".to_string(),
            "option name UseNNUE type check default true".to_string(),
            format!("option name EvalFile type string default {DEFAULT_EVAL_FILE}"),
            format!(
                "option name MultiPV type spin default {DEFAULT_MULTI_PV} min 1 max {MAX_MULTI_PV}"
            ),
            "option name SyzygyPath type string default <empty>".to_string(),
            format!(
                "option name SyzygyProbeDepth type spin default {DEFAULT_TB_PROBE_DEPTH} min 1 max 64"
            ),
            format!(
                "option name SyzygyProbeLimit type spin default {DEFAULT_TB_PROBE_LIMIT} min 0 max 5"
            ),
            format!(
                "option name Syzygy50MoveRule type check default {DEFAULT_TB_50_MOVE_RULE}"
            ),
            "uciok".to_string(),
        ];
        if let Ok(mut guard) = self.out.lock() {
            for l in &lines {
                let _ = writeln!(guard, "{l}");
            }
            let _ = guard.flush();
        }
    }

    fn cmd_isready(&self) {
        // Must respond immediately even while a search worker is active.
        self.emit("readyok");
    }

    fn cmd_ucinewgame(&mut self) {
        self.shutdown();
        if let Some(searcher) = &mut self.searcher {
            searcher.clear();
        }
        self.pos = Position::startpos();
    }

    fn cmd_setoption(&mut self, rest: &str) {
        let (name, value) = match parse_setoption_args(rest) {
            Ok(pair) => pair,
            Err(msg) => {
                eprintln!("{msg}");
                return;
            }
        };

        match name.as_str() {
            "hash" => match value.parse::<usize>() {
                Ok(mb) if (1..=1024).contains(&mb) => {
                    self.shutdown();
                    self.hash_mb = mb;
                    if let Some(searcher) = &mut self.searcher {
                        searcher.resize_hash_mb(mb);
                    }
                }
                _ => eprintln!("invalid Hash value: '{value}' (expected 1..=1024)"),
            },
            "clear hash" => {
                self.shutdown();
                if let Some(searcher) = &mut self.searcher {
                    searcher.clear();
                }
            }
            "movenotation" => match value.to_ascii_lowercase().as_str() {
                "uci" => self.notation = MoveNotation::Uci,
                "san" => self.notation = MoveNotation::San,
                "both" => self.notation = MoveNotation::Both,
                _ => eprintln!("invalid MoveNotation value: '{value}' (expected UCI|SAN|Both)"),
            },
            "usennue" => match value.to_ascii_lowercase().as_str() {
                "true" => {
                    self.shutdown();
                    self.eval_mode = EvalMode::Nnue;
                    if let Some(searcher) = &mut self.searcher {
                        searcher.set_eval_mode(EvalMode::Nnue);
                    }
                }
                "false" => {
                    self.shutdown();
                    self.eval_mode = EvalMode::Hce;
                    if let Some(searcher) = &mut self.searcher {
                        searcher.set_eval_mode(EvalMode::Hce);
                    }
                }
                _ => eprintln!("invalid UseNNUE value: '{value}' (expected true|false)"),
            },
            "evalfile" => {
                self.shutdown();
                if value.is_empty() || value == "<empty>" || value == DEFAULT_EVAL_FILE {
                    match nnue::load_default_net_from_disk() {
                        Ok(Some(net)) => {
                            self.eval_file = DEFAULT_EVAL_FILE.to_string();
                            self.nnue_net = Arc::clone(&net);
                            if let Some(searcher) = &mut self.searcher {
                                searcher.set_nnue_net(net);
                            }
                        }
                        Ok(None) => {
                            let net = nnue::default_net_arc();
                            self.eval_file = DEFAULT_EVAL_FILE.to_string();
                            self.nnue_net = Arc::clone(&net);
                            if let Some(searcher) = &mut self.searcher {
                                searcher.set_nnue_net(net);
                            }
                        }
                        Err(err) => {
                            eprintln!("failed to load EvalFile '{DEFAULT_EVAL_FILE}': {err}");
                        }
                    }
                } else {
                    match NnueNet::from_file(&value) {
                        Ok(net) => {
                            let arc = Arc::new(net);
                            self.eval_file = value;
                            self.nnue_net = Arc::clone(&arc);
                            if let Some(searcher) = &mut self.searcher {
                                searcher.set_nnue_net(arc);
                            }
                        }
                        Err(err) => {
                            eprintln!("failed to load EvalFile '{value}': {err}");
                        }
                    }
                }
            }
            "multipv" => match value.parse::<usize>() {
                Ok(n) if (1..=MAX_MULTI_PV).contains(&n) => {
                    self.shutdown();
                    self.multi_pv = n;
                    if let Some(searcher) = &mut self.searcher {
                        searcher.set_multi_pv(n);
                    }
                }
                _ => eprintln!("invalid MultiPV value: '{value}' (expected 1..={MAX_MULTI_PV})"),
            },
            "syzygypath" | "tablebasepath" => {
                self.shutdown();
                let trimmed = value.trim();
                if trimmed.is_empty() || trimmed == "<empty>" {
                    self.tb_set = None;
                    if let Some(searcher) = &mut self.searcher {
                        searcher.set_tablebases(None);
                    }
                } else {
                    match TablebaseSet::open_paths(trimmed) {
                        Ok(set) => {
                            let arc = Arc::new(set);
                            self.tb_set = Some(Arc::clone(&arc));
                            if let Some(searcher) = &mut self.searcher {
                                searcher.set_tablebases(Some(arc));
                            }
                        }
                        Err(err) => {
                            eprintln!("failed to load tablebases from '{trimmed}': {err}");
                        }
                    }
                }
            }
            "syzygyprobedepth" | "tablebaseprobedepth" => match value.parse::<u32>() {
                Ok(d) if (1..=64).contains(&d) => {
                    self.shutdown();
                    self.tb_probe_depth = d;
                    if let Some(searcher) = &mut self.searcher {
                        searcher.set_tb_probe_depth(d);
                    }
                }
                _ => eprintln!("invalid SyzygyProbeDepth value: '{value}' (expected 1..=64)"),
            },
            "syzygyprobelimit" | "tablebaseprobelimit" => match value.parse::<u32>() {
                Ok(l) if l <= 5 => {
                    self.shutdown();
                    self.tb_probe_limit = l;
                    if let Some(searcher) = &mut self.searcher {
                        searcher.set_tb_probe_limit(l);
                    }
                }
                _ => eprintln!("invalid SyzygyProbeLimit value: '{value}' (expected 0..=5)"),
            },
            "syzygy50moverule" | "tablebase50moverule" => match value.to_ascii_lowercase().as_str()
            {
                "true" => {
                    self.shutdown();
                    self.tb_50_move_rule = true;
                    if let Some(searcher) = &mut self.searcher {
                        searcher.set_tb_50_move_rule(true);
                    }
                }
                "false" => {
                    self.shutdown();
                    self.tb_50_move_rule = false;
                    if let Some(searcher) = &mut self.searcher {
                        searcher.set_tb_50_move_rule(false);
                    }
                }
                _ => eprintln!("invalid Syzygy50MoveRule value: '{value}' (expected true|false)"),
            },
            "uci_variant" => {
                if !value.eq_ignore_ascii_case(VARIANT_NAME) {
                    eprintln!("unsupported UCI_Variant: '{value}' (expected {VARIANT_NAME})");
                }
            }
            other => eprintln!("unknown option: '{other}'"),
        }
    }

    fn cmd_position<'a>(&mut self, mut tokens: impl Iterator<Item = &'a str>) {
        self.shutdown();

        let Some(kind) = tokens.next() else {
            eprintln!("position missing startpos|fen");
            return;
        };

        let mut candidate = match kind {
            "startpos" => Position::startpos(),
            "fen" => {
                let fen_parts: Vec<&str> = tokens.by_ref().take(6).collect();
                if fen_parts.len() != 6 {
                    eprintln!("position fen expected 6 fields, got {}", fen_parts.len());
                    return;
                }
                let fen = fen_parts.join(" ");
                match Position::from_fen(&fen) {
                    Ok(pos) => pos,
                    Err(err) => {
                        eprintln!("invalid FEN '{fen}': {err}");
                        return;
                    }
                }
            }
            other => {
                eprintln!("invalid position specifier: '{other}'");
                return;
            }
        };

        if let Some(next) = tokens.next() {
            if next != "moves" {
                eprintln!("expected 'moves' in position command, got '{next}'");
                return;
            }
            for tok in tokens {
                match candidate.parse_uci_move(tok) {
                    Ok(mv) => {
                        candidate.make_move(mv);
                    }
                    Err(err) => {
                        eprintln!("illegal move '{tok}' in position command: {err}");
                        return;
                    }
                }
            }
        }

        self.pos = candidate;
    }

    fn cmd_go<'a>(&mut self, mut tokens: impl Iterator<Item = &'a str>) {
        self.shutdown();

        let mut limits = SearchLimits::default();
        while let Some(tok) = tokens.next() {
            match tok {
                "infinite" => limits.infinite = true,
                "depth" => {
                    if !parse_opt_u32(tok, tokens.next(), &mut limits.max_depth) {
                        return;
                    }
                }
                "nodes" => {
                    if !parse_opt_u64(tok, tokens.next(), &mut limits.max_nodes) {
                        return;
                    }
                }
                "movetime" => {
                    if !parse_opt_u64(tok, tokens.next(), &mut limits.movetime_ms) {
                        return;
                    }
                }
                "wtime" => {
                    if !parse_opt_u64(tok, tokens.next(), &mut limits.wtime_ms) {
                        return;
                    }
                }
                "btime" => {
                    if !parse_opt_u64(tok, tokens.next(), &mut limits.btime_ms) {
                        return;
                    }
                }
                "winc" => {
                    if !parse_opt_u64(tok, tokens.next(), &mut limits.winc_ms) {
                        return;
                    }
                }
                "binc" => {
                    if !parse_opt_u64(tok, tokens.next(), &mut limits.binc_ms) {
                        return;
                    }
                }
                "movestogo" => {
                    if !parse_opt_u32(tok, tokens.next(), &mut limits.movestogo) {
                        return;
                    }
                }
                other => eprintln!("ignoring unsupported go token: '{other}'"),
            }
        }

        let Some(mut searcher) = self.searcher.take() else {
            eprintln!("searcher unavailable");
            return;
        };

        self.stop_flag.store(false, Ordering::SeqCst);
        let stop_flag = Arc::clone(&self.stop_flag);
        let pos = self.pos.clone();
        let notation = self.notation;
        let show_multipv = self.multi_pv > 1;
        let out = Arc::clone(&self.out);

        let handle = thread::spawn(move || {
            let result = searcher.search_with_callback(&pos, &limits, |info| {
                emit_info(&out, &pos, info, notation, show_multipv);
            });
            // In UCI infinite mode, never emit bestmove before receiving `stop`.
            if limits.infinite {
                while !stop_flag.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(1));
                }
            }
            emit_bestmove(&out, &pos, result.best_move, notation);
            searcher
        });

        self.worker = Some(handle);
    }
}

impl<W: Write + Send + 'static> Drop for UciEngine<W> {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn write_line<W: Write>(out: &Arc<Mutex<W>>, msg: &str) {
    if let Ok(mut guard) = out.lock() {
        let _ = writeln!(guard, "{msg}");
        let _ = guard.flush();
    }
}

fn parse_opt_u32(name: &str, val: Option<&str>, slot: &mut Option<u32>) -> bool {
    match val.and_then(|s| s.parse::<u32>().ok()) {
        Some(v) => {
            *slot = Some(v);
            true
        }
        None => {
            eprintln!("invalid value for go {name}");
            false
        }
    }
}

fn parse_opt_u64(name: &str, val: Option<&str>, slot: &mut Option<u64>) -> bool {
    match val.and_then(|s| s.parse::<u64>().ok()) {
        Some(v) => {
            *slot = Some(v);
            true
        }
        None => {
            eprintln!("invalid value for go {name}");
            false
        }
    }
}

fn format_score(score: i32) -> String {
    if let Some(mate) = score_to_mate_moves(score) {
        format!("mate {mate}")
    } else {
        format!("cp {score}")
    }
}

fn format_pv_uci(pv: &[Move]) -> String {
    pv.iter().map(|m| m.to_uci()).collect::<Vec<_>>().join(" ")
}

fn format_pv_san(pos: &Position, pv: &[Move]) -> String {
    let mut scratch = pos.clone_board_only();
    let mut parts = Vec::with_capacity(pv.len());
    for &mv in pv {
        match format_san(&scratch, mv) {
            Ok(s) => {
                parts.push(s);
                scratch.make_move(mv);
            }
            Err(_) => break,
        }
    }
    parts.join(" ")
}

fn emit_info<W: Write>(
    out: &Arc<Mutex<W>>,
    root_pos: &Position,
    info: &SearchInfo,
    notation: MoveNotation,
    show_multipv: bool,
) {
    let score = format_score(info.score);
    let prefix = if show_multipv {
        format!(
            "info depth {} seldepth {} multipv {} score {} nodes {} nps {} hashfull {} tbhits {} time {}",
            info.depth,
            info.seldepth,
            info.multipv,
            score,
            info.nodes,
            info.nps,
            info.hashfull,
            info.tb_hits,
            info.time_ms
        )
    } else {
        format!(
            "info depth {} seldepth {} score {} nodes {} nps {} hashfull {} tbhits {} time {}",
            info.depth,
            info.seldepth,
            score,
            info.nodes,
            info.nps,
            info.hashfull,
            info.tb_hits,
            info.time_ms
        )
    };

    match notation {
        MoveNotation::Uci => {
            let pv = format_pv_uci(&info.pv);
            if pv.is_empty() {
                write_line(out, &prefix);
            } else {
                write_line(out, &format!("{prefix} pv {pv}"));
            }
        }
        MoveNotation::San => {
            let pv = format_pv_san(root_pos, &info.pv);
            if pv.is_empty() {
                write_line(out, &prefix);
            } else {
                write_line(out, &format!("{prefix} pv {pv}"));
            }
        }
        MoveNotation::Both => {
            let pv_uci = format_pv_uci(&info.pv);
            let pv_san = format_pv_san(root_pos, &info.pv);
            if let Ok(mut guard) = out.lock() {
                if pv_uci.is_empty() {
                    let _ = writeln!(guard, "{prefix}");
                } else {
                    let _ = writeln!(guard, "{prefix} pv {pv_uci}");
                }
                if !pv_san.is_empty() {
                    let _ = writeln!(guard, "info string pv_san {pv_san}");
                }
                let _ = guard.flush();
            }
        }
    }
}

fn emit_bestmove<W: Write>(
    out: &Arc<Mutex<W>>,
    root_pos: &Position,
    best_move: Option<Move>,
    notation: MoveNotation,
) {
    let Some(mv) = best_move else {
        write_line(out, "bestmove 0000");
        return;
    };

    match notation {
        MoveNotation::Uci => write_line(out, &format!("bestmove {}", mv.to_uci())),
        MoveNotation::San => match format_san(root_pos, mv) {
            Ok(san) => write_line(out, &format!("bestmove {san}")),
            Err(err) => {
                eprintln!("failed to format bestmove SAN {}: {err}", mv.to_uci());
                write_line(out, &format!("bestmove {}", mv.to_uci()));
            }
        },
        MoveNotation::Both => {
            if let Ok(mut guard) = out.lock() {
                match format_san(root_pos, mv) {
                    Ok(san) => {
                        let _ = writeln!(guard, "info string bestmove_san {san}");
                    }
                    Err(err) => {
                        eprintln!("failed to format bestmove SAN {}: {err}", mv.to_uci());
                    }
                }
                let _ = writeln!(guard, "bestmove {}", mv.to_uci());
                let _ = guard.flush();
            }
        }
    }
}

/// Parses the arguments after `setoption`, preserving raw whitespace inside `value`
/// (and stripping one optional matching pair of surrounding double quotes).
fn parse_setoption_args(rest: &str) -> Result<(String, String), &'static str> {
    let mut i = 0usize;
    let bytes = rest.as_bytes();

    let skip_ws = |idx: &mut usize| {
        while *idx < bytes.len() && bytes[*idx].is_ascii_whitespace() {
            *idx += 1;
        }
    };
    let next_token = |idx: &mut usize| -> Option<(usize, usize)> {
        skip_ws(idx);
        if *idx >= bytes.len() {
            return None;
        }
        let start = *idx;
        while *idx < bytes.len() && !bytes[*idx].is_ascii_whitespace() {
            *idx += 1;
        }
        Some((start, *idx))
    };

    let Some((ns, ne)) = next_token(&mut i) else {
        return Err("setoption missing 'name'");
    };
    if &rest[ns..ne] != "name" {
        return Err("setoption missing 'name'");
    }

    let mut name_parts = Vec::new();
    let mut value_raw = "";
    while let Some((ts, te)) = next_token(&mut i) {
        let tok = &rest[ts..te];
        if tok == "value" {
            value_raw = rest[te..].trim();
            break;
        }
        name_parts.push(tok);
    }

    if name_parts.is_empty() {
        return Err("setoption missing option name");
    }

    let unquoted = if value_raw.len() >= 2 && value_raw.starts_with('"') && value_raw.ends_with('"')
    {
        &value_raw[1..value_raw.len() - 1]
    } else {
        value_raw
    };

    Ok((name_parts.join(" ").to_ascii_lowercase(), unquoted.to_string()))
}
