// @vitest-environment node
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';

import {
  initSync,
  WasmSearcher,
  inspectPosition,
  parseMoveSequence,
  startposFen,
  staticEval,
} from '../../wasm-pkg/vanguard_wasm.js';
import type { PositionSnapshot, SearchInfo, SearchResult } from '../types';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const wasmPath = path.resolve(__dirname, '../../wasm-pkg/vanguard_wasm_bg.wasm');

beforeAll(() => {
  initSync({ module: fs.readFileSync(wasmPath) });
});

describe('vanguard-wasm parity', () => {
  it('enforces Vanguard startpos, Kd1/Qe1, and FEN normalization', () => {
    const startFen = startposFen();
    expect(startFen).toBe('rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1');

    const snap = inspectPosition(startFen, []) as PositionSnapshot;
    expect(snap.sideToMove).toBe('w');
    expect(snap.status.kind).toBe('ongoing');
    expect(snap.legalMoves).toHaveLength(8);
    expect(snap.board[3]).toEqual({ color: 'w', piece: 'k' });
    expect(snap.board[4]).toEqual({ color: 'w', piece: 'q' });

    const norm = inspectPosition(
      'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBKQBNR b KQkq e3 0 1',
      [],
    ) as PositionSnapshot;
    expect(norm.fen).toBe('rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBKQBNR b - - 0 1');
  });

  it('handles asymmetric knight checks, blocking, and pseudo-legal mandatory pawn captures', () => {
    const checked = inspectPosition('4k3/8/8/8/8/2K5/n7/8 w - - 0 1', []) as PositionSnapshot;
    expect(checked.inCheckSquare).toBe(18);

    const blocked = inspectPosition('4k3/8/8/8/8/2K5/np6/8 w - - 0 1', []) as PositionSnapshot;
    expect(blocked.inCheckSquare).toBeNull();

    const mandCap = inspectPosition(
      '4k3/6b1/8/2n5/3P4/8/8/K7 w - - 0 1',
      [],
    ) as PositionSnapshot;
    expect(mandCap.legalMoves.filter((m) => m.from === 27)).toHaveLength(0);
  });

  it('handles destination-file promotions, stalemate-as-loss, 50-move override, and threefold replay', () => {
    const promo = inspectPosition(
      '8/PPPPPPPP/8/8/7k/8/8/K7 w - - 0 1',
      ['a7a8'],
    ) as PositionSnapshot;
    expect(promo.historyUci).toEqual(['a7a8r']);
    expect(promo.historySan).toEqual(['a8=R']);

    const stalemate = inspectPosition(
      '7k/5Q2/6K1/8/8/8/8/8 b - - 0 1',
      [],
    ) as PositionSnapshot;
    expect(stalemate.status).toEqual({ kind: 'stalemate_loss', winner: 'w' });

    const mate50 = inspectPosition(
      '7k/6Q1/5K2/8/8/8/8/8 b - - 100 60',
      [],
    ) as PositionSnapshot;
    expect(mate50.status).toEqual({ kind: 'checkmate', winner: 'w' });

    const rep = inspectPosition('4k3/8/8/8/8/8/8/4K2R w - - 0 1', [
      'h1g1',
      'e8d8',
      'g1h1',
      'd8e8',
      'h1g1',
      'e8d8',
      'g1h1',
      'd8e8',
    ]) as PositionSnapshot;
    expect(rep.status).toEqual({ kind: 'draw', reason: 'threefold' });
  });

  it('parses move sequences and streams depth/timed searches', () => {
    const startFen = startposFen();
    const parsed = parseMoveSequence(startFen, '1. d3 e6 2. e2e3') as {
      uciMoves: string[];
      sanMoves: string[];
    };
    expect(parsed.uciMoves).toEqual(['d2d3', 'e7e6', 'e2e3']);
    expect(parsed.sanMoves).toEqual(['d3', 'e6', 'e3']);

    expect(typeof staticEval(startFen, [], true)).toBe('number');
    expect(typeof staticEval(startFen, [], false)).toBe('number');

    const searcher = new WasmSearcher(8);
    const infos: SearchInfo[] = [];
    const res = searcher.search(
      startFen,
      ['d2d3'],
      { maxDepth: 3 },
      true,
      (info: SearchInfo) => infos.push(info),
    ) as SearchResult;
    expect(res.depth).toBe(3);
    expect(res.bestMoveUci).toBeTruthy();
    expect(res.pvLines).toHaveLength(1);
    expect(res.pvLines?.[0].multipv).toBe(1);
    expect(infos.length).toBeGreaterThanOrEqual(3);
    expect(infos[infos.length - 1].multipv).toBe(1);

    const multiInfos: SearchInfo[] = [];
    const multiRes = searcher.search(
      startFen,
      [],
      { maxDepth: 2 },
      true,
      (info: SearchInfo) => multiInfos.push(info),
      3,
    ) as SearchResult;
    expect(multiRes.pvLines).toHaveLength(3);
    expect(multiRes.pvLines?.map((l) => l.multipv)).toEqual([1, 2, 3]);
    expect(new Set(multiRes.pvLines?.map((l) => l.pvUci[0])).size).toBe(3);
    expect(multiInfos.filter((i) => i.depth === 2).map((i) => i.multipv)).toEqual([1, 2, 3]);

    // Subsequent single-PV call resets MultiPV cleanly back to 1.
    const timed = searcher.search(startFen, [], { movetimeMs: 40 }, false, null, 1) as SearchResult;
    expect(timed.bestMoveUci).toBeTruthy();
    expect(timed.nodes).toBeGreaterThan(0);
    expect(timed.pvLines).toHaveLength(1);
    expect(timed.pvLines?.[0].multipv).toBe(1);

    searcher.clearHash();
    searcher.free();
  });
});
