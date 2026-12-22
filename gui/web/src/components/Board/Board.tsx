import { useEffect, useMemo, useRef, useState } from 'react';
import type {
  CSSProperties,
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
} from 'react';
import type { ColorCode, LegalMoveDto, PieceDto, PositionSnapshot } from '../../engine';
import { BOARD_THEMES, type BoardThemeId } from '../../theme/boardThemes';
import { BestMoveArrow, type AnalysisArrow } from './BestMoveArrow';
import { PieceIcon } from './Pieces';

const FILES = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'] as const;
const PIECE_NAMES: Record<PieceDto['piece'], string> = {
  p: 'Pawn',
  n: 'Knight',
  b: 'Bishop',
  r: 'Rook',
  q: 'Queen',
  k: 'King',
};

export function squareToAlgebraic(sq: number): string {
  const file = sq & 7;
  const rank = sq >> 3;
  return `${FILES[file]}${rank + 1}`;
}

function visualCoords(sq: number, flipped: boolean): { col: number; row: number } {
  const file = sq & 7;
  const rank = sq >> 3;
  return {
    col: flipped ? 7 - file : file,
    row: flipped ? rank : 7 - rank,
  };
}

export interface BoardProps {
  snapshot: PositionSnapshot;
  flipped: boolean;
  themeId: BoardThemeId;
  lastMove: { from: number; to: number } | null;
  bestMoveArrow?: { from: number; to: number } | null;
  analysisArrows?: AnalysisArrow[];
  highlightedArrowRank?: number | null;
  interactive?: boolean;
  premoveColor?: ColorCode | null;
  premove?: { from: number; to: number } | null;
  onSetPremove?: (move: { from: number; to: number } | null) => void;
  onMove: (uci: string) => void;
}

interface DragState {
  pointerId: number;
  fromSq: number;
  piece: PieceDto;
  startX: number;
  startY: number;
  clientX: number;
  clientY: number;
  squareSize: number;
  active: boolean;
  wasSelectedOnDown: boolean;
}

export function Board({
  snapshot,
  flipped,
  themeId,
  lastMove,
  bestMoveArrow = null,
  analysisArrows,
  highlightedArrowRank = null,
  interactive = true,
  premoveColor = null,
  premove = null,
  onSetPremove,
  onMove,
}: BoardProps) {
  const canPremove = !interactive && premoveColor !== null && Boolean(onSetPremove);
  const theme = BOARD_THEMES[themeId];
  const boardRef = useRef<HTMLDivElement | null>(null);
  const squareBtnRefs = useRef<Array<HTMLButtonElement | null>>(Array(64).fill(null));
  const droppedRef = useRef<{ from: number; to: number; ply: number } | null>(null);
  const ply = snapshot.historyUci.length;
  const prevPlyRef = useRef(ply);
  const animatePlyRef = useRef(-1);
  const [selectedSq, setSelectedSq] = useState<number | null>(null);
  const [focusedSq, setFocusedSq] = useState<number>(3); // d1 (White King in Vanguard)
  const [drag, setDrag] = useState<DragState | null>(null);

  const isForwardStep =
    ply === prevPlyRef.current ? animatePlyRef.current === ply : ply === prevPlyRef.current + 1;

  useEffect(() => {
    if (ply !== prevPlyRef.current) {
      animatePlyRef.current = ply === prevPlyRef.current + 1 ? ply : -1;
      prevPlyRef.current = ply;
    }
  }, [ply]);

  // Clear selection whenever the position or interaction mode changes.
  useEffect(() => {
    setSelectedSq(null);
    setDrag(null);
  }, [snapshot.fen, ply, canPremove]);

  const legalByOrigin = useMemo(() => {
    const map = new Map<number, LegalMoveDto[]>();
    for (const mv of snapshot.legalMoves) {
      const list = map.get(mv.from);
      if (list) {
        list.push(mv);
      } else {
        map.set(mv.from, [mv]);
      }
    }
    return map;
  }, [snapshot.legalMoves]);

  const activeOrigin = drag?.active ? drag.fromSq : selectedSq;
  const targetsForSelected = useMemo(() => {
    const map = new Map<number, LegalMoveDto>();
    // Never render legal-move dots during premove selection (zero TS rule logic).
    if (!interactive || activeOrigin === null) {
      return map;
    }
    for (const mv of legalByOrigin.get(activeOrigin) ?? []) {
      map.set(mv.to, mv);
    }
    return map;
  }, [interactive, activeOrigin, legalByOrigin]);

  const commitMove = (mv: LegalMoveDto, viaDrag: boolean) => {
    if (viaDrag) {
      droppedRef.current = { from: mv.from, to: mv.to, ply: snapshot.historyUci.length + 1 };
    } else {
      droppedRef.current = null;
    }
    setSelectedSq(null);
    setDrag(null);
    onMove(mv.uci);
  };

  const resolveSquareFromPoint = (clientX: number, clientY: number): number | null => {
    const el = boardRef.current;
    if (!el) {
      return null;
    }
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      return null;
    }
    const col = Math.floor(((clientX - rect.left) / rect.width) * 8);
    const row = Math.floor(((clientY - rect.top) / rect.height) * 8);
    if (col < 0 || col > 7 || row < 0 || row > 7) {
      return null;
    }
    const file = flipped ? 7 - col : col;
    const rank = flipped ? row : 7 - row;
    return rank * 8 + file;
  };

  const activateSquare = (sq: number) => {
    if (canPremove) {
      if (selectedSq !== null) {
        if (selectedSq === sq) {
          setSelectedSq(null);
          if (premove?.from === sq) {
            onSetPremove?.(null);
          }
          return;
        }
        onSetPremove?.({ from: selectedSq, to: sq });
        setSelectedSq(null);
        return;
      }
      const piece = snapshot.board[sq];
      if (piece && piece.color === premoveColor) {
        setSelectedSq(sq);
      } else if (premove !== null) {
        onSetPremove?.(null);
      }
      return;
    }

    if (!interactive) {
      return;
    }
    if (selectedSq !== null) {
      const targetMove = targetsForSelected.get(sq);
      if (targetMove) {
        commitMove(targetMove, false);
        return;
      }
      if (selectedSq === sq) {
        setSelectedSq(null);
        return;
      }
    }
    const piece = snapshot.board[sq];
    if (piece && piece.color === snapshot.sideToMove) {
      setSelectedSq(sq);
    } else {
      setSelectedSq(null);
    }
  };

  const handleSquareKeyDown = (
    event: ReactKeyboardEvent<HTMLButtonElement>,
    sq: number,
  ) => {
    const file = sq & 7;
    const rank = sq >> 3;
    let nextSq: number | null = null;

    switch (event.key) {
      case 'ArrowLeft':
        nextSq = flipped
          ? file < 7 ? rank * 8 + (file + 1) : sq
          : file > 0 ? rank * 8 + (file - 1) : sq;
        break;
      case 'ArrowRight':
        nextSq = flipped
          ? file > 0 ? rank * 8 + (file - 1) : sq
          : file < 7 ? rank * 8 + (file + 1) : sq;
        break;
      case 'ArrowUp':
        nextSq = flipped
          ? rank > 0 ? (rank - 1) * 8 + file : sq
          : rank < 7 ? (rank + 1) * 8 + file : sq;
        break;
      case 'ArrowDown':
        nextSq = flipped
          ? rank < 7 ? (rank + 1) * 8 + file : sq
          : rank > 0 ? (rank - 1) * 8 + file : sq;
        break;
      case 'Enter':
      case ' ':
        event.preventDefault();
        event.stopPropagation();
        activateSquare(sq);
        return;
      case 'Escape':
        if (selectedSq !== null || (canPremove && premove !== null)) {
          event.preventDefault();
          event.stopPropagation();
          setSelectedSq(null);
          if (canPremove && premove !== null) {
            onSetPremove?.(null);
          }
        }
        return;
      default:
        return;
    }

    if (nextSq !== null) {
      event.preventDefault();
      event.stopPropagation();
      setFocusedSq(nextSq);
      squareBtnRefs.current[nextSq]?.focus();
    }
  };

  const handleSquarePointerDown = (
    event: ReactPointerEvent<HTMLButtonElement>,
    sq: number,
  ) => {
    if ((!interactive && !canPremove) || event.isPrimary === false || event.button !== 0 || drag?.active) {
      return;
    }

    if (canPremove) {
      if (selectedSq !== null && sq !== selectedSq) {
        onSetPremove?.({ from: selectedSq, to: sq });
        setSelectedSq(null);
        setDrag(null);
        return;
      }
      const piece = snapshot.board[sq];
      if (piece && piece.color === premoveColor) {
        const rect = boardRef.current?.getBoundingClientRect();
        const squareSize = rect && rect.width > 0 ? rect.width / 8 : 56;
        const wasSelectedOnDown = selectedSq === sq;
        setSelectedSq(sq);
        setFocusedSq(sq);
        setDrag({
          pointerId: event.pointerId,
          fromSq: sq,
          piece,
          startX: event.clientX,
          startY: event.clientY,
          clientX: event.clientX,
          clientY: event.clientY,
          squareSize,
          active: false,
          wasSelectedOnDown,
        });
        if (typeof boardRef.current?.setPointerCapture === 'function') {
          try {
            boardRef.current.setPointerCapture(event.pointerId);
          } catch {
            // Safe ignore on synthetic events / browsers without capture.
          }
        }
      } else {
        setSelectedSq(null);
        setDrag(null);
        if (premove !== null) {
          onSetPremove?.(null);
        }
      }
      return;
    }

    // If a legal target of the currently selected square is clicked, execute immediately.
    if (selectedSq !== null) {
      const targetMove = targetsForSelected.get(sq);
      if (targetMove) {
        commitMove(targetMove, false);
        return;
      }
    }

    const piece = snapshot.board[sq];
    if (piece && piece.color === snapshot.sideToMove) {
      const rect = boardRef.current?.getBoundingClientRect();
      const squareSize = rect && rect.width > 0 ? rect.width / 8 : 56;
      const wasSelectedOnDown = selectedSq === sq;
      setSelectedSq(sq);
      setFocusedSq(sq);
      setDrag({
        pointerId: event.pointerId,
        fromSq: sq,
        piece,
        startX: event.clientX,
        startY: event.clientY,
        clientX: event.clientX,
        clientY: event.clientY,
        squareSize,
        active: false,
        wasSelectedOnDown,
      });
      if (typeof boardRef.current?.setPointerCapture === 'function') {
        try {
          boardRef.current.setPointerCapture(event.pointerId);
        } catch {
          // Safe ignore on synthetic events / browsers without capture.
        }
      }
    } else {
      setSelectedSq(null);
      setDrag(null);
    }
  };

  const handleBoardPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!drag || event.pointerId !== drag.pointerId) {
      return;
    }
    const dist = Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY);
    setDrag((prev) =>
      prev
        ? {
            ...prev,
            clientX: event.clientX,
            clientY: event.clientY,
            active: prev.active || dist > 4,
          }
        : null,
    );
  };

  const handleBoardPointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!drag || event.pointerId !== drag.pointerId) {
      return;
    }
    if (drag.active) {
      const dropSq = resolveSquareFromPoint(event.clientX, event.clientY);
      if (dropSq !== null && dropSq !== drag.fromSq) {
        if (canPremove) {
          onSetPremove?.({ from: drag.fromSq, to: dropSq });
          setSelectedSq(null);
          setDrag(null);
          return;
        }
        const mv = (legalByOrigin.get(drag.fromSq) ?? []).find((m) => m.to === dropSq);
        if (mv) {
          commitMove(mv, true);
          return;
        }
      }
      setDrag(null);
    } else {
      if (drag.wasSelectedOnDown) {
        setSelectedSq(null);
        if (canPremove && premove?.from === drag.fromSq) {
          onSetPremove?.(null);
        }
      }
      setDrag(null);
    }
  };

  const handleBoardPointerCancel = () => {
    setDrag(null);
  };

  const shouldSlideLastMove =
    isForwardStep &&
    lastMove !== null &&
    !(
      droppedRef.current &&
      droppedRef.current.from === lastMove.from &&
      droppedRef.current.to === lastMove.to &&
      droppedRef.current.ply === ply
    );

  let slideStyle: CSSProperties | undefined;
  if (lastMove && shouldSlideLastMove) {
    const fromPos = visualCoords(lastMove.from, flipped);
    const toPos = visualCoords(lastMove.to, flipped);
    slideStyle = {
      ['--slide-dx' as string]: `${(fromPos.col - toPos.col) * 100}%`,
      ['--slide-dy' as string]: `${(fromPos.row - toPos.row) * 100}%`,
    };
  }

  const rows = [];
  for (let row = 0; row < 8; row++) {
    const cells = [];
    for (let col = 0; col < 8; col++) {
      const file = flipped ? 7 - col : col;
      const rank = flipped ? row : 7 - row;
      const sq = rank * 8 + file;
      const algebraic = squareToAlgebraic(sq);
      const isLight = ((file + rank) & 1) === 1;
      const piece = snapshot.board[sq];
      const isLast = lastMove !== null && (lastMove.from === sq || lastMove.to === sq);
      const isPremove = premove !== null && (premove.from === sq || premove.to === sq);
      const isSelected = activeOrigin === sq;
      const isCheck = snapshot.inCheckSquare === sq;
      const targetMove = targetsForSelected.get(sq);
      const isDraggedOrigin = drag?.active && drag.fromSq === sq;
      const isSlidingPiece =
        shouldSlideLastMove && lastMove !== null && lastMove.to === sq && piece !== null;

      cells.push(
        <div
          key={sq}
          role="gridcell"
          className="relative flex aspect-square w-full"
        >
          <button
            ref={(el) => {
              squareBtnRefs.current[sq] = el;
            }}
            type="button"
            tabIndex={sq === focusedSq ? 0 : -1}
            data-square={algebraic}
            data-piece={piece ? `${piece.color}${piece.piece}` : undefined}
            aria-label={
              piece
                ? `${algebraic} ${piece.color === 'w' ? 'White' : 'Black'} ${PIECE_NAMES[piece.piece]}`
                : algebraic
            }
            onFocus={() => setFocusedSq(sq)}
            onKeyDown={(e) => handleSquareKeyDown(e, sq)}
            onPointerDown={(e) => handleSquarePointerDown(e, sq)}
            className="relative flex h-full w-full items-center justify-center p-0 select-none focus:outline-none focus-visible:z-30 focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)]"
            style={{
              backgroundColor: isLight ? theme.light : theme.dark,
              cursor:
                (interactive && piece?.color === snapshot.sideToMove) ||
                (canPremove && piece?.color === premoveColor)
                  ? 'grab'
                  : targetMove || (canPremove && selectedSq !== null)
                    ? 'pointer'
                    : 'default',
            }}
          >
            {isLast && (
              <span
                aria-hidden="true"
                className="pointer-events-none absolute inset-0"
                style={{ backgroundColor: theme.lastMove }}
              />
            )}

            {isPremove && (
              <span
                aria-hidden="true"
                data-premove={algebraic}
                className="pointer-events-none absolute inset-0"
                style={{ backgroundColor: theme.premove }}
              />
            )}

            {isSelected && (
              <span
                aria-hidden="true"
                className="pointer-events-none absolute inset-0"
                style={{ backgroundColor: theme.selected }}
              />
            )}

            {isCheck && (
              <span
                aria-hidden="true"
                data-check="true"
                className="pointer-events-none absolute inset-0"
                style={{
                  background:
                    'radial-gradient(circle at center, rgba(224, 62, 62, 0.92) 0%, rgba(201, 74, 74, 0.55) 48%, rgba(201, 74, 74, 0) 78%)',
                }}
              />
            )}

            {col === 0 && (
              <span
                aria-hidden="true"
                className="pointer-events-none absolute top-[2px] left-[3px] text-[10px] leading-none font-semibold"
                style={{ color: isLight ? theme.coordOnLight : theme.coordOnDark }}
              >
                {rank + 1}
              </span>
            )}

            {row === 7 && (
              <span
                aria-hidden="true"
                className="pointer-events-none absolute right-[3px] bottom-[2px] text-[10px] leading-none font-semibold"
                style={{ color: isLight ? theme.coordOnLight : theme.coordOnDark }}
              >
                {FILES[file]}
              </span>
            )}

            {piece && (
              <div
                key={isSlidingPiece ? `slide-${ply}-${sq}` : `p-${sq}`}
                className={`pointer-events-none z-10 h-[86%] w-[86%] select-none ${
                  isSlidingPiece ? 'piece-slide' : ''
                } ${isDraggedOrigin ? 'opacity-25' : 'opacity-100'}`}
                style={isSlidingPiece ? slideStyle : undefined}
              >
                <PieceIcon color={piece.color} piece={piece.piece} className="h-full w-full" />
              </div>
            )}

            {targetMove && !targetMove.isCapture && (
              <span
                aria-hidden="true"
                data-legal-dot={algebraic}
                className="pointer-events-none z-20 h-[26%] w-[26%] rounded-full"
                style={{ backgroundColor: 'rgba(0, 0, 0, 0.22)' }}
              />
            )}

            {targetMove && targetMove.isCapture && (
              <span
                aria-hidden="true"
                data-legal-capture={algebraic}
                className="pointer-events-none absolute inset-[6%] z-20 rounded-full"
                style={{ border: '4px solid rgba(0, 0, 0, 0.26)' }}
              />
            )}
          </button>
        </div>,
      );
    }
    rows.push(
      <div key={row} role="row" className="contents">
        {cells}
      </div>,
    );
  }

  return (
    <div className="relative aspect-square w-full select-none">
      <div
        ref={boardRef}
        role="grid"
        aria-label="Vanguard chessboard"
        className="grid h-full w-full grid-cols-8 grid-rows-8 overflow-hidden rounded-none border-y shadow-[0_8px_28px_rgba(0,0,0,0.45)] sm:rounded-[4px] sm:border"
        style={{
          borderColor: 'var(--border)',
          touchAction: 'none',
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          if (premove !== null) {
            onSetPremove?.(null);
          }
          setSelectedSq(null);
          setDrag(null);
        }}
        onPointerMove={handleBoardPointerMove}
        onPointerUp={handleBoardPointerUp}
        onPointerCancel={handleBoardPointerCancel}
        onLostPointerCapture={handleBoardPointerCancel}
      >
        {rows}
      </div>

      <BestMoveArrow
        arrow={bestMoveArrow}
        arrows={analysisArrows}
        highlightedRank={highlightedArrowRank}
        flipped={flipped}
      />

      {drag?.active && (
        <div
          aria-hidden="true"
          className="pointer-events-none fixed z-50"
          style={{
            left: drag.clientX,
            top: drag.clientY,
            width: drag.squareSize,
            height: drag.squareSize,
            transform: 'translate(-50%, -50%)',
          }}
        >
          <PieceIcon color={drag.piece.color} piece={drag.piece.piece} className="h-full w-full" />
        </div>
      )}
    </div>
  );
}
