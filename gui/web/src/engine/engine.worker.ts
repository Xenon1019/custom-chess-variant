/// <reference lib="webworker" />

import initWasm, {
  WasmSearcher,
  WasmTablebases,
  WasmTablebasesBuilder,
} from '../wasm-pkg/vanguard_wasm.js';
import type { EngineSlot, SearchInfo, SearchResult, TbProbeResult, TbStatus } from './types';
import type { TbMemoryFile, WorkerRequest, WorkerResponse } from './workerProtocol';

const EMPTY_TB_STATUS: TbStatus = {
  loaded: false,
  maxMen: 0,
  wdlTables: 0,
  dtzTables: 0,
  dtmTables: 0,
};

const PRELOAD_WDL_MAX_BYTES = 4_000_000;

let wasmInitPromise: Promise<void> | null = null;
const searchers: Partial<Record<EngineSlot, WasmSearcher>> = {};
let activeTb: WasmTablebases | null = null;
let messageQueue: Promise<void> = Promise.resolve();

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
  if (activeTb) {
    created.setTablebases(activeTb);
  }
  searchers[slot] = created;
  return created;
}

function post(msg: WorkerResponse): void {
  self.postMessage(msg);
}

function parseTbFileName(
  name: string,
): { stem: string; kind: 0 | 1 | 2; tag: 'w' | 'd' | 'm'; men: number } | null {
  const lower = name.toLowerCase();
  let kind: 0 | 1 | 2;
  let tag: 'w' | 'd' | 'm';
  let stem = '';
  if (lower.endsWith('.vtbw')) {
    kind = 0;
    tag = 'w';
    stem = name.slice(0, -5);
  } else if (lower.endsWith('.vtbd')) {
    kind = 1;
    tag = 'd';
    stem = name.slice(0, -5);
  } else if (lower.endsWith('.vtbm')) {
    kind = 2;
    tag = 'm';
    stem = name.slice(0, -5);
  } else {
    return null;
  }
  if (!stem.includes('v')) {
    return null;
  }
  // Material stems like KQvK (3 men), KQRvK (4 men), KRPvKR (5 men): men == letters minus 'v'.
  const men = stem.length - 1;
  if (men < 3 || men > 5) {
    return null;
  }
  return { stem, kind, tag, men };
}

function installTablebases(nextTb: WasmTablebases | null): TbStatus {
  const prev = activeTb;
  activeTb = nextTb;
  for (const searcher of Object.values(searchers)) {
    if (!searcher) {
      continue;
    }
    if (nextTb) {
      searcher.setTablebases(nextTb);
    } else {
      searcher.clearTablebases();
    }
  }
  if (prev) {
    prev.free();
  }
  if (!nextTb) {
    return { ...EMPTY_TB_STATUS };
  }
  return nextTb.status() as TbStatus;
}

async function handleLoadTablebases(
  memoryFiles: TbMemoryFile[],
  streamFiles: File[],
): Promise<TbStatus> {
  await ensureWasmInit();
  if (memoryFiles.length === 0 && streamFiles.length === 0) {
    return installTablebases(null);
  }

  const builder = new WasmTablebasesBuilder();
  const seenKeys = new Set<string>();
  const reader = typeof FileReaderSync === 'function' ? new FileReaderSync() : null;

  // Prefer streaming/local user files first so a user's 3-5m folder supersedes built-in 3m.
  for (const file of streamFiles) {
    const meta = parseTbFileName(file.name);
    if (!meta) {
      continue;
    }
    const key = `${meta.stem}:${meta.tag}`;
    if (seenKeys.has(key)) {
      continue;
    }

    const shouldPreload =
      ((meta.kind === 0 && meta.men <= 4) || (meta.kind === 2 && meta.men <= 3)) &&
      file.size <= PRELOAD_WDL_MAX_BYTES;
    try {
      if (shouldPreload || !reader) {
        if (!shouldPreload && file.size > 64_000_000) {
          continue;
        }
        const buf = reader ? reader.readAsArrayBuffer(file) : await file.arrayBuffer();
        builder.addMemoryTable(meta.kind, new Uint8Array(buf));
      } else {
        builder.addStreamTable(meta.kind, file.size, (offset: number, len: number) => {
          const slice = file.slice(offset, offset + len);
          const ab = reader.readAsArrayBuffer(slice);
          return new Uint8Array(ab);
        });
      }
      seenKeys.add(key);
    } catch {
      // Skip unreadable individual files so the rest of the folder still loads.
    }
  }

  for (const mem of memoryFiles) {
    const meta = parseTbFileName(mem.name);
    if (!meta) {
      continue;
    }
    const key = `${meta.stem}:${meta.tag}`;
    if (seenKeys.has(key)) {
      continue;
    }
    builder.addMemoryTable(meta.kind, mem.bytes);
    seenKeys.add(key);
  }

  if (seenKeys.size === 0) {
    builder.free();
    return installTablebases(null);
  }

  const built = builder.build();
  return installTablebases(built);
}

async function handleMessage(req: WorkerRequest): Promise<void> {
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

  if (req.type === 'loadTablebases') {
    try {
      const status = await handleLoadTablebases(req.memoryFiles, req.streamFiles);
      if (req.requestId !== 0) {
        post({ type: 'tbStatus', requestId: req.requestId, status });
      }
    } catch (err) {
      if (req.requestId !== 0) {
        const message = err instanceof Error ? err.message : String(err);
        post({ type: 'error', requestId: req.requestId, message });
      }
    }
    return;
  }

  if (req.type === 'probeTablebase') {
    try {
      await ensureWasmInit();
      const probe = activeTb
        ? ((activeTb.probe(req.startFen, req.uciMoves) as TbProbeResult | null | undefined) ?? null)
        : null;
      post({ type: 'tbProbe', requestId: req.requestId, probe });
    } catch {
      post({ type: 'tbProbe', requestId: req.requestId, probe: null });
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
}

self.onmessage = (event: MessageEvent<WorkerRequest>) => {
  const req = event.data;
  messageQueue = messageQueue
    .then(() => handleMessage(req))
    .catch(() => {
      // Individual message handlers report errors back to the main thread.
    });
};
