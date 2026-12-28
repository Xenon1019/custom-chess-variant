import { fireEvent, render, screen } from '@testing-library/react';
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
      multiPv: 1,
      terminalStatus: { kind: 'ongoing' as const },
      error: null,
      onToggleRunning: vi.fn(),
      onChangeEvalMode: vi.fn(),
      onChangeMultiPv: vi.fn(),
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
    expect(pvBox).toHaveClass('h-[6.75rem]', 'lg:h-[4.75rem]', 'overflow-y-auto', 'shrink-0');

    const toggleBtn = screen.getByRole('button', { name: 'Pause' });
    expect(toggleBtn).toHaveClass('min-w-[78px]', 'lg:min-w-[68px]');

    const statsRow = screen.getByText(/depth —/).parentElement as HTMLElement;
    expect(statsRow).toHaveClass('grid-cols-3', 'whitespace-nowrap', 'h-4', 'leading-4', 'overflow-hidden');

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

    expect(pvBox).toHaveClass('h-[6.75rem]', 'lg:h-[4.75rem]', 'overflow-y-auto', 'shrink-0');
    expect(screen.getByText('42k nps')).toBeInTheDocument();
    const scores = screen.getAllByText('+0.35');
    expect(scores[0]).toHaveClass('min-w-[7ch]');
    expect(scores[1]).toHaveClass('w-[7ch]');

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

    expect(pvBox).toHaveClass('h-[6.75rem]', 'lg:h-[4.75rem]', 'overflow-y-auto', 'shrink-0');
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

    expect(pvBox).toHaveClass('h-[6.75rem]', 'lg:h-[4.75rem]', 'overflow-y-auto', 'shrink-0');
    expect(screen.getByText('+M5')).toHaveClass('min-w-[7ch]');
    expect(screen.getByRole('button', { name: 'Analyze' })).toHaveClass('min-w-[78px]', 'lg:min-w-[68px]');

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
    expect(screen.getByText('1-0')).toHaveClass('min-w-[7ch]');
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
    expect(screen.getByText('0-1')).toHaveClass('min-w-[7ch]');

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
    expect(screen.getByText('0.00')).toHaveClass('min-w-[7ch]');
  });

  it('supports MultiPV line count selector, fixed heights, hover callbacks, and click-to-play', () => {
    const onChangeMultiPv = vi.fn();
    const onHoverLine = vi.fn();
    const onPlayMove = vi.fn();
    const pvLines = [
      { rank: 1, scoreCp: 45, mateMoves: null, depth: 8, pvUci: ['d2d3', 'd7d6'], pvSan: ['d3', 'd6'] },
      { rank: 2, scoreCp: 12, mateMoves: null, depth: 8, pvUci: ['e2e3', 'e7e6'], pvSan: ['e3', 'e6'] },
      { rank: 3, scoreCp: -20, mateMoves: null, depth: 8, pvUci: ['c2c3', 'c7c6'], pvSan: ['c3', 'c6'] },
    ];

    const { rerender, container } = render(
      <AnalysisPanel
        running={true}
        evalMode="nnue"
        notation="san"
        multiPv={3}
        whiteScoreCp={45}
        whiteMateMoves={null}
        pvLines={pvLines}
        stats={{ depth: 8, seldepth: 12, nodes: 10000, nps: 100000, timeMs: 100, hashfull: 1 }}
        terminalStatus={{ kind: 'ongoing' }}
        error={null}
        onToggleRunning={vi.fn()}
        onChangeEvalMode={vi.fn()}
        onChangeMultiPv={onChangeMultiPv}
        onHoverLine={onHoverLine}
        onPlayMove={onPlayMove}
      />,
    );

    const pvBox = container.querySelector('[data-pv-box="true"]') as HTMLElement;
    expect(pvBox).toHaveClass('h-[9.75rem]', 'lg:h-[6.5rem]', 'overflow-y-auto', 'shrink-0');

    const line3Btn = screen.getByRole('button', { name: '3' });
    expect(line3Btn).toHaveAttribute('aria-pressed', 'true');
    fireEvent.click(screen.getByRole('button', { name: '5' }));
    expect(onChangeMultiPv).toHaveBeenCalledWith(5);

    const row2 = container.querySelector('[data-pv-rank="2"]') as HTMLButtonElement;
    expect(row2).toBeInTheDocument();
    expect(row2).toHaveClass('min-h-[44px]', 'lg:min-h-0');
    fireEvent.mouseEnter(row2);
    expect(onHoverLine).toHaveBeenCalledWith(2);
    fireEvent.mouseLeave(row2);
    expect(onHoverLine).toHaveBeenCalledWith(null);
    fireEvent.click(row2);
    expect(onPlayMove).toHaveBeenCalledWith('e2e3');

    rerender(
      <AnalysisPanel
        running={true}
        evalMode="nnue"
        notation="san"
        multiPv={4}
        whiteScoreCp={45}
        whiteMateMoves={null}
        pvLines={pvLines}
        stats={{ depth: 8, seldepth: 12, nodes: 10000, nps: 100000, timeMs: 100, hashfull: 1 }}
        terminalStatus={{ kind: 'ongoing' }}
        error={null}
        onToggleRunning={vi.fn()}
        onChangeEvalMode={vi.fn()}
        onChangeMultiPv={onChangeMultiPv}
      />,
    );
    expect(pvBox).toHaveClass('h-[12.75rem]', 'lg:h-[8.5rem]', 'overflow-y-auto', 'shrink-0');

    rerender(
      <AnalysisPanel
        running={true}
        evalMode="nnue"
        notation="san"
        multiPv={5}
        whiteScoreCp={45}
        whiteMateMoves={null}
        pvLines={pvLines}
        stats={{ depth: 8, seldepth: 12, nodes: 10000, nps: 100000, timeMs: 100, hashfull: 1 }}
        terminalStatus={{ kind: 'ongoing' }}
        error={null}
        onToggleRunning={vi.fn()}
        onChangeEvalMode={vi.fn()}
        onChangeMultiPv={onChangeMultiPv}
      />,
    );
    expect(pvBox).toHaveClass('h-[15.75rem]', 'lg:h-[10.5rem]', 'overflow-y-auto', 'shrink-0');
  });

  it('formats TB scores as +TB/-TB and renders tbProbe badge and tbHits stat', () => {
    render(
      <AnalysisPanel
        running={true}
        evalMode="nnue"
        notation="san"
        multiPv={1}
        whiteScoreCp={26996}
        whiteMateMoves={null}
        pvLines={[
          {
            rank: 1,
            scoreCp: 26996,
            mateMoves: null,
            depth: 6,
            pvUci: ['d2d4'],
            pvSan: ['Qd4'],
          },
        ]}
        stats={{
          depth: 6,
          seldepth: 8,
          nodes: 2500,
          nps: 50000,
          timeMs: 50,
          hashfull: 1,
          tbHits: 1200,
        }}
        tbProbe={{
          wdl: 'win',
          dtz: 14,
          dtm: null,
          optimalMovesUci: ['d2d4'],
          optimalMovesSan: ['Qd4'],
        }}
        terminalStatus={{ kind: 'ongoing' }}
        error={null}
        onToggleRunning={vi.fn()}
        onChangeEvalMode={vi.fn()}
        onChangeMultiPv={vi.fn()}
      />,
    );

    expect(screen.getAllByText('+TB').length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText('TB Win · DTZ 14')).toBeInTheDocument();
    expect(screen.getByText('tb 1.2k')).toBeInTheDocument();
  });

  it('renders exact mate distance in tbProbe badge when DTM is available', () => {
    render(
      <AnalysisPanel
        running={true}
        evalMode="nnue"
        notation="uci"
        multiPv={1}
        whiteScoreCp={28957}
        whiteMateMoves={22}
        pvLines={[
          {
            rank: 1,
            scoreCp: 28957,
            mateMoves: 22,
            depth: 10,
            pvUci: ['b2c3'],
            pvSan: ['Kc3'],
          },
        ]}
        stats={{
          depth: 10,
          seldepth: 22,
          nodes: 2740647,
          nps: 5843597,
          timeMs: 469,
          hashfull: 179,
          tbHits: 14519,
        }}
        tbProbe={{
          wdl: 'win',
          dtz: 35,
          dtm: 43,
          optimalMovesUci: ['b2c3'],
          optimalMovesSan: ['Kc3'],
        }}
        terminalStatus={{ kind: 'ongoing' }}
        error={null}
        onToggleRunning={vi.fn()}
        onChangeEvalMode={vi.fn()}
        onChangeMultiPv={vi.fn()}
      />,
    );

    expect(screen.getAllByText('+M22').length).toBeGreaterThanOrEqual(2);
    const badge = screen.getByText('TB Win · M22 · DTZ 35');
    expect(badge).toBeInTheDocument();
    expect(badge).toHaveClass('whitespace-nowrap');
  });
});
