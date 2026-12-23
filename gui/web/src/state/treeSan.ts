import type { EngineAdapter } from '../engine';
import {
  collectLeafIds,
  getPathIds,
  type VariationTree,
} from './variationTree';

export interface TreeSanOptions {
  /** Reuse SAN entries for node IDs that still exist in `tree`. */
  priorSanById?: ReadonlyMap<number, string>;
  /** Seed entries for an already-inspected line (e.g. `liveSnapshot.historySan`). */
  seedLine?: { tipId: number; historySan: readonly string[] };
}

/**
 * Compute SAN labels for every node in `tree` by replaying each leaf line
 * through `EngineAdapter` (skipping lines whose nodes are already cached).
 */
export function computeTreeSan(
  adapter: EngineAdapter,
  startFen: string,
  tree: VariationTree,
  options?: TreeSanOptions,
): ReadonlyMap<number, string> {
  const sanById = new Map<number, string>();

  if (options?.priorSanById) {
    for (const [id, san] of options.priorSanById) {
      if (tree.nodes[id]) {
        sanById.set(id, san);
      }
    }
  }

  if (options?.seedLine) {
    const seedPath = getPathIds(tree, options.seedLine.tipId);
    const count = Math.min(seedPath.length, options.seedLine.historySan.length);
    for (let i = 0; i < count; i += 1) {
      if (!sanById.has(seedPath[i])) {
        sanById.set(seedPath[i], options.seedLine.historySan[i]);
      }
    }
  }

  const leaves = collectLeafIds(tree);

  for (const leafId of leaves) {
    const pathIds = getPathIds(tree, leafId);
    if (pathIds.length === 0) {
      continue;
    }

    let allCached = true;
    for (const id of pathIds) {
      if (!sanById.has(id)) {
        allCached = false;
        break;
      }
    }
    if (allCached) {
      continue;
    }

    const uciMoves = pathIds.map((id) => tree.nodes[id].uci);
    try {
      const snap = adapter.inspectPosition(startFen, uciMoves);
      const count = Math.min(pathIds.length, snap.historySan.length);
      for (let i = 0; i < count; i += 1) {
        if (!sanById.has(pathIds[i])) {
          sanById.set(pathIds[i], snap.historySan[i]);
        }
      }
    } catch {
      // Leave unmapped nodes to fall back to UCI in the UI.
    }
  }

  return sanById;
}
