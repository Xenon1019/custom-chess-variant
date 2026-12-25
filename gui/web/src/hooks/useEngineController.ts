import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { AnalysisArrow } from '../components/Board/BestMoveArrow';
import type {
  ColorCode,
  EngineAdapter,
  PositionSnapshot,
  PvLine,
  SearchInfo,
  TbProbeResult,
} from '../engine';
import {
  buildSearchLimits,
  clampAnalysisMultiPv,
  parseUciSquares,
} from '../state/gameReducer';
import type {
  AnalysisStats,
  ClockTimes,
  EngineConfig,
  EngineMatchConfig,
  GameMode,
  TimeControlConfig,
} from '../state/gameTypes';

const ANALYSIS_MAX_DEPTH = 22;

function normalizeRank(raw: number | undefined): number {
  return typeof raw === 'number' && Number.isFinite(raw) ? Math.max(1, Math.round(raw)) : 1;
}

function normalizeZero(value: number): number {
  return value === 0 ? 0 : value;
}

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
  engineMatchConfig: EngineMatchConfig;
  timeControl: TimeControlConfig;
  analysisMultiPv: number;
  analysisRunning: boolean;
  aiMatchRunning: boolean;
  aiStepTrigger: number;
  isTerminal: boolean;
  tbVersion?: number;
  getClockTimes: () => ClockTimes;
  onEngineMove: (uci: string) => void;
  onAiStepComplete: () => void;
}

export interface UseEngineControllerResult {
  engineThinking: boolean;
  matchDelayPending: boolean;
  searchError: string | null;
  whiteScoreCp: number | null;
  whiteMateMoves: number | null;
  pvLines: PvLine[];
  analysisStats: AnalysisStats | null;
  tbProbe: TbProbeResult | null;
  bestMoveArrow: { from: number; to: number } | null;
  analysisArrows: AnalysisArrow[];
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
  engineMatchConfig,
  timeControl,
  analysisMultiPv,
  analysisRunning,
  aiMatchRunning,
  aiStepTrigger,
  isTerminal,
  tbVersion = 0,
  getClockTimes,
  onEngineMove,
  onAiStepComplete,
}: UseEngineControllerOptions): UseEngineControllerResult {
  const [tbProbe, setTbProbe] = useState<TbProbeResult | null>(null);
  const searchGenRef = useRef(0);
  const lastHashfullRef = useRef(0);
  const matchDelayTimerRef = useRef<number | null>(null);
  const pvLinesByRankRef = useRef<Map<number, PvLine>>(new Map());
  const adapterRef = useRef(adapter);
  adapterRef.current = adapter;
  const onEngineMoveRef = useRef(onEngineMove);
  onEngineMoveRef.current = onEngineMove;
  const onAiStepCompleteRef = useRef(onAiStepComplete);
  onAiStepCompleteRef.current = onAiStepComplete;
  const getClockTimesRef = useRef(getClockTimes);
  getClockTimesRef.current = getClockTimes;

  const [engineThinking, setEngineThinking] = useState(false);
  const [matchDelayPending, setMatchDelayPending] = useState(false);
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
  const activeMatchConfig =
    liveSideToMove === 'w' ? engineMatchConfig.white : engineMatchConfig.black;

  const clearMatchDelayTimer = useCallback(() => {
    if (matchDelayTimerRef.current !== null) {
      window.clearTimeout(matchDelayTimerRef.current);
      matchDelayTimerRef.current = null;
    }
    setMatchDelayPending(false);
  }, []);

  const cancelNow = useCallback(() => {
    searchGenRef.current += 1;
    clearMatchDelayTimer();
    adapterRef.current?.cancelSearch();
    setEngineThinking(false);
  }, [clearMatchDelayTimer]);

  // Clear analysis state immediately when leaving analysis/ai_vs_ai or switching position in analysis.
  useEffect(() => {
    if (mode === 'ai_vs_ai') {
      return;
    }
    pvLinesByRankRef.current.clear();
    lastHashfullRef.current = 0;
    setSearchError(null);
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

  // Reset Engine vs Engine telemetry on new session or startFen and seed initial static eval.
  useEffect(() => {
    if (mode !== 'ai_vs_ai') {
      return;
    }
    pvLinesByRankRef.current.clear();
    lastHashfullRef.current = 0;
    setSearchError(null);
    setPvLines([]);
    setAnalysisStats(null);
    setBestMoveArrow(null);
    setWhiteMateMoves(null);

    if (!ready || !adapter || !startFen || liveStatusKind !== 'ongoing') {
      setWhiteScoreCp(null);
      return;
    }
    try {
      const reqMoves = fullMovesKey ? fullMovesKey.split(' ') : [];
      const sign = liveSideToMove === 'w' ? 1 : -1;
      const evalMode =
        liveSideToMove === 'w' ? engineMatchConfig.white.evalMode : engineMatchConfig.black.evalMode;
      const rawEval = adapter.staticEval(startFen, reqMoves, evalMode);
      setWhiteScoreCp(rawEval * sign);
    } catch {
      setWhiteScoreCp(null);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, sessionId, startFen, ready, adapter]);

  // Trim any stale ranks immediately when analysisMultiPv shrinks (including while paused).
  useEffect(() => {
    const requestedMultiPv = clampAnalysisMultiPv(analysisMultiPv);
    for (const rank of Array.from(pvLinesByRankRef.current.keys())) {
      if (rank > requestedMultiPv) {
        pvLinesByRankRef.current.delete(rank);
      }
    }
    setPvLines((prev) =>
      prev.some((line) => line.rank > requestedMultiPv)
        ? prev.filter((line) => line.rank <= requestedMultiPv)
        : prev,
    );
  }, [analysisMultiPv]);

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
        multiPv: 1,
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
    const requestedMultiPv = clampAnalysisMultiPv(analysisMultiPv);

    setEngineThinking(true);
    setSearchError(null);

    const handleInfo = (info: SearchInfo) => {
      if (searchGenRef.current !== gen) {
        return;
      }
      const rank = normalizeRank(info.multipv);
      if (rank > requestedMultiPv) {
        return;
      }
      const whiteCp = normalizeZero(info.scoreCp * sign);
      const whiteMate = info.mateMoves != null ? normalizeZero(info.mateMoves * sign) : null;
      // Anchor EvalBar and header evaluation strictly to line 1 to prevent MultiPV flicker.
      if (rank === 1) {
        setWhiteScoreCp(whiteCp);
        setWhiteMateMoves(whiteMate);
        setBestMoveArrow(parseUciSquares(info.pvUci[0]));
      }
      pvLinesByRankRef.current.set(rank, {
        rank,
        scoreCp: whiteCp,
        mateMoves: whiteMate,
        depth: info.depth,
        pvUci: info.pvUci,
        pvSan: info.pvSan,
      });
      const sorted = Array.from(pvLinesByRankRef.current.values())
        .filter((line) => line.rank <= requestedMultiPv)
        .sort((a, b) => a.rank - b.rank);
      setPvLines(sorted);
      lastHashfullRef.current = info.hashfull;
      setAnalysisStats({
        depth: info.depth,
        seldepth: info.seldepth,
        nodes: info.nodes,
        nps: info.nps,
        timeMs: info.timeMs,
        hashfull: info.hashfull,
        tbHits: info.tbHits,
      });
    };

    adapter
      .startSearch({
        startFen,
        uciMoves: reqMoves,
        limits: { maxDepth: ANALYSIS_MAX_DEPTH },
        evalMode: engineConfig.evalMode,
        multiPv: requestedMultiPv,
        onInfo: handleInfo,
      })
      .then((result) => {
        if (searchGenRef.current !== gen) {
          return;
        }
        setEngineThinking(false);
        if (result) {
          const fallbackCp = normalizeZero(result.scoreCp * sign);
          const fallbackMate =
            result.mateMoves != null ? normalizeZero(result.mateMoves * sign) : null;
          const rawLines = result.pvLines && result.pvLines.length > 0 ? result.pvLines : null;
          const dedupedMap = new Map<number, PvLine>();
          if (rawLines) {
            for (const line of rawLines) {
              const rank = normalizeRank(line.multipv);
              if (rank > requestedMultiPv || dedupedMap.has(rank)) {
                continue;
              }
              dedupedMap.set(rank, {
                rank,
                scoreCp: normalizeZero(line.scoreCp * sign),
                mateMoves: line.mateMoves != null ? normalizeZero(line.mateMoves * sign) : null,
                depth: result.depth,
                pvUci: line.pvUci,
                pvSan: line.pvSan,
              });
            }
          } else if (result.pvUci.length > 0) {
            dedupedMap.set(1, {
              rank: 1,
              scoreCp: fallbackCp,
              mateMoves: fallbackMate,
              depth: result.depth,
              pvUci: result.pvUci,
              pvSan: result.pvSan,
            });
          }

          const finalLines = Array.from(dedupedMap.values()).sort((a, b) => a.rank - b.rank);
          const primaryLine = finalLines[0]?.rank === 1 ? finalLines[0] : null;
          setWhiteScoreCp(primaryLine ? primaryLine.scoreCp : fallbackCp);
          setWhiteMateMoves(primaryLine ? primaryLine.mateMoves : fallbackMate);

          if (finalLines.length > 0) {
            pvLinesByRankRef.current = dedupedMap;
            setPvLines(finalLines);
            setBestMoveArrow(
              parseUciSquares(finalLines[0].pvUci[0] ?? result.bestMoveUci ?? undefined),
            );
          } else if (result.bestMoveUci) {
            setBestMoveArrow(parseUciSquares(result.bestMoveUci));
          }
          setAnalysisStats({
            depth: result.depth,
            seldepth: result.seldepth,
            nodes: result.nodes,
            nps:
              result.timeMs > 0
                ? Math.round((result.nodes * 1000) / result.timeMs)
                : result.nodes,
            timeMs: result.timeMs,
            hashfull: lastHashfullRef.current,
            tbHits: result.tbHits,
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
    analysisMultiPv,
    engineConfig.evalMode,
  ]);

  const analysisArrows = useMemo<AnalysisArrow[]>(() => {
    const seen = new Set<string>();
    const arrows: AnalysisArrow[] = [];
    for (const line of pvLines) {
      const sq = parseUciSquares(line.pvUci[0]);
      if (!sq || sq.from === sq.to) {
        continue;
      }
      const key = `${sq.from}-${sq.to}`;
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      arrows.push({ from: sq.from, to: sq.to, rank: line.rank });
    }
    if (arrows.length === 0 && bestMoveArrow && bestMoveArrow.from !== bestMoveArrow.to) {
      return [{ from: bestMoveArrow.from, to: bestMoveArrow.to, rank: 1 }];
    }
    return arrows;
  }, [pvLines, bestMoveArrow]);

  // Engine vs Engine alternating match orchestration with isolated per-side TT slots.
  useEffect(() => {
    if (!ready || !adapter || !startFen || !liveSnapshot) {
      return;
    }
    if (mode !== 'ai_vs_ai') {
      return;
    }

    const shouldRun =
      !isTerminal &&
      liveStatusKind === 'ongoing' &&
      (aiMatchRunning || aiStepTrigger > 0);

    if (!shouldRun) {
      searchGenRef.current += 1;
      clearMatchDelayTimer();
      adapter.cancelSearch();
      setEngineThinking(false);
      return;
    }

    const gen = ++searchGenRef.current;
    const reqMoves = fullMovesKey ? fullMovesKey.split(' ') : [];
    const side = liveSideToMove;
    const slot = side === 'w' ? 'white' : 'black';
    const sign = side === 'w' ? 1 : -1;
    const delayMs =
      aiMatchRunning && reqMoves.length > 0 ? Math.max(0, engineMatchConfig.moveDelayMs) : 0;

    setSearchError(null);

    const launchSearch = () => {
      if (searchGenRef.current !== gen) {
        return;
      }
      setMatchDelayPending(false);
      setEngineThinking(true);
      const limits = buildSearchLimits(
        activeMatchConfig,
        getClockTimesRef.current(),
        timeControl,
        side,
      );

      adapter
        .startSearch({
          startFen,
          uciMoves: reqMoves,
          limits,
          evalMode: activeMatchConfig.evalMode,
          multiPv: 1,
          engineSlot: slot,
          onInfo: (info) => {
            if (searchGenRef.current !== gen) {
              return;
            }
            const whiteCp = normalizeZero(info.scoreCp * sign);
            const whiteMate =
              info.mateMoves != null ? normalizeZero(info.mateMoves * sign) : null;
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
          },
        })
        .then((result) => {
          if (searchGenRef.current !== gen) {
            return;
          }
          setEngineThinking(false);
          if (result) {
            const whiteCp = normalizeZero(result.scoreCp * sign);
            const whiteMate =
              result.mateMoves != null ? normalizeZero(result.mateMoves * sign) : null;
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
            }
            setAnalysisStats({
              depth: result.depth,
              seldepth: result.seldepth,
              nodes: result.nodes,
              nps:
                result.timeMs > 0
                  ? Math.round((result.nodes * 1000) / result.timeMs)
                  : result.nodes,
              timeMs: result.timeMs,
              hashfull: lastHashfullRef.current,
              tbHits: result.tbHits,
            });
            if (result.bestMoveUci) {
              onEngineMoveRef.current(result.bestMoveUci);
            }
          }
          if (!aiMatchRunning && aiStepTrigger > 0) {
            onAiStepCompleteRef.current();
          }
        })
        .catch((err: unknown) => {
          if (searchGenRef.current !== gen) {
            return;
          }
          setEngineThinking(false);
          setSearchError(err instanceof Error ? err.message : String(err));
          if (!aiMatchRunning && aiStepTrigger > 0) {
            onAiStepCompleteRef.current();
          }
        });
    };

    if (delayMs > 0) {
      setMatchDelayPending(true);
      setEngineThinking(false);
      matchDelayTimerRef.current = window.setTimeout(() => {
        matchDelayTimerRef.current = null;
        launchSearch();
      }, delayMs);
    } else {
      launchSearch();
    }

    return () => {
      if (searchGenRef.current === gen) {
        searchGenRef.current += 1;
        clearMatchDelayTimer();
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
    liveSideToMove,
    liveStatusKind,
    isTerminal,
    aiMatchRunning,
    aiStepTrigger,
    engineMatchConfig.moveDelayMs,
    activeMatchConfig.strength,
    activeMatchConfig.customLimitMode,
    activeMatchConfig.customDepth,
    activeMatchConfig.customMovetimeMs,
    activeMatchConfig.evalMode,
    timeControl.baseMs,
    timeControl.incMs,
  ]);

  // Instant tablebase WDL/DTZ probe for Analysis Mode when viewing an ongoing position.
  const viewMovesKey = useMemo(() => moves.slice(0, viewPly).join(' '), [moves, viewPly]);
  useEffect(() => {
    if (!ready || !adapter?.probeTablebase || mode !== 'analysis' || !snapshot) {
      setTbProbe(null);
      return;
    }
    if (snapshot.status.kind !== 'ongoing') {
      setTbProbe(null);
      return;
    }
    let active = true;
    const reqMoves = viewMovesKey ? viewMovesKey.split(' ') : [];
    adapter
      .probeTablebase(startFen, reqMoves)
      .then((res) => {
        if (active) {
          setTbProbe(res);
        }
      })
      .catch(() => {
        if (active) {
          setTbProbe(null);
        }
      });
    return () => {
      active = false;
    };
  }, [ready, adapter, mode, startFen, viewMovesKey, snapshot, tbVersion]);

  return {
    engineThinking,
    matchDelayPending,
    searchError,
    whiteScoreCp,
    whiteMateMoves,
    pvLines,
    analysisStats,
    tbProbe,
    bestMoveArrow,
    analysisArrows,
    cancelNow,
  };
}
