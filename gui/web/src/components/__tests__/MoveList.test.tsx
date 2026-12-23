import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MoveList } from '../MoveList';
import { addChildMove, createLinearTree, getNodeAtDepth } from '../../state/variationTree';

function makeRect(top: number, height: number): DOMRect {
  return {
    top,
    bottom: top + height,
    left: 0,
    right: 200,
    width: 200,
    height,
    x: 0,
    y: top,
    toJSON: () => ({}),
  };
}

const SAMPLE_SAN = ['d3', 'd6', 'e3', 'e6', 'c3', 'c6'];
const SAMPLE_UCI = ['d2d3', 'd7d6', 'e2e3', 'e7e6', 'c2c3', 'c7c6'];

describe('MoveList container-only auto-scroll', () => {
  const originalScrollIntoView = Element.prototype.scrollIntoView;

  afterEach(() => {
    vi.restoreAllMocks();
    if (originalScrollIntoView) {
      Element.prototype.scrollIntoView = originalScrollIntoView;
    } else {
      delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
    }
  });

  it('never calls scrollIntoView and adjusts only container scrollTop on ply changes', () => {
    const scrollIntoViewSpy = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoViewSpy;

    const { rerender, container } = render(
      <MoveList
        movesSan={SAMPLE_SAN}
        movesUci={SAMPLE_UCI}
        startFullmove={1}
        startSide="w"
        viewPly={1}
        notation="san"
        onToggleNotation={vi.fn()}
        onJumpToPly={vi.fn()}
        onStep={vi.fn()}
        onJumpStart={vi.fn()}
        onJumpEnd={vi.fn()}
      />,
    );

    const scrollContainer = container.querySelector('.overflow-y-auto') as HTMLDivElement;
    expect(scrollContainer).not.toBeNull();
    scrollContainer.scrollTop = 40;

    vi.spyOn(scrollContainer, 'getBoundingClientRect').mockReturnValue(makeRect(100, 120));

    // Active move below visible container bottom -> scrollTop increases by exact overflow delta (35px).
    const btn6 = screen.getByRole('button', { name: 'c6' });
    vi.spyOn(btn6, 'getBoundingClientRect').mockReturnValue(makeRect(225, 30)); // bottom = 255 > 220

    rerender(
      <MoveList
        movesSan={SAMPLE_SAN}
        movesUci={SAMPLE_UCI}
        startFullmove={1}
        startSide="w"
        viewPly={6}
        notation="san"
        onToggleNotation={vi.fn()}
        onJumpToPly={vi.fn()}
        onStep={vi.fn()}
        onJumpStart={vi.fn()}
        onJumpEnd={vi.fn()}
      />,
    );

    expect(scrollIntoViewSpy).not.toHaveBeenCalled();
    expect(scrollContainer.scrollTop).toBe(75);

    // Active move above visible container top -> scrollTop decreases by exact underflow delta (25px).
    const btn2 = screen.getByRole('button', { name: 'd6' });
    vi.spyOn(btn2, 'getBoundingClientRect').mockReturnValue(makeRect(75, 30)); // top = 75 < 100

    rerender(
      <MoveList
        movesSan={SAMPLE_SAN}
        movesUci={SAMPLE_UCI}
        startFullmove={1}
        startSide="w"
        viewPly={2}
        notation="san"
        onToggleNotation={vi.fn()}
        onJumpToPly={vi.fn()}
        onStep={vi.fn()}
        onJumpStart={vi.fn()}
        onJumpEnd={vi.fn()}
      />,
    );

    expect(scrollIntoViewSpy).not.toHaveBeenCalled();
    expect(scrollContainer.scrollTop).toBe(50);

    // Hidden mobile tab (container height === 0) -> scrollTop unchanged.
    vi.spyOn(scrollContainer, 'getBoundingClientRect').mockReturnValue(makeRect(0, 0));
    const btn4 = screen.getByRole('button', { name: 'e6' });
    vi.spyOn(btn4, 'getBoundingClientRect').mockReturnValue(makeRect(300, 30));

    rerender(
      <MoveList
        movesSan={SAMPLE_SAN}
        movesUci={SAMPLE_UCI}
        startFullmove={1}
        startSide="w"
        viewPly={4}
        notation="san"
        onToggleNotation={vi.fn()}
        onJumpToPly={vi.fn()}
        onStep={vi.fn()}
        onJumpStart={vi.fn()}
        onJumpEnd={vi.fn()}
      />,
    );

    expect(scrollContainer.scrollTop).toBe(50);

    // Jump to start (viewPly === 0) -> resets scrollTop to 0.
    rerender(
      <MoveList
        movesSan={SAMPLE_SAN}
        movesUci={SAMPLE_UCI}
        startFullmove={1}
        startSide="w"
        viewPly={0}
        notation="san"
        onToggleNotation={vi.fn()}
        onJumpToPly={vi.fn()}
        onStep={vi.fn()}
        onJumpStart={vi.fn()}
        onJumpEnd={vi.fn()}
      />,
    );

    expect(scrollIntoViewSpy).not.toHaveBeenCalled();
    expect(scrollContainer.scrollTop).toBe(0);
  });
});

describe('MoveList nested variation rendering', () => {
  it('renders nested variations with Black-start numbering, jump clicks, and Promote/Delete controls', () => {
    // 1. d3 (1. c3) 1... d6 (1... e6 2. f3 (2. h3)) 2. g3
    const linear = createLinearTree(['d2d3', 'd7d6', 'g2g3']);
    let tree = linear.tree;
    const tipId = linear.tipId;
    const d3 = getNodeAtDepth(tree, tipId, 1);
    const d6 = getNodeAtDepth(tree, tipId, 2);

    const c3 = addChildMove(tree, 0, 'c2c3');
    tree = c3.tree;
    const e6 = addChildMove(tree, d3, 'e7e6');
    tree = e6.tree;
    const f3 = addChildMove(tree, e6.nodeId, 'f2f3');
    tree = f3.tree;
    const h3 = addChildMove(tree, e6.nodeId, 'h2h3');
    tree = h3.tree;

    const sanById = new Map<number, string>([
      [d3, 'd3'],
      [d6, 'd6'],
      [tipId, 'g3'],
      [c3.nodeId, 'c3'],
      [e6.nodeId, 'e6'],
      [f3.nodeId, 'f3'],
      [h3.nodeId, 'h3'],
    ]);

    const onJumpToNode = vi.fn();
    const onPromoteVariation = vi.fn();
    const onDeleteVariation = vi.fn();

    const { rerender } = render(
      <MoveList
        movesSan={['d3', 'e6', 'h3']}
        movesUci={['d2d3', 'e7e6', 'h2h3']}
        startFullmove={1}
        startSide="w"
        viewPly={3}
        notation="san"
        onToggleNotation={vi.fn()}
        onJumpToPly={vi.fn()}
        onStep={vi.fn()}
        onJumpStart={vi.fn()}
        onJumpEnd={vi.fn()}
        tree={tree}
        sanById={sanById}
        cursorId={h3.nodeId}
        lineTipId={h3.nodeId}
        allowVariationEdits
        onJumpToNode={onJumpToNode}
        onPromoteVariation={onPromoteVariation}
        onDeleteVariation={onDeleteVariation}
      />,
    );

    // Variation branch labels are rendered with Black-start 1... numbering.
    expect(screen.getByTestId(`variation-branch-${c3.nodeId}`).textContent).toContain('1.c3');
    expect(screen.getByTestId(`variation-branch-${e6.nodeId}`).textContent).toContain('1...e6');
    expect(screen.getByTestId(`variation-branch-${h3.nodeId}`).textContent).toContain('2.h3');

    // Active cursor button carries aria-current="step".
    const h3Btn = screen.getByRole('button', { name: 'h3' });
    expect(h3Btn.getAttribute('aria-current')).toBe('step');

    // Clicking a variation move invokes onJumpToNode with its exact node ID.
    fireEvent.click(screen.getByRole('button', { name: 'c3' }));
    expect(onJumpToNode).toHaveBeenCalledWith(c3.nodeId);

    // Promote passes cursorId; Delete passes nearest branchPointId (h3 itself).
    fireEvent.click(screen.getByRole('button', { name: 'Promote variation' }));
    expect(onPromoteVariation).toHaveBeenCalledWith(h3.nodeId);
    fireEvent.click(screen.getByRole('button', { name: 'Delete variation' }));
    expect(onDeleteVariation).toHaveBeenCalledWith(h3.nodeId);

    // Controls are hidden when cursor is on the mainline.
    rerender(
      <MoveList
        movesSan={['d3', 'd6', 'g3']}
        movesUci={['d2d3', 'd7d6', 'g2g3']}
        startFullmove={1}
        startSide="w"
        viewPly={2}
        notation="san"
        onToggleNotation={vi.fn()}
        onJumpToPly={vi.fn()}
        onStep={vi.fn()}
        onJumpStart={vi.fn()}
        onJumpEnd={vi.fn()}
        tree={tree}
        sanById={sanById}
        cursorId={d6}
        lineTipId={tipId}
        allowVariationEdits
        onJumpToNode={onJumpToNode}
        onPromoteVariation={onPromoteVariation}
        onDeleteVariation={onDeleteVariation}
      />,
    );
    expect(screen.queryByRole('button', { name: 'Promote variation' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Delete variation' })).toBeNull();
  });
});
