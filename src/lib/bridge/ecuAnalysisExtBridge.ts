import { invoke } from '@tauri-apps/api/core';
import type { McuArchitectureAssessment } from '../confidenceProvenanceContract.ts';
import type { CpuArch } from '../memoryMapLocal.ts';
import type { McuArchVerificationState } from '../ruleMatchingContract.ts';
import { isDesktopApp } from './romBridge.ts';

export interface VinDecodeInfo {
  vin: string;
  wmi: string;
  manufacturer: string;
  region: string;
  model_year: number | null;
  check_digit_valid: boolean;
}

export interface DtcTsvLookupDescription {
  code: string;
  system: string;
  summary: string;
  probable_causes: string[];
  severity: string;
}

export async function bridgeDecodeVin(vin: string): Promise<VinDecodeInfo | null> {
  if (!isDesktopApp()) return null;
  return await invoke<VinDecodeInfo>('decode_vin_cmd', { vin });
}

export async function bridgeLookupDtcWithTsv(
  code: string,
  tsv?: string | null
): Promise<DtcTsvLookupDescription | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DtcTsvLookupDescription>('diag_lookup_dtc_with_tsv', {
    code,
    tsv: tsv ?? null,
  });
}

export type CoherenceStatus = 'na' | 'agree' | 'gap' | 'stale' | 'conflict';

export interface CoherenceCheckItem {
  dimension: string;
  status: CoherenceStatus;
  detail: string;
}

export interface CoherenceReport {
  status: CoherenceStatus;
  conflict: boolean;
  expected_arch: string | null;
  detected_arch: string;
  checks: CoherenceCheckItem[];
  verification_state?: McuArchVerificationState | null;
  mcu_assessment?: McuArchitectureAssessment | null;
}

export async function bridgeCheckEcuCoherence(
  data?: Uint8Array | null
): Promise<CoherenceReport | null> {
  if (!isDesktopApp()) return null;
  return await invoke<CoherenceReport>('check_ecu_coherence_cmd', {
    data: data ? Array.from(data) : null,
  });
}

export interface BinEofCrc32Report {
  payload_len: number;
  stored_crc32: number;
  computed_crc32: number;
  valid: boolean;
  little_endian: boolean;
}

export async function bridgeVerifyBinEofCrc32(
  littleEndian = true,
  data?: Uint8Array | null
): Promise<BinEofCrc32Report | null> {
  if (!isDesktopApp()) return null;
  return await invoke<BinEofCrc32Report>('verify_bin_eof_crc32_cmd', {
    littleEndian,
    data: data ? Array.from(data) : null,
  });
}

export async function bridgeAppendBinEofCrc32(
  littleEndian = true,
  data?: Uint8Array | null
): Promise<Uint8Array | null> {
  if (!isDesktopApp()) return null;
  const out = await invoke<number[]>('append_bin_eof_crc32_cmd', {
    littleEndian,
    data: data ? Array.from(data) : null,
  });
  return new Uint8Array(out);
}

export interface BslLayout {
  name: string;
  block_size: number;
  output_size: number;
  fill_byte: number;
  end_justify: boolean;
  slots: number;
}

export async function bridgeParseBslLayout(bslText: string): Promise<BslLayout | null> {
  if (!isDesktopApp()) return null;
  return await invoke<BslLayout>('parse_bsl_layout_cmd', { bslText });
}

export async function bridgeStackBinsWithBsl(
  bslText: string,
  bins: Uint8Array[]
): Promise<Uint8Array | null> {
  if (!isDesktopApp()) return null;
  const out = await invoke<number[]>('stack_bins_with_bsl_cmd', {
    bslText,
    bins: bins.map((b) => Array.from(b)),
  });
  return new Uint8Array(out);
}

export interface TwinMapGroup {
  group_id: number;
  anchor_address: number;
  member_addresses: number[];
  rows: number;
  cols: number;
  cell_bits: number;
  min_pearson_r: number;
}

export async function bridgeDiscoverWorkspaceTwinMaps(
  minPearsonR = 0.92,
  maxNrmse = 0.15
): Promise<TwinMapGroup[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<TwinMapGroup[]>('discover_workspace_twin_maps_cmd', {
    minPearsonR,
    maxNrmse,
  });
}

export interface ExtractedFirmwareBlock {
  label: string;
  family: string;
  role:
    | 'boot'
    | 'program'
    | 'calibration'
    | 'descriptor_table'
    | 'rsa_signature'
    | 'trailer_checksum'
    | 'container';
  file_start: number;
  file_end: number;
  virtual_start: number;
  descriptor_offset: number;
  little_endian: boolean;
}

export interface CodeXrefReport {
  arch: CpuArch;
  confidence_pairs: number;
  inferred_flash_base: number;
  target_offsets: number[];
  virtual_pointer_arrays: Array<[number, number, boolean]>;
  code_bytes_scanned: number;
  elapsed_ms: number;
  firmware_blocks?: ExtractedFirmwareBlock[];
  rsa_signature_ranges?: Array<[number, number, string]>;
}

export async function bridgeInspectCodeXref(docId?: string | null): Promise<CodeXrefReport | null> {
  if (!isDesktopApp()) return null;
  return await invoke<CodeXrefReport>('inspect_code_xref_cmd', { docId: docId ?? null });
}

export interface EpromBankSplitPayload {
  even_lo: number[];
  odd_hi: number[];
}

export async function bridgeSwap16BitWords(data?: Uint8Array | null): Promise<Uint8Array | null> {
  if (!isDesktopApp()) return null;
  const out = await invoke<number[]>('swap_16bit_words_cmd', {
    data: data ? Array.from(data) : null,
  });
  return new Uint8Array(out);
}

export async function bridgeSplitOddEvenEprom(
  data?: Uint8Array | null
): Promise<{ evenLo: Uint8Array; oddHi: Uint8Array } | null> {
  if (!isDesktopApp()) return null;
  const res = await invoke<EpromBankSplitPayload>('split_odd_even_eprom_cmd', {
    data: data ? Array.from(data) : null,
  });
  return {
    evenLo: new Uint8Array(res.even_lo),
    oddHi: new Uint8Array(res.odd_hi),
  };
}

export async function bridgeMergeOddEvenEprom(
  evenLo: Uint8Array,
  oddHi: Uint8Array
): Promise<Uint8Array | null> {
  if (!isDesktopApp()) return null;
  const out = await invoke<number[]>('merge_odd_even_eprom_cmd', {
    evenLo: Array.from(evenLo),
    oddHi: Array.from(oddHi),
  });
  return new Uint8Array(out);
}
