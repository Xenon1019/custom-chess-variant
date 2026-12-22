interface BestMoveArrowProps {
  arrow: { from: number; to: number } | null;
  flipped: boolean;
}

function squareCenter(sq: number, flipped: boolean): { x: number; y: number } {
  const file = sq & 7;
  const rank = sq >> 3;
  const col = flipped ? 7 - file : file;
  const row = flipped ? rank : 7 - rank;
  return { x: col * 12.5 + 6.25, y: row * 12.5 + 6.25 };
}

export function BestMoveArrow({ arrow, flipped }: BestMoveArrowProps) {
  if (!arrow || arrow.from === arrow.to) {
    return null;
  }
  const start = squareCenter(arrow.from, flipped);
  const end = squareCenter(arrow.to, flipped);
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

  return (
    <svg
      viewBox="0 0 100 100"
      className="pointer-events-none absolute inset-0 z-30 h-full w-full"
      aria-hidden="true"
    >
      <defs>
        <marker
          id="vanguard-best-arrow"
          viewBox="0 0 10 10"
          refX="5"
          refY="5"
          markerWidth="3.2"
          markerHeight="3.2"
          orient="auto-start-reverse"
        >
          <path d="M 0 0 L 10 5 L 0 10 z" fill="rgba(79, 143, 91, 0.88)" />
        </marker>
      </defs>
      <line
        x1={start.x}
        y1={start.y}
        x2={shaftEndX}
        y2={shaftEndY}
        stroke="rgba(79, 143, 91, 0.82)"
        strokeWidth="2.35"
        strokeLinecap="round"
        markerEnd="url(#vanguard-best-arrow)"
      />
    </svg>
  );
}
