/// <reference lib="webworker" />

import initWasm, { WasmSearcher } from '../wasm-pkg/vanguard_wasm.js';
import type { EngineSlot, SearchInfo, SearchResult } from './types';
import type { WorkerRequest, WorkerResponse } from './workerProtocol';

let wasmInitPromise: Promise<void> | null = null;
const searchers: Partial<Record<EngineSlot, WasmSearcher>> = {};

async function ensureWasmInit(): Promise<void> {
  if (!wasmInitPromise) {
    wasmInitPromise = initWasm()
      .then(() => undefined)
      .catch((err) => {
        wasmInitPromise = null;
        throw err;
      });
  }
  return wasmInitPromise;
}

async function ensureSearcher(slot: EngineSlot = 'default'): Promise<WasmSearcher> {
  await ensureWasmInit();
  const existing = searchers[slot];
  if (existing) {
    return existing;
  }
  // Keep combined hash memory budget at 16 MB (default 16 MB; white/black 8 MB each).
  const hashMb = slot === 'default' ? 16 : 8;
  const created = new WasmSearcher(hashMb);
  searchers[slot] = created;
  return created;
}

function post(msg: WorkerResponse): void {
  self.postMessage(msg);
}

self.onmessage = async (event: MessageEvent<WorkerRequest>) => {
  const req = event.data;

  if (req.type === 'clearHash') {
    try {
      await ensureWasmInit();
      for (const searcher of Object.values(searchers)) {
        searcher?.clearHash();
      }
    } catch {
      // Next search will retry initialization.
    }
    return;
  }

  try {
    const searcher = await ensureSearcher(req.engineSlot ?? 'default');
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
