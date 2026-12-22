import { useEffect, useMemo, useRef, useState } from 'react';
import {
  createWasmEngineAdapter,
  type EngineAdapter,
  type GameStatusDto,
  type PositionSnapshot,
  type SearchInfo,
} from './engine';
import { Board } from './components/Board/Board';
import { BOARD_THEME_LIST, type BoardThemeId } from './theme/boardThemes';

function statusBadge(status: GameStatusDto): { label: string; color: string; textColor: string } {
  switch (status.kind) {
    case 'ongoing':
      return { label: 'Ongoing', color: 'var(--accent)', textColor: '#ffffff' };
    case 'checkmate':
      return {
        label: `Checkmate — ${status.winner === 'w' ? 'White' : 'Black'} wins`,
        color: 'var(--status-mate)',
        textColor: '#ffffff',
      };
    case 'stalemate_loss':
      return {
        label: `Stalemate (Loss) — ${status.winner === 'w' ? 'White' : 'Black'} wins`,
        color: 'var(--status-stalemate)',
        textColor: '#161512',
      };
    case 'draw':
      return {
        label: `Draw (${status.reason.replace('_', ' ')})`,
        color: 'var(--status-draw)',
        textColor: '#ffffff',
      };
  }
}

export function App() {
  const adapterRef = useRef<EngineAdapter | null>(null);
  const searchGenRef = useRef(0);
  const [ready, setReady] = useState(false);
  const [initError, setInitError] = useState<string | null>(null);
  const [startFen, setStartFen] = useState('');
  const [uciMoves, setUciMoves] = useState<string[]>([]);
  const [snapshot, setSnapshot] = useState<PositionSnapshot | null>(null);
  const [flipped, setFlipped] = useState(false);
  const [themeId, setThemeId] = useState<BoardThemeId>('slate');
  const [searching, setSearching] = useState(false);
  const [searchInfo, setSearchInfo] = useState<SearchInfo | null>(null);
  const [searchError, setSearchError] = useState<string | null>(null);

  useEffect(() => {
    const adapter = createWasmEngineAdapter();
    adapterRef.current = adapter;
    let active = true;

    adapter
      .init()
      .then(() => {
        if (!active) {
          return;
        }
        const fen = adapter.startposFen();
        setStartFen(fen);
        setSnapshot(adapter.inspectPosition(fen, []));
        setReady(true);
      })
      .catch((err: unknown) => {
        if (!active) {
          return;
        }
        setInitError(err instanceof Error ? err.message : String(err));
      });

    return () => {
      active = false;
      adapter.dispose();
    };
  }, []);

  const lastMove = useMemo(() => {
    const last = uciMoves[uciMoves.length - 1];
    if (!last || last.length < 4) {
      return null;
    }
    const from = (last.charCodeAt(1) - 49) * 8 + (last.charCodeAt(0) - 97);
    const to = (last.charCodeAt(3) - 49) * 8 + (last.charCodeAt(2) - 97);
    if (from < 0 || from > 63 || to < 0 || to > 63) {
      return null;
    }
    return { from, to };
  }, [uciMoves]);

  const applyMove = (baseFen: string, baseMoves: string[], uci: string) => {
    const adapter = adapterRef.current;
    if (!adapter || !baseFen) {
      return;
    }
    const nextMoves = [...baseMoves, uci];
    try {
      const nextSnap = adapter.inspectPosition(baseFen, nextMoves);
      setUciMoves(nextMoves);
      setSnapshot(nextSnap);
      setSearchError(null);
    } catch (err: unknown) {
      setSearchError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleMove = (uci: string) => {
    const adapter = adapterRef.current;
    if (!adapter || !startFen) {
      return;
    }
    if (searching) {
      searchGenRef.current += 1;
      adapter.cancelSearch();
      setSearching(false);
    }
    applyMove(startFen, uciMoves, uci);
  };

  const handleNewGame = () => {
    const adapter = adapterRef.current;
    if (!adapter) {
      return;
    }
    searchGenRef.current += 1;
    adapter.cancelSearch();
    adapter.clearHash();
    const fen = adapter.startposFen();
    setStartFen(fen);
    setUciMoves([]);
    setSnapshot(adapter.inspectPosition(fen, []));
    setSearching(false);
    setSearchInfo(null);
    setSearchError(null);
  };

  const handleAskEngine = () => {
    const adapter = adapterRef.current;
    if (!adapter || !snapshot || snapshot.status.kind !== 'ongoing') {
      return;
    }
    const gen = ++searchGenRef.current;
    const reqFen = startFen;
    const reqMoves = [...uciMoves];
    setSearching(true);
    setSearchInfo(null);
    setSearchError(null);

    adapter
      .startSearch({
        startFen: reqFen,
        uciMoves: reqMoves,
        limits: { maxDepth: 5 },
        evalMode: 'nnue',
        onInfo: (info) => {
          if (searchGenRef.current === gen) {
            setSearchInfo(info);
          }
        },
      })
      .then((res) => {
        if (searchGenRef.current !== gen) {
          return;
        }
        setSearching(false);
        if (res?.bestMoveUci) {
          applyMove(reqFen, reqMoves, res.bestMoveUci);
        }
      })
      .catch((err: unknown) => {
        if (searchGenRef.current !== gen) {
          return;
        }
        setSearching(false);
        setSearchError(err instanceof Error ? err.message : String(err));
      });
  };

  const handleStopSearch = () => {
    searchGenRef.current += 1;
    adapterRef.current?.cancelSearch();
    setSearching(false);
  };

  const badge = snapshot ? statusBadge(snapshot.status) : null;

  return (
    <div className="min-h-dvh w-full" style={{ backgroundColor: 'var(--bg-app)', color: 'var(--text-primary)' }}>
      <header
        className="border-b px-4 py-3"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      >
        <div className="mx-auto flex max-w-[1160px] flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <span className="text-base font-bold tracking-wider">VANGUARD</span>
            <span
              className="rounded px-2 py-0.5 text-xs font-medium"
              style={{ backgroundColor: 'var(--bg-elevated)', color: 'var(--text-muted)' }}
            >
              Phase G2 Shell
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <label className="sr-only" htmlFor="board-theme-select">
              Board Theme
            </label>
            <select
              id="board-theme-select"
              value={themeId}
              onChange={(e) => setThemeId(e.target.value as BoardThemeId)}
              className="min-h-[44px] rounded border px-2.5 text-xs font-medium focus:outline-none sm:min-h-[36px]"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              {BOARD_THEME_LIST.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>

            <button
              type="button"
              onClick={() => setFlipped((f) => !f)}
              className="min-h-[44px] rounded border px-3 text-xs font-medium transition-colors sm:min-h-[36px]"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              Flip
            </button>

            <button
              type="button"
              onClick={handleNewGame}
              className="min-h-[44px] rounded px-3 text-xs font-semibold text-white transition-colors sm:min-h-[36px]"
              style={{ backgroundColor: 'var(--accent)' }}
            >
              New Game
            </button>
          </div>
        </div>
      </header>

      <main className="mx-auto grid max-w-[1160px] grid-cols-1 gap-4 p-4 lg:grid-cols-[minmax(0,640px)_360px] lg:justify-center lg:gap-6 lg:p-6">
        <section className="mx-auto w-full max-w-[640px]">
          {initError && (
            <div
              className="rounded border p-4 text-sm"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--status-mate)',
                color: 'var(--text-primary)',
              }}
            >
              Failed to initialize Vanguard WASM: {initError}
            </div>
          )}

          {!ready && !initError && (
            <div
              className="flex aspect-square w-full items-center justify-center rounded border text-sm"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-muted)',
              }}
            >
              Loading Vanguard engine...
            </div>
          )}

          {ready && snapshot && (
            <Board
              snapshot={snapshot}
              flipped={flipped}
              themeId={themeId}
              lastMove={lastMove}
              interactive={snapshot.status.kind === 'ongoing'}
              onMove={handleMove}
            />
          )}
        </section>

        <aside
          className="flex flex-col gap-4 rounded-md border p-4"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
        >
          {badge && (
            <div
              className="rounded px-3 py-2 text-sm font-semibold"
              style={{ backgroundColor: badge.color, color: badge.textColor }}
            >
              {badge.label}
            </div>
          )}

          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between text-xs" style={{ color: 'var(--text-muted)' }}>
              <span>Side to move</span>
              <span className="font-semibold" style={{ color: 'var(--text-primary)' }}>
                {snapshot?.sideToMove === 'b' ? 'Black' : 'White'}
              </span>
            </div>
            <div className="flex items-center justify-between text-xs" style={{ color: 'var(--text-muted)' }}>
              <span>Plies played</span>
              <span className="font-mono-tabular" style={{ color: 'var(--text-primary)' }}>
                {snapshot?.historySan.length ?? 0}
              </span>
            </div>
          </div>

          <div className="flex gap-2">
            <button
              type="button"
              disabled={!ready || searching || snapshot?.status.kind !== 'ongoing'}
              onClick={handleAskEngine}
              className="min-h-[44px] flex-1 rounded px-3 text-sm font-semibold text-white disabled:opacity-50"
              style={{ backgroundColor: 'var(--accent)' }}
            >
              {searching ? 'Searching...' : 'Ask Engine (d5)'}
            </button>
            {searching && (
              <button
                type="button"
                onClick={handleStopSearch}
                className="min-h-[44px] rounded border px-3 text-sm font-semibold"
                style={{
                  backgroundColor: 'var(--bg-elevated)',
                  borderColor: 'var(--border)',
                  color: 'var(--text-primary)',
                }}
              >
                Stop
              </button>
            )}
          </div>

          {searchInfo && (
            <div
              className="rounded border p-2.5 text-xs"
              style={{ backgroundColor: 'var(--bg-app)', borderColor: 'var(--border)' }}
            >
              <div className="font-mono-tabular flex justify-between" style={{ color: 'var(--text-primary)' }}>
                <span>d{searchInfo.depth}</span>
                <span>
                  {searchInfo.mateMoves !== null
                    ? `M${searchInfo.mateMoves}`
                    : `${(searchInfo.scoreCp / 100).toFixed(2)}`}
                </span>
                <span>{Math.round(searchInfo.nps / 1000)}k nps</span>
              </div>
              {searchInfo.pvSan.length > 0 && (
                <div className="font-mono-tabular mt-1 truncate" style={{ color: 'var(--text-muted)' }}>
                  {searchInfo.pvSan.join(' ')}
                </div>
              )}
            </div>
          )}

          {searchError && (
            <div className="text-xs" style={{ color: 'var(--status-mate)' }}>
              {searchError}
            </div>
          )}

          {snapshot && snapshot.historySan.length > 0 && (
            <div
              className="rounded border p-2.5 text-xs"
              style={{ backgroundColor: 'var(--bg-app)', borderColor: 'var(--border)' }}
            >
              <div className="mb-1 font-semibold" style={{ color: 'var(--text-muted)' }}>
                Moves
              </div>
              <div className="font-mono-tabular leading-relaxed" style={{ color: 'var(--text-primary)' }}>
                {snapshot.historySan.join(' ')}
              </div>
            </div>
          )}
        </aside>
      </main>
    </div>
  );
}
