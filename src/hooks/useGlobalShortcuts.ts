import { useEffect, type RefObject } from 'react';
import type { LayoutPreset } from '../App';
import { isPrimaryModifierPressed, matchesShortcutKey } from '../lib/keyboardPlatform';
import { useTelemetryStore } from '../stores/useTelemetryStore';

interface GlobalShortcutsOptions {
  binFileInputRef: RefObject<HTMLInputElement | null>;
  xdfFileInputRef: RefObject<HTMLInputElement | null>;
  setLayoutPreset: React.Dispatch<React.SetStateAction<LayoutPreset>>;
  onToggleSplit3D?: () => void;
  setIsWorkbenchOpen: (open: boolean) => void;
  setIsDiffModalOpen: (open: boolean) => void;
  setIsShortcutsOpen: (open: boolean) => void;
  onRunScanner: () => void;
  onSaveRom: () => void;
  onSaveAsRom?: () => void;
  onOpenCommandPalette?: () => void;
  onUndo?: () => void;
  onRedo?: () => void;
  onCommitProject?: () => void;
  onRollbackProject?: () => void;
  onCloseActiveTab?: () => void;
  onOpenRomTab?: () => void;
  onSmartImport?: () => void;
  onToggleDatalog?: () => void;
}

export function useGlobalShortcuts({
  binFileInputRef,
  xdfFileInputRef,
  setLayoutPreset,
  onToggleSplit3D,
  setIsWorkbenchOpen,
  setIsDiffModalOpen,
  setIsShortcutsOpen,
  onRunScanner,
  onSaveRom,
  onSaveAsRom,
  onOpenCommandPalette,
  onUndo,
  onRedo,
  onCommitProject,
  onRollbackProject,
  onCloseActiveTab,
  onOpenRomTab,
  onSmartImport,
  onToggleDatalog,
}: GlobalShortcutsOptions): void {
  useEffect(() => {
    const handleKeyNav = (e: KeyboardEvent) => {
      if (e.isComposing || e.key === 'Dead' || e.key === 'Process') {
        return;
      }
      const targetEl = e.target as HTMLElement | null;
      const targetTag = targetEl?.tagName ?? '';
      const inTextInput =
        ['INPUT', 'TEXTAREA', 'SELECT'].includes(targetTag) || Boolean(targetEl?.isContentEditable);
      const primary = isPrimaryModifierPressed(e);

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 'k', 'KeyK')) {
        e.preventDefault();
        onOpenCommandPalette?.();
        return;
      }

      if (inTextInput) {
        return;
      }

      if (primary && e.shiftKey && !e.altKey && matchesShortcutKey(e, 'c', 'KeyC')) {
        e.preventDefault();
        onCommitProject?.();
        return;
      }

      if (primary && e.altKey && !e.shiftKey && matchesShortcutKey(e, 'z', 'KeyZ')) {
        e.preventDefault();
        onRollbackProject?.();
        return;
      }

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 'z', 'KeyZ')) {
        e.preventDefault();
        onUndo?.();
        return;
      }

      if (
        primary &&
        !e.altKey &&
        ((!e.shiftKey && matchesShortcutKey(e, 'y', 'KeyY')) ||
          (e.shiftKey && matchesShortcutKey(e, 'z', 'KeyZ')))
      ) {
        e.preventDefault();
        onRedo?.();
        return;
      }

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 'w', 'KeyW')) {
        e.preventDefault();
        onCloseActiveTab?.();
        return;
      }

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, '\\', 'Backslash')) {
        e.preventDefault();
        if (onToggleSplit3D) {
          onToggleSplit3D();
        } else {
          setLayoutPreset((prev) => (prev === 'split_3d' ? 'standard' : 'split_3d'));
        }
        return;
      }

      if (primary && e.shiftKey && !e.altKey && matchesShortcutKey(e, 'w', 'KeyW')) {
        e.preventDefault();
        setIsWorkbenchOpen(true);
        return;
      }

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 'b', 'KeyB')) {
        e.preventDefault();
        setIsDiffModalOpen(true);
        return;
      }

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 'f', 'KeyF')) {
        e.preventDefault();
        onRunScanner();
        return;
      }

      if (
        e.key === 'F1' ||
        (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, '/', 'Slash'))
      ) {
        e.preventDefault();
        setIsShortcutsOpen(true);
        return;
      }

      if (e.key === 'F9') {
        e.preventDefault();
        if (onToggleDatalog) {
          onToggleDatalog();
          return;
        }
        const telemetry = useTelemetryStore.getState();
        if (telemetry.isRecording) {
          void telemetry.stopRecording().catch((err: unknown) => {
            console.warn('Stop datalog failed:', err);
          });
        } else if (telemetry.connectionState.state === 'Connected') {
          void telemetry.startRecording().catch((err: unknown) => {
            console.warn('Start datalog failed:', err);
          });
        }
        return;
      }

      if (primary && e.shiftKey && !e.altKey && matchesShortcutKey(e, 'o', 'KeyO')) {
        e.preventDefault();
        if (onSmartImport) {
          onSmartImport();
        } else {
          binFileInputRef.current?.click();
        }
        return;
      }

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 'o', 'KeyO')) {
        e.preventDefault();
        binFileInputRef.current?.click();
        return;
      }

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 't', 'KeyT')) {
        e.preventDefault();
        onOpenRomTab?.();
        return;
      }

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 'd', 'KeyD')) {
        e.preventDefault();
        xdfFileInputRef.current?.click();
        return;
      }

      if (primary && e.shiftKey && !e.altKey && matchesShortcutKey(e, 's', 'KeyS')) {
        e.preventDefault();
        (onSaveAsRom ?? onSaveRom)();
        return;
      }

      if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 's', 'KeyS')) {
        e.preventDefault();
        onSaveRom();
        return;
      }
    };

    window.addEventListener('keydown', handleKeyNav);
    return () => window.removeEventListener('keydown', handleKeyNav);
  }, [
    binFileInputRef,
    xdfFileInputRef,
    setLayoutPreset,
    onToggleSplit3D,
    setIsWorkbenchOpen,
    setIsDiffModalOpen,
    setIsShortcutsOpen,
    onRunScanner,
    onSaveRom,
    onSaveAsRom,
    onOpenCommandPalette,
    onUndo,
    onRedo,
    onCommitProject,
    onRollbackProject,
    onCloseActiveTab,
    onOpenRomTab,
    onSmartImport,
    onToggleDatalog,
  ]);
}
