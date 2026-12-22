import type { ColorCode } from '../engine';
import { formatClockMs } from '../hooks/useChessClock';

export interface PlayerBarProps {
  label: string;
  color: ColorCode;
  isActiveTurn: boolean;
  thinking?: boolean;
  clockMs: number | null;
  lowTime?: boolean;
}

export function PlayerBar({
  label,
  color,
  isActiveTurn,
  thinking = false,
  clockMs,
  lowTime = false,
}: PlayerBarProps) {
  const clockBg = lowTime
    ? 'var(--status-mate)'
    : isActiveTurn
      ? 'var(--accent)'
      : 'var(--bg-elevated)';
  const clockFg = lowTime || isActiveTurn ? '#ffffff' : 'var(--text-muted)';

  return (
    <div
      className="flex min-h-[38px] items-center justify-between gap-3 rounded-md border px-2.5 py-1 transition-colors sm:min-h-[42px] sm:px-3 sm:py-1.5"
      style={{
        backgroundColor: isActiveTurn ? '#262420' : 'var(--bg-surface)',
        borderColor: isActiveTurn ? 'var(--accent)' : 'var(--border)',
      }}
    >
      <div className="flex min-w-0 items-center gap-2.5">
        <span
          className="h-3.5 w-3.5 shrink-0 rounded-full border"
          style={{
            backgroundColor: color === 'w' ? '#ece9e4' : '#1b1a17',
            borderColor: color === 'w' ? '#9e988e' : '#6b665e',
          }}
          aria-hidden="true"
        />
        <span
          className="truncate text-sm font-semibold"
          style={{ color: 'var(--text-primary)' }}
        >
          {label}
        </span>
        {thinking && (
          <span
            className="animate-pulse rounded px-1.5 py-0.5 text-[10px] font-semibold"
            style={{ backgroundColor: 'var(--bg-elevated)', color: 'var(--text-muted)' }}
          >
            Thinking...
          </span>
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
