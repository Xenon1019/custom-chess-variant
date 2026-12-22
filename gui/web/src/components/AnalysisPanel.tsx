import type { EvalMode, GameStatusDto, PvLine } from '../engine';
import type { AnalysisStats, NotationMode } from '../state/gameTypes';

export interface AnalysisPanelProps {
  running: boolean;
  evalMode: EvalMode;
  notation: NotationMode;
  whiteScoreCp: number | null;
  whiteMateMoves: number | null;
  pvLines: PvLine[];
  stats: AnalysisStats | null;
  terminalStatus: GameStatusDto;
  error: string | null;
  onToggleRunning: () => void;
  onChangeEvalMode: (mode: EvalMode) => void;
}

function formatScore(
  scoreCp: number | null,
  mateMoves: number | null,
  terminalStatus?: GameStatusDto,
): string {
  if (terminalStatus && terminalStatus.kind !== 'ongoing') {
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

export function AnalysisPanel({
  running,
  evalMode,
  notation,
  whiteScoreCp,
  whiteMateMoves,
  pvLines,
  stats,
  terminalStatus,
  error,
  onToggleRunning,
  onChangeEvalMode,
}: AnalysisPanelProps) {
  const isOngoing = terminalStatus.kind === 'ongoing';

  return (
    <section
      className="flex flex-col gap-2.5 rounded-md border p-3 shadow-sm"
      style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      aria-label="Engine analysis"
      data-analysis-panel="true"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <span
            className="font-mono-tabular inline-block min-w-[6.5ch] shrink-0 text-base font-bold"
            style={{ color: 'var(--text-primary)' }}
          >
            {formatScore(whiteScoreCp, whiteMateMoves, terminalStatus)}
          </span>
          <span
            className="rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase"
            style={{ backgroundColor: 'var(--bg-elevated)', color: 'var(--text-muted)' }}
          >
            {evalMode}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <div
            className="flex overflow-hidden rounded border text-[11px] font-semibold"
            style={{ borderColor: 'var(--border)' }}
            role="group"
            aria-label="Evaluation mode"
          >
            {(['nnue', 'hce'] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                aria-pressed={evalMode === mode}
                onClick={() => onChangeEvalMode(mode)}
                className="min-h-[44px] px-2.5 uppercase transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] lg:min-h-[32px] lg:px-2"
                style={{
                  backgroundColor:
                    evalMode === mode ? 'var(--accent)' : 'var(--bg-elevated)',
                  color: evalMode === mode ? '#ffffff' : 'var(--text-muted)',
                }}
              >
                {mode}
              </button>
            ))}
          </div>

          <button
            type="button"
            disabled={!isOngoing}
            onClick={onToggleRunning}
            className="min-h-[44px] min-w-[68px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-45 lg:min-h-[32px] lg:px-2.5"
            style={{
              backgroundColor: running ? 'var(--bg-elevated)' : 'var(--accent)',
              borderColor: running ? 'var(--border)' : 'var(--accent)',
              color: running ? 'var(--text-primary)' : '#ffffff',
            }}
            title="Toggle analysis (Space)"
          >
            {running ? 'Pause' : 'Analyze'}
          </button>
        </div>
      </div>

      <div
        className="font-mono-tabular grid h-4 grid-cols-3 items-center gap-1 overflow-hidden whitespace-nowrap text-[11px]"
        style={{ color: 'var(--text-muted)' }}
      >
        <span className="truncate">
          depth {stats ? `${stats.depth}/${stats.seldepth}` : '—'}
        </span>
        <span className="truncate">
          nodes {stats ? formatNodes(stats.nodes) : '—'}
        </span>
        <span className="truncate text-right">
          {stats ? formatNps(stats.nps) : '—'}
        </span>
      </div>

      <div
        data-pv-box="true"
        className="flex h-[4.75rem] shrink-0 flex-col gap-1 overflow-y-auto rounded border p-2"
        style={{ backgroundColor: 'var(--bg-app)', borderColor: 'var(--border)' }}
      >
        {pvLines.length === 0 ? (
          <div className="text-xs" style={{ color: 'var(--text-muted)' }}>
            {!isOngoing
              ? 'No analysis line on a finished position.'
              : running
                ? 'Searching for principal variation...'
                : 'Analysis paused (press Space to resume).'}
          </div>
        ) : (
          pvLines.map((line) => {
            const moves = notation === 'san' ? line.pvSan : line.pvUci;
            return (
              <div
                key={line.rank}
                className="font-mono-tabular flex items-baseline gap-2 text-xs leading-relaxed"
              >
                <span
                  className="inline-block w-[6.5ch] shrink-0 font-semibold"
                  style={{ color: 'var(--text-primary)' }}
                >
                  {formatScore(line.scoreCp, line.mateMoves)}
                </span>
                <span
                  className="break-words"
                  style={{ color: 'var(--text-muted)' }}
                >
                  {moves.join(' ')}
                </span>
              </div>
            );
          })
        )}
      </div>

      {error && (
        <div className="text-xs" style={{ color: 'var(--status-mate)' }}>
          {error}
        </div>
      )}
    </section>
  );
}
