import { useEffect, useMemo, useRef, useState } from 'react';
import type {
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
} from 'react';
import type { ColorCode, EngineAdapter, PieceDto, PieceType } from '../engine';
import { useModalFocus } from '../hooks/useModalFocus';
import {
  createEmptyEditorState,
  createKingsOnlyEditorState,
  parseEditorBoardFromFen,
  validateEditorPosition,
  type EditorBoardState,
  type EditorTool,
} from '../state/boardEditor';
import type { GameMode } from '../state/gameTypes';
import { BOARD_THEMES, type BoardThemeId } from '../theme/boardThemes';
import { PieceIcon } from './Board/Pieces';

const FILES = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'] as const;
const PALETTE_PIECES: PieceType[] = ['k', 'q', 'r', 'b', 'n', 'p'];
const PIECE_NAMES: Record<PieceType, string> = {
  p: 'Pawn',
  n: 'Knight',
  b: 'Bishop',
  r: 'Rook',
  q: 'Queen',
  k: 'King',
};

const TARGET_MODE_OPTIONS: Array<{ id: GameMode; label: string }> = [
  { id: 'play_ai', label: 'Play vs Vanguard' },
  { id: 'pass_and_play', label: 'Pass & Play' },
  { id: 'analysis', label: 'Analysis' },
  { id: 'ai_vs_ai', label: 'Engine vs Engine' },
];

export interface BoardEditorModalProps {
  open: boolean;
  adapter: EngineAdapter | null;
  initialFen: string;
  initialMode: GameMode;
  initialFlipped: boolean;
  themeId: BoardThemeId;
  onApply: (fen: string, targetMode: GameMode) => void;
  onClose: () => void;
}

interface EditorDragState {
  pointerId: number;
  fromSq: number;
  piece: PieceDto;
  startX: number;
  startY: number;
  clientX: number;
  clientY: number;
  squareSize: number;
  active: boolean;
}

function squareToAlgebraic(sq: number): string {
  return `${FILES[sq & 7]}${(sq >> 3) + 1}`;
}

function formatValidStatus(
  sideToMove: ColorCode,
  inCheckSquare: number | null,
  statusKind: 'ongoing' | 'checkmate' | 'stalemate_loss' | 'draw',
): string {
  switch (statusKind) {
    case 'checkmate':
      return 'Valid · Checkmate';
    case 'stalemate_loss':
      return 'Valid · Stalemate (Loss)';
    case 'draw':
      return 'Valid · Draw';
    case 'ongoing':
      if (inCheckSquare !== null) {
        return `Valid · ${sideToMove === 'w' ? 'White' : 'Black'} in check`;
      }
      return 'Valid · Ongoing';
  }
}

export function BoardEditorModal({
  open,
  adapter,
  initialFen,
  initialMode,
  initialFlipped,
  themeId,
  onApply,
  onClose,
}: BoardEditorModalProps) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const boardRef = useRef<HTMLDivElement | null>(null);
  const squareBtnRefs = useRef<Array<HTMLButtonElement | null>>(Array(64).fill(null));
  const dragMovedRef = useRef(false);
  useModalFocus(open, dialogRef);

  const [editorState, setEditorState] = useState<EditorBoardState>(() =>
    parseEditorBoardFromFen(initialFen),
  );
  const [tool, setTool] = useState<EditorTool>({ kind: 'place', color: 'w', piece: 'q' });
  const [editorFlipped, setEditorFlipped] = useState(initialFlipped);
  const [targetMode, setTargetMode] = useState<GameMode>(initialMode);
  const [selectedMoveSq, setSelectedMoveSq] = useState<number | null>(null);
  const [focusedSq, setFocusedSq] = useState<number>(3);
  const [drag, setDrag] = useState<EditorDragState | null>(null);
  const [halfmoveDraft, setHalfmoveDraft] = useState('0');
  const [fullmoveDraft, setFullmoveDraft] = useState('1');

  useEffect(() => {
    if (!open) {
      return;
    }
    const seedFen = initialFen || adapter?.startposFen() || '';
    const parsed = parseEditorBoardFromFen(seedFen);
    setEditorState(parsed);
    setHalfmoveDraft(String(parsed.halfmove));
    setFullmoveDraft(String(parsed.fullmove));
    setEditorFlipped(initialFlipped);
    setTargetMode(initialMode);
    setSelectedMoveSq(null);
    setDrag(null);
    setTool({ kind: 'place', color: 'w', piece: 'q' });
  }, [open, initialFen, initialMode, initialFlipped, adapter]);

  const validation = useMemo(() => {
    if (!open || !adapter) {
      return null;
    }
    return validateEditorPosition(adapter, editorState);
  }, [open, adapter, editorState]);

  if (!open) {
    return null;
  }

  const theme = BOARD_THEMES[themeId];

  const setSquare = (sq: number, piece: PieceDto | null) => {
    setEditorState((prev) => {
      const next = [...prev.squares];
      next[sq] = piece;
      return { ...prev, squares: next };
    });
  };

  const applyToolToSquare = (sq: number) => {
    if (tool.kind === 'erase') {
      setSelectedMoveSq(null);
      setSquare(sq, null);
      return;
    }

    if (tool.kind === 'place') {
      setSelectedMoveSq(null);
      setEditorState((prev) => {
        const existing = prev.squares[sq];
        const next = [...prev.squares];
        if (existing && existing.color === tool.color && existing.piece === tool.piece) {
          next[sq] = null;
        } else {
          next[sq] = { color: tool.color, piece: tool.piece };
        }
        return { ...prev, squares: next };
      });
      return;
    }

    // Move tool
    const clickedPiece = editorState.squares[sq];
    if (selectedMoveSq === null) {
      if (clickedPiece) {
        setSelectedMoveSq(sq);
      }
      return;
    }
    if (selectedMoveSq === sq) {
      setSelectedMoveSq(null);
      return;
    }
    const movingPiece = editorState.squares[selectedMoveSq];
    if (!movingPiece) {
      setSelectedMoveSq(clickedPiece ? sq : null);
      return;
    }
    setEditorState((prev) => {
      const next = [...prev.squares];
      next[selectedMoveSq] = null;
      next[sq] = movingPiece;
      return { ...prev, squares: next };
    });
    setSelectedMoveSq(null);
  };

  const handleSelectTool = (nextTool: EditorTool) => {
    setTool(nextTool);
    setSelectedMoveSq(null);
    setDrag(null);
  };

  const loadPresetState = (next: EditorBoardState) => {
    setEditorState(next);
    setHalfmoveDraft(String(next.halfmove));
    setFullmoveDraft(String(next.fullmove));
    setSelectedMoveSq(null);
    setDrag(null);
  };

  const handlePointerDown = (sq: number, e: ReactPointerEvent<HTMLButtonElement>) => {
    if (!e.isPrimary || e.button !== 0 || tool.kind !== 'move' || drag) {
      return;
    }
    const piece = editorState.squares[sq];
    if (!piece) {
      return;
    }
    const rect = boardRef.current?.getBoundingClientRect();
    const squareSize = rect ? rect.width / 8 : 48;
    dragMovedRef.current = false;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    setDrag({
      pointerId: e.pointerId,
      fromSq: sq,
      piece,
      startX: e.clientX,
      startY: e.clientY,
      clientX: e.clientX,
      clientY: e.clientY,
      squareSize,
      active: false,
    });
  };

  const handlePointerMove = (e: ReactPointerEvent<HTMLButtonElement>) => {
    if (!drag || e.pointerId !== drag.pointerId) {
      return;
    }
    const dx = e.clientX - drag.startX;
    const dy = e.clientY - drag.startY;
    const active = drag.active || Math.hypot(dx, dy) > 6;
    if (active) {
      dragMovedRef.current = true;
    }
    setDrag((prev) =>
      prev && prev.pointerId === e.pointerId
        ? { ...prev, clientX: e.clientX, clientY: e.clientY, active }
        : prev,
    );
  };

  const finishDrag = (e: ReactPointerEvent<HTMLButtonElement>) => {
    if (!drag || e.pointerId !== drag.pointerId) {
      return;
    }
    const activeDrag = drag;
    setDrag(null);
    if (!activeDrag.active) {
      return;
    }
    const rect = boardRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) {
      return;
    }
    const relX = e.clientX - rect.left;
    const relY = e.clientY - rect.top;
    if (relX < 0 || relY < 0 || relX >= rect.width || relY >= rect.height) {
      // Dragging off the board deletes the piece.
      setSquare(activeDrag.fromSq, null);
      setSelectedMoveSq(null);
      return;
    }
    const col = Math.floor((relX / rect.width) * 8);
    const row = Math.floor((relY / rect.height) * 8);
    const file = editorFlipped ? 7 - col : col;
    const rank = editorFlipped ? row : 7 - row;
    const targetSq = rank * 8 + file;
    if (targetSq !== activeDrag.fromSq) {
      setEditorState((prev) => {
        const next = [...prev.squares];
        next[activeDrag.fromSq] = null;
        next[targetSq] = activeDrag.piece;
        return { ...prev, squares: next };
      });
      setSelectedMoveSq(null);
    }
  };

  const handleSquareKeyDown = (sq: number, e: ReactKeyboardEvent<HTMLButtonElement>) => {
    const file = sq & 7;
    const rank = sq >> 3;
    let nextSq: number | null = null;

    switch (e.key) {
      case 'ArrowLeft':
        nextSq = rank * 8 + Math.max(0, Math.min(7, file + (editorFlipped ? 1 : -1)));
        break;
      case 'ArrowRight':
        nextSq = rank * 8 + Math.max(0, Math.min(7, file + (editorFlipped ? -1 : 1)));
        break;
      case 'ArrowUp':
        nextSq = Math.max(0, Math.min(7, rank + (editorFlipped ? -1 : 1))) * 8 + file;
        break;
      case 'ArrowDown':
        nextSq = Math.max(0, Math.min(7, rank + (editorFlipped ? 1 : -1))) * 8 + file;
        break;
      case 'Enter':
      case ' ':
        e.preventDefault();
        applyToolToSquare(sq);
        return;
      case 'Backspace':
      case 'Delete':
        e.preventDefault();
        setSelectedMoveSq(null);
        setSquare(sq, null);
        return;
      default:
        return;
    }

    if (nextSq !== null && nextSq !== sq) {
      e.preventDefault();
      setFocusedSq(nextSq);
      squareBtnRefs.current[nextSq]?.focus();
    }
  };

  const handleHalfmoveChange = (raw: string) => {
    setHalfmoveDraft(raw);
    if (raw.trim() !== '') {
      const parsed = Number(raw);
      if (Number.isFinite(parsed) && parsed >= 0) {
        setEditorState((prev) => ({
          ...prev,
          halfmove: Math.min(150, Math.trunc(parsed)),
        }));
      }
    }
  };

  const handleHalfmoveBlur = () => {
    const parsed = halfmoveDraft.trim() === '' ? 0 : Number(halfmoveDraft);
    const clamped = Number.isFinite(parsed)
      ? Math.max(0, Math.min(150, Math.round(parsed)))
      : 0;
    setHalfmoveDraft(String(clamped));
    setEditorState((prev) => ({ ...prev, halfmove: clamped }));
  };

  const handleFullmoveChange = (raw: string) => {
    setFullmoveDraft(raw);
    if (raw.trim() !== '') {
      const parsed = Number(raw);
      if (Number.isFinite(parsed) && parsed >= 1) {
        setEditorState((prev) => ({
          ...prev,
          fullmove: Math.min(999, Math.trunc(parsed)),
        }));
      }
    }
  };

  const handleFullmoveBlur = () => {
    const parsed = fullmoveDraft.trim() === '' ? 1 : Number(fullmoveDraft);
    const clamped = Number.isFinite(parsed)
      ? Math.max(1, Math.min(999, Math.round(parsed)))
      : 1;
    setFullmoveDraft(String(clamped));
    setEditorState((prev) => ({ ...prev, fullmove: clamped }));
  };

  const handleApply = () => {
    if (!validation || !validation.valid) {
      return;
    }
    onApply(validation.fen, targetMode);
    onClose();
  };

  const renderPaletteRow = (color: ColorCode) => (
    <div
      className="grid grid-cols-6 gap-1"
      role="group"
      aria-label={`${color === 'w' ? 'White' : 'Black'} pieces`}
    >
      {PALETTE_PIECES.map((piece) => {
        const active =
          tool.kind === 'place' && tool.color === color && tool.piece === piece;
        const label = `${color === 'w' ? 'White' : 'Black'} ${PIECE_NAMES[piece]}`;
        return (
          <button
            key={`${color}-${piece}`}
            type="button"
            aria-label={label}
            aria-pressed={active}
            onClick={() => handleSelectTool({ kind: 'place', color, piece })}
            className="flex min-h-[44px] items-center justify-center rounded border p-1 transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
            style={{
              backgroundColor: active ? 'var(--accent)' : 'var(--bg-elevated)',
              borderColor: active ? 'var(--accent)' : 'var(--border)',
            }}
          >
            <PieceIcon color={color} piece={piece} className="h-7 w-7" />
          </button>
        );
      })}
    </div>
  );

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-3 backdrop-blur-[2px] sm:p-4"
      onClick={onClose}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="board-editor-title"
        className="max-h-[92dvh] w-full max-w-3xl overflow-y-auto rounded-lg border p-4 shadow-2xl focus:outline-none sm:p-5"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="mb-3 flex items-center justify-between gap-2">
          <h2 id="board-editor-title" className="text-base font-bold">
            Board Editor
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close board editor"
            className="min-h-[44px] min-w-[44px] rounded text-lg leading-none transition-colors hover:brightness-125 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px] lg:min-w-[36px]"
            style={{ color: 'var(--text-muted)' }}
          >
            &times;
          </button>
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-[minmax(0,360px)_1fr]">
          {/* Editor Board */}
          <div className="flex flex-col gap-2">
            <div
              ref={boardRef}
              role="grid"
              aria-label="Board editor grid"
              className="relative grid aspect-square w-full select-none grid-cols-8 grid-rows-8 overflow-hidden rounded border"
              style={{ borderColor: 'var(--border)', touchAction: 'none' }}
            >
              {Array.from({ length: 8 }).map((_, row) => {
                const rank = editorFlipped ? row : 7 - row;
                return (
                  <div key={rank} role="row" className="contents">
                    {Array.from({ length: 8 }).map((__, col) => {
                      const file = editorFlipped ? 7 - col : col;
                      const sq = rank * 8 + file;
                      const isLight = (rank + file) % 2 === 1;
                      const piece = editorState.squares[sq];
                      const isSelected = selectedMoveSq === sq;
                      const isDraggingOrigin = drag?.active && drag.fromSq === sq;
                      const sqName = squareToAlgebraic(sq);
                      const ariaLabel = piece
                        ? `${sqName}, ${piece.color === 'w' ? 'White' : 'Black'} ${PIECE_NAMES[piece.piece]}`
                        : `${sqName}, empty`;

                      return (
                        <button
                          key={sq}
                          ref={(el) => {
                            squareBtnRefs.current[sq] = el;
                          }}
                          type="button"
                          role="gridcell"
                          tabIndex={focusedSq === sq ? 0 : -1}
                          data-editor-square={sqName}
                          aria-label={ariaLabel}
                          onFocus={() => setFocusedSq(sq)}
                          onClick={() => {
                            if (dragMovedRef.current) {
                              dragMovedRef.current = false;
                              return;
                            }
                            applyToolToSquare(sq);
                          }}
                          onContextMenu={(e) => {
                            e.preventDefault();
                            setSelectedMoveSq(null);
                            setSquare(sq, null);
                          }}
                          onPointerDown={(e) => handlePointerDown(sq, e)}
                          onPointerMove={handlePointerMove}
                          onPointerUp={finishDrag}
                          onPointerCancel={finishDrag}
                          onKeyDown={(e) => handleSquareKeyDown(sq, e)}
                          className="relative flex h-full w-full items-center justify-center p-0.5 focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)]"
                          style={{
                            backgroundColor: isLight ? theme.light : theme.dark,
                            boxShadow: isSelected
                              ? `inset 0 0 0 9999px ${theme.selected}`
                              : undefined,
                          }}
                        >
                          {col === 0 && (
                            <span
                              aria-hidden="true"
                              className="pointer-events-none absolute left-0.5 top-0 text-[9px] font-bold leading-none"
                              style={{ color: isLight ? theme.coordOnLight : theme.coordOnDark }}
                            >
                              {rank + 1}
                            </span>
                          )}
                          {row === 7 && (
                            <span
                              aria-hidden="true"
                              className="pointer-events-none absolute bottom-0 right-0.5 text-[9px] font-bold leading-none"
                              style={{ color: isLight ? theme.coordOnLight : theme.coordOnDark }}
                            >
                              {FILES[file]}
                            </span>
                          )}
                          {piece && !isDraggingOrigin && (
                            <PieceIcon
                              color={piece.color}
                              piece={piece.piece}
                              className="pointer-events-none h-[86%] w-[86%]"
                            />
                          )}
                        </button>
                      );
                    })}
                  </div>
                );
              })}
            </div>

            {drag?.active && (
              <div
                aria-hidden="true"
                className="pointer-events-none fixed z-[60] flex items-center justify-center"
                style={{
                  left: drag.clientX - drag.squareSize / 2,
                  top: drag.clientY - drag.squareSize / 2,
                  width: drag.squareSize,
                  height: drag.squareSize,
                }}
              >
                <PieceIcon
                  color={drag.piece.color}
                  piece={drag.piece.piece}
                  className="h-[92%] w-[92%] drop-shadow-lg"
                />
              </div>
            )}

            <p className="text-[11px]" style={{ color: 'var(--text-muted)' }}>
              Click to place/toggle. Right-click (or Delete) clears a square. In Move mode, drag off-board to erase.
            </p>
          </div>

          {/* Palette, Presets, Metadata & Validation */}
          <div className="flex flex-col gap-3">
            <div className="flex flex-col gap-1.5">
              <span className="text-[11px] font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
                Piece Palette & Tools
              </span>
              {renderPaletteRow('w')}
              {renderPaletteRow('b')}
              <div className="grid grid-cols-2 gap-1.5">
                <button
                  type="button"
                  aria-pressed={tool.kind === 'move'}
                  onClick={() => handleSelectTool({ kind: 'move' })}
                  className="min-h-[44px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
                  style={{
                    backgroundColor: tool.kind === 'move' ? 'var(--accent)' : 'var(--bg-elevated)',
                    borderColor: tool.kind === 'move' ? 'var(--accent)' : 'var(--border)',
                    color: tool.kind === 'move' ? '#ffffff' : 'var(--text-primary)',
                  }}
                >
                  Move
                </button>
                <button
                  type="button"
                  aria-pressed={tool.kind === 'erase'}
                  onClick={() => handleSelectTool({ kind: 'erase' })}
                  className="min-h-[44px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
                  style={{
                    backgroundColor: tool.kind === 'erase' ? 'var(--accent)' : 'var(--bg-elevated)',
                    borderColor: tool.kind === 'erase' ? 'var(--accent)' : 'var(--border)',
                    color: tool.kind === 'erase' ? '#ffffff' : 'var(--text-primary)',
                  }}
                >
                  Erase
                </button>
              </div>
            </div>

            <div className="flex flex-col gap-1.5">
              <span className="text-[11px] font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
                Quick Actions
              </span>
              <div className="grid grid-cols-3 gap-1.5 sm:grid-cols-5">
                <button
                  type="button"
                  onClick={() =>
                    loadPresetState(
                      parseEditorBoardFromFen(
                        adapter?.startposFen() ??
                          'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1',
                      ),
                    )
                  }
                  className="min-h-[44px] rounded border px-2 text-xs font-semibold hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  Start Pos
                </button>
                <button
                  type="button"
                  onClick={() => loadPresetState(createKingsOnlyEditorState())}
                  className="min-h-[44px] rounded border px-2 text-xs font-semibold hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  Kings Only
                </button>
                <button
                  type="button"
                  onClick={() => loadPresetState(createEmptyEditorState())}
                  className="min-h-[44px] rounded border px-2 text-xs font-semibold hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  Clear
                </button>
                <button
                  type="button"
                  onClick={() => loadPresetState(parseEditorBoardFromFen(initialFen))}
                  className="min-h-[44px] rounded border px-2 text-xs font-semibold hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  Current
                </button>
                <button
                  type="button"
                  onClick={() => setEditorFlipped((prev) => !prev)}
                  className="min-h-[44px] rounded border px-2 text-xs font-semibold hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  Flip
                </button>
              </div>
            </div>

            <div className="grid grid-cols-3 gap-2">
              <div className="flex flex-col gap-1">
                <span className="text-[11px] font-medium" style={{ color: 'var(--text-muted)' }}>
                  Side to move
                </span>
                <div
                  className="grid grid-cols-2 overflow-hidden rounded border"
                  style={{ borderColor: 'var(--border)' }}
                  role="group"
                  aria-label="Side to move"
                >
                  {(['w', 'b'] as const).map((side) => (
                    <button
                      key={side}
                      type="button"
                      aria-pressed={editorState.sideToMove === side}
                      onClick={() => setEditorState((prev) => ({ ...prev, sideToMove: side }))}
                      className="min-h-[44px] text-xs font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
                      style={{
                        backgroundColor:
                          editorState.sideToMove === side ? 'var(--accent)' : 'var(--bg-elevated)',
                        color:
                          editorState.sideToMove === side ? '#ffffff' : 'var(--text-muted)',
                      }}
                    >
                      {side === 'w' ? 'White' : 'Black'}
                    </button>
                  ))}
                </div>
              </div>
              <label className="flex flex-col gap-1 text-[11px] font-medium" style={{ color: 'var(--text-muted)' }}>
                Halfmove
                <input
                  type="number"
                  min={0}
                  max={150}
                  aria-label="Halfmove clock"
                  value={halfmoveDraft}
                  onChange={(e) => handleHalfmoveChange(e.target.value)}
                  onBlur={handleHalfmoveBlur}
                  className="font-mono-tabular min-h-[44px] rounded border px-2 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
                  style={{
                    backgroundColor: 'var(--bg-app)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                />
              </label>
              <label className="flex flex-col gap-1 text-[11px] font-medium" style={{ color: 'var(--text-muted)' }}>
                Fullmove
                <input
                  type="number"
                  min={1}
                  max={999}
                  aria-label="Fullmove number"
                  value={fullmoveDraft}
                  onChange={(e) => handleFullmoveChange(e.target.value)}
                  onBlur={handleFullmoveBlur}
                  className="font-mono-tabular min-h-[44px] rounded border px-2 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
                  style={{
                    backgroundColor: 'var(--bg-app)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                />
              </label>
            </div>

            <div className="flex flex-col gap-1">
              <span className="text-[11px]" style={{ color: 'var(--text-muted)' }}>
                Castling &amp; en passant are disabled in Vanguard (<code>- -</code>).
              </span>
              <input
                type="text"
                readOnly
                value={validation?.fen ?? ''}
                aria-label="Editor FEN preview"
                className="font-mono-tabular w-full rounded border px-2 py-1.5 text-[11px] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
                style={{
                  backgroundColor: 'var(--bg-app)',
                  borderColor: 'var(--border)',
                  color: 'var(--text-primary)',
                }}
              />
            </div>

            <div
              role={validation?.valid === false ? 'alert' : 'status'}
              aria-live="polite"
              className="rounded border px-3 py-2 text-xs font-medium"
              style={{
                backgroundColor: 'var(--bg-app)',
                borderColor:
                  validation?.valid === true
                    ? 'var(--accent)'
                    : validation?.valid === false
                      ? 'var(--status-mate)'
                      : 'var(--border)',
                color:
                  validation?.valid === true
                    ? 'var(--accent-hover)'
                    : validation?.valid === false
                      ? 'var(--status-mate)'
                      : 'var(--text-muted)',
              }}
            >
              {validation === null
                ? 'Engine initializing...'
                : validation.valid
                  ? formatValidStatus(
                      validation.snapshot.sideToMove,
                      validation.snapshot.inCheckSquare,
                      validation.snapshot.status.kind,
                    )
                  : validation.error}
            </div>

            <div className="mt-auto flex flex-col gap-2 border-t pt-3 sm:flex-row sm:items-end sm:justify-between" style={{ borderColor: 'var(--border)' }}>
              <label className="flex flex-col gap-1 text-[11px] font-medium" style={{ color: 'var(--text-muted)' }}>
                Load into mode
                <select
                  aria-label="Target game mode"
                  value={targetMode}
                  onChange={(e) => setTargetMode(e.target.value as GameMode)}
                  className="min-h-[44px] rounded border px-2 text-xs font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[38px]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  {TARGET_MODE_OPTIONS.map((opt) => (
                    <option key={opt.id} value={opt.id}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </label>

              <div className="flex justify-end gap-2">
                <button
                  type="button"
                  onClick={onClose}
                  className="min-h-[44px] rounded border px-4 text-sm font-medium transition-colors hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[38px]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={!validation?.valid}
                  onClick={handleApply}
                  className="min-h-[44px] rounded px-4 text-sm font-semibold text-white transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-40 lg:min-h-[38px]"
                  style={{ backgroundColor: 'var(--accent)' }}
                >
                  Load Position
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
