import type { PositionSnapshot } from '../engine';

export type SfxEvent = 'move' | 'capture' | 'check' | 'game_over' | 'illegal';

type AudioContextCtor = new () => AudioContext;

let cachedCtx: AudioContext | null = null;
let noiseBuffer: AudioBuffer | null = null;

function getAudioContextCtor(): AudioContextCtor | null {
  if (typeof window === 'undefined') {
    return null;
  }
  const win = window as Window & {
    AudioContext?: AudioContextCtor;
    webkitAudioContext?: AudioContextCtor;
  };
  return win.AudioContext ?? win.webkitAudioContext ?? null;
}

function getAudioContext(): AudioContext | null {
  if (cachedCtx) {
    if (cachedCtx.state === 'suspended') {
      try {
        const res = cachedCtx.resume();
        if (res && typeof res.catch === 'function') {
          res.catch(() => {
            // Autoplay blocked; ignore safely.
          });
        }
      } catch {
        // Ignore resume errors in restricted environments.
      }
    }
    return cachedCtx;
  }

  const Ctor = getAudioContextCtor();
  if (!Ctor) {
    return null;
  }

  try {
    cachedCtx = new Ctor();
    if (cachedCtx.state === 'suspended') {
      const res = cachedCtx.resume();
      if (res && typeof res.catch === 'function') {
        res.catch(() => {
          // Autoplay blocked; ignore safely.
        });
      }
    }
    return cachedCtx;
  } catch {
    return null;
  }
}

export function resetAudioContextForTests(): void {
  cachedCtx = null;
  noiseBuffer = null;
}

function getShortNoiseBuffer(ctx: AudioContext): AudioBuffer | null {
  if (noiseBuffer && noiseBuffer.sampleRate === ctx.sampleRate) {
    return noiseBuffer;
  }
  try {
    const length = Math.max(1, Math.floor(ctx.sampleRate * 0.045));
    const buffer = ctx.createBuffer(1, length, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < length; i++) {
      data[i] = Math.random() * 2 - 1;
    }
    noiseBuffer = buffer;
    return buffer;
  } catch {
    return null;
  }
}

function scheduleTone(
  ctx: AudioContext,
  type: OscillatorType,
  startFreq: number,
  endFreq: number,
  startOffsetSec: number,
  durationSec: number,
  peakGain: number,
): void {
  const now = ctx.currentTime + startOffsetSec;
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  osc.type = type;
  osc.frequency.setValueAtTime(startFreq, now);
  if (endFreq !== startFreq) {
    osc.frequency.exponentialRampToValueAtTime(Math.max(20, endFreq), now + durationSec);
  }
  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.linearRampToValueAtTime(peakGain, now + 0.006);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + durationSec);
  osc.connect(gain);
  gain.connect(ctx.destination);
  osc.start(now);
  osc.stop(now + durationSec + 0.01);
}

function scheduleCaptureNoise(ctx: AudioContext): void {
  const buffer = getShortNoiseBuffer(ctx);
  if (!buffer || typeof ctx.createBufferSource !== 'function') {
    return;
  }
  const now = ctx.currentTime;
  const src = ctx.createBufferSource();
  src.buffer = buffer;

  const gain = ctx.createGain();
  gain.gain.setValueAtTime(0.14, now);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.045);

  if (typeof ctx.createBiquadFilter === 'function') {
    const filter = ctx.createBiquadFilter();
    filter.type = 'bandpass';
    filter.frequency.setValueAtTime(1100, now);
    filter.Q.setValueAtTime(1.2, now);
    src.connect(filter);
    filter.connect(gain);
  } else {
    src.connect(gain);
  }
  gain.connect(ctx.destination);
  src.start(now);
  src.stop(now + 0.05);
}

export function playSfx(event: SfxEvent, muted: boolean): void {
  if (muted) {
    return;
  }
  const ctx = getAudioContext();
  if (!ctx) {
    return;
  }

  try {
    switch (event) {
      case 'move':
        scheduleTone(ctx, 'triangle', 185, 95, 0, 0.055, 0.18);
        break;
      case 'capture':
        scheduleCaptureNoise(ctx);
        scheduleTone(ctx, 'triangle', 260, 105, 0, 0.075, 0.24);
        break;
      case 'check':
        scheduleTone(ctx, 'triangle', 520, 520, 0, 0.06, 0.16);
        scheduleTone(ctx, 'triangle', 680, 680, 0.065, 0.065, 0.18);
        break;
      case 'game_over':
        scheduleTone(ctx, 'sine', 440, 440, 0, 0.11, 0.16);
        scheduleTone(ctx, 'sine', 330, 330, 0.115, 0.125, 0.18);
        break;
      case 'illegal':
        scheduleTone(ctx, 'sine', 120, 120, 0, 0.045, 0.1);
        break;
    }
  } catch {
    // Never break gameplay if audio synthesis fails.
  }
}

/**
 * Classify move SFX strictly from `vanguard-wasm` PositionSnapshot fields.
 */
export function classifyMoveSfx(
  prevSnapshot: PositionSnapshot | null,
  nextSnapshot: PositionSnapshot,
  playedUci: string,
): SfxEvent {
  if (nextSnapshot.status.kind !== 'ongoing') {
    return 'game_over';
  }
  if (nextSnapshot.inCheckSquare !== null) {
    return 'check';
  }
  if (prevSnapshot?.legalMoves.find((m) => m.uci === playedUci)?.isCapture) {
    return 'capture';
  }
  return 'move';
}
