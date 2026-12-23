import { describe, expect, it, vi } from 'vitest';
import type { SearchInfo, SearchResult } from '../types';
import { WasmWorkerAdapter, type WasmRulesApi } from '../wasmWorkerAdapter';
import type { WorkerRequest, WorkerResponse } from '../workerProtocol';

class FakeWorker {
  onmessage: ((ev: MessageEvent<WorkerResponse>) => void) | null = null;
  onerror: ((ev: ErrorEvent) => void) | null = null;
  posted: WorkerRequest[] = [];
  terminated = false;

  postMessage(msg: WorkerRequest): void {
    this.posted.push(msg);
  }

  terminate(): void {
    this.terminated = true;
  }

  emit(data: WorkerResponse): void {
    this.onmessage?.({ data } as MessageEvent<WorkerResponse>);
  }
}

function makeRulesStub(): WasmRulesApi {
  return {
    init: vi.fn(async () => {}),
    startposFen: vi.fn(() => 'startpos'),
    inspectPosition: vi.fn(),
    parseMoveSequence: vi.fn(),
    staticEval: vi.fn(() => 0),
  };
}

describe('WasmWorkerAdapter', () => {
  it('filters stale requestId messages and resolves current search', async () => {
    const workers: FakeWorker[] = [];
    const adapter = new WasmWorkerAdapter(
      () => {
        const w = new FakeWorker();
        workers.push(w);
        return w as unknown as Worker;
      },
      makeRulesStub(),
    );

    await adapter.init();
    expect(workers).toHaveLength(1);

    const onInfo = vi.fn();
    const promise = adapter.startSearch({
      startFen: 'startpos',
      uciMoves: [],
      limits: { maxDepth: 4 },
      evalMode: 'nnue',
      multiPv: 3,
      onInfo,
    });

    const req = workers[0].posted[0];
    expect(req.type).toBe('search');
    if (req.type !== 'search') return;
    expect(req.multiPv).toBe(3);

    const fakeInfo: SearchInfo = {
      depth: 2,
      seldepth: 3,
      multipv: 1,
      scoreCp: 40,
      mateMoves: null,
      nodes: 100,
      timeMs: 5,
      nps: 20000,
      hashfull: 1,
      pvUci: ['d2d3'],
      pvSan: ['d3'],
    };

    // Stale message with mismatched requestId must be ignored.
    workers[0].emit({ type: 'info', requestId: req.requestId + 99, info: fakeInfo });
    expect(onInfo).not.toHaveBeenCalled();

    workers[0].emit({ type: 'info', requestId: req.requestId, info: fakeInfo });
    expect(onInfo).toHaveBeenCalledWith(fakeInfo);

    const fakeResult: SearchResult = {
      bestMoveUci: 'd2d3',
      bestMoveSan: 'd3',
      scoreCp: 40,
      mateMoves: null,
      depth: 4,
      seldepth: 5,
      nodes: 500,
      timeMs: 12,
      pvUci: ['d2d3'],
      pvSan: ['d3'],
      pvLines: [
        {
          multipv: 1,
          scoreCp: 40,
          mateMoves: null,
          pvUci: ['d2d3'],
          pvSan: ['d3'],
        },
      ],
    };
    workers[0].emit({ type: 'result', requestId: req.requestId, result: fakeResult });
    await expect(promise).resolves.toEqual(fakeResult);
  });

  it('terminates and respawns worker on cancelSearch and resolves null', async () => {
    const workers: FakeWorker[] = [];
    const adapter = new WasmWorkerAdapter(
      () => {
        const w = new FakeWorker();
        workers.push(w);
        return w as unknown as Worker;
      },
      makeRulesStub(),
    );

    await adapter.init();
    const pending = adapter.startSearch({
      startFen: 'startpos',
      uciMoves: [],
      limits: { maxDepth: 10 },
      evalMode: 'nnue',
      engineSlot: 'white',
    });

    expect(workers[0].posted[0]).toMatchObject({
      type: 'search',
      engineSlot: 'white',
    });

    adapter.cancelSearch();
    await expect(pending).resolves.toBeNull();
    expect(workers[0].terminated).toBe(true);
    expect(workers).toHaveLength(2);

    adapter.clearHash();
    expect(workers[1].posted).toEqual([{ type: 'clearHash' }]);

    // Idle cancel keeps the worker alive without wiping TT.
    adapter.cancelSearch();
    expect(workers[1].terminated).toBe(false);
    expect(workers).toHaveLength(2);

    adapter.dispose();
    expect(workers[1].terminated).toBe(true);
  });
});
