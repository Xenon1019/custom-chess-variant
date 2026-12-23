import type { EngineSlot, EvalMode, SearchInfo, SearchLimits, SearchResult } from './types';

export type WorkerRequest =
  | {
      type: 'search';
      requestId: number;
      startFen: string;
      uciMoves: string[];
      limits: SearchLimits;
      evalMode: EvalMode;
      multiPv?: number;
      engineSlot?: EngineSlot;
    }
  | {
      type: 'clearHash';
    };

export type WorkerResponse =
  | {
      type: 'info';
      requestId: number;
      info: SearchInfo;
    }
  | {
      type: 'result';
      requestId: number;
      result: SearchResult;
    }
  | {
      type: 'error';
      requestId: number;
      message: string;
    };
