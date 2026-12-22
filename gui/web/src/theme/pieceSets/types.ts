import type { ColorCode, PieceType } from '../../engine';

export type PieceAssetKey =
  | 'wK'
  | 'wQ'
  | 'wR'
  | 'wB'
  | 'wN'
  | 'wP'
  | 'bK'
  | 'bQ'
  | 'bR'
  | 'bB'
  | 'bN'
  | 'bP';

export type PieceSetAssets = Readonly<Record<PieceAssetKey, string>>;

export interface PieceSetMeta {
  id: string;
  label: string;
  builtin?: boolean;
  author: string;
  license: string;
}

export function toPieceAssetKey(color: ColorCode, piece: PieceType): PieceAssetKey {
  return `${color}${piece.toUpperCase()}` as PieceAssetKey;
}
