import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import type {
  EngineAdapter,
  GameStatusDto,
  PositionSnapshot,
  SearchOptions,
  SearchResult,
} from '../engine';

const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1';
const MATE_FEN = '7k/6Q1/6K1/8/8/8/8/8 b - - 0 1';
const STALEMATE_FEN = '7k/5Q2/6K1/8/8/8/8/8 b - - 0 1';
const DRAW_FEN = '7k/8/6K1/8/8/8/8/8 w - - 0 1';

function buildBaseBoard(): PositionSnapshot['board'] {
  const board: PositionSnapshot['board'] = Array(64).fill(null);
  board[3] = { color: 'w', piece: 'k' }; // d1
  board[4] = { color: 'w', piece: 'q' }; // e1
  board[11] = { color: 'w', piece: 'p' }; // d2
  board[51] = { color: 'b', piece: 'p' }; // d7
  board[59] = { color: 'b', piece: 'q' }; // d8
  board[60] = { color: 'b', piece: 'k' }; // e8
  return board;
}

const SAN_MAP: Record<string, string> = {
  d2d3: 'd3',
  d7d6: 'd6',
  d3d4: 'd4',
  d6d5: 'd5',
  e7e6: 'e6',
};

function makeSnapshot(startFen: string, uciMoves: string[]): PositionSnapshot {
  let status: GameStatusDto = { kind: 'ongoing' };
  let sideToMove: 'w' | 'b' = startFen.includes(' b ') ? 'b' : 'w';
  if (uciMoves.length % 2 === 1) {
    sideToMove = sideToMove === 'w' ? 'b' : 'w';
  }

  if (startFen === MATE_FEN) {
    status = { kind: 'checkmate', winner: 'w' };
  } else if (startFen === STALEMATE_FEN) {
    status = { kind: 'stalemate_loss', winner: 'w' };
  } else if (startFen === DRAW_FEN) {
    status = { kind: 'draw', reason: 'insufficient_material' };
  }

  const legalMoves: PositionSnapshot['legalMoves'] = [];
  if (status.kind === 'ongoing') {
    if (sideToMove === 'w') {
      legalMoves.push({
        uci: 'd2d3',
        san: 'd3',
        from: 11,
        to: 19,
        isCapture: false,
        isPromo: false,
        promoPiece: null,
      });
    } else {
      legalMoves.push({
        uci: 'd7d6',
        san: 'd6',
        from: 51,
        to: 43,
        isCapture: false,
        isPromo: false,
        promoPiece: null,
      });
    }
  }

  return {
    fen: startFen,
    board: buildBaseBoard(),
    sideToMove,
    inCheckSquare: startFen === MATE_FEN ? 63 : null,
    status,
    legalMoves,
    historyUci: [...uciMoves],
    historySan: uciMoves.map((m) => SAN_MAP[m] ?? m),
    halfmoveClock: 0,
    fullmoveNumber: 1,
  };
}

function createMockAdapter(overrides: Partial<EngineAdapter> = {}) {
  const startSearch = vi.fn(
    (opts: SearchOptions): Promise<SearchResult | null> => {
      if (opts.onInfo) {
        opts.onInfo({
          depth: 6,
          seldepth: 9,
          multipv: 1,
          scoreCp: 45,
          mateMoves: null,
          nodes: 12000,
          timeMs: 120,
          nps: 100000,
          hashfull: 1,
          pvUci: ['d2d3', 'd7d6'],
          pvSan: ['d3', 'd6'],
        });
      }
      return Promise.resolve({
        bestMoveUci: opts.uciMoves.length % 2 === 1 ? 'd7d6' : 'd2d3',
        bestMoveSan: opts.uciMoves.length % 2 === 1 ? 'd6' : 'd3',
        scoreCp: 45,
        mateMoves: null,
        depth: 6,
        seldepth: 9,
        nodes: 12000,
        timeMs: 120,
        pvUci: ['d2d3', 'd7d6'],
        pvSan: ['d3', 'd6'],
        pvLines: [
          {
            multipv: 1,
            scoreCp: 45,
            mateMoves: null,
            pvUci: ['d2d3', 'd7d6'],
            pvSan: ['d3', 'd6'],
          },
        ],
      });
    },
  );
  const cancelSearch = vi.fn();
  const clearHash = vi.fn();
  const staticEval = vi.fn(() => 20);

  const adapter: EngineAdapter = {
    init: vi.fn().mockResolvedValue(undefined),
    startposFen: () => START_FEN,
    inspectPosition: (fen, moves) => {
      if (fen === 'invalid') {
        throw new Error('invalid FEN syntax');
      }
      return makeSnapshot(fen, moves);
    },
    parseMoveSequence: (fen, text) => ({
      startFen: fen,
      uciMoves: text
        .trim()
        .split(/\s+/)
        .map((t) => (t === 'd3' ? 'd2d3' : t === 'd6' ? 'd7d6' : t)),
      sanMoves: text
        .trim()
        .split(/\s+/)
        .map((t) => (t === 'd2d3' ? 'd3' : t === 'd7d6' ? 'd6' : t)),
    }),
    staticEval,
    startSearch,
    cancelSearch,
    clearHash,
    dispose: vi.fn(),
    ...overrides,
  };

  return { adapter, startSearch, cancelSearch, clearHash, staticEval };
}

describe('App (Phase G3)', () => {
  it('hides EvalBar and AnalysisPanel outside Analysis Mode and shows them in Analysis Mode', async () => {
    const { adapter } = createMockAdapter();
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    // Play vs Vanguard default -> no eval bar or analysis panel.
    expect(screen.queryByRole('meter')).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Engine analysis')).not.toBeInTheDocument();

    // Switch to Analysis mode -> eval bar & analysis panel appear.
    fireEvent.click(screen.getByRole('button', { name: /Play vs Vanguard/i }).parentElement!.querySelectorAll('button')[2]);

    await waitFor(() => {
      expect(screen.getByLabelText('Engine analysis')).toBeInTheDocument();
      expect(screen.getAllByRole('meter').length).toBeGreaterThanOrEqual(1);
    });
    expect(screen.getByText('d3 d6')).toBeInTheDocument();
  });

  it('auto-replies in Play vs Vanguard and supports SAN/UCI notation toggle & keyboard shortcuts', async () => {
    const { adapter, startSearch } = createMockAdapter();
    const { container } = render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    // Human plays d2d3.
    fireEvent.pointerDown(container.querySelector('[data-square="d2"]')!, { button: 0, pointerId: 1 });
    fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, { button: 0, pointerId: 2 });

    // Engine replies d7d6.
    const moveHistory = screen.getByLabelText('Move history');
    await waitFor(() => {
      expect(startSearch).toHaveBeenCalled();
      expect(within(moveHistory).getByRole('button', { name: 'd3' })).toBeInTheDocument();
      expect(within(moveHistory).getByRole('button', { name: 'd6' })).toBeInTheDocument();
    });

    // Toggle to UCI notation.
    fireEvent.click(within(moveHistory).getByRole('button', { name: 'uci' }));
    expect(within(moveHistory).getByRole('button', { name: 'd2d3' })).toBeInTheDocument();
    expect(within(moveHistory).getByRole('button', { name: 'd7d6' })).toBeInTheDocument();

    // Keyboard flip ('f') reverses board orientation.
    expect(container.querySelectorAll('[data-square]')[0].getAttribute('data-square')).toBe('a8');
    fireEvent.keyDown(window, { key: 'f' });
    expect(container.querySelectorAll('[data-square]')[0].getAttribute('data-square')).toBe('h1');

    // ArrowLeft steps back to ply 1.
    fireEvent.keyDown(window, { key: 'ArrowLeft' });
    expect(within(moveHistory).getByRole('button', { name: 'd2d3' })).toHaveAttribute('aria-current', 'step');
  });

  it('shows distinct Checkmate, Stalemate (Loss), and Draw banners when loading FENs', async () => {
    const { adapter } = createMockAdapter();
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByLabelText('Load FEN input')).toBeInTheDocument();
    });

    const fenInput = screen.getByLabelText('Load FEN input');
    const loadBtn = screen.getByRole('button', { name: 'Load' });

    // Invalid FEN displays alert without crashing.
    fireEvent.change(fenInput, { target: { value: 'invalid' } });
    fireEvent.click(loadBtn);
    expect(screen.getByRole('alert')).toHaveTextContent(/invalid FEN/i);

    // Checkmate
    fireEvent.change(fenInput, { target: { value: MATE_FEN } });
    fireEvent.click(loadBtn);
    expect(screen.getByRole('status')).toHaveAttribute('data-banner-kind', 'checkmate');

    // Stalemate (Loss)
    fireEvent.change(fenInput, { target: { value: STALEMATE_FEN } });
    fireEvent.click(loadBtn);
    const staleBanner = screen.getByRole('status');
    expect(staleBanner).toHaveAttribute('data-banner-kind', 'stalemate_loss');
    expect(staleBanner).toHaveTextContent(/Stalemate \(Loss\)/i);

    // Draw
    fireEvent.change(fenInput, { target: { value: DRAW_FEN } });
    fireEvent.click(loadBtn);
    expect(screen.getByRole('status')).toHaveAttribute('data-banner-kind', 'draw');
  });

  it('opens and closes Rules modal with Escape and suppresses Space shortcut inside inputs', async () => {
    const { adapter } = createMockAdapter();
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Rules' })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: 'Rules' }));
    expect(screen.getByRole('dialog')).toHaveTextContent(/Vanguard Rules Summary/i);
    expect(screen.getByRole('dialog')).toHaveTextContent(/both checkmate and stalemate/i);

    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

    // Switch to Analysis mode and verify Space inside input does NOT toggle pause.
    fireEvent.click(screen.getByRole('button', { name: /Play vs Vanguard/i }).parentElement!.querySelectorAll('button')[2]);
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Pause' })).toBeInTheDocument();
    });

    const fenInput = screen.getByLabelText('Load FEN input');
    fireEvent.keyDown(fenInput, { key: ' ' });
    expect(screen.getByRole('button', { name: 'Pause' })).toBeInTheDocument();

    // Space outside inputs toggles Pause -> Analyze.
    fireEvent.keyDown(document.body, { key: ' ' });
    expect(screen.getByRole('button', { name: 'Analyze' })).toBeInTheDocument();
  });

  it('restarts engine search on reload of same FEN in Analysis and identical New Game as Black at ply 0', async () => {
    const startSearch = vi.fn(() => new Promise<SearchResult | null>(() => {}));
    const { adapter } = createMockAdapter({ startSearch });
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    // Analysis mode at startpos triggers search #1.
    fireEvent.click(
      screen.getByRole('button', { name: /Play vs Vanguard/i }).parentElement!.querySelectorAll('button')[2],
    );
    await waitFor(() => {
      expect(startSearch).toHaveBeenCalledTimes(1);
    });

    // Reloading the exact same start FEN bumps gameSessionId and triggers search #2.
    const fenInput = screen.getByLabelText('Load FEN input');
    fireEvent.change(fenInput, { target: { value: START_FEN } });
    fireEvent.click(screen.getByRole('button', { name: 'Load' }));
    await waitFor(() => {
      expect(startSearch).toHaveBeenCalledTimes(2);
    });

    // New Game as Black in play_ai at ply 0 triggers search #3.
    fireEvent.click(screen.getAllByRole('button', { name: 'New Game' })[0]);
    let dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'vs Vanguard' }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Black' }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Start Game' }));
    await waitFor(() => {
      expect(startSearch).toHaveBeenCalledTimes(3);
    });

    // Repeating New Game with identical settings at ply 0 triggers search #4.
    fireEvent.click(screen.getAllByRole('button', { name: 'New Game' })[0]);
    dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Start Game' }));
    await waitFor(() => {
      expect(startSearch).toHaveBeenCalledTimes(4);
    });
  });

  it('keeps play_ai search alive while browsing history and appends engine move without jumping viewPly', async () => {
    let resolveSearch: ((res: SearchResult | null) => void) | null = null;
    const startSearch = vi.fn(
      () =>
        new Promise<SearchResult | null>((resolve) => {
          resolveSearch = resolve;
        }),
    );
    const { adapter, cancelSearch } = createMockAdapter({ startSearch });
    const { container } = render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    // Human plays d2d3 -> starts pending engine search for Black.
    fireEvent.pointerDown(container.querySelector('[data-square="d2"]')!, { button: 0, pointerId: 1 });
    fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, { button: 0, pointerId: 2 });

    await waitFor(() => {
      expect(startSearch).toHaveBeenCalledTimes(1);
      expect(resolveSearch).not.toBeNull();
    });

    // Scrub back to ply 0 -> must NOT cancel live play_ai search.
    const cancelCallsBefore = cancelSearch.mock.calls.length;
    fireEvent.keyDown(window, { key: 'ArrowLeft' });
    expect(cancelSearch.mock.calls.length).toBe(cancelCallsBefore);

    // Engine move resolves -> appended cleanly while viewPly remains at ply 0.
    await act(async () => {
      resolveSearch!({
        bestMoveUci: 'd7d6',
        bestMoveSan: 'd6',
        scoreCp: 10,
        mateMoves: null,
        depth: 4,
        seldepth: 6,
        nodes: 500,
        timeMs: 20,
        pvUci: ['d7d6'],
        pvSan: ['d6'],
      });
      await Promise.resolve();
    });

    const moveHistory = screen.getByLabelText('Move history');
    expect(within(moveHistory).getByRole('button', { name: 'd3' })).toBeInTheDocument();
    expect(within(moveHistory).getByRole('button', { name: 'd6' })).toBeInTheDocument();
    expect(within(moveHistory).getByRole('button', { name: 'd3' })).not.toHaveAttribute('aria-current');
    expect(within(moveHistory).getByRole('button', { name: 'd6' })).not.toHaveAttribute('aria-current');
  });

  it('ignores stale in-flight engine reply after undoing in play_ai', async () => {
    let resolveSearch: ((res: SearchResult | null) => void) | null = null;
    const startSearch = vi.fn(
      () =>
        new Promise<SearchResult | null>((resolve) => {
          resolveSearch = resolve;
        }),
    );
    const { adapter, cancelSearch } = createMockAdapter({ startSearch });
    const { container } = render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    fireEvent.pointerDown(container.querySelector('[data-square="d2"]')!, { button: 0, pointerId: 1 });
    fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, { button: 0, pointerId: 2 });

    await waitFor(() => {
      expect(startSearch).toHaveBeenCalledTimes(1);
      expect(resolveSearch).not.toBeNull();
    });

    // Undo cancels the active search.
    const cancelCallsBefore = cancelSearch.mock.calls.length;
    fireEvent.click(screen.getAllByRole('button', { name: 'Undo' })[0]);
    expect(cancelSearch.mock.calls.length).toBeGreaterThan(cancelCallsBefore);

    await act(async () => {
      resolveSearch!({
        bestMoveUci: 'd7d6',
        bestMoveSan: 'd6',
        scoreCp: 10,
        mateMoves: null,
        depth: 4,
        seldepth: 6,
        nodes: 500,
        timeMs: 20,
        pvUci: ['d7d6'],
        pvSan: ['d6'],
      });
      await Promise.resolve();
    });

    const moveHistory = screen.getByLabelText('Move history');
    expect(within(moveHistory).queryByRole('button', { name: 'd6' })).not.toBeInTheDocument();
  });

  it('skips staticEval and displays outcome on stalemate-loss in Analysis Mode', async () => {
    const { adapter, staticEval } = createMockAdapter();
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByLabelText('Load FEN input')).toBeInTheDocument();
    });

    fireEvent.click(
      screen.getByRole('button', { name: /Play vs Vanguard/i }).parentElement!.querySelectorAll('button')[2],
    );
    await waitFor(() => {
      expect(screen.getByLabelText('Engine analysis')).toBeInTheDocument();
    });
    staticEval.mockClear();

    fireEvent.change(screen.getByLabelText('Load FEN input'), { target: { value: STALEMATE_FEN } });
    fireEvent.click(screen.getByRole('button', { name: 'Load' }));

    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveAttribute('data-banner-kind', 'stalemate_loss');
    });
    expect(staticEval).not.toHaveBeenCalled();
    expect(within(screen.getByLabelText('Engine analysis')).getByText('1-0')).toBeInTheDocument();
  });

  it('does not re-register keydown listener on 100ms clock ticks and recovers non-zero time on Undo after timeout', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const addSpy = vi.spyOn(window, 'addEventListener');
      const startSearch = vi.fn(() => new Promise<SearchResult | null>(() => {}));
      const { adapter } = createMockAdapter({ startSearch });
      const { container } = render(<App adapter={adapter} />);

      await waitFor(() => {
        expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
      });

      // Start 1-minute Pass & Play game so human controls both clocks cleanly.
      fireEvent.click(screen.getAllByRole('button', { name: 'New Game' })[0]);
      const dialog = screen.getByRole('dialog');
      fireEvent.click(within(dialog).getByRole('button', { name: 'Pass & Play' }));
      fireEvent.click(within(dialog).getByRole('button', { name: 'Custom' }));
      const minInput = within(dialog).getAllByRole('spinbutton')[0];
      fireEvent.change(minInput, { target: { value: '1' } });
      fireEvent.click(within(dialog).getByRole('button', { name: 'Start Game' }));

      // White plays d2d3 -> Black's clock starts ticking.
      fireEvent.pointerDown(container.querySelector('[data-square="d2"]')!, { button: 0, pointerId: 1 });
      fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, { button: 0, pointerId: 2 });

      const keydownAddsBefore = addSpy.mock.calls.filter(
        (call) => (call[0] as string) === 'keydown',
      ).length;
      await act(async () => {
        vi.advanceTimersByTime(1000);
      });
      const keydownAddsAfter = addSpy.mock.calls.filter(
        (call) => (call[0] as string) === 'keydown',
      ).length;
      expect(keydownAddsAfter).toBe(keydownAddsBefore);

      // Run Black's clock out to trigger timeout.
      await act(async () => {
        vi.advanceTimersByTime(60_500);
      });
      expect(screen.getByRole('status')).toHaveAttribute('data-banner-kind', 'timeout');

      // Undo should restore non-zero time and NOT immediately re-flag on the next ticks.
      fireEvent.click(screen.getAllByRole('button', { name: 'Undo' })[0]);
      await act(async () => {
        vi.advanceTimersByTime(500);
      });
      expect(screen.getByRole('status')).not.toHaveAttribute('data-banner-kind', 'timeout');
      expect(screen.getByLabelText(/Black clock/i)).not.toHaveTextContent('0:00.0');
      addSpy.mockRestore();
    } finally {
      vi.useRealTimers();
    }
  });

  it('falls back safely instead of producing NaN when NewGameModal custom clock inputs are cleared', async () => {
    const { adapter } = createMockAdapter();
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    fireEvent.click(screen.getAllByRole('button', { name: 'New Game' })[0]);
    const dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Pass & Play' }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Custom' }));

    const numberInputs = within(dialog).getAllByRole('spinbutton');
    fireEvent.change(numberInputs[0], { target: { value: '' } });
    fireEvent.change(numberInputs[1], { target: { value: '' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Start Game' }));

    // Empty inputs coerce via Number('') -> 0, clamped to 1 min (1:00) and +0s (never NaN).
    expect(screen.getByLabelText(/White clock/i)).toHaveTextContent(/^\d+:\d{2}$/);
    expect(screen.getByLabelText(/Black clock/i)).toHaveTextContent(/^\d+:\d{2}$/);
    expect(document.body.textContent).not.toContain('NaN');
  });

  it('toggles sound mute, switches 4 board themes, and auto-resumes persisted game & settings', async () => {
    const first = createMockAdapter();
    const { container, unmount } = render(<App adapter={first.adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    // Header mute button toggles aria-pressed.
    const muteBtn = screen.getByRole('button', { name: 'Mute sound' });
    expect(muteBtn).toHaveAttribute('aria-pressed', 'false');
    fireEvent.click(muteBtn);
    expect(screen.getByRole('button', { name: 'Unmute sound' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );

    // Select Walnut board theme swatch and verify light square color changes.
    fireEvent.click(screen.getByRole('radio', { name: 'Walnut' }));
    expect(screen.getByRole('radio', { name: 'Walnut' })).toHaveAttribute(
      'aria-checked',
      'true',
    );
    expect(container.querySelector('[data-square="a8"]')).toHaveStyle({
      backgroundColor: '#e8d5b5',
    });

    // Play d2d3 and wait for engine reply d7d6.
    fireEvent.pointerDown(container.querySelector('[data-square="d2"]')!, {
      button: 0,
      pointerId: 1,
    });
    fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, {
      button: 0,
      pointerId: 2,
    });

    await waitFor(() => {
      const moveHistory = screen.getByLabelText('Move history');
      expect(within(moveHistory).getByRole('button', { name: 'd3' })).toBeInTheDocument();
      expect(within(moveHistory).getByRole('button', { name: 'd6' })).toBeInTheDocument();
    });

    unmount();

    // Remount and verify auto-resume restores moves, theme, and sound mute.
    const second = createMockAdapter();
    const remounted = render(<App adapter={second.adapter} />);

    await waitFor(() => {
      const moveHistory = screen.getByLabelText('Move history');
      expect(within(moveHistory).getByRole('button', { name: 'd3' })).toBeInTheDocument();
      expect(within(moveHistory).getByRole('button', { name: 'd6' })).toBeInTheDocument();
    });
    expect(screen.getByRole('button', { name: 'Unmute sound' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    expect(screen.getByRole('radio', { name: 'Walnut' })).toHaveAttribute(
      'aria-checked',
      'true',
    );
    expect(remounted.container.querySelector('[data-square="a8"]')).toHaveStyle({
      backgroundColor: '#e8d5b5',
    });
  });

  it('recovers gracefully from a corrupted persisted game without crashing', async () => {
    window.localStorage.setItem('vanguard.gui.game.v1', '{corrupted');
    const { adapter } = createMockAdapter();
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    expect(screen.getByRole('note')).toHaveTextContent(/could not be restored/i);
    const savedRaw = window.localStorage.getItem('vanguard.gui.game.v1');
    expect(savedRaw).not.toBeNull();
    expect(savedRaw).not.toBe('{corrupted');
    expect(JSON.parse(savedRaw!)).toMatchObject({
      version: 1,
      startFen: START_FEN,
      moves: [],
    });
  });

  it('preserves persisted clock times when temporarily switching a timed game to Analysis Mode', async () => {
    const { adapter } = createMockAdapter();
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    // Start a 3+2 Pass & Play game.
    fireEvent.click(screen.getAllByRole('button', { name: 'New Game' })[0]);
    const dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Pass & Play' }));
    fireEvent.click(within(dialog).getByRole('button', { name: '3+2' }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Start Game' }));

    expect(screen.getByLabelText(/White clock/i)).toHaveTextContent('3:00');
    const savedBefore = JSON.parse(window.localStorage.getItem('vanguard.gui.game.v1')!);
    expect(savedBefore.clockTimes).toEqual({ wMs: 180_000, bMs: 180_000 });

    // Switch to Analysis Mode -> clocks stay persisted (not wiped).
    fireEvent.click(screen.getByRole('button', { name: 'Analysis' }));
    const savedInAnalysis = JSON.parse(window.localStorage.getItem('vanguard.gui.game.v1')!);
    expect(savedInAnalysis.clockTimes).toEqual({ wMs: 180_000, bMs: 180_000 });

    // Switch back to Pass & Play -> clock displays intact.
    fireEvent.click(screen.getByRole('button', { name: 'Pass & Play' }));
    expect(screen.getByLabelText(/White clock/i)).toHaveTextContent('3:00');
    expect(screen.getByLabelText(/Black clock/i)).toHaveTextContent('3:00');
  });

  it('displays net material advantage and captured piece icons in PlayerBar', async () => {
    const imbalancedFen = '4k3/8/8/8/8/8/8/3KQ3 w - - 0 1';
    const { adapter } = createMockAdapter({
      inspectPosition: (fen, moves) => {
        const snap = makeSnapshot(fen, moves);
        if (fen === imbalancedFen) {
          const board: PositionSnapshot['board'] = Array(64).fill(null);
          board[3] = { color: 'w', piece: 'k' };
          board[4] = { color: 'w', piece: 'q' };
          board[60] = { color: 'b', piece: 'k' };
          snap.board = board;
        }
        return snap;
      },
    });
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByLabelText('Load FEN input')).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText('Load FEN input'), {
      target: { value: imbalancedFen },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Load' }));

    await waitFor(() => {
      expect(screen.getByLabelText('+9 material')).toHaveTextContent('+9');
    });
  });

  it('toggles Auto-Flip Board in Pass & Play mode and flips after each move', async () => {
    const { adapter } = createMockAdapter();
    const { container } = render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: 'Pass & Play' }));
    const autoFlipBtn = screen.getByRole('button', { name: 'Off' });
    expect(autoFlipBtn).toHaveAttribute('aria-pressed', 'false');
    fireEvent.click(autoFlipBtn);
    expect(autoFlipBtn).toHaveAttribute('aria-pressed', 'true');
    expect(autoFlipBtn).toHaveTextContent('On');

    // Starts White at bottom (a8 top-left).
    expect(container.querySelectorAll('[data-square]')[0].getAttribute('data-square')).toBe('a8');

    // White plays d2d3 -> Black to move -> board auto-flips (h1 top-left).
    fireEvent.pointerDown(container.querySelector('[data-square="d2"]')!, { button: 0, pointerId: 1 });
    fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, { button: 0, pointerId: 2 });

    await waitFor(() => {
      expect(container.querySelectorAll('[data-square]')[0].getAttribute('data-square')).toBe('h1');
    });
  });

  it('auto-executes legal premove on engine reply and silently cancels illegal premove', async () => {
    let resolveSearch: ((res: SearchResult | null) => void) | null = null;
    const startSearch = vi.fn(
      () =>
        new Promise<SearchResult | null>((resolve) => {
          resolveSearch = resolve;
        }),
    );

    const { adapter } = createMockAdapter({
      startSearch,
      inspectPosition: (fen, moves) => {
        const snap = makeSnapshot(fen, moves);
        // After 1.d3 d6, allow White's premoved d3d4.
        if (moves.length === 2 && moves[0] === 'd2d3' && moves[1] === 'd7d6') {
          snap.legalMoves = [
            {
              uci: 'd3d4',
              san: 'd4',
              from: 19,
              to: 27,
              isCapture: false,
              isPromo: false,
              promoPiece: null,
            },
          ];
          snap.board[11] = null;
          snap.board[19] = { color: 'w', piece: 'p' };
        }
        if (moves.length === 1 && moves[0] === 'd2d3') {
          snap.board[11] = null;
          snap.board[19] = { color: 'w', piece: 'p' };
        }
        return snap;
      },
    });

    const { container } = render(<App adapter={adapter} />);
    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    // Human plays d2d3 -> Vanguard begins thinking.
    fireEvent.pointerDown(container.querySelector('[data-square="d2"]')!, { button: 0, pointerId: 1 });
    fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, { button: 0, pointerId: 2 });

    await waitFor(() => {
      expect(startSearch).toHaveBeenCalledTimes(1);
    });

    // Queue premove d3->d4 while Vanguard thinks.
    const grid = screen.getByRole('grid', { name: 'Vanguard chessboard' });
    fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, { button: 0, pointerId: 3 });
    fireEvent.pointerUp(grid, { pointerId: 3 });
    fireEvent.pointerDown(container.querySelector('[data-square="d4"]')!, { button: 0, pointerId: 4 });
    expect(container.querySelector('[data-premove="d3"]')).toBeInTheDocument();
    expect(container.querySelector('[data-premove="d4"]')).toBeInTheDocument();

    // Vanguard replies d7d6 -> premove d3d4 auto-executes!
    await act(async () => {
      resolveSearch!({
        bestMoveUci: 'd7d6',
        bestMoveSan: 'd6',
        scoreCp: 10,
        mateMoves: null,
        depth: 4,
        seldepth: 6,
        nodes: 500,
        timeMs: 20,
        pvUci: ['d7d6'],
        pvSan: ['d6'],
      });
      await Promise.resolve();
    });

    const moveHistory = screen.getByLabelText('Move history');
    await waitFor(() => {
      expect(within(moveHistory).getByRole('button', { name: 'd3' })).toBeInTheDocument();
      expect(within(moveHistory).getByRole('button', { name: 'd6' })).toBeInTheDocument();
      expect(within(moveHistory).getByRole('button', { name: 'd4' })).toBeInTheDocument();
    });
    expect(container.querySelector('[data-premove]')).not.toBeInTheDocument();
  });

  it('silently cancels an illegal premove when engine reply invalidates it', async () => {
    let resolveSearch: ((res: SearchResult | null) => void) | null = null;
    const startSearch = vi.fn(
      () =>
        new Promise<SearchResult | null>((resolve) => {
          resolveSearch = resolve;
        }),
    );

    const { adapter } = createMockAdapter({
      startSearch,
      inspectPosition: (fen, moves) => {
        const snap = makeSnapshot(fen, moves);
        if (moves.length >= 1 && moves[0] === 'd2d3') {
          snap.board[11] = null;
          snap.board[19] = { color: 'w', piece: 'p' };
        }
        return snap;
      },
    });

    const { container } = render(<App adapter={adapter} />);
    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    fireEvent.pointerDown(container.querySelector('[data-square="d2"]')!, { button: 0, pointerId: 1 });
    fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, { button: 0, pointerId: 2 });

    await waitFor(() => {
      expect(startSearch).toHaveBeenCalledTimes(1);
    });

    // Queue illegal premove d3->d5 while Vanguard thinks (d3->d5 is not in legalMoves).
    const grid = screen.getByRole('grid', { name: 'Vanguard chessboard' });
    fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, { button: 0, pointerId: 3 });
    fireEvent.pointerUp(grid, { pointerId: 3 });
    fireEvent.pointerDown(container.querySelector('[data-square="d5"]')!, { button: 0, pointerId: 4 });
    expect(container.querySelector('[data-premove="d3"]')).toBeInTheDocument();
    expect(container.querySelector('[data-premove="d5"]')).toBeInTheDocument();

    await act(async () => {
      resolveSearch!({
        bestMoveUci: 'd7d6',
        bestMoveSan: 'd6',
        scoreCp: 10,
        mateMoves: null,
        depth: 4,
        seldepth: 6,
        nodes: 500,
        timeMs: 20,
        pvUci: ['d7d6'],
        pvSan: ['d6'],
      });
      await Promise.resolve();
    });

    const moveHistory = screen.getByLabelText('Move history');
    await waitFor(() => {
      expect(within(moveHistory).getByRole('button', { name: 'd6' })).toBeInTheDocument();
    });
    expect(container.querySelector('[data-premove]')).not.toBeInTheDocument();
    expect(within(moveHistory).queryByRole('button', { name: /d5/ })).not.toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('streams MultiPV lines anchored to line 1, renders ranked arrows, plays clicked line, persists count, and resets play_ai to 1', async () => {
    const capturedOpts: SearchOptions[] = [];
    const startSearch = vi.fn((opts: SearchOptions): Promise<SearchResult | null> => {
      capturedOpts.push(opts);
      if (opts.onInfo && (opts.multiPv ?? 1) >= 3) {
        opts.onInfo({
          depth: 5,
          seldepth: 8,
          multipv: 1,
          scoreCp: 60,
          mateMoves: null,
          nodes: 5000,
          timeMs: 50,
          nps: 100000,
          hashfull: 2,
          pvUci: ['d2d3', 'd7d6'],
          pvSan: ['d3', 'd6'],
        });
        opts.onInfo({
          depth: 5,
          seldepth: 8,
          multipv: 2,
          scoreCp: -10,
          mateMoves: null,
          nodes: 5000,
          timeMs: 50,
          nps: 100000,
          hashfull: 2,
          pvUci: ['e2e3', 'e7e6'],
          pvSan: ['e3', 'e6'],
        });
        opts.onInfo({
          depth: 5,
          seldepth: 8,
          multipv: 3,
          scoreCp: -90,
          mateMoves: null,
          nodes: 5000,
          timeMs: 50,
          nps: 100000,
          hashfull: 2,
          pvUci: ['c2c3', 'c7c6'],
          pvSan: ['c3', 'c6'],
        });
        return new Promise<SearchResult | null>(() => {});
      }
      return new Promise<SearchResult | null>(() => {});
    });

    const { unmount } = (() => {
      const mock = createMockAdapter({
        startSearch,
        inspectPosition: (fen, moves) => {
          const snap = makeSnapshot(fen, moves);
          if (moves.length === 0) {
            snap.legalMoves.push(
              { uci: 'e2e3', san: 'e3', from: 12, to: 20, isCapture: false, isPromo: false, promoPiece: null },
              { uci: 'c2c3', san: 'c3', from: 10, to: 18, isCapture: false, isPromo: false, promoPiece: null },
            );
          }
          return snap;
        },
      });
      const rendered = render(<App adapter={mock.adapter} />);
      return { unmount: rendered.unmount };
    })();

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    // Enter Analysis Mode -> default MultiPV=3.
    fireEvent.click(screen.getByRole('button', { name: 'Analysis' }));
    await waitFor(() => {
      expect(startSearch).toHaveBeenCalled();
      expect(document.querySelectorAll('[data-pv-rank]')).toHaveLength(3);
    });
    expect(capturedOpts[0].multiPv).toBe(3);

    // Header evaluation and EvalBar stay anchored to line 1 (+0.60 / +0.6), NOT line 3 (-0.90).
    const analysisPanel = screen.getByLabelText('Engine analysis');
    expect(analysisPanel.querySelector('span.text-base')).toHaveTextContent('+0.60');
    expect(screen.getAllByRole('meter')[0]).toHaveAttribute('aria-label', 'Evaluation +0.6');

    // All 3 ranked arrows render on the board.
    expect(document.querySelector('[data-arrow-rank="1"]')).toBeInTheDocument();
    expect(document.querySelector('[data-arrow-rank="2"]')).toBeInTheDocument();
    expect(document.querySelector('[data-arrow-rank="3"]')).toBeInTheDocument();

    // Change Lines selector to 2 -> restarts analysis with multiPv: 2 and persists.
    fireEvent.click(within(analysisPanel).getByRole('button', { name: '2' }));
    await waitFor(() => {
      expect(capturedOpts[capturedOpts.length - 1].multiPv).toBe(2);
    });
    expect(JSON.parse(window.localStorage.getItem('vanguard.gui.settings.v1')!).analysisMultiPv).toBe(2);

    // Remount and confirm persisted count of 2.
    unmount();
    const mock2 = createMockAdapter({
      startSearch,
      inspectPosition: (fen, moves) => {
        const snap = makeSnapshot(fen, moves);
        if (moves.length === 0) {
          snap.legalMoves.push(
            { uci: 'e2e3', san: 'e3', from: 12, to: 20, isCapture: false, isPromo: false, promoPiece: null },
            { uci: 'c2c3', san: 'c3', from: 10, to: 18, isCapture: false, isPromo: false, promoPiece: null },
          );
        }
        return snap;
      },
    });
    render(<App adapter={mock2.adapter} />);
    await waitFor(() => {
      expect(screen.getByLabelText('Engine analysis')).toBeInTheDocument();
    });
    expect(within(screen.getByLabelText('Engine analysis')).getByRole('button', { name: '2' })).toHaveAttribute('aria-pressed', 'true');

    // Switch to 3 lines, hover & click line 2 (e2e3) -> highlights arrow 2 then plays e2e3 into move history.
    fireEvent.click(within(screen.getByLabelText('Engine analysis')).getByRole('button', { name: '3' }));
    await waitFor(() => {
      expect(document.querySelector('[data-pv-rank="2"]')).toBeInTheDocument();
    });
    fireEvent.mouseEnter(document.querySelector('[data-pv-rank="2"]')!);
    expect(document.querySelector('[data-arrow-rank="2"]')).toHaveAttribute('opacity', '0.92');
    expect(document.querySelector('[data-arrow-rank="1"]')).toHaveAttribute('opacity', '0.45');
    fireEvent.mouseLeave(document.querySelector('[data-pv-rank="2"]')!);
    fireEvent.click(document.querySelector('[data-pv-rank="2"]')!);
    await waitFor(() => {
      expect(within(screen.getByLabelText('Move history')).getByRole('button', { name: 'e2e3' })).toBeInTheDocument();
    });

    // Switch to Play vs Vanguard -> startSearch receives multiPv: 1.
    const callsBeforePlay = capturedOpts.length;
    fireEvent.click(screen.getByRole('button', { name: 'Play vs Vanguard' }));
    await waitFor(() => {
      expect(capturedOpts.length).toBeGreaterThan(callsBeforePlay);
    });
    expect(capturedOpts[capturedOpts.length - 1].multiPv).toBe(1);
  });

  it('switches piece sets from GameSettingsPanel and persists pieceSetId', async () => {
    const { adapter } = createMockAdapter();
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    const select = screen.getByLabelText('Piece Set') as HTMLSelectElement;
    expect(select.value).toBe('classic');

    fireEvent.change(select, { target: { value: 'chessnut' } });
    expect(select.value).toBe('chessnut');

    await waitFor(() => {
      expect(document.querySelector('img[data-piece-set="chessnut"]')).toBeInTheDocument();
    });
    expect(JSON.parse(window.localStorage.getItem('vanguard.gui.settings.v1')!).pieceSetId).toBe(
      'chessnut',
    );
  });

  it('copies and downloads PGN with Vanguard variant headers and SAN moves', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    });

    const originalCreateObjectURL = URL.createObjectURL;
    const originalRevokeObjectURL = URL.revokeObjectURL;
    const createObjectURL = vi.fn(() => 'blob:vanguard-pgn');
    const revokeObjectURL = vi.fn();
    Object.defineProperty(URL, 'createObjectURL', { value: createObjectURL, configurable: true });
    Object.defineProperty(URL, 'revokeObjectURL', { value: revokeObjectURL, configurable: true });
    const clickSpy = vi
      .spyOn(HTMLAnchorElement.prototype, 'click')
      .mockImplementation(() => {});

    try {
      const { adapter } = createMockAdapter();
      const { container } = render(<App adapter={adapter} />);

      await waitFor(() => {
        expect(screen.getByRole('button', { name: 'Copy PGN' })).not.toBeDisabled();
      });

      // Play a move in Pass & Play so movetext has SAN.
      fireEvent.click(screen.getByRole('button', { name: 'Pass & Play' }));
      fireEvent.pointerDown(container.querySelector('[data-square="d2"]')!, {
        button: 0,
        pointerId: 1,
      });
      fireEvent.pointerDown(container.querySelector('[data-square="d3"]')!, {
        button: 0,
        pointerId: 2,
      });

      await waitFor(() => {
        expect(within(screen.getByLabelText('Move history')).getByRole('button', { name: 'd3' })).toBeInTheDocument();
      });

      fireEvent.click(screen.getByRole('button', { name: 'Copy PGN' }));
      await waitFor(() => {
        expect(writeText).toHaveBeenCalledTimes(1);
      });
      const copiedPgn = writeText.mock.calls[0][0] as string;
      expect(copiedPgn).toContain('[Variant "custom-variant"]');
      expect(copiedPgn).toContain('[SetUp "1"]');
      expect(copiedPgn).toContain(`[FEN "${START_FEN}"]`);
      expect(copiedPgn).toContain('1. d3 *');

      fireEvent.click(screen.getByRole('button', { name: 'Download .pgn' }));
      expect(createObjectURL).toHaveBeenCalledTimes(1);
      expect(clickSpy).toHaveBeenCalledTimes(1);
    } finally {
      clickSpy.mockRestore();
      Object.defineProperty(URL, 'createObjectURL', {
        value: originalCreateObjectURL,
        configurable: true,
      });
      Object.defineProperty(URL, 'revokeObjectURL', {
        value: originalRevokeObjectURL,
        configurable: true,
      });
    }
  });

  it('opens Board Editor from FenMoveIO, blocks invalid positions, and loads valid FEN into target mode', async () => {
    const { adapter } = createMockAdapter({
      inspectPosition: (fen, moves) => {
        if (fen === 'invalid') {
          throw new Error('invalid FEN syntax');
        }
        const placement = fen.split(' ')[0] ?? '';
        if (!placement.includes('K') || !placement.includes('k')) {
          throw new Error('Must have both kings');
        }
        return makeSnapshot(fen, moves);
      },
    });
    render(<App adapter={adapter} />);

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Board Editor' })).not.toBeDisabled();
    });

    fireEvent.click(screen.getByRole('button', { name: 'Board Editor' }));
    expect(screen.getByRole('dialog', { name: 'Board Editor' })).toBeInTheDocument();

    const loadBtn = screen.getByRole('button', { name: 'Load Position' });
    fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
    expect(screen.getByRole('alert')).toHaveTextContent(/both kings/i);
    expect(loadBtn).toBeDisabled();

    fireEvent.click(screen.getByRole('button', { name: 'Kings Only' }));
    expect(loadBtn).not.toBeDisabled();
    fireEvent.change(screen.getByLabelText('Target game mode'), {
      target: { value: 'analysis' },
    });
    fireEvent.click(loadBtn);

    await waitFor(() => {
      expect(screen.queryByRole('dialog', { name: 'Board Editor' })).not.toBeInTheDocument();
      expect(screen.getByLabelText('Current normalized FEN')).toHaveValue(
        '4k3/8/8/8/8/8/8/3K4 w - - 0 1',
      );
      expect(screen.getByLabelText('Engine analysis')).toBeInTheDocument();
    });
  });

  it('runs Engine vs Engine with alternating isolated TT slots, EvalBar, Pause, and Step', async () => {
    const capturedOpts: SearchOptions[] = [];
    const pendingResolvers: Array<(res: SearchResult | null) => void> = [];

    const { adapter } = createMockAdapter({
      startSearch: vi.fn((opts: SearchOptions) => {
        capturedOpts.push(opts);
        return new Promise<SearchResult | null>((resolve) => {
          pendingResolvers.push(resolve);
        });
      }),
    });

    render(<App adapter={adapter} />);
    await waitFor(() => {
      expect(screen.getByRole('grid', { name: 'Vanguard chessboard' })).toBeInTheDocument();
    });

    // Switch to Engine vs Engine tab (index 3)
    fireEvent.click(screen.getByRole('button', { name: 'Engine vs Engine' }));
    await waitFor(() => {
      expect(screen.getByLabelText('Engine vs Engine match')).toBeInTheDocument();
    });

    // EvalBar is visible in ai_vs_ai
    expect(screen.getAllByRole('meter').length).toBeGreaterThan(0);

    // Set move delay to 0ms so tests advance deterministically without waiting on timers
    fireEvent.change(screen.getByLabelText('Move Delay'), { target: { value: '0' } });

    // Start match -> White (NNUE) searches with engineSlot: 'white'
    fireEvent.click(screen.getByRole('button', { name: 'Start' }));
    await waitFor(() => {
      expect(capturedOpts).toHaveLength(1);
    });
    expect(capturedOpts[0].engineSlot).toBe('white');
    expect(capturedOpts[0].evalMode).toBe('nnue');

    // Resolve White's move -> Black (HCE) searches with engineSlot: 'black'
    pendingResolvers.shift()!({
      bestMoveUci: 'd2d3',
      bestMoveSan: 'd3',
      scoreCp: 35,
      mateMoves: null,
      depth: 5,
      seldepth: 7,
      nodes: 1000,
      timeMs: 10,
      pvUci: ['d2d3'],
      pvSan: ['d3'],
    });
    await waitFor(() => {
      expect(capturedOpts).toHaveLength(2);
    });
    expect(capturedOpts[1].engineSlot).toBe('black');
    expect(capturedOpts[1].evalMode).toBe('hce');

    // Pause stops continuous playback cleanly
    fireEvent.click(screen.getByRole('button', { name: 'Pause' }));
    expect(screen.getByRole('button', { name: 'Start' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Step' })).not.toBeDisabled();

    // Step plays exactly 1 move (Black) and returns to idle
    fireEvent.click(screen.getByRole('button', { name: 'Step' }));
    await waitFor(() => {
      expect(capturedOpts).toHaveLength(3);
    });
    expect(capturedOpts[2].engineSlot).toBe('black');
    pendingResolvers.shift()?.(null); // cancelled previous
    pendingResolvers.shift()!({
      bestMoveUci: 'd7d6',
      bestMoveSan: 'd6',
      scoreCp: -20,
      mateMoves: null,
      depth: 5,
      seldepth: 7,
      nodes: 1000,
      timeMs: 10,
      pvUci: ['d7d6'],
      pvSan: ['d6'],
    });

    await waitFor(() => {
      expect(within(screen.getByLabelText('Move history')).getByRole('button', { name: 'd6' })).toBeInTheDocument();
    });
    // Must NOT launch a 4th search after Step completes while paused
    expect(capturedOpts).toHaveLength(3);

    // Switching back to Pass & Play hides EvalBar again
    fireEvent.click(screen.getByRole('button', { name: 'Pass & Play' }));
    expect(screen.queryByRole('meter')).not.toBeInTheDocument();
  });

  it('creates, navigates, promotes, and deletes nested variations in Analysis mode', async () => {
    const customSan: Record<string, string> = {
      ...SAN_MAP,
      e2e3: 'e3',
    };
    const { adapter } = createMockAdapter({
      inspectPosition: vi.fn((fen: string, uciMoves: string[]): PositionSnapshot => {
        const snap = makeSnapshot(fen, uciMoves);
        const board = buildBaseBoard();
        board[12] = { color: 'w', piece: 'p' }; // e2
        board[52] = { color: 'b', piece: 'p' }; // e7
        const legalMoves =
          snap.sideToMove === 'w'
            ? [
                {
                  uci: 'd2d3',
                  san: 'd3',
                  from: 11,
                  to: 19,
                  isCapture: false,
                  isPromo: false,
                  promoPiece: null,
                },
                {
                  uci: 'e2e3',
                  san: 'e3',
                  from: 12,
                  to: 20,
                  isCapture: false,
                  isPromo: false,
                  promoPiece: null,
                },
              ]
            : [
                {
                  uci: 'd7d6',
                  san: 'd6',
                  from: 51,
                  to: 43,
                  isCapture: false,
                  isPromo: false,
                  promoPiece: null,
                },
                {
                  uci: 'e7e6',
                  san: 'e6',
                  from: 52,
                  to: 44,
                  isCapture: false,
                  isPromo: false,
                  promoPiece: null,
                },
              ];
        return {
          ...snap,
          board,
          legalMoves,
          historySan: uciMoves.map((m) => customSan[m] ?? m),
        };
      }),
    });

    const { container } = render(<App adapter={adapter} />);
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Analysis' })).toBeInTheDocument();
    });

    const playSquares = (from: string, to: string) => {
      fireEvent.pointerDown(container.querySelector(`[data-square="${from}"]`)!, {
        button: 0,
        pointerId: 1,
      });
      fireEvent.pointerDown(container.querySelector(`[data-square="${to}"]`)!, {
        button: 0,
        pointerId: 2,
      });
    };

    fireEvent.click(screen.getByRole('button', { name: 'Analysis' }));
    playSquares('d2', 'd3');
    playSquares('d7', 'd6');

    const moveHistory = () => screen.getByLabelText('Move history');
    await waitFor(() => {
      expect(within(moveHistory()).getByRole('button', { name: 'd6' })).toBeInTheDocument();
    });

    // Step back to 1. d3 and play alternative 1... e6 -> both lines preserved.
    fireEvent.click(within(moveHistory()).getByRole('button', { name: 'd3' }));
    playSquares('e7', 'e6');

    await waitFor(() => {
      expect(within(moveHistory()).getByRole('button', { name: 'e6' })).toBeInTheDocument();
      expect(within(moveHistory()).getByRole('button', { name: 'd6' })).toBeInTheDocument();
    });

    // Promote and Delete controls appear while inside the variation.
    expect(within(moveHistory()).getByRole('button', { name: 'Promote variation' })).toBeInTheDocument();
    expect(within(moveHistory()).getByRole('button', { name: 'Delete variation' })).toBeInTheDocument();

    // Promote lifts e6 onto the mainline -> buttons disappear.
    fireEvent.click(within(moveHistory()).getByRole('button', { name: 'Promote variation' }));
    await waitFor(() => {
      expect(within(moveHistory()).queryByRole('button', { name: 'Promote variation' })).toBeNull();
    });

    // Jump into d6 (now a variation) and delete it.
    fireEvent.click(within(moveHistory()).getByRole('button', { name: 'd6' }));
    await waitFor(() => {
      expect(within(moveHistory()).getByRole('button', { name: 'Delete variation' })).toBeInTheDocument();
    });
    fireEvent.click(within(moveHistory()).getByRole('button', { name: 'Delete variation' }));
    await waitFor(() => {
      expect(within(moveHistory()).queryByRole('button', { name: 'd6' })).toBeNull();
      expect(within(moveHistory()).getByRole('button', { name: 'e6' })).toBeInTheDocument();
    });
  });

  it('truncates the tail instead of branching in Pass & Play mode', async () => {
    const customSan: Record<string, string> = {
      ...SAN_MAP,
      e2e3: 'e3',
    };
    const { adapter } = createMockAdapter({
      inspectPosition: vi.fn((fen: string, uciMoves: string[]): PositionSnapshot => {
        const snap = makeSnapshot(fen, uciMoves);
        const board = buildBaseBoard();
        board[12] = { color: 'w', piece: 'p' };
        board[52] = { color: 'b', piece: 'p' };
        const legalMoves =
          snap.sideToMove === 'w'
            ? [
                {
                  uci: 'd2d3',
                  san: 'd3',
                  from: 11,
                  to: 19,
                  isCapture: false,
                  isPromo: false,
                  promoPiece: null,
                },
              ]
            : [
                {
                  uci: 'd7d6',
                  san: 'd6',
                  from: 51,
                  to: 43,
                  isCapture: false,
                  isPromo: false,
                  promoPiece: null,
                },
                {
                  uci: 'e7e6',
                  san: 'e6',
                  from: 52,
                  to: 44,
                  isCapture: false,
                  isPromo: false,
                  promoPiece: null,
                },
              ];
        return {
          ...snap,
          board,
          legalMoves,
          historySan: uciMoves.map((m) => customSan[m] ?? m),
        };
      }),
    });

    const { container } = render(<App adapter={adapter} />);
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Pass & Play' })).toBeInTheDocument();
    });

    const playSquares = (from: string, to: string) => {
      fireEvent.pointerDown(container.querySelector(`[data-square="${from}"]`)!, {
        button: 0,
        pointerId: 1,
      });
      fireEvent.pointerDown(container.querySelector(`[data-square="${to}"]`)!, {
        button: 0,
        pointerId: 2,
      });
    };

    fireEvent.click(screen.getByRole('button', { name: 'Pass & Play' }));
    playSquares('d2', 'd3');
    playSquares('d7', 'd6');

    const moveHistory = () => screen.getByLabelText('Move history');
    await waitFor(() => {
      expect(within(moveHistory()).getByRole('button', { name: 'd6' })).toBeInTheDocument();
    });

    fireEvent.click(within(moveHistory()).getByRole('button', { name: 'd3' }));
    playSquares('e7', 'e6');

    await waitFor(() => {
      expect(within(moveHistory()).getByRole('button', { name: 'e6' })).toBeInTheDocument();
      expect(within(moveHistory()).queryByRole('button', { name: 'd6' })).toBeNull();
    });
  });
});
