import { classifyMapSource } from '../../components/editor/mapTreeModel.ts';
import {
  isDesktopApp,
  bridgeLoadBinData,
  bridgeLoadXdfWorkspace,
  bridgeVerifyChecksum,
  bridgeFixChecksum,
  bridgeAutoDetectOemChecksums,
  bridgeRepairOemChecksum,
  bridgeVerifyXdfChecksumSpecs,
  bridgeRepairXdfChecksumSpecs,
  bridgeSaveBinData,
} from '../../lib/tauriBridge.ts';
import { bridgeBulkEditMaps, checkLocalSignatureMatch } from '../../lib/workbenchBridge.ts';
import {
  bridgeLoadBinRaw,
  bridgeGetRomSessionSummary,
  bridgeGetUndoStatus,
  computeHashesLocal,
  emptyUndoStatus,
} from '../../lib/bridge/windowBridge.ts';
import type { ChecksumCoverage } from '../../lib/exportChecksumGuard.ts';
import {
  EMPTY_ROM_FIELDS,
  buildMatrixCacheKey,
  clearMatrixCache,
  diffByteSlices,
  enqueueMapSync,
  enqueueWrite,
  extractExtendedXdfMeta,
  extractXdfPayloadFields,
  getActiveBrowserSlot,
  getCachedMatrix,
  mergeMapsById,
  pushBrowserUndo,
  recordRecentRom,
  rt,
  saveDesktopDocMeta,
  syncBrowserDocSlot,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type HydrateAndSyncFn,
  type MapStoreState,
  type StoreGet,
  type StoreSet,
} from '../mapStoreState.ts';

export function createDefsAndRomSlice(
  set: StoreSet,
  get: StoreGet,
  hydrateAndSyncMaps: HydrateAndSyncFn
): Partial<MapStoreState> {
  return {
  setMaps: (maps, syncBackend = true) => {
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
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
      workspaceRevision: s.workspaceRevision + 1,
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

  setVisFilter: (mode, level) =>
    set({
      visFilterMode: mode,
      visLevelFilter: Math.max(0, Math.min(10, Math.trunc(level))),
    }),

  setPromptBeforeSyncGroup: (enabled) => set({ promptBeforeSyncGroup: enabled }),

  applyBulkEdit: async (targetIds, op, forceReadOnly = false) => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.verifySeq += 1;
    const res = await bridgeBulkEditMaps(get().maps, targetIds, op, forceReadOnly);
    if (rt.docOpSeq !== myDocSeq || get().activeDocId !== targetDocId) {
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
      workspaceRevision: s.workspaceRevision + 1,
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, res.maps);
    }
    if (get().romLoaded || get().romData) {
      const selectedAfter = res.maps.find((m) => m.id === get().selectedMapId) ?? null;
      void hydrateAndSyncMaps(res.maps, get().romData, targetDocId, myDocSeq, myDefSeq).then(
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

  addMaps: (newMaps) => {
    if (newMaps.length === 0) return;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.verifySeq += 1;
    const state = get();
    const merged = mergeMapsById(state.maps, newMaps);
    const nextSelected = state.selectedMapId ?? newMaps[0]?.id ?? null;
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
      workspaceRevision: s.workspaceRevision + 1,
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, merged);
    }
    if (get().romLoaded || get().romData) {
      void get().verifyWorkspaceDefinitions();
    }
  },

  updateMapDef: async (mapDef) => {
    clearMatrixCache();
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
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
      workspaceRevision: s.workspaceRevision + 1,
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, nextMaps);
    }
    if (get().selectedMapId === mapDef.id && (get().romLoaded || get().romData)) {
      await get().extractMatrix(mapDef);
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
      workspaceRevision: s.workspaceRevision + 1,
      ...(removingSelected ? { activeMatrix: null, baseMatrix: null, rawMatrix: null } : {}),
    }));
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
      workspaceRevision: s.workspaceRevision + 1,
      ...(removingSelected ? { activeMatrix: null, baseMatrix: null, rawMatrix: null } : {}),
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, nextMaps);
    }
  },

  selectMap: (id) => {
    const state = get();
    const activeSlot = getActiveBrowserSlot(state.activeDocId);
    if (activeSlot) activeSlot.selectedMapId = id;
    const targetMap = id ? state.maps.find((m) => m.id === id) : undefined;
    if (targetMap && (state.romLoaded || state.romData)) {
      const key = buildMatrixCacheKey(state.activeDocId, state.romRevision, targetMap);
      const cached = getCachedMatrix(key);
      if (cached) {
        set({
          selectedMapId: id,
          activeMatrix: cached.active,
          baseMatrix: cached.base,
          rawMatrix: cached.raw,
        });
        if (isDesktopApp()) saveDesktopDocMeta(get());
        return;
      }
    }
    set({ selectedMapId: id });
    if (isDesktopApp()) saveDesktopDocMeta(get());
  },

  setRomLoaded: (loaded, size = 0, hashes = null, data = null) =>
    set({
      romLoaded: loaded,
      romSize: size,
      hashes,
      romData: data,
      originalRomData: data ? new Uint8Array(data) : null,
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
    set({
      ...EMPTY_ROM_FIELDS,
      romLoaded: true,
      romSize: data.length,
      romData: data,
      originalRomData: originalSnap,
      hashes,
      romRevision: rt.browserRevision,
      workspaceRevision: rt.browserRevision,
      undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
      romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
      activeDocId: slot.id,
    });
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
    rt.verifySeq += 1;
    const desktop = isDesktopApp();
    const hashes = desktop
      ? meta?.label || meta?.path
        ? await bridgeLoadBinRaw(data, meta.label, meta.path)
        : await bridgeLoadBinData(data, fallbackHashes)
      : await bridgeLoadBinData(data, fallbackHashes);

    if (desktop) {
      const prevMaps = get().maps;
      const prevSelectedMapId = get().selectedMapId;
      const prevPatches = get().xdfPatches;
      const prevChecksums = get().xdfChecksums;
      const prevFunctions = get().xdfFunctions;
      const prevExt = extractExtendedXdfMeta(get());
      const nextSig = checkLocalSignatureMatch(data, prevPatches) ?? prevExt.xdfSignatureMatch;
      const summary = await bridgeGetRomSessionSummary();
      if (myDocSeq !== rt.docOpSeq) return hashes;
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
        romRevision: state.romRevision + 1,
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
      void hydrateAndSyncMaps(prevMaps, null, nextDocId, myDocSeq, myDefSeq);
      void get().refreshSafetyOverview();
      return hashes;
    }

    if (myDocSeq !== rt.docOpSeq) return hashes;
    const originalSnap = new Uint8Array(data);
    rt.browserRevision += 1;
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
      romRevision: rt.browserRevision,
      workspaceRevision: rt.browserRevision,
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
    void hydrateAndSyncMaps(slot.maps, data, slot.id, myDocSeq, myDefSeq);
    void get().refreshSafetyOverview();
    return hashes;
  },

  loadXdfString: async (xml) => {
    clearMatrixCache();
    set({ lastXdfError: null });
    const myDocId = get().activeDocId;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.verifySeq += 1;
    let payload;
    try {
      payload = await bridgeLoadXdfWorkspace(xml, get().romData);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ lastXdfError: msg });
      throw err;
    }
    if (myDocSeq !== rt.docOpSeq || myDefSeq !== rt.defOpSeq || get().activeDocId !== myDocId) {
      return payload.maps;
    }
    const defs = payload.maps;
    const xdfFields = extractXdfPayloadFields(
      payload,
      payload.signature_match ?? checkLocalSignatureMatch(get().romData, payload.patches)
    );
    const extMeta = extractExtendedXdfMeta(xdfFields);
    const activeSlot = getActiveBrowserSlot(myDocId);
    if (activeSlot) {
      activeSlot.maps = defs;
      activeSlot.xdfPatches = xdfFields.xdfPatches;
      activeSlot.xdfChecksums = xdfFields.xdfChecksums;
      activeSlot.xdfFunctions = xdfFields.xdfFunctions;
      Object.assign(activeSlot, extMeta);
      activeSlot.verificationVerdict = null;
      if (defs.length > 0) activeSlot.selectedMapId = defs[0].id;
    }
    set((s) => ({
      maps: defs,
      ...xdfFields,
      lastXdfError: null,
      verificationVerdict: null,
      mapsRevision: s.mapsRevision + 1,
      workspaceRevision: s.workspaceRevision + 1,
      activeMatrix: null,
      baseMatrix: null,
      rawMatrix: null,
      ...(defs.length > 0 ? { selectedMapId: defs[0].id } : { selectedMapId: null }),
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      enqueueMapSync(myDocSeq, myDefSeq, defs);
    }
    if (get().romLoaded || get().romData) {
      void get().refreshSafetyOverview();
    }
    return defs;
  },

  verifyChecksum: async () => {
    const state = get();
    if (!state.romLoaded && !state.romData) return false;
    const mySeq = ++rt.checksumSeq;
    const myDocId = state.activeDocId;
    const myDocSeq = rt.docOpSeq;

    if (state.xdfChecksums.length > 0) {
      try {
        const results = await bridgeVerifyXdfChecksumSpecs(state.xdfChecksums, state.romData);
        if (mySeq !== rt.checksumSeq || myDocSeq !== rt.docOpSeq || get().activeDocId !== myDocId) {
          return false;
        }
        if (results && results.length > 0) {
          const okCount = results.filter((r) => r.ok).length;
          const allOk = okCount === results.length;
          set({
            checksumStatus: allOk ? 'valid' : 'invalid',
            checksumAlgorithmId: 'xdf_checksum',
            checksumAlgorithmName: `XDF Checksum (${results.length})`,
            checksumCoverage: allOk ? 'full' : 'unverified',
            flasherMayBeRequired: false,
            checksumNotice: allOk
              ? `All ${results.length} XDF checksum(s) valid`
              : `${results.length - okCount} of ${results.length} XDF checksum(s) mismatch`,
          });
          if (isDesktopApp()) saveDesktopDocMeta(get());
          return allOk;
        }
      } catch (err) {
        if (mySeq !== rt.checksumSeq || myDocSeq !== rt.docOpSeq || get().activeDocId !== myDocId) {
          return false;
        }
        set({
          checksumStatus: 'invalid',
          checksumAlgorithmId: 'xdf_checksum',
          checksumAlgorithmName: 'XDF Checksum',
          checksumNotice: err instanceof Error ? err.message : String(err),
        });
        return false;
      }
    }

    if (isDesktopApp()) {
      try {
        const oemReports = await bridgeAutoDetectOemChecksums(state.romData);
        if (mySeq !== rt.checksumSeq || myDocSeq !== rt.docOpSeq || get().activeDocId !== myDocId) {
          return false;
        }
        if (oemReports && oemReports.length > 0) {
          const allOk = oemReports.every((r) => r.all_ok);
          const primary =
            oemReports.find((r) => !r.all_ok) ??
            oemReports.find((r) => r.algorithm_id === state.checksumAlgorithmId) ??
            oemReports[0];
          const cov: ChecksumCoverage =
            oemReports.some((r) => r.coverage === 'experimental')
              ? 'experimental'
              : oemReports.some((r) => r.coverage === 'partial')
                ? 'partial'
                : oemReports.every((r) => r.coverage === 'full')
                  ? 'full'
                  : 'unverified';
          const flasherReq = oemReports.some((r) => Boolean(r.flasher_may_be_required));
          set({
            checksumStatus: allOk ? 'valid' : 'invalid',
            checksumAlgorithmId: primary.algorithm_id,
            checksumAlgorithmName: primary.algorithm_name,
            checksumCoverage: cov,
            flasherMayBeRequired: flasherReq,
            checksumNotice: allOk
              ? `${primary.algorithm_name} valid`
              : `${primary.algorithm_name} mismatch`,
          });
          if (isDesktopApp()) saveDesktopDocMeta(get());
          return allOk;
        }
      } catch {
        // Fall back cleanly to standard Keihin check below
      }
    }

    const valid = await bridgeVerifyChecksum(state.romData);
    if (mySeq !== rt.checksumSeq || myDocSeq !== rt.docOpSeq || get().activeDocId !== myDocId) {
      return valid;
    }
    set({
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
    const mySeq = ++rt.checksumSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      if (!state.romLoaded && !state.romData) return false;

      if (state.xdfChecksums.length > 0) {
        try {
          const applyWorkspace = isDesktopApp() && !state.romData;
          const xdfRes = await bridgeRepairXdfChecksumSpecs(
            state.xdfChecksums,
            state.romData,
            applyWorkspace
          );
          if (
            mySeq !== rt.checksumSeq ||
            rt.docOpSeq !== targetDocSeq ||
            get().activeDocId !== targetDocId
          ) {
            return false;
          }
          if (xdfRes && xdfRes.results.length > 0) {
            const okCount = xdfRes.results.filter((r) => r.ok).length;
            const allOk = okCount === xdfRes.results.length;
            if (applyWorkspace) {
              clearMatrixCache();
              const undoStatus = await bridgeGetUndoStatus();
              const summary = await bridgeGetRomSessionSummary();
              if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
              set((s) => ({
                checksumStatus: allOk ? 'valid' : 'invalid',
                checksumAlgorithmId: 'xdf_checksum',
                checksumAlgorithmName: `XDF Checksum (${xdfRes.results.length})`,
                checksumCoverage: allOk ? 'full' : 'unverified',
                flasherMayBeRequired: false,
                checksumNotice: allOk
                  ? `Repaired ${xdfRes.results.length} XDF checksum(s)`
                  : `${xdfRes.results.length - okCount} XDF checksum(s) still invalid`,
                undoStatus,
                hashes: summary?.hashes ?? s.hashes,
                romDocuments: summary?.documents ?? s.romDocuments,
                romRevision: s.romRevision + 1,
                workspaceRevision: s.workspaceRevision + 1,
              }));
              saveDesktopDocMeta(get());
              void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
              return allOk;
            }
            if (xdfRes.repaired_bytes) {
              const nextRom = new Uint8Array(xdfRes.repaired_bytes);
              const hashes = computeHashesLocal(nextRom);
              const slot = getActiveBrowserSlot(targetDocId);
              rt.browserRevision += 1;
              clearMatrixCache();
              if (slot && state.romData) {
                pushBrowserUndo(slot, 'Repair XDF Checksums', diffByteSlices(state.romData, nextRom));
                slot.romData = nextRom;
                slot.hashes = hashes;
                slot.checksumAlgorithmId = 'xdf_checksum';
                slot.checksumAlgorithmName = `XDF Checksum (${xdfRes.results.length})`;
                slot.checksumCoverage = allOk ? 'full' : 'unverified';
                slot.flasherMayBeRequired = false;
              }
              set((s) => ({
                romData: nextRom,
                hashes,
                checksumStatus: allOk ? 'valid' : 'invalid',
                checksumAlgorithmId: 'xdf_checksum',
                checksumAlgorithmName: `XDF Checksum (${xdfRes.results.length})`,
                checksumCoverage: allOk ? 'full' : 'unverified',
                flasherMayBeRequired: false,
                checksumNotice: allOk
                  ? `Repaired ${xdfRes.results.length} XDF checksum(s)`
                  : `${xdfRes.results.length - okCount} XDF checksum(s) still invalid`,
                undoStatus: slot ? toBrowserUndoStatus(slot, rt.browserRevision) : s.undoStatus,
                romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
                romRevision: rt.browserRevision || s.romRevision + 1,
                workspaceRevision: rt.browserRevision || s.workspaceRevision + 1,
              }));
              void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
              return allOk;
            }
          }
        } catch (err) {
          if (
            mySeq !== rt.checksumSeq ||
            rt.docOpSeq !== targetDocSeq ||
            get().activeDocId !== targetDocId
          ) {
            return false;
          }
          set({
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
        let algId = state.checksumAlgorithmId;
        let algName = state.checksumAlgorithmName;
        let algCov: ChecksumCoverage = state.checksumCoverage;
        let algFlasher = state.flasherMayBeRequired;
        if (!algId) {
          try {
            const oemReports = await bridgeAutoDetectOemChecksums(state.romData);
            if (oemReports && oemReports.length > 0) {
              const target = oemReports.find((r) => !r.all_ok) ?? oemReports[0];
              algId = target.algorithm_id;
              algName = target.algorithm_name;
              algCov = target.coverage ?? algCov;
              algFlasher = Boolean(target.flasher_may_be_required);
            }
          } catch {
            // Keep null so unrelated ROMs never receive Keihin tail-byte overwrite
          }
        }

        if (algId && algId !== 'keihin_8bit') {
          try {
            const payload = await bridgeRepairOemChecksum(algId, state.romData, true);
            if (
              mySeq !== rt.checksumSeq ||
              rt.docOpSeq !== targetDocSeq ||
              get().activeDocId !== targetDocId
            ) {
              return false;
            }
            if (payload && payload.report.all_ok) {
              const undoStatus = await bridgeGetUndoStatus();
              const summary = await bridgeGetRomSessionSummary();
              if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
              set((s) => ({
                checksumStatus: 'valid',
                checksumAlgorithmId: payload.report.algorithm_id,
                checksumAlgorithmName: payload.report.algorithm_name,
                checksumCoverage: payload.report.coverage ?? algCov,
                flasherMayBeRequired: Boolean(
                  payload.report.flasher_may_be_required ?? algFlasher
                ),
                checksumNotice: `${algName ?? payload.report.algorithm_name} repaired`,
                undoStatus,
                hashes: summary?.hashes ?? s.hashes,
                romDocuments: summary?.documents ?? s.romDocuments,
                romRevision: s.romRevision + 1,
                workspaceRevision: s.workspaceRevision + 1,
              }));
              saveDesktopDocMeta(get());
              return true;
            }
            set({
              checksumStatus: 'invalid',
              checksumAlgorithmId: algId,
              checksumAlgorithmName: algName,
              checksumCoverage: payload?.report.coverage ?? algCov,
              flasherMayBeRequired: Boolean(
                payload?.report.flasher_may_be_required ?? algFlasher
              ),
              checksumNotice: `${algName ?? algId} repair incomplete or unsupported without external flasher`,
            });
            saveDesktopDocMeta(get());
            return false;
          } catch (err) {
            set({
              checksumStatus: 'invalid',
              checksumNotice: err instanceof Error ? err.message : String(err),
            });
            return false;
          }
        }
      }

      if (get().checksumAlgorithmId !== 'keihin_8bit') {
        set({
          checksumStatus: 'invalid',
          checksumCoverage: 'unverified',
          flasherMayBeRequired: false,
          checksumNotice: isDesktopApp()
            ? 'Auto checksum repair did not match a layout (open Checksums Workbench)'
            : 'No XDF or confirmed Keihin 8-bit checksum layout detected; skipped unverified write',
        });
        return false;
      }

      const prevRom = state.romData;
      const res = await bridgeFixChecksum(prevRom);
      if (
        mySeq !== rt.checksumSeq ||
        rt.docOpSeq !== targetDocSeq ||
        get().activeDocId !== targetDocId
      ) {
        return false;
      }
      if (res.ok) {
        if (isDesktopApp()) {
          const undoStatus = await bridgeGetUndoStatus();
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
          set((s) => ({
            checksumStatus: 'valid',
            checksumAlgorithmId: 'keihin_8bit',
            checksumAlgorithmName: 'Keihin 8-bit',
            checksumCoverage: 'full',
            flasherMayBeRequired: false,
            checksumNotice: 'Keihin 8-bit checksum repaired',
            undoStatus,
            romRevision: s.romRevision + 1,
            workspaceRevision: s.workspaceRevision + 1,
          }));
          saveDesktopDocMeta(get());
          return true;
        }

        const nextRom = res.data;
        const slot = getActiveBrowserSlot(targetDocId);
        let hashes = state.hashes;
        if (nextRom) {
          rt.browserRevision += 1;
          hashes = computeHashesLocal(nextRom);
          if (slot && prevRom) {
            pushBrowserUndo(slot, 'Fix Keihin Checksum', diffByteSlices(prevRom, nextRom));
            slot.romData = nextRom;
            slot.hashes = hashes;
            slot.checksumAlgorithmId = 'keihin_8bit';
            slot.checksumAlgorithmName = 'Keihin 8-bit';
            slot.checksumCoverage = 'full';
            slot.flasherMayBeRequired = false;
          }
        }
        set((s) => ({
          ...(nextRom ? { romData: nextRom, hashes } : {}),
          checksumStatus: 'valid',
          checksumAlgorithmId: 'keihin_8bit',
          checksumAlgorithmName: 'Keihin 8-bit',
          checksumCoverage: 'full',
          flasherMayBeRequired: false,
          checksumNotice: 'Keihin 8-bit checksum repaired',
          undoStatus: slot ? toBrowserUndoStatus(slot, rt.browserRevision) : s.undoStatus,
          romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
          romRevision: rt.browserRevision || s.romRevision + 1,
          workspaceRevision: rt.browserRevision || s.workspaceRevision + 1,
        }));
        return true;
      }

      set({
        checksumStatus: 'invalid',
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
