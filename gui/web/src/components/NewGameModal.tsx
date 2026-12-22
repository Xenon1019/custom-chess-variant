import { useEffect, useState } from 'react';
import {
  TIME_CONTROL_PRESETS,
  type EngineConfig,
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
  onStart: (config: {
    mode: GameMode;
    sideChoice: SideChoice;
    timeControl: TimeControlConfig;
    engineConfig: EngineConfig;
  }) => void;
  onClose: () => void;
}

export function NewGameModal({
  open,
  initialMode,
  initialSideChoice,
  initialTimeControl,
  initialEngineConfig,
  onStart,
  onClose,
}: NewGameModalProps) {
  const [mode, setMode] = useState<GameMode>(initialMode);
  const [sideChoice, setSideChoice] = useState<SideChoice>(initialSideChoice);
  const [tcPreset, setTcPreset] = useState<TimeControlPresetId>(initialTimeControl.preset);
  const [customMinutes, setCustomMinutes] = useState(
    Math.max(1, Math.round(initialTimeControl.baseMs / 60_000) || 3),
  );
  const [customIncSec, setCustomIncSec] = useState(
    Math.round(initialTimeControl.incMs / 1000),
  );
  const [engineConfig, setEngineConfig] = useState<EngineConfig>(initialEngineConfig);

  useEffect(() => {
    if (open) {
      setMode(initialMode);
      setSideChoice(initialSideChoice);
      setTcPreset(initialTimeControl.preset);
      setCustomMinutes(Math.max(1, Math.round(initialTimeControl.baseMs / 60_000) || 3));
      setCustomIncSec(Math.round(initialTimeControl.incMs / 1000));
      setEngineConfig(initialEngineConfig);
    }
  }, [open, initialMode, initialSideChoice, initialTimeControl, initialEngineConfig]);

  if (!open) {
    return null;
  }

  const handleConfirm = () => {
    const safeMinutes = Number.isFinite(customMinutes) ? customMinutes : 3;
    const safeInc = Number.isFinite(customIncSec) ? customIncSec : 0;
    const timeControl: TimeControlConfig =
      mode === 'analysis'
        ? TIME_CONTROL_PRESETS.unlimited
        : tcPreset === 'custom'
          ? {
              preset: 'custom',
              baseMs: Math.max(1, Math.min(180, Math.round(safeMinutes))) * 60_000,
              incMs: Math.max(0, Math.min(60, Math.round(safeInc))) * 1000,
            }
          : TIME_CONTROL_PRESETS[tcPreset];

    onStart({ mode, sideChoice, timeControl, engineConfig });
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-[2px]"
      onClick={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="new-game-title"
        className="max-h-[90dvh] w-full max-w-md overflow-y-auto rounded-lg border p-5 shadow-2xl"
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
            className="min-h-[44px] min-w-[44px] rounded text-lg leading-none lg:min-h-[36px] lg:min-w-[36px]"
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
            <div className="grid grid-cols-3 gap-1.5">
              {(
                [
                  { id: 'play_ai', label: 'vs Vanguard' },
                  { id: 'pass_and_play', label: 'Pass & Play' },
                  { id: 'analysis', label: 'Analysis' },
                ] as const
              ).map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => setMode(opt.id)}
                  className="min-h-[44px] rounded border px-2 text-xs font-semibold transition-colors lg:min-h-[40px]"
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
              <div className="grid grid-cols-3 gap-1.5">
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
                    onClick={() => setSideChoice(opt.id)}
                    className="min-h-[44px] rounded border px-2 text-xs font-semibold lg:min-h-[40px]"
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
              <div className="grid grid-cols-5 gap-1.5">
                {(['unlimited', '3+2', '5+0', '10+5', 'custom'] as const).map((preset) => (
                  <button
                    key={preset}
                    type="button"
                    onClick={() => setTcPreset(preset)}
                    className="min-h-[44px] rounded border px-1 text-xs font-semibold lg:min-h-[38px]"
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
                      value={customMinutes}
                      onChange={(e) => setCustomMinutes(Number(e.target.value))}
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
                      value={customIncSec}
                      onChange={(e) => setCustomIncSec(Number(e.target.value))}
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

          {mode !== 'pass_and_play' && (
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
                    className="min-h-[44px] rounded border px-2 text-xs font-medium lg:min-h-[38px]"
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
                  className="min-h-[44px] rounded border px-2 text-xs font-medium lg:min-h-[38px]"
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

          {mode === 'play_ai' && engineConfig.strength === 'custom' && (
            <div className="flex items-center gap-2">
              <select
                value={engineConfig.customLimitMode}
                onChange={(e) =>
                  setEngineConfig((prev) => ({
                    ...prev,
                    customLimitMode: e.target.value as 'depth' | 'movetime',
                  }))
                }
                className="min-h-[36px] rounded border px-2 text-xs"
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
                  value={engineConfig.customDepth}
                  onChange={(e) =>
                    setEngineConfig((prev) => ({
                      ...prev,
                      customDepth: Number(e.target.value),
                    }))
                  }
                  className="font-mono-tabular min-h-[36px] w-20 rounded border px-2 text-xs"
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
                  value={engineConfig.customMovetimeMs}
                  onChange={(e) =>
                    setEngineConfig((prev) => ({
                      ...prev,
                      customMovetimeMs: Number(e.target.value),
                    }))
                  }
                  className="font-mono-tabular min-h-[36px] w-24 rounded border px-2 text-xs"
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
              className="min-h-[44px] rounded border px-4 text-sm font-medium lg:min-h-[40px]"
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
