import { useCallback, useEffect, useMemo, useReducer, useRef, useState } from 'react';
import { classifyMoveSfx, playSfx } from './audio/sfx';
import {
  createWasmEngineAdapter,
  type ColorCode,
  type EngineAdapter,
  type PositionSnapshot,
  type TbStatus,
} from './engine';
import { AnalysisPanel } from './components/AnalysisPanel';
import { Board } from './components/Board/Board';
import { BoardEditorModal } from './components/BoardEditorModal';
import { EngineMatchPanel } from './components/EngineMatchPanel';
import { EvalBar } from './components/EvalBar';
import { FenMoveIO } from './components/FenMoveIO';
import { GameSettingsPanel } from './components/GameSettingsPanel';
import { GameStatusBanner } from './components/GameStatusBanner';
import { MoveList } from './components/MoveList';
import { NewGameModal } from './components/NewGameModal';
import { PlayerBar } from './components/PlayerBar';
import { RulesModal } from './components/RulesModal';
import { useChessClock } from './hooks/useChessClock';
import { useEngineController } from './hooks/useEngineController';
import { useKeyboardShortcuts } from './hooks/useKeyboardShortcuts';
import { usePwaUpdate } from './hooks/usePwaUpdate';
import { PieceSetContext, usePieceSetLoader } from './theme/pieceSets/PieceSetContext';
import { computeMaterialDisplay } from './state/material';
import { formatPgnGame } from './state/pgn';
import {
  clearTbDirectoryHandle,
  collectTablebaseFilesFromHandle,
  loadTbDirectoryHandle,
  pickTablebaseDirectory,
  saveTbDirectoryHandle,
  supportsDirectoryPicker,
  type PermissionHandle,
} from './state/tbStorage';
import { computeTreeSan } from './state/treeSan';
import {
  getChildIndexPath,
  getMainlineMoves,
  getMainlineTip,
  getNodeAtDepth,
  getSiblings,
  hasBranches,
  serializeTree,
} from './state/variationTree';
import {
  computeUndoTargetPly,
  createInitialGameState,
  gameReducer,
  parseUciSquares,
  resolveSideChoice,
} from './state/gameReducer';
import {
  loadAndValidatePersistedGame,
  loadPersistedSettings,
  savePersistedGame,
  savePersistedSettings,
} from './state/persistence';
import type {
  ClockTimes,
  EffectiveOutcome,
  EngineConfig,
  EngineMatchConfig,
  GameMode,
  SideChoice,
  TimeControlConfig,
} from './state/gameTypes';

export interface AppProps {
  adapter?: EngineAdapter;
}

type MobileTab = 'moves' | 'controls' | 'fen';

function parseStartFenMeta(fen: string): { fullmove: number; side: ColorCode } {
  const parts = fen.trim().split(/\s+/);
  const side: ColorCode = parts[1] === 'b' ? 'b' : 'w';
  const parsed = Number.parseInt(parts[5] ?? '1', 10);
  const fullmove = Number.isFinite(parsed) && parsed > 0 ? parsed : 1;
  return { fullmove, side };
}

const MODE_TABS: Array<{ id: GameMode; label: string; shortLabel: string }> = [
  { id: 'play_ai', label: 'Play vs Vanguard', shortLabel: 'Play' },
  { id: 'pass_and_play', label: 'Pass & Play', shortLabel: '2P' },
  { id: 'analysis', label: 'Analysis', shortLabel: 'Analyze' },
  { id: 'ai_vs_ai', label: 'Engine vs Engine', shortLabel: 'EvE' },
];

export function App({ adapter: injectedAdapter }: AppProps = {}) {
  const adapterRef = useRef<EngineAdapter | null>(null);
  const hydratedRef = useRef(false);
  const [adapterReady, setAdapterReady] = useState(false);
  const [initError, setInitError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [recoveryNotice, setRecoveryNotice] = useState<string | null>(null);
  const [rulesOpen, setRulesOpen] = useState(false);
  const [newGameOpen, setNewGameOpen] = useState(false);
  const [boardEditorOpen, setBoardEditorOpen] = useState(false);
  const [aiStepTrigger, setAiStepTrigger] = useState(0);
  const [mobileTab, setMobileTab] = useState<MobileTab>('moves');
  const [premove, setPremove] = useState<{ from: number; to: number } | null>(null);
  const [hoveredPvRank, setHoveredPvRank] = useState<number | null>(null);
  const [tbStatus, setTbStatus] = useState<TbStatus | null>(null);
  const [tbSourceLabel, setTbSourceLabel] = useState<string | null>(null);
  const [tbLoading, setTbLoading] = useState(false);
  const [tbError, setTbError] = useState<string | null>(null);
  const [tbVersion, setTbVersion] = useState(0);
  const [savedTbHandle, setSavedTbHandle] = useState<PermissionHandle | null>(null);
  const [tbNeedsReconnect, setTbNeedsReconnect] = useState(false);
  const pwaUpdate = usePwaUpdate();

  const [state, dispatch] = useReducer(gameReducer, undefined, () =>
    createInitialGameState('', loadPersistedSettings()),
  );
  const pieceSetState = usePieceSetLoader(state.pieceSetId);

  const soundMutedRef = useRef(state.soundMuted);
  soundMutedRef.current = state.soundMuted;

  // Initialize EngineAdapter once (use injected adapter when provided for tests).
  useEffect(() => {
    const adapter = injectedAdapter ?? createWasmEngineAdapter();
    adapterRef.current = adapter;
    hydratedRef.current = false;
    setAdapterReady(false);
    setInitError(null);
    let active = true;

    adapter
      .init()
      .then(() => {
        if (!active) {
          return;
        }
        const { game, recoveredFromCorruption } = loadAndValidatePersistedGame(adapter);
        if (game) {
          dispatch({
            type: 'HYDRATE_GAME',
            mode: game.mode,
            startFen: game.startFen,
            moves: game.moves,
            viewPly: game.viewPly,
            tree: game.tree,
            lineTipId: game.lineTipId,
            humanColor: game.humanColor,
            flipped: game.flipped,
            terminationOverride: game.terminationOverride,
            clockTimes: game.clockTimes ?? null,
          });
        } else {
          const startFen = adapter.startposFen();
          dispatch({ type: 'INIT_STARTPOS', startFen });
        }
        if (recoveredFromCorruption) {
          setRecoveryNotice('Saved game could not be restored and was reset to start position.');
        } else {
          setRecoveryNotice(null);
        }
        hydratedRef.current = true;
        setAdapterReady(true);
        if (adapter.getTablebaseStatus) {
          setTbStatus(adapter.getTablebaseStatus());
        }
        // Best-effort restore of a previously granted Chromium tb/ folder handle.
        if (adapter.loadTablebaseFiles && supportsDirectoryPicker()) {
          void loadTbDirectoryHandle().then(async (handle) => {
            if (!active || !handle) {
              return;
            }
            setSavedTbHandle(handle);
            const perm = await handle.queryPermission?.({ mode: 'read' }).catch(() => 'prompt');
            if (!active) {
              return;
            }
            if (perm === 'granted') {
              setTbLoading(true);
              try {
                const files = await collectTablebaseFilesFromHandle(handle);
                if (active && files.length > 0) {
                  const status = await adapter.loadTablebaseFiles!(files);
                  if (active) {
                    setTbStatus(status);
                    setTbSourceLabel(handle.name || 'tb/');
                    setTbNeedsReconnect(false);
                    setTbVersion((v) => v + 1);
                  }
                }
              } catch {
                // Keep built-in 3-men fallback.
              } finally {
                if (active) {
                  setTbLoading(false);
                }
              }
            } else {
              setTbNeedsReconnect(true);
            }
          });
        }
      })
      .catch((err: unknown) => {
        if (!active) {
          return;
        }
        setInitError(err instanceof Error ? err.message : String(err));
      });

    return () => {
      active = false;
      if (!injectedAdapter) {
        adapter.dispose();
      } else {
        adapter.cancelSearch();
      }
    };
  }, [injectedAdapter]);

  // Compute full-timeline snapshot (for move history SAN & live termination detection).
  const liveSnapshot = useMemo<PositionSnapshot | null>(() => {
    const adapter = adapterRef.current;
    if (!adapterReady || !adapter || !state.startFen) {
      return null;
    }
    try {
      return adapter.inspectPosition(state.startFen, state.moves);
    } catch {
      return null;
    }
  }, [adapterReady, state.startFen, state.moves]);

  // Compute viewed-ply snapshot (reuses liveSnapshot when at the latest ply).
  const viewSnapshot = useMemo<PositionSnapshot | null>(() => {
    if (!liveSnapshot) {
      return null;
    }
    if (state.viewPly === state.moves.length) {
      return liveSnapshot;
    }
    const adapter = adapterRef.current;
    if (!adapter || !state.startFen) {
      return null;
    }
    try {
      return adapter.inspectPosition(state.startFen, state.moves.slice(0, state.viewPly));
    } catch {
      return null;
    }
  }, [liveSnapshot, state.startFen, state.moves, state.viewPly]);

  const liveOutcome: EffectiveOutcome = useMemo(() => {
    if (state.terminationOverride) {
      return state.terminationOverride;
    }
    if (liveSnapshot) {
      return liveSnapshot.status;
    }
    return { kind: 'ongoing' };
  }, [state.terminationOverride, liveSnapshot]);

  const displayedOutcome: EffectiveOutcome = useMemo(() => {
    if (state.viewPly === state.moves.length) {
      return liveOutcome;
    }
    return viewSnapshot?.status ?? { kind: 'ongoing' };
  }, [state.viewPly, state.moves.length, liveOutcome, viewSnapshot]);

  const startMeta = useMemo(() => parseStartFenMeta(state.startFen), [state.startFen]);
  const isLiveTerminal = liveOutcome.kind !== 'ongoing';
  const hasTimeControl = state.timeControl.baseMs > 0;
  const isTimed = state.mode !== 'analysis' && hasTimeControl;
  const gameStarted =
    state.mode === 'ai_vs_ai'
      ? state.moves.length > 0 || state.aiMatchRunning || aiStepTrigger > 0
      : state.moves.length > 0 ||
        (state.mode === 'play_ai' && startMeta.side !== state.humanColor);
  const [matchDelayActive, setMatchDelayActive] = useState(false);
  const clockRunning =
    adapterReady &&
    isTimed &&
    !isLiveTerminal &&
    gameStarted &&
    (state.mode !== 'ai_vs_ai' ||
      ((state.aiMatchRunning || aiStepTrigger > 0) && !matchDelayActive));

  const handleTimeout = useCallback((loser: ColorCode) => {
    adapterRef.current?.cancelSearch();
    playSfx('game_over', soundMutedRef.current);
    dispatch({ type: 'FLAG_TIMEOUT', loser });
  }, []);

  const clock = useChessClock({
    enabled: hasTimeControl,
    baseMs: state.timeControl.baseMs,
    incMs: state.timeControl.incMs,
    activeColor: liveSnapshot?.sideToMove ?? 'w',
    running: clockRunning,
    sessionId: state.gameSessionId,
    initialTimes: state.restoredClockTimes,
    timedOut: state.terminationOverride?.kind === 'timeout',
    onTimeout: handleTimeout,
  });
  const {
    commitMove: clockCommitMove,
    getRemainingTimes: getClockRemainingTimes,
    restoreTimes: restoreClockTimes,
  } = clock;

  // Per-ply clock history so Undo/fork after timeout restores valid non-zero times.
  const clockHistoryRef = useRef<ClockTimes[]>([]);
  const clockSessionRef = useRef<number>(-1);
  if (clockSessionRef.current !== state.gameSessionId) {
    clockSessionRef.current = state.gameSessionId;
    clockHistoryRef.current = [];
    if (hasTimeControl) {
      if (state.restoredClockTimes) {
        clockHistoryRef.current[state.moves.length] = { ...state.restoredClockTimes };
      } else {
        clockHistoryRef.current[0] = {
          wMs: state.timeControl.baseMs,
          bMs: state.timeControl.baseMs,
        };
      }
    }
  }

  const resolveRestoredClock = useCallback(
    (targetPly: number, wasTimeout: boolean): ClockTimes => {
      const saved = clockHistoryRef.current[targetPly];
      if (saved && saved.wMs > 0 && saved.bMs > 0) {
        return { ...saved };
      }
      const base = saved ? { ...saved } : getClockRemainingTimes();
      if (wasTimeout && state.timeControl.baseMs > 0) {
        const floor = Math.min(
          state.timeControl.baseMs,
          Math.max(10_000, state.timeControl.incMs),
        );
        return {
          wMs: base.wMs > 0 ? base.wMs : floor,
          bMs: base.bMs > 0 ? base.bMs : floor,
        };
      }
      return base;
    },
    [getClockRemainingTimes, state.timeControl.baseMs, state.timeControl.incMs],
  );

  // Persist user settings once hydration completes.
  useEffect(() => {
    if (!hydratedRef.current) {
      return;
    }
    savePersistedSettings({
      themeId: state.themeId,
      pieceSetId: state.pieceSetId,
      notation: state.notation,
      soundMuted: state.soundMuted,
      autoFlipPassAndPlay: state.autoFlipPassAndPlay,
      analysisMultiPv: state.analysisMultiPv,
      engineConfig: state.engineConfig,
      engineMatchConfig: state.engineMatchConfig,
      timeControl: state.timeControl,
      sideChoice: state.sideChoice,
    });
  }, [
    adapterReady,
    state.themeId,
    state.pieceSetId,
    state.notation,
    state.soundMuted,
    state.autoFlipPassAndPlay,
    state.analysisMultiPv,
    state.engineConfig,
    state.engineMatchConfig,
    state.timeControl,
    state.sideChoice,
  ]);

  const persistedTreeData = useMemo(() => {
    if (state.mode !== 'analysis' || !hasBranches(state.tree)) {
      return undefined;
    }
    return {
      tree: serializeTree(state.tree),
      lineTipPath: getChildIndexPath(state.tree, state.lineTipId),
    };
  }, [state.mode, state.tree, state.lineTipId]);

  // Persist active game state (never before hydration finishes to avoid erasing saved games).
  useEffect(() => {
    if (!hydratedRef.current || !adapterReady || !state.startFen) {
      return;
    }
    savePersistedGame({
      mode: state.mode,
      startFen: state.startFen,
      moves: state.moves,
      viewPly: state.viewPly,
      ...(persistedTreeData ?? {}),
      humanColor: state.humanColor,
      flipped: state.flipped,
      terminationOverride: state.terminationOverride,
      clockTimes: hasTimeControl ? getClockRemainingTimes() : undefined,
    });
  }, [
    adapterReady,
    state.gameSessionId,
    state.mode,
    state.startFen,
    state.moves,
    state.viewPly,
    persistedTreeData,
    state.humanColor,
    state.flipped,
    state.terminationOverride,
    hasTimeControl,
    getClockRemainingTimes,
  ]);

  // Flush latest clock remaining times when hiding or closing the page.
  const latestPersistRef = useRef({
    adapterReady,
    mode: state.mode,
    startFen: state.startFen,
    moves: state.moves,
    viewPly: state.viewPly,
    persistedTreeData,
    humanColor: state.humanColor,
    flipped: state.flipped,
    terminationOverride: state.terminationOverride,
    hasTimeControl,
    getRemainingTimes: getClockRemainingTimes,
  });
  latestPersistRef.current = {
    adapterReady,
    mode: state.mode,
    startFen: state.startFen,
    moves: state.moves,
    viewPly: state.viewPly,
    persistedTreeData,
    humanColor: state.humanColor,
    flipped: state.flipped,
    terminationOverride: state.terminationOverride,
    hasTimeControl,
    getRemainingTimes: getClockRemainingTimes,
  };

  useEffect(() => {
    const flush = () => {
      const snap = latestPersistRef.current;
      if (!hydratedRef.current || !snap.adapterReady || !snap.startFen) {
        return;
      }
      savePersistedGame({
        mode: snap.mode,
        startFen: snap.startFen,
        moves: snap.moves,
        viewPly: snap.viewPly,
        ...(snap.persistedTreeData ?? {}),
        humanColor: snap.humanColor,
        flipped: snap.flipped,
        terminationOverride: snap.terminationOverride,
        clockTimes: snap.hasTimeControl ? snap.getRemainingTimes() : undefined,
      });
    };
    const handleVisibility = () => {
      if (document.visibilityState === 'hidden') {
        flush();
      }
    };
    window.addEventListener('pagehide', flush);
    document.addEventListener('visibilitychange', handleVisibility);
    return () => {
      window.removeEventListener('pagehide', flush);
      document.removeEventListener('visibilitychange', handleVisibility);
    };
  }, []);

  const activeAdapter = adapterReady ? adapterRef.current : null;
  const cancelSearchRef = useRef<() => void>(() => {});

  const handleEngineMove = useCallback(
    (uci: string) => {
      const adapter = adapterRef.current;
      if (!adapter || !state.startFen || state.terminationOverride) {
        return;
      }
      const mover = liveSnapshot?.sideToMove ?? 'w';
      const nextMoves = [...state.moves, uci];
      try {
        // Validate via vanguard-wasm before mutating timeline.
        const nextSnap = adapter.inspectPosition(state.startFen, nextMoves);
        if (isTimed) {
          const { times, timedOut } = clockCommitMove(mover);
          if (timedOut) {
            return;
          }
          clockHistoryRef.current[nextMoves.length] = { ...times };
        }
        playSfx(classifyMoveSfx(liveSnapshot, nextSnap, uci), soundMutedRef.current);
        dispatch({ type: 'APPEND_ENGINE_MOVE', uci });
        setActionError(null);
      } catch (err: unknown) {
        setActionError(err instanceof Error ? err.message : String(err));
      }
    },
    [state.startFen, state.moves, state.terminationOverride, liveSnapshot, isTimed, clockCommitMove],
  );

  const handleAiStepComplete = useCallback(() => {
    setAiStepTrigger(0);
  }, []);

  const engine = useEngineController({
    adapter: activeAdapter,
    ready: adapterReady,
    sessionId: state.gameSessionId,
    mode: state.mode,
    startFen: state.startFen,
    moves: state.moves,
    viewPly: state.viewPly,
    snapshot: viewSnapshot,
    liveSnapshot,
    humanColor: state.humanColor,
    engineConfig: state.engineConfig,
    engineMatchConfig: state.engineMatchConfig,
    timeControl: state.timeControl,
    analysisMultiPv: state.analysisMultiPv,
    analysisRunning: state.analysisRunning,
    aiMatchRunning: state.aiMatchRunning,
    aiStepTrigger,
    isTerminal: isLiveTerminal,
    tbVersion,
    getClockTimes: getClockRemainingTimes,
    onEngineMove: handleEngineMove,
    onAiStepComplete: handleAiStepComplete,
  });
  cancelSearchRef.current = engine.cancelNow;

  useEffect(() => {
    setMatchDelayActive(engine.matchDelayPending);
  }, [engine.matchDelayPending]);

  const handleSelectTablebaseFiles = useCallback(async (files: File[], label?: string) => {
    const adapter = adapterRef.current;
    if (!adapter?.loadTablebaseFiles) {
      return;
    }
    setTbLoading(true);
    setTbError(null);
    try {
      const status = await adapter.loadTablebaseFiles(files);
      setTbStatus(status);
      setTbSourceLabel(status.loaded ? (label ?? 'tb/') : null);
      setTbNeedsReconnect(false);
      setTbVersion((v) => v + 1);
      if (!status.loaded) {
        setTbError('No valid .vtbw/.vtbd/.vtbm tablebase files found.');
      }
    } catch (err) {
      setTbError(err instanceof Error ? err.message : String(err));
    } finally {
      setTbLoading(false);
    }
  }, []);

  const handlePickTablebaseFolder = useCallback(async () => {
    if (!supportsDirectoryPicker()) {
      return;
    }
    try {
      const handle = await pickTablebaseDirectory();
      if (!handle) {
        return;
      }
      setSavedTbHandle(handle);
      await saveTbDirectoryHandle(handle);
      const files = await collectTablebaseFilesFromHandle(handle);
      await handleSelectTablebaseFiles(files, handle.name || 'tb/');
    } catch (err) {
      // Ignore user cancelling the folder picker.
      if (err instanceof DOMException && err.name === 'AbortError') {
        return;
      }
      setTbError(err instanceof Error ? err.message : String(err));
    }
  }, [handleSelectTablebaseFiles]);

  const handleReconnectTablebases = useCallback(async () => {
    if (!savedTbHandle) {
      return;
    }
    try {
      const perm = await savedTbHandle.requestPermission?.({ mode: 'read' });
      if (perm !== 'granted') {
        return;
      }
      const files = await collectTablebaseFilesFromHandle(savedTbHandle);
      await handleSelectTablebaseFiles(files, savedTbHandle.name || 'tb/');
    } catch (err) {
      setTbError(err instanceof Error ? err.message : String(err));
    }
  }, [savedTbHandle, handleSelectTablebaseFiles]);

  const handleResetTablebases = useCallback(async () => {
    const adapter = adapterRef.current;
    await clearTbDirectoryHandle();
    setSavedTbHandle(null);
    setTbNeedsReconnect(false);
    setTbSourceLabel(null);
    setTbError(null);
    if (adapter?.resetTablebasesToBuiltin) {
      setTbLoading(true);
      try {
        const status = await adapter.resetTablebasesToBuiltin();
        setTbStatus(status);
        setTbVersion((v) => v + 1);
      } finally {
        setTbLoading(false);
      }
    }
  }, []);

  // Auto-pause Engine vs Engine when the game reaches a terminal state.
  useEffect(() => {
    if (state.mode === 'ai_vs_ai' && isLiveTerminal) {
      setAiStepTrigger(0);
      if (state.aiMatchRunning) {
        dispatch({ type: 'SET_AI_MATCH_RUNNING', running: false });
      }
    }
  }, [state.mode, isLiveTerminal, state.aiMatchRunning]);

  useEffect(() => {
    setHoveredPvRank(null);
  }, [
    state.gameSessionId,
    state.mode,
    state.startFen,
    state.viewPly,
    state.moves.length,
    state.analysisMultiPv,
    state.engineConfig.evalMode,
  ]);

  const handleHumanMove = useCallback(
    (uci: string) => {
      const adapter = adapterRef.current;
      if (!adapter || !state.startFen || !viewSnapshot) {
        return;
      }
      cancelSearchRef.current();
      const baseMoves = state.moves.slice(0, state.viewPly);
      const nextMoves = [...baseMoves, uci];
      try {
        const nextSnap = adapter.inspectPosition(state.startFen, nextMoves);
        const isFork = state.viewPly < state.moves.length;
        const wasTimeout = state.terminationOverride?.kind === 'timeout';
        if (isTimed && (isFork || wasTimeout || !isLiveTerminal)) {
          if (isFork || wasTimeout) {
            const restored = resolveRestoredClock(state.viewPly, wasTimeout);
            restoreClockTimes(restored);
            clockHistoryRef.current = clockHistoryRef.current.slice(0, state.viewPly + 1);
            clockHistoryRef.current[state.viewPly] = { ...restored };
          }
          const { times, timedOut } = clockCommitMove(viewSnapshot.sideToMove);
          if (timedOut) {
            return;
          }
          clockHistoryRef.current[nextMoves.length] = { ...times };
        }
        playSfx(classifyMoveSfx(viewSnapshot, nextSnap, uci), soundMutedRef.current);
        dispatch({ type: 'PLAY_MOVE', uci });
        setActionError(null);
      } catch (err: unknown) {
        setActionError(err instanceof Error ? err.message : String(err));
      }
    },
    [
      state.startFen,
      state.moves,
      state.viewPly,
      state.terminationOverride,
      viewSnapshot,
      isTimed,
      isLiveTerminal,
      resolveRestoredClock,
      restoreClockTimes,
      clockCommitMove,
    ],
  );

  const treeBranched = useMemo(() => hasBranches(state.tree), [state.tree]);
  const cursorId = useMemo(
    () => getNodeAtDepth(state.tree, state.lineTipId, state.viewPly),
    [state.tree, state.lineTipId, state.viewPly],
  );
  const cursorHasSiblings = useMemo(
    () => getSiblings(state.tree, cursorId).length > 1,
    [state.tree, cursorId],
  );
  const sanCacheRef = useRef<{
    sessionId: number;
    startFen: string;
    map: ReadonlyMap<number, string>;
  } | null>(null);
  const sanById = useMemo(() => {
    const adapter = adapterRef.current;
    if (!adapterReady || !adapter || !state.startFen || !treeBranched) {
      sanCacheRef.current = null;
      return undefined;
    }
    const cache = sanCacheRef.current;
    const priorSanById =
      cache && cache.sessionId === state.gameSessionId && cache.startFen === state.startFen
        ? cache.map
        : undefined;
    const computed = computeTreeSan(adapter, state.startFen, state.tree, {
      priorSanById,
      seedLine: liveSnapshot
        ? { tipId: state.lineTipId, historySan: liveSnapshot.historySan }
        : undefined,
    });
    sanCacheRef.current = {
      sessionId: state.gameSessionId,
      startFen: state.startFen,
      map: computed,
    };
    return computed;
  }, [adapterReady, state.gameSessionId, state.startFen, state.tree, state.lineTipId, treeBranched, liveSnapshot]);

  const handleJumpToPly = useCallback(
    (ply: number) => {
      if (state.mode === 'analysis') {
        cancelSearchRef.current();
      }
      dispatch({ type: 'JUMP_TO_PLY', ply });
    },
    [state.mode],
  );

  const handleJumpToNode = useCallback(
    (nodeId: number) => {
      if (state.mode === 'analysis') {
        cancelSearchRef.current();
      }
      dispatch({ type: 'JUMP_TO_NODE', nodeId });
    },
    [state.mode],
  );

  const handleSelectSibling = useCallback(
    (delta: -1 | 1) => {
      if (state.mode === 'analysis') {
        cancelSearchRef.current();
      }
      dispatch({ type: 'SELECT_SIBLING', delta });
    },
    [state.mode],
  );

  const handlePromoteVariation = useCallback((nodeId: number) => {
    dispatch({ type: 'PROMOTE_VARIATION', nodeId });
  }, []);

  const handleDeleteVariation = useCallback((nodeId: number) => {
    cancelSearchRef.current();
    dispatch({ type: 'DELETE_VARIATION', nodeId });
  }, []);

  const handleStepPly = useCallback(
    (delta: -1 | 1) => {
      if (state.mode === 'analysis') {
        cancelSearchRef.current();
      }
      dispatch({ type: 'STEP_PLY', delta });
    },
    [state.mode],
  );

  const handleJumpStart = useCallback(() => {
    if (state.mode === 'analysis') {
      cancelSearchRef.current();
    }
    dispatch({ type: 'JUMP_START' });
  }, [state.mode]);

  const handleJumpEnd = useCallback(() => {
    if (state.mode === 'analysis') {
      cancelSearchRef.current();
    }
    dispatch({ type: 'JUMP_END' });
  }, [state.mode]);

  const handleUndo = useCallback(() => {
    cancelSearchRef.current();
    setAiStepTrigger(0);
    if (hasTimeControl && state.viewPly > 0 && state.moves.length > 0) {
      const targetPly = computeUndoTargetPly(state);
      const wasTimeout = state.terminationOverride?.kind === 'timeout';
      const restored = resolveRestoredClock(targetPly, wasTimeout);
      clockHistoryRef.current = clockHistoryRef.current.slice(0, targetPly + 1);
      clockHistoryRef.current[targetPly] = { ...restored };
      restoreClockTimes(restored);
    }
    setPremove(null);
    dispatch({ type: 'UNDO' });
    setActionError(null);
  }, [hasTimeControl, state, resolveRestoredClock, restoreClockTimes]);

  const handleResign = useCallback(() => {
    if (isLiveTerminal || !liveSnapshot || state.mode === 'analysis' || state.mode === 'ai_vs_ai') {
      return;
    }
    cancelSearchRef.current();
    setPremove(null);
    const loser =
      state.mode === 'play_ai' ? state.humanColor : liveSnapshot.sideToMove;
    playSfx('game_over', soundMutedRef.current);
    dispatch({ type: 'RESIGN', loser });
  }, [isLiveTerminal, liveSnapshot, state.mode, state.humanColor]);

  const handleStartNewGame = useCallback(
    (config: {
      mode: GameMode;
      sideChoice: SideChoice;
      timeControl: TimeControlConfig;
      engineConfig: EngineConfig;
      engineMatchConfig: EngineMatchConfig;
    }) => {
      const adapter = adapterRef.current;
      cancelSearchRef.current();
      setAiStepTrigger(0);
      setPremove(null);
      adapter?.clearHash();
      const resolvedHumanColor = resolveSideChoice(config.sideChoice);
      const startFen = adapter ? adapter.startposFen() : state.startFen;
      dispatch({
        type: 'NEW_GAME',
        mode: config.mode,
        sideChoice: config.sideChoice,
        resolvedHumanColor,
        timeControl: config.timeControl,
        engineConfig: config.engineConfig,
        engineMatchConfig: config.engineMatchConfig,
        startFen,
      });
      setActionError(null);
    },
    [state.startFen],
  );

  const handleQuickNewGame = useCallback(() => {
    setNewGameOpen(true);
  }, []);

  const handleLoadPosition = useCallback(
    (newStartFen: string, uciMoves: string[]) => {
      cancelSearchRef.current();
      setAiStepTrigger(0);
      setPremove(null);
      adapterRef.current?.clearHash();
      dispatch({ type: 'LOAD_POSITION', startFen: newStartFen, uciMoves });
      setActionError(null);
    },
    [],
  );

  const handleApplyEditorPosition = useCallback(
    (fen: string, targetMode: GameMode) => {
      cancelSearchRef.current();
      setAiStepTrigger(0);
      setPremove(null);
      adapterRef.current?.clearHash();
      dispatch({ type: 'LOAD_POSITION', startFen: fen, uciMoves: [], mode: targetMode });
      setActionError(null);
    },
    [],
  );

  const handleSetMode = useCallback((nextMode: GameMode) => {
    cancelSearchRef.current();
    setAiStepTrigger(0);
    setPremove(null);
    dispatch({ type: 'SET_MODE', mode: nextMode });
    setActionError(null);
  }, []);

  const handleToggleAiMatch = useCallback(() => {
    setAiStepTrigger(0);
    dispatch({ type: 'TOGGLE_AI_MATCH' });
  }, []);

  const closeActiveModal = useCallback(() => {
    setRulesOpen(false);
    setNewGameOpen(false);
    setBoardEditorOpen(false);
  }, []);

  useKeyboardShortcuts({
    mode: state.mode,
    modalOpen: rulesOpen || newGameOpen || boardEditorOpen,
    canToggleAnalysis:
      state.mode === 'analysis'
        ? viewSnapshot?.status.kind === 'ongoing'
        : displayedOutcome.kind === 'ongoing',
    canToggleAiMatch: !isLiveTerminal,
    canSelectSibling: cursorHasSiblings,
    onStepBack: useCallback(() => handleStepPly(-1), [handleStepPly]),
    onStepForward: useCallback(() => handleStepPly(1), [handleStepPly]),
    onJumpStart: handleJumpStart,
    onJumpEnd: handleJumpEnd,
    onSelectSibling: handleSelectSibling,
    onFlip: useCallback(() => dispatch({ type: 'FLIP_BOARD' }), []),
    onToggleAnalysis: useCallback(() => dispatch({ type: 'TOGGLE_ANALYSIS' }), []),
    onToggleAiMatch: handleToggleAiMatch,
    onCloseModal: closeActiveModal,
  });

  const lastMove = useMemo(
    () => parseUciSquares(state.viewPly > 0 ? state.moves[state.viewPly - 1] : undefined),
    [state.moves, state.viewPly],
  );

  const isAnalysisMode = state.mode === 'analysis';
  const isAiVsAiMode = state.mode === 'ai_vs_ai';
  const showEvalBar = isAnalysisMode || isAiVsAiMode;
  const boardInteractive = useMemo(() => {
    if (!adapterReady || !viewSnapshot || viewSnapshot.status.kind !== 'ongoing') {
      return false;
    }
    if (state.viewPly === state.moves.length && state.terminationOverride !== null) {
      return false;
    }
    if (state.mode === 'ai_vs_ai') {
      return false;
    }
    if (state.mode === 'play_ai') {
      return viewSnapshot.sideToMove === state.humanColor;
    }
    return true;
  }, [adapterReady, viewSnapshot, state.viewPly, state.moves.length, state.terminationOverride, state.mode, state.humanColor]);

  const premoveColor: ColorCode | null =
    adapterReady &&
    state.mode === 'play_ai' &&
    !isLiveTerminal &&
    state.viewPly === state.moves.length &&
    viewSnapshot?.status.kind === 'ongoing' &&
    viewSnapshot.sideToMove !== state.humanColor
      ? state.humanColor
      : null;

  // Validate and execute (or clear) queued premoves exclusively via vanguard-wasm legalMoves.
  useEffect(() => {
    if (!premove) {
      return;
    }
    if (
      state.mode !== 'play_ai' ||
      isLiveTerminal ||
      !liveSnapshot ||
      state.viewPly !== state.moves.length
    ) {
      setPremove(null);
      return;
    }
    if (liveSnapshot.sideToMove === state.humanColor) {
      const matched = liveSnapshot.legalMoves.find(
        (m) => m.from === premove.from && m.to === premove.to,
      );
      setPremove(null);
      if (matched) {
        handleHumanMove(matched.uci);
      }
    }
  }, [
    premove,
    state.mode,
    state.viewPly,
    state.moves.length,
    state.humanColor,
    isLiveTerminal,
    liveSnapshot,
    handleHumanMove,
  ]);

  const material = useMemo(
    () => computeMaterialDisplay(viewSnapshot?.board ?? []),
    [viewSnapshot],
  );

  const topColor: ColorCode = state.flipped ? 'w' : 'b';
  const bottomColor: ColorCode = state.flipped ? 'b' : 'w';

  const labelForColor = (color: ColorCode): string => {
    const colorName = color === 'w' ? 'White' : 'Black';
    if (state.mode === 'play_ai') {
      if (color === state.humanColor) {
        return `You (${colorName})`;
      }
      return `Vanguard (${state.engineConfig.evalMode.toUpperCase()})`;
    }
    if (state.mode === 'ai_vs_ai') {
      const cfg = color === 'w' ? state.engineMatchConfig.white : state.engineMatchConfig.black;
      const strength = cfg.strength.charAt(0).toUpperCase() + cfg.strength.slice(1);
      return `Vanguard ${colorName} (${cfg.evalMode.toUpperCase()} · ${strength})`;
    }
    return colorName;
  };

  const pgnText = useMemo(() => {
    if (!adapterReady || !state.startFen) {
      return '';
    }
    const nameFor = (color: ColorCode): string => {
      if (state.mode === 'play_ai') {
        return color === state.humanColor
          ? 'You'
          : `Vanguard (${state.engineConfig.evalMode.toUpperCase()})`;
      }
      if (state.mode === 'ai_vs_ai') {
        const cfg = color === 'w' ? state.engineMatchConfig.white : state.engineMatchConfig.black;
        const strength = cfg.strength.charAt(0).toUpperCase() + cfg.strength.slice(1);
        return `Vanguard (${cfg.evalMode.toUpperCase()} ${strength})`;
      }
      return color === 'w' ? 'White' : 'Black';
    };
    let pgnOutcome: EffectiveOutcome = liveOutcome;
    if (treeBranched && state.lineTipId !== getMainlineTip(state.tree)) {
      const adapter = adapterRef.current;
      if (adapter) {
        try {
          pgnOutcome = adapter.inspectPosition(
            state.startFen,
            getMainlineMoves(state.tree),
          ).status;
        } catch {
          pgnOutcome = { kind: 'ongoing' };
        }
      } else {
        pgnOutcome = { kind: 'ongoing' };
      }
    }
    return formatPgnGame({
      startFen: state.startFen,
      movesSan: liveSnapshot?.historySan ?? [],
      outcome: pgnOutcome,
      mode: state.mode,
      whiteName: nameFor('w'),
      blackName: nameFor('b'),
      timeControl: state.timeControl,
      tree: treeBranched ? state.tree : undefined,
      sanById,
    });
  }, [
    adapterReady,
    state.startFen,
    state.mode,
    state.humanColor,
    state.engineConfig.evalMode,
    state.engineMatchConfig,
    state.timeControl,
    state.tree,
    state.lineTipId,
    treeBranched,
    sanById,
    liveSnapshot?.historySan,
    liveOutcome,
  ]);

  const clockMsFor = (color: ColorCode): number | null => {
    if (!isTimed) {
      return null;
    }
    return color === 'w' ? clock.times.wMs : clock.times.bMs;
  };

  const activeTurnColor = viewSnapshot?.sideToMove ?? 'w';
  const canUndo = state.viewPly > 0 && state.moves.length > 0;
  const canResign =
    state.mode !== 'analysis' && state.mode !== 'ai_vs_ai' && !isLiveTerminal && adapterReady;

  const evalBarTerminal =
    displayedOutcome.kind === 'checkmate' ||
    displayedOutcome.kind === 'stalemate_loss' ||
    displayedOutcome.kind === 'draw'
      ? displayedOutcome
      : undefined;

  return (
    <PieceSetContext.Provider value={pieceSetState}>
      <div
        className="min-h-dvh w-full overflow-x-hidden"
        style={{ backgroundColor: 'var(--bg-app)', color: 'var(--text-primary)' }}
      >
      <header
        className="border-b px-2 py-1.5 sm:px-4 sm:py-2"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      >
        <div className="mx-auto flex max-w-[1160px] items-center justify-between gap-1.5 sm:gap-3">
          <div className="flex min-w-0 items-center gap-2 sm:gap-3">
            <div className="flex shrink-0 items-center gap-1.5">
              <svg
                viewBox="0 0 16 16"
                className="h-4 w-4 shrink-0 rounded-[2px] border sm:h-5 sm:w-5"
                style={{ borderColor: 'var(--border)' }}
                aria-hidden="true"
              >
                <rect x="0" y="0" width="8" height="8" fill="#ece9e4" />
                <rect x="8" y="0" width="8" height="8" fill="#4f8f5b" />
                <rect x="0" y="8" width="8" height="8" fill="#4f8f5b" />
                <rect x="8" y="8" width="8" height="8" fill="#ece9e4" />
              </svg>
              <span className="hidden text-sm font-bold tracking-widest sm:inline sm:text-base">
                VANGUARD
              </span>
            </div>
            <nav
              className="flex overflow-hidden rounded border"
              style={{ borderColor: 'var(--border)' }}
              aria-label="Game mode"
            >
              {MODE_TABS.map((tab) => {
                const active = state.mode === tab.id;
                return (
                  <button
                    key={tab.id}
                    type="button"
                    aria-label={tab.label}
                    aria-pressed={active}
                    onClick={() => handleSetMode(tab.id)}
                    className="min-h-[44px] px-2.5 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] lg:min-h-[34px] lg:px-3"
                    style={{
                      backgroundColor: active ? 'var(--accent)' : 'var(--bg-elevated)',
                      color: active ? '#ffffff' : 'var(--text-muted)',
                    }}
                  >
                    <span className="hidden sm:inline">{tab.label}</span>
                    <span className="sm:hidden">{tab.shortLabel}</span>
                  </button>
                );
              })}
            </nav>
          </div>

          <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
            <button
              type="button"
              aria-label={state.soundMuted ? 'Unmute sound' : 'Mute sound'}
              aria-pressed={state.soundMuted}
              title={state.soundMuted ? 'Sound muted' : 'Sound on'}
              onClick={() => dispatch({ type: 'TOGGLE_SOUND' })}
              className="flex min-h-[44px] min-w-[44px] items-center justify-center rounded border transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px] lg:min-w-[34px]"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor: 'var(--border)',
                color: state.soundMuted ? 'var(--text-muted)' : 'var(--text-primary)',
              }}
            >
              {state.soundMuted ? (
                <svg viewBox="0 0 24 24" className="h-4 w-4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                  <path d="M11 5L6 9H2v6h4l5 4V5z" />
                  <line x1="23" y1="9" x2="17" y2="15" />
                  <line x1="17" y1="9" x2="23" y2="15" />
                </svg>
              ) : (
                <svg viewBox="0 0 24 24" className="h-4 w-4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                  <path d="M11 5L6 9H2v6h4l5 4V5z" />
                  <path d="M15.54 8.46a5 5 0 0 1 0 7.07" />
                  <path d="M19.07 4.93a10 10 0 0 1 0 14.14" />
                </svg>
              )}
            </button>
            <button
              type="button"
              aria-label="Rules"
              onClick={() => setRulesOpen(true)}
              className="flex min-h-[44px] min-w-[44px] items-center justify-center rounded border px-2 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] sm:px-3 lg:min-h-[34px] lg:min-w-0"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              <svg viewBox="0 0 24 24" className="h-4 w-4 sm:hidden" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <circle cx="12" cy="12" r="10" />
                <path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3" />
                <line x1="12" y1="17" x2="12.01" y2="17" />
              </svg>
              <span className="hidden sm:inline">Rules</span>
            </button>
            <button
              type="button"
              aria-label="New Game"
              onClick={handleQuickNewGame}
              className="flex min-h-[44px] min-w-[44px] items-center justify-center rounded px-2 text-xs font-semibold text-white transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] sm:px-3 lg:min-h-[34px] lg:min-w-0"
              style={{ backgroundColor: 'var(--accent)' }}
            >
              <svg viewBox="0 0 24 24" className="h-4 w-4 sm:hidden" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <line x1="12" y1="5" x2="12" y2="19" />
                <line x1="5" y1="12" x2="19" y2="12" />
              </svg>
              <span className="hidden sm:inline">New Game</span>
            </button>
          </div>
        </div>
      </header>

      <main className="safe-pb mx-auto grid max-w-[1160px] grid-cols-1 gap-2.5 px-0 pt-2 sm:gap-3 sm:p-4 lg:grid-cols-[minmax(0,680px)_360px] lg:justify-center lg:gap-6 lg:p-5">
        {/* Left Column: EvalBar (Analysis / Engine vs Engine) + PlayerBars + Square Board */}
        <section className="mx-auto flex w-full max-w-[680px] flex-col gap-1.5 sm:gap-2">
          {showEvalBar && (
            <div className="px-2.5 sm:hidden">
              <EvalBar
                scoreCp={engine.whiteScoreCp}
                mateMoves={engine.whiteMateMoves}
                flipped={state.flipped}
                terminalStatus={evalBarTerminal}
                orientation="horizontal"
              />
            </div>
          )}

          <div
            className={`mx-auto flex w-full flex-col gap-1.5 sm:gap-2 ${
              showEvalBar
                ? 'sm:max-w-[676px] lg:max-w-[calc(min(70dvh,640px)+36px)]'
                : 'sm:max-w-[640px] lg:max-w-[min(70dvh,640px)]'
            }`}
          >
            <div className={`px-2.5 sm:px-0 ${showEvalBar ? 'sm:pl-9' : ''}`}>
              <PlayerBar
                label={labelForColor(topColor)}
                color={topColor}
                isActiveTurn={
                  displayedOutcome.kind === 'ongoing' && activeTurnColor === topColor
                }
                thinking={
                  engine.engineThinking &&
                  ((state.mode === 'play_ai' && topColor !== state.humanColor) ||
                    (state.mode === 'ai_vs_ai' && liveSnapshot?.sideToMove === topColor))
                }
                clockMs={clockMsFor(topColor)}
                lowTime={isTimed && !isLiveTerminal && (clockMsFor(topColor) ?? Infinity) < 10_000}
                capturedPieces={material[topColor].captured}
                materialAdvantage={material[topColor].advantage}
              />
            </div>

            <div className="flex w-full items-stretch gap-2">
              {showEvalBar && (
                <div className="hidden sm:flex">
                  <EvalBar
                    scoreCp={engine.whiteScoreCp}
                    mateMoves={engine.whiteMateMoves}
                    flipped={state.flipped}
                    terminalStatus={evalBarTerminal}
                    orientation="vertical"
                  />
                </div>
              )}

              <div className="min-w-0 flex-1">
                {initError && (
                  <div
                    className="mx-2.5 rounded border p-4 text-sm sm:mx-0"
                    style={{
                      backgroundColor: 'var(--bg-surface)',
                      borderColor: 'var(--status-mate)',
                      color: 'var(--text-primary)',
                    }}
                  >
                    Failed to initialize Vanguard WASM: {initError}
                  </div>
                )}

                {!adapterReady && !initError && (
                  <div
                    className="flex aspect-square w-full items-center justify-center border-y text-sm sm:rounded sm:border"
                    style={{
                      backgroundColor: 'var(--bg-surface)',
                      borderColor: 'var(--border)',
                      color: 'var(--text-muted)',
                    }}
                  >
                    Loading Vanguard engine...
                  </div>
                )}

                {adapterReady && viewSnapshot && (
                  <Board
                    snapshot={viewSnapshot}
                    flipped={state.flipped}
                    themeId={state.themeId}
                    lastMove={lastMove}
                    bestMoveArrow={isAnalysisMode ? engine.bestMoveArrow : null}
                    analysisArrows={isAnalysisMode ? engine.analysisArrows : undefined}
                    highlightedArrowRank={isAnalysisMode ? hoveredPvRank : null}
                    interactive={boardInteractive}
                    premoveColor={premoveColor}
                    premove={premove}
                    onSetPremove={setPremove}
                    onMove={handleHumanMove}
                  />
                )}
              </div>
            </div>

            <div className={`px-2.5 sm:px-0 ${showEvalBar ? 'sm:pl-9' : ''}`}>
              <PlayerBar
                label={labelForColor(bottomColor)}
                color={bottomColor}
                isActiveTurn={
                  displayedOutcome.kind === 'ongoing' && activeTurnColor === bottomColor
                }
                thinking={
                  engine.engineThinking &&
                  ((state.mode === 'play_ai' && bottomColor !== state.humanColor) ||
                    (state.mode === 'ai_vs_ai' && liveSnapshot?.sideToMove === bottomColor))
                }
                clockMs={clockMsFor(bottomColor)}
                lowTime={isTimed && !isLiveTerminal && (clockMsFor(bottomColor) ?? Infinity) < 10_000}
                capturedPieces={material[bottomColor].captured}
                materialAdvantage={material[bottomColor].advantage}
              />
            </div>
          </div>

          {/* Mobile thumb-friendly quick transport bar */}
          <div className="grid grid-cols-6 gap-1 px-2.5 sm:px-0 lg:hidden">
            <button
              type="button"
              disabled={state.viewPly <= 0}
              onClick={handleJumpStart}
              aria-label="First move"
              className="min-h-[44px] rounded border text-sm font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-35"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              |&lt;
            </button>
            <button
              type="button"
              disabled={state.viewPly <= 0}
              onClick={() => handleStepPly(-1)}
              aria-label="Back one move"
              className="min-h-[44px] rounded border text-sm font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-35"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              &lt;
            </button>
            <button
              type="button"
              disabled={state.viewPly >= state.moves.length}
              onClick={() => handleStepPly(1)}
              aria-label="Forward one move"
              className="min-h-[44px] rounded border text-sm font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-35"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              &gt;
            </button>
            <button
              type="button"
              disabled={state.viewPly >= state.moves.length}
              onClick={handleJumpEnd}
              aria-label="Latest move"
              className="min-h-[44px] rounded border text-sm font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-35"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              &gt;|
            </button>
            <button
              type="button"
              disabled={!canUndo}
              onClick={handleUndo}
              className="min-h-[44px] rounded border text-xs font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-35"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              Undo
            </button>
            <button
              type="button"
              onClick={() => dispatch({ type: 'FLIP_BOARD' })}
              className="min-h-[44px] rounded border text-xs font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              Flip
            </button>
          </div>
        </section>

        {/* Right Column (Desktop full stack / Mobile tabbed panel) */}
        <aside className="flex flex-col gap-3 px-2.5 sm:px-0">
          <GameStatusBanner outcome={displayedOutcome} />

          {pwaUpdate.updateAvailable && (
            <div
              role="note"
              aria-label="App update available"
              className="flex items-center justify-between gap-2 rounded-md border px-3 py-2 text-xs"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--accent)',
                color: 'var(--text-primary)',
              }}
            >
              <span>New version of Vanguard is available.</span>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  onClick={pwaUpdate.applyUpdate}
                  className="min-h-[44px] rounded px-3 text-xs font-semibold text-white transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[32px]"
                  style={{ backgroundColor: 'var(--accent)' }}
                >
                  Reload
                </button>
                <button
                  type="button"
                  aria-label="Dismiss update notice"
                  onClick={pwaUpdate.dismissUpdate}
                  className="min-h-[44px] min-w-[44px] rounded text-sm leading-none transition-colors hover:brightness-125 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[32px] lg:min-w-[32px]"
                  style={{ color: 'var(--text-muted)' }}
                >
                  &times;
                </button>
              </div>
            </div>
          )}

          {recoveryNotice && (
            <div
              role="note"
              className="flex items-center justify-between gap-2 rounded-md border px-3 py-2 text-xs"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--status-stalemate)',
                color: 'var(--text-primary)',
              }}
            >
              <span>{recoveryNotice}</span>
              <button
                type="button"
                aria-label="Dismiss notice"
                onClick={() => setRecoveryNotice(null)}
                className="min-h-[44px] min-w-[44px] shrink-0 rounded text-sm leading-none hover:brightness-125 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[32px] lg:min-w-[32px]"
                style={{ color: 'var(--text-muted)' }}
              >
                &times;
              </button>
            </div>
          )}

          {isAnalysisMode && (
            <AnalysisPanel
              running={state.analysisRunning}
              evalMode={state.engineConfig.evalMode}
              notation={state.notation}
              multiPv={state.analysisMultiPv}
              whiteScoreCp={engine.whiteScoreCp}
              whiteMateMoves={engine.whiteMateMoves}
              pvLines={engine.pvLines}
              stats={engine.analysisStats}
              tbProbe={engine.tbProbe}
              terminalStatus={viewSnapshot?.status ?? { kind: 'ongoing' }}
              error={engine.searchError}
              hoveredRank={hoveredPvRank}
              onToggleRunning={() => dispatch({ type: 'TOGGLE_ANALYSIS' })}
              onChangeEvalMode={(evalMode) =>
                dispatch({ type: 'UPDATE_ENGINE_CONFIG', patch: { evalMode } })
              }
              onChangeMultiPv={(count) =>
                dispatch({ type: 'SET_ANALYSIS_MULTI_PV', count })
              }
              onHoverLine={setHoveredPvRank}
              onPlayMove={(uci) => {
                setHoveredPvRank(null);
                handleHumanMove(uci);
              }}
            />
          )}

          {isAiVsAiMode && (
            <EngineMatchPanel
              running={state.aiMatchRunning}
              thinking={engine.engineThinking}
              delayPending={engine.matchDelayPending}
              activeColor={liveSnapshot?.sideToMove ?? 'w'}
              matchConfig={state.engineMatchConfig}
              notation={state.notation}
              whiteScoreCp={engine.whiteScoreCp}
              whiteMateMoves={engine.whiteMateMoves}
              pvLines={engine.pvLines}
              stats={engine.analysisStats}
              terminalStatus={liveSnapshot?.status ?? { kind: 'ongoing' }}
              error={engine.searchError}
              onToggleRunning={handleToggleAiMatch}
              onStepMove={() => setAiStepTrigger((n) => n + 1)}
              onSwapSides={() => dispatch({ type: 'SWAP_MATCH_SIDES' })}
              onChangeMoveDelay={(moveDelayMs) =>
                dispatch({ type: 'SET_MATCH_MOVE_DELAY', moveDelayMs })
              }
              onUpdateEngineConfig={(side, patch) =>
                dispatch({ type: 'UPDATE_MATCH_ENGINE_CONFIG', side, patch })
              }
            />
          )}

          {(actionError || (!isAnalysisMode && !isAiVsAiMode && engine.searchError)) && (
            <div
              role="alert"
              className="rounded border px-3 py-2 text-xs"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--status-mate)',
                color: 'var(--status-mate)',
              }}
            >
              {actionError || engine.searchError}
            </div>
          )}

          {/* Mobile Tab Bar */}
          <div
            className="grid grid-cols-3 border-b lg:hidden"
            style={{ borderColor: 'var(--border)' }}
            role="tablist"
            aria-label="Game panels"
          >
            {(
              [
                { id: 'moves', label: 'Moves' },
                { id: 'controls', label: 'Controls' },
                { id: 'fen', label: 'FEN' },
              ] as const
            ).map((tab) => (
              <button
                key={tab.id}
                id={`mobile-tab-${tab.id}`}
                type="button"
                role="tab"
                aria-selected={mobileTab === tab.id}
                aria-controls={`mobile-panel-${tab.id}`}
                onClick={() => setMobileTab(tab.id)}
                className="min-h-[44px] border-b-2 text-xs font-semibold transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)]"
                style={{
                  backgroundColor: 'transparent',
                  borderBottomColor:
                    mobileTab === tab.id ? 'var(--accent)' : 'transparent',
                  color:
                    mobileTab === tab.id ? 'var(--text-primary)' : 'var(--text-muted)',
                }}
              >
                {tab.label}
              </button>
            ))}
          </div>

          {/* Moves Panel */}
          <div
            id="mobile-panel-moves"
            role="tabpanel"
            aria-labelledby="mobile-tab-moves"
            className={mobileTab === 'moves' ? 'flex flex-col' : 'hidden lg:flex lg:flex-col'}
          >
            <MoveList
              movesSan={liveSnapshot?.historySan ?? []}
              movesUci={liveSnapshot?.historyUci ?? state.moves}
              startFullmove={startMeta.fullmove}
              startSide={startMeta.side}
              viewPly={state.viewPly}
              notation={state.notation}
              onToggleNotation={(notation) =>
                dispatch({ type: 'SET_NOTATION', notation })
              }
              onJumpToPly={handleJumpToPly}
              onStep={handleStepPly}
              onJumpStart={handleJumpStart}
              onJumpEnd={handleJumpEnd}
              tree={state.tree}
              sanById={sanById}
              cursorId={cursorId}
              lineTipId={state.lineTipId}
              allowVariationEdits={isAnalysisMode}
              onJumpToNode={handleJumpToNode}
              onPromoteVariation={handlePromoteVariation}
              onDeleteVariation={handleDeleteVariation}
            />
          </div>

          {/* Desktop 2x2 Action Grid */}
          <div className="hidden grid-cols-2 gap-2 lg:grid">
            <button
              type="button"
              disabled={!canUndo}
              onClick={handleUndo}
              className="min-h-[38px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-40"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              Undo
            </button>
            <button
              type="button"
              onClick={() => dispatch({ type: 'FLIP_BOARD' })}
              className="min-h-[38px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              Flip Board
            </button>
            <button
              type="button"
              onClick={handleQuickNewGame}
              className="min-h-[38px] rounded px-3 text-xs font-semibold text-white transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
              style={{ backgroundColor: 'var(--accent)' }}
            >
              New Game
            </button>
            <button
              type="button"
              disabled={!canResign}
              onClick={handleResign}
              className="min-h-[38px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-40"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              Resign
            </button>
          </div>

          {/* Controls Panel */}
          <div
            id="mobile-panel-controls"
            role="tabpanel"
            aria-labelledby="mobile-tab-controls"
            className={
              mobileTab === 'controls'
                ? 'flex flex-col gap-2'
                : 'hidden lg:flex lg:flex-col lg:gap-2'
            }
          >
            <GameSettingsPanel
              mode={state.mode}
              themeId={state.themeId}
              pieceSetId={state.pieceSetId}
              pieceSetLoading={pieceSetState.loading}
              pieceSetError={pieceSetState.error}
              soundMuted={state.soundMuted}
              autoFlipPassAndPlay={state.autoFlipPassAndPlay}
              engineConfig={state.engineConfig}
              tbStatus={tbStatus}
              tbSourceLabel={tbSourceLabel}
              tbLoading={tbLoading}
              tbError={tbError}
              tbNeedsReconnect={tbNeedsReconnect}
              onChangeTheme={(themeId) => dispatch({ type: 'SET_THEME', themeId })}
              onChangePieceSet={(pieceSetId) => dispatch({ type: 'SET_PIECE_SET', pieceSetId })}
              onToggleSound={() => dispatch({ type: 'TOGGLE_SOUND' })}
              onToggleAutoFlipPassAndPlay={() =>
                dispatch({ type: 'TOGGLE_AUTO_FLIP_PASS_AND_PLAY' })
              }
              onUpdateEngineConfig={(patch) =>
                dispatch({ type: 'UPDATE_ENGINE_CONFIG', patch })
              }
              onPickTablebaseFolder={
                activeAdapter?.loadTablebaseFiles && supportsDirectoryPicker()
                  ? handlePickTablebaseFolder
                  : undefined
              }
              onSelectTablebaseFiles={
                activeAdapter?.loadTablebaseFiles ? handleSelectTablebaseFiles : undefined
              }
              onReconnectTablebases={handleReconnectTablebases}
              onResetTablebases={handleResetTablebases}
            />
            {canResign && (
              <button
                type="button"
                onClick={handleResign}
                className="min-h-[44px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:hidden"
                style={{
                  backgroundColor: 'var(--bg-surface)',
                  borderColor: 'var(--status-mate)',
                  color: 'var(--status-mate)',
                }}
              >
                Resign Game
              </button>
            )}
          </div>

          {/* FEN & Move I/O */}
          <div
            id="mobile-panel-fen"
            role="tabpanel"
            aria-labelledby="mobile-tab-fen"
            className={mobileTab === 'fen' ? 'flex flex-col' : 'hidden lg:flex lg:flex-col'}
          >
            <FenMoveIO
              adapter={activeAdapter}
              currentFen={viewSnapshot?.fen ?? state.startFen}
              startFen={state.startFen}
              movesSan={liveSnapshot?.historySan ?? []}
              movesUci={liveSnapshot?.historyUci ?? state.moves}
              notation={state.notation}
              pgnText={pgnText}
              onLoadPosition={handleLoadPosition}
              onOpenBoardEditor={() => setBoardEditorOpen(true)}
            />
          </div>
        </aside>
      </main>

      <NewGameModal
        open={newGameOpen}
        initialMode={state.mode}
        initialSideChoice={state.sideChoice}
        initialTimeControl={state.timeControl}
        initialEngineConfig={state.engineConfig}
        initialEngineMatchConfig={state.engineMatchConfig}
        onStart={handleStartNewGame}
        onClose={() => setNewGameOpen(false)}
      />

      <BoardEditorModal
        open={boardEditorOpen}
        adapter={activeAdapter}
        initialFen={viewSnapshot?.fen ?? state.startFen}
        initialMode={state.mode}
        initialFlipped={state.flipped}
        themeId={state.themeId}
        onApply={handleApplyEditorPosition}
        onClose={() => setBoardEditorOpen(false)}
      />

      <RulesModal open={rulesOpen} onClose={() => setRulesOpen(false)} />
      </div>
    </PieceSetContext.Provider>
  );
}
