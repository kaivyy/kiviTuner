import { classifyMapSource } from '../../components/editor/mapTreeModel.ts';
import { DEFAULT_MAP_EXPLORER_FILTER_STATE } from '../../components/editor/mapExplorerFilterModel.ts';
import { useWorkspaceTabsStore } from '../useWorkspaceTabsStore.ts';
import {
  isDesktopApp,
  isMissingTauriHandlerError,
  bridgeLoadBinData,
  bridgeLoadXdfWorkspace,
  bridgeUnloadWorkspaceDefinitions,
  bridgeResolveMapConflict,
  bridgeVerifyChecksum,
  bridgeFixChecksum,
  bridgeAutoDetectOemChecksums,
  bridgeRepairOemChecksum,
  bridgeVerifyXdfChecksumSpecs,
  bridgeRepairXdfChecksumSpecs,
  bridgeSaveBinData,
  bridgeGetRomBaseAddress,
} from '../../lib/tauriBridge.ts';
import { bridgeBulkEditMaps, checkLocalSignatureMatch } from '../../lib/workbenchBridge.ts';
import {
  bridgeLoadBinRaw,
  bridgeGetRomSessionSummary,
  bridgeGetUndoStatus,
  computeHashesLocal,
  emptyUndoStatus,
} from '../../lib/bridge/windowBridge.ts';
import {
  type ChecksumCoverage,
  combineXdfWithOemRisk,
  orderOemRepairIds,
  summarizeOemReports,
} from '../../lib/exportChecksumGuard.ts';
import {
  EMPTY_ROM_FIELDS,
  EMPTY_XDF_EXTENDED_META,
  buildMatrixCacheKey,
  clearMatrixCache,
  desktopDocMeta,
  diffByteSlices,
  enqueueMapReconcile,
  enqueueMapSync,
  enqueueWrite,
  extractExtendedXdfMeta,
  extractXdfPayloadFields,
  getActiveBrowserSlot,
  getCachedMatrix,
  mergePreservingNonDefinitionMaps,
  nextMonotonicWorkspaceRevision,
  pushBrowserUndo,
  recordRecentRom,
  rt,
  saveDesktopDocMeta,
  syncBrowserDocSlot,
  syncBrowserSlotChecksumFields,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type ChecksumMetaFields,
  type HydrateAndSyncFn,
  type MapStoreState,
  type StoreGet,
  type StoreSet,
} from '../mapStoreState.ts';
import { extractStatusAndRawForMap } from './mapCellEditsSlice.ts';
import { reconcileWorkspaceMapsLocal } from '../../lib/workspaceReconcileLocal.ts';

function commitChecksumOutcome(
  set: StoreSet,
  get: StoreGet,
  targetDocId: string | null,
  meta: ChecksumMetaFields,
  extra?: (state: MapStoreState) => Partial<MapStoreState>
): void {
  syncBrowserSlotChecksumFields(getActiveBrowserSlot(targetDocId), meta);
  set((state) => ({
    ...meta,
    ...(extra ? extra(state) : {}),
  }));
  if (isDesktopApp()) {
    saveDesktopDocMeta(get());
  }
}

type DesktopOemDetectionResult =
  | { kind: 'found'; summary: NonNullable<ReturnType<typeof summarizeOemReports>> }
  | { kind: 'none' }
  | { kind: 'missing_handler' }
  | { kind: 'error'; message: string };

const KEIHIN_ASCII_MARKERS = ['KEIHIN', '38770', 'KYZ', 'K03', 'K59', 'K64'] as const;

function containsAsciiMarker(bytes: Uint8Array, markers: readonly string[]): boolean {
  if (bytes.length === 0) return false;
  const text = new TextDecoder('latin1').decode(bytes);
  return markers.some((marker) => text.includes(marker));
}

function hasKeihinChecksumHeuristic(state: MapStoreState): boolean {
  if (state.checksumAlgorithmId === 'keihin_8bit') return true;
  const activeDoc = state.romDocuments.find((d) => d.id === state.activeDocId);
  if (activeDoc && /\b(?:keihin|honda|38770)\b/i.test(activeDoc.label)) {
    return true;
  }
  return state.romData ? containsAsciiMarker(state.romData, KEIHIN_ASCII_MARKERS) : false;
}

function buildUncheckedOemMeta(
  algorithmId: string | null,
  algorithmName: string | null,
  notice: string
): ChecksumMetaFields {
  return {
    checksumStatus: null,
    checksumAlgorithmId: algorithmId,
    checksumAlgorithmName: algorithmName,
    checksumCoverage: 'unverified',
    flasherMayBeRequired: false,
    checksumNotice: notice,
  };
}

function buildXdfCombinedOutcome(
  xdfOkCount: number,
  xdfTotalCount: number,
  oemRes: DesktopOemDetectionResult,
  fallbackNotice?: string
): { meta: ChecksumMetaFields; ok: boolean } {
  if (oemRes.kind === 'error') {
    const verb = fallbackNotice ? 'repaired' : 'verified';
    return {
      meta: buildUncheckedOemMeta(
        'xdf_checksum',
        `XDF Checksum (${xdfTotalCount})`,
        `XDF checksums ${verb} (${xdfOkCount}/${xdfTotalCount}), but OEM checksum detection failed: ${oemRes.message}`
      ),
      ok: false,
    };
  }
  const oemSummary = oemRes.kind === 'found' ? oemRes.summary : null;
  const combined = combineXdfWithOemRisk({ xdfOkCount, xdfTotalCount, oemSummary });
  return {
    meta: {
      checksumStatus: combined.status,
      checksumAlgorithmId: 'xdf_checksum',
      checksumAlgorithmName: `XDF Checksum (${xdfTotalCount})`,
      checksumCoverage: combined.coverage,
      flasherMayBeRequired: combined.flasherMayBeRequired,
      checksumNotice: oemSummary ? combined.notice : (fallbackNotice ?? combined.notice),
    },
    ok: combined.status === 'valid',
  };
}

async function detectDesktopOemResult(
  romData: Uint8Array | null,
  preferredAlgorithmId?: string | null
): Promise<DesktopOemDetectionResult> {
  if (!isDesktopApp()) return { kind: 'missing_handler' };
  try {
    const oemReports = await bridgeAutoDetectOemChecksums(romData);
    if (oemReports === null) return { kind: 'missing_handler' };
    if (oemReports.length === 0) return { kind: 'none' };
    const summary = summarizeOemReports(oemReports, preferredAlgorithmId);
    return summary ? { kind: 'found', summary } : { kind: 'none' };
  } catch (err) {
    if (isMissingTauriHandlerError(err)) {
      return { kind: 'missing_handler' };
    }
    return {
      kind: 'error',
      message: err instanceof Error ? err.message : String(err),
    };
  }
}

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

  setRomLoaded: (loaded, size = 0, hashes = null, data = null) =>
    set({
      romLoaded: loaded,
      romSize: size,
      hashes,
      romData: data,
      originalRomData: data ? new Uint8Array(data) : null,
      matrixConversionError: null,
      checksumStatus: null,
      checksumNotice: null,
    }),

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
    const originalSnap = new Uint8Array(data);
    rt.browserRevision += 1;
    rt.browserDocs = [];
    const slot = syncBrowserDocSlot(
      null,
      data,
      originalSnap,
      hashes,
      [],
      null,
      null,
      'Primary ROM'
    );
    set((s) => ({
      ...EMPTY_ROM_FIELDS,
      romLoaded: true,
      romSize: data.length,
      romData: data,
      originalRomData: originalSnap,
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
    const originalSnap = new Uint8Array(data);
    rt.browserRevision += 1;
    rt.hydrateSeq += 1;
    rt.browserDocs = [];
    const label = meta?.label ?? 'Primary ROM';
    const hydratedMaps = get().maps;
    const prevExt = extractExtendedXdfMeta(get());
    const slot = syncBrowserDocSlot(
      null,
      data,
      originalSnap,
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
        checkLocalSignatureMatch(data, slot.xdfPatches) ?? prevExt.xdfSignatureMatch,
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
      romSize: data.length,
      romData: data,
      originalRomData: originalSnap,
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

  verifyChecksum: async () => {
    const state = get();
    if (!state.romLoaded && !state.romData) return false;
    const mySeq = ++rt.checksumSeq;
    const myDocId = state.activeDocId;
    const myDocSeq = rt.docOpSeq;
    const myRomRev = state.romRevision;
    const myDefSeq = rt.defOpSeq;
    const isStale = () => {
      const cur = get();
      return (
        mySeq !== rt.checksumSeq ||
        myDocSeq !== rt.docOpSeq ||
        myDefSeq !== rt.defOpSeq ||
        cur.activeDocId !== myDocId ||
        cur.romRevision !== myRomRev
      );
    };

    if (state.xdfChecksums.length > 0) {
      try {
        const results = await bridgeVerifyXdfChecksumSpecs(state.xdfChecksums, state.romData);
        if (isStale()) return false;
        if (results && results.length > 0) {
          const okCount = results.filter((r) => r.ok).length;
          const oemRes = await detectDesktopOemResult(state.romData, state.checksumAlgorithmId);
          if (isStale()) return false;
          const outcome = buildXdfCombinedOutcome(okCount, results.length, oemRes);
          commitChecksumOutcome(set, get, myDocId, outcome.meta);
          return outcome.ok;
        }
      } catch (err) {
        if (isStale()) return false;
        commitChecksumOutcome(set, get, myDocId, {
          checksumStatus: 'invalid',
          checksumAlgorithmId: 'xdf_checksum',
          checksumAlgorithmName: 'XDF Checksum',
          checksumCoverage: 'unverified',
          flasherMayBeRequired: false,
          checksumNotice: err instanceof Error ? err.message : String(err),
        });
        return false;
      }
    }

    if (isDesktopApp()) {
      const oemRes = await detectDesktopOemResult(state.romData, state.checksumAlgorithmId);
      if (isStale()) return false;
      if (oemRes.kind === 'found') {
        const { summary } = oemRes;
        commitChecksumOutcome(set, get, myDocId, {
          checksumStatus: summary.allOk ? 'valid' : 'invalid',
          checksumAlgorithmId: summary.primary.algorithm_id,
          checksumAlgorithmName:
            summary.reports.length > 1
              ? summary.reports.map((r) => r.algorithm_name).join(' + ')
              : summary.primary.algorithm_name,
          checksumCoverage: summary.coverage,
          flasherMayBeRequired: summary.flasherMayBeRequired,
          checksumNotice: summary.notice,
        });
        return summary.allOk;
      }
      if (oemRes.kind === 'error') {
        commitChecksumOutcome(
          set,
          get,
          myDocId,
          buildUncheckedOemMeta(
            state.checksumAlgorithmId,
            state.checksumAlgorithmName,
            `OEM checksum detection failed: ${oemRes.message}`
          )
        );
        return false;
      }
      if (oemRes.kind === 'none' && !hasKeihinChecksumHeuristic(state)) {
        commitChecksumOutcome(
          set,
          get,
          myDocId,
          buildUncheckedOemMeta(
            null,
            null,
            'No verified OEM checksum rule matched (open Checksums Workbench or load XDF checksum)'
          )
        );
        return false;
      }
    }

    let valid = false;
    try {
      valid = await bridgeVerifyChecksum(state.romData);
    } catch (err) {
      if (isStale()) {
        return false;
      }
      const msg = err instanceof Error ? err.message : String(err);
      commitChecksumOutcome(set, get, myDocId, {
        checksumStatus: 'invalid',
        checksumAlgorithmId: null,
        checksumAlgorithmName: null,
        checksumCoverage: 'unverified',
        flasherMayBeRequired: false,
        checksumNotice: `Checksum verification failed: ${msg}`,
      });
      return false;
    }
    if (isStale()) {
      return false;
    }
    commitChecksumOutcome(set, get, myDocId, {
      checksumStatus: valid ? 'valid' : 'invalid',
      checksumAlgorithmId: valid ? 'keihin_8bit' : null,
      checksumAlgorithmName: valid ? 'Keihin 8-bit' : null,
      checksumCoverage: valid ? 'full' : 'unverified',
      flasherMayBeRequired: false,
      checksumNotice: valid
        ? 'Keihin 8-bit checksum valid'
        : isDesktopApp()
          ? 'Keihin 8-bit check failed and no OEM rule matched (open Checksums Workbench)'
          : 'Browser mode validates Keihin 8-bit checksums only',
    });
    return valid;
  },

  fixChecksum: async () => {
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;
    const myFixSeq = ++rt.fixChecksumSeq;
    rt.checksumSeq += 1;
    const isStaleChecksumOp = () =>
      myFixSeq !== rt.fixChecksumSeq ||
      rt.docOpSeq !== targetDocSeq ||
      get().activeDocId !== targetDocId;

    return await enqueueWrite(async () => {
      if (isStaleChecksumOp()) return false;
      const state = get();
      if (!state.romLoaded && !state.romData) return false;
      let workingBuffer = state.romData;
      let mutatedByXdfWorkspace = false;

      if (state.xdfChecksums.length > 0) {
        try {
          const applyWorkspace = isDesktopApp() && !workingBuffer;
          const xdfRes = await bridgeRepairXdfChecksumSpecs(
            state.xdfChecksums,
            workingBuffer,
            applyWorkspace,
            applyWorkspace ? targetDocId : null
          );
          if (isStaleChecksumOp()) {
            return false;
          }
          if (xdfRes && xdfRes.results.length > 0) {
            const okCount = xdfRes.results.filter((r) => r.ok).length;
            const allOk = okCount === xdfRes.results.length;
            const xdfFallbackNotice = allOk
              ? `Repaired ${xdfRes.results.length} XDF checksum(s)`
              : `${xdfRes.results.length - okCount} XDF checksum(s) still invalid`;
            if (applyWorkspace) {
              clearMatrixCache();
              rt.extractSeq += 1;
              const oemRes = await detectDesktopOemResult(null, state.checksumAlgorithmId);
              const oemSummary = oemRes.kind === 'found' ? oemRes.summary : null;
              const undoStatus = await bridgeGetUndoStatus();
              const summary = await bridgeGetRomSessionSummary();
              const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
              const refreshedSnap = selectedMap
                ? await extractStatusAndRawForMap(selectedMap, null, get().maps, true)
                : undefined;
              if (isStaleChecksumOp()) return false;
              const outcome = buildXdfCombinedOutcome(
                okCount,
                xdfRes.results.length,
                oemRes,
                xdfFallbackNotice
              );
              commitChecksumOutcome(
                set,
                get,
                targetDocId,
                outcome.meta,
                (s) => ({
                  undoStatus,
                  hashes: summary?.hashes ?? s.hashes,
                  romDocuments: summary?.documents ?? s.romDocuments,
                  romRevision: summary?.rom_revision ?? s.romRevision + 1,
                  workspaceRevision: nextMonotonicWorkspaceRevision(
                    s.workspaceRevision,
                    summary?.workspace_revision
                  ),
                  ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
                    ? {
                        activeMatrix: refreshedSnap.activeMatrix,
                        engineeringMatrix: refreshedSnap.engineeringMatrix,
                        rawMatrix: refreshedSnap.rawMatrix,
                        matrixFailedCells: refreshedSnap.matrixFailedCells,
                        matrixConversionError: refreshedSnap.matrixConversionError,
                      }
                    : {}),
                })
              );
              void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
              mutatedByXdfWorkspace = true;
              if (oemRes.kind === 'error') {
                return false;
              }
              const hasRepairableOem = Boolean(
                oemSummary && !oemSummary.allOk && oemSummary.reports.some((r) => !r.all_ok)
              );
              if (!hasRepairableOem || !allOk) {
                return outcome.ok;
              }
            } else if (xdfRes.repaired_bytes) {
              const nextRom = new Uint8Array(xdfRes.repaired_bytes);
              const oemRes = await detectDesktopOemResult(nextRom, state.checksumAlgorithmId);
              if (isStaleChecksumOp()) return false;
              const oemSummary = oemRes.kind === 'found' ? oemRes.summary : null;
              const outcome = buildXdfCombinedOutcome(
                okCount,
                xdfRes.results.length,
                oemRes,
                xdfFallbackNotice
              );
              const hashes = computeHashesLocal(nextRom);
              const slot = getActiveBrowserSlot(targetDocId);
              if (!isDesktopApp()) rt.browserRevision += 1;
              rt.extractSeq += 1;
              clearMatrixCache();
              if (slot && workingBuffer) {
                pushBrowserUndo(slot, 'Repair XDF Checksums', diffByteSlices(workingBuffer, nextRom));
                slot.romData = nextRom;
                slot.hashes = hashes;
              }
              const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
              const refreshedSnap = selectedMap
                ? await extractStatusAndRawForMap(selectedMap, nextRom, get().maps, false)
                : undefined;
              if (isStaleChecksumOp()) return false;
              rt.checksumSeq += 1;
              commitChecksumOutcome(set, get, targetDocId, outcome.meta, (s) => ({
                  romData: nextRom,
                  hashes,
                  undoStatus: slot ? toBrowserUndoStatus(slot, rt.browserRevision) : s.undoStatus,
                  romDocuments: isDesktopApp()
                    ? s.romDocuments
                    : toBrowserSummaries(targetDocId, rt.browserRevision),
                  romRevision: rt.browserRevision || s.romRevision + 1,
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
                })
              );
              void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
              workingBuffer = nextRom;
              if (oemRes.kind === 'error') {
                return false;
              }
              const hasRepairableOem = Boolean(
                isDesktopApp() &&
                  oemSummary &&
                  !oemSummary.allOk &&
                  oemSummary.reports.some((r) => !r.all_ok)
              );
              if (!hasRepairableOem || !allOk) {
                return outcome.ok;
              }
            }
          }
        } catch (err) {
          if (isStaleChecksumOp()) {
            return false;
          }
          commitChecksumOutcome(set, get, targetDocId, {
            checksumStatus: 'invalid',
            checksumAlgorithmId: 'xdf_checksum',
            checksumAlgorithmName: 'XDF Checksum',
            checksumCoverage: 'unverified',
            flasherMayBeRequired: false,
            checksumNotice: err instanceof Error ? err.message : String(err),
          });
          return false;
        }
      }

      if (isDesktopApp()) {
        const oemApplyWorkspace = !workingBuffer;
        const detectedRes = await detectDesktopOemResult(
          workingBuffer,
          get().checksumAlgorithmId
        );
        if (isStaleChecksumOp()) {
          return false;
        }
        if (detectedRes.kind === 'error') {
          commitChecksumOutcome(
            set,
            get,
            targetDocId,
            buildUncheckedOemMeta(
              get().checksumAlgorithmId,
              get().checksumAlgorithmName,
              `OEM checksum detection failed: ${detectedRes.message}`
            )
          );
          return false;
        }
        const detected = detectedRes.kind === 'found' ? detectedRes.summary : null;

        if (
          detected &&
          detected.reports.length > 1 &&
          detected.reports.some((r) => !r.all_ok) &&
          !detected.coLayered
        ) {
          const ids = detected.reports.map((r) => r.algorithm_id).join(', ');
          commitChecksumOutcome(set, get, targetDocId, {
            checksumStatus: 'invalid',
            checksumAlgorithmId: detected.primary.algorithm_id,
            checksumAlgorithmName: detected.primary.algorithm_name,
            checksumCoverage: detected.coverage,
            flasherMayBeRequired: detected.flasherMayBeRequired,
            checksumNotice: `Ambiguous multi-family OEM match [${ids}]; select explicit algorithm in Checksums Workbench`,
          });
          return false;
        }

        const algId = detected?.primary.algorithm_id ?? get().checksumAlgorithmId;
        const algName = detected?.primary.algorithm_name ?? get().checksumAlgorithmName;
        const algCov: ChecksumCoverage = detected?.coverage ?? get().checksumCoverage;
        const algFlasher = detected?.flasherMayBeRequired ?? get().flasherMayBeRequired;

        if (detected?.allOk) {
          commitChecksumOutcome(set, get, targetDocId, {
            checksumStatus: 'valid',
            checksumAlgorithmId: detected.primary.algorithm_id,
            checksumAlgorithmName:
              detected.reports.length > 1
                ? detected.reports.map((r) => r.algorithm_name).join(' + ')
                : detected.primary.algorithm_name,
            checksumCoverage: detected.coverage,
            flasherMayBeRequired: detected.flasherMayBeRequired,
            checksumNotice: detected.notice,
          });
          return true;
        }

        const repairQueue = detected
          ? orderOemRepairIds(detected.reports.filter((r) => !r.all_ok).map((r) => r.algorithm_id))
          : algId && algId !== 'keihin_8bit'
            ? [algId]
            : [];

        if (repairQueue.length > 0 && repairQueue[0] !== 'keihin_8bit') {
          try {
            let workingRom: Uint8Array | null = workingBuffer;
            let lastPayload: Awaited<ReturnType<typeof bridgeRepairOemChecksum>> = null;
            let mutatedWorkspace = mutatedByXdfWorkspace;
            let mutatedBuffer = false;
            for (const targetAlgId of repairQueue) {
              const payload = await bridgeRepairOemChecksum(
                targetAlgId,
                workingRom,
                oemApplyWorkspace,
                oemApplyWorkspace ? targetDocId : null
              );
              if (isStaleChecksumOp()) {
                return false;
              }
              lastPayload = payload;
              if (!payload) break;
              if (oemApplyWorkspace) {
                mutatedWorkspace = true;
              } else if (payload.repaired_bytes) {
                workingRom = new Uint8Array(payload.repaired_bytes);
                mutatedBuffer = true;
              }
              if (!payload.report.all_ok) {
                break;
              }
            }

            const postRes = await detectDesktopOemResult(
              oemApplyWorkspace ? null : workingRom,
              algId
            );
            if (isStaleChecksumOp()) {
              return false;
            }
            const postSummary = postRes.kind === 'found' ? postRes.summary : null;

            const finalAllOk =
              postRes.kind === 'error'
                ? false
                : postSummary
                  ? postSummary.allOk
                  : Boolean(lastPayload && lastPayload.report.all_ok);
            const finalAlgId =
              postSummary?.primary.algorithm_id ?? lastPayload?.report.algorithm_id ?? algId;
            const finalAlgName = postSummary
              ? postSummary.reports.length > 1
                ? postSummary.reports.map((r) => r.algorithm_name).join(' + ')
                : postSummary.primary.algorithm_name
              : lastPayload?.report.algorithm_name ?? algName;
            const finalCov: ChecksumCoverage =
              postRes.kind === 'error'
                ? 'unverified'
                : postSummary?.coverage ?? lastPayload?.report.coverage ?? algCov;
            const finalFlasher =
              postRes.kind === 'error'
                ? false
                : postSummary?.flasherMayBeRequired ??
                  Boolean(lastPayload?.report.flasher_may_be_required ?? algFlasher);
            const finalNotice =
              postRes.kind === 'error'
                ? `OEM repair executed, but post-repair verification failed: ${postRes.message}`
                : postSummary
                  ? postSummary.notice
                  : finalAllOk
                    ? `${finalAlgName ?? finalAlgId} repaired`
                    : `${finalAlgName ?? finalAlgId} repair incomplete or unsupported without external flasher`;
            const meta: ChecksumMetaFields = {
              checksumStatus:
                postRes.kind === 'error' ? null : finalAllOk ? 'valid' : 'invalid',
              checksumAlgorithmId: finalAlgId,
              checksumAlgorithmName: finalAlgName,
              checksumCoverage: finalCov,
              flasherMayBeRequired: finalFlasher,
              checksumNotice: finalNotice,
            };

            if (oemApplyWorkspace && (mutatedWorkspace || finalAllOk)) {
              clearMatrixCache();
              rt.extractSeq += 1;
              const undoStatus = await bridgeGetUndoStatus();
              const summary = await bridgeGetRomSessionSummary();
              const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
              const refreshedSnap = selectedMap
                ? await extractStatusAndRawForMap(selectedMap, null, get().maps, true)
                : undefined;
              if (isStaleChecksumOp()) return false;
              commitChecksumOutcome(set, get, targetDocId, meta, (s) => ({
                undoStatus,
                hashes: summary?.hashes ?? s.hashes,
                romDocuments: summary?.documents ?? s.romDocuments,
                romRevision: summary?.rom_revision ?? s.romRevision + 1,
                workspaceRevision: nextMonotonicWorkspaceRevision(
                  s.workspaceRevision,
                  summary?.workspace_revision
                ),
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
              return finalAllOk;
            }

            if (!oemApplyWorkspace && workingRom && (mutatedBuffer || finalAllOk)) {
              const hashes = computeHashesLocal(workingRom);
              const slot = getActiveBrowserSlot(targetDocId);
              if (!isDesktopApp()) rt.browserRevision += 1;
              rt.extractSeq += 1;
              clearMatrixCache();
              if (slot && workingBuffer) {
                pushBrowserUndo(
                  slot,
                  `Repair ${finalAlgName ?? finalAlgId ?? 'OEM Checksum'}`,
                  diffByteSlices(workingBuffer, workingRom)
                );
                slot.romData = workingRom;
                slot.hashes = hashes;
              }
              const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
              const refreshedSnap = selectedMap
                ? await extractStatusAndRawForMap(selectedMap, workingRom, get().maps, false)
                : undefined;
              if (isStaleChecksumOp()) return false;
              commitChecksumOutcome(set, get, targetDocId, meta, (s) => ({
                romData: workingRom,
                hashes,
                undoStatus: slot ? toBrowserUndoStatus(slot, rt.browserRevision) : s.undoStatus,
                romDocuments: isDesktopApp()
                  ? s.romDocuments
                  : toBrowserSummaries(targetDocId, rt.browserRevision),
                romRevision: rt.browserRevision || s.romRevision + 1,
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
              void hydrateAndSyncMaps(get().maps, workingRom, targetDocId, targetDocSeq);
              return finalAllOk;
            }

            commitChecksumOutcome(set, get, targetDocId, meta);
            return false;
          } catch (err) {
            if (isStaleChecksumOp()) {
              return false;
            }
            commitChecksumOutcome(set, get, targetDocId, {
              checksumStatus: 'invalid',
              checksumAlgorithmId: algId,
              checksumAlgorithmName: algName,
              checksumCoverage: algCov,
              flasherMayBeRequired: algFlasher,
              checksumNotice: err instanceof Error ? err.message : String(err),
            });
            return false;
          }
        }
      }

      if (get().checksumAlgorithmId !== 'keihin_8bit') {
        commitChecksumOutcome(set, get, targetDocId, {
          checksumStatus: 'invalid',
          checksumAlgorithmId: get().checksumAlgorithmId,
          checksumAlgorithmName: get().checksumAlgorithmName,
          checksumCoverage: 'unverified',
          flasherMayBeRequired: false,
          checksumNotice: isDesktopApp()
            ? 'Auto checksum repair did not match a layout (open Checksums Workbench)'
            : 'No XDF or confirmed Keihin 8-bit checksum layout detected; skipped unverified write',
        });
        return false;
      }

      const prevRom = workingBuffer;
      const res = await bridgeFixChecksum(prevRom);
      if (isStaleChecksumOp()) {
        return false;
      }
      if (res.ok) {
        if (isDesktopApp()) {
          clearMatrixCache();
          rt.extractSeq += 1;
          const undoStatus = await bridgeGetUndoStatus();
          const summary = await bridgeGetRomSessionSummary();
          const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
          const refreshedSnap = selectedMap
            ? await extractStatusAndRawForMap(selectedMap, null, get().maps, true)
            : undefined;
          if (isStaleChecksumOp()) return false;
          commitChecksumOutcome(
            set,
            get,
            targetDocId,
            {
              checksumStatus: 'valid',
              checksumAlgorithmId: 'keihin_8bit',
              checksumAlgorithmName: 'Keihin 8-bit',
              checksumCoverage: 'full',
              flasherMayBeRequired: false,
              checksumNotice: 'Keihin 8-bit checksum repaired',
            },
            (s) => ({
              undoStatus,
              hashes: summary?.hashes ?? s.hashes,
              romDocuments: summary?.documents ?? s.romDocuments,
              romRevision: summary?.rom_revision ?? s.romRevision + 1,
              workspaceRevision: nextMonotonicWorkspaceRevision(
                s.workspaceRevision,
                summary?.workspace_revision
              ),
              ...(refreshedSnap && s.selectedMapId === selectedMap?.id && s.activeDocId === targetDocId
                ? {
                    activeMatrix: refreshedSnap.activeMatrix,
                    engineeringMatrix: refreshedSnap.engineeringMatrix,
                    rawMatrix: refreshedSnap.rawMatrix,
                    matrixFailedCells: refreshedSnap.matrixFailedCells,
                    matrixConversionError: refreshedSnap.matrixConversionError,
                  }
                : {}),
            })
          );
          void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
          return true;
        }

        const nextRom = res.data;
        const slot = getActiveBrowserSlot(targetDocId);
        let hashes = state.hashes;
        if (nextRom) {
          rt.browserRevision += 1;
          rt.extractSeq += 1;
          clearMatrixCache();
          hashes = computeHashesLocal(nextRom);
          if (slot && prevRom) {
            pushBrowserUndo(slot, 'Fix Keihin Checksum', diffByteSlices(prevRom, nextRom));
            slot.romData = nextRom;
            slot.hashes = hashes;
          }
        }
        const selectedMap = nextRom
          ? get().maps.find((m) => m.id === get().selectedMapId)
          : undefined;
        const refreshedSnap =
          nextRom && selectedMap
            ? await extractStatusAndRawForMap(selectedMap, nextRom, get().maps, false)
            : undefined;
        if (isStaleChecksumOp()) return false;
        commitChecksumOutcome(
          set,
          get,
          targetDocId,
          {
            checksumStatus: 'valid',
            checksumAlgorithmId: 'keihin_8bit',
            checksumAlgorithmName: 'Keihin 8-bit',
            checksumCoverage: 'full',
            flasherMayBeRequired: false,
            checksumNotice: 'Keihin 8-bit checksum repaired',
          },
          (s) => ({
            ...(nextRom ? { romData: nextRom, hashes } : {}),
            undoStatus: slot ? toBrowserUndoStatus(slot, rt.browserRevision) : s.undoStatus,
            romDocuments: isDesktopApp()
              ? s.romDocuments
              : toBrowserSummaries(targetDocId, rt.browserRevision),
            romRevision: nextRom ? rt.browserRevision : s.romRevision,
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
          })
        );
        if (nextRom) {
          void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
        }
        return true;
      }

      commitChecksumOutcome(set, get, targetDocId, {
        checksumStatus: 'invalid',
        checksumAlgorithmId: get().checksumAlgorithmId,
        checksumAlgorithmName: get().checksumAlgorithmName,
        checksumCoverage: get().checksumCoverage,
        flasherMayBeRequired: get().flasherMayBeRequired,
        checksumNotice: isDesktopApp()
          ? 'Auto checksum repair did not match a layout (open Checksums Workbench)'
          : 'Browser mode repairs Keihin 8-bit checksums only',
      });
      return false;
    });
  },

  exportRom: async () => {
    const state = get();
    return await bridgeSaveBinData(state.romData);
  },

  };
}
