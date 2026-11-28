import { create } from 'zustand';
import {
  classifyMapSource,
  type MapSourceFilter,
} from '../components/editor/mapTreeModel.ts';
import type { MapDef, BinaryHashes, FunctionDef } from '../types/kivi.ts';
import {
  isDesktopApp,
  bridgeLoadBinData,
  bridgeLoadXdfWorkspace,
  bridgeHydrateWorkspaceAxes,
  bridgeExtractMapMatrix,
  bridgeExtractOriginalMapMatrix,
  bridgeExtractMapRawMatrix,
  bridgeUpdateMapMatrix,
  bridgeVerifyChecksum,
  bridgeFixChecksum,
  bridgeAutoDetectOemChecksums,
  bridgeRepairOemChecksum,
  bridgeVerifyXdfChecksumSpecs,
  bridgeRepairXdfChecksumSpecs,
  bridgeSaveBinData,
} from '../lib/tauriBridge.ts';
import {
  bridgeApplyXdfPatch,
  bridgeApplyXdfPatchWorkspace,
} from '../lib/workbenchBridge.ts';
import {
  bridgeLoadBinRaw,
  bridgeOpenRomDocumentRaw,
  bridgeOpenRomDocumentFile,
  bridgeSwitchRomDocument,
  bridgeCloseRomDocument,
  bridgeRenameRomDocument,
  bridgeGetRomSessionSummary,
  bridgeSyncWorkspaceMaps,
  bridgeGetWorkspaceMaps,
  bridgePatchMapCells,
  bridgePatchCoupledMapCells,
  bridgePatchMapRawCells,
  bridgePatchMapAxisAndResample,
  bridgeExtractMapFromDocument,
  bridgeCopyMapCellsFromDocument,
  bridgeRevertMapCellsToOriginal,
  bridgePatchRomBytes,
  bridgeUndoRomEdit,
  bridgeRedoRomEdit,
  bridgeGetUndoStatus,
  computeHashesLocal,
  emptyUndoStatus,
  type ByteWriteInput,
  type CellWriteInput,
  type CoupledSlaveInput,
  type RomDocumentSummary,
  type RomSessionSummary,
  type UndoStatus,
} from '../lib/bridge/windowBridge.ts';
import {
  bridgeProjectCommitSnapshot,
  bridgeProjectCheckoutSnapshot,
  bridgeExportKiviProjectBundle,
  bridgeImportKiviProjectBundle,
} from '../lib/bridge/projectBridge.ts';
import {
  applyCoupledWritesToRom,
  getLinkedSlavesForMaster,
  isEligibleCoupledSlave,
  type CoupledLink,
  type CouplingMode,
} from '../lib/coupledMaps.ts';
import {
  buildKiviProjectBundleJson,
  commitBrowserProjectSnapshot,
  deserializeCoupledLinks,
  parseKiviProjectBundleJson,
  reconstructRomAtCommit,
  serializeCoupledLinks,
  summarizeProjectCommits,
  type ProjectCommitRecord,
  type ProjectCommitSummary,
} from '../lib/kiviProject.ts';
import {
  extractMatrixFromRom,
  extractRawMatrixFromRom,
  revertMapCellsBytes,
  writeAxisAndResampleToRom,
  writeCellsToRom,
  writeRawCellsToRom,
} from '../lib/matrixRom.ts';
import type { PatchDef, XdfChecksumDef } from '../lib/xdfParser.ts';
import type { ChecksumCoverage } from '../lib/exportChecksumGuard.ts';
import type { DetailedContentVerdict } from '../lib/pairVerifyLocal.ts';
import type { RomMemoryMap } from '../lib/memoryMapLocal.ts';
import {
  bridgeAnalyzeWorkspaceMemoryMap,
  bridgeGetWorkspaceSafetyOverview,
  bridgeImportFilesBatchSmart,
  bridgeVerifyWorkspaceDefinitions,
  type SmartBatchImportOutcome,
  type SmartImportFileInput,
} from '../lib/smartImport.ts';

export interface RecentRomEntry {
  id: string;
  label: string;
  filePath: string | null;
  size: number;
  sha256: string;
  loadedAt: number;
}

interface BrowserBytePatch {
  offset: number;
  oldBytes: Uint8Array;
  newBytes: Uint8Array;
}

interface BrowserUndoEntry {
  label: string;
  patches: BrowserBytePatch[];
}

interface BrowserDocSlot {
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
  checksumAlgorithmId: string | null;
  checksumAlgorithmName: string | null;
  checksumCoverage: ChecksumCoverage;
  flasherMayBeRequired: boolean;
  verificationVerdict: DetailedContentVerdict | null;
  memoryMap: RomMemoryMap | null;
  undoStack: BrowserUndoEntry[];
  redoStack: BrowserUndoEntry[];
  coupledLinks: CoupledLink[];
  projectCommits: ProjectCommitRecord[];
}

interface DesktopDocMeta {
  maps: MapDef[];
  xdfPatches: PatchDef[];
  xdfChecksums: XdfChecksumDef[];
  xdfFunctions: FunctionDef[];
  selectedMapId: string | null;
  checksumAlgorithmId: string | null;
  checksumAlgorithmName: string | null;
  checksumCoverage: ChecksumCoverage;
  flasherMayBeRequired: boolean;
  verificationVerdict: DetailedContentVerdict | null;
  memoryMap: RomMemoryMap | null;
  coupledLinks: CoupledLink[];
  projectCommits: ProjectCommitSummary[];
}

const MAX_BROWSER_UNDO = 128;
const MAX_RECENT_ROMS = 10;
const MAX_MATRIX_CACHE = 16;

const matrixCache = new Map<string, { active: number[][]; base: number[][]; raw: number[][] }>();

function buildMatrixCacheKey(docId: string | null, revision: number, mapDef: MapDef): string {
  return [
    docId ?? 'none',
    revision,
    mapDef.id,
    mapDef.address,
    `${mapDef.rows}x${mapDef.cols}`,
    mapDef.dtype,
    mapDef.endian,
    mapDef.column_major ? 1 : 0,
    mapDef.major_stride_bits ?? 0,
    mapDef.minor_stride_bits ?? 0,
    mapDef.scaling.equation,
    mapDef.scaling.decimals,
    mapDef.cell_equations?.length ?? 0,
  ].join(':');
}

function getCachedMatrix(
  key: string
): { active: number[][]; base: number[][]; raw: number[][] } | undefined {
  const hit = matrixCache.get(key);
  if (!hit) return undefined;
  matrixCache.delete(key);
  matrixCache.set(key, hit);
  return hit;
}

function putCachedMatrix(
  key: string,
  active: number[][],
  base: number[][],
  raw: number[][]
): void {
  if (matrixCache.has(key)) {
    matrixCache.delete(key);
  } else if (matrixCache.size >= MAX_MATRIX_CACHE) {
    const oldest = matrixCache.keys().next().value;
    if (oldest !== undefined) matrixCache.delete(oldest);
  }
  matrixCache.set(key, { active, base, raw });
}

function clearMatrixCache(): void {
  matrixCache.clear();
}

const EMPTY_ROM_FIELDS = {
  maps: [] as MapDef[],
  selectedMapId: null as string | null,
  romLoaded: false,
  romSize: 0,
  romData: null as Uint8Array | null,
  originalRomData: null as Uint8Array | null,
  hashes: null as BinaryHashes | null,
  activeMatrix: null as number[][] | null,
  baseMatrix: null as number[][] | null,
  rawMatrix: null as number[][] | null,
  xdfPatches: [] as PatchDef[],
  xdfChecksums: [] as XdfChecksumDef[],
  xdfFunctions: [] as FunctionDef[],
  lastXdfError: null as string | null,
  checksumStatus: null as 'valid' | 'invalid' | null,
  checksumAlgorithmId: null as string | null,
  checksumAlgorithmName: null as string | null,
  checksumNotice: null as string | null,
  checksumCoverage: 'unverified' as ChecksumCoverage,
  flasherMayBeRequired: false,
  verificationVerdict: null as DetailedContentVerdict | null,
  memoryMap: null as RomMemoryMap | null,
  romBaseAddress: null as number | null,
  romRevision: 0,
  mapsRevision: 0,
  workspaceRevision: 0,
  undoStatus: emptyUndoStatus(),
  romDocuments: [] as RomDocumentSummary[],
  activeDocId: null as string | null,
  coupledLinks: [] as CoupledLink[],
  projectCommits: [] as ProjectCommitSummary[],
};

let browserDocSeq = 0;
let browserDocs: BrowserDocSlot[] = [];
let browserRevision = 0;

const desktopDocMeta = new Map<string, DesktopDocMeta>();

// Monotonic guards and write serialization so concurrent IPC/UI mutations
// cannot commit out of order or overwrite newer active documents.
let docOpSeq = 0;
let defOpSeq = 0;
let extractSeq = 0;
let checksumSeq = 0;
let verifySeq = 0;
let writeQueue: Promise<unknown> = Promise.resolve();
let mapSyncQueue: Promise<void> = Promise.resolve();

function enqueueWrite<T>(fn: () => Promise<T>): Promise<T> {
  const next = writeQueue.then(fn, fn);
  writeQueue = next.catch(() => undefined);
  return next;
}

function enqueueMapSync(targetDocSeq: number, targetDefSeq: number, maps: MapDef[]): void {
  if (!isDesktopApp()) return;
  const run = async () => {
    if (targetDocSeq !== docOpSeq || targetDefSeq !== defOpSeq) return;
    await bridgeSyncWorkspaceMaps(maps);
  };
  mapSyncQueue = mapSyncQueue.then(run, run).catch(() => undefined);
}

function recordRecentRom(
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

function saveDesktopDocMeta(state: MapStoreState): void {
  if (!state.activeDocId) return;
  desktopDocMeta.set(state.activeDocId, {
    maps: state.maps,
    xdfPatches: state.xdfPatches,
    xdfChecksums: state.xdfChecksums,
    xdfFunctions: state.xdfFunctions,
    selectedMapId: state.selectedMapId,
    checksumAlgorithmId: state.checksumAlgorithmId,
    checksumAlgorithmName: state.checksumAlgorithmName,
    checksumCoverage: state.checksumCoverage,
    flasherMayBeRequired: state.flasherMayBeRequired,
    verificationVerdict: state.verificationVerdict,
    memoryMap: state.memoryMap,
    coupledLinks: state.coupledLinks,
    projectCommits: state.projectCommits,
  });
}

function mapsNeedAxisHydration(maps: MapDef[]): boolean {
  return maps.some(
    (m) =>
      (m.x_axis?.source && m.x_axis.source !== 'external') ||
      (m.x_axis && m.x_axis.address > 0) ||
      (m.y_axis?.source && m.y_axis.source !== 'external') ||
      (m.y_axis && m.y_axis.address > 0)
  );
}

async function hydrateAndSyncMaps(
  maps: MapDef[],
  romData: Uint8Array | null,
  targetDocId: string | null,
  targetDocSeq: number,
  targetDefSeq: number = defOpSeq
): Promise<MapDef[]> {
  if (maps.length === 0 || !mapsNeedAxisHydration(maps)) return maps;
  const hydrated = await bridgeHydrateWorkspaceAxes(maps, romData);
  if (
    targetDocSeq !== docOpSeq ||
    targetDefSeq !== defOpSeq ||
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

function toBrowserUndoStatus(slot: BrowserDocSlot | undefined, revision: number): UndoStatus {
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

function toBrowserSummaries(activeId: string | null, revision: number): RomDocumentSummary[] {
  return browserDocs.map((doc) => ({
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

function diffByteSlices(before: Uint8Array, after: Uint8Array): BrowserBytePatch[] {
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

function pushBrowserUndo(slot: BrowserDocSlot, label: string, patches: BrowserBytePatch[]): void {
  if (patches.length === 0) return;
  slot.undoStack.push({ label, patches });
  if (slot.undoStack.length > MAX_BROWSER_UNDO) {
    slot.undoStack.shift();
  }
  slot.redoStack = [];
}

function getActiveBrowserSlot(activeDocId: string | null): BrowserDocSlot | undefined {
  if (activeDocId) {
    const found = browserDocs.find((d) => d.id === activeDocId);
    if (found) return found;
  }
  return browserDocs[0];
}

function syncBrowserDocSlot(
  docId: string | null,
  romData: Uint8Array,
  originalRomData: Uint8Array,
  hashes: BinaryHashes,
  maps: MapDef[],
  selectedMapId: string | null,
  baseAddress: number | null,
  label = 'Primary ROM'
): BrowserDocSlot {
  let slot = docId ? browserDocs.find((d) => d.id === docId) : undefined;
  if (!slot) {
    if (browserDocs.length === 0) {
      browserDocSeq += 1;
      slot = {
        id: `rom-${browserDocSeq}`,
        label,
        filePath: null,
        romData,
        originalRomData,
        hashes,
        maps,
        xdfPatches: [],
        xdfChecksums: [],
        xdfFunctions: [],
        selectedMapId,
        baseAddress,
        checksumAlgorithmId: null,
        checksumAlgorithmName: null,
        checksumCoverage: 'unverified',
        flasherMayBeRequired: false,
        verificationVerdict: null,
        memoryMap: null,
        undoStack: [],
        redoStack: [],
        coupledLinks: [],
        projectCommits: [],
      };
      browserDocs.push(slot);
    } else {
      slot = browserDocs[0];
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

function mergeMapsById(existing: MapDef[], incoming: MapDef[]): MapDef[] {
  const byId = new Map<string, number>();
  const merged = [...existing];
  merged.forEach((m, idx) => byId.set(m.id, idx));
  for (const map of incoming) {
    const idx = byId.get(map.id);
    if (idx !== undefined) {
      merged[idx] = map;
    } else {
      byId.set(map.id, merged.length);
      merged.push(map);
    }
  }
  return merged;
}

function applySessionSummaryState(
  summary: RomSessionSummary,
  currentSelectedMapId: string | null
): Partial<MapStoreState> {
  return {
    activeDocId: summary.active_doc_id,
    romLoaded: summary.loaded,
    romSize: summary.size,
    romData: null,
    originalRomData: null,
    hashes: summary.hashes,
    checksumStatus: null,
    undoStatus: summary.undo,
    romDocuments: summary.documents,
    romBaseAddress: summary.base_address ?? null,
    selectedMapId: currentSelectedMapId,
    ...(summary.workspace_revision !== undefined
      ? { workspaceRevision: summary.workspace_revision }
      : {}),
    ...(summary.maps_revision !== undefined ? { mapsRevision: summary.maps_revision } : {}),
  };
}

export interface MapStoreState {
  maps: MapDef[];
  selectedMapId: string | null;
  romLoaded: boolean;
  romSize: number;
  romData: Uint8Array | null;
  originalRomData: Uint8Array | null;
  hashes: BinaryHashes | null;
  activeMatrix: number[][] | null;
  baseMatrix: number[][] | null;
  rawMatrix: number[][] | null;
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
  undoStatus: UndoStatus;
  romDocuments: RomDocumentSummary[];
  activeDocId: string | null;
  coupledLinks: CoupledLink[];
  projectCommits: ProjectCommitSummary[];
  recentRoms: RecentRomEntry[];

  setMaps: (maps: MapDef[], syncBackend?: boolean) => void;
  setXdfMetadata: (patches: PatchDef[], checksums: XdfChecksumDef[], functions?: FunctionDef[]) => void;
  addMaps: (newMaps: MapDef[]) => void;
  updateMapDef: (mapDef: MapDef) => Promise<void>;
  deleteMapDef: (mapId: string) => void;
  clearMapsBySource: (source: Exclude<MapSourceFilter, 'all'>) => void;
  selectMap: (id: string | null) => void;
  setRomLoaded: (
    loaded: boolean,
    size?: number,
    hashes?: BinaryHashes | null,
    data?: Uint8Array | null
  ) => void;
  setActiveMatrix: (matrix: number[][] | null) => void;
  setBaseMatrix: (matrix: number[][] | null) => void;
  updateCell: (row: number, col: number, value: number) => void;
  setChecksumStatus: (status: 'valid' | 'invalid' | null) => void;
  /** States the loaded ROM's base address. `null` clears it to unknown. */
  setRomBaseAddress: (address: number | null) => void;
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
  loadXdfString: (xml: string) => Promise<MapDef[]>;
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
  openRomDocumentFile: (path: string, meta?: { docId?: string; label?: string }) => Promise<void>;
  switchRomDocument: (docId: string) => Promise<void>;
  closeRomDocument: (docId: string) => Promise<void>;
  closeActiveRom: () => Promise<void>;
  renameRomDocument: (docId: string, label: string) => Promise<void>;
  refreshRomSession: () => Promise<void>;
  addCoupledLink: (masterMapId: string, slaveMapId: string, mode: CouplingMode) => void;
  removeCoupledLink: (linkId: string) => void;
  commitProjectSnapshot: (message: string) => Promise<ProjectCommitSummary | null>;
  checkoutProjectSnapshot: (commitId: number) => Promise<boolean>;
  exportKiviProject: () => Promise<string | null>;
  importKiviProject: (jsonStr: string) => Promise<boolean>;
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

export const useMapStore = create<MapStoreState>((set, get) => ({
  ...EMPTY_ROM_FIELDS,
  isDesktop: isDesktopApp(),
  recentRoms: [],

  setMaps: (maps, syncBackend = true) => {
    const myDocSeq = docOpSeq;
    const myDefSeq = ++defOpSeq;
    verifySeq += 1;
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

  setXdfMetadata: (patches, checksums, functions) => {
    const activeSlot = getActiveBrowserSlot(get().activeDocId);
    if (activeSlot) {
      activeSlot.xdfPatches = patches;
      activeSlot.xdfChecksums = checksums;
      if (functions) activeSlot.xdfFunctions = functions;
    }
    set((s) => ({
      xdfPatches: patches,
      xdfChecksums: checksums,
      xdfFunctions: functions ?? s.xdfFunctions,
    }));
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
    }
  },

  addMaps: (newMaps) => {
    if (newMaps.length === 0) return;
    const myDocSeq = docOpSeq;
    const myDefSeq = ++defOpSeq;
    verifySeq += 1;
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
    const myDocSeq = docOpSeq;
    const myDefSeq = ++defOpSeq;
    verifySeq += 1;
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
    const myDocSeq = docOpSeq;
    const myDefSeq = ++defOpSeq;
    verifySeq += 1;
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
    const myDocSeq = docOpSeq;
    const myDefSeq = ++defOpSeq;
    verifySeq += 1;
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

  setRomBaseAddress: (address) =>
    set((state) => {
      // An address describes a specific ROM. Without one there is nothing to
      // attach it to, so refuse rather than hold an orphaned value.
      if (!state.romLoaded && !state.romData) return state;
      const activeSlot = getActiveBrowserSlot(state.activeDocId);
      if (activeSlot) activeSlot.baseAddress = address;
      return { romBaseAddress: address };
    }),

  loadRomBufferSync: (data) => {
    clearMatrixCache();
    docOpSeq += 1;
    defOpSeq += 1;
    extractSeq += 1;
    checksumSeq += 1;
    verifySeq += 1;
    const hashes = computeHashesLocal(data);
    const originalSnap = new Uint8Array(data);
    browserRevision += 1;
    browserDocs = [];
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
      romRevision: browserRevision,
      workspaceRevision: browserRevision,
      undoStatus: toBrowserUndoStatus(slot, browserRevision),
      romDocuments: toBrowserSummaries(slot.id, browserRevision),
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
    const myDocSeq = ++docOpSeq;
    const myDefSeq = ++defOpSeq;
    extractSeq += 1;
    checksumSeq += 1;
    verifySeq += 1;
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
      const summary = await bridgeGetRomSessionSummary();
      if (myDocSeq !== docOpSeq) return hashes;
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

    if (myDocSeq !== docOpSeq) return hashes;
    const originalSnap = new Uint8Array(data);
    browserRevision += 1;
    browserDocs = [];
    const label = meta?.label ?? 'Primary ROM';
    const hydratedMaps = get().maps;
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
    set((state) => ({
      ...EMPTY_ROM_FIELDS,
      maps: slot.maps,
      selectedMapId: slot.selectedMapId,
      xdfPatches: slot.xdfPatches,
      xdfChecksums: slot.xdfChecksums,
      xdfFunctions: slot.xdfFunctions,
      romLoaded: true,
      romSize: data.length,
      romData: data,
      originalRomData: originalSnap,
      hashes,
      romRevision: browserRevision,
      workspaceRevision: browserRevision,
      undoStatus: toBrowserUndoStatus(slot, browserRevision),
      romDocuments: toBrowserSummaries(slot.id, browserRevision),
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
    const myDocSeq = docOpSeq;
    const myDefSeq = ++defOpSeq;
    verifySeq += 1;
    let payload;
    try {
      payload = await bridgeLoadXdfWorkspace(xml, get().romData);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ lastXdfError: msg });
      throw err;
    }
    if (myDocSeq !== docOpSeq || myDefSeq !== defOpSeq || get().activeDocId !== myDocId) {
      return payload.maps;
    }
    const defs = payload.maps;
    const activeSlot = getActiveBrowserSlot(myDocId);
    if (activeSlot) {
      activeSlot.maps = defs;
      activeSlot.xdfPatches = payload.patches;
      activeSlot.xdfChecksums = payload.checksums;
      activeSlot.xdfFunctions = payload.functions;
      activeSlot.verificationVerdict = null;
      if (defs.length > 0) activeSlot.selectedMapId = defs[0].id;
    }
    set((s) => ({
      maps: defs,
      xdfPatches: payload.patches,
      xdfChecksums: payload.checksums,
      xdfFunctions: payload.functions,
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
        state.rawMatrix !== cached.raw
      ) {
        set({
          activeMatrix: cached.active,
          baseMatrix: cached.base,
          rawMatrix: cached.raw,
        });
      }
      return cached.active;
    }

    const seq = ++extractSeq;
    const myDocSeq = docOpSeq;
    const desktop = isDesktopApp();

    if (desktop) {
      const [matrix, stock, raw] = await Promise.all([
        bridgeExtractMapMatrix(mapDef, null),
        bridgeExtractOriginalMapMatrix(mapDef, null),
        bridgeExtractMapRawMatrix(mapDef, null),
      ]);
      if (seq !== extractSeq || myDocSeq !== docOpSeq || get().activeDocId !== myDocId) {
        return matrix;
      }
      const base = stock ?? matrix.map((row) => [...row]);
      putCachedMatrix(cacheKey, matrix, base, raw);
      set({
        activeMatrix: matrix,
        baseMatrix: base,
        rawMatrix: raw,
      });
      return matrix;
    }

    const matrix = await bridgeExtractMapMatrix(mapDef, state.romData);
    const stock = state.originalRomData
      ? await bridgeExtractOriginalMapMatrix(mapDef, state.originalRomData)
      : null;
    const raw = await bridgeExtractMapRawMatrix(mapDef, state.romData);
    if (seq !== extractSeq || myDocSeq !== docOpSeq || get().activeDocId !== myDocId) {
      return matrix;
    }
    const base = stock ?? matrix.map((row) => [...row]);
    putCachedMatrix(cacheKey, matrix, base, raw);
    set({
      activeMatrix: matrix,
      baseMatrix: base,
      rawMatrix: raw,
    });
    return matrix;
  },

  updateMatrix: async (mapDef, matrix) => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = docOpSeq;
    const prevActive = get().selectedMapId === mapDef.id ? get().activeMatrix : undefined;
    if (get().selectedMapId === mapDef.id) {
      set({ activeMatrix: matrix });
    }

    await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
      const state = get();
      try {
        const prevRom = state.romData;
        const nextRom = await bridgeUpdateMapMatrix(mapDef, matrix, prevRom);
        if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;

        if (isDesktopApp()) {
          const undoStatus = await bridgeGetUndoStatus();
          if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          set((s) => ({
            checksumStatus: null,
            undoStatus,
            romRevision: s.romRevision + 1,
            workspaceRevision: s.workspaceRevision + 1,
          }));
          return;
        }

        if (nextRom) {
          browserRevision += 1;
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
            romRevision: browserRevision,
            workspaceRevision: browserRevision,
            undoStatus: toBrowserUndoStatus(slot, browserRevision),
            romDocuments: toBrowserSummaries(targetDocId, browserRevision),
          });
        }
      } catch (err) {
        if (
          prevActive !== undefined &&
          docOpSeq === targetDocSeq &&
          get().activeDocId === targetDocId &&
          get().selectedMapId === mapDef.id
        ) {
          set({ activeMatrix: prevActive });
        }
        throw err;
      }
    });
  },

  patchActiveMapCells: async (mapDef, edits, label) => {
    if (edits.length === 0) return;
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = docOpSeq;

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
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
      const state = get();
      try {
        const coupledTargets = getLinkedSlavesForMaster(state.coupledLinks, mapDef.id, state.maps);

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
          if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          const [refreshed, nextRaw] =
            get().selectedMapId === mapDef.id
              ? await Promise.all([
                  bridgeExtractMapMatrix(mapDef, null),
                  bridgeExtractMapRawMatrix(mapDef, null),
                ])
              : [undefined, undefined];
          if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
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
            : writeCellsToRom(state.romData, mapDef, edits);
        const hashes = computeHashesLocal(nextRom);
        const nextActive = extractMatrixFromRom(nextRom, mapDef);
        const nextRaw = extractRawMatrixFromRom(nextRom, mapDef);
        browserRevision += 1;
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
          romRevision: browserRevision,
          workspaceRevision: browserRevision,
          undoStatus: toBrowserUndoStatus(slot, browserRevision),
          romDocuments: toBrowserSummaries(targetDocId, browserRevision),
          ...(s.selectedMapId === mapDef.id
            ? { activeMatrix: nextActive, rawMatrix: nextRaw }
            : {}),
        }));
        void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      } catch (err) {
        if (
          prevActive !== undefined &&
          docOpSeq === targetDocSeq &&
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
    if (edits.length === 0) return;
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = docOpSeq;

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
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
      const state = get();
      try {
        if (isDesktopApp()) {
          const outcome = await bridgePatchMapRawCells(mapDef, edits, label);
          if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
          const [refreshed, nextRaw] =
            get().selectedMapId === mapDef.id
              ? await Promise.all([
                  bridgeExtractMapMatrix(mapDef, null),
                  bridgeExtractMapRawMatrix(mapDef, null),
                ])
              : [undefined, undefined];
          if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return;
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
        const nextRom = writeRawCellsToRom(state.romData, mapDef, edits);
        const hashes = computeHashesLocal(nextRom);
        const nextActive = extractMatrixFromRom(nextRom, mapDef);
        const nextRaw = extractRawMatrixFromRom(nextRom, mapDef);
        browserRevision += 1;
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
          romRevision: browserRevision,
          workspaceRevision: browserRevision,
          undoStatus: toBrowserUndoStatus(slot, browserRevision),
          romDocuments: toBrowserSummaries(targetDocId, browserRevision),
          ...(s.selectedMapId === mapDef.id
            ? { activeMatrix: nextActive, rawMatrix: nextRaw }
            : {}),
        }));
        void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      } catch (err) {
        if (
          prevRaw !== undefined &&
          docOpSeq === targetDocSeq &&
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
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = docOpSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgePatchMapAxisAndResample(
          mapDef,
          axisKind,
          newBreakpoints,
          resampleZ,
          label
        );
        if (!outcome || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const [refreshed, nextRaw] =
          get().selectedMapId === mapDef.id
            ? await Promise.all([
                bridgeExtractMapMatrix(mapDef, null),
                bridgeExtractMapRawMatrix(mapDef, null),
              ])
            : [undefined, undefined];
        if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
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
      const nextActive = extractMatrixFromRom(nextRom, mapDef);
      const nextRaw = extractRawMatrixFromRom(nextRom, mapDef);
      browserRevision += 1;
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
        romRevision: browserRevision,
        undoStatus: toBrowserUndoStatus(slot, browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, browserRevision),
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
    const targetDocSeq = docOpSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgePatchRomBytes(writes, label);
        if (!outcome || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const nextMatrix = selectedMap
          ? await bridgeExtractMapMatrix(selectedMap, null)
          : get().activeMatrix;
        if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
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
      browserRevision += 1;
      const slot = getActiveBrowserSlot(targetDocId);
      if (slot) {
        pushBrowserUndo(slot, label ?? 'Hex Edit', diffByteSlices(state.romData, nextRom));
        slot.romData = nextRom;
        slot.hashes = hashes;
      }
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const nextMatrix = selectedMap
        ? extractMatrixFromRom(nextRom, selectedMap)
        : state.activeMatrix;
      set({
        romData: nextRom,
        hashes,
        checksumStatus: null,
        romRevision: browserRevision,
        undoStatus: toBrowserUndoStatus(slot, browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, browserRevision),
        activeMatrix: nextMatrix,
      });
      return true;
    });
  },

  revertMapToOriginal: async (mapDef, selection) => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = docOpSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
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

      if (desktop) {
        const outcome = await bridgeRevertMapCellsToOriginal(mapDef, cells, label);
        if (!outcome || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        if (outcome.changed_bytes === 0) return false;
        const [refreshed, stockMatrix, nextRaw] = await Promise.all([
          bridgeExtractMapMatrix(mapDef, null),
          bridgeExtractOriginalMapMatrix(mapDef, null),
          bridgeExtractMapRawMatrix(mapDef, null),
        ]);
        if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
          ...(s.selectedMapId === mapDef.id
            ? { activeMatrix: refreshed, baseMatrix: stockMatrix, rawMatrix: nextRaw }
            : {}),
        }));
        void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        return true;
      }

      if (!state.romData || !state.originalRomData) return false;
      const nextRom = revertMapCellsBytes(state.romData, state.originalRomData, mapDef, cells);
      const patches = diffByteSlices(state.romData, nextRom);
      if (patches.length === 0) return false;

      const nextActive = extractMatrixFromRom(nextRom, mapDef);
      const stockMatrix = extractMatrixFromRom(state.originalRomData, mapDef);
      const nextRaw = extractRawMatrixFromRom(nextRom, mapDef);
      const hashes = computeHashesLocal(nextRom);
      browserRevision += 1;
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
        romRevision: browserRevision,
        undoStatus: toBrowserUndoStatus(slot, browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, browserRevision),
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
    const targetDocSeq = docOpSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgeUndoRomEdit();
        if (!outcome?.applied || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const [nextMatrix, nextRaw] = selectedMap
          ? await Promise.all([
              bridgeExtractMapMatrix(selectedMap, null),
              bridgeExtractMapRawMatrix(selectedMap, null),
            ])
          : [get().activeMatrix, get().rawMatrix];
        if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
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
      browserRevision += 1;
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const nextMatrix = selectedMap
        ? extractMatrixFromRom(nextRom, selectedMap)
        : state.activeMatrix;
      const nextRaw = selectedMap
        ? extractRawMatrixFromRom(nextRom, selectedMap)
        : state.rawMatrix;
      set({
        romData: nextRom,
        hashes: slot.hashes,
        checksumStatus: null,
        romRevision: browserRevision,
        undoStatus: toBrowserUndoStatus(slot, browserRevision),
        romDocuments: toBrowserSummaries(slot.id, browserRevision),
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
    const targetDocSeq = docOpSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();

      if (isDesktopApp()) {
        const outcome = await bridgeRedoRomEdit();
        if (!outcome?.applied || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const [nextMatrix, nextRaw] = selectedMap
          ? await Promise.all([
              bridgeExtractMapMatrix(selectedMap, null),
              bridgeExtractMapRawMatrix(selectedMap, null),
            ])
          : [get().activeMatrix, get().rawMatrix];
        if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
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
      browserRevision += 1;
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const nextMatrix = selectedMap
        ? extractMatrixFromRom(nextRom, selectedMap)
        : state.activeMatrix;
      const nextRaw = selectedMap
        ? extractRawMatrixFromRom(nextRom, selectedMap)
        : state.rawMatrix;
      set({
        romData: nextRom,
        hashes: slot.hashes,
        checksumStatus: null,
        romRevision: browserRevision,
        undoStatus: toBrowserUndoStatus(slot, browserRevision),
        romDocuments: toBrowserSummaries(slot.id, browserRevision),
        activeMatrix: nextMatrix,
        rawMatrix: nextRaw,
      });
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  applyWorkspaceXdfPatch: async (patch, revert) => {
    const targetDocId = get().activeDocId;
    const targetDocSeq = docOpSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      if (!state.romLoaded && !state.romData) return false;

      if (isDesktopApp() && !state.romData) {
        const res = await bridgeApplyXdfPatchWorkspace(patch, revert);
        if (!res || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        clearMatrixCache();
        const undoStatus = await bridgeGetUndoStatus();
        const summary = await bridgeGetRomSessionSummary();
        if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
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
      if (!res || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
        return false;
      }
      const nextRom = new Uint8Array(res.rom);
      const hashes = computeHashesLocal(nextRom);
      const slot = getActiveBrowserSlot(targetDocId);
      browserRevision += 1;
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
        undoStatus: slot ? toBrowserUndoStatus(slot, browserRevision) : s.undoStatus,
        romDocuments: toBrowserSummaries(targetDocId, browserRevision),
        romRevision: browserRevision || s.romRevision + 1,
      }));
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  verifyChecksum: async () => {
    const state = get();
    if (!state.romLoaded && !state.romData) return false;
    const mySeq = ++checksumSeq;
    const myDocId = state.activeDocId;
    const myDocSeq = docOpSeq;

    if (state.xdfChecksums.length > 0) {
      try {
        const results = await bridgeVerifyXdfChecksumSpecs(state.xdfChecksums, state.romData);
        if (mySeq !== checksumSeq || myDocSeq !== docOpSeq || get().activeDocId !== myDocId) {
          return false;
        }
        if (results && results.length > 0) {
          const okCount = results.filter((r) => r.ok).length;
          const allOk = okCount === results.length;
          set({
            checksumStatus: allOk ? 'valid' : 'invalid',
            checksumAlgorithmId: 'xdf_checksum',
            checksumAlgorithmName: `XDF Checksum (${results.length})`,
            checksumNotice: allOk
              ? `All ${results.length} XDF checksum(s) valid`
              : `${results.length - okCount} of ${results.length} XDF checksum(s) mismatch`,
          });
          if (isDesktopApp()) saveDesktopDocMeta(get());
          return allOk;
        }
      } catch (err) {
        if (mySeq !== checksumSeq || myDocSeq !== docOpSeq || get().activeDocId !== myDocId) {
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
        if (mySeq !== checksumSeq || myDocSeq !== docOpSeq || get().activeDocId !== myDocId) {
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
    if (mySeq !== checksumSeq || myDocSeq !== docOpSeq || get().activeDocId !== myDocId) {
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
    const targetDocSeq = docOpSeq;
    const mySeq = ++checksumSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      if (!state.romLoaded && !state.romData) return false;

      if (
        state.xdfChecksums.length > 0 &&
        (!state.checksumAlgorithmId ||
          state.checksumAlgorithmId === 'xdf_checksum' ||
          state.checksumAlgorithmId === 'keihin_8bit')
      ) {
        const applyWorkspace = isDesktopApp() && !state.romData;
        const xdfRes = await bridgeRepairXdfChecksumSpecs(
          state.xdfChecksums,
          state.romData,
          applyWorkspace
        );
        if (
          mySeq !== checksumSeq ||
          docOpSeq !== targetDocSeq ||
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
            if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
            set((s) => ({
              checksumStatus: allOk ? 'valid' : 'invalid',
              checksumAlgorithmId: 'xdf_checksum',
              checksumAlgorithmName: `XDF Checksum (${xdfRes.results.length})`,
              checksumNotice: allOk
                ? `Repaired ${xdfRes.results.length} XDF checksum(s)`
                : `${xdfRes.results.length - okCount} XDF checksum(s) still invalid`,
              undoStatus,
              hashes: summary?.hashes ?? s.hashes,
              romDocuments: summary?.documents ?? s.romDocuments,
              romRevision: s.romRevision + 1,
            }));
            saveDesktopDocMeta(get());
            void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
            return allOk;
          }
          if (xdfRes.repaired_bytes) {
            const nextRom = new Uint8Array(xdfRes.repaired_bytes);
            const hashes = computeHashesLocal(nextRom);
            const slot = getActiveBrowserSlot(targetDocId);
            browserRevision += 1;
            clearMatrixCache();
            if (slot && state.romData) {
              pushBrowserUndo(slot, 'Repair XDF Checksums', diffByteSlices(state.romData, nextRom));
              slot.romData = nextRom;
              slot.hashes = hashes;
            }
            set((s) => ({
              romData: nextRom,
              hashes,
              checksumStatus: allOk ? 'valid' : 'invalid',
              checksumAlgorithmId: 'xdf_checksum',
              checksumAlgorithmName: `XDF Checksum (${xdfRes.results.length})`,
              checksumNotice: allOk
                ? `Repaired ${xdfRes.results.length} XDF checksum(s)`
                : `${xdfRes.results.length - okCount} XDF checksum(s) still invalid`,
              undoStatus: slot ? toBrowserUndoStatus(slot, browserRevision) : s.undoStatus,
              romDocuments: toBrowserSummaries(targetDocId, browserRevision),
              romRevision: browserRevision || s.romRevision + 1,
            }));
            void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
            return allOk;
          }
        }
      }

      if (isDesktopApp()) {
        let algId = state.checksumAlgorithmId;
        let algName = state.checksumAlgorithmName;
        if (!algId || algId === 'keihin_8bit') {
          try {
            const oemReports = await bridgeAutoDetectOemChecksums(state.romData);
            if (oemReports && oemReports.length > 0) {
              const target = oemReports.find((r) => !r.all_ok) ?? oemReports[0];
              algId = target.algorithm_id;
              algName = target.algorithm_name;
            }
          } catch {
            // Fall through to Keihin repair
          }
        }

        if (algId && algId !== 'keihin_8bit') {
          const payload = await bridgeRepairOemChecksum(algId, state.romData, true);
          if (
            mySeq !== checksumSeq ||
            docOpSeq !== targetDocSeq ||
            get().activeDocId !== targetDocId
          ) {
            return false;
          }
          if (payload && payload.report.all_ok) {
            const undoStatus = await bridgeGetUndoStatus();
            const summary = await bridgeGetRomSessionSummary();
            if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
            set((s) => ({
              checksumStatus: 'valid',
              checksumAlgorithmId: payload.report.algorithm_id,
              checksumAlgorithmName: payload.report.algorithm_name,
              checksumNotice: `${algName ?? payload.report.algorithm_name} repaired`,
              undoStatus,
              hashes: summary?.hashes ?? s.hashes,
              romDocuments: summary?.documents ?? s.romDocuments,
              romRevision: s.romRevision + 1,
            }));
            saveDesktopDocMeta(get());
            return true;
          }
        }
      }

      const prevRom = state.romData;
      const res = await bridgeFixChecksum(prevRom);
      if (
        mySeq !== checksumSeq ||
        docOpSeq !== targetDocSeq ||
        get().activeDocId !== targetDocId
      ) {
        return false;
      }
      if (res.ok) {
        if (isDesktopApp()) {
          const undoStatus = await bridgeGetUndoStatus();
          if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
          set((s) => ({
            checksumStatus: 'valid',
            checksumAlgorithmId: 'keihin_8bit',
            checksumAlgorithmName: 'Keihin 8-bit',
            checksumNotice: 'Keihin 8-bit checksum repaired',
            undoStatus,
            romRevision: s.romRevision + 1,
          }));
          saveDesktopDocMeta(get());
          return true;
        }

        const nextRom = res.data;
        const slot = getActiveBrowserSlot(targetDocId);
        let hashes = state.hashes;
        if (nextRom) {
          browserRevision += 1;
          hashes = computeHashesLocal(nextRom);
          if (slot && prevRom) {
            pushBrowserUndo(slot, 'Fix Keihin Checksum', diffByteSlices(prevRom, nextRom));
            slot.romData = nextRom;
            slot.hashes = hashes;
          }
        }
        set((s) => ({
          ...(nextRom ? { romData: nextRom, hashes } : {}),
          checksumStatus: 'valid',
          checksumAlgorithmId: 'keihin_8bit',
          checksumAlgorithmName: 'Keihin 8-bit',
          checksumNotice: 'Keihin 8-bit checksum repaired',
          undoStatus: slot ? toBrowserUndoStatus(slot, browserRevision) : s.undoStatus,
          romDocuments: toBrowserSummaries(targetDocId, browserRevision),
          romRevision: browserRevision || s.romRevision + 1,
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

  openRomDocument: async (data, meta) => {
    clearMatrixCache();
    const myDocSeq = ++docOpSeq;
    defOpSeq += 1;
    extractSeq += 1;
    checksumSeq += 1;
    verifySeq += 1;
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      const summary = await bridgeOpenRomDocumentRaw(data, meta);
      if (myDocSeq !== docOpSeq || !summary) return;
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
    browserRevision += 1;
    browserDocSeq += 1;
    const id = meta?.docId ?? `rom-${browserDocSeq}`;
    const label = meta?.label ?? `ROM ${browserDocSeq}`;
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
      selectedMapId: null,
      baseAddress: null,
      checksumAlgorithmId: null,
      checksumAlgorithmName: null,
      checksumCoverage: 'unverified',
      flasherMayBeRequired: false,
      verificationVerdict: null,
      memoryMap: null,
      undoStack: [],
      redoStack: [],
      coupledLinks: [],
      projectCommits: [],
    };
    browserDocs = [...browserDocs.filter((d) => d.id !== id), slot];
    set((s) => ({
      ...EMPTY_ROM_FIELDS,
      romLoaded: true,
      romSize: data.length,
      romData: data,
      originalRomData: originalSnap,
      hashes,
      romRevision: browserRevision,
      workspaceRevision: browserRevision,
      undoStatus: toBrowserUndoStatus(slot, browserRevision),
      romDocuments: toBrowserSummaries(slot.id, browserRevision),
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
    const myDocSeq = ++docOpSeq;
    defOpSeq += 1;
    extractSeq += 1;
    checksumSeq += 1;
    verifySeq += 1;
    saveDesktopDocMeta(get());
    const summary = await bridgeOpenRomDocumentFile(path, meta);
    if (myDocSeq !== docOpSeq || !summary) return;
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
    const myDocSeq = ++docOpSeq;
    const myDefSeq = ++defOpSeq;
    extractSeq += 1;
    checksumSeq += 1;
    verifySeq += 1;
    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      const summary = await bridgeSwitchRomDocument(docId);
      if (myDocSeq !== docOpSeq || !summary) return;
      const savedMeta = summary.active_doc_id ? desktopDocMeta.get(summary.active_doc_id) : undefined;
      const nextMaps = savedMeta?.maps ?? [];
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...applySessionSummaryState(summary, savedMeta?.selectedMapId ?? null),
        maps: nextMaps,
        xdfPatches: savedMeta?.xdfPatches ?? [],
        xdfChecksums: savedMeta?.xdfChecksums ?? [],
        xdfFunctions: savedMeta?.xdfFunctions ?? [],
        checksumAlgorithmId: savedMeta?.checksumAlgorithmId ?? null,
        checksumAlgorithmName: savedMeta?.checksumAlgorithmName ?? null,
        checksumCoverage: savedMeta?.checksumCoverage ?? 'unverified',
        flasherMayBeRequired: savedMeta?.flasherMayBeRequired ?? false,
        verificationVerdict: savedMeta?.verificationVerdict ?? null,
        memoryMap: savedMeta?.memoryMap ?? null,
        coupledLinks: savedMeta?.coupledLinks ?? [],
        projectCommits: savedMeta?.projectCommits ?? [],
        romRevision: s.romRevision + 1,
      }));
      void hydrateAndSyncMaps(nextMaps, null, summary.active_doc_id, myDocSeq, myDefSeq);
      void get().refreshSafetyOverview();
      return;
    }
    const slot = browserDocs.find((d) => d.id === docId);
    if (!slot) return;
    browserRevision += 1;
    set({
      ...EMPTY_ROM_FIELDS,
      maps: slot.maps,
      xdfPatches: slot.xdfPatches,
      xdfChecksums: slot.xdfChecksums,
      xdfFunctions: slot.xdfFunctions,
      selectedMapId: slot.selectedMapId,
      romLoaded: true,
      romSize: slot.romData.length,
      romData: slot.romData,
      originalRomData: slot.originalRomData,
      hashes: slot.hashes,
      checksumAlgorithmId: slot.checksumAlgorithmId,
      checksumAlgorithmName: slot.checksumAlgorithmName,
      checksumCoverage: slot.checksumCoverage,
      flasherMayBeRequired: slot.flasherMayBeRequired,
      verificationVerdict: slot.verificationVerdict,
      memoryMap: slot.memoryMap,
      coupledLinks: slot.coupledLinks,
      projectCommits: summarizeProjectCommits(slot.projectCommits),
      romRevision: browserRevision,
      workspaceRevision: browserRevision,
      undoStatus: toBrowserUndoStatus(slot, browserRevision),
      romDocuments: toBrowserSummaries(slot.id, browserRevision),
      activeDocId: slot.id,
    });
    void hydrateAndSyncMaps(slot.maps, slot.romData, slot.id, myDocSeq, myDefSeq);
    if (slot.baseAddress !== null) {
      get().setRomBaseAddress(slot.baseAddress);
    }
    void get().refreshSafetyOverview();
  },

  closeRomDocument: async (docId) => {
    clearMatrixCache();
    const myDocSeq = ++docOpSeq;
    const myDefSeq = ++defOpSeq;
    extractSeq += 1;
    checksumSeq += 1;
    verifySeq += 1;
    if (isDesktopApp()) {
      desktopDocMeta.delete(docId);
      const summary = await bridgeCloseRomDocument(docId);
      if (myDocSeq !== docOpSeq || !summary) return;
      const savedMeta = summary.active_doc_id ? desktopDocMeta.get(summary.active_doc_id) : undefined;
      const nextMaps = savedMeta?.maps ?? [];
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...applySessionSummaryState(summary, savedMeta?.selectedMapId ?? null),
        maps: nextMaps,
        xdfPatches: savedMeta?.xdfPatches ?? [],
        xdfChecksums: savedMeta?.xdfChecksums ?? [],
        xdfFunctions: savedMeta?.xdfFunctions ?? [],
        checksumAlgorithmId: savedMeta?.checksumAlgorithmId ?? null,
        checksumAlgorithmName: savedMeta?.checksumAlgorithmName ?? null,
        checksumCoverage: savedMeta?.checksumCoverage ?? 'unverified',
        flasherMayBeRequired: savedMeta?.flasherMayBeRequired ?? false,
        verificationVerdict: savedMeta?.verificationVerdict ?? null,
        memoryMap: savedMeta?.memoryMap ?? null,
        coupledLinks: savedMeta?.coupledLinks ?? [],
        projectCommits: savedMeta?.projectCommits ?? [],
        romRevision: s.romRevision + 1,
      }));
      void hydrateAndSyncMaps(nextMaps, null, summary.active_doc_id, myDocSeq, myDefSeq);
      return;
    }
    browserDocs = browserDocs.filter((d) => d.id !== docId);
    browserRevision += 1;
    if (browserDocs.length === 0) {
      set({ ...EMPTY_ROM_FIELDS, romRevision: browserRevision, workspaceRevision: browserRevision });
      return;
    }
    const next = browserDocs[browserDocs.length - 1];
    set({
      ...EMPTY_ROM_FIELDS,
      maps: next.maps,
      xdfPatches: next.xdfPatches,
      xdfChecksums: next.xdfChecksums,
      xdfFunctions: next.xdfFunctions,
      selectedMapId: next.selectedMapId,
      romLoaded: true,
      romSize: next.romData.length,
      romData: next.romData,
      originalRomData: next.originalRomData,
      hashes: next.hashes,
      romBaseAddress: next.baseAddress,
      checksumAlgorithmId: next.checksumAlgorithmId,
      checksumAlgorithmName: next.checksumAlgorithmName,
      checksumCoverage: next.checksumCoverage,
      flasherMayBeRequired: next.flasherMayBeRequired,
      verificationVerdict: next.verificationVerdict,
      memoryMap: next.memoryMap,
      coupledLinks: next.coupledLinks,
      projectCommits: summarizeProjectCommits(next.projectCommits),
      romRevision: browserRevision,
      workspaceRevision: browserRevision,
      undoStatus: toBrowserUndoStatus(next, browserRevision),
      romDocuments: toBrowserSummaries(next.id, browserRevision),
      activeDocId: next.id,
    });
    void hydrateAndSyncMaps(next.maps, next.romData, next.id, myDocSeq, myDefSeq);
  },

  closeActiveRom: async () => {
    clearMatrixCache();
    const activeId = get().activeDocId;
    if (activeId) {
      await get().closeRomDocument(activeId);
      return;
    }
    docOpSeq += 1;
    defOpSeq += 1;
    extractSeq += 1;
    checksumSeq += 1;
    verifySeq += 1;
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
    const slot = browserDocs.find((d) => d.id === docId);
    if (!slot) return;
    slot.label = label.trim() || slot.label;
    set((s) => ({
      romDocuments: toBrowserSummaries(s.activeDocId, s.romRevision),
    }));
  },

  refreshRomSession: async () => {
    if (!isDesktopApp()) return;
    clearMatrixCache();
    const myDocSeq = docOpSeq;
    const summary = await bridgeGetRomSessionSummary();
    if (myDocSeq !== docOpSeq || !summary) return;
    let backendMaps: MapDef[] | null = null;
    if (get().maps.length === 0 && summary.map_count > 0) {
      backendMaps = await bridgeGetWorkspaceMaps();
      if (myDocSeq !== docOpSeq) return;
    }
    set((s) => ({
      ...applySessionSummaryState(summary, s.selectedMapId),
      ...(backendMaps && backendMaps.length > 0 && s.maps.length === 0
        ? {
            maps: backendMaps,
            selectedMapId: s.selectedMapId ?? backendMaps[0]?.id ?? null,
          }
        : {}),
      romRevision: s.romRevision + 1,
    }));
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
    const targetDocSeq = docOpSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return null;
      const state = get();
      if (isDesktopApp()) {
        const res = await bridgeProjectCommitSnapshot(trimmed);
        if (!res || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return null;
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
    const targetDocSeq = docOpSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      if (isDesktopApp()) {
        const res = await bridgeProjectCheckoutSnapshot(commitId);
        if (!res || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        const selectedMap = get().maps.find((m) => m.id === get().selectedMapId);
        const [refreshed, nextRaw] = selectedMap
          ? await Promise.all([
              bridgeExtractMapMatrix(selectedMap, null),
              bridgeExtractMapRawMatrix(selectedMap, null),
            ])
          : [undefined, undefined];
        if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: res.hashes,
          undoStatus: res.undo,
          projectCommits: res.commits,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
          ...(refreshed !== undefined && selectedMap && s.selectedMapId === selectedMap.id
            ? { activeMatrix: refreshed, rawMatrix: nextRaw ?? null }
            : {}),
        }));
        saveDesktopDocMeta(get());
        void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        return true;
      }

      if (!state.romData || !state.originalRomData) return false;
      const slot = getActiveBrowserSlot(targetDocId);
      const commits = slot?.projectCommits ?? [];
      const nextRom = reconstructRomAtCommit(state.originalRomData, commits, commitId);
      const patches = diffByteSlices(state.romData, nextRom);
      const hashes = computeHashesLocal(nextRom);
      browserRevision += 1;
      if (slot && patches.length > 0) {
        pushBrowserUndo(
          slot,
          commitId === 0 ? 'Checkout Original Baseline' : `Checkout Snapshot #${commitId}`,
          patches
        );
        slot.romData = nextRom;
        slot.hashes = hashes;
      }
      const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
      const nextMatrix = selectedMap
        ? extractMatrixFromRom(nextRom, selectedMap)
        : state.activeMatrix;
      const nextRaw = selectedMap
        ? extractRawMatrixFromRom(nextRom, selectedMap)
        : state.rawMatrix;
      set({
        romData: nextRom,
        hashes,
        checksumStatus: null,
        romRevision: browserRevision,
        undoStatus: toBrowserUndoStatus(slot, browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, browserRevision),
        activeMatrix: nextMatrix,
        rawMatrix: nextRaw,
      });
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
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
    });
  },

  importKiviProject: async (jsonStr) => {
    clearMatrixCache();
    const myDocSeq = ++docOpSeq;
    extractSeq += 1;
    checksumSeq += 1;

    if (isDesktopApp()) {
      saveDesktopDocMeta(get());
      const res = await bridgeImportKiviProjectBundle(jsonStr);
      if (!res || myDocSeq !== docOpSeq) return false;
      const links = deserializeCoupledLinks(res.coupled_links);
      const nextSelected = res.maps[0]?.id ?? null;
      set((s) => ({
        ...EMPTY_ROM_FIELDS,
        ...applySessionSummaryState(res.session, nextSelected),
        maps: res.maps,
        coupledLinks: links,
        projectCommits: res.commits,
        romRevision: s.romRevision + 1,
      }));
      saveDesktopDocMeta(get());
      await hydrateAndSyncMaps(res.maps, null, res.session.active_doc_id, myDocSeq);
      return true;
    }

    const parsed = parseKiviProjectBundleJson(jsonStr);
    const hashes = computeHashesLocal(parsed.currentRom);
    browserRevision += 1;
    browserDocSeq += 1;
    const id = `rom-${browserDocSeq}`;
    const slot: BrowserDocSlot = {
      id,
      label: parsed.romLabel,
      filePath: null,
      romData: parsed.currentRom,
      originalRomData: parsed.originalRom,
      hashes,
      maps: parsed.maps,
      xdfPatches: [],
      xdfChecksums: [],
      xdfFunctions: [],
      selectedMapId: parsed.maps[0]?.id ?? null,
      baseAddress: parsed.baseAddress,
      checksumAlgorithmId: null,
      checksumAlgorithmName: null,
      checksumCoverage: 'unverified',
      flasherMayBeRequired: false,
      verificationVerdict: null,
      memoryMap: null,
      undoStack: [],
      redoStack: [],
      coupledLinks: parsed.coupledLinks,
      projectCommits: parsed.commits,
    };
    browserDocs = [...browserDocs, slot];
    set({
      ...EMPTY_ROM_FIELDS,
      maps: slot.maps,
      selectedMapId: slot.selectedMapId,
      romLoaded: true,
      romSize: slot.romData.length,
      romData: slot.romData,
      originalRomData: slot.originalRomData,
      hashes,
      romBaseAddress: slot.baseAddress,
      coupledLinks: slot.coupledLinks,
      projectCommits: summarizeProjectCommits(slot.projectCommits),
      romRevision: browserRevision,
      undoStatus: toBrowserUndoStatus(slot, browserRevision),
      romDocuments: toBrowserSummaries(slot.id, browserRevision),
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
    const slot = browserDocs.find((d) => d.id === docId);
    if (!slot) {
      throw new Error(`ROM document not found: ${docId}`);
    }
    return extractMatrixFromRom(slot.romData, mapDef);
  },

  copyMapCellsFromDocument: async (sourceDocId, sourceMap, targetMap, cells, label) => {
    clearMatrixCache();
    const targetDocId = get().activeDocId;
    const targetDocSeq = docOpSeq;

    return await enqueueWrite(async () => {
      if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
      const state = get();
      if (isDesktopApp()) {
        const outcome = await bridgeCopyMapCellsFromDocument(
          sourceDocId,
          sourceMap,
          targetMap,
          cells ?? null,
          label
        );
        if (!outcome || docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) {
          return false;
        }
        const [refreshed, nextRaw] =
          get().selectedMapId === targetMap.id
            ? await Promise.all([
                bridgeExtractMapMatrix(targetMap, null),
                bridgeExtractMapRawMatrix(targetMap, null),
              ])
            : [undefined, undefined];
        if (docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        set((s) => ({
          hashes: outcome.hashes,
          undoStatus: outcome.undo,
          checksumStatus: null,
          romRevision: s.romRevision + 1,
          ...(refreshed !== undefined && s.selectedMapId === targetMap.id
            ? { activeMatrix: refreshed, rawMatrix: nextRaw ?? null }
            : {}),
        }));
        void hydrateAndSyncMaps(get().maps, null, targetDocId, targetDocSeq);
        return true;
      }

      const sourceSlot = browserDocs.find((d) => d.id === sourceDocId);
      const activeSlot = getActiveBrowserSlot(targetDocId);
      if (!sourceSlot || !state.romData) return false;
      const sourceMat = extractMatrixFromRom(sourceSlot.romData, sourceMap);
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

      const nextRom = writeCellsToRom(state.romData, targetMap, edits);
      const patches = diffByteSlices(state.romData, nextRom);
      const hashes = computeHashesLocal(nextRom);
      const nextActive = extractMatrixFromRom(nextRom, targetMap);
      const nextRaw = extractRawMatrixFromRom(nextRom, targetMap);
      browserRevision += 1;
      if (activeSlot && patches.length > 0) {
        pushBrowserUndo(
          activeSlot,
          label ?? `Copy ${targetMap.name} from ${sourceSlot.label}`,
          patches
        );
        activeSlot.romData = nextRom;
        activeSlot.hashes = hashes;
      }
      set((s) => ({
        romData: nextRom,
        hashes,
        checksumStatus: null,
        romRevision: browserRevision,
        undoStatus: toBrowserUndoStatus(activeSlot, browserRevision),
        romDocuments: toBrowserSummaries(targetDocId, browserRevision),
        ...(s.selectedMapId === targetMap.id
          ? { activeMatrix: nextActive, rawMatrix: nextRaw }
          : {}),
      }));
      void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
      return true;
    });
  },

  importSmartFiles: async (files) => {
    clearMatrixCache();
    const stateBefore = get();
    const outcome = await bridgeImportFilesBatchSmart(files, {
      activeRom: stateBefore.romData,
      existingMaps: stateBefore.maps,
    });

    if (isDesktopApp()) {
      const myDocSeq = ++docOpSeq;
      const myDefSeq = ++defOpSeq;
      extractSeq += 1;
      checksumSeq += 1;
      verifySeq += 1;
      const selectedId =
        outcome.maps.length > 0 ? outcome.maps[0].id : get().selectedMapId;
      set((s) => ({
        ...(outcome.loaded_rom || outcome.loaded_project ? EMPTY_ROM_FIELDS : {}),
        ...applySessionSummaryState(outcome.session, selectedId),
        maps: outcome.loaded_definitions || outcome.loaded_project || outcome.maps.length > 0 ? outcome.maps : s.maps,
        verificationVerdict: outcome.verification ?? s.verificationVerdict,
        romRevision: s.romRevision + 1,
        mapsRevision: s.mapsRevision + (outcome.loaded_definitions ? 1 : 0),
        workspaceRevision: outcome.session.workspace_revision ?? s.workspaceRevision + 1,
      }));
      saveDesktopDocMeta(get());
      void hydrateAndSyncMaps(get().maps, null, outcome.session.active_doc_id, myDocSeq, myDefSeq);
      void get().refreshSafetyOverview();
      return outcome;
    }

    if (outcome.loaded_project && outcome.localProjectJson) {
      await get().importKiviProject(outcome.localProjectJson);
      if (outcome.verification) {
        set({ verificationVerdict: outcome.verification });
      }
      await get().refreshSafetyOverview();
      return outcome;
    }

    if (outcome.loaded_rom && outcome.localRomBytes) {
      const romName =
        files.find((f) => {
          const ins = outcome.inspections.find((i) => i.file_name === f.file_name);
          return ins?.category === 'rom';
        })?.file_name ?? 'Imported ROM';
      if (get().romDocuments.length > 0) {
        await get().openRomDocument(outcome.localRomBytes, { label: romName });
      } else {
        await get().loadRomBuffer(outcome.localRomBytes, undefined, { label: romName });
      }
    }

    if (outcome.loaded_definitions && !outcome.awaiting_confirmation) {
      const myDocSeq = docOpSeq;
      const myDefSeq = ++defOpSeq;
      const romBytes = get().romData;
      const slot = getActiveBrowserSlot(get().activeDocId);
      if (slot) {
        slot.maps = outcome.maps;
        slot.selectedMapId = outcome.maps[0]?.id ?? null;
        slot.verificationVerdict = outcome.verification;
      }
      set((s) => ({
        maps: outcome.maps,
        selectedMapId: outcome.maps[0]?.id ?? s.selectedMapId,
        verificationVerdict: outcome.verification,
        mapsRevision: s.mapsRevision + 1,
        workspaceRevision: s.workspaceRevision + 1,
        activeMatrix: null,
        baseMatrix: null,
        rawMatrix: null,
      }));
      await hydrateAndSyncMaps(outcome.maps, romBytes, get().activeDocId, myDocSeq, myDefSeq);
    } else if (outcome.verification) {
      set({ verificationVerdict: outcome.verification });
    }

    await get().refreshSafetyOverview();
    return outcome;
  },

  verifyWorkspaceDefinitions: async () => {
    const mySeq = ++verifySeq;
    const myDocSeq = docOpSeq;
    const myDefSeq = defOpSeq;
    const myDocId = get().activeDocId;
    const state = get();
    if (!state.romLoaded && !state.romData) return null;
    const verdict = await bridgeVerifyWorkspaceDefinitions(state.romData, state.maps);
    if (
      mySeq !== verifySeq ||
      myDocSeq !== docOpSeq ||
      myDefSeq !== defOpSeq ||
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
    const mySeq = ++verifySeq;
    const myDocSeq = docOpSeq;
    const myDefSeq = defOpSeq;
    const myDocId = get().activeDocId;
    const state = get();
    if (!state.romLoaded && !state.romData) return;

    const overview = await bridgeGetWorkspaceSafetyOverview(state.romData, state.maps);
    if (
      !overview ||
      mySeq !== verifySeq ||
      myDocSeq !== docOpSeq ||
      myDefSeq !== defOpSeq ||
      get().activeDocId !== myDocId
    ) {
      return;
    }
    const memMap =
      overview.memory_map ??
      (await bridgeAnalyzeWorkspaceMemoryMap(myDocId, get().romData, get().maps));
    if (mySeq !== verifySeq || myDocSeq !== docOpSeq || get().activeDocId !== myDocId) return;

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
      checksumCoverage: overview.checksum_coverage,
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

  clearRecentRoms: () => set({ recentRoms: [] }),

  reset: () => {
    clearMatrixCache();
    docOpSeq += 1;
    defOpSeq += 1;
    extractSeq += 1;
    checksumSeq += 1;
    verifySeq += 1;
    browserDocs = [];
    browserRevision = 0;
    desktopDocMeta.clear();
    set({ ...EMPTY_ROM_FIELDS, recentRoms: [] });
  },
}));
