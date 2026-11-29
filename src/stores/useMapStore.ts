import { create } from 'zustand';
import type { MapDef } from '../types/kivi.ts';
import {
  isDesktopApp,
  bridgeExtractMapMatrix,
  bridgeHydrateWorkspaceAxes,
  bridgeSetRomBaseAddress,
  bridgeUpdateMapMatrix,
} from '../lib/tauriBridge.ts';
import {
  bridgeGetUndoStatus,
  bridgePatchCoupledMapCells,
  computeHashesLocal,
  type CoupledSlaveInput,
} from '../lib/bridge/windowBridge.ts';
import { applyCoupledWritesToRom } from '../lib/coupledMaps.ts';
import { extractMatrixFromRom } from '../lib/matrixRom.ts';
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
  mapsNeedAxisHydration,
  pushBrowserUndo,
  rt,
  saveDesktopDocMeta,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type MapStoreState,
  type RecentRomEntry,
} from './mapStoreState.ts';
import { createDefsAndRomSlice } from './slices/mapDefsAndRomSlice.ts';
import { createCellEditsSlice } from './slices/mapCellEditsSlice.ts';
import { createSessionAndProjectSlice } from './slices/mapSessionProjectSlice.ts';

export type { MapStoreState, RecentRomEntry };

async function hydrateAndSyncMaps(
  maps: MapDef[],
  romData: Uint8Array | null,
  targetDocId: string | null,
  targetDocSeq: number,
  targetDefSeq: number = rt.defOpSeq
): Promise<MapDef[]> {
  if (maps.length === 0 || !mapsNeedAxisHydration(maps)) return maps;
  const hydrated = await bridgeHydrateWorkspaceAxes(maps, romData);
  if (
    targetDocSeq !== rt.docOpSeq ||
    targetDefSeq !== rt.defOpSeq ||
    useMapStore.getState().activeDocId !== targetDocId
  ) {
    return maps;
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
  visFilterMode: 'all',
  visLevelFilter: 0,
  promptBeforeSyncGroup: true,
  lastBulkEditReport: null,

  ...(createDefsAndRomSlice(set, get, hydrateAndSyncMaps) as Omit<
    MapStoreState,
    'isDesktop' | 'recentRoms' | 'visFilterMode' | 'visLevelFilter' | 'promptBeforeSyncGroup' | 'lastBulkEditReport' | 'setRomBaseAddress' | 'updateMatrix' | 'clearRecentRoms' | 'reset'
  >),
  ...(createCellEditsSlice(set, get, hydrateAndSyncMaps) as Record<string, never>),
  ...(createSessionAndProjectSlice(set, get, hydrateAndSyncMaps) as Record<string, never>),

  setRomBaseAddress: (address) => {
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
      void bridgeSetRomBaseAddress(address);
    }
  },


  updateMatrix: async (mapDef, matrix) => {
    assertWritableMap(mapDef);
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;
    const prevActive = get().selectedMapId === mapDef.id ? get().activeMatrix : undefined;
    if (get().selectedMapId === mapDef.id) {
      set({ activeMatrix: matrix });
    }

    await enqueueWrite(async () => {
      assertWritableMap(mapDef);
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
      const state = get();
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
                ? await bridgeExtractMapMatrix(mapDef, null)
                : prevRom
                  ? extractMatrixFromRom(prevRom, mapDef, state.maps)
                  : null))
            : null;
        const diffEdits = beforeMatrix ? computeMatrixCellDiffs(beforeMatrix, matrix) : [];

        if (desktop) {
          if (coupledTargets.length > 0 && diffEdits.length > 0) {
            await bridgePatchCoupledMapCells(
              mapDef,
              diffEdits,
              coupledTargets.map(
                ({ link, target }): CoupledSlaveInput => ({
                  map_def: target,
                  mode: link.mode,
                })
              ),
              `Edit ${mapDef.name}`
            );
          } else {
            await bridgeUpdateMapMatrix(mapDef, matrix, prevRom);
          }
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          const undoStatus = await bridgeGetUndoStatus();
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          set((s) => ({
            checksumStatus: null,
            undoStatus,
            romRevision: s.romRevision + 1,
            workspaceRevision: s.workspaceRevision + 1,
          }));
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
                }))
              )
            : await bridgeUpdateMapMatrix(mapDef, matrix, prevRom);
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;

        if (nextRom) {
          rt.browserRevision += 1;
          const hashes = computeHashesLocal(nextRom);
          const slot = getActiveBrowserSlot(targetDocId);
          if (slot && prevRom) {
            pushBrowserUndo(slot, `Edit ${mapDef.name}`, diffByteSlices(prevRom, nextRom));
            slot.romData = nextRom;
            slot.hashes = hashes;
          }
          set({
            romData: nextRom,
            hashes,
            checksumStatus: null,
            romRevision: rt.browserRevision,
            workspaceRevision: rt.browserRevision,
            undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
            romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
          });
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


  clearRecentRoms: () => set({ recentRoms: [] }),

  reset: () => {
    clearMatrixCache();
    rt.docOpSeq += 1;
    rt.defOpSeq += 1;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.verifySeq += 1;
    rt.browserDocs = [];
    rt.browserRevision = 0;
    desktopDocMeta.clear();
    set({
      ...EMPTY_ROM_FIELDS,
      recentRoms: [],
      visFilterMode: 'all',
      visLevelFilter: 0,
      promptBeforeSyncGroup: true,
      lastBulkEditReport: null,
    });
  },
}));
