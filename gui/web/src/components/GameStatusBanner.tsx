import type { EffectiveOutcome } from '../state/gameTypes';

export interface GameStatusBannerProps {
  outcome: EffectiveOutcome;
}

const DRAW_REASON_LABELS = {
  threefold: 'Threefold repetition',
  fifty_move: '50-move rule',
  insufficient_material: 'Insufficient material',
} as const;

export function GameStatusBanner({ outcome }: GameStatusBannerProps) {
  if (outcome.kind === 'ongoing') {
    return (
      <div
        role="status"
        aria-live="polite"
        aria-atomic="true"
        className="sr-only"
      />
    );
  }

  let bg = 'var(--status-draw)';
  let fg = '#ffffff';
  let title = '';
  let detail = '';

  switch (outcome.kind) {
    case 'checkmate': {
      const winner = outcome.winner === 'w' ? 'White' : 'Black';
      bg = 'var(--status-mate)';
      fg = '#ffffff';
      title = `Checkmate — ${winner} wins`;
      detail = 'King is in check with no legal moves.';
      break;
    }
    case 'stalemate_loss': {
      const winner = outcome.winner === 'w' ? 'White' : 'Black';
      bg = 'var(--status-stalemate)';
      fg = '#161512';
      title = `Stalemate (Loss) — ${winner} wins`;
      detail = 'In Vanguard, having no legal moves always loses.';
      break;
    }
    case 'draw': {
      bg = 'var(--status-draw)';
      fg = '#ffffff';
      title = 'Draw';
      detail = DRAW_REASON_LABELS[outcome.reason];
      break;
    }
    case 'resign': {
      const winner = outcome.winner === 'w' ? 'White' : 'Black';
      const loser = outcome.winner === 'w' ? 'Black' : 'White';
      bg = 'var(--status-mate)';
      fg = '#ffffff';
      title = `${loser} resigned — ${winner} wins`;
      detail = 'Game ended by resignation.';
      break;
    }
    case 'timeout': {
      const winner = outcome.winner === 'w' ? 'White' : 'Black';
      const loser = outcome.winner === 'w' ? 'Black' : 'White';
      bg = 'var(--status-mate)';
      fg = '#ffffff';
      title = `Time out — ${winner} wins`;
      detail = `${loser} ran out of time.`;
      break;
    }
  }

  return (
    <div
      role="status"
      aria-live="polite"
      aria-atomic="true"
      data-banner-kind={outcome.kind}
      className="rounded-md px-3.5 py-2.5 shadow-sm"
      style={{ backgroundColor: bg, color: fg }}
    >
      <div className="text-sm font-bold leading-snug">{title}</div>
      <div className="mt-0.5 text-xs opacity-90">{detail}</div>
    </div>
  );
}
