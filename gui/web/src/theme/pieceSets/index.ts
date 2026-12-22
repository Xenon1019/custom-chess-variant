import {
  PIECE_SET_LIST,
  PIECE_SET_LOADERS,
  VALID_PIECE_SET_IDS,
  type LazyPieceSetId,
  type PieceSetId,
} from './registry';
import { toPieceAssetKey, type PieceAssetKey, type PieceSetAssets, type PieceSetMeta } from './types';

export { PIECE_SET_LIST, VALID_PIECE_SET_IDS, toPieceAssetKey };
export type { LazyPieceSetId, PieceAssetKey, PieceSetAssets, PieceSetId, PieceSetMeta };

const loadedPieceSets = new Map<LazyPieceSetId, PieceSetAssets>();
const pendingLoads = new Map<LazyPieceSetId, Promise<PieceSetAssets>>();

export function getCachedPieceSet(id: LazyPieceSetId): PieceSetAssets | null {
  return loadedPieceSets.get(id) ?? null;
}

export function loadPieceSet(id: LazyPieceSetId): Promise<PieceSetAssets> {
  const cached = loadedPieceSets.get(id);
  if (cached) {
    return Promise.resolve(cached);
  }

  const inflight = pendingLoads.get(id);
  if (inflight) {
    return inflight;
  }

  const loader = PIECE_SET_LOADERS[id];
  const promise = loader()
    .then((mod) => {
      loadedPieceSets.set(id, mod.default);
      return mod.default;
    })
    .finally(() => {
      pendingLoads.delete(id);
    });

  pendingLoads.set(id, promise);
  return promise;
}

export function clearPieceSetCacheForTests(): void {
  loadedPieceSets.clear();
  pendingLoads.clear();
}
