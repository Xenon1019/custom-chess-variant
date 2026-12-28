import { useEffect, useRef, useState } from 'react';
import type { TbStatus } from '../engine';
import { clampDepth, clampMovetimeMs } from '../state/gameReducer';
import { BOARD_THEME_LIST, type BoardThemeId } from '../theme/boardThemes';
import { PIECE_SET_LIST, type PieceSetId } from '../theme/pieceSets';
import type { EngineConfig, GameMode, StrengthPreset } from '../state/gameTypes';

export interface GameSettingsPanelProps {
  mode: GameMode;
  themeId: BoardThemeId;
  pieceSetId: PieceSetId;
  pieceSetLoading?: boolean;
  pieceSetError?: string | null;
  soundMuted: boolean;
  autoFlipPassAndPlay: boolean;
  engineConfig: EngineConfig;
  tbStatus?: TbStatus | null;
  tbSourceLabel?: string | null;
  tbLoading?: boolean;
  tbError?: string | null;
  tbNeedsReconnect?: boolean;
  onChangeTheme: (themeId: BoardThemeId) => void;
  onChangePieceSet: (pieceSetId: PieceSetId) => void;
  onToggleSound: () => void;
  onToggleAutoFlipPassAndPlay: () => void;
  onUpdateEngineConfig: (patch: Partial<EngineConfig>) => void;
  onPickTablebaseFolder?: () => void;
  onSelectTablebaseFiles?: (files: File[]) => void;
  onReconnectTablebases?: () => void;
  onResetTablebases?: () => void;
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
  pieceSetId,
  pieceSetLoading = false,
  pieceSetError = null,
  soundMuted,
  autoFlipPassAndPlay,
  engineConfig,
  tbStatus = null,
  tbSourceLabel = null,
  tbLoading = false,
  tbError = null,
  tbNeedsReconnect = false,
  onChangeTheme,
  onChangePieceSet,
  onToggleSound,
  onToggleAutoFlipPassAndPlay,
  onUpdateEngineConfig,
  onPickTablebaseFolder,
  onSelectTablebaseFiles,
  onReconnectTablebases,
  onResetTablebases,
}: GameSettingsPanelProps) {
  const [depthDraft, setDepthDraft] = useState(String(engineConfig.customDepth));
  const [movetimeDraft, setMovetimeDraft] = useState(String(engineConfig.customMovetimeMs));
  const tbInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    setDepthDraft(String(engineConfig.customDepth));
  }, [engineConfig.customDepth]);

  useEffect(() => {
    setMovetimeDraft(String(engineConfig.customMovetimeMs));
  }, [engineConfig.customMovetimeMs]);

  const commitDepthDraft = () => {
    const parsed = depthDraft.trim() === '' ? engineConfig.customDepth : Number(depthDraft);
    const clamped = clampDepth(parsed);
    setDepthDraft(String(clamped));
    if (clamped !== engineConfig.customDepth) {
      onUpdateEngineConfig({ customDepth: clamped });
    }
  };

  const commitMovetimeDraft = () => {
    const parsed =
      movetimeDraft.trim() === '' ? engineConfig.customMovetimeMs : Number(movetimeDraft);
    const clamped = clampMovetimeMs(parsed);
    setMovetimeDraft(String(clamped));
    if (clamped !== engineConfig.customMovetimeMs) {
      onUpdateEngineConfig({ customMovetimeMs: clamped });
    }
  };

  return (
    <section
      className="flex flex-col gap-3 rounded-md border p-3"
      style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border)' }}
      aria-label="Board and engine settings"
    >
      <div className="flex flex-col gap-1.5">
        <span
          className="text-xs font-medium"
          style={{ color: 'var(--text-muted)' }}
        >
          Board Theme
        </span>
        <div
          className="grid grid-cols-2 gap-1.5 sm:grid-cols-4 lg:grid-cols-2"
          role="radiogroup"
          aria-label="Board theme"
        >
          {BOARD_THEME_LIST.map((t) => {
            const active = themeId === t.id;
            return (
              <button
                key={t.id}
                type="button"
                role="radio"
                aria-checked={active}
                data-theme-swatch={t.id}
                onClick={() => onChangeTheme(t.id)}
                className="flex min-h-[44px] items-center gap-2 rounded border px-2.5 py-1.5 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[38px]"
                style={{
                  backgroundColor: active ? 'var(--bg-elevated)' : 'var(--bg-app)',
                  borderColor: active ? 'var(--accent)' : 'var(--border)',
                  color: active ? 'var(--text-primary)' : 'var(--text-muted)',
                  boxShadow: active ? '0 0 0 1px var(--accent)' : undefined,
                }}
              >
                <span
                  aria-hidden="true"
                  className="grid h-5 w-5 shrink-0 grid-cols-2 grid-rows-2 overflow-hidden rounded-[3px] border"
                  style={{ borderColor: 'var(--border)' }}
                >
                  <span style={{ backgroundColor: t.light }} />
                  <span style={{ backgroundColor: t.dark }} />
                  <span style={{ backgroundColor: t.dark }} />
                  <span style={{ backgroundColor: t.light }} />
                </span>
                <span className="truncate">{t.label}</span>
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex flex-col gap-1">
        <div className="flex items-center justify-between gap-2">
          <label
            htmlFor="settings-piece-set"
            className="text-xs font-medium"
            style={{ color: 'var(--text-muted)' }}
          >
            Piece Set
          </label>
          <div className="flex items-center gap-2">
            {pieceSetLoading && (
              <span
                className="text-[11px] font-medium"
                style={{ color: 'var(--text-muted)' }}
                aria-live="polite"
              >
                Loading...
              </span>
            )}
            <select
              id="settings-piece-set"
              value={pieceSetId}
              onChange={(e) => onChangePieceSet(e.target.value as PieceSetId)}
              className="min-h-[44px] rounded border px-2 text-xs font-medium transition-colors hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              {PIECE_SET_LIST.map((set) => (
                <option key={set.id} value={set.id}>
                  {set.label}
                </option>
              ))}
            </select>
          </div>
        </div>
        {pieceSetError && (
          <p
            role="status"
            aria-live="polite"
            className="text-[11px] leading-snug"
            style={{ color: 'var(--status-draw)' }}
          >
            {pieceSetError}
          </p>
        )}
      </div>

      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium" style={{ color: 'var(--text-muted)' }}>
          Sound Effects
        </span>
        <button
          type="button"
          aria-pressed={!soundMuted}
          onClick={onToggleSound}
          className="min-h-[44px] min-w-[76px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[32px]"
          style={{
            backgroundColor: soundMuted ? 'var(--bg-elevated)' : 'var(--accent)',
            borderColor: soundMuted ? 'var(--border)' : 'var(--accent)',
            color: soundMuted ? 'var(--text-muted)' : '#ffffff',
          }}
        >
          {soundMuted ? 'Muted' : 'On'}
        </button>
      </div>

      {mode === 'pass_and_play' && (
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium" style={{ color: 'var(--text-muted)' }}>
            Auto-Flip Board
          </span>
          <button
            type="button"
            aria-pressed={autoFlipPassAndPlay}
            onClick={onToggleAutoFlipPassAndPlay}
            className="min-h-[44px] min-w-[76px] rounded border px-3 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[32px]"
            style={{
              backgroundColor: autoFlipPassAndPlay ? 'var(--accent)' : 'var(--bg-elevated)',
              borderColor: autoFlipPassAndPlay ? 'var(--accent)' : 'var(--border)',
              color: autoFlipPassAndPlay ? '#ffffff' : 'var(--text-muted)',
            }}
          >
            {autoFlipPassAndPlay ? 'On' : 'Off'}
          </button>
        </div>
      )}

      {(mode === 'play_ai' || mode === 'analysis') && (
        <div
          className={`flex items-center justify-between gap-2 ${
            mode === 'analysis' ? 'lg:hidden' : ''
          }`}
        >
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
                aria-pressed={engineConfig.evalMode === ev}
                onClick={() => onUpdateEngineConfig({ evalMode: ev })}
                className="min-h-[44px] px-3 uppercase transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent)] lg:min-h-[32px] lg:px-2.5"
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
              className="min-h-[44px] rounded border px-2 text-xs font-medium transition-colors hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[36px]"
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
                className="min-h-[44px] rounded border px-2 text-xs transition-colors hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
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
                  value={depthDraft}
                  onChange={(e) => setDepthDraft(e.target.value)}
                  onBlur={commitDepthDraft}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      commitDepthDraft();
                    }
                  }}
                  className="font-mono-tabular min-h-[44px] w-20 rounded border px-2 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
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
                  value={movetimeDraft}
                  onChange={(e) => setMovetimeDraft(e.target.value)}
                  onBlur={commitMovetimeDraft}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      commitMovetimeDraft();
                    }
                  }}
                  className="font-mono-tabular min-h-[44px] w-24 rounded border px-2 text-xs focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] lg:min-h-[34px]"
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

      {(onPickTablebaseFolder || onSelectTablebaseFiles) && (
        <div
          className="flex flex-col gap-1.5 border-t pt-2.5"
          style={{ borderColor: 'var(--border)' }}
        >
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-medium" style={{ color: 'var(--text-muted)' }}>
              Tablebases
            </span>
            <span
              className="font-mono-tabular text-[11px]"
              style={{ color: 'var(--text-primary)' }}
            >
              {tbLoading
                ? 'Loading...'
                : tbStatus?.loaded
                  ? (() => {
                      const dtmPart = tbStatus.dtmTables > 0 ? `, ${tbStatus.dtmTables} DTM` : '';
                      return tbSourceLabel
                        ? `${tbSourceLabel}: ${tbStatus.maxMen}-men (${tbStatus.wdlTables}${dtmPart})`
                        : `Built-in ${tbStatus.maxMen}-men (${tbStatus.wdlTables}${dtmPart})`;
                    })()
                  : 'None'}
            </span>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {tbNeedsReconnect && onReconnectTablebases && (
              <button
                type="button"
                disabled={tbLoading}
                onClick={onReconnectTablebases}
                className="min-h-[44px] flex-1 rounded border px-2.5 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-50 lg:min-h-[34px]"
                style={{
                  backgroundColor: 'var(--accent)',
                  borderColor: 'var(--accent)',
                  color: '#ffffff',
                }}
              >
                Reconnect tb/
              </button>
            )}
            <button
              type="button"
              disabled={tbLoading}
              onClick={() => {
                if (onPickTablebaseFolder) {
                  onPickTablebaseFolder();
                } else {
                  tbInputRef.current?.click();
                }
              }}
              className="min-h-[44px] flex-1 rounded border px-2.5 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-50 lg:min-h-[34px]"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor: 'var(--border)',
                color: 'var(--text-primary)',
              }}
            >
              Load tb/ Folder
            </button>
            {tbSourceLabel && onResetTablebases && (
              <button
                type="button"
                disabled={tbLoading}
                onClick={onResetTablebases}
                className="min-h-[44px] rounded border px-2.5 text-xs font-semibold transition-all hover:brightness-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-50 lg:min-h-[34px]"
                style={{
                  backgroundColor: 'var(--bg-app)',
                  borderColor: 'var(--border)',
                  color: 'var(--text-muted)',
                }}
              >
                Reset
              </button>
            )}
          </div>
          <input
            ref={tbInputRef}
            type="file"
            multiple
            className="hidden"
            aria-label="Select tablebase folder"
            {...({ webkitdirectory: '' } as Record<string, string>)}
            onChange={(e) => {
              const list = e.target.files ? Array.from(e.target.files) : [];
              e.target.value = '';
              if (list.length > 0 && onSelectTablebaseFiles) {
                onSelectTablebaseFiles(list);
              }
            }}
          />
          {tbError && (
            <span className="text-[11px]" style={{ color: 'var(--status-mate)' }}>
              {tbError}
            </span>
          )}
        </div>
      )}
    </section>
  );
}
