import type {
  EngineSlot,
  EvalMode,
  SearchInfo,
  SearchLimits,
  SearchResult,
  TbProbeResult,
  TbStatus,
} from './types';

export interface TbMemoryFile {
  name: string;
  bytes: Uint8Array;
}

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
    }
  | {
      type: 'loadTablebases';
      requestId: number;
      memoryFiles: TbMemoryFile[];
      streamFiles: File[];
    }
  | {
      type: 'probeTablebase';
      requestId: number;
      startFen: string;
      uciMoves: string[];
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
      type: 'tbStatus';
      requestId: number;
      status: TbStatus;
    }
  | {
      type: 'tbProbe';
      requestId: number;
      probe: TbProbeResult | null;
    }
  | {
      type: 'error';
      requestId: number;
      message: string;
    };
