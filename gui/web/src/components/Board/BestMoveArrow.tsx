import { useId } from 'react';

export interface AnalysisArrow {
  from: number;
  to: number;
  rank: number;
}

interface BestMoveArrowProps {
  arrow?: { from: number; to: number } | null;
  arrows?: AnalysisArrow[];
  highlightedRank?: number | null;
  flipped: boolean;
}

const SECONDARY_OPACITY: Record<number, number> = {
  2: 0.5,
  3: 0.38,
  4: 0.28,
  5: 0.22,
};

function squareCenter(sq: number, flipped: boolean): { x: number; y: number } {
  const file = sq & 7;
  const rank = sq >> 3;
  const col = flipped ? 7 - file : file;
  const row = flipped ? rank : 7 - rank;
  return { x: col * 12.5 + 6.25, y: row * 12.5 + 6.25 };
}

function normalizeArrows(
  arrow?: { from: number; to: number } | null,
  arrows?: AnalysisArrow[],
): AnalysisArrow[] {
  const raw: AnalysisArrow[] =
    arrows && arrows.length > 0
      ? arrows
      : arrow
        ? [{ from: arrow.from, to: arrow.to, rank: 1 }]
        : [];
  const bestByMove = new Map<string, AnalysisArrow>();
  for (const item of raw) {
    if (item.from === item.to) {
      continue;
    }
    const key = `${item.from}-${item.to}`;
    const existing = bestByMove.get(key);
    if (!existing || item.rank < existing.rank) {
      bestByMove.set(key, item);
    }
  }
  return Array.from(bestByMove.values());
}

export function BestMoveArrow({
  arrow = null,
  arrows,
  highlightedRank = null,
  flipped,
}: BestMoveArrowProps) {
  const idPrefix = useId().replace(/:/g, '');
  const primaryMarkerId = `${idPrefix}-arrow-primary`;
  const secondaryMarkerId = `${idPrefix}-arrow-secondary`;
  const deduped = normalizeArrows(arrow, arrows);
  if (deduped.length === 0) {
    return null;
  }

  // Draw secondary arrows (highest rank first), then rank 1, then highlighted arrow on top.
  const ordered = [...deduped].sort((a, b) => {
    const aHighlighted = highlightedRank !== null && a.rank === highlightedRank;
    const bHighlighted = highlightedRank !== null && b.rank === highlightedRank;
    if (aHighlighted !== bHighlighted) {
      return aHighlighted ? 1 : -1;
    }
    return b.rank - a.rank;
  });

  const hasHighlight =
    highlightedRank !== null && deduped.some((item) => item.rank === highlightedRank);

  return (
    <svg
      viewBox="0 0 100 100"
      className="pointer-events-none absolute inset-0 z-30 h-full w-full"
      aria-hidden="true"
    >
      <defs>
        <marker
          id={primaryMarkerId}
          viewBox="0 0 10 10"
          refX="5"
          refY="5"
          markerWidth="3.2"
          markerHeight="3.2"
          orient="auto-start-reverse"
        >
          <path d="M 0 0 L 10 5 L 0 10 z" fill="#4f8f5b" />
        </marker>
        <marker
          id={secondaryMarkerId}
          viewBox="0 0 10 10"
          refX="5"
          refY="5"
          markerWidth="3.2"
          markerHeight="3.2"
          orient="auto-start-reverse"
        >
          <path d="M 0 0 L 10 5 L 0 10 z" fill="#5b9bd5" />
        </marker>
      </defs>
      {ordered.map((item) => {
        const start = squareCenter(item.from, flipped);
        const end = squareCenter(item.to, flipped);
        const dx = end.x - start.x;
        const dy = end.y - start.y;
        const len = Math.hypot(dx, dy);
        if (len < 0.1) {
          return null;
        }
        const ux = dx / len;
        const uy = dy / len;
        // Pull line endpoint slightly back from arrowhead tip.
        const shaftEndX = end.x - ux * 3.1;
        const shaftEndY = end.y - uy * 3.1;

        const isPrimary = item.rank === 1;
        const isHighlighted = hasHighlight && item.rank === highlightedRank;
        const stroke = isPrimary ? '#4f8f5b' : '#5b9bd5';
        const markerId = isPrimary ? primaryMarkerId : secondaryMarkerId;
        const strokeWidth = isPrimary ? 2.35 : isHighlighted ? 2.2 : 1.75;
        const opacity = isPrimary
          ? isHighlighted
            ? 0.95
            : hasHighlight
              ? 0.45
              : 0.85
          : isHighlighted
            ? 0.92
            : hasHighlight
              ? 0.2
              : (SECONDARY_OPACITY[item.rank] ?? 0.22);

        return (
          <g key={`${item.from}-${item.to}`} data-arrow-rank={item.rank} opacity={opacity}>
            <line
              x1={start.x}
              y1={start.y}
              x2={shaftEndX}
              y2={shaftEndY}
              stroke={stroke}
              strokeWidth={strokeWidth}
              strokeLinecap="round"
              markerEnd={`url(#${markerId})`}
            />
          </g>
        );
      })}
    </svg>
  );
}
