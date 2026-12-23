import initWasm, {
  inspectPosition as wasmInspectPosition,
  parseMoveSequence as wasmParseMoveSequence,
  startposFen as wasmStartposFen,
  staticEval as wasmStaticEval,
} from '../wasm-pkg/vanguard_wasm.js';
import type { EngineAdapter, SearchOptions } from './adapter';
import type { EvalMode, ParsedMoves, PositionSnapshot, SearchInfo, SearchResult } from './types';
import type { WorkerRequest, WorkerResponse } from './workerProtocol';

export interface WasmRulesApi {
  init: () => Promise<void>;
  startposFen: () => string;
  inspectPosition: (startFen: string, uciMoves: string[]) => PositionSnapshot;
  parseMoveSequence: (startFen: string, text: string) => ParsedMoves;
  staticEval: (startFen: string, uciMoves: string[], useNnue: boolean) => number;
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

interface PendingSearch {
  requestId: number;
  resolve: (result: SearchResult | null) => void;
  reject: (err: Error) => void;
  onInfo?: (info: SearchInfo) => void;
}

/**
 * Dual-path adapter:
 * - Fast rules/legality queries execute synchronously on the main thread (never blocked by search).
 * - Search runs inside a dedicated Web Worker, streaming info via postMessage and cancelling via
 *   worker termination + respawn (zero SharedArrayBuffer / COOP-COEP dependency).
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
        .then(() => {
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
    const current = this.pending;
    if (!current) {
      return;
    }
    this.activeRequestId = this.nextRequestId++;
    this.pending = null;
    this.terminateWorker();
    current.resolve(null);

    if (!this.disposed) {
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

  private terminateWorker(): void {
    const worker = this.worker;
    if (!worker) {
      return;
    }
    this.worker = null;
    worker.onmessage = null;
    worker.onerror = null;
    worker.terminate();
  }

  private ensureWorker(): Worker {
    if (this.worker) {
      return this.worker;
    }
    const worker = this.workerFactory();
    worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
      if (this.worker !== worker) {
        return;
      }
      const msg = event.data;
      if (!msg || msg.requestId !== this.activeRequestId) {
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
      } else {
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
    return worker;
  }
}
