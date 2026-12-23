import type { ColorCode, SearchLimits } from '../engine';
import type { BoardThemeId } from '../theme/boardThemes';
import type { PieceSetId } from '../theme/pieceSets';
import {
  DEFAULT_ANALYSIS_MULTI_PV,
  DEFAULT_ENGINE_CONFIG,
  DEFAULT_ENGINE_MATCH_CONFIG,
  DEFAULT_MATCH_MOVE_DELAY_MS,
  DEFAULT_TIME_CONTROL,
  MAX_ANALYSIS_MULTI_PV,
  MIN_ANALYSIS_MULTI_PV,
  type ClockTimes,
  type EngineConfig,
  type EngineMatchConfig,
  type GameMode,
  type GameState,
  type NotationMode,
  type SideChoice,
  type TerminationOverride,
  type TimeControlConfig,
} from './gameTypes';
import type { PersistedSettingsV1 } from './persistence';
import {
  addChildMove,
  createEmptyTree,
  createLinearTree,
  deleteSubtree,
  extendMainline,
  getLineMoves,
  getNodeAtDepth,
  getNodeDepth,
  getSiblings,
  hasBranches,
  isAncestorOrSelf,
  promoteVariation,
  ROOT_NODE_ID,
  type VariationTree,
} from './variationTree';

export type GameAction =
  | { type: 'INIT_STARTPOS'; startFen: string }
  | { type: 'PLAY_MOVE'; uci: string }
  | { type: 'APPEND_ENGINE_MOVE'; uci: string }
  | { type: 'JUMP_TO_PLY'; ply: number }
  | { type: 'JUMP_TO_NODE'; nodeId: number }
  | { type: 'SELECT_SIBLING'; delta: -1 | 1 }
  | { type: 'PROMOTE_VARIATION'; nodeId: number }
  | { type: 'DELETE_VARIATION'; nodeId: number }
  | { type: 'STEP_PLY'; delta: -1 | 1 }
  | { type: 'JUMP_START' }
  | { type: 'JUMP_END' }
  | { type: 'UNDO' }
  | {
      type: 'NEW_GAME';
      mode?: GameMode;
      sideChoice?: SideChoice;
      resolvedHumanColor?: ColorCode;
      timeControl?: TimeControlConfig;
      engineConfig?: EngineConfig;
      engineMatchConfig?: EngineMatchConfig;
      startFen?: string;
    }
  | { type: 'SET_MODE'; mode: GameMode }
  | { type: 'LOAD_POSITION'; startFen: string; uciMoves?: string[]; mode?: GameMode }
  | { type: 'RESIGN'; loser: ColorCode }
  | { type: 'FLAG_TIMEOUT'; loser: ColorCode }
  | { type: 'FLIP_BOARD' }
  | { type: 'SET_THEME'; themeId: BoardThemeId }
  | { type: 'SET_PIECE_SET'; pieceSetId: PieceSetId }
  | { type: 'SET_NOTATION'; notation: NotationMode }
  | { type: 'TOGGLE_SOUND' }
  | { type: 'SET_SOUND_MUTED'; muted: boolean }
  | { type: 'TOGGLE_AUTO_FLIP_PASS_AND_PLAY' }
  | { type: 'UPDATE_ENGINE_CONFIG'; patch: Partial<EngineConfig> }
  | { type: 'UPDATE_MATCH_ENGINE_CONFIG'; side: ColorCode; patch: Partial<EngineConfig> }
  | { type: 'SWAP_MATCH_SIDES' }
  | { type: 'SET_MATCH_MOVE_DELAY'; moveDelayMs: number }
  | { type: 'UPDATE_TIME_CONTROL'; timeControl: TimeControlConfig }
  | { type: 'SET_ANALYSIS_MULTI_PV'; count: number }
  | { type: 'TOGGLE_ANALYSIS' }
  | { type: 'SET_ANALYSIS_RUNNING'; running: boolean }
  | { type: 'TOGGLE_AI_MATCH' }
  | { type: 'SET_AI_MATCH_RUNNING'; running: boolean }
  | {
      type: 'HYDRATE_GAME';
      mode: GameMode;
      startFen: string;
      moves: string[];
      viewPly: number;
      tree?: VariationTree;
      lineTipId?: number;
      humanColor: ColorCode;
      flipped: boolean;
      terminationOverride: TerminationOverride;
      clockTimes?: ClockTimes | null;
    };

export function clampDepth(depth: number): number {
  if (!Number.isFinite(depth)) {
    return 6;
  }
  return Math.max(1, Math.min(16, Math.round(depth)));
}

export function clampMovetimeMs(ms: number): number {
  if (!Number.isFinite(ms)) {
    return 1000;
  }
  return Math.max(50, Math.min(10000, Math.round(ms)));
}

export function clampAnalysisMultiPv(count: number): number {
  if (!Number.isFinite(count)) {
    return DEFAULT_ANALYSIS_MULTI_PV;
  }
  return Math.max(MIN_ANALYSIS_MULTI_PV, Math.min(MAX_ANALYSIS_MULTI_PV, Math.round(count)));
}

export function clampMatchMoveDelayMs(ms: number): number {
  if (!Number.isFinite(ms)) {
    return DEFAULT_MATCH_MOVE_DELAY_MS;
  }
  return Math.max(0, Math.min(5000, Math.round(ms)));
}

function normalizeEngineConfig(config: EngineConfig): EngineConfig {
  return {
    ...DEFAULT_ENGINE_CONFIG,
    ...config,
    customDepth: clampDepth(config.customDepth),
    customMovetimeMs: clampMovetimeMs(config.customMovetimeMs),
  };
}

function normalizeEngineMatchConfig(config?: Partial<EngineMatchConfig>): EngineMatchConfig {
  return {
    white: config?.white
      ? normalizeEngineConfig(config.white)
      : { ...DEFAULT_ENGINE_MATCH_CONFIG.white },
    black: config?.black
      ? normalizeEngineConfig(config.black)
      : { ...DEFAULT_ENGINE_MATCH_CONFIG.black },
    moveDelayMs:
      typeof config?.moveDelayMs === 'number'
        ? clampMatchMoveDelayMs(config.moveDelayMs)
        : DEFAULT_ENGINE_MATCH_CONFIG.moveDelayMs,
  };
}

export function createInitialGameState(
  startFen = '',
  initialSettings?: Partial<PersistedSettingsV1> | null,
): GameState {
  const engineConfig: EngineConfig = initialSettings?.engineConfig
    ? normalizeEngineConfig(initialSettings.engineConfig)
    : { ...DEFAULT_ENGINE_CONFIG };
  const engineMatchConfig = normalizeEngineMatchConfig(initialSettings?.engineMatchConfig);
  const timeControl: TimeControlConfig = initialSettings?.timeControl
    ? { ...initialSettings.timeControl }
    : { ...DEFAULT_TIME_CONTROL };

  return {
    mode: 'play_ai',
    startFen,
    moves: [],
    viewPly: 0,
    tree: createEmptyTree(),
    lineTipId: ROOT_NODE_ID,
    humanColor: 'w',
    sideChoice: initialSettings?.sideChoice ?? 'w',
    engineConfig,
    engineMatchConfig,
    timeControl,
    notation: initialSettings?.notation ?? 'san',
    flipped: false,
    themeId: initialSettings?.themeId ?? 'slate',
    pieceSetId: initialSettings?.pieceSetId ?? 'classic',
    soundMuted: initialSettings?.soundMuted ?? false,
    autoFlipPassAndPlay: initialSettings?.autoFlipPassAndPlay ?? false,
    analysisMultiPv: clampAnalysisMultiPv(
      initialSettings?.analysisMultiPv ?? DEFAULT_ANALYSIS_MULTI_PV,
    ),
    analysisRunning: false,
    aiMatchRunning: false,
    terminationOverride: null,
    restoredClockTimes: null,
    gameSessionId: 0,
  };
}

/** Determine side to move at a given ply from `startFen` without parsing chess rules. */
function sideToMoveAtPly(startFen: string, ply: number): ColorCode {
  const parts = startFen.trim().split(/\s+/);
  const startSide: ColorCode = parts[1] === 'b' ? 'b' : 'w';
  if (ply % 2 === 0) {
    return startSide;
  }
  return startSide === 'w' ? 'b' : 'w';
}

function flippedForPassAndPlay(startFen: string, ply: number): boolean {
  return sideToMoveAtPly(startFen, ply) === 'b';
}

/** Compute the target ply for an Undo action (double-ply when it is the human's turn in play_ai). */
export function computeUndoTargetPly(
  state: Pick<GameState, 'mode' | 'startFen' | 'moves' | 'viewPly' | 'humanColor'>,
): number {
  if (state.viewPly === 0 || state.moves.length === 0) {
    return 0;
  }

  let targetPly = state.viewPly - 1;
  if (state.mode === 'play_ai' && state.viewPly === state.moves.length) {
    const currentSide = sideToMoveAtPly(state.startFen, state.moves.length);
    if (currentSide === state.humanColor && state.moves.length >= 2) {
      targetPly = state.moves.length - 2;
    } else {
      targetPly = state.moves.length - 1;
    }
  }

  return Math.max(0, targetPly);
}

export function gameReducer(state: GameState, action: GameAction): GameState {
  switch (action.type) {
    case 'INIT_STARTPOS':
      return {
        ...state,
        startFen: action.startFen,
        moves: [],
        viewPly: 0,
        tree: createEmptyTree(),
        lineTipId: ROOT_NODE_ID,
        terminationOverride: null,
        restoredClockTimes: null,
      };

    case 'PLAY_MOVE': {
      if (state.mode === 'analysis') {
        const cursorId = getNodeAtDepth(state.tree, state.lineTipId, state.viewPly);
        const { tree: nextTree, nodeId } = addChildMove(state.tree, cursorId, action.uci);
        const nextTipId = extendMainline(nextTree, nodeId);
        const nextMoves = getLineMoves(nextTree, nextTipId);
        const nextViewPly = state.viewPly + 1;
        return {
          ...state,
          tree: nextTree,
          lineTipId: nextTipId,
          moves: nextMoves,
          viewPly: nextViewPly,
          terminationOverride: null,
        };
      }
      const nextMoves = [...state.moves.slice(0, state.viewPly), action.uci];
      const { tree: nextTree, tipId } = createLinearTree(nextMoves);
      return {
        ...state,
        tree: nextTree,
        lineTipId: tipId,
        moves: nextMoves,
        viewPly: nextMoves.length,
        flipped:
          state.mode === 'pass_and_play' && state.autoFlipPassAndPlay
            ? flippedForPassAndPlay(state.startFen, nextMoves.length)
            : state.flipped,
        terminationOverride: null,
      };
    }

    case 'APPEND_ENGINE_MOVE': {
      const nextMoves = [...state.moves, action.uci];
      const { tree: nextTree, nodeId } = addChildMove(state.tree, state.lineTipId, action.uci);
      const nextTipId = extendMainline(nextTree, nodeId);
      const atTail = state.viewPly === state.moves.length;
      return {
        ...state,
        tree: nextTree,
        lineTipId: nextTipId,
        moves: nextMoves,
        viewPly: atTail ? nextMoves.length : state.viewPly,
        terminationOverride: null,
      };
    }

    case 'JUMP_TO_PLY': {
      const clamped = Math.max(0, Math.min(state.moves.length, action.ply));
      return clamped === state.viewPly ? state : { ...state, viewPly: clamped };
    }

    case 'JUMP_TO_NODE': {
      if (!state.tree.nodes[action.nodeId]) {
        return state;
      }
      if (isAncestorOrSelf(state.tree, action.nodeId, state.lineTipId)) {
        const depth = getNodeDepth(state.tree, action.nodeId);
        return depth === state.viewPly ? state : { ...state, viewPly: depth };
      }
      const nextTipId = extendMainline(state.tree, action.nodeId);
      const nextMoves = getLineMoves(state.tree, nextTipId);
      const nextViewPly = getNodeDepth(state.tree, action.nodeId);
      return {
        ...state,
        lineTipId: nextTipId,
        moves: nextMoves,
        viewPly: nextViewPly,
      };
    }

    case 'SELECT_SIBLING': {
      if (state.mode !== 'analysis') {
        return state;
      }
      const cursorId = getNodeAtDepth(state.tree, state.lineTipId, state.viewPly);
      const siblings = getSiblings(state.tree, cursorId);
      if (siblings.length <= 1) {
        return state;
      }
      const idx = siblings.indexOf(cursorId);
      if (idx < 0) {
        return state;
      }
      const nextIdx = Math.max(0, Math.min(siblings.length - 1, idx + action.delta));
      if (nextIdx === idx) {
        return state;
      }
      const targetId = siblings[nextIdx];
      const nextTipId = extendMainline(state.tree, targetId);
      const nextMoves = getLineMoves(state.tree, nextTipId);
      return {
        ...state,
        lineTipId: nextTipId,
        moves: nextMoves,
      };
    }

    case 'PROMOTE_VARIATION': {
      if (state.mode !== 'analysis') {
        return state;
      }
      const nextTree = promoteVariation(state.tree, action.nodeId);
      return nextTree === state.tree ? state : { ...state, tree: nextTree };
    }

    case 'DELETE_VARIATION': {
      if (
        state.mode !== 'analysis' ||
        action.nodeId === ROOT_NODE_ID ||
        !state.tree.nodes[action.nodeId]
      ) {
        return state;
      }
      const cursorId = getNodeAtDepth(state.tree, state.lineTipId, state.viewPly);
      const cursorAffected = isAncestorOrSelf(state.tree, action.nodeId, cursorId);
      const tipAffected = isAncestorOrSelf(state.tree, action.nodeId, state.lineTipId);
      const { tree: nextTree, parentId } = deleteSubtree(state.tree, action.nodeId);

      if (cursorAffected) {
        const nextTipId = extendMainline(nextTree, parentId);
        const nextMoves = getLineMoves(nextTree, nextTipId);
        const nextViewPly = getNodeDepth(nextTree, parentId);
        return {
          ...state,
          tree: nextTree,
          lineTipId: nextTipId,
          moves: nextMoves,
          viewPly: nextViewPly,
          terminationOverride: null,
        };
      }
      if (tipAffected) {
        const nextTipId = extendMainline(nextTree, cursorId);
        const nextMoves = getLineMoves(nextTree, nextTipId);
        return {
          ...state,
          tree: nextTree,
          lineTipId: nextTipId,
          moves: nextMoves,
          terminationOverride: null,
        };
      }
      return { ...state, tree: nextTree };
    }

    case 'STEP_PLY': {
      const clamped = Math.max(0, Math.min(state.moves.length, state.viewPly + action.delta));
      return clamped === state.viewPly ? state : { ...state, viewPly: clamped };
    }

    case 'JUMP_START':
      return state.viewPly === 0 ? state : { ...state, viewPly: 0 };

    case 'JUMP_END':
      return state.viewPly === state.moves.length
        ? state
        : { ...state, viewPly: state.moves.length };

    case 'UNDO': {
      if (state.viewPly === 0 || state.moves.length === 0) {
        return state;
      }

      if (state.mode === 'analysis') {
        const cursorId = getNodeAtDepth(state.tree, state.lineTipId, state.viewPly);
        const { tree: nextTree, parentId } = deleteSubtree(state.tree, cursorId);
        const nextTipId = extendMainline(nextTree, parentId);
        const nextMoves = getLineMoves(nextTree, nextTipId);
        const nextViewPly = getNodeDepth(nextTree, parentId);
        return {
          ...state,
          tree: nextTree,
          lineTipId: nextTipId,
          moves: nextMoves,
          viewPly: nextViewPly,
          aiMatchRunning: false,
          terminationOverride: null,
        };
      }

      const targetPly = computeUndoTargetPly(state);
      const nextMoves = state.moves.slice(0, targetPly);
      const { tree: nextTree, tipId } = createLinearTree(nextMoves);
      return {
        ...state,
        tree: nextTree,
        lineTipId: tipId,
        moves: nextMoves,
        viewPly: nextMoves.length,
        flipped:
          state.mode === 'pass_and_play' && state.autoFlipPassAndPlay
            ? flippedForPassAndPlay(state.startFen, nextMoves.length)
            : state.flipped,
        aiMatchRunning: false,
        terminationOverride: null,
      };
    }

    case 'NEW_GAME': {
      const nextMode = action.mode ?? state.mode;
      const nextSideChoice = action.sideChoice ?? state.sideChoice;
      const nextHumanColor =
        action.resolvedHumanColor ??
        (nextSideChoice === 'b' ? 'b' : 'w');
      const nextEngineConfig: EngineConfig = action.engineConfig
        ? normalizeEngineConfig(action.engineConfig)
        : state.engineConfig;
      const nextEngineMatchConfig: EngineMatchConfig = action.engineMatchConfig
        ? normalizeEngineMatchConfig(action.engineMatchConfig)
        : state.engineMatchConfig;
      const nextTimeControl = action.timeControl ?? state.timeControl;
      const nextStartFen = action.startFen ?? state.startFen;

      return {
        ...state,
        mode: nextMode,
        startFen: nextStartFen,
        moves: [],
        viewPly: 0,
        tree: createEmptyTree(),
        lineTipId: ROOT_NODE_ID,
        sideChoice: nextSideChoice,
        humanColor: nextHumanColor,
        engineConfig: nextEngineConfig,
        engineMatchConfig: nextEngineMatchConfig,
        timeControl: nextTimeControl,
        flipped:
          nextMode === 'play_ai'
            ? nextHumanColor === 'b'
            : nextMode === 'pass_and_play' && state.autoFlipPassAndPlay
              ? flippedForPassAndPlay(nextStartFen, 0)
              : false,
        analysisRunning: nextMode === 'analysis',
        aiMatchRunning: nextMode === 'ai_vs_ai',
        terminationOverride: null,
        restoredClockTimes: null,
        gameSessionId: state.gameSessionId + 1,
      };
    }

    case 'SET_MODE': {
      if (action.mode === state.mode) {
        return state;
      }
      const shouldCollapse =
        state.mode === 'analysis' &&
        action.mode !== 'analysis' &&
        hasBranches(state.tree);
      const collapsed = shouldCollapse ? createLinearTree(state.moves) : null;
      return {
        ...state,
        mode: action.mode,
        tree: collapsed ? collapsed.tree : state.tree,
        lineTipId: collapsed ? collapsed.tipId : state.lineTipId,
        flipped:
          action.mode === 'pass_and_play' && state.autoFlipPassAndPlay
            ? flippedForPassAndPlay(state.startFen, state.viewPly)
            : state.flipped,
        analysisRunning: action.mode === 'analysis',
        aiMatchRunning: false,
      };
    }

    case 'LOAD_POSITION': {
      const nextMode = action.mode ?? state.mode;
      const nextMoves = action.uciMoves ? [...action.uciMoves] : [];
      const { tree: nextTree, tipId } = createLinearTree(nextMoves);
      const nextFlipped =
        nextMode === 'pass_and_play' && state.autoFlipPassAndPlay
          ? flippedForPassAndPlay(action.startFen, nextMoves.length)
          : nextMode === 'play_ai' && action.mode !== undefined
            ? state.humanColor === 'b'
            : state.flipped;
      return {
        ...state,
        mode: nextMode,
        startFen: action.startFen,
        moves: nextMoves,
        viewPly: nextMoves.length,
        tree: nextTree,
        lineTipId: tipId,
        flipped: nextFlipped,
        analysisRunning: action.mode !== undefined ? nextMode === 'analysis' : state.analysisRunning,
        aiMatchRunning: false,
        terminationOverride: null,
        restoredClockTimes: null,
        gameSessionId: state.gameSessionId + 1,
      };
    }

    case 'RESIGN':
      return {
        ...state,
        terminationOverride: {
          kind: 'resign',
          winner: action.loser === 'w' ? 'b' : 'w',
        },
        analysisRunning: false,
        aiMatchRunning: false,
      };

    case 'FLAG_TIMEOUT':
      return {
        ...state,
        terminationOverride: {
          kind: 'timeout',
          winner: action.loser === 'w' ? 'b' : 'w',
        },
        analysisRunning: false,
        aiMatchRunning: false,
      };

    case 'FLIP_BOARD':
      return { ...state, flipped: !state.flipped };

    case 'SET_THEME':
      return state.themeId === action.themeId
        ? state
        : { ...state, themeId: action.themeId };

    case 'SET_PIECE_SET':
      return state.pieceSetId === action.pieceSetId
        ? state
        : { ...state, pieceSetId: action.pieceSetId };

    case 'SET_NOTATION':
      return state.notation === action.notation
        ? state
        : { ...state, notation: action.notation };

    case 'TOGGLE_SOUND':
      return { ...state, soundMuted: !state.soundMuted };

    case 'SET_SOUND_MUTED':
      return state.soundMuted === action.muted
        ? state
        : { ...state, soundMuted: action.muted };

    case 'TOGGLE_AUTO_FLIP_PASS_AND_PLAY': {
      const nextAutoFlip = !state.autoFlipPassAndPlay;
      return {
        ...state,
        autoFlipPassAndPlay: nextAutoFlip,
        flipped:
          nextAutoFlip && state.mode === 'pass_and_play'
            ? flippedForPassAndPlay(state.startFen, state.viewPly)
            : state.flipped,
      };
    }

    case 'HYDRATE_GAME': {
      if (
        action.mode === 'analysis' &&
        action.tree &&
        action.lineTipId !== undefined &&
        action.tree.nodes[action.lineTipId]
      ) {
        const nextTipId = extendMainline(action.tree, action.lineTipId);
        const nextMoves = getLineMoves(action.tree, nextTipId);
        const clampedViewPly = Math.max(0, Math.min(nextMoves.length, action.viewPly));
        return {
          ...state,
          mode: action.mode,
          startFen: action.startFen,
          tree: action.tree,
          lineTipId: nextTipId,
          moves: nextMoves,
          viewPly: clampedViewPly,
          humanColor: action.humanColor,
          flipped: action.flipped,
          terminationOverride: action.terminationOverride,
          analysisRunning: action.mode === 'analysis' && action.terminationOverride === null,
          aiMatchRunning: false,
          restoredClockTimes: action.clockTimes ? { ...action.clockTimes } : null,
          gameSessionId: state.gameSessionId + 1,
        };
      }
      const { tree: linearTree, tipId } = createLinearTree(action.moves);
      const clampedViewPly = Math.max(0, Math.min(action.moves.length, action.viewPly));
      return {
        ...state,
        mode: action.mode,
        startFen: action.startFen,
        tree: linearTree,
        lineTipId: tipId,
        moves: [...action.moves],
        viewPly: clampedViewPly,
        humanColor: action.humanColor,
        flipped: action.flipped,
        terminationOverride: action.terminationOverride,
        analysisRunning: action.mode === 'analysis' && action.terminationOverride === null,
        aiMatchRunning: false,
        restoredClockTimes: action.clockTimes ? { ...action.clockTimes } : null,
        gameSessionId: state.gameSessionId + 1,
      };
    }

    case 'UPDATE_ENGINE_CONFIG': {
      const merged = normalizeEngineConfig({ ...state.engineConfig, ...action.patch });
      return { ...state, engineConfig: merged };
    }

    case 'UPDATE_MATCH_ENGINE_CONFIG': {
      const sideKey = action.side === 'w' ? 'white' : 'black';
      const updated = normalizeEngineConfig({
        ...state.engineMatchConfig[sideKey],
        ...action.patch,
      });
      return {
        ...state,
        engineMatchConfig: {
          ...state.engineMatchConfig,
          [sideKey]: updated,
        },
      };
    }

    case 'SWAP_MATCH_SIDES':
      return {
        ...state,
        engineMatchConfig: {
          ...state.engineMatchConfig,
          white: state.engineMatchConfig.black,
          black: state.engineMatchConfig.white,
        },
      };

    case 'SET_MATCH_MOVE_DELAY': {
      const clamped = clampMatchMoveDelayMs(action.moveDelayMs);
      return state.engineMatchConfig.moveDelayMs === clamped
        ? state
        : {
            ...state,
            engineMatchConfig: {
              ...state.engineMatchConfig,
              moveDelayMs: clamped,
            },
          };
    }

    case 'UPDATE_TIME_CONTROL':
      return { ...state, timeControl: action.timeControl };

    case 'SET_ANALYSIS_MULTI_PV': {
      const clamped = clampAnalysisMultiPv(action.count);
      return state.analysisMultiPv === clamped
        ? state
        : { ...state, analysisMultiPv: clamped };
    }

    case 'TOGGLE_ANALYSIS':
      return { ...state, analysisRunning: !state.analysisRunning };

    case 'SET_ANALYSIS_RUNNING':
      return state.analysisRunning === action.running
        ? state
        : { ...state, analysisRunning: action.running };

    case 'TOGGLE_AI_MATCH':
      return { ...state, aiMatchRunning: !state.aiMatchRunning };

    case 'SET_AI_MATCH_RUNNING':
      return state.aiMatchRunning === action.running
        ? state
        : { ...state, aiMatchRunning: action.running };
  }
}

export function resolveSideChoice(
  choice: SideChoice,
  randomFn: () => number = Math.random,
): ColorCode {
  if (choice === 'w' || choice === 'b') {
    return choice;
  }
  return randomFn() < 0.5 ? 'w' : 'b';
}

export function parseUciSquares(
  uci: string | undefined,
): { from: number; to: number } | null {
  if (!uci || uci.length < 4) {
    return null;
  }
  const fromFile = uci.charCodeAt(0) - 97;
  const fromRank = uci.charCodeAt(1) - 49;
  const toFile = uci.charCodeAt(2) - 97;
  const toRank = uci.charCodeAt(3) - 49;
  if (
    fromFile < 0 ||
    fromFile > 7 ||
    fromRank < 0 ||
    fromRank > 7 ||
    toFile < 0 ||
    toFile > 7 ||
    toRank < 0 ||
    toRank > 7
  ) {
    return null;
  }
  return { from: fromRank * 8 + fromFile, to: toRank * 8 + toFile };
}

export function buildSearchLimits(
  engineConfig: EngineConfig,
  clockTimes: ClockTimes,
  timeControl: TimeControlConfig,
  engineColor: ColorCode,
): SearchLimits {
  const timed = timeControl.baseMs > 0;
  const engineRemainingMs = engineColor === 'w' ? clockTimes.wMs : clockTimes.bMs;

  const capToClock = (targetMs: number): number => {
    if (!timed) {
      return targetMs;
    }
    return Math.min(targetMs, Math.max(50, Math.floor(engineRemainingMs * 0.4)));
  };

  switch (engineConfig.strength) {
    case 'custom':
      if (engineConfig.customLimitMode === 'depth') {
        return { maxDepth: clampDepth(engineConfig.customDepth) };
      }
      return { movetimeMs: capToClock(clampMovetimeMs(engineConfig.customMovetimeMs)) };

    case 'fast':
      return { movetimeMs: capToClock(250), maxDepth: 5 };

    case 'medium':
      return { movetimeMs: capToClock(800), maxDepth: 8 };

    case 'strong':
      if (timed) {
        return {
          wtimeMs: Math.max(50, Math.round(clockTimes.wMs)),
          btimeMs: Math.max(50, Math.round(clockTimes.bMs)),
          wincMs: timeControl.incMs,
          bincMs: timeControl.incMs,
        };
      }
      return { movetimeMs: 2000 };
  }
}
