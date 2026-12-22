import type { GameStatusDto } from '../engine';

export interface EvalBarProps {
  scoreCp: number | null;
  mateMoves: number | null;
  flipped: boolean;
  terminalStatus?: GameStatusDto;
  orientation?: 'vertical' | 'horizontal';
}

function computeEvalDisplay(
  scoreCp: number | null,
  mateMoves: number | null,
  terminalStatus?: GameStatusDto,
): { whitePct: number; label: string; favorsWhite: boolean } {
  if (terminalStatus && terminalStatus.kind !== 'ongoing') {
    if (terminalStatus.kind === 'draw') {
      return { whitePct: 50, label: '0.0', favorsWhite: true };
    }
    const whiteWins = terminalStatus.winner === 'w';
    return {
      whitePct: whiteWins ? 100 : 0,
      label: whiteWins ? '1-0' : '0-1',
      favorsWhite: whiteWins,
    };
  }

  if (mateMoves !== null) {
    const favorsWhite = mateMoves > 0;
    const abs = Math.abs(mateMoves);
    return {
      whitePct: favorsWhite ? 100 : 0,
      label: `${favorsWhite ? '' : '-'}M${abs}`,
      favorsWhite,
    };
  }

  if (scoreCp === null) {
    return { whitePct: 50, label: '—', favorsWhite: true };
  }

  const logistic = 50 + 50 * (2 / (1 + Math.exp(-0.0038 * scoreCp)) - 1);
  const whitePct = Math.max(4, Math.min(96, logistic));
  const pawns = scoreCp / 100;
  const formatted =
    Math.abs(pawns) < 0.05
      ? '0.0'
      : `${pawns > 0 ? '+' : ''}${pawns.toFixed(1)}`;
  return { whitePct, label: formatted, favorsWhite: scoreCp >= 0 };
}

export function EvalBar({
  scoreCp,
  mateMoves,
  flipped,
  terminalStatus,
  orientation = 'vertical',
}: EvalBarProps) {
  const { whitePct, label, favorsWhite } = computeEvalDisplay(
    scoreCp,
    mateMoves,
    terminalStatus,
  );

  if (orientation === 'horizontal') {
    return (
      <div
        className="relative flex h-5 w-full overflow-hidden rounded border"
        style={{ backgroundColor: '#1b1a17', borderColor: 'var(--border)' }}
        role="meter"
        aria-label={`Evaluation ${label}`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(whitePct)}
        data-eval-bar="horizontal"
      >
        <div
          className="h-full transition-[width] duration-200 ease-out"
          style={{
            width: `${whitePct}%`,
            backgroundColor: '#ece9e4',
            marginLeft: flipped ? 'auto' : undefined,
          }}
        />
        <span
          className="font-mono-tabular pointer-events-none absolute top-1/2 -translate-y-1/2 px-1.5 text-[10px] font-bold leading-none"
          style={{
            left: favorsWhite !== flipped ? '4px' : undefined,
            right: favorsWhite !== flipped ? undefined : '4px',
            color: favorsWhite ? '#161512' : '#ece9e4',
          }}
        >
          {label}
        </span>
      </div>
    );
  }

  return (
    <div
      className="relative flex h-full w-7 shrink-0 flex-col overflow-hidden rounded border"
      style={{ backgroundColor: '#1b1a17', borderColor: 'var(--border)' }}
      role="meter"
      aria-label={`Evaluation ${label}`}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(whitePct)}
      data-eval-bar="vertical"
    >
      <div
        className="absolute inset-x-0 transition-[height] duration-200 ease-out"
        style={{
          height: `${whitePct}%`,
          backgroundColor: '#ece9e4',
          top: flipped ? 0 : undefined,
          bottom: flipped ? undefined : 0,
        }}
      />
      <span
        className="font-mono-tabular pointer-events-none absolute inset-x-0 z-10 text-center text-[10px] font-bold leading-none"
        style={{
          top: favorsWhite === flipped ? '6px' : undefined,
          bottom: favorsWhite === flipped ? undefined : '6px',
          color: favorsWhite ? '#161512' : '#ece9e4',
        }}
      >
        {label}
      </span>
    </div>
  );
}
