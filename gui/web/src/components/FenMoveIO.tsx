import { useEffect, useRef, useState } from 'react';
import type { EngineAdapter } from '../engine';
import type { NotationMode } from '../state/gameTypes';
import { buildPgnFilename, downloadPgnFile } from '../state/pgn';

export interface FenMoveIOProps {
  adapter: EngineAdapter | null;
  currentFen: string;
  startFen: string;
  movesSan: string[];
  movesUci: string[];
  notation: NotationMode;
  pgnText: string;
  onLoadPosition: (startFen: string, uciMoves: string[]) => void;
  onOpenBoardEditor?: () => void;
}

async function safeCopy(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Clipboard API can be unavailable in non-HTTPS contexts or tests.
  }

  if (typeof document === 'undefined' || typeof document.execCommand !== 'function') {
    return false;
  }

  const textarea = document.createElement('textarea');
  textarea.value = text;
  textarea.setAttribute('readonly', '');
  textarea.style.position = 'fixed';
  textarea.style.left = '-9999px';
  textarea.style.top = '0';
  textarea.style.opacity = '0';
  document.body.appendChild(textarea);
  try {
    textarea.select();
    return document.execCommand('copy');
  } catch {
    return false;
  } finally {
    document.body.removeChild(textarea);
  }
}

export function FenMoveIO({
  adapter,
  currentFen,
  startFen,
  movesSan,
  movesUci,
  notation,
  pgnText,
  onLoadPosition,
  onOpenBoardEditor,
}: FenMoveIOProps) {
  const [fenInput, setFenInput] = useState('');
  const [movesInput, setMovesInput] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [copiedField, setCopiedField] = useState<'fen' | 'moves' | 'pgn' | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const flashCopied = (field: 'fen' | 'moves' | 'pgn') => {
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
    }
    setCopiedField(field);
    copyTimerRef.current = window.setTimeout(() => {
      copyTimerRef.current = null;
      setCopiedField(null);
    }, 1500);
  };

  const handleCopyFen = async () => {
    const ok = await safeCopy(currentFen);
    if (ok) {
      setError(null);
      flashCopied('fen');
    } else {
      setCopiedField(null);
      setError('Clipboard copy failed — copy manually from the field.');
    }
  };

  const handleCopyMoves = async () => {
    const text = (notation === 'san' ? movesSan : movesUci).join(' ');
    const ok = await safeCopy(text);
    if (ok) {
      setError(null);
      flashCopied('moves');
    } else {
      setCopiedField(null);
      setError('Clipboard copy failed — copy manually from the field.');
    }
  };

  const handleCopyPgn = async () => {
    if (!pgnText) {
      return;
    }
    const ok = await safeCopy(pgnText);
    if (ok) {
      setError(null);
      flashCopied('pgn');
    } else {
      setCopiedField(null);
      setError('Clipboard copy failed — download the .pgn file instead.');
    }
  };

  const handleDownloadPgn = () => {
    if (!pgnText) {
      return;
    }
    const ok = downloadPgnFile(pgnText, buildPgnFilename());
    if (ok) {
      setError(null);
    } else {
      setError('PGN download failed in this browser.');
    }
  };

  const handleLoadFen = () => {
    if (!adapter) {
      return;
    }
    const trimmed = fenInput.trim();
    if (!trimmed) {
      setError('Enter a FEN string to load.');
      return;
    }
    try {
      const snap = adapter.inspectPosition(trimmed, []);
      onLoadPosition(snap.fen, []);
      setFenInput('');
      setError(null);
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleLoadMoves = () => {
    if (!adapter) {
      return;
    }
    const trimmed = movesInput.trim();
    if (!trimmed) {
      setError('Paste SAN or UCI moves to load.');
      return;
    }
    try {
      const baseFen = startFen || adapter.startposFen();
      const parsed = adapter.parseMoveSequence(baseFen, trimmed);
      onLoadPosition(parsed.startFen, parsed.uciMoves);
      setMovesInput('');
      setError(null);
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <section
      className="flex flex-col gap-3 rounded-md border p-3"
      style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      aria-label="FEN and move import export"
    >
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
            FEN
          </span>
          <button
            type="button"
            onClick={handleCopyFen}
            className="min-h-[44px] px-2 text-[11px] font-semibold lg:min-h-0 lg:px-0"
            style={{ color: 'var(--accent-hover)' }}
          >
            {copiedField === 'fen' ? 'Copied' : 'Copy FEN'}
          </button>
        </div>
        <input
          type="text"
          readOnly
          value={currentFen}
          aria-label="Current normalized FEN"
          className="font-mono-tabular w-full rounded border px-2 py-1.5 text-[11px] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
          style={{
            backgroundColor: 'var(--bg-app)',
            borderColor: 'var(--border)',
            color: 'var(--text-primary)',
          }}
        />
        <div className="flex gap-1.5">
          <input
            type="text"
            value={fenInput}
            onChange={(e) => setFenInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && adapter) {
                e.preventDefault();
                handleLoadFen();
              }
            }}
            placeholder="Paste FEN to load..."
            aria-label="Load FEN input"
            className="font-mono-tabular min-h-[44px] min-w-0 flex-1 rounded border px-2 py-1.5 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
            style={{
              backgroundColor: 'var(--bg-app)',
              borderColor: 'var(--border)',
              color: 'var(--text-primary)',
            }}
          />
          <button
            type="button"
            disabled={!adapter}
            onClick={handleLoadFen}
            className="min-h-[44px] shrink-0 rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-40 lg:min-h-[36px] lg:px-2.5"
            style={{
              backgroundColor: 'var(--bg-elevated)',
              borderColor: 'var(--border)',
              color: 'var(--text-primary)',
            }}
          >
            Load
          </button>
        </div>
      </div>

      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
            Moves ({notation.toUpperCase()})
          </span>
          <button
            type="button"
            onClick={handleCopyMoves}
            disabled={movesUci.length === 0}
            className="min-h-[44px] px-2 text-[11px] font-semibold disabled:opacity-40 lg:min-h-0 lg:px-0"
            style={{ color: 'var(--accent-hover)' }}
          >
            {copiedField === 'moves' ? 'Copied' : 'Copy Moves'}
          </button>
        </div>
        <div className="flex gap-1.5">
          <input
            type="text"
            value={movesInput}
            onChange={(e) => setMovesInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && adapter) {
                e.preventDefault();
                handleLoadMoves();
              }
            }}
            placeholder="Paste SAN or UCI moves..."
            aria-label="Load move list input"
            className="font-mono-tabular min-h-[44px] min-w-0 flex-1 rounded border px-2 py-1.5 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
            style={{
              backgroundColor: 'var(--bg-app)',
              borderColor: 'var(--border)',
              color: 'var(--text-primary)',
            }}
          />
          <button
            type="button"
            disabled={!adapter}
            onClick={handleLoadMoves}
            className="min-h-[44px] shrink-0 rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-40 lg:min-h-[36px] lg:px-2.5"
            style={{
              backgroundColor: 'var(--bg-elevated)',
              borderColor: 'var(--border)',
              color: 'var(--text-primary)',
            }}
          >
            Import
          </button>
        </div>
      </div>

      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
            PGN Export
          </span>
          {onOpenBoardEditor && (
            <button
              type="button"
              disabled={!adapter}
              onClick={onOpenBoardEditor}
              className="min-h-[44px] px-2 text-[11px] font-semibold disabled:opacity-40 lg:min-h-0 lg:px-0"
              style={{ color: 'var(--accent-hover)' }}
            >
              Board Editor
            </button>
          )}
        </div>
        <div className="grid grid-cols-2 gap-1.5">
          <button
            type="button"
            disabled={!pgnText}
            onClick={handleCopyPgn}
            className="min-h-[44px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-40 lg:min-h-[36px]"
            style={{
              backgroundColor: 'var(--bg-elevated)',
              borderColor: 'var(--border)',
              color: 'var(--text-primary)',
            }}
          >
            {copiedField === 'pgn' ? 'Copied' : 'Copy PGN'}
          </button>
          <button
            type="button"
            disabled={!pgnText}
            onClick={handleDownloadPgn}
            className="min-h-[44px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-40 lg:min-h-[36px]"
            style={{
              backgroundColor: 'var(--bg-elevated)',
              borderColor: 'var(--border)',
              color: 'var(--text-primary)',
            }}
          >
            Download .pgn
          </button>
        </div>
      </div>

      {error && (
        <div role="alert" className="text-xs" style={{ color: 'var(--status-mate)' }}>
          {error}
        </div>
      )}
    </section>
  );
}
