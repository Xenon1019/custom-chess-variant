import { BOARD_THEME_LIST, type BoardThemeId } from '../theme/boardThemes';
import type { EngineConfig, GameMode, StrengthPreset } from '../state/gameTypes';

export interface GameSettingsPanelProps {
  mode: GameMode;
  themeId: BoardThemeId;
  engineConfig: EngineConfig;
  onChangeTheme: (themeId: BoardThemeId) => void;
  onUpdateEngineConfig: (patch: Partial<EngineConfig>) => void;
}

const STRENGTH_OPTIONS: Array<{ id: StrengthPreset; label: string }> = [
  { id: 'fast', label: 'Fast' },
  { id: 'medium', label: 'Medium' },
  { id: 'strong', label: 'Strong' },
  { id: 'custom', label: 'Custom' },
];

export function GameSettingsPanel({
  mode,
  themeId,
  engineConfig,
  onChangeTheme,
  onUpdateEngineConfig,
}: GameSettingsPanelProps) {
  return (
    <section
      className="flex flex-col gap-3 rounded-md border p-3"
      style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      aria-label="Board and engine settings"
    >
      <div className="flex items-center justify-between gap-2">
        <label
          htmlFor="settings-board-theme"
          className="text-xs font-medium"
          style={{ color: 'var(--text-muted)' }}
        >
          Board Theme
        </label>
        <select
          id="settings-board-theme"
          value={themeId}
          onChange={(e) => onChangeTheme(e.target.value as BoardThemeId)}
          className="min-h-[44px] rounded border px-2 text-xs font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
          style={{
            backgroundColor: 'var(--bg-elevated)',
            borderColor: 'var(--border)',
            color: 'var(--text-primary)',
          }}
        >
          {BOARD_THEME_LIST.map((t) => (
            <option key={t.id} value={t.id}>
              {t.label}
            </option>
          ))}
        </select>
      </div>

      {mode !== 'pass_and_play' && (
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium" style={{ color: 'var(--text-muted)' }}>
            Evaluation
          </span>
          <div
            className="flex overflow-hidden rounded border text-[11px] font-semibold"
            style={{ borderColor: 'var(--border)' }}
            role="group"
            aria-label="Engine evaluation mode"
          >
            {(['nnue', 'hce'] as const).map((ev) => (
              <button
                key={ev}
                type="button"
                onClick={() => onUpdateEngineConfig({ evalMode: ev })}
                className="min-h-[44px] px-3 uppercase transition-colors lg:min-h-[32px] lg:px-2.5"
                style={{
                  backgroundColor:
                    engineConfig.evalMode === ev ? 'var(--accent)' : 'var(--bg-elevated)',
                  color: engineConfig.evalMode === ev ? '#ffffff' : 'var(--text-muted)',
                }}
              >
                {ev}
              </button>
            ))}
          </div>
        </div>
      )}

      {mode === 'play_ai' && (
        <>
          <div className="flex items-center justify-between gap-2">
            <label
              htmlFor="settings-strength"
              className="text-xs font-medium"
              style={{ color: 'var(--text-muted)' }}
            >
              Strength
            </label>
            <select
              id="settings-strength"
              value={engineConfig.strength}
              onChange={(e) =>
                onUpdateEngineConfig({ strength: e.target.value as StrengthPreset })
              }
              className="min-h-[44px] rounded border px-2 text-xs font-medium focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              {STRENGTH_OPTIONS.map((opt) => (
                <option key={opt.id} value={opt.id}>
                  {opt.label}
                </option>
              ))}
            </select>
          </div>

          {engineConfig.strength === 'custom' && (
            <div className="flex items-center gap-2">
              <select
                aria-label="Custom limit type"
                value={engineConfig.customLimitMode}
                onChange={(e) =>
                  onUpdateEngineConfig({
                    customLimitMode: e.target.value as 'depth' | 'movetime',
                  })
                }
                className="min-h-[44px] rounded border px-2 text-xs lg:min-h-[34px]"
                style={{
                  backgroundColor: 'var(--bg-elevated)',
                  borderColor: 'var(--border)',
                  color: 'var(--text-primary)',
                }}
              >
                <option value="depth">Depth</option>
                <option value="movetime">Movetime (ms)</option>
              </select>
              {engineConfig.customLimitMode === 'depth' ? (
                <input
                  type="number"
                  min={1}
                  max={16}
                  aria-label="Custom search depth"
                  value={engineConfig.customDepth}
                  onChange={(e) =>
                    onUpdateEngineConfig({ customDepth: Number(e.target.value) })
                  }
                  className="font-mono-tabular min-h-[44px] w-20 rounded border px-2 text-xs lg:min-h-[34px]"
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
                  value={engineConfig.customMovetimeMs}
                  onChange={(e) =>
                    onUpdateEngineConfig({ customMovetimeMs: Number(e.target.value) })
                  }
                  className="font-mono-tabular min-h-[44px] w-24 rounded border px-2 text-xs lg:min-h-[34px]"
                  style={{
                    backgroundColor: 'var(--bg-app)',
                    borderColor: 'var(--border)',
                    color: 'var(--text-primary)',
                  }}
                />
              )}
            </div>
          )}
        </>
      )}
    </section>
  );
}
