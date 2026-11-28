import React, { Suspense, lazy, useState, useEffect, useCallback, useMemo, useRef } from 'react';
import { useMapStore } from './stores/useMapStore';
import { useTelemetryStore } from './stores/useTelemetryStore';
import { useCorrelationStore } from './stores/useCorrelationStore';
import { useThemeStore, applyThemeToDocument } from './stores/useThemeStore';
import { useWorkspaceTabsStore, type WorkspaceTab } from './stores/useWorkspaceTabsStore';
import { useUpdateStore } from './stores/useUpdateStore';
import {
  groupMapsByCategory,
  filterMapTree,
  countMaps,
  type SelectionRange,
  type CellDisplayMode,
  type HexCreateMapHint,
  type TablePalette,
  type HeatmapTableHandle,
} from './components/editor';
import { KiviMenuBar, type MenuBarCallbacks } from './components/layout';
import { openToolOrFloating } from './components/layout/toolWindowRegistry';
import { focusFloatingWindow } from './components/layout/floatingWindowModel';
import { clampDockedPanelWidths, computePanelResize } from './components/layout/resizeModel';
import { SplitResizeHandle } from './components/layout/SplitResizeHandle';
import { assessExportChecksum, type ExportChecksumAssessment } from './lib/exportChecksumGuard';
import { resolveEffectiveMapAxes } from './lib/matrixRom';
import {
  buildCalibrationReportMarkdown,
  downloadTextFile,
  exportDefinitions,
  saveRomBytesToDisk,
  serializeMapToCsv,
} from './lib/exportHelpers';
import {
  emitWorkspaceSyncEvent,
  subscribeWorkspaceSyncEvents,
} from './lib/workspaceSyncBridge';
import {
  isDesktopApp,
  bridgeScanRomHeuristics,
  bridgeScanRomHeuristicWindows,
  bridgeExportXdfXml,
  bridgeExportEcuIni,
  bridgeExportKpAr,
  type DiscoveredWindowMap,
  bridgeConvertDiffToMap,
  type DiffRegion,
  type DetectedMapCandidate,
  type ScanProgressEvent,
} from './lib/tauriBridge';
import type { MapDef } from './types/kivi';
import type { SmartBatchImportOutcome, SmartImportFileInput } from './lib/smartImport';
import type { DetailedContentVerdict } from './lib/pairVerifyLocal';
import { SmartImportConfirmationModal } from './components/modals/SmartImportConfirmationModal';
import { useGlobalShortcuts } from './hooks/useGlobalShortcuts';
import { useAnimatedPresence } from './hooks/useAnimatedPresence';
import { subscribeNativeMenuEvents } from './lib/nativeMenuBridge';
import {
  resolveActiveRailItem,
  type ActivityRailItemId,
} from './components/workspace/activityRailModel';
import {
  resolveRightDockAnimState,
  toggleRightDockPanel,
  type RightDockPanel,
} from './components/workspace/rightDockModel';
import { MapTreeSidebar } from './components/workspace/MapTreeSidebar';
import { WorkspaceViewport } from './components/workspace/WorkspaceViewport';
import { ScannerDrawer } from './components/workspace/ScannerDrawer';
import { InspectorSidebar } from './components/workspace/InspectorSidebar';
import { StatusBar } from './components/workspace/StatusBar';
import { WorkspaceTabBar } from './components/workspace/WorkspaceTabBar';
import { DetachedWorkspaceWindow } from './components/workspace/DetachedWorkspaceWindow';
import { ActivityRail, MobileBottomNav } from './components/workspace/ActivityRail';
import { CommandPalette, type CommandPaletteAction } from './components/workspace/CommandPalette';
import { buildCommandPaletteActions } from './lib/workspaceActions';

const EngineeringToolkit = lazy(() =>
  import('./components/toolkit/EngineeringToolkit').then((m) => ({
    default: m.EngineeringToolkit,
  }))
);
const FlashPanel = lazy(() =>
  import('./components/toolkit/FlashPanel').then((m) => ({ default: m.FlashPanel }))
);
const CataloguePanel = lazy(() =>
  import('./components/toolkit/CataloguePanel').then((m) => ({ default: m.CataloguePanel }))
);
const ShortcutsModal = lazy(() =>
  import('./components/modals/ShortcutsModal').then((m) => ({ default: m.ShortcutsModal }))
);
const HowToUseModal = lazy(() =>
  import('./components/modals/HowToUseModal').then((m) => ({ default: m.HowToUseModal }))
);
const BinDiffModal = lazy(() =>
  import('./components/modals/BinDiffModal').then((m) => ({ default: m.BinDiffModal }))
);
const MultiRomCompareModal = lazy(() =>
  import('./components/modals/MultiRomCompareModal').then((m) => ({
    default: m.MultiRomCompareModal,
  }))
);
const CalibrationWorkbenchModal = lazy(() =>
  import('./components/modals/CalibrationWorkbenchModal').then((m) => ({
    default: m.CalibrationWorkbenchModal,
  }))
);
const AboutModal = lazy(() =>
  import('./components/modals/AboutModal').then((m) => ({ default: m.AboutModal }))
);
const MapPropertiesModal = lazy(() =>
  import('./components/modals/MapPropertiesModal').then((m) => ({
    default: m.MapPropertiesModal,
  }))
);
const UpdateModal = lazy(() =>
  import('./components/modals/UpdateModal').then((m) => ({ default: m.UpdateModal }))
);
const AutoTuneReviewModal = lazy(() =>
  import('./components/autotune/AutoTuneReviewModal').then((m) => ({
    default: m.AutoTuneReviewModal,
  }))
);
const TelemetryDevPanel = lazy(() =>
  import('./components/telemetry/TelemetryDevPanel').then((m) => ({
    default: m.TelemetryDevPanel,
  }))
);
const ExportChecksumModal = lazy(() =>
  import('./components/modals/ExportChecksumModal').then((m) => ({
    default: m.ExportChecksumModal,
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
    verdict: DetailedContentVerdict;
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

  const closeOverlayDrawersIfCompact = useCallback(() => {
    if (typeof window !== 'undefined' && window.innerWidth < 1024) {
      setShowMapTree(false);
      setRightPanel(null);
    }
  }, [setRightPanel]);

  const handleCloseRightPanel = useCallback(() => {
    setRightPanel(null);
    setFocusedRailItem((cur) => (cur === 'inspector' || cur === 'scanner' ? null : cur));
  }, [setRightPanel]);

  const handleToggleMapTree = useCallback(() => {
    setShowMapTree((prev) => {
      const next = !prev;
      if (next) {
        if (typeof window !== 'undefined' && window.innerWidth < 1024) {
          setRightPanel(null);
        }
        setFocusedRailItem('maps');
      } else {
        setFocusedRailItem((cur) => (cur === 'maps' ? null : cur));
      }
      return next;
    });
  }, [setRightPanel]);

  const handleToggleScanner = useCallback(() => {
    const next = toggleRightDockPanel(activeRightPanelRef.current, 'scanner');
    setRightPanel(next);
    if (next === 'scanner') {
      if (typeof window !== 'undefined' && window.innerWidth < 1024) {
        setShowMapTree(false);
      }
      setFocusedRailItem('scanner');
    } else {
      setFocusedRailItem((cur) => (cur === 'scanner' ? null : cur));
    }
  }, [setRightPanel]);

  const handleToggleInspector = useCallback(() => {
    const next = toggleRightDockPanel(activeRightPanelRef.current, 'inspector');
    setRightPanel(next);
    if (next === 'inspector') {
      if (typeof window !== 'undefined' && window.innerWidth < 1024) {
        setShowMapTree(false);
      }
      setFocusedRailItem('inspector');
    } else {
      setFocusedRailItem((cur) => (cur === 'inspector' ? null : cur));
    }
  }, [setRightPanel]);

  const handleSelectMap = useCallback(
    (id: string) => {
      selectMap(id);
      setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
      const mapDef = maps.find((m) => m.id === id);
      if (mapDef) {
        const detachedId = `map:${mapDef.id}`;
        if (detachedTabs.some((d) => d.id === detachedId)) {
          focusFloatingWindow(`tab-${detachedId}`);
        } else {
          syncMapTab(
            mapDef,
            layoutPreset === 'full_3d'
              ? 'map-3d'
              : layoutPreset === 'split_3d'
                ? 'map-split'
                : 'map-table'
          );
        }
      }
      if (typeof window !== 'undefined' && window.innerWidth < 1024) {
        setShowMapTree(false);
      }
    },
    [maps, selectMap, detachedTabs, syncMapTab, layoutPreset]
  );

  const handleOpenMapInSplit = useCallback(
    (id: string) => {
      const mapDef = maps.find((m) => m.id === id);
      if (!mapDef) return;
      openInSplit({
        id: `map:${mapDef.id}`,
        kind: 'map-table',
        title: mapDef.name,
        mapId: mapDef.id,
      });
    },
    [maps, openInSplit]
  );

  const syncStudioToTab = useCallback(
    (tab: WorkspaceTab | undefined) => {
      if (!tab) return;
      if (tab.kind === 'map-table' || tab.kind === 'map-3d' || tab.kind === 'map-split') {
        setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
        setLayoutPreset(
          tab.kind === 'map-3d'
            ? 'full_3d'
            : tab.kind === 'map-split'
              ? 'split_3d'
              : 'standard'
        );
      } else if (tab.kind === 'waveform') {
        setFocusedRailItem('waveform');
        setLayoutPreset('full_waveform');
      } else if (tab.kind === 'hex') {
        setFocusedRailItem('hex');
      }
      if (tab.mapId && tab.mapId !== selectedMapId) {
        selectMap(tab.mapId);
      }
    },
    [selectedMapId, selectMap]
  );

  const handleActivateWorkspaceTab = useCallback(
    (id: string) => {
      activateTab(id);
      syncStudioToTab(tabs.find((t) => t.id === id));
    },
    [activateTab, tabs, syncStudioToTab]
  );

  const handleCloseWorkspaceTab = useCallback(
    (id: string) => {
      closeTab(id);
      const { tabs: nextTabs, activeTabId: nextActiveId } = useWorkspaceTabsStore.getState();
      syncStudioToTab(nextTabs.find((t) => t.id === nextActiveId));
    },
    [closeTab, syncStudioToTab]
  );

  const handleDetachWorkspaceTab = useCallback(
    (id: string) => {
      detachTab(id);
      const { tabs: nextTabs, activeTabId: nextActiveId } = useWorkspaceTabsStore.getState();
      syncStudioToTab(nextTabs.find((t) => t.id === nextActiveId));
    },
    [detachTab, syncStudioToTab]
  );

  const handleOpenWorkbench = useCallback(() => {
    setFocusedRailItem('workbench');
    closeOverlayDrawersIfCompact();
    void openToolOrFloating('workbench', () => setIsWorkbenchOpen(true));
  }, [closeOverlayDrawersIfCompact]);
  const handleOpenDiff = useCallback(() => {
    setFocusedRailItem('diff');
    closeOverlayDrawersIfCompact();
    void openToolOrFloating('diff', () => setIsDiffModalOpen(true));
  }, [closeOverlayDrawersIfCompact]);
  const handleOpenShortcuts = useCallback(
    () => void openToolOrFloating('shortcuts', () => setIsShortcutsOpen(true)),
    []
  );
  const handleOpenAutoTune = useCallback(
    () => void openToolOrFloating('autotune', () => setIsAutoTuneReviewOpen(true)),
    []
  );

  const handleOpenHexTab = useCallback(() => {
    openTab({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
    setFocusedRailItem('hex');
    closeOverlayDrawersIfCompact();
  }, [openTab, closeOverlayDrawersIfCompact]);

  const handleOpenWaveformTab = useCallback(() => {
    openTab({ id: 'tool:waveform', kind: 'waveform', title: '2D Waveform' });
    setLayoutPreset('full_waveform');
    setFocusedRailItem('waveform');
    closeOverlayDrawersIfCompact();
  }, [openTab, closeOverlayDrawersIfCompact]);

  const handleOpenMemoryMapTab = useCallback(() => {
    void refreshSafetyOverview();
    openTab({ id: 'tool:memory-map', kind: 'memory-map', title: 'ROM Memory Map' });
    setLayoutPreset('memory_map');
    setFocusedRailItem('memory-map');
    closeOverlayDrawersIfCompact();
  }, [openTab, closeOverlayDrawersIfCompact, refreshSafetyOverview]);

  const handleApplySmartImportOutcome = useCallback(
    async (outcome: SmartBatchImportOutcome, inputs: SmartImportFileInput[]) => {
      if (outcome.loaded_datalog && outcome.localDatalogCsv) {
        await useTelemetryStore.getState().importDatalogCsv(outcome.localDatalogCsv);
      }

      if (outcome.awaiting_confirmation && outcome.verification) {
        setPendingSmartConfirm({
          inputs,
          fileName: outcome.mismatch_file_name,
          verdict: outcome.verification,
        });
        notify(
          `Definition mismatch on ${outcome.mismatch_file_name ?? 'file'}: confirmation required.`,
          'warning'
        );
        return;
      }

      const curState = useMapStore.getState();
      const loadedDoc = curState.romDocuments.find((d) => d.id === curState.activeDocId);
      if (loadedDoc?.label) {
        setRomFileName(loadedDoc.label);
      }

      if (outcome.maps.length > 0) {
        syncMapTab(outcome.maps[0], 'map-table');
      } else if (outcome.loaded_rom) {
        openTab({ id: 'tool:memory-map', kind: 'memory-map', title: 'ROM Memory Map' });
        setLayoutPreset('memory_map');
      }

      if (outcome.errors.length > 0) {
        notify(outcome.errors.join(' | '), 'warning');
      } else if (outcome.warnings.length > 0) {
        notify(outcome.warnings[0], 'warning');
      } else {
        const parts: string[] = [];
        if (outcome.loaded_rom) parts.push('ROM');
        if (outcome.loaded_definitions) parts.push(`${outcome.maps.length} definition(s)`);
        if (outcome.loaded_project) parts.push('project bundle');
        if (outcome.loaded_datalog) parts.push('telemetry datalog');
        notify(
          parts.length > 0
            ? `Smart Import loaded ${parts.join(', ')}.`
            : 'No recognized ECU files imported.',
          parts.length > 0 ? 'success' : 'warning'
        );
      }
    },
    [notify, openTab, syncMapTab]
  );

  const handleRunSmartImportBatch = useCallback(
    async (inputs: SmartImportFileInput[]) => {
      if (inputs.length === 0) return;
      const seq = ++smartImportSeqRef.current;
      try {
        const outcome = await importSmartFiles(inputs);
        if (seq !== smartImportSeqRef.current) return;
        await handleApplySmartImportOutcome(outcome, inputs);
      } catch (err) {
        if (seq !== smartImportSeqRef.current) return;
        notify(
          `Smart Import failed: ${err instanceof Error ? err.message : String(err)}`,
          'warning'
        );
      }
    },
    [importSmartFiles, handleApplySmartImportOutcome, notify]
  );

  const handleSmartDropFiles = useCallback(
    async (fileList: FileList | File[]) => {
      const files = Array.from(fileList);
      if (files.length === 0) return;
      const inputs: SmartImportFileInput[] = await Promise.all(
        files.map(async (f) => ({
          file_name: f.name,
          bytes: new Uint8Array(await f.arrayBuffer()),
        }))
      );
      await handleRunSmartImportBatch(inputs);
    },
    [handleRunSmartImportBatch]
  );

  const handleSmartImportInputSelected = useCallback(
    async (e: React.ChangeEvent<HTMLInputElement>) => {
      const files = e.target.files;
      if (!files || files.length === 0) return;
      try {
        await handleSmartDropFiles(files);
      } finally {
        e.target.value = '';
      }
    },
    [handleSmartDropFiles]
  );

  const runSmartDropRef = useRef(handleRunSmartImportBatch);
  runSmartDropRef.current = handleRunSmartImportBatch;

  useEffect(() => {
    if (!isDesktop) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void import('@tauri-apps/api/webview')
      .then(async ({ getCurrentWebview }) => {
        const stop = await getCurrentWebview().onDragDropEvent((event) => {
          if (disposed) return;
          if (event.payload.type === 'enter' || event.payload.type === 'over') {
            setIsWindowDragActive(true);
          } else if (event.payload.type === 'leave') {
            setIsWindowDragActive(false);
          } else if (event.payload.type === 'drop') {
            setIsWindowDragActive(false);
            const inputs: SmartImportFileInput[] = event.payload.paths.map((p) => ({
              file_name: p.split(/[/\\]/).pop() || p,
              path: p,
            }));
            void runSmartDropRef.current(inputs);
          }
        });
        if (disposed) {
          stop();
          return;
        }
        unlisten = stop;
      })
      .catch(() => {
        // Ignore drag-drop setup in unsupported webview contexts
      });
    return () => {
      disposed = true;
      if (unlisten) {
        unlisten();
        unlisten = null;
      }
    };
  }, [isDesktop]);

  const handleToggleSplitView = useCallback(() => {
    toggleSplitView({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
  }, [toggleSplitView]);

  const handleChangeMatrix = useCallback(
    (newMatrix: number[][]) => {
      if (selectedMap) void updateMatrix(selectedMap, newMatrix);
      else setActiveMatrix(newMatrix);
    },
    [selectedMap, updateMatrix, setActiveMatrix]
  );

  const handlePatchCells = useCallback(
    (edits: Array<{ row: number; col: number; value: number }>, label?: string) => {
      if (selectedMap) {
        void patchActiveMapCells(selectedMap, edits, label);
      }
    },
    [selectedMap, patchActiveMapCells]
  );

  const handlePatchRawCells = useCallback(
    (edits: Array<{ row: number; col: number; value: number }>, label?: string) => {
      if (selectedMap) {
        void patchActiveMapRawCells(selectedMap, edits, label);
      }
    },
    [selectedMap, patchActiveMapRawCells]
  );

  const handlePatchAxis = useCallback(
    async (
      axisKind: 'x' | 'y',
      newBreakpoints: number[],
      resampleZ: boolean,
      label?: string
    ): Promise<boolean> => {
      if (!selectedMap) return false;
      return await patchMapAxis(selectedMap, axisKind, newBreakpoints, resampleZ, label);
    },
    [selectedMap, patchMapAxis]
  );

  const handleBinFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      await loadRomBuffer(new Uint8Array(await file.arrayBuffer()), undefined, { label: file.name });
      setRomFileName(file.name);
      handleOpenWaveformTab();
      notify(`Loaded ${file.name}`);
    } catch (err) {
      notify(`Failed to open ROM: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const handleOpenMultiRomSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      await openRomDocument(new Uint8Array(await file.arrayBuffer()), { label: file.name });
      setRomFileName(file.name);
      notify(`Opened project tab ${file.name}`);
    } catch (err) {
      notify(`Failed to open tab: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const handleXdfFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (bytes.length >= 2 && bytes[0] === 0x05 && bytes[1] === 0x22) {
        throw new Error(
          'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
        );
      }
      const defs = await loadXdfString(new TextDecoder('utf-8').decode(bytes));
      if (defs.length > 0) {
        syncMapTab(defs[0], 'map-table');
      }
      notify(`Loaded ${defs.length} map definition(s)`);
    } catch (err) {
      notify(`Failed to parse XDF: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const handleExportKiviProject = useCallback(async () => {
    try {
      const jsonStr = await exportKiviProject();
      if (!jsonStr) {
        notify('Load a ROM before saving a .kiviproj bundle');
        return;
      }
      const filename = `${(romFileName || 'project').replace(/\.[^.]+$/, '')}.kiviproj`;
      downloadTextFile(jsonStr, filename, 'application/json;charset=utf-8');
      notify(`Saved project bundle ${filename}`);
    } catch (err) {
      notify(`Export .kiviproj failed: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [exportKiviProject, romFileName, notify]);

  const handleKiviProjFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      const ok = await importKiviProject(text);
      if (ok) {
        setRomFileName(file.name);
        const curMaps = useMapStore.getState().maps;
        if (curMaps.length > 0) syncMapTab(curMaps[0], 'map-table');
        notify(`Imported project bundle ${file.name}`);
      }
    } catch (err) {
      notify(`Failed to load .kiviproj: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const handleImportDefFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (bytes.length >= 2 && bytes[0] === 0x05 && bytes[1] === 0x22) {
        throw new Error(
          'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
        );
      }
      const text = new TextDecoder('utf-8').decode(bytes);
      if (file.name.toLowerCase().endsWith('.xdf') || file.name.toLowerCase().endsWith('.xml')) {
        const defs = await loadXdfString(text);
        if (defs.length > 0) syncMapTab(defs[0], 'map-table');
        notify(`Imported ${defs.length} definition(s) from ${file.name}`);
      } else {
        const parsed = JSON.parse(text) as MapDef[] | { maps?: MapDef[] };
        const incoming = Array.isArray(parsed) ? parsed : Array.isArray(parsed.maps) ? parsed.maps : [];
        if (incoming.length === 0) {
          notify('No map definitions found in JSON file.');
          return;
        }
        addMaps(incoming);
        syncMapTab(incoming[0], 'map-table');
        notify(`Imported ${incoming.length} definition(s) from ${file.name}`);
      }
    } catch (err) {
      notify(`Definition import failed: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const executeSaveRomBytes = useCallback(
    async (forcePicker: boolean, assessmentOverride?: ExportChecksumAssessment) => {
      const bytes = await exportRom();
      if (!bytes) {
        notify('Load a ROM first before saving.');
        return false;
      }
      const suggested = activeDocLabel ? `edited_${activeDocLabel}` : 'kivituner_modified.bin';
      const outcome = await saveRomBytesToDisk(bytes, suggested, forcePicker);
      if (outcome.saved) {
        const latestState = useMapStore.getState();
        const assessment =
          assessmentOverride ??
          assessExportChecksum({
            checksumStatus: latestState.checksumStatus,
            checksumAlgorithmName: latestState.checksumAlgorithmName,
            checksumNotice: latestState.checksumNotice,
            checksumCoverage: latestState.checksumCoverage,
            flasherMayBeRequired: latestState.flasherMayBeRequired,
            xdfChecksumCount: latestState.xdfChecksums.length,
            undoCount: latestState.undoStatus.undo_count,
          });
        notify(assessment.exportNoticeMessage(outcome.filename), assessment.exportNoticeTone);
      }
      return outcome.saved;
    },
    [exportRom, activeDocLabel, notify]
  );

  const exportChecksumAssessment = useMemo(
    () =>
      assessExportChecksum({
        checksumStatus,
        checksumAlgorithmName,
        checksumNotice,
        checksumCoverage,
        flasherMayBeRequired,
        xdfChecksumCount: xdfChecksums.length,
        undoCount: undoStatus.undo_count,
      }),
    [
      checksumStatus,
      checksumAlgorithmName,
      checksumNotice,
      checksumCoverage,
      flasherMayBeRequired,
      xdfChecksums.length,
      undoStatus.undo_count,
    ]
  );

  const handleSaveRom = useCallback(
    async (forcePicker = false) => {
      if (!hasRom) {
        notify('Load a ROM first before saving.');
        return;
      }
      if (checksumStatus === 'valid') {
        await executeSaveRomBytes(forcePicker, exportChecksumAssessment);
        return;
      }
      setExportGuardError(null);
      setPendingExportSave({ forcePicker });
    },
    [hasRom, checksumStatus, executeSaveRomBytes, exportChecksumAssessment, notify]
  );

  const handleExportCsv = useCallback(() => {
    if (!selectedMap || !activeMatrix) {
      notify('Select a loaded calibration table to export CSV.');
      return;
    }
    const csv = serializeMapToCsv(selectedMap, activeMatrix, baseMatrix);
    const cleanName = selectedMap.name.replace(/[^A-Za-z0-9_-]/g, '_');
    downloadTextFile(csv, `${cleanName}.csv`, 'text/csv;charset=utf-8');
    notify(`Exported ${cleanName}.csv`);
  }, [selectedMap, activeMatrix, baseMatrix, notify]);

  const handleExportReport = useCallback(() => {
    if (!hasRom) {
      notify('Load a ROM first to export a calibration report.');
      return;
    }
    const md = buildCalibrationReportMarkdown({
      romLabel: activeDocLabel ?? 'loaded.bin',
      romSize,
      hashes,
      checksumStatus,
      checksumAlgorithmName,
      maps,
      selectedMap,
      activeMatrix,
      baseMatrix,
    });
    downloadTextFile(md, 'kivituner_calibration_report.md', 'text/markdown;charset=utf-8');
    notify('Exported kivituner_calibration_report.md');
  }, [
    hasRom,
    activeDocLabel,
    romSize,
    hashes,
    checksumStatus,
    checksumAlgorithmName,
    maps,
    selectedMap,
    activeMatrix,
    baseMatrix,
    notify,
  ]);

  const handleExportDef = useCallback(
    async (format: 'xdf' | 'json' | 'ini' | 'kp') => {
      try {
        if (format === 'xdf') {
          const xml = await bridgeExportXdfXml(activeDocLabel ?? 'kiviTuner Calibration', maps);
          if (xml) {
            downloadTextFile(xml, 'kivituner_export.xdf', 'application/xml');
            notify('Exported kivituner_export.xdf');
            return;
          }
        } else if (format === 'ini') {
          const ini = await bridgeExportEcuIni('kiviTuner Export 1.0', undefined, maps);
          if (ini) {
            downloadTextFile(ini, 'kivituner_export.ini');
            notify('Exported kivituner_export.ini');
            return;
          }
        } else if (format === 'kp') {
          const kp = await bridgeExportKpAr(activeDocLabel ?? 'kiviTuner', maps);
          if (kp) {
            downloadTextFile(kp, 'kivituner_export.kp.txt');
            notify('Exported kivituner_export.kp.txt');
            return;
          }
        }
        const fallback = exportDefinitions(maps, format, romSize);
        downloadTextFile(fallback.content, fallback.filename, fallback.mime);
        notify(`Exported ${fallback.filename}`);
      } catch (err) {
        notify(`Export failed: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [maps, activeDocLabel, romSize, notify]
  );

  const handleExportLogCsv = useCallback(async () => {
    try {
      const csv = await exportDatalogCsv();
      if (!csv) return;
      downloadTextFile(csv, `kivi_datalog_${Date.now()}.csv`, 'text/csv;charset=utf-8');
      notify('Exported telemetry CSV datalog');
    } catch (err) {
      notify(`Failed to export datalog: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [exportDatalogCsv, notify]);

  const { xLabels, yLabels, xAxisName, yAxisName } = useMemo(
    () => resolveEffectiveMapAxes(selectedMap),
    [selectedMap]
  );

  const interpolationAxes = useMemo(() => {
    if (!selectedMap) return { x: null, y: null };
    return { x: selectedMap.x_axis?.values ?? null, y: selectedMap.y_axis?.values ?? null };
  }, [selectedMap]);

  const handleSelectRange = (start: number, end: number) => setSelectedRange({ start, end });

  const handleJumpToWaveform = useCallback(
    (startAddr: number, endAddr: number) => {
      setSelectedRange({ start: startAddr, end: endAddr });
      setLayoutPreset('full_waveform');
      handleOpenWaveformTab();
    },
    [handleOpenWaveformTab]
  );

  useEffect(() => {
    if (!isDesktop) return;
    if (maps.length === 0 && diffRegions.length === 0 && selectedMapId === null) return;
    void emitWorkspaceSyncEvent({
      type: 'workspace-snapshot',
      maps,
      selectedMapId,
      diffs: diffRegions,
    });
  }, [isDesktop, maps, selectedMapId, diffRegions]);

  useEffect(() => {
    if (!isDesktop || romRevision === 0) return;
    if (remoteRomSyncRef.current !== null && romRevision <= remoteRomSyncRef.current) {
      return;
    }
    void emitWorkspaceSyncEvent({ type: 'rom-updated', activeDocId, revision: romRevision });
  }, [isDesktop, romRevision, activeDocId]);

  useEffect(() => {
    const unsub = subscribeWorkspaceSyncEvents((ev) => {
      if (ev.type === 'request-snapshot') {
        const st = useMapStore.getState();
        void emitWorkspaceSyncEvent({
          type: 'workspace-snapshot',
          maps: st.maps,
          selectedMapId: st.selectedMapId,
          diffs: diffRegions,
        });
      } else if (ev.type === 'add-maps') {
        addMaps(ev.maps);
        if (ev.selectFirst && ev.maps.length > 0) {
          selectMap(ev.maps[0].id);
          syncMapTab(ev.maps[0], 'map-table');
        }
      } else if (ev.type === 'select-map') {
        selectMap(ev.mapId);
        const found = useMapStore.getState().maps.find((m) => m.id === ev.mapId);
        if (found) syncMapTab(found, 'map-table');
      } else if (ev.type === 'update-map-scaling') {
        const target = useMapStore.getState().maps.find((m) => m.id === ev.mapId);
        if (target) {
          void updateMapDef({ ...target, scaling: { ...target.scaling, equation: ev.equation } });
        }
      } else if (ev.type === 'jump-waveform') {
        handleJumpToWaveform(ev.startAddr, ev.endAddr);
      } else if (ev.type === 'diffs-updated') {
        setDiffRegions(ev.diffs);
      } else if (ev.type === 'rom-updated') {
        if (isDesktopApp()) {
          remoteRomSyncRef.current = useMapStore.getState().romRevision + 1;
          void refreshRomSession();
        }
        if (ev.checksumOk !== undefined) {
          useMapStore.getState().setChecksumStatus(ev.checksumOk ? 'valid' : 'invalid');
        }
      }
    });
    return unsub;
  }, [addMaps, selectMap, syncMapTab, updateMapDef, handleJumpToWaveform, diffRegions, refreshRomSession]);

  const handleJumpToHex = useCallback(
    (address: number) => {
      setHexJumpAddress(address);
      openTab({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
    },
    [openTab]
  );

  const handleCreateMapFromHex = useCallback(
    (startAddress: number, byteLength: number, hint?: HexCreateMapHint) => {
      const dtype = hint?.dtype ?? 'u8';
      const endian = hint?.endian ?? 'big';
      const elemBytes = dtype === 'f32' || dtype === 'u32' || dtype === 'i32' ? 4 : dtype === 'u16' || dtype === 'i16' ? 2 : 1;
      const elemCount = Math.max(1, Math.floor(byteLength / elemBytes));
      const cols = Math.min(16, elemCount);
      const rows = Math.max(1, Math.floor(elemCount / cols));
      const factor = hint?.factor !== undefined && Number.isFinite(hint.factor) ? hint.factor : 1;
      const offset = hint?.offset !== undefined && Number.isFinite(hint.offset) ? hint.offset : 0;
      let equation = 'X';
      if (factor !== 1 && offset !== 0) {
        equation = offset >= 0 ? `X * ${factor} + ${offset}` : `X * ${factor} - ${Math.abs(offset)}`;
      } else if (factor !== 1) {
        equation = `X * ${factor}`;
      } else if (offset !== 0) {
        equation = offset >= 0 ? `X + ${offset}` : `X - ${Math.abs(offset)}`;
      }
      const decimals = dtype === 'f32' || factor !== 1 || !Number.isInteger(offset) ? 2 : 0;
      setMapPropsModal({
        open: true,
        mode: 'create',
        preset: rows === 1 && cols === 1 ? 'scalar' : 'table',
        map: {
          id: `map_hex_${startAddress.toString(16)}`,
          name: `Hex Selection @ 0x${startAddress.toString(16).toUpperCase()}`,
          category: 'Custom Tables',
          origin: 'custom',
          address: startAddress,
          rows,
          cols,
          dtype,
          endian,
          scaling: { equation, unit: 'raw', decimals },
        },
      });
    },
    []
  );

  const handleExtractMap = () => {
    if (!selectedRange) return;
    const length = selectedRange.end - selectedRange.start;
    const cols = waveformPitch > 0 ? waveformPitch : 16;
    const stepBytes = waveformIs16Bit ? 2 : 1;
    const rows = Math.max(1, Math.floor(Math.floor(length / stepBytes) / cols));
    const newMapId = `map_custom_${Date.now()}`;
    const newMap: MapDef = {
      id: newMapId,
      name: `Candidate Map (0x${selectedRange.start.toString(16).toUpperCase()})`,
      category: 'Discovered',
      origin: 'custom',
      address: selectedRange.start,
      rows,
      cols,
      dtype: waveformIs16Bit ? 'u16' : 'u8',
      endian: waveformIsBigEndian ? 'big' : 'little',
      scaling: { equation: 'X', unit: 'raw', decimals: 0 },
    };
    addMaps([newMap]);
    selectMap(newMapId);
    syncMapTab(newMap, 'map-table');
    setLayoutPreset('standard');
  };

  const handleExtractDiffRegion = useCallback(
    async (region: DiffRegion) => {
      const mapDef: MapDef = {
        ...(await bridgeConvertDiffToMap(region)),
        origin: 'custom',
      };
      addMaps([mapDef]);
      selectMap(mapDef.id);
      syncMapTab(mapDef, 'map-table');
      setLayoutPreset('standard');
    },
    [addMaps, selectMap, syncMapTab]
  );

  const handleExtractAllDiffTables = useCallback(
    async (regions: DiffRegion[]) => {
      const newMaps: MapDef[] = [];
      for (const r of regions) {
        newMaps.push({
          ...(await bridgeConvertDiffToMap(r)),
          origin: 'custom',
        });
      }
      addMaps(newMaps);
      if (newMaps.length > 0) {
        selectMap(newMaps[0].id);
        syncMapTab(newMaps[0], 'map-table');
        setLayoutPreset('standard');
      }
    },
    [addMaps, selectMap, syncMapTab]
  );

  const handleRunScanner = useCallback(async () => {
    if (!hasRom) return;
    const seq = ++scannerOpSeqRef.current;
    const expectedDoc = activeDocId;
    const expectedRev = romRevision;
    setIsScanning(true);
    setScanProgress({ stage: 'starting', percent: 5, message: 'Scanning ROM heuristics' });
    closeOverlayDrawersIfCompact();
    setRightPanel('scanner');
    setFocusedRailItem('scanner');
    try {
      const minConfidence =
        scannerSensitivity === 'strict' ? 85 : scannerSensitivity === 'aggressive' ? 50 : 70;
      const results = await bridgeScanRomHeuristics(romData, minConfidence);
      const cur = useMapStore.getState();
      if (
        seq !== scannerOpSeqRef.current ||
        cur.activeDocId !== expectedDoc ||
        cur.romRevision !== expectedRev
      ) {
        return;
      }
      setDetectedCandidates(results);
      setScanProgress({
        stage: 'complete',
        percent: 100,
        message: `Found ${results.length} candidate(s)`,
      });
    } catch (err) {
      if (seq !== scannerOpSeqRef.current) return;
      console.error('Scan heuristics failed:', err);
      setScanProgress(null);
    } finally {
      if (seq === scannerOpSeqRef.current) setIsScanning(false);
    }
  }, [hasRom, activeDocId, romRevision, romData, scannerSensitivity, closeOverlayDrawersIfCompact, setRightPanel]);

  const handleVbfLoadRom = useCallback(
    async (bytes: Uint8Array, baseAddress: number) => {
      await loadRomBuffer(bytes, undefined, { label: 'VBF Segment' });
      useMapStore.getState().setRomBaseAddress(baseAddress);
    },
    [loadRomBuffer]
  );

  const handleRunWindowScanner = useCallback(async () => {
    if (!hasRom) {
      setWindowScanError('Load a ROM first.');
      return;
    }
    const seq = ++scannerOpSeqRef.current;
    const expectedDoc = activeDocId;
    const expectedRev = romRevision;
    setIsWindowScanning(true);
    setWindowScanError(null);
    try {
      const results = await bridgeScanRomHeuristicWindows(romData, [16, 12, 8], 6, 16, true);
      const cur = useMapStore.getState();
      if (
        seq !== scannerOpSeqRef.current ||
        cur.activeDocId !== expectedDoc ||
        cur.romRevision !== expectedRev
      ) {
        return;
      }
      if (results === null) {
        setWindowScanError('Window scan requires the desktop application.');
        setWindowCandidates([]);
        return;
      }
      setWindowCandidates(results);
    } catch (err) {
      if (seq !== scannerOpSeqRef.current) return;
      setWindowScanError(err instanceof Error ? err.message : String(err));
      setWindowCandidates([]);
    } finally {
      if (seq === scannerOpSeqRef.current) setIsWindowScanning(false);
    }
  }, [hasRom, activeDocId, romRevision, romData]);

  const handleLoadCandidate = useCallback(
    (candidate: DetectedMapCandidate) => {
      const rawHint = (candidate.category_hint || 'Discovered').trim() || 'Discovered';
      const category = rawHint.startsWith('Auto-Detected')
        ? rawHint
        : `Auto-Detected / ${rawHint}`;
      const mapDef: MapDef = {
        id: candidate.id,
        name: candidate.name_hint,
        category,
        origin: 'blind_scan',
        address: candidate.start_addr,
        rows: candidate.rows,
        cols: candidate.cols,
        dtype: candidate.dtype,
        endian: candidate.endian,
        scaling: { equation: 'X', unit: 'raw', decimals: 1 },
      };
      addMaps([mapDef]);
      selectMap(mapDef.id);
      syncMapTab(mapDef, 'map-table');
      setLayoutPreset('standard');
    },
    [addMaps, selectMap, syncMapTab]
  );

  const handleQuickDiff = useCallback(async () => {
    handleOpenDiff();
  }, [handleOpenDiff]);

  const handleLayoutChange = useCallback(
    (layout: string) => {
      const l = layout.toLowerCase().replace('-', '_');
      if (l === 'waveform' || l === 'full_waveform') {
        setLayoutPreset('full_waveform');
        handleOpenWaveformTab();
        return;
      }
      if (l === 'memory_map') {
        setLayoutPreset('memory_map');
        handleOpenMemoryMapTab();
        return;
      }
      // When currently viewing tool:hex, tool:waveform, or tool:memory-map, switch back to a map tab or close the tool tab
      if (
        activeTab?.kind === 'hex' ||
        activeTab?.kind === 'waveform' ||
        activeTab?.kind === 'memory-map'
      ) {
        const mapTab = tabs.find((t) => t.kind.startsWith('map-'));
        if (mapTab) {
          activateTab(mapTab.id);
        } else {
          closeTab(activeTab.id);
        }
      }
      if (l === 'table' || l === 'standard') {
        setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
        setLayoutPreset('standard');
        if (activeTab?.kind.startsWith('map-')) setTabKind(activeTab.id, 'map-table');
        if (selectedMap) syncMapTab(selectedMap, 'map-table', true);
      } else if (l === 'split' || l === 'split_3d') {
        setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
        setLayoutPreset('split_3d');
        if (activeTab?.kind.startsWith('map-')) setTabKind(activeTab.id, 'map-split');
        if (selectedMap) syncMapTab(selectedMap, 'map-split', true);
      } else if (l === 'split_waveform') {
        setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
        setLayoutPreset('split_waveform');
        if (activeTab?.kind.startsWith('map-')) setTabKind(activeTab.id, 'map-table');
        if (selectedMap) syncMapTab(selectedMap, 'map-table', true);
      } else if (l === 'surface3d' || l === 'full_3d') {
        setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
        setLayoutPreset('full_3d');
        if (activeTab?.kind.startsWith('map-')) setTabKind(activeTab.id, 'map-3d');
        if (selectedMap) syncMapTab(selectedMap, 'map-3d', true);
      }
    },
    [activeTab, tabs, activateTab, closeTab, selectedMap, setTabKind, syncMapTab, handleOpenWaveformTab]
  );

  const handleDisplayModeChange = useCallback((mode: string) => {
    const m = mode.toLowerCase();
    if (m === 'eng' || m === 'engineering') setDisplayMode('engineering');
    else if (m === 'hex' || m === 'raw_hex') setDisplayMode('raw_hex');
    else if (m === 'dec' || m === 'raw_dec') setDisplayMode('raw_dec');
    else if (m === 'delta') setDisplayMode('delta');
    else if (m === 'pct-delta' || m === 'pct_delta' || m === 'percent_delta')
      setDisplayMode('percent_delta');
  }, []);

  const handlePaletteChange = useCallback((pal: string) => {
    const p = pal.toLowerCase();
    if (p === 'thermal') setPalette('thermal');
    else if (p === 'spectrum') setPalette('spectrum');
    else if (p === 'mono' || p === 'monochrome') setPalette('monochrome');
    else setPalette('classic');
  }, []);

  const handleRevertToOriginal = useCallback(
    async (selection?: SelectionRange | null) => {
      if (!selectedMap) {
        notify('Select a map table first.');
        return;
      }
      const reverted = await revertMapToOriginal(selectedMap, selection ?? null);
      notify(
        reverted
          ? selection
            ? 'Reverted selected cells to stock baseline'
            : `Reverted ${selectedMap.name} to stock baseline`
          : 'Cells already match stock baseline'
      );
    },
    [selectedMap, revertMapToOriginal, notify]
  );

  const handleOpenRecentRom = useCallback(
    async (entryId: string) => {
      const rec = recentRoms.find((r) => r.id === entryId);
      if (!rec) return;
      const openDoc = romDocuments.find(
        (d) =>
          (rec.filePath && d.file_path === rec.filePath) ||
          (rec.sha256 && d.sha256 === rec.sha256)
      );
      if (openDoc) {
        await switchRomDocument(openDoc.id);
        notify(`Switched to ${openDoc.label}`);
        return;
      }
      if (isDesktopApp() && rec.filePath) {
        await openRomDocumentFile(rec.filePath, { label: rec.label });
        notify(`Re-opened ${rec.label}`);
        return;
      }
      notify(`Select "${rec.label}" again via Open ROM (Ctrl+O) in Web mode.`);
      binFileInputRef.current?.click();
    },
    [recentRoms, romDocuments, switchRomDocument, openRomDocumentFile, notify]
  );

  const runTableAction = useCallback(
    (fn: (handle: HeatmapTableHandle) => void) => {
      const handle = heatmapActionRef.current;
      if (!handle) {
        notify('Focus an open 2D map table to run table edit commands.');
        return;
      }
      fn(handle);
    },
    [notify]
  );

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
    onCloseActiveTab: () => {
      if (activeTabId) handleCloseWorkspaceTab(activeTabId);
    },
    onSmartImport: () => smartImportFileInputRef.current?.click(),
  });

  const paletteActions = useMemo<CommandPaletteAction[]>(
    () =>
      buildCommandPaletteActions({
        hasRom,
        selectedMap,
        undoStatus,
        splitTabId,
        mapsCount: maps.length,
        theme,
        onSmartImport: () => smartImportFileInputRef.current?.click(),
        onOpenRom: () => binFileInputRef.current?.click(),
        onOpenRomTab: () => openDocFileInputRef.current?.click(),
        onSaveRom: (saveAs) => void handleSaveRom(saveAs),
        onCreateMap: () =>
          setMapPropsModal({ open: true, mode: 'create', map: null, preset: 'table' }),
        onRevertToOriginal: () => void handleRevertToOriginal(null),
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
      handleToggleSplitView,
      handleRunScanner,
      handleOpenWorkbench,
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

  const menuCallbacks: MenuBarCallbacks = {
    onSmartImport: () => smartImportFileInputRef.current?.click(),
    onOpenRom: () => binFileInputRef.current?.click(),
    onOpenRecent: (id) => void handleOpenRecentRom(id),
    onClearRecentRoms: () => {
      clearRecentRoms();
      notify('Cleared recent ROM list');
    },
    onReferenceSlot: handleOpenDiff,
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
    onRollbackProject: () => void handleRevertToOriginal(null),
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
    onCellMath: () => runTableAction((h) => h.openMathDialog()),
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
    onQuickDiff: handleQuickDiff,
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
    onConnectEcu: () => connectEcu(),
    onDisconnectEcu: () => disconnectEcu(),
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
      void openToolOrFloating('flash', () => setIsFlashPanelOpen(true));
    },
    onReadFlash: () => {
      setFocusedRailItem('flash');
      closeOverlayDrawersIfCompact();
      void openToolOrFloating('flash', () => setIsFlashPanelOpen(true));
    },
    onWriteFlash: () => {
      setFocusedRailItem('flash');
      closeOverlayDrawersIfCompact();
      void openToolOrFloating('flash', () => setIsFlashPanelOpen(true));
    },
    onOpenCatalogue: () => void openToolOrFloating('catalogue', () => setIsCatalogueOpen(true)),
    onOpenWorkbench: handleOpenWorkbench,
  };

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
      {isWindowDragActive && (
        <div
          data-testid="window-smart-drop-overlay"
          className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center border-2 border-dashed border-kiviAccent bg-kiviBg/85"
        >
          <div className="rounded-xl border border-kiviAccent/50 bg-kiviSurface px-6 py-4 text-center shadow-2xl">
            <p className="text-sm font-semibold text-kiviInk">
              Drop ECU Files to Smart Import
            </p>
            <p className="mt-1 text-xs text-kiviSecondary">
              Auto-detects ROM binaries, XDF/A2L/DAMOS/KP/INI definitions, OLS/kiviproj bundles, and CSV logs
            </p>
          </div>
        </div>
      )}
      <input
        type="file"
        multiple
        ref={smartImportFileInputRef}
        onChange={handleSmartImportInputSelected}
        accept=".bin,.rom,.hex,.ihx,.s19,.s28,.s37,.srec,.mot,.xdf,.a2l,.asap2,.dam,.damos,.kp,.ols,.xml,.ini,.vbf,.sgo,.frf,.odx,.pdx,.kiviproj,.csv"
        className="hidden"
      />
      <input
        type="file"
        ref={binFileInputRef}
        onChange={handleBinFileSelected}
        accept=".bin,.rom,.hex,.s19,.srec"
        className="hidden"
      />
      <input
        type="file"
        ref={openDocFileInputRef}
        onChange={handleOpenMultiRomSelected}
        accept=".bin,.rom,.hex,.s19,.srec"
        className="hidden"
      />
      <input
        type="file"
        ref={xdfFileInputRef}
        onChange={handleXdfFileSelected}
        accept=".xdf,.xml"
        className="hidden"
      />
      <input
        type="file"
        ref={importDefInputRef}
        onChange={handleImportDefFileSelected}
        accept=".json,.kivi.json,.xdf,.xml"
        className="hidden"
      />
      <input
        type="file"
        ref={kiviProjFileInputRef}
        onChange={handleKiviProjFileSelected}
        accept=".kiviproj,.json"
        className="hidden"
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

      {((updateStatus === 'available' && !updateBannerDismissed) ||
        updateStatus === 'ready-to-restart') &&
        updateInfo && (
          <div
            role="status"
            aria-live="polite"
            className="kivi-anim-reveal flex flex-wrap items-center justify-between gap-2 border-b border-kiviAccent/30 bg-kiviAccent/10 px-4 py-1 text-xs text-kiviInk"
          >
            <span>
              {updateStatus === 'ready-to-restart'
                ? `kiviTuner v${updateInfo.latestVersion} is ready. Restart to finish updating.`
                : `New kiviTuner release available: v${updateInfo.latestVersion} (installed v${updateInfo.currentVersion}).`}
            </span>
            <div className="flex items-center gap-2">
              {updateStatus === 'available' ? (
                <button
                  type="button"
                  onClick={() => {
                    openUpdateModal();
                    void downloadAndInstallUpdate();
                  }}
                  className="rounded bg-kiviAccent px-2.5 py-0.5 text-[11px] font-semibold text-kiviAccentFg hover:opacity-90"
                >
                  Update &amp; Download
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void restartToApplyUpdate()}
                  className="rounded bg-emerald-600 px-2.5 py-0.5 text-[11px] font-semibold text-white hover:opacity-90"
                >
                  Restart Now
                </button>
              )}
              <button
                type="button"
                onClick={openUpdateModal}
                className="text-[11px] font-medium text-kiviAccent hover:underline"
              >
                Details
              </button>
              <button
                type="button"
                onClick={dismissUpdateBanner}
                className="text-[11px] text-kiviMuted hover:text-kiviInk"
              >
                Later
              </button>
            </div>
          </div>
        )}

      {appNotice && (
        <div
          data-testid="app-notice-banner"
          data-tone={appNotice.tone}
          role="status"
          aria-live="polite"
          className={`kivi-anim-reveal flex items-center justify-between border-b px-4 py-1 text-xs ${
            appNotice.tone === 'success'
              ? 'border-kiviGreen/35 bg-kiviGreen/10 text-kiviGreen'
              : appNotice.tone === 'warning'
                ? 'border-kiviWarn/35 bg-kiviWarn/10 text-kiviWarn'
                : 'border-kiviAccent/30 bg-kiviAccent/10 text-kiviAccent'
          }`}
        >
          <span>{appNotice.message}</span>
          <button
            type="button"
            onClick={() => setAppNotice(null)}
            className="text-[11px] font-medium hover:underline"
          >
            Dismiss
          </button>
        </div>
      )}

      <div
        ref={workspaceRowRef}
        className="relative flex min-h-0 flex-1 overflow-hidden bg-kiviBg"
      >
        {drawerBackdropPresence.mounted && (
          <div
            aria-hidden="true"
            onClick={() => {
              setShowMapTree(false);
              handleCloseRightPanel();
            }}
            className={`absolute inset-0 md:left-11 z-30 bg-slate-950/35 lg:hidden ${
              drawerBackdropPresence.state === 'closing'
                ? 'kivi-anim-backdrop-out'
                : 'kivi-anim-backdrop-in'
            }`}
          />
        )}

        <ActivityRail
          showMapTree={showMapTree}
          onToggleMapTree={handleToggleMapTree}
          showInspector={showInspector}
          onToggleInspector={handleToggleInspector}
          isScannerOpen={isScannerDrawerOpen}
          onToggleScanner={handleToggleScanner}
          activeTabKind={activeTab?.kind ?? null}
          activeRailItem={activeRailItem}
          isWorkbenchOpen={isWorkbenchOpen}
          isFlashPanelOpen={isFlashPanelOpen}
          isDiffModalOpen={isDiffModalOpen}
          isCommandPaletteOpen={isCommandPaletteOpen}
          onOpenHex={handleOpenHexTab}
          onOpenWaveform={handleOpenWaveformTab}
          onOpenMemoryMap={handleOpenMemoryMapTab}
          onOpenWorkbench={() =>
            isWorkbenchOpen ? setIsWorkbenchOpen(false) : handleOpenWorkbench()
          }
          onOpenFlash={() => {
            if (isFlashPanelOpen) {
              setIsFlashPanelOpen(false);
            } else {
              setFocusedRailItem('flash');
              closeOverlayDrawersIfCompact();
              void openToolOrFloating('flash', () => setIsFlashPanelOpen(true));
            }
          }}
          onOpenDiff={() => (isDiffModalOpen ? setIsDiffModalOpen(false) : handleOpenDiff())}
          onOpenCommandPalette={() =>
            setIsCommandPaletteOpen((prev) => {
              const next = !prev;
              if (next) {
                setFocusedRailItem('palette');
                closeOverlayDrawersIfCompact();
              }
              return next;
            })
          }
          theme={theme}
          onToggleTheme={() => toggleTheme()}
        />

        {mapTreePresence.mounted && (
          <MapTreeSidebar
            animState={mapTreePresence.state}
            desktopWidth={clampedPanels.explorerWidth}
            isResizing={isResizingExplorer}
            suppressAnimation={isViewportResizing}
            collapsePreview={explorerCollapsePreview}
            totalMaps={totalMaps}
            mapsCount={maps.length}
            mapFilter={mapFilter}
            onChangeMapFilter={setMapFilter}
            mapTree={mapTree}
            selectedMapId={selectedMapId}
            onSelectMap={handleSelectMap}
            onOpenMapInSplit={handleOpenMapInSplit}
            onCreateMap={() =>
              setMapPropsModal({ open: true, mode: 'create', map: null, preset: 'table' })
            }
            onEditMap={(map) => setMapPropsModal({ open: true, mode: 'edit', map })}
            onDeleteMap={(id) => deleteMapDef(id)}
            onClearBlindMaps={() => {
              clearMapsBySource('blind_scan');
              notify('Hapus seluruh hasil Blind Scan dari Map Explorer selesai.');
            }}
            potentialMaps={detectedCandidates}
            onInspectPotentialInHex={handleJumpToHex}
            onPromotePotentialMap={handleLoadCandidate}
            onClose={() => setShowMapTree(false)}
          />
        )}

        {showMapTree && mapTreePresence.state !== 'closing' && (
          <SplitResizeHandle
            orientation="vertical"
            ariaLabel="Resize Map Explorer sidebar"
            testId="resize-handle-explorer"
            className="hidden lg:flex"
            collapseWarning={explorerCollapsePreview}
            onDragStart={() => {
              const row = workspaceRowRef.current;
              const aside = row?.querySelector<HTMLElement>('[data-testid="drawer-map-explorer"]');
              if (aside) explorerOriginXRef.current = aside.getBoundingClientRect().left;
              explorerCollapseRef.current = false;
              setExplorerCollapsePreview(false);
              setIsResizingExplorer(true);
            }}
            onDragMove={(clientX) => {
              const outcome = computePanelResize({
                rawWidth: clientX - explorerOriginXRef.current,
                minWidth: EXPLORER_MIN_W,
                maxWidth: clampedPanels.explorerMaxAllowed,
                collapseThreshold: EXPLORER_COLLAPSE_THRESHOLD,
                minPreviewWidth: 96,
              });
              explorerCollapseRef.current = outcome.willCollapse;
              setExplorerCollapsePreview(outcome.willCollapse);
              setExplorerWidth(outcome.width);
            }}
            onDragEnd={() => {
              setIsResizingExplorer(false);
              if (explorerCollapseRef.current) {
                explorerCollapseRef.current = false;
                setShowMapTree(false);
                setFocusedRailItem((cur) => (cur === 'maps' ? null : cur));
              } else {
                setExplorerCollapsePreview(false);
              }
            }}
            onStep={(delta) =>
              setExplorerWidth((w) =>
                Math.max(EXPLORER_MIN_W, Math.min(clampedPanels.explorerMaxAllowed, w + delta))
              )
            }
            onReset={() => setExplorerWidth(EXPLORER_DEFAULT_W)}
          />
        )}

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

        {activeRightPanel !== null && rightDockAnimState !== 'closing' && (
          <SplitResizeHandle
            orientation="vertical"
            ariaLabel="Resize right dock panel"
            testId="resize-handle-right-dock"
            className="hidden lg:flex"
            collapseWarning={rightDockCollapsePreview}
            onDragStart={() => {
              const row = workspaceRowRef.current;
              const aside = row?.querySelector<HTMLElement>(
                '[data-testid="drawer-inspector"], [data-testid="drawer-scanner"]'
              );
              rightDockOriginXRef.current = aside
                ? aside.getBoundingClientRect().right
                : row?.getBoundingClientRect().right ?? window.innerWidth;
              rightDockCollapseRef.current = false;
              setRightDockCollapsePreview(false);
              setIsResizingRightDock(true);
            }}
            onDragMove={(clientX) => {
              const outcome = computePanelResize({
                rawWidth: rightDockOriginXRef.current - clientX,
                minWidth: RIGHT_DOCK_MIN_W,
                maxWidth: clampedPanels.rightMaxAllowed,
                collapseThreshold: RIGHT_DOCK_COLLAPSE_THRESHOLD,
                minPreviewWidth: 108,
              });
              rightDockCollapseRef.current = outcome.willCollapse;
              setRightDockCollapsePreview(outcome.willCollapse);
              setRightDockWidth(outcome.width);
            }}
            onDragEnd={() => {
              setIsResizingRightDock(false);
              if (rightDockCollapseRef.current) {
                rightDockCollapseRef.current = false;
                handleCloseRightPanel();
              } else {
                setRightDockCollapsePreview(false);
              }
            }}
            onStep={(delta) =>
              setRightDockWidth((w) =>
                Math.max(RIGHT_DOCK_MIN_W, Math.min(clampedPanels.rightMaxAllowed, w - delta))
              )
            }
            onReset={() => setRightDockWidth(RIGHT_DOCK_DEFAULT_W)}
          />
        )}

        {rightDockPresence.mounted && displayedRightPanel === 'scanner' && (
          <ScannerDrawer
            isOpen={activeRightPanel === 'scanner'}
            animState={rightDockAnimState}
            desktopWidth={clampedPanels.rightWidth}
            isResizing={isResizingRightDock}
            suppressAnimation={isViewportResizing}
            collapsePreview={rightDockCollapsePreview}
            onClose={handleCloseRightPanel}
            isDesktop={isDesktop}
            romData={romData}
            scannerSensitivity={scannerSensitivity}
            onChangeSensitivity={setScannerSensitivity}
            isScanning={isScanning}
            onRunScanner={handleRunScanner}
            scanProgress={scanProgress}
            hasRomData={hasRom}
            isWindowScanning={isWindowScanning}
            onRunWindowScanner={() => void handleRunWindowScanner()}
            windowScanError={windowScanError}
            windowCandidates={windowCandidates}
            detectedCandidates={detectedCandidates}
            onLoadCandidate={handleLoadCandidate}
            onAddMaps={(newMaps, selectFirst) => {
              addMaps(newMaps);
              if (selectFirst && newMaps.length > 0) {
                selectMap(newMaps[0].id);
                syncMapTab(newMaps[0], 'map-table');
              }
            }}
            onJumpToWaveform={handleJumpToWaveform}
          />
        )}

        {rightDockPresence.mounted && displayedRightPanel === 'inspector' && (
          <InspectorSidebar
            animState={rightDockAnimState}
            desktopWidth={clampedPanels.rightWidth}
            isResizing={isResizingRightDock}
            suppressAnimation={isViewportResizing}
            collapsePreview={rightDockCollapsePreview}
            selectedRange={selectedRange}
            waveformPitch={waveformPitch}
            onExtractMap={handleExtractMap}
            checksumStatus={checksumStatus}
            checksumAlgorithmName={checksumAlgorithmName}
            checksumNotice={checksumNotice}
            onFixChecksum={() => fixChecksum()}
            romLoaded={hasRom}
            romSize={romSize}
            romLabel={activeDocLabel}
            hashes={hashes}
            undoStatus={undoStatus}
            selectedMap={selectedMap}
            onEditMapProperties={(map) =>
              setMapPropsModal({ open: true, mode: 'edit', map })
            }
            onViewInHex={handleJumpToHex}
            onRevertMapToOriginal={() => void handleRevertToOriginal(null)}
            onOpenMultiRomCompare={() => setIsMultiRomCompareOpen(true)}
            onExportKiviProject={() => void handleExportKiviProject()}
            onImportKiviProject={() => kiviProjFileInputRef.current?.click()}
            onClose={handleCloseRightPanel}
          />
        )}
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

      {detachedTabs.map((tab, idx) => (
        <DetachedWorkspaceWindow
          key={tab.id}
          tab={tab}
          cascadeIndex={idx}
          mapDef={tab.mapId ? maps.find((m) => m.id === tab.mapId) : undefined}
          displayMode={displayMode}
          onCellDisplayModeChange={setDisplayMode}
          palette={palette}
          onPaletteChange={setPalette}
          hexMarks={hexMarks}
          hexJumpAddress={hexJumpAddress}
          onCreateMapFromHex={handleCreateMapFromHex}
          onPatchByte={(offset, value) =>
            patchRomBytes([{ offset, bytes: [value] }], `Hex edit 0x${offset.toString(16).toUpperCase()}`)
          }
          waveformPitch={waveformPitch}
          onWaveformPitchChange={setWaveformPitch}
          waveformIs16Bit={waveformIs16Bit}
          waveformIsBigEndian={waveformIsBigEndian}
          diffRegions={diffRegions}
          detectedCandidates={detectedCandidates}
          onSelectWaveformRange={handleSelectRange}
          onJumpToWaveform={handleJumpToWaveform}
          onRevertToOriginal={(targetMap, sel) =>
            void revertMapToOriginal(targetMap, sel ?? null)
          }
          onEditMapProperties={(targetMap) =>
            setMapPropsModal({ open: true, mode: 'edit', map: targetMap })
          }
          onSetKind={setDetachedTabKind}
          onDock={(id) => {
            dockTab(id);
            const docked = detachedTabs.find((d) => d.id === id);
            if (docked?.kind === 'map-table' || docked?.kind === 'map-3d' || docked?.kind === 'map-split') {
              setLayoutPreset(
                docked.kind === 'map-3d'
                  ? 'full_3d'
                  : docked.kind === 'map-split'
                    ? 'split_3d'
                    : 'standard'
              );
              if (docked.mapId) selectMap(docked.mapId);
            } else if (docked?.kind === 'waveform') {
              setLayoutPreset('full_waveform');
            }
          }}
          onClose={closeDetachedTab}
        />
      ))}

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
        {isCatalogueOpen && (
          <CataloguePanel isOpen={isCatalogueOpen} onClose={() => setIsCatalogueOpen(false)} />
        )}
        {isFlashPanelOpen && (
          <FlashPanel
            isOpen={isFlashPanelOpen}
            onClose={() => setIsFlashPanelOpen(false)}
            rom={romData}
            onDumped={async (bytes, baseAddress) => {
              await loadRomBuffer(bytes, undefined, {
                label: `ECU Dump @ 0x${baseAddress.toString(16).toUpperCase()}`,
              });
              useMapStore.getState().setRomBaseAddress(baseAddress);
            }}
          />
        )}
        {isDiffModalOpen && (
          <BinDiffModal
            isOpen={isDiffModalOpen}
            onClose={() => setIsDiffModalOpen(false)}
            baseRom={romData}
            currentDiffs={diffRegions}
            onDiffsChange={setDiffRegions}
            onJumpToWaveform={handleJumpToWaveform}
            onExtractMap={handleExtractDiffRegion}
            onExtractAllTables={handleExtractAllDiffTables}
            onVbfLoadRom={handleVbfLoadRom}
          />
        )}
        {isMultiRomCompareOpen && (
          <MultiRomCompareModal
            isOpen={isMultiRomCompareOpen}
            onClose={() => setIsMultiRomCompareOpen(false)}
            selectedMap={selectedMap}
            onOpenExtraRom={() => openDocFileInputRef.current?.click()}
            onCopied={(msg) => notify(msg)}
          />
        )}
        {pendingExportSave && (
          <ExportChecksumModal
            isOpen={Boolean(pendingExportSave)}
            filename={activeDocLabel ? `edited_${activeDocLabel}` : 'kivituner_modified.bin'}
            assessment={exportChecksumAssessment}
            busyAction={exportBusyAction}
            errorMsg={exportGuardError}
            onVerifyChecksum={() => {
              setExportGuardError(null);
              setExportBusyAction('verify');
              void verifyChecksum()
                .then((ok) => {
                  if (!ok) {
                    setExportGuardError(
                      'Verifikasi gagal atau layout checksum belum terdeteksi otomatis.'
                    );
                  }
                })
                .finally(() => setExportBusyAction(null));
            }}
            onFixAndExport={() => {
              const forcePicker = pendingExportSave.forcePicker;
              setExportGuardError(null);
              if (checksumStatus === 'valid') {
                setPendingExportSave(null);
                void executeSaveRomBytes(forcePicker, exportChecksumAssessment);
                return;
              }
              setExportBusyAction('fix');
              void fixChecksum()
                .then(async (ok) => {
                  if (!ok) {
                    setExportGuardError(
                      'Auto-repair checksum tidak menemukan layout bawaan. Buka Checksums Workbench untuk memilih algoritma/XDF checksum.'
                    );
                    return;
                  }
                  setPendingExportSave(null);
                  await executeSaveRomBytes(forcePicker);
                })
                .finally(() => setExportBusyAction(null));
            }}
            onExportAnyway={() => {
              const forcePicker = pendingExportSave.forcePicker;
              setPendingExportSave(null);
              void executeSaveRomBytes(forcePicker, exportChecksumAssessment);
            }}
            onOpenChecksumsWorkbench={() => {
              setPendingExportSave(null);
              handleOpenWorkbench();
            }}
            onCancel={() => {
              setPendingExportSave(null);
              setExportGuardError(null);
            }}
          />
        )}
        {isWorkbenchOpen && (
          <CalibrationWorkbenchModal
            isOpen={isWorkbenchOpen}
            onClose={() => setIsWorkbenchOpen(false)}
            rom={romData}
            romLoaded={hasRom}
            romSize={romSize}
            maps={maps}
            selectedMap={selectedMap ?? null}
            activeMatrix={activeMatrix}
            selection={tableSelection}
            onAddMaps={(newMaps, selectFirst) => {
              addMaps(newMaps);
              if (selectFirst && newMaps.length > 0) {
                handleSelectMap(newMaps[0].id);
              }
            }}
            onSelectMap={(mapId) => handleSelectMap(mapId)}
            onRomUpdated={async (nextRom, checksumOk) => {
              if (isDesktopApp() && hasRom && nextRom.length === romSize) {
                await refreshRomSession();
              } else if (!hasRom || nextRom.length !== romSize) {
                await loadRomBuffer(nextRom, undefined, { label: activeDocLabel });
              } else if (romData) {
                const writes: Array<{ offset: number; bytes: number[] }> = [];
                for (let i = 0; i < nextRom.length; i++) {
                  if (nextRom[i] !== romData[i]) {
                    writes.push({ offset: i, bytes: [nextRom[i]] });
                  }
                }
                if (writes.length > 0) {
                  await patchRomBytes(writes, 'Workbench Checksum Repair');
                }
              }
              if (checksumOk !== undefined) {
                useMapStore.getState().setChecksumStatus(checksumOk ? 'valid' : 'invalid');
              }
            }}
            onMatrixUpdated={async (mapDef, nextMatrix) => {
              await updateMatrix(mapDef, nextMatrix);
            }}
            onUpdateMapScaling={(mapId, equation) => {
              const target = maps.find((m) => m.id === mapId);
              if (target) {
                void updateMapDef({ ...target, scaling: { ...target.scaling, equation } });
              }
            }}
          />
        )}
        {mapPropsModal.open && (
          <MapPropertiesModal
            isOpen={mapPropsModal.open}
            onClose={() => setMapPropsModal((s) => ({ ...s, open: false }))}
            initialMap={mapPropsModal.map}
            mode={mapPropsModal.mode}
            createPresetType={mapPropsModal.preset}
            romSize={romSize}
            onSaveMap={async (mapDef) => {
              await updateMapDef(mapDef);
              selectMap(mapDef.id);
              syncMapTab(mapDef, 'map-table');
              setLayoutPreset('standard');
              notify(
                mapPropsModal.mode === 'edit'
                  ? `Updated ${mapDef.name}`
                  : `Added ${mapDef.name}`
              );
            }}
          />
        )}
        {isAboutOpen && (
          <AboutModal
            isOpen={isAboutOpen}
            onClose={() => setIsAboutOpen(false)}
            isDesktop={isDesktop}
            romLabel={activeDocLabel ?? 'None'}
            romSize={romSize}
            sha256={hashes?.sha256 ?? null}
            mapsCount={maps.length}
            checksumAlgorithmName={checksumAlgorithmName}
          />
        )}
        {isShortcutsOpen && (
          <ShortcutsModal isOpen={isShortcutsOpen} onClose={() => setIsShortcutsOpen(false)} />
        )}
        {isHowToUseOpen && (
          <HowToUseModal isOpen={isHowToUseOpen} onClose={() => setIsHowToUseOpen(false)} />
        )}
        {isAutoTuneReviewOpen && (
          <AutoTuneReviewModal
            isOpen={isAutoTuneReviewOpen}
            onClose={() => setIsAutoTuneReviewOpen(false)}
          />
        )}
        {isUpdateModalOpen && <UpdateModal />}
        {isTelemetryPanelOpen && (
          <TelemetryDevPanel onClose={() => toggleTelemetryPanel(false)} />
        )}
        {pendingSmartConfirm && (
          <SmartImportConfirmationModal
            isOpen={Boolean(pendingSmartConfirm)}
            fileName={pendingSmartConfirm.fileName}
            verdict={pendingSmartConfirm.verdict}
            busy={smartConfirmBusy}
            onCancel={() => {
              setPendingSmartConfirm(null);
              notify('Definition import cancelled; existing maps remain untouched.', 'info');
            }}
            onOpenScanner={() => {
              setPendingSmartConfirm(null);
              setRightPanel('scanner');
              setFocusedRailItem('scanner');
              if (hasRom) void handleRunScanner();
            }}
            onForceApply={() => {
              const forcedInputs = pendingSmartConfirm.inputs.map((inp) => ({
                ...inp,
                force_apply: true,
              }));
              setSmartConfirmBusy(true);
              void importSmartFiles(forcedInputs)
                .then(async (res) => {
                  setPendingSmartConfirm(null);
                  await handleApplySmartImportOutcome(res, forcedInputs);
                })
                .catch((err) => {
                  notify(
                    `Force import failed: ${err instanceof Error ? err.message : String(err)}`,
                    'warning'
                  );
                })
                .finally(() => setSmartConfirmBusy(false));
            }}
          />
        )}
      </Suspense>
    </div>
  );
};

export default App;
