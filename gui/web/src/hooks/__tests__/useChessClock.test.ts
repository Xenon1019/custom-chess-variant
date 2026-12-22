import { act, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { formatClockMs, useChessClock } from '../useChessClock';

describe('formatClockMs', () => {
  it('formats standard minutes:seconds and tenths under 10s', () => {
    expect(formatClockMs(180_000)).toBe('3:00');
    expect(formatClockMs(65_000)).toBe('1:05');
    expect(formatClockMs(9_900)).toBe('0:09.9');
    expect(formatClockMs(0)).toBe('0:00.0');
    expect(formatClockMs(-500)).toBe('0:00.0');
  });
});

describe('useChessClock', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('counts down monotonically, applies increment on commitMove, and fires timeout once', () => {
    let now = 1000;
    const onTimeout = vi.fn();

    const { result, rerender } = renderHook(
      (props: { activeColor: 'w' | 'b'; running: boolean; sessionId: number }) =>
        useChessClock({
          enabled: true,
          baseMs: 10_000,
          incMs: 2_000,
          activeColor: props.activeColor,
          running: props.running,
          sessionId: props.sessionId,
          onTimeout,
          nowFn: () => now,
        }),
      { initialProps: { activeColor: 'w', running: true, sessionId: 1 } },
    );

    act(() => {
      now = 2500;
      vi.advanceTimersByTime(100);
    });
    expect(result.current.times.wMs).toBe(8_500);
    expect(result.current.times.bMs).toBe(10_000);

    // Commit White move -> deducts elapsed, adds 2s increment.
    act(() => {
      now = 3000;
      const updated = result.current.commitMove('w');
      expect(updated.timedOut).toBe(false);
      expect(updated.times.wMs).toBe(10_000);
      expect(updated.times.bMs).toBe(10_000);
    });

    rerender({ activeColor: 'b', running: true, sessionId: 1 });

    // Exhaust Black clock -> onTimeout fires once.
    act(() => {
      now = 14_000;
      vi.advanceTimersByTime(100);
      vi.advanceTimersByTime(100);
    });
    // Commit White move after expiry -> reports timedOut: true and does not add increment.
    act(() => {
      now = 14_000;
      const expired = result.current.commitMove('w');
      expect(expired.timedOut).toBe(true);
    });
    expect(onTimeout).toHaveBeenCalledTimes(1);
    expect(onTimeout).toHaveBeenCalledWith('b');
    expect(result.current.times.bMs).toBe(0);
  });

  it('does not count down while paused/disabled', () => {
    let now = 0;
    const onTimeout = vi.fn();
    const { result } = renderHook(() =>
      useChessClock({
        enabled: true,
        baseMs: 60_000,
        incMs: 0,
        activeColor: 'w',
        running: false,
        sessionId: 1,
        onTimeout,
        nowFn: () => now,
      }),
    );

    act(() => {
      now = 30_000;
      vi.advanceTimersByTime(500);
    });
    expect(result.current.times.wMs).toBe(60_000);
    expect(onTimeout).not.toHaveBeenCalled();
  });

  it('restores mid-game initialTimes on session change and continues ticking to timeout', () => {
    let now = 5000;
    const onTimeout = vi.fn();

    const { result, rerender } = renderHook(
      (props: { sessionId: number; initialTimes: { wMs: number; bMs: number } | null }) =>
        useChessClock({
          enabled: true,
          baseMs: 180_000,
          incMs: 0,
          activeColor: 'w',
          running: true,
          sessionId: props.sessionId,
          initialTimes: props.initialTimes,
          onTimeout,
          nowFn: () => now,
        }),
      {
        initialProps: {
          sessionId: 1,
          initialTimes: null as { wMs: number; bMs: number } | null,
        },
      },
    );

    expect(result.current.times).toEqual({ wMs: 180_000, bMs: 180_000 });

    rerender({
      sessionId: 2,
      initialTimes: { wMs: 4_000, bMs: 95_000 },
    });

    expect(result.current.times).toEqual({ wMs: 4_000, bMs: 95_000 });

    act(() => {
      now = 9_500;
      vi.advanceTimersByTime(100);
    });
    expect(result.current.times.wMs).toBe(0);
    expect(onTimeout).toHaveBeenCalledTimes(1);
    expect(onTimeout).toHaveBeenCalledWith('w');
  });

  it('clears flagged state and continues cleanly after restoreTimes', () => {
    let now = 1000;
    const onTimeout = vi.fn();

    const { result } = renderHook(() =>
      useChessClock({
        enabled: true,
        baseMs: 10_000,
        incMs: 0,
        activeColor: 'w',
        running: true,
        sessionId: 1,
        onTimeout,
        nowFn: () => now,
      }),
    );

    // Trigger timeout.
    act(() => {
      now = 12_000;
      vi.advanceTimersByTime(100);
    });
    expect(result.current.times.wMs).toBe(0);
    expect(onTimeout).toHaveBeenCalledTimes(1);

    // Restore positive time -> unflagged and ticks from restored value.
    act(() => {
      result.current.restoreTimes({ wMs: 6_000, bMs: 8_000 });
    });
    expect(result.current.times).toEqual({ wMs: 6_000, bMs: 8_000 });

    act(() => {
      now = 13_500;
      vi.advanceTimersByTime(100);
    });
    expect(result.current.times.wMs).toBe(4_500);
    expect(result.current.times.bMs).toBe(8_000);
    expect(onTimeout).toHaveBeenCalledTimes(1);
  });
});
