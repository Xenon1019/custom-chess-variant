import type { EvalMode, GameStatusDto, PvLine, TbProbeResult } from '../engine';
import { formatScoreText } from '../state/scoreFormat';
import type { AnalysisStats, NotationMode } from '../state/gameTypes';

export interface AnalysisPanelProps {
  running: boolean;
  evalMode: EvalMode;
  notation: NotationMode;
  multiPv: number;
  whiteScoreCp: number | null;
  whiteMateMoves: number | null;
  pvLines: PvLine[];
  stats: AnalysisStats | null;
  tbProbe?: TbProbeResult | null;
  terminalStatus: GameStatusDto;
  error: string | null;
  hoveredRank?: number | null;
  onToggleRunning: () => void;
  onChangeEvalMode: (mode: EvalMode) => void;
  onChangeMultiPv: (count: number) => void;
  onHoverLine?: (rank: number | null) => void;
  onPlayMove?: (uci: string) => void;
}

const MULTI_PV_OPTIONS = [1, 2, 3, 4, 5] as const;

function pvBoxHeightClass(multiPv: number): string {
  if (multiPv >= 5) {
    return 'h-[15.75rem] lg:h-[10.5rem]';
  }
  if (multiPv === 4) {
    return 'h-[12.75rem] lg:h-[8.5rem]';
  }
  if (multiPv === 3) {
    return 'h-[9.75rem] lg:h-[6.5rem]';
  }
  return 'h-[6.75rem] lg:h-[4.75rem]';
}

function formatTbBadge(probe: TbProbeResult): string {
  const label =
    probe.wdl === 'win'
      ? 'TB Win'
      : probe.wdl === 'cursed_win'
        ? 'TB Cursed'
        : probe.wdl === 'draw'
          ? 'TB Draw'
          : probe.wdl === 'blessed_loss'
            ? 'TB Blessed'
            : 'TB Loss';
  if ((probe.wdl === 'win' || probe.wdl === 'loss') && probe.dtm != null) {
    const mate = Math.ceil(probe.dtm / 2);
    if (probe.dtz != null) {
      return `${label} · M${mate} · DTZ ${probe.dtz}`;
    }
    return `${label} · M${mate}`;
  }
  if (probe.wdl === 'draw' || probe.dtz == null) {
    return label;
  }
  return `${label} · DTZ ${probe.dtz}`;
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
  multiPv,
  whiteScoreCp,
  whiteMateMoves,
  pvLines,
  stats,
  tbProbe = null,
  terminalStatus,
  error,
  hoveredRank = null,
  onToggleRunning,
  onChangeEvalMode,
  onChangeMultiPv,
  onHoverLine,
  onPlayMove,
}: AnalysisPanelProps) {
  const isOngoing = terminalStatus.kind === 'ongoing';
  const heightClass = pvBoxHeightClass(multiPv);

  return (
    <section
      className="flex flex-col gap-2.5 rounded-md border p-3 shadow-sm"
      style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      aria-label="Engine analysis"
      data-analysis-panel="true"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <span
            className="font-mono-tabular inline-block min-w-[7ch] shrink-0 text-base font-bold"
            style={{ color: 'var(--text-primary)' }}
          >
            {formatScoreText(whiteScoreCp, whiteMateMoves, terminalStatus)}
          </span>
          <span
            className="hidden rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase sm:inline"
            style={{ backgroundColor: 'var(--bg-elevated)', color: 'var(--text-muted)' }}
          >
            {evalMode}
          </span>
          {tbProbe && isOngoing && (
            <span
              data-tb-badge="true"
              className="font-mono-tabular shrink-0 whitespace-nowrap rounded px-1.5 py-0.5 text-[10px] font-semibold"
              style={{ backgroundColor: 'var(--bg-elevated)', color: 'var(--accent)' }}
            >
              {formatTbBadge(tbProbe)}
            </span>
          )}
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
                className="min-h-[44px] min-w-[44px] px-2 uppercase transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] lg:min-h-[32px] lg:min-w-0 lg:px-2"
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
            className="min-h-[44px] min-w-[78px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-45 lg:min-h-[32px] lg:min-w-[68px] lg:px-2.5"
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

      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium" style={{ color: 'var(--text-muted)' }}>
          Lines
        </span>
        <div
          className="flex overflow-hidden rounded border text-[11px] font-semibold"
          style={{ borderColor: 'var(--border)' }}
          role="group"
          aria-label="Analysis lines"
        >
          {MULTI_PV_OPTIONS.map((count) => (
            <button
              key={count}
              type="button"
              aria-pressed={multiPv === count}
              onClick={() => onChangeMultiPv(count)}
              className="font-mono-tabular min-h-[44px] min-w-[44px] transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] lg:min-h-[28px] lg:min-w-[28px]"
              style={{
                backgroundColor:
                  multiPv === count ? 'var(--accent)' : 'var(--bg-elevated)',
                color: multiPv === count ? '#ffffff' : 'var(--text-muted)',
              }}
            >
              {count}
            </button>
          ))}
        </div>
      </div>

      <div
        className={`font-mono-tabular grid h-4 ${stats && stats.tbHits && stats.tbHits > 0 ? 'grid-cols-4' : 'grid-cols-3'} items-center gap-1 overflow-hidden whitespace-nowrap text-[11px] leading-4`}
        style={{ color: 'var(--text-muted)' }}
      >
        <span className="truncate">
          depth {stats ? `${stats.depth}/${stats.seldepth}` : '—'}
        </span>
        <span className="truncate">
          nodes {stats ? formatNodes(stats.nodes) : '—'}
        </span>
        {stats && stats.tbHits && stats.tbHits > 0 ? (
          <span className="truncate">tb {formatNodes(stats.tbHits)}</span>
        ) : null}
        <span className="truncate text-right">
          {stats ? formatNps(stats.nps) : '—'}
        </span>
      </div>

      <div
        data-pv-box="true"
        className={`flex ${heightClass} shrink-0 flex-col gap-1 overflow-y-auto rounded border p-2`}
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
            const pvText = moves.join(' ');
            const firstMove = line.pvUci[0];
            const isHighlighted = hoveredRank === line.rank;
            const clickable = isOngoing && Boolean(firstMove);
            return (
              <button
                key={line.rank}
                type="button"
                data-pv-rank={line.rank}
                disabled={!clickable}
                title={pvText}
                onClick={() => {
                  if (clickable && firstMove) {
                    onPlayMove?.(firstMove);
                  }
                }}
                onMouseEnter={() => onHoverLine?.(line.rank)}
                onMouseLeave={() => onHoverLine?.(null)}
                onFocus={() => onHoverLine?.(line.rank)}
                onBlur={() => onHoverLine?.(null)}
                className="font-mono-tabular flex min-h-[44px] w-full items-center gap-2 rounded px-1 py-0.5 text-left text-xs leading-relaxed transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] disabled:cursor-default lg:min-h-0 lg:items-baseline"
                style={{
                  backgroundColor: isHighlighted ? 'var(--bg-elevated)' : 'transparent',
                }}
              >
                {multiPv > 1 && (
                  <span
                    className="inline-block w-[1.5ch] shrink-0 text-[10px] font-semibold"
                    style={{
                      color: line.rank === 1 ? 'var(--accent)' : 'var(--text-muted)',
                    }}
                  >
                    {line.rank}
                  </span>
                )}
                <span
                  className="inline-block w-[7ch] shrink-0 font-semibold"
                  style={{ color: 'var(--text-primary)' }}
                >
                  {formatScoreText(line.scoreCp, line.mateMoves)}
                </span>
                <span
                  className={multiPv > 1 ? 'min-w-0 flex-1 truncate text-left' : 'min-w-0 flex-1 break-words text-left'}
                  style={{ color: 'var(--text-muted)' }}
                >
                  {pvText}
                </span>
              </button>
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
