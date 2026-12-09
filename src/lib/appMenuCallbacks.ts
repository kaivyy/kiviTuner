import React from 'react';
import {
  formatScalarWriteErrorMessage,
  type CellDisplayMode,
  type HeatmapTableHandle,
  type SelectionRange,
  type TablePalette,
} from '../components/editor';
import type { MenuBarCallbacks } from '../components/layout';
import { openToolOrFloating } from '../components/layout/toolWindowRegistry';
import type { CommandPaletteAction } from '../components/workspace/CommandPalette';
import type { ActivityRailItemId } from '../components/workspace/activityRailModel';
import type { RightDockPanel } from '../components/workspace/rightDockModel';
import type { UndoStatus } from './bridge/windowBridge';
import type { DetectedMapCandidate, DiffRegion } from './tauriBridge';
import { buildCommandPaletteActions } from './workspaceActions';
import type { MapStoreState } from '../stores/useMapStore';
import type { TelemetryState } from '../stores/useTelemetryStore';
import type { UpdateStoreState } from '../stores/useUpdateStore';
import type { WorkspaceTabsState } from '../stores/useWorkspaceTabsStore';
import type { MapDef } from '../types/kivi';

export interface BuildAppPaletteActionsParams {
  hasRom: boolean;
  selectedMap: MapDef | undefined;
  undoStatus: UndoStatus;
  splitTabId: string | null;
  mapsCount: number;
  theme: 'dark' | 'light';
  smartImportFileInputRef: React.RefObject<HTMLInputElement | null>;
  binFileInputRef: React.RefObject<HTMLInputElement | null>;
  openDocFileInputRef: React.RefObject<HTMLInputElement | null>;
  handleSaveRom: (forcePicker?: boolean) => Promise<void>;
  setMapPropsModal: React.Dispatch<
    React.SetStateAction<{
      open: boolean;
      mode: 'create' | 'edit';
      map: MapDef | null;
      preset?: 'table' | 'axis' | 'scalar' | 'flag';
    }>
  >;
  handleRevertToOriginal: (selection?: SelectionRange | null) => Promise<void>;
  undoEdit: MapStoreState['undoEdit'];
  redoEdit: MapStoreState['redoEdit'];
  handleOpenHexTab: () => void;
  handleJumpToHex: (address: number) => void;
  handleOpenWaveformTab: () => void;
  handleOpenMemoryMapTab: () => void;
  verifyWorkspaceDefinitions: MapStoreState['verifyWorkspaceDefinitions'];
  notify: (message: string, tone?: 'info' | 'success' | 'warning') => void;
  handleOpenWorkbench: () => void;
  handleToggleSplitView: () => void;
  handleRunScanner: () => Promise<void>;
  setIsFlashPanelOpen: React.Dispatch<React.SetStateAction<boolean>>;
  handleOpenDiff: () => void;
  fixChecksum: MapStoreState['fixChecksum'];
  handleExportDef: (format: 'xdf' | 'json' | 'ini' | 'kp') => Promise<void>;
  toggleTheme: () => void;
  setIsHowToUseOpen: React.Dispatch<React.SetStateAction<boolean>>;
  checkForUpdates: UpdateStoreState['checkForUpdates'];
}

export function buildAppPaletteActions({
  hasRom,
  selectedMap,
  undoStatus,
  splitTabId,
  mapsCount,
  theme,
  smartImportFileInputRef,
  binFileInputRef,
  openDocFileInputRef,
  handleSaveRom,
  setMapPropsModal,
  handleRevertToOriginal,
  undoEdit,
  redoEdit,
  handleOpenHexTab,
  handleJumpToHex,
  handleOpenWaveformTab,
  handleOpenMemoryMapTab,
  verifyWorkspaceDefinitions,
  notify,
  handleOpenWorkbench,
  handleToggleSplitView,
  handleRunScanner,
  setIsFlashPanelOpen,
  handleOpenDiff,
  fixChecksum,
  handleExportDef,
  toggleTheme,
  setIsHowToUseOpen,
  checkForUpdates,
}: BuildAppPaletteActionsParams): CommandPaletteAction[] {
  return buildCommandPaletteActions({
        hasRom,
        selectedMap,
        undoStatus,
        splitTabId,
        mapsCount,
        theme,
        onSmartImport: () => smartImportFileInputRef.current?.click(),
        onOpenRom: () => binFileInputRef.current?.click(),
        onOpenRomTab: () => openDocFileInputRef.current?.click(),
        onSaveRom: (saveAs) => void handleSaveRom(saveAs),
        onCreateMap: () =>
          setMapPropsModal({ open: true, mode: 'create', map: null, preset: 'table' }),
        onRevertToOriginal: () => {
          void handleRevertToOriginal(null).catch((err: unknown) => {
            console.error('Revert failed:', err);
            notify(formatScalarWriteErrorMessage(err), 'warning');
          });
        },
        onUndo: () => void undoEdit(),
        onRedo: () => void redoEdit(),
        onOpenHex: handleOpenHexTab,
        onJumpHexMap: handleJumpToHex,
        onOpenWaveform: handleOpenWaveformTab,
        onOpenMemoryMap: handleOpenMemoryMapTab,
        onVerifyDefinitions: () => {
          void verifyWorkspaceDefinitions().then((v) => {
            if (v) notify(v.summary, v.match_level === 'verified' ? 'success' : 'warning');
          });
        },
        onPortDefinitions: handleOpenWorkbench,
        onToggleSplit: handleToggleSplitView,
        onRunScanner: () => void handleRunScanner(),
        onOpenWorkbench: handleOpenWorkbench,
        onOpenFlash: () => void openToolOrFloating('flash', () => setIsFlashPanelOpen(true)),
        onOpenDiff: handleOpenDiff,
        onFixChecksum: () => void fixChecksum(),
        onExportDef: (fmt) => void handleExportDef(fmt),
        onToggleTheme: () => toggleTheme(),
        onOpenHowToUse: () => void openToolOrFloating('guide', () => setIsHowToUseOpen(true)),
        onCheckForUpdates: () => void checkForUpdates(false),
  });
}

export interface BuildAppMenuCallbacksParams {
  smartImportFileInputRef: React.RefObject<HTMLInputElement | null>;
  binFileInputRef: React.RefObject<HTMLInputElement | null>;
  openDocFileInputRef: React.RefObject<HTMLInputElement | null>;
  xdfFileInputRef: React.RefObject<HTMLInputElement | null>;
  importDefInputRef: React.RefObject<HTMLInputElement | null>;
  selectedMap: MapDef | undefined;
  diffRegions: DiffRegion[];
  EXPLORER_DEFAULT_W: number;
  RIGHT_DOCK_DEFAULT_W: number;
  notify: (message: string, tone?: 'info' | 'success' | 'warning') => void;
  handleOpenRecentRom: (entryId: string) => Promise<void>;
  clearRecentRoms: MapStoreState['clearRecentRoms'];
  handleOpenDiff: () => void;
  handleOpenMultiRomCompare?: () => void;
  setDiffRegions: React.Dispatch<React.SetStateAction<DiffRegion[]>>;
  handleSaveRom: (forcePicker?: boolean) => Promise<void>;
  handleExportCsv: () => void;
  handleExportReport: () => void;
  closeActiveRom: MapStoreState['closeActiveRom'];
  unloadDefinitions: MapStoreState['unloadDefinitions'];
  verifyWorkspaceDefinitions: MapStoreState['verifyWorkspaceDefinitions'];
  handleOpenWorkbench: () => void;
  handleExportDef: (format: 'xdf' | 'json' | 'ini' | 'kp') => Promise<void>;
  setMapPropsModal: React.Dispatch<
    React.SetStateAction<{
      open: boolean;
      mode: 'create' | 'edit';
      map: MapDef | null;
      preset?: 'table' | 'axis' | 'scalar' | 'flag';
    }>
  >;
  undoEdit: MapStoreState['undoEdit'];
  redoEdit: MapStoreState['redoEdit'];
  commitProjectSnapshot: MapStoreState['commitProjectSnapshot'];
  handleRevertToOriginal: (selection?: SelectionRange | null) => Promise<void>;
  closeOverlayDrawersIfCompact: () => void;
  setRightPanel: (next: RightDockPanel | null) => void;
  setFocusedRailItem: React.Dispatch<React.SetStateAction<ActivityRailItemId | null>>;
  runTableAction: (fn: (handle: HeatmapTableHandle) => void) => void;
  handleLayoutChange: (layout: string) => void;
  handleDisplayModeChange: (mode: string) => void;
  handlePaletteChange: (pal: string) => void;
  handleToggleSplitView: () => void;
  setIsCommandPaletteOpen: React.Dispatch<React.SetStateAction<boolean>>;
  toggleTheme: () => void;
  closeSplit: WorkspaceTabsState['closeSplit'];
  setExplorerWidth: React.Dispatch<React.SetStateAction<number>>;
  setRightDockWidth: React.Dispatch<React.SetStateAction<number>>;
  setSplitRatio: WorkspaceTabsState['setSplitRatio'];
  handleExtractMap: () => void;
  handleRunScanner: () => Promise<void>;
  setScannerSensitivity: React.Dispatch<React.SetStateAction<'strict' | 'balanced' | 'aggressive'>>;
  setDetectedCandidates: React.Dispatch<React.SetStateAction<DetectedMapCandidate[]>>;
  handleQuickDiff: (target?: 'base' | 'stage1') => Promise<void>;
  handleExtractAllDiffTables: (regions: DiffRegion[]) => Promise<void>;
  verifyChecksum: MapStoreState['verifyChecksum'];
  fixChecksum: MapStoreState['fixChecksum'];
  setIsHowToUseOpen: React.Dispatch<React.SetStateAction<boolean>>;
  handleOpenShortcuts: () => void;
  setDisplayMode: React.Dispatch<React.SetStateAction<CellDisplayMode>>;
  setPalette: React.Dispatch<React.SetStateAction<TablePalette>>;
  setCrosshairSync: React.Dispatch<React.SetStateAction<boolean>>;
  checkForUpdates: UpdateStoreState['checkForUpdates'];
  setIsAboutOpen: React.Dispatch<React.SetStateAction<boolean>>;
  selectEcuDriver: TelemetryState['selectDriver'];
  connectEcu: TelemetryState['connect'];
  disconnectEcu: TelemetryState['disconnect'];
  toggleTelemetryPanel: TelemetryState['togglePanel'];
  handleOpenAutoTune: () => void;
  startRecording: TelemetryState['startRecording'];
  stopRecording: TelemetryState['stopRecording'];
  handleExportLogCsv: () => Promise<void>;
  setIsFlashPanelOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setFlashPanelTab?: React.Dispatch<React.SetStateAction<'flash' | 'diagnostics'>>;
  setIsCatalogueOpen: React.Dispatch<React.SetStateAction<boolean>>;
}

export function buildAppMenuCallbacks({
  smartImportFileInputRef,
  binFileInputRef,
  openDocFileInputRef,
  xdfFileInputRef,
  importDefInputRef,
  selectedMap,
  diffRegions,
  EXPLORER_DEFAULT_W,
  RIGHT_DOCK_DEFAULT_W,
  notify,
  handleOpenRecentRom,
  clearRecentRoms,
  handleOpenDiff,
  handleOpenMultiRomCompare,
  setDiffRegions,
  handleSaveRom,
  handleExportCsv,
  handleExportReport,
  closeActiveRom,
  unloadDefinitions,
  verifyWorkspaceDefinitions,
  handleOpenWorkbench,
  handleExportDef,
  setMapPropsModal,
  undoEdit,
  redoEdit,
  commitProjectSnapshot,
  handleRevertToOriginal,
  closeOverlayDrawersIfCompact,
  setRightPanel,
  setFocusedRailItem,
  runTableAction,
  handleLayoutChange,
  handleDisplayModeChange,
  handlePaletteChange,
  handleToggleSplitView,
  setIsCommandPaletteOpen,
  toggleTheme,
  closeSplit,
  setExplorerWidth,
  setRightDockWidth,
  setSplitRatio,
  handleExtractMap,
  handleRunScanner,
  setScannerSensitivity,
  setDetectedCandidates,
  handleQuickDiff,
  handleExtractAllDiffTables,
  verifyChecksum,
  fixChecksum,
  setIsHowToUseOpen,
  handleOpenShortcuts,
  setDisplayMode,
  setPalette,
  setCrosshairSync,
  checkForUpdates,
  setIsAboutOpen,
  selectEcuDriver,
  connectEcu,
  disconnectEcu,
  toggleTelemetryPanel,
  handleOpenAutoTune,
  startRecording,
  stopRecording,
  handleExportLogCsv,
  setIsFlashPanelOpen,
  setFlashPanelTab,
  setIsCatalogueOpen,
}: BuildAppMenuCallbacksParams): MenuBarCallbacks {
  return {
    onSmartImport: () => smartImportFileInputRef.current?.click(),
    onOpenRom: () => binFileInputRef.current?.click(),
    onOpenRomTab: () => openDocFileInputRef.current?.click(),
    onCompareRomTabs: () => (handleOpenMultiRomCompare ?? handleOpenDiff)(),
    onOpenRecent: (id) => void handleOpenRecentRom(id),
    onClearRecentRoms: () => {
      clearRecentRoms();
      notify('Cleared recent ROM list');
    },
    onReferenceSlot: (slot) => {
      if (slot === 2 && handleOpenMultiRomCompare) {
        handleOpenMultiRomCompare();
        return;
      }
      handleOpenDiff();
    },
    onClearReferences: () => {
      setDiffRegions([]);
      notify('Cleared diff comparison regions');
    },
    onSaveRom: () => void handleSaveRom(false),
    onSaveAsRom: () => void handleSaveRom(true),
    onExportCsv: handleExportCsv,
    onExportReport: handleExportReport,
    onCloseRom: () => void closeActiveRom(),
    onLoadXdf: () => xdfFileInputRef.current?.click(),
    onUnloadXdf: () => {
      void unloadDefinitions().then(() => {
        notify('Unloaded XDF definitions (loaded ROM and Blind/Custom maps kept intact).');
      });
    },
    onVerifyDefinitions: () => {
      void verifyWorkspaceDefinitions().then((v) => {
        if (v) notify(v.summary, v.match_level === 'verified' ? 'success' : 'warning');
        else notify('Load both a ROM and definitions to verify.', 'warning');
      });
    },
    onPortDefinitions: handleOpenWorkbench,
    onSaveKiviJson: () => void handleExportDef('json'),
    onExportDef: (fmt) => {
      void handleExportDef(fmt);
    },
    onImportDef: () => importDefInputRef.current?.click(),
    onCreateParameter: (preset) =>
      setMapPropsModal({ open: true, mode: 'create', map: null, preset }),
    onXdfHeader: () => {
      if (selectedMap) {
        setMapPropsModal({ open: true, mode: 'edit', map: selectedMap });
      } else {
        handleOpenWorkbench();
      }
    },
    onUndo: () => void undoEdit(),
    onRedo: () => void redoEdit(),
    onCommitProject: () => {
      void commitProjectSnapshot('Checkpoint').then((c) =>
        notify(c ? `Committed snapshot #${c.id} (${c.delta_count} byte deltas)` : 'Load a ROM to commit a snapshot')
      );
    },
    onRollbackProject: () => {
      void handleRevertToOriginal(null).catch((err: unknown) => {
        console.error('Revert failed:', err);
        notify(formatScalarWriteErrorMessage(err), 'warning');
      });
    },
    onViewLedger: () => {
      closeOverlayDrawersIfCompact();
      setRightPanel('inspector');
      setFocusedRailItem('inspector');
    },
    onCopy: () => runTableAction((h) => h.copySelection()),
    onPaste: () => runTableAction((h) => h.pasteSelection()),
    onPasteSpecial: (mode) => runTableAction((h) => h.pasteSpecial(mode)),
    onSelectAll: () => runTableAction((h) => h.selectAll()),
    onInvertSelection: () => runTableAction((h) => h.invertSelection()),
    onClearSelection: () => runTableAction((h) => h.clearSelection()),
    onCellMath: (op) => runTableAction((h) => h.openMathDialog(op)),
    onSmooth3x3: () => runTableAction((h) => h.applySmooth3x3()),
    onInterpolate: (mode) => runTableAction((h) => h.applyInterpolate(mode)),
    onLayoutChange: handleLayoutChange,
    onDisplayModeChange: handleDisplayModeChange,
    onPaletteChange: handlePaletteChange,
    onToggleSplitView: handleToggleSplitView,
    onOpenCommandPalette: () => {
      closeOverlayDrawersIfCompact();
      setFocusedRailItem('palette');
      setIsCommandPaletteOpen(true);
    },
    onToggleTheme: () => toggleTheme(),
    onResetLayout: () => {
      handleLayoutChange('standard');
      closeSplit();
      setExplorerWidth(EXPLORER_DEFAULT_W);
      setRightDockWidth(RIGHT_DOCK_DEFAULT_W);
      setSplitRatio(0.52);
    },
    onExtractWaveformMap: handleExtractMap,
    onRunScanner: handleRunScanner,
    onScannerSensitivityChange: (s) => setScannerSensitivity(s),
    onClearScanner: () => setDetectedCandidates([]),
    onOpenDiffModal: handleOpenDiff,
    onQuickDiff: (target) => {
      void handleQuickDiff(target);
    },
    onExtractDiffs: () =>
      handleExtractAllDiffTables(diffRegions.filter((d) => d.classification.type === 'Table2D')),
    onVerifyChecksum: () => verifyChecksum(),
    onFixChecksum: () => fixChecksum(),
    onOpenHowToUse: () => void openToolOrFloating('guide', () => setIsHowToUseOpen(true)),
    onOpenShortcuts: handleOpenShortcuts,
    onResetSettings: () => {
      handleLayoutChange('standard');
      setDisplayMode('engineering');
      setPalette('classic');
      setScannerSensitivity('balanced');
      setCrosshairSync(true);
      closeSplit();
      setExplorerWidth(EXPLORER_DEFAULT_W);
      setRightDockWidth(RIGHT_DOCK_DEFAULT_W);
      setSplitRatio(0.52);
      clearRecentRoms();
      notify('Reset workspace view and settings');
    },
    onCheckForUpdates: () => void checkForUpdates(false),
    onAbout: () => void openToolOrFloating('about', () => setIsAboutOpen(true)),
    onDriverChange: (driver) => selectEcuDriver(driver),
    onConnectEcu: () =>
      void connectEcu().catch((err) => notify(err instanceof Error ? err.message : String(err), 'warning')),
    onDisconnectEcu: () =>
      void disconnectEcu().catch((err) => notify(err instanceof Error ? err.message : String(err), 'warning')),
    onToggleTelemetry: () => void openToolOrFloating('telemetry', () => toggleTelemetryPanel()),
    onToggleCrosshairSync: () => {
      setCrosshairSync((v) => {
        notify(!v ? 'Synchronized crosshair enabled' : 'Synchronized crosshair paused');
        return !v;
      });
    },
    onAfrAutoTune: handleOpenAutoTune,
    onStartLogging: () => startRecording(),
    onStopLogging: () => stopRecording(),
    onExportLogCsv: handleExportLogCsv,
    onReadEcuId: () => {
      setFocusedRailItem('flash');
      closeOverlayDrawersIfCompact();
      setFlashPanelTab?.('diagnostics');
      void openToolOrFloating('flash', () => setIsFlashPanelOpen(true));
    },
    onReadFlash: () => {
      setFocusedRailItem('flash');
      closeOverlayDrawersIfCompact();
      setFlashPanelTab?.('flash');
      void openToolOrFloating('flash', () => setIsFlashPanelOpen(true));
    },
    onWriteFlash: () => {
      setFocusedRailItem('flash');
      closeOverlayDrawersIfCompact();
      setFlashPanelTab?.('flash');
      void openToolOrFloating('flash', () => setIsFlashPanelOpen(true));
    },
    onOpenCatalogue: () => void openToolOrFloating('catalogue', () => setIsCatalogueOpen(true)),
    onOpenWorkbench: handleOpenWorkbench,
  };
}
