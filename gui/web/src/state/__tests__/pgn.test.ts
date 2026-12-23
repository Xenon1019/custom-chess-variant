import { describe, expect, it } from 'vitest';
import { TIME_CONTROL_PRESETS } from '../gameTypes';
import { buildPgnFilename, formatPgnGame } from '../pgn';
import { addChildMove, createLinearTree, getNodeAtDepth } from '../variationTree';

const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1';
const FIXED_DATE = new Date(2026, 11, 23, 6, 30, 5);

describe('pgn export', () => {
  it('formats a Vanguard startpos game with required headers and SAN movetext', () => {
    const pgn = formatPgnGame({
      startFen: START_FEN,
      movesSan: ['e3', 'e6', 'd3', 'd6', 'Nb3'],
      outcome: { kind: 'ongoing' },
      mode: 'play_ai',
      whiteName: 'You',
      blackName: 'Vanguard (NNUE)',
      timeControl: TIME_CONTROL_PRESETS['5+0'],
      date: FIXED_DATE,
    });

    expect(pgn).toContain('[Event "Vanguard vs AI"]');
    expect(pgn).toContain('[Site "Vanguard Web GUI"]');
    expect(pgn).toContain('[Date "2026.12.23"]');
    expect(pgn).toContain('[Round "-"]');
    expect(pgn).toContain('[White "You"]');
    expect(pgn).toContain('[Black "Vanguard (NNUE)"]');
    expect(pgn).toContain('[Result "*"]');
    expect(pgn).toContain('[Variant "custom-variant"]');
    expect(pgn).toContain('[SetUp "1"]');
    expect(pgn).toContain(`[FEN "${START_FEN}"]`);
    expect(pgn).toContain('[TimeControl "300+0"]');
    expect(pgn).not.toContain('[Termination ');
    expect(pgn.endsWith('\n\n1. e3 e6 2. d3 d6 3. Nb3 *\n')).toBe(true);
  });

  it('formats Black-to-move custom start FENs with arbitrary fullmove numbers', () => {
    const customFen = '4k3/8/8/8/8/8/4P3/3K4 b - - 4 12';
    const pgn = formatPgnGame({
      startFen: customFen,
      movesSan: ['Kd7', 'e3', 'Ke6'],
      outcome: { kind: 'ongoing' },
      mode: 'analysis',
      whiteName: 'White',
      blackName: 'Black',
      timeControl: TIME_CONTROL_PRESETS['3+2'],
      date: FIXED_DATE,
    });

    expect(pgn).toContain('[Event "Vanguard Analysis"]');
    expect(pgn).toContain('[TimeControl "-"]');
    expect(pgn).toContain(`[FEN "${customFen}"]`);
    expect(pgn.endsWith('\n\n12... Kd7 13. e3 Ke6 *\n')).toBe(true);
  });

  it('maps every EffectiveOutcome termination accurately including stalemate-loss', () => {
    const cases: Array<{
      outcome: Parameters<typeof formatPgnGame>[0]['outcome'];
      result: string;
      termination: string;
    }> = [
      {
        outcome: { kind: 'checkmate', winner: 'w' },
        result: '1-0',
        termination: 'checkmate',
      },
      {
        outcome: { kind: 'stalemate_loss', winner: 'b' },
        result: '0-1',
        termination: 'stalemate-loss',
      },
      {
        outcome: { kind: 'draw', reason: 'threefold' },
        result: '1/2-1/2',
        termination: 'threefold repetition',
      },
      {
        outcome: { kind: 'draw', reason: 'fifty_move' },
        result: '1/2-1/2',
        termination: '50-move rule',
      },
      {
        outcome: { kind: 'draw', reason: 'insufficient_material' },
        result: '1/2-1/2',
        termination: 'insufficient material',
      },
      {
        outcome: { kind: 'resign', winner: 'w' },
        result: '1-0',
        termination: 'resignation',
      },
      {
        outcome: { kind: 'timeout', winner: 'b' },
        result: '0-1',
        termination: 'time forfeit',
      },
    ];

    for (const c of cases) {
      const pgn = formatPgnGame({
        startFen: START_FEN,
        movesSan: ['e3'],
        outcome: c.outcome,
        mode: 'pass_and_play',
        whiteName: 'White',
        blackName: 'Black',
        timeControl: TIME_CONTROL_PRESETS.unlimited,
        date: FIXED_DATE,
      });

      expect(pgn).toContain(`[Result "${c.result}"]`);
      expect(pgn).toContain(`[Termination "${c.termination}"]`);
      expect(pgn.endsWith(`1. e3 ${c.result}\n`)).toBe(true);
    }
  });

  it('escapes header values, wraps movetext at 80 chars, and builds timestamped filenames', () => {
    const movesSan = Array.from({ length: 30 }, (_, i) => (i % 2 === 0 ? 'Nf3' : 'Nc6'));
    const pgn = formatPgnGame({
      startFen: START_FEN,
      movesSan,
      outcome: { kind: 'ongoing' },
      mode: 'play_ai',
      whiteName: 'Ada "Test"\n\\Bot',
      blackName: 'Vanguard',
      timeControl: TIME_CONTROL_PRESETS['10+5'],
      date: FIXED_DATE,
    });

    expect(pgn).toContain('[White "Ada \\"Test\\" \\\\Bot"]');
    expect(pgn).toContain('[TimeControl "600+5"]');

    const [, movetext] = pgn.trimEnd().split('\n\n');
    const lines = movetext.split('\n');
    expect(lines.length).toBeGreaterThan(1);
    for (const line of lines) {
      expect(line.length).toBeLessThanOrEqual(80);
    }

    expect(buildPgnFilename(FIXED_DATE)).toBe('vanguard-2026-12-23-063005.pgn');
  });

  it('exports nested RAV variations with proper Black-move renumbering', () => {
    // 1. e3 (1. d3 (1. c3)) 1... e6 (1... d6 2. f3) 2. g3
    const linear = createLinearTree(['e2e3', 'e7e6', 'g2g3']);
    let tree = linear.tree;
    const tipId = linear.tipId;
    const e3 = getNodeAtDepth(tree, tipId, 1);

    const d3 = addChildMove(tree, 0, 'd2d3');
    tree = d3.tree;
    const c3 = addChildMove(tree, 0, 'c2c3');
    tree = c3.tree;
    const d6 = addChildMove(tree, e3, 'd7d6');
    tree = d6.tree;
    const f3 = addChildMove(tree, d6.nodeId, 'f2f3');
    tree = f3.tree;

    // Add a nested sub-variation inside 1... d6: 2. h3.
    const h3 = addChildMove(tree, d6.nodeId, 'h2h3');
    tree = h3.tree;

    const sanById = new Map<number, string>([
      [e3, 'e3'],
      [getNodeAtDepth(tree, tipId, 2), 'e6'],
      [tipId, 'g3'],
      [d3.nodeId, 'd3'],
      [c3.nodeId, 'c3'],
      [d6.nodeId, 'd6'],
      [f3.nodeId, 'f3'],
      [h3.nodeId, 'h3'],
    ]);

    const pgn = formatPgnGame({
      startFen: START_FEN,
      movesSan: ['e3', 'e6', 'g3'],
      outcome: { kind: 'ongoing' },
      mode: 'analysis',
      whiteName: 'White',
      blackName: 'Black',
      timeControl: TIME_CONTROL_PRESETS.unlimited,
      tree,
      sanById,
      date: FIXED_DATE,
    });

    expect(pgn.endsWith('\n\n1. e3 (1. d3) (1. c3) 1... e6 (1... d6 2. f3 (2. h3)) 2. g3 *\n')).toBe(
      true,
    );
  });

  it('matches linear output identically when given an unbranched tree', () => {
    const { tree } = createLinearTree(['e2e3', 'e7e6', 'd2d3']);
    const linear = formatPgnGame({
      startFen: START_FEN,
      movesSan: ['e3', 'e6', 'd3'],
      outcome: { kind: 'ongoing' },
      mode: 'analysis',
      whiteName: 'White',
      blackName: 'Black',
      timeControl: TIME_CONTROL_PRESETS.unlimited,
      date: FIXED_DATE,
    });
    const withTree = formatPgnGame({
      startFen: START_FEN,
      movesSan: ['e3', 'e6', 'd3'],
      outcome: { kind: 'ongoing' },
      mode: 'analysis',
      whiteName: 'White',
      blackName: 'Black',
      timeControl: TIME_CONTROL_PRESETS.unlimited,
      tree,
      date: FIXED_DATE,
    });
    expect(withTree).toBe(linear);
  });
});
