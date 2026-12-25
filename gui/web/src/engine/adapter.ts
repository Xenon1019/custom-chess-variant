import type {
  EngineSlot,
  EvalMode,
  ParsedMoves,
  PositionSnapshot,
  SearchInfo,
  SearchLimits,
  SearchResult,
  TbProbeResult,
  TbStatus,
} from './types';

export interface SearchOptions {
  startFen: string;
  uciMoves: string[];
  limits: SearchLimits;
  evalMode: EvalMode;
  multiPv?: number;
  engineSlot?: EngineSlot;
  onInfo?: (info: SearchInfo) => void;
}

/**
 * Pluggable backend interface isolating UI components from WASM or any future native transport.
 */
export interface EngineAdapter {
  init(): Promise<void>;
  startposFen(): string;
  inspectPosition(startFen: string, uciMoves: string[]): PositionSnapshot;
  parseMoveSequence(startFen: string, text: string): ParsedMoves;
  staticEval(startFen: string, uciMoves: string[], evalMode: EvalMode): number;
  startSearch(options: SearchOptions): Promise<SearchResult | null>;
  cancelSearch(): void;
  clearHash(): void;
  dispose(): void;
  loadTablebaseFiles?(files: File[]): Promise<TbStatus>;
  resetTablebasesToBuiltin?(): Promise<TbStatus>;
  getTablebaseStatus?(): TbStatus;
  probeTablebase?(startFen: string, uciMoves: string[]): Promise<TbProbeResult | null>;
}
