import React, { Suspense, lazy, useCallback, useEffect, useMemo, useRef } from 'react';
import { useShallow } from 'zustand/react/shallow';
import { useMapStore } from './stores/useMapStore';
import { useTelemetryStore } from './stores/useTelemetryStore';
import { useThemeStore, applyThemeToDocument } from './stores/useThemeStore';
import { useWorkspaceTabsStore } from './stores/useWorkspaceTabsStore';
import { useUpdateStore } from './stores/useUpdateStore';
import {
  classifyMapSource,
  formatScalarWriteErrorMessage,
  type HeatmapTableHandle,
} from './components/editor';
import { KiviMenuBar } from './components/layout';
import { openToolOrFloating, popOutWorkspaceTab } from './components/layout/toolWindowRegistry';
import { formatMapDiagnosticNotice, resolveEffectiveMapAxes } from './lib/matrixRom';
import { useAppWorkspaceNavigation } from './hooks/useAppWorkspaceNavigation';
import { useAppDocumentActionsBridge } from './hooks/useAppDocumentActionsBridge';
import { useAppModalState } from './hooks/useAppModalState';
import { useAppDockLayout } from './hooks/useAppDockLayout';
import { useAppRomSyncEffects } from './hooks/useAppRomSyncEffects';
import { useAppCommandAndMenu } from './hooks/useAppCommandAndMenu';
import { useWorkspacePersistence } from './hooks/useWorkspacePersistence';
import { getDesktopWindowCornerClass, useDesktopWindowFrame } from './hooks/useDesktopWindowFrame';
import { WorkspaceViewport } from './components/workspace/WorkspaceViewport';
import { StatusBar } from './components/workspace/StatusBar';
import { WorkspaceTabBar } from './components/workspace/WorkspaceTabBar';
import { MobileBottomNav } from './components/workspace/ActivityRail';
import { CommandPalette } from './components/workspace/CommandPalette';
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
    mapsRevision,
    undoStatus,
    romDocuments,
    activeDocId,
    activeMatrix,
    engineeringMatrix,
    baseMatrix,
    rawMatrix,
    matrixConversionError,
    isDesktop,
    checksumStatus,
    checksumAlgorithmName,
    checksumNotice,
    checksumCoverage,
    flasherMayBeRequired,
    recentRoms,
    mapFilter,
    xdfChecksums,
    xdfPatches,
  } = useMapStore(
    useShallow((s) => ({
      maps: s.maps,
      selectedMapId: s.selectedMapId,
      romLoaded: s.romLoaded,
      romSize: s.romSize,
      hashes: s.hashes,
      romData: s.romData,
      romRevision: s.romRevision,
      mapsRevision: s.mapsRevision,
      undoStatus: s.undoStatus,
      romDocuments: s.romDocuments,
      activeDocId: s.activeDocId,
      activeMatrix: s.activeMatrix,
      engineeringMatrix: s.engineeringMatrix,
      baseMatrix: s.baseMatrix,
      rawMatrix: s.rawMatrix,
      matrixConversionError: s.matrixConversionError,
      isDesktop: s.isDesktop,
      checksumStatus: s.checksumStatus,
      checksumAlgorithmName: s.checksumAlgorithmName,
      checksumNotice: s.checksumNotice,
      checksumCoverage: s.checksumCoverage,
      flasherMayBeRequired: s.flasherMayBeRequired,
      recentRoms: s.recentRoms,
      mapFilter: s.mapFilter,
      xdfChecksums: s.xdfChecksums,
      xdfPatches: s.xdfPatches,
    }))
  );

  const {
    selectMap,
    addMaps,
    updateMapDef,
    deleteMapDef,
    clearMapsBySource,
    setActiveMatrix,
    loadRomBuffer,
    extractMatrix,
    updateMatrix,
    patchRomBytes,
    revertMapToOriginal,
    undoEdit,
    redoEdit,
    switchRomDocument,
    closeRomDocument,
    closeActiveRom,
    refreshRomSession,
    commitProjectSnapshot,
    clearRecentRoms,
    verifyChecksum,
    fixChecksum,
    importSmartFiles,
    unloadDefinitions,
    verifyWorkspaceDefinitions,
    refreshSafetyOverview,
    setMapFilter,
  } = useMapStore.getState();

  const theme = useThemeStore((s) => s.theme);
  const toggleTheme = useThemeStore.getState().toggleTheme;
  const isDesktopRounded = useDesktopWindowFrame(isDesktop);
  const { isRestoringSession } = useWorkspacePersistence();

  useEffect(() => {
    applyThemeToDocument(theme);
  }, [theme]);

  const { tabs, detachedTabs, activeTabId, splitTabId, splitRatio } = useWorkspaceTabsStore(
    useShallow((s) => ({
      tabs: s.tabs,
      detachedTabs: s.detachedTabs,
      activeTabId: s.activeTabId,
      splitTabId: s.splitTabId,
      splitRatio: s.splitRatio,
    }))
  );
  const {
    openTab,
    activateTab,
    closeTab,
    togglePinTab,
    detachTab,
    dockTab,
    closeDetachedTab,
    setDetachedTabKind,
    openInSplit,
    closeSplit,
    setSplitRatio,
    syncMapTab: rawSyncMapTab,
  } = useWorkspaceTabsStore.getState();

  const {
    status: updateStatus,
    isModalOpen: isUpdateModalOpen,
    info: updateInfo,
    bannerDismissed: updateBannerDismissed,
  } = useUpdateStore(
    useShallow((s) => ({
      status: s.status,
      isModalOpen: s.isModalOpen,
      info: s.info,
      bannerDismissed: s.bannerDismissed,
    }))
  );
  const {
    checkForUpdates,
    openModal: openUpdateModal,
    dismissBanner: dismissUpdateBanner,
    downloadAndInstall: downloadAndInstallUpdate,
    restartToApply: restartToApplyUpdate,
  } = useUpdateStore.getState();

  const { isEcuConnected, ecuDriverId, isTelemetryPanelOpen, isRecording } = useTelemetryStore(
    useShallow((s) => ({
      isEcuConnected: s.connectionState.state === 'Connected',
      ecuDriverId: s.selectedDriverId,
      isTelemetryPanelOpen: s.isPanelOpen,
      isRecording: s.isRecording,
    }))
  );
  const {
    connect: connectEcu,
    disconnect: disconnectEcu,
    selectDriver: selectEcuDriver,
    togglePanel: toggleTelemetryPanel,
    startRecording,
    stopRecording,
    exportDatalogCsv,
  } = useTelemetryStore.getState();

  const hasRom = romLoaded || Boolean(romData && romData.length > 0);
  const selectedMap = useMemo(
    () => maps.find((m) => m.id === selectedMapId),
    [maps, selectedMapId]
  );
  const activeTab = useMemo(
    () => tabs.find((t) => t.id === activeTabId),
    [tabs, activeTabId]
  );
  const splitTab = useMemo(
    () => tabs.find((t) => t.id === splitTabId),
    [tabs, splitTabId]
  );

  const binFileInputRef = useRef<HTMLInputElement>(null);
  const openDocFileInputRef = useRef<HTMLInputElement>(null);
  const xdfFileInputRef = useRef<HTMLInputElement>(null);
  const importDefInputRef = useRef<HTMLInputElement>(null);
  const kiviProjFileInputRef = useRef<HTMLInputElement>(null);
  const smartImportFileInputRef = useRef<HTMLInputElement>(null);
  const scannerOpSeqRef = useRef<number>(0);
  const smartImportSeqRef = useRef<number>(0);
  const heatmapActionRef = useRef<HeatmapTableHandle | null>(null);
  const remoteRomSyncRef = useRef<number | null>(null);

  const modals = useAppModalState();
  const {
    tableSelection,
    setTableSelection,
    displayMode,
    setDisplayMode,
    palette,
    setPalette,
    crosshairSync,
    isShortcutsOpen,
    setIsShortcutsOpen,
    isHowToUseOpen,
    setIsHowToUseOpen,
    isDiffModalOpen,
    setIsDiffModalOpen,
    isMultiRomCompareOpen,
    setIsMultiRomCompareOpen,
    isToolkitOpen,
    setIsToolkitOpen,
    isFlashPanelOpen,
    setIsFlashPanelOpen,
    flashPanelTab,
    isCatalogueOpen,
    setIsCatalogueOpen,
    isWorkbenchOpen,
    setIsWorkbenchOpen,
    isAboutOpen,
    setIsAboutOpen,
    isCommandPaletteOpen,
    setIsCommandPaletteOpen,
    isAutoTuneReviewOpen,
    setIsAutoTuneReviewOpen,
    mapPropsModal,
    setMapPropsModal,
    hexJumpAddress,
    setHexJumpAddress,
    pendingExportSave,
    setPendingExportSave,
    exportBusyAction,
    setExportBusyAction,
    exportGuardError,
    setExportGuardError,
    pendingSmartConfirm,
    setPendingSmartConfirm,
    smartConfirmBusy,
    setSmartConfirmBusy,
    isWindowDragActive,
    setIsWindowDragActive,
  } = modals;

  const dock = useAppDockLayout(maps, mapFilter);
  const {
    EXPLORER_DEFAULT_W,
    EXPLORER_MIN_W,
    EXPLORER_COLLAPSE_THRESHOLD,
    RIGHT_DOCK_DEFAULT_W,
    RIGHT_DOCK_MIN_W,
    RIGHT_DOCK_COLLAPSE_THRESHOLD,
    workspaceRowRef,
    explorerOriginXRef,
    rightDockOriginXRef,
    explorerCollapseRef,
    rightDockCollapseRef,
    setExplorerWidth,
    isResizingExplorer,
    setIsResizingExplorer,
    explorerCollapsePreview,
    setExplorerCollapsePreview,
    setRightDockWidth,
    isResizingRightDock,
    setIsResizingRightDock,
    rightDockCollapsePreview,
    setRightDockCollapsePreview,
    layoutPreset,
    setLayoutPreset,
    showMapTree,
    setShowMapTree,
    activeRightPanel,
    activeRightPanelRef,
    setRightPanel,
    showInspector,
    isScannerDrawerOpen,
    setFocusedRailItem,
    isViewportResizing,
    mapTree,
    totalMaps,
    mapTreePresence,
    rightDockPresence,
    drawerBackdropPresence,
    clampedPanels,
  } = dock;

  // Opening or selecting a map table exits full-screen Memory Map / Waveform modes
  // immediately so the user lands directly on the 2D table without clicking the tab pill twice.
  const syncMapTab = useCallback<typeof rawSyncMapTab>(
    (mapDef, kind = 'map-table', forceActivate = false) => {
      const tabId = rawSyncMapTab(mapDef, kind, forceActivate);
      if (kind === 'map-table') {
        setLayoutPreset((prev) =>
          prev === 'memory_map' || prev === 'full_waveform' ? 'standard' : prev
        );
      } else if (kind === 'map-3d') {
        setLayoutPreset('full_3d');
      } else if (kind === 'map-split') {
        setLayoutPreset('split_3d');
      }
      return tabId;
    },
    [rawSyncMapTab, setLayoutPreset]
  );

  const sync = useAppRomSyncEffects({
    isDesktop,
    hasRom,
    romRevision,
    mapsRevision,
    activeDocId,
    romDocuments,
    selectedMap,
    activeMatrix,
    crosshairSync,
    setTableSelection,
    setHexJumpAddress,
    setLayoutPreset,
    setShowMapTree,
    setFocusedRailItem,
    setRightPanel,
    extractMatrix,
    setActiveMatrix,
    refreshRomSession,
    refreshSafetyOverview,
    checkForUpdates,
    openTab,
  });
  const {
    appNotice,
    setAppNotice,
    notify,
    isScanning,
    scanProgress,
    scanError,
    hasScannedRom,
    scannerSensitivity,
    setScannerSensitivity,
    detectedCandidates,
    hexMarks,
    windowCandidates,
    isWindowScanning,
    windowScanError,
    diffRegions,
    setDiffRegions,
    waveformPitch,
    setWaveformPitch,
    waveformIs16Bit,
    waveformIsBigEndian,
    selectedRange,
    activeDocLabel,
    handleSelectRange,
    handleJumpToWaveform,
  } = sync;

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
    handleOpenHexTab,
    handleOpenWaveformTab,
    handleOpenMemoryMapTab,
  } = nav;

  const {
    xLabels,
    yLabels,
    xAxisName,
    yAxisName,
    xAxisNotice,
    yAxisNotice,
    interpolationAxes: effectiveInterpAxes,
  } = useMemo(
    () => resolveEffectiveMapAxes(selectedMap, romSize > 0 ? romSize : undefined),
    [selectedMap, romSize]
  );

  const interpolationAxes = useMemo(() => {
    if (!selectedMap) return { x: null, y: null };
    return {
      x: selectedMap.x_axis ? effectiveInterpAxes.x : null,
      y: selectedMap.y_axis ? effectiveInterpAxes.y : null,
    };
  }, [selectedMap, effectiveInterpAxes]);

  const mapDiagnosticNotice = useMemo(
    () => formatMapDiagnosticNotice(matrixConversionError, xAxisNotice, yAxisNotice),
    [matrixConversionError, xAxisNotice, yAxisNotice]
  );

  const mapStore = useMapStore.getState();
  const tabsStore = useWorkspaceTabsStore.getState();
  const docActions = useAppDocumentActionsBridge({
    hasRom,
    selectedMap,
    activeTab,
    mapStore,
    tabsStore,
    syncMapTab,
    exportDatalogCsv,
    smartImportSeqRef,
    scannerOpSeqRef,
    binFileInputRef,
    heatmapActionRef,
    dock,
    sync,
    modals,
    nav,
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
    handleJumpToHex,
    handleCreateMapFromHex,
    handleExtractMap,
    handleExtractDiffRegion,
    handleExtractAllDiffTables,
    handleRunScanner,
    handleVbfLoadRom,
    handleRunWindowScanner,
    handleLoadCandidate,
    handleLayoutChange,
    handleRevertToOriginal,
    isLoadingDefinitions,
  } = docActions;

  const {
    paletteActions,
    totalDeltaBytes,
    menuCallbacks,
    activeRailItem,
    displayedRightPanel,
    rightDockAnimState,
  } = useAppCommandAndMenu({
    hasRom,
    mapsCount: maps.length,
    selectedMap,
    undoStatus,
    splitTabId,
    activeTabId,
    activeTabKind: activeTab?.kind ?? null,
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
    unloadDefinitions,
    verifyWorkspaceDefinitions,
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
  });

  return (
    <div
      className={`relative flex h-dvh w-screen flex-col overflow-hidden bg-kiviBg text-kiviInk select-none ${getDesktopWindowCornerClass(
        isDesktopRounded
      )}`}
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
          hasDefinitions:
            maps.some((m) => classifyMapSource(m) === 'definition') ||
            xdfChecksums.length > 0 ||
            xdfPatches.length > 0,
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
        onPopOutTab={(tab) =>
          void popOutWorkspaceTab({
            tab,
            onFallbackDetach: handleDetachWorkspaceTab,
          })
        }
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
          isRestoringSession={isRestoringSession}
          isLoadingDefinitions={isLoadingDefinitions}
          isScanning={isScanning}
          scanProgress={scanProgress}
          scanError={scanError}
          hasScannedRom={hasScannedRom}
          onSmartImport={() => smartImportFileInputRef.current?.click()}
          onImportDefinition={() => importDefInputRef.current?.click()}
          onRunScanner={() => void handleRunScanner()}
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
          onUnloadDefinitions={() => {
            void unloadDefinitions().then(() => {
              notify('Unloaded XDF definitions (loaded ROM and Blind/Custom maps kept intact).');
            });
          }}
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
          engineeringMatrix={engineeringMatrix}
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
          matrixConversionError={matrixConversionError}
          diagnosticNotice={mapDiagnosticNotice}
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
          onRevertToOriginal={(sel) => handleRevertToOriginal(sel)}
          onRevertMapToOriginal={async (targetMap, sel) => {
            await revertMapToOriginal(targetMap, sel ?? null);
          }}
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
          onPopOutActiveTab={
            activeTab
              ? () =>
                  void popOutWorkspaceTab({
                    tab: activeTab,
                    onFallbackDetach: handleDetachWorkspaceTab,
                  })
              : undefined
          }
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
          handleRevertToOriginal={async (sel) => {
            try {
              await handleRevertToOriginal(sel);
            } catch (err) {
              console.error('Revert failed:', err);
              notify(formatScalarWriteErrorMessage(err), 'warning');
            }
          }}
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
        handleJumpToHex={handleJumpToHex}
        handleRunScanner={handleRunScanner}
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
          flashPanelTab={flashPanelTab}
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
