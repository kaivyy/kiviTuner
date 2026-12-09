import React, { useCallback, useEffect, useRef } from 'react';
import { openToolOrFloating } from '../components/layout/toolWindowRegistry';
import { requestRestoreFloatingWindow } from '../components/layout/floatingWindowModel';
import type { ActivityRailItemId } from '../components/workspace/activityRailModel';
import { toggleRightDockPanel, type RightDockPanel } from '../components/workspace/rightDockModel';
import type { DiffRegion } from '../lib/tauriBridge';
import { isDesktopApp } from '../lib/tauriRuntime';
import {
  WORKSPACE_SYNC_SENDER_ID,
  emitWorkspaceSyncEvent,
  subscribeWorkspaceSyncEvents,
} from '../lib/workspaceSyncBridge';
import { useMapStore, type MapStoreState } from '../stores/useMapStore';
import {
  useWorkspaceTabsStore,
  type WorkspaceTab,
  type WorkspaceTabsState,
} from '../stores/useWorkspaceTabsStore';
import type { MapDef } from '../types/kivi';
import type { LayoutPreset } from '../App';

export interface UseAppWorkspaceNavigationParams {
  isDesktop: boolean;
  maps: MapDef[];
  selectedMapId: string | null;
  romRevision: number;
  activeDocId: string | null;
  diffRegions: DiffRegion[];
  detachedTabs: WorkspaceTab[];
  tabs: WorkspaceTab[];
  layoutPreset: LayoutPreset;
  activeRightPanelRef: React.MutableRefObject<RightDockPanel | null>;
  remoteRomSyncRef: React.MutableRefObject<number | null>;
  setRightPanel: (next: RightDockPanel | null) => void;
  setShowMapTree: React.Dispatch<React.SetStateAction<boolean>>;
  setFocusedRailItem: React.Dispatch<React.SetStateAction<ActivityRailItemId | null>>;
  setLayoutPreset: React.Dispatch<React.SetStateAction<LayoutPreset>>;
  setIsWorkbenchOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setIsDiffModalOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setIsShortcutsOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setIsAutoTuneReviewOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setDiffRegions: React.Dispatch<React.SetStateAction<DiffRegion[]>>;
  selectMap: MapStoreState['selectMap'];
  addMaps: MapStoreState['addMaps'];
  updateMapDef: MapStoreState['updateMapDef'];
  refreshRomSession: MapStoreState['refreshRomSession'];
  refreshSafetyOverview: MapStoreState['refreshSafetyOverview'];
  openTab: WorkspaceTabsState['openTab'];
  activateTab: WorkspaceTabsState['activateTab'];
  closeTab: WorkspaceTabsState['closeTab'];
  detachTab: WorkspaceTabsState['detachTab'];
  openInSplit: WorkspaceTabsState['openInSplit'];
  syncMapTab: WorkspaceTabsState['syncMapTab'];
  handleJumpToWaveform: (startAddr: number, endAddr: number) => void;
}

export function useAppWorkspaceNavigation({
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
}: UseAppWorkspaceNavigationParams) {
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
      setFocusedRailItem((cur) =>
        cur === 'hex' || cur === 'waveform' || cur === 'memory-map' ? null : cur
      );
      const mapDef = maps.find((m) => m.id === id);
      if (mapDef) {
        const detachedId = `map:${mapDef.id}`;
        if (detachedTabs.some((d) => d.id === detachedId)) {
          requestRestoreFloatingWindow(`tab-${detachedId}`);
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
      if (!tab) {
        setFocusedRailItem((cur) =>
          cur === 'hex' || cur === 'waveform' || cur === 'memory-map' ? null : cur
        );
        setLayoutPreset((prev) =>
          prev === 'full_waveform' || prev === 'memory_map' || prev === 'full_3d' || prev === 'split_3d'
            ? 'standard'
            : prev
        );
        return;
      }
      if (tab.kind === 'map-table' || tab.kind === 'map-3d' || tab.kind === 'map-split') {
        setFocusedRailItem((cur) =>
          cur === 'hex' || cur === 'waveform' || cur === 'memory-map' ? null : cur
        );
        setLayoutPreset((prev) =>
          tab.kind === 'map-3d'
            ? 'full_3d'
            : tab.kind === 'map-split'
              ? 'split_3d'
              : prev === 'split_waveform'
                ? 'split_waveform'
                : 'standard'
        );
      } else if (tab.kind === 'waveform') {
        setFocusedRailItem('waveform');
        setLayoutPreset('full_waveform');
      } else if (tab.kind === 'memory-map') {
        setFocusedRailItem('memory-map');
        setLayoutPreset('memory_map');
      } else if (tab.kind === 'hex') {
        setFocusedRailItem('hex');
      }
      if (tab.mapId && tab.mapId !== selectedMapId && useMapStore.getState().maps.some((m) => m.id === tab.mapId)) {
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

  const xdfHeaderMeta = useMapStore((s) => s.xdfHeaderMeta);
  const xdfLookupTables = useMapStore((s) => s.xdfLookupTables);
  const xdfSyncGroups = useMapStore((s) => s.xdfSyncGroups);
  const xdfChecksums = useMapStore((s) => s.xdfChecksums);
  const xdfPatches = useMapStore((s) => s.xdfPatches);
  const xdfFunctions = useMapStore((s) => s.xdfFunctions);

  const hasEmittedSnapshotRef = useRef(false);
  useEffect(() => {
    if (!isDesktop) return;
    if (!hasEmittedSnapshotRef.current && maps.length === 0 && diffRegions.length === 0) {
      return;
    }
    hasEmittedSnapshotRef.current = true;
    const st = useMapStore.getState();
    void emitWorkspaceSyncEvent({
      type: 'workspace-snapshot',
      maps,
      selectedMapId: st.selectedMapId,
      diffs: diffRegions,
      xdfMeta: {
        headerMeta: st.xdfHeaderMeta,
        lookupTables: st.xdfLookupTables,
        syncGroups: st.xdfSyncGroups,
        checksums: st.xdfChecksums,
        patches: st.xdfPatches,
        functions: st.xdfFunctions,
        includes: st.xdfIncludes,
        merges: st.xdfMerges,
        signatureMatch: st.xdfSignatureMatch,
      },
    });
  }, [
    isDesktop,
    maps,
    diffRegions,
    xdfHeaderMeta,
    xdfLookupTables,
    xdfSyncGroups,
    xdfChecksums,
    xdfPatches,
    xdfFunctions,
  ]);

  useEffect(() => {
    if (!isDesktop || !hasEmittedSnapshotRef.current) return;
    void emitWorkspaceSyncEvent({
      type: 'select-map',
      mapId: selectedMapId ?? '',
    });
  }, [isDesktop, selectedMapId]);

  const remoteRefreshCountRef = useRef(0);
  const diffRegionsRef = useRef(diffRegions);
  diffRegionsRef.current = diffRegions;
  const prevNavActiveDocRef = useRef<string | null>(activeDocId);

  useEffect(() => {
    if (prevNavActiveDocRef.current === activeDocId) return;
    prevNavActiveDocRef.current = activeDocId;
    const { tabs: docTabs, activeTabId: docActiveTabId } = useWorkspaceTabsStore.getState();
    const targetTab = docTabs.find((t) => t.id === docActiveTabId) ?? docTabs[0];
    if (targetTab) {
      syncStudioToTab(targetTab);
    } else {
      setFocusedRailItem((cur) =>
        cur === 'hex' || cur === 'waveform' || cur === 'memory-map' ? null : cur
      );
      setLayoutPreset((prev) =>
        prev === 'full_waveform' || prev === 'memory_map' || prev === 'full_3d' || prev === 'split_3d'
          ? 'standard'
          : prev
      );
    }
  }, [activeDocId, syncStudioToTab, setFocusedRailItem, setLayoutPreset]);

  useEffect(() => {
    if (!isDesktop || romRevision === 0) return;
    if (remoteRefreshCountRef.current > 0) return;
    if (remoteRomSyncRef.current !== null && romRevision <= remoteRomSyncRef.current) {
      return;
    }
    remoteRomSyncRef.current = romRevision;
    void emitWorkspaceSyncEvent({ type: 'rom-updated', activeDocId, revision: romRevision });
  }, [isDesktop, romRevision, activeDocId]);

  useEffect(() => {
    const unsub = subscribeWorkspaceSyncEvents((ev) => {
      if (ev.sourceWindowId && ev.sourceWindowId === WORKSPACE_SYNC_SENDER_ID) {
        return;
      }
      if (ev.type === 'request-snapshot') {
        const st = useMapStore.getState();
        void emitWorkspaceSyncEvent({
          type: 'workspace-snapshot',
          maps: st.maps,
          selectedMapId: st.selectedMapId,
          diffs: diffRegionsRef.current,
          xdfMeta: {
            headerMeta: st.xdfHeaderMeta,
            lookupTables: st.xdfLookupTables,
            syncGroups: st.xdfSyncGroups,
            checksums: st.xdfChecksums,
            patches: st.xdfPatches,
            functions: st.xdfFunctions,
            includes: st.xdfIncludes,
            merges: st.xdfMerges,
            signatureMatch: st.xdfSignatureMatch,
          },
        });
      } else if (ev.type === 'add-maps') {
        const resolved = addMaps(ev.maps);
        const target = resolved[0] ?? ev.maps[0];
        if (ev.selectFirst && target) {
          selectMap(target.id);
          syncMapTab(target, 'map-table');
        }
      } else if (ev.type === 'select-map') {
        if (!ev.mapId) {
          selectMap(null);
          return;
        }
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
          remoteRefreshCountRef.current += 1;
          void refreshRomSession()
            .then(() => {
              remoteRomSyncRef.current = Math.max(
                remoteRomSyncRef.current ?? 0,
                useMapStore.getState().romRevision
              );
              if (
                ev.checksumOk !== undefined &&
                (ev.activeDocId === undefined || useMapStore.getState().activeDocId === ev.activeDocId)
              ) {
                useMapStore.getState().setChecksumStatus(ev.checksumOk ? 'valid' : 'invalid');
              }
            })
            .catch((err) => {
              console.warn('Failed to refresh ROM session from workspace sync:', err);
            })
            .finally(() => {
              remoteRefreshCountRef.current = Math.max(0, remoteRefreshCountRef.current - 1);
            });
        } else if (
          ev.checksumOk !== undefined &&
          (ev.activeDocId === undefined || useMapStore.getState().activeDocId === ev.activeDocId)
        ) {
          useMapStore.getState().setChecksumStatus(ev.checksumOk ? 'valid' : 'invalid');
        }
      }
    });
    return unsub;
  }, [addMaps, selectMap, syncMapTab, updateMapDef, handleJumpToWaveform, refreshRomSession]);

  return {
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
  };
}
