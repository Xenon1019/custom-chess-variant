import { useEffect } from 'react';
import type { GameMode } from '../state/gameTypes';

export interface UseKeyboardShortcutsOptions {
  mode: GameMode;
  modalOpen: boolean;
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

export function useKeyboardShortcuts({
  mode,
  modalOpen,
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

      switch (e.key) {
        case 'ArrowLeft':
          e.preventDefault();
          onStepBack();
          break;
        case 'ArrowRight':
          e.preventDefault();
          onStepForward();
          break;
        case 'Home':
          e.preventDefault();
          onJumpStart();
          break;
        case 'End':
          e.preventDefault();
          onJumpEnd();
          break;
        case 'f':
        case 'F':
          e.preventDefault();
          onFlip();
          break;
        case ' ':
          if (mode === 'analysis' && !isButtonTarget(e.target)) {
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
    onStepBack,
    onStepForward,
    onJumpStart,
    onJumpEnd,
    onFlip,
    onToggleAnalysis,
    onCloseModal,
  ]);
}
