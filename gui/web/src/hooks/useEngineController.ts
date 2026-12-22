import { useCallback, useEffect, useRef, useState } from 'react';
import type {
  ColorCode,
  EngineAdapter,
  PositionSnapshot,
  PvLine,
  SearchInfo,
} from '../engine';
import { buildSearchLimits, parseUciSquares } from '../state/gameReducer';
import type {
  AnalysisStats,
  ClockTimes,
  EngineConfig,
  GameMode,
  TimeControlConfig,
} from '../state/gameTypes';

const ANALYSIS_MAX_DEPTH = 22;

export interface UseEngineControllerOptions {
  adapter: EngineAdapter | null;
  ready: boolean;
  sessionId: number;
  mode: GameMode;
  startFen: string;
  moves: string[];
  viewPly: number;
  snapshot: PositionSnapshot | null;
  liveSnapshot: PositionSnapshot | null;
  humanColor: ColorCode;
  engineConfig: EngineConfig;
  timeControl: TimeControlConfig;
  analysisRunning: boolean;
  isTerminal: boolean;
  getClockTimes: () => ClockTimes;
  onEngineMove: (uci: string) => void;
}

export interface UseEngineControllerResult {
  engineThinking: boolean;
  searchError: string | null;
  whiteScoreCp: number | null;
  whiteMateMoves: number | null;
  pvLines: PvLine[];
  analysisStats: AnalysisStats | null;
  bestMoveArrow: { from: number; to: number } | null;
  cancelNow: () => void;
}

export function useEngineController({
  adapter,
  ready,
  sessionId,
  mode,
  startFen,
  moves,
  viewPly,
  snapshot,
  liveSnapshot,
  humanColor,
  engineConfig,
  timeControl,
  analysisRunning,
  isTerminal,
  getClockTimes,
  onEngineMove,
}: UseEngineControllerOptions): UseEngineControllerResult {
  const searchGenRef = useRef(0);
  const lastHashfullRef = useRef(0);
  const adapterRef = useRef(adapter);
  adapterRef.current = adapter;
  const onEngineMoveRef = useRef(onEngineMove);
  onEngineMoveRef.current = onEngineMove;
  const getClockTimesRef = useRef(getClockTimes);
  getClockTimesRef.current = getClockTimes;

  const [engineThinking, setEngineThinking] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [whiteScoreCp, setWhiteScoreCp] = useState<number | null>(null);
  const [whiteMateMoves, setWhiteMateMoves] = useState<number | null>(null);
  const [pvLines, setPvLines] = useState<PvLine[]>([]);
  const [analysisStats, setAnalysisStats] = useState<AnalysisStats | null>(null);
  const [bestMoveArrow, setBestMoveArrow] = useState<{ from: number; to: number } | null>(null);

  const visibleMovesKey = moves.slice(0, viewPly).join(' ');
  const fullMovesKey = moves.join(' ');
  const activeFen = snapshot?.fen ?? '';
  const sideToMove = snapshot?.sideToMove ?? 'w';
  const snapshotStatusKind = snapshot?.status.kind ?? 'ongoing';
  const liveSideToMove = liveSnapshot?.sideToMove ?? 'w';
  const liveStatusKind = liveSnapshot?.status.kind ?? 'ongoing';

  const cancelNow = useCallback(() => {
    searchGenRef.current += 1;
    adapterRef.current?.cancelSearch();
    setEngineThinking(false);
  }, []);

  // Clear analysis state immediately when leaving analysis mode or switching position.
  useEffect(() => {
    if (mode !== 'analysis') {
      setWhiteScoreCp(null);
      setWhiteMateMoves(null);
      setPvLines([]);
      setAnalysisStats(null);
      setBestMoveArrow(null);
      return;
    }

    setPvLines([]);
    setAnalysisStats(null);
    setBestMoveArrow(null);

    if (!ready || !adapter || !startFen || !activeFen || snapshotStatusKind !== 'ongoing') {
      setWhiteScoreCp(null);
      setWhiteMateMoves(null);
      return;
    }

    const visibleMoves = visibleMovesKey ? visibleMovesKey.split(' ') : [];
    const sign = sideToMove === 'w' ? 1 : -1;
    try {
      const rawEval = adapter.staticEval(startFen, visibleMoves, engineConfig.evalMode);
      setWhiteScoreCp(rawEval * sign);
      setWhiteMateMoves(null);
    } catch {
      setWhiteScoreCp(null);
      setWhiteMateMoves(null);
    }
  }, [
    mode,
    ready,
    adapter,
    startFen,
    activeFen,
    visibleMovesKey,
    sideToMove,
    snapshotStatusKind,
    engineConfig.evalMode,
  ]);

  // Play vs Vanguard search orchestration (always driven by liveSnapshot, independent of viewPly).
  useEffect(() => {
    if (!ready || !adapter || !startFen || !liveSnapshot) {
      return;
    }
    if (mode !== 'play_ai') {
      return;
    }

    const shouldEngineMove =
      !isTerminal &&
      liveStatusKind === 'ongoing' &&
      liveSideToMove !== humanColor;

    if (!shouldEngineMove) {
      searchGenRef.current += 1;
      adapter.cancelSearch();
      setEngineThinking(false);
      return;
    }

    const gen = ++searchGenRef.current;
    const reqMoves = fullMovesKey ? fullMovesKey.split(' ') : [];
    const limits = buildSearchLimits(
      engineConfig,
      getClockTimesRef.current(),
      timeControl,
      liveSideToMove,
    );

    setEngineThinking(true);
    setSearchError(null);

    adapter
      .startSearch({
        startFen,
        uciMoves: reqMoves,
        limits,
        evalMode: engineConfig.evalMode,
      })
      .then((result) => {
        if (searchGenRef.current !== gen) {
          return;
        }
        setEngineThinking(false);
        if (result?.bestMoveUci) {
          onEngineMoveRef.current(result.bestMoveUci);
        }
      })
      .catch((err: unknown) => {
        if (searchGenRef.current !== gen) {
          return;
        }
        setEngineThinking(false);
        setSearchError(err instanceof Error ? err.message : String(err));
      });

    return () => {
      if (searchGenRef.current === gen) {
        searchGenRef.current += 1;
        adapter.cancelSearch();
        setEngineThinking(false);
      }
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    ready,
    adapter,
    sessionId,
    mode,
    startFen,
    fullMovesKey,
    humanColor,
    liveSideToMove,
    liveStatusKind,
    isTerminal,
    engineConfig.strength,
    engineConfig.customLimitMode,
    engineConfig.customDepth,
    engineConfig.customMovetimeMs,
    engineConfig.evalMode,
    timeControl.baseMs,
    timeControl.incMs,
  ]);

  // Analysis Mode continuous search orchestration.
  useEffect(() => {
    if (!ready || !adapter || !startFen || !snapshot) {
      return;
    }
    if (mode !== 'analysis') {
      return;
    }

    if (snapshotStatusKind !== 'ongoing') {
      searchGenRef.current += 1;
      adapter.cancelSearch();
      setEngineThinking(false);
      setBestMoveArrow(null);
      return;
    }

    if (!analysisRunning) {
      searchGenRef.current += 1;
      adapter.cancelSearch();
      setEngineThinking(false);
      return;
    }

    const gen = ++searchGenRef.current;
    const reqMoves = visibleMovesKey ? visibleMovesKey.split(' ') : [];
    const sign = sideToMove === 'w' ? 1 : -1;

    setEngineThinking(true);
    setSearchError(null);

    const handleInfo = (info: SearchInfo) => {
      if (searchGenRef.current !== gen) {
        return;
      }
      const whiteCp = info.scoreCp * sign;
      const whiteMate = info.mateMoves !== null ? info.mateMoves * sign : null;
      setWhiteScoreCp(whiteCp);
      setWhiteMateMoves(whiteMate);
      setPvLines([
        {
          rank: 1,
          scoreCp: whiteCp,
          mateMoves: whiteMate,
          depth: info.depth,
          pvUci: info.pvUci,
          pvSan: info.pvSan,
        },
      ]);
      lastHashfullRef.current = info.hashfull;
      setAnalysisStats({
        depth: info.depth,
        seldepth: info.seldepth,
        nodes: info.nodes,
        nps: info.nps,
        timeMs: info.timeMs,
        hashfull: info.hashfull,
      });
      setBestMoveArrow(parseUciSquares(info.pvUci[0]));
    };

    adapter
      .startSearch({
        startFen,
        uciMoves: reqMoves,
        limits: { maxDepth: ANALYSIS_MAX_DEPTH },
        evalMode: engineConfig.evalMode,
        onInfo: handleInfo,
      })
      .then((result) => {
        if (searchGenRef.current !== gen) {
          return;
        }
        setEngineThinking(false);
        if (result) {
          const whiteCp = result.scoreCp * sign;
          const whiteMate = result.mateMoves !== null ? result.mateMoves * sign : null;
          setWhiteScoreCp(whiteCp);
          setWhiteMateMoves(whiteMate);
          if (result.pvUci.length > 0) {
            setPvLines([
              {
                rank: 1,
                scoreCp: whiteCp,
                mateMoves: whiteMate,
                depth: result.depth,
                pvUci: result.pvUci,
                pvSan: result.pvSan,
              },
            ]);
            setBestMoveArrow(parseUciSquares(result.pvUci[0]));
          } else if (result.bestMoveUci) {
            setBestMoveArrow(parseUciSquares(result.bestMoveUci));
          }
          setAnalysisStats({
            depth: result.depth,
            seldepth: result.seldepth,
            nodes: result.nodes,
            nps: result.timeMs > 0 ? Math.round((result.nodes * 1000) / result.timeMs) : 0,
            timeMs: result.timeMs,
            hashfull: lastHashfullRef.current,
          });
        }
      })
      .catch((err: unknown) => {
        if (searchGenRef.current !== gen) {
          return;
        }
        setEngineThinking(false);
        setSearchError(err instanceof Error ? err.message : String(err));
      });

    return () => {
      if (searchGenRef.current === gen) {
        searchGenRef.current += 1;
        adapter.cancelSearch();
        setEngineThinking(false);
      }
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    ready,
    adapter,
    sessionId,
    mode,
    startFen,
    visibleMovesKey,
    sideToMove,
    snapshotStatusKind,
    analysisRunning,
    engineConfig.evalMode,
  ]);

  return {
    engineThinking,
    searchError,
    whiteScoreCp,
    whiteMateMoves,
    pvLines,
    analysisStats,
    bestMoveArrow,
    cancelNow,
  };
}
