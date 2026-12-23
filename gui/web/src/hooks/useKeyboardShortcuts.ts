import { useEffect } from 'react';
import type { GameMode } from '../state/gameTypes';

export interface UseKeyboardShortcutsOptions {
  mode: GameMode;
  modalOpen: boolean;
  canToggleAnalysis?: boolean;
  canToggleAiMatch?: boolean;
  canSelectSibling?: boolean;
  onStepBack: () => void;
  onStepForward: () => void;
  onJumpStart: () => void;
  onJumpEnd: () => void;
  onSelectSibling?: (delta: -1 | 1) => void;
  onFlip: () => void;
  onToggleAnalysis: () => void;
  onToggleAiMatch?: () => void;
  onCloseModal: () => void;
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  const tag = target.tagName;
  return (
    tag === 'INPUT' ||
    tag === 'TEXTAREA' ||
    tag === 'SELECT' ||
    target.isContentEditable
  );
}

function isButtonTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  return target.tagName === 'BUTTON' || target.closest('button') !== null;
}

function isInsideGrid(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && target.closest('[role="grid"]') !== null;
}

export function useKeyboardShortcuts({
  mode,
  modalOpen,
  canToggleAnalysis = true,
  canToggleAiMatch = true,
  canSelectSibling = false,
  onStepBack,
  onStepForward,
  onJumpStart,
  onJumpEnd,
  onSelectSibling,
  onFlip,
  onToggleAnalysis,
  onToggleAiMatch,
  onCloseModal,
}: UseKeyboardShortcutsOptions): void {
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && modalOpen) {
        e.preventDefault();
        onCloseModal();
        return;
      }

      if (e.ctrlKey || e.metaKey || e.altKey) {
        return;
      }

      if (isEditableTarget(e.target) || modalOpen) {
        return;
      }

      const inGrid = isInsideGrid(e.target);

      switch (e.key) {
        case 'ArrowLeft':
          if (!inGrid) {
            e.preventDefault();
            onStepBack();
          }
          break;
        case 'ArrowRight':
          if (!inGrid) {
            e.preventDefault();
            onStepForward();
          }
          break;
        case 'ArrowUp':
          if (!inGrid && mode === 'analysis' && canSelectSibling && onSelectSibling) {
            e.preventDefault();
            onSelectSibling(-1);
          }
          break;
        case 'ArrowDown':
          if (!inGrid && mode === 'analysis' && canSelectSibling && onSelectSibling) {
            e.preventDefault();
            onSelectSibling(1);
          }
          break;
        case 'Home':
          if (!inGrid) {
            e.preventDefault();
            onJumpStart();
          }
          break;
        case 'End':
          if (!inGrid) {
            e.preventDefault();
            onJumpEnd();
          }
          break;
        case 'f':
        case 'F':
          e.preventDefault();
          onFlip();
          break;
        case ' ':
          if (!inGrid && !isButtonTarget(e.target)) {
            if (mode === 'analysis' && canToggleAnalysis) {
              e.preventDefault();
              onToggleAnalysis();
            } else if (mode === 'ai_vs_ai' && canToggleAiMatch && onToggleAiMatch) {
              e.preventDefault();
              onToggleAiMatch();
            }
          }
          break;
        default:
          break;
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [
    mode,
    modalOpen,
    canToggleAnalysis,
    canToggleAiMatch,
    canSelectSibling,
    onStepBack,
    onStepForward,
    onJumpStart,
    onJumpEnd,
    onSelectSibling,
    onFlip,
    onToggleAnalysis,
    onToggleAiMatch,
    onCloseModal,
  ]);
}
