import initWasm, {
  inspectPosition as wasmInspectPosition,
  parseMoveSequence as wasmParseMoveSequence,
  startposFen as wasmStartposFen,
  staticEval as wasmStaticEval,
} from '../wasm-pkg/vanguard_wasm.js';
import type { EngineAdapter, SearchOptions } from './adapter';
import type {
  EvalMode,
  ParsedMoves,
  PositionSnapshot,
  SearchInfo,
  SearchResult,
  TbProbeResult,
  TbStatus,
} from './types';
import type { TbMemoryFile, WorkerRequest, WorkerResponse } from './workerProtocol';

export interface WasmRulesApi {
  init: () => Promise<void>;
  startposFen: () => string;
  inspectPosition: (startFen: string, uciMoves: string[]) => PositionSnapshot;
  parseMoveSequence: (startFen: string, text: string) => ParsedMoves;
  staticEval: (startFen: string, uciMoves: string[], useNnue: boolean) => number;
}

const EMPTY_TB_STATUS: TbStatus = {
  loaded: false,
  maxMen: 0,
  wdlTables: 0,
  dtzTables: 0,
  dtmTables: 0,
};

function summarizeMemoryTables(files: TbMemoryFile[]): TbStatus {
  let wdlTables = 0;
  let dtzTables = 0;
  let dtmTables = 0;
  let maxMen = 0;
  for (const f of files) {
    const lower = f.name.toLowerCase();
    const isWdl = lower.endsWith('.vtbw');
    const isDtz = lower.endsWith('.vtbd');
    const isDtm = lower.endsWith('.vtbm');
    if (!isWdl && !isDtz && !isDtm) {
      continue;
    }
    const stem = f.name.slice(0, -5);
    if (!stem.includes('v')) {
      continue;
    }
    const men = stem.length - 1;
    if (men < 3 || men > 5) {
      continue;
    }
    if (isWdl) {
      wdlTables += 1;
      if (men > maxMen) {
        maxMen = men;
      }
    } else if (isDtz) {
      dtzTables += 1;
    } else {
      dtmTables += 1;
    }
  }
  return {
    loaded: wdlTables > 0,
    maxMen,
    wdlTables,
    dtzTables,
    dtmTables,
  };
}

const defaultRulesApi: WasmRulesApi = {
  init: async () => {
    await initWasm();
  },
  startposFen: () => wasmStartposFen(),
  inspectPosition: (startFen, uciMoves) =>
    wasmInspectPosition(startFen, uciMoves) as PositionSnapshot,
  parseMoveSequence: (startFen, text) => wasmParseMoveSequence(startFen, text) as ParsedMoves,
  staticEval: (startFen, uciMoves, useNnue) => wasmStaticEval(startFen, uciMoves, useNnue),
};

function defaultWorkerFactory(): Worker {
  return new Worker(new URL('./engine.worker.ts', import.meta.url), { type: 'module' });
}

async function fetchBuiltinTb3(): Promise<TbMemoryFile[]> {
  if (typeof fetch !== 'function') {
    return [];
  }
  const baseUrl = import.meta.env.BASE_URL ?? './';
  const manifestUrl = `${baseUrl}tb3/manifest.json`;
  const resp = await fetch(manifestUrl);
  if (!resp.ok) {
    return [];
  }
  const manifest = (await resp.json()) as { files?: unknown };
  if (!Array.isArray(manifest.files)) {
    return [];
  }
  const results: TbMemoryFile[] = [];
  await Promise.all(
    manifest.files.map(async (entry) => {
      if (typeof entry !== 'string') {
        return;
      }
      const fileResp = await fetch(`${baseUrl}tb3/${entry}`);
      if (!fileResp.ok) {
        return;
      }
      const buf = await fileResp.arrayBuffer();
      results.push({ name: entry, bytes: new Uint8Array(buf) });
    }),
  );
  return results;
}

interface PendingSearch {
  requestId: number;
  resolve: (result: SearchResult | null) => void;
  reject: (err: Error) => void;
  onInfo?: (info: SearchInfo) => void;
}

interface PendingControl {
  kind: 'tbStatus' | 'tbProbe';
  resolve: (value: unknown) => void;
  reject: (err: Error) => void;
}

/**
 * Dual-path adapter:
 * - Fast rules/legality queries execute synchronously on the main thread (never blocked by search).
 * - Search & tablebase streaming run inside a dedicated Web Worker, streaming info via postMessage
 *   and cancelling via worker termination + respawn (zero SharedArrayBuffer / COOP-COEP dependency).
 */
export class WasmWorkerAdapter implements EngineAdapter {
  private readonly rules: WasmRulesApi;
  private readonly workerFactory: () => Worker;
  private initPromise: Promise<void> | null = null;
  private worker: Worker | null = null;
  private disposed = false;
  private nextRequestId = 1;
  private activeRequestId = 0;
  private pending: PendingSearch | null = null;
  private pendingControl = new Map<number, PendingControl>();
  private builtinTb3: TbMemoryFile[] = [];
  private userTbFiles: File[] | null = null;
  private tbStatus: TbStatus = { ...EMPTY_TB_STATUS };

  constructor(
    workerFactory: () => Worker = defaultWorkerFactory,
    rules: WasmRulesApi = defaultRulesApi,
  ) {
    this.workerFactory = workerFactory;
    this.rules = rules;
  }

  async init(): Promise<void> {
    if (!this.initPromise) {
      this.initPromise = this.rules
        .init()
        .then(async () => {
          try {
            this.builtinTb3 = await fetchBuiltinTb3();
          } catch {
            this.builtinTb3 = [];
          }
          if (this.builtinTb3.length > 0 && !this.userTbFiles) {
            this.tbStatus = summarizeMemoryTables(this.builtinTb3);
          }
          if (!this.disposed) {
            this.ensureWorker();
          }
        })
        .catch((err) => {
          this.initPromise = null;
          throw err;
        });
    }
    return this.initPromise;
  }

  startposFen(): string {
    return this.rules.startposFen();
  }

  inspectPosition(startFen: string, uciMoves: string[]): PositionSnapshot {
    return this.rules.inspectPosition(startFen, uciMoves);
  }

  parseMoveSequence(startFen: string, text: string): ParsedMoves {
    return this.rules.parseMoveSequence(startFen, text);
  }

  staticEval(startFen: string, uciMoves: string[], evalMode: EvalMode): number {
    return this.rules.staticEval(startFen, uciMoves, evalMode === 'nnue');
  }

  getTablebaseStatus(): TbStatus {
    return this.tbStatus;
  }

  async loadTablebaseFiles(files: File[]): Promise<TbStatus> {
    if (this.disposed) {
      return { ...EMPTY_TB_STATUS };
    }
    const filtered = files.filter((f) => {
      const lower = f.name.toLowerCase();
      return lower.endsWith('.vtbw') || lower.endsWith('.vtbd') || lower.endsWith('.vtbm');
    });
    this.userTbFiles = filtered.length > 0 ? filtered : null;
    this.cancelPending(false);
    const status = await this.sendLoadTablebases();
    this.tbStatus = status;
    return status;
  }

  async resetTablebasesToBuiltin(): Promise<TbStatus> {
    if (this.disposed) {
      return { ...EMPTY_TB_STATUS };
    }
    this.userTbFiles = null;
    this.cancelPending(false);
    const status = await this.sendLoadTablebases();
    this.tbStatus = status;
    return status;
  }

  probeTablebase(startFen: string, uciMoves: string[]): Promise<TbProbeResult | null> {
    if (this.disposed || this.pending) {
      return Promise.resolve(null);
    }
    const requestId = this.nextRequestId++;
    const worker = this.ensureWorker();
    return new Promise<TbProbeResult | null>((resolve, reject) => {
      this.pendingControl.set(requestId, {
        kind: 'tbProbe',
        resolve: (v) => resolve((v as TbProbeResult | null) ?? null),
        reject,
      });
      const req: WorkerRequest = {
        type: 'probeTablebase',
        requestId,
        startFen,
        uciMoves,
      };
      worker.postMessage(req);
    });
  }

  startSearch(options: SearchOptions): Promise<SearchResult | null> {
    if (this.disposed) {
      return Promise.resolve(null);
    }

    if (this.pending) {
      this.cancelSearch();
    }

    const requestId = this.nextRequestId++;
    this.activeRequestId = requestId;
    const worker = this.ensureWorker();

    return new Promise<SearchResult | null>((resolve, reject) => {
      this.pending = {
        requestId,
        resolve,
        reject,
        onInfo: options.onInfo,
      };
      const req: WorkerRequest = {
        type: 'search',
        requestId,
        startFen: options.startFen,
        uciMoves: options.uciMoves,
        limits: options.limits,
        evalMode: options.evalMode,
        multiPv: options.multiPv,
        engineSlot: options.engineSlot,
      };
      worker.postMessage(req);
    });
  }

  cancelSearch(): void {
    this.cancelPending(true);
  }

  private cancelPending(respawn: boolean): void {
    const current = this.pending;
    if (!current) {
      return;
    }
    this.activeRequestId = this.nextRequestId++;
    this.pending = null;
    this.terminateWorker();
    current.resolve(null);

    if (respawn && !this.disposed) {
      this.ensureWorker();
    }
  }

  clearHash(): void {
    if (this.disposed) {
      return;
    }
    const req: WorkerRequest = { type: 'clearHash' };
    this.ensureWorker().postMessage(req);
  }

  dispose(): void {
    this.disposed = true;
    this.activeRequestId = this.nextRequestId++;
    const current = this.pending;
    this.pending = null;
    this.terminateWorker();
    if (current) {
      current.resolve(null);
    }
  }

  private buildLoadTbMessage(requestId: number): WorkerRequest {
    return {
      type: 'loadTablebases',
      requestId,
      memoryFiles: this.builtinTb3,
      streamFiles: this.userTbFiles ?? [],
    };
  }

  private sendLoadTablebases(): Promise<TbStatus> {
    const requestId = this.nextRequestId++;
    const worker = this.ensureWorker(true);
    return new Promise<TbStatus>((resolve, reject) => {
      this.pendingControl.set(requestId, {
        kind: 'tbStatus',
        resolve: (v) => resolve(v as TbStatus),
        reject,
      });
      worker.postMessage(this.buildLoadTbMessage(requestId));
    });
  }

  private terminateWorker(): void {
    const worker = this.worker;
    if (!worker) {
      return;
    }
    this.worker = null;
    worker.onmessage = null;
    worker.onerror = null;
    worker.terminate();

    if (this.pendingControl.size > 0) {
      for (const entry of this.pendingControl.values()) {
        if (entry.kind === 'tbProbe') {
          entry.resolve(null);
        } else {
          entry.resolve({ ...this.tbStatus });
        }
      }
      this.pendingControl.clear();
    }
  }

  private ensureWorker(skipAutoLoad = false): Worker {
    if (this.worker) {
      return this.worker;
    }
    const worker = this.workerFactory();
    worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
      if (this.worker !== worker) {
        return;
      }
      const msg = event.data;
      if (!msg) {
        return;
      }

      const control = this.pendingControl.get(msg.requestId);
      if (control) {
        this.pendingControl.delete(msg.requestId);
        if (msg.type === 'tbStatus') {
          this.tbStatus = msg.status;
          control.resolve(msg.status);
        } else if (msg.type === 'tbProbe') {
          control.resolve(msg.probe);
        } else if (msg.type === 'error') {
          control.reject(new Error(msg.message));
        }
        return;
      }

      if (msg.requestId !== this.activeRequestId) {
        return;
      }
      const pending = this.pending;
      if (!pending || pending.requestId !== msg.requestId) {
        return;
      }
      if (msg.type === 'info') {
        pending.onInfo?.(msg.info);
        return;
      }
      this.pending = null;
      if (msg.type === 'result') {
        pending.resolve(msg.result);
      } else if (msg.type === 'error') {
        pending.reject(new Error(msg.message));
      }
    };
    worker.onerror = (event) => {
      if (this.worker !== worker) {
        return;
      }
      const pending = this.pending;
      this.pending = null;
      this.terminateWorker();
      if (pending) {
        pending.reject(new Error(event.message || 'Search worker failed'));
      }
    };
    this.worker = worker;

    // Re-sync active tablebases immediately whenever a fresh Worker spawns (initial or after cancelSearch).
    if (
      !skipAutoLoad &&
      (this.builtinTb3.length > 0 || (this.userTbFiles && this.userTbFiles.length > 0))
    ) {
      worker.postMessage(this.buildLoadTbMessage(0));
    }

    return worker;
  }
}
