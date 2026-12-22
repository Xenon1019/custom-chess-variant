/// <reference lib="webworker" />

import initWasm, { WasmSearcher } from '../wasm-pkg/vanguard_wasm.js';
import type { SearchInfo, SearchResult } from './types';
import type { WorkerRequest, WorkerResponse } from './workerProtocol';

let searcherPromise: Promise<WasmSearcher> | null = null;

async function ensureSearcher(): Promise<WasmSearcher> {
  if (!searcherPromise) {
    searcherPromise = initWasm()
      .then(() => new WasmSearcher(16))
      .catch((err) => {
        searcherPromise = null;
        throw err;
      });
  }
  return searcherPromise;
}

function post(msg: WorkerResponse): void {
  self.postMessage(msg);
}

self.onmessage = async (event: MessageEvent<WorkerRequest>) => {
  const req = event.data;

  if (req.type === 'clearHash') {
    try {
      const searcher = await ensureSearcher();
      searcher.clearHash();
    } catch {
      // Next search will retry initialization.
    }
    return;
  }

  try {
    const searcher = await ensureSearcher();
    const useNnue = req.evalMode === 'nnue';
    const rawMultiPv = req.multiPv ?? 1;
    const multiPv =
      typeof rawMultiPv === 'number' && Number.isFinite(rawMultiPv)
        ? Math.max(1, Math.round(rawMultiPv))
        : 1;
    const result = searcher.search(
      req.startFen,
      req.uciMoves,
      req.limits,
      useNnue,
      (info: SearchInfo) => {
        post({ type: 'info', requestId: req.requestId, info });
      },
      multiPv,
    ) as SearchResult;
    post({ type: 'result', requestId: req.requestId, result });
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    post({ type: 'error', requestId: req.requestId, message });
  }
};
