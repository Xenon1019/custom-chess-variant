import { render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MoveList } from '../MoveList';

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
