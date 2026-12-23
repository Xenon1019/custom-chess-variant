import type {
  ColorCode,
  EngineAdapter,
  PieceDto,
  PieceType,
  PositionSnapshot,
} from '../engine';

export type EditorTool =
  | { kind: 'place'; color: ColorCode; piece: PieceType }
  | { kind: 'move' }
  | { kind: 'erase' };

export interface EditorBoardState {
  squares: Array<PieceDto | null>;
  sideToMove: ColorCode;
  halfmove: number;
  fullmove: number;
}

export type EditorValidationResult =
  | { valid: true; fen: string; snapshot: PositionSnapshot }
  | { valid: false; fen: string; error: string };

const PIECE_TO_CHAR: Record<PieceType, string> = {
  p: 'p',
  n: 'n',
  b: 'b',
  r: 'r',
  q: 'q',
  k: 'k',
};

const CHAR_TO_PIECE: Record<string, PieceType> = {
  p: 'p',
  n: 'n',
  b: 'b',
  r: 'r',
  q: 'q',
  k: 'k',
};

export function createEmptyEditorState(): EditorBoardState {
  return {
    squares: Array<PieceDto | null>(64).fill(null),
    sideToMove: 'w',
    halfmove: 0,
    fullmove: 1,
  };
}

export function createKingsOnlyEditorState(): EditorBoardState {
  const squares = Array<PieceDto | null>(64).fill(null);
  squares[3] = { color: 'w', piece: 'k' }; // d1
  squares[60] = { color: 'b', piece: 'k' }; // e8
  return {
    squares,
    sideToMove: 'w',
    halfmove: 0,
    fullmove: 1,
  };
}

/**
 * Parses board placement and clock metadata from a FEN string into 64-square editor state.
 * Falls back safely to an empty board when the input is blank or malformed.
 */
export function parseEditorBoardFromFen(fen: string): EditorBoardState {
  const trimmed = fen.trim();
  if (!trimmed) {
    return createEmptyEditorState();
  }

  const parts = trimmed.split(/\s+/);
  const placement = parts[0] ?? '';
  const ranks = placement.split('/');
  if (ranks.length !== 8) {
    return createEmptyEditorState();
  }

  const squares = Array<PieceDto | null>(64).fill(null);
  for (let rIdx = 0; rIdx < 8; rIdx += 1) {
    const rank = 7 - rIdx;
    const rankStr = ranks[rIdx];
    let file = 0;
    for (const ch of rankStr) {
      if (ch >= '1' && ch <= '8') {
        file += Number(ch);
      } else {
        const lower = ch.toLowerCase();
        const piece = CHAR_TO_PIECE[lower];
        if (!piece || file >= 8) {
          return createEmptyEditorState();
        }
        const color: ColorCode = ch === ch.toUpperCase() ? 'w' : 'b';
        squares[rank * 8 + file] = { color, piece };
        file += 1;
      }
    }
    if (file !== 8) {
      return createEmptyEditorState();
    }
  }

  const sideToMove: ColorCode = parts[1] === 'b' ? 'b' : 'w';
  const parsedHalf = Number.parseInt(parts[4] ?? '0', 10);
  const halfmove = Number.isFinite(parsedHalf) && parsedHalf >= 0 ? Math.min(150, parsedHalf) : 0;
  const parsedFull = Number.parseInt(parts[5] ?? '1', 10);
  const fullmove =
    Number.isFinite(parsedFull) && parsedFull >= 1 ? Math.min(999, parsedFull) : 1;

  return {
    squares,
    sideToMove,
    halfmove,
    fullmove,
  };
}

/**
 * Serializes editor board state to a 6-field FEN string.
 * Castling and en passant fields are always `- -` because Vanguard prohibits both.
 */
export function serializeEditorFen(state: EditorBoardState): string {
  const ranks: string[] = [];

  for (let rank = 7; rank >= 0; rank -= 1) {
    let rankStr = '';
    let emptyRun = 0;
    for (let file = 0; file < 8; file += 1) {
      const piece = state.squares[rank * 8 + file];
      if (!piece) {
        emptyRun += 1;
      } else {
        if (emptyRun > 0) {
          rankStr += String(emptyRun);
          emptyRun = 0;
        }
        const ch = PIECE_TO_CHAR[piece.piece];
        rankStr += piece.color === 'w' ? ch.toUpperCase() : ch;
      }
    }
    if (emptyRun > 0) {
      rankStr += String(emptyRun);
    }
    ranks.push(rankStr);
  }

  const halfmove =
    Number.isFinite(state.halfmove) && state.halfmove >= 0 ? Math.trunc(state.halfmove) : 0;
  const fullmove =
    Number.isFinite(state.fullmove) && state.fullmove >= 1 ? Math.trunc(state.fullmove) : 1;

  return `${ranks.join('/')} ${state.sideToMove} - - ${halfmove} ${fullmove}`;
}

/**
 * Validates editor position strictly through `vanguard-wasm` (`adapter.inspectPosition`).
 */
export function validateEditorPosition(
  adapter: EngineAdapter,
  state: EditorBoardState,
): EditorValidationResult {
  const fen = serializeEditorFen(state);
  try {
    const snapshot = adapter.inspectPosition(fen, []);
    return {
      valid: true,
      fen: snapshot.fen,
      snapshot,
    };
  } catch (err: unknown) {
    return {
      valid: false,
      fen,
      error: err instanceof Error ? err.message : String(err),
    };
  }
}
