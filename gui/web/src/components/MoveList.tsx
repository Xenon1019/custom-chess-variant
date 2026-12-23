import { Fragment, useEffect, useMemo, useRef, type ReactNode } from 'react';
import type { ColorCode } from '../engine';
import type { NotationMode } from '../state/gameTypes';
import {
  findBranchPoint,
  getMainlineIds,
  getPathIds,
  hasBranches,
  ROOT_NODE_ID,
  type MoveNode,
  type VariationTree,
} from '../state/variationTree';

export interface MoveListProps {
  movesSan: string[];
  movesUci: string[];
  startFullmove: number;
  startSide: ColorCode;
  viewPly: number;
  notation: NotationMode;
  onToggleNotation: (notation: NotationMode) => void;
  onJumpToPly: (ply: number) => void;
  onStep: (delta: -1 | 1) => void;
  onJumpStart: () => void;
  onJumpEnd: () => void;
  hideTransport?: boolean;
  tree?: VariationTree;
  sanById?: ReadonlyMap<number, string>;
  cursorId?: number;
  lineTipId?: number;
  allowVariationEdits?: boolean;
  onJumpToNode?: (nodeId: number) => void;
  onPromoteVariation?: (nodeId: number) => void;
  onDeleteVariation?: (nodeId: number) => void;
}

interface MoveRow {
  moveNumber: number;
  whitePly: number | null;
  whiteText: string | null;
  blackPly: number | null;
  blackText: string | null;
}

export function MoveList({
  movesSan,
  movesUci,
  startFullmove,
  startSide,
  viewPly,
  notation,
  onToggleNotation,
  onJumpToPly,
  onStep,
  onJumpStart,
  onJumpEnd,
  hideTransport = false,
  tree,
  sanById,
  cursorId,
  lineTipId,
  allowVariationEdits = false,
  onJumpToNode,
  onPromoteVariation,
  onDeleteVariation,
}: MoveListProps) {
  const listRef = useRef<HTMLDivElement | null>(null);
  const activeRef = useRef<HTMLButtonElement | null>(null);
  const displayMoves = notation === 'san' ? movesSan : movesUci;
  const totalPlies = movesUci.length;

  const branched = useMemo(() => Boolean(tree && hasBranches(tree)), [tree]);
  const activeCursorId = cursorId ?? ROOT_NODE_ID;
  const activeLineSet = useMemo<ReadonlySet<number>>(() => {
    if (!tree || !branched) {
      return new Set();
    }
    return new Set(getPathIds(tree, lineTipId ?? ROOT_NODE_ID));
  }, [tree, branched, lineTipId]);
  const mainlineIds = useMemo<number[]>(() => {
    if (!tree || !branched) {
      return [];
    }
    return getMainlineIds(tree);
  }, [tree, branched]);
  const branchPointId = useMemo<number | null>(() => {
    if (!tree || !allowVariationEdits || !branched) {
      return null;
    }
    return findBranchPoint(tree, activeCursorId);
  }, [tree, allowVariationEdits, branched, activeCursorId]);

  const rows = useMemo<MoveRow[]>(() => {
    const out: MoveRow[] = [];
    let moveNumber = startFullmove;
    let i = 0;

    if (displayMoves.length === 0) {
      return out;
    }

    if (startSide === 'b') {
      out.push({
        moveNumber,
        whitePly: null,
        whiteText: '...',
        blackPly: 1,
        blackText: displayMoves[0] ?? null,
      });
      moveNumber += 1;
      i = 1;
    }

    while (i < displayMoves.length) {
      const whitePly = i + 1;
      const whiteText = displayMoves[i] ?? null;
      const blackIdx = i + 1;
      const hasBlack = blackIdx < displayMoves.length;
      out.push({
        moveNumber,
        whitePly,
        whiteText,
        blackPly: hasBlack ? blackIdx + 1 : null,
        blackText: hasBlack ? (displayMoves[blackIdx] ?? null) : null,
      });
      moveNumber += 1;
      i += 2;
    }

    return out;
  }, [displayMoves, startFullmove, startSide]);

  useEffect(() => {
    const container = listRef.current;
    if (!container) {
      return;
    }
    if (viewPly === 0 || (branched && activeCursorId === ROOT_NODE_ID)) {
      container.scrollTop = 0;
      return;
    }
    const activeEl = activeRef.current;
    if (!activeEl) {
      return;
    }
    const containerRect = container.getBoundingClientRect();
    if (containerRect.height <= 0) {
      return;
    }
    const activeRect = activeEl.getBoundingClientRect();
    if (activeRect.top < containerRect.top) {
      container.scrollTop -= containerRect.top - activeRect.top;
    } else if (activeRect.bottom > containerRect.bottom) {
      container.scrollTop += activeRect.bottom - containerRect.bottom;
    }
  }, [viewPly, branched, activeCursorId]);

  const labelForNode = (nodeId: number): string => {
    const node = tree?.nodes[nodeId];
    if (!node) {
      return '';
    }
    return notation === 'san' ? (sanById?.get(nodeId) ?? node.uci) : node.uci;
  };

  const siblingVariations = (nodeId: number): number[] => {
    if (!tree) {
      return [];
    }
    const node = tree.nodes[nodeId];
    if (!node || node.parentId === null) {
      return [];
    }
    const parent = tree.nodes[node.parentId];
    if (!parent || parent.children.length <= 1 || parent.children[0] !== nodeId) {
      return [];
    }
    return parent.children.slice(1);
  };

  const renderVariation = (
    startNodeId: number,
    startMoveNum: number,
    varStartSide: ColorCode,
    depth: number,
  ): ReactNode => {
    if (!tree) {
      return null;
    }

    const indentPx = Math.min(depth, 4) * 8;
    const pieces: ReactNode[] = [];
    let curId: number | undefined = startNodeId;
    let moveNum = startMoveNum;
    let side = varStartSide;
    let isFirst = true;
    let prevHadSubVariations = false;

    while (curId !== undefined) {
      const node: MoveNode | undefined = tree.nodes[curId];
      if (!node) {
        break;
      }
      const nodeId = curId;
      const isCursor = nodeId === activeCursorId;
      const onActiveLine = activeLineSet.has(nodeId);
      const needsNumber =
        side === 'w' ? true : isFirst || prevHadSubVariations;

      if (needsNumber) {
        pieces.push(
          <span
            key={`num-${nodeId}`}
            className="font-mono-tabular select-none text-[11px]"
            style={{ color: 'var(--text-muted)' }}
          >
            {side === 'w' ? `${moveNum}.` : `${moveNum}...`}
          </span>,
        );
      }

      pieces.push(
        <button
          key={`btn-${nodeId}`}
          ref={isCursor ? activeRef : undefined}
          type="button"
          onClick={() => onJumpToNode?.(nodeId)}
          aria-current={isCursor ? 'step' : undefined}
          className={`font-mono-tabular min-h-[36px] rounded px-1.5 py-0.5 text-[11px] font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-0 ${
            isCursor ? '' : 'hover:bg-[var(--bg-elevated)]'
          }`}
          style={{
            backgroundColor: isCursor
              ? 'var(--accent)'
              : onActiveLine
                ? 'var(--bg-elevated)'
                : 'transparent',
            color: isCursor
              ? '#ffffff'
              : onActiveLine
                ? 'var(--text-primary)'
                : 'var(--text-muted)',
          }}
        >
          {labelForNode(nodeId)}
        </button>,
      );

      prevHadSubVariations = false;
      if (!isFirst) {
        const subAlts = siblingVariations(nodeId);
        if (subAlts.length > 0) {
          prevHadSubVariations = true;
          for (const altId of subAlts) {
            pieces.push(
              <Fragment key={`sub-${altId}`}>
                {renderVariation(altId, moveNum, side, depth + 1)}
              </Fragment>,
            );
          }
        }
      }

      if (side === 'b') {
        moveNum += 1;
        side = 'w';
      } else {
        side = 'b';
      }
      isFirst = false;
      curId = node.children.length > 0 ? node.children[0] : undefined;
    }

    return (
      <span
        data-testid={`variation-branch-${startNodeId}`}
        className="my-0.5 inline-flex flex-wrap items-center gap-x-1 gap-y-0.5 rounded-r border-l-2 py-0.5 pr-1 text-[11px]"
        style={{
          marginLeft: indentPx > 0 ? `${indentPx}px` : undefined,
          paddingLeft: '6px',
          borderColor: 'var(--border)',
          backgroundColor: 'rgba(128, 128, 128, 0.08)',
        }}
      >
        <span style={{ color: 'var(--text-muted)' }}>(</span>
        {pieces}
        <span style={{ color: 'var(--text-muted)' }}>)</span>
      </span>
    );
  };

  const renderMainlineMoveButton = (nodeId: number): ReactNode => {
    const isCursor = nodeId === activeCursorId;
    const onActiveLine = activeLineSet.has(nodeId);
    return (
      <button
        ref={isCursor ? activeRef : undefined}
        type="button"
        onClick={() => onJumpToNode?.(nodeId)}
        aria-current={isCursor ? 'step' : undefined}
        className={`font-mono-tabular min-h-[34px] w-full rounded px-2 py-1 text-left text-xs font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-0 ${
          isCursor ? '' : 'hover:bg-[var(--bg-elevated)]'
        }`}
        style={{
          backgroundColor: isCursor
            ? 'var(--accent)'
            : onActiveLine
              ? 'var(--bg-elevated)'
              : 'transparent',
          color: isCursor ? '#ffffff' : 'var(--text-primary)',
        }}
      >
        {labelForNode(nodeId)}
      </button>
    );
  };

  const renderVariationRow = (
    key: string,
    altIds: number[],
    moveNum: number,
    side: ColorCode,
  ): ReactNode => (
    <tr key={key}>
      <td colSpan={3} className="px-1.5 py-0.5">
        <div className="flex flex-col items-start gap-0.5 pl-2">
          {altIds.map((altId) => (
            <Fragment key={altId}>
              {renderVariation(altId, moveNum, side, 0)}
            </Fragment>
          ))}
        </div>
      </td>
    </tr>
  );

  const branchedTableRows = useMemo<ReactNode[]>(() => {
    if (!tree || !branched || mainlineIds.length === 0) {
      return [];
    }

    const out: ReactNode[] = [];
    let moveNumber = startFullmove;
    let i = 0;

    if (startSide === 'b') {
      const blackId = mainlineIds[0];
      out.push(
        <tr key={`row-${moveNumber}-b`}>
          <td
            className="font-mono-tabular w-9 select-none py-0.5 pr-1 text-right text-xs"
            style={{ color: 'var(--text-muted)' }}
          >
            {moveNumber}.
          </td>
          <td className="w-1/2 py-0.5 pr-1">
            <span
              className="font-mono-tabular block px-2 py-1 text-xs"
              style={{ color: 'var(--text-muted)' }}
            >
              ...
            </span>
          </td>
          <td className="w-1/2 py-0.5">{renderMainlineMoveButton(blackId)}</td>
        </tr>,
      );
      const blackAlts = siblingVariations(blackId);
      if (blackAlts.length > 0) {
        out.push(renderVariationRow(`var-${blackId}`, blackAlts, moveNumber, 'b'));
      }
      moveNumber += 1;
      i = 1;
    }

    while (i < mainlineIds.length) {
      const whiteId = mainlineIds[i];
      const whiteAlts = siblingVariations(whiteId);
      const blackId = i + 1 < mainlineIds.length ? mainlineIds[i + 1] : null;
      const blackAlts = blackId !== null ? siblingVariations(blackId) : [];

      if (whiteAlts.length > 0) {
        out.push(
          <tr key={`row-${moveNumber}-w`}>
            <td
              className="font-mono-tabular w-9 select-none py-0.5 pr-1 text-right text-xs"
              style={{ color: 'var(--text-muted)' }}
            >
              {moveNumber}.
            </td>
            <td className="w-1/2 py-0.5 pr-1">{renderMainlineMoveButton(whiteId)}</td>
            <td className="w-1/2 py-0.5">
              {blackId !== null ? (
                <span
                  className="font-mono-tabular block px-2 py-1 text-xs"
                  style={{ color: 'var(--text-muted)' }}
                >
                  ...
                </span>
              ) : null}
            </td>
          </tr>,
        );
        out.push(renderVariationRow(`var-${whiteId}`, whiteAlts, moveNumber, 'w'));
        if (blackId !== null) {
          out.push(
            <tr key={`row-${moveNumber}-b`}>
              <td
                className="font-mono-tabular w-9 select-none py-0.5 pr-1 text-right text-xs"
                style={{ color: 'var(--text-muted)' }}
              >
                {moveNumber}.
              </td>
              <td className="w-1/2 py-0.5 pr-1">
                <span
                  className="font-mono-tabular block px-2 py-1 text-xs"
                  style={{ color: 'var(--text-muted)' }}
                >
                  ...
                </span>
              </td>
              <td className="w-1/2 py-0.5">{renderMainlineMoveButton(blackId)}</td>
            </tr>,
          );
          if (blackAlts.length > 0) {
            out.push(renderVariationRow(`var-${blackId}`, blackAlts, moveNumber, 'b'));
          }
        }
      } else {
        out.push(
          <tr key={`row-${moveNumber}`}>
            <td
              className="font-mono-tabular w-9 select-none py-0.5 pr-1 text-right text-xs"
              style={{ color: 'var(--text-muted)' }}
            >
              {moveNumber}.
            </td>
            <td className="w-1/2 py-0.5 pr-1">{renderMainlineMoveButton(whiteId)}</td>
            <td className="w-1/2 py-0.5">
              {blackId !== null ? renderMainlineMoveButton(blackId) : null}
            </td>
          </tr>,
        );
        if (blackId !== null && blackAlts.length > 0) {
          out.push(renderVariationRow(`var-${blackId}`, blackAlts, moveNumber, 'b'));
        }
      }

      moveNumber += 1;
      i += blackId !== null ? 2 : 1;
    }

    return out;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tree, branched, mainlineIds, startFullmove, startSide, activeCursorId, activeLineSet, notation, sanById, onJumpToNode]);

  return (
    <section
      className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-md border"
      style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      aria-label="Move history"
    >
      <div
        className="flex flex-wrap items-center justify-between gap-1.5 border-b px-3 py-2"
        style={{ borderColor: 'var(--border)' }}
      >
        <div className="flex items-center gap-1.5">
          <span className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
            Moves
          </span>
          {allowVariationEdits && branchPointId !== null && (
            <div className="flex items-center gap-1" role="group" aria-label="Variation actions">
              <button
                type="button"
                aria-label="Promote variation"
                onClick={() => onPromoteVariation?.(activeCursorId)}
                className="min-h-[44px] rounded border px-2 text-[11px] font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[28px]"
                style={{
                  borderColor: 'var(--border)',
                  backgroundColor: 'var(--bg-app)',
                  color: 'var(--text-primary)',
                }}
              >
                Promote
              </button>
              <button
                type="button"
                aria-label="Delete variation"
                onClick={() => onDeleteVariation?.(branchPointId)}
                className="min-h-[44px] rounded border px-2 text-[11px] font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[28px]"
                style={{
                  borderColor: 'var(--status-mate)',
                  backgroundColor: 'var(--bg-app)',
                  color: 'var(--text-primary)',
                }}
              >
                Delete
              </button>
            </div>
          )}
        </div>
        <div
          className="flex overflow-hidden rounded border text-[11px] font-semibold"
          style={{ borderColor: 'var(--border)' }}
          role="group"
          aria-label="Move notation"
        >
          {(['san', 'uci'] as const).map((mode) => (
            <button
              key={mode}
              type="button"
              aria-pressed={notation === mode}
              onClick={() => onToggleNotation(mode)}
              className="min-h-[44px] px-2.5 uppercase transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] lg:min-h-[28px] lg:px-2"
              style={{
                backgroundColor:
                  notation === mode ? 'var(--accent)' : 'var(--bg-elevated)',
                color: notation === mode ? '#ffffff' : 'var(--text-muted)',
              }}
            >
              {mode}
            </button>
          ))}
        </div>
      </div>

      <div
        ref={listRef}
        className="min-h-[120px] max-h-[280px] flex-1 overflow-y-auto px-1.5 py-1.5"
      >
        {branched ? (
          <table className="w-full border-collapse text-sm">
            <tbody>{branchedTableRows}</tbody>
          </table>
        ) : rows.length === 0 ? (
          <div className="px-2 py-4 text-center text-xs" style={{ color: 'var(--text-muted)' }}>
            No moves played yet.
          </div>
        ) : (
          <table className="w-full border-collapse text-sm">
            <tbody>
              {rows.map((row) => (
                <tr key={row.moveNumber}>
                  <td
                    className="font-mono-tabular w-9 select-none py-0.5 pr-1 text-right text-xs"
                    style={{ color: 'var(--text-muted)' }}
                  >
                    {row.moveNumber}.
                  </td>
                  <td className="w-1/2 py-0.5 pr-1">
                    {row.whitePly !== null ? (
                      <button
                        ref={viewPly === row.whitePly ? activeRef : undefined}
                        type="button"
                        onClick={() => onJumpToPly(row.whitePly!)}
                        aria-current={viewPly === row.whitePly ? 'step' : undefined}
                        className={`font-mono-tabular min-h-[34px] w-full rounded px-2 py-1 text-left text-xs font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-0 ${
                          viewPly === row.whitePly ? '' : 'hover:bg-[var(--bg-elevated)]'
                        }`}
                        style={{
                          backgroundColor:
                            viewPly === row.whitePly ? 'var(--accent)' : 'transparent',
                          color:
                            viewPly === row.whitePly ? '#ffffff' : 'var(--text-primary)',
                        }}
                      >
                        {row.whiteText}
                      </button>
                    ) : (
                      <span
                        className="font-mono-tabular block px-2 py-1 text-xs"
                        style={{ color: 'var(--text-muted)' }}
                      >
                        {row.whiteText}
                      </span>
                    )}
                  </td>
                  <td className="w-1/2 py-0.5">
                    {row.blackPly !== null ? (
                      <button
                        ref={viewPly === row.blackPly ? activeRef : undefined}
                        type="button"
                        onClick={() => onJumpToPly(row.blackPly!)}
                        aria-current={viewPly === row.blackPly ? 'step' : undefined}
                        className={`font-mono-tabular min-h-[34px] w-full rounded px-2 py-1 text-left text-xs font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-0 ${
                          viewPly === row.blackPly ? '' : 'hover:bg-[var(--bg-elevated)]'
                        }`}
                        style={{
                          backgroundColor:
                            viewPly === row.blackPly ? 'var(--accent)' : 'transparent',
                          color:
                            viewPly === row.blackPly ? '#ffffff' : 'var(--text-primary)',
                        }}
                      >
                        {row.blackText}
                      </button>
                    ) : null}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {!hideTransport && (
        <div
          className="hidden grid-cols-4 border-t lg:grid"
          style={{ borderColor: 'var(--border)' }}
        >
          <button
            type="button"
            disabled={viewPly <= 0}
            onClick={onJumpStart}
            aria-label="First position"
            className="min-h-[40px] text-sm font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] disabled:opacity-35 disabled:hover:bg-transparent"
            style={{ color: 'var(--text-primary)' }}
          >
            |&lt;
          </button>
          <button
            type="button"
            disabled={viewPly <= 0}
            onClick={() => onStep(-1)}
            aria-label="Previous move"
            className="min-h-[40px] border-l text-sm font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] disabled:opacity-35 disabled:hover:bg-transparent"
            style={{ borderColor: 'var(--border)', color: 'var(--text-primary)' }}
          >
            &lt;
          </button>
          <button
            type="button"
            disabled={viewPly >= totalPlies}
            onClick={() => onStep(1)}
            aria-label="Next move"
            className="min-h-[40px] border-l text-sm font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] disabled:opacity-35 disabled:hover:bg-transparent"
            style={{ borderColor: 'var(--border)', color: 'var(--text-primary)' }}
          >
            &gt;
          </button>
          <button
            type="button"
            disabled={viewPly >= totalPlies}
            onClick={onJumpEnd}
            aria-label="Latest position"
            className="min-h-[40px] border-l text-sm font-semibold transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] disabled:opacity-35 disabled:hover:bg-transparent"
            style={{ borderColor: 'var(--border)', color: 'var(--text-primary)' }}
          >
            &gt;|
          </button>
        </div>
      )}
    </section>
  );
}
