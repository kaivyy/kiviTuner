/**
 * Typed IPC bridge for native ECU calibration engines:
 * fingerprinting, Denso SH descriptor & DTC scanners, 22+ OEM checksums,
 * blind checksum sweep, XDF checksums, Seed/Key registry,
 * motorcycle ECU write-boundary DB, and ECU XML / INI / KP / OLS / HEX / E92 / FRF codecs.
 */

import { Channel, invoke } from '@tauri-apps/api/core';
import type { BinaryHashes, MapDef } from '../../types/kivi.ts';
import type { ChecksumCoverage } from '../exportChecksumGuard.ts';
import type { PatchDef, PatchStatus, XdfChecksumDef } from '../workbenchBridge.ts';
import {
  inspectPatchStatusTs,
  repairXdfChecksumsTs,
  verifyXdfChecksumTs,
} from '../xdfChecksumPatch.ts';
import { parseXdfFull } from '../xdfParser.ts';
import { isDesktopApp } from './romBridge.ts';
import type { ScanProgressEvent } from './windowBridge.ts';

export interface EcuFingerprint {
  manufacturer: string;
  family: string;
  variant: string | null;
  cal_ids: string[];
  hw_numbers: string[];
  sw_numbers: string[];
  part_numbers: string[];
  confidence: number;
  evidence: string[];
  identity_status?: 'confirmed' | 'tentative' | 'conflict' | 'unknown';
  secondary_part_numbers?: string[];
  conflicts?: string[];
}

export interface DensoDescriptorMapHit {
  descriptor_offset: number;
  is_3d: boolean;
  cols: number;
  rows: number;
  ptr_x: number;
  ptr_y: number | null;
  ptr_z: number;
  element_bytes: number;
  smoothness: number;
}

export interface DtcCodeEntry {
  index: number;
  raw_code: number;
  formatted_code: string;
  switch_value: number | null;
}

export interface DtcTableCandidate {
  code_table_offset: number;
  big_endian: boolean;
  entry_count: number;
  switch_table_offset: number | null;
  entries: DtcCodeEntry[];
}

export interface OemAlgorithmInfo {
  id: string;
  name: string;
  family: string;
  supports_repair: boolean;
  description: string;
  coverage?: ChecksumCoverage;
  flasher_may_be_required?: boolean;
}

export interface OemChecksumBlock {
  label: string;
  start: number;
  end: number;
  store_offset: number | null;
  stored: number | null;
  computed: number | null;
  width_bits: number;
  correctable: boolean;
  ok: boolean;
  status: string;
}

export interface OemChecksumReport {
  algorithm_id: string;
  algorithm_name: string;
  family: string;
  variant: string;
  blocks: OemChecksumBlock[];
  all_ok: boolean;
  notes: string[];
  coverage?: ChecksumCoverage;
  flasher_may_be_required?: boolean;
}

export interface OemRepairPayload {
  report: OemChecksumReport;
  repaired_bytes: number[] | null;
  sha256: string | null;
}

export interface SweepMatch {
  algo: string;
  init: number;
  final_xor: number;
  region: string;
  exclude_tail: number;
  store_location: string;
  store_le: boolean;
  complement: boolean;
  pages_matched: number;
  pages_total: number;
  rate_bps: number;
}

export interface XdfChecksumResult {
  id: string;
  name: string;
  start_address: number;
  end_address: number;
  store_address: number;
  stored: number;
  computed: number;
  stored_u64?: number;
  computed_u64?: number;
  stored_u64_hex?: string;
  computed_u64_hex?: string;
  stored_hex?: string;
  computed_hex?: string;
  storedU64Hex?: string;
  computedU64Hex?: string;
  width_bits: number;
  ok: boolean;
}

export function formatXdfChecksumHex(
  result: XdfChecksumResult,
  field: 'stored' | 'computed'
): string {
  const hexField =
    field === 'stored'
      ? result.stored_u64_hex ?? result.stored_hex ?? result.storedU64Hex
      : result.computed_u64_hex ?? result.computed_hex ?? result.computedU64Hex;
  if (typeof hexField === 'string' && hexField.trim().length > 0) {
    return hexField.replace(/^0x/i, '').toUpperCase();
  }
  const u64Field = field === 'stored' ? result.stored_u64 : result.computed_u64;
  if (typeof u64Field === 'number' && Number.isFinite(u64Field) && u64Field >= 0) {
    return Math.trunc(u64Field).toString(16).toUpperCase();
  }
  const u32Field = field === 'stored' ? result.stored : result.computed;
  return (u32Field >>> 0).toString(16).toUpperCase();
}

export interface XdfRepairPayload {
  results: XdfChecksumResult[];
  repaired_bytes: number[] | null;
  sha256: string | null;
}

export interface SeedKeyEngineInfo {
  id: string;
  name: string;
  family: string;
  key_bits: number;
  verified_for_live_hardware?: boolean;
  requires_rom?: boolean;
  notes: string;
}

export interface SeedKeyResult {
  algorithm_id: string;
  key_hex: string;
  key_bytes: number[];
}

export interface MotoEcuProfile {
  id: string;
  make: string;
  model: string;
  years: string;
  part_number: string;
  mcu: string;
  rom_size_bytes: number;
  writable_start: number;
  writable_end_incl: number;
  protected_ranges: [number, number][];
  checksum_offset: number | null;
  ecm_id_hex: string | null;
}

export interface DefinitionImportSummary {
  format: string;
  label: string;
  table_count: number;
  constant_count: number;
  flag_count: number;
  maps: MapDef[];
  warnings: string[];
}

export interface EcuIniSummary {
  signature: string;
  query_command: string;
  endianness: string;
  page_sizes: number[];
  blocking_factor: number;
  table_count: number;
  constant_count: number;
  flag_count: number;
  maps: MapDef[];
}

export interface OlsMapRow {
  name: string;
  kind: string;
  unit: string;
  address: number;
  rows: number;
  cols: number;
  data_size: number;
  scale: number;
  offset: number;
}

export interface OlsVersionRow {
  index: number;
  name: string;
  base_address: number;
  byte_len: number;
}

export interface OlsProjectSummary {
  format_version: number;
  make: string;
  model: string;
  ecu_name: string;
  hw_number: string;
  sw_number: string;
  versions: OlsVersionRow[];
  maps: OlsMapRow[];
  map_defs?: MapDef[];
  warnings: string[];
}

export interface OlsImportOutcome {
  summary: OlsProjectSummary;
  maps: MapDef[];
  loaded_rom_len: number | null;
  hashes: BinaryHashes | null;
}

export interface HexDocumentSummary {
  format: string;
  metadata: Record<string, string>;
  entry_point: number | null;
  segments: Array<{ address: number; data: number[] }>;
}

export interface FrfUnpackPayload {
  entry_name: string;
  odx_xml: string;
  raw_len: number;
}

export async function bridgeFingerprintEcuRom(
  data?: Uint8Array | null
): Promise<EcuFingerprint | null> {
  if (!isDesktopApp()) return null;
  return await invoke<EcuFingerprint>('fingerprint_ecu_rom', {
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeScanDensoShDescriptors(
  data?: Uint8Array | null
): Promise<DensoDescriptorMapHit[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DensoDescriptorMapHit[]>('scan_denso_sh_descriptors', {
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeScanDtcTables(
  minEntries = 6,
  data?: Uint8Array | null
): Promise<DtcTableCandidate[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DtcTableCandidate[]>('scan_dtc_tables_cmd', {
    minEntries,
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeListOemChecksumEngines(): Promise<OemAlgorithmInfo[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OemAlgorithmInfo[]>('list_oem_checksum_engines');
}

export async function bridgeAutoDetectOemChecksums(
  data?: Uint8Array | null
): Promise<OemChecksumReport[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OemChecksumReport[]>('auto_detect_oem_checksums_cmd', {
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeVerifyOemChecksum(
  algorithmId: string,
  data?: Uint8Array | null
): Promise<OemChecksumReport | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OemChecksumReport>('verify_oem_checksum_cmd', {
    algorithmId,
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeRepairOemChecksum(
  algorithmId: string,
  data?: Uint8Array | null,
  applyToLoaded = true,
  expectedDocId?: string | null
): Promise<OemRepairPayload | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OemRepairPayload>('repair_oem_checksum_cmd', {
    algorithmId,
    data: data ? Array.from(data) : null,
    applyToLoaded,
    ...(expectedDocId != null ? { expectedDocId } : {}),
  });
}

export async function bridgeSweepBlindChecksums(
  data?: Uint8Array | null
): Promise<SweepMatch[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<SweepMatch[]>('sweep_blind_checksums_cmd', {
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeVerifyXdfChecksums(
  xml: string,
  data?: Uint8Array | null
): Promise<XdfChecksumResult[] | null> {
  if (!isDesktopApp()) {
    if (!data) return null;
    const defs = parseXdfFull(xml);
    return (defs.checksums ?? []).map((cs) => verifyXdfChecksumTs(data, cs));
  }
  return await invoke<XdfChecksumResult[]>('verify_xdf_checksums_cmd', {
    xml,
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeRepairXdfChecksums(
  xml: string,
  data?: Uint8Array | null,
  applyToLoaded = true,
  expectedDocId?: string | null
): Promise<XdfRepairPayload | null> {
  if (!isDesktopApp()) {
    if (!data) return null;
    const defs = parseXdfFull(xml);
    const { repaired, results } = repairXdfChecksumsTs(data, defs.checksums ?? []);
    return {
      results,
      repaired_bytes: Array.from(repaired),
      sha256: null,
    };
  }
  return await invoke<XdfRepairPayload>('repair_xdf_checksums_cmd', {
    xml,
    data: data ? Array.from(data) : null,
    applyToLoaded,
    ...(expectedDocId != null ? { expectedDocId } : {}),
  });
}

export async function bridgeVerifyXdfChecksumSpecs(
  specs: XdfChecksumDef[],
  data?: Uint8Array | null
): Promise<XdfChecksumResult[] | null> {
  if (specs.length === 0) return [];
  if (!isDesktopApp()) {
    if (!data) return [];
    return specs.map((spec) => verifyXdfChecksumTs(data, spec));
  }
  return await invoke<XdfChecksumResult[]>('verify_xdf_checksum_specs_cmd', {
    specs,
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeRepairXdfChecksumSpecs(
  specs: XdfChecksumDef[],
  data?: Uint8Array | null,
  applyToLoaded = true,
  expectedDocId?: string | null
): Promise<XdfRepairPayload | null> {
  if (specs.length === 0) return null;
  if (!isDesktopApp()) {
    if (!data) return null;
    const { repaired, results } = repairXdfChecksumsTs(data, specs);
    return {
      results,
      repaired_bytes: Array.from(repaired),
      sha256: null,
    };
  }
  return await invoke<XdfRepairPayload>('repair_xdf_checksum_specs_cmd', {
    specs,
    data: data ? Array.from(data) : null,
    applyToLoaded,
    ...(expectedDocId != null ? { expectedDocId } : {}),
  });
}

export async function bridgeInspectXdfPatches(
  patches: PatchDef[],
  data?: Uint8Array | null
): Promise<PatchStatus[] | null> {
  if (patches.length === 0) return [];
  if (!isDesktopApp()) {
    if (!data) return [];
    return patches.map((p) => inspectPatchStatusTs(data, p));
  }
  return await invoke<PatchStatus[]>('inspect_xdf_patches_cmd', {
    patches,
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeListSeedKeyAlgorithms(): Promise<SeedKeyEngineInfo[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<SeedKeyEngineInfo[]>('list_seed_key_algorithms_cmd');
}

export interface SeedKeyRomBinding {
  expectedDocId?: string | null;
  expectedRomRevision?: number | null;
}

export interface SeedKeyUiContract {
  seedPlaceholder: string;
  algoIndexPlaceholder: string;
  extraPlaceholder: string;
  defaultAlgoIndex: string;
  defaultSeedHex: string;
  extraRequired: boolean;
}

const DEFAULT_SEED_KEY_CONTRACT: SeedKeyUiContract = {
  seedPlaceholder: 'Seed hex (e.g. 1234)',
  algoIndexPlaceholder: 'Algo idx (0)',
  extraPlaceholder: 'Extra hex (optional)',
  defaultAlgoIndex: '0',
  defaultSeedHex: '1234',
  extraRequired: false,
};

const SEED_KEY_UI_CONTRACTS: Record<string, SeedKeyUiContract> = {
  gm_vpw: {
    seedPlaceholder: '16-bit seed (4 hex chars)',
    algoIndexPlaceholder: 'VPW algo (1..255)',
    extraPlaceholder: 'Unused',
    defaultAlgoIndex: '1',
    defaultSeedHex: '1234',
    extraRequired: false,
  },
  gm_gmlan: {
    seedPlaceholder: '16-bit seed (4 hex chars)',
    algoIndexPlaceholder: 'GMLAN algo (1..251)',
    extraPlaceholder: 'Unused',
    defaultAlgoIndex: '1',
    defaultSeedHex: '1234',
    extraRequired: false,
  },
  gm_other: {
    seedPlaceholder: '16-bit seed (4 hex chars)',
    algoIndexPlaceholder: 'GM-Other algo (1..251, 255)',
    extraPlaceholder: 'Unused',
    defaultAlgoIndex: '1',
    defaultSeedHex: '1234',
    extraRequired: false,
  },
  vag_sa2: {
    seedPlaceholder: '32-bit seed (8 hex chars)',
    algoIndexPlaceholder: 'Algo idx (must be 0)',
    extraPlaceholder: 'Required SA2 bytecode hex',
    defaultAlgoIndex: '0',
    defaultSeedHex: '11223344',
    extraRequired: true,
  },
  bosch_me7: {
    seedPlaceholder: '32-bit seed (8 hex chars)',
    algoIndexPlaceholder: 'Algo idx (must be 0)',
    extraPlaceholder: 'Unused',
    defaultAlgoIndex: '0',
    defaultSeedHex: '12345678',
    extraRequired: false,
  },
  bosch_edc16: {
    seedPlaceholder: '32-bit seed (8 hex chars)',
    algoIndexPlaceholder: 'Single simulated mode (0)',
    extraPlaceholder: 'Unused',
    defaultAlgoIndex: '0',
    defaultSeedHex: '11223344',
    extraRequired: false,
  },
  subaru_denso_sh705x: {
    seedPlaceholder: '32-bit seed (8 hex chars)',
    algoIndexPlaceholder: 'Algo idx (must be 0)',
    extraPlaceholder: 'Unused',
    defaultAlgoIndex: '0',
    defaultSeedHex: '11223344',
    extraRequired: false,
  },
  honda_shindengen_rom: {
    seedPlaceholder: '16-bit seed (4 hex chars)',
    algoIndexPlaceholder: 'Algo idx (must be 0)',
    extraPlaceholder: 'Backend reads active ROM',
    defaultAlgoIndex: '0',
    defaultSeedHex: '1234',
    extraRequired: false,
  },
  honda_shindengen_recovery: {
    seedPlaceholder: '16-bit seed (4 hex chars)',
    algoIndexPlaceholder: 'Algo idx (must be 0)',
    extraPlaceholder: 'Backend reads active ROM',
    defaultAlgoIndex: '0',
    defaultSeedHex: '1234',
    extraRequired: false,
  },
  denso_ram_kernel: {
    seedPlaceholder: '32-bit seed (8 hex chars)',
    algoIndexPlaceholder: 'Algo idx (must be 0)',
    extraPlaceholder: 'Required XOR key (4/8 hex: e.g. 6703, A5A55A5A)',
    defaultAlgoIndex: '0',
    defaultSeedHex: '11223344',
    extraRequired: true,
  },
  saab_trionic7: {
    seedPlaceholder: '16-bit seed (4 hex chars)',
    algoIndexPlaceholder: 'KnockKnock method (0..4)',
    extraPlaceholder: 'Unused',
    defaultAlgoIndex: '0',
    defaultSeedHex: '1234',
    extraRequired: false,
  },
  saab_trionic8: {
    seedPlaceholder: '16-bit seed (4 hex chars)',
    algoIndexPlaceholder: 'Level (1, 0xFB/251, 0xFD/253)',
    extraPlaceholder: 'Unused',
    defaultAlgoIndex: '0xFB',
    defaultSeedHex: '5678',
    extraRequired: false,
  },
};

export function getSeedKeyUiContract(algorithmId: string): SeedKeyUiContract {
  return SEED_KEY_UI_CONTRACTS[algorithmId] ?? DEFAULT_SEED_KEY_CONTRACT;
}

/**
 * Strictly parses an unsigned 16-bit algorithm index / security level from decimal (`0..65535`)
 * or hexadecimal (`0x..`) text, rejecting partial numeric prefixes or fallback defaults.
 */
export function parseSeedKeyAlgoIndex(raw: string): number {
  const trimmed = raw.trim();
  if (!trimmed) {
    throw new Error('Algorithm index / security level is required (enter decimal 0..65535 or 0x hex).');
  }
  let parsed: number;
  if (/^0x[0-9a-f]+$/i.test(trimmed)) {
    parsed = Number.parseInt(trimmed.slice(2), 16);
  } else if (/^\d+$/.test(trimmed)) {
    parsed = Number.parseInt(trimmed, 10);
  } else {
    throw new Error(
      `Invalid algorithm index / security level '${raw}': use an exact integer (e.g. 0, 1, 251, or 0xFB).`
    );
  }
  if (!Number.isInteger(parsed) || parsed < 0 || parsed > 0xffff) {
    throw new Error(`Algorithm index / security level must be between 0 and 65535 (got '${raw}').`);
  }
  return parsed;
}

export async function bridgeComputeOemSeedKey(
  algorithmId: string,
  seedHex: string,
  algoIndex = 0,
  extraHex?: string,
  romBinding?: SeedKeyRomBinding
): Promise<SeedKeyResult | null> {
  if (!isDesktopApp()) return null;
  if (!Number.isInteger(algoIndex) || algoIndex < 0 || algoIndex > 0xffff) {
    throw new Error(`Algorithm index / security level must be an integer 0..65535 (got ${algoIndex}).`);
  }
  return await invoke<SeedKeyResult>('compute_oem_seed_key_cmd', {
    algorithmId,
    seedHex,
    algoIndex,
    extraHex: extraHex?.trim() ? extraHex.trim() : null,
    expectedDocId: romBinding?.expectedDocId ?? null,
    expectedRomRevision: romBinding?.expectedRomRevision ?? null,
  });
}

export async function bridgeListMotoEcuProfiles(query?: string): Promise<MotoEcuProfile[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<MotoEcuProfile[]>('list_moto_ecu_profiles_cmd', {
    query: query ?? null,
  });
}

export async function bridgeCheckMotoWriteBoundaries(
  profileId: string,
  writeStart: number,
  writeLen: number
): Promise<string | null> {
  if (!isDesktopApp()) return 'Desktop backend required.';
  try {
    await invoke<void>('check_moto_write_boundaries_cmd', {
      profileId,
      writeStart,
      writeLen,
    });
    return null;
  } catch (err) {
    return String(err);
  }
}

export async function bridgeParseEcuXml(
  xml: string,
  loadIntoWorkspace = false
): Promise<DefinitionImportSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DefinitionImportSummary>('parse_ecu_xml_cmd', {
    xml,
    loadIntoWorkspace,
  });
}

export async function bridgeParseEcuIni(
  ini: string,
  activeDefines: string[] = [],
  loadIntoWorkspace = false
): Promise<EcuIniSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<EcuIniSummary>('parse_ecu_ini_cmd', {
    ini,
    activeDefines,
    loadIntoWorkspace,
  });
}

export async function bridgeParseKpFile(
  data: Uint8Array,
  loadIntoWorkspace = false
): Promise<DefinitionImportSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DefinitionImportSummary>('parse_kp_file_cmd', {
    data: Array.from(data),
    loadIntoWorkspace,
  });
}

export async function bridgeParseOlsProject(data: Uint8Array): Promise<OlsProjectSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OlsProjectSummary>('parse_ols_project_cmd', {
    data: Array.from(data),
  });
}

export async function bridgeImportOlsProject(
  data: Uint8Array,
  versionIndex?: number,
  loadRom = false,
  loadMaps = false
): Promise<OlsImportOutcome | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OlsImportOutcome>('import_ols_project_cmd', {
    data: Array.from(data),
    versionIndex: versionIndex ?? null,
    loadRom,
    loadMaps,
  });
}

export async function bridgeParseHexOrSrec(text: string): Promise<HexDocumentSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<HexDocumentSummary>('parse_hex_or_srec_cmd', { text });
}

export async function bridgeExportIntelHex(
  baseAddress: number,
  data?: Uint8Array | null
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_intel_hex_cmd', {
    baseAddress,
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeExportSrec(
  baseAddress: number,
  header?: string | null,
  data?: Uint8Array | null
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_srec_cmd', {
    baseAddress,
    header: header ?? null,
    data: data ? Array.from(data) : null,
  });
}

export interface OwnedTriCoreCrcBlockSpec {
  label: string;
  start: number;
  end_incl: number;
  store_offset: number;
  little_endian: boolean;
}

export async function bridgeSweepBlindChecksumsStream(
  onProgress: (event: ScanProgressEvent) => void
): Promise<SweepMatch[] | null> {
  if (!isDesktopApp()) return null;
  const channel = new Channel<ScanProgressEvent>(onProgress);
  return await invoke<SweepMatch[]>('sweep_blind_checksums_stream', {
    onProgress: channel,
  });
}

export async function bridgeVerifyEdc17Crc32c(
  specs: OwnedTriCoreCrcBlockSpec[],
  data?: Uint8Array | null
): Promise<OemChecksumReport | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OemChecksumReport>('verify_edc17_crc32c_cmd', {
    specs,
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeRepairEdc17Crc32c(
  specs: OwnedTriCoreCrcBlockSpec[],
  data?: Uint8Array | null,
  applyToLoaded = true,
  expectedDocId?: string | null
): Promise<OemRepairPayload | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OemRepairPayload>('repair_edc17_crc32c_cmd', {
    specs,
    data: data ? Array.from(data) : null,
    applyToLoaded,
    expectedDocId: expectedDocId ?? null,
  });
}

export async function bridgeExportXdfXml(
  title?: string,
  maps?: MapDef[] | null
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_xdf_xml_cmd', {
    title: title ?? null,
    maps: maps ?? null,
  });
}

export async function bridgeExportEcuIni(
  signature?: string,
  pageSize?: number,
  maps?: MapDef[] | null
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_ecu_ini_cmd', {
    signature: signature ?? null,
    pageSize: pageSize ?? null,
    maps: maps ?? null,
  });
}

export async function bridgeExportKpAr(
  ecuId?: string,
  maps?: MapDef[] | null
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_kp_ar_cmd', {
    ecuId: ecuId ?? null,
    maps: maps ?? null,
  });
}

export async function bridgeExportEcuXml(
  romId?: string,
  maps?: MapDef[] | null
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_ecu_xml_cmd', {
    romId: romId ?? null,
    maps: maps ?? null,
  });
}

export interface PartialReadMergeRequest {
  useActiveRomAsBase: boolean;
  baseRom?: Uint8Array | null;
  targetRomSize: number;
  physicalBaseAddress: number;
  partialReadAddress: number;
  partialData: Uint8Array;
}

/** Merges a partial ECU calibration read at its physical offset into a full-size BIN buffer. */
export async function bridgeMergePartialRead(
  req: PartialReadMergeRequest
): Promise<Uint8Array> {
  if (isDesktopApp()) {
    const out = await invoke<number[]>('merge_partial_read_cmd', {
      useActiveRomAsBase: req.useActiveRomAsBase,
      targetRomSize: req.targetRomSize,
      physicalBaseAddress: req.physicalBaseAddress,
      partialReadAddress: req.partialReadAddress,
      partialData: Array.from(req.partialData),
    });
    return new Uint8Array(out);
  }

  if (!Number.isInteger(req.targetRomSize) || req.targetRomSize <= 0) {
    throw new Error('Target ROM size must be greater than zero');
  }
  const full = new Uint8Array(req.targetRomSize);
  if (req.useActiveRomAsBase) {
    if (!req.baseRom) {
      throw new Error('No active binary loaded to use as base ROM');
    }
    if (req.baseRom.length !== req.targetRomSize) {
      throw new Error(
        `Base ROM size (${req.baseRom.length}) does not match target size (${req.targetRomSize})`
      );
    }
    full.set(req.baseRom);
  } else {
    full.fill(0xff);
  }

  const offset = req.partialReadAddress - req.physicalBaseAddress;
  if (!Number.isInteger(offset) || offset < 0) {
    throw new Error('Partial read address cannot be below physical base address');
  }
  if (offset + req.partialData.length > req.targetRomSize) {
    throw new Error('Partial read exceeds target ROM size');
  }
  full.set(req.partialData, offset);
  return full;
}

export interface CustomChecksumBlockResult {
  name: string;
  start: number;
  end_inclusive: number;
  store_offset: number;
  width_bits: number;
  stored_hex: string;
  computed_hex: string;
  valid: boolean;
}

export interface CustomChecksumReport {
  plugin_id: string;
  plugin_name: string;
  family: string;
  blocks: CustomChecksumBlockResult[];
  all_valid: boolean;
}

export interface CustomChecksumRepairPayload {
  report: CustomChecksumReport;
  repaired_bytes: number[] | null;
  sha256: string | null;
}

export type RuleDryRunStatus =
  | 'Ready'
  | 'NotFound'
  | 'Ambiguous'
  | 'ExpectedMismatch'
  | 'OutOfBounds'
  | 'InvalidRule';

export interface RuleDryRunOutcome {
  rule_name: string;
  status: RuleDryRunStatus;
  match_count: number;
  matched_offsets: number[];
  target_offset: number | null;
  bytes_changed: number;
  before_hex: string;
  after_hex: string;
  detail: string;
}

export interface CalibrationScriptDryRun {
  script_name: string;
  can_apply: boolean;
  total_bytes_changed: number;
  rules: RuleDryRunOutcome[];
}

export interface CalibrationScriptApplyPayload {
  dry_run: CalibrationScriptDryRun;
  sha256: string;
  can_undo: boolean;
  can_redo: boolean;
}

export type StockIntegrityStatus =
  | 'ExactStockMatch'
  | 'FamilyMatchModifiedOrUnknown'
  | 'Unrecognized';

export interface StockRomEntry {
  id: string;
  label: string;
  manufacturer: string;
  ecu_family: string;
  sw_version: string;
  size_bytes: number;
  sha256: string | null;
  identity_tokens: string[];
}

export interface AnchoredMapDiscovery {
  name: string;
  category: string;
  address: number;
  rows: number;
  cols: number;
  cell_bits: number;
  little_endian: boolean;
  unit: string;
  match_count: number;
}

export interface StockRomMatchReport {
  sha256: string;
  rom_size: number;
  pack_name: string;
  integrity_status: StockIntegrityStatus;
  matched_entry: StockRomEntry | null;
  identity_tokens: string[];
  fingerprint: EcuFingerprint;
  anchored_maps: AnchoredMapDiscovery[];
}

export interface OstrichVersion {
  hardware_type: number;
  firmware_major: number;
  firmware_minor: number;
  hardware_id_char: string;
  display: string;
}

export interface OstrichTransferSummary {
  bank: number;
  start_addr: number;
  bytes_written: number;
  chunks: number;
}

export interface OstrichVerifyReport {
  bank: number;
  start_addr: number;
  bytes_checked: number;
  verified: boolean;
  first_mismatch_offset: number | null;
}

export async function bridgeSampleCustomChecksumPlugin(): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('sample_custom_checksum_plugin_cmd');
}

export async function bridgeVerifyCustomChecksumPlugin(
  pluginJson: string,
  data?: Uint8Array | null
): Promise<CustomChecksumReport | null> {
  if (!isDesktopApp()) return null;
  return await invoke<CustomChecksumReport>('verify_custom_checksum_plugin_cmd', {
    pluginJson,
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeRepairCustomChecksumPlugin(
  pluginJson: string,
  data?: Uint8Array | null,
  applyToLoaded = true,
  expectedDocId?: string | null
): Promise<CustomChecksumRepairPayload | null> {
  if (!isDesktopApp()) return null;
  return await invoke<CustomChecksumRepairPayload>('repair_custom_checksum_plugin_workspace_cmd', {
    pluginJson,
    applyToLoaded,
    data: data ? Array.from(data) : null,
    expectedDocId: expectedDocId ?? null,
  });
}

export async function bridgeSampleCalibrationScript(): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('sample_calibration_script_cmd');
}

export async function bridgeDryRunCalibrationScript(
  scriptJson: string,
  romData?: Uint8Array | null
): Promise<CalibrationScriptDryRun | null> {
  if (!isDesktopApp()) return null;
  return await invoke<CalibrationScriptDryRun>('dry_run_calibration_script_cmd', {
    scriptJson,
    romData: romData ? Array.from(romData) : null,
  });
}

export async function bridgeApplyCalibrationScriptWorkspace(
  scriptJson: string,
  expectedDocId?: string | null
): Promise<CalibrationScriptApplyPayload | null> {
  if (!isDesktopApp()) return null;
  return await invoke<CalibrationScriptApplyPayload>('apply_calibration_script_workspace_cmd', {
    scriptJson,
    expectedDocId: expectedDocId ?? null,
  });
}

export async function bridgeMatchStockRomRegistry(
  customPackJson?: string | null,
  romData?: Uint8Array | null
): Promise<StockRomMatchReport | null> {
  if (!isDesktopApp()) return null;
  return await invoke<StockRomMatchReport>('match_stock_rom_registry_cmd', {
    customPackJson: customPackJson?.trim() ? customPackJson : null,
    romData: romData ? Array.from(romData) : null,
  });
}

export async function bridgeOstrichProbe(
  port: string,
  baudRate?: number
): Promise<OstrichVersion | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OstrichVersion>('ostrich_probe_cmd', {
    port,
    baudRate: baudRate ?? null,
  });
}

export async function bridgeOstrichUploadActiveRom(
  port: string,
  bank: number,
  baseAddr = 0,
  baudRate?: number
): Promise<OstrichTransferSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OstrichTransferSummary>('ostrich_upload_active_rom_cmd', {
    port,
    bank,
    baseAddr,
    baudRate: baudRate ?? null,
  });
}

export async function bridgeOstrichVerifyActiveRom(
  port: string,
  bank: number,
  baseAddr = 0,
  baudRate?: number
): Promise<OstrichVerifyReport | null> {
  if (!isDesktopApp()) return null;
  return await invoke<OstrichVerifyReport>('ostrich_verify_active_rom_cmd', {
    port,
    bank,
    baseAddr,
    baudRate: baudRate ?? null,
  });
}


export type ExternalPluginKind = 'win_ols_def_dll' | 'cli_json_plugin' | 'unknown';

export type ExternalPluginCompat =
  | 'open_def_dll'
  | 'cli_executable'
  | 'host_auth_required'
  | 'packed_upx'
  | 'unsupported';

export interface ExternalPluginInfo {
  dev_num: number | null;
  file_name: string;
  path: string;
  size_bytes: number;
  kind: ExternalPluginKind;
  is_pe32: boolean;
  is_64bit: boolean;
  is_dll: boolean;
  upx_packed: boolean;
  has_def_dll_proc: boolean;
  compat: ExternalPluginCompat;
  compat_reason: string;
  description_hint: string | null;
  native_equivalent_id: string | null;
}

export interface ExternalPluginScanPayload {
  dir_path: string;
  plugins: ExternalPluginInfo[];
  wine_available: boolean;
  platform: string;
}

export interface ExternalPluginRunPayload {
  status: string;
  ok: boolean;
  modified: boolean;
  message: string;
  applied_to_workspace: boolean;
  sha256: string | null;
  repaired_bytes: number[] | null;
  compat: ExternalPluginCompat;
}

export async function bridgeScanExternalChecksumPlugins(
  dirPath: string
): Promise<ExternalPluginScanPayload | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ExternalPluginScanPayload>('scan_external_checksum_plugins_cmd', {
    dirPath,
  });
}

export async function bridgeRunExternalChecksumPlugin(
  pluginPath: string,
  action: 'verify' | 'repair',
  options?: {
    bridgePath?: string | null;
    applyToLoaded?: boolean;
    expectedRomRevision?: number | null;
  }
): Promise<ExternalPluginRunPayload | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ExternalPluginRunPayload>('run_external_checksum_plugin_cmd', {
    pluginPath,
    action,
    bridgePath: options?.bridgePath ?? null,
    applyToLoaded: options?.applyToLoaded ?? true,
    expectedRomRevision: options?.expectedRomRevision ?? null,
  });
}

export * from './ecuAnalysisExtBridge.ts';
