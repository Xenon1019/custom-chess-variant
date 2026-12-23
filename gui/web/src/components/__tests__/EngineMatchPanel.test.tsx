import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { DEFAULT_ENGINE_MATCH_CONFIG } from '../../state/gameTypes';
import { EngineMatchPanel } from '../EngineMatchPanel';

describe('EngineMatchPanel', () => {
  it('renders controls, telemetry, and dispatches Start/Pause, Step, Swap Sides, Move Delay, and per-side updates', () => {
    const onToggleRunning = vi.fn();
    const onStepMove = vi.fn();
    const onSwapSides = vi.fn();
    const onChangeMoveDelay = vi.fn();
    const onUpdateEngineConfig = vi.fn();

    render(
      <EngineMatchPanel
        running={false}
        thinking={false}
        delayPending={false}
        activeColor="w"
        matchConfig={DEFAULT_ENGINE_MATCH_CONFIG}
        notation="san"
        whiteScoreCp={125}
        whiteMateMoves={null}
        pvLines={[
          {
            rank: 1,
            scoreCp: 125,
            mateMoves: null,
            depth: 6,
            pvUci: ['e2e3', 'e7e6'],
            pvSan: ['e3', 'e6'],
          },
        ]}
        stats={{
          depth: 6,
          seldepth: 9,
          nodes: 12_400,
          nps: 450_000,
          timeMs: 28,
          hashfull: 12,
        }}
        terminalStatus={{ kind: 'ongoing' }}
        error={null}
        onToggleRunning={onToggleRunning}
        onStepMove={onStepMove}
        onSwapSides={onSwapSides}
        onChangeMoveDelay={onChangeMoveDelay}
        onUpdateEngineConfig={onUpdateEngineConfig}
      />,
    );

    expect(screen.getByText('+1.25')).toBeInTheDocument();
    expect(screen.getByText('d6/9')).toBeInTheDocument();
    expect(screen.getByText('e3 e6')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Start' }));
    expect(onToggleRunning).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Step' }));
    expect(onStepMove).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Swap Sides' }));
    expect(onSwapSides).toHaveBeenCalledTimes(1);

    fireEvent.change(screen.getByLabelText('Move Delay'), { target: { value: '1000' } });
    expect(onChangeMoveDelay).toHaveBeenCalledWith(1000);

    fireEvent.change(screen.getByLabelText('White evaluation mode'), {
      target: { value: 'hce' },
    });
    expect(onUpdateEngineConfig).toHaveBeenCalledWith('w', { evalMode: 'hce' });

    fireEvent.change(screen.getByLabelText('Black engine strength'), {
      target: { value: 'fast' },
    });
    expect(onUpdateEngineConfig).toHaveBeenCalledWith('b', { strength: 'fast' });
  });

  it('disables Step while running and disables Start/Step on terminal positions', () => {
    const { rerender } = render(
      <EngineMatchPanel
        running={true}
        thinking={true}
        delayPending={false}
        activeColor="b"
        matchConfig={DEFAULT_ENGINE_MATCH_CONFIG}
        notation="san"
        whiteScoreCp={null}
        whiteMateMoves={null}
        pvLines={[]}
        stats={null}
        terminalStatus={{ kind: 'ongoing' }}
        error={null}
        onToggleRunning={() => {}}
        onStepMove={() => {}}
        onSwapSides={() => {}}
        onChangeMoveDelay={() => {}}
        onUpdateEngineConfig={() => {}}
      />,
    );

    expect(screen.getByRole('button', { name: 'Pause' })).not.toBeDisabled();
    expect(screen.getByRole('button', { name: 'Step' })).toBeDisabled();
    expect(screen.getByText('Searching...')).toBeInTheDocument();

    rerender(
      <EngineMatchPanel
        running={false}
        thinking={false}
        delayPending={false}
        activeColor="b"
        matchConfig={DEFAULT_ENGINE_MATCH_CONFIG}
        notation="san"
        whiteScoreCp={null}
        whiteMateMoves={null}
        pvLines={[]}
        stats={null}
        terminalStatus={{ kind: 'stalemate_loss', winner: 'w' }}
        error={null}
        onToggleRunning={() => {}}
        onStepMove={() => {}}
        onSwapSides={() => {}}
        onChangeMoveDelay={() => {}}
        onUpdateEngineConfig={() => {}}
      />,
    );

    expect(screen.getByText('1-0')).toBeInTheDocument();
    expect(screen.getByText('Finished')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Start' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Step' })).toBeDisabled();
  });
});
