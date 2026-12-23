import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { EngineAdapter, PositionSnapshot } from '../../engine';
import { BoardEditorModal } from '../BoardEditorModal';

const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1';

function makeEditorAdapter(): EngineAdapter {
  return {
    init: async () => {},
    startposFen: () => START_FEN,
    inspectPosition: (fen) => {
      const placement = fen.split(' ')[0] ?? '';
      const whiteKings = (placement.match(/K/g) ?? []).length;
      const blackKings = (placement.match(/k/g) ?? []).length;
      if (whiteKings !== 1) {
        throw new Error(`White must have exactly 1 king, got ${whiteKings}`);
      }
      if (blackKings !== 1) {
        throw new Error(`Black must have exactly 1 king, got ${blackKings}`);
      }
      const snap: PositionSnapshot = {
        fen,
        board: Array(64).fill(null),
        sideToMove: fen.includes(' b ') ? 'b' : 'w',
        inCheckSquare: null,
        status: { kind: 'ongoing' },
        legalMoves: [],
        historyUci: [],
        historySan: [],
        halfmoveClock: 0,
        fullmoveNumber: 1,
      };
      return snap;
    },
    parseMoveSequence: () => {
      throw new Error('unused');
    },
    staticEval: () => 0,
    startSearch: async () => null,
    cancelSearch: () => {},
    clearHash: () => {},
    dispose: () => {},
  };
}

describe('BoardEditorModal', () => {
  it('supports placing, toggling, erasing, moving pieces, and presets', () => {
    const adapter = makeEditorAdapter();
    const onApply = vi.fn();
    const onClose = vi.fn();

    render(
      <BoardEditorModal
        open={true}
        adapter={adapter}
        initialFen="4k3/8/8/8/8/8/8/3K4 w - - 0 1"
        initialMode="analysis"
        initialFlipped={false}
        themeId="slate"
        onApply={onApply}
        onClose={onClose}
      />,
    );

    const fenPreview = screen.getByLabelText('Editor FEN preview') as HTMLInputElement;
    expect(fenPreview.value).toBe('4k3/8/8/8/8/8/8/3K4 w - - 0 1');

    // Place White Queen on d2 (default tool is White Queen)
    const d2 = document.querySelector('[data-editor-square="d2"]')!;
    fireEvent.click(d2);
    expect(fenPreview.value).toBe('4k3/8/8/8/8/8/3Q4/3K4 w - - 0 1');

    // Clicking same square toggles it off
    fireEvent.click(d2);
    expect(fenPreview.value).toBe('4k3/8/8/8/8/8/8/3K4 w - - 0 1');

    // Place White Queen on e2, then Move to e4
    const e2 = document.querySelector('[data-editor-square="e2"]')!;
    const e4 = document.querySelector('[data-editor-square="e4"]')!;
    fireEvent.click(e2);
    fireEvent.click(screen.getByRole('button', { name: 'Move' }));
    fireEvent.click(e2);
    fireEvent.click(e4);
    expect(fenPreview.value).toBe('4k3/8/8/8/4Q3/8/8/3K4 w - - 0 1');

    // Erase e4
    fireEvent.click(screen.getByRole('button', { name: 'Erase' }));
    fireEvent.click(e4);
    expect(fenPreview.value).toBe('4k3/8/8/8/8/8/8/3K4 w - - 0 1');

    // Flip changes visual order (top-left square becomes h1 instead of a8)
    fireEvent.click(screen.getByRole('button', { name: 'Flip' }));
    const firstSquare = screen.getAllByRole('gridcell')[0];
    expect(firstSquare.getAttribute('data-editor-square')).toBe('h1');

    // Start Pos preset
    fireEvent.click(screen.getByRole('button', { name: 'Start Pos' }));
    expect(fenPreview.value).toBe(START_FEN);
  });

  it('disables Load Position on invalid WASM validation and applies valid FEN into target mode', () => {
    const adapter = makeEditorAdapter();
    const onApply = vi.fn();
    const onClose = vi.fn();

    render(
      <BoardEditorModal
        open={true}
        adapter={adapter}
        initialFen="4k3/8/8/8/8/8/8/3K4 w - - 0 1"
        initialMode="play_ai"
        initialFlipped={false}
        themeId="slate"
        onApply={onApply}
        onClose={onClose}
      />,
    );

    const loadBtn = screen.getByRole('button', { name: 'Load Position' });
    expect(loadBtn).not.toBeDisabled();

    // Clear removes kings -> invalid -> disabled with alert
    fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
    expect(screen.getByRole('alert')).toHaveTextContent(/king/i);
    expect(loadBtn).toBeDisabled();

    // Kings Only restores valid state -> change target mode -> apply
    fireEvent.click(screen.getByRole('button', { name: 'Kings Only' }));
    expect(loadBtn).not.toBeDisabled();
    fireEvent.change(screen.getByLabelText('Target game mode'), {
      target: { value: 'analysis' },
    });
    fireEvent.click(loadBtn);

    expect(onApply).toHaveBeenCalledWith('4k3/8/8/8/8/8/8/3K4 w - - 0 1', 'analysis');
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('cancels cleanly without calling onApply', () => {
    const onApply = vi.fn();
    const onClose = vi.fn();

    render(
      <BoardEditorModal
        open={true}
        adapter={makeEditorAdapter()}
        initialFen={START_FEN}
        initialMode="play_ai"
        initialFlipped={false}
        themeId="slate"
        onApply={onApply}
        onClose={onClose}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onApply).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
