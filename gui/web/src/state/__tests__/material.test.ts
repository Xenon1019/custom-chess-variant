import { describe, expect, it } from 'vitest';
import type { PieceDto } from '../../engine';
import { computeMaterialDisplay } from '../material';

function emptyBoard(): Array<PieceDto | null> {
  return Array(64).fill(null);
}

describe('computeMaterialDisplay', () => {
  it('returns empty captured arrays and 0 advantage on balanced startpos', () => {
    const board = emptyBoard();
    board[0] = { color: 'w', piece: 'r' };
    board[1] = { color: 'w', piece: 'n' };
    board[2] = { color: 'w', piece: 'b' };
    board[3] = { color: 'w', piece: 'k' };
    board[4] = { color: 'w', piece: 'q' };
    board[8] = { color: 'w', piece: 'p' };

    board[56] = { color: 'b', piece: 'r' };
    board[57] = { color: 'b', piece: 'n' };
    board[58] = { color: 'b', piece: 'b' };
    board[59] = { color: 'b', piece: 'q' };
    board[60] = { color: 'b', piece: 'k' };
    board[48] = { color: 'b', piece: 'p' };

    expect(computeMaterialDisplay(board)).toEqual({
      w: { captured: [], advantage: 0 },
      b: { captured: [], advantage: 0 },
    });
  });

  it('reports single capture imbalance in descending piece order', () => {
    const board = emptyBoard();
    board[3] = { color: 'w', piece: 'k' };
    board[4] = { color: 'w', piece: 'q' };
    board[8] = { color: 'w', piece: 'p' };
    board[60] = { color: 'b', piece: 'k' };

    expect(computeMaterialDisplay(board)).toEqual({
      w: { captured: ['q', 'p'], advantage: 10 },
      b: { captured: [], advantage: 0 },
    });
  });

  it('handles asymmetric trades (Queen vs 2 Rooks)', () => {
    const board = emptyBoard();
    board[3] = { color: 'w', piece: 'k' };
    board[4] = { color: 'w', piece: 'q' };
    board[60] = { color: 'b', piece: 'k' };
    board[56] = { color: 'b', piece: 'r' };
    board[63] = { color: 'b', piece: 'r' };

    expect(computeMaterialDisplay(board)).toEqual({
      w: { captured: ['q'], advantage: 0 },
      b: { captured: ['r', 'r'], advantage: 1 },
    });
  });

  it('handles Vanguard promotion surplus on custom FEN boards', () => {
    const board = emptyBoard();
    board[3] = { color: 'w', piece: 'k' };
    board[56] = { color: 'w', piece: 'r' }; // a8 promotion
    board[59] = { color: 'w', piece: 'q' }; // d8 promotion
    board[60] = { color: 'b', piece: 'k' };
    board[0] = { color: 'b', piece: 'r' };

    expect(computeMaterialDisplay(board)).toEqual({
      w: { captured: ['q'], advantage: 9 },
      b: { captured: [], advantage: 0 },
    });
  });
});
