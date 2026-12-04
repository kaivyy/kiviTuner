/**
 * Typed bridge for kiviTuner's Calibration Workbench:
 * Blind V2 auto-map, semantic classifier, A2L/DAMOS/full-XDF import & patch,
 * similar/migrated map matching, multi-ECU checksum engines (including MG1 GF(2)
 * keep-CRC), matrix selection edits, interpolation, and conversion solvers.
 */

import { Channel, invoke } from '@tauri-apps/api/core';
import { isDesktopApp } from './tauriBridge.ts';
import { isMissingTauriHandlerError } from './bridge/romBridge.ts';
import {
  type ClassificationStatus,
  type MapClassifierDb,
  type SpecificityTier,
  validateClassifierDbLocal,
} from './ruleMatchingContract.ts';
import type { ScanProgressEvent, UndoStatus } from './bridge/windowBridge.ts';
import type {
  ConstantDef,
  DType,
  Endian,
  FlagDef,
  MapDef,
  PatchDef,
  PatchEntryDef,
  SignatureMatchResult,
  XdfChecksumDef,
} from '../types/kivi.ts';
import {
  applyPatchSafeTs,
  inspectPatchStatusTs,
  matchDefaultDefSignaturesTs,
} from './xdfChecksumPatch.ts';
import {
  definitionsToWorkspaceMaps,
  parseXdfFull,
  type XdfWorkspacePayload,
} from './xdfParser.ts';
import { bulkEditMapsTs, type BulkEditOp, type BulkEditReport } from './xdfBulkEdit.ts';
import { parseDelimitedXdfTs } from './csvXdfImport.ts';
import { detectCircularReferencesTs } from './equationEval.ts';
import { interpolateMatrixRegionTs } from './interpolation.ts';

export interface BlindAxis {
  address: number;
  points: number;
  is_16bit: boolean;
  little_endian: boolean;
  values: number[];
  suggested_name?: string;
  suggested_unit?: string;
  suggested_equation?: string;
  suggested_decimals?: number;
  suggested_values?: number[];
}

export interface SuggestedScaling {
  equation: string;
  unit: string;
  decimals: number;
  rationale: string;
}

export interface BlindTable {
  address: number;
  rows: number;
  cols: number;
  cell_bits: number;
  little_endian: boolean;
  major_stride_bits: number;
  minor_stride_bits: number;
  raw_min: number;
  raw_max: number;
  matrix: number[][];
  x_axis: BlindAxis | null;
  y_axis: BlindAxis | null;
  suggested_scaling: SuggestedScaling;
  label: string;
  is_signed?: boolean;
  is_float?: boolean;
  is_curve?: boolean;
  detector_source?: string;
  is_flat?: boolean;
  quality_score?: number;
}

export interface MapClassification {
  rule_id: string;
  group_name: string;
  role_name: string;
  category: string;
  unit: string;
  equation: string;
  factor: number;
  offset: number;
  decimals: number;
  min_region: string;
  max_region: string;
  is_proposal: boolean;
  rationale: string;
  status?: ClassificationStatus;
  specificity_tier?: SpecificityTier;
  conflicts?: string[];
  competing_rule_ids?: string[];
}

export interface A2lMapSummary {
  name: string;
  description: string;
  kind: string;
  address: number;
  rows: number;
  cols: number;
  record_layout: string;
  conversion: string;
  unit: string;
  equation?: string;
  dtype?: string;
  endian?: string;
  column_major?: boolean;
}

export interface A2lImportSummary {
  ecu_base_suggestions: number[];
  characteristic_count: number;
  map_count: number;
  curve_count: number;
  value_count: number;
  axis_pts_count: number;
  memory_segment_count: number;
  entries: A2lMapSummary[];
  diagnostics: string[];
}

export interface DamosEntrySummary {
  source: string;
  name: string;
  description: string;
  address: number;
  rows: number;
  cols: number;
  elem_bytes: number;
  is_signed: boolean;
  endian?: string;
  column_major?: boolean;
  is_2d_map: boolean;
  is_1d_curve: boolean;
  equation?: string;
  unit?: string;
}

export interface DamosImportSummary {
  ecu: string | null;
  family: string | null;
  base_address: number | null;
  ump_count: number;
  spz_total_count: number;
  spz_2d_map_count: number;
  spz_1d_curve_count: number;
  characteristic_count: number;
  entries: DamosEntrySummary[];
}

export type { PatchDef, PatchEntryDef, XdfChecksumDef };

export interface XdfFullDefinitions {
  maps: MapDef[];
  constants: ConstantDef[];
  flags: FlagDef[];
  patches: PatchDef[];
  checksums: XdfChecksumDef[];
}

export type PatchStatus =
  | 'Original'
  | 'Applied'
  | { Conflict: { entry_index: number; address: number } }
  | { OutOfBounds: { entry_index: number; address: number } };

export interface ApplyXdfPatchResult {
  rom: number[];
  status_after: PatchStatus;
}

export interface SimilarMapSpec {
  address: number;
  rows: number;
  cols: number;
  cell_bits: number;
  little_endian: boolean;
  is_signed: boolean;
}

export interface SimilarMapOptions {
  min_pearson_r: number;
  max_nrmse: number;
  max_rel_diff: number | null;
  stride_bytes: number;
  exclude_overlapping_source: boolean;
  max_results: number;
}

export interface SimilarMapHit {
  address: number;
  rows: number;
  cols: number;
  cell_bits: number;
  little_endian: boolean;
  pearson_r: number;
  nrmse: number;
  mean_abs_diff: number;
  max_rel_diff: number;
  is_exact_copy: boolean;
}

export type ChecksumRepairMode = 'UpdateChecksum' | 'CompensateKeepCrc';

export interface ChecksumEngineInfo {
  id: string;
  name: string;
  status: string;
  description: string;
  supports_keep_crc_mode: boolean;
}

export interface ChecksumBlockStatus {
  label: string;
  offset: number;
  start: number;
  end: number;
  stored: number;
  computed: number;
  width_bits: number;
  ok: boolean;
}

export interface DetectedChecksumMatch {
  algorithm_id: string;
  algorithm_name: string;
  status: string;
  notes: string;
  supports_keep_crc_mode: boolean;
  blocks: ChecksumBlockStatus[];
  all_ok: boolean;
}

export interface RepairChecksumResult {
  rom: number[];
  match_info: DetectedChecksumMatch;
}

export interface RepairChecksumWorkspaceResult {
  sha256: string;
  match_info: DetectedChecksumMatch;
  undo: UndoStatus;
}

export interface ApplyXdfPatchWorkspaceResult {
  sha256: string;
  status_after: PatchStatus;
  undo: UndoStatus;
}

export interface CellSelection {
  row_start: number;
  row_end: number;
  col_start: number;
  col_end: number;
}

export type SelectionEditOp =
  | { SetAbsolute: number }
  | { AddDelta: number }
  | { ScalePercent: number }
  | { ClampRange: { min: number; max: number } };

export type RegionInterpMode = 'Linear' | 'CubicCatmullRom';
export type RegionInterpAxes = 'HorizontalOnly' | 'VerticalOnly' | 'AllFourSides';

export interface RegionInterpOptions {
  mode: RegionInterpMode;
  axes: RegionInterpAxes;
  allow_extrapolation: boolean;
  fallback_all_sides: boolean;
}

export interface RegionInterpResult {
  matrix: number[][];
  applied_mode: RegionInterpMode;
  applied_axes: RegionInterpAxes;
  used_extrapolation: boolean;
}

export interface FactorOffsetSolution {
  factor: number;
  offset: number;
  reciprocal: boolean;
  reciprocal_num: number;
  reciprocal_den_offset: number;
  equation: string;
}

export async function bridgeBlindAutomapV2(
  romData: Uint8Array | null,
  includeCurves: boolean,
  include8bit: boolean,
  include32bit: boolean,
  maxTables?: number,
  includeFlat?: boolean
): Promise<BlindTable[] | null> {
  if (!isDesktopApp()) return null;
  if (!romData || romData.length === 0) {
    return await invoke<BlindTable[]>('blind_automap_v2_workspace', {
      includeCurves,
      include8bit,
      include32bit,
      maxTables: maxTables ?? null,
      includeFlat: includeFlat ?? false,
    });
  }
  return await invoke<BlindTable[]>('blind_automap_v2_rom', {
    romData: Array.from(romData),
    includeCurves,
    include8bit,
    include32bit,
    maxTables: maxTables ?? null,
    includeFlat: includeFlat ?? false,
  });
}

export async function bridgeBlindAutomapV2Stream(
  options: {
    includeCurves: boolean;
    include8bit: boolean;
    include32bit: boolean;
    maxTables?: number;
    includeFlat?: boolean;
  },
  onProgress: (event: ScanProgressEvent) => void
): Promise<BlindTable[] | null> {
  if (!isDesktopApp()) return null;
  const channel = new Channel<ScanProgressEvent>(onProgress);
  return await invoke<BlindTable[]>('blind_automap_v2_stream', {
    includeCurves: options.includeCurves,
    include8bit: options.include8bit,
    include32bit: options.include32bit,
    maxTables: options.maxTables ?? null,
    includeFlat: options.includeFlat ?? false,
    onProgress: channel,
  });
}

export async function bridgeClassifyBlindTables(
  tables: BlindTable[],
  rom?: Uint8Array | null,
  rulesJson?: string | null
): Promise<(MapClassification | null)[] | null> {
  if (rulesJson !== undefined && rulesJson !== null) {
    let parsed: MapClassifierDb;
    try {
      parsed = JSON.parse(rulesJson) as MapClassifierDb;
    } catch (err) {
      throw new Error(
        `Invalid map classifier rules JSON: ${err instanceof Error ? err.message : String(err)}`
      );
    }
    const validation = validateClassifierDbLocal(parsed);
    if (!validation.is_valid) {
      const details = validation.issues
        .slice(0, 5)
        .map((issue) =>
          issue.rule_id
            ? `${issue.group_name}/${issue.rule_id}: ${issue.message}`
            : `${issue.group_name}: ${issue.message}`
        )
        .join('; ');
      throw new Error(
        `Invalid map classifier rulepack (duplicates: [${validation.duplicate_rule_ids.join(', ')}]): ${details}`
      );
    }
  }
  if (!isDesktopApp()) return null;
  if (!rom || rom.length === 0) {
    return await invoke<(MapClassification | null)[]>('classify_blind_tables_workspace', {
      tables,
      useWorkspaceRom: true,
      rulesJson: rulesJson ?? null,
    });
  }
  return await invoke<(MapClassification | null)[]>('classify_blind_tables', {
    tables,
    rom: Array.from(rom),
    rulesJson: rulesJson ?? null,
  });
}

export async function bridgeParseA2lContent(content: string): Promise<A2lImportSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<A2lImportSummary>('parse_a2l_content', { content });
}

export async function bridgeParseDamosContent(content: string): Promise<DamosImportSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DamosImportSummary>('parse_damos_content', { content });
}

export async function bridgeImportA2lDefinitions(
  content: string,
  baseOffset?: number | null,
  loadIntoWorkspace = false
): Promise<MapDef[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<MapDef[]>('import_a2l_definitions_cmd', {
    content,
    baseOffset: baseOffset ?? null,
    loadIntoWorkspace,
  });
}

export async function bridgeImportDamosDefinitions(
  content: string,
  baseOffset?: number | null,
  loadIntoWorkspace = false
): Promise<MapDef[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<MapDef[]>('import_damos_definitions_cmd', {
    content,
    baseOffset: baseOffset ?? null,
    loadIntoWorkspace,
  });
}

export async function bridgeParseXdfFullDetails(xml: string): Promise<XdfFullDefinitions | null> {
  if (!isDesktopApp()) {
    const defs = parseXdfFull(xml);
    return {
      maps: defs.maps,
      constants: defs.constants,
      flags: defs.flags,
      patches: defs.patches ?? [],
      checksums: defs.checksums ?? [],
    };
  }
  return await invoke<XdfFullDefinitions>('parse_xdf_full_details', { xml });
}

export async function bridgeApplyXdfPatch(
  rom: Uint8Array | null,
  patch: PatchDef,
  revert: boolean
): Promise<ApplyXdfPatchResult | null> {
  if (!isDesktopApp()) {
    if (!rom) return null;
    const patched = applyPatchSafeTs(rom, patch, revert);
    const status_after = inspectPatchStatusTs(patched, patch);
    return {
      rom: Array.from(patched),
      status_after,
    };
  }
  return await invoke<ApplyXdfPatchResult>('apply_xdf_patch', {
    rom: rom ? Array.from(rom) : null,
    patch,
    revert,
  });
}

export async function bridgeFindSimilarMaps(
  source: SimilarMapSpec,
  options?: SimilarMapOptions | null
): Promise<SimilarMapHit[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<SimilarMapHit[]>('find_similar_maps', {
    source,
    options: options ?? null,
  });
}

export async function bridgeFindMigratedMaps(
  sourceRom: Uint8Array,
  targetRom: Uint8Array,
  source: SimilarMapSpec,
  options?: SimilarMapOptions | null
): Promise<SimilarMapHit[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<SimilarMapHit[]>('find_migrated_maps', {
    sourceRom: Array.from(sourceRom),
    targetRom: Array.from(targetRom),
    source,
    options: options ?? null,
  });
}

export async function bridgeListChecksumEngines(): Promise<ChecksumEngineInfo[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ChecksumEngineInfo[]>('list_checksum_engines');
}

export async function bridgeAutoDetectChecksums(
  rom?: Uint8Array | null
): Promise<DetectedChecksumMatch[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DetectedChecksumMatch[]>('auto_detect_checksums', {
    rom: rom ? Array.from(rom) : null,
  });
}

export async function bridgeRepairChecksum(
  rom: Uint8Array | null,
  algorithmId: string,
  mode: ChecksumRepairMode
): Promise<RepairChecksumResult | null> {
  if (!isDesktopApp()) return null;
  return await invoke<RepairChecksumResult>('repair_checksum', {
    rom: rom ? Array.from(rom) : null,
    algorithmId,
    mode,
  });
}

export async function bridgeApplyMapSelectionEdit(
  matrix: number[][],
  selection: CellSelection,
  op: SelectionEditOp
): Promise<number[][] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<number[][]>('apply_map_selection_edit', {
    matrix,
    selection,
    op,
  });
}

export async function bridgeInterpolateMapRegion(
  matrix: number[][],
  selection: CellSelection,
  options: RegionInterpOptions
): Promise<RegionInterpResult | null> {
  if (isDesktopApp()) {
    try {
      return await invoke<RegionInterpResult>('interpolate_map_region', {
        matrix,
        selection,
        options,
      });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri interpolate_map_region handler unavailable, falling back:', err);
    }
  }
  return interpolateMatrixRegionTs(matrix, selection, options);
}

export async function bridgeSolveFactorOffset(
  p1: [number, number],
  p2: [number, number],
  p3?: [number, number] | null,
  swapInputOutput = false
): Promise<FactorOffsetSolution | null> {
  if (!isDesktopApp()) return null;
  return await invoke<FactorOffsetSolution>('solve_factor_offset', {
    p1,
    p2,
    p3: p3 ?? null,
    swapInputOutput,
  });
}

export async function bridgeApplyXdfPatchWorkspace(
  patch: PatchDef,
  revert: boolean
): Promise<ApplyXdfPatchWorkspaceResult | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ApplyXdfPatchWorkspaceResult>('apply_xdf_patch_workspace', {
    patch,
    revert,
  });
}

export async function bridgeFindMigratedMapsWorkspaceRaw(
  targetRom: Uint8Array,
  source: SimilarMapSpec,
  options?: SimilarMapOptions | null
): Promise<SimilarMapHit[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<SimilarMapHit[]>('find_migrated_maps_workspace_raw', targetRom, {
    headers: {
      'x-spec-json': JSON.stringify({
        source,
        options: options ?? null,
      }),
    },
  });
}

export async function bridgeRepairChecksumWorkspace(
  algorithmId: string,
  mode: ChecksumRepairMode
): Promise<RepairChecksumWorkspaceResult | null> {
  if (!isDesktopApp()) return null;
  return await invoke<RepairChecksumWorkspaceResult>('repair_checksum_workspace', {
    algorithmId,
    mode,
  });
}

export function mapDtypeToBitsSigned(dtype: DType): { bits: number; signed: boolean } {
  switch (dtype) {
    case 'u8':
      return { bits: 8, signed: false };
    case 'i8':
      return { bits: 8, signed: true };
    case 'u16':
      return { bits: 16, signed: false };
    case 'i16':
      return { bits: 16, signed: true };
    case 'u32':
    case 'f32':
      return { bits: 32, signed: false };
    case 'i32':
      return { bits: 32, signed: true };
  }
}

export function bitsSignedToDtype(bits: number, signed: boolean): DType {
  if (bits === 8) return signed ? 'i8' : 'u8';
  if (bits === 32) return signed ? 'i32' : 'u32';
  return signed ? 'i16' : 'u16';
}

export function littleBoolToEndian(little: boolean): Endian {
  return little ? 'little' : 'big';
}

export async function bridgeParseDelimitedXdf(
  content: string,
  delimiter?: string,
  applyToWorkspace = true
): Promise<XdfWorkspacePayload> {
  if (isDesktopApp()) {
    return await invoke<XdfWorkspacePayload>('parse_delimited_xdf_cmd', {
      content,
      delimiter: delimiter ?? null,
      applyToWorkspace,
    });
  }
  const defs = parseDelimitedXdfTs(content, delimiter);
  const maps = definitionsToWorkspaceMaps(defs);
  return {
    maps,
    patches: defs.patches ?? [],
    checksums: defs.checksums ?? [],
    functions: defs.functions ?? [],
    header: defs.header,
    lookup_tables: defs.lookup_tables,
    sync_groups: defs.sync_groups,
    includes: defs.includes,
    include_overrides: defs.include_overrides,
    merges: defs.merges,
    signature_match: null,
  };
}

export async function bridgeBulkEditMaps(
  maps: MapDef[],
  targetIds: string[] | null,
  op: BulkEditOp,
  forceReadOnly = false
): Promise<{ report: BulkEditReport; maps: MapDef[] }> {
  if (isDesktopApp()) {
    return await invoke<{ report: BulkEditReport; maps: MapDef[]; maps_revision: number }>(
      'bulk_edit_workspace_maps_cmd',
      { targetIds, op, forceReadOnly }
    );
  }
  return bulkEditMapsTs(maps, targetIds, op, forceReadOnly);
}

export async function bridgeDetectCircularRefs(maps: MapDef[]): Promise<string[]> {
  if (isDesktopApp()) {
    return await invoke<string[]>('detect_xdf_circular_refs_cmd', { maps });
  }
  return detectCircularReferencesTs(maps);
}

export interface AdxSummary {
  title: string;
  author: string;
  baud: number;
  commands: Array<{ id: string; title: string }>;
  values: Array<{ id: string; title: string; units: string }>;
  bitmasks: Array<{ id: string; title: string }>;
  lookup_tables: Array<{ id: string; title: string; entries: Array<{ input: string; output: string }> }>;
  state_trackers: Array<{ id: string; title: string }>;
  trouble_code_tables: Array<{ id: string; title: string }>;
}

export function parseAdxLocalPreview(bytes: Uint8Array): AdxSummary {
  if (
    bytes.length >= 4 &&
    bytes[0] === 0x05 &&
    bytes[1] === 0x22 &&
    bytes[2] === 0x97 &&
    bytes[3] === 0x00
  ) {
    throw new Error('ADX definition is encrypted and cannot be parsed in plain XML mode');
  }
  const text =
    bytes.length >= 2 && bytes[0] === 0xff && bytes[1] === 0xfe
      ? new TextDecoder('utf-16le').decode(bytes.subarray(2))
      : new TextDecoder('utf-8').decode(bytes);
  const titleMatch = text.match(/<title>([\s\S]*?)<\/title>/i);
  const authorMatch = text.match(/<author>([\s\S]*?)<\/author>/i);
  const baudMatch = text.match(/<baud>(\d+)<\/baud>/i);
  const countMatches = (tag: string) =>
    Array.from(text.matchAll(new RegExp(`<${tag}\\b([^>]*)>`, 'gi'))).map((m, idx) => {
      const attrs = m[1] ?? '';
      const id = attrs.match(/\bid\s*=\s*"([^"]*)"/i)?.[1] ?? `${tag}_${idx + 1}`;
      const title = attrs.match(/\btitle\s*=\s*"([^"]*)"/i)?.[1] ?? id;
      const units = attrs.match(/\bunits\s*=\s*"([^"]*)"/i)?.[1] ?? '';
      return { id, title, units };
    });
  return {
    title: titleMatch?.[1]?.trim() || 'ADX Telemetry Definition',
    author: authorMatch?.[1]?.trim() || '',
    baud: baudMatch ? Number.parseInt(baudMatch[1], 10) || 0 : 0,
    commands: countMatches('ADXCSENDCOMMAND'),
    values: countMatches('ADXVALUE'),
    bitmasks: countMatches('ADXBITMASK'),
    lookup_tables: countMatches('ADXLOOKUPTABLE').map((t) => ({ ...t, entries: [] })),
    state_trackers: countMatches('ADXSTATETRACKER'),
    trouble_code_tables: countMatches('ADXTROUBLECODES'),
  };
}

export async function bridgeParseAdxDefinition(bytes: Uint8Array): Promise<AdxSummary> {
  if (isDesktopApp()) {
    return await invoke<AdxSummary>('parse_adx_definition_cmd', {
      bytes: Array.from(bytes),
    });
  }
  return parseAdxLocalPreview(bytes);
}

export function checkLocalSignatureMatch(
  romData: Uint8Array | null,
  patches: PatchDef[]
): SignatureMatchResult | null {
  if (!romData || patches.length === 0) return null;
  const res = matchDefaultDefSignaturesTs(romData, patches);
  return res.has_signatures ? res : null;
}

export * from './bridge/scannerV3Bridge.ts';
