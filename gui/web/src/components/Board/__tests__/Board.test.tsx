import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { PositionSnapshot } from '../../../engine';
import { Board } from '../Board';

function makeStartposSnapshot(): PositionSnapshot {
  const board: PositionSnapshot['board'] = Array(64).fill(null);
  board[3] = { color: 'w', piece: 'k' }; // d1
  board[4] = { color: 'w', piece: 'q' }; // e1
  board[11] = { color: 'w', piece: 'p' }; // d2
  board[59] = { color: 'b', piece: 'q' }; // d8
  board[60] = { color: 'b', piece: 'k' }; // e8

  return {
    fen: 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1',
    board,
    sideToMove: 'w',
    inCheckSquare: null,
    status: { kind: 'ongoing' },
    legalMoves: [
      {
        uci: 'd2d3',
        san: 'd3',
        from: 11,
        to: 19,
        isCapture: false,
        isPromo: false,
        promoPiece: null,
      },
    ],
    historyUci: [],
    historySan: [],
    halfmoveClock: 0,
    fullmoveNumber: 1,
  };
}

describe('Board', () => {
  it('renders 64 squares with Vanguard Kd1/Qe1 and zero external URLs', () => {
    const { container } = render(
      <Board
        snapshot={makeStartposSnapshot()}
        flipped={false}
        themeId="slate"
        lastMove={null}
        onMove={vi.fn()}
      />,
    );

    const grid = screen.getByRole('grid', { name: 'Vanguard chessboard' });
    expect(grid.querySelectorAll('[data-square]')).toHaveLength(64);
    expect(grid.querySelector('[data-square="d1"]')?.getAttribute('data-piece')).toBe('wk');
    expect(grid.querySelector('[data-square="e1"]')?.getAttribute('data-piece')).toBe('wq');
    expect(grid.querySelector('[data-square="d8"]')?.getAttribute('data-piece')).toBe('bq');
    expect(grid.querySelector('[data-square="e8"]')?.getAttribute('data-piece')).toBe('bk');
    expect(container.innerHTML).not.toMatch(/https?:\/\//);
  });

  it('shows legal dot only on d3 when d2 is clicked and emits d2d3 on target click', () => {
    const onMove = vi.fn();
    const { container } = render(
      <Board
        snapshot={makeStartposSnapshot()}
        flipped={false}
        themeId="slate"
        lastMove={null}
        onMove={onMove}
      />,
    );

    const d2 = container.querySelector('[data-square="d2"]')!;
    fireEvent.pointerDown(d2, { button: 0, pointerId: 1 });

    expect(container.querySelectorAll('[data-legal-dot]')).toHaveLength(1);
    expect(container.querySelector('[data-legal-dot="d3"]')).toBeInTheDocument();

    const d3 = container.querySelector('[data-square="d3"]')!;
    fireEvent.pointerDown(d3, { button: 0, pointerId: 2 });
    expect(onMove).toHaveBeenCalledWith('d2d3');
  });

  it('reverses square order when flipped and highlights inCheckSquare', () => {
    const snap = makeStartposSnapshot();
    snap.inCheckSquare = 3; // d1

    const { container } = render(
      <Board snapshot={snap} flipped={true} themeId="walnut" lastMove={null} onMove={vi.fn()} />,
    );

    const squares = container.querySelectorAll('[data-square]');
    expect(squares[0].getAttribute('data-square')).toBe('h1');
    expect(squares[63].getAttribute('data-square')).toBe('a8');
    expect(container.querySelector('[data-square="d1"] [data-check="true"]')).toBeInTheDocument();
  });
});
