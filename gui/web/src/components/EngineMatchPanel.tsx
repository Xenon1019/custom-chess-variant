import { useEffect, useState } from 'react';
import type { ColorCode, EvalMode, GameStatusDto, PvLine } from '../engine';
import { clampDepth, clampMovetimeMs } from '../state/gameReducer';
import {
  MATCH_MOVE_DELAY_OPTIONS,
  type AnalysisStats,
  type EngineConfig,
  type EngineMatchConfig,
  type NotationMode,
  type StrengthPreset,
} from '../state/gameTypes';

export interface EngineMatchPanelProps {
  running: boolean;
  thinking: boolean;
  delayPending: boolean;
  activeColor: ColorCode;
  matchConfig: EngineMatchConfig;
  notation: NotationMode;
  whiteScoreCp: number | null;
  whiteMateMoves: number | null;
  pvLines: PvLine[];
  stats: AnalysisStats | null;
  terminalStatus: GameStatusDto;
  error: string | null;
  onToggleRunning: () => void;
  onStepMove: () => void;
  onSwapSides: () => void;
  onChangeMoveDelay: (ms: number) => void;
  onUpdateEngineConfig: (side: ColorCode, patch: Partial<EngineConfig>) => void;
}

function formatScore(
  scoreCp: number | null,
  mateMoves: number | null,
  terminalStatus: GameStatusDto,
): string {
  if (terminalStatus.kind !== 'ongoing') {
    if (terminalStatus.kind === 'draw') {
      return '0.00';
    }
    return terminalStatus.winner === 'w' ? '1-0' : '0-1';
  }
  if (mateMoves !== null) {
    return `${mateMoves > 0 ? '+' : '-'}M${Math.abs(mateMoves)}`;
  }
  if (scoreCp === null) {
    return '—';
  }
  const pawns = scoreCp / 100;
  if (Math.abs(pawns) < 0.005) {
    return '0.00';
  }
  return `${pawns > 0 ? '+' : ''}${pawns.toFixed(2)}`;
}

function formatNodes(nodes: number): string {
  if (nodes >= 1_000_000) {
    return `${(nodes / 1_000_000).toFixed(2)}M`;
  }
  if (nodes >= 1_000) {
    return `${(nodes / 1_000).toFixed(1)}k`;
  }
  return String(nodes);
}

function formatNps(nps: number): string {
  if (nps >= 1_000_000) {
    return `${(nps / 1_000_000).toFixed(2)}M nps`;
  }
  if (nps >= 1_000) {
    return `${Math.round(nps / 1_000)}k nps`;
  }
  return `${Math.round(nps)} nps`;
}

interface SideConfigRowProps {
  side: ColorCode;
  config: EngineConfig;
  isTurn: boolean;
  onUpdate: (side: ColorCode, patch: Partial<EngineConfig>) => void;
}

function SideConfigRow({ side, config, isTurn, onUpdate }: SideConfigRowProps) {
  const [depthDraft, setDepthDraft] = useState(String(config.customDepth));
  const [movetimeDraft, setMovetimeDraft] = useState(String(config.customMovetimeMs));

  useEffect(() => {
    setDepthDraft(String(config.customDepth));
  }, [config.customDepth]);

  useEffect(() => {
    setMovetimeDraft(String(config.customMovetimeMs));
  }, [config.customMovetimeMs]);

  const sideLabel = side === 'w' ? 'White' : 'Black';

  const commitDepth = () => {
    const parsed = depthDraft.trim() === '' ? config.customDepth : Number(depthDraft);
    const clamped = clampDepth(parsed);
    setDepthDraft(String(clamped));
    if (clamped !== config.customDepth) {
      onUpdate(side, { customDepth: clamped });
    }
  };

  const commitMovetime = () => {
    const parsed =
      movetimeDraft.trim() === '' ? config.customMovetimeMs : Number(movetimeDraft);
    const clamped = clampMovetimeMs(parsed);
    setMovetimeDraft(String(clamped));
    if (clamped !== config.customMovetimeMs) {
      onUpdate(side, { customMovetimeMs: clamped });
    }
  };

  return (
    <div
      className="flex flex-col gap-1.5 rounded border p-2"
      style={{
        backgroundColor: 'var(--bg-app)',
        borderColor: isTurn ? 'var(--accent)' : 'var(--border)',
      }}
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <span
            aria-hidden="true"
            className="h-3 w-3 rounded-full border"
            style={{
              backgroundColor: side === 'w' ? '#ece9e4' : '#1b1a17',
              borderColor: side === 'w' ? '#9e988e' : '#6b665e',
            }}
          />
          <span className="text-xs font-semibold" style={{ color: 'var(--text-primary)' }}>
            {sideLabel} Engine
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <select
            aria-label={`${sideLabel} evaluation mode`}
            value={config.evalMode}
            onChange={(e) => onUpdate(side, { evalMode: e.target.value as EvalMode })}
            className="min-h-[44px] rounded border px-1.5 text-[11px] font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[30px]"
            style={{
              backgroundColor: 'var(--bg-elevated)',
              borderColor: 'var(--border)',
              color: 'var(--text-primary)',
            }}
          >
            <option value="nnue">NNUE</option>
            <option value="hce">HCE</option>
          </select>

          <select
            aria-label={`${sideLabel} engine strength`}
            value={config.strength}
            onChange={(e) => onUpdate(side, { strength: e.target.value as StrengthPreset })}
            className="min-h-[44px] rounded border px-1.5 text-[11px] font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[30px]"
            style={{
              backgroundColor: 'var(--bg-elevated)',
              borderColor: 'var(--border)',
              color: 'var(--text-primary)',
            }}
          >
            <option value="fast">Fast</option>
            <option value="medium">Medium</option>
            <option value="strong">Strong</option>
            <option value="custom">Custom</option>
          </select>
        </div>
      </div>

      {config.strength === 'custom' && (
        <div className="flex items-center gap-1.5">
          <select
            aria-label={`${sideLabel} custom limit type`}
            value={config.customLimitMode}
            onChange={(e) =>
              onUpdate(side, {
                customLimitMode: e.target.value as 'depth' | 'movetime',
              })
            }
            className="min-h-[44px] rounded border px-1.5 text-[11px] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[28px]"
            style={{
              backgroundColor: 'var(--bg-elevated)',
              borderColor: 'var(--border)',
              color: 'var(--text-primary)',
            }}
          >
            <option value="depth">Depth</option>
            <option value="movetime">Movetime (ms)</option>
          </select>
          {config.customLimitMode === 'depth' ? (
            <input
              type="number"
              min={1}
              max={16}
              aria-label={`${sideLabel} custom search depth`}
              value={depthDraft}
              onChange={(e) => setDepthDraft(e.target.value)}
              onBlur={commitDepth}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  commitDepth();
                }
              }}
              className="font-mono-tabular min-h-[44px] w-16 rounded border px-2 text-[11px] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[28px]"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            />
          ) : (
            <input
              type="number"
              min={50}
              max={10000}
              step={50}
              aria-label={`${sideLabel} custom movetime ms`}
              value={movetimeDraft}
              onChange={(e) => setMovetimeDraft(e.target.value)}
              onBlur={commitMovetime}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  commitMovetime();
                }
              }}
              className="font-mono-tabular min-h-[44px] w-20 rounded border px-2 text-[11px] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[28px]"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            />
          )}
        </div>
      )}
    </div>
  );
}

export function EngineMatchPanel({
  running,
  thinking,
  delayPending,
  activeColor,
  matchConfig,
  notation,
  whiteScoreCp,
  whiteMateMoves,
  pvLines,
  stats,
  terminalStatus,
  error,
  onToggleRunning,
  onStepMove,
  onSwapSides,
  onChangeMoveDelay,
  onUpdateEngineConfig,
}: EngineMatchPanelProps) {
  const isOngoing = terminalStatus.kind === 'ongoing';
  const activeEval = activeColor === 'w' ? matchConfig.white.evalMode : matchConfig.black.evalMode;
  const pvTokens = pvLines[0]
    ? notation === 'san'
      ? pvLines[0].pvSan
      : pvLines[0].pvUci
    : [];

  return (
    <section
      className="flex flex-col gap-2.5 rounded-md border p-3 shadow-sm"
      style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      aria-label="Engine vs Engine match"
      data-engine-match-panel="true"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <span
            className="font-mono-tabular inline-block min-w-[7ch] shrink-0 text-base font-bold"
            style={{ color: 'var(--text-primary)' }}
          >
            {formatScore(whiteScoreCp, whiteMateMoves, terminalStatus)}
          </span>
          <span
            className="rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase"
            style={{ backgroundColor: 'var(--bg-elevated)', color: 'var(--text-muted)' }}
          >
            {activeColor === 'w' ? 'W' : 'B'} · {activeEval}
          </span>
        </div>

        <span className="text-[11px] font-medium" style={{ color: 'var(--text-muted)' }}>
          {!isOngoing
            ? 'Finished'
            : thinking
              ? 'Searching...'
              : delayPending
                ? 'Waiting...'
                : running
                  ? 'Running'
                  : 'Paused'}
        </span>
      </div>

      {/* Primary playback controls */}
      <div className="grid grid-cols-3 gap-1.5">
        <button
          type="button"
          disabled={!isOngoing}
          onClick={onToggleRunning}
          className="min-h-[44px] rounded px-3 text-xs font-semibold text-white transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-40 lg:min-h-[34px]"
          style={{ backgroundColor: running ? 'var(--bg-elevated)' : 'var(--accent)', color: running ? 'var(--text-primary)' : '#ffffff', border: running ? '1px solid var(--border)' : '1px solid transparent' }}
        >
          {running ? 'Pause' : 'Start'}
        </button>
        <button
          type="button"
          disabled={!isOngoing || running}
          onClick={onStepMove}
          className="min-h-[44px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-40 lg:min-h-[34px]"
          style={{
            backgroundColor: 'var(--bg-elevated)',
            borderColor: 'var(--border)',
            color: 'var(--text-primary)',
          }}
        >
          Step
        </button>
        <button
          type="button"
          onClick={onSwapSides}
          className="min-h-[44px] rounded border px-2 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
          style={{
            backgroundColor: 'var(--bg-elevated)',
            borderColor: 'var(--border)',
            color: 'var(--text-primary)',
          }}
        >
          Swap Sides
        </button>
      </div>

      {/* Live telemetry readout (fixed height to prevent layout jump) */}
      <div
        className="flex flex-col gap-1 rounded border px-2 py-1.5"
        style={{ backgroundColor: 'var(--bg-app)', borderColor: 'var(--border)' }}
      >
        <div
          className="font-mono-tabular flex items-center justify-between gap-2 whitespace-nowrap text-[11px]"
          style={{ color: 'var(--text-muted)' }}
        >
          <span>d{stats ? `${stats.depth}/${stats.seldepth}` : '—'}</span>
          <span>{stats ? `${formatNodes(stats.nodes)} nodes` : '—'}</span>
          <span>{stats ? formatNps(stats.nps) : '—'}</span>
        </div>
        <div
          className="font-mono-tabular h-[1.25rem] overflow-hidden truncate text-[11px]"
          style={{ color: 'var(--text-primary)' }}
          title={pvTokens.join(' ')}
        >
          {pvTokens.length > 0 ? pvTokens.join(' ') : 'No search line yet.'}
        </div>
      </div>

      {/* Per-side engine configuration */}
      <div className="flex flex-col gap-1.5">
        <SideConfigRow
          side="w"
          config={matchConfig.white}
          isTurn={isOngoing && activeColor === 'w'}
          onUpdate={onUpdateEngineConfig}
        />
        <SideConfigRow
          side="b"
          config={matchConfig.black}
          isTurn={isOngoing && activeColor === 'b'}
          onUpdate={onUpdateEngineConfig}
        />
      </div>

      <div className="flex items-center justify-between gap-2">
        <label
          htmlFor="match-move-delay"
          className="text-xs font-medium"
          style={{ color: 'var(--text-muted)' }}
        >
          Move Delay
        </label>
        <select
          id="match-move-delay"
          value={matchConfig.moveDelayMs}
          onChange={(e) => onChangeMoveDelay(Number(e.target.value))}
          className="min-h-[44px] rounded border px-2 text-xs font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[32px]"
          style={{
            backgroundColor: 'var(--bg-elevated)',
            borderColor: 'var(--border)',
            color: 'var(--text-primary)',
          }}
        >
          {MATCH_MOVE_DELAY_OPTIONS.map((ms) => (
            <option key={ms} value={ms}>
              {ms === 0 ? 'Instant (0ms)' : `${ms}ms`}
            </option>
          ))}
        </select>
      </div>

      {error && (
        <div role="alert" className="text-xs" style={{ color: 'var(--status-mate)' }}>
          {error}
        </div>
      )}
    </section>
  );
}
