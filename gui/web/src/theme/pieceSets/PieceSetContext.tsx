import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import {
  getCachedPieceSet,
  loadPieceSet,
  type LazyPieceSetId,
  type PieceSetAssets,
  type PieceSetId,
} from './index';

export interface PieceSetState {
  requestedId: PieceSetId;
  activeId: PieceSetId;
  assets: PieceSetAssets | null;
  loading: boolean;
  error: string | null;
}

export type PieceSetLoaderFn = (id: LazyPieceSetId) => Promise<PieceSetAssets>;

const CLASSIC_STATE: PieceSetState = {
  requestedId: 'classic',
  activeId: 'classic',
  assets: null,
  loading: false,
  error: null,
};

const OFFLINE_ERROR_MESSAGE =
  'Piece set unavailable offline until loaded once. Using Classic.';

export const PieceSetContext = createContext<PieceSetState>(CLASSIC_STATE);

export function usePieceSet(): PieceSetState {
  return useContext(PieceSetContext);
}

export function usePieceSetLoader(
  pieceSetId: PieceSetId,
  loader?: PieceSetLoaderFn,
): PieceSetState {
  const isDefaultLoader = loader === undefined;
  const loaderRef = useRef<PieceSetLoaderFn>(loader ?? loadPieceSet);
  loaderRef.current = loader ?? loadPieceSet;
  const requestSeqRef = useRef(0);

  const [state, setState] = useState<PieceSetState>(() => {
    if (pieceSetId === 'classic') {
      return CLASSIC_STATE;
    }
    const cached = isDefaultLoader ? getCachedPieceSet(pieceSetId) : null;
    if (cached) {
      return {
        requestedId: pieceSetId,
        activeId: pieceSetId,
        assets: cached,
        loading: false,
        error: null,
      };
    }
    return {
      requestedId: pieceSetId,
      activeId: 'classic',
      assets: null,
      loading: true,
      error: null,
    };
  });

  useEffect(() => {
    const seq = ++requestSeqRef.current;

    if (pieceSetId === 'classic') {
      setState(CLASSIC_STATE);
      return;
    }

    const cached = isDefaultLoader ? getCachedPieceSet(pieceSetId) : null;
    if (cached) {
      setState({
        requestedId: pieceSetId,
        activeId: pieceSetId,
        assets: cached,
        loading: false,
        error: null,
      });
      return;
    }

    // Keep previous activeId/assets visible while loading to prevent a blank-board flash.
    setState((prev) => ({
      requestedId: pieceSetId,
      activeId: prev.activeId,
      assets: prev.assets,
      loading: true,
      error: null,
    }));

    loaderRef
      .current(pieceSetId)
      .then((assets) => {
        if (requestSeqRef.current !== seq) {
          return;
        }
        setState({
          requestedId: pieceSetId,
          activeId: pieceSetId,
          assets,
          loading: false,
          error: null,
        });
      })
      .catch(() => {
        if (requestSeqRef.current !== seq) {
          return;
        }
        setState({
          requestedId: pieceSetId,
          activeId: 'classic',
          assets: null,
          loading: false,
          error: OFFLINE_ERROR_MESSAGE,
        });
      });
  }, [pieceSetId, isDefaultLoader]);

  return state;
}

export interface PieceSetProviderProps {
  pieceSetId: PieceSetId;
  loader?: PieceSetLoaderFn;
  children: ReactNode;
}

export function PieceSetProvider({ pieceSetId, loader, children }: PieceSetProviderProps) {
  const value = usePieceSetLoader(pieceSetId, loader);
  return <PieceSetContext.Provider value={value}>{children}</PieceSetContext.Provider>;
}
