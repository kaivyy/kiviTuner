import {
  classifyMapSource,
  type MapParamTypeFilter,
  type MapSourceFilter,
} from '../components/editor/mapTreeModel.ts';
import type {
  MapExplorerMode,
  MapStatusFilter,
} from '../components/editor/mapExplorerFilterModel.ts';
import type { KiviNativeDefinitionDocument } from '../lib/bridge/scannerV3Bridge.ts';
import type {
  AxisDef,
  BinaryHashes,
  FunctionDef,
  MapDef,
  SignatureMatchResult,
  SyncGroupDef,
  ValueLookupTableDef,
  VisFilterMode,
  XdfHeaderMeta,
  XdfIncludeDef,
  XdfMergeDef,
} from '../types/kivi.ts';
import { bridgeReconcileWorkspaceMaps } from '../lib/tauriBridge.ts';
import { isDesktopApp } from '../lib/tauriRuntime.ts';
import { tableByteSpan, type ReconcileSourceMetaInput } from '../lib/workspaceReconcileLocal.ts';
import { effectiveAxisProvenance, normalizeUniqueId } from '../lib/xdf/xdfHelpers.ts';
import {
  bridgeSyncWorkspaceMaps,
  emptyUndoStatus,
  type ByteWriteInput,
  type CellWriteInput,
  type RomDocumentSummary,
  type RomSessionSummary,
  type UndoStatus,
} from '../lib/bridge/windowBridge.ts';
import {
  getLinkedSlavesForMaster,
  isEligibleCoupledSlave,
  type CoupledLink,
  type CouplingMode,
} from '../lib/coupledMaps.ts';
import {
  type KiviProjectXdfMeta,
  type ProjectCommitRecord,
  type ProjectCommitSummary,
} from '../lib/kiviProject.ts';
import type {
  BlindCandidateReviewDecision,
  BlindCandidateReviewRecord,
  BlindTableGeometry,
} from '../lib/blindReviewModel.ts';
import {
  findSyncGroupPeersTs,
  type PatchDef,
  type XdfChecksumDef,
  type XdfWorkspacePayload,
} from '../lib/xdfParser.ts';
import type { BulkEditOp, BulkEditReport } from '../lib/xdfBulkEdit.ts';
import type { ChecksumCoverage } from '../lib/exportChecksumGuard.ts';
import type {
  AnalysisExecutionMode,
  DefinitionCompatibilityReport,
  WorkspaceMapConfirmationSummary,
} from '../lib/confidenceProvenanceContract.ts';
import type { DetailedContentVerdict } from '../lib/pairVerifyLocal.ts';
import type { RomMemoryMap } from '../lib/memoryMapLocal.ts';
import { type SmartBatchImportOutcome, type SmartImportFileInput } from '../lib/smartImport.ts';

export interface RecentRomEntry {
  id: string;
  label: string;
  filePath: string | null;
  size: number;
  sha256: string;
  loadedAt: number;
}

export interface BrowserBytePatch {
  offset: number;
  oldBytes: Uint8Array;
  newBytes: Uint8Array;
}

export interface BrowserUndoEntry {
  label: string;
  patches: BrowserBytePatch[];
}

export interface XdfExtendedDocMeta {
  xdfHeaderMeta: XdfHeaderMeta | null;
  xdfLookupTables: ValueLookupTableDef[];
  xdfSyncGroups: SyncGroupDef[];
  xdfIncludes: XdfIncludeDef[];
  xdfMerges: XdfMergeDef[];
  xdfSignatureMatch: SignatureMatchResult | null;
}

export const EMPTY_XDF_EXTENDED_META: XdfExtendedDocMeta = {
  xdfHeaderMeta: null,
  xdfLookupTables: [],
  xdfSyncGroups: [],
  xdfIncludes: [],
  xdfMerges: [],
  xdfSignatureMatch: null,
};

export function extractExtendedXdfMeta(
  src?: Partial<XdfExtendedDocMeta> | null
): XdfExtendedDocMeta {
  return {
    xdfHeaderMeta: src?.xdfHeaderMeta ?? null,
    xdfLookupTables: src?.xdfLookupTables ?? [],
    xdfSyncGroups: src?.xdfSyncGroups ?? [],
    xdfIncludes: src?.xdfIncludes ?? [],
    xdfMerges: src?.xdfMerges ?? [],
    xdfSignatureMatch: src?.xdfSignatureMatch ?? null,
  };
}

export function extractXdfPayloadFields(
  payload?: Partial<XdfWorkspacePayload> | null,
  fallbackSig?: SignatureMatchResult | null
): KiviProjectXdfMeta {
  return {
    xdfPatches: payload?.patches ?? [],
    xdfChecksums: payload?.checksums ?? [],
    xdfFunctions: payload?.functions ?? [],
    xdfHeaderMeta: payload?.header ?? null,
    xdfLookupTables: payload?.lookup_tables ?? [],
    xdfSyncGroups: payload?.sync_groups ?? [],
    xdfIncludes: payload?.includes ?? [],
    xdfMerges: payload?.merges ?? [],
    xdfSignatureMatch: fallbackSig !== undefined ? fallbackSig : payload?.signature_match ?? null,
  };
}

export function buildKiviProjectXdfMeta(state: MapStoreState): KiviProjectXdfMeta | null {
  const hasAny =
    state.xdfPatches.length > 0 ||
    state.xdfChecksums.length > 0 ||
    state.xdfFunctions.length > 0 ||
    state.xdfHeaderMeta !== null ||
    state.xdfLookupTables.length > 0 ||
    state.xdfSyncGroups.length > 0 ||
    state.xdfIncludes.length > 0 ||
    state.xdfMerges.length > 0 ||
    state.xdfSignatureMatch !== null;
  if (!hasAny) return null;
  return {
    xdfPatches: state.xdfPatches,
    xdfChecksums: state.xdfChecksums,
    xdfFunctions: state.xdfFunctions,
    xdfHeaderMeta: state.xdfHeaderMeta,
    xdfLookupTables: state.xdfLookupTables,
    xdfSyncGroups: state.xdfSyncGroups,
    xdfIncludes: state.xdfIncludes,
    xdfMerges: state.xdfMerges,
    xdfSignatureMatch: state.xdfSignatureMatch,
  };
}

export function computeMatrixCellDiffs(
  before: number[][],
  after: number[][]
): CellWriteInput[] {
  const edits: CellWriteInput[] = [];
  const rows = Math.min(before.length, after.length);
  for (let r = 0; r < rows; r++) {
    const cols = Math.min(before[r].length, after[r].length);
    for (let c = 0; c < cols; c++) {
      if (Math.abs(before[r][c] - after[r][c]) > 1e-12) {
        edits.push({ row: r, col: c, value: after[r][c] });
      }
    }
  }
  return edits;
}

export interface BrowserDocSlot extends XdfExtendedDocMeta {
  id: string;
  label: string;
  filePath: string | null;
  romData: Uint8Array;
  originalRomData: Uint8Array;
  hashes: BinaryHashes;
  maps: MapDef[];
  xdfPatches: PatchDef[];
  xdfChecksums: XdfChecksumDef[];
  xdfFunctions: FunctionDef[];
  selectedMapId: string | null;
  baseAddress: number | null;
  checksumStatus: 'valid' | 'invalid' | null;
  checksumAlgorithmId: string | null;
  checksumAlgorithmName: string | null;
  checksumNotice: string | null;
  checksumCoverage: ChecksumCoverage;
  flasherMayBeRequired: boolean;
  verificationVerdict: DetailedContentVerdict | null;
  compatibilityReport: DefinitionCompatibilityReport | null;
  mapConfirmations: WorkspaceMapConfirmationSummary | null;
  executionMode: AnalysisExecutionMode;
  memoryMap: RomMemoryMap | null;
  undoStack: BrowserUndoEntry[];
  redoStack: BrowserUndoEntry[];
  coupledLinks: CoupledLink[];
  projectCommits: ProjectCommitRecord[];
  blindReviews: BlindCandidateReviewRecord[];
  generatedDefinitionDraft: KiviNativeDefinitionDocument | null;
  baselineSha256?: string | null;
}

export interface DesktopDocMeta extends XdfExtendedDocMeta {
  maps: MapDef[];
  xdfPatches: PatchDef[];
  xdfChecksums: XdfChecksumDef[];
  xdfFunctions: FunctionDef[];
  selectedMapId: string | null;
  checksumStatus: 'valid' | 'invalid' | null;
  checksumAlgorithmId: string | null;
  checksumAlgorithmName: string | null;
  checksumNotice: string | null;
  checksumCoverage: ChecksumCoverage;
  flasherMayBeRequired: boolean;
  verificationVerdict: DetailedContentVerdict | null;
  compatibilityReport: DefinitionCompatibilityReport | null;
  mapConfirmations: WorkspaceMapConfirmationSummary | null;
  memoryMap: RomMemoryMap | null;
  coupledLinks: CoupledLink[];
  projectCommits: ProjectCommitSummary[];
  blindReviews?: BlindCandidateReviewRecord[];
  generatedDefinitionDraft?: KiviNativeDefinitionDocument | null;
}

export const MAX_BROWSER_UNDO = 128;
export const MAX_BROWSER_UNDO_BYTES = 64 * 1024 * 1024;
export const MAX_RECENT_ROMS = 10;
export const MAX_MATRIX_CACHE = 16;
export const MAX_MATRIX_CACHE_CELLS = 262_144;

export interface CachedMatrixEntry {
  active: number[][];
  engineeringMatrix: Array<Array<number | null>>;
  base: number[][];
  raw: number[][];
  failedCells: Array<[number, number]>;
  conversionError: string | null;
  docId?: string | null;
  revision?: number;
  ranges?: Array<[number, number]>;
}

export const matrixCache = new Map<string, CachedMatrixEntry>();

function axisCacheKey(axis: AxisDef | null | undefined): string {
  if (!axis) return 'none';
  return JSON.stringify([
    axis.address,
    axis.length,
    axis.dtype,
    axis.endian,
    axis.major_stride_bits ?? 0,
    axis.minor_stride_bits ?? 0,
    axis.scaling.equation,
    axis.scaling.decimals,
    axis.provenance ?? '',
    axis.provenance_unverified ? 1 : 0,
    axis.labels_from_rom ? 1 : 0,
    axis.state_reason ?? '',
    axis.conversion_error ?? '',
  ]);
}

/**
 * Computes deterministic matrix cache identity covering every map field that
 * affects raw decoding, address layout, unit scaling, axis provenance/hydration
 * state, cell equations, or linked/math variables.
 */
export function buildMatrixCacheKey(
  docId: string | null,
  revision: number,
  mapDef: MapDef,
  mapsRevision = 0
): string {
  const mathVarsKey = (mapDef.math_vars ?? [])
    .map((v) =>
      [
        v.id,
        v.kind,
        v.address ?? '',
        v.size_bits ?? '',
        v.flags ?? '',
        v.link_id ?? '',
      ].join(',')
    )
    .join('|');
  const cellEqKey =
    mapDef.cell_equations
      ?.map((e) => `${e.row ?? ''},${e.col ?? ''}=${e.equation}`)
      .join('|') ?? '';
  return [
    docId ?? 'none',
    revision,
    `m${mapsRevision}`,
    mapDef.id,
    mapDef.unique_id ?? '',
    mapDef.kind ?? 'table',
    mapDef.address,
    `${mapDef.rows}x${mapDef.cols}`,
    mapDef.dtype,
    mapDef.endian,
    mapDef.column_major ? 1 : 0,
    mapDef.major_stride_bits ?? 0,
    mapDef.minor_stride_bits ?? 0,
    mapDef.bit_mask ?? '',
    mapDef.scaling.equation,
    mapDef.scaling.decimals,
    mapDef.scaling.unit ?? '',
    mathVarsKey,
    cellEqKey,
    axisCacheKey(mapDef.x_axis),
    axisCacheKey(mapDef.y_axis),
  ].join(':');
}

export function buildSelectedMapSyncFingerprint(
  activeDocId: string | null,
  romRevision: number,
  mapsRevision: number,
  selectedMap: MapDef | undefined
): string | null {
  if (!selectedMap) return null;
  return buildMatrixCacheKey(activeDocId, romRevision, selectedMap, mapsRevision);
}

export function getCachedMatrix(key: string): CachedMatrixEntry | undefined {
  const hit = matrixCache.get(key);
  if (!hit) return undefined;
  matrixCache.delete(key);
  matrixCache.set(key, hit);
  return hit;
}

function matrixCellCount(matrix: number[][]): number {
  let cells = 0;
  for (const row of matrix) cells += row.length;
  return cells;
}

export function byteRangesOverlap(
  a: ReadonlyArray<[number, number]>,
  b: ReadonlyArray<[number, number]>
): boolean {
  for (let i = 0; i < a.length; i++) {
    const [as, ae] = a[i];
    if (ae <= as) continue;
    for (let j = 0; j < b.length; j++) {
      const [bs, be] = b[j];
      if (be <= bs) continue;
      if (as < be && bs < ae) return true;
    }
  }
  return false;
}

export function patchesToDirtyRanges(
  patches: ReadonlyArray<{ offset: number; newBytes: { length: number } }>
): Array<[number, number]> {
  return patches
    .filter((p) => p.newBytes.length > 0)
    .map((p) => [p.offset, p.offset + p.newBytes.length]);
}

/** Computes all ROM byte `[start, end)` intervals read by `mapDef` (table + axes + math vars). */
export function computeMapByteRanges(mapDef: MapDef): Array<[number, number]> {
  const ranges: Array<[number, number]> = [];
  const [ts, te] = tableByteSpan(mapDef);
  if (te > ts) ranges.push([ts, te]);
  for (const ax of [mapDef.x_axis, mapDef.y_axis]) {
    if (!ax) continue;
    if (ax.address !== undefined && ax.address > 0 && ax.length > 0) {
      const [as, ae] = tableByteSpan({
        address: ax.address,
        rows: 1,
        cols: ax.length,
        dtype: ax.dtype,
        column_major: false,
        major_stride_bits: ax.major_stride_bits,
        minor_stride_bits: ax.minor_stride_bits,
      });
      if (ae > as) ranges.push([as, ae]);
    }
    for (const mv of ax.math_vars ?? []) {
      if (mv.kind === 'address' && mv.address != null) {
        const byteLen = Math.max(1, Math.ceil((mv.size_bits ?? 8) / 8));
        ranges.push([mv.address, mv.address + byteLen]);
      }
    }
  }
  for (const mv of mapDef.math_vars ?? []) {
    if (mv.kind === 'address' && mv.address != null) {
      const byteLen = Math.max(1, Math.ceil((mv.size_bits ?? 8) / 8));
      ranges.push([mv.address, mv.address + byteLen]);
    }
  }
  return ranges;
}

const INLINE_EXTERNAL_REF_RE = /\b(?:THAT|ADDRESS)\s*\(/i;

/**
 * True when `mapDef` reads ROM bytes we cannot enumerate: an axis whose values come from a
 * linked object (`link_obj_id` / `da_link_id` with no direct positive address), a `kind: 'link'`
 * math var on the map or either axis, or an inline `THAT(...)` / `ADDRESS(...)` formula. Such a
 * map must be treated as always-stale rather than promoted on a disjoint dirty range, because a
 * dependency edit would leave a stale matrix looking valid.
 */
export function mapHasUnresolvedLinks(mapDef: MapDef): boolean {
  if (INLINE_EXTERNAL_REF_RE.test(mapDef.scaling?.equation ?? '')) {
    return true;
  }
  for (const ce of mapDef.cell_equations ?? []) {
    if (INLINE_EXTERNAL_REF_RE.test(ce.equation)) return true;
  }
  for (const ax of [mapDef.x_axis, mapDef.y_axis]) {
    if (!ax) continue;
    if (ax.address === undefined || ax.address <= 0) {
      if (ax.link_obj_id || ax.da_link_id) return true;
    }
    if (INLINE_EXTERNAL_REF_RE.test(ax.scaling?.equation ?? '')) return true;
    for (const mv of ax.math_vars ?? []) {
      if (mv.kind === 'link') return true;
    }
  }
  for (const mv of mapDef.math_vars ?? []) {
    if (mv.kind === 'link') return true;
  }
  return false;
}

export function putCachedMatrix(
  key: string,
  active: number[][],
  base: number[][],
  raw: number[][],
  conversionError: string | null = null,
  engineeringMatrix?: Array<Array<number | null>>,
  failedCells: Array<[number, number]> = [],
  meta?: { docId?: string | null; revision?: number; mapDef?: MapDef }
): void {
  if (matrixCache.has(key)) {
    matrixCache.delete(key);
  }
  const entryCells = matrixCellCount(active);
  if (entryCells > MAX_MATRIX_CACHE_CELLS) {
    return;
  }
  let totalCells = 0;
  for (const cached of matrixCache.values()) {
    totalCells += matrixCellCount(cached.active);
  }
  while (
    matrixCache.size > 0 &&
    (matrixCache.size >= MAX_MATRIX_CACHE || totalCells + entryCells > MAX_MATRIX_CACHE_CELLS)
  ) {
    const oldest = matrixCache.keys().next().value;
    if (oldest === undefined) break;
    const evicted = matrixCache.get(oldest);
    if (evicted) totalCells -= matrixCellCount(evicted.active);
    matrixCache.delete(oldest);
  }
  const resolvedEngineering =
    engineeringMatrix ??
    active.map((row) => row.map((v) => (Number.isFinite(v) ? v : null)));
  matrixCache.set(key, {
    active,
    engineeringMatrix: resolvedEngineering,
    base,
    raw,
    failedCells,
    conversionError,
    ...(meta
      ? {
          docId: meta.docId,
          revision: meta.revision,
          ranges:
            meta.mapDef && !mapHasUnresolvedLinks(meta.mapDef)
              ? computeMapByteRanges(meta.mapDef)
              : undefined,
        }
      : {}),
  });
}

export function clearMatrixCache(): void {
  matrixCache.clear();
}

/**
 * Selectively evicts cached matrices for `activeDocId` overlapping `dirtyRanges`,
 * while promoting disjoint entries from `prevRevision` to `nextRevision`.
 */
export function invalidateMatrixCacheForRanges(
  dirtyRanges: ReadonlyArray<[number, number]> | undefined | null,
  activeDocId: string | null,
  prevRevision?: number,
  nextRevision?: number
): void {
  if (
    !dirtyRanges ||
    dirtyRanges.length === 0 ||
    prevRevision === undefined ||
    nextRevision === undefined
  ) {
    if (activeDocId === null) {
      matrixCache.clear();
      return;
    }
    const prefix = `${activeDocId}:`;
    for (const k of Array.from(matrixCache.keys())) {
      if (k.startsWith(prefix)) matrixCache.delete(k);
    }
    return;
  }

  const docPrefix = `${activeDocId ?? 'none'}:`;
  const oldRevPrefix = `${docPrefix}${prevRevision}:`;
  const newRevPrefix = `${docPrefix}${nextRevision}:`;
  const snapshot = Array.from(matrixCache.entries());
  for (const [key, entry] of snapshot) {
    if (!key.startsWith(docPrefix)) continue;
    matrixCache.delete(key);
    if (!entry.ranges || entry.ranges.length === 0 || byteRangesOverlap(entry.ranges, dirtyRanges)) {
      continue;
    }
    if (key.startsWith(oldRevPrefix)) {
      const nextKey = `${newRevPrefix}${key.slice(oldRevPrefix.length)}`;
      matrixCache.set(nextKey, { ...entry, revision: nextRevision });
    }
  }
}

export function assertWritableMap(mapDef: MapDef): void {
  if (mapDef.read_only) {
    throw new Error(`Map "${mapDef.name}" is marked Read-Only by its definition`);
  }
}

export function collectSyncTargets(
  coupledLinks: CoupledLink[],
  syncGroups: SyncGroupDef[],
  maps: MapDef[],
  mapDef: MapDef
): Array<{ link: CoupledLink; target: MapDef }> {
  const manual = getLinkedSlavesForMaster(coupledLinks, mapDef.id, maps).filter(
    ({ target }) => !target.read_only
  );
  const seen = new Set(manual.map(({ target }) => target.id));
  if (syncGroups.length === 0) return manual;

  const key = mapDef.unique_id ?? mapDef.id;
  const peerGroups = findSyncGroupPeersTs(syncGroups, key);
  if (peerGroups.length === 0) return manual;

  const byUid = new Map<string, MapDef>();
  for (const m of maps) {
    if (m.unique_id) byUid.set(normalizeUniqueId(m.unique_id), m);
    byUid.set(normalizeUniqueId(m.id), m);
  }

  const combined = [...manual];
  for (const { peerIds } of peerGroups) {
    for (const pid of peerIds) {
      const peer = byUid.get(normalizeUniqueId(pid));
      if (!peer || peer.id === mapDef.id || peer.read_only || seen.has(peer.id)) continue;
      if (!isEligibleCoupledSlave(mapDef, peer)) continue;
      seen.add(peer.id);
      combined.push({
        link: {
          id: `syncgroup:${peer.id}`,
          masterMapId: mapDef.id,
          slaveMapId: peer.id,
          mode: 'delta',
        },
        target: peer,
      });
    }
  }
  return combined;
}

export const EMPTY_ROM_FIELDS = {
  maps: [] as MapDef[],
  selectedMapId: null as string | null,
  romLoaded: false,
  romSize: 0,
  romData: null as Uint8Array | null,
  originalRomData: null as Uint8Array | null,
  hashes: null as BinaryHashes | null,
  baselineRomSha256: null as string | null,
  activeMatrix: null as number[][] | null,
  engineeringMatrix: null as Array<Array<number | null>> | null,
  baseMatrix: null as number[][] | null,
  rawMatrix: null as number[][] | null,
  matrixFailedCells: [] as Array<[number, number]>,
  matrixConversionError: null as string | null,
  xdfPatches: [] as PatchDef[],
  xdfChecksums: [] as XdfChecksumDef[],
  xdfFunctions: [] as FunctionDef[],
  ...EMPTY_XDF_EXTENDED_META,
  lastXdfError: null as string | null,
  checksumStatus: null as 'valid' | 'invalid' | null,
  checksumAlgorithmId: null as string | null,
  checksumAlgorithmName: null as string | null,
  checksumNotice: null as string | null,
  checksumCoverage: 'unverified' as ChecksumCoverage,
  flasherMayBeRequired: false,
  verificationVerdict: null as DetailedContentVerdict | null,
  compatibilityReport: null as DefinitionCompatibilityReport | null,
  mapConfirmations: null as WorkspaceMapConfirmationSummary | null,
  executionMode: (isDesktopApp() ? 'desktop_ipc' : 'browser_local_fallback') as AnalysisExecutionMode,
  memoryMap: null as RomMemoryMap | null,
  romBaseAddress: null as number | null,
  romRevision: 0,
  mapsRevision: 0,
  workspaceRevision: 0,
  lastDirtyRanges: [] as Array<[number, number]>,
  undoStatus: emptyUndoStatus(),
  romDocuments: [] as RomDocumentSummary[],
  activeDocId: null as string | null,
  coupledLinks: [] as CoupledLink[],
  projectCommits: [] as ProjectCommitSummary[],
  blindReviews: [] as BlindCandidateReviewRecord[],
  blindReviewSyncError: null as string | null,
  generatedDefinitionDraft: null as KiviNativeDefinitionDocument | null,
};

export const desktopDocMeta = new Map<string, DesktopDocMeta>();

// Monotonic guards and write serialization so concurrent IPC/UI mutations
// cannot commit out of order or overwrite newer active documents.
export const rt = {
  docOpSeq: 0,
  defOpSeq: 0,
  extractSeq: 0,
  hydrateSeq: 0,
  checksumSeq: 0,
  fixChecksumSeq: 0,
  docListSeq: 0,
  safetySeq: 0,
  verifySeq: 0,
  browserDocSeq: 0,
  browserDocs: [] as BrowserDocSlot[],
  browserRevision: 0,
};

/**
 * Authoritative monotonic workspace revision advancement.
 * Prevents secondary/stale counters (e.g. `rt.browserRevision` or older backend
 * summaries) from ever moving `workspaceRevision` backwards.
 */
export function nextMonotonicWorkspaceRevision(
  currentWorkspaceRevision: number,
  serverRevision?: number | null,
  requireAdvance = true
): number {
  const floor = requireAdvance ? currentWorkspaceRevision + 1 : currentWorkspaceRevision;
  if (typeof serverRevision === 'number' && Number.isFinite(serverRevision)) {
    return Math.max(floor, serverRevision);
  }
  return floor;
}
let writeQueue: Promise<unknown> = Promise.resolve();
let mapSyncQueue: Promise<void> = Promise.resolve();

export function enqueueWrite<T>(fn: () => Promise<T>): Promise<T> {
  const next = writeQueue.then(fn, fn);
  writeQueue = next.catch(() => undefined);
  return next;
}

/** Resolves once all currently queued ROM/map writes (including chained tail writes) have settled. */
export async function flushWriteQueue(): Promise<void> {
  let settled: Promise<unknown>;
  do {
    settled = writeQueue;
    await settled;
  } while (writeQueue !== settled);
}

export function enqueueMapSync(targetDocSeq: number, targetDefSeq: number, maps: MapDef[]): void {
  if (!isDesktopApp()) return;
  const run = async () => {
    if (targetDocSeq !== rt.docOpSeq || targetDefSeq !== rt.defOpSeq) return;
    await bridgeSyncWorkspaceMaps(maps);
  };
  mapSyncQueue = mapSyncQueue.then(run, run).catch((err) => {
    console.warn('Background workspace map sync failed:', err);
  });
}

export function enqueueMapReconcile(
  targetDocSeq: number,
  targetDefSeq: number,
  incomingMaps: MapDef[],
  fallbackMergedMaps: MapDef[],
  onReconciled: (maps: MapDef[]) => void,
  sourceMeta?: ReconcileSourceMetaInput
): void {
  if (!isDesktopApp()) return;
  const run = async () => {
    if (targetDocSeq !== rt.docOpSeq) return;
    const reconciled = await bridgeReconcileWorkspaceMaps(incomingMaps, sourceMeta);
    if (reconciled !== null) {
      if (targetDocSeq === rt.docOpSeq && targetDefSeq === rt.defOpSeq) {
        onReconciled(reconciled);
      }
      return;
    }
    if (targetDocSeq === rt.docOpSeq && targetDefSeq === rt.defOpSeq) {
      await bridgeSyncWorkspaceMaps(fallbackMergedMaps);
    }
  };
  mapSyncQueue = mapSyncQueue.then(run, run).catch((err) => {
    console.warn('Background workspace map reconciliation failed:', err);
  });
}

export function recordRecentRom(
  prev: RecentRomEntry[],
  entry: Omit<RecentRomEntry, 'id'>
): RecentRomEntry[] {
  const key = entry.filePath ? `path:${entry.filePath}` : `sha:${entry.sha256}`;
  const filtered = prev.filter((item) => {
    const itemKey = item.filePath ? `path:${item.filePath}` : `sha:${item.sha256}`;
    return itemKey !== key;
  });
  return [{ ...entry, id: key }, ...filtered].slice(0, MAX_RECENT_ROMS);
}

export function saveDesktopDocMeta(state: MapStoreState): void {
  if (!state.activeDocId) return;
  desktopDocMeta.set(state.activeDocId, {
    maps: state.maps,
    xdfPatches: state.xdfPatches,
    xdfChecksums: state.xdfChecksums,
    xdfFunctions: state.xdfFunctions,
    ...extractExtendedXdfMeta(state),
    selectedMapId: state.selectedMapId,
    checksumStatus: state.checksumStatus,
    checksumAlgorithmId: state.checksumAlgorithmId,
    checksumAlgorithmName: state.checksumAlgorithmName,
    checksumNotice: state.checksumNotice,
    checksumCoverage: state.checksumCoverage,
    flasherMayBeRequired: state.flasherMayBeRequired,
    verificationVerdict: state.verificationVerdict,
    compatibilityReport: state.compatibilityReport,
    mapConfirmations: state.mapConfirmations,
    memoryMap: state.memoryMap,
    coupledLinks: state.coupledLinks,
    projectCommits: state.projectCommits,
    blindReviews: state.blindReviews,
    generatedDefinitionDraft: state.generatedDefinitionDraft,
  });
}

export interface ChecksumMetaFields {
  checksumStatus: 'valid' | 'invalid' | null;
  checksumAlgorithmId: string | null;
  checksumAlgorithmName: string | null;
  checksumNotice: string | null;
  checksumCoverage: ChecksumCoverage;
  flasherMayBeRequired: boolean;
}

export function syncBrowserSlotChecksumFields(
  slot: BrowserDocSlot | undefined,
  fields: ChecksumMetaFields
): void {
  if (!slot) return;
  slot.checksumStatus = fields.checksumStatus;
  slot.checksumAlgorithmId = fields.checksumAlgorithmId;
  slot.checksumAlgorithmName = fields.checksumAlgorithmName;
  slot.checksumNotice = fields.checksumNotice;
  slot.checksumCoverage = fields.checksumCoverage;
  slot.flasherMayBeRequired = fields.flasherMayBeRequired;
}

export function mapsNeedAxisHydration(maps: MapDef[]): boolean {
  return maps.some(
    (m) =>
      (m.x_axis != null && effectiveAxisProvenance(m.x_axis) === 'rom_backed') ||
      (m.y_axis != null && effectiveAxisProvenance(m.y_axis) === 'rom_backed')
  );
}


export function toBrowserUndoStatus(slot: BrowserDocSlot | undefined, revision: number): UndoStatus {
  if (!slot) return emptyUndoStatus();
  const last = slot.undoStack.length > 0 ? slot.undoStack[slot.undoStack.length - 1].label : null;
  return {
    can_undo: slot.undoStack.length > 0,
    can_redo: slot.redoStack.length > 0,
    undo_count: slot.undoStack.length,
    redo_count: slot.redoStack.length,
    last_label: last,
    revision,
  };
}

export function toBrowserSummaries(activeId: string | null, revision: number): RomDocumentSummary[] {
  return rt.browserDocs.map((doc) => ({
    id: doc.id,
    label: doc.label,
    file_path: doc.filePath,
    loaded: true,
    size: doc.romData.length,
    sha256: doc.hashes.sha256,
    md5: doc.hashes.md5,
    base_address: doc.baseAddress,
    map_count: doc.maps.length,
    undo: toBrowserUndoStatus(doc, revision),
    is_active: doc.id === activeId,
  }));
}

export function diffByteSlices(before: Uint8Array, after: Uint8Array): BrowserBytePatch[] {
  if (before === after) return [];
  const len = Math.min(before.length, after.length);
  const patches: BrowserBytePatch[] = [];
  let i = 0;
  while (i < len) {
    if (before[i] === after[i]) {
      i++;
      continue;
    }
    const start = i;
    while (i < len && before[i] !== after[i]) i++;
    patches.push({
      offset: start,
      oldBytes: before.slice(start, i),
      newBytes: after.slice(start, i),
    });
  }
  return patches;
}

function browserUndoEntryBytes(entry: BrowserUndoEntry): number {
  let bytes = entry.label.length;
  for (const p of entry.patches) {
    bytes += p.oldBytes.length + p.newBytes.length;
  }
  return bytes;
}

export function pushBrowserUndo(slot: BrowserDocSlot, label: string, patches: BrowserBytePatch[]): void {
  if (patches.length === 0) return;
  slot.undoStack.push({ label, patches });
  while (slot.undoStack.length > MAX_BROWSER_UNDO) {
    slot.undoStack.shift();
  }
  let totalBytes = 0;
  for (const entry of slot.undoStack) {
    totalBytes += browserUndoEntryBytes(entry);
  }
  while (slot.undoStack.length > 1 && totalBytes > MAX_BROWSER_UNDO_BYTES) {
    const evicted = slot.undoStack.shift();
    if (!evicted) break;
    totalBytes -= browserUndoEntryBytes(evicted);
  }
  slot.redoStack = [];
}

export function getActiveBrowserSlot(activeDocId: string | null): BrowserDocSlot | undefined {
  if (activeDocId) {
    const found = rt.browserDocs.find((d) => d.id === activeDocId);
    if (found) return found;
  }
  return rt.browserDocs[0];
}

export function syncBrowserDocSlot(
  docId: string | null,
  romData: Uint8Array,
  originalRomData: Uint8Array,
  hashes: BinaryHashes,
  maps: MapDef[],
  selectedMapId: string | null,
  baseAddress: number | null,
  label = 'Primary ROM'
): BrowserDocSlot {
  let slot = docId ? rt.browserDocs.find((d) => d.id === docId) : undefined;
  if (!slot) {
    if (rt.browserDocs.length === 0) {
      rt.browserDocSeq += 1;
      slot = {
        id: `rom-${rt.browserDocSeq}`,
        label,
        filePath: null,
        romData,
        originalRomData,
        hashes,
        maps,
        xdfPatches: [],
        xdfChecksums: [],
        xdfFunctions: [],
        ...EMPTY_XDF_EXTENDED_META,
        selectedMapId,
        baseAddress,
        checksumStatus: null,
        checksumAlgorithmId: null,
        checksumAlgorithmName: null,
        checksumNotice: null,
        checksumCoverage: 'unverified',
        flasherMayBeRequired: false,
        verificationVerdict: null,
        compatibilityReport: null,
        mapConfirmations: null,
        executionMode: isDesktopApp() ? 'desktop_ipc' : 'browser_local_fallback',
        memoryMap: null,
        undoStack: [],
        redoStack: [],
        coupledLinks: [],
        projectCommits: [],
        blindReviews: [],
        generatedDefinitionDraft: null,
      };
      rt.browserDocs.push(slot);
    } else {
      slot = rt.browserDocs[0];
    }
  }
  slot.romData = romData;
  slot.originalRomData = originalRomData;
  slot.hashes = hashes;
  slot.maps = maps;
  slot.selectedMapId = selectedMapId;
  slot.baseAddress = baseAddress;
  return slot;
}

/**
 * Replaces loaded definition maps while keeping Blind Scan and Custom user maps
 * so importing an XDF never discards discovered tables in Map Explorer.
 */
export function mergePreservingNonDefinitionMaps(nextDefs: MapDef[], existing: MapDef[]): MapDef[] {
  const seen = new Set(nextDefs.map((m) => m.id));
  const merged = [...nextDefs];
  for (const prev of existing) {
    if (classifyMapSource(prev) !== 'definition' && !seen.has(prev.id)) {
      seen.add(prev.id);
      merged.push(prev);
    }
  }
  return merged;
}

export function syncActiveRomDocumentSummary(
  docs: RomDocumentSummary[],
  activeDocId: string | null,
  hashes?: BinaryHashes | null,
  undo?: UndoStatus
): RomDocumentSummary[] {
  if (!activeDocId || docs.length === 0) return docs;
  let changed = false;
  const next = docs.map((doc) => {
    if (doc.id !== activeDocId) return doc;
    changed = true;
    return {
      ...doc,
      ...(hashes ? { sha256: hashes.sha256, md5: hashes.md5 } : {}),
      ...(undo ? { undo } : {}),
    };
  });
  return changed ? next : docs;
}

export function applySessionSummaryState(
  summary: RomSessionSummary,
  currentSelectedMapId: string | null,
  currentWorkspaceRevision = 0
): Partial<MapStoreState> {
  return {
    activeDocId: summary.active_doc_id,
    romLoaded: summary.loaded,
    romSize: summary.size,
    romData: null,
    originalRomData: null,
    hashes: summary.hashes,
    baselineRomSha256: summary.baseline_sha256 ?? summary.hashes?.sha256 ?? null,
    checksumStatus: null,
    undoStatus: summary.undo,
    romDocuments: summary.documents,
    romBaseAddress: summary.base_address ?? null,
    selectedMapId: currentSelectedMapId,
    lastDirtyRanges: [],
    ...(summary.workspace_revision !== undefined
      ? { workspaceRevision: Math.max(currentWorkspaceRevision, summary.workspace_revision) }
      : {}),
    ...(summary.rom_revision !== undefined ? { romRevision: summary.rom_revision } : {}),
    ...(summary.maps_revision !== undefined ? { mapsRevision: summary.maps_revision } : {}),
  };
}

export interface MapStoreState extends XdfExtendedDocMeta {
  maps: MapDef[];
  selectedMapId: string | null;
  romLoaded: boolean;
  romSize: number;
  romData: Uint8Array | null;
  originalRomData: Uint8Array | null;
  hashes: BinaryHashes | null;
  baselineRomSha256: string | null;
  activeMatrix: number[][] | null;
  engineeringMatrix: Array<Array<number | null>> | null;
  baseMatrix: number[][] | null;
  rawMatrix: number[][] | null;
  matrixFailedCells: Array<[number, number]>;
  matrixConversionError: string | null;
  xdfPatches: PatchDef[];
  xdfChecksums: XdfChecksumDef[];
  xdfFunctions: FunctionDef[];
  lastXdfError: string | null;
  isDesktop: boolean;
  checksumStatus: 'valid' | 'invalid' | null;
  checksumAlgorithmId: string | null;
  checksumAlgorithmName: string | null;
  checksumNotice: string | null;
  checksumCoverage: ChecksumCoverage;
  flasherMayBeRequired: boolean;
  verificationVerdict: DetailedContentVerdict | null;
  compatibilityReport: DefinitionCompatibilityReport | null;
  mapConfirmations: WorkspaceMapConfirmationSummary | null;
  executionMode: AnalysisExecutionMode;
  memoryMap: RomMemoryMap | null;
  /**
   * Lowest logical address of the loaded ROM, or `null` when unknown.
   *
   * `0` is a *known* base of zero; `null` means no address information. This is
   * comparison input, not backend state: `compare_rom_binaries_with_address`
   * receives it as a parameter and never reads `MemoryMap.base_address`.
   */
  romBaseAddress: number | null;
  romRevision: number;
  mapsRevision: number;
  workspaceRevision: number;
  lastDirtyRanges: Array<[number, number]>;
  undoStatus: UndoStatus;
  romDocuments: RomDocumentSummary[];
  activeDocId: string | null;
  coupledLinks: CoupledLink[];
  projectCommits: ProjectCommitSummary[];
  blindReviews: BlindCandidateReviewRecord[];
  blindReviewSyncError: string | null;
  generatedDefinitionDraft: KiviNativeDefinitionDocument | null;
  recentRoms: RecentRomEntry[];
  mapFilter: string;
  sourceFilter: MapSourceFilter;
  paramTypeFilter: MapParamTypeFilter;
  statusFilter: MapStatusFilter;
  modifiedOnly: boolean;
  explorerMode: MapExplorerMode;
  visFilterMode: VisFilterMode;
  visLevelFilter: number;
  promptBeforeSyncGroup: boolean;
  lastBulkEditReport: BulkEditReport | null;

  setMaps: (maps: MapDef[], syncBackend?: boolean) => void;
  setXdfMetadata: (
    patches: PatchDef[],
    checksums: XdfChecksumDef[],
    functions?: FunctionDef[],
    extMeta?: Partial<XdfExtendedDocMeta>
  ) => void;
  setMapFilter: (query: string) => void;
  setSourceFilter: (source: MapSourceFilter) => void;
  setParamTypeFilter: (paramType: MapParamTypeFilter) => void;
  setStatusFilter: (statusFilter: MapStatusFilter) => void;
  setModifiedOnly: (modifiedOnly: boolean) => void;
  setExplorerMode: (mode: MapExplorerMode) => void;
  resetMapFilters: () => void;
  setVisFilter: (mode: VisFilterMode, level: number) => void;
  resolveMapConflict: (
    targetMapId: string,
    chosenSourceId: string,
    keepAlternate: boolean
  ) => Promise<MapDef[]>;
  setPromptBeforeSyncGroup: (enabled: boolean) => void;
  applyBulkEdit: (
    targetIds: string[] | null,
    op: BulkEditOp,
    forceReadOnly?: boolean
  ) => Promise<BulkEditReport>;
  addMaps: (newMaps: MapDef[], sourceMeta?: ReconcileSourceMetaInput) => MapDef[];
  updateMapDef: (mapDef: MapDef) => Promise<void>;
  deleteMapDef: (mapId: string) => void;
  clearMapsBySource: (source: Exclude<MapSourceFilter, 'all'>) => void;
  selectMap: (id: string | null) => void;
  setActiveMatrix: (matrix: number[][] | null) => void;
  setBaseMatrix: (matrix: number[][] | null) => void;
  updateCell: (row: number, col: number, value: number) => void;
  setChecksumStatus: (status: 'valid' | 'invalid' | null) => void;
  /** States the loaded ROM's base address. `null` clears it to unknown. */
  setRomBaseAddress: (address: number | null) => Promise<void>;
  /**
   * Test-only synchronous loader: installs ROM bytes without an async bridge
   * round-trip, so store invariants can be exercised in isolation.
   */
  loadRomBufferSync: (data: Uint8Array) => void;

  // Tauri bridge actions with browser fallback
  loadRomBuffer: (
    data: Uint8Array,
    fallbackHashes?: BinaryHashes,
    meta?: { label?: string; path?: string }
  ) => Promise<BinaryHashes>;
  loadXdfString: (
    xml: string,
    options?: { fileName?: string; forceApply?: boolean }
  ) => Promise<MapDef[]>;
  unloadDefinitions: () => Promise<void>;
  extractMatrix: (mapDef: MapDef) => Promise<number[][]>;
  updateMatrix: (mapDef: MapDef, matrix: number[][]) => Promise<void>;
  patchActiveMapCells: (mapDef: MapDef, edits: CellWriteInput[], label?: string) => Promise<void>;
  patchActiveMapRawCells: (mapDef: MapDef, edits: CellWriteInput[], label?: string) => Promise<void>;
  patchMapAxis: (
    mapDef: MapDef,
    axisKind: 'x' | 'y',
    newBreakpoints: number[],
    resampleZ: boolean,
    label?: string
  ) => Promise<boolean>;
  patchRomBytes: (writes: ByteWriteInput[], label?: string) => Promise<boolean>;
  revertMapToOriginal: (
    mapDef: MapDef,
    selection?: { minR: number; maxR: number; minC: number; maxC: number } | null
  ) => Promise<boolean>;
  undoEdit: () => Promise<boolean>;
  redoEdit: () => Promise<boolean>;
  applyWorkspaceXdfPatch: (patch: PatchDef, revert: boolean) => Promise<boolean>;
  verifyChecksum: () => Promise<boolean>;
  fixChecksum: () => Promise<boolean>;
  exportRom: () => Promise<Uint8Array | null>;

  // Multi-ROM document tabs (multi-project switching)
  openRomDocument: (
    data: Uint8Array,
    meta?: { docId?: string; label?: string; path?: string }
  ) => Promise<void>;
  openRomDocumentFile: (path: string, meta?: { docId?: string; label?: string }) => Promise<boolean>;
  switchRomDocument: (docId: string) => Promise<void>;
  closeRomDocument: (docId: string) => Promise<void>;
  closeActiveRom: () => Promise<void>;
  renameRomDocument: (docId: string, label: string) => Promise<void>;
  refreshRomSession: () => Promise<void>;
  addCoupledLink: (masterMapId: string, slaveMapId: string, mode: CouplingMode) => void;
  removeCoupledLink: (linkId: string) => void;
  commitProjectSnapshot: (message: string) => Promise<ProjectCommitSummary | null>;
  checkoutProjectSnapshot: (commitId: number) => Promise<boolean>;
  restoreSavepoint: (savepointId: string) => Promise<boolean>;
  exportKiviProject: () => Promise<string | null>;
  importKiviProject: (jsonStr: string) => Promise<boolean>;
  setBlindCandidateReview: (
    table: BlindTableGeometry,
    decision: BlindCandidateReviewDecision | null,
    note?: string | null
  ) => Promise<BlindCandidateReviewRecord[]>;
  extractMapFromDocument: (docId: string, mapDef: MapDef) => Promise<number[][]>;
  copyMapCellsFromDocument: (
    sourceDocId: string,
    sourceMap: MapDef,
    targetMap: MapDef,
    cells?: Array<[number, number]> | null,
    label?: string
  ) => Promise<boolean>;
  importSmartFiles: (files: SmartImportFileInput[]) => Promise<SmartBatchImportOutcome>;
  verifyWorkspaceDefinitions: () => Promise<DetailedContentVerdict | null>;
  refreshSafetyOverview: () => Promise<void>;
  clearRecentRoms: () => void;
  reset: () => void;
}


export type StoreSet = (
  partial:
    | MapStoreState
    | Partial<MapStoreState>
    | ((state: MapStoreState) => MapStoreState | Partial<MapStoreState>)
) => void;
export type StoreGet = () => MapStoreState;
/** Commits a checksum result for `targetDocId`, optionally merging extra state. */
export type CommitChecksumOutcome = (
  set: StoreSet,
  get: StoreGet,
  targetDocId: string | null,
  meta: ChecksumMetaFields,
  extra?: (state: MapStoreState) => Partial<MapStoreState>
) => void;
export type HydrateAndSyncFn = (
  maps: MapDef[],
  romData: Uint8Array | null,
  targetDocId: string | null,
  targetDocSeq: number,
  targetDefSeq?: number,
  pushDefsToBackend?: boolean
) => Promise<MapDef[]>;
