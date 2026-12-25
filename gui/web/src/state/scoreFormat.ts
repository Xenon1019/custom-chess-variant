import type { GameStatusDto } from '../engine';

/** Matches `engine::tb::TB_THRESHOLD` (scores in `26_000..27_999` represent tablebase wins/losses). */
export const TB_SCORE_THRESHOLD = 26_000;

export function formatScoreText(
  scoreCp: number | null,
  mateMoves: number | null,
  terminalStatus?: GameStatusDto,
): string {
  if (terminalStatus && terminalStatus.kind !== 'ongoing') {
    if (terminalStatus.kind === 'draw') {
      return '0.00';
    }
    return terminalStatus.winner === 'w' ? '1-0' : '0-1';
  }
  if (mateMoves !== null) {
    return `${mateMoves > 0 ? '+' : '-'}M${Math.abs(mateMoves)}`;
  }
  if (scoreCp === null) {
    return '—';
  }
  if (Math.abs(scoreCp) >= TB_SCORE_THRESHOLD) {
    return scoreCp > 0 ? '+TB' : '-TB';
  }
  const pawns = scoreCp / 100;
  if (Math.abs(pawns) < 0.005) {
    return '0.00';
  }
  return `${pawns > 0 ? '+' : ''}${pawns.toFixed(2)}`;
}

export function computeEvalBarDisplay(
  scoreCp: number | null,
  mateMoves: number | null,
  terminalStatus?: GameStatusDto,
): { whitePct: number; label: string; favorsWhite: boolean } {
  if (terminalStatus && terminalStatus.kind !== 'ongoing') {
    if (terminalStatus.kind === 'draw') {
      return { whitePct: 50, label: '0.0', favorsWhite: true };
    }
    const whiteWins = terminalStatus.winner === 'w';
    return {
      whitePct: whiteWins ? 100 : 0,
      label: whiteWins ? '1-0' : '0-1',
      favorsWhite: whiteWins,
    };
  }

  if (mateMoves !== null) {
    const favorsWhite = mateMoves > 0;
    const abs = Math.abs(mateMoves);
    return {
      whitePct: favorsWhite ? 100 : 0,
      label: `${favorsWhite ? '' : '-'}M${abs}`,
      favorsWhite,
    };
  }

  if (scoreCp === null) {
    return { whitePct: 50, label: '—', favorsWhite: true };
  }

  if (Math.abs(scoreCp) >= TB_SCORE_THRESHOLD) {
    const favorsWhite = scoreCp > 0;
    return {
      whitePct: favorsWhite ? 98 : 2,
      label: favorsWhite ? 'TB' : '-TB',
      favorsWhite,
    };
  }

  const logistic = 50 + 50 * (2 / (1 + Math.exp(-0.0038 * scoreCp)) - 1);
  const whitePct = Math.max(4, Math.min(96, logistic));
  const pawns = scoreCp / 100;
  const formatted =
    Math.abs(pawns) < 0.05 ? '0.0' : `${pawns > 0 ? '+' : ''}${pawns.toFixed(1)}`;
  return { whitePct, label: formatted, favorsWhite: scoreCp >= 0 };
}
