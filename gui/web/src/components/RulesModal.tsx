import { useRef } from 'react';
import { useModalFocus } from '../hooks/useModalFocus';

export interface RulesModalProps {
  open: boolean;
  onClose: () => void;
}

const RULES_SUMMARY = [
  {
    title: 'Starting Setup',
    body: 'White starts with King on d1 and Queen on e1. Black keeps the standard back rank (Queen on d8, King on e8).',
  },
  {
    title: 'No Castling or En Passant',
    body: 'Castling and en passant captures are disabled. Input FENs with castling or EP tokens are normalized to "- -".',
  },
  {
    title: 'Single-Square Pawn Pushes',
    body: 'Pawns move at most 1 square forward on every move, including from their starting rank.',
  },
  {
    title: 'Mandatory Pawn Captures (Per-Pawn)',
    body: 'If a pawn attacks an enemy piece diagonally, that pawn cannot push forward — even if the capture is illegal due to a pin or check. Other pieces and pawns remain free to move.',
  },
  {
    title: 'Blocked Asymmetric Knights',
    body: 'Knights move 2 squares orthogonally then 1 square perpendicular. Both intermediate squares along the 2-square leg must be empty, making knight attacks asymmetric.',
  },
  {
    title: 'Destination-File Promotion',
    body: 'Promotion piece is fixed by destination file for both colors: a/h = Rook, b/g = Knight, c/f = Bishop, d/e = Queen (never King).',
  },
  {
    title: 'Endgames & Draws',
    body: 'Having no legal moves always loses — both checkmate and stalemate count as a loss. Draws occur only by threefold repetition, the 50-move rule (mate/stalemate on move 50 overrides draw), or insufficient material.',
  },
] as const;

export function RulesModal({ open, onClose }: RulesModalProps) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useModalFocus(open, dialogRef);

  if (!open) {
    return null;
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-[2px]"
      onClick={onClose}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="vanguard-rules-title"
        className="max-h-[90dvh] w-full max-w-lg overflow-y-auto rounded-lg border p-5 shadow-2xl focus:outline-none"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 id="vanguard-rules-title" className="text-base font-bold">
            Vanguard Rules Summary
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close rules modal"
            className="min-h-[44px] min-w-[44px] rounded text-lg leading-none transition-colors hover:brightness-125 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px] lg:min-w-[36px]"
            style={{ color: 'var(--text-muted)' }}
          >
            &times;
          </button>
        </div>

        <ol className="flex flex-col gap-3 text-sm">
          {RULES_SUMMARY.map((rule, idx) => (
            <li
              key={rule.title}
              className="rounded border p-3"
              style={{ backgroundColor: 'var(--bg-app)', borderColor: 'var(--border)' }}
            >
              <div className="font-semibold" style={{ color: 'var(--text-primary)' }}>
                {idx + 1}. {rule.title}
              </div>
              <p className="mt-1 text-xs leading-relaxed" style={{ color: 'var(--text-muted)' }}>
                {rule.body}
              </p>
            </li>
          ))}
        </ol>

        <div className="mt-4 flex flex-wrap items-center justify-between gap-2 text-xs" style={{ color: 'var(--text-muted)' }}>
          <span>Shortcuts: ←/→/Home/End history · ↑/↓ variations · F flip · Space analyze</span>
          <button
            type="button"
            onClick={onClose}
            className="min-h-[44px] rounded px-4 text-xs font-semibold text-white transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[38px]"
            style={{ backgroundColor: 'var(--accent)' }}
          >
            Got it
          </button>
        </div>
      </div>
    </div>
  );
}
