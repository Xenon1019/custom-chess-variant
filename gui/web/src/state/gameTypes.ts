import type { ColorCode, EvalMode, GameStatusDto } from '../engine';
import type { BoardThemeId } from '../theme/boardThemes';
import type { PieceSetId } from '../theme/pieceSets';
import type { VariationTree } from './variationTree';

export type GameMode = 'play_ai' | 'pass_and_play' | 'analysis' | 'ai_vs_ai';
export type SideChoice = 'w' | 'b' | 'random';
export type NotationMode = 'san' | 'uci';
export type StrengthPreset = 'fast' | 'medium' | 'strong' | 'custom';
export type CustomLimitMode = 'depth' | 'movetime';
export type TimeControlPresetId = 'unlimited' | '3+2' | '5+0' | '10+5' | 'custom';

export interface TimeControlConfig {
  preset: TimeControlPresetId;
  baseMs: number;
  incMs: number;
}

export interface EngineConfig {
  strength: StrengthPreset;
  customLimitMode: CustomLimitMode;
  customDepth: number;
  customMovetimeMs: number;
  evalMode: EvalMode;
}

export interface EngineMatchConfig {
  white: EngineConfig;
  black: EngineConfig;
  moveDelayMs: number;
}

export const DEFAULT_MATCH_MOVE_DELAY_MS = 350;
export const MATCH_MOVE_DELAY_OPTIONS = [0, 250, 350, 500, 1000] as const;

export type TerminationOverride =
  | null
  | { kind: 'resign'; winner: ColorCode }
  | { kind: 'timeout'; winner: ColorCode };

export type EffectiveOutcome =
  | GameStatusDto
  | { kind: 'resign'; winner: ColorCode }
  | { kind: 'timeout'; winner: ColorCode };

export interface ClockTimes {
  wMs: number;
  bMs: number;
}

export const MIN_ANALYSIS_MULTI_PV = 1;
export const MAX_ANALYSIS_MULTI_PV = 5;
export const DEFAULT_ANALYSIS_MULTI_PV = 3;

export interface GameState {
  mode: GameMode;
  startFen: string;
  moves: string[];
  viewPly: number;
  tree: VariationTree;
  lineTipId: number;
  humanColor: ColorCode;
  sideChoice: SideChoice;
  engineConfig: EngineConfig;
  engineMatchConfig: EngineMatchConfig;
  timeControl: TimeControlConfig;
  notation: NotationMode;
  flipped: boolean;
  themeId: BoardThemeId;
  pieceSetId: PieceSetId;
  soundMuted: boolean;
  autoFlipPassAndPlay: boolean;
  analysisMultiPv: number;
  analysisRunning: boolean;
  aiMatchRunning: boolean;
  terminationOverride: TerminationOverride;
  restoredClockTimes: ClockTimes | null;
  gameSessionId: number;
}

export const TIME_CONTROL_PRESETS: Record<
  Exclude<TimeControlPresetId, 'custom'>,
  TimeControlConfig
> = {
  unlimited: { preset: 'unlimited', baseMs: 0, incMs: 0 },
  '3+2': { preset: '3+2', baseMs: 3 * 60 * 1000, incMs: 2 * 1000 },
  '5+0': { preset: '5+0', baseMs: 5 * 60 * 1000, incMs: 0 },
  '10+5': { preset: '10+5', baseMs: 10 * 60 * 1000, incMs: 5 * 1000 },
};

export const DEFAULT_ENGINE_CONFIG: EngineConfig = {
  strength: 'medium',
  customLimitMode: 'depth',
  customDepth: 6,
  customMovetimeMs: 1000,
  evalMode: 'nnue',
};

export const DEFAULT_ENGINE_MATCH_CONFIG: EngineMatchConfig = {
  white: { ...DEFAULT_ENGINE_CONFIG, evalMode: 'nnue' },
  black: { ...DEFAULT_ENGINE_CONFIG, evalMode: 'hce' },
  moveDelayMs: DEFAULT_MATCH_MOVE_DELAY_MS,
};

export const DEFAULT_TIME_CONTROL: TimeControlConfig = TIME_CONTROL_PRESETS.unlimited;

export interface AnalysisStats {
  depth: number;
  seldepth: number;
  nodes: number;
  nps: number;
  timeMs: number;
  hashfull: number;
  tbHits?: number;
}
