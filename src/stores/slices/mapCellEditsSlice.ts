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
  extractMatrixFromRom,
  extractRawMatrixFromRom,
  revertMapCellsBytes,
  writeAxisAndResampleToRom,
  writeCellsToRom,
  writeRawCellsToRom,
} from '../../lib/matrixRom.ts';
import {
  assertWritableMap,
  buildMatrixCacheKey,
  clearMatrixCache,
  collectSyncTargets,
  computeMatrixCellDiffs,
  diffByteSlices,
  enqueueWrite,
  getActiveBrowserSlot,
  getCachedMatrix,
  pushBrowserUndo,
  putCachedMatrix,
  rt,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type HydrateAndSyncFn,
  type MapStoreState,
  type StoreGet,
  type StoreSet,
} from '../mapStoreState.ts';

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
      outcome = (await bridgePatchMapCells(target, slaveEdits, label)) ?? outcome;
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
    const cacheKey = buildMatrixCacheKey(myDocId, rev, mapDef);
    const cached = getCachedMatrix(cacheKey);
    if (cached) {
      if (
        state.selectedMapId !== mapDef.id ||
        state.activeMatrix !== cached.active ||
        state.baseMatrix !== cached.base ||
        state.rawMatrix !== cached.raw ||
        state.matrixConversionError !== cached.conversionError
      ) {
        set({
          activeMatrix: cached.active,
          baseMatrix: cached.base,
          rawMatrix: cached.raw,
          matrixConversionError: cached.conversionError,
        });
      }
      return cached.active;
    }

    const seq = ++rt.extractSeq;
    const myDocSeq = rt.docOpSeq;
    const desktop = isDesktopApp();

    if (desktop) {
      const [{ matrix, conversionError }, stock, raw] = await Promise.all([
        bridgeExtractMapMatrixWithStatus(mapDef, null),
        bridgeExtractOriginalMapMatrix(mapDef, null),
        bridgeExtractMapRawMatrix(mapDef, null),
      ]);
      const resolvedMatrix = matrix.length > 0 ? matrix : raw;
      if (seq !== rt.extractSeq || myDocSeq !== rt.docOpSeq || get().activeDocId !== myDocId) {
        return resolvedMatrix;
      }
      const base = stock ?? resolvedMatrix.map((row) => [...row]);
      putCachedMatrix(cacheKey, resolvedMatrix, base, raw, conversionError);
      set({
        activeMatrix: resolvedMatrix,
        baseMatrix: base,
        rawMatrix: raw,
        matrixConversionError: conversionError,
      });
      return resolvedMatrix;
    }

    const { matrix, conversionError } = await bridgeExtractMapMatrixWithStatus(
      mapDef,
      state.romData
    );
    const stock = state.originalRomData
      ? await bridgeExtractOriginalMapMatrix(mapDef, state.originalRomData)
      : null;
    const raw = await bridgeExtractMapRawMatrix(mapDef, state.romData);
    const resolvedMatrix = matrix.length > 0 ? matrix : raw;
    if (seq !== rt.extractSeq || myDocSeq !== rt.docOpSeq || get().activeDocId !== myDocId) {
      return resolvedMatrix;
    }
    const base = stock ?? resolvedMatrix.map((row) => [...row]);
    putCachedMatrix(cacheKey, resolvedMatrix, base, raw, conversionError);
    set({
      activeMatrix: resolvedMatrix,
      baseMatrix: base,
      rawMatrix: raw,
      matrixConversionError: conversionError,
    });
    return resolvedMatrix;
  },

  patchActiveMapCells: async (mapDef, edits, label) => {
    assertWritableMap(mapDef);
    if (edits.length === 0) return;
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    const current = get();
    const prevActive =
      current.activeMatrix && current.selectedMapId === mapDef.id
        ? current.activeMatrix.map((r) => [...r])
        : undefined;
    if (current.activeMatrix && current.selectedMapId === mapDef.id) {
      const patched = current.activeMatrix.map((r) => [...r]);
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
                  label
                )
              : await bridgePatchMapCells(mapDef, edits, label);
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          const [refreshed, nextRaw] =
            get().selectedMapId === mapDef.id
              ? await Promise.all([
                  bridgeExtractMapMatrix(mapDef, null),
                  bridgeExtractMapRawMatrix(mapDef, null),
                ])
              : [undefined, undefined];
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          if (outcome) {
            set((s) => ({
              hashes: outcome.hashes,
              undoStatus: outcome.undo,
              checksumStatus: null,
              romRevision: s.romRevision + 1,
              workspaceRevision: s.workspaceRevision + 1,
              ...(refreshed !== undefined && s.selectedMapId === mapDef.id
                ? { activeMatrix: refreshed, rawMatrix: nextRaw ?? null }
                : {}),
            }));
          }
          void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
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
                }))
              )
            : writeCellsToRom(state.romData, mapDef, edits, state.maps);
        const hashes = computeHashesLocal(nextRom);
        const nextActive = extractMatrixFromRom(nextRom, mapDef, state.maps);
        const nextRaw = extractRawMatrixFromRom(nextRom, mapDef);
        rt.browserRevision += 1;
        const slot = getActiveBrowserSlot(targetDocId);
        if (slot) {
          const defaultLabel =
            coupledTargets.length > 0
              ? `Coupled Edit ${mapDef.name} + ${coupledTargets.length} slave(s)`
              : `Edit ${mapDef.name}`;
          pushBrowserUndo(slot, label ?? defaultLabel, diffByteSlices(state.romData, nextRom));
          slot.romData = nextRom;
          slot.hashes = hashes;
        }
        set((s) => ({
          romData: nextRom,
          hashes,
          checksumStatus: null,
          romRevision: rt.browserRevision,
          workspaceRevision: rt.browserRevision,
          undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
          romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
          ...(s.selectedMapId === mapDef.id
            ? { activeMatrix: nextActive, rawMatrix: nextRaw }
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
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    const current = get();
    const prevRaw =
      current.rawMatrix && current.selectedMapId === mapDef.id
        ? current.rawMatrix.map((r) => [...r])
        : undefined;
    if (current.rawMatrix && current.selectedMapId === mapDef.id) {
      const patchedRaw = current.rawMatrix.map((r) => [...r]);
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

        if (isDesktopApp()) {
          const isStaleDoc = () => rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId;
          const masterBefore =
            coupledTargets.length > 0 ? await bridgeExtractMapMatrix(mapDef, null) : null;
          if (isStaleDoc()) return;
          let outcome = await bridgePatchMapRawCells(mapDef, edits, label);
          if (isStaleDoc()) return;
          if (outcome && coupledTargets.length > 0 && masterBefore) {
            const propagated = await propagateDesktopCoupledSlaves(
              mapDef,
              masterBefore,
              coupledTargets,
              label,
              outcome,
              isStaleDoc
            );
            if (!propagated) return;
            outcome = propagated;
          }
          const [refreshed, nextRaw] =
            get().selectedMapId === mapDef.id
              ? await Promise.all([
                  bridgeExtractMapMatrix(mapDef, null),
                  bridgeExtractMapRawMatrix(mapDef, null),
                ])
              : [undefined, undefined];
          if (isStaleDoc()) return;
          if (outcome) {
            set((s) => ({
              hashes: outcome.hashes,
              undoStatus: outcome.undo,
              checksumStatus: null,
              romRevision: s.romRevision + 1,
              workspaceRevision: s.workspaceRevision + 1,
              ...(refreshed !== undefined && s.selectedMapId === mapDef.id
                ? { activeMatrix: refreshed, rawMatrix: nextRaw ?? null }
                : {}),
            }));
          }
          void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
          return;
        }

        if (!state.romData) return;
        const masterUpdated = writeRawCellsToRom(state.romData, mapDef, edits);
        const nextRom = propagateMasterMatrixDiffToSlavesRom(
          state.romData,
          masterUpdated,
          mapDef,
          coupledTargets.map(({ link, target }) => ({ mapDef: target, mode: link.mode }))
        );
        const hashes = computeHashesLocal(nextRom);
        const nextActive = extractMatrixFromRom(nextRom, mapDef, state.maps);
        const nextRaw = extractRawMatrixFromRom(nextRom, mapDef);
        rt.browserRevision += 1;
        const slot = getActiveBrowserSlot(targetDocId);
        if (slot) {
          pushBrowserUndo(
            slot,
            label ?? `Raw edit ${mapDef.name}`,
            diffByteSlices(state.romData, nextRom)
          );
          slot.romData = nextRom;
          slot.hashes = hashes;
        }
        set((s) => ({
          romData: nextRom,
          hashes,
          checksumStatus: null,
          romRevision: rt.browserRevision,
          workspaceRevision: rt.browserRevision,
          undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
          romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
          ...(s.selectedMapId === mapDef.id
            ? { activeMatrix: nextActive, rawMatrix: nextRaw }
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
    clearMatrixCache();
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
          label
        );
        if (!outcome || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const [refreshed, nextRaw] =
          get().selectedMapId === mapDef.id
            ? await Promise.all([
                bridgeExtractMapMatrix(mapDef, null),
                bridgeExtractMapRawMatrix(mapDef, null),
              ])
            : [undefined, undefined];
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
          ...(refreshed !== undefined && s.selectedMapId === mapDef.id
            ? { activeMatrix: refreshed, rawMatrix: nextRaw ?? null }
            : {}),
        }));
        await hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        return true;
      }

      if (!state.romData) return false;
      const nextRom = writeAxisAndResampleToRom(
        state.romData,
        mapDef,
        axisKind,
        newBreakpoints,
        resampleZ
      );
      const patches = diffByteSlices(state.romData, nextRom);
      const hashes = computeHashesLocal(nextRom);
      const nextActive = extractMatrixFromRom(nextRom, mapDef, state.maps);
      const nextRaw = extractRawMatrixFromRom(nextRom, mapDef);
      rt.browserRevision += 1;
      const slot = getActiveBrowserSlot(targetDocId);
      if (slot && patches.length > 0) {
        const txLabel =
          label ??
          (resampleZ
            ? `Rescale ${mapDef.name} ${axisKind.toUpperCase()} Axis + Resample Z`
            : `Edit ${mapDef.name} ${axisKind.toUpperCase()} Axis`);
        pushBrowserUndo(slot, txLabel, patches);
        slot.romData = nextRom;
        slot.hashes = hashes;
      }
      set((s) => ({
        romData: nextRom,
        hashes,
        checksumStatus: null,
        romRevision: rt.browserRevision,
        undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
        ...(s.selectedMapId === mapDef.id
          ? { activeMatrix: nextActive, rawMatrix: nextRaw }
          : {}),
      }));
      await hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  patchRomBytes: async (writes, label) => {
    if (writes.length === 0) return false;
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgePatchRomBytes(writes, label);
        if (!outcome || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const nextMatrix = selectedMap
          ? await bridgeExtractMapMatrix(selectedMap, null)
          : get().activeMatrix;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
          activeMatrix: nextMatrix,
        }));
        return true;
      }

      if (!state.romData) return false;
      const nextRom = new Uint8Array(state.romData);
      for (const w of writes) {
        if (w.offset < 0 || w.offset + w.bytes.length > nextRom.length) {
          return false;
        }
      }
      for (const w of writes) {
        for (let i = 0; i < w.bytes.length; i++) {
          nextRom[w.offset + i] = w.bytes[i] & 0xff;
        }
      }
      const hashes = computeHashesLocal(nextRom);
      rt.browserRevision += 1;
      const slot = getActiveBrowserSlot(targetDocId);
      if (slot) {
        pushBrowserUndo(slot, label ?? 'Hex Edit', diffByteSlices(state.romData, nextRom));
        slot.romData = nextRom;
        slot.hashes = hashes;
      }
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const nextMatrix = selectedMap
        ? extractMatrixFromRom(nextRom, selectedMap, state.maps)
        : state.activeMatrix;
      set({
        romData: nextRom,
        hashes,
        checksumStatus: null,
        romRevision: rt.browserRevision,
        undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
        activeMatrix: nextMatrix,
      });
      return true;
    });
  },

  revertMapToOriginal: async (mapDef, selection) => {
    assertWritableMap(mapDef);
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      assertWritableMap(mapDef);
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      const desktop = isDesktopApp();
      const cells: Array<[number, number]> | null = selection
        ? (() => {
            const list: Array<[number, number]> = [];
            const minR = Math.max(0, selection.minR);
            const maxR = Math.min(mapDef.rows - 1, selection.maxR);
            const minC = Math.max(0, selection.minC);
            const maxC = Math.min(mapDef.cols - 1, selection.maxC);
            for (let r = minR; r <= maxR; r++) {
              for (let c = minC; c <= maxC; c++) {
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
          coupledTargets.length > 0 ? await bridgeExtractMapMatrix(mapDef, null) : null;
        if (isStaleDoc()) return false;
        let outcome = await bridgeRevertMapCellsToOriginal(mapDef, cells, label);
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
            isStaleDoc
          );
          if (!propagated) return false;
          outcome = propagated;
        }
        const [refreshed, stockMatrix, nextRaw] = await Promise.all([
          bridgeExtractMapMatrix(mapDef, null),
          bridgeExtractOriginalMapMatrix(mapDef, null),
          bridgeExtractMapRawMatrix(mapDef, null),
        ]);
        if (isStaleDoc()) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
          workspaceRevision: s.workspaceRevision + 1,
          ...(s.selectedMapId === mapDef.id
            ? { activeMatrix: refreshed, baseMatrix: stockMatrix, rawMatrix: nextRaw }
            : {}),
        }));
        void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        return true;
      }

      if (!state.romData || !state.originalRomData) return false;
      const revertedMaster = revertMapCellsBytes(state.romData, state.originalRomData, mapDef, cells);
      const nextRom = propagateMasterMatrixDiffToSlavesRom(
        state.romData,
        revertedMaster,
        mapDef,
        coupledTargets.map(({ link, target }) => ({ mapDef: target, mode: link.mode }))
      );
      const patches = diffByteSlices(state.romData, nextRom);
      if (patches.length === 0) return false;

      const nextActive = extractMatrixFromRom(nextRom, mapDef, state.maps);
      const stockMatrix = extractMatrixFromRom(state.originalRomData, mapDef, state.maps);
      const nextRaw = extractRawMatrixFromRom(nextRom, mapDef);
      const hashes = computeHashesLocal(nextRom);
      rt.browserRevision += 1;
      const slot = getActiveBrowserSlot(targetDocId);
      if (slot) {
        pushBrowserUndo(slot, label, patches);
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
        ...(state.selectedMapId === mapDef.id
          ? { activeMatrix: nextActive, baseMatrix: stockMatrix, rawMatrix: nextRaw }
          : {}),
      });
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  undoEdit: async () => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgeUndoRomEdit();
        if (!outcome?.applied || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const [nextMatrix, nextRaw] = selectedMap
          ? await Promise.all([
              bridgeExtractMapMatrix(selectedMap, null),
              bridgeExtractMapRawMatrix(selectedMap, null),
            ])
          : [get().activeMatrix, get().rawMatrix];
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
          workspaceRevision: s.workspaceRevision + 1,
          activeMatrix: nextMatrix,
          rawMatrix: nextRaw,
        }));
        void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        return true;
      }

      const slot = getActiveBrowserSlot(targetDocId);
      if (!slot || slot.undoStack.length === 0) return false;
      const tx = slot.undoStack.pop()!;
      const nextRom = new Uint8Array(slot.romData);
      for (let i = tx.patches.length - 1; i >= 0; i--) {
        const p = tx.patches[i];
        nextRom.set(p.oldBytes, p.offset);
      }
      slot.redoStack.push(tx);
      slot.romData = nextRom;
      slot.hashes = computeHashesLocal(nextRom);
      rt.browserRevision += 1;
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const nextMatrix = selectedMap
        ? extractMatrixFromRom(nextRom, selectedMap, state.maps)
        : state.activeMatrix;
      const nextRaw = selectedMap
        ? extractRawMatrixFromRom(nextRom, selectedMap)
        : state.rawMatrix;
      set({
        romData: nextRom,
        hashes: slot.hashes,
        checksumStatus: null,
        romRevision: rt.browserRevision,
        workspaceRevision: rt.browserRevision,
        undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
        romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
        activeMatrix: nextMatrix,
        rawMatrix: nextRaw,
      });
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  redoEdit: async () => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgeRedoRomEdit();
        if (!outcome?.applied || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const [nextMatrix, nextRaw] = selectedMap
          ? await Promise.all([
              bridgeExtractMapMatrix(selectedMap, null),
              bridgeExtractMapRawMatrix(selectedMap, null),
            ])
          : [get().activeMatrix, get().rawMatrix];
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
          workspaceRevision: s.workspaceRevision + 1,
          activeMatrix: nextMatrix,
          rawMatrix: nextRaw,
        }));
        void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        return true;
      }

      const slot = getActiveBrowserSlot(targetDocId);
      if (!slot || slot.redoStack.length === 0) return false;
      const tx = slot.redoStack.pop()!;
      const nextRom = new Uint8Array(slot.romData);
      for (const p of tx.patches) {
        nextRom.set(p.newBytes, p.offset);
      }
      slot.undoStack.push(tx);
      slot.romData = nextRom;
      slot.hashes = computeHashesLocal(nextRom);
      rt.browserRevision += 1;
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const nextMatrix = selectedMap
        ? extractMatrixFromRom(nextRom, selectedMap, state.maps)
        : state.activeMatrix;
      const nextRaw = selectedMap
        ? extractRawMatrixFromRom(nextRom, selectedMap)
        : state.rawMatrix;
      set({
        romData: nextRom,
        hashes: slot.hashes,
        checksumStatus: null,
        romRevision: rt.browserRevision,
        workspaceRevision: rt.browserRevision,
        undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
        romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
        activeMatrix: nextMatrix,
        rawMatrix: nextRaw,
      });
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
        const res = await bridgeApplyXdfPatchWorkspace(patch, revert);
        if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        clearMatrixCache();
        const undoStatus = await bridgeGetUndoStatus();
        const summary = await bridgeGetRomSessionSummary();
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          undoStatus,
          hashes: summary?.hashes ?? s.hashes,
          romDocuments: summary?.documents ?? s.romDocuments,
          romRevision: s.romRevision + 1,
          checksumStatus: null,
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
      rt.browserRevision += 1;
      clearMatrixCache();
      if (slot) {
        pushBrowserUndo(
          slot,
          `${revert ? 'Revert' : 'Apply'} patch ${patch.name}`,
          diffByteSlices(prevRom, nextRom)
        );
        slot.romData = nextRom;
        slot.hashes = hashes;
      }
      set((s) => ({
        romData: nextRom,
        hashes,
        checksumStatus: null,
        undoStatus: slot ? toBrowserUndoStatus(slot, rt.browserRevision) : s.undoStatus,
        romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
        romRevision: rt.browserRevision || s.romRevision + 1,
      }));
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  };
}
