import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { AnalysisPanel } from '../AnalysisPanel';

const LONG_PV = [
  'd3', 'd6', 'e3', 'e6', 'c3', 'c6', 'Nc3', 'Nc6', 'Nf3', 'Nf6',
  'g3', 'g6', 'Bg2', 'Bg7', 'Bd2', 'Bd7', 'Qc2', 'Qc7', 'h3', 'h6',
];

describe('AnalysisPanel fixed-layout stability', () => {
  it('keeps fixed PV height, non-wrapping stats row, and fixed-width score slots across depth updates', () => {
    const baseProps = {
      running: true,
      evalMode: 'nnue' as const,
      notation: 'san' as const,
      terminalStatus: { kind: 'ongoing' as const },
      error: null,
      onToggleRunning: vi.fn(),
      onChangeEvalMode: vi.fn(),
    };

    const { rerender, container } = render(
      <AnalysisPanel
        {...baseProps}
        whiteScoreCp={null}
        whiteMateMoves={null}
        pvLines={[]}
        stats={null}
      />,
    );

    const pvBox = container.querySelector('[data-pv-box="true"]') as HTMLElement;
    expect(pvBox).toHaveClass('h-[4.75rem]', 'overflow-y-auto', 'shrink-0');

    const toggleBtn = screen.getByRole('button', { name: 'Pause' });
    expect(toggleBtn).toHaveClass('min-w-[68px]');

    const statsRow = screen.getByText(/depth —/).parentElement as HTMLElement;
    expect(statsRow).toHaveClass('grid-cols-3', 'whitespace-nowrap', 'h-4', 'overflow-hidden');

    // Short d1 PV with k nps.
    rerender(
      <AnalysisPanel
        {...baseProps}
        whiteScoreCp={35}
        whiteMateMoves={null}
        pvLines={[
          {
            rank: 1,
            scoreCp: 35,
            mateMoves: null,
            depth: 1,
            pvUci: ['d2d3'],
            pvSan: ['d3'],
          },
        ]}
        stats={{ depth: 1, seldepth: 1, nodes: 420, nps: 42_000, timeMs: 10, hashfull: 0 }}
      />,
    );

    expect(pvBox).toHaveClass('h-[4.75rem]', 'overflow-y-auto', 'shrink-0');
    expect(screen.getByText('42k nps')).toBeInTheDocument();
    const scores = screen.getAllByText('+0.35');
    expect(scores[0]).toHaveClass('min-w-[6.5ch]');
    expect(scores[1]).toHaveClass('w-[6.5ch]');

    // Long 20-move d16 PV with M nps.
    rerender(
      <AnalysisPanel
        {...baseProps}
        whiteScoreCp={-1240}
        whiteMateMoves={null}
        pvLines={[
          {
            rank: 1,
            scoreCp: -1240,
            mateMoves: null,
            depth: 16,
            pvUci: LONG_PV,
            pvSan: LONG_PV,
          },
        ]}
        stats={{
          depth: 16,
          seldepth: 28,
          nodes: 2_450_000,
          nps: 1_850_000,
          timeMs: 1320,
          hashfull: 120,
        }}
      />,
    );

    expect(pvBox).toHaveClass('h-[4.75rem]', 'overflow-y-auto', 'shrink-0');
    expect(screen.getByText('1.85M nps')).toBeInTheDocument();
    expect(screen.getByText('nodes 2.45M')).toBeInTheDocument();
    expect(screen.getByText('depth 16/28')).toBeInTheDocument();

    // Mate score on ongoing position keeps fixed layout.
    rerender(
      <AnalysisPanel
        {...baseProps}
        running={false}
        whiteScoreCp={null}
        whiteMateMoves={5}
        pvLines={[]}
        terminalStatus={{ kind: 'ongoing' }}
        stats={null}
      />,
    );

    expect(pvBox).toHaveClass('h-[4.75rem]', 'overflow-y-auto', 'shrink-0');
    expect(screen.getByText('+M5')).toHaveClass('min-w-[6.5ch]');
    expect(screen.getByRole('button', { name: 'Analyze' })).toHaveClass('min-w-[68px]');

    // Terminal positions show outcome (matching EvalBar), not stale eval.
    rerender(
      <AnalysisPanel
        {...baseProps}
        running={false}
        whiteScoreCp={900}
        whiteMateMoves={null}
        pvLines={[]}
        terminalStatus={{ kind: 'checkmate', winner: 'w' }}
        stats={null}
      />,
    );
    expect(screen.getByText('1-0')).toHaveClass('min-w-[6.5ch]');
    expect(screen.getByText('No analysis line on a finished position.')).toBeInTheDocument();

    rerender(
      <AnalysisPanel
        {...baseProps}
        running={false}
        whiteScoreCp={900}
        whiteMateMoves={null}
        pvLines={[]}
        terminalStatus={{ kind: 'stalemate_loss', winner: 'b' }}
        stats={null}
      />,
    );
    expect(screen.getByText('0-1')).toHaveClass('min-w-[6.5ch]');

    rerender(
      <AnalysisPanel
        {...baseProps}
        running={false}
        whiteScoreCp={250}
        whiteMateMoves={null}
        pvLines={[]}
        terminalStatus={{ kind: 'draw', reason: 'insufficient_material' }}
        stats={null}
      />,
    );
    expect(screen.getByText('0.00')).toHaveClass('min-w-[6.5ch]');
  });
});
