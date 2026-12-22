import { act, renderHook, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { usePwaUpdate } from '../usePwaUpdate';

interface FakeWorker {
  state: ServiceWorkerState;
  postMessage: ReturnType<typeof vi.fn>;
  addEventListener: (type: string, cb: () => void) => void;
  removeEventListener: (type: string, cb: () => void) => void;
  emitState: (state: ServiceWorkerState) => void;
}

function createFakeWorker(initialState: ServiceWorkerState = 'installing'): FakeWorker {
  const listeners = new Map<string, Set<() => void>>();
  const worker: FakeWorker = {
    state: initialState,
    postMessage: vi.fn(),
    addEventListener: (type, cb) => {
      if (!listeners.has(type)) listeners.set(type, new Set());
      listeners.get(type)!.add(cb);
    },
    removeEventListener: (type, cb) => {
      listeners.get(type)?.delete(cb);
    },
    emitState: (next) => {
      worker.state = next;
      for (const cb of listeners.get('statechange') ?? []) cb();
    },
  };
  return worker;
}

function mockServiceWorker(opts: {
  controller?: object | null;
  waiting?: FakeWorker | null;
  installing?: FakeWorker | null;
  initialRegUndefined?: boolean;
}) {
  const regListeners = new Map<string, Set<() => void>>();
  const swListeners = new Map<string, Set<() => void>>();
  const reg = {
    waiting: opts.waiting ?? null,
    installing: opts.installing ?? null,
    addEventListener: (type: string, cb: () => void) => {
      if (!regListeners.has(type)) regListeners.set(type, new Set());
      regListeners.get(type)!.add(cb);
    },
    removeEventListener: (type: string, cb: () => void) => {
      regListeners.get(type)?.delete(cb);
    },
    emitUpdateFound: (worker: FakeWorker) => {
      reg.installing = worker;
      for (const cb of regListeners.get('updatefound') ?? []) cb();
    },
  };

  const sw = {
    controller: opts.controller ?? null,
    getRegistration: vi.fn().mockResolvedValue(opts.initialRegUndefined ? undefined : reg),
    ready: Promise.resolve(reg),
    addEventListener: (type: string, cb: () => void) => {
      if (!swListeners.has(type)) swListeners.set(type, new Set());
      swListeners.get(type)!.add(cb);
    },
    removeEventListener: (type: string, cb: () => void) => {
      swListeners.get(type)?.delete(cb);
    },
    emitControllerChange: () => {
      for (const cb of Array.from(swListeners.get('controllerchange') ?? [])) cb();
    },
  };

  Object.defineProperty(navigator, 'serviceWorker', {
    configurable: true,
    value: sw,
  });

  return { reg, sw };
}

describe('usePwaUpdate', () => {
  const originalDescriptor = Object.getOwnPropertyDescriptor(navigator, 'serviceWorker');

  afterEach(() => {
    if (originalDescriptor) {
      Object.defineProperty(navigator, 'serviceWorker', originalDescriptor);
    } else {
      delete (navigator as { serviceWorker?: unknown }).serviceWorker;
    }
  });

  it('detects an already-waiting SW, posts SKIP_WAITING, and reloads once on controllerchange', async () => {
    const waiting = createFakeWorker('installed');
    const { sw } = mockServiceWorker({ controller: {}, waiting });
    const reload = vi.fn();

    const { result } = renderHook(() => usePwaUpdate(reload));

    await waitFor(() => {
      expect(result.current.updateAvailable).toBe(true);
    });

    act(() => {
      result.current.applyUpdate();
      result.current.applyUpdate(); // duplicate click ignored
    });
    expect(waiting.postMessage).toHaveBeenCalledTimes(1);
    expect(waiting.postMessage).toHaveBeenCalledWith({ type: 'SKIP_WAITING' });
    expect(reload).not.toHaveBeenCalled();

    act(() => {
      sw.emitControllerChange();
      sw.emitControllerChange();
    });
    expect(reload).toHaveBeenCalledTimes(1);
  });

  it('detects updatefound -> installed worker and supports dismiss without SKIP_WAITING', async () => {
    const { reg } = mockServiceWorker({ controller: {}, waiting: null });
    const reload = vi.fn();

    const { result } = renderHook(() => usePwaUpdate(reload));
    await waitFor(() => {
      expect(result.current.updateAvailable).toBe(false);
    });

    const installing = createFakeWorker('installing');
    act(() => {
      reg.emitUpdateFound(installing);
    });
    expect(result.current.updateAvailable).toBe(false);

    act(() => {
      installing.emitState('installed');
    });
    expect(result.current.updateAvailable).toBe(true);

    act(() => {
      result.current.dismissUpdate();
    });
    expect(result.current.updateAvailable).toBe(false);
    expect(installing.postMessage).not.toHaveBeenCalled();
    expect(reload).not.toHaveBeenCalled();
  });

  it('no-ops gracefully when navigator.serviceWorker is unavailable', () => {
    delete (navigator as { serviceWorker?: unknown }).serviceWorker;
    const { result } = renderHook(() => usePwaUpdate(vi.fn()));
    expect(result.current.updateAvailable).toBe(false);
    expect(() => result.current.applyUpdate()).not.toThrow();
    expect(() => result.current.dismissUpdate()).not.toThrow();
  });

  it('suppresses prompt on initial install (no controller), falls back to ready, and tracks pre-existing installing worker', async () => {
    // 1. Initial install (controller: null) must NOT show update banner.
    const firstWaiting = createFakeWorker('installed');
    mockServiceWorker({ controller: null, waiting: firstWaiting });
    const first = renderHook(() => usePwaUpdate(vi.fn()));
    await waitFor(() => {
      expect(first.result.current.updateAvailable).toBe(false);
    });
    first.unmount();

    // 2. getRegistration() -> undefined falls back to sw.ready and tracks pre-existing installing worker.
    const installing = createFakeWorker('installing');
    mockServiceWorker({
      controller: {},
      installing,
      initialRegUndefined: true,
    });
    const second = renderHook(() => usePwaUpdate(vi.fn()));
    await waitFor(() => {
      expect(second.result.current.updateAvailable).toBe(false);
    });
    act(() => {
      installing.emitState('installed');
    });
    expect(second.result.current.updateAvailable).toBe(true);
  });

  it('dismisses cleanly if waiting worker becomes redundant before applyUpdate', async () => {
    const waiting = createFakeWorker('installed');
    mockServiceWorker({ controller: {}, waiting });
    const { result } = renderHook(() => usePwaUpdate(vi.fn()));
    await waitFor(() => {
      expect(result.current.updateAvailable).toBe(true);
    });
    waiting.state = 'redundant';
    act(() => {
      result.current.applyUpdate();
    });
    expect(result.current.updateAvailable).toBe(false);
    expect(waiting.postMessage).not.toHaveBeenCalled();
  });
});
