import { act, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { PieceIcon } from '../../../components/Board/Pieces';
import {
  clearPieceSetCacheForTests,
  loadPieceSet,
  PIECE_SET_LIST,
  toPieceAssetKey,
  type LazyPieceSetId,
  type PieceAssetKey,
  type PieceSetAssets,
} from '../index';
import { PieceSetProvider, usePieceSet } from '../PieceSetContext';

const ALL_KEYS: PieceAssetKey[] = [
  'wK',
  'wQ',
  'wR',
  'wB',
  'wN',
  'wP',
  'bK',
  'bQ',
  'bR',
  'bB',
  'bN',
  'bP',
];

const ALLOWED_URL_PREFIXES = [
  'http://www.w3.org/2000/svg',
  'http://www.w3.org/1999/xlink',
  'http://www.w3.org/1998/Math/MathML',
  'http://www.w3.org/XML/1998/namespace',
];

function fakeAssets(marker: string): PieceSetAssets {
  return Object.fromEntries(
    ALL_KEYS.map((key) => [
      key,
      `data:image/svg+xml;charset=utf-8,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 45 45%22 data-m=%22${marker}-${key}%22%3E%3C/svg%3E`,
    ]),
  ) as PieceSetAssets;
}

function StatusProbe() {
  const { activeId, requestedId, loading, error } = usePieceSet();
  return (
    <div>
      <span data-testid="active">{activeId}</span>
      <span data-testid="requested">{requestedId}</span>
      <span data-testid="loading">{String(loading)}</span>
      <span data-testid="error">{error ?? ''}</span>
      <PieceIcon color="w" piece="k" className="piece" />
    </div>
  );
}

describe('pieceSets', () => {
  beforeEach(() => {
    clearPieceSetCacheForTests();
  });

  it('loads all 5 lazy Lichess piece sets with 12 clean data-URI SVGs each', async () => {
    const lazyIds = PIECE_SET_LIST.filter((s) => !s.builtin).map((s) => s.id as LazyPieceSetId);
    expect(lazyIds).toEqual(['chessnut', 'spatial', 'fantasy', 'celtic', 'kiwen-suwi']);

    for (const id of lazyIds) {
      const assets = await loadPieceSet(id);
      for (const key of ALL_KEYS) {
        const uri = assets[key];
        expect(uri.startsWith('data:image/svg+xml;charset=utf-8,')).toBe(true);
        const decoded = decodeURIComponent(uri.slice('data:image/svg+xml;charset=utf-8,'.length));
        expect(decoded).toContain('xmlns="http://www.w3.org/2000/svg"');
        expect(decoded).toMatch(/viewBox="[^"]+"/);
        const urls = decoded.match(/https?:\/\/[^\s"'<>()`]+/g) ?? [];
        for (const url of urls) {
          expect(ALLOWED_URL_PREFIXES.some((prefix) => url.startsWith(prefix))).toBe(true);
        }
      }
    }

    expect(toPieceAssetKey('w', 'k')).toBe('wK');
    expect(toPieceAssetKey('b', 'p')).toBe('bP');
  });

  it('renders inline classic SVG by default and switches to lazy img assets', async () => {
    const loader = vi.fn().mockResolvedValue(fakeAssets('chessnut'));
    const { container, rerender } = render(
      <PieceSetProvider pieceSetId="classic" loader={loader}>
        <StatusProbe />
      </PieceSetProvider>,
    );

    expect(container.querySelector('svg[data-piece-set="classic"]')).toBeInTheDocument();
    expect(container.querySelector('img')).not.toBeInTheDocument();
    expect(loader).not.toHaveBeenCalled();

    rerender(
      <PieceSetProvider pieceSetId="chessnut" loader={loader}>
        <StatusProbe />
      </PieceSetProvider>,
    );

    await waitFor(() => {
      expect(screen.getByTestId('active')).toHaveTextContent('chessnut');
    });
    const img = container.querySelector('img[data-piece-set="chessnut"]');
    expect(img).toBeInTheDocument();
    expect(img).toHaveAttribute('draggable', 'false');
    expect(screen.getByTestId('loading')).toHaveTextContent('false');
    expect(screen.getByTestId('error')).toHaveTextContent('');
  });

  it('ignores stale loader resolutions on rapid switches', async () => {
    let resolveFirst!: (assets: PieceSetAssets) => void;
    let resolveSecond!: (assets: PieceSetAssets) => void;

    const loader = vi.fn((id: LazyPieceSetId) => {
      if (id === 'chessnut') {
        return new Promise<PieceSetAssets>((resolve) => {
          resolveFirst = resolve;
        });
      }
      return new Promise<PieceSetAssets>((resolve) => {
        resolveSecond = resolve;
      });
    });

    const { rerender } = render(
      <PieceSetProvider pieceSetId="chessnut" loader={loader}>
        <StatusProbe />
      </PieceSetProvider>,
    );

    rerender(
      <PieceSetProvider pieceSetId="spatial" loader={loader}>
        <StatusProbe />
      </PieceSetProvider>,
    );

    await act(async () => {
      resolveSecond(fakeAssets('spatial'));
    });
    expect(screen.getByTestId('active')).toHaveTextContent('spatial');

    await act(async () => {
      resolveFirst(fakeAssets('chessnut'));
    });
    expect(screen.getByTestId('active')).toHaveTextContent('spatial');
  });

  it('falls back to classic with an offline notice when loading fails', async () => {
    const loader = vi.fn().mockRejectedValue(new Error('offline'));
    const { container } = render(
      <PieceSetProvider pieceSetId="fantasy" loader={loader}>
        <StatusProbe />
      </PieceSetProvider>,
    );

    await waitFor(() => {
      expect(screen.getByTestId('loading')).toHaveTextContent('false');
    });
    expect(screen.getByTestId('active')).toHaveTextContent('classic');
    expect(screen.getByTestId('error')).toHaveTextContent(
      'Piece set unavailable offline until loaded once. Using Classic.',
    );
    expect(container.querySelector('svg[data-piece-set="classic"]')).toBeInTheDocument();
  });
});
