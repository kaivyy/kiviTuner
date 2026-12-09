import type { BinaryHashes, MapDef } from '../../types/kivi.ts';
import { useWorkspaceTabsStore } from '../useWorkspaceTabsStore.ts';
import {
  isDesktopApp,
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
  bridgeGetUndoStatus,
  computeHashesLocal,
  type CellWriteInput,
  type RomSessionSummary,
  type UndoStatus,
} from '../../lib/bridge/windowBridge.ts';
import {
  bridgeProjectCommitSnapshot,
  bridgeProjectCheckoutSnapshot,
  bridgeRestoreSavepoint,
  bridgeExportKiviProjectBundle,
  bridgeImportKiviProjectBundle,
} from '../../lib/bridge/projectBridge.ts';
import {
  bridgeGetBlindCandidateReviews,
  bridgeSetBlindCandidateReviewStatus,
} from '../../lib/bridge/scannerV3Bridge.ts';
import {
  buildBlindReviewInput,
  normalizeBlindReviewList,
  upsertLocalBlindReview,
} from '../../lib/blindReviewModel.ts';
import { isEligibleCoupledSlave, type CoupledLink } from '../../lib/coupledMaps.ts';
import {
  buildKiviProjectBundleJson,
  commitBrowserProjectSnapshot,
  deserializeCoupledLinks,
  parseKiviProjectBundleJson,
  reconstructRomAtCommit,
  serializeCoupledLinks,
  summarizeProjectCommits,
  type ProjectCommitSummary,
} from '../../lib/kiviProject.ts';
import {
  extractMatrixFromRom,
  writeCellsToRom,
} from '../../lib/matrixRom.ts';
import {
  bridgeAnalyzeWorkspaceMemoryMap,
  bridgeGetWorkspaceSafetyOverview,
  bridgeImportFilesBatchSmart,
  bridgeVerifyWorkspaceDefinitions,
  extractOutcomeCompatibilityReport,
} from '../../lib/smartImport.ts';
import { extractMatrixWithStockForMap, extractStatusAndRawForMap } from './mapCellEditsSlice.ts';
import {
  EMPTY_ROM_FIELDS,
  EMPTY_XDF_EXTENDED_META,
  applySessionSummaryState,
  assertWritableMap,
  buildKiviProjectXdfMeta,
  clearMatrixCache,
  desktopDocMeta,
  diffByteSlices,
  enqueueWrite,
  extractExtendedXdfMeta,
  extractXdfPayloadFields,
  flushWriteQueue,
  getActiveBrowserSlot,
  mergePreservingNonDefinitionMaps,
  nextMonotonicWorkspaceRevision,
  pushBrowserUndo,
  recordRecentRom,
  rt,
  saveDesktopDocMeta,
  syncActiveRomDocumentSummary,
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
    compatibilityReport: savedMeta?.compatibilityReport ?? null,
    mapConfirmations: savedMeta?.mapConfirmations ?? null,
    memoryMap: savedMeta?.memoryMap ?? null,
    coupledLinks: savedMeta?.coupledLinks ?? [],
    projectCommits: savedMeta?.projectCommits ?? [],
    blindReviews: normalizeBlindReviewList(savedMeta?.blindReviews ?? []),
    generatedDefinitionDraft: savedMeta?.generatedDefinitionDraft ?? null,
  };
}

export function createSessionAndProjectSlice(
  set: StoreSet,
  get: StoreGet,
  hydrateAndSyncMaps: HydrateAndSyncFn
): Partial<MapStoreState> {
  const syncDesktopBlindReviews = (
    expectedDocId: string | null | undefined,
    expectedDocSeq: number
  ) => {
    if (!expectedDocId || !isDesktopApp()) return;
    void bridgeGetBlindCandidateReviews()
      .then((reviews) => {
        if (
          !reviews ||
          rt.docOpSeq !== expectedDocSeq ||
          get().activeDocId !== expectedDocId
        ) {
          return;
        }
        set({
          blindReviews: normalizeBlindReviewList(reviews),
          blindReviewSyncError: null,
        });
        saveDesktopDocMeta(get());
      })
      .catch((err) => {
        if (rt.docOpSeq !== expectedDocSeq || get().activeDocId !== expectedDocId) {
          return;
        }
        const message = err instanceof Error ? err.message : String(err);
        console.warn('Failed to synchronize desktop blind candidate reviews:', message);
        set({ blindReviewSyncError: message });
      });
  };

  const applyDesktopRestoredSnapshotState = async (
    hashes: BinaryHashes,
    undoStatus: UndoStatus,
    commits: ProjectCommitSummary[] | undefined,
    targetDocId: string | null,
    targetDocSeq: number,
    sessionSummary?: RomSessionSummary | null
  ): Promise<boolean> => {
    rt.extractSeq += 1;
    clearMatrixCache();
    const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
    const refreshedSnap = selectedMap
      ? await extractStatusAndRawForMap(selectedMap, null, get().maps, true)
      : undefined;
    if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
    rt.checksumSeq += 1;
    set((s) => ({
      hashes,
      undoStatus,
      romDocuments:
        sessionSummary?.documents ??
        syncActiveRomDocumentSummary(s.romDocuments, targetDocId, hashes, undoStatus),
      ...(commits ? { projectCommits: commits } : {}),
      checksumStatus: null,
      checksumNotice: null,
      romRevision: sessionSummary?.rom_revision ?? s.romRevision + 1,
      workspaceRevision: nextMonotonicWorkspaceRevision(
        s.workspaceRevision,
        sessionSummary?.workspace_revision
      ),
      ...(refreshedSnap && selectedMap && s.selectedMapId === selectedMap.id
        ? {
            activeMatrix: refreshedSnap.activeMatrix,
            engineeringMatrix: refreshedSnap.engineeringMatrix,
            rawMatrix: refreshedSnap.rawMatrix,
            matrixFailedCells: refreshedSnap.matrixFailedCells,
            matrixConversionError: refreshedSnap.matrixConversionError,
          }
        : {}),
    }));
    saveDesktopDocMeta(get());
    void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
    void get().verifyChecksum();
    return true;
  };

  const resolveAuthoritativeDesktopMaps = async (
    summary: RomSessionSummary,
    savedMeta: ReturnType<typeof desktopDocMeta.get>,
    expectedDocSeq: number
  ): Promise<MapDef[] | null> => {
    const savedMaps = savedMeta?.maps ?? [];
    if (summary.map_count === 0) return savedMaps;
    if (savedMaps.length === summary.map_count && savedMaps.length > 0) {
      return savedMaps;
    }
    try {
      const backendMaps = await bridgeGetWorkspaceMaps();
      if (expectedDocSeq !== rt.docOpSeq) return null;
      return backendMaps && backendMaps.length > 0 ? backendMaps : savedMaps;
    } catch (err) {
      console.warn('Failed to fetch authoritative workspace maps for document switch:', err);
      return expectedDocSeq === rt.docOpSeq ? savedMaps : null;
    }
  };

  return {
  openRomDocument: async (data, meta) => {
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    rt.defOpSeq += 1;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.fixChecksumSeq += 1;
    rt.docListSeq += 1;
    rt.safetySeq += 1;
    rt.verifySeq += 1;
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      const summary = await bridgeOpenRomDocumentRaw(data, meta);
      if (myDocSeq !== rt.docOpSeq || !summary) return;
      const validIds = new Set(summary.documents.map((d) => d.id));
      for (const key of desktopDocMeta.keys()) {
        if (!validIds.has(key)) desktopDocMeta.delete(key);
      }
      const activeDoc = summary.documents.find((d) => d.id === summary.active_doc_id) ?? null;
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...applySessionSummaryState(summary, null, s.workspaceRevision),
        romRevision: summary.rom_revision ?? s.romRevision + 1,
        recentRoms: recordRecentRom(s.recentRoms, {
          label: meta?.label ?? activeDoc?.label ?? 'ROM',
          filePath: meta?.path ?? activeDoc?.file_path ?? null,
          size: summary.size,
          sha256: summary.hashes?.sha256 ?? activeDoc?.sha256 ?? '',
          loadedAt: Date.now(),
        }),
      }));
      useWorkspaceTabsStore.getState().syncActiveDocument(summary.active_doc_id ?? activeDoc?.id ?? null);
      void get().refreshSafetyOverview();
      return;
    }

    const hashes = computeHashesLocal(data);
    const snap = new Uint8Array(data);
    rt.browserRevision += 1;
    rt.hydrateSeq += 1;
    rt.browserDocSeq += 1;
    const id = meta?.docId ?? `rom-${rt.browserDocSeq}`;
    const label = meta?.label ?? `ROM ${rt.browserDocSeq}`;
    const slot: BrowserDocSlot = {
      id,
      label,
      filePath: meta?.path ?? null,
      romData: snap,
      originalRomData: snap,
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
      compatibilityReport: null,
      mapConfirmations: null,
      executionMode: 'browser_local_fallback',
      memoryMap: null,
      undoStack: [],
      redoStack: [],
      coupledLinks: [],
      projectCommits: [],
      blindReviews: [],
      generatedDefinitionDraft: null,
      baselineSha256: hashes.sha256,
    };
    rt.browserDocs = [...rt.browserDocs.filter((d) => d.id !== id), slot];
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
      recentRoms: recordRecentRom(s.recentRoms, {
        label,
        filePath: meta?.path ?? null,
        size: data.length,
        sha256: hashes.sha256,
        loadedAt: Date.now(),
      }),
    }));
    useWorkspaceTabsStore.getState().syncActiveDocument(slot.id);
    void get().refreshSafetyOverview();
  },

  openRomDocumentFile: async (path, meta) => {
    if (!isDesktopApp()) return false;
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    rt.defOpSeq += 1;
    rt.extractSeq += 1;
    rt.checksumSeq += 1;
    rt.fixChecksumSeq += 1;
    rt.docListSeq += 1;
    rt.safetySeq += 1;
    rt.verifySeq += 1;
    saveDesktopDocMeta(get());
    const summary = await bridgeOpenRomDocumentFile(path, meta);
    if (myDocSeq !== rt.docOpSeq || !summary) return false;
    const validIds = new Set(summary.documents.map((d) => d.id));
    for (const key of desktopDocMeta.keys()) {
      if (!validIds.has(key)) desktopDocMeta.delete(key);
    }
    const activeDoc = summary.documents.find((d) => d.id === summary.active_doc_id) ?? null;
    set((s) => ({
      ...EMPTY_ROM_FIELDS,
      ...applySessionSummaryState(summary, null, s.workspaceRevision),
      romRevision: summary.rom_revision ?? s.romRevision + 1,
      recentRoms: recordRecentRom(s.recentRoms, {
        label: meta?.label ?? activeDoc?.label ?? path.split(/[\\/]/).pop() ?? 'ROM',
        filePath: path,
        size: summary.size,
        sha256: summary.hashes?.sha256 ?? activeDoc?.sha256 ?? '',
        loadedAt: Date.now(),
      }),
    }));
    useWorkspaceTabsStore.getState().syncActiveDocument(summary.active_doc_id ?? activeDoc?.id ?? null);
    void get().refreshSafetyOverview();
    return true;
  },

  switchRomDocument: async (docId) => {
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.hydrateSeq += 1;
    rt.checksumSeq += 1;
    rt.fixChecksumSeq += 1;
    rt.docListSeq += 1;
    rt.safetySeq += 1;
    rt.verifySeq += 1;
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      const summary = await bridgeSwitchRomDocument(docId);
      if (myDocSeq !== rt.docOpSeq || !summary) return;
      const savedMeta = summary.active_doc_id ? desktopDocMeta.get(summary.active_doc_id) : undefined;
      const resolvedMaps = await resolveAuthoritativeDesktopMaps(summary, savedMeta, myDocSeq);
      if (resolvedMaps === null || myDocSeq !== rt.docOpSeq) return;
      const metaPatch = buildSavedDesktopMetaPatch(savedMeta);
      const selectedId = savedMeta?.selectedMapId ?? resolvedMaps[0]?.id ?? null;
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...applySessionSummaryState(summary, selectedId, s.workspaceRevision),
        ...metaPatch,
        maps: resolvedMaps,
        romRevision: summary.rom_revision ?? s.romRevision + 1,
      }));
      saveDesktopDocMeta(get());
      useWorkspaceTabsStore.getState().syncActiveDocument(summary.active_doc_id ?? docId);
      if (resolvedMaps.length > 0) {
        void hydrateAndSyncMaps(resolvedMaps, null, summary.active_doc_id, myDocSeq, myDefSeq);
      }
      if (metaPatch.checksumStatus === null && summary.loaded) {
        void get().verifyChecksum();
      }
      void get().refreshSafetyOverview();
      syncDesktopBlindReviews(summary.active_doc_id, myDocSeq);
      return;
    }
    const prevSlot = getActiveBrowserSlot(get().activeDocId);
    if (prevSlot) {
      prevSlot.generatedDefinitionDraft = get().generatedDefinitionDraft;
      prevSlot.baselineSha256 = get().baselineRomSha256 ?? prevSlot.baselineSha256 ?? prevSlot.hashes.sha256;
    }
    const slot = rt.browserDocs.find((d) => d.id === docId);
    if (!slot) return;
    rt.browserRevision += 1;
    set((s) => ({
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
      compatibilityReport: slot.compatibilityReport,
      mapConfirmations: slot.mapConfirmations,
      executionMode: slot.executionMode,
      memoryMap: slot.memoryMap,
      coupledLinks: slot.coupledLinks,
      projectCommits: summarizeProjectCommits(slot.projectCommits),
      blindReviews: slot.blindReviews ?? [],
      generatedDefinitionDraft: slot.generatedDefinitionDraft ?? null,
      baselineRomSha256: slot.baselineSha256 ?? slot.hashes.sha256,
      romBaseAddress: slot.baseAddress,
      romRevision: rt.browserRevision,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
      undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
      romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
      activeDocId: slot.id,
    }));
    useWorkspaceTabsStore.getState().syncActiveDocument(slot.id);
    void hydrateAndSyncMaps(slot.maps, slot.romData, slot.id, myDocSeq, myDefSeq);
    if (slot.checksumStatus === null) {
      void get().verifyChecksum();
    }
    void get().refreshSafetyOverview();
  },

  closeRomDocument: async (docId) => {
    const activeBefore = get().activeDocId;
    const isClosingActive = activeBefore === docId;
    if (isDesktopApp()) {
      if (!isClosingActive) {
        const myListSeq = ++rt.docListSeq;
        const myDocSeq = rt.docOpSeq;
        const summary = await bridgeCloseRomDocument(docId);
        if (myListSeq !== rt.docListSeq || myDocSeq !== rt.docOpSeq || !summary) return;
        const validIds = new Set(summary.documents.map((d) => d.id));
        for (const key of desktopDocMeta.keys()) {
          if (!validIds.has(key)) desktopDocMeta.delete(key);
        }
        useWorkspaceTabsStore.getState().removeDocumentTabs(docId, summary.active_doc_id ?? null);
        if (summary.active_doc_id !== get().activeDocId) {
          await get().refreshRomSession();
          return;
        }
        set((s) => ({
          romDocuments: summary.documents,
          workspaceRevision: nextMonotonicWorkspaceRevision(
            s.workspaceRevision,
            summary.workspace_revision
          ),
        }));
        return;
      }
      clearMatrixCache();
      const myDocSeq = ++rt.docOpSeq;
      const myDefSeq = ++rt.defOpSeq;
      rt.extractSeq += 1;
      rt.hydrateSeq += 1;
      rt.checksumSeq += 1;
      rt.fixChecksumSeq += 1;
      rt.docListSeq += 1;
      rt.safetySeq += 1;
      rt.verifySeq += 1;
      const summary = await bridgeCloseRomDocument(docId);
      if (myDocSeq !== rt.docOpSeq || !summary) return;
      const validIds = new Set(summary.documents.map((d) => d.id));
      for (const key of desktopDocMeta.keys()) {
        if (!validIds.has(key)) desktopDocMeta.delete(key);
      }
      const savedMeta = summary.active_doc_id ? desktopDocMeta.get(summary.active_doc_id) : undefined;
      const resolvedMaps = await resolveAuthoritativeDesktopMaps(summary, savedMeta, myDocSeq);
      if (resolvedMaps === null || myDocSeq !== rt.docOpSeq) return;
      const metaPatch = buildSavedDesktopMetaPatch(savedMeta);
      const selectedId = savedMeta?.selectedMapId ?? resolvedMaps[0]?.id ?? null;
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...metaPatch,
        ...applySessionSummaryState(summary, selectedId, s.workspaceRevision),
        checksumStatus: metaPatch.checksumStatus ?? null,
        checksumAlgorithmId: metaPatch.checksumAlgorithmId ?? null,
        checksumAlgorithmName: metaPatch.checksumAlgorithmName ?? null,
        checksumNotice: metaPatch.checksumNotice ?? null,
        checksumCoverage: metaPatch.checksumCoverage ?? 'unverified',
        flasherMayBeRequired: metaPatch.flasherMayBeRequired ?? false,
        maps: resolvedMaps,
        romRevision: summary.rom_revision ?? s.romRevision + 1,
      }));
      saveDesktopDocMeta(get());
      useWorkspaceTabsStore.getState().removeDocumentTabs(docId, summary.active_doc_id ?? null);
      if (resolvedMaps.length > 0) {
        void hydrateAndSyncMaps(resolvedMaps, null, summary.active_doc_id, myDocSeq, myDefSeq);
      }
      if (metaPatch.checksumStatus === null && summary.loaded) {
        void get().verifyChecksum();
      }
      if (summary.loaded) {
        void get().refreshSafetyOverview();
      }
      syncDesktopBlindReviews(summary.active_doc_id, myDocSeq);
      return;
    }

    rt.browserDocs = rt.browserDocs.filter((d) => d.id !== docId);
    rt.browserRevision += 1;
    if (!isClosingActive) {
      set((s) => ({
        romDocuments: toBrowserSummaries(activeBefore, rt.browserRevision),
        workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
      }));
      useWorkspaceTabsStore.getState().removeDocumentTabs(docId, activeBefore);
      return;
    }
    clearMatrixCache();
    const myDocSeq = ++rt.docOpSeq;
    const myDefSeq = ++rt.defOpSeq;
    rt.extractSeq += 1;
    rt.hydrateSeq += 1;
    rt.checksumSeq += 1;
    rt.fixChecksumSeq += 1;
    rt.docListSeq += 1;
    rt.safetySeq += 1;
    rt.verifySeq += 1;
    if (rt.browserDocs.length === 0) {
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        romRevision: rt.browserRevision,
        workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
      }));
      useWorkspaceTabsStore.getState().removeDocumentTabs(docId, null);
      return;
    }
    const next = rt.browserDocs[rt.browserDocs.length - 1];
    set((s) => ({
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
      compatibilityReport: next.compatibilityReport,
      mapConfirmations: next.mapConfirmations,
      executionMode: next.executionMode,
      memoryMap: next.memoryMap,
      coupledLinks: next.coupledLinks,
      projectCommits: summarizeProjectCommits(next.projectCommits),
      blindReviews: next.blindReviews ?? [],
      generatedDefinitionDraft: next.generatedDefinitionDraft ?? null,
      baselineRomSha256: next.baselineSha256 ?? next.hashes.sha256,
      romRevision: rt.browserRevision,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
      undoStatus: toBrowserUndoStatus(next, rt.browserRevision),
      romDocuments: toBrowserSummaries(next.id, rt.browserRevision),
      activeDocId: next.id,
    }));
    useWorkspaceTabsStore.getState().removeDocumentTabs(docId, next.id);
    void hydrateAndSyncMaps(next.maps, next.romData, next.id, myDocSeq, myDefSeq);
    if (next.checksumStatus === null) {
      void get().verifyChecksum();
    }
    void get().refreshSafetyOverview();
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
    rt.fixChecksumSeq += 1;
    rt.docListSeq += 1;
    rt.safetySeq += 1;
    rt.verifySeq += 1;
    set((s) => ({
      ...EMPTY_ROM_FIELDS,
      romRevision: s.romRevision + 1,
      workspaceRevision: s.workspaceRevision + 1,
    }));
    useWorkspaceTabsStore.getState().syncActiveDocument(null);
  },

  renameRomDocument: async (docId, label) => {
    if (isDesktopApp()) {
      const myListSeq = ++rt.docListSeq;
      const myDocSeq = rt.docOpSeq;
      const summary = await bridgeRenameRomDocument(docId, label);
      if (summary && myListSeq === rt.docListSeq && myDocSeq === rt.docOpSeq) {
        set((s) => ({
          romDocuments: summary.documents,
          workspaceRevision: nextMonotonicWorkspaceRevision(
            s.workspaceRevision,
            summary.workspace_revision
          ),
        }));
      }
      return;
    }
    const prevSlot = getActiveBrowserSlot(get().activeDocId);
    if (prevSlot) {
      prevSlot.generatedDefinitionDraft = get().generatedDefinitionDraft;
      prevSlot.baselineSha256 = get().baselineRomSha256 ?? prevSlot.baselineSha256 ?? prevSlot.hashes.sha256;
    }
    const slot = rt.browserDocs.find((d) => d.id === docId);
    if (!slot) return;
    slot.label = label.trim() || slot.label;
    set((s) => ({
      romDocuments: toBrowserSummaries(s.activeDocId, s.romRevision),
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
    }));
  },

  refreshRomSession: async () => {
    if (!isDesktopApp()) return;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = rt.defOpSeq;
    const summary = await bridgeGetRomSessionSummary();
    if (myDocSeq !== rt.docOpSeq || myDefSeq !== rt.defOpSeq || !summary) return;
    const curState = get();
    if (
      summary.active_doc_id === curState.activeDocId &&
      summary.rom_revision !== undefined &&
      summary.rom_revision < curState.romRevision
    ) {
      return;
    }
    const validIds = new Set(summary.documents.map((d) => d.id));
    for (const key of desktopDocMeta.keys()) {
      if (!validIds.has(key)) desktopDocMeta.delete(key);
    }
    const docChangedBefore = summary.active_doc_id !== curState.activeDocId;
    if (docChangedBefore) {
      saveDesktopDocMeta(curState);
    }
    const hashChangedBefore =
      Boolean(summary.hashes?.sha256) && summary.hashes?.sha256 !== curState.hashes?.sha256;
    if (docChangedBefore || hashChangedBefore) {
      clearMatrixCache();
    }
    let backendMaps: MapDef[] | null = null;
    if (
      summary.map_count > 0 &&
      (docChangedBefore || curState.maps.length === 0 || curState.maps.length !== summary.map_count)
    ) {
      try {
        backendMaps = await bridgeGetWorkspaceMaps();
      } catch (err) {
        console.warn('Failed to refresh workspace maps from desktop backend:', err);
      }
      if (myDocSeq !== rt.docOpSeq || myDefSeq !== rt.defOpSeq) return;
    }
    const savedMeta =
      docChangedBefore && summary.active_doc_id
        ? desktopDocMeta.get(summary.active_doc_id)
        : undefined;
    const sameDoc = summary.active_doc_id === get().activeDocId;
    const resolvedMaps =
      summary.map_count === 0
        ? []
        : backendMaps && backendMaps.length > 0 && (!sameDoc || get().maps.length !== summary.map_count)
          ? backendMaps
          : !sameDoc
            ? savedMeta?.maps ?? []
            : get().maps;
    const nextSelectedMapId = sameDoc
      ? get().selectedMapId
      : savedMeta?.selectedMapId ?? resolvedMaps[0]?.id ?? null;
    const selectedMap = nextSelectedMapId
      ? resolvedMaps.find((m) => m.id === nextSelectedMapId) ?? null
      : null;
    let refreshedSnap: Awaited<ReturnType<typeof extractStatusAndRawForMap>> | undefined;
    let refreshedStock: number[][] | null = null;
    if (summary.loaded && docChangedBefore && selectedMap) {
      const withStock = await extractMatrixWithStockForMap(
        selectedMap,
        null,
        null,
        resolvedMaps,
        true
      ).catch(() => null);
      if (withStock) {
        refreshedSnap = withStock.snapshot;
        refreshedStock = withStock.stock;
      }
    } else if (summary.loaded && hashChangedBefore && selectedMap) {
      refreshedSnap = await extractStatusAndRawForMap(selectedMap, null, resolvedMaps, true).catch(
        () => undefined
      );
    }
    if (myDocSeq !== rt.docOpSeq || myDefSeq !== rt.defOpSeq) return;
    const postCheck = get();
    if (
      summary.active_doc_id === postCheck.activeDocId &&
      summary.rom_revision !== undefined &&
      summary.rom_revision < postCheck.romRevision
    ) {
      return;
    }
    set((s) => {
      if (
        myDocSeq !== rt.docOpSeq ||
        myDefSeq !== rt.defOpSeq ||
        (summary.active_doc_id === s.activeDocId &&
          summary.rom_revision !== undefined &&
          summary.rom_revision < s.romRevision)
      ) {
        return s;
      }
      const stillSameDoc = summary.active_doc_id === s.activeDocId;
      const sameHash =
        Boolean(summary.hashes?.sha256) && summary.hashes?.sha256 === s.hashes?.sha256;
      const preserveChecksum = stillSameDoc && sameHash;
      const finalMaps =
        summary.map_count === 0
          ? []
          : backendMaps && backendMaps.length > 0 && (!stillSameDoc || s.maps.length !== summary.map_count)
            ? backendMaps
            : !stillSameDoc
              ? savedMeta?.maps ?? []
              : s.maps;
      const finalSelected = stillSameDoc
        ? s.selectedMapId
        : savedMeta?.selectedMapId ?? finalMaps[0]?.id ?? null;
      const resolvedBase =
        refreshedSnap && docChangedBefore
          ? refreshedStock && refreshedStock.length > 0
            ? refreshedStock
            : refreshedSnap.activeMatrix.map((r) => [...r])
          : undefined;
      return {
        ...(!stillSameDoc ? EMPTY_ROM_FIELDS : {}),
        ...(!stillSameDoc && savedMeta ? buildSavedDesktopMetaPatch(savedMeta) : {}),
        ...applySessionSummaryState(summary, finalSelected, s.workspaceRevision),
        maps: finalMaps,
        ...(refreshedSnap && finalSelected === selectedMap?.id
          ? {
              activeMatrix: refreshedSnap.activeMatrix,
              engineeringMatrix: refreshedSnap.engineeringMatrix,
              ...(resolvedBase !== undefined ? { baseMatrix: resolvedBase } : {}),
              rawMatrix: refreshedSnap.rawMatrix,
              matrixFailedCells: refreshedSnap.matrixFailedCells,
              matrixConversionError: refreshedSnap.matrixConversionError,
            }
          : {}),
        ...(preserveChecksum
          ? {
              checksumStatus: s.checksumStatus,
              checksumAlgorithmId: s.checksumAlgorithmId,
              checksumAlgorithmName: s.checksumAlgorithmName,
              checksumNotice: s.checksumNotice,
              checksumCoverage: s.checksumCoverage,
              flasherMayBeRequired: s.flasherMayBeRequired,
            }
          : !stillSameDoc && savedMeta
            ? {
                checksumStatus: savedMeta.checksumStatus,
                checksumAlgorithmId: savedMeta.checksumAlgorithmId,
                checksumAlgorithmName: savedMeta.checksumAlgorithmName,
                checksumNotice: savedMeta.checksumNotice,
                checksumCoverage: savedMeta.checksumCoverage,
                flasherMayBeRequired: savedMeta.flasherMayBeRequired,
              }
            : {
                checksumStatus: null,
                checksumAlgorithmId: null,
                checksumAlgorithmName: null,
                checksumNotice: null,
                checksumCoverage: 'unverified' as const,
                flasherMayBeRequired: false,
              }),
        romRevision:
          summary.rom_revision ?? (stillSameDoc && sameHash ? s.romRevision : s.romRevision + 1),
      };
    });
    if (docChangedBefore || useWorkspaceTabsStore.getState().activeDocKey !== (summary.active_doc_id ?? null)) {
      useWorkspaceTabsStore.getState().syncActiveDocument(summary.active_doc_id ?? null);
    }
    if (docChangedBefore || hashChangedBefore) {
      saveDesktopDocMeta(get());
      if (summary.loaded) {
        void get().verifyChecksum();
        void get().refreshSafetyOverview();
      }
      syncDesktopBlindReviews(summary.active_doc_id, myDocSeq);
    }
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
        const res = await bridgeProjectCommitSnapshot(trimmed, targetDocId);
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
        const res = await bridgeProjectCheckoutSnapshot(commitId, targetDocId);
        if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        return await applyDesktopRestoredSnapshotState(
          res.hashes,
          res.undo,
          res.commits,
          targetDocId,
          targetDocSeq
        );
      }

      if (!state.romData || !state.originalRomData) return false;
      const slot = getActiveBrowserSlot(targetDocId);
      const commits = slot?.projectCommits ?? [];
      const nextRom = reconstructRomAtCommit(state.originalRomData, commits, commitId);
      const patches = diffByteSlices(state.romData, nextRom);
      const hashes = computeHashesLocal(nextRom);
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const refreshedSnap = selectedMap
        ? await extractStatusAndRawForMap(selectedMap, nextRom, state.maps, false)
        : undefined;
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      rt.browserRevision += 1;
      rt.extractSeq += 1;
      rt.checksumSeq += 1;
      clearMatrixCache();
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
      set((s) => ({
        romData: nextRom,
        hashes,
        checksumStatus: null,
        checksumNotice: null,
        romRevision: rt.browserRevision,
        workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
        undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
        ...(refreshedSnap && selectedMap && s.selectedMapId === selectedMap.id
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
      void get().verifyChecksum();
      return true;
    });
  },

  restoreSavepoint: async (savepointId) => {
    const trimmed = savepointId.trim();
    if (!trimmed || !isDesktopApp()) return false;
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const res = await bridgeRestoreSavepoint(trimmed, targetDocId);
      if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const [undo, sessionSummary] = await Promise.all([
        bridgeGetUndoStatus(),
        bridgeGetRomSessionSummary().catch(() => null),
      ]);
      return await applyDesktopRestoredSnapshotState(
        res.hashes,
        undo,
        undefined,
        targetDocId,
        targetDocSeq,
        sessionSummary
      );
    });
  },

  exportKiviProject: async () => {
    await flushWriteQueue();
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
      blindReviews: state.blindReviews,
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
        ...applySessionSummaryState(res.session, nextSelected, s.workspaceRevision),
        maps: res.maps,
        ...xdfFields,
        coupledLinks: links,
        projectCommits: res.commits,
        blindReviews: normalizeBlindReviewList(res.blind_reviews ?? []),
        romRevision: s.romRevision + 1,
      }));
      saveDesktopDocMeta(get());
      useWorkspaceTabsStore.getState().syncActiveDocument(res.session.active_doc_id ?? null);
      await hydrateAndSyncMaps(res.maps, null, res.session.active_doc_id, myDocSeq);
      return true;
    }

    const parsed = parseKiviProjectBundleJson(jsonStr);
    const xdfMeta = parsed.xdfMeta;
    const hashes = computeHashesLocal(parsed.currentRom);
    const baselineHashes = computeHashesLocal(parsed.originalRom);
    rt.browserRevision += 1;
    rt.hydrateSeq += 1;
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
      compatibilityReport: null,
      mapConfirmations: null,
      executionMode: 'browser_local_fallback',
      memoryMap: null,
      undoStack: [],
      redoStack: [],
      coupledLinks: parsed.coupledLinks,
      projectCommits: parsed.commits,
      blindReviews: parsed.blindReviews,
      generatedDefinitionDraft: null,
      baselineSha256: baselineHashes.sha256,
    };
    rt.browserDocs = [...rt.browserDocs, slot];
    set((s) => ({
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
      baselineRomSha256: baselineHashes.sha256,
      romBaseAddress: slot.baseAddress,
      coupledLinks: slot.coupledLinks,
      projectCommits: summarizeProjectCommits(slot.projectCommits),
      blindReviews: slot.blindReviews,
      romRevision: rt.browserRevision,
      workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
      undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
      romDocuments: toBrowserSummaries(slot.id, rt.browserRevision),
      activeDocId: slot.id,
    }));
    useWorkspaceTabsStore.getState().syncActiveDocument(slot.id);
    await hydrateAndSyncMaps(slot.maps, slot.romData, slot.id, myDocSeq);
    return true;
  },

  extractMapFromDocument: async (docId, mapDef) => {
    if (isDesktopApp()) {
      const mat = await bridgeExtractMapFromDocument(docId, mapDef);
      if (mat) return mat;
      throw new Error(`Unable to extract map from document ${docId}`);
    }
    const prevSlot = getActiveBrowserSlot(get().activeDocId);
    if (prevSlot) {
      prevSlot.generatedDefinitionDraft = get().generatedDefinitionDraft;
      prevSlot.baselineSha256 = get().baselineRomSha256 ?? prevSlot.baselineSha256 ?? prevSlot.hashes.sha256;
    }
    const slot = rt.browserDocs.find((d) => d.id === docId);
    if (!slot) {
      throw new Error(`ROM document not found: ${docId}`);
    }
    return extractMatrixFromRom(slot.romData, mapDef, slot.maps);
  },

  copyMapCellsFromDocument: async (sourceDocId, sourceMap, targetMap, cells, label) => {
    assertWritableMap(targetMap);
    if (sourceMap.rows !== targetMap.rows || sourceMap.cols !== targetMap.cols) {
      throw new Error(
        `Source map "${sourceMap.name}" (${sourceMap.rows}x${sourceMap.cols}) dimensions do not match target "${targetMap.name}" (${targetMap.rows}x${targetMap.cols})`
      );
    }
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      assertWritableMap(targetMap);
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      if (isDesktopApp()) {
        const outcome = await bridgeCopyMapCellsFromDocument(
          sourceDocId,
          sourceMap,
          targetMap,
          cells ?? null,
          label,
          targetDocId
        );
        if (!outcome || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        rt.extractSeq += 1;
        clearMatrixCache();
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const refreshedSnap = selectedMap
          ? await extractStatusAndRawForMap(selectedMap, null, get().maps, true)
          : undefined;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        rt.checksumSeq += 1;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          romDocuments: syncActiveRomDocumentSummary(s.romDocuments, s.activeDocId, outcome.hashes, outcome.undo),
          checksumStatus: null,
          checksumNotice: null,
          romRevision: outcome.rom_revision ?? s.romRevision + 1,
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
        saveDesktopDocMeta(get());
        if (outcome.axes_changed !== false) {
          void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        }
        void get().verifyChecksum();
        return true;
      }

      const sourceSlot = rt.browserDocs.find((d) => d.id === sourceDocId);
      const activeSlot = getActiveBrowserSlot(targetDocId);
      if (!sourceSlot || !state.romData) return false;
      const sourceMat = extractMatrixFromRom(sourceSlot.romData, sourceMap, sourceSlot.maps);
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
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const refreshedSnap = selectedMap
        ? await extractStatusAndRawForMap(selectedMap, nextRom, state.maps, false)
        : undefined;
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      rt.browserRevision += 1;
      rt.extractSeq += 1;
      rt.checksumSeq += 1;
      clearMatrixCache();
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
        workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
        undoStatus: toBrowserUndoStatus(activeSlot, rt.browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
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
      void get().verifyChecksum();
      return true;
    });
  },

  importSmartFiles: async (files) => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;
    const stateBefore = get();
    if (isDesktopApp()) {
      saveDesktopDocMeta(stateBefore);
    }
    const outcome = await bridgeImportFilesBatchSmart(files, {
      activeRom: stateBefore.romData,
      existingMaps: stateBefore.maps,
    });

    if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
      return outcome;
    }

    const defsApplied = (outcome.loaded_definitions || outcome.loaded_project) && !outcome.awaiting_confirmation;
    const xdfPayloadSource = defsApplied ? (outcome.xdf_details ?? outcome.localXdfMeta) : null;
    const smartXdfFields = xdfPayloadSource
      ? extractXdfPayloadFields(
          xdfPayloadSource,
          outcome.signature_match ?? xdfPayloadSource.signature_match ?? null
        )
      : defsApplied && outcome.signature_match !== undefined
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
        const docChanged =
          outcome.loaded_rom ||
          outcome.loaded_project ||
          outcome.session.active_doc_id !== targetDocId;
        const nextMaps =
          defsApplied || outcome.maps.length > 0
            ? outcome.maps
            : docChanged
              ? []
              : get().maps;
        const selectedId =
          outcome.maps.length > 0
            ? outcome.maps[0].id
            : docChanged
              ? null
              : get().selectedMapId;
        const importedChecksums = Boolean(
          xdfPayloadSource?.checksums && xdfPayloadSource.checksums.length > 0
        );
        const shouldResetChecksum =
          !outcome.loaded_rom && !outcome.loaded_project && importedChecksums;
        set((s) => ({
          ...(docChanged ? EMPTY_ROM_FIELDS : {}),
          ...applySessionSummaryState(outcome.session, selectedId, s.workspaceRevision),
          ...(Array.isArray(outcome.blind_reviews) ? { blindReviews: outcome.blind_reviews } : {}),
          maps: nextMaps,
          ...smartXdfFields,
          ...(shouldResetChecksum ? { checksumStatus: null, checksumNotice: null } : {}),
          verificationVerdict:
            defsApplied || !outcome.awaiting_confirmation
              ? (outcome.verification ?? (docChanged ? null : s.verificationVerdict))
              : docChanged
                ? null
                : s.verificationVerdict,
          compatibilityReport:
            defsApplied || !outcome.awaiting_confirmation
              ? (extractOutcomeCompatibilityReport(outcome) ??
                  (docChanged ? null : s.compatibilityReport))
              : docChanged
                ? null
                : s.compatibilityReport,
          generatedDefinitionDraft:
            outcome.generated_definition_draft ??
            (docChanged ? null : s.generatedDefinitionDraft),
          mapConfirmations:
            defsApplied || !outcome.awaiting_confirmation
              ? (outcome.xdf_details?.map_confirmations ?? (docChanged ? null : s.mapConfirmations))
              : docChanged
                ? null
                : s.mapConfirmations,
          executionMode: outcome.analysis_mode ?? 'desktop_ipc',
          romRevision: outcome.session.rom_revision ?? s.romRevision + 1,
          mapsRevision: s.mapsRevision + (outcome.loaded_definitions ? 1 : 0),
          workspaceRevision: nextMonotonicWorkspaceRevision(
            s.workspaceRevision,
            outcome.session.workspace_revision
          ),
        }));
        saveDesktopDocMeta(get());
        if (docChanged) {
          useWorkspaceTabsStore.getState().syncActiveDocument(outcome.session.active_doc_id ?? null);
        } else if (defsApplied) {
          useWorkspaceTabsStore.getState().pruneMissingMapTabs(new Set(nextMaps.map((m) => m.id)));
        }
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
          slot.compatibilityReport = extractOutcomeCompatibilityReport(outcome);
          slot.mapConfirmations = outcome.xdf_details?.map_confirmations ?? null;
          slot.executionMode = outcome.analysis_mode ?? 'browser_local_fallback';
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
          compatibilityReport:
            extractOutcomeCompatibilityReport(outcome) ?? s.compatibilityReport,
          generatedDefinitionDraft:
            outcome.generated_definition_draft ?? s.generatedDefinitionDraft,
          mapConfirmations: outcome.xdf_details?.map_confirmations ?? s.mapConfirmations,
          executionMode: outcome.analysis_mode ?? 'browser_local_fallback',
          ...(localXdfPatches ? { xdfPatches: localXdfPatches } : {}),
          ...(localXdfChecksums ? { xdfChecksums: localXdfChecksums } : {}),
          ...(localXdfFunctions ? { xdfFunctions: localXdfFunctions } : {}),
          ...smartXdfFields,
          ...(importedBrowserChecksums ? { checksumStatus: null, checksumNotice: null } : {}),
          mapsRevision: s.mapsRevision + 1,
          workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
          activeMatrix: null,
          engineeringMatrix: null,
          baseMatrix: null,
          rawMatrix: null,
          matrixFailedCells: [],
          matrixConversionError: null,
        }));
        await hydrateAndSyncMaps(mergedMaps, romBytes, activeDocId, myDocSeq, myDefSeq);
        if (rt.docOpSeq !== myDocSeq || get().activeDocId !== activeDocId) {
          return outcome;
        }
        if (importedBrowserChecksums && (romBytes || get().romLoaded)) {
          void get().verifyChecksum();
        }
      } else if (!outcome.awaiting_confirmation && (outcome.verification || outcome.signature_match !== undefined)) {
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
    const mySeq = ++rt.safetySeq;
    const myDocSeq = rt.docOpSeq;
    const myDefSeq = rt.defOpSeq;
    const state = get();
    const myDocId = state.activeDocId;
    const myRomRev = state.romRevision;
    if (!state.romLoaded && !state.romData) return;

    const overview = await bridgeGetWorkspaceSafetyOverview(state.romData, state.maps);
    const curAfterOverview = get();
    if (
      !overview ||
      mySeq !== rt.safetySeq ||
      myDocSeq !== rt.docOpSeq ||
      myDefSeq !== rt.defOpSeq ||
      curAfterOverview.activeDocId !== myDocId ||
      curAfterOverview.romRevision !== myRomRev
    ) {
      return;
    }
    const memMap =
      overview.memory_map ??
      (await bridgeAnalyzeWorkspaceMemoryMap(myDocId, curAfterOverview.romData, curAfterOverview.maps));
    const curAfterMemMap = get();
    if (
      mySeq !== rt.safetySeq ||
      myDocSeq !== rt.docOpSeq ||
      myDefSeq !== rt.defOpSeq ||
      curAfterMemMap.activeDocId !== myDocId ||
      curAfterMemMap.romRevision !== myRomRev
    ) {
      return;
    }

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
            workspaceRevision: nextMonotonicWorkspaceRevision(
              s.workspaceRevision,
              overview.revisions.workspace_revision,
              false
            ),
            mapsRevision: Math.max(s.mapsRevision, overview.revisions.maps_revision),
          }
        : {}),
    }));
    if (isDesktopApp()) saveDesktopDocMeta(get());
  },

  setBlindCandidateReview: async (table, decision, note) => {
    const targetDocId = get().activeDocId;
    const targetDocSeq = rt.docOpSeq;

    return await enqueueWrite(async () => {
      if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
        return get().blindReviews;
      }
      const state = get();
      if (!state.romLoaded && !state.romData) {
        throw new Error('Load a ROM binary before recording a Blind V3 candidate review.');
      }
      if (isDesktopApp()) {
        const expectedSha = state.hashes?.sha256 ?? null;
        const desktopReviews = await bridgeSetBlindCandidateReviewStatus(
          buildBlindReviewInput(table, decision, expectedSha, note)
        );
        if (desktopReviews !== null) {
          if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
            return get().blindReviews;
          }
          const normalized = normalizeBlindReviewList(desktopReviews);
          set({ blindReviews: normalized, blindReviewSyncError: null });
          saveDesktopDocMeta(get());
          return normalized;
        }
      }

      const baselineBytes = state.originalRomData ?? state.romData;
      const baselineSha = baselineBytes
        ? computeHashesLocal(baselineBytes).sha256
        : (state.hashes?.sha256 ?? '');
      const updated = upsertLocalBlindReview(
        state.blindReviews,
        table,
        baselineSha,
        decision,
        note
      );
      const slot = getActiveBrowserSlot(targetDocId);
      if (slot) slot.blindReviews = updated;
      set({ blindReviews: updated, blindReviewSyncError: null });
      return updated;
    });
  },

  };
}
