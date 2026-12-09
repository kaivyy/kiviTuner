import React from 'react';
import { openToolOrFloating } from '../layout/toolWindowRegistry';
import { computePanelResize } from '../layout/resizeModel';
import { SplitResizeHandle } from '../layout/SplitResizeHandle';
import type { UndoStatus } from '../../lib/bridge/windowBridge';
import type { DetectedMapCandidate, DiscoveredWindowMap, ScanProgressEvent } from '../../lib/tauriBridge';
import { useMapStore, type MapStoreState } from '../../stores/useMapStore';
import type { WorkspaceTab, WorkspaceTabsState } from '../../stores/useWorkspaceTabsStore';
import type { BinaryHashes, MapDef } from '../../types/kivi';
import type { PresenceState } from '../../hooks/useAnimatedPresence';
import { groupMapsByCategory } from '../editor';
import { ActivityRail } from './ActivityRail';
import { InspectorSidebar } from './InspectorSidebar';
import { MapTreeSidebar } from './MapTreeSidebar';
import { ScannerDrawer } from './ScannerDrawer';
import type { ActivityRailItemId } from './activityRailModel';
import type { RightDockAnimState, RightDockPanel } from './rightDockModel';

export interface AppLeftDrawersProps {
  drawerBackdropPresence: { mounted: boolean; state: PresenceState };
  mapTreePresence: { mounted: boolean; state: PresenceState };
  showMapTree: boolean;
  showInspector: boolean;
  isScannerDrawerOpen: boolean;
  activeTab: WorkspaceTab | undefined;
  activeRailItem: ActivityRailItemId | null;
  isWorkbenchOpen: boolean;
  isFlashPanelOpen: boolean;
  isDiffModalOpen: boolean;
  isCommandPaletteOpen: boolean;
  theme: 'dark' | 'light';
  clampedPanels: {
    explorerWidth: number;
    explorerMaxAllowed: number;
    rightWidth: number;
    rightMaxAllowed: number;
  };
  isResizingExplorer: boolean;
  isViewportResizing: boolean;
  explorerCollapsePreview: boolean;
  totalMaps: number;
  mapsCount: number;
  mapFilter: string;
  mapTree: ReturnType<typeof groupMapsByCategory>;
  selectedMapId: string | null;
  detectedCandidates: DetectedMapCandidate[];
  isRestoringSession?: boolean;
  isLoadingDefinitions?: boolean;
  isScanning?: boolean;
  scanProgress?: ScanProgressEvent | null;
  scanError?: string | null;
  hasScannedRom?: boolean;
  onSmartImport?: () => void;
  onImportDefinition?: () => void;
  onRunScanner?: () => void;
  EXPLORER_MIN_W: number;
  EXPLORER_DEFAULT_W: number;
  EXPLORER_COLLAPSE_THRESHOLD: number;
  workspaceRowRef: React.RefObject<HTMLDivElement | null>;
  explorerOriginXRef: React.MutableRefObject<number>;
  explorerCollapseRef: React.MutableRefObject<boolean>;
  setShowMapTree: React.Dispatch<React.SetStateAction<boolean>>;
  handleCloseRightPanel: () => void;
  handleToggleMapTree: () => void;
  handleToggleInspector: () => void;
  handleToggleScanner: () => void;
  handleOpenHexTab: () => void;
  handleOpenWaveformTab: () => void;
  handleOpenMemoryMapTab: () => void;
  handleOpenWorkbench: () => void;
  setIsWorkbenchOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setIsFlashPanelOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setFocusedRailItem: React.Dispatch<React.SetStateAction<ActivityRailItemId | null>>;
  closeOverlayDrawersIfCompact: () => void;
  handleOpenDiff: () => void;
  setIsDiffModalOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setIsCommandPaletteOpen: React.Dispatch<React.SetStateAction<boolean>>;
  toggleTheme: () => void;
  setMapFilter: (query: string) => void;
  handleSelectMap: (id: string) => void;
  handleOpenMapInSplit: (id: string) => void;
  setMapPropsModal: React.Dispatch<
    React.SetStateAction<{
      open: boolean;
      mode: 'create' | 'edit';
      map: MapDef | null;
      preset?: 'table' | 'axis' | 'scalar' | 'flag';
    }>
  >;
  deleteMapDef: MapStoreState['deleteMapDef'];
  clearMapsBySource: MapStoreState['clearMapsBySource'];
  onUnloadDefinitions?: () => void;
  notify: (message: string, tone?: 'info' | 'success' | 'warning') => void;
  handleJumpToHex: (address: number) => void;
  handleLoadCandidate: (candidate: DetectedMapCandidate) => void;
  setExplorerCollapsePreview: React.Dispatch<React.SetStateAction<boolean>>;
  setIsResizingExplorer: React.Dispatch<React.SetStateAction<boolean>>;
  setExplorerWidth: React.Dispatch<React.SetStateAction<number>>;
}

export const AppLeftDrawers: React.FC<AppLeftDrawersProps> = React.memo(({
  drawerBackdropPresence,
  mapTreePresence,
  showMapTree,
  showInspector,
  isScannerDrawerOpen,
  activeTab,
  activeRailItem,
  isWorkbenchOpen,
  isFlashPanelOpen,
  isDiffModalOpen,
  isCommandPaletteOpen,
  theme,
  clampedPanels,
  isResizingExplorer,
  isViewportResizing,
  explorerCollapsePreview,
  totalMaps,
  mapsCount,
  mapFilter,
  mapTree,
  selectedMapId,
  detectedCandidates,
  isRestoringSession = false,
  isLoadingDefinitions = false,
  isScanning = false,
  scanProgress = null,
  scanError = null,
  hasScannedRom = false,
  onSmartImport,
  onImportDefinition,
  onRunScanner,
  EXPLORER_MIN_W,
  EXPLORER_DEFAULT_W,
  EXPLORER_COLLAPSE_THRESHOLD,
  workspaceRowRef,
  explorerOriginXRef,
  explorerCollapseRef,
  setShowMapTree,
  handleCloseRightPanel,
  handleToggleMapTree,
  handleToggleInspector,
  handleToggleScanner,
  handleOpenHexTab,
  handleOpenWaveformTab,
  handleOpenMemoryMapTab,
  handleOpenWorkbench,
  setIsWorkbenchOpen,
  setIsFlashPanelOpen,
  setFocusedRailItem,
  closeOverlayDrawersIfCompact,
  handleOpenDiff,
  setIsDiffModalOpen,
  setIsCommandPaletteOpen,
  toggleTheme,
  setMapFilter,
  handleSelectMap,
  handleOpenMapInSplit,
  setMapPropsModal,
  deleteMapDef,
  clearMapsBySource,
  onUnloadDefinitions,
  notify,
  handleJumpToHex,
  handleLoadCandidate,
  setExplorerCollapsePreview,
  setIsResizingExplorer,
  setExplorerWidth,
}) => {
  const handleCloseBackdrop = React.useCallback(() => {
    setShowMapTree(false);
    handleCloseRightPanel();
  }, [setShowMapTree, handleCloseRightPanel]);
  const handleCreateMap = React.useCallback(
    () => setMapPropsModal({ open: true, mode: 'create', map: null, preset: 'table' }),
    [setMapPropsModal]
  );
  const handleEditMap = React.useCallback(
    (map: MapDef) => setMapPropsModal({ open: true, mode: 'edit', map }),
    [setMapPropsModal]
  );
  const handleDeleteMap = React.useCallback((id: string) => deleteMapDef(id), [deleteMapDef]);
  const handleClearBlindMaps = React.useCallback(() => {
    clearMapsBySource('blind_scan');
    notify('Cleared all Blind Scan maps from Map Explorer.');
  }, [clearMapsBySource, notify]);
  const handleCloseMapTree = React.useCallback(() => setShowMapTree(false), [setShowMapTree]);
  const handleOpenWorkbenchAction = React.useCallback(
    () => (isWorkbenchOpen ? setIsWorkbenchOpen(false) : handleOpenWorkbench()),
    [isWorkbenchOpen, setIsWorkbenchOpen, handleOpenWorkbench]
  );
  const handleOpenFlashAction = React.useCallback(() => {
    if (isFlashPanelOpen) {
      setIsFlashPanelOpen(false);
    } else {
      setFocusedRailItem('flash');
      closeOverlayDrawersIfCompact();
      void openToolOrFloating('flash', () => setIsFlashPanelOpen(true));
    }
  }, [isFlashPanelOpen, setIsFlashPanelOpen, setFocusedRailItem, closeOverlayDrawersIfCompact]);
  const handleOpenDiffAction = React.useCallback(
    () => (isDiffModalOpen ? setIsDiffModalOpen(false) : handleOpenDiff()),
    [isDiffModalOpen, setIsDiffModalOpen, handleOpenDiff]
  );
  const handleOpenCommandPaletteAction = React.useCallback(
    () =>
      setIsCommandPaletteOpen((prev) => {
        const next = !prev;
        if (next) {
          setFocusedRailItem('palette');
          closeOverlayDrawersIfCompact();
        }
        return next;
      }),
    [setIsCommandPaletteOpen, setFocusedRailItem, closeOverlayDrawersIfCompact]
  );
  const handleToggleThemeAction = React.useCallback(() => toggleTheme(), [toggleTheme]);
  const maps = { length: mapsCount };
  return (
    <>
        {drawerBackdropPresence.mounted && (
          <div
            aria-hidden="true"
            onClick={handleCloseBackdrop}
            className={`kivi-backdrop absolute inset-0 md:left-11 z-30 lg:hidden ${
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
          onOpenWorkbench={handleOpenWorkbenchAction}
          onOpenFlash={handleOpenFlashAction}
          onOpenDiff={handleOpenDiffAction}
          onOpenCommandPalette={handleOpenCommandPaletteAction}
          theme={theme}
          onToggleTheme={handleToggleThemeAction}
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
            onCreateMap={handleCreateMap}
            onEditMap={handleEditMap}
            onDeleteMap={handleDeleteMap}
            onClearBlindMaps={handleClearBlindMaps}
            onUnloadDefinitions={onUnloadDefinitions}
            potentialMaps={detectedCandidates}
            isRestoringSession={isRestoringSession}
            isLoadingDefinitions={isLoadingDefinitions}
            isScanning={isScanning}
            scanProgress={scanProgress}
            scanError={scanError}
            hasScannedRom={hasScannedRom}
            onSmartImport={onSmartImport}
            onImportDefinition={onImportDefinition}
            onRunScanner={onRunScanner}
            onInspectPotentialInHex={handleJumpToHex}
            onPromotePotentialMap={handleLoadCandidate}
            onClose={handleCloseMapTree}
          />
        )}

        {mapTreePresence.mounted && (
          <SplitResizeHandle
            orientation="vertical"
            ariaLabel="Resize Map Explorer sidebar"
            testId="resize-handle-explorer"
            className="hidden lg:flex"
            collapsed={!showMapTree || mapTreePresence.state === 'closing'}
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
    </>
  );
});
AppLeftDrawers.displayName = 'AppLeftDrawers';

export interface AppRightDrawersProps {
  activeRightPanel: RightDockPanel | null;
  displayedRightPanel: RightDockPanel | null;
  rightDockPresence: { mounted: boolean; state: PresenceState };
  rightDockAnimState: RightDockAnimState;
  clampedPanels: {
    rightWidth: number;
    rightMaxAllowed: number;
  };
  isResizingRightDock: boolean;
  isViewportResizing: boolean;
  rightDockCollapsePreview: boolean;
  isDesktop: boolean;
  romData: Uint8Array | null;
  scannerSensitivity: 'strict' | 'balanced' | 'aggressive';
  isScanning: boolean;
  scanProgress: ScanProgressEvent | null;
  hasRom: boolean;
  isWindowScanning: boolean;
  windowScanError: string | null;
  windowCandidates: DiscoveredWindowMap[];
  detectedCandidates: DetectedMapCandidate[];
  selectedRange: { start: number; end: number } | null;
  waveformPitch: number;
  checksumStatus: MapStoreState['checksumStatus'];
  checksumAlgorithmName: string | null;
  checksumNotice: string | null;
  romSize: number;
  activeDocLabel: string | undefined;
  hashes: BinaryHashes | null;
  undoStatus: UndoStatus;
  selectedMap: MapDef | undefined;
  RIGHT_DOCK_MIN_W: number;
  RIGHT_DOCK_DEFAULT_W: number;
  RIGHT_DOCK_COLLAPSE_THRESHOLD: number;
  workspaceRowRef: React.RefObject<HTMLDivElement | null>;
  rightDockOriginXRef: React.MutableRefObject<number>;
  rightDockCollapseRef: React.MutableRefObject<boolean>;
  kiviProjFileInputRef: React.RefObject<HTMLInputElement | null>;
  setRightDockCollapsePreview: React.Dispatch<React.SetStateAction<boolean>>;
  setIsResizingRightDock: React.Dispatch<React.SetStateAction<boolean>>;
  setRightDockWidth: React.Dispatch<React.SetStateAction<number>>;
  handleCloseRightPanel: () => void;
  setScannerSensitivity: React.Dispatch<React.SetStateAction<'strict' | 'balanced' | 'aggressive'>>;
  handleRunScanner: () => Promise<void>;
  handleRunWindowScanner: () => Promise<void>;
  handleLoadCandidate: (candidate: DetectedMapCandidate) => void;
  addMaps: MapStoreState['addMaps'];
  selectMap: MapStoreState['selectMap'];
  syncMapTab: WorkspaceTabsState['syncMapTab'];
  handleJumpToWaveform: (startAddr: number, endAddr: number) => void;
  handleExtractMap: () => void;
  fixChecksum: MapStoreState['fixChecksum'];
  setMapPropsModal: React.Dispatch<
    React.SetStateAction<{
      open: boolean;
      mode: 'create' | 'edit';
      map: MapDef | null;
      preset?: 'table' | 'axis' | 'scalar' | 'flag';
    }>
  >;
  handleJumpToHex: (address: number) => void;
  handleRevertToOriginal: (selection?: null) => Promise<void>;
  setIsMultiRomCompareOpen: React.Dispatch<React.SetStateAction<boolean>>;
  handleExportKiviProject: () => Promise<void>;
}

export const AppRightDrawers: React.FC<AppRightDrawersProps> = React.memo(({
  activeRightPanel,
  displayedRightPanel,
  rightDockPresence,
  rightDockAnimState,
  clampedPanels,
  isResizingRightDock,
  isViewportResizing,
  rightDockCollapsePreview,
  isDesktop,
  romData,
  scannerSensitivity,
  isScanning,
  scanProgress,
  hasRom,
  isWindowScanning,
  windowScanError,
  windowCandidates,
  detectedCandidates,
  selectedRange,
  waveformPitch,
  checksumStatus,
  checksumAlgorithmName,
  checksumNotice,
  romSize,
  activeDocLabel,
  hashes,
  undoStatus,
  selectedMap,
  RIGHT_DOCK_MIN_W,
  RIGHT_DOCK_DEFAULT_W,
  RIGHT_DOCK_COLLAPSE_THRESHOLD,
  workspaceRowRef,
  rightDockOriginXRef,
  rightDockCollapseRef,
  kiviProjFileInputRef,
  setRightDockCollapsePreview,
  setIsResizingRightDock,
  setRightDockWidth,
  handleCloseRightPanel,
  setScannerSensitivity,
  handleRunScanner,
  handleRunWindowScanner,
  handleLoadCandidate,
  addMaps,
  selectMap,
  syncMapTab,
  handleJumpToWaveform,
  handleExtractMap,
  fixChecksum,
  setMapPropsModal,
  handleJumpToHex,
  handleRevertToOriginal,
  setIsMultiRomCompareOpen,
  handleExportKiviProject,
}) => {
  const onRunWindowScannerCb = React.useCallback(
    () => void handleRunWindowScanner(),
    [handleRunWindowScanner]
  );
  const onAddScannerMapsCb = React.useCallback(
    (newMaps: MapDef[], selectFirst?: boolean) => {
      const resolved = addMaps(newMaps);
      const target = resolved[0] ?? newMaps[0];
      if (selectFirst && target) {
        selectMap(target.id);
        syncMapTab(target, 'map-table');
      }
    },
    [addMaps, selectMap, syncMapTab]
  );
  const onSyncBackendMapsCb = React.useCallback(
    (wsMaps: MapDef[], selectFirst?: boolean) => {
      useMapStore.getState().setMaps(wsMaps, false);
      if (selectFirst && wsMaps.length > 0) {
        selectMap(wsMaps[0].id);
        syncMapTab(wsMaps[0], 'map-table');
      }
    },
    [selectMap, syncMapTab]
  );
  const onSelectScannerMapCb = React.useCallback(
    (mapId: string) => {
      const target = useMapStore.getState().maps.find((m) => m.id === mapId);
      if (!target) return;
      selectMap(target.id);
      syncMapTab(target, 'map-table');
    },
    [selectMap, syncMapTab]
  );
  const onFixChecksumCb = React.useCallback(() => fixChecksum(), [fixChecksum]);
  const onEditMapPropsCb = React.useCallback(
    (map: MapDef) => setMapPropsModal({ open: true, mode: 'edit', map }),
    [setMapPropsModal]
  );
  const onRevertOriginalCb = React.useCallback(
    () => void handleRevertToOriginal(null),
    [handleRevertToOriginal]
  );
  const onOpenMultiRomCb = React.useCallback(
    () => setIsMultiRomCompareOpen(true),
    [setIsMultiRomCompareOpen]
  );
  const onExportKiviProjectCb = React.useCallback(
    () => void handleExportKiviProject(),
    [handleExportKiviProject]
  );
  const onImportKiviProjectCb = React.useCallback(
    () => kiviProjFileInputRef.current?.click(),
    [kiviProjFileInputRef]
  );

  return (
  <>
        {rightDockPresence.mounted && (
          <SplitResizeHandle
            orientation="vertical"
            ariaLabel="Resize right dock panel"
            testId="resize-handle-right-dock"
            className="hidden lg:flex"
            collapsed={activeRightPanel === null || rightDockAnimState === 'closing'}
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
            onRunWindowScanner={onRunWindowScannerCb}
            windowScanError={windowScanError}
            windowCandidates={windowCandidates}
            detectedCandidates={detectedCandidates}
            onLoadCandidate={handleLoadCandidate}
            onAddMaps={onAddScannerMapsCb}
            onSelectMap={onSelectScannerMapCb}
            onSyncBackendMaps={onSyncBackendMapsCb}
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
            onFixChecksum={onFixChecksumCb}
            romLoaded={hasRom}
            romSize={romSize}
            romLabel={activeDocLabel}
            hashes={hashes}
            undoStatus={undoStatus}
            selectedMap={selectedMap}
            onEditMapProperties={onEditMapPropsCb}
            onViewInHex={handleJumpToHex}
            onRevertMapToOriginal={onRevertOriginalCb}
            onOpenMultiRomCompare={onOpenMultiRomCb}
            onExportKiviProject={onExportKiviProjectCb}
            onImportKiviProject={onImportKiviProjectCb}
            onClose={handleCloseRightPanel}
          />
        )}
  </>
  );
});
AppRightDrawers.displayName = 'AppRightDrawers';
