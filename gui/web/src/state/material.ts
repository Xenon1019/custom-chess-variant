import type { PieceDto, PieceType } from '../engine';

type NonKingPiece = Exclude<PieceType, 'k'>;

export const PIECE_VALUES: Record<NonKingPiece, number> = {
  p: 1,
  n: 3,
  b: 3,
  r: 5,
  q: 9,
};

const DISPLAY_ORDER: ReadonlyArray<NonKingPiece> = ['q', 'r', 'b', 'n', 'p'];

export interface MaterialSideDisplay {
  captured: NonKingPiece[];
  advantage: number;
}

export interface MaterialDisplay {
  w: MaterialSideDisplay;
  b: MaterialSideDisplay;
}

/**
 * Computes net material imbalance directly from the current board occupancy.
 * Works accurately across startpos, arbitrary custom FENs, and destination-file
 * promotions without tracking capture history or duplicating variant rules.
 */
export function computeMaterialDisplay(
  board: ReadonlyArray<PieceDto | null>,
): MaterialDisplay {
  const counts: Record<'w' | 'b', Record<NonKingPiece, number>> = {
    w: { p: 0, n: 0, b: 0, r: 0, q: 0 },
    b: { p: 0, n: 0, b: 0, r: 0, q: 0 },
  };

  for (const sq of board) {
    if (!sq || sq.piece === 'k') {
      continue;
    }
    counts[sq.color][sq.piece] += 1;
  }

  let wScore = 0;
  let bScore = 0;
  const wCaptured: NonKingPiece[] = [];
  const bCaptured: NonKingPiece[] = [];

  for (const piece of DISPLAY_ORDER) {
    const wc = counts.w[piece];
    const bc = counts.b[piece];
    wScore += wc * PIECE_VALUES[piece];
    bScore += bc * PIECE_VALUES[piece];
    if (wc > bc) {
      for (let i = 0; i < wc - bc; i++) {
        wCaptured.push(piece);
      }
    } else if (bc > wc) {
      for (let i = 0; i < bc - wc; i++) {
        bCaptured.push(piece);
      }
    }
  }

  const diff = wScore - bScore;
  return {
    w: { captured: wCaptured, advantage: diff > 0 ? diff : 0 },
    b: { captured: bCaptured, advantage: diff < 0 ? -diff : 0 },
  };
}
