/**
 * Pure controller logic for CalibrationWorkbenchModal.
 *
 * Keeps IPC and validation separate from React state so node --test can
 * pin empty-ROM, no-backend, base-offset, checksum, and solver paths.
 */

import {
  bitsSignedToDtype,
  bridgeApplyMapSelectionEdit,
  bridgeApplyXdfPatch,
  bridgeAutoDetectChecksums,
  bridgeBlindAutomapV2,
  bridgeClassifyBlindTables,
  bridgeFindMigratedMaps,
  bridgeFindSimilarMaps,
  bridgeInterpolateMapRegion,
  bridgeListChecksumEngines,
  bridgeParseA2lContent,
  bridgeParseDamosContent,
  bridgeParseXdfFullDetails,
  bridgeRepairChecksum,
  bridgeSolveFactorOffset,
  littleBoolToEndian,
  type A2lImportSummary,
  type A2lMapSummary,
  type ApplyXdfPatchResult,
  type BlindTable,
  type CellSelection,
  type ChecksumEngineInfo,
  type ChecksumRepairMode,
  type DamosEntrySummary,
  type DamosImportSummary,
  type DetectedChecksumMatch,
  type FactorOffsetSolution,
  type MapClassification,
  type PatchDef,
  type RegionInterpOptions,
  type RegionInterpResult,
  type RepairChecksumResult,
  type SelectionEditOp,
  type SimilarMapHit,
  type SimilarMapOptions,
  type SimilarMapSpec,
  type XdfFullDefinitions,
} from '../../lib/workbenchBridge.ts';
import type { MapConfirmationReport } from '../../lib/confidenceProvenanceContract.ts';
import {
  bridgeBlindV3ScanWorkspaceStream,
  type BlindAutoWorkspaceReport,
  type BlindV3TableEntry,
  type MapRelationshipKind,
  type MapRelationshipRecord,
} from '../../lib/bridge/scannerV3Bridge.ts';
import type { DType, Endian, MapDef } from '../../types/kivi.ts';
import {
  type ClassificationEpoch,
  isAcceptedClassification,
  isClassificationEpochCurrent,
} from '../../lib/ruleMatchingContract.ts';

export type BlindClassificationEpoch = ClassificationEpoch;

export function isBlindEpochCurrent(
  expected: BlindClassificationEpoch,
  current: BlindClassificationEpoch
): boolean {
  return isClassificationEpochCurrent(expected, current);
}

export type WorkbenchState<T> =
  | { kind: 'ok'; data: T }
  | { kind: 'no-backend'; message: string }
  | { kind: 'error'; message: string };

export const NO_BACKEND_MSG =
  'This workbench operation requires the Tauri desktop backend. The browser build does not bundle native calibration engines.';

export const NO_ROM_MSG = 'Load a binary ROM image first.';

export const STALE_BLIND_SCAN_MSG =
  'ROM changed while Blind V2 scan was running; stale results discarded.';

export interface ClassifiedBlindEntry {
  table: BlindTable;
  classification: MapClassification | null;
  confirmation?: MapConfirmationReport | null;
  structure_diagnostics?: {
    is_column_major?: boolean;
    packed_bitfield_suspected?: boolean;
    has_high_erasure_fraction?: boolean;
  } | null;
  canonical_identity?: { canonical_key?: string; is_column_major?: boolean } | null;
  normalized_label?: {
    folder_group?: string;
    semantic_category?: string;
    normalized_display_name?: string;
    user_reviewed_label?: string | null;
  } | null;
}

export function canonicalWorkspaceMapId(
  address: number,
  rows: number,
  cols: number,
  dtype: DType,
  endian: Endian,
  columnMajor = false,
  majorStrideBits = 0,
  minorStrideBits = 0
): string {
  const addrHex = Math.max(0, Math.trunc(address)).toString(16).padStart(6, '0');
  const endianTag = endian === 'little' ? 'le' : 'be';
  let id = `blind_v3_${addrHex}_${Math.max(1, rows)}x${Math.max(1, cols)}_${dtype}_${endianTag}`;
  if (columnMajor) id += '_cm';
  if (majorStrideBits !== 0) id += `_ms${majorStrideBits}`;
  if (minorStrideBits !== 0) id += `_ns${minorStrideBits}`;
  return id;
}

export interface BlindV2RunOptions {
  includeCurves: boolean;
  include8bit: boolean;
  include32bit: boolean;
  maxTables?: number;
  includeFlat?: boolean;
}

export function parseAddressInput(raw: string): number | null {
  const s = raw.trim();
  if (!s) return null;
  if (/^0x[0-9a-fA-F]+$/.test(s)) {
    const val = Number.parseInt(s.slice(2), 16);
    return Number.isSafeInteger(val) && val >= 0 ? val : null;
  }
  if (/^[0-9]+$/.test(s)) {
    const val = Number.parseInt(s, 10);
    return Number.isSafeInteger(val) && val >= 0 ? val : null;
  }
  return null;
}

export async function runBlindV2WithClassification(
  rom: Uint8Array | null,
  options: BlindV2RunOptions,
  blindFn: typeof bridgeBlindAutomapV2 = bridgeBlindAutomapV2,
  classifyFn: typeof bridgeClassifyBlindTables = bridgeClassifyBlindTables,
  workspaceLoaded = false,
  isEpochStillCurrent?: () => boolean
): Promise<WorkbenchState<BlindV3TableEntry[]>> {
  if ((!rom || rom.length === 0) && !workspaceLoaded) {
    return { kind: 'error', message: NO_ROM_MSG };
  }
  if (
    options.maxTables !== undefined &&
    (!Number.isFinite(options.maxTables) || options.maxTables < 1)
  ) {
    return { kind: 'error', message: 'Max tables limit must be at least 1 when set.' };
  }
  try {
    const tables = await blindFn(
      rom,
      options.includeCurves,
      options.include8bit,
      options.include32bit,
      options.maxTables,
      options.includeFlat
    );
    if (isEpochStillCurrent && !isEpochStillCurrent()) {
      return { kind: 'error', message: STALE_BLIND_SCAN_MSG };
    }
    if (tables === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    if (tables.length === 0) return { kind: 'ok', data: [] };

    const classifications = await classifyFn(tables, rom, null);
    if (isEpochStillCurrent && !isEpochStillCurrent()) {
      return { kind: 'error', message: STALE_BLIND_SCAN_MSG };
    }
    const paired: BlindV3TableEntry[] = tables.map((table, idx) => ({
      table,
      classification: classifications ? classifications[idx] ?? null : null,
    }));
    return { kind: 'ok', data: paired };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

/**
 * Runs workspace Blind Auto V3 (including per-map Phase 1D.3 confirmation & provenance)
 * when available, falling back to V2 discovery + classification when running outside
 * a loaded desktop workspace or offline test harnesses.
 */
export async function runBlindAutoScanWithV3AndConfirmation(
  rom: Uint8Array | null,
  options: BlindV2RunOptions,
  v3ScanFn: typeof bridgeBlindV3ScanWorkspaceStream = bridgeBlindV3ScanWorkspaceStream,
  blindFn: typeof bridgeBlindAutomapV2 = bridgeBlindAutomapV2,
  classifyFn: typeof bridgeClassifyBlindTables = bridgeClassifyBlindTables,
  workspaceLoaded = false,
  isEpochStillCurrent?: () => boolean,
  onV3Report?: (report: BlindAutoWorkspaceReport) => void
): Promise<WorkbenchState<BlindV3TableEntry[]>> {
  if ((!rom || rom.length === 0) && !workspaceLoaded) {
    return { kind: 'error', message: NO_ROM_MSG };
  }
  if (
    options.maxTables !== undefined &&
    (!Number.isFinite(options.maxTables) || options.maxTables < 1)
  ) {
    return { kind: 'error', message: 'Max tables limit must be at least 1 when set.' };
  }
  if (workspaceLoaded) {
    try {
      const report = await v3ScanFn(
        {
          include_curves: options.includeCurves,
          include_8bit: options.include8bit,
          include_32bit: options.include32bit,
          include_flat: options.includeFlat ?? false,
          max_tables: options.maxTables,
          dtc_min_entries: 10,
          run_checksum_sweep: true,
        },
        () => {}
      );
      if ((isEpochStillCurrent && !isEpochStillCurrent()) || report?.is_stale) {
        return { kind: 'error', message: STALE_BLIND_SCAN_MSG };
      }
      if (report !== null) {
        onV3Report?.(report);
        const mapped: BlindV3TableEntry[] = report.core.tables.map((entry) => ({
          table: entry.table,
          classification: entry.classification ?? null,
          confirmation: entry.confirmation ?? null,
          structure_diagnostics: entry.structure_diagnostics ?? null,
          canonical_identity: entry.canonical_identity ?? null,
          normalized_label: entry.normalized_label ?? null,
        }));
        return { kind: 'ok', data: mapped };
      }
    } catch (err) {
      return { kind: 'error', message: String(err) };
    }
  }
  return runBlindV2WithClassification(
    rom,
    options,
    blindFn,
    classifyFn,
    workspaceLoaded,
    isEpochStillCurrent
  );
}

export function isCleanWorkspaceBlindEntry(entry: ClassifiedBlindEntry): boolean {
  if (entry.table.is_flat) return false;
  if (entry.confirmation?.outcome === 'contradicted') return false;
  if (entry.classification?.status === 'conflict') return false;
  if (entry.classification?.rule_id === 'M9_STRUCTURAL_AMBIGUITY_OR_BITFIELD') return false;
  if (entry.structure_diagnostics?.packed_bitfield_suspected) return false;
  if (entry.structure_diagnostics?.has_high_erasure_fraction) return false;
  // M9 is emitted on the confirmation layer (`decision_rule_id`), never on the
  // classification; checking only `classification.rule_id` let non-bitfield
  // 3-way structural ambiguity leak into Map Explorer.
  if (entry.confirmation?.decision_rule_id === 'M9_STRUCTURAL_AMBIGUITY_OR_BITFIELD') return false;
  return true;
}

const SUPPRESSED_DUP_RELATIONSHIPS = new Set<MapRelationshipKind>([
  'EXACT_DUPLICATE',
  'SAME_ADDRESS_DIFFERENT_LAYOUT',
  'POSSIBLE_ALIAS',
  'OVERLAPPING_CANDIDATE',
]);

type EntryRankTuple = readonly [number, number, number, number, number];

/**
 * Mirrors `entry_rank_key` in `crates/kivi-scanner/src/xdf_export.rs`.
 * `Math.max(0, NaN)` is `NaN`, which would poison the lexicographic compare and
 * evict a real twin; `Number.isFinite` keeps a missing score at zero instead.
 */
function computeEntryRank(idx: number, entry: ClassifiedBlindEntry): EntryRankTuple {
  const accepted = isAcceptedClassification(entry.classification) ? 1 : 0;
  const notGeneric =
    accepted && entry.classification?.specificity_tier !== 'generic_fallback' ? 1 : 0;
  const rows = Math.max(1, Math.trunc(entry.table.rows) || 1);
  const cols = Math.max(1, Math.trunc(entry.table.cols) || 1);
  const cells = rows * cols;
  const rawQuality = entry.table.quality_score;
  const quality = Number.isFinite(rawQuality)
    ? Math.trunc(Math.max(0, rawQuality as number) * 1000)
    : 0;
  return [notGeneric, accepted, cells, quality, -idx];
}

function compareRankTuples(a: EntryRankTuple, b: EntryRankTuple): number {
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return a[i] - b[i];
  }
  return 0;
}

export function filterCleanBlindEntriesForWorkspace<T extends ClassifiedBlindEntry>(
  entries: readonly T[],
  relationships: readonly Pick<MapRelationshipRecord, 'left_key' | 'right_key' | 'relationship'>[] = []
): T[] {
  // Clean first, rank second. Ranking an unclean entry lets it beat a clean
  // twin; the unclean one is then dropped, so both disappear.
  const clean = entries.filter(isCleanWorkspaceBlindEntry);
  const rankByKey = new Map<string, EntryRankTuple>();
  clean.forEach((e, idx) => {
    const key = e.canonical_identity?.canonical_key;
    if (!key) return;
    const rank = computeEntryRank(idx, e);
    const existing = rankByKey.get(key);
    // Shared canonical key (exact duplicates): keep the stronger rank.
    if (!existing || compareRankTuples(rank, existing) > 0) rankByKey.set(key, rank);
  });
  if (rankByKey.size === 0) return clean;

  const suppressed = new Set<string>();
  if (relationships.length > 0) {
    const edges = new Map<string, string[]>();
    const addEdge = (from: string, to: string) => {
      const list = edges.get(from);
      if (list) list.push(to);
      else edges.set(from, [to]);
    };
    for (const rel of relationships) {
      if (!SUPPRESSED_DUP_RELATIONSHIPS.has(rel.relationship)) continue;
      // Self-edge: two exact duplicates sharing a canonical key. Suppressing the
      // key would erase every copy; winning index deduplication happens below.
      if (rel.left_key === rel.right_key) continue;
      if (!rankByKey.has(rel.left_key) || !rankByKey.has(rel.right_key)) continue;
      addEdge(rel.left_key, rel.right_key);
      addEdge(rel.right_key, rel.left_key);
    }

    // Greedy best-first: a candidate already beaten cannot eliminate a third.
    const order = [...rankByKey.entries()].sort((a, b) => -compareRankTuples(a[1], b[1]));
    for (const [key] of order) {
      if (suppressed.has(key)) continue;
      for (const neighbour of edges.get(key) ?? []) {
        if (neighbour !== key) suppressed.add(neighbour);
      }
    }
  }

  return clean.filter((entry, idx) => {
    const key = entry.canonical_identity?.canonical_key;
    if (!key) return true;
    if (suppressed.has(key)) return false;
    const best = rankByKey.get(key);
    return !best || best[4] === -idx;
  });
}

export function formatBlindHexAddress(address: number): string {
  return Math.max(0, Math.trunc(address)).toString(16).toUpperCase().padStart(6, '0');
}

export function formatBlindFallbackName(
  table: Pick<BlindTable, 'address' | 'rows' | 'cols' | 'is_curve'>,
  dtypeUpper: string
): string {
  const addrHex = formatBlindHexAddress(table.address);
  return table.is_curve || table.rows <= 1
    ? `${table.cols}-pt ${dtypeUpper} Curve (0x${addrHex})`
    : `${table.rows}x${table.cols} ${dtypeUpper} Map (0x${addrHex})`;
}

export function normalizeBlindCategoryName(rawCategory: string): string {
  const clean = rawCategory.trim().replace(/^Auto-Detected\s*\/\s*/i, '').trim();
  if (!clean) return 'Unknown / Unclassified';
  const lower = clean.toLowerCase();
  if (lower.includes('unused') || lower.includes('flat')) return 'Unused & Flat';
  if (lower === 'unknown' || lower === 'unclassified' || lower === 'auto-detected') {
    return 'Unknown / Unclassified';
  }
  if (lower === 'engine calibration') return 'Engine Calibration';
  if (lower.includes('curves') || lower.includes('compensation')) return 'Curves & Compensation';
  if (lower.includes('boost') || lower.includes('turbo')) return 'Boost & Turbo';
  if (lower.includes('throttle') || lower.includes('torque') || lower.includes('driveability')) {
    return 'Torque & Throttle';
  }
  if (lower.includes('limiter') || lower.includes('protection')) return 'Limiters & Protection';
  if (lower.includes('fuel') || lower.includes('injection')) return 'Fuel & Injection';
  if (lower.includes('ignition') || lower.includes('timing') || lower.includes('spark')) {
    return 'Ignition & Timing';
  }
  if (
    lower.includes('airflow') ||
    /\b(?:air|load|ve)\b/.test(lower) ||
    lower.includes('maf') ||
    lower.includes('volumetric')
  ) {
    return 'Airflow & Load';
  }
  if (lower.includes('lambda') || lower.includes('afr') || lower.includes('ho2') || lower.includes('closed loop')) {
    return 'Lambda & AFR';
  }
  if (lower.includes('idle') || lower.includes('thermal') || lower.includes('temp')) {
    return 'Idle & Thermal';
  }
  if (lower.includes('diagnostic') || lower.includes('dtc')) return 'Diagnostics & DTC';
  if (lower.includes('traction')) return 'Traction Control';
  if (lower.includes('quickshifter') || lower.includes('gear')) return 'Quickshifter & Gear';
  if (lower.includes('valvetrain') || lower.includes('exhaust')) return 'Valvetrain & Exhaust';
  return clean;
}

export function isGenericFallbackEntry(
  classification: MapClassification | null | undefined
): boolean {
  return (
    isAcceptedClassification(classification) &&
    classification?.specificity_tier === 'generic_fallback'
  );
}

function blindAxisToMapAxis(ax: NonNullable<BlindTable['x_axis']>): NonNullable<MapDef['x_axis']> {
  return {
    address: ax.address,
    length: ax.points,
    dtype: ax.is_16bit ? 'u16' : 'u8',
    endian: littleBoolToEndian(ax.little_endian),
    scaling: {
      equation: ax.suggested_equation || 'X',
      unit: ax.suggested_unit || '',
      decimals: ax.suggested_decimals ?? 0,
    },
    source: 'external',
    provenance: 'inferred',
    raw_values: [...ax.values],
    state_reason: 'Heuristically inferred axis from blind scan; verify against ECU definition',
    values:
      ax.suggested_values && ax.suggested_values.length === ax.points
        ? ax.suggested_values
        : ax.values,
  };
}

export function blindTableToMapDef(
  entry: ClassifiedBlindEntry,
  _index: number
): MapDef {
  const { table, classification } = entry;
  const accepted = isAcceptedClassification(classification) ? classification : null;
  const isFloat32 = Boolean(table.is_float && table.cell_bits === 32);
  const dtype: DType = isFloat32
    ? 'f32'
    : bitsSignedToDtype(table.cell_bits, Boolean(table.is_signed));
  const endian: Endian = littleBoolToEndian(table.little_endian);
  const addrHex = formatBlindHexAddress(table.address);
  const isCurve = Boolean(table.is_curve || table.rows <= 1);
  const dtypeUpper = dtype.toUpperCase();
  const cleanRole = accepted?.role_name.replace(/\s+/g, ' ').trim();
  const reviewedName =
    entry.normalized_label?.user_reviewed_label && entry.normalized_label?.normalized_display_name
      ? entry.normalized_label.normalized_display_name.trim()
      : '';
  const name = reviewedName
    ? reviewedName
    : cleanRole
      ? `${cleanRole} (0x${addrHex})`
      : entry.normalized_label?.normalized_display_name?.trim() ||
        formatBlindFallbackName(table, dtypeUpper);
  const normalizedFolderGroup = entry.normalized_label?.folder_group?.trim();
  let category: string;
  if (table.is_flat) {
    category = 'Auto-Detected / Unused & Flat';
  } else if (accepted) {
    const normCat = normalizeBlindCategoryName(accepted.category);
    if (accepted.specificity_tier === 'generic_fallback') {
      category =
        normCat === 'Unknown / Unclassified'
          ? 'Auto-Detected / Unknown'
          : `Auto-Detected / Suspected / ${normCat}`;
    } else if (normalizedFolderGroup && normalizedFolderGroup !== 'Auto-Detected / Unknown') {
      category = normalizedFolderGroup;
    } else {
      category = normCat === 'Unknown / Unclassified' ? 'Auto-Detected / Unknown' : `Auto-Detected / ${normCat}`;
    }
  } else {
    category = isCurve
      ? 'Auto-Detected / Unclassified / 1D Curves'
      : 'Auto-Detected / Unclassified / 2D Tables';
  }
  const origin =
    entry.confirmation || entry.canonical_identity || entry.normalized_label
      ? 'blind_v3'
      : 'blind_scan';
  const scaling = accepted
    ? {
        equation: accepted.equation,
        unit: accepted.unit,
        decimals: accepted.decimals,
      }
    : {
        equation: table.suggested_scaling.equation || 'X',
        unit: table.suggested_scaling.unit || '',
        decimals: table.suggested_scaling.decimals ?? 2,
      };

  const columnMajor = Boolean(
    entry.canonical_identity?.is_column_major ?? entry.structure_diagnostics?.is_column_major
  );
  const majorStrideBits = table.major_stride_bits ?? 0;
  const minorStrideBits = table.minor_stride_bits ?? 0;

  return {
    id: canonicalWorkspaceMapId(
      table.address,
      table.rows,
      table.cols,
      dtype,
      endian,
      columnMajor,
      majorStrideBits,
      minorStrideBits
    ),
    name,
    category,
    origin,
    ...(entry.canonical_identity?.canonical_key
      ? { canonical_key: entry.canonical_identity.canonical_key }
      : {}),
    address: table.address,
    rows: table.rows,
    cols: table.cols,
    dtype,
    endian,
    column_major: columnMajor,
    major_stride_bits: majorStrideBits,
    minor_stride_bits: minorStrideBits,
    scaling,
    x_axis: table.x_axis ? blindAxisToMapAxis(table.x_axis) : null,
    y_axis: table.y_axis ? blindAxisToMapAxis(table.y_axis) : null,
  };
}

export async function runImportA2l(
  content: string,
  fn: typeof bridgeParseA2lContent = bridgeParseA2lContent
): Promise<WorkbenchState<A2lImportSummary>> {
  if (!content.trim()) return { kind: 'error', message: 'A2L text input is empty.' };
  try {
    const res = await fn(content);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export async function runImportDamos(
  content: string,
  fn: typeof bridgeParseDamosContent = bridgeParseDamosContent
): Promise<WorkbenchState<DamosImportSummary>> {
  if (!content.trim()) return { kind: 'error', message: 'DAMOS text input is empty.' };
  try {
    const res = await fn(content);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export async function runImportXdfFull(
  xml: string,
  fn: typeof bridgeParseXdfFullDetails = bridgeParseXdfFullDetails
): Promise<WorkbenchState<XdfFullDefinitions>> {
  if (!xml.trim()) return { kind: 'error', message: 'XDF XML input is empty.' };
  try {
    const res = await fn(xml);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export function a2lEntryToMapDef(entry: A2lMapSummary, baseAddress = 0): MapDef {
  const offset = entry.address >= baseAddress ? entry.address - baseAddress : entry.address;
  const rows = Math.max(1, entry.rows || 1);
  const cols = Math.max(1, entry.cols || 1);
  const validDtypes = new Set<DType>(['u8', 'i8', 'u16', 'i16', 'u32', 'i32', 'f32']);
  const dtype: DType =
    entry.dtype && validDtypes.has(entry.dtype as DType)
      ? (entry.dtype as DType)
      : entry.record_layout.toUpperCase().includes('UBYTE')
        ? 'u8'
        : 'u16';
  const endian: Endian = entry.endian === 'big' ? 'big' : 'little';
  return {
    id: `a2l_${entry.name}_${offset.toString(16)}`,
    name: entry.name,
    category:
      entry.kind === 'VALUE' ? 'A2L Constants' : entry.kind === 'CURVE' ? 'A2L Curves' : 'A2L Maps',
    origin: 'definition',
    address: offset,
    rows,
    cols,
    dtype,
    endian,
    column_major: Boolean(entry.column_major),
    kind: entry.kind === 'VALUE' ? 'constant' : 'table',
    scaling: {
      equation: entry.equation?.trim() || 'X',
      unit: entry.unit || '',
      decimals: 2,
    },
    x_axis: null,
    y_axis: null,
  };
}

export function damosEntryToMapDef(entry: DamosEntrySummary, baseAddress = 0): MapDef {
  const offset = entry.address >= baseAddress ? entry.address - baseAddress : entry.address;
  const rows = Math.max(1, entry.rows || 1);
  const cols = Math.max(1, entry.cols || 1);
  const bits = entry.elem_bytes === 4 ? 32 : entry.elem_bytes === 2 ? 16 : 8;
  return {
    id: `damos_${entry.name}_${offset.toString(16)}`,
    name: entry.name,
    category: entry.is_1d_curve ? 'DAMOS Curves' : 'DAMOS Maps',
    origin: 'definition',
    address: offset,
    rows,
    cols,
    dtype: bitsSignedToDtype(bits, entry.is_signed),
    endian: entry.endian === 'big' ? 'big' : 'little',
    column_major: entry.column_major ?? false,
    scaling: {
      equation: entry.equation?.trim() || 'X',
      unit: entry.unit || '',
      decimals: 2,
    },
    x_axis: null,
    y_axis: null,
  };
}

export async function runXdfPatchToggle(
  rom: Uint8Array | null,
  patch: PatchDef,
  revert: boolean,
  fn: typeof bridgeApplyXdfPatch = bridgeApplyXdfPatch
): Promise<WorkbenchState<ApplyXdfPatchResult>> {
  if (!rom || rom.length === 0) return { kind: 'error', message: NO_ROM_MSG };
  try {
    const res = await fn(rom, patch, revert);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export async function runSimilaritySearch(
  mode: 'in-rom' | 'cross-rom',
  sourceRom: Uint8Array | null,
  targetRom: Uint8Array | null,
  spec: SimilarMapSpec,
  options: SimilarMapOptions,
  inRomFn: typeof bridgeFindSimilarMaps = bridgeFindSimilarMaps,
  crossRomFn: typeof bridgeFindMigratedMaps = bridgeFindMigratedMaps
): Promise<WorkbenchState<SimilarMapHit[]>> {
  if (!sourceRom || sourceRom.length === 0) return { kind: 'error', message: NO_ROM_MSG };
  if (spec.rows < 1 || spec.cols < 1) {
    return { kind: 'error', message: 'Rows and cols must be at least 1.' };
  }
  try {
    if (mode === 'cross-rom') {
      if (!targetRom || targetRom.length === 0) {
        return { kind: 'error', message: 'Load a target ROM binary for cross-ROM map migration.' };
      }
      const res = await crossRomFn(sourceRom, targetRom, spec, options);
      if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
      return { kind: 'ok', data: res };
    }
    const res = await inRomFn(spec, options);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export function similarHitToMapDef(
  hit: SimilarMapHit,
  idx: number,
  prefix: string,
  signed = false
): MapDef {
  return {
    id: `${prefix}_${hit.address.toString(16)}_${idx}`,
    name: `${prefix.toUpperCase()} @ 0x${hit.address.toString(16).toUpperCase()} (r=${hit.pearson_r.toFixed(3)})`,
    category: prefix === 'migrated' ? 'Migrated Maps' : 'Similar Maps',
    origin: 'blind_scan',
    address: hit.address,
    rows: hit.rows,
    cols: hit.cols,
    dtype: bitsSignedToDtype(hit.cell_bits, signed),
    endian: littleBoolToEndian(hit.little_endian),
    scaling: { equation: 'X', unit: '', decimals: 2 },
    x_axis: null,
    y_axis: null,
  };
}

export async function runListChecksumEngines(
  fn: typeof bridgeListChecksumEngines = bridgeListChecksumEngines
): Promise<WorkbenchState<ChecksumEngineInfo[]>> {
  try {
    const res = await fn();
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export async function runAutoDetectChecksums(
  rom: Uint8Array | null,
  fn: typeof bridgeAutoDetectChecksums = bridgeAutoDetectChecksums,
  workspaceLoaded = false
): Promise<WorkbenchState<DetectedChecksumMatch[]>> {
  if ((!rom || rom.length === 0) && !workspaceLoaded) return { kind: 'error', message: NO_ROM_MSG };
  try {
    const res = await fn(rom);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export async function runRepairChecksum(
  rom: Uint8Array | null,
  algorithmId: string,
  mode: ChecksumRepairMode,
  fn: typeof bridgeRepairChecksum = bridgeRepairChecksum
): Promise<WorkbenchState<RepairChecksumResult>> {
  if (!rom || rom.length === 0) return { kind: 'error', message: NO_ROM_MSG };
  try {
    const res = await fn(rom, algorithmId, mode);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export async function runSelectionEdit(
  matrix: number[][] | null,
  selection: CellSelection,
  op: SelectionEditOp,
  fn: typeof bridgeApplyMapSelectionEdit = bridgeApplyMapSelectionEdit
): Promise<WorkbenchState<number[][]>> {
  if (!matrix || matrix.length === 0) {
    return { kind: 'error', message: 'Select a map with loaded matrix cells first.' };
  }
  try {
    const res = await fn(matrix, selection, op);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export async function runRegionInterpolation(
  matrix: number[][] | null,
  selection: CellSelection,
  options: RegionInterpOptions,
  fn: typeof bridgeInterpolateMapRegion = bridgeInterpolateMapRegion
): Promise<WorkbenchState<RegionInterpResult>> {
  if (!matrix || matrix.length === 0) {
    return { kind: 'error', message: 'Select a map with loaded matrix cells first.' };
  }
  try {
    const res = await fn(matrix, selection, options);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}

export async function runFactorOffsetSolve(
  p1: [number, number],
  p2: [number, number],
  p3: [number, number] | null,
  swapInputOutput: boolean,
  fn: typeof bridgeSolveFactorOffset = bridgeSolveFactorOffset
): Promise<WorkbenchState<FactorOffsetSolution>> {
  const pts = p3 ? [p1, p2, p3] : [p1, p2];
  if (pts.some(([x, y]) => !Number.isFinite(x) || !Number.isFinite(y))) {
    return { kind: 'error', message: 'All solver point coordinates must be finite numbers.' };
  }
  try {
    const res = await fn(p1, p2, p3, swapInputOutput);
    if (res === null) return { kind: 'no-backend', message: NO_BACKEND_MSG };
    return { kind: 'ok', data: res };
  } catch (err) {
    return { kind: 'error', message: String(err) };
  }
}
