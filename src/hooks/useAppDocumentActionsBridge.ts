import React from 'react';
import type { HeatmapTableHandle } from '../components/editor';
import type { MapStoreState } from '../stores/useMapStore';
import type { TelemetryState } from '../stores/useTelemetryStore';
import type { WorkspaceTab, WorkspaceTabsState } from '../stores/useWorkspaceTabsStore';
import type { MapDef } from '../types/kivi';
import type { useAppDockLayout } from './useAppDockLayout';
import { useAppDocumentActions } from './useAppDocumentActions';
import type { useAppModalState } from './useAppModalState';
import type { useAppRomSyncEffects } from './useAppRomSyncEffects';
import type { useAppWorkspaceNavigation } from './useAppWorkspaceNavigation';

export interface UseAppDocumentActionsBridgeParams {
  hasRom: boolean;
  selectedMap: MapDef | undefined;
  activeTab: WorkspaceTab | undefined;
  mapStore: MapStoreState;
  tabsStore: WorkspaceTabsState;
  syncMapTab?: WorkspaceTabsState['syncMapTab'];
  exportDatalogCsv: TelemetryState['exportDatalogCsv'];
  smartImportSeqRef: React.MutableRefObject<number>;
  scannerOpSeqRef: React.MutableRefObject<number>;
  binFileInputRef: React.RefObject<HTMLInputElement | null>;
  heatmapActionRef: React.RefObject<HeatmapTableHandle | null>;
  dock: ReturnType<typeof useAppDockLayout>;
  sync: ReturnType<typeof useAppRomSyncEffects>;
  modals: ReturnType<typeof useAppModalState>;
  nav: ReturnType<typeof useAppWorkspaceNavigation>;
}

export function useAppDocumentActionsBridge({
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
}: UseAppDocumentActionsBridgeParams) {
  return useAppDocumentActions({
    isDesktop: mapStore.isDesktop,
    hasRom,
    romSize: mapStore.romSize,
    romData: mapStore.romData,
    romRevision: mapStore.romRevision,
    activeDocId: mapStore.activeDocId,
    activeDocLabel: sync.activeDocLabel,
    romFileName: sync.romFileName,
    romDocuments: mapStore.romDocuments,
    recentRoms: mapStore.recentRoms,
    hashes: mapStore.hashes,
    undoStatus: mapStore.undoStatus,
    checksumStatus: mapStore.checksumStatus,
    checksumAlgorithmName: mapStore.checksumAlgorithmName,
    checksumNotice: mapStore.checksumNotice,
    checksumCoverage: mapStore.checksumCoverage,
    flasherMayBeRequired: mapStore.flasherMayBeRequired,
    xdfChecksums: mapStore.xdfChecksums,
    maps: mapStore.maps,
    selectedMap,
    activeMatrix: mapStore.activeMatrix,
    baseMatrix: mapStore.baseMatrix,
    activeTab,
    tabs: tabsStore.tabs,
    selectedRange: sync.selectedRange,
    waveformPitch: sync.waveformPitch,
    waveformIs16Bit: sync.waveformIs16Bit,
    waveformIsBigEndian: sync.waveformIsBigEndian,
    scannerSensitivity: sync.scannerSensitivity,
    smartImportSeqRef,
    scannerOpSeqRef,
    binFileInputRef,
    heatmapActionRef,
    notify: sync.notify,
    setPendingSmartConfirm: modals.setPendingSmartConfirm,
    setIsWindowDragActive: modals.setIsWindowDragActive,
    setRomFileName: sync.setRomFileName,
    setLayoutPreset: dock.setLayoutPreset,
    setExportGuardError: modals.setExportGuardError,
    setPendingExportSave: modals.setPendingExportSave,
    setHexJumpAddress: modals.setHexJumpAddress,
    setMapPropsModal: modals.setMapPropsModal,
    setIsScanning: sync.setIsScanning,
    setScanProgress: sync.setScanProgress,
    setScanError: sync.setScanError,
    setHasScannedRom: sync.setHasScannedRom,
    setDetectedCandidates: sync.setDetectedCandidates,
    setIsWindowScanning: sync.setIsWindowScanning,
    setWindowScanError: sync.setWindowScanError,
    setWindowCandidates: sync.setWindowCandidates,
    setFocusedRailItem: dock.setFocusedRailItem,
    setRightPanel: dock.setRightPanel,
    setDisplayMode: modals.setDisplayMode,
    setPalette: modals.setPalette,
    closeOverlayDrawersIfCompact: nav.closeOverlayDrawersIfCompact,
    handleOpenWaveformTab: nav.handleOpenWaveformTab,
    handleOpenMemoryMapTab: nav.handleOpenMemoryMapTab,
    handleOpenDiff: nav.handleOpenDiff,
    handleOpenMultiRomCompare: () => {
      nav.closeOverlayDrawersIfCompact();
      modals.setIsMultiRomCompareOpen(true);
    },
    openTab: tabsStore.openTab,
    activateTab: tabsStore.activateTab,
    closeTab: tabsStore.closeTab,
    setTabKind: tabsStore.setTabKind,
    syncMapTab: syncMapTab ?? tabsStore.syncMapTab,
    toggleSplitView: tabsStore.toggleSplitView,
    selectMap: mapStore.selectMap,
    addMaps: mapStore.addMaps,
    importSmartFiles: mapStore.importSmartFiles,
    loadRomBuffer: mapStore.loadRomBuffer,
    openRomDocument: mapStore.openRomDocument,
    openRomDocumentFile: mapStore.openRomDocumentFile,
    switchRomDocument: mapStore.switchRomDocument,
    loadXdfString: mapStore.loadXdfString,
    exportKiviProject: mapStore.exportKiviProject,
    importKiviProject: mapStore.importKiviProject,
    exportRom: mapStore.exportRom,
    setActiveMatrix: mapStore.setActiveMatrix,
    updateMatrix: mapStore.updateMatrix,
    patchActiveMapCells: mapStore.patchActiveMapCells,
    patchActiveMapRawCells: mapStore.patchActiveMapRawCells,
    patchMapAxis: mapStore.patchMapAxis,
    revertMapToOriginal: mapStore.revertMapToOriginal,
    exportDatalogCsv,
  });
}
