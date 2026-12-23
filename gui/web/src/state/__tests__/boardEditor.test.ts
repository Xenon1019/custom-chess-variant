// @vitest-environment node
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import type { EngineAdapter, PositionSnapshot } from '../../engine';
import { initSync, inspectPosition, startposFen } from '../../wasm-pkg/vanguard_wasm.js';
import {
  createEmptyEditorState,
  createKingsOnlyEditorState,
  parseEditorBoardFromFen,
  serializeEditorFen,
  validateEditorPosition,
} from '../boardEditor';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const wasmPath = path.resolve(__dirname, '../../wasm-pkg/vanguard_wasm_bg.wasm');

beforeAll(() => {
  initSync({ module: fs.readFileSync(wasmPath) });
});

function makeWasmRulesAdapter(): EngineAdapter {
  return {
    init: async () => {},
    startposFen: () => startposFen(),
    inspectPosition: (fen, moves) => inspectPosition(fen, moves) as PositionSnapshot,
    parseMoveSequence: () => {
      throw new Error('unused');
    },
    staticEval: () => 0,
    startSearch: async () => null,
    cancelSearch: () => {},
    clearHash: () => {},
    dispose: () => {},
  };
}

describe('boardEditor (real vanguard-wasm)', () => {
  it('round-trips Vanguard startpos and kings-only positions', () => {
    const start = startposFen();
    const parsed = parseEditorBoardFromFen(start);
    expect(parsed.squares[3]).toEqual({ color: 'w', piece: 'k' });
    expect(parsed.squares[4]).toEqual({ color: 'w', piece: 'q' });
    expect(serializeEditorFen(parsed)).toBe(start);

    const kings = createKingsOnlyEditorState();
    expect(serializeEditorFen(kings)).toBe('4k3/8/8/8/8/8/8/3K4 w - - 0 1');
  });

  it('rejects missing king, duplicate king, back-rank pawns, and >16 pieces via WASM', () => {
    const adapter = makeWasmRulesAdapter();

    // Missing kings
    const emptyRes = validateEditorPosition(adapter, createEmptyEditorState());
    expect(emptyRes.valid).toBe(false);

    // Duplicate white king
    const dupKing = createKingsOnlyEditorState();
    dupKing.squares[4] = { color: 'w', piece: 'k' };
    const dupRes = validateEditorPosition(adapter, dupKing);
    expect(dupRes.valid).toBe(false);
    if (!dupRes.valid) {
      expect(dupRes.error.toLowerCase()).toContain('king');
    }

    // Pawn on back rank
    const pawnBack = createKingsOnlyEditorState();
    pawnBack.squares[0] = { color: 'w', piece: 'p' };
    const pawnRes = validateEditorPosition(adapter, pawnBack);
    expect(pawnRes.valid).toBe(false);
    if (!pawnRes.valid) {
      expect(pawnRes.error.toLowerCase()).toContain('pawn');
    }

    // >16 white pieces
    const tooMany = createKingsOnlyEditorState();
    for (let sq = 8; sq < 24; sq += 1) {
      tooMany.squares[sq] = { color: 'w', piece: 'q' };
    }
    const tooManyRes = validateEditorPosition(adapter, tooMany);
    expect(tooManyRes.valid).toBe(false);
    if (!tooManyRes.valid) {
      expect(tooManyRes.error.toLowerCase()).toContain('too many');
    }
  });

  it('enforces Vanguard asymmetric knight blocking when checking opponent king', () => {
    const adapter = makeWasmRulesAdapter();

    // White knight on a1, Black king on c2, White to move -> b1 and c1 empty so White knight checks Black king (invalid!).
    const unblocked = createEmptyEditorState();
    unblocked.sideToMove = 'w';
    unblocked.squares[0] = { color: 'w', piece: 'n' }; // a1
    unblocked.squares[10] = { color: 'b', piece: 'k' }; // c2
    unblocked.squares[59] = { color: 'w', piece: 'k' }; // d8
    const invalidRes = validateEditorPosition(adapter, unblocked);
    expect(invalidRes.valid).toBe(false);
    if (!invalidRes.valid) {
      expect(invalidRes.error.toLowerCase()).toContain('check');
    }

    // Blocking b1 (the orthogonal 2-then-1 path a1 -> b1 -> c1 -> c2) makes the position valid!
    const blocked = { ...unblocked, squares: [...unblocked.squares] };
    blocked.squares[1] = { color: 'w', piece: 'r' }; // b1
    const validRes = validateEditorPosition(adapter, blocked);
    expect(validRes.valid).toBe(true);
    if (validRes.valid) {
      expect(validRes.snapshot.status.kind).toBe('ongoing');
    }

    // Reverse check: Black knight on c2, White king on a1, b2 & a2 empty -> Black knight checks White king when Black to move (invalid).
    const reverse = createEmptyEditorState();
    reverse.sideToMove = 'b';
    reverse.squares[0] = { color: 'w', piece: 'k' }; // a1
    reverse.squares[10] = { color: 'b', piece: 'n' }; // c2
    reverse.squares[60] = { color: 'b', piece: 'k' }; // e8
    expect(validateEditorPosition(adapter, reverse).valid).toBe(false);

    // Blocking b1 does NOT block c2 -> a1 because c2 -> a1 travels via {b2, a2}.
    const wrongBlock = { ...reverse, squares: [...reverse.squares] };
    wrongBlock.squares[1] = { color: 'w', piece: 'b' }; // b1
    expect(validateEditorPosition(adapter, wrongBlock).valid).toBe(false);

    // Blocking a2 DOES block c2 -> a1.
    const rightBlock = { ...reverse, squares: [...reverse.squares] };
    rightBlock.squares[8] = { color: 'w', piece: 'p' }; // a2
    expect(validateEditorPosition(adapter, rightBlock).valid).toBe(true);
  });

  it('reports valid check, checkmate, stalemate-loss, and draw statuses', () => {
    const adapter = makeWasmRulesAdapter();

    const mate = validateEditorPosition(
      adapter,
      parseEditorBoardFromFen('7k/6Q1/6K1/8/8/8/8/8 b - - 0 1'),
    );
    expect(mate.valid && mate.snapshot.status.kind).toBe('checkmate');

    const stalemate = validateEditorPosition(
      adapter,
      parseEditorBoardFromFen('7k/5Q2/6K1/8/8/8/8/8 b - - 0 1'),
    );
    expect(stalemate.valid && stalemate.snapshot.status.kind).toBe('stalemate_loss');

    const draw = validateEditorPosition(
      adapter,
      parseEditorBoardFromFen('7k/8/6K1/8/8/8/8/8 w - - 0 1'),
    );
    expect(draw.valid && draw.snapshot.status.kind).toBe('draw');
  });
});
