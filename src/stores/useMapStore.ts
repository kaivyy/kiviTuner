import { create } from 'zustand';
import type { MapDef } from '../types/kivi.ts';
import {
  isDesktopApp,
  bridgeHydrateWorkspaceAxes,
  bridgeSetRomBaseAddress,
  bridgeUpdateMapMatrix,
  bridgeUpdateMapMatrixWithOutcome,
} from '../lib/tauriBridge.ts';
import {
  bridgeGetUndoStatus,
  bridgeGetWorkspaceMaps,
  bridgePatchCoupledMapCells,
  computeHashesLocal,
  type CoupledSlaveInput,
} from '../lib/bridge/windowBridge.ts';
import { applyCoupledWritesToRom } from '../lib/coupledMaps.ts';
import {
  extractMatrixWithStatusFromRom,
} from '../lib/matrixRom.ts';
import {
  EMPTY_ROM_FIELDS,
  assertWritableMap,
  clearMatrixCache,
  collectSyncTargets,
  computeMatrixCellDiffs,
  desktopDocMeta,
  diffByteSlices,
  enqueueMapSync,
  enqueueWrite,
  getActiveBrowserSlot,
  invalidateMatrixCacheForRanges,
  mapsNeedAxisHydration,
  nextMonotonicWorkspaceRevision,
  patchesToDirtyRanges,
  pushBrowserUndo,
  rt,
  saveDesktopDocMeta,
  syncActiveRomDocumentSummary,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type MapStoreState,
  type RecentRomEntry,
} from './mapStoreState.ts';
import { createDefsAndRomSlice } from './slices/mapDefsAndRomSlice.ts';
import { DEFAULT_MAP_EXPLORER_FILTER_STATE } from '../components/editor/mapExplorerFilterModel.ts';
import {
  createCellEditsSlice,
  extractStatusAndRawForMap,
} from './slices/mapCellEditsSlice.ts';
import { createSessionAndProjectSlice } from './slices/mapSessionProjectSlice.ts';
import { useWorkspaceTabsStore } from './useWorkspaceTabsStore.ts';
import { bridgeClearWorkspaceRecentRoms } from '../lib/bridge/sessionHistoryBridge.ts';

export type { MapStoreState, RecentRomEntry };

async function hydrateAndSyncMaps(
  maps: MapDef[],
  romData: Uint8Array | null,
  targetDocId: string | null,
  targetDocSeq: number,
  targetDefSeq: number = rt.defOpSeq,
  pushDefsToBackend = false
): Promise<MapDef[]> {
  if (maps.length === 0 || !mapsNeedAxisHydration(maps)) return maps;
  const myHydrateSeq = ++rt.hydrateSeq;
  const capturedRomRev = useMapStore.getState().romRevision;
  const capturedMapsRev = useMapStore.getState().mapsRevision;
  if (isDesktopApp() && !pushDefsToBackend) {
    let backendMaps: MapDef[] | null;
    try {
      backendMaps = await bridgeGetWorkspaceMaps();
    } catch (err) {
      console.warn('hydrateAndSyncMaps failed:', err);
      return useMapStore.getState().maps;
    }
    const cur = useMapStore.getState();
    if (
      myHydrateSeq !== rt.hydrateSeq ||
      targetDocSeq !== rt.docOpSeq ||
      targetDefSeq !== rt.defOpSeq ||
      cur.activeDocId !== targetDocId ||
      cur.romRevision !== capturedRomRev ||
      cur.mapsRevision !== capturedMapsRev ||
      !Array.isArray(backendMaps) ||
      backendMaps.length === 0
    ) {
      return cur.maps;
    }
    useMapStore.setState({ maps: backendMaps });
    saveDesktopDocMeta(useMapStore.getState());
    return backendMaps;
  }
  let hydrated: MapDef[];
  try {
    hydrated = await bridgeHydrateWorkspaceAxes(maps, romData);
  } catch (err) {
    console.warn('hydrateAndSyncMaps failed:', err);
    return useMapStore.getState().maps;
  }
  const cur = useMapStore.getState();
  if (
    myHydrateSeq !== rt.hydrateSeq ||
    targetDocSeq !== rt.docOpSeq ||
    targetDefSeq !== rt.defOpSeq ||
    cur.activeDocId !== targetDocId ||
    cur.romRevision !== capturedRomRev ||
    cur.mapsRevision !== capturedMapsRev
  ) {
    return cur.maps;
  }
  const slot = getActiveBrowserSlot(targetDocId);
  if (slot) slot.maps = hydrated;
  useMapStore.setState({ maps: hydrated });
  if (isDesktopApp()) {
    saveDesktopDocMeta(useMapStore.getState());
    enqueueMapSync(targetDocSeq, targetDefSeq, hydrated);
  }
  return hydrated;
}


export const useMapStore = create<MapStoreState>((set, get) => ({
  ...EMPTY_ROM_FIELDS,
  isDesktop: isDesktopApp(),
  recentRoms: [],
  mapFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.query,
  sourceFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.source,
  paramTypeFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.paramType,
  statusFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.statusFilter,
  modifiedOnly: DEFAULT_MAP_EXPLORER_FILTER_STATE.modifiedOnly,
  explorerMode: DEFAULT_MAP_EXPLORER_FILTER_STATE.mode,
  visFilterMode: DEFAULT_MAP_EXPLORER_FILTER_STATE.visFilterMode,
  visLevelFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.visLevelFilter,
  promptBeforeSyncGroup: true,
  lastBulkEditReport: null,

  ...(createDefsAndRomSlice(set, get, hydrateAndSyncMaps) as Omit<
    MapStoreState,
    | 'isDesktop'
    | 'recentRoms'
    | 'mapFilter'
    | 'sourceFilter'
    | 'paramTypeFilter'
    | 'statusFilter'
    | 'modifiedOnly'
    | 'explorerMode'
    | 'visFilterMode'
    | 'visLevelFilter'
    | 'promptBeforeSyncGroup'
    | 'lastBulkEditReport'
    | 'setRomBaseAddress'
    | 'updateMatrix'
    | 'clearRecentRoms'
    | 'reset'
  >),
  ...(createCellEditsSlice(set, get, hydrateAndSyncMaps) as Record<string, never>),
  ...(createSessionAndProjectSlice(set, get, hydrateAndSyncMaps) as Record<string, never>),

  setRomBaseAddress: async (address) => {
    let accepted = false;
    set((state) => {
      // An address describes a specific ROM. Without one there is nothing to
      // attach it to, so refuse rather than hold an orphaned value.
      if (!state.romLoaded && !state.romData) return state;
      accepted = true;
      const activeSlot = getActiveBrowserSlot(state.activeDocId);
      if (activeSlot) activeSlot.baseAddress = address;
      return { romBaseAddress: address };
    });
    if (accepted && isDesktopApp()) {
      try {
        await bridgeSetRomBaseAddress(address);
      } catch (err) {
        console.warn('Failed to persist desktop ROM base address:', err);
      }
    }
  },


  updateMatrix: async (mapDef, matrix) => {
    assertWritableMap(mapDef);
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    await enqueueWrite(async () => {
      assertWritableMap(mapDef);
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
      const state = get();
      const prevActive = state.selectedMapId === mapDef.id ? state.activeMatrix : undefined;
      if (state.selectedMapId === mapDef.id) {
        set({ activeMatrix: matrix });
      }
      try {
        const coupledTargets = collectSyncTargets(
          state.coupledLinks,
          state.xdfSyncGroups,
          state.maps,
          mapDef
        );
        const prevRom = state.romData;
        const desktop = isDesktopApp();
        const beforeMatrix =
          coupledTargets.length > 0
            ? (prevActive ??
              (desktop
                ? (await extractStatusAndRawForMap(mapDef, null, state.maps, true)).activeMatrix
                : prevRom
                  ? extractMatrixWithStatusFromRom(prevRom, mapDef, state.maps).matrix
                  : null))
            : null;
        const diffEdits = beforeMatrix ? computeMatrixCellDiffs(beforeMatrix, matrix) : [];

        let mutationOutcome: Awaited<ReturnType<typeof bridgePatchCoupledMapCells>> = null;
        if (desktop) {
          if (coupledTargets.length > 0 && diffEdits.length > 0) {
            mutationOutcome = await bridgePatchCoupledMapCells(
              mapDef,
              diffEdits,
              coupledTargets.map(
                ({ link, target }): CoupledSlaveInput => ({
                  map_def: target,
                  mode: link.mode,
                })
              ),
              `Edit ${mapDef.name}`,
              targetDocId
            );
          } else {
            mutationOutcome = await bridgeUpdateMapMatrixWithOutcome(mapDef, matrix, targetDocId);
          }
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          const undoStatus = mutationOutcome?.undo ?? (await bridgeGetUndoStatus());
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          const refreshedSnap =
            get().selectedMapId === mapDef.id
              ? await extractStatusAndRawForMap(mapDef, null, get().maps, true)
              : undefined;
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          const dirtyRanges = mutationOutcome?.dirty_ranges ?? [];
          const prevRev = get().romRevision;
          const nextRev = mutationOutcome?.rom_revision ?? prevRev + 1;
          rt.extractSeq += 1;
          rt.checksumSeq += 1;
          invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, nextRev);
          set((s) => ({
            checksumStatus: null,
            checksumNotice: null,
            ...(mutationOutcome?.hashes ? { hashes: mutationOutcome.hashes } : {}),
            undoStatus,
            romDocuments: syncActiveRomDocumentSummary(
              s.romDocuments,
              s.activeDocId,
              mutationOutcome?.hashes,
              undoStatus
            ),
            romRevision: nextRev,
            lastDirtyRanges: dirtyRanges,
            workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
            ...(refreshedSnap && s.selectedMapId === mapDef.id && s.activeDocId === targetDocId
              ? {
                  activeMatrix: refreshedSnap.activeMatrix,
                  engineeringMatrix: refreshedSnap.engineeringMatrix,
                  rawMatrix: refreshedSnap.rawMatrix,
                  matrixFailedCells: refreshedSnap.matrixFailedCells,
                  matrixConversionError: refreshedSnap.matrixConversionError,
                }
              : {}),
          }));
          if (mutationOutcome?.axes_changed !== false) {
            void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
          }
          return;
        }

        const nextRom =
          prevRom && coupledTargets.length > 0 && diffEdits.length > 0
            ? applyCoupledWritesToRom(
                prevRom,
                mapDef,
                diffEdits,
                coupledTargets.map(({ link, target }) => ({
                  mapDef: target,
                  mode: link.mode,
                })),
                state.maps
              )
            : await bridgeUpdateMapMatrix(mapDef, matrix, prevRom, undefined, state.maps);
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;

        if (nextRom) {
          const patches = prevRom ? diffByteSlices(prevRom, nextRom) : [];
          const dirtyRanges = patchesToDirtyRanges(patches);
          const prevRev = rt.browserRevision;
          rt.browserRevision += 1;
          rt.extractSeq += 1;
          invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, rt.browserRevision);
          const hashes = computeHashesLocal(nextRom);
          const refreshedSnap =
            get().selectedMapId === mapDef.id
              ? await extractStatusAndRawForMap(mapDef, nextRom, state.maps, false)
              : undefined;
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          rt.checksumSeq += 1;
          const slot = getActiveBrowserSlot(targetDocId);
          if (slot && prevRom) {
            pushBrowserUndo(slot, `Edit ${mapDef.name}`, patches);
            slot.romData = nextRom;
            slot.hashes = hashes;
            slot.checksumStatus = null;
            slot.checksumNotice = null;
          }
          set((s) => ({
            romData: nextRom,
            hashes,
            checksumStatus: null,
            checksumNotice: null,
            romRevision: rt.browserRevision,
            lastDirtyRanges: dirtyRanges,
            workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
            undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
            romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
            ...(refreshedSnap && s.selectedMapId === mapDef.id && s.activeDocId === targetDocId
              ? {
                  activeMatrix: refreshedSnap.activeMatrix,
                  engineeringMatrix: refreshedSnap.engineeringMatrix,
                  rawMatrix: refreshedSnap.rawMatrix,
                  matrixFailedCells: refreshedSnap.matrixFailedCells,
                  matrixConversionError: refreshedSnap.matrixConversionError,
                }
              : {}),
          }));
          void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
        }
      } catch (err) {
        if (
          prevActive !== undefined &&
          rt.docOpSeq === targetDocSeq &&
          get().activeDocId === targetDocId &&
          get().selectedMapId === mapDef.id
        ) {
          set({ activeMatrix: prevActive });
        }
        throw err;
      }
    });
  },


  clearRecentRoms: () => {
    set({ recentRoms: [] });
    void bridgeClearWorkspaceRecentRoms().catch((err) => {
      console.warn('Failed to clear persisted recent ROMs:', err);
    });
  },

  reset: () => {
    clearMatrixCache();
    rt.docOpSeq += 1;
    rt.defOpSeq += 1;
    rt.extractSeq += 1;
    rt.hydrateSeq += 1;
    rt.checksumSeq += 1;
    rt.fixChecksumSeq += 1;
    rt.docListSeq += 1;
    rt.safetySeq += 1;
    rt.verifySeq += 1;
    rt.browserDocs = [];
    rt.browserRevision = 0;
    desktopDocMeta.clear();
    useWorkspaceTabsStore.getState().reset();
    set({
      ...EMPTY_ROM_FIELDS,
      recentRoms: [],
      mapFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.query,
      sourceFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.source,
      paramTypeFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.paramType,
      statusFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.statusFilter,
      modifiedOnly: DEFAULT_MAP_EXPLORER_FILTER_STATE.modifiedOnly,
      explorerMode: DEFAULT_MAP_EXPLORER_FILTER_STATE.mode,
      visFilterMode: DEFAULT_MAP_EXPLORER_FILTER_STATE.visFilterMode,
      visLevelFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.visLevelFilter,
      promptBeforeSyncGroup: true,
      lastBulkEditReport: null,
    });
  },
}));
