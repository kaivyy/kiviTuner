import React, { useEffect, useMemo, useRef } from 'react';
import { formatScalarWriteErrorMessage } from '../components/editor';
import type { MenuBarCallbacks } from '../components/layout';
import { resolveActiveRailItem } from '../components/workspace/activityRailModel';
import type { CommandPaletteAction } from '../components/workspace/CommandPalette';
import {
  resolveRightDockAnimState,
  type RightDockPanel,
} from '../components/workspace/rightDockModel';
import { buildAppMenuCallbacks, buildAppPaletteActions } from '../lib/appMenuCallbacks';
import {
  subscribeNativeFileSelectionEvents,
  subscribeNativeMenuEvents,
} from '../lib/nativeMenuBridge';
import type { MapStoreState } from '../stores/useMapStore';
import { useTelemetryStore, type TelemetryState } from '../stores/useTelemetryStore';
import type { UpdateStoreState } from '../stores/useUpdateStore';
import type { LayoutPreset } from '../App';
import { useGlobalShortcuts } from './useGlobalShortcuts';
import type { useAppDockLayout } from './useAppDockLayout';
import type { useAppDocumentActions } from './useAppDocumentActions';
import type { useAppModalState } from './useAppModalState';
import type { useAppRomSyncEffects } from './useAppRomSyncEffects';
import type { useAppWorkspaceNavigation } from './useAppWorkspaceNavigation';

export interface UseAppCommandAndMenuParams {
  hasRom: boolean;
  mapsCount: number;
  selectedMap: MapStoreState['maps'][number] | undefined;
  undoStatus: MapStoreState['undoStatus'];
  splitTabId: string | null;
  activeTabId: string | null;
  activeTabKind: string | null;
  theme: 'dark' | 'light';
  toggleTheme: () => void;
  smartImportFileInputRef: React.RefObject<HTMLInputElement | null>;
  binFileInputRef: React.RefObject<HTMLInputElement | null>;
  openDocFileInputRef: React.RefObject<HTMLInputElement | null>;
  xdfFileInputRef: React.RefObject<HTMLInputElement | null>;
  importDefInputRef: React.RefObject<HTMLInputElement | null>;
  undoEdit: MapStoreState['undoEdit'];
  redoEdit: MapStoreState['redoEdit'];
  commitProjectSnapshot: MapStoreState['commitProjectSnapshot'];
  verifyWorkspaceDefinitions: MapStoreState['verifyWorkspaceDefinitions'];
  unloadDefinitions: MapStoreState['unloadDefinitions'];
  closeActiveRom: MapStoreState['closeActiveRom'];
  clearRecentRoms: MapStoreState['clearRecentRoms'];
  verifyChecksum: MapStoreState['verifyChecksum'];
  fixChecksum: MapStoreState['fixChecksum'];
  closeSplit: () => void;
  setSplitRatio: (ratio: number) => void;
  checkForUpdates: UpdateStoreState['checkForUpdates'];
  selectEcuDriver: TelemetryState['selectDriver'];
  connectEcu: TelemetryState['connect'];
  disconnectEcu: TelemetryState['disconnect'];
  toggleTelemetryPanel: TelemetryState['togglePanel'];
  startRecording: TelemetryState['startRecording'];
  stopRecording: TelemetryState['stopRecording'];
  dock: ReturnType<typeof useAppDockLayout>;
  sync: ReturnType<typeof useAppRomSyncEffects>;
  modals: ReturnType<typeof useAppModalState>;
  nav: ReturnType<typeof useAppWorkspaceNavigation>;
  docActions: ReturnType<typeof useAppDocumentActions>;
}

export function useAppCommandAndMenu({
  hasRom,
  mapsCount,
  selectedMap,
  undoStatus,
  splitTabId,
  activeTabId,
  activeTabKind,
  theme,
  toggleTheme,
  smartImportFileInputRef,
  binFileInputRef,
  openDocFileInputRef,
  xdfFileInputRef,
  importDefInputRef,
  undoEdit,
  redoEdit,
  commitProjectSnapshot,
  verifyWorkspaceDefinitions,
  unloadDefinitions,
  closeActiveRom,
  clearRecentRoms,
  verifyChecksum,
  fixChecksum,
  closeSplit,
  setSplitRatio,
  checkForUpdates,
  selectEcuDriver,
  connectEcu,
  disconnectEcu,
  toggleTelemetryPanel,
  startRecording,
  stopRecording,
  dock,
  sync,
  modals,
  nav,
  docActions,
}: UseAppCommandAndMenuParams) {
  useGlobalShortcuts({
    binFileInputRef,
    xdfFileInputRef,
    setLayoutPreset: dock.setLayoutPreset as React.Dispatch<React.SetStateAction<LayoutPreset>>,
    onToggleSplit3D: () =>
      docActions.handleLayoutChange(dock.layoutPreset === 'split_3d' ? 'standard' : 'split_3d'),
    setIsWorkbenchOpen: (open) => {
      if (open) nav.handleOpenWorkbench();
      else modals.setIsWorkbenchOpen(false);
    },
    setIsDiffModalOpen: (open) => {
      if (open) nav.handleOpenDiff();
      else modals.setIsDiffModalOpen(false);
    },
    setIsShortcutsOpen: (open) => {
      if (open) nav.handleOpenShortcuts();
      else modals.setIsShortcutsOpen(false);
    },
    onRunScanner: docActions.handleRunScanner,
    onSaveRom: () => void docActions.handleSaveRom(false),
    onSaveAsRom: () => void docActions.handleSaveRom(true),
    onOpenCommandPalette: () =>
      modals.setIsCommandPaletteOpen((v) => {
        const next = !v;
        if (next) {
          dock.setFocusedRailItem('palette');
          nav.closeOverlayDrawersIfCompact();
        }
        return next;
      }),
    onUndo: () => {
      void undoEdit();
    },
    onRedo: () => {
      void redoEdit();
    },
    onCommitProject: () => {
      void commitProjectSnapshot('Checkpoint').then((c) =>
        sync.notify(
          c
            ? `Committed snapshot #${c.id} (${c.delta_count} byte deltas)`
            : 'Load a ROM to commit a snapshot'
        )
      );
    },
    onRollbackProject: () => {
      void docActions.handleRevertToOriginal(null).catch((err: unknown) => {
        console.error('Revert failed:', err);
        sync.notify(formatScalarWriteErrorMessage(err), 'warning');
      });
    },
    onCloseActiveTab: () => {
      if (activeTabId) nav.handleCloseWorkspaceTab(activeTabId);
    },
    onOpenRomTab: () => openDocFileInputRef.current?.click(),
    onSmartImport: () => smartImportFileInputRef.current?.click(),
    onToggleDatalog: () => {
      const telemetry = useTelemetryStore.getState();
      if (telemetry.isRecording) {
        void telemetry.stopRecording().catch((err: unknown) => {
          sync.notify(err instanceof Error ? err.message : String(err), 'warning');
        });
        return;
      }
      if (telemetry.connectionState.state !== 'Connected') {
        sync.notify(
          'Connect an ECU first before starting datalog recording (Acquisition & ECU).',
          'warning'
        );
        return;
      }
      void telemetry.startRecording().catch((err: unknown) => {
        sync.notify(err instanceof Error ? err.message : String(err), 'warning');
      });
    },
  });

  const paletteActions = useMemo<CommandPaletteAction[]>(
    () =>
      buildAppPaletteActions({
        hasRom,
        selectedMap,
        undoStatus,
        splitTabId,
        mapsCount,
        theme,
        smartImportFileInputRef,
        binFileInputRef,
        openDocFileInputRef,
        handleSaveRom: docActions.handleSaveRom,
        setMapPropsModal: modals.setMapPropsModal,
        handleRevertToOriginal: docActions.handleRevertToOriginal,
        undoEdit,
        redoEdit,
        handleOpenHexTab: nav.handleOpenHexTab,
        handleJumpToHex: docActions.handleJumpToHex,
        handleOpenWaveformTab: nav.handleOpenWaveformTab,
        handleOpenMemoryMapTab: nav.handleOpenMemoryMapTab,
        verifyWorkspaceDefinitions,
        notify: sync.notify,
        handleOpenWorkbench: nav.handleOpenWorkbench,
        handleToggleSplitView: docActions.handleToggleSplitView,
        handleRunScanner: docActions.handleRunScanner,
        setIsFlashPanelOpen: modals.setIsFlashPanelOpen,
        handleOpenDiff: nav.handleOpenDiff,
        fixChecksum,
        handleExportDef: docActions.handleExportDef,
        toggleTheme,
        setIsHowToUseOpen: modals.setIsHowToUseOpen,
        checkForUpdates,
      }),
    [
      hasRom,
      selectedMap,
      undoStatus,
      splitTabId,
      mapsCount,
      theme,
      smartImportFileInputRef,
      binFileInputRef,
      openDocFileInputRef,
      docActions.handleSaveRom,
      modals.setMapPropsModal,
      docActions.handleRevertToOriginal,
      undoEdit,
      redoEdit,
      nav.handleOpenHexTab,
      docActions.handleJumpToHex,
      nav.handleOpenWaveformTab,
      nav.handleOpenMemoryMapTab,
      verifyWorkspaceDefinitions,
      sync.notify,
      nav.handleOpenWorkbench,
      docActions.handleToggleSplitView,
      docActions.handleRunScanner,
      modals.setIsFlashPanelOpen,
      nav.handleOpenDiff,
      fixChecksum,
      docActions.handleExportDef,
      toggleTheme,
      modals.setIsHowToUseOpen,
      checkForUpdates,
    ]
  );

  const totalDeltaBytes = useMemo(
    () => sync.diffRegions.reduce((sum, r) => sum + r.changed_byte_count, 0),
    [sync.diffRegions]
  );

  const menuCallbacks: MenuBarCallbacks = buildAppMenuCallbacks({
    smartImportFileInputRef,
    binFileInputRef,
    openDocFileInputRef,
    xdfFileInputRef,
    importDefInputRef,
    selectedMap,
    diffRegions: sync.diffRegions,
    EXPLORER_DEFAULT_W: dock.EXPLORER_DEFAULT_W,
    RIGHT_DOCK_DEFAULT_W: dock.RIGHT_DOCK_DEFAULT_W,
    notify: sync.notify,
    handleOpenRecentRom: docActions.handleOpenRecentRom,
    clearRecentRoms,
    handleOpenDiff: nav.handleOpenDiff,
    handleOpenMultiRomCompare: () => {
      nav.closeOverlayDrawersIfCompact();
      modals.setIsMultiRomCompareOpen(true);
    },
    setDiffRegions: sync.setDiffRegions,
    handleSaveRom: docActions.handleSaveRom,
    handleExportCsv: docActions.handleExportCsv,
    handleExportReport: docActions.handleExportReport,
    closeActiveRom,
    unloadDefinitions,
    verifyWorkspaceDefinitions,
    handleOpenWorkbench: nav.handleOpenWorkbench,
    handleExportDef: docActions.handleExportDef,
    setMapPropsModal: modals.setMapPropsModal,
    undoEdit,
    redoEdit,
    commitProjectSnapshot,
    handleRevertToOriginal: docActions.handleRevertToOriginal,
    closeOverlayDrawersIfCompact: nav.closeOverlayDrawersIfCompact,
    setRightPanel: dock.setRightPanel,
    setFocusedRailItem: dock.setFocusedRailItem,
    runTableAction: docActions.runTableAction,
    handleLayoutChange: docActions.handleLayoutChange,
    handleDisplayModeChange: docActions.handleDisplayModeChange,
    handlePaletteChange: docActions.handlePaletteChange,
    handleToggleSplitView: docActions.handleToggleSplitView,
    setIsCommandPaletteOpen: modals.setIsCommandPaletteOpen,
    toggleTheme,
    closeSplit,
    setExplorerWidth: dock.setExplorerWidth,
    setRightDockWidth: dock.setRightDockWidth,
    setSplitRatio,
    handleExtractMap: docActions.handleExtractMap,
    handleRunScanner: docActions.handleRunScanner,
    setScannerSensitivity: sync.setScannerSensitivity,
    setDetectedCandidates: sync.setDetectedCandidates,
    handleQuickDiff: docActions.handleQuickDiff,
    handleExtractAllDiffTables: docActions.handleExtractAllDiffTables,
    verifyChecksum,
    fixChecksum,
    setIsHowToUseOpen: modals.setIsHowToUseOpen,
    handleOpenShortcuts: nav.handleOpenShortcuts,
    setDisplayMode: modals.setDisplayMode,
    setPalette: modals.setPalette,
    setCrosshairSync: modals.setCrosshairSync,
    checkForUpdates,
    setIsAboutOpen: modals.setIsAboutOpen,
    selectEcuDriver,
    connectEcu,
    disconnectEcu,
    toggleTelemetryPanel,
    handleOpenAutoTune: nav.handleOpenAutoTune,
    startRecording,
    stopRecording,
    handleExportLogCsv: docActions.handleExportLogCsv,
    setIsFlashPanelOpen: modals.setIsFlashPanelOpen,
    setFlashPanelTab: modals.setFlashPanelTab,
    setIsCatalogueOpen: modals.setIsCatalogueOpen,
  });

  const activeRailItem = resolveActiveRailItem({
    focusedItem: dock.focusedRailItem,
    showMapTree: dock.showMapTree,
    isScannerOpen: dock.isScannerDrawerOpen,
    showInspector: dock.showInspector,
    activeTabKind,
    isWorkbenchOpen: modals.isWorkbenchOpen,
    isFlashPanelOpen: modals.isFlashPanelOpen,
    isDiffModalOpen: modals.isDiffModalOpen,
    isCommandPaletteOpen: modals.isCommandPaletteOpen,
  });

  const menuCallbacksRef = useRef<MenuBarCallbacks>(menuCallbacks);
  menuCallbacksRef.current = menuCallbacks;
  const nativeFileHandlerRef = useRef(docActions.handleNativeFilesSelected);
  nativeFileHandlerRef.current = docActions.handleNativeFilesSelected;

  useEffect(() => subscribeNativeMenuEvents(() => menuCallbacksRef.current), []);
  useEffect(
    () =>
      subscribeNativeFileSelectionEvents((payload) => {
        void nativeFileHandlerRef.current(payload);
      }),
    []
  );

  const displayedRightPanel: RightDockPanel | null =
    dock.activeRightPanel ?? (dock.rightDockPresence.mounted ? dock.lastRightPanel : null);
  const rightDockAnimState = resolveRightDockAnimState(
    dock.rightDockPresence.state,
    dock.wasRightPanelSwapped
  );

  return {
    paletteActions,
    totalDeltaBytes,
    menuCallbacks,
    activeRailItem,
    displayedRightPanel,
    rightDockAnimState,
  };
}
