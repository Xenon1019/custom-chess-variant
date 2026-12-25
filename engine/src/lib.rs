pub mod attacks;
#[cfg(not(target_arch = "wasm32"))]
pub mod bench;
pub mod board;
pub mod eval;
pub mod fen;
pub mod movegen;
pub mod moves;
pub mod nnue;
pub mod perft;
pub mod san;
pub mod search;
#[cfg(not(target_arch = "wasm32"))]
pub mod sprt;
pub mod tb;
pub mod time;
pub mod tt;
pub mod types;
#[cfg(not(target_arch = "wasm32"))]
pub mod uci;
pub mod variant;
pub mod zobrist;

pub use board::{NullUndo, Position, UndoInfo};
pub use eval::{evaluate, evaluate_hce, evaluate_with_mode, EvalMode};
pub use fen::FenError;
pub use movegen::MoveList;
pub use moves::{parse_uci_move_syntax, Move, ParsedUciMove};
pub use perft::{divide, perft};
pub use san::{format_san, format_san_with_legal, parse_san, SanError};
pub use search::{
    score_to_mate_moves, PvLine, SearchInfo, SearchResult, Searcher, INF, MATE_SCORE,
    MATE_THRESHOLD, MAX_MULTI_PV,
};
pub use time::{ClockFn, SearchLimits};
pub use tt::TranspositionTable;
pub use types::{Bitboard, Color, DrawReason, File, GameStatus, Piece, Rank, Square};
#[cfg(not(target_arch = "wasm32"))]
pub use uci::{MoveNotation, UciEngine};
