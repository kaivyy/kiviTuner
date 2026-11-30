import type { MapDef } from '../../types/kivi.ts';
import {
  isDesktopApp,
  bridgeExtractMapMatrix,
  bridgeExtractMapRawMatrix,
} from '../../lib/tauriBridge.ts';
import {
  bridgeOpenRomDocumentRaw,
  bridgeOpenRomDocumentFile,
  bridgeSwitchRomDocument,
  bridgeCloseRomDocument,
  bridgeRenameRomDocument,
  bridgeGetRomSessionSummary,
  bridgeGetWorkspaceMaps,
  bridgeExtractMapFromDocument,
  bridgeCopyMapCellsFromDocument,
  computeHashesLocal,
  type CellWriteInput,
} from '../../lib/bridge/windowBridge.ts';
import {
  bridgeProjectCommitSnapshot,
  bridgeProjectCheckoutSnapshot,
  bridgeExportKiviProjectBundle,
  bridgeImportKiviProjectBundle,
} from '../../lib/bridge/projectBridge.ts';
import { isEligibleCoupledSlave, type CoupledLink } from '../../lib/coupledMaps.ts';
import {
  buildKiviProjectBundleJson,
  commitBrowserProjectSnapshot,
  deserializeCoupledLinks,
  parseKiviProjectBundleJson,
  reconstructRomAtCommit,
  serializeCoupledLinks,
  summarizeProjectCommits,
} from '../../lib/kiviProject.ts';
import {
  extractMatrixFromRom,
  extractRawMatrixFromRom,
  writeCellsToRom,
} from '../../lib/matrixRom.ts';
import {
  bridgeAnalyzeWorkspaceMemoryMap,
  bridgeGetWorkspaceSafetyOverview,
  bridgeImportFilesBatchSmart,
  bridgeVerifyWorkspaceDefinitions,
} from '../../lib/smartImport.ts';
import {
  EMPTY_ROM_FIELDS,
  EMPTY_XDF_EXTENDED_META,
  applySessionSummaryState,
  buildKiviProjectXdfMeta,
  clearMatrixCache,
  desktopDocMeta,
  diffByteSlices,
  enqueueWrite,
  extractExtendedXdfMeta,
  extractXdfPayloadFields,
  getActiveBrowserSlot,
  mergePreservingNonDefinitionMaps,
  pushBrowserUndo,
  recordRecentRom,
  rt,
  saveDesktopDocMeta,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type BrowserDocSlot,
  type HydrateAndSyncFn,
  type MapStoreState,
  type StoreGet,
  type StoreSet,
} from '../mapStoreState.ts';

function buildSavedDesktopMetaPatch(
  savedMeta: ReturnType<typeof desktopDocMeta.get>
): Partial<MapStoreState> {
  return {
    maps: savedMeta?.maps ?? [],
    xdfPatches: savedMeta?.xdfPatches ?? [],
    xdfChecksums: savedMeta?.xdfChecksums ?? [],
    xdfFunctions: savedMeta?.xdfFunctions ?? [],
    ...extractExtendedXdfMeta(savedMeta),
    checksumStatus: savedMeta?.checksumStatus ?? null,
    checksumAlgorithmId: savedMeta?.checksumAlgorithmId ?? null,
    checksumAlgorithmName: savedMeta?.checksumAlgorithmName ?? null,
    checksumNotice: savedMeta?.checksumNotice ?? null,
    checksumCoverage: savedMeta?.checksumCoverage ?? 'unverified',
    flasherMayBeRequired: savedMeta?.flasherMayBeRequired ?? false,
    verificationVerdict: savedMeta?.verificationVerdict ?? null,
    memoryMap: savedMeta?.memoryMap ?? null,
    coupledLinks: savedMeta?.coupledLinks ?? [],
    projectCommits: savedMeta?.projectCommits ?? [],
  };
}

export function createSessionAndProjectSlice(
  set: StoreSet,
  get: StoreGet,
  hydrateAndSyncMaps: HydrateAndSyncFn
): Partial<MapStoreState> {
  return {
  openRomDocument: async (data, meta) => {
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    rt.defOpSeq += 1;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.verifySeq += 1;
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      const summary = await bridgeOpenRomDocumentRaw(data, meta);
      if (myDocSeq !== rt.docOpSeq || !summary) return;
      const activeDoc = summary.documents.find((d) => d.id === summary.active_doc_id) ?? null;
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...applySessionSummaryState(summary, null),
        romRevision: s.romRevision + 1,
        recentRoms: recordRecentRom(s.recentRoms, {
          label: meta?.label ?? activeDoc?.label ?? 'ROM',
          filePath: meta?.path ?? activeDoc?.file_path ?? null,
          size: summary.size,
          sha256: summary.hashes?.sha256 ?? activeDoc?.sha256 ?? '',
          loadedAt: Date.now(),
        }),
      }));
      void get().refreshSafetyOverview();
      return;
    }

    const hashes = computeHashesLocal(data);
    const originalSnap = new Uint8Array(data);
    rt.browserRevision += 1;
    rt.browserDocSeq += 1;
    const id = meta?.docId ?? `rom-${rt.browserDocSeq}`;
    const label = meta?.label ?? `ROM ${rt.browserDocSeq}`;
    const slot: BrowserDocSlot = {
      id,
      label,
      filePath: meta?.path ?? null,
      romData: data,
      originalRomData: originalSnap,
      hashes,
      maps: [],
      xdfPatches: [],
      xdfChecksums: [],
      xdfFunctions: [],
      ...EMPTY_XDF_EXTENDED_META,
      selectedMapId: null,
      baseAddress: null,
      checksumStatus: null,
      checksumAlgorithmId: null,
      checksumAlgorithmName: null,
      checksumNotice: null,
      checksumCoverage: 'unverified',
      flasherMayBeRequired: false,
      verificationVerdict: null,
      memoryMap: null,
      undoStack: [],
      redoStack: [],
      coupledLinks: [],
      projectCommits: [],
    };
    rt.browserDocs = [...rt.browserDocs.filter((d) => d.id !== id), slot];
    set((s) => ({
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
      recentRoms: recordRecentRom(s.recentRoms, {
        label,
        filePath: meta?.path ?? null,
        size: data.length,
        sha256: hashes.sha256,
        loadedAt: Date.now(),
      }),
    }));
    void get().refreshSafetyOverview();
  },

  openRomDocumentFile: async (path, meta) => {
    if (!isDesktopApp()) return;
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    rt.defOpSeq += 1;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.verifySeq += 1;
    saveDesktopDocMeta(get());
    const summary = await bridgeOpenRomDocumentFile(path, meta);
    if (myDocSeq !== rt.docOpSeq || !summary) return;
    const activeDoc = summary.documents.find((d) => d.id === summary.active_doc_id) ?? null;
    set((s) => ({
      ...EMPTY_ROM_FIELDS,
      ...applySessionSummaryState(summary, null),
      romRevision: s.romRevision + 1,
      recentRoms: recordRecentRom(s.recentRoms, {
        label: meta?.label ?? activeDoc?.label ?? path.split(/[\\/]/).pop() ?? 'ROM',
        filePath: path,
        size: summary.size,
        sha256: summary.hashes?.sha256 ?? activeDoc?.sha256 ?? '',
        loadedAt: Date.now(),
      }),
    }));
    void get().refreshSafetyOverview();
  },

  switchRomDocument: async (docId) => {
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.verifySeq += 1;
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      const summary = await bridgeSwitchRomDocument(docId);
      if (myDocSeq !== rt.docOpSeq || !summary) return;
      const savedMeta = summary.active_doc_id ? desktopDocMeta.get(summary.active_doc_id) : undefined;
      const metaPatch = buildSavedDesktopMetaPatch(savedMeta);
      const nextMaps = metaPatch.maps ?? [];
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...applySessionSummaryState(summary, savedMeta?.selectedMapId ?? null),
        ...metaPatch,
        romRevision: s.romRevision + 1,
      }));
      void hydrateAndSyncMaps(nextMaps, null, summary.active_doc_id, myDocSeq, myDefSeq);
      if (metaPatch.checksumStatus === null && summary.loaded) {
        void get().verifyChecksum();
      }
      void get().refreshSafetyOverview();
      return;
    }
    const slot = rt.browserDocs.find((d) => d.id === docId);
    if (!slot) return;
    rt.browserRevision += 1;
    set({
      ...EMPTY_ROM_FIELDS,
      maps: slot.maps,
      xdfPatches: slot.xdfPatches,
      xdfChecksums: slot.xdfChecksums,
      xdfFunctions: slot.xdfFunctions,
      ...extractExtendedXdfMeta(slot),
      selectedMapId: slot.selectedMapId,
      romLoaded: true,
      romSize: slot.romData.length,
      romData: slot.romData,
      originalRomData: slot.originalRomData,
      hashes: slot.hashes,
      checksumStatus: slot.checksumStatus,
      checksumAlgorithmId: slot.checksumAlgorithmId,
      checksumAlgorithmName: slot.checksumAlgorithmName,
      checksumNotice: slot.checksumNotice,
      checksumCoverage: slot.checksumCoverage,
      flasherMayBeRequired: slot.flasherMayBeRequired,
      verificationVerdict: slot.verificationVerdict,
      memoryMap: slot.memoryMap,
      coupledLinks: slot.coupledLinks,
      projectCommits: summarizeProjectCommits(slot.projectCommits),
      romRevision: rt.browserRevision,
      workspaceRevision: rt.browserRevision,
      undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
      romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
      activeDocId: slot.id,
    });
    void hydrateAndSyncMaps(slot.maps, slot.romData, slot.id, myDocSeq, myDefSeq);
    if (slot.baseAddress !== null) {
      get().setRomBaseAddress(slot.baseAddress);
    }
    if (slot.checksumStatus === null) {
      void get().verifyChecksum();
    }
    void get().refreshSafetyOverview();
  },

  closeRomDocument: async (docId) => {
    const activeBefore = get().activeDocId;
    const isClosingActive = activeBefore === docId;
    if (isDesktopApp()) {
      desktopDocMeta.delete(docId);
      if (!isClosingActive) {
        const summary = await bridgeCloseRomDocument(docId);
        if (!summary) return;
        set({
          romDocuments: summary.documents,
        });
        return;
      }
      clearMatrixCache();
      const myDocSeq = ++rt.docOpSeq;
      const myDefSeq = ++rt.defOpSeq;
      rt.extractSeq += 1;
      rt.checksumSeq += 1;
      rt.verifySeq += 1;
      const summary = await bridgeCloseRomDocument(docId);
      if (myDocSeq !== rt.docOpSeq || !summary) return;
      const savedMeta = summary.active_doc_id ? desktopDocMeta.get(summary.active_doc_id) : undefined;
      const metaPatch = buildSavedDesktopMetaPatch(savedMeta);
      const nextMaps = metaPatch.maps ?? [];
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...applySessionSummaryState(summary, savedMeta?.selectedMapId ?? null),
        ...metaPatch,
        romRevision: s.romRevision + 1,
      }));
      void hydrateAndSyncMaps(nextMaps, null, summary.active_doc_id, myDocSeq, myDefSeq);
      if (metaPatch.checksumStatus === null && summary.loaded) {
        void get().verifyChecksum();
      }
      return;
    }

    rt.browserDocs = rt.browserDocs.filter((d) => d.id !== docId);
    rt.browserRevision += 1;
    if (!isClosingActive) {
      set({
        romDocuments: toBrowserSummaries(activeBefore, rt.browserRevision),
        workspaceRevision: rt.browserRevision,
      });
      return;
    }
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.verifySeq += 1;
    if (rt.browserDocs.length === 0) {
      set({ ...EMPTY_ROM_FIELDS, romRevision: rt.browserRevision, workspaceRevision: rt.browserRevision });
      return;
    }
    const next = rt.browserDocs[rt.browserDocs.length - 1];
    set({
      ...EMPTY_ROM_FIELDS,
      maps: next.maps,
      xdfPatches: next.xdfPatches,
      xdfChecksums: next.xdfChecksums,
      xdfFunctions: next.xdfFunctions,
      ...extractExtendedXdfMeta(next),
      selectedMapId: next.selectedMapId,
      romLoaded: true,
      romSize: next.romData.length,
      romData: next.romData,
      originalRomData: next.originalRomData,
      hashes: next.hashes,
      romBaseAddress: next.baseAddress,
      checksumStatus: next.checksumStatus,
      checksumAlgorithmId: next.checksumAlgorithmId,
      checksumAlgorithmName: next.checksumAlgorithmName,
      checksumNotice: next.checksumNotice,
      checksumCoverage: next.checksumCoverage,
      flasherMayBeRequired: next.flasherMayBeRequired,
      verificationVerdict: next.verificationVerdict,
      memoryMap: next.memoryMap,
      coupledLinks: next.coupledLinks,
      projectCommits: summarizeProjectCommits(next.projectCommits),
      romRevision: rt.browserRevision,
      workspaceRevision: rt.browserRevision,
      undoStatus: toBrowserUndoStatus(next, rt.browserRevision),
      romDocuments: toBrowserSummaries(next.id, rt.browserRevision),
      activeDocId: next.id,
    });
    void hydrateAndSyncMaps(next.maps, next.romData, next.id, myDocSeq, myDefSeq);
    if (next.checksumStatus === null) {
      void get().verifyChecksum();
    }
  },

  closeActiveRom: async () => {
    clearMatrixCache();
    const activeId = get().activeDocId;
    if (activeId) {
      await get().closeRomDocument(activeId);
      return;
    }
    rt.docOpSeq += 1;
    rt.defOpSeq += 1;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.verifySeq += 1;
    set((s) => ({
      ...EMPTY_ROM_FIELDS,
      romRevision: s.romRevision + 1,
      workspaceRevision: s.workspaceRevision + 1,
    }));
  },

  renameRomDocument: async (docId, label) => {
    if (isDesktopApp()) {
      const summary = await bridgeRenameRomDocument(docId, label);
      if (summary) {
        set({
          romDocuments: summary.documents,
        });
      }
      return;
    }
    const slot = rt.browserDocs.find((d) => d.id === docId);
    if (!slot) return;
    slot.label = label.trim() || slot.label;
    set((s) => ({
      romDocuments: toBrowserSummaries(s.activeDocId, s.romRevision),
    }));
  },

  refreshRomSession: async () => {
    if (!isDesktopApp()) return;
    clearMatrixCache();
    const myDocSeq = rt.docOpSeq;
    const summary = await bridgeGetRomSessionSummary();
    if (myDocSeq !== rt.docOpSeq || !summary) return;
    const curState = get();
    const docChangedBefore = summary.active_doc_id !== curState.activeDocId;
    let backendMaps: MapDef[] | null = null;
    if (
      summary.map_count > 0 &&
      (docChangedBefore || curState.maps.length === 0 || curState.maps.length !== summary.map_count)
    ) {
      backendMaps = await bridgeGetWorkspaceMaps();
      if (myDocSeq !== rt.docOpSeq) return;
    }
    const savedMeta =
      docChangedBefore && summary.active_doc_id
        ? desktopDocMeta.get(summary.active_doc_id)
        : undefined;
    set((s) => {
      const sameDoc = summary.active_doc_id === s.activeDocId;
      const sameHash =
        Boolean(summary.hashes?.sha256) && summary.hashes?.sha256 === s.hashes?.sha256;
      const preserveChecksum = sameDoc && sameHash;
      const nextMaps =
        backendMaps && backendMaps.length > 0 && (!sameDoc || s.maps.length !== summary.map_count)
          ? backendMaps
          : !sameDoc && savedMeta
            ? savedMeta.maps
            : s.maps;
      return {
        ...applySessionSummaryState(
          summary,
          sameDoc ? s.selectedMapId : savedMeta?.selectedMapId ?? nextMaps[0]?.id ?? null
        ),
        maps: nextMaps,
        ...(preserveChecksum
          ? {
              checksumStatus: s.checksumStatus,
              checksumAlgorithmId: s.checksumAlgorithmId,
              checksumAlgorithmName: s.checksumAlgorithmName,
              checksumNotice: s.checksumNotice,
              checksumCoverage: s.checksumCoverage,
              flasherMayBeRequired: s.flasherMayBeRequired,
            }
          : !sameDoc && savedMeta
            ? buildSavedDesktopMetaPatch(savedMeta)
            : {
                checksumStatus: null,
                checksumAlgorithmId: null,
                checksumAlgorithmName: null,
                checksumNotice: null,
                checksumCoverage: 'unverified' as const,
                flasherMayBeRequired: false,
              }),
        romRevision: sameDoc && sameHash ? s.romRevision : s.romRevision + 1,
      };
    });
  },

  addCoupledLink: (masterMapId, slaveMapId, mode) => {
    const state = get();
    const master = state.maps.find((m) => m.id === masterMapId);
    const slave = state.maps.find((m) => m.id === slaveMapId);
    if (!master || !slave || !isEligibleCoupledSlave(master, slave)) return;
    const id = `${masterMapId}=>${slaveMapId}`;
    const filtered = state.coupledLinks.filter((l) => l.id !== id);
    const nextLinks: CoupledLink[] = [...filtered, { id, masterMapId, slaveMapId, mode }];
    const slot = getActiveBrowserSlot(state.activeDocId);
    if (slot) slot.coupledLinks = nextLinks;
    set({ coupledLinks: nextLinks });
    if (isDesktopApp()) saveDesktopDocMeta(get());
  },

  removeCoupledLink: (linkId) => {
    const state = get();
    const nextLinks = state.coupledLinks.filter((l) => l.id !== linkId);
    const slot = getActiveBrowserSlot(state.activeDocId);
    if (slot) slot.coupledLinks = nextLinks;
    set({ coupledLinks: nextLinks });
    if (isDesktopApp()) saveDesktopDocMeta(get());
  },

  commitProjectSnapshot: async (message) => {
    const trimmed = message.trim();
    if (!trimmed) return null;
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return null;
      const state = get();
      if (isDesktopApp()) {
        const res = await bridgeProjectCommitSnapshot(trimmed);
        if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return null;
        set({ projectCommits: res.commits });
        saveDesktopDocMeta(get());
        return res.commit;
      }
      if (!state.romData || !state.originalRomData) return null;
      const slot = getActiveBrowserSlot(targetDocId);
      const prevCommits = slot?.projectCommits ?? [];
      const { commits, summary } = commitBrowserProjectSnapshot(
        state.originalRomData,
        state.romData,
        prevCommits,
        trimmed
      );
      if (slot) slot.projectCommits = commits;
      set({ projectCommits: summarizeProjectCommits(commits) });
      return summary;
    });
  },

  checkoutProjectSnapshot: async (commitId) => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      if (isDesktopApp()) {
        const res = await bridgeProjectCheckoutSnapshot(commitId);
        if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const [refreshed, nextRaw] = selectedMap
          ? await Promise.all([
              bridgeExtractMapMatrix(selectedMap, null),
              bridgeExtractMapRawMatrix(selectedMap, null),
            ])
          : [undefined, undefined];
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: res.hashes,
          undoStatus: res.undo,
          projectCommits: res.commits,
          checksumStatus: null,
          checksumNotice: null,
          romRevision: s.romRevision + 1,
          ...(refreshed !== undefined && selectedMap && s.selectedMapId === selectedMap.id
            ? { activeMatrix: refreshed, rawMatrix: nextRaw ?? null }
            : {}),
        }));
        saveDesktopDocMeta(get());
        void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        void get().verifyChecksum();
        return true;
      }

      if (!state.romData || !state.originalRomData) return false;
      const slot = getActiveBrowserSlot(targetDocId);
      const commits = slot?.projectCommits ?? [];
      const nextRom = reconstructRomAtCommit(state.originalRomData, commits, commitId);
      const patches = diffByteSlices(state.romData, nextRom);
      const hashes = computeHashesLocal(nextRom);
      rt.browserRevision += 1;
      if (slot && patches.length > 0) {
        pushBrowserUndo(
          slot,
          commitId === 0 ? 'Checkout Original Baseline' : `Checkout Snapshot #${commitId}`,
          patches
        );
        slot.romData = nextRom;
        slot.hashes = hashes;
      }
      if (slot) {
        slot.checksumStatus = null;
        slot.checksumNotice = null;
      }
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const nextMatrix = selectedMap
        ? extractMatrixFromRom(nextRom, selectedMap, state.maps)
        : state.activeMatrix;
      const nextRaw = selectedMap
        ? extractRawMatrixFromRom(nextRom, selectedMap)
        : state.rawMatrix;
      set({
        romData: nextRom,
        hashes,
        checksumStatus: null,
        checksumNotice: null,
        romRevision: rt.browserRevision,
        undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
        activeMatrix: nextMatrix,
        rawMatrix: nextRaw,
      });
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      void get().verifyChecksum();
      return true;
    });
  },

  exportKiviProject: async () => {
    const state = get();
    if (!state.romLoaded && !state.romData) return null;
    const activeDoc = state.romDocuments.find((d) => d.id === state.activeDocId);
    const label = activeDoc?.label ?? 'Project ROM';
    if (isDesktopApp()) {
      return await bridgeExportKiviProjectBundle(
        label,
        serializeCoupledLinks(state.coupledLinks)
      );
    }
    if (!state.romData || !state.originalRomData) return null;
    const slot = getActiveBrowserSlot(state.activeDocId);
    return buildKiviProjectBundleJson({
      romLabel: label,
      baseAddress: state.romBaseAddress,
      originalRom: state.originalRomData,
      currentRom: state.romData,
      commits: slot?.projectCommits ?? [],
      maps: state.maps,
      coupledLinks: state.coupledLinks,
      xdfMeta: buildKiviProjectXdfMeta(state),
    });
  },

  importKiviProject: async (jsonStr) => {
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;

    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      const res = await bridgeImportKiviProjectBundle(jsonStr);
      if (!res || myDocSeq !== rt.docOpSeq) return false;
      const links = deserializeCoupledLinks(res.coupled_links);
      const nextSelected = res.maps[0]?.id ?? null;
      const xdfFields = extractXdfPayloadFields(res.xdf_details);
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...applySessionSummaryState(res.session, nextSelected),
        maps: res.maps,
        ...xdfFields,
        coupledLinks: links,
        projectCommits: res.commits,
        romRevision: s.romRevision + 1,
      }));
      saveDesktopDocMeta(get());
      await hydrateAndSyncMaps(res.maps, null, res.session.active_doc_id, myDocSeq);
      return true;
    }

    const parsed = parseKiviProjectBundleJson(jsonStr);
    const xdfMeta = parsed.xdfMeta;
    const hashes = computeHashesLocal(parsed.currentRom);
    rt.browserRevision += 1;
    rt.browserDocSeq += 1;
    const id = `rom-${rt.browserDocSeq}`;
    const extMeta = extractExtendedXdfMeta(xdfMeta);
    const slot: BrowserDocSlot = {
      id,
      label: parsed.romLabel,
      filePath: null,
      romData: parsed.currentRom,
      originalRomData: parsed.originalRom,
      hashes,
      maps: parsed.maps,
      xdfPatches: xdfMeta?.xdfPatches ?? [],
      xdfChecksums: xdfMeta?.xdfChecksums ?? [],
      xdfFunctions: xdfMeta?.xdfFunctions ?? [],
      ...extMeta,
      selectedMapId: parsed.maps[0]?.id ?? null,
      baseAddress: parsed.baseAddress,
      checksumStatus: null,
      checksumAlgorithmId: null,
      checksumAlgorithmName: null,
      checksumNotice: null,
      checksumCoverage: 'unverified',
      flasherMayBeRequired: false,
      verificationVerdict: null,
      memoryMap: null,
      undoStack: [],
      redoStack: [],
      coupledLinks: parsed.coupledLinks,
      projectCommits: parsed.commits,
    };
    rt.browserDocs = [...rt.browserDocs, slot];
    set({
      ...EMPTY_ROM_FIELDS,
      maps: slot.maps,
      xdfPatches: slot.xdfPatches,
      xdfChecksums: slot.xdfChecksums,
      xdfFunctions: slot.xdfFunctions,
      ...extMeta,
      selectedMapId: slot.selectedMapId,
      romLoaded: true,
      romSize: slot.romData.length,
      romData: slot.romData,
      originalRomData: slot.originalRomData,
      hashes,
      romBaseAddress: slot.baseAddress,
      coupledLinks: slot.coupledLinks,
      projectCommits: summarizeProjectCommits(slot.projectCommits),
      romRevision: rt.browserRevision,
      workspaceRevision: rt.browserRevision,
      undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
      romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
      activeDocId: slot.id,
    });
    await hydrateAndSyncMaps(slot.maps, slot.romData, slot.id, myDocSeq);
    return true;
  },

  extractMapFromDocument: async (docId, mapDef) => {
    if (isDesktopApp()) {
      const mat = await bridgeExtractMapFromDocument(docId, mapDef);
      if (mat) return mat;
      throw new Error(`Unable to extract map from document ${docId}`);
    }
    const slot = rt.browserDocs.find((d) => d.id === docId);
    if (!slot) {
      throw new Error(`ROM document not found: ${docId}`);
    }
    return extractMatrixFromRom(slot.romData, mapDef, get().maps);
  },

  copyMapCellsFromDocument: async (sourceDocId, sourceMap, targetMap, cells, label) => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      if (isDesktopApp()) {
        const outcome = await bridgeCopyMapCellsFromDocument(
          sourceDocId,
          sourceMap,
          targetMap,
          cells ?? null,
          label
        );
        if (!outcome || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const [refreshed, nextRaw] =
          get().selectedMapId === targetMap.id
            ? await Promise.all([
                bridgeExtractMapMatrix(targetMap, null),
                bridgeExtractMapRawMatrix(targetMap, null),
              ])
            : [undefined, undefined];
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          checksumNotice: null,
          romRevision: s.romRevision + 1,
          ...(refreshed !== undefined && s.selectedMapId === targetMap.id
            ? { activeMatrix: refreshed, rawMatrix: nextRaw ?? null }
            : {}),
        }));
        saveDesktopDocMeta(get());
        void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        void get().verifyChecksum();
        return true;
      }

      const sourceSlot = rt.browserDocs.find((d) => d.id === sourceDocId);
      const activeSlot = getActiveBrowserSlot(targetDocId);
      if (!sourceSlot || !state.romData) return false;
      const sourceMat = extractMatrixFromRom(sourceSlot.romData, sourceMap, state.maps);
      const coords: Array<[number, number]> =
        cells && cells.length > 0
          ? cells
          : Array.from({ length: targetMap.rows }, (_, r) =>
              Array.from({ length: targetMap.cols }, (__, c): [number, number] => [r, c])
            ).flat();
      const edits: CellWriteInput[] = coords
        .filter(([r, c]) => r >= 0 && r < targetMap.rows && c >= 0 && c < targetMap.cols)
        .map(([r, c]) => ({ row: r, col: c, value: sourceMat[r][c] }));
      if (edits.length === 0) return false;

      const nextRom = writeCellsToRom(state.romData, targetMap, edits, state.maps);
      const patches = diffByteSlices(state.romData, nextRom);
      const hashes = computeHashesLocal(nextRom);
      const nextActive = extractMatrixFromRom(nextRom, targetMap, state.maps);
      const nextRaw = extractRawMatrixFromRom(nextRom, targetMap);
      rt.browserRevision += 1;
      if (activeSlot && patches.length > 0) {
        pushBrowserUndo(
          activeSlot,
          label ?? `Copy ${targetMap.name} from ${sourceSlot.label}`,
          patches
        );
        activeSlot.romData = nextRom;
        activeSlot.hashes = hashes;
      }
      if (activeSlot) {
        activeSlot.checksumStatus = null;
        activeSlot.checksumNotice = null;
      }
      set((s) => ({
        romData: nextRom,
        hashes,
        checksumStatus: null,
        checksumNotice: null,
        romRevision: rt.browserRevision,
        undoStatus: toBrowserUndoStatus(activeSlot, rt.browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
        ...(s.selectedMapId === targetMap.id
          ? { activeMatrix: nextActive, rawMatrix: nextRaw }
          : {}),
      }));
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      void get().verifyChecksum();
      return true;
    });
  },

  importSmartFiles: async (files) => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;
    const stateBefore = get();
    const outcome = await bridgeImportFilesBatchSmart(files, {
      activeRom: stateBefore.romData,
      existingMaps: stateBefore.maps,
    });

    if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
      return outcome;
    }

    const xdfPayloadSource = outcome.xdf_details ?? outcome.localXdfMeta;
    const smartXdfFields = xdfPayloadSource
      ? extractXdfPayloadFields(
          xdfPayloadSource,
          outcome.signature_match ?? xdfPayloadSource.signature_match ?? null
        )
      : outcome.signature_match !== undefined
        ? { xdfSignatureMatch: outcome.signature_match }
        : {};

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
        return outcome;
      }

      if (isDesktopApp()) {
        const myDocSeq = ++rt.docOpSeq;
        const myDefSeq = ++rt.defOpSeq;
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        rt.verifySeq += 1;
        const selectedId =
          outcome.maps.length > 0 ? outcome.maps[0].id : get().selectedMapId;
        const importedChecksums = Boolean(
          xdfPayloadSource?.checksums && xdfPayloadSource.checksums.length > 0
        );
        const shouldResetChecksum =
          !outcome.loaded_rom && !outcome.loaded_project && importedChecksums;
        set((s) => ({
          ...(outcome.loaded_rom || outcome.loaded_project ? EMPTY_ROM_FIELDS : {}),
          ...applySessionSummaryState(outcome.session, selectedId),
          maps: outcome.loaded_definitions || outcome.loaded_project || outcome.maps.length > 0 ? outcome.maps : s.maps,
          ...smartXdfFields,
          ...(shouldResetChecksum ? { checksumStatus: null, checksumNotice: null } : {}),
          verificationVerdict: outcome.verification ?? s.verificationVerdict,
          romRevision: s.romRevision + 1,
          mapsRevision: s.mapsRevision + (outcome.loaded_definitions ? 1 : 0),
          workspaceRevision: outcome.session.workspace_revision ?? s.workspaceRevision + 1,
        }));
        saveDesktopDocMeta(get());
        void hydrateAndSyncMaps(get().maps, null, outcome.session.active_doc_id, myDocSeq, myDefSeq);
        if (shouldResetChecksum) {
          void get().verifyChecksum();
        }
        void get().refreshSafetyOverview();
        return outcome;
      }

      if (outcome.loaded_project && outcome.localProjectJson) {
        await get().importKiviProject(outcome.localProjectJson);
        if (rt.docOpSeq !== targetDocSeq + 1) return outcome;
        if (outcome.verification) {
          set({ verificationVerdict: outcome.verification });
        }
        await get().refreshSafetyOverview();
        return outcome;
      }

      let expectedDocSeq = targetDocSeq;
      if (outcome.loaded_rom && outcome.localRomBytes) {
        const romName =
          files.find((f) => {
            const ins = outcome.inspections.find((i) => i.file_name === f.file_name);
            return ins?.category === 'rom';
          })?.file_name ?? 'Imported ROM';
        expectedDocSeq = targetDocSeq + 1;
        if (get().romDocuments.length > 0) {
          await get().openRomDocument(outcome.localRomBytes, { label: romName });
        } else {
          await get().loadRomBuffer(outcome.localRomBytes, undefined, { label: romName });
        }
        if (rt.docOpSeq !== expectedDocSeq) return outcome;
      }

      const activeDocId = get().activeDocId;
      if (outcome.loaded_definitions && !outcome.awaiting_confirmation) {
        const myDocSeq = rt.docOpSeq;
        const myDefSeq = ++rt.defOpSeq;
        const romBytes = get().romData;
        const slot = getActiveBrowserSlot(activeDocId);
        const mergedMaps = mergePreservingNonDefinitionMaps(outcome.maps, get().maps);
        const localXdfPatches = outcome.localXdfMeta?.patches;
        const localXdfChecksums = outcome.localXdfMeta?.checksums;
        const localXdfFunctions = outcome.localXdfMeta?.functions;
        const importedBrowserChecksums = Boolean(localXdfChecksums && localXdfChecksums.length > 0);
        if (slot) {
          slot.maps = mergedMaps;
          slot.selectedMapId = outcome.maps[0]?.id ?? mergedMaps[0]?.id ?? null;
          slot.verificationVerdict = outcome.verification;
          if (localXdfPatches) slot.xdfPatches = localXdfPatches;
          if (localXdfChecksums) slot.xdfChecksums = localXdfChecksums;
          if (localXdfFunctions) slot.xdfFunctions = localXdfFunctions;
          Object.assign(slot, smartXdfFields);
          if (importedBrowserChecksums) {
            slot.checksumStatus = null;
            slot.checksumNotice = null;
          }
        }
        set((s) => ({
          maps: mergedMaps,
          selectedMapId: outcome.maps[0]?.id ?? s.selectedMapId,
          verificationVerdict: outcome.verification,
          ...(localXdfPatches ? { xdfPatches: localXdfPatches } : {}),
          ...(localXdfChecksums ? { xdfChecksums: localXdfChecksums } : {}),
          ...(localXdfFunctions ? { xdfFunctions: localXdfFunctions } : {}),
          ...smartXdfFields,
          ...(importedBrowserChecksums ? { checksumStatus: null, checksumNotice: null } : {}),
          mapsRevision: s.mapsRevision + 1,
          workspaceRevision: s.workspaceRevision + 1,
          activeMatrix: null,
          baseMatrix: null,
          rawMatrix: null,
        }));
        await hydrateAndSyncMaps(mergedMaps, romBytes, activeDocId, myDocSeq, myDefSeq);
        if (rt.docOpSeq !== myDocSeq || get().activeDocId !== activeDocId) {
          return outcome;
        }
        if (importedBrowserChecksums && (romBytes || get().romLoaded)) {
          void get().verifyChecksum();
        }
      } else if (outcome.verification || outcome.signature_match !== undefined) {
        set((s) => ({
          verificationVerdict: outcome.verification ?? s.verificationVerdict,
          ...(outcome.signature_match !== undefined
            ? { xdfSignatureMatch: outcome.signature_match }
            : {}),
        }));
      }

      if (rt.docOpSeq !== expectedDocSeq || get().activeDocId !== activeDocId) {
        return outcome;
      }
      await get().refreshSafetyOverview();
      return outcome;
    });
  },

  verifyWorkspaceDefinitions: async () => {
    const mySeq = ++rt.verifySeq;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = rt.defOpSeq;
    const myDocId = get().activeDocId;
    const state = get();
    if (!state.romLoaded && !state.romData) return null;
    const verdict = await bridgeVerifyWorkspaceDefinitions(state.romData, state.maps);
    if (
      mySeq !== rt.verifySeq ||
      myDocSeq !== rt.docOpSeq ||
      myDefSeq !== rt.defOpSeq ||
      get().activeDocId !== myDocId
    ) {
      return null;
    }
    const slot = getActiveBrowserSlot(myDocId);
    if (slot) slot.verificationVerdict = verdict;
    set({ verificationVerdict: verdict });
    if (isDesktopApp()) saveDesktopDocMeta(get());
    return verdict;
  },

  refreshSafetyOverview: async () => {
    const mySeq = ++rt.verifySeq;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = rt.defOpSeq;
    const myDocId = get().activeDocId;
    const state = get();
    if (!state.romLoaded && !state.romData) return;

    const overview = await bridgeGetWorkspaceSafetyOverview(state.romData, state.maps);
    if (
      !overview ||
      mySeq !== rt.verifySeq ||
      myDocSeq !== rt.docOpSeq ||
      myDefSeq !== rt.defOpSeq ||
      get().activeDocId !== myDocId
    ) {
      return;
    }
    const memMap =
      overview.memory_map ??
      (await bridgeAnalyzeWorkspaceMemoryMap(myDocId, get().romData, get().maps));
    if (mySeq !== rt.verifySeq || myDocSeq !== rt.docOpSeq || get().activeDocId !== myDocId) return;

    const slot = getActiveBrowserSlot(myDocId);
    if (slot) {
      slot.verificationVerdict = overview.verification;
      slot.memoryMap = memMap;
      slot.checksumCoverage = overview.checksum_coverage;
      slot.flasherMayBeRequired = overview.flasher_may_be_required;
    }
    set((s) => ({
      verificationVerdict: overview.verification ?? s.verificationVerdict,
      memoryMap: memMap,
      checksumCoverage:
        overview.checksum_coverage === 'unverified' &&
        s.xdfChecksums.length > 0 &&
        s.checksumAlgorithmId === 'xdf_checksum' &&
        s.checksumStatus === 'valid'
          ? 'full'
          : overview.checksum_coverage,
      flasherMayBeRequired: overview.flasher_may_be_required,
      ...(overview.revisions.workspace_revision > 0
        ? {
            workspaceRevision: overview.revisions.workspace_revision,
            mapsRevision: overview.revisions.maps_revision,
          }
        : {}),
    }));
    if (isDesktopApp()) saveDesktopDocMeta(get());
  },

  };
}
