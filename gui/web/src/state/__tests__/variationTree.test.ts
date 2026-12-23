import { describe, expect, it } from 'vitest';
import {
  addChildMove,
  collectLeafIds,
  createEmptyTree,
  createLinearTree,
  deleteSubtree,
  deserializeTree,
  extendMainline,
  findBranchPoint,
  getChildIndexPath,
  getLineMoves,
  getMainlineIds,
  getMainlineMoves,
  getMainlineTip,
  getNodeAtDepth,
  getNodeDepth,
  getPathIds,
  getSiblings,
  hasBranches,
  isAncestorOrSelf,
  isOnMainline,
  MAX_TREE_DEPTH,
  MAX_TREE_NODES,
  promoteVariation,
  resolveChildIndexPath,
  ROOT_NODE_ID,
  serializeTree,
  type PersistedVariationNode,
} from '../variationTree';

describe('variationTree', () => {
  it('builds empty and linear trees with accurate path/depth/ancestor helpers', () => {
    const empty = createEmptyTree();
    expect(getPathIds(empty, ROOT_NODE_ID)).toEqual([]);
    expect(getMainlineTip(empty)).toBe(ROOT_NODE_ID);
    expect(getMainlineMoves(empty)).toEqual([]);
    expect(collectLeafIds(empty)).toEqual([]);
    expect(hasBranches(empty)).toBe(false);
    expect(getNodeAtDepth(empty, ROOT_NODE_ID, 2)).toBe(ROOT_NODE_ID);

    const { tree, tipId } = createLinearTree(['d2d3', 'd7d6', 'e2e3']);
    const path = getPathIds(tree, tipId);
    expect(path).toHaveLength(3);
    expect(getLineMoves(tree, tipId)).toEqual(['d2d3', 'd7d6', 'e2e3']);
    expect(getMainlineIds(tree)).toEqual(path);
    expect(getNodeDepth(tree, ROOT_NODE_ID)).toBe(0);
    expect(getNodeDepth(tree, path[1])).toBe(2);
    expect(getNodeAtDepth(tree, tipId, 0)).toBe(ROOT_NODE_ID);
    expect(getNodeAtDepth(tree, tipId, 2)).toBe(path[1]);
    expect(getNodeAtDepth(tree, tipId, 99)).toBe(tipId);
    expect(isAncestorOrSelf(tree, ROOT_NODE_ID, tipId)).toBe(true);
    expect(isAncestorOrSelf(tree, path[0], tipId)).toBe(true);
    expect(isAncestorOrSelf(tree, tipId, path[0])).toBe(false);
    expect(hasBranches(tree)).toBe(false);
    expect(collectLeafIds(tree)).toEqual([tipId]);
  });

  it('dedupes existing child moves and preserves tree reference', () => {
    const { tree, tipId } = createLinearTree(['d2d3', 'd7d6']);
    const d3Id = getNodeAtDepth(tree, tipId, 1);

    const dup = addChildMove(tree, d3Id, 'd7d6');
    expect(dup.added).toBe(false);
    expect(dup.tree).toBe(tree);
    expect(dup.nodeId).toBe(tipId);

    const branch = addChildMove(tree, d3Id, 'e7e6');
    expect(branch.added).toBe(true);
    expect(branch.tree).not.toBe(tree);
    expect(hasBranches(branch.tree)).toBe(true);
    expect(getSiblings(branch.tree, branch.nodeId)).toEqual([tipId, branch.nodeId]);
    expect(getMainlineMoves(branch.tree)).toEqual(['d2d3', 'd7d6']);
  });

  it('identifies branch points and promotes nested variations one level at a time', () => {
    // 1. d3 d6 (1... e6 2. e3 (2. c3)) 2. g3
    const linear = createLinearTree(['d2d3', 'd7d6', 'g2g3']);
    let tree = linear.tree;
    const tipId = linear.tipId;
    const d3 = getNodeAtDepth(tree, tipId, 1);
    const d6 = getNodeAtDepth(tree, tipId, 2);

    // Mainline promotion is a no-op returning the same tree reference.
    expect(findBranchPoint(tree, d6)).toBeNull();
    expect(isOnMainline(tree, tipId)).toBe(true);
    expect(promoteVariation(tree, tipId)).toBe(tree);

    const e6Res = addChildMove(tree, d3, 'e7e6');
    tree = e6Res.tree;
    const e3Res = addChildMove(tree, e6Res.nodeId, 'e2e3');
    tree = e3Res.tree;
    const c3Res = addChildMove(tree, e6Res.nodeId, 'c2c3');
    tree = c3Res.tree;

    expect(isOnMainline(tree, c3Res.nodeId)).toBe(false);
    // Nearest branch point above c3 is c3 itself (not e6).
    expect(findBranchPoint(tree, c3Res.nodeId)).toBe(c3Res.nodeId);
    expect(findBranchPoint(tree, e3Res.nodeId)).toBe(e6Res.nodeId);

    // First promotion lifts c3 ahead of e3 inside the e6 variation (e6 still a sideline of d6).
    const p1 = promoteVariation(tree, c3Res.nodeId);
    expect(p1.nodes[e6Res.nodeId].children).toEqual([c3Res.nodeId, e3Res.nodeId]);
    expect(p1.nodes[d3].children).toEqual([d6, e6Res.nodeId]);
    expect(extendMainline(p1, e6Res.nodeId)).toBe(c3Res.nodeId);

    // Second promotion lifts e6 ahead of d6 onto the game mainline.
    const p2 = promoteVariation(p1, c3Res.nodeId);
    expect(p2.nodes[d3].children).toEqual([e6Res.nodeId, d6]);
    expect(getMainlineMoves(p2)).toEqual(['d2d3', 'e7e6', 'c2c3']);
    expect(isOnMainline(p2, c3Res.nodeId)).toBe(true);
  });

  it('deletes a subtree cleanly while preserving siblings', () => {
    const linear = createLinearTree(['d2d3', 'd7d6', 'g2g3']);
    let tree = linear.tree;
    const tipId = linear.tipId;
    const d3 = getNodeAtDepth(tree, tipId, 1);

    const e6 = addChildMove(tree, d3, 'e7e6');
    tree = e6.tree;
    const e3 = addChildMove(tree, e6.nodeId, 'e2e3');
    tree = e3.tree;

    const deleted = deleteSubtree(tree, e6.nodeId);
    expect(deleted.parentId).toBe(d3);
    expect(deleted.tree.nodes[e6.nodeId]).toBeUndefined();
    expect(deleted.tree.nodes[e3.nodeId]).toBeUndefined();
    expect(deleted.tree.nodes[d3].children).toEqual([getNodeAtDepth(tree, tipId, 2)]);
    expect(hasBranches(deleted.tree)).toBe(false);
    expect(getMainlineMoves(deleted.tree)).toEqual(['d2d3', 'd7d6', 'g2g3']);

    // Deleting root is a safe no-op.
    const rootDel = deleteSubtree(deleted.tree, ROOT_NODE_ID);
    expect(rootDel.tree).toBe(deleted.tree);
  });

  it('round-trips serialize/deserialize and child-index paths', () => {
    const linear = createLinearTree(['d2d3', 'd7d6', 'g2g3']);
    let tree = linear.tree;
    const tipId = linear.tipId;
    const d3 = getNodeAtDepth(tree, tipId, 1);
    const e6 = addChildMove(tree, d3, 'e7e6');
    tree = e6.tree;
    const c3 = addChildMove(tree, e6.nodeId, 'c2c3');
    tree = c3.tree;

    const serialized = serializeTree(tree);
    expect(serialized).toEqual([
      {
        u: 'd2d3',
        c: [
          { u: 'd7d6', c: [{ u: 'g2g3' }] },
          { u: 'e7e6', c: [{ u: 'c2c3' }] },
        ],
      },
    ]);

    const restored = deserializeTree(serialized);
    expect(restored).not.toBeNull();
    expect(serializeTree(restored!)).toEqual(serialized);

    const path = getChildIndexPath(tree, c3.nodeId);
    expect(path).toEqual([0, 1, 0]);
    const resolved = resolveChildIndexPath(restored!, path);
    expect(resolved).not.toBeNull();
    expect(getLineMoves(restored!, resolved!)).toEqual(['d2d3', 'e7e6', 'c2c3']);
    expect(resolveChildIndexPath(restored!, [0, 5])).toBeNull();
  });

  it('rejects malformed trees, duplicate siblings, and node/depth limit violations', () => {
    expect(deserializeTree('bad')).toBeNull();
    expect(deserializeTree([null])).toBeNull();
    expect(deserializeTree([{ u: 'e2' }])).toBeNull();
    expect(deserializeTree([{ u: 'd2d3', c: 'bad' }])).toBeNull();
    // Duplicate sibling UCI.
    expect(deserializeTree([{ u: 'd2d3' }, { u: 'd2d3' }])).toBeNull();

    // Exceeds MAX_TREE_NODES.
    const tooWide: PersistedVariationNode[] = Array.from(
      { length: MAX_TREE_NODES + 1 },
      (_, i) => ({ u: `a1${String(i).padStart(2, '0')}` }),
    );
    expect(deserializeTree(tooWide)).toBeNull();

    // Exceeds MAX_TREE_DEPTH (build iteratively so test itself never overflows stack).
    let deep: PersistedVariationNode = { u: 'a7a8' };
    for (let i = 0; i < MAX_TREE_DEPTH; i += 1) {
      deep = { u: 'a2a3', c: [deep] };
    }
    expect(deserializeTree([deep])).toBeNull();
  });
});
