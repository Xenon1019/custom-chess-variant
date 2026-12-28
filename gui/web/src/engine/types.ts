export type ColorCode = 'w' | 'b';
export type PieceType = 'p' | 'n' | 'b' | 'r' | 'q' | 'k';
export type DrawReason = 'threefold' | 'fifty_move' | 'insufficient_material';
export type EvalMode = 'nnue' | 'hce';
export type EngineSlot = 'default' | 'white' | 'black';

export interface PieceDto {
  color: ColorCode;
  piece: PieceType;
}

export interface LegalMoveDto {
  uci: string;
  san: string;
  from: number;
  to: number;
  isCapture: boolean;
  isPromo: boolean;
  promoPiece: PieceType | null;
}

export type GameStatusDto =
  | { kind: 'ongoing' }
  | { kind: 'checkmate'; winner: ColorCode }
  | { kind: 'stalemate_loss'; winner: ColorCode }
  | { kind: 'draw'; reason: DrawReason };

export interface PositionSnapshot {
  fen: string;
  board: Array<PieceDto | null>;
  sideToMove: ColorCode;
  inCheckSquare: number | null;
  status: GameStatusDto;
  legalMoves: LegalMoveDto[];
  historyUci: string[];
  historySan: string[];
  halfmoveClock: number;
  fullmoveNumber: number;
}

export interface ParsedMoves {
  startFen: string;
  uciMoves: string[];
  sanMoves: string[];
}

export interface SearchLimits {
  maxDepth?: number;
  maxNodes?: number;
  movetimeMs?: number;
  wtimeMs?: number;
  btimeMs?: number;
  wincMs?: number;
  bincMs?: number;
  movestogo?: number;
  infinite?: boolean;
}

export interface SearchInfo {
  depth: number;
  seldepth: number;
  multipv: number;
  scoreCp: number;
  mateMoves: number | null;
  nodes: number;
  timeMs: number;
  nps: number;
  hashfull: number;
  tbHits?: number;
  pvUci: string[];
  pvSan: string[];
}

export interface SearchPvLine {
  multipv: number;
  scoreCp: number;
  mateMoves: number | null;
  pvUci: string[];
  pvSan: string[];
}

export interface SearchResult {
  bestMoveUci: string | null;
  bestMoveSan: string | null;
  scoreCp: number;
  mateMoves: number | null;
  depth: number;
  seldepth: number;
  nodes: number;
  timeMs: number;
  tbHits?: number;
  pvUci: string[];
  pvSan: string[];
  pvLines?: SearchPvLine[];
}

export type TbWdlCode = 'win' | 'cursed_win' | 'draw' | 'blessed_loss' | 'loss';

export interface TbStatus {
  loaded: boolean;
  maxMen: number;
  wdlTables: number;
  dtzTables: number;
  dtmTables: number;
}

export interface TbProbeResult {
  wdl: TbWdlCode;
  dtz: number | null;
  dtm: number | null;
  optimalMovesUci: string[];
  optimalMovesSan: string[];
}

export interface PvLine {
  rank: number;
  scoreCp: number;
  mateMoves: number | null;
  depth: number;
  pvUci: string[];
  pvSan: string[];
}
