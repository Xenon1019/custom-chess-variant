import { useEffect, useRef, useState } from 'react';
import { useModalFocus } from '../hooks/useModalFocus';
import { clampDepth, clampMovetimeMs } from '../state/gameReducer';
import {
  MATCH_MOVE_DELAY_OPTIONS,
  TIME_CONTROL_PRESETS,
  type EngineConfig,
  type EngineMatchConfig,
  type GameMode,
  type SideChoice,
  type StrengthPreset,
  type TimeControlConfig,
  type TimeControlPresetId,
} from '../state/gameTypes';

export interface NewGameModalProps {
  open: boolean;
  initialMode: GameMode;
  initialSideChoice: SideChoice;
  initialTimeControl: TimeControlConfig;
  initialEngineConfig: EngineConfig;
  initialEngineMatchConfig: EngineMatchConfig;
  onStart: (config: {
    mode: GameMode;
    sideChoice: SideChoice;
    timeControl: TimeControlConfig;
    engineConfig: EngineConfig;
    engineMatchConfig: EngineMatchConfig;
  }) => void;
  onClose: () => void;
}

export function NewGameModal({
  open,
  initialMode,
  initialSideChoice,
  initialTimeControl,
  initialEngineConfig,
  initialEngineMatchConfig,
  onStart,
  onClose,
}: NewGameModalProps) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useModalFocus(open, dialogRef);

  const [mode, setMode] = useState<GameMode>(initialMode);
  const [sideChoice, setSideChoice] = useState<SideChoice>(initialSideChoice);
  const [tcPreset, setTcPreset] = useState<TimeControlPresetId>(initialTimeControl.preset);
  const [customMinutesDraft, setCustomMinutesDraft] = useState(
    String(Math.max(1, Math.round(initialTimeControl.baseMs / 60_000) || 3)),
  );
  const [customIncSecDraft, setCustomIncSecDraft] = useState(
    String(Math.round(initialTimeControl.incMs / 1000)),
  );
  const [engineConfig, setEngineConfig] = useState<EngineConfig>(initialEngineConfig);
  const [matchConfig, setMatchConfig] = useState<EngineMatchConfig>(initialEngineMatchConfig);
  const [customDepthDraft, setCustomDepthDraft] = useState(
    String(initialEngineConfig.customDepth),
  );
  const [customMovetimeDraft, setCustomMovetimeDraft] = useState(
    String(initialEngineConfig.customMovetimeMs),
  );

  useEffect(() => {
    if (open) {
      setMode(initialMode);
      setSideChoice(initialSideChoice);
      setTcPreset(initialTimeControl.preset);
      setCustomMinutesDraft(
        String(Math.max(1, Math.round(initialTimeControl.baseMs / 60_000) || 3)),
      );
      setCustomIncSecDraft(String(Math.round(initialTimeControl.incMs / 1000)));
      setEngineConfig(initialEngineConfig);
      setMatchConfig(initialEngineMatchConfig);
      setCustomDepthDraft(String(initialEngineConfig.customDepth));
      setCustomMovetimeDraft(String(initialEngineConfig.customMovetimeMs));
    }
  }, [
    open,
    initialMode,
    initialSideChoice,
    initialTimeControl,
    initialEngineConfig,
    initialEngineMatchConfig,
  ]);

  if (!open) {
    return null;
  }

  const parseMinutes = (raw: string): number => {
    const parsed = raw.trim() === '' ? 1 : Number(raw);
    const safe = Number.isFinite(parsed) ? parsed : 3;
    return Math.max(1, Math.min(180, Math.round(safe)));
  };

  const parseIncSec = (raw: string): number => {
    const parsed = raw.trim() === '' ? 0 : Number(raw);
    const safe = Number.isFinite(parsed) ? parsed : 0;
    return Math.max(0, Math.min(60, Math.round(safe)));
  };

  const handleConfirm = () => {
    const safeMinutes = parseMinutes(customMinutesDraft);
    const safeInc = parseIncSec(customIncSecDraft);
    const finalEngineConfig: EngineConfig = {
      ...engineConfig,
      customDepth: clampDepth(
        customDepthDraft.trim() === '' ? engineConfig.customDepth : Number(customDepthDraft),
      ),
      customMovetimeMs: clampMovetimeMs(
        customMovetimeDraft.trim() === ''
          ? engineConfig.customMovetimeMs
          : Number(customMovetimeDraft),
      ),
    };
    const timeControl: TimeControlConfig =
      mode === 'analysis'
        ? TIME_CONTROL_PRESETS.unlimited
        : tcPreset === 'custom'
          ? {
              preset: 'custom',
              baseMs: safeMinutes * 60_000,
              incMs: safeInc * 1000,
            }
          : TIME_CONTROL_PRESETS[tcPreset];

    onStart({
      mode,
      sideChoice,
      timeControl,
      engineConfig: finalEngineConfig,
      engineMatchConfig: matchConfig,
    });
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-[2px]"
      onClick={onClose}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="new-game-title"
        className="max-h-[90dvh] w-full max-w-md overflow-y-auto rounded-lg border p-5 shadow-2xl focus:outline-none"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 id="new-game-title" className="text-base font-bold">
            New Game
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close new game dialog"
            className="min-h-[44px] min-w-[44px] rounded text-lg leading-none transition-colors hover:brightness-125 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px] lg:min-w-[36px]"
            style={{ color: 'var(--text-muted)' }}
          >
            &times;
          </button>
        </div>

        <div className="flex flex-col gap-4">
          <div className="flex flex-col gap-1.5">
            <span className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
              Mode
            </span>
            <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4" role="group" aria-label="Game mode">
              {(
                [
                  { id: 'play_ai', label: 'vs Vanguard' },
                  { id: 'pass_and_play', label: 'Pass & Play' },
                  { id: 'analysis', label: 'Analysis' },
                  { id: 'ai_vs_ai', label: 'Engine vs Engine' },
                ] as const
              ).map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  aria-pressed={mode === opt.id}
                  onClick={() => setMode(opt.id)}
                  className="min-h-[44px] rounded border px-2 text-xs font-semibold transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[40px]"
                  style={{
                    backgroundColor:
                      mode === opt.id ? 'var(--accent)' : 'var(--bg-elevated)',
                    borderColor:
                      mode === opt.id ? 'var(--accent)' : 'var(--border)',
                    color: mode === opt.id ? '#ffffff' : 'var(--text-primary)',
                  }}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          {mode === 'play_ai' && (
            <div className="flex flex-col gap-1.5">
              <span className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
                Play as
              </span>
              <div className="grid grid-cols-3 gap-1.5" role="group" aria-label="Side choice">
                {(
                  [
                    { id: 'w', label: 'White' },
                    { id: 'b', label: 'Black' },
                    { id: 'random', label: 'Random' },
                  ] as const
                ).map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    aria-pressed={sideChoice === opt.id}
                    onClick={() => setSideChoice(opt.id)}
                    className="min-h-[44px] rounded border px-2 text-xs font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[40px]"
                    style={{
                      backgroundColor:
                        sideChoice === opt.id ? 'var(--accent)' : 'var(--bg-elevated)',
                      borderColor:
                        sideChoice === opt.id ? 'var(--accent)' : 'var(--border)',
                      color: sideChoice === opt.id ? '#ffffff' : 'var(--text-primary)',
                    }}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>
          )}

          {mode !== 'analysis' && (
            <div className="flex flex-col gap-1.5">
              <span className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
                Clock
              </span>
              <div className="grid grid-cols-5 gap-1.5" role="group" aria-label="Time control">
                {(['unlimited', '3+2', '5+0', '10+5', 'custom'] as const).map((preset) => (
                  <button
                    key={preset}
                    type="button"
                    aria-pressed={tcPreset === preset}
                    aria-label={preset === 'unlimited' ? 'Unlimited' : undefined}
                    onClick={() => setTcPreset(preset)}
                    className="min-h-[44px] rounded border px-1 text-xs font-semibold focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[38px]"
                    style={{
                      backgroundColor:
                        tcPreset === preset ? 'var(--accent)' : 'var(--bg-elevated)',
                      borderColor:
                        tcPreset === preset ? 'var(--accent)' : 'var(--border)',
                      color: tcPreset === preset ? '#ffffff' : 'var(--text-primary)',
                    }}
                  >
                    {preset === 'unlimited' ? '∞' : preset === 'custom' ? 'Custom' : preset}
                  </button>
                ))}
              </div>
              {tcPreset === 'custom' && (
                <div className="mt-1 flex items-center gap-3 text-xs">
                  <label className="flex items-center gap-1.5" style={{ color: 'var(--text-muted)' }}>
                    Min
                    <input
                      type="number"
                      min={1}
                      max={180}
                      value={customMinutesDraft}
                      onChange={(e) => setCustomMinutesDraft(e.target.value)}
                      onBlur={() => setCustomMinutesDraft(String(parseMinutes(customMinutesDraft)))}
                      className="font-mono-tabular min-h-[44px] w-16 rounded border px-2 py-1 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
                      style={{
                        backgroundColor: 'var(--bg-app)',
                        borderColor: 'var(--border)',
                        color: 'var(--text-primary)',
                      }}
                    />
                  </label>
                  <label className="flex items-center gap-1.5" style={{ color: 'var(--text-muted)' }}>
                    +Sec
                    <input
                      type="number"
                      min={0}
                      max={60}
                      value={customIncSecDraft}
                      onChange={(e) => setCustomIncSecDraft(e.target.value)}
                      onBlur={() => setCustomIncSecDraft(String(parseIncSec(customIncSecDraft)))}
                      className="font-mono-tabular min-h-[44px] w-16 rounded border px-2 py-1 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
                      style={{
                        backgroundColor: 'var(--bg-app)',
                        borderColor: 'var(--border)',
                        color: 'var(--text-primary)',
                      }}
                    />
                  </label>
                </div>
              )}
            </div>
          )}

          {(mode === 'play_ai' || mode === 'analysis') && (
            <div className="grid grid-cols-2 gap-3">
              {mode === 'play_ai' && (
                <label className="flex flex-col gap-1 text-xs" style={{ color: 'var(--text-muted)' }}>
                  Strength
                  <select
                    value={engineConfig.strength}
                    onChange={(e) =>
                      setEngineConfig((prev) => ({
                        ...prev,
                        strength: e.target.value as StrengthPreset,
                      }))
                    }
                    className="min-h-[44px] rounded border px-2 text-xs font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[38px]"
                    style={{
                      backgroundColor: 'var(--bg-elevated)',
                      borderColor: 'var(--border)',
                      color: 'var(--text-primary)',
                    }}
                  >
                    <option value="fast">Fast</option>
                    <option value="medium">Medium</option>
                    <option value="strong">Strong</option>
                    <option value="custom">Custom</option>
                  </select>
                </label>
              )}
              <label className="flex flex-col gap-1 text-xs" style={{ color: 'var(--text-muted)' }}>
                Evaluation
                <select
                  value={engineConfig.evalMode}
                  onChange={(e) =>
                    setEngineConfig((prev) => ({
                      ...prev,
                      evalMode: e.target.value as 'nnue' | 'hce',
                    }))
                  }
                  className="min-h-[44px] rounded border px-2 text-xs font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[38px]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  <option value="nnue">NNUE</option>
                  <option value="hce">HCE (Classical)</option>
                </select>
              </label>
            </div>
          )}

          {mode === 'ai_vs_ai' && (
            <div className="flex flex-col gap-2">
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--text-muted)' }}>
                  Engines
                </span>
                <button
                  type="button"
                  onClick={() =>
                    setMatchConfig((prev) => ({
                      ...prev,
                      white: prev.black,
                      black: prev.white,
                    }))
                  }
                  className="min-h-[36px] rounded border px-2.5 text-xs font-semibold hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  Swap Sides
                </button>
              </div>
              {(['white', 'black'] as const).map((sideKey) => {
                const sideCfg = matchConfig[sideKey];
                const label = sideKey === 'white' ? 'White' : 'Black';
                return (
                  <div key={sideKey} className="grid grid-cols-2 gap-2">
                    <label className="flex flex-col gap-1 text-xs" style={{ color: 'var(--text-muted)' }}>
                      {label} Eval
                      <select
                        aria-label={`${label} match evaluation`}
                        value={sideCfg.evalMode}
                        onChange={(e) =>
                          setMatchConfig((prev) => ({
                            ...prev,
                            [sideKey]: {
                              ...prev[sideKey],
                              evalMode: e.target.value as 'nnue' | 'hce',
                            },
                          }))
                        }
                        className="min-h-[44px] rounded border px-2 text-xs font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[38px]"
                        style={{
                          backgroundColor: 'var(--bg-elevated)',
                          borderColor: 'var(--border)',
                          color: 'var(--text-primary)',
                        }}
                      >
                        <option value="nnue">NNUE</option>
                        <option value="hce">HCE (Classical)</option>
                      </select>
                    </label>
                    <label className="flex flex-col gap-1 text-xs" style={{ color: 'var(--text-muted)' }}>
                      {label} Strength
                      <select
                        aria-label={`${label} match strength`}
                        value={sideCfg.strength}
                        onChange={(e) =>
                          setMatchConfig((prev) => ({
                            ...prev,
                            [sideKey]: {
                              ...prev[sideKey],
                              strength: e.target.value as StrengthPreset,
                            },
                          }))
                        }
                        className="min-h-[44px] rounded border px-2 text-xs font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[38px]"
                        style={{
                          backgroundColor: 'var(--bg-elevated)',
                          borderColor: 'var(--border)',
                          color: 'var(--text-primary)',
                        }}
                      >
                        <option value="fast">Fast</option>
                        <option value="medium">Medium</option>
                        <option value="strong">Strong</option>
                        <option value="custom">Custom</option>
                      </select>
                    </label>
                  </div>
                );
              })}
              <label className="flex items-center justify-between gap-2 text-xs" style={{ color: 'var(--text-muted)' }}>
                Move Delay
                <select
                  aria-label="Match move delay"
                  value={matchConfig.moveDelayMs}
                  onChange={(e) =>
                    setMatchConfig((prev) => ({
                      ...prev,
                      moveDelayMs: Number(e.target.value),
                    }))
                  }
                  className="min-h-[44px] rounded border px-2 text-xs font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
                  style={{
                    backgroundColor: 'var(--bg-elevated)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                >
                  {MATCH_MOVE_DELAY_OPTIONS.map((ms) => (
                    <option key={ms} value={ms}>
                      {ms === 0 ? 'Instant (0ms)' : `${ms}ms`}
                    </option>
                  ))}
                </select>
              </label>
            </div>
          )}

          {mode === 'play_ai' && engineConfig.strength === 'custom' && (
            <div className="flex items-center gap-2">
              <select
                aria-label="Custom limit type"
                value={engineConfig.customLimitMode}
                onChange={(e) =>
                  setEngineConfig((prev) => ({
                    ...prev,
                    customLimitMode: e.target.value as 'depth' | 'movetime',
                  }))
                }
                className="min-h-[44px] rounded border px-2 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
                style={{
                  backgroundColor: 'var(--bg-elevated)',
                  borderColor: 'var(--border)',
                  color: 'var(--text-primary)',
                }}
              >
                <option value="depth">Fixed Depth</option>
                <option value="movetime">Movetime (ms)</option>
              </select>
              {engineConfig.customLimitMode === 'depth' ? (
                <input
                  type="number"
                  min={1}
                  max={16}
                  aria-label="Custom search depth"
                  value={customDepthDraft}
                  onChange={(e) => setCustomDepthDraft(e.target.value)}
                  onBlur={() => {
                    const clamped = clampDepth(
                      customDepthDraft.trim() === ''
                        ? engineConfig.customDepth
                        : Number(customDepthDraft),
                    );
                    setCustomDepthDraft(String(clamped));
                    setEngineConfig((prev) => ({ ...prev, customDepth: clamped }));
                  }}
                  className="font-mono-tabular min-h-[44px] w-20 rounded border px-2 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
                  style={{
                    backgroundColor: 'var(--bg-app)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                />
              ) : (
                <input
                  type="number"
                  min={50}
                  max={10000}
                  step={50}
                  aria-label="Custom movetime ms"
                  value={customMovetimeDraft}
                  onChange={(e) => setCustomMovetimeDraft(e.target.value)}
                  onBlur={() => {
                    const clamped = clampMovetimeMs(
                      customMovetimeDraft.trim() === ''
                        ? engineConfig.customMovetimeMs
                        : Number(customMovetimeDraft),
                    );
                    setCustomMovetimeDraft(String(clamped));
                    setEngineConfig((prev) => ({ ...prev, customMovetimeMs: clamped }));
                  }}
                  className="font-mono-tabular min-h-[44px] w-24 rounded border px-2 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
                  style={{
                    backgroundColor: 'var(--bg-app)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                />
              )}
            </div>
          )}

          <div className="mt-1 flex justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              className="min-h-[44px] rounded border px-4 text-sm font-medium transition-colors hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[40px]"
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
              onClick={handleConfirm}
              className="min-h-[44px] rounded px-4 text-sm font-semibold text-white transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[40px]"
              style={{ backgroundColor: 'var(--accent)' }}
            >
              Start Game
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
