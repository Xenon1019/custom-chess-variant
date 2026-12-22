import { useCallback, useEffect, useRef, useState } from 'react';

export interface UsePwaUpdateResult {
  updateAvailable: boolean;
  applyUpdate: () => void;
  dismissUpdate: () => void;
}

const defaultReload = (): void => {
  window.location.reload();
};

/**
 * Watches the browser's standard Service Worker registration for a waiting
 * update without importing `virtual:pwa-register`, preserving `injectRegister: 'auto'`
 * and offline Worker respawn safety under `registerType: 'prompt'`.
 */
export function usePwaUpdate(
  reloadFn: () => void = defaultReload,
): UsePwaUpdateResult {
  const [updateAvailable, setUpdateAvailable] = useState(false);
  const waitingRef = useRef<ServiceWorker | null>(null);
  const applyingRef = useRef(false);
  const reloadingRef = useRef(false);
  const controllerListenerRef = useRef<(() => void) | null>(null);
  const reloadFnRef = useRef(reloadFn);
  reloadFnRef.current = reloadFn;

  useEffect(() => {
    if (
      typeof navigator === 'undefined' ||
      !('serviceWorker' in navigator) ||
      typeof navigator.serviceWorker?.getRegistration !== 'function'
    ) {
      return;
    }

    const sw = navigator.serviceWorker;
    let cancelled = false;
    let registration: ServiceWorkerRegistration | undefined;
    let trackedInstalling: ServiceWorker | null = null;

    const markWaiting = (worker: ServiceWorker | null) => {
      if (cancelled || !worker) {
        return;
      }
      waitingRef.current = worker;
      setUpdateAvailable(true);
    };

    const handleInstallingStateChange = () => {
      if (
        trackedInstalling &&
        trackedInstalling.state === 'installed' &&
        sw.controller
      ) {
        markWaiting(trackedInstalling);
      }
    };

    const trackInstalling = (worker: ServiceWorker | null) => {
      if (trackedInstalling) {
        trackedInstalling.removeEventListener('statechange', handleInstallingStateChange);
      }
      trackedInstalling = worker;
      if (worker) {
        if (worker.state === 'installed' && sw.controller) {
          markWaiting(worker);
        } else {
          worker.addEventListener('statechange', handleInstallingStateChange);
        }
      }
    };

    const handleUpdateFound = () => {
      trackInstalling(registration?.installing ?? null);
    };

    const attachRegistration = (reg: ServiceWorkerRegistration) => {
      if (cancelled || registration) {
        return;
      }
      registration = reg;
      if (reg.waiting && sw.controller) {
        markWaiting(reg.waiting);
      } else if (reg.installing) {
        trackInstalling(reg.installing);
      }
      reg.addEventListener('updatefound', handleUpdateFound);
    };

    sw.getRegistration()
      .then((reg) => {
        if (cancelled) {
          return;
        }
        if (reg) {
          attachRegistration(reg);
          return;
        }
        if (sw.ready) {
          sw.ready
            .then((readyReg) => {
              if (readyReg) {
                attachRegistration(readyReg);
              }
            })
            .catch(() => {
              // Ignore ready promise errors.
            });
        }
      })
      .catch(() => {
        // Ignore registration query failures in unsupported/private contexts.
      });

    return () => {
      cancelled = true;
      if (registration) {
        registration.removeEventListener('updatefound', handleUpdateFound);
      }
      if (trackedInstalling) {
        trackedInstalling.removeEventListener('statechange', handleInstallingStateChange);
      }
      if (controllerListenerRef.current) {
        sw.removeEventListener('controllerchange', controllerListenerRef.current);
        controllerListenerRef.current = null;
      }
    };
  }, []);

  const applyUpdate = useCallback(() => {
    const waiting = waitingRef.current;
    if (!waiting) {
      return;
    }
    if (waiting.state === 'redundant') {
      waitingRef.current = null;
      setUpdateAvailable(false);
      return;
    }
    if (applyingRef.current) {
      return;
    }
    applyingRef.current = true;
    if (
      typeof navigator !== 'undefined' &&
      'serviceWorker' in navigator &&
      typeof navigator.serviceWorker?.addEventListener === 'function'
    ) {
      const sw = navigator.serviceWorker;
      const handleControllerChange = () => {
        sw.removeEventListener('controllerchange', handleControllerChange);
        controllerListenerRef.current = null;
        if (!reloadingRef.current) {
          reloadingRef.current = true;
          reloadFnRef.current();
        }
      };
      controllerListenerRef.current = handleControllerChange;
      sw.addEventListener('controllerchange', handleControllerChange);
    }
    waiting.postMessage({ type: 'SKIP_WAITING' });
  }, []);

  const dismissUpdate = useCallback(() => {
    setUpdateAvailable(false);
  }, []);

  return {
    updateAvailable,
    applyUpdate,
    dismissUpdate,
  };
}
