import {
  isDesktopApp,
  isMissingTauriHandlerError,
} from '../../lib/tauriBridge.ts';
import {
  bridgeAutoDetectOemChecksums,
  bridgeFixChecksum,
  bridgeGetRomSessionSummary,
  bridgeGetUndoStatus,
  bridgeRepairOemChecksum,
  bridgeRepairXdfChecksumSpecs,
  bridgeVerifyChecksum,
  bridgeVerifyXdfChecksumSpecs,
} from '../../lib/tauriBridge.ts';
import { computeHashesLocal } from '../../lib/bridge/windowBridge.ts';
import {
  combineXdfWithOemRisk,
  orderOemRepairIds,
  summarizeOemReports,
  type ChecksumCoverage,
} from '../../lib/exportChecksumGuard.ts';
import {
  clearMatrixCache,
  diffByteSlices,
  enqueueWrite,
  getActiveBrowserSlot,
  nextMonotonicWorkspaceRevision,
  pushBrowserUndo,
  rt,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type ChecksumMetaFields,
  type CommitChecksumOutcome,
  type HydrateAndSyncFn,
  type MapStoreState,
  type StoreGet,
  type StoreSet,
} from '../mapStoreState.ts';
import { extractStatusAndRawForMap } from './mapCellEditsSlice.ts';

/**
 * Checksum verify/repair actions for the map store, split out of
 * `mapDefsAndRomSlice.ts` to hold every source file inside the project line budget.
 * Every action in here is bound to a document + ROM revision + monotonic sequence
 * so a completion arriving after a doc switch or ROM bump is dropped, not applied.
 */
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

export function createChecksumActions(
  set: StoreSet,
  get: StoreGet,
  commitChecksumOutcome: CommitChecksumOutcome,
  hydrateAndSyncMaps: HydrateAndSyncFn
): Partial<MapStoreState> {
  return {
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
        const res = await bridgeFixChecksum(prevRom, targetDocId);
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
  };
}
