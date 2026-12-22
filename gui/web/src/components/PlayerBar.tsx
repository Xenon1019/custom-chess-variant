import type { ColorCode, PieceType } from '../engine';
import { formatClockMs } from '../hooks/useChessClock';
import { PieceIcon } from './Board/Pieces';

export interface PlayerBarProps {
  label: string;
  color: ColorCode;
  isActiveTurn: boolean;
  thinking?: boolean;
  clockMs: number | null;
  lowTime?: boolean;
  capturedPieces?: ReadonlyArray<PieceType>;
  materialAdvantage?: number;
}

function groupConsecutive(pieces: ReadonlyArray<PieceType>): Array<{ piece: PieceType; count: number }> {
  const groups: Array<{ piece: PieceType; count: number }> = [];
  for (const piece of pieces) {
    const last = groups[groups.length - 1];
    if (last && last.piece === piece) {
      last.count += 1;
    } else {
      groups.push({ piece, count: 1 });
    }
  }
  return groups;
}

export function PlayerBar({
  label,
  color,
  isActiveTurn,
  thinking = false,
  clockMs,
  lowTime = false,
  capturedPieces = [],
  materialAdvantage = 0,
}: PlayerBarProps) {
  const clockBg = lowTime
    ? 'var(--status-mate)'
    : isActiveTurn
      ? 'var(--accent)'
      : 'var(--bg-elevated)';
  const clockFg = lowTime || isActiveTurn ? '#ffffff' : 'var(--text-muted)';
  const enemyColor: ColorCode = color === 'w' ? 'b' : 'w';
  const showMaterial = capturedPieces.length > 0 || materialAdvantage > 0;
  const groups = showMaterial ? groupConsecutive(capturedPieces) : [];

  return (
    <div
      className="flex min-h-[38px] items-center justify-between gap-2 rounded-md border px-2.5 py-1 transition-colors sm:min-h-[42px] sm:gap-3 sm:px-3 sm:py-1.5"
      style={{
        backgroundColor: isActiveTurn ? '#262420' : 'var(--bg-surface)',
        borderColor: isActiveTurn ? 'var(--accent)' : 'var(--border)',
      }}
    >
      <div className="flex min-w-0 flex-1 items-center gap-2">
        <span
          className="h-3.5 w-3.5 shrink-0 rounded-full border"
          style={{
            backgroundColor: color === 'w' ? '#ece9e4' : '#1b1a17',
            borderColor: color === 'w' ? '#9e988e' : '#6b665e',
          }}
          aria-hidden="true"
        />
        <span
          className="shrink-0 truncate text-sm font-semibold"
          style={{ color: 'var(--text-primary)' }}
        >
          {label}
        </span>
        {thinking && (
          <span
            className="shrink-0 animate-pulse rounded px-1.5 py-0.5 text-[10px] font-semibold"
            style={{ backgroundColor: 'var(--bg-elevated)', color: 'var(--text-muted)' }}
          >
            Thinking...
          </span>
        )}
        {showMaterial && (
          <div
            data-material-bar={color}
            aria-label={materialAdvantage > 0 ? `+${materialAdvantage} material` : 'Material'}
            className="flex min-w-0 items-center gap-1"
          >
            {groups.length > 0 && (
              <div className="flex min-w-0 items-center gap-1 overflow-hidden">
                {groups.map((group) => (
                  <span
                    key={group.piece}
                    className="flex shrink-0 items-center -space-x-1.5"
                  >
                    {Array.from({ length: group.count }).map((_, idx) => (
                      <PieceIcon
                        key={`${group.piece}-${idx}`}
                        color={enemyColor}
                        piece={group.piece}
                        className="h-3.5 w-3.5 shrink-0 sm:h-4 sm:w-4"
                      />
                    ))}
                  </span>
                ))}
              </div>
            )}
            {materialAdvantage > 0 && (
              <span
                className="font-mono-tabular shrink-0 text-[11px] font-semibold leading-none"
                style={{ color: 'var(--text-muted)' }}
              >
                +{materialAdvantage}
              </span>
            )}
          </div>
        )}
      </div>

      {clockMs !== null && (
        <div
          className="font-mono-tabular shrink-0 rounded px-2.5 py-1 text-sm font-bold leading-none"
          style={{ backgroundColor: clockBg, color: clockFg }}
          aria-label={`${color === 'w' ? 'White' : 'Black'} clock ${formatClockMs(clockMs)}`}
        >
          {formatClockMs(clockMs)}
        </div>
      )}
    </div>
  );
}
