import { useEffect } from 'react';
import type { GameMode } from '../state/gameTypes';

export interface UseKeyboardShortcutsOptions {
  mode: GameMode;
  modalOpen: boolean;
  canToggleAnalysis?: boolean;
  onStepBack: () => void;
  onStepForward: () => void;
  onJumpStart: () => void;
  onJumpEnd: () => void;
  onFlip: () => void;
  onToggleAnalysis: () => void;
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
  onStepBack,
  onStepForward,
  onJumpStart,
  onJumpEnd,
  onFlip,
  onToggleAnalysis,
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
          if (mode === 'analysis' && canToggleAnalysis && !inGrid && !isButtonTarget(e.target)) {
            e.preventDefault();
            onToggleAnalysis();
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
    onStepBack,
    onStepForward,
    onJumpStart,
    onJumpEnd,
    onFlip,
    onToggleAnalysis,
    onCloseModal,
  ]);
}
