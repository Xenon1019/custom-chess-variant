import { describe, expect, it, vi } from 'vitest';
import type { EngineAdapter, PositionSnapshot } from '../../engine';
import { computeTreeSan } from '../treeSan';
import { addChildMove, createLinearTree, getNodeAtDepth } from '../variationTree';

const SAN_MAP: Record<string, string> = {
  d2d3: 'd3',
  d7d6: 'd6',
  e2e3: 'e3',
  e7e6: 'e6',
  c2c3: 'c3',
};

function makeAdapter(failOn?: string): EngineAdapter {
  const inspectPosition = vi.fn((_fen: string, uciMoves: string[]): PositionSnapshot => {
    if (failOn && uciMoves.includes(failOn)) {
      throw new Error(`illegal move ${failOn}`);
    }
    return {
      fen: 'fen',
      board: [],
      sideToMove: uciMoves.length % 2 === 0 ? 'w' : 'b',
      inCheckSquare: null,
      status: { kind: 'ongoing' },
      legalMoves: [],
      historyUci: uciMoves,
      historySan: uciMoves.map((u) => SAN_MAP[u] ?? u),
      halfmoveClock: 0,
      fullmoveNumber: 1,
    };
  });

  return {
    init: vi.fn(),
    startposFen: vi.fn(() => 'start'),
    inspectPosition,
    parseMoveSequence: vi.fn(),
    staticEval: vi.fn(() => 0),
    startSearch: vi.fn(),
    cancelSearch: vi.fn(),
    clearHash: vi.fn(),
    dispose: vi.fn(),
  };
}

describe('computeTreeSan', () => {
  it('computes SAN once per leaf line and caches shared prefixes', () => {
    const linear = createLinearTree(['d2d3', 'd7d6', 'e2e3']);
    let tree = linear.tree;
    const tipId = linear.tipId;
    const d3 = getNodeAtDepth(tree, tipId, 1);
    const e6 = addChildMove(tree, d3, 'e7e6');
    tree = e6.tree;
    const c3 = addChildMove(tree, e6.nodeId, 'c2c3');
    tree = c3.tree;

    const adapter = makeAdapter();
    const map = computeTreeSan(adapter, 'start', tree);

    expect(adapter.inspectPosition).toHaveBeenCalledTimes(2);
    expect(map.get(d3)).toBe('d3');
    expect(map.get(getNodeAtDepth(tree, tipId, 2))).toBe('d6');
    expect(map.get(tipId)).toBe('e3');
    expect(map.get(e6.nodeId)).toBe('e6');
    expect(map.get(c3.nodeId)).toBe('c3');
  });

  it('skips failing lines safely without throwing', () => {
    const linear = createLinearTree(['d2d3', 'd7d6']);
    let tree = linear.tree;
    const tipId = linear.tipId;
    const d3 = getNodeAtDepth(tree, tipId, 1);
    const bad = addChildMove(tree, d3, 'a1a8');
    tree = bad.tree;

    const adapter = makeAdapter('a1a8');
    const map = computeTreeSan(adapter, 'start', tree);

    expect(map.get(d3)).toBe('d3');
    expect(map.get(tipId)).toBe('d6');
    expect(map.has(bad.nodeId)).toBe(false);
  });

  it('reuses priorSanById and seedLine entries to skip redundant WASM calls', () => {
    const linear = createLinearTree(['d2d3', 'd7d6', 'e2e3']);
    let tree = linear.tree;
    const tipId = linear.tipId;
    const d3 = getNodeAtDepth(tree, tipId, 1);
    const e6 = addChildMove(tree, d3, 'e7e6');
    tree = e6.tree;

    const adapter = makeAdapter();
    const map = computeTreeSan(adapter, 'start', tree, {
      seedLine: { tipId, historySan: ['d3', 'd6', 'e3'] },
    });

    // Only the uncached variation leaf (e6) is inspected.
    expect(adapter.inspectPosition).toHaveBeenCalledTimes(1);
    expect(map.get(d3)).toBe('d3');
    expect(map.get(tipId)).toBe('e3');
    expect(map.get(e6.nodeId)).toBe('e6');

    // Re-running with priorSanById makes zero WASM calls.
    const adapter2 = makeAdapter();
    const map2 = computeTreeSan(adapter2, 'start', tree, { priorSanById: map });
    expect(adapter2.inspectPosition).not.toHaveBeenCalled();
    expect(map2.get(e6.nodeId)).toBe('e6');
  });
});
