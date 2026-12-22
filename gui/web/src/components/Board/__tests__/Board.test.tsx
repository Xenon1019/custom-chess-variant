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

  it('exposes valid ARIA grid/row/gridcell structure and supports keyboard navigation and moves', () => {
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

    const grid = screen.getByRole('grid', { name: 'Vanguard chessboard' });
    expect(grid.querySelectorAll('[role="row"]')).toHaveLength(8);
    expect(grid.querySelectorAll('[role="gridcell"]')).toHaveLength(64);

    // Roving tabIndex: exactly one button is tabbable (d1 by default).
    const buttons = Array.from(grid.querySelectorAll('button[data-square]'));
    expect(buttons.filter((b) => b.getAttribute('tabindex') === '0')).toHaveLength(1);
    expect(buttons.filter((b) => b.getAttribute('tabindex') === '-1')).toHaveLength(63);

    const d1 = container.querySelector('[data-square="d1"]') as HTMLButtonElement;
    d1.focus();
    fireEvent.keyDown(d1, { key: 'ArrowUp' });

    const d2 = container.querySelector('[data-square="d2"]') as HTMLButtonElement;
    expect(document.activeElement).toBe(d2);
    expect(d2.getAttribute('tabindex')).toBe('0');

    // Enter selects d2 pawn and shows d3 dot; Escape deselects.
    fireEvent.keyDown(d2, { key: 'Enter' });
    expect(container.querySelector('[data-legal-dot="d3"]')).toBeInTheDocument();
    fireEvent.keyDown(d2, { key: 'Escape' });
    expect(container.querySelectorAll('[data-legal-dot]')).toHaveLength(0);

    // Space selects d2, ArrowUp moves focus to d3, Enter commits d2d3.
    fireEvent.keyDown(d2, { key: ' ' });
    fireEvent.keyDown(d2, { key: 'ArrowUp' });
    const d3 = container.querySelector('[data-square="d3"]') as HTMLButtonElement;
    expect(document.activeElement).toBe(d3);
    fireEvent.keyDown(d3, { key: 'Enter' });
    expect(onMove).toHaveBeenCalledWith('d2d3');
  });

  it('supports click-to-deselect, ignores secondary touch pointers, and skips slide on backward step', () => {
    const { container, rerender } = render(
      <Board
        snapshot={makeStartposSnapshot()}
        flipped={false}
        themeId="slate"
        lastMove={null}
        onMove={vi.fn()}
      />,
    );

    const d2 = container.querySelector('[data-square="d2"]')!;
    const grid = screen.getByRole('grid', { name: 'Vanguard chessboard' });

    // Secondary touch pointer must be ignored (define isPrimary explicitly since jsdom lacks PointerEvent).
    const secondaryEvent = new MouseEvent('pointerdown', {
      bubbles: true,
      cancelable: true,
      button: 0,
    });
    Object.defineProperty(secondaryEvent, 'pointerId', { value: 9 });
    Object.defineProperty(secondaryEvent, 'isPrimary', { value: false });
    fireEvent(d2, secondaryEvent);
    expect(container.querySelectorAll('[data-legal-dot]')).toHaveLength(0);

    // First click selects d2.
    fireEvent.pointerDown(d2, { button: 0, pointerId: 1, isPrimary: true });
    fireEvent.pointerUp(grid, { pointerId: 1 });
    expect(container.querySelector('[data-legal-dot="d3"]')).toBeInTheDocument();

    // Second click on d2 deselects it.
    fireEvent.pointerDown(d2, { button: 0, pointerId: 2, isPrimary: true });
    fireEvent.pointerUp(grid, { pointerId: 2 });
    expect(container.querySelectorAll('[data-legal-dot]')).toHaveLength(0);

    // Advance 1 ply (0 -> 1) => piece-slide applied on destination square.
    const ply1 = makeStartposSnapshot();
    ply1.historyUci = ['d2d3'];
    ply1.board[11] = null;
    ply1.board[19] = { color: 'w', piece: 'p' };
    rerender(
      <Board
        snapshot={ply1}
        flipped={false}
        themeId="slate"
        lastMove={{ from: 11, to: 19 }}
        onMove={vi.fn()}
      />,
    );
    expect(container.querySelector('[data-square="d3"] .piece-slide')).toBeInTheDocument();

    // Step backward (2 -> 1) => must NOT apply piece-slide.
    const ply2 = makeStartposSnapshot();
    ply2.historyUci = ['d2d3', 'd7d6'];
    rerender(
      <Board
        snapshot={ply2}
        flipped={false}
        themeId="slate"
        lastMove={{ from: 51, to: 43 }}
        onMove={vi.fn()}
      />,
    );
    rerender(
      <Board
        snapshot={ply1}
        flipped={false}
        themeId="slate"
        lastMove={{ from: 11, to: 19 }}
        onMove={vi.fn()}
      />,
    );
    expect(container.querySelector('[data-square="d3"] .piece-slide')).not.toBeInTheDocument();
  });

  it('queues and cancels premoves via click, keyboard, Escape, and right-click with zero legal dots', () => {
    const onSetPremove = vi.fn();
    const snap = makeStartposSnapshot();
    snap.sideToMove = 'b'; // Opponent's turn -> White can premove

    const { container, rerender } = render(
      <Board
        snapshot={snap}
        flipped={false}
        themeId="slate"
        lastMove={null}
        interactive={false}
        premoveColor="w"
        premove={null}
        onSetPremove={onSetPremove}
        onMove={vi.fn()}
      />,
    );

    const grid = screen.getByRole('grid', { name: 'Vanguard chessboard' });
    const d2 = container.querySelector('[data-square="d2"]') as HTMLButtonElement;
    const d3 = container.querySelector('[data-square="d3"]') as HTMLButtonElement;

    // Clicking White pawn d2 shows NO legal dots in premove mode.
    fireEvent.pointerDown(d2, { button: 0, pointerId: 1 });
    fireEvent.pointerUp(grid, { pointerId: 1 });
    expect(container.querySelectorAll('[data-legal-dot]')).toHaveLength(0);

    // Clicking d3 queues premove { from: 11 (d2), to: 19 (d3) }.
    fireEvent.pointerDown(d3, { button: 0, pointerId: 2 });
    expect(onSetPremove).toHaveBeenCalledWith({ from: 11, to: 19 });

    // Keyboard queue works too (Enter on d2, ArrowUp, Enter on d3).
    onSetPremove.mockClear();
    d2.focus();
    fireEvent.keyDown(d2, { key: 'Enter' });
    fireEvent.keyDown(d2, { key: 'ArrowUp' });
    fireEvent.keyDown(d3, { key: 'Enter' });
    expect(onSetPremove).toHaveBeenCalledWith({ from: 11, to: 19 });

    // Active premove renders [data-premove] highlights; Escape & right-click cancel.
    rerender(
      <Board
        snapshot={snap}
        flipped={false}
        themeId="slate"
        lastMove={null}
        interactive={false}
        premoveColor="w"
        premove={{ from: 11, to: 19 }}
        onSetPremove={onSetPremove}
        onMove={vi.fn()}
      />,
    );
    expect(container.querySelector('[data-premove="d2"]')).toBeInTheDocument();
    expect(container.querySelector('[data-premove="d3"]')).toBeInTheDocument();

    onSetPremove.mockClear();
    fireEvent.keyDown(d2, { key: 'Escape' });
    expect(onSetPremove).toHaveBeenCalledWith(null);

    onSetPremove.mockClear();
    fireEvent.contextMenu(grid);
    expect(onSetPremove).toHaveBeenCalledWith(null);
  });
});
