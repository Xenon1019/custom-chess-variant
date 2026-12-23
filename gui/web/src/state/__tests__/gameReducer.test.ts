import { describe, expect, it } from 'vitest';
import {
  buildSearchLimits,
  createInitialGameState,
  gameReducer,
  parseUciSquares,
  resolveSideChoice,
} from '../gameReducer';
import { TIME_CONTROL_PRESETS } from '../gameTypes';
import {
  getMainlineMoves,
  getNodeAtDepth,
  hasBranches,
} from '../variationTree';

const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1';

describe('gameReducer', () => {
  it('appends moves, navigates history, and forks tail when playing from earlier ply', () => {
    let state = createInitialGameState(START_FEN);
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd2d3' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd7d6' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'e2e3' });
    expect(state.moves).toEqual(['d2d3', 'd7d6', 'e2e3']);
    expect(state.viewPly).toBe(3);

    state = gameReducer(state, { type: 'STEP_PLY', delta: -1 });
    expect(state.viewPly).toBe(2);
    state = gameReducer(state, { type: 'JUMP_START' });
    expect(state.viewPly).toBe(0);
    state = gameReducer(state, { type: 'JUMP_TO_PLY', ply: 1 });
    expect(state.viewPly).toBe(1);
    state = gameReducer(state, { type: 'JUMP_END' });
    expect(state.viewPly).toBe(3);

    // Fork from ply 1 replaces tail.
    state = gameReducer(state, { type: 'JUMP_TO_PLY', ply: 1 });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'e7e6' });
    expect(state.moves).toEqual(['d2d3', 'e7e6']);
    expect(state.viewPly).toBe(2);
  });

  it('undoes 2 plies when it is human turn in play_ai and 1 ply in pass_and_play', () => {
    let aiState = createInitialGameState(START_FEN);
    aiState = gameReducer(aiState, { type: 'PLAY_MOVE', uci: 'd2d3' });
    aiState = gameReducer(aiState, { type: 'PLAY_MOVE', uci: 'd7d6' });
    // Now White (human) to move at ply 2 -> undo drops both engine and human move.
    aiState = gameReducer(aiState, { type: 'UNDO' });
    expect(aiState.moves).toEqual([]);
    expect(aiState.viewPly).toBe(0);

    // If only 1 ply played (Black engine turn), undo drops 1 ply back to human.
    aiState = gameReducer(aiState, { type: 'PLAY_MOVE', uci: 'd2d3' });
    aiState = gameReducer(aiState, { type: 'UNDO' });
    expect(aiState.moves).toEqual([]);
    expect(aiState.viewPly).toBe(0);

    // Pass-and-Play drops 1 ply.
    let localState = gameReducer(createInitialGameState(START_FEN), {
      type: 'SET_MODE',
      mode: 'pass_and_play',
    });
    localState = gameReducer(localState, { type: 'PLAY_MOVE', uci: 'd2d3' });
    localState = gameReducer(localState, { type: 'PLAY_MOVE', uci: 'd7d6' });
    localState = gameReducer(localState, { type: 'UNDO' });
    expect(localState.moves).toEqual(['d2d3']);
    expect(localState.viewPly).toBe(1);
  });

  it('handles RESIGN, FLAG_TIMEOUT, LOAD_POSITION, and NEW_GAME session resets', () => {
    let state = createInitialGameState(START_FEN);
    state = gameReducer(state, { type: 'RESIGN', loser: 'w' });
    expect(state.terminationOverride).toEqual({ kind: 'resign', winner: 'b' });

    state = gameReducer(state, { type: 'FLAG_TIMEOUT', loser: 'b' });
    expect(state.terminationOverride).toEqual({ kind: 'timeout', winner: 'w' });

    const prevSession = state.gameSessionId;
    state = gameReducer(state, {
      type: 'LOAD_POSITION',
      startFen: START_FEN,
      uciMoves: ['d2d3'],
    });
    expect(state.terminationOverride).toBeNull();
    expect(state.moves).toEqual(['d2d3']);
    expect(state.viewPly).toBe(1);
    expect(state.gameSessionId).toBe(prevSession + 1);

    state = gameReducer(state, {
      type: 'NEW_GAME',
      mode: 'play_ai',
      sideChoice: 'b',
      resolvedHumanColor: 'b',
      timeControl: TIME_CONTROL_PRESETS['3+2'],
    });
    expect(state.moves).toEqual([]);
    expect(state.flipped).toBe(true);
    expect(state.timeControl.preset).toBe('3+2');
    expect(state.gameSessionId).toBe(prevSession + 2);
  });

  it('builds search limits for presets, strong timed games, and custom overrides', () => {
    const baseCfg = createInitialGameState(START_FEN).engineConfig;
    const clocks = { wMs: 180_000, bMs: 180_000 };

    expect(
      buildSearchLimits(
        { ...baseCfg, strength: 'fast' },
        clocks,
        TIME_CONTROL_PRESETS.unlimited,
        'b',
      ),
    ).toEqual({ movetimeMs: 250, maxDepth: 5 });

    expect(
      buildSearchLimits(
        { ...baseCfg, strength: 'strong' },
        clocks,
        TIME_CONTROL_PRESETS['3+2'],
        'b',
      ),
    ).toEqual({ wtimeMs: 180_000, btimeMs: 180_000, wincMs: 2000, bincMs: 2000 });

    expect(
      buildSearchLimits(
        { ...baseCfg, strength: 'custom', customLimitMode: 'depth', customDepth: 99 },
        clocks,
        TIME_CONTROL_PRESETS.unlimited,
        'b',
      ),
    ).toEqual({ maxDepth: 16 });

    expect(resolveSideChoice('random', () => 0.1)).toBe('w');
    expect(resolveSideChoice('random', () => 0.9)).toBe('b');

    expect(parseUciSquares('d2d3')).toEqual({ from: 11, to: 19 });
    expect(parseUciSquares('a1h8')).toEqual({ from: 0, to: 63 });
    expect(parseUciSquares('i1a1')).toBeNull();
    expect(parseUciSquares('a9a1')).toBeNull();
  });

  it('preserves terminationOverride when switching to and from analysis mode', () => {
    let state = createInitialGameState(START_FEN);
    state = gameReducer(state, { type: 'RESIGN', loser: 'w' });
    state = gameReducer(state, { type: 'SET_MODE', mode: 'analysis' });
    expect(state.terminationOverride).toEqual({ kind: 'resign', winner: 'b' });
    state = gameReducer(state, { type: 'SET_MODE', mode: 'play_ai' });
    expect(state.terminationOverride).toEqual({ kind: 'resign', winner: 'b' });
  });

  it('handles sound mute toggles, initial persisted settings, HYDRATE_GAME, and clears restoredClockTimes', () => {
    let state = createInitialGameState(START_FEN, {
      version: 1,
      themeId: 'walnut',
      notation: 'uci',
      soundMuted: true,
    });
    expect(state.themeId).toBe('walnut');
    expect(state.notation).toBe('uci');
    expect(state.soundMuted).toBe(true);

    state = gameReducer(state, { type: 'TOGGLE_SOUND' });
    expect(state.soundMuted).toBe(false);
    state = gameReducer(state, { type: 'SET_SOUND_MUTED', muted: true });
    expect(state.soundMuted).toBe(true);

    const prevSession = state.gameSessionId;
    state = gameReducer(state, {
      type: 'HYDRATE_GAME',
      mode: 'analysis',
      startFen: START_FEN,
      moves: ['d2d3', 'd7d6'],
      viewPly: 10,
      humanColor: 'b',
      flipped: true,
      terminationOverride: null,
      clockTimes: { wMs: 120_000, bMs: 110_000 },
    });
    expect(state.mode).toBe('analysis');
    expect(state.analysisRunning).toBe(true);
    expect(state.viewPly).toBe(2);
    expect(state.flipped).toBe(true);
    expect(state.restoredClockTimes).toEqual({ wMs: 120_000, bMs: 110_000 });
    expect(state.gameSessionId).toBe(prevSession + 1);

    state = gameReducer(state, { type: 'NEW_GAME' });
    expect(state.restoredClockTimes).toBeNull();

    state = gameReducer(state, {
      type: 'HYDRATE_GAME',
      mode: 'play_ai',
      startFen: START_FEN,
      moves: ['d2d3'],
      viewPly: 1,
      humanColor: 'w',
      flipped: false,
      terminationOverride: null,
      clockTimes: { wMs: 90_000, bMs: 90_000 },
    });
    state = gameReducer(state, { type: 'LOAD_POSITION', startFen: START_FEN });
    expect(state.restoredClockTimes).toBeNull();
  });

  it('auto-flips board on move, undo, and toggle when enabled in pass_and_play only', () => {
    let state = createInitialGameState(START_FEN);
    expect(state.autoFlipPassAndPlay).toBe(false);

    // Enabling auto-flip in play_ai must NOT flip the board.
    state = gameReducer(state, { type: 'TOGGLE_AUTO_FLIP_PASS_AND_PLAY' });
    expect(state.autoFlipPassAndPlay).toBe(true);
    expect(state.flipped).toBe(false);

    // Switching to pass_and_play keeps White bottom at ply 0.
    state = gameReducer(state, { type: 'SET_MODE', mode: 'pass_and_play' });
    expect(state.flipped).toBe(false);

    // After White plays d2d3, Black is to move -> board auto-flips to Black.
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd2d3' });
    expect(state.flipped).toBe(true);

    // Manual flip still works.
    state = gameReducer(state, { type: 'FLIP_BOARD' });
    expect(state.flipped).toBe(false);

    // History scrubbing must not unexpectedly flip.
    state = gameReducer(state, { type: 'STEP_PLY', delta: -1 });
    expect(state.flipped).toBe(false);
    state = gameReducer(state, { type: 'JUMP_END' });
    expect(state.flipped).toBe(false);

    // Undo brings back White to move -> auto-flips to White.
    state = gameReducer(state, { type: 'UNDO' });
    expect(state.flipped).toBe(false);

    // Turning toggle on after Black is to move immediately orients to Black.
    state = gameReducer(state, { type: 'TOGGLE_AUTO_FLIP_PASS_AND_PLAY' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd2d3' });
    expect(state.flipped).toBe(false);
    state = gameReducer(state, { type: 'TOGGLE_AUTO_FLIP_PASS_AND_PLAY' });
    expect(state.flipped).toBe(true);
  });

  it('clamps SET_ANALYSIS_MULTI_PV and hydrates initial analysisMultiPv setting', () => {
    const hydrated = createInitialGameState(START_FEN, {
      version: 1,
      analysisMultiPv: 9,
    });
    expect(hydrated.analysisMultiPv).toBe(5);

    let state = createInitialGameState(START_FEN);
    expect(state.analysisMultiPv).toBe(3);

    state = gameReducer(state, { type: 'SET_ANALYSIS_MULTI_PV', count: 0 });
    expect(state.analysisMultiPv).toBe(1);

    state = gameReducer(state, { type: 'SET_ANALYSIS_MULTI_PV', count: 9 });
    expect(state.analysisMultiPv).toBe(5);

    state = gameReducer(state, { type: 'SET_ANALYSIS_MULTI_PV', count: Number.NaN });
    expect(state.analysisMultiPv).toBe(3);

    const sameRef = gameReducer(state, { type: 'SET_ANALYSIS_MULTI_PV', count: 3 });
    expect(sameRef).toBe(state);
  });

  it('handles ai_vs_ai match config, swap sides, delay clamping, undo auto-pause, hydrate pause, and LOAD_POSITION mode switch', () => {
    let state = createInitialGameState(START_FEN);
    expect(state.aiMatchRunning).toBe(false);
    expect(state.engineMatchConfig.white.evalMode).toBe('nnue');
    expect(state.engineMatchConfig.black.evalMode).toBe('hce');

    state = gameReducer(state, {
      type: 'NEW_GAME',
      mode: 'ai_vs_ai',
      startFen: START_FEN,
    });
    expect(state.mode).toBe('ai_vs_ai');
    expect(state.aiMatchRunning).toBe(true);

    state = gameReducer(state, {
      type: 'UPDATE_MATCH_ENGINE_CONFIG',
      side: 'w',
      patch: { strength: 'custom', customDepth: 99 },
    });
    expect(state.engineMatchConfig.white.customDepth).toBe(16);

    state = gameReducer(state, { type: 'SWAP_MATCH_SIDES' });
    expect(state.engineMatchConfig.white.evalMode).toBe('hce');
    expect(state.engineMatchConfig.black.evalMode).toBe('nnue');
    expect(state.engineMatchConfig.black.customDepth).toBe(16);

    state = gameReducer(state, { type: 'SET_MATCH_MOVE_DELAY', moveDelayMs: 99_999 });
    expect(state.engineMatchConfig.moveDelayMs).toBe(5000);
    state = gameReducer(state, { type: 'SET_MATCH_MOVE_DELAY', moveDelayMs: -10 });
    expect(state.engineMatchConfig.moveDelayMs).toBe(0);

    // Undo pauses ai_vs_ai automatically
    state = gameReducer(state, { type: 'APPEND_ENGINE_MOVE', uci: 'd2d3' });
    expect(state.aiMatchRunning).toBe(true);
    state = gameReducer(state, { type: 'UNDO' });
    expect(state.aiMatchRunning).toBe(false);
    expect(state.moves).toEqual([]);

    // Toggle running
    state = gameReducer(state, { type: 'TOGGLE_AI_MATCH' });
    expect(state.aiMatchRunning).toBe(true);

    // Hydrate never auto-starts Engine vs Engine
    state = gameReducer(state, {
      type: 'HYDRATE_GAME',
      mode: 'ai_vs_ai',
      startFen: START_FEN,
      moves: ['d2d3'],
      viewPly: 1,
      humanColor: 'w',
      flipped: false,
      terminationOverride: null,
    });
    expect(state.aiMatchRunning).toBe(false);

    // LOAD_POSITION with target mode switches cleanly
    state = gameReducer(state, {
      type: 'LOAD_POSITION',
      startFen: '4k3/8/8/8/8/8/8/3K4 w - - 0 1',
      mode: 'analysis',
    });
    expect(state.mode).toBe('analysis');
    expect(state.analysisRunning).toBe(true);
    expect(state.aiMatchRunning).toBe(false);
    expect(state.moves).toEqual([]);
  });

  it('branches in analysis mode, dedupes existing moves, and preserves continuation', () => {
    let state = createInitialGameState(START_FEN);
    state = gameReducer(state, { type: 'SET_MODE', mode: 'analysis' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd2d3' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd7d6' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'g2g3' });

    // Jump back to ply 1 (after 1. d3) and play alternative 1... e6.
    state = gameReducer(state, { type: 'JUMP_TO_PLY', ply: 1 });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'e7e6' });
    expect(hasBranches(state.tree)).toBe(true);
    expect(state.moves).toEqual(['d2d3', 'e7e6']);
    expect(state.viewPly).toBe(2);
    expect(getMainlineMoves(state.tree)).toEqual(['d2d3', 'd7d6', 'g2g3']);

    // Extend variation with 2. c3, then jump back and re-enter 1... e6 -> preserves 2. c3.
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'c2c3' });
    const varTreeBefore = state.tree;
    state = gameReducer(state, { type: 'JUMP_TO_PLY', ply: 1 });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'e7e6' });
    expect(state.tree).toBe(varTreeBefore);
    expect(state.moves).toEqual(['d2d3', 'e7e6', 'c2c3']);
    expect(state.viewPly).toBe(2);
  });

  it('keeps linear truncation in non-analysis modes', () => {
    let state = createInitialGameState(START_FEN);
    state = gameReducer(state, { type: 'SET_MODE', mode: 'pass_and_play' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd2d3' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd7d6' });
    state = gameReducer(state, { type: 'JUMP_TO_PLY', ply: 1 });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'e7e6' });

    expect(hasBranches(state.tree)).toBe(false);
    expect(state.moves).toEqual(['d2d3', 'e7e6']);
    expect(getMainlineMoves(state.tree)).toEqual(['d2d3', 'e7e6']);
  });

  it('supports JUMP_TO_NODE, SELECT_SIBLING, PROMOTE_VARIATION, DELETE_VARIATION, UNDO, and collapse on SET_MODE', () => {
    let state = createInitialGameState(START_FEN);
    state = gameReducer(state, { type: 'SET_MODE', mode: 'analysis' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd2d3' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd7d6' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'g2g3' });
    const d6NodeId = getNodeAtDepth(state.tree, state.lineTipId, 2);

    // Branch with 1... e6 2. c3.
    state = gameReducer(state, { type: 'JUMP_TO_PLY', ply: 1 });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'e7e6' });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'c2c3' });
    const e6NodeId = getNodeAtDepth(state.tree, state.lineTipId, 2);

    // JUMP_TO_NODE on-line preserves tree & moves references.
    const refTree = state.tree;
    const refMoves = state.moves;
    state = gameReducer(state, { type: 'JUMP_TO_NODE', nodeId: e6NodeId });
    expect(state.tree).toBe(refTree);
    expect(state.moves).toBe(refMoves);
    expect(state.viewPly).toBe(2);

    // SELECT_SIBLING switches from e6 back to d6 keeping viewPly = 2.
    state = gameReducer(state, { type: 'SELECT_SIBLING', delta: -1 });
    expect(state.moves).toEqual(['d2d3', 'd7d6', 'g2g3']);
    expect(state.viewPly).toBe(2);
    // Clamps at start.
    const clampedState = state;
    state = gameReducer(state, { type: 'SELECT_SIBLING', delta: -1 });
    expect(state).toBe(clampedState);

    // JUMP_TO_NODE off-line switches active line to e6 variation.
    state = gameReducer(state, { type: 'JUMP_TO_NODE', nodeId: e6NodeId });
    expect(state.moves).toEqual(['d2d3', 'e7e6', 'c2c3']);
    expect(state.viewPly).toBe(2);

    // PROMOTE_VARIATION lifts e6 ahead of d6.
    state = gameReducer(state, { type: 'PROMOTE_VARIATION', nodeId: e6NodeId });
    expect(getMainlineMoves(state.tree)).toEqual(['d2d3', 'e7e6', 'c2c3']);

    // DELETE_VARIATION on off-line d6 leaves active line untouched.
    const beforeDelMoves = state.moves;
    state = gameReducer(state, { type: 'DELETE_VARIATION', nodeId: d6NodeId });
    expect(hasBranches(state.tree)).toBe(false);
    expect(state.moves).toBe(beforeDelMoves);

    // Re-add d6 variation and test deleting active cursor subtree via UNDO.
    state = gameReducer(state, { type: 'JUMP_TO_PLY', ply: 1 });
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd7d6' });
    expect(hasBranches(state.tree)).toBe(true);
    state = gameReducer(state, { type: 'UNDO' });
    expect(hasBranches(state.tree)).toBe(false);
    expect(state.viewPly).toBe(1);
    expect(state.moves).toEqual(['d2d3', 'e7e6', 'c2c3']);

    // Re-add branch and test SET_MODE leaving analysis collapses to active line.
    state = gameReducer(state, { type: 'PLAY_MOVE', uci: 'd7d6' });
    expect(hasBranches(state.tree)).toBe(true);
    state = gameReducer(state, { type: 'SET_MODE', mode: 'pass_and_play' });
    expect(hasBranches(state.tree)).toBe(false);
    expect(state.moves).toEqual(['d2d3', 'd7d6']);
  });
});
