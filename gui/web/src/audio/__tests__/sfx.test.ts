import { afterEach, describe, expect, it, vi } from 'vitest';
import type { PositionSnapshot } from '../../engine';
import { classifyMoveSfx, playSfx, resetAudioContextForTests } from '../sfx';

function makeSnapshot(overrides: Partial<PositionSnapshot> = {}): PositionSnapshot {
  return {
    fen: 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1',
    board: Array(64).fill(null),
    sideToMove: 'w',
    inCheckSquare: null,
    status: { kind: 'ongoing' },
    legalMoves: [],
    historyUci: [],
    historySan: [],
    halfmoveClock: 0,
    fullmoveNumber: 1,
    ...overrides,
  };
}

describe('classifyMoveSfx', () => {
  it('classifies game_over above check, capture, and quiet move', () => {
    const prev = makeSnapshot({
      legalMoves: [
        {
          uci: 'e4d5',
          san: 'exd5',
          from: 28,
          to: 35,
          isCapture: true,
          isPromo: false,
          promoPiece: null,
        },
      ],
    });
    expect(
      classifyMoveSfx(
        prev,
        makeSnapshot({ status: { kind: 'checkmate', winner: 'w' }, inCheckSquare: 60 }),
        'e4d5',
      ),
    ).toBe('game_over');
    expect(
      classifyMoveSfx(
        prev,
        makeSnapshot({ status: { kind: 'stalemate_loss', winner: 'w' } }),
        'e4d5',
      ),
    ).toBe('game_over');
    expect(
      classifyMoveSfx(
        prev,
        makeSnapshot({ status: { kind: 'draw', reason: 'fifty_move' } }),
        'e4d5',
      ),
    ).toBe('game_over');
  });

  it('classifies check, capture, and quiet move strictly from PositionSnapshot', () => {
    const prev = makeSnapshot({
      legalMoves: [
        {
          uci: 'd2d3',
          san: 'd3',
          from: 11,
          to: 19,
          isCapture: false,
          isPromo: false,
          promoPiece: null,
        },
        {
          uci: 'e4d5',
          san: 'exd5',
          from: 28,
          to: 35,
          isCapture: true,
          isPromo: false,
          promoPiece: null,
        },
      ],
    });

    expect(
      classifyMoveSfx(prev, makeSnapshot({ inCheckSquare: 60 }), 'e4d5'),
    ).toBe('check');
    expect(classifyMoveSfx(prev, makeSnapshot(), 'e4d5')).toBe('capture');
    expect(classifyMoveSfx(prev, makeSnapshot(), 'd2d3')).toBe('move');
    expect(classifyMoveSfx(null, makeSnapshot(), 'e4d5')).toBe('move');
  });
});

describe('playSfx', () => {
  const originalAudioContext = (window as Window & { AudioContext?: unknown }).AudioContext;

  afterEach(() => {
    resetAudioContextForTests();
    (window as Window & { AudioContext?: unknown }).AudioContext = originalAudioContext;
  });

  function installMockAudioContext() {
    const createOscillator = vi.fn(() => ({
      type: 'sine',
      frequency: {
        setValueAtTime: vi.fn(),
        exponentialRampToValueAtTime: vi.fn(),
      },
      connect: vi.fn(),
      start: vi.fn(),
      stop: vi.fn(),
    }));
    const createGain = vi.fn(() => ({
      gain: {
        setValueAtTime: vi.fn(),
        linearRampToValueAtTime: vi.fn(),
        exponentialRampToValueAtTime: vi.fn(),
      },
      connect: vi.fn(),
    }));
    const createBuffer = vi.fn((_c: number, len: number, sr: number) => ({
      sampleRate: sr,
      getChannelData: () => new Float32Array(len),
    }));
    const createBufferSource = vi.fn(() => ({
      buffer: null,
      connect: vi.fn(),
      start: vi.fn(),
      stop: vi.fn(),
    }));
    const createBiquadFilter = vi.fn(() => ({
      type: 'bandpass',
      frequency: { setValueAtTime: vi.fn() },
      Q: { setValueAtTime: vi.fn() },
      connect: vi.fn(),
    }));
    const resume = vi.fn(() => Promise.resolve());

    class MockAudioContext {
      currentTime = 0;
      sampleRate = 44100;
      state = 'running';
      destination = {};
      createOscillator = createOscillator;
      createGain = createGain;
      createBuffer = createBuffer;
      createBufferSource = createBufferSource;
      createBiquadFilter = createBiquadFilter;
      resume = resume;
    }

    (window as Window & { AudioContext?: unknown }).AudioContext = MockAudioContext;
    return { createOscillator, createGain, createBufferSource, createBiquadFilter };
  }

  it('does nothing when muted', () => {
    const mock = installMockAudioContext();
    playSfx('move', true);
    playSfx('capture', true);
    playSfx('check', true);
    playSfx('game_over', true);
    expect(mock.createOscillator).not.toHaveBeenCalled();
  });

  it('synthesizes oscillators and capture noise when unmuted', () => {
    const mock = installMockAudioContext();
    playSfx('move', false);
    expect(mock.createOscillator).toHaveBeenCalledTimes(1);

    playSfx('capture', false);
    expect(mock.createBufferSource).toHaveBeenCalledTimes(1);
    expect(mock.createBiquadFilter).toHaveBeenCalledTimes(1);
    expect(mock.createOscillator).toHaveBeenCalledTimes(2);

    playSfx('check', false);
    expect(mock.createOscillator).toHaveBeenCalledTimes(4);

    playSfx('game_over', false);
    expect(mock.createOscillator).toHaveBeenCalledTimes(6);

    playSfx('illegal', false);
    expect(mock.createOscillator).toHaveBeenCalledTimes(7);
  });

  it('no-ops safely when AudioContext is missing or throws', () => {
    (window as Window & { AudioContext?: unknown }).AudioContext = undefined;
    expect(() => playSfx('move', false)).not.toThrow();

    (window as Window & { AudioContext?: unknown }).AudioContext = class {
      constructor() {
        throw new Error('blocked');
      }
    };
    resetAudioContextForTests();
    expect(() => playSfx('check', false)).not.toThrow();
  });
});
