import { useEffect, type RefObject } from 'react';
import type { LayoutPreset } from '../App';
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
  onSmartImport,
  onToggleDatalog,
}: GlobalShortcutsOptions): void {
  useEffect(() => {
    const handleKeyNav = (e: KeyboardEvent) => {
      const targetTag = (e.target as HTMLElement)?.tagName;
      const inTextInput = ['INPUT', 'TEXTAREA'].includes(targetTag);

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        onOpenCommandPalette?.();
        return;
      }

      if (inTextInput) {
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'c') {
        e.preventDefault();
        onCommitProject?.();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.altKey && !e.shiftKey && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        onRollbackProject?.();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        onUndo?.();
        return;
      }

      if (
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        (e.key.toLowerCase() === 'y' || (e.shiftKey && e.key.toLowerCase() === 'z'))
      ) {
        e.preventDefault();
        onRedo?.();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === 'w') {
        e.preventDefault();
        onCloseActiveTab?.();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key === '\\') {
        e.preventDefault();
        if (onToggleSplit3D) {
          onToggleSplit3D();
        } else {
          setLayoutPreset((prev) => (prev === 'split_3d' ? 'standard' : 'split_3d'));
        }
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'w') {
        e.preventDefault();
        setIsWorkbenchOpen(true);
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        setIsDiffModalOpen(true);
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        onRunScanner();
        return;
      }

      if (e.key === 'F1') {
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

      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'o') {
        e.preventDefault();
        if (onSmartImport) {
          onSmartImport();
        } else {
          binFileInputRef.current?.click();
        }
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'o') {
        e.preventDefault();
        binFileInputRef.current?.click();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'd') {
        e.preventDefault();
        xdfFileInputRef.current?.click();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 's') {
        e.preventDefault();
        (onSaveAsRom ?? onSaveRom)();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === 's') {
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
    onSmartImport,
  ]);
}
