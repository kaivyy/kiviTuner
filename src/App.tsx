import React, { Suspense, lazy, useState, useEffect, useCallback, useMemo, useRef } from 'react';
import { useMapStore } from './stores/useMapStore';
import { useTelemetryStore } from './stores/useTelemetryStore';
import { useCorrelationStore } from './stores/useCorrelationStore';
import { useThemeStore, applyThemeToDocument } from './stores/useThemeStore';
import { useWorkspaceTabsStore } from './stores/useWorkspaceTabsStore';
import { useUpdateStore } from './stores/useUpdateStore';
import {
  groupMapsByCategory,
  filterMapTree,
  countMaps,
  type SelectionRange,
  type CellDisplayMode,
  type TablePalette,
  type HeatmapTableHandle,
} from './components/editor';
import { KiviMenuBar, type MenuBarCallbacks } from './components/layout';
import { openToolOrFloating } from './components/layout/toolWindowRegistry';
import { clampDockedPanelWidths } from './components/layout/resizeModel';
import { resolveEffectiveMapAxes } from './lib/matrixRom';
import {
  type DiffRegion,
  type DetectedMapCandidate,
  type ScanProgressEvent,
  type DiscoveredWindowMap,
} from './lib/tauriBridge';
import type { MapDef, SignatureMatchResult } from './types/kivi';
import type { SmartImportFileInput } from './lib/smartImport';
import type { DetailedContentVerdict } from './lib/pairVerifyLocal';
import { useGlobalShortcuts } from './hooks/useGlobalShortcuts';
import { useAnimatedPresence } from './hooks/useAnimatedPresence';
import { useAppWorkspaceNavigation } from './hooks/useAppWorkspaceNavigation';
import { useAppDocumentActions } from './hooks/useAppDocumentActions';
import { buildAppMenuCallbacks, buildAppPaletteActions } from './lib/appMenuCallbacks';
import { subscribeNativeMenuEvents } from './lib/nativeMenuBridge';
import {
  resolveActiveRailItem,
  type ActivityRailItemId,
} from './components/workspace/activityRailModel';
import {
  resolveRightDockAnimState,
  type RightDockPanel,
} from './components/workspace/rightDockModel';
import { WorkspaceViewport } from './components/workspace/WorkspaceViewport';
import { StatusBar } from './components/workspace/StatusBar';
import { WorkspaceTabBar } from './components/workspace/WorkspaceTabBar';
import { MobileBottomNav } from './components/workspace/ActivityRail';
import { CommandPalette, type CommandPaletteAction } from './components/workspace/CommandPalette';
import { AppLeftDrawers, AppRightDrawers } from './components/workspace/AppWorkspaceDrawers';
import {
  AppDetachedWindows,
  AppHiddenInputs,
  AppStatusBanners,
} from './components/workspace/AppWorkspaceOverlays';
import { AppSecondaryModals } from './components/workspace/AppSecondaryModals';

const EngineeringToolkit = lazy(() =>
  import('./components/toolkit/EngineeringToolkit').then((m) => ({
    default: m.EngineeringToolkit,
  }))
);

export type LayoutPreset =
  | 'standard'
  | 'split_3d'
  | 'split_waveform'
  | 'full_waveform'
  | 'full_3d'
  | 'memory_map';

export const App: React.FC = () => {
  const {
    maps,
    selectedMapId,
    romLoaded,
    romSize,
    hashes,
    romData,
    romRevision,
    undoStatus,
    romDocuments,
    activeDocId,
    activeMatrix,
    baseMatrix,
    rawMatrix,
    isDesktop,
    checksumStatus,
    checksumAlgorithmName,
    checksumNotice,
    checksumCoverage,
    flasherMayBeRequired,
    xdfChecksums,
    recentRoms,
    selectMap,
    addMaps,
    updateMapDef,
    deleteMapDef,
    clearMapsBySource,
    setActiveMatrix,
    loadRomBuffer,
    loadXdfString,
    extractMatrix,
    updateMatrix,
    patchActiveMapCells,
    patchActiveMapRawCells,
    patchMapAxis,
    patchRomBytes,
    revertMapToOriginal,
    undoEdit,
    redoEdit,
    openRomDocument,
    openRomDocumentFile,
    switchRomDocument,
    closeRomDocument,
    closeActiveRom,
    refreshRomSession,
    commitProjectSnapshot,
    exportKiviProject,
    importKiviProject,
    clearRecentRoms,
    verifyChecksum,
    fixChecksum,
    exportRom,
    importSmartFiles,
    verifyWorkspaceDefinitions,
    refreshSafetyOverview,
  } = useMapStore();

  const theme = useThemeStore((s) => s.theme);
  const toggleTheme = useThemeStore((s) => s.toggleTheme);

  useEffect(() => {
    applyThemeToDocument(theme);
  }, [theme]);

  const {
    tabs,
    detachedTabs,
    activeTabId,
    splitTabId,
    splitRatio,
    openTab,
    activateTab,
    closeTab,
    togglePinTab,
    setTabKind,
    detachTab,
    dockTab,
    closeDetachedTab,
    setDetachedTabKind,
    openInSplit,
    closeSplit,
    toggleSplitView,
    setSplitRatio,
    syncMapTab,
  } = useWorkspaceTabsStore();

  const updateStatus = useUpdateStore((s) => s.status);
  const isUpdateModalOpen = useUpdateStore((s) => s.isModalOpen);
  const updateInfo = useUpdateStore((s) => s.info);
  const updateBannerDismissed = useUpdateStore((s) => s.bannerDismissed);
  const checkForUpdates = useUpdateStore((s) => s.checkForUpdates);
  const openUpdateModal = useUpdateStore((s) => s.openModal);
  const dismissUpdateBanner = useUpdateStore((s) => s.dismissBanner);
  const downloadAndInstallUpdate = useUpdateStore((s) => s.downloadAndInstall);
  const restartToApplyUpdate = useUpdateStore((s) => s.restartToApply);

  const isEcuConnected = useTelemetryStore((s) => s.connectionState.state === 'Connected');
  const ecuDriverId = useTelemetryStore((s) => s.selectedDriverId);
  const isTelemetryPanelOpen = useTelemetryStore((s) => s.isPanelOpen);
  const isRecording = useTelemetryStore((s) => s.isRecording);
  const connectEcu = useTelemetryStore((s) => s.connect);
  const disconnectEcu = useTelemetryStore((s) => s.disconnect);
  const selectEcuDriver = useTelemetryStore((s) => s.selectDriver);
  const toggleTelemetryPanel = useTelemetryStore((s) => s.togglePanel);
  const startRecording = useTelemetryStore((s) => s.startRecording);
  const stopRecording = useTelemetryStore((s) => s.stopRecording);
  const exportDatalogCsv = useTelemetryStore((s) => s.exportDatalogCsv);

  const hasRom = romLoaded || Boolean(romData && romData.length > 0);
  const selectedMap = maps.find((m) => m.id === selectedMapId);
  const activeTab = tabs.find((t) => t.id === activeTabId);
  const splitTab = tabs.find((t) => t.id === splitTabId);

  const binFileInputRef = useRef<HTMLInputElement>(null);
  const openDocFileInputRef = useRef<HTMLInputElement>(null);
  const xdfFileInputRef = useRef<HTMLInputElement>(null);
  const importDefInputRef = useRef<HTMLInputElement>(null);
  const kiviProjFileInputRef = useRef<HTMLInputElement>(null);
  const smartImportFileInputRef = useRef<HTMLInputElement>(null);
  const scannerOpSeqRef = useRef<number>(0);
  const smartImportSeqRef = useRef<number>(0);
  const heatmapActionRef = useRef<HeatmapTableHandle | null>(null);
  const noticeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const workspaceRowRef = useRef<HTMLDivElement | null>(null);
  const explorerOriginXRef = useRef<number>(44);
  const rightDockOriginXRef = useRef<number>(1440);
  const explorerCollapseRef = useRef<boolean>(false);
  const rightDockCollapseRef = useRef<boolean>(false);
  const remoteRomSyncRef = useRef<number | null>(null);

  const EXPLORER_DEFAULT_W = 264;
  const EXPLORER_MIN_W = 180;
  const EXPLORER_MAX_W = 440;
  const EXPLORER_COLLAPSE_THRESHOLD = 140;

  const RIGHT_DOCK_DEFAULT_W = 280;
  const RIGHT_DOCK_MIN_W = 220;
  const RIGHT_DOCK_MAX_W = 480;
  const RIGHT_DOCK_COLLAPSE_THRESHOLD = 160;

  const [explorerWidth, setExplorerWidth] = useState<number>(EXPLORER_DEFAULT_W);
  const [isResizingExplorer, setIsResizingExplorer] = useState<boolean>(false);
  const [explorerCollapsePreview, setExplorerCollapsePreview] = useState<boolean>(false);

  const [rightDockWidth, setRightDockWidth] = useState<number>(RIGHT_DOCK_DEFAULT_W);
  const [isResizingRightDock, setIsResizingRightDock] = useState<boolean>(false);
  const [rightDockCollapsePreview, setRightDockCollapsePreview] = useState<boolean>(false);

  const [layoutPreset, setLayoutPreset] = useState<LayoutPreset>('standard');
  const [showMapTree, setShowMapTree] = useState<boolean>(() =>
    typeof window !== 'undefined' ? window.innerWidth >= 1024 : true
  );
  const [activeRightPanel, setActiveRightPanel] = useState<RightDockPanel | null>(() =>
    typeof window !== 'undefined' && window.innerWidth >= 1400 ? 'inspector' : null
  );
  const [lastRightPanel, setLastRightPanel] = useState<RightDockPanel>('inspector');
  const [wasRightPanelSwapped, setWasRightPanelSwapped] = useState<boolean>(false);
  const activeRightPanelRef = useRef<RightDockPanel | null>(activeRightPanel);
  activeRightPanelRef.current = activeRightPanel;

  const setRightPanel = useCallback((next: RightDockPanel | null) => {
    const prev = activeRightPanelRef.current;
    if (prev === next) return;
    activeRightPanelRef.current = next;
    if (next !== null) {
      setLastRightPanel(next);
      setWasRightPanelSwapped(prev !== null && prev !== next);
    } else {
      setWasRightPanelSwapped(false);
    }
    setActiveRightPanel(next);
  }, []);

  const showInspector = activeRightPanel === 'inspector';
  const isScannerDrawerOpen = activeRightPanel === 'scanner';
  const [focusedRailItem, setFocusedRailItem] = useState<ActivityRailItemId | null>(null);

  const [viewportWidth, setViewportWidth] = useState<number>(() =>
    typeof window !== 'undefined' ? window.innerWidth : 1440
  );
  const [isViewportResizing, setIsViewportResizing] = useState<boolean>(false);
  const viewportResizeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    if (typeof window === 'undefined') return;
    let wasWide = window.innerWidth >= 1024;
    const onResize = () => {
      const nextW = window.innerWidth;
      setViewportWidth(nextW);
      setIsViewportResizing(true);
      if (viewportResizeTimerRef.current) clearTimeout(viewportResizeTimerRef.current);
      viewportResizeTimerRef.current = setTimeout(() => setIsViewportResizing(false), 180);

      const isWide = nextW >= 1024;
      if (wasWide && !isWide) {
        setShowMapTree(false);
        setRightPanel(null);
      } else if (!wasWide && isWide) {
        setShowMapTree(true);
      }
      wasWide = isWide;
    };
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
      if (viewportResizeTimerRef.current) clearTimeout(viewportResizeTimerRef.current);
    };
  }, [setRightPanel]);
  const [tableSelection, setTableSelection] = useState<SelectionRange | null>(null);
  const [displayMode, setDisplayMode] = useState<CellDisplayMode>('engineering');
  const [palette, setPalette] = useState<TablePalette>('classic');
  const [crosshairSync, setCrosshairSync] = useState<boolean>(true);

  const [isShortcutsOpen, setIsShortcutsOpen] = useState<boolean>(false);
  const [isHowToUseOpen, setIsHowToUseOpen] = useState<boolean>(false);
  const [isDiffModalOpen, setIsDiffModalOpen] = useState<boolean>(false);
  const [isMultiRomCompareOpen, setIsMultiRomCompareOpen] = useState<boolean>(false);
  const [isToolkitOpen, setIsToolkitOpen] = useState<boolean>(false);
  const [isFlashPanelOpen, setIsFlashPanelOpen] = useState<boolean>(false);
  const [isCatalogueOpen, setIsCatalogueOpen] = useState<boolean>(false);
  const [isWorkbenchOpen, setIsWorkbenchOpen] = useState<boolean>(false);
  const [isAboutOpen, setIsAboutOpen] = useState<boolean>(false);
  const [isCommandPaletteOpen, setIsCommandPaletteOpen] = useState<boolean>(false);
  const [mapFilter, setMapFilter] = useState<string>('');
  const [isAutoTuneReviewOpen, setIsAutoTuneReviewOpen] = useState<boolean>(false);
  const [mapPropsModal, setMapPropsModal] = useState<{
    open: boolean;
    mode: 'create' | 'edit';
    map: MapDef | null;
    preset?: 'table' | 'axis' | 'scalar' | 'flag';
  }>({ open: false, mode: 'create', map: null });
  const [hexJumpAddress, setHexJumpAddress] = useState<number | null>(null);
  const [appNotice, setAppNotice] = useState<{
    message: string;
    tone: 'info' | 'success' | 'warning';
  } | null>(null);
  const [pendingExportSave, setPendingExportSave] = useState<{ forcePicker: boolean } | null>(null);
  const [exportBusyAction, setExportBusyAction] = useState<'verify' | 'fix' | null>(null);
  const [exportGuardError, setExportGuardError] = useState<string | null>(null);
  const [pendingSmartConfirm, setPendingSmartConfirm] = useState<{
    inputs: SmartImportFileInput[];
    fileName: string | null;
    verdict: DetailedContentVerdict | null;
    signatureMatch?: SignatureMatchResult | null;
    passwordRequiredFileName?: string | null;
  } | null>(null);
  const [smartConfirmBusy, setSmartConfirmBusy] = useState<boolean>(false);
  const [isWindowDragActive, setIsWindowDragActive] = useState<boolean>(false);

  const notify = useCallback(
    (message: string, tone: 'info' | 'success' | 'warning' = 'info') => {
      if (noticeTimerRef.current) clearTimeout(noticeTimerRef.current);
      setAppNotice({ message, tone });
      noticeTimerRef.current = setTimeout(() => setAppNotice(null), 3800);
    },
    []
  );

  useEffect(() => {
    return () => {
      if (noticeTimerRef.current) clearTimeout(noticeTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (!isDesktop || !hasRom) return;
    const onFocus = () => {
      void refreshRomSession();
    };
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [isDesktop, hasRom, refreshRomSession]);

  useEffect(() => {
    if (!isDesktop) return;
    const timer = setTimeout(() => {
      void checkForUpdates(true);
    }, 3500);
    return () => clearTimeout(timer);
  }, [isDesktop, checkForUpdates]);

  const groupedMaps = useMemo(() => groupMapsByCategory(maps), [maps]);
  const mapTree = useMemo(() => filterMapTree(groupedMaps, mapFilter), [groupedMaps, mapFilter]);
  const totalMaps = useMemo(() => countMaps(groupedMaps), [groupedMaps]);

  const presenceExitMs = isViewportResizing ? 0 : 120;
  const mapTreePresence = useAnimatedPresence(showMapTree, presenceExitMs);
  const rightDockPresence = useAnimatedPresence(activeRightPanel !== null, presenceExitMs);
  const drawerBackdropPresence = useAnimatedPresence(
    showMapTree || activeRightPanel !== null,
    presenceExitMs
  );

  const clampedPanels = useMemo(
    () =>
      clampDockedPanelWidths({
        viewportWidth,
        railWidth: 44,
        minMainWidth: 360,
        explorerOpen: showMapTree && mapTreePresence.mounted,
        explorerWidth,
        explorerMin: EXPLORER_MIN_W,
        explorerMax: EXPLORER_MAX_W,
        explorerResizing: isResizingExplorer,
        rightOpen: activeRightPanel !== null && rightDockPresence.mounted,
        rightWidth: rightDockWidth,
        rightMin: RIGHT_DOCK_MIN_W,
        rightMax: RIGHT_DOCK_MAX_W,
        rightResizing: isResizingRightDock,
      }),
    [
      viewportWidth,
      showMapTree,
      mapTreePresence.mounted,
      explorerWidth,
      EXPLORER_MIN_W,
      EXPLORER_MAX_W,
      isResizingExplorer,
      activeRightPanel,
      rightDockPresence.mounted,
      rightDockWidth,
      RIGHT_DOCK_MIN_W,
      RIGHT_DOCK_MAX_W,
      isResizingRightDock,
    ]
  );

  useEffect(() => {
    if (!mapTreePresence.mounted || (showMapTree && !isResizingExplorer)) {
      setExplorerCollapsePreview(false);
      setExplorerWidth((w) => (w < EXPLORER_MIN_W ? EXPLORER_DEFAULT_W : w));
    }
  }, [mapTreePresence.mounted, showMapTree, isResizingExplorer]);

  useEffect(() => {
    if (!rightDockPresence.mounted || (activeRightPanel !== null && !isResizingRightDock)) {
      setRightDockCollapsePreview(false);
      setRightDockWidth((w) => (w < RIGHT_DOCK_MIN_W ? RIGHT_DOCK_DEFAULT_W : w));
    }
  }, [rightDockPresence.mounted, activeRightPanel, isResizingRightDock]);
  const [isScanning, setIsScanning] = useState<boolean>(false);
  const [scanProgress, setScanProgress] = useState<ScanProgressEvent | null>(null);
  const [scannerSensitivity, setScannerSensitivity] = useState<
    'strict' | 'balanced' | 'aggressive'
  >('balanced');
  const [detectedCandidates, setDetectedCandidates] = useState<DetectedMapCandidate[]>([]);
  const hexMarks = useMemo(
    () =>
      detectedCandidates.map((c) => ({
        name: c.name_hint,
        start: c.start_addr,
        end: c.end_addr + 1,
      })),
    [detectedCandidates]
  );
  const [windowCandidates, setWindowCandidates] = useState<DiscoveredWindowMap[]>([]);
  const [isWindowScanning, setIsWindowScanning] = useState<boolean>(false);
  const [windowScanError, setWindowScanError] = useState<string | null>(null);

  const [diffRegions, setDiffRegions] = useState<DiffRegion[]>([]);
  const [waveformPitch, setWaveformPitch] = useState<number>(16);
  const [waveformIs16Bit, setWaveformIs16Bit] = useState<boolean>(false);
  const [waveformIsBigEndian, setWaveformIsBigEndian] = useState<boolean>(false);
  const [selectedRange, setSelectedRange] = useState<{ start: number; end: number } | null>(null);
  const [romFileName, setRomFileName] = useState<string | undefined>(undefined);

  const activeDocSummary = useMemo(
    () => romDocuments.find((d) => d.id === activeDocId || d.is_active),
    [romDocuments, activeDocId]
  );
  const activeDocLabel =
    activeDocSummary?.label ?? romFileName ?? (hasRom ? 'loaded.bin' : undefined);

  // Reset per-document transient views when active document switches or closes.
  useEffect(() => {
    setDiffRegions([]);
    setDetectedCandidates([]);
    setWindowCandidates([]);
    setWindowScanError(null);
    setSelectedRange(null);
    setTableSelection(null);
    setHexJumpAddress(null);
  }, [activeDocId]);

  useEffect(() => {
    if (selectedMap) {
      setWaveformPitch(selectedMap.cols);
      setWaveformIs16Bit(selectedMap.dtype === 'u16' || selectedMap.dtype === 'i16');
      setWaveformIsBigEndian(selectedMap.endian === 'big');
    }
  }, [selectedMap]);

  const currentMapIdRef = useRef<string | null>(null);
  const currentRevRef = useRef<number>(romRevision);
  useEffect(() => {
    if (selectedMap && hasRom) {
      if (
        currentMapIdRef.current !== selectedMap.id ||
        currentRevRef.current !== romRevision ||
        !activeMatrix
      ) {
        currentMapIdRef.current = selectedMap.id;
        currentRevRef.current = romRevision;
        void extractMatrix(selectedMap);
      }
    } else {
      currentMapIdRef.current = null;
      setActiveMatrix(null);
    }
  }, [selectedMap, hasRom, romRevision, activeMatrix, extractMatrix, setActiveMatrix]);

  const telemetrySource = useTelemetryStore((s) => s.telemetrySource);
  const sourceEpoch = useTelemetryStore((s) => s.sourceEpoch);
  const latestFrame = useTelemetryStore((s) => s.latestFrame);
  const ecuConnectionState = useTelemetryStore((s) => s.connectionState);

  useEffect(() => {
    useCorrelationStore.getState().setSourceEpoch(sourceEpoch);
  }, [sourceEpoch]);
  useEffect(() => {
    if (selectedMap) useCorrelationStore.getState().setTargetTable(selectedMap.id, selectedMap);
    else useCorrelationStore.getState().setTargetTable(null, null);
  }, [selectedMap]);
  useEffect(() => {
    if (latestFrame && crosshairSync) {
      useCorrelationStore.getState().correlateFrame(latestFrame).catch(() => {});
    }
  }, [latestFrame, crosshairSync]);
  useEffect(() => {
    useCorrelationStore.getState().invalidateOnSourceChange(telemetrySource);
  }, [telemetrySource]);
  useEffect(() => {
    if (ecuConnectionState.state !== 'Connected') {
      useCorrelationStore.getState().invalidateOnDisconnect();
    }
  }, [ecuConnectionState.state]);


  const handleSelectRange = (start: number, end: number) => setSelectedRange({ start, end });

  const handleJumpToWaveform = useCallback(
    (startAddr: number, endAddr: number) => {
      setSelectedRange({ start: startAddr, end: endAddr });
      setLayoutPreset('full_waveform');
      void refreshSafetyOverview();
      openTab({ id: 'tool:waveform', kind: 'waveform', title: '2D Waveform' });
      setFocusedRailItem('waveform');
      if (typeof window !== 'undefined' && window.innerWidth < 1024) {
        setShowMapTree(false);
        setRightPanel(null);
      }
    },
    [openTab, refreshSafetyOverview, setRightPanel]
  );

  const nav = useAppWorkspaceNavigation({
    isDesktop,
    maps,
    selectedMapId,
    romRevision,
    activeDocId,
    diffRegions,
    detachedTabs,
    tabs,
    layoutPreset,
    activeRightPanelRef,
    remoteRomSyncRef,
    setRightPanel,
    setShowMapTree,
    setFocusedRailItem,
    setLayoutPreset,
    setIsWorkbenchOpen,
    setIsDiffModalOpen,
    setIsShortcutsOpen,
    setIsAutoTuneReviewOpen,
    setDiffRegions,
    selectMap,
    addMaps,
    updateMapDef,
    refreshRomSession,
    refreshSafetyOverview,
    openTab,
    activateTab,
    closeTab,
    detachTab,
    openInSplit,
    syncMapTab,
    handleJumpToWaveform,
  });

  const {
    closeOverlayDrawersIfCompact,
    handleCloseRightPanel,
    handleToggleMapTree,
    handleToggleScanner,
    handleToggleInspector,
    handleSelectMap,
    handleOpenMapInSplit,
    handleActivateWorkspaceTab,
    handleCloseWorkspaceTab,
    handleDetachWorkspaceTab,
    handleOpenWorkbench,
    handleOpenDiff,
    handleOpenShortcuts,
    handleOpenAutoTune,
    handleOpenHexTab,
    handleOpenWaveformTab,
    handleOpenMemoryMapTab,
  } = nav;

  const { xLabels, yLabels, xAxisName, yAxisName } = useMemo(
    () => resolveEffectiveMapAxes(selectedMap),
    [selectedMap]
  );

  const interpolationAxes = useMemo(() => {
    if (!selectedMap) return { x: null, y: null };
    return { x: selectedMap.x_axis?.values ?? null, y: selectedMap.y_axis?.values ?? null };
  }, [selectedMap]);

  const docActions = useAppDocumentActions({
    isDesktop,
    hasRom,
    romSize,
    romData,
    romRevision,
    activeDocId,
    activeDocLabel,
    romFileName,
    romDocuments,
    recentRoms,
    hashes,
    undoStatus,
    checksumStatus,
    checksumAlgorithmName,
    checksumNotice,
    checksumCoverage,
    flasherMayBeRequired,
    xdfChecksums,
    maps,
    selectedMap,
    activeMatrix,
    baseMatrix,
    activeTab,
    tabs,
    selectedRange,
    waveformPitch,
    waveformIs16Bit,
    waveformIsBigEndian,
    scannerSensitivity,
    smartImportSeqRef,
    scannerOpSeqRef,
    binFileInputRef,
    heatmapActionRef,
    notify,
    setPendingSmartConfirm,
    setIsWindowDragActive,
    setRomFileName,
    setLayoutPreset,
    setExportGuardError,
    setPendingExportSave,
    setHexJumpAddress,
    setMapPropsModal,
    setIsScanning,
    setScanProgress,
    setDetectedCandidates,
    setIsWindowScanning,
    setWindowScanError,
    setWindowCandidates,
    setFocusedRailItem,
    setRightPanel,
    setDisplayMode,
    setPalette,
    closeOverlayDrawersIfCompact,
    handleOpenWaveformTab,
    handleOpenMemoryMapTab,
    handleOpenDiff,
    openTab,
    activateTab,
    closeTab,
    setTabKind,
    syncMapTab,
    toggleSplitView,
    selectMap,
    addMaps,
    importSmartFiles,
    loadRomBuffer,
    openRomDocument,
    openRomDocumentFile,
    switchRomDocument,
    loadXdfString,
    exportKiviProject,
    importKiviProject,
    exportRom,
    setActiveMatrix,
    updateMatrix,
    patchActiveMapCells,
    patchActiveMapRawCells,
    patchMapAxis,
    revertMapToOriginal,
    exportDatalogCsv,
  });

  const {
    handleApplySmartImportOutcome,
    handleSmartDropFiles,
    handleSmartImportInputSelected,
    handleToggleSplitView,
    handleChangeMatrix,
    handlePatchCells,
    handlePatchRawCells,
    handlePatchAxis,
    handleBinFileSelected,
    handleOpenMultiRomSelected,
    handleXdfFileSelected,
    handleExportKiviProject,
    handleKiviProjFileSelected,
    handleImportDefFileSelected,
    executeSaveRomBytes,
    exportChecksumAssessment,
    handleSaveRom,
    handleExportCsv,
    handleExportReport,
    handleExportDef,
    handleExportLogCsv,
    handleJumpToHex,
    handleCreateMapFromHex,
    handleExtractMap,
    handleExtractDiffRegion,
    handleExtractAllDiffTables,
    handleRunScanner,
    handleVbfLoadRom,
    handleRunWindowScanner,
    handleLoadCandidate,
    handleQuickDiff,
    handleLayoutChange,
    handleDisplayModeChange,
    handlePaletteChange,
    handleRevertToOriginal,
    handleOpenRecentRom,
    runTableAction,
  } = docActions;

  useGlobalShortcuts({
    binFileInputRef,
    xdfFileInputRef,
    setLayoutPreset,
    onToggleSplit3D: () =>
      handleLayoutChange(layoutPreset === 'split_3d' ? 'standard' : 'split_3d'),
    setIsWorkbenchOpen: (open) => {
      if (open) handleOpenWorkbench();
      else setIsWorkbenchOpen(false);
    },
    setIsDiffModalOpen: (open) => {
      if (open) handleOpenDiff();
      else setIsDiffModalOpen(false);
    },
    setIsShortcutsOpen: (open) => {
      if (open) handleOpenShortcuts();
      else setIsShortcutsOpen(false);
    },
    onRunScanner: handleRunScanner,
    onSaveRom: () => void handleSaveRom(false),
    onSaveAsRom: () => void handleSaveRom(true),
    onOpenCommandPalette: () =>
      setIsCommandPaletteOpen((v) => {
        const next = !v;
        if (next) {
          setFocusedRailItem('palette');
          closeOverlayDrawersIfCompact();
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
        notify(c ? `Committed snapshot #${c.id} (${c.delta_count} byte deltas)` : 'Load a ROM to commit a snapshot')
      );
    },
    onRollbackProject: () => {
      void handleRevertToOriginal(null);
    },
    onCloseActiveTab: () => {
      if (activeTabId) handleCloseWorkspaceTab(activeTabId);
    },
    onSmartImport: () => smartImportFileInputRef.current?.click(),
  });


  const paletteActions = useMemo<CommandPaletteAction[]>(
    () =>
      buildAppPaletteActions({
        hasRom,
        selectedMap,
        undoStatus,
        splitTabId,
        mapsCount: maps.length,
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
      }),
    [
      hasRom,
      selectedMap,
      undoStatus,
      splitTabId,
      maps.length,
      theme,
      handleSaveRom,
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
      handleOpenDiff,
      fixChecksum,
      handleExportDef,
      toggleTheme,
      checkForUpdates,
    ]
  );

  const totalDeltaBytes = useMemo(
    () => diffRegions.reduce((sum, r) => sum + r.changed_byte_count, 0),
    [diffRegions]
  );

  const menuCallbacks: MenuBarCallbacks = buildAppMenuCallbacks({
    smartImportFileInputRef,
    binFileInputRef,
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
    setDiffRegions,
    handleSaveRom,
    handleExportCsv,
    handleExportReport,
    closeActiveRom,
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
    setIsCatalogueOpen,
  });

  const activeRailItem = resolveActiveRailItem({
    focusedItem: focusedRailItem,
    showMapTree,
    isScannerOpen: isScannerDrawerOpen,
    showInspector,
    activeTabKind: activeTab?.kind ?? null,
    isWorkbenchOpen,
    isFlashPanelOpen,
    isDiffModalOpen,
    isCommandPaletteOpen,
  });

  const menuCallbacksRef = useRef<MenuBarCallbacks>(menuCallbacks);
  menuCallbacksRef.current = menuCallbacks;

  useEffect(() => subscribeNativeMenuEvents(() => menuCallbacksRef.current), []);

  const displayedRightPanel: RightDockPanel | null =
    activeRightPanel ?? (rightDockPresence.mounted ? lastRightPanel : null);
  const rightDockAnimState = resolveRightDockAnimState(
    rightDockPresence.state,
    wasRightPanelSwapped
  );

  return (
    <div
      className="relative flex h-screen w-screen flex-col bg-kiviBg text-kiviInk select-none"
      onDragEnter={(e) => {
        if (e.dataTransfer?.types?.includes('Files')) {
          e.preventDefault();
          setIsWindowDragActive(true);
        }
      }}
      onDragOver={(e) => {
        if (e.dataTransfer?.types?.includes('Files')) {
          e.preventDefault();
        }
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) {
          setIsWindowDragActive(false);
        }
      }}
      onDrop={(e) => {
        if (e.dataTransfer?.files?.length) {
          e.preventDefault();
          setIsWindowDragActive(false);
          void handleSmartDropFiles(e.dataTransfer.files);
        }
      }}
    >
      <AppHiddenInputs
        isWindowDragActive={isWindowDragActive}
        smartImportFileInputRef={smartImportFileInputRef}
        binFileInputRef={binFileInputRef}
        openDocFileInputRef={openDocFileInputRef}
        xdfFileInputRef={xdfFileInputRef}
        importDefInputRef={importDefInputRef}
        kiviProjFileInputRef={kiviProjFileInputRef}
        handleSmartImportInputSelected={handleSmartImportInputSelected}
        handleBinFileSelected={handleBinFileSelected}
        handleOpenMultiRomSelected={handleOpenMultiRomSelected}
        handleXdfFileSelected={handleXdfFileSelected}
        handleImportDefFileSelected={handleImportDefFileSelected}
        handleKiviProjFileSelected={handleKiviProjFileSelected}
      />

      <KiviMenuBar
        checksumStatus={checksumStatus}
        checksumCoverage={checksumCoverage}
        flasherMayBeRequired={flasherMayBeRequired}
        onVerifyChecksum={() => verifyChecksum()}
        onFixChecksum={() => fixChecksum()}
        deltaCount={totalDeltaBytes}
        onDeltaClick={handleOpenDiff}
        updateStatus={
          updateStatus === 'available' || updateStatus === 'ready-to-restart'
            ? updateStatus
            : null
        }
        updateVersion={updateInfo?.latestVersion ?? null}
        onUpdateClick={openUpdateModal}
        displayModeText={
          selectedMap
            ? `${selectedMap.dtype.toUpperCase()} ${
                selectedMap.endian === 'big' ? 'BE' : 'LE'
              } | ${displayMode}`
            : '16-Bit BE | Eng Val'
        }
        romName={hasRom ? activeDocLabel : undefined}
        romSizeBytes={romSize}
        onOpenShortcuts={handleOpenShortcuts}
        callbacks={menuCallbacks}
        state={{
          romLoaded: hasRom,
          canUndo: undoStatus.can_undo,
          canRedo: undoStatus.can_redo,
          currentLayout: layoutPreset,
          displayMode:
            displayMode === 'engineering'
              ? 'eng'
              : displayMode === 'raw_hex'
                ? 'hex'
                : displayMode === 'raw_dec'
                  ? 'dec'
                  : displayMode === 'percent_delta'
                    ? 'pct-delta'
                    : 'delta',
          palette:
            palette === 'thermal'
              ? 'thermal'
              : palette === 'spectrum'
                ? 'spectrum'
                : palette === 'monochrome'
                  ? 'mono'
                  : 'classic',
          scannerSensitivity,
          ecuDriver: ecuDriverId,
          ecuConnected: isEcuConnected,
          isLogging: isRecording,
          crosshairSync,
          theme,
          recentRoms: recentRoms.map((r) => ({
            id: r.id,
            label: r.label,
            size: r.size,
            sha256: r.sha256,
          })),
        }}
      />

      <WorkspaceTabBar
        romDocuments={romDocuments}
        activeDocId={activeDocId}
        onSwitchRomDocument={(docId) => void switchRomDocument(docId)}
        onCloseRomDocument={(docId) => void closeRomDocument(docId)}
        onOpenRomDocument={() => openDocFileInputRef.current?.click()}
        tabs={tabs}
        activeTabId={activeTabId}
        splitTabId={splitTabId}
        onActivateTab={handleActivateWorkspaceTab}
        onCloseTab={handleCloseWorkspaceTab}
        onTogglePinTab={togglePinTab}
        onDetachTab={handleDetachWorkspaceTab}
        onToggleSplitView={handleToggleSplitView}
        onOpenCommandPalette={() => setIsCommandPaletteOpen(true)}
      />

      <AppStatusBanners
        updateStatus={updateStatus}
        updateBannerDismissed={updateBannerDismissed}
        updateInfo={updateInfo}
        openUpdateModal={openUpdateModal}
        downloadAndInstallUpdate={downloadAndInstallUpdate}
        restartToApplyUpdate={restartToApplyUpdate}
        dismissUpdateBanner={dismissUpdateBanner}
        appNotice={appNotice}
        setAppNotice={setAppNotice}
      />

      <div
        ref={workspaceRowRef}
        className="relative flex min-h-0 flex-1 overflow-hidden bg-kiviBg"
      >
        <AppLeftDrawers
          drawerBackdropPresence={drawerBackdropPresence}
          mapTreePresence={mapTreePresence}
          showMapTree={showMapTree}
          showInspector={showInspector}
          isScannerDrawerOpen={isScannerDrawerOpen}
          activeTab={activeTab}
          activeRailItem={activeRailItem}
          isWorkbenchOpen={isWorkbenchOpen}
          isFlashPanelOpen={isFlashPanelOpen}
          isDiffModalOpen={isDiffModalOpen}
          isCommandPaletteOpen={isCommandPaletteOpen}
          theme={theme}
          clampedPanels={clampedPanels}
          isResizingExplorer={isResizingExplorer}
          isViewportResizing={isViewportResizing}
          explorerCollapsePreview={explorerCollapsePreview}
          totalMaps={totalMaps}
          mapsCount={maps.length}
          mapFilter={mapFilter}
          mapTree={mapTree}
          selectedMapId={selectedMapId}
          detectedCandidates={detectedCandidates}
          EXPLORER_MIN_W={EXPLORER_MIN_W}
          EXPLORER_DEFAULT_W={EXPLORER_DEFAULT_W}
          EXPLORER_COLLAPSE_THRESHOLD={EXPLORER_COLLAPSE_THRESHOLD}
          workspaceRowRef={workspaceRowRef}
          explorerOriginXRef={explorerOriginXRef}
          explorerCollapseRef={explorerCollapseRef}
          setShowMapTree={setShowMapTree}
          handleCloseRightPanel={handleCloseRightPanel}
          handleToggleMapTree={handleToggleMapTree}
          handleToggleInspector={handleToggleInspector}
          handleToggleScanner={handleToggleScanner}
          handleOpenHexTab={handleOpenHexTab}
          handleOpenWaveformTab={handleOpenWaveformTab}
          handleOpenMemoryMapTab={handleOpenMemoryMapTab}
          handleOpenWorkbench={handleOpenWorkbench}
          setIsWorkbenchOpen={setIsWorkbenchOpen}
          setIsFlashPanelOpen={setIsFlashPanelOpen}
          setFocusedRailItem={setFocusedRailItem}
          closeOverlayDrawersIfCompact={closeOverlayDrawersIfCompact}
          handleOpenDiff={handleOpenDiff}
          setIsDiffModalOpen={setIsDiffModalOpen}
          setIsCommandPaletteOpen={setIsCommandPaletteOpen}
          toggleTheme={toggleTheme}
          setMapFilter={setMapFilter}
          handleSelectMap={handleSelectMap}
          handleOpenMapInSplit={handleOpenMapInSplit}
          setMapPropsModal={setMapPropsModal}
          deleteMapDef={deleteMapDef}
          clearMapsBySource={clearMapsBySource}
          notify={notify}
          handleJumpToHex={handleJumpToHex}
          handleLoadCandidate={handleLoadCandidate}
          setExplorerCollapsePreview={setExplorerCollapsePreview}
          setIsResizingExplorer={setIsResizingExplorer}
          setExplorerWidth={setExplorerWidth}
        />

        <WorkspaceViewport
          layoutPreset={layoutPreset}
          setLayoutPreset={handleLayoutChange}
          maps={maps}
          selectedMap={selectedMap}
          activeMatrix={activeMatrix}
          baseMatrix={baseMatrix}
          rawMatrix={rawMatrix}
          displayMode={displayMode}
          setDisplayMode={setDisplayMode}
          palette={palette}
          setPalette={setPalette}
          xLabels={xLabels}
          yLabels={yLabels}
          xAxisName={xAxisName}
          yAxisName={yAxisName}
          interpolationAxes={interpolationAxes}
          tableSelection={tableSelection}
          setTableSelection={setTableSelection}
          onChangeMatrix={handleChangeMatrix}
          onPatchCells={handlePatchCells}
          onPatchRawCells={handlePatchRawCells}
          onPatchAxis={handlePatchAxis}
          onPatchByte={(offset, value) =>
            patchRomBytes([{ offset, bytes: [value] }], `Hex edit 0x${offset.toString(16).toUpperCase()}`)
          }
          romData={romData}
          romLoaded={romLoaded}
          romSize={romSize}
          romRevision={romRevision}
          activeDocId={activeDocId}
          hexMarks={hexMarks}
          hexJumpAddress={hexJumpAddress}
          onCreateMapFromHex={handleCreateMapFromHex}
          heatmapActionRef={heatmapActionRef}
          onRevertToOriginal={(sel) => void handleRevertToOriginal(sel)}
          onRevertMapToOriginal={(targetMap, sel) => void revertMapToOriginal(targetMap, sel ?? null)}
          onEditMapProperties={
            selectedMap
              ? () => setMapPropsModal({ open: true, mode: 'edit', map: selectedMap })
              : undefined
          }
          onEditTargetMapProperties={(targetMap) =>
            setMapPropsModal({ open: true, mode: 'edit', map: targetMap })
          }
          waveformPitch={waveformPitch}
          setWaveformPitch={setWaveformPitch}
          waveformIs16Bit={waveformIs16Bit}
          waveformIsBigEndian={waveformIsBigEndian}
          diffRegions={diffRegions}
          detectedCandidates={detectedCandidates}
          selectedRange={selectedRange}
          onSelectRange={handleSelectRange}
          onJumpToWaveform={handleJumpToWaveform}
          onExtractMap={handleExtractMap}
          onOpenToolkit={() => void openToolOrFloating('toolkit', () => setIsToolkitOpen(true))}
          onRunScanner={handleRunScanner}
          onSmartImport={() => smartImportFileInputRef.current?.click()}
          onSmartDropFiles={(files) => void handleSmartDropFiles(files)}
          onJumpToHex={handleJumpToHex}
          onSelectMap={handleSelectMap}
          activeTab={activeTab}
          splitTab={splitTab}
          splitRatio={splitRatio}
          onSplitRatioChange={setSplitRatio}
          onCloseSplit={closeSplit}
        />

        <AppRightDrawers
          activeRightPanel={activeRightPanel}
          displayedRightPanel={displayedRightPanel}
          rightDockPresence={rightDockPresence}
          rightDockAnimState={rightDockAnimState}
          clampedPanels={clampedPanels}
          isResizingRightDock={isResizingRightDock}
          isViewportResizing={isViewportResizing}
          rightDockCollapsePreview={rightDockCollapsePreview}
          isDesktop={isDesktop}
          romData={romData}
          scannerSensitivity={scannerSensitivity}
          isScanning={isScanning}
          scanProgress={scanProgress}
          hasRom={hasRom}
          isWindowScanning={isWindowScanning}
          windowScanError={windowScanError}
          windowCandidates={windowCandidates}
          detectedCandidates={detectedCandidates}
          selectedRange={selectedRange}
          waveformPitch={waveformPitch}
          checksumStatus={checksumStatus}
          checksumAlgorithmName={checksumAlgorithmName}
          checksumNotice={checksumNotice}
          romSize={romSize}
          activeDocLabel={activeDocLabel}
          hashes={hashes}
          undoStatus={undoStatus}
          selectedMap={selectedMap}
          RIGHT_DOCK_MIN_W={RIGHT_DOCK_MIN_W}
          RIGHT_DOCK_DEFAULT_W={RIGHT_DOCK_DEFAULT_W}
          RIGHT_DOCK_COLLAPSE_THRESHOLD={RIGHT_DOCK_COLLAPSE_THRESHOLD}
          workspaceRowRef={workspaceRowRef}
          rightDockOriginXRef={rightDockOriginXRef}
          rightDockCollapseRef={rightDockCollapseRef}
          kiviProjFileInputRef={kiviProjFileInputRef}
          setRightDockCollapsePreview={setRightDockCollapsePreview}
          setIsResizingRightDock={setIsResizingRightDock}
          setRightDockWidth={setRightDockWidth}
          handleCloseRightPanel={handleCloseRightPanel}
          setScannerSensitivity={setScannerSensitivity}
          handleRunScanner={handleRunScanner}
          handleRunWindowScanner={handleRunWindowScanner}
          handleLoadCandidate={handleLoadCandidate}
          addMaps={addMaps}
          selectMap={selectMap}
          syncMapTab={syncMapTab}
          handleJumpToWaveform={handleJumpToWaveform}
          handleExtractMap={handleExtractMap}
          fixChecksum={fixChecksum}
          setMapPropsModal={setMapPropsModal}
          handleJumpToHex={handleJumpToHex}
          handleRevertToOriginal={handleRevertToOriginal}
          setIsMultiRomCompareOpen={setIsMultiRomCompareOpen}
          handleExportKiviProject={handleExportKiviProject}
        />
      </div>

      <MobileBottomNav
        showMapTree={showMapTree}
        onToggleMapTree={handleToggleMapTree}
        showInspector={showInspector}
        onToggleInspector={handleToggleInspector}
        activeTabKind={activeTab?.kind ?? null}
        onOpenHex={handleOpenHexTab}
        onOpenWaveform={handleOpenWaveformTab}
        onOpenWorkbench={handleOpenWorkbench}
        theme={theme}
        onToggleTheme={() => toggleTheme()}
      />

      <StatusBar
        selectedMapName={selectedMap?.name}
        isDesktop={isDesktop}
        layoutPreset={layoutPreset}
        diffRegionsCount={diffRegions.length}
        waveformPitch={waveformPitch}
        romLabel={activeDocLabel}
        romSize={romSize}
        sha256Short={hashes?.sha256.slice(0, 8) ?? null}
        checksumAlgorithmName={checksumAlgorithmName}
        checksumStatus={checksumStatus}
        undoStatus={undoStatus}
        onUndo={() => void undoEdit()}
        onRedo={() => void redoEdit()}
      />

      <AppDetachedWindows
        detachedTabs={detachedTabs}
        maps={maps}
        displayMode={displayMode}
        setDisplayMode={setDisplayMode}
        palette={palette}
        setPalette={setPalette}
        hexMarks={hexMarks}
        hexJumpAddress={hexJumpAddress}
        handleCreateMapFromHex={handleCreateMapFromHex}
        patchRomBytes={patchRomBytes}
        waveformPitch={waveformPitch}
        setWaveformPitch={setWaveformPitch}
        waveformIs16Bit={waveformIs16Bit}
        waveformIsBigEndian={waveformIsBigEndian}
        diffRegions={diffRegions}
        detectedCandidates={detectedCandidates}
        handleSelectRange={handleSelectRange}
        handleJumpToWaveform={handleJumpToWaveform}
        revertMapToOriginal={revertMapToOriginal}
        setMapPropsModal={setMapPropsModal}
        setDetachedTabKind={setDetachedTabKind}
        dockTab={dockTab}
        setLayoutPreset={setLayoutPreset}
        selectMap={selectMap}
        closeDetachedTab={closeDetachedTab}
      />

      <CommandPalette
        isOpen={isCommandPaletteOpen}
        onClose={() => setIsCommandPaletteOpen(false)}
        maps={maps}
        onSelectMap={(map) => handleSelectMap(map.id)}
        actions={paletteActions}
      />

      <Suspense fallback={null}>
        {isToolkitOpen && (
          <EngineeringToolkit isOpen={isToolkitOpen} onClose={() => setIsToolkitOpen(false)} />
        )}
        <AppSecondaryModals
          isCatalogueOpen={isCatalogueOpen}
          setIsCatalogueOpen={setIsCatalogueOpen}
          isFlashPanelOpen={isFlashPanelOpen}
          setIsFlashPanelOpen={setIsFlashPanelOpen}
          romData={romData}
          loadRomBuffer={loadRomBuffer}
          isDiffModalOpen={isDiffModalOpen}
          setIsDiffModalOpen={setIsDiffModalOpen}
          diffRegions={diffRegions}
          setDiffRegions={setDiffRegions}
          handleJumpToWaveform={handleJumpToWaveform}
          handleExtractDiffRegion={handleExtractDiffRegion}
          handleExtractAllDiffTables={handleExtractAllDiffTables}
          handleVbfLoadRom={handleVbfLoadRom}
          isMultiRomCompareOpen={isMultiRomCompareOpen}
          setIsMultiRomCompareOpen={setIsMultiRomCompareOpen}
          selectedMap={selectedMap}
          openDocFileInputRef={openDocFileInputRef}
          notify={notify}
          pendingExportSave={pendingExportSave}
          setPendingExportSave={setPendingExportSave}
          activeDocLabel={activeDocLabel}
          exportChecksumAssessment={exportChecksumAssessment}
          exportBusyAction={exportBusyAction}
          setExportBusyAction={setExportBusyAction}
          exportGuardError={exportGuardError}
          setExportGuardError={setExportGuardError}
          verifyChecksum={verifyChecksum}
          fixChecksum={fixChecksum}
          checksumStatus={checksumStatus}
          executeSaveRomBytes={executeSaveRomBytes}
          handleOpenWorkbench={handleOpenWorkbench}
          isWorkbenchOpen={isWorkbenchOpen}
          setIsWorkbenchOpen={setIsWorkbenchOpen}
          hasRom={hasRom}
          romSize={romSize}
          maps={maps}
          activeMatrix={activeMatrix}
          tableSelection={tableSelection}
          addMaps={addMaps}
          handleSelectMap={handleSelectMap}
          refreshRomSession={refreshRomSession}
          patchRomBytes={patchRomBytes}
          updateMatrix={updateMatrix}
          updateMapDef={updateMapDef}
          mapPropsModal={mapPropsModal}
          setMapPropsModal={setMapPropsModal}
          selectMap={selectMap}
          syncMapTab={syncMapTab}
          setLayoutPreset={setLayoutPreset}
          isAboutOpen={isAboutOpen}
          setIsAboutOpen={setIsAboutOpen}
          isDesktop={isDesktop}
          hashes={hashes}
          checksumAlgorithmName={checksumAlgorithmName}
          isShortcutsOpen={isShortcutsOpen}
          setIsShortcutsOpen={setIsShortcutsOpen}
          isHowToUseOpen={isHowToUseOpen}
          setIsHowToUseOpen={setIsHowToUseOpen}
          isAutoTuneReviewOpen={isAutoTuneReviewOpen}
          setIsAutoTuneReviewOpen={setIsAutoTuneReviewOpen}
          isUpdateModalOpen={isUpdateModalOpen}
          isTelemetryPanelOpen={isTelemetryPanelOpen}
          toggleTelemetryPanel={toggleTelemetryPanel}
          pendingSmartConfirm={pendingSmartConfirm}
          setPendingSmartConfirm={setPendingSmartConfirm}
          smartConfirmBusy={smartConfirmBusy}
          setSmartConfirmBusy={setSmartConfirmBusy}
          setRightPanel={setRightPanel}
          setFocusedRailItem={setFocusedRailItem}
          handleRunScanner={handleRunScanner}
          importSmartFiles={importSmartFiles}
          handleApplySmartImportOutcome={handleApplySmartImportOutcome}
        />
      </Suspense>
    </div>
  );
};

export default App;
