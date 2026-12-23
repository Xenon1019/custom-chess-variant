import type { ColorCode, EngineAdapter } from '../engine';
import type { BoardThemeId } from '../theme/boardThemes';
import { VALID_PIECE_SET_IDS, type PieceSetId } from '../theme/pieceSets';
import {
  clampAnalysisMultiPv,
  clampDepth,
  clampMatchMoveDelayMs,
  clampMovetimeMs,
} from './gameReducer';
import {
  DEFAULT_ENGINE_MATCH_CONFIG,
  TIME_CONTROL_PRESETS,
  type ClockTimes,
  type EngineConfig,
  type EngineMatchConfig,
  type GameMode,
  type NotationMode,
  type SideChoice,
  type StrengthPreset,
  type TerminationOverride,
  type TimeControlConfig,
  type TimeControlPresetId,
} from './gameTypes';
import {
  collectLeafIds,
  deserializeTree,
  extendMainline,
  getLineMoves,
  getPathIds,
  resolveChildIndexPath,
  type MoveNode,
  type PersistedVariationNode,
  type VariationTree,
} from './variationTree';

export const PERSISTENCE_VERSION = 1;
export const SETTINGS_STORAGE_KEY = 'vanguard.gui.settings.v1';
export const GAME_STORAGE_KEY = 'vanguard.gui.game.v1';

export interface PersistedSettingsV1 {
  version: 1;
  themeId: BoardThemeId;
  pieceSetId?: PieceSetId;
  notation: NotationMode;
  soundMuted: boolean;
  autoFlipPassAndPlay?: boolean;
  analysisMultiPv?: number;
  engineConfig: EngineConfig;
  engineMatchConfig?: EngineMatchConfig;
  timeControl: TimeControlConfig;
  sideChoice: SideChoice;
}

export interface PersistedGameV1 {
  version: 1;
  mode: GameMode;
  startFen: string;
  moves: string[];
  viewPly: number;
  tree?: PersistedVariationNode[];
  lineTipPath?: number[];
  humanColor: ColorCode;
  flipped: boolean;
  terminationOverride: TerminationOverride;
  clockTimes?: ClockTimes;
  savedAt: number;
}

export interface ValidatedPersistedGame {
  mode: GameMode;
  startFen: string;
  moves: string[];
  viewPly: number;
  tree?: VariationTree;
  lineTipId?: number;
  humanColor: ColorCode;
  flipped: boolean;
  terminationOverride: TerminationOverride;
  clockTimes?: ClockTimes;
}

const VALID_THEME_IDS: ReadonlySet<string> = new Set<BoardThemeId>([
  'slate',
  'walnut',
  'forest',
  'classic',
]);
const VALID_NOTATIONS: ReadonlySet<string> = new Set<NotationMode>(['san', 'uci']);
const VALID_SIDE_CHOICES: ReadonlySet<string> = new Set<SideChoice>(['w', 'b', 'random']);
const VALID_GAME_MODES: ReadonlySet<string> = new Set<GameMode>([
  'play_ai',
  'pass_and_play',
  'analysis',
  'ai_vs_ai',
]);
const VALID_STRENGTHS: ReadonlySet<string> = new Set<StrengthPreset>([
  'fast',
  'medium',
  'strong',
  'custom',
]);
const VALID_TIME_PRESETS: ReadonlySet<string> = new Set<TimeControlPresetId>([
  'unlimited',
  '3+2',
  '5+0',
  '10+5',
  'custom',
]);

function resolveStorage(storage?: Storage | null): Storage | null {
  if (storage !== undefined) {
    return storage;
  }
  if (typeof window === 'undefined') {
    return null;
  }
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

function safeGetItem(key: string, storage?: Storage | null): string | null {
  const s = resolveStorage(storage);
  if (!s) {
    return null;
  }
  try {
    return s.getItem(key);
  } catch {
    return null;
  }
}

function safeSetItem(key: string, value: string, storage?: Storage | null): void {
  const s = resolveStorage(storage);
  if (!s) {
    return;
  }
  try {
    s.setItem(key, value);
  } catch {
    // Ignore private mode / quota errors.
  }
}

function safeRemoveItem(key: string, storage?: Storage | null): void {
  const s = resolveStorage(storage);
  if (!s) {
    return;
  }
  try {
    s.removeItem(key);
  } catch {
    // Ignore storage removal errors.
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isColorCode(value: unknown): value is ColorCode {
  return value === 'w' || value === 'b';
}

function sanitizeEngineConfig(raw: unknown): EngineConfig | undefined {
  if (!isRecord(raw)) {
    return undefined;
  }
  const strength =
    typeof raw.strength === 'string' && VALID_STRENGTHS.has(raw.strength)
      ? (raw.strength as StrengthPreset)
      : 'medium';
  const customLimitMode =
    raw.customLimitMode === 'movetime' ? 'movetime' : 'depth';
  const evalMode = raw.evalMode === 'hce' ? 'hce' : 'nnue';
  const customDepth =
    typeof raw.customDepth === 'number' ? clampDepth(raw.customDepth) : 6;
  const customMovetimeMs =
    typeof raw.customMovetimeMs === 'number'
      ? clampMovetimeMs(raw.customMovetimeMs)
      : 1000;

  return {
    strength,
    customLimitMode,
    customDepth,
    customMovetimeMs,
    evalMode,
  };
}

function sanitizeEngineMatchConfig(raw: unknown): EngineMatchConfig | undefined {
  if (!isRecord(raw)) {
    return undefined;
  }
  const white = sanitizeEngineConfig(raw.white) ?? { ...DEFAULT_ENGINE_MATCH_CONFIG.white };
  const black = sanitizeEngineConfig(raw.black) ?? { ...DEFAULT_ENGINE_MATCH_CONFIG.black };
  const moveDelayMs =
    typeof raw.moveDelayMs === 'number' && Number.isFinite(raw.moveDelayMs)
      ? clampMatchMoveDelayMs(raw.moveDelayMs)
      : DEFAULT_ENGINE_MATCH_CONFIG.moveDelayMs;
  return { white, black, moveDelayMs };
}

const MAX_BASE_TIME_MS = 180 * 60_000;
const MAX_INC_MS = 60_000;

function sanitizeTimeControl(raw: unknown): TimeControlConfig | undefined {
  if (!isRecord(raw)) {
    return undefined;
  }
  if (typeof raw.preset !== 'string' || !VALID_TIME_PRESETS.has(raw.preset)) {
    return undefined;
  }
  const preset = raw.preset as TimeControlPresetId;
  if (preset !== 'custom') {
    return { ...TIME_CONTROL_PRESETS[preset] };
  }
  if (
    typeof raw.baseMs !== 'number' ||
    !Number.isFinite(raw.baseMs) ||
    raw.baseMs < 0
  ) {
    return undefined;
  }
  if (
    typeof raw.incMs !== 'number' ||
    !Number.isFinite(raw.incMs) ||
    raw.incMs < 0
  ) {
    return undefined;
  }
  const baseMs = Math.min(MAX_BASE_TIME_MS, Math.round(raw.baseMs));
  const incMs = Math.min(MAX_INC_MS, Math.round(raw.incMs));
  if (baseMs === 0) {
    return { ...TIME_CONTROL_PRESETS.unlimited };
  }
  return { preset: 'custom', baseMs, incMs };
}

function sanitizeTerminationOverride(
  raw: unknown,
): { ok: true; value: TerminationOverride } | { ok: false } {
  if (raw === null || raw === undefined) {
    return { ok: true, value: null };
  }
  if (
    isRecord(raw) &&
    (raw.kind === 'resign' || raw.kind === 'timeout') &&
    isColorCode(raw.winner)
  ) {
    return { ok: true, value: { kind: raw.kind, winner: raw.winner } };
  }
  return { ok: false };
}

function sanitizeClockTimes(raw: unknown): ClockTimes | undefined {
  if (!isRecord(raw)) {
    return undefined;
  }
  if (
    typeof raw.wMs !== 'number' ||
    !Number.isFinite(raw.wMs) ||
    raw.wMs < 0 ||
    typeof raw.bMs !== 'number' ||
    !Number.isFinite(raw.bMs) ||
    raw.bMs < 0
  ) {
    return undefined;
  }
  return {
    wMs: raw.wMs,
    bMs: raw.bMs,
  };
}

export function loadPersistedSettings(
  storage?: Storage | null,
): Partial<PersistedSettingsV1> | null {
  const rawText = safeGetItem(SETTINGS_STORAGE_KEY, storage);
  if (rawText === null) {
    return null;
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    safeRemoveItem(SETTINGS_STORAGE_KEY, storage);
    return null;
  }

  if (!isRecord(parsed) || parsed.version !== PERSISTENCE_VERSION) {
    safeRemoveItem(SETTINGS_STORAGE_KEY, storage);
    return null;
  }

  const out: Partial<PersistedSettingsV1> = { version: PERSISTENCE_VERSION };

  if (typeof parsed.themeId === 'string' && VALID_THEME_IDS.has(parsed.themeId)) {
    out.themeId = parsed.themeId as BoardThemeId;
  }
  if (typeof parsed.pieceSetId === 'string' && VALID_PIECE_SET_IDS.has(parsed.pieceSetId)) {
    out.pieceSetId = parsed.pieceSetId as PieceSetId;
  }
  if (typeof parsed.notation === 'string' && VALID_NOTATIONS.has(parsed.notation)) {
    out.notation = parsed.notation as NotationMode;
  }
  if (typeof parsed.soundMuted === 'boolean') {
    out.soundMuted = parsed.soundMuted;
  }
  if (typeof parsed.autoFlipPassAndPlay === 'boolean') {
    out.autoFlipPassAndPlay = parsed.autoFlipPassAndPlay;
  }
  if (typeof parsed.analysisMultiPv === 'number' && Number.isFinite(parsed.analysisMultiPv)) {
    out.analysisMultiPv = clampAnalysisMultiPv(parsed.analysisMultiPv);
  }
  if (
    typeof parsed.sideChoice === 'string' &&
    VALID_SIDE_CHOICES.has(parsed.sideChoice)
  ) {
    out.sideChoice = parsed.sideChoice as SideChoice;
  }
  const engineConfig = sanitizeEngineConfig(parsed.engineConfig);
  if (engineConfig) {
    out.engineConfig = engineConfig;
  }
  const engineMatchConfig = sanitizeEngineMatchConfig(parsed.engineMatchConfig);
  if (engineMatchConfig) {
    out.engineMatchConfig = engineMatchConfig;
  }
  const timeControl = sanitizeTimeControl(parsed.timeControl);
  if (timeControl) {
    out.timeControl = timeControl;
  }

  return out;
}

export function savePersistedSettings(
  settings: Omit<PersistedSettingsV1, 'version'>,
  storage?: Storage | null,
): void {
  const payload: PersistedSettingsV1 = {
    version: PERSISTENCE_VERSION,
    ...settings,
  };
  safeSetItem(SETTINGS_STORAGE_KEY, JSON.stringify(payload), storage);
}

export function clearPersistedGame(storage?: Storage | null): void {
  safeRemoveItem(GAME_STORAGE_KEY, storage);
}

export function savePersistedGame(
  game: Omit<PersistedGameV1, 'version' | 'savedAt'>,
  storage?: Storage | null,
): void {
  const payload: PersistedGameV1 = {
    version: PERSISTENCE_VERSION,
    ...game,
    savedAt: Date.now(),
  };
  safeSetItem(GAME_STORAGE_KEY, JSON.stringify(payload), storage);
}

function validatePersistedTree(
  adapter: EngineAdapter,
  startFen: string,
  rawTree: unknown,
  rawLineTipPath: unknown,
  canonicalMoves: readonly string[],
): { tree: VariationTree; lineTipId: number } | null {
  const deserialized = deserializeTree(rawTree);
  if (!deserialized) {
    return null;
  }

  const leaves = collectLeafIds(deserialized);
  if (leaves.length === 0) {
    return null;
  }

  if (
    !Array.isArray(rawLineTipPath) ||
    !rawLineTipPath.every(
      (n): n is number => typeof n === 'number' && Number.isInteger(n) && n >= 0,
    )
  ) {
    return null;
  }

  const canonicalNodes: Record<number, MoveNode> = {};
  for (const key in deserialized.nodes) {
    if (Object.prototype.hasOwnProperty.call(deserialized.nodes, key)) {
      const node = deserialized.nodes[key];
      canonicalNodes[node.id] = { ...node, children: [...node.children] };
    }
  }
  const canonicalTree: VariationTree = {
    nodes: canonicalNodes,
    nextId: deserialized.nextId,
  };

  for (const leafId of leaves) {
    const pathIds = getPathIds(canonicalTree, leafId);
    const uciMoves = pathIds.map((id) => canonicalTree.nodes[id].uci);
    try {
      const snap = adapter.inspectPosition(startFen, uciMoves);
      if (snap.historyUci.length !== pathIds.length) {
        return null;
      }
      for (let i = 0; i < pathIds.length; i += 1) {
        canonicalTree.nodes[pathIds[i]].uci = snap.historyUci[i];
      }
    } catch {
      return null;
    }
  }

  // Re-verify sibling uniqueness after WASM canonicalization (e.g. e7e8Q vs e7e8q).
  for (const key in canonicalTree.nodes) {
    if (Object.prototype.hasOwnProperty.call(canonicalTree.nodes, key)) {
      const children = canonicalTree.nodes[key].children;
      if (children.length > 1) {
        const seen = new Set<string>();
        for (const childId of children) {
          const uci = canonicalTree.nodes[childId].uci;
          if (seen.has(uci)) {
            return null;
          }
          seen.add(uci);
        }
      }
    }
  }

  const tipId = resolveChildIndexPath(canonicalTree, rawLineTipPath);
  if (tipId === null || tipId !== extendMainline(canonicalTree, tipId)) {
    return null;
  }

  const tipMoves = getLineMoves(canonicalTree, tipId);
  if (tipMoves.length !== canonicalMoves.length) {
    return null;
  }
  for (let i = 0; i < tipMoves.length; i += 1) {
    if (tipMoves[i] !== canonicalMoves[i]) {
      return null;
    }
  }

  return { tree: canonicalTree, lineTipId: tipId };
}

export function loadAndValidatePersistedGame(
  adapter: EngineAdapter,
  storage?: Storage | null,
): { game: ValidatedPersistedGame | null; recoveredFromCorruption: boolean } {
  const rawText = safeGetItem(GAME_STORAGE_KEY, storage);
  if (rawText === null) {
    return { game: null, recoveredFromCorruption: false };
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    clearPersistedGame(storage);
    return { game: null, recoveredFromCorruption: true };
  }

  if (!isRecord(parsed) || parsed.version !== PERSISTENCE_VERSION) {
    clearPersistedGame(storage);
    return { game: null, recoveredFromCorruption: true };
  }

  if (typeof parsed.mode !== 'string' || !VALID_GAME_MODES.has(parsed.mode)) {
    clearPersistedGame(storage);
    return { game: null, recoveredFromCorruption: true };
  }

  if (typeof parsed.startFen !== 'string' || !parsed.startFen.trim()) {
    clearPersistedGame(storage);
    return { game: null, recoveredFromCorruption: true };
  }

  if (
    !Array.isArray(parsed.moves) ||
    !parsed.moves.every((m): m is string => typeof m === 'string' && m.length >= 4)
  ) {
    clearPersistedGame(storage);
    return { game: null, recoveredFromCorruption: true };
  }

  if (!isColorCode(parsed.humanColor) || typeof parsed.flipped !== 'boolean') {
    clearPersistedGame(storage);
    return { game: null, recoveredFromCorruption: true };
  }

  const term = sanitizeTerminationOverride(parsed.terminationOverride);
  if (!term.ok) {
    clearPersistedGame(storage);
    return { game: null, recoveredFromCorruption: true };
  }

  const rawViewPly =
    typeof parsed.viewPly === 'number' && Number.isFinite(parsed.viewPly)
      ? Math.trunc(parsed.viewPly)
      : parsed.moves.length;

  const clockTimes = sanitizeClockTimes(parsed.clockTimes);

  // Delegate FEN normalization and move sequence legality strictly to vanguard-wasm.
  try {
    const startSnap = adapter.inspectPosition(parsed.startFen, []);
    const liveSnap = adapter.inspectPosition(startSnap.fen, parsed.moves);
    const canonicalMoves = [...liveSnap.historyUci];
    const clampedViewPly = Math.max(0, Math.min(canonicalMoves.length, rawViewPly));

    const validatedTree =
      parsed.mode === 'analysis' && parsed.tree !== undefined
        ? validatePersistedTree(
            adapter,
            startSnap.fen,
            parsed.tree,
            parsed.lineTipPath,
            canonicalMoves,
          )
        : null;

    return {
      game: {
        mode: parsed.mode as GameMode,
        startFen: startSnap.fen,
        moves: canonicalMoves,
        viewPly: clampedViewPly,
        ...(validatedTree
          ? { tree: validatedTree.tree, lineTipId: validatedTree.lineTipId }
          : {}),
        humanColor: parsed.humanColor,
        flipped: parsed.flipped,
        terminationOverride: term.value,
        ...(clockTimes ? { clockTimes } : {}),
      },
      recoveredFromCorruption: false,
    };
  } catch {
    clearPersistedGame(storage);
    return { game: null, recoveredFromCorruption: true };
  }
}
