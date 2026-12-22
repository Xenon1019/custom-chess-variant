import { useEffect, useMemo, useRef } from 'react';
import type { ColorCode } from '../engine';
import type { NotationMode } from '../state/gameTypes';

export interface MoveListProps {
  movesSan: string[];
  movesUci: string[];
  startFullmove: number;
  startSide: ColorCode;
  viewPly: number;
  notation: NotationMode;
  onToggleNotation: (notation: NotationMode) => void;
  onJumpToPly: (ply: number) => void;
  onStep: (delta: -1 | 1) => void;
  onJumpStart: () => void;
  onJumpEnd: () => void;
  hideTransport?: boolean;
}

interface MoveRow {
  moveNumber: number;
  whitePly: number | null;
  whiteText: string | null;
  blackPly: number | null;
  blackText: string | null;
}

export function MoveList({
  movesSan,
  movesUci,
  startFullmove,
  startSide,
  viewPly,
  notation,
  onToggleNotation,
  onJumpToPly,
  onStep,
  onJumpStart,
  onJumpEnd,
  hideTransport = false,
}: MoveListProps) {
  const listRef = useRef<HTMLDivElement | null>(null);
  const activeRef = useRef<HTMLButtonElement | null>(null);
  const displayMoves = notation === 'san' ? movesSan : movesUci;
  const totalPlies = movesUci.length;

  const rows = useMemo<MoveRow[]>(() => {
    const out: MoveRow[] = [];
    let moveNumber = startFullmove;
    let i = 0;

    if (displayMoves.length === 0) {
      return out;
    }

    if (startSide === 'b') {
      out.push({
        moveNumber,
        whitePly: null,
        whiteText: '...',
        blackPly: 1,
        blackText: displayMoves[0] ?? null,
      });
      moveNumber += 1;
      i = 1;
    }

    while (i < displayMoves.length) {
      const whitePly = i + 1;
      const whiteText = displayMoves[i] ?? null;
      const blackIdx = i + 1;
      const hasBlack = blackIdx < displayMoves.length;
      out.push({
        moveNumber,
        whitePly,
        whiteText,
        blackPly: hasBlack ? blackIdx + 1 : null,
        blackText: hasBlack ? (displayMoves[blackIdx] ?? null) : null,
      });
      moveNumber += 1;
      i += 2;
    }

    return out;
  }, [displayMoves, startFullmove, startSide]);

  useEffect(() => {
    const container = listRef.current;
    if (!container) {
      return;
    }
    if (viewPly === 0) {
      container.scrollTop = 0;
      return;
    }
    const activeEl = activeRef.current;
    if (!activeEl) {
      return;
    }
    const containerRect = container.getBoundingClientRect();
    if (containerRect.height <= 0) {
      return;
    }
    const activeRect = activeEl.getBoundingClientRect();
    if (activeRect.top < containerRect.top) {
      container.scrollTop -= containerRect.top - activeRect.top;
    } else if (activeRect.bottom > containerRect.bottom) {
      container.scrollTop += activeRect.bottom - containerRect.bottom;
    }
  }, [viewPly]);

  return (
    <section
      className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-md border"
      style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      aria-label="Move history"
    >
      <div
        className="flex items-center justify-between border-b px-3 py-2"
        style={{ borderColor: 'var(--border)' }}
      >
        <span className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
          Moves
        </span>
        <div
          className="flex overflow-hidden rounded border text-[11px] font-semibold"
          style={{ borderColor: 'var(--border)' }}
          role="group"
          aria-label="Move notation"
        >
          {(['san', 'uci'] as const).map((mode) => (
            <button
              key={mode}
              type="button"
              aria-pressed={notation === mode}
              onClick={() => onToggleNotation(mode)}
              className="min-h-[44px] px-2.5 uppercase transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] lg:min-h-[28px] lg:px-2"
              style={{
                backgroundColor:
                  notation === mode ? 'var(--accent)' : 'var(--bg-elevated)',
                color: notation === mode ? '#ffffff' : 'var(--text-muted)',
              }}
            >
              {mode}
            </button>
          ))}
        </div>
      </div>

      <div
        ref={listRef}
        className="min-h-[120px] max-h-[280px] flex-1 overflow-y-auto px-1.5 py-1.5"
      >
        {rows.length === 0 ? (
          <div className="px-2 py-4 text-center text-xs" style={{ color: 'var(--text-muted)' }}>
            No moves played yet.
          </div>
        ) : (
          <table className="w-full border-collapse text-sm">
            <tbody>
              {rows.map((row) => (
                <tr key={row.moveNumber}>
                  <td
                    className="font-mono-tabular w-9 select-none py-0.5 pr-1 text-right text-xs"
                    style={{ color: 'var(--text-muted)' }}
                  >
                    {row.moveNumber}.
                  </td>
                  <td className="w-1/2 py-0.5 pr-1">
                    {row.whitePly !== null ? (
                      <button
                        ref={viewPly === row.whitePly ? activeRef : undefined}
                        type="button"
                        onClick={() => onJumpToPly(row.whitePly!)}
                        aria-current={viewPly === row.whitePly ? 'step' : undefined}
                        className={`font-mono-tabular min-h-[34px] w-full rounded px-2 py-1 text-left text-xs font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-0 ${
                          viewPly === row.whitePly ? '' : 'hover:bg-[var(--bg-elevated)]'
                        }`}
                        style={{
                          backgroundColor:
                            viewPly === row.whitePly ? 'var(--accent)' : 'transparent',
                          color:
                            viewPly === row.whitePly ? '#ffffff' : 'var(--text-primary)',
                        }}
                      >
                        {row.whiteText}
                      </button>
                    ) : (
                      <span
                        className="font-mono-tabular block px-2 py-1 text-xs"
                        style={{ color: 'var(--text-muted)' }}
                      >
                        {row.whiteText}
                      </span>
                    )}
                  </td>
                  <td className="w-1/2 py-0.5">
                    {row.blackPly !== null ? (
                      <button
                        ref={viewPly === row.blackPly ? activeRef : undefined}
                        type="button"
                        onClick={() => onJumpToPly(row.blackPly!)}
                        aria-current={viewPly === row.blackPly ? 'step' : undefined}
                        className={`font-mono-tabular min-h-[34px] w-full rounded px-2 py-1 text-left text-xs font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-0 ${
                          viewPly === row.blackPly ? '' : 'hover:bg-[var(--bg-elevated)]'
                        }`}
                        style={{
                          backgroundColor:
                            viewPly === row.blackPly ? 'var(--accent)' : 'transparent',
                          color:
                            viewPly === row.blackPly ? '#ffffff' : 'var(--text-primary)',
                        }}
                      >
                        {row.blackText}
                      </button>
                    ) : null}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {!hideTransport && (
        <div
          className="hidden grid-cols-4 border-t lg:grid"
          style={{ borderColor: 'var(--border)' }}
        >
          <button
            type="button"
            disabled={viewPly <= 0}
            onClick={onJumpStart}
            aria-label="First position"
            className="min-h-[40px] text-sm font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] disabled:opacity-35 disabled:hover:bg-transparent"
            style={{ color: 'var(--text-primary)' }}
          >
            |&lt;
          </button>
          <button
            type="button"
            disabled={viewPly <= 0}
            onClick={() => onStep(-1)}
            aria-label="Previous move"
            className="min-h-[40px] border-l text-sm font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] disabled:opacity-35 disabled:hover:bg-transparent"
            style={{ borderColor: 'var(--border)', color: 'var(--text-primary)' }}
          >
            &lt;
          </button>
          <button
            type="button"
            disabled={viewPly >= totalPlies}
            onClick={() => onStep(1)}
            aria-label="Next move"
            className="min-h-[40px] border-l text-sm font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] disabled:opacity-35 disabled:hover:bg-transparent"
            style={{ borderColor: 'var(--border)', color: 'var(--text-primary)' }}
          >
            &gt;
          </button>
          <button
            type="button"
            disabled={viewPly >= totalPlies}
            onClick={onJumpEnd}
            aria-label="Latest position"
            className="min-h-[40px] border-l text-sm font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] disabled:opacity-35 disabled:hover:bg-transparent"
            style={{ borderColor: 'var(--border)', color: 'var(--text-primary)' }}
          >
            &gt;|
          </button>
        </div>
      )}
    </section>
  );
}
