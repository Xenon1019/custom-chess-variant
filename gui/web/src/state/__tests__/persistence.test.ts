import { describe, expect, it, vi } from 'vitest';
import type { EngineAdapter, PositionSnapshot } from '../../engine';
import {
  addChildMove,
  createLinearTree,
  getChildIndexPath,
  getLineMoves,
  getMainlineMoves,
  getNodeAtDepth,
  hasBranches,
  MAX_TREE_NODES,
  serializeTree,
  type PersistedVariationNode,
} from '../variationTree';
import { TIME_CONTROL_PRESETS } from '../gameTypes';
import {
  clearPersistedGame,
  GAME_STORAGE_KEY,
  loadAndValidatePersistedGame,
  loadPersistedSettings,
  savePersistedGame,
  savePersistedSettings,
  SETTINGS_STORAGE_KEY,
} from '../persistence';

const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1';

function createMemoryStorage(): Storage {
  const map = new Map<string, string>();
  return {
    get length() {
      return map.size;
    },
    clear: () => map.clear(),
    getItem: (k: string) => map.get(k) ?? null,
    key: (i: number) => Array.from(map.keys())[i] ?? null,
    removeItem: (k: string) => {
      map.delete(k);
    },
    setItem: (k: string, v: string) => {
      map.set(k, v);
    },
  };
}

function createFakeAdapter(validMoves: Set<string> = new Set(['d2d3', 'd7d6'])): EngineAdapter {
  const inspectPosition = (fen: string, moves: string[]): PositionSnapshot => {
    if (fen === 'bad-fen') {
      throw new Error('invalid FEN');
    }
    for (const mv of moves) {
      if (!validMoves.has(mv)) {
        throw new Error(`illegal move ${mv}`);
      }
    }
    // Simulate castling/EP normalization to `- -`.
    const normalizedFen = fen.replace('KQkq', '-').replace(' e3 ', ' - ');
    return {
      fen: normalizedFen,
      board: Array(64).fill(null),
      sideToMove: moves.length % 2 === 1 ? 'b' : 'w',
      inCheckSquare: null,
      status: { kind: 'ongoing' },
      legalMoves: [],
      historyUci: [...moves],
      historySan: [...moves],
      halfmoveClock: 0,
      fullmoveNumber: 1,
    };
  };

  return {
    init: vi.fn().mockResolvedValue(undefined),
    startposFen: () => START_FEN,
    inspectPosition,
    parseMoveSequence: vi.fn(),
    staticEval: vi.fn(() => 0),
    startSearch: vi.fn().mockResolvedValue(null),
    cancelSearch: vi.fn(),
    clearHash: vi.fn(),
    dispose: vi.fn(),
  };
}

describe('persistence', () => {
  it('round-trips settings and sanitizes invalid fields', () => {
    const storage = createMemoryStorage();
    savePersistedSettings(
      {
        themeId: 'walnut',
        pieceSetId: 'chessnut',
        notation: 'uci',
        soundMuted: true,
        autoFlipPassAndPlay: true,
        analysisMultiPv: 12,
        sideChoice: 'b',
        engineConfig: {
          strength: 'custom',
          customLimitMode: 'depth',
          customDepth: 99,
          customMovetimeMs: 10,
          evalMode: 'hce',
        },
        timeControl: TIME_CONTROL_PRESETS['3+2'],
      },
      storage,
    );

    const loaded = loadPersistedSettings(storage);
    expect(loaded).toMatchObject({
      version: 1,
      themeId: 'walnut',
      pieceSetId: 'chessnut',
      notation: 'uci',
      soundMuted: true,
      autoFlipPassAndPlay: true,
      analysisMultiPv: 5,
      sideChoice: 'b',
      engineConfig: {
        strength: 'custom',
        customLimitMode: 'depth',
        customDepth: 16,
        customMovetimeMs: 50,
        evalMode: 'hce',
      },
      timeControl: TIME_CONTROL_PRESETS['3+2'],
    });

    // Malformed JSON clears settings key and returns null.
    storage.setItem(SETTINGS_STORAGE_KEY, '{bad-json');
    expect(loadPersistedSettings(storage)).toBeNull();
    expect(storage.getItem(SETTINGS_STORAGE_KEY)).toBeNull();

    // Wrong schema version clears settings key.
    storage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify({ version: 99, themeId: 'forest' }));
    expect(loadPersistedSettings(storage)).toBeNull();
    expect(storage.getItem(SETTINGS_STORAGE_KEY)).toBeNull();
  });

  it('validates saved games through vanguard-wasm and clamps viewPly', () => {
    const storage = createMemoryStorage();
    const adapter = createFakeAdapter();

    savePersistedGame(
      {
        mode: 'play_ai',
        startFen: 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w KQkq - 0 1',
        moves: ['d2d3', 'd7d6'],
        viewPly: 99,
        humanColor: 'w',
        flipped: false,
        terminationOverride: null,
        clockTimes: { wMs: 150_000, bMs: 145_000 },
      },
      storage,
    );

    const res = loadAndValidatePersistedGame(adapter, storage);
    expect(res.recoveredFromCorruption).toBe(false);
    expect(res.game).toEqual({
      mode: 'play_ai',
      startFen: START_FEN,
      moves: ['d2d3', 'd7d6'],
      viewPly: 2,
      humanColor: 'w',
      flipped: false,
      terminationOverride: null,
      clockTimes: { wMs: 150_000, bMs: 145_000 },
    });
  });

  it('clears corrupted game without wiping valid settings', () => {
    const storage = createMemoryStorage();
    const adapter = createFakeAdapter();

    savePersistedSettings(
      {
        themeId: 'forest',
        notation: 'san',
        soundMuted: false,
        sideChoice: 'w',
        engineConfig: {
          strength: 'medium',
          customLimitMode: 'depth',
          customDepth: 6,
          customMovetimeMs: 1000,
          evalMode: 'nnue',
        },
        timeControl: TIME_CONTROL_PRESETS.unlimited,
      },
      storage,
    );

    // Illegal move rejected by WASM -> recovered and key removed.
    savePersistedGame(
      {
        mode: 'pass_and_play',
        startFen: START_FEN,
        moves: ['d2d3', 'e1e8'],
        viewPly: 2,
        humanColor: 'w',
        flipped: false,
        terminationOverride: null,
      },
      storage,
    );

    const illegalRes = loadAndValidatePersistedGame(adapter, storage);
    expect(illegalRes).toEqual({ game: null, recoveredFromCorruption: true });
    expect(storage.getItem(GAME_STORAGE_KEY)).toBeNull();
    expect(loadPersistedSettings(storage)?.themeId).toBe('forest');

    // Invalid JSON -> recovered and key removed.
    storage.setItem(GAME_STORAGE_KEY, 'not json');
    expect(loadAndValidatePersistedGame(adapter, storage)).toEqual({
      game: null,
      recoveredFromCorruption: true,
    });
    expect(storage.getItem(GAME_STORAGE_KEY)).toBeNull();

    // Missing saved game -> no corruption notice.
    expect(loadAndValidatePersistedGame(adapter, storage)).toEqual({
      game: null,
      recoveredFromCorruption: false,
    });
  });

  it('handles Storage errors safely without throwing', () => {
    const throwingStorage: Storage = {
      length: 0,
      clear: () => {
        throw new Error('SecurityError');
      },
      getItem: () => {
        throw new Error('SecurityError');
      },
      key: () => null,
      removeItem: () => {
        throw new Error('SecurityError');
      },
      setItem: () => {
        throw new Error('QuotaExceededError');
      },
    };
    const adapter = createFakeAdapter();

    expect(() =>
      savePersistedSettings(
        {
          themeId: 'classic',
          notation: 'san',
          soundMuted: false,
          sideChoice: 'w',
          engineConfig: {
            strength: 'fast',
            customLimitMode: 'depth',
            customDepth: 4,
            customMovetimeMs: 500,
            evalMode: 'nnue',
          },
          timeControl: TIME_CONTROL_PRESETS.unlimited,
        },
        throwingStorage,
      ),
    ).not.toThrow();
    expect(loadPersistedSettings(throwingStorage)).toBeNull();
    expect(loadAndValidatePersistedGame(adapter, throwingStorage)).toEqual({
      game: null,
      recoveredFromCorruption: false,
    });
    expect(() => clearPersistedGame(throwingStorage)).not.toThrow();
  });

  it('clamps oversized custom time controls and reconciles mismatched presets', () => {
    const storage = createMemoryStorage();

    // Non-custom preset ignores tampered baseMs/incMs.
    storage.setItem(
      SETTINGS_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        timeControl: { preset: '3+2', baseMs: 999_999_999, incMs: 999_999 },
      }),
    );
    expect(loadPersistedSettings(storage)?.timeControl).toEqual(
      TIME_CONTROL_PRESETS['3+2'],
    );

    // Custom preset clamps baseMs (180 min) and incMs (60 sec).
    storage.setItem(
      SETTINGS_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        timeControl: { preset: 'custom', baseMs: 999_999_999, incMs: 999_999 },
      }),
    );
    expect(loadPersistedSettings(storage)?.timeControl).toEqual({
      preset: 'custom',
      baseMs: 180 * 60_000,
      incMs: 60_000,
    });

    // Custom preset with 0 baseMs reconciles to unlimited.
    storage.setItem(
      SETTINGS_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        timeControl: { preset: 'custom', baseMs: 0, incMs: 5_000 },
      }),
    );
    expect(loadPersistedSettings(storage)?.timeControl).toEqual(
      TIME_CONTROL_PRESETS.unlimited,
    );

    // Omitting analysisMultiPv stays backwards-compatible with existing v1 payloads.
    storage.setItem(
      SETTINGS_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        themeId: 'slate',
      }),
    );
    expect(loadPersistedSettings(storage)?.analysisMultiPv).toBeUndefined();

    // Invalid analysisMultiPv clamps to 1..5.
    storage.setItem(
      SETTINGS_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        analysisMultiPv: 0,
      }),
    );
    expect(loadPersistedSettings(storage)?.analysisMultiPv).toBe(1);

    // Unknown pieceSetId is ignored gracefully; missing stays backwards-compatible.
    storage.setItem(
      SETTINGS_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        pieceSetId: 'nonexistent-set',
      }),
    );
    expect(loadPersistedSettings(storage)?.pieceSetId).toBeUndefined();
  });

  it('persists and sanitizes engineMatchConfig and validates ai_vs_ai games', () => {
    const storage = createMemoryStorage();
    const adapter = createFakeAdapter();

    storage.setItem(
      SETTINGS_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        engineMatchConfig: {
          white: {
            strength: 'fast',
            customLimitMode: 'depth',
            customDepth: 4,
            customMovetimeMs: 500,
            evalMode: 'hce',
          },
          black: {
            strength: 'custom',
            customLimitMode: 'depth',
            customDepth: 99,
            customMovetimeMs: 1000,
            evalMode: 'nnue',
          },
          moveDelayMs: 99999,
        },
      }),
    );

    const settings = loadPersistedSettings(storage);
    expect(settings?.engineMatchConfig).toEqual({
      white: {
        strength: 'fast',
        customLimitMode: 'depth',
        customDepth: 4,
        customMovetimeMs: 500,
        evalMode: 'hce',
      },
      black: {
        strength: 'custom',
        customLimitMode: 'depth',
        customDepth: 16,
        customMovetimeMs: 1000,
        evalMode: 'nnue',
      },
      moveDelayMs: 5000,
    });

    savePersistedGame(
      {
        mode: 'ai_vs_ai',
        startFen: START_FEN,
        moves: ['d2d3', 'd7d6'],
        viewPly: 2,
        humanColor: 'w',
        flipped: false,
        terminationOverride: null,
      },
      storage,
    );

    const res = loadAndValidatePersistedGame(adapter, storage);
    expect(res.recoveredFromCorruption).toBe(false);
    expect(res.game?.mode).toBe('ai_vs_ai');
  });

  it('round-trips a branched analysis tree and falls back cleanly on corrupt trees', () => {
    const storage = createMemoryStorage();
    const adapter = createFakeAdapter(new Set(['d2d3', 'd7d6', 'g2g3', 'e7e6', 'c2c3']));

    const linear = createLinearTree(['d2d3', 'd7d6', 'g2g3']);
    let tree = linear.tree;
    const tipId = linear.tipId;
    const d3 = getNodeAtDepth(tree, tipId, 1);
    const e6 = addChildMove(tree, d3, 'e7e6');
    tree = e6.tree;
    const c3 = addChildMove(tree, e6.nodeId, 'c2c3');
    tree = c3.tree;

    savePersistedGame(
      {
        mode: 'analysis',
        startFen: START_FEN,
        moves: ['d2d3', 'e7e6', 'c2c3'],
        viewPly: 2,
        tree: serializeTree(tree),
        lineTipPath: getChildIndexPath(tree, c3.nodeId),
        humanColor: 'w',
        flipped: false,
        terminationOverride: null,
      },
      storage,
    );

    const loaded = loadAndValidatePersistedGame(adapter, storage);
    expect(loaded.recoveredFromCorruption).toBe(false);
    expect(loaded.game?.tree).toBeDefined();
    expect(hasBranches(loaded.game!.tree!)).toBe(true);
    expect(getMainlineMoves(loaded.game!.tree!)).toEqual(['d2d3', 'd7d6', 'g2g3']);
    expect(getLineMoves(loaded.game!.tree!, loaded.game!.lineTipId!)).toEqual([
      'd2d3',
      'e7e6',
      'c2c3',
    ]);
    expect(loaded.game?.viewPly).toBe(2);

    // Corrupt tree: mismatched lineTipPath -> falls back to linear moves without wiping.
    savePersistedGame(
      {
        mode: 'analysis',
        startFen: START_FEN,
        moves: ['d2d3', 'd7d6'],
        viewPly: 2,
        tree: serializeTree(tree),
        lineTipPath: [0, 1, 0], // points to ['d2d3','e7e6','c2c3'], != moves
        humanColor: 'w',
        flipped: false,
        terminationOverride: null,
      },
      storage,
    );
    const mismatch = loadAndValidatePersistedGame(adapter, storage);
    expect(mismatch.recoveredFromCorruption).toBe(false);
    expect(mismatch.game?.tree).toBeUndefined();
    expect(mismatch.game?.moves).toEqual(['d2d3', 'd7d6']);

    // Corrupt tree: illegal move in a branch -> falls back to linear moves without wiping.
    const illegalAdapter = createFakeAdapter();
    const baseInspect = illegalAdapter.inspectPosition;
    illegalAdapter.inspectPosition = vi.fn((fen: string, moves: string[]) => {
      if (moves.includes('a1a8')) {
        throw new Error('illegal move');
      }
      return baseInspect(fen, moves);
    });
    savePersistedGame(
      {
        mode: 'analysis',
        startFen: START_FEN,
        moves: ['d2d3'],
        viewPly: 1,
        tree: [{ u: 'd2d3', c: [{ u: 'd7d6' }, { u: 'a1a8' }] }],
        lineTipPath: [0],
        humanColor: 'w',
        flipped: false,
        terminationOverride: null,
      },
      storage,
    );
    const illegalRes = loadAndValidatePersistedGame(illegalAdapter, storage);
    expect(illegalRes.recoveredFromCorruption).toBe(false);
    expect(illegalRes.game?.tree).toBeUndefined();
    expect(illegalRes.game?.moves).toEqual(['d2d3']);

    // Corrupt tree: exceeds MAX_TREE_NODES -> falls back to linear moves without wiping.
    const hugeTree: PersistedVariationNode[] = Array.from(
      { length: MAX_TREE_NODES + 1 },
      (_, i) => ({ u: `a1${String(i).padStart(2, '0')}` }),
    );
    savePersistedGame(
      {
        mode: 'analysis',
        startFen: START_FEN,
        moves: ['d2d3'],
        viewPly: 1,
        tree: hugeTree,
        lineTipPath: [0],
        humanColor: 'w',
        flipped: false,
        terminationOverride: null,
      },
      storage,
    );
    const hugeRes = loadAndValidatePersistedGame(adapter, storage);
    expect(hugeRes.recoveredFromCorruption).toBe(false);
    expect(hugeRes.game?.tree).toBeUndefined();
    expect(hugeRes.game?.moves).toEqual(['d2d3']);

    // Corrupt tree: two raw siblings canonicalizing to the same UCI -> linear fallback.
    const canonAdapter = createFakeAdapter(new Set(['e7e8q', 'e7e8Q']));
    const baseCanonInspect = canonAdapter.inspectPosition;
    canonAdapter.inspectPosition = vi.fn((fen: string, moves: string[]) => {
      const snap = baseCanonInspect(fen, moves);
      return {
        ...snap,
        historyUci: moves.map((m) => m.toLowerCase()),
      };
    });
    savePersistedGame(
      {
        mode: 'analysis',
        startFen: START_FEN,
        moves: ['e7e8q'],
        viewPly: 1,
        tree: [{ u: 'e7e8q' }, { u: 'e7e8Q' }],
        lineTipPath: [0],
        humanColor: 'w',
        flipped: false,
        terminationOverride: null,
      },
      storage,
    );
    const canonRes = loadAndValidatePersistedGame(canonAdapter, storage);
    expect(canonRes.recoveredFromCorruption).toBe(false);
    expect(canonRes.game?.tree).toBeUndefined();
    expect(canonRes.game?.moves).toEqual(['e7e8q']);
  });
});
