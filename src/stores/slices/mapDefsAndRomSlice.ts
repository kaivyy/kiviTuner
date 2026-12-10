import { classifyMapSource } from '../../components/editor/mapTreeModel.ts';
import { DEFAULT_MAP_EXPLORER_FILTER_STATE } from '../../components/editor/mapExplorerFilterModel.ts';
import { useWorkspaceTabsStore } from '../useWorkspaceTabsStore.ts';
import {
  isDesktopApp,
  bridgeLoadBinData,
  bridgeLoadXdfWorkspace,
  bridgeUnloadWorkspaceDefinitions,
  bridgeResolveMapConflict,
  bridgeSaveBinData,
  bridgeGetRomBaseAddress,
} from '../../lib/tauriBridge.ts';
import { bridgeBulkEditMaps, checkLocalSignatureMatch } from '../../lib/workbenchBridge.ts';
import {
  bridgeLoadBinRaw,
  bridgeGetRomSessionSummary,
  computeHashesLocal,
  emptyUndoStatus,
} from '../../lib/bridge/windowBridge.ts';
import {
  EMPTY_ROM_FIELDS,
  EMPTY_XDF_EXTENDED_META,
  buildMatrixCacheKey,
  clearMatrixCache,
  desktopDocMeta,
  enqueueMapReconcile,
  enqueueMapSync,
  extractExtendedXdfMeta,
  extractXdfPayloadFields,
  flushWriteQueue,
  getActiveBrowserSlot,
  getCachedMatrix,
  mergePreservingNonDefinitionMaps,
  nextMonotonicWorkspaceRevision,
  recordRecentRom,
  rt,
  saveDesktopDocMeta,
  syncBrowserDocSlot,
  syncBrowserSlotChecksumFields,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type CommitChecksumOutcome,
  type HydrateAndSyncFn,
  type MapStoreState,
  type StoreGet,
  type StoreSet,
} from '../mapStoreState.ts';
import { reconcileWorkspaceMapsLocal } from '../../lib/workspaceReconcileLocal.ts';
import { createChecksumActions } from './mapChecksumActionsSlice.ts';

const commitChecksumOutcome: CommitChecksumOutcome = (
  set,
  get,
  targetDocId,
  meta,
  extra
) => {
  syncBrowserSlotChecksumFields(getActiveBrowserSlot(targetDocId), meta);
  set((state) => ({
    ...meta,
    ...(extra ? extra(state) : {}),
  }));
  if (isDesktopApp()) {
    saveDesktopDocMeta(get());
  }
};

export function createDefsAndRomSlice(
  set: StoreSet,
  get: StoreGet,
  hydrateAndSyncMaps: HydrateAndSyncFn
): Partial<MapStoreState> {
  return {
  setMaps: (maps, syncBackend = true) => {
    clearMatrixCache();
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.verifySeq += 1;
    const activeSlot = getActiveBrowserSlot(get().activeDocId);
    if (activeSlot) {
      activeSlot.maps = maps;
      activeSlot.verificationVerdict = null;
    }
    set((s) => ({
      maps,
      verificationVerdict: null,
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      if (syncBackend) enqueueMapSync(myDocSeq, myDefSeq, maps);
    }
    if (get().romLoaded || get().romData) {
      void get().verifyWorkspaceDefinitions();
    }
  },

  setXdfMetadata: (patches, checksums, functions, extMeta) => {
    const activeSlot = getActiveBrowserSlot(get().activeDocId);
    const meta = extMeta
      ? {
          ...(extMeta.xdfHeaderMeta !== undefined ? { xdfHeaderMeta: extMeta.xdfHeaderMeta } : {}),
          ...(extMeta.xdfLookupTables !== undefined
            ? { xdfLookupTables: extMeta.xdfLookupTables }
            : {}),
          ...(extMeta.xdfSyncGroups !== undefined ? { xdfSyncGroups: extMeta.xdfSyncGroups } : {}),
          ...(extMeta.xdfIncludes !== undefined ? { xdfIncludes: extMeta.xdfIncludes } : {}),
          ...(extMeta.xdfMerges !== undefined ? { xdfMerges: extMeta.xdfMerges } : {}),
          ...(extMeta.xdfSignatureMatch !== undefined
            ? { xdfSignatureMatch: extMeta.xdfSignatureMatch }
            : {}),
        }
      : {};
    if (activeSlot) {
      activeSlot.xdfPatches = patches;
      activeSlot.xdfChecksums = checksums;
      if (functions) activeSlot.xdfFunctions = functions;
      Object.assign(activeSlot, meta);
    }
    set((s) => ({
      xdfPatches: patches,
      xdfChecksums: checksums,
      xdfFunctions: functions ?? s.xdfFunctions,
      ...meta,
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
    }
  },

  setMapFilter: (query) => set({ mapFilter: query }),

  setSourceFilter: (sourceFilter) => set({ sourceFilter }),

  setParamTypeFilter: (paramTypeFilter) => set({ paramTypeFilter }),

  setStatusFilter: (statusFilter) => set({ statusFilter }),

  setModifiedOnly: (modifiedOnly) => set({ modifiedOnly }),

  setExplorerMode: (explorerMode) => set({ explorerMode }),

  resetMapFilters: () =>
    set((s) => ({
      mapFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.query,
      sourceFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.source,
      paramTypeFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.paramType,
      statusFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.statusFilter,
      modifiedOnly: DEFAULT_MAP_EXPLORER_FILTER_STATE.modifiedOnly,
      visFilterMode: DEFAULT_MAP_EXPLORER_FILTER_STATE.visFilterMode,
      visLevelFilter: DEFAULT_MAP_EXPLORER_FILTER_STATE.visLevelFilter,
      explorerMode: s.explorerMode,
    })),

  setVisFilter: (mode, level) =>
    set({
      visFilterMode: mode,
      visLevelFilter: Math.max(0, Math.min(10, Math.trunc(level))),
    }),

  resolveMapConflict: async (targetMapId, chosenSourceId, keepAlternate) => {
    clearMatrixCache();
    const myDocId = get().activeDocId;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    const nextMaps = await bridgeResolveMapConflict(
      targetMapId,
      chosenSourceId,
      keepAlternate,
      get().maps
    );
    if (rt.docOpSeq !== myDocSeq || rt.defOpSeq !== myDefSeq || get().activeDocId !== myDocId) {
      return nextMaps;
    }
    const nextIds = new Set(nextMaps.map((m) => m.id));
    const activeSlot = getActiveBrowserSlot(myDocId);
    if (activeSlot) {
      activeSlot.maps = nextMaps;
      activeSlot.coupledLinks = activeSlot.coupledLinks.filter(
        (l) => nextIds.has(l.masterMapId) && nextIds.has(l.slaveMapId)
      );
      activeSlot.verificationVerdict = null;
    }
    set((s) => ({
      maps: nextMaps,
      coupledLinks: s.coupledLinks.filter(
        (l) => nextIds.has(l.masterMapId) && nextIds.has(l.slaveMapId)
      ),
      verificationVerdict: null,
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
    }));
    useWorkspaceTabsStore.getState().pruneMissingMapTabs(nextIds);
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
    }
    if (get().romLoaded || get().romData) {
      void hydrateAndSyncMaps(nextMaps, get().romData, myDocId, myDocSeq, myDefSeq, true);
    }
    return nextMaps;
  },

  setPromptBeforeSyncGroup: (enabled) => set({ promptBeforeSyncGroup: enabled }),

  applyBulkEdit: async (targetIds, op, forceReadOnly = false) => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.verifySeq += 1;
    const res = await bridgeBulkEditMaps(get().maps, targetIds, op, forceReadOnly);
    if (
      rt.docOpSeq !== myDocSeq ||
      rt.defOpSeq !== myDefSeq ||
      get().activeDocId !== targetDocId
    ) {
      return res.report;
    }
    const activeSlot = getActiveBrowserSlot(targetDocId);
    if (activeSlot) {
      activeSlot.maps = res.maps;
      activeSlot.verificationVerdict = null;
    }
    set((s) => ({
      maps: res.maps,
      verificationVerdict: null,
      lastBulkEditReport: res.report,
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, res.maps);
    }
    if (get().romLoaded || get().romData) {
      const selectedAfter = res.maps.find((m) => m.id === get().selectedMapId) ?? null;
      void hydrateAndSyncMaps(res.maps, get().romData, targetDocId, myDocSeq, myDefSeq, true).then(
        (hydrated) => {
          if (rt.docOpSeq !== myDocSeq || rt.defOpSeq !== myDefSeq || get().activeDocId !== targetDocId) {
            return;
          }
          const targetMap =
            hydrated.find((m) => m.id === get().selectedMapId) ?? selectedAfter;
          if (targetMap) {
            void get().extractMatrix(targetMap);
          }
        }
      );
    }
    return res.report;
  },

  addMaps: (newMaps, sourceMeta) => {
    if (newMaps.length === 0) return [];
    const myDocId = get().activeDocId;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.verifySeq += 1;
    const state = get();
    const outcome = reconcileWorkspaceMapsLocal(state.maps, newMaps, sourceMeta);
    const merged = outcome.maps;
    const resolvedFirstId = outcome.resolvedIncoming[0]?.id ?? null;
    const nextSelected =
      state.selectedMapId && merged.some((m) => m.id === state.selectedMapId)
        ? state.selectedMapId
        : resolvedFirstId;
    const activeSlot = getActiveBrowserSlot(state.activeDocId);
    if (activeSlot) {
      activeSlot.maps = merged;
      activeSlot.selectedMapId = nextSelected;
      activeSlot.verificationVerdict = null;
    }
    set((s) => ({
      maps: merged,
      selectedMapId: nextSelected,
      verificationVerdict: null,
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapReconcile(
        myDocSeq,
        myDefSeq,
        newMaps,
        merged,
        (rustMaps) => {
          if (
            rt.docOpSeq !== myDocSeq ||
            rt.defOpSeq !== myDefSeq ||
            get().activeDocId !== myDocId
          ) {
            return;
          }
          const cur = get();
          const keptSelection =
            cur.selectedMapId && rustMaps.some((m) => m.id === cur.selectedMapId)
              ? cur.selectedMapId
              : cur.selectedMapId
                ? (outcome.resolvedIncoming[0]?.id &&
                  rustMaps.some((m) => m.id === outcome.resolvedIncoming[0]?.id)
                    ? outcome.resolvedIncoming[0].id
                    : rustMaps[0]?.id ?? null)
                : rustMaps[0]?.id ?? null;
          const slot = getActiveBrowserSlot(cur.activeDocId);
          if (slot) {
            slot.maps = rustMaps;
            slot.selectedMapId = keptSelection;
          }
          set((s) => ({
            maps: rustMaps,
            selectedMapId: keptSelection,
            mapsRevision: s.mapsRevision + 1,
            workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
          }));
          saveDesktopDocMeta(get());
          if (cur.romLoaded || cur.romData) {
            void get().verifyWorkspaceDefinitions();
          }
        },
        sourceMeta
      );
    }
    if (get().romLoaded || get().romData) {
      void get().verifyWorkspaceDefinitions();
    }
    return outcome.resolvedIncoming;
  },

  updateMapDef: async (mapDef) => {
    clearMatrixCache();
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.verifySeq += 1;
    const state = get();
    const exists = state.maps.some((m) => m.id === mapDef.id);
    const nextMaps = exists
      ? state.maps.map((m) => (m.id === mapDef.id ? mapDef : m))
      : [...state.maps, mapDef];
    const activeSlot = getActiveBrowserSlot(state.activeDocId);
    if (activeSlot) {
      activeSlot.maps = nextMaps;
      activeSlot.verificationVerdict = null;
    }
    set((s) => ({
      maps: nextMaps,
      verificationVerdict: null,
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, nextMaps);
    }
    if (get().romLoaded || get().romData) {
      const hydrated = await hydrateAndSyncMaps(
        nextMaps,
        get().romData,
        state.activeDocId,
        myDocSeq,
        myDefSeq,
        true
      );
      if (
        rt.docOpSeq !== myDocSeq ||
        rt.defOpSeq !== myDefSeq ||
        get().activeDocId !== state.activeDocId
      ) {
        return;
      }
      const hydratedTarget = hydrated.find((m) => m.id === mapDef.id) ?? mapDef;
      if (get().selectedMapId === mapDef.id) {
        await get().extractMatrix(hydratedTarget);
      }
    }
  },

  deleteMapDef: (mapId) => {
    clearMatrixCache();
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.verifySeq += 1;
    const state = get();
    const nextMaps = state.maps.filter((m) => m.id !== mapId);
    const nextLinks = state.coupledLinks.filter(
      (l) => l.masterMapId !== mapId && l.slaveMapId !== mapId
    );
    const removingSelected = state.selectedMapId === mapId;
    const nextSelected = removingSelected ? nextMaps[0]?.id ?? null : state.selectedMapId;
    const activeSlot = getActiveBrowserSlot(state.activeDocId);
    if (activeSlot) {
      activeSlot.maps = nextMaps;
      activeSlot.selectedMapId = nextSelected;
      activeSlot.coupledLinks = nextLinks;
      activeSlot.verificationVerdict = null;
    }
    set((s) => ({
      maps: nextMaps,
      coupledLinks: nextLinks,
      selectedMapId: nextSelected,
      verificationVerdict: null,
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
      ...(removingSelected
        ? {
            activeMatrix: null,
            engineeringMatrix: null,
            baseMatrix: null,
            rawMatrix: null,
            matrixFailedCells: [],
            matrixConversionError: null,
          }
        : {}),
    }));
    useWorkspaceTabsStore.getState().pruneMissingMapTabs(new Set(nextMaps.map((m) => m.id)));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, nextMaps);
    }
  },

  clearMapsBySource: (source) => {
    clearMatrixCache();
    const state = get();
    const nextMaps = state.maps.filter((m) => classifyMapSource(m) !== source);
    if (nextMaps.length === state.maps.length) return;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.verifySeq += 1;
    const survivingIds = new Set(nextMaps.map((m) => m.id));
    const nextLinks = state.coupledLinks.filter(
      (l) => survivingIds.has(l.masterMapId) && survivingIds.has(l.slaveMapId)
    );
    const removingSelected = state.selectedMapId !== null && !survivingIds.has(state.selectedMapId);
    const nextSelected = removingSelected ? nextMaps[0]?.id ?? null : state.selectedMapId;
    const activeSlot = getActiveBrowserSlot(state.activeDocId);
    if (activeSlot) {
      activeSlot.maps = nextMaps;
      activeSlot.selectedMapId = nextSelected;
      activeSlot.coupledLinks = nextLinks;
      activeSlot.verificationVerdict = null;
    }
    set((s) => ({
      maps: nextMaps,
      coupledLinks: nextLinks,
      selectedMapId: nextSelected,
      verificationVerdict: null,
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
      ...(removingSelected
        ? {
            activeMatrix: null,
            engineeringMatrix: null,
            baseMatrix: null,
            rawMatrix: null,
            matrixFailedCells: [],
            matrixConversionError: null,
          }
        : {}),
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, nextMaps);
    }
    useWorkspaceTabsStore.getState().pruneMissingMapTabs(survivingIds);
  },

  selectMap: (id) => {
    rt.extractSeq += 1;
    const state = get();
    const activeSlot = getActiveBrowserSlot(state.activeDocId);
    if (activeSlot) activeSlot.selectedMapId = id;
    const targetMap = id ? state.maps.find((m) => m.id === id) : undefined;
    if (targetMap && (state.romLoaded || state.romData)) {
      const key = buildMatrixCacheKey(
        state.activeDocId,
        state.romRevision,
        targetMap,
        state.mapsRevision
      );
      const cached = getCachedMatrix(key);
      if (cached) {
        set({
          selectedMapId: id,
          activeMatrix: cached.active,
          engineeringMatrix: cached.engineeringMatrix,
          baseMatrix: cached.base,
          rawMatrix: cached.raw,
          matrixFailedCells: cached.failedCells,
          matrixConversionError: cached.conversionError ?? null,
        });
        if (isDesktopApp()) saveDesktopDocMeta(get());
        return;
      }
    }
    set({
      selectedMapId: id,
      activeMatrix: null,
      engineeringMatrix: null,
      baseMatrix: null,
      rawMatrix: null,
      matrixFailedCells: [],
      matrixConversionError: null,
    });
    if (isDesktopApp()) saveDesktopDocMeta(get());
  },

  setActiveMatrix: (matrix) => set({ activeMatrix: matrix }),
  setBaseMatrix: (matrix) => set({ baseMatrix: matrix }),
  setChecksumStatus: (status) => set({ checksumStatus: status }),

  loadRomBufferSync: (data) => {
    clearMatrixCache();
    rt.docOpSeq += 1;
    rt.defOpSeq += 1;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.fixChecksumSeq += 1;
    rt.docListSeq += 1;
    rt.safetySeq += 1;
    rt.verifySeq += 1;
    const hashes = computeHashesLocal(data);
    const snap = new Uint8Array(data);
    rt.browserRevision += 1;
    rt.browserDocs = [];
    const slot = syncBrowserDocSlot(
      null,
      snap,
      snap,
      hashes,
      [],
      null,
      null,
      'Primary ROM'
    );
    set((s) => ({
      ...EMPTY_ROM_FIELDS,
      romLoaded: true,
      romSize: snap.length,
      romData: snap,
      originalRomData: snap,
      hashes,
      baselineRomSha256: hashes.sha256,
      romRevision: rt.browserRevision,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
      undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
      romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
      activeDocId: slot.id,
    }));
    useWorkspaceTabsStore.getState().reset();
    useWorkspaceTabsStore.getState().syncActiveDocument(slot.id);
  },

  updateCell: (row, col, value) =>
    set((state) => {
      if (!state.activeMatrix) return state;
      const newMatrix = state.activeMatrix.map((r, rIdx) =>
        rIdx === row ? r.map((c, cIdx) => (cIdx === col ? value : c)) : [...r]
      );
      return { activeMatrix: newMatrix };
    }),

  loadRomBuffer: async (data, fallbackHashes, meta) => {
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.fixChecksumSeq += 1;
    rt.docListSeq += 1;
    rt.safetySeq += 1;
    rt.verifySeq += 1;
    const desktop = isDesktopApp();
    const hashes = desktop
      ? meta?.label || meta?.path
        ? await bridgeLoadBinRaw(data, meta.label, meta.path)
        : await bridgeLoadBinData(data, fallbackHashes)
      : await bridgeLoadBinData(data, fallbackHashes);
    if (myDocSeq !== rt.docOpSeq) return hashes;

    if (desktop) {
      const prevMaps = get().maps;
      const prevSelectedMapId = get().selectedMapId;
      const prevPatches = get().xdfPatches;
      const prevChecksums = get().xdfChecksums;
      const prevFunctions = get().xdfFunctions;
      const prevExt = extractExtendedXdfMeta(get());
      const nextSig = checkLocalSignatureMatch(data, prevPatches) ?? prevExt.xdfSignatureMatch;
      const summary = await bridgeGetRomSessionSummary();
      const syncedBase = summary
        ? (summary.base_address ?? null)
        : await bridgeGetRomBaseAddress();
      if (myDocSeq !== rt.docOpSeq) return hashes;
      if (summary?.documents) {
        const validIds = new Set(summary.documents.map((d) => d.id));
        for (const key of desktopDocMeta.keys()) {
          if (!validIds.has(key)) desktopDocMeta.delete(key);
        }
      }
      const activeDoc = summary?.documents.find((d) => d.is_active) ?? null;
      const label = meta?.label ?? activeDoc?.label ?? 'Primary ROM';
      const nextDocId = summary?.active_doc_id ?? activeDoc?.id ?? null;
      set((state) => ({
        ...EMPTY_ROM_FIELDS,
        maps: prevMaps,
        selectedMapId: prevSelectedMapId,
        xdfPatches: prevPatches,
        xdfChecksums: prevChecksums,
        xdfFunctions: prevFunctions,
        ...prevExt,
        xdfSignatureMatch: nextSig,
        romLoaded: true,
        romSize: data.length,
        romData: null,
        originalRomData: null,
        hashes,
        baselineRomSha256: summary?.baseline_sha256 ?? hashes.sha256,
        romBaseAddress: syncedBase,
        romRevision: summary?.rom_revision ?? state.romRevision + 1,
        workspaceRevision: nextMonotonicWorkspaceRevision(
          state.workspaceRevision,
          summary?.workspace_revision
        ),
        undoStatus: summary?.undo ?? emptyUndoStatus(),
        romDocuments: summary?.documents ?? [],
        activeDocId: nextDocId,
        recentRoms: recordRecentRom(state.recentRoms, {
          label,
          filePath: meta?.path ?? activeDoc?.file_path ?? null,
          size: data.length,
          sha256: hashes.sha256,
          loadedAt: Date.now(),
        }),
      }));
      useWorkspaceTabsStore.getState().syncActiveDocument(nextDocId);
      useWorkspaceTabsStore
        .getState()
        .pruneMissingMapTabs(new Set(prevMaps.map((m) => m.id)));
      saveDesktopDocMeta(get());
      void hydrateAndSyncMaps(prevMaps, null, nextDocId, myDocSeq, myDefSeq);
      void get().refreshSafetyOverview();
      return hashes;
    }

    if (myDocSeq !== rt.docOpSeq) return hashes;
    const snap = new Uint8Array(data);
    rt.browserRevision += 1;
    rt.hydrateSeq += 1;
    rt.browserDocs = [];
    const label = meta?.label ?? 'Primary ROM';
    const hydratedMaps = get().maps;
    const prevExt = extractExtendedXdfMeta(get());
    const slot = syncBrowserDocSlot(
      null,
      snap,
      snap,
      hashes,
      hydratedMaps,
      get().selectedMapId,
      null,
      label
    );
    slot.xdfPatches = get().xdfPatches;
    slot.xdfChecksums = get().xdfChecksums;
    slot.xdfFunctions = get().xdfFunctions;
    slot.baselineSha256 = hashes.sha256;
    Object.assign(slot, {
      ...prevExt,
      xdfSignatureMatch:
        checkLocalSignatureMatch(snap, slot.xdfPatches) ?? prevExt.xdfSignatureMatch,
    });
    set((state) => ({
      ...EMPTY_ROM_FIELDS,
      maps: slot.maps,
      selectedMapId: slot.selectedMapId,
      xdfPatches: slot.xdfPatches,
      xdfChecksums: slot.xdfChecksums,
      xdfFunctions: slot.xdfFunctions,
      ...extractExtendedXdfMeta(slot),
      romLoaded: true,
      romSize: snap.length,
      romData: snap,
      originalRomData: snap,
      hashes,
      baselineRomSha256: hashes.sha256,
      romRevision: rt.browserRevision,
      workspaceRevision: nextMonotonicWorkspaceRevision(state.workspaceRevision),
      undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
      romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
      activeDocId: slot.id,
      recentRoms: recordRecentRom(state.recentRoms, {
        label,
        filePath: meta?.path ?? null,
        size: data.length,
        sha256: hashes.sha256,
        loadedAt: Date.now(),
      }),
    }));
    useWorkspaceTabsStore.getState().reset();
    useWorkspaceTabsStore.getState().syncActiveDocument(slot.id);
    void hydrateAndSyncMaps(slot.maps, data, slot.id, myDocSeq, myDefSeq);
    void get().refreshSafetyOverview();
    return hashes;
  },

  loadXdfString: async (xml, options) => {
    clearMatrixCache();
    set({ lastXdfError: null });
    const myDocId = get().activeDocId;
    const prevXdfChecksumCount = get().xdfChecksums.length;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.hydrateSeq += 1;
    rt.checksumSeq += 1;
    rt.verifySeq += 1;
    let payload;
    try {
      payload = await bridgeLoadXdfWorkspace(xml, get().romData, options);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (myDocSeq === rt.docOpSeq && myDefSeq === rt.defOpSeq && get().activeDocId === myDocId) {
        set({ lastXdfError: msg });
      }
      throw err;
    }
    if (myDocSeq !== rt.docOpSeq || myDefSeq !== rt.defOpSeq || get().activeDocId !== myDocId) {
      return payload.maps;
    }
    const defs = payload.maps;
    const mergedMaps = isDesktopApp()
      ? defs
      : mergePreservingNonDefinitionMaps(defs, get().maps);
    const xdfFields = extractXdfPayloadFields(
      payload,
      payload.signature_match ?? checkLocalSignatureMatch(get().romData, payload.patches)
    );
    const extMeta = extractExtendedXdfMeta(xdfFields);
    const checksumDefsChanged =
      xdfFields.xdfChecksums.length > 0 || prevXdfChecksumCount > 0;
    const nextSelected =
      defs[0]?.id ??
      (mergedMaps.some((m) => m.id === get().selectedMapId)
        ? get().selectedMapId
        : mergedMaps[0]?.id ?? null);
    const activeSlot = getActiveBrowserSlot(myDocId);
    if (activeSlot) {
      activeSlot.maps = mergedMaps;
      activeSlot.xdfPatches = xdfFields.xdfPatches;
      activeSlot.xdfChecksums = xdfFields.xdfChecksums;
      activeSlot.xdfFunctions = xdfFields.xdfFunctions;
      Object.assign(activeSlot, extMeta);
      activeSlot.verificationVerdict = payload.verification ?? null;
      activeSlot.compatibilityReport = payload.compatibility_report ?? null;
      activeSlot.mapConfirmations = payload.map_confirmations ?? null;
      if (checksumDefsChanged) {
        activeSlot.checksumStatus = null;
        activeSlot.checksumNotice = null;
      }
      activeSlot.selectedMapId = nextSelected;
    }
    set((s) => ({
      maps: mergedMaps,
      ...xdfFields,
      lastXdfError: null,
      verificationVerdict: payload.verification ?? null,
      compatibilityReport: payload.compatibility_report ?? null,
      mapConfirmations: payload.map_confirmations ?? null,
      executionMode: isDesktopApp() ? 'desktop_ipc' : 'browser_local_fallback',
      ...(checksumDefsChanged ? { checksumStatus: null, checksumNotice: null } : {}),
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
      activeMatrix: null,
      engineeringMatrix: null,
      baseMatrix: null,
      rawMatrix: null,
      matrixFailedCells: [],
      matrixConversionError: null,
      selectedMapId: nextSelected,
    }));
    useWorkspaceTabsStore.getState().pruneMissingMapTabs(new Set(mergedMaps.map((m) => m.id)));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, mergedMaps);
    }
    if (get().romLoaded || get().romData) {
      if (checksumDefsChanged) {
        void get().verifyChecksum();
      }
      void get().refreshSafetyOverview();
    }
    return defs;
  },

  unloadDefinitions: async () => {
    clearMatrixCache();
    const state = get();
    const myDocId = state.activeDocId;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.hydrateSeq += 1;
    rt.checksumSeq += 1;
    rt.verifySeq += 1;
    const hadXdfChecksums = state.xdfChecksums.length > 0;
    const surviving = isDesktopApp()
      ? (await bridgeUnloadWorkspaceDefinitions()) ??
        mergePreservingNonDefinitionMaps([], get().maps)
      : mergePreservingNonDefinitionMaps([], state.maps);
    if (rt.docOpSeq !== myDocSeq || rt.defOpSeq !== myDefSeq || get().activeDocId !== myDocId) {
      return;
    }
    const survivingIds = new Set(surviving.map((m) => m.id));
    const removingSelected =
      state.selectedMapId !== null && !survivingIds.has(state.selectedMapId);
    const nextSelected = removingSelected ? surviving[0]?.id ?? null : state.selectedMapId;
    const nextLinks = state.coupledLinks.filter(
      (l) => survivingIds.has(l.masterMapId) && survivingIds.has(l.slaveMapId)
    );
    const activeSlot = getActiveBrowserSlot(myDocId);
    if (activeSlot) {
      activeSlot.maps = surviving;
      activeSlot.selectedMapId = nextSelected;
      activeSlot.coupledLinks = nextLinks;
      activeSlot.xdfPatches = [];
      activeSlot.xdfChecksums = [];
      activeSlot.xdfFunctions = [];
      Object.assign(activeSlot, EMPTY_XDF_EXTENDED_META);
      activeSlot.verificationVerdict = null;
      activeSlot.compatibilityReport = null;
      activeSlot.mapConfirmations = null;
      if (hadXdfChecksums) {
        activeSlot.checksumStatus = null;
        activeSlot.checksumNotice = null;
      }
    }
    set((s) => ({
      maps: surviving,
      coupledLinks: nextLinks,
      selectedMapId: nextSelected,
      xdfPatches: [],
      xdfChecksums: [],
      xdfFunctions: [],
      ...EMPTY_XDF_EXTENDED_META,
      lastXdfError: null,
      verificationVerdict: null,
      compatibilityReport: null,
      mapConfirmations: null,
      ...(hadXdfChecksums ? { checksumStatus: null, checksumNotice: null } : {}),
      ...(removingSelected
        ? {
            activeMatrix: null,
            engineeringMatrix: null,
            baseMatrix: null,
            rawMatrix: null,
            matrixFailedCells: [],
            matrixConversionError: null,
          }
        : {}),
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
    }));
    useWorkspaceTabsStore.getState().pruneMissingMapTabs(survivingIds);
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
    }
    if (get().romLoaded || get().romData) {
      if (hadXdfChecksums) {
        void get().verifyChecksum();
      }
      void get().refreshSafetyOverview();
    }
  },

  ...createChecksumActions(set, get, commitChecksumOutcome, hydrateAndSyncMaps),

  exportRom: async () => {
    await flushWriteQueue();
    const state = get();
    return await bridgeSaveBinData(state.romData);
  },

  };
}
