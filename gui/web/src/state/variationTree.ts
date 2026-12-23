export const ROOT_NODE_ID = 0;
export const MAX_TREE_NODES = 2000;
export const MAX_TREE_DEPTH = 1024;

export interface MoveNode {
  id: number;
  uci: string;
  parentId: number | null;
  /** Ordered child node IDs; `children[0]` is the main continuation. */
  children: number[];
}

export interface VariationTree {
  nodes: Record<number, MoveNode>;
  nextId: number;
}

export interface PersistedVariationNode {
  u: string;
  c?: PersistedVariationNode[];
}

export function createEmptyTree(): VariationTree {
  return {
    nodes: {
      [ROOT_NODE_ID]: {
        id: ROOT_NODE_ID,
        uci: '',
        parentId: null,
        children: [],
      },
    },
    nextId: 1,
  };
}

export function createLinearTree(moves: readonly string[]): {
  tree: VariationTree;
  tipId: number;
} {
  const nodes: Record<number, MoveNode> = {
    [ROOT_NODE_ID]: {
      id: ROOT_NODE_ID,
      uci: '',
      parentId: null,
      children: [],
    },
  };

  let parentId = ROOT_NODE_ID;
  let nextId = 1;

  for (const uci of moves) {
    const id = nextId;
    nextId += 1;
    nodes[id] = {
      id,
      uci,
      parentId,
      children: [],
    };
    nodes[parentId].children.push(id);
    parentId = id;
  }

  return {
    tree: { nodes, nextId },
    tipId: parentId,
  };
}

/** Ordered node IDs from root's child down to `nodeId` (excludes root `0`). */
export function getPathIds(tree: VariationTree, nodeId: number): number[] {
  if (nodeId === ROOT_NODE_ID || !tree.nodes[nodeId]) {
    return [];
  }

  const reversed: number[] = [];
  let cur: MoveNode | undefined = tree.nodes[nodeId];
  while (cur && cur.id !== ROOT_NODE_ID) {
    reversed.push(cur.id);
    cur = cur.parentId !== null ? tree.nodes[cur.parentId] : undefined;
  }

  if (!cur || cur.id !== ROOT_NODE_ID) {
    return [];
  }

  reversed.reverse();
  return reversed;
}

export function getLineMoves(tree: VariationTree, tipId: number): string[] {
  return getPathIds(tree, tipId).map((id) => tree.nodes[id].uci);
}

export function getNodeDepth(tree: VariationTree, nodeId: number): number {
  if (nodeId === ROOT_NODE_ID || !tree.nodes[nodeId]) {
    return 0;
  }
  return getPathIds(tree, nodeId).length;
}

export function getNodeAtDepth(
  tree: VariationTree,
  tipId: number,
  depth: number,
): number {
  if (depth <= 0) {
    return ROOT_NODE_ID;
  }
  const path = getPathIds(tree, tipId);
  if (path.length === 0) {
    return ROOT_NODE_ID;
  }
  return path[Math.min(depth, path.length) - 1] ?? ROOT_NODE_ID;
}

export function isAncestorOrSelf(
  tree: VariationTree,
  ancestorId: number,
  nodeId: number,
): boolean {
  if (!tree.nodes[ancestorId] || !tree.nodes[nodeId]) {
    return false;
  }
  let cur: MoveNode | undefined = tree.nodes[nodeId];
  while (cur) {
    if (cur.id === ancestorId) {
      return true;
    }
    cur = cur.parentId !== null ? tree.nodes[cur.parentId] : undefined;
  }
  return false;
}

/** Follow `children[0]` iteratively from `startId` down to a leaf. */
export function extendMainline(tree: VariationTree, startId: number): number {
  if (!tree.nodes[startId]) {
    return ROOT_NODE_ID;
  }
  let cur = startId;
  while (true) {
    const node = tree.nodes[cur];
    if (!node || node.children.length === 0) {
      return cur;
    }
    cur = node.children[0];
  }
}

export function getMainlineTip(tree: VariationTree): number {
  return extendMainline(tree, ROOT_NODE_ID);
}

export function getMainlineIds(tree: VariationTree): number[] {
  return getPathIds(tree, getMainlineTip(tree));
}

export function getMainlineMoves(tree: VariationTree): string[] {
  return getLineMoves(tree, getMainlineTip(tree));
}

export function hasBranches(tree: VariationTree): boolean {
  for (const key in tree.nodes) {
    if (Object.prototype.hasOwnProperty.call(tree.nodes, key)) {
      if (tree.nodes[key].children.length > 1) {
        return true;
      }
    }
  }
  return false;
}

export function getSiblings(tree: VariationTree, nodeId: number): number[] {
  if (nodeId === ROOT_NODE_ID) {
    return [];
  }
  const node = tree.nodes[nodeId];
  if (!node || node.parentId === null) {
    return [];
  }
  const parent = tree.nodes[node.parentId];
  return parent ? parent.children : [];
}

/**
 * Walk from `nodeId` toward root and return the first node whose index in its
 * parent's `children` is `> 0`, or `null` if `nodeId` lies on the game mainline.
 */
export function findBranchPoint(tree: VariationTree, nodeId: number): number | null {
  let cur = tree.nodes[nodeId];
  while (cur && cur.parentId !== null) {
    const parent = tree.nodes[cur.parentId];
    if (!parent) {
      return null;
    }
    const idx = parent.children.indexOf(cur.id);
    if (idx > 0) {
      return cur.id;
    }
    cur = parent;
  }
  return null;
}

export function isOnMainline(tree: VariationTree, nodeId: number): boolean {
  return findBranchPoint(tree, nodeId) === null;
}

export function addChildMove(
  tree: VariationTree,
  parentId: number,
  uci: string,
): { tree: VariationTree; nodeId: number; added: boolean } {
  const parent = tree.nodes[parentId];
  if (!parent) {
    return { tree, nodeId: ROOT_NODE_ID, added: false };
  }

  for (const childId of parent.children) {
    if (tree.nodes[childId]?.uci === uci) {
      return { tree, nodeId: childId, added: false };
    }
  }

  const nodeId = tree.nextId;
  const nextNodes: Record<number, MoveNode> = {
    ...tree.nodes,
    [parentId]: {
      ...parent,
      children: [...parent.children, nodeId],
    },
    [nodeId]: {
      id: nodeId,
      uci,
      parentId,
      children: [],
    },
  };

  return {
    tree: { nodes: nextNodes, nextId: nodeId + 1 },
    nodeId,
    added: true,
  };
}

export function deleteSubtree(
  tree: VariationTree,
  nodeId: number,
): { tree: VariationTree; parentId: number } {
  if (nodeId === ROOT_NODE_ID) {
    return { tree, parentId: ROOT_NODE_ID };
  }
  const target = tree.nodes[nodeId];
  if (!target || target.parentId === null) {
    return { tree, parentId: ROOT_NODE_ID };
  }

  const parentId = target.parentId;
  const parent = tree.nodes[parentId];
  if (!parent) {
    return { tree, parentId: ROOT_NODE_ID };
  }

  const toDelete = new Set<number>();
  const stack: number[] = [nodeId];
  while (stack.length > 0) {
    const curId = stack.pop()!;
    if (toDelete.has(curId)) {
      continue;
    }
    toDelete.add(curId);
    const curNode = tree.nodes[curId];
    if (curNode) {
      for (const childId of curNode.children) {
        stack.push(childId);
      }
    }
  }

  const nextNodes: Record<number, MoveNode> = { ...tree.nodes };
  for (const delId of toDelete) {
    delete nextNodes[delId];
  }
  nextNodes[parentId] = {
    ...parent,
    children: parent.children.filter((id) => id !== nodeId),
  };

  return {
    tree: { nodes: nextNodes, nextId: tree.nextId },
    parentId,
  };
}

/** Promote the variation containing `nodeId` one level up at its branch point. */
export function promoteVariation(
  tree: VariationTree,
  nodeId: number,
): VariationTree {
  const branchId = findBranchPoint(tree, nodeId);
  if (branchId === null) {
    return tree;
  }
  const branchNode = tree.nodes[branchId];
  if (!branchNode || branchNode.parentId === null) {
    return tree;
  }
  const parent = tree.nodes[branchNode.parentId];
  if (!parent) {
    return tree;
  }

  const reordered = [branchId, ...parent.children.filter((id) => id !== branchId)];
  return {
    nodes: {
      ...tree.nodes,
      [parent.id]: {
        ...parent,
        children: reordered,
      },
    },
    nextId: tree.nextId,
  };
}

/** Iterative DFS returning all leaf IDs (excluding root `0` when tree is empty). */
export function collectLeafIds(tree: VariationTree): number[] {
  const root = tree.nodes[ROOT_NODE_ID];
  if (!root || root.children.length === 0) {
    return [];
  }

  const leaves: number[] = [];
  const stack: number[] = [];
  for (let i = root.children.length - 1; i >= 0; i -= 1) {
    stack.push(root.children[i]);
  }

  while (stack.length > 0) {
    const id = stack.pop()!;
    const node = tree.nodes[id];
    if (!node) {
      continue;
    }
    if (node.children.length === 0) {
      leaves.push(id);
    } else {
      for (let i = node.children.length - 1; i >= 0; i -= 1) {
        stack.push(node.children[i]);
      }
    }
  }

  return leaves;
}

export function getChildIndexPath(tree: VariationTree, nodeId: number): number[] {
  if (nodeId === ROOT_NODE_ID || !tree.nodes[nodeId]) {
    return [];
  }

  const reversed: number[] = [];
  let cur: MoveNode | undefined = tree.nodes[nodeId];
  while (cur && cur.parentId !== null) {
    const parent: MoveNode | undefined =
      cur.parentId !== null ? tree.nodes[cur.parentId] : undefined;
    if (!parent) {
      return [];
    }
    const idx = parent.children.indexOf(cur.id);
    if (idx < 0) {
      return [];
    }
    reversed.push(idx);
    cur = parent;
  }

  reversed.reverse();
  return reversed;
}

export function resolveChildIndexPath(
  tree: VariationTree,
  path: readonly number[],
): number | null {
  let curId = ROOT_NODE_ID;
  for (const idx of path) {
    if (!Number.isInteger(idx) || idx < 0) {
      return null;
    }
    const cur = tree.nodes[curId];
    if (!cur || idx >= cur.children.length) {
      return null;
    }
    curId = cur.children[idx];
  }
  return tree.nodes[curId] ? curId : null;
}

export function serializeTree(tree: VariationTree): PersistedVariationNode[] {
  const root = tree.nodes[ROOT_NODE_ID];
  if (!root || root.children.length === 0) {
    return [];
  }

  const rootOut: PersistedVariationNode[] = [];
  interface Frame {
    nodeId: number;
    targetArray: PersistedVariationNode[];
  }
  const stack: Frame[] = [];
  for (let i = root.children.length - 1; i >= 0; i -= 1) {
    stack.push({ nodeId: root.children[i], targetArray: rootOut });
  }

  while (stack.length > 0) {
    const { nodeId, targetArray } = stack.pop()!;
    const node = tree.nodes[nodeId];
    if (!node) {
      continue;
    }
    const serialized: PersistedVariationNode = { u: node.uci };
    if (node.children.length > 0) {
      const childOut: PersistedVariationNode[] = [];
      serialized.c = childOut;
      for (let i = node.children.length - 1; i >= 0; i -= 1) {
        stack.push({ nodeId: node.children[i], targetArray: childOut });
      }
    }
    targetArray.push(serialized);
  }

  return rootOut;
}

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * Strictly iterative deserializer with node/depth caps and sibling deduplication.
 * Returns `null` on any malformed input or limit violation.
 */
export function deserializeTree(raw: unknown): VariationTree | null {
  if (!Array.isArray(raw)) {
    return null;
  }

  const nodes: Record<number, MoveNode> = {
    [ROOT_NODE_ID]: {
      id: ROOT_NODE_ID,
      uci: '',
      parentId: null,
      children: [],
    },
  };
  let nextId = 1;
  let totalNodes = 0;

  interface Frame {
    parentId: number;
    items: unknown[];
    depth: number;
  }
  const stack: Frame[] = [{ parentId: ROOT_NODE_ID, items: raw, depth: 1 }];

  while (stack.length > 0) {
    const { parentId, items, depth } = stack.pop()!;
    if (items.length > 0 && depth > MAX_TREE_DEPTH) {
      return null;
    }

    const seenUci = new Set<string>();
    const parent = nodes[parentId];

    for (const item of items) {
      if (!isPlainRecord(item)) {
        return null;
      }
      if (typeof item.u !== 'string' || item.u.length < 4) {
        return null;
      }
      if (seenUci.has(item.u)) {
        return null;
      }
      seenUci.add(item.u);

      totalNodes += 1;
      if (totalNodes > MAX_TREE_NODES) {
        return null;
      }

      const id = nextId;
      nextId += 1;
      nodes[id] = {
        id,
        uci: item.u,
        parentId,
        children: [],
      };
      parent.children.push(id);

      if (item.c !== undefined) {
        if (!Array.isArray(item.c)) {
          return null;
        }
        if (item.c.length > 0) {
          stack.push({ parentId: id, items: item.c, depth: depth + 1 });
        }
      }
    }
  }

  return { nodes, nextId };
}
