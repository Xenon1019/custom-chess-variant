export type { EngineAdapter, SearchOptions } from './adapter';
export type {
  ColorCode,
  DrawReason,
  EvalMode,
  GameStatusDto,
  LegalMoveDto,
  ParsedMoves,
  PieceDto,
  PieceType,
  PositionSnapshot,
  PvLine,
  SearchInfo,
  SearchLimits,
  SearchPvLine,
  SearchResult,
  TbProbeResult,
  TbStatus,
  TbWdlCode,
} from './types';
export { WasmWorkerAdapter } from './wasmWorkerAdapter';

import type { EngineAdapter } from './adapter';
import { WasmWorkerAdapter } from './wasmWorkerAdapter';

export function createWasmEngineAdapter(): EngineAdapter {
  return new WasmWorkerAdapter();
}
