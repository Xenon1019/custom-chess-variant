import { useCallback, useEffect, useRef, useState } from 'react';
import type { ColorCode } from '../engine';
import type { ClockTimes } from '../state/gameTypes';

export function formatClockMs(ms: number): string {
  const clamped = Math.max(0, ms);
  if (clamped < 10_000) {
    const tenthsTotal = Math.floor(clamped / 100);
    const secs = Math.floor(tenthsTotal / 10);
    const tenths = tenthsTotal % 10;
    return `0:0${secs}.${tenths}`;
  }
  const totalSeconds = Math.ceil(clamped / 1000);
  const mins = Math.floor(totalSeconds / 60);
  const secs = totalSeconds % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
}

export interface CommitMoveResult {
  times: ClockTimes;
  timedOut: boolean;
}

export interface UseChessClockOptions {
  enabled: boolean;
  baseMs: number;
  incMs: number;
  activeColor: ColorCode;
  running: boolean;
  sessionId: number;
  initialTimes?: ClockTimes | null;
  timedOut?: boolean;
  onTimeout: (loser: ColorCode) => void;
  nowFn?: () => number;
}

export interface UseChessClockResult {
  times: ClockTimes;
  getRemainingTimes: () => ClockTimes;
  commitMove: (mover: ColorCode) => CommitMoveResult;
  restoreTimes: (nextTimes: ClockTimes) => void;
}

const defaultNow = (): number => performance.now();

function resolveFreshTimes(
  enabled: boolean,
  baseMs: number,
  initialTimes: ClockTimes | null | undefined,
): ClockTimes {
  if (
    enabled &&
    initialTimes &&
    Number.isFinite(initialTimes.wMs) &&
    Number.isFinite(initialTimes.bMs)
  ) {
    return {
      wMs: Math.max(0, initialTimes.wMs),
      bMs: Math.max(0, initialTimes.bMs),
    };
  }
  return { wMs: baseMs, bMs: baseMs };
}

export function useChessClock({
  enabled,
  baseMs,
  incMs,
  activeColor,
  running,
  sessionId,
  initialTimes = null,
  timedOut = false,
  onTimeout,
  nowFn = defaultNow,
}: UseChessClockOptions): UseChessClockResult {
  const [times, setTimes] = useState<ClockTimes>(() =>
    resolveFreshTimes(enabled, baseMs, initialTimes),
  );

  const baseTimesRef = useRef<ClockTimes>(resolveFreshTimes(enabled, baseMs, initialTimes));
  const initialTimesRef = useRef<ClockTimes | null>(initialTimes);
  initialTimesRef.current = initialTimes;
  const resetKeyRef = useRef(`${sessionId}:${baseMs}:${enabled ? 1 : 0}`);
  const turnStartRef = useRef<number | null>(null);
  const turnColorRef = useRef<ColorCode>(activeColor);
  const flaggedRef = useRef(timedOut);
  const runningPropRef = useRef(enabled && running);
  runningPropRef.current = enabled && running;
  const runningRef = useRef(enabled && running && !timedOut);
  const nowFnRef = useRef(nowFn);
  nowFnRef.current = nowFn;
  const onTimeoutRef = useRef(onTimeout);
  onTimeoutRef.current = onTimeout;

  // Keep `flaggedRef` aligned when a timeout is externally cleared (e.g., Undo / fork / load).
  useEffect(() => {
    if (!timedOut && flaggedRef.current) {
      flaggedRef.current = false;
    }
  }, [timedOut]);

  // Reset clocks on new session / baseMs / enabled toggle.
  const currentResetKey = `${sessionId}:${baseMs}:${enabled ? 1 : 0}`;
  useEffect(() => {
    resetKeyRef.current = currentResetKey;
    const fresh = resolveFreshTimes(enabled, baseMs, initialTimesRef.current);
    baseTimesRef.current = fresh;
    flaggedRef.current = timedOut;
    turnColorRef.current = activeColor;
    runningRef.current = enabled && running && !timedOut;
    turnStartRef.current = runningRef.current ? nowFnRef.current() : null;
    setTimes(fresh);
    // Intentionally reset only when sessionId, baseMs, or enabled changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionId, baseMs, enabled]);

  const computeCurrentTimes = useCallback((): ClockTimes => {
    const base = baseTimesRef.current;
    if (!enabled || !runningRef.current || turnStartRef.current === null) {
      return { ...base };
    }
    const elapsed = Math.max(0, nowFnRef.current() - turnStartRef.current);
    const color = turnColorRef.current;
    return {
      wMs: color === 'w' ? Math.max(0, base.wMs - elapsed) : base.wMs,
      bMs: color === 'b' ? Math.max(0, base.bMs - elapsed) : base.bMs,
    };
  }, [enabled]);

  // Synchronize running state and active side changes without dropping elapsed time.
  useEffect(() => {
    if (!enabled) {
      runningRef.current = false;
      turnStartRef.current = null;
      return;
    }

    const now = nowFnRef.current();
    if (runningRef.current && turnStartRef.current !== null) {
      const elapsed = Math.max(0, now - turnStartRef.current);
      const prevColor = turnColorRef.current;
      baseTimesRef.current = {
        wMs:
          prevColor === 'w'
            ? Math.max(0, baseTimesRef.current.wMs - elapsed)
            : baseTimesRef.current.wMs,
        bMs:
          prevColor === 'b'
            ? Math.max(0, baseTimesRef.current.bMs - elapsed)
            : baseTimesRef.current.bMs,
      };
    }

    turnColorRef.current = activeColor;
    runningRef.current = running && !flaggedRef.current;
    turnStartRef.current = runningRef.current ? now : null;
    setTimes({ ...baseTimesRef.current });
  }, [enabled, running, activeColor]);

  // Monotonic tick interval to update UI display and detect timeout.
  useEffect(() => {
    if (!enabled || !running) {
      return;
    }
    const id = window.setInterval(() => {
      if (flaggedRef.current) {
        return;
      }
      const next = computeCurrentTimes();
      setTimes(next);
      const activeRemaining = turnColorRef.current === 'w' ? next.wMs : next.bMs;
      if (activeRemaining <= 0) {
        baseTimesRef.current = next;
        runningRef.current = false;
        turnStartRef.current = null;
        flaggedRef.current = true;
        onTimeoutRef.current(turnColorRef.current);
      }
    }, 100);

    return () => {
      window.clearInterval(id);
    };
  }, [enabled, running, computeCurrentTimes]);

  const commitMove = useCallback(
    (mover: ColorCode): CommitMoveResult => {
      if (!enabled) {
        return { times: { ...baseTimesRef.current }, timedOut: false };
      }
      if (flaggedRef.current) {
        return { times: { ...baseTimesRef.current }, timedOut: true };
      }

      const now = nowFnRef.current();
      const next = { ...baseTimesRef.current };
      if (
        runningRef.current &&
        turnStartRef.current !== null &&
        turnColorRef.current === mover
      ) {
        const elapsed = Math.max(0, now - turnStartRef.current);
        if (mover === 'w') {
          next.wMs = Math.max(0, next.wMs - elapsed);
        } else {
          next.bMs = Math.max(0, next.bMs - elapsed);
        }
      }

      const moverRemaining = mover === 'w' ? next.wMs : next.bMs;
      if (moverRemaining <= 0) {
        baseTimesRef.current = next;
        runningRef.current = false;
        turnStartRef.current = null;
        flaggedRef.current = true;
        setTimes(next);
        onTimeoutRef.current(mover);
        return { times: next, timedOut: true };
      }

      if (incMs > 0) {
        if (mover === 'w') {
          next.wMs += incMs;
        } else {
          next.bMs += incMs;
        }
      }

      const nextSide: ColorCode = mover === 'w' ? 'b' : 'w';
      baseTimesRef.current = next;
      turnColorRef.current = nextSide;
      turnStartRef.current = runningRef.current ? now : null;
      setTimes({ ...next });
      return { times: next, timedOut: false };
    },
    [enabled, incMs],
  );

  const restoreTimes = useCallback((nextTimes: ClockTimes): void => {
    const safe: ClockTimes = {
      wMs: Math.max(0, Number.isFinite(nextTimes.wMs) ? nextTimes.wMs : 0),
      bMs: Math.max(0, Number.isFinite(nextTimes.bMs) ? nextTimes.bMs : 0),
    };
    baseTimesRef.current = safe;
    flaggedRef.current = false;
    runningRef.current = runningPropRef.current;
    turnStartRef.current = runningRef.current ? nowFnRef.current() : null;
    setTimes(safe);
  }, []);

  // Avoid flashing stale 0:00.0 for one frame when switching from Unlimited -> timed preset.
  const displayedTimes =
    resetKeyRef.current !== currentResetKey
      ? resolveFreshTimes(enabled, baseMs, initialTimes)
      : times;

  return {
    times: displayedTimes,
    getRemainingTimes: computeCurrentTimes,
    commitMove,
    restoreTimes,
  };
}
