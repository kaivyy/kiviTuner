import type { MapDef } from '../../types/kivi.ts';
import {
  isDesktopApp,
  bridgeExtractMapMatrix,
  bridgeExtractMapMatrixWithStatus,
  bridgeExtractOriginalMapMatrix,
  bridgeExtractMapRawMatrix,
} from '../../lib/tauriBridge.ts';
import { bridgeApplyXdfPatch, bridgeApplyXdfPatchWorkspace } from '../../lib/workbenchBridge.ts';
import {
  bridgeGetRomSessionSummary,
  bridgePatchMapCells,
  bridgePatchCoupledMapCells,
  bridgePatchMapRawCells,
  bridgePatchMapAxisAndResample,
  bridgeRevertMapCellsToOriginal,
  bridgePatchRomBytes,
  bridgeUndoRomEdit,
  bridgeRedoRomEdit,
  bridgeGetUndoStatus,
  computeHashesLocal,
  type CoupledSlaveInput,
  type PatchCommitOutcome,
} from '../../lib/bridge/windowBridge.ts';
import {
  applyCoupledWritesToRom,
  computeCoupledSlaveMatrix,
  propagateMasterMatrixDiffToSlavesRom,
} from '../../lib/coupledMaps.ts';
import {
  extractMatrixWithStatusFromRom,
  MAX_REVERT_CELLS,
  revertMapCellsBytes,
  writeAxisAndResampleToRom,
  writeCellsToRom,
  writeRawCellsToRom,
} from '../../lib/matrixRom.ts';
import {
  assertWritableMap,
  buildMatrixCacheKey,
  collectSyncTargets,
  computeMatrixCellDiffs,
  diffByteSlices,
  enqueueWrite,
  getActiveBrowserSlot,
  getCachedMatrix,
  invalidateMatrixCacheForRanges,
  nextMonotonicWorkspaceRevision,
  patchesToDirtyRanges,
  pushBrowserUndo,
  putCachedMatrix,
  rt,
  syncActiveRomDocumentSummary,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type HydrateAndSyncFn,
  type MapStoreState,
  type StoreGet,
  type StoreSet,
} from '../mapStoreState.ts';

export interface ExtractedStatusSnapshot {
  activeMatrix: number[][];
  engineeringMatrix: Array<Array<number | null>>;
  rawMatrix: number[][];
  matrixFailedCells: Array<[number, number]>;
  matrixConversionError: string | null;
}

/**
 * Shared authoritative extractor for active matrix, nullable engineering matrix,
 * raw ROM matrix, and scaling conversion error status. Never substitutes raw
 * ROM values into the engineering matrix when scaling fails.
 */
export async function extractStatusAndRawForMap(
  mapDef: MapDef,
  romData: Uint8Array | null,
  allMaps: MapDef[],
  desktop: boolean
): Promise<ExtractedStatusSnapshot> {
  if (desktop) {
    const status = await bridgeExtractMapMatrixWithStatus(mapDef, null, allMaps);
    const raw =
      status.rawMatrix && status.rawMatrix.length > 0
        ? status.rawMatrix
        : await bridgeExtractMapRawMatrix(mapDef, null).catch((err) => {
            // Preserve scaling/bounds status banner when secondary raw fetch also rejects.
            if (status.conversionError) return [];
            throw err;
          });
    const engineeringMatrix =
      status.engineeringMatrix.length > 0
        ? status.engineeringMatrix
        : raw.map((row) => row.map(() => null));
    const failedCells =
      status.failedCells.length > 0
        ? status.failedCells
        : status.engineeringMatrix.length === 0 && raw.length > 0
          ? raw.flatMap((row, r) => row.map((_, c): [number, number] => [r, c]))
          : [];
    const activeMatrix =
      status.matrix.length > 0
        ? status.matrix
        : raw.map((row) => row.map(() => Number.NaN));
    return {
      activeMatrix,
      engineeringMatrix,
      rawMatrix: raw,
      matrixFailedCells: failedCells,
      matrixConversionError: status.conversionError,
    };
  }
  if (!romData) {
    return {
      activeMatrix: [],
      engineeringMatrix: [],
      rawMatrix: [],
      matrixFailedCells: [],
      matrixConversionError: null,
    };
  }
  const status = extractMatrixWithStatusFromRom(romData, mapDef, allMaps);
  return {
    activeMatrix: status.matrix,
    engineeringMatrix: status.engineeringMatrix,
    rawMatrix: status.rawMatrix,
    matrixFailedCells: status.failedCells,
    matrixConversionError: status.conversionError,
  };
}

/**
 * Extracts active status snapshot together with stock baseline matrix.
 * When active scaling fails (`matrixConversionError`), stock scaling failure is
 * tolerated so the raw fallback view can still open instead of throwing.
 */
export async function extractMatrixWithStockForMap(
  mapDef: MapDef,
  romData: Uint8Array | null,
  originalRomData: Uint8Array | null,
  allMaps: MapDef[],
  desktop: boolean
): Promise<{ snapshot: ExtractedStatusSnapshot; stock: number[][] | null }> {
  if (desktop) {
    const [snapshot, stockOutcome] = await Promise.all([
      extractStatusAndRawForMap(mapDef, null, allMaps, true),
      bridgeExtractOriginalMapMatrix(mapDef, null).then(
        (data) => ({ data, err: null as unknown }),
        (err) => ({ data: null as number[][] | null, err })
      ),
    ]);
    if (stockOutcome.err && !snapshot.matrixConversionError) {
      throw stockOutcome.err;
    }
    return { snapshot, stock: stockOutcome.data };
  }
  const snapshot = await extractStatusAndRawForMap(mapDef, romData, allMaps, false);
  const stock = originalRomData
    ? await bridgeExtractOriginalMapMatrix(mapDef, originalRomData)
    : null;
  return { snapshot, stock };
}

/**
 * Propagates master matrix changes to coupled slave maps over desktop IPC,
 * aborting before any read or write if the active document changed.
 */
async function propagateDesktopCoupledSlaves(
  mapDef: MapDef,
  masterBefore: number[][],
  coupledTargets: ReturnType<typeof collectSyncTargets>,
  label: string | undefined,
  initialOutcome: PatchCommitOutcome,
  expectedDocId: string | null,
  isStaleDoc: () => boolean
): Promise<PatchCommitOutcome | null> {
  if (isStaleDoc()) return null;
  const masterAfter = await bridgeExtractMapMatrix(mapDef, null);
  if (isStaleDoc()) return null;
  const diffEdits = computeMatrixCellDiffs(masterBefore, masterAfter);
  let outcome = initialOutcome;
  for (const { link, target } of coupledTargets) {
    if (diffEdits.length === 0) break;
    if (isStaleDoc()) return null;
    const slaveBefore = await bridgeExtractMapMatrix(target, null);
    if (isStaleDoc()) return null;
    const { slaveEdits } = computeCoupledSlaveMatrix(
      masterBefore,
      slaveBefore,
      diffEdits,
      link.mode
    );
    if (slaveEdits.length > 0) {
      const nextOutcome = await bridgePatchMapCells(target, slaveEdits, label, expectedDocId);
      if (nextOutcome) {
        const mergedRanges: Array<[number, number]> = [
          ...(outcome.dirty_ranges ?? []),
          ...(nextOutcome.dirty_ranges ?? []),
        ];
        outcome = {
          ...nextOutcome,
          dirty_ranges: mergedRanges,
          axes_changed:
            outcome.axes_changed === true || nextOutcome.axes_changed === true
              ? true
              : outcome.axes_changed === false && nextOutcome.axes_changed === false
                ? false
                : undefined,
        };
      }
      if (isStaleDoc()) return null;
    }
  }
  return outcome;
}

export function createCellEditsSlice(
  set: StoreSet,
  get: StoreGet,
  hydrateAndSyncMaps: HydrateAndSyncFn
): Partial<MapStoreState> {
  return {
  extractMatrix: async (mapDef) => {
    const state = get();
    const myDocId = state.activeDocId;
    const rev = state.romRevision;
    const myMapsRev = state.mapsRevision;
    const cacheKey = buildMatrixCacheKey(myDocId, rev, mapDef, myMapsRev);
    const cached = getCachedMatrix(cacheKey);
    if (cached) {
      rt.extractSeq += 1;
      if (
        state.selectedMapId === mapDef.id &&
        state.activeDocId === myDocId &&
        (state.activeMatrix !== cached.active ||
          state.engineeringMatrix !== cached.engineeringMatrix ||
          state.baseMatrix !== cached.base ||
          state.rawMatrix !== cached.raw ||
          state.matrixConversionError !== cached.conversionError)
      ) {
        set({
          activeMatrix: cached.active,
          engineeringMatrix: cached.engineeringMatrix,
          baseMatrix: cached.base,
          rawMatrix: cached.raw,
          matrixFailedCells: cached.failedCells,
          matrixConversionError: cached.conversionError,
        });
      }
      return cached.active;
    }

    const seq = ++rt.extractSeq;
    const myDocSeq = rt.docOpSeq;
    const desktop = isDesktopApp();
    const isStaleExtract = (): boolean => {
      const cur = get();
      return (
        seq !== rt.extractSeq ||
        myDocSeq !== rt.docOpSeq ||
        cur.activeDocId !== myDocId ||
        cur.selectedMapId !== mapDef.id ||
        cur.romRevision !== rev ||
        cur.mapsRevision !== myMapsRev
      );
    };

    if (desktop) {
      const {
        snapshot: {
          activeMatrix: resolvedMatrix,
          engineeringMatrix,
          rawMatrix: raw,
          matrixFailedCells,
          matrixConversionError: conversionError,
        },
        stock,
      } = await extractMatrixWithStockForMap(mapDef, null, null, state.maps, true);
      if (isStaleExtract()) {
        return get().activeMatrix ?? resolvedMatrix;
      }
      const base =
        !conversionError && stock && stock.length > 0
          ? stock
          : conversionError
            ? []
            : resolvedMatrix.map((row) => [...row]);
      putCachedMatrix(
        cacheKey,
        resolvedMatrix,
        base,
        raw,
        conversionError,
        engineeringMatrix,
        matrixFailedCells,
        { docId: myDocId, revision: rev, mapDef }
      );
      set({
        activeMatrix: resolvedMatrix,
        engineeringMatrix,
        baseMatrix: base,
        rawMatrix: raw,
        matrixFailedCells,
        matrixConversionError: conversionError,
      });
      return resolvedMatrix;
    }

    const {
      activeMatrix: resolvedMatrix,
      engineeringMatrix,
      rawMatrix: raw,
      matrixFailedCells,
      matrixConversionError: conversionError,
    } = await extractStatusAndRawForMap(mapDef, state.romData, state.maps, false);
    const stock = state.originalRomData
      ? await bridgeExtractOriginalMapMatrix(mapDef, state.originalRomData)
      : null;
    if (isStaleExtract()) {
      return get().activeMatrix ?? resolvedMatrix;
    }
    const base = stock && stock.length > 0 ? stock : resolvedMatrix.map((row) => [...row]);
    putCachedMatrix(
      cacheKey,
      resolvedMatrix,
      base,
      raw,
      conversionError,
      engineeringMatrix,
      matrixFailedCells,
      { docId: myDocId, revision: rev, mapDef }
    );
    set({
      activeMatrix: resolvedMatrix,
      engineeringMatrix,
      baseMatrix: base,
      rawMatrix: raw,
      matrixFailedCells,
      matrixConversionError: conversionError,
    });
    return resolvedMatrix;
  },

  patchActiveMapCells: async (mapDef, edits, label) => {
    assertWritableMap(mapDef);
    if (edits.length === 0) return;
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    await enqueueWrite(async () => {
      assertWritableMap(mapDef);
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
      const state = get();
      const prevActive =
        state.activeMatrix && state.selectedMapId === mapDef.id
          ? state.activeMatrix.map((r) => [...r])
          : undefined;
      if (state.activeMatrix && state.selectedMapId === mapDef.id) {
        const patched = state.activeMatrix.map((r) => [...r]);
        for (const edit of edits) {
          if (
            edit.row >= 0 &&
            edit.row < patched.length &&
            edit.col >= 0 &&
            edit.col < patched[edit.row].length
          ) {
            patched[edit.row][edit.col] = edit.value;
          }
        }
        set({ activeMatrix: patched });
      }
      try {
        const coupledTargets = collectSyncTargets(
          state.coupledLinks,
          state.xdfSyncGroups,
          state.maps,
          mapDef
        );

        if (isDesktopApp()) {
          const outcome =
            coupledTargets.length > 0
              ? await bridgePatchCoupledMapCells(
                  mapDef,
                  edits,
                  coupledTargets.map(
                    ({ link, target }): CoupledSlaveInput => ({
                      map_def: target,
                      mode: link.mode,
                    })
                  ),
                  label,
                  targetDocId
                )
              : await bridgePatchMapCells(mapDef, edits, label, targetDocId);
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          const refreshedSnap =
            get().selectedMapId === mapDef.id
              ? await extractStatusAndRawForMap(mapDef, null, get().maps, true)
              : undefined;
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          if (outcome) {
            const dirtyRanges = outcome.dirty_ranges ?? [];
            const prevRev = get().romRevision;
            const nextRev = outcome.rom_revision ?? prevRev + 1;
            rt.extractSeq += 1;
            rt.checksumSeq += 1;
            invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, nextRev);
            set((s) => ({
              hashes: outcome.hashes,
              undoStatus: outcome.undo,
              romDocuments: syncActiveRomDocumentSummary(s.romDocuments, s.activeDocId, outcome.hashes, outcome.undo),
              checksumStatus: null,
              checksumNotice: null,
              romRevision: nextRev,
              lastDirtyRanges: dirtyRanges,
              workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
              ...(refreshedSnap && s.selectedMapId === mapDef.id
                ? {
                    activeMatrix: refreshedSnap.activeMatrix,
                    engineeringMatrix: refreshedSnap.engineeringMatrix,
                    rawMatrix: refreshedSnap.rawMatrix,
                    matrixFailedCells: refreshedSnap.matrixFailedCells,
                    matrixConversionError: refreshedSnap.matrixConversionError,
                  }
                : {}),
            }));
          }
          if (outcome?.axes_changed !== false) {
            void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
          }
          return;
        }

        if (!state.romData) return;
        const nextRom =
          coupledTargets.length > 0
            ? applyCoupledWritesToRom(
                state.romData,
                mapDef,
                edits,
                coupledTargets.map(({ link, target }) => ({
                  mapDef: target,
                  mode: link.mode,
                })),
                state.maps
              )
            : writeCellsToRom(state.romData, mapDef, edits, state.maps);
        const hashes = computeHashesLocal(nextRom);
        const refreshedSnap =
          get().selectedMapId === mapDef.id
            ? await extractStatusAndRawForMap(mapDef, nextRom, state.maps, false)
            : undefined;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
        const patches = diffByteSlices(state.romData, nextRom);
        const dirtyRanges = patchesToDirtyRanges(patches);
        const prevRev = rt.browserRevision;
        rt.browserRevision += 1;
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, rt.browserRevision);
        const slot = getActiveBrowserSlot(targetDocId);
        if (slot) {
          const defaultLabel =
            coupledTargets.length > 0
              ? `Coupled Edit ${mapDef.name} + ${coupledTargets.length} slave(s)`
              : `Edit ${mapDef.name}`;
          pushBrowserUndo(slot, label ?? defaultLabel, patches);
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

  patchActiveMapRawCells: async (mapDef, edits, label) => {
    assertWritableMap(mapDef);
    if (edits.length === 0) return;
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    await enqueueWrite(async () => {
      assertWritableMap(mapDef);
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
      const state = get();
      const prevRaw =
        state.rawMatrix && state.selectedMapId === mapDef.id
          ? state.rawMatrix.map((r) => [...r])
          : undefined;
      if (state.rawMatrix && state.selectedMapId === mapDef.id) {
        const patchedRaw = state.rawMatrix.map((r) => [...r]);
        for (const edit of edits) {
          if (
            edit.row >= 0 &&
            edit.row < patchedRaw.length &&
            edit.col >= 0 &&
            edit.col < patchedRaw[edit.row].length
          ) {
            patchedRaw[edit.row][edit.col] = edit.value;
          }
        }
        set({ rawMatrix: patchedRaw });
      }
      try {
        const coupledTargets = collectSyncTargets(
          state.coupledLinks,
          state.xdfSyncGroups,
          state.maps,
          mapDef
        );

        if (isDesktopApp()) {
          const isStaleDoc = () => rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId;
          const masterBefore =
            coupledTargets.length > 0
              ? await bridgeExtractMapMatrix(mapDef, null).catch(() => null)
              : null;
          if (isStaleDoc()) return;
          let outcome = await bridgePatchMapRawCells(mapDef, edits, label, targetDocId);
          if (isStaleDoc()) return;
          if (outcome && coupledTargets.length > 0 && masterBefore) {
            const propagated = await propagateDesktopCoupledSlaves(
              mapDef,
              masterBefore,
              coupledTargets,
              label,
              outcome,
              targetDocId,
              isStaleDoc
            );
            if (!propagated) return;
            outcome = propagated;
          }
          const refreshedSnap =
            get().selectedMapId === mapDef.id
              ? await extractStatusAndRawForMap(mapDef, null, get().maps, true)
              : undefined;
          if (isStaleDoc()) return;
          if (outcome) {
            const dirtyRanges = outcome.dirty_ranges ?? [];
            const prevRev = get().romRevision;
            const nextRev = outcome.rom_revision ?? prevRev + 1;
            rt.extractSeq += 1;
            rt.checksumSeq += 1;
            invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, nextRev);
            set((s) => ({
              hashes: outcome.hashes,
              undoStatus: outcome.undo,
              romDocuments: syncActiveRomDocumentSummary(s.romDocuments, s.activeDocId, outcome.hashes, outcome.undo),
              checksumStatus: null,
              checksumNotice: null,
              romRevision: nextRev,
              lastDirtyRanges: dirtyRanges,
              workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
              ...(refreshedSnap && s.selectedMapId === mapDef.id
                ? {
                    activeMatrix: refreshedSnap.activeMatrix,
                    engineeringMatrix: refreshedSnap.engineeringMatrix,
                    rawMatrix: refreshedSnap.rawMatrix,
                    matrixFailedCells: refreshedSnap.matrixFailedCells,
                    matrixConversionError: refreshedSnap.matrixConversionError,
                  }
                : {}),
            }));
          }
          if (outcome?.axes_changed !== false) {
            void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
          }
          return;
        }

        if (!state.romData) return;
        const masterUpdated = writeRawCellsToRom(state.romData, mapDef, edits);
        const nextRom = propagateMasterMatrixDiffToSlavesRom(
          state.romData,
          masterUpdated,
          mapDef,
          coupledTargets.map(({ link, target }) => ({ mapDef: target, mode: link.mode })),
          state.maps
        );
        const hashes = computeHashesLocal(nextRom);
        const refreshedSnap =
          get().selectedMapId === mapDef.id
            ? await extractStatusAndRawForMap(mapDef, nextRom, state.maps, false)
            : undefined;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
        const patches = diffByteSlices(state.romData, nextRom);
        const dirtyRanges = patchesToDirtyRanges(patches);
        const prevRev = rt.browserRevision;
        rt.browserRevision += 1;
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, rt.browserRevision);
        const slot = getActiveBrowserSlot(targetDocId);
        if (slot) {
          pushBrowserUndo(
            slot,
            label ?? `Raw edit ${mapDef.name}`,
            patches
          );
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
      } catch (err) {
        if (
          prevRaw !== undefined &&
          rt.docOpSeq === targetDocSeq &&
          get().activeDocId === targetDocId &&
          get().selectedMapId === mapDef.id
        ) {
          set({ rawMatrix: prevRaw });
        }
        throw err;
      }
    });
  },

  patchMapAxis: async (mapDef, axisKind, newBreakpoints, resampleZ, label) => {
    assertWritableMap(mapDef);
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      assertWritableMap(mapDef);
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgePatchMapAxisAndResample(
          mapDef,
          axisKind,
          newBreakpoints,
          resampleZ,
          label,
          targetDocId
        );
        if (!outcome || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const refreshedSnap =
          get().selectedMapId === mapDef.id
            ? await extractStatusAndRawForMap(mapDef, null, get().maps, true)
            : undefined;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        const dirtyRanges = outcome.dirty_ranges ?? [];
        const prevRev = get().romRevision;
        const nextRev = outcome.rom_revision ?? prevRev + 1;
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, nextRev);
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          romDocuments: syncActiveRomDocumentSummary(s.romDocuments, s.activeDocId, outcome.hashes, outcome.undo),
          checksumStatus: null,
          checksumNotice: null,
          romRevision: nextRev,
          lastDirtyRanges: dirtyRanges,
          workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
          ...(refreshedSnap && s.selectedMapId === mapDef.id
            ? {
                activeMatrix: refreshedSnap.activeMatrix,
                engineeringMatrix: refreshedSnap.engineeringMatrix,
                rawMatrix: refreshedSnap.rawMatrix,
                matrixFailedCells: refreshedSnap.matrixFailedCells,
                matrixConversionError: refreshedSnap.matrixConversionError,
              }
            : {}),
        }));
        if (outcome.axes_changed !== false) {
          await hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        }
        return true;
      }

      if (!state.romData) return false;
      const nextRom = writeAxisAndResampleToRom(
        state.romData,
        mapDef,
        axisKind,
        newBreakpoints,
        resampleZ,
        state.maps
      );
      const patches = diffByteSlices(state.romData, nextRom);
      if (patches.length === 0) return true;
      const hashes = computeHashesLocal(nextRom);
      const refreshedSnap =
        get().selectedMapId === mapDef.id
          ? await extractStatusAndRawForMap(mapDef, nextRom, state.maps, false)
          : undefined;
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const dirtyRanges = patchesToDirtyRanges(patches);
      const prevRev = rt.browserRevision;
      rt.browserRevision += 1;
      rt.extractSeq += 1;
      rt.checksumSeq += 1;
      invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, rt.browserRevision);
      const slot = getActiveBrowserSlot(targetDocId);
      if (slot) {
        const txLabel =
          label ??
          (resampleZ
            ? `Rescale ${mapDef.name} ${axisKind.toUpperCase()} Axis + Resample Z`
            : `Edit ${mapDef.name} ${axisKind.toUpperCase()} Axis`);
        pushBrowserUndo(slot, txLabel, patches);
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
      await hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  patchRomBytes: async (writes, label) => {
    if (writes.length === 0) return false;
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgePatchRomBytes(writes, label, targetDocId);
        if (!outcome || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const refreshedSnap = selectedMap
          ? await extractStatusAndRawForMap(selectedMap, null, get().maps, true)
          : undefined;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        const dirtyRanges = outcome.dirty_ranges ?? [];
        const prevRev = get().romRevision;
        const nextRev = outcome.rom_revision ?? prevRev + 1;
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, nextRev);
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          romDocuments: syncActiveRomDocumentSummary(s.romDocuments, s.activeDocId, outcome.hashes, outcome.undo),
          checksumStatus: null,
          checksumNotice: null,
          romRevision: nextRev,
          lastDirtyRanges: dirtyRanges,
          workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
          ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
            ? {
                activeMatrix: refreshedSnap.activeMatrix,
                engineeringMatrix: refreshedSnap.engineeringMatrix,
                rawMatrix: refreshedSnap.rawMatrix,
                matrixFailedCells: refreshedSnap.matrixFailedCells,
                matrixConversionError: refreshedSnap.matrixConversionError,
              }
            : {}),
        }));
        if (outcome.axes_changed !== false) {
          void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        }
        return true;
      }

      if (!state.romData) return false;
      const nextRom = new Uint8Array(state.romData);
      for (const w of writes) {
        if (
          !Number.isInteger(w.offset) ||
          w.offset < 0 ||
          w.offset + w.bytes.length > nextRom.length
        ) {
          throw new Error(
            `Byte write at offset 0x${Number.isFinite(w.offset) ? w.offset.toString(16) : String(w.offset)} (${w.bytes.length} B) is outside ROM bounds (0x${nextRom.length.toString(16)})`
          );
        }
      }
      for (const w of writes) {
        for (let i = 0; i < w.bytes.length; i++) {
          nextRom[w.offset + i] = w.bytes[i] & 0xff;
        }
      }
      const hashes = computeHashesLocal(nextRom);
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const refreshedSnap = selectedMap
        ? await extractStatusAndRawForMap(selectedMap, nextRom, state.maps, false)
        : undefined;
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const patches = diffByteSlices(state.romData, nextRom);
      const dirtyRanges = patchesToDirtyRanges(patches);
      const prevRev = rt.browserRevision;
      rt.browserRevision += 1;
      rt.extractSeq += 1;
      rt.checksumSeq += 1;
      invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, rt.browserRevision);
      const slot = getActiveBrowserSlot(targetDocId);
      if (slot) {
        pushBrowserUndo(slot, label ?? 'Hex Edit', patches);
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
        ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
          ? {
              activeMatrix: refreshedSnap.activeMatrix,
              engineeringMatrix: refreshedSnap.engineeringMatrix,
              rawMatrix: refreshedSnap.rawMatrix,
              matrixFailedCells: refreshedSnap.matrixFailedCells,
              matrixConversionError: refreshedSnap.matrixConversionError,
            }
          : {
              activeMatrix: s.activeMatrix,
            }),
      }));
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  revertMapToOriginal: async (mapDef, selection) => {
    assertWritableMap(mapDef);
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      assertWritableMap(mapDef);
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      const desktop = isDesktopApp();
      const cells: Array<[number, number]> | null = selection
        ? (() => {
            if (
              !Number.isInteger(selection.minR) ||
              !Number.isInteger(selection.maxR) ||
              !Number.isInteger(selection.minC) ||
              !Number.isInteger(selection.maxC) ||
              selection.minR < 0 ||
              selection.minC < 0 ||
              selection.maxR >= mapDef.rows ||
              selection.maxC >= mapDef.cols ||
              selection.minR > selection.maxR ||
              selection.minC > selection.maxC
            ) {
              throw new Error(
                `Revert selection [${selection.minR}..${selection.maxR}, ${selection.minC}..${selection.maxC}] is outside ${mapDef.rows}x${mapDef.cols} map bounds`
              );
            }
            const selCells =
              BigInt(selection.maxR - selection.minR + 1) *
              BigInt(selection.maxC - selection.minC + 1);
            if (selCells > BigInt(MAX_REVERT_CELLS)) {
              throw new Error(
                `Revert cell count ${selCells} exceeds maximum supported limit of ${MAX_REVERT_CELLS} cells`
              );
            }
            const list: Array<[number, number]> = [];
            for (let r = selection.minR; r <= selection.maxR; r++) {
              for (let c = selection.minC; c <= selection.maxC; c++) {
                list.push([r, c]);
              }
            }
            return list;
          })()
        : null;
      const label = selection ? `Revert Selection (${mapDef.name})` : `Revert Map (${mapDef.name})`;
      const coupledTargets = collectSyncTargets(
        state.coupledLinks,
        state.xdfSyncGroups,
        state.maps,
        mapDef
      );

      if (desktop) {
        const isStaleDoc = () => rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId;
        const masterBefore =
          coupledTargets.length > 0
            ? await bridgeExtractMapMatrix(mapDef, null).catch(() => null)
            : null;
        if (isStaleDoc()) return false;
        let outcome = await bridgeRevertMapCellsToOriginal(mapDef, cells, label, targetDocId);
        if (!outcome || isStaleDoc()) {
          return false;
        }
        if (outcome.changed_bytes === 0) return false;
        if (coupledTargets.length > 0 && masterBefore) {
          const propagated = await propagateDesktopCoupledSlaves(
            mapDef,
            masterBefore,
            coupledTargets,
            label,
            outcome,
            targetDocId,
            isStaleDoc
          );
          if (!propagated) return false;
          outcome = propagated;
        }
        const refreshResult =
          get().selectedMapId === mapDef.id
            ? await extractMatrixWithStockForMap(mapDef, null, null, get().maps, true)
            : null;
        const refreshedSnap = refreshResult?.snapshot;
        const stockMatrix = refreshResult?.stock;
        if (isStaleDoc()) return false;
        const dirtyRanges = outcome.dirty_ranges ?? [];
        const prevRev = get().romRevision;
        const nextRev = outcome.rom_revision ?? prevRev + 1;
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, nextRev);
        const resolvedBase =
          refreshedSnap && stockMatrix && stockMatrix.length > 0
            ? stockMatrix
            : refreshedSnap?.activeMatrix.map((r) => [...r]);
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          romDocuments: syncActiveRomDocumentSummary(s.romDocuments, s.activeDocId, outcome.hashes, outcome.undo),
          checksumStatus: null,
          checksumNotice: null,
          romRevision: nextRev,
          lastDirtyRanges: dirtyRanges,
          workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
          ...(refreshedSnap && s.selectedMapId === mapDef.id
            ? {
                activeMatrix: refreshedSnap.activeMatrix,
                engineeringMatrix: refreshedSnap.engineeringMatrix,
                baseMatrix: resolvedBase ?? null,
                rawMatrix: refreshedSnap.rawMatrix,
                matrixFailedCells: refreshedSnap.matrixFailedCells,
                matrixConversionError: refreshedSnap.matrixConversionError,
              }
            : {}),
        }));
        if (outcome.axes_changed !== false) {
          void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        }
        return true;
      }

      if (!state.romData || !state.originalRomData) return false;
      const revertedMaster = revertMapCellsBytes(state.romData, state.originalRomData, mapDef, cells);
      const nextRom = propagateMasterMatrixDiffToSlavesRom(
        state.romData,
        revertedMaster,
        mapDef,
        coupledTargets.map(({ link, target }) => ({ mapDef: target, mode: link.mode })),
        state.maps
      );
      const patches = diffByteSlices(state.romData, nextRom);
      if (patches.length === 0) return false;

      const refreshedSnap =
        state.selectedMapId === mapDef.id
          ? await extractStatusAndRawForMap(mapDef, nextRom, state.maps, false)
          : undefined;
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const stockStatus =
        state.selectedMapId === mapDef.id
          ? extractMatrixWithStatusFromRom(state.originalRomData, mapDef, state.maps)
          : undefined;
      const hashes = computeHashesLocal(nextRom);
      const dirtyRanges = patchesToDirtyRanges(patches);
      const prevRev = rt.browserRevision;
      rt.browserRevision += 1;
      rt.extractSeq += 1;
      rt.checksumSeq += 1;
      invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, rt.browserRevision);
      const slot = getActiveBrowserSlot(targetDocId);
      if (slot) {
        pushBrowserUndo(slot, label, patches);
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
              baseMatrix:
                stockStatus && stockStatus.matrix.length > 0
                  ? stockStatus.matrix
                  : refreshedSnap.activeMatrix.map((r) => [...r]),
              rawMatrix: refreshedSnap.rawMatrix,
              matrixFailedCells: refreshedSnap.matrixFailedCells,
              matrixConversionError: refreshedSnap.matrixConversionError,
            }
          : {}),
      }));
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  undoEdit: async () => {
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgeUndoRomEdit(targetDocId);
        if (!outcome?.applied || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const refreshedSnap = selectedMap
          ? await extractStatusAndRawForMap(selectedMap, null, get().maps, true)
          : undefined;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        const dirtyRanges = outcome.dirty_ranges ?? [];
        const prevRev = get().romRevision;
        const nextRev = outcome.rom_revision ?? prevRev + 1;
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, nextRev);
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          romDocuments: syncActiveRomDocumentSummary(s.romDocuments, s.activeDocId, outcome.hashes, outcome.undo),
          checksumStatus: null,
          checksumNotice: null,
          romRevision: nextRev,
          lastDirtyRanges: dirtyRanges,
          workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
          ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
            ? {
                activeMatrix: refreshedSnap.activeMatrix,
                engineeringMatrix: refreshedSnap.engineeringMatrix,
                rawMatrix: refreshedSnap.rawMatrix,
                matrixFailedCells: refreshedSnap.matrixFailedCells,
                matrixConversionError: refreshedSnap.matrixConversionError,
              }
            : {}),
        }));
        if (outcome.axes_changed !== false) {
          void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        }
        return true;
      }

      const slot = getActiveBrowserSlot(targetDocId);
      if (!slot || slot.undoStack.length === 0) return false;
      const tx = slot.undoStack[slot.undoStack.length - 1];
      const nextRom = new Uint8Array(slot.romData);
      for (let i = tx.patches.length - 1; i >= 0; i--) {
        const p = tx.patches[i];
        nextRom.set(p.oldBytes, p.offset);
      }
      const nextHashes = computeHashesLocal(nextRom);
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const refreshedSnap = selectedMap
        ? await extractStatusAndRawForMap(selectedMap, nextRom, state.maps, false)
        : undefined;
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      slot.undoStack.pop();
      slot.redoStack.push(tx);
      slot.romData = nextRom;
      slot.hashes = nextHashes;
      slot.checksumStatus = null;
      slot.checksumNotice = null;
      const dirtyRanges = patchesToDirtyRanges(
        tx.patches.map((p) => ({ offset: p.offset, newBytes: p.oldBytes }))
      );
      const prevRev = rt.browserRevision;
      rt.browserRevision += 1;
      rt.extractSeq += 1;
      invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, rt.browserRevision);
      rt.checksumSeq += 1;
      set((s) => ({
        romData: nextRom,
        hashes: slot.hashes,
        checksumStatus: null,
        checksumNotice: null,
        romRevision: rt.browserRevision,
        lastDirtyRanges: dirtyRanges,
        workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
        undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
        romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
        ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
          ? {
              activeMatrix: refreshedSnap.activeMatrix,
              engineeringMatrix: refreshedSnap.engineeringMatrix,
              rawMatrix: refreshedSnap.rawMatrix,
              matrixFailedCells: refreshedSnap.matrixFailedCells,
              matrixConversionError: refreshedSnap.matrixConversionError,
            }
          : {
              activeMatrix: s.activeMatrix,
              engineeringMatrix: s.engineeringMatrix,
              rawMatrix: s.rawMatrix,
              matrixFailedCells: s.matrixFailedCells,
            }),
      }));
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  redoEdit: async () => {
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgeRedoRomEdit(targetDocId);
        if (!outcome?.applied || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const refreshedSnap = selectedMap
          ? await extractStatusAndRawForMap(selectedMap, null, get().maps, true)
          : undefined;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        const dirtyRanges = outcome.dirty_ranges ?? [];
        const prevRev = get().romRevision;
        const nextRev = outcome.rom_revision ?? prevRev + 1;
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, nextRev);
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          romDocuments: syncActiveRomDocumentSummary(s.romDocuments, s.activeDocId, outcome.hashes, outcome.undo),
          checksumStatus: null,
          checksumNotice: null,
          romRevision: nextRev,
          lastDirtyRanges: dirtyRanges,
          workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
          ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
            ? {
                activeMatrix: refreshedSnap.activeMatrix,
                engineeringMatrix: refreshedSnap.engineeringMatrix,
                rawMatrix: refreshedSnap.rawMatrix,
                matrixFailedCells: refreshedSnap.matrixFailedCells,
                matrixConversionError: refreshedSnap.matrixConversionError,
              }
            : {}),
        }));
        if (outcome.axes_changed !== false) {
          void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        }
        return true;
      }

      const slot = getActiveBrowserSlot(targetDocId);
      if (!slot || slot.redoStack.length === 0) return false;
      const tx = slot.redoStack[slot.redoStack.length - 1];
      const nextRom = new Uint8Array(slot.romData);
      for (const p of tx.patches) {
        nextRom.set(p.newBytes, p.offset);
      }
      const nextHashes = computeHashesLocal(nextRom);
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const refreshedSnap = selectedMap
        ? await extractStatusAndRawForMap(selectedMap, nextRom, state.maps, false)
        : undefined;
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      slot.redoStack.pop();
      slot.undoStack.push(tx);
      slot.romData = nextRom;
      slot.hashes = nextHashes;
      slot.checksumStatus = null;
      slot.checksumNotice = null;
      const dirtyRanges = patchesToDirtyRanges(tx.patches);
      const prevRev = rt.browserRevision;
      rt.browserRevision += 1;
      rt.extractSeq += 1;
      invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, rt.browserRevision);
      rt.checksumSeq += 1;
      set((s) => ({
        romData: nextRom,
        hashes: slot.hashes,
        checksumStatus: null,
        checksumNotice: null,
        romRevision: rt.browserRevision,
        lastDirtyRanges: dirtyRanges,
        workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
        undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
        romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
        ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
          ? {
              activeMatrix: refreshedSnap.activeMatrix,
              engineeringMatrix: refreshedSnap.engineeringMatrix,
              rawMatrix: refreshedSnap.rawMatrix,
              matrixFailedCells: refreshedSnap.matrixFailedCells,
              matrixConversionError: refreshedSnap.matrixConversionError,
            }
          : {
              activeMatrix: s.activeMatrix,
              engineeringMatrix: s.engineeringMatrix,
              rawMatrix: s.rawMatrix,
              matrixFailedCells: s.matrixFailedCells,
            }),
      }));
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  applyWorkspaceXdfPatch: async (patch, revert) => {
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      if (!state.romLoaded && !state.romData) return false;

      if (isDesktopApp() && !state.romData) {
        const res = await bridgeApplyXdfPatchWorkspace(patch, revert, targetDocId);
        if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        invalidateMatrixCacheForRanges(null, targetDocId);
        const undoStatus = await bridgeGetUndoStatus();
        const summary = await bridgeGetRomSessionSummary();
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const refreshedSnap = selectedMap
          ? await extractStatusAndRawForMap(selectedMap, null, get().maps, true)
          : undefined;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          undoStatus,
          hashes: summary?.hashes ?? s.hashes,
          romDocuments: summary?.documents ?? s.romDocuments,
          romRevision: summary?.rom_revision ?? s.romRevision + 1,
          lastDirtyRanges: [],
          workspaceRevision: nextMonotonicWorkspaceRevision(
            s.workspaceRevision,
            summary?.workspace_revision
          ),
          checksumStatus: null,
          checksumNotice: null,
          ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
            ? {
                activeMatrix: refreshedSnap.activeMatrix,
                engineeringMatrix: refreshedSnap.engineeringMatrix,
                rawMatrix: refreshedSnap.rawMatrix,
                matrixFailedCells: refreshedSnap.matrixFailedCells,
                matrixConversionError: refreshedSnap.matrixConversionError,
              }
            : {}),
        }));
        void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        return true;
      }

      const prevRom = state.romData;
      if (!prevRom) return false;
      const res = await bridgeApplyXdfPatch(prevRom, patch, revert);
      if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
        return false;
      }
      const nextRom = new Uint8Array(res.rom);
      const hashes = computeHashesLocal(nextRom);
      const slot = getActiveBrowserSlot(targetDocId);
      const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
      const refreshedSnap = selectedMap
        ? await extractStatusAndRawForMap(selectedMap, nextRom, get().maps, false)
        : undefined;
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const patches = diffByteSlices(prevRom, nextRom);
      const dirtyRanges = patchesToDirtyRanges(patches);
      const prevRev = rt.browserRevision;
      rt.browserRevision += 1;
      rt.extractSeq += 1;
      rt.checksumSeq += 1;
      invalidateMatrixCacheForRanges(dirtyRanges, targetDocId, prevRev, rt.browserRevision);
      if (slot) {
        pushBrowserUndo(
          slot,
          `${revert ? 'Revert' : 'Apply'} patch ${patch.name}`,
          patches
        );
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
        undoStatus: slot ? toBrowserUndoStatus(slot, rt.browserRevision) : s.undoStatus,
        romDocuments: isDesktopApp()
          ? s.romDocuments
          : toBrowserSummaries(targetDocId, rt.browserRevision),
        romRevision: rt.browserRevision,
        lastDirtyRanges: dirtyRanges,
        workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
        ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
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
      return true;
    });
  },

  };
}
