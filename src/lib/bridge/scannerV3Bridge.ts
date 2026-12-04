/**
 * Typed IPC bridge for kiviTuner's default Blind Auto V3 discovery engine:
 * ECU-guided 2D/1D/limiter/DTC discovery, TriCore RSA/TPROT advisory,
 * XDF 1.60/1.70 & `.ols` project export, and local AppData custom rule training.
 */

import { Channel, invoke } from '@tauri-apps/api/core';
import type {
  BlindCandidateReviewDecision,
  BlindCandidateReviewRecord,
  SetBlindCandidateReviewInput,
} from '../blindReviewModel.ts';
import type {
  MapConfirmationCounts,
  MapConfirmationReport,
  McuArchitectureAssessment,
} from '../confidenceProvenanceContract.ts';
import type { BlindTable, MapClassification } from '../workbenchBridge.ts';
import type {
  DtcTableCandidate,
  EcuFingerprint,
  OemChecksumReport,
  SweepMatch,
} from './ecuToolsBridge.ts';
import { isDesktopApp } from './romBridge.ts';
import type { ScanProgressEvent } from './windowBridge.ts';

export interface BlindV3ScanWorkspaceRequest {
  include_curves?: boolean;
  include_8bit?: boolean;
  include_32bit?: boolean;
  include_flat?: boolean;
  max_tables?: number;
  dtc_min_entries?: number;
  run_checksum_sweep?: boolean;
}

export interface BlindV3Priors {
  fingerprint: EcuFingerprint;
  arch: string;
  inferred_flash_base: number;
  code_xref_count: number;
  is_bike: boolean;
  prefer_little_endian: boolean;
  preferred_include_8bit: boolean;
  preferred_include_32bit: boolean;
  preferred_shapes: Array<[number, number]>;
}

export interface BlindV3Limiter {
  address: number;
  raw_value: number;
  converted_rpm: number;
  limiter_type: string;
}

export interface LayoutHypothesis {
  rows: number;
  cols: number;
  is_column_major: boolean;
  major_stride_bits: number;
  minor_stride_bits: number;
  smoothness_mdsd: number;
  autocorrelation: number;
  score: number;
  rationale: string;
}

export interface DtypeHypothesis {
  dtype_label: string;
  elem_bytes: number;
  little_endian: boolean;
  is_signed: boolean;
  is_float: boolean;
  smoothness_mdsd: number;
  autocorrelation: number;
  packed_bitfield_score: number;
  score: number;
  rationale: string;
}

export type AxisSpacingKind =
  | 'unknown'
  | 'uniform'
  | 'progressive_non_uniform'
  | 'piecewise_step_anomaly';

export type AxisUnitProvenance =
  | 'none'
  | 'structural_descriptor'
  | 'heuristic_range_estimate'
  | 'rulepack_inferred';

export interface AxisDiagnostics {
  address: number;
  points: number;
  spacing_kind: AxisSpacingKind;
  linearity: number;
  unit_provenance: AxisUnitProvenance;
  shared_ref_count: number;
  notes?: string[];
}

export interface BlindStructureDiagnostics {
  is_column_major: boolean;
  major_stride_bits: number;
  minor_stride_bits: number;
  layout_ambiguous: boolean;
  dtype_ambiguous: boolean;
  endianness_ambiguous: boolean;
  signedness_ambiguous: boolean;
  packed_bitfield_suspected: boolean;
  compound_split_col?: number | null;
  partial_or_truncated: boolean;
  has_high_erasure_fraction: boolean;
  alignment_valid: boolean;
  scaling_is_heuristic: boolean;
  structural_warnings?: string[];
  layout_hypotheses?: LayoutHypothesis[];
  dtype_hypotheses?: DtypeHypothesis[];
  x_axis_diag?: AxisDiagnostics | null;
  y_axis_diag?: AxisDiagnostics | null;
}

export interface BlindV3TableEntry {
  table: BlindTable;
  classification: MapClassification | null;
  confirmation?: MapConfirmationReport | null;
  structure_diagnostics?: BlindStructureDiagnostics | null;
}

export interface RulepackSummary {
  total_groups: number;
  total_rules: number;
  bundled_v3_rules: number;
  custom_rules: number;
  starter_rules: number;
  group_names: string[];
  custom_rules_error?: string | null;
}

export interface RulepackSummaryDto {
  summary: RulepackSummary;
  custom_rules_path: string | null;
  custom_file_exists: boolean;
}

export interface BlindAutoCoreReport {
  priors: BlindV3Priors;
  tables: BlindV3TableEntry[];
  classified_count: number;
  limiters: BlindV3Limiter[];
  dtc_tables: DtcTableCandidate[];
  rulepack: RulepackSummary;
  mcu_assessment?: McuArchitectureAssessment | null;
  confirmation_summary?: MapConfirmationCounts | null;
}

export interface ChecksumAdvisorySummary {
  oem_reports: OemChecksumReport[];
  sweep_matches: SweepMatch[];
  rsa_tprot_warning: boolean;
  tprot_zones: string[];
  status_label: string;
}

export interface BlindAutoWorkspaceReport {
  rom_revision: number;
  core: BlindAutoCoreReport;
  checksum_summary: ChecksumAdvisorySummary;
  is_stale: boolean;
}

export type BlindExportFormat = 'xdf' | 'ols';

export interface BlindExportOutput {
  format: BlindExportFormat;
  filename_hint: string;
  text_payload: string | null;
  bytes: number[] | null;
}

export interface TrainRulesPairInput {
  def_name: string;
  def_path?: string;
  rom_path?: string;
  def_text?: string;
  def_bytes?: number[];
  rom_bytes?: number[];
}

export interface DistillReport {
  rules_generated: number;
  maps_inspected: number;
  maps_accepted: number;
  skipped_flat: number;
  skipped_unmapped_role: number;
}

export interface TrainRulesOutcome {
  distill_report: DistillReport;
  summary: RulepackSummaryDto;
}

export type BlindExportDownloadSpec =
  | { kind: 'text'; filename: string; content: string; mime: string }
  | { kind: 'binary'; filename: string; bytes: Uint8Array; mime: string };

export function blindExportToDownloadSpec(out: BlindExportOutput): BlindExportDownloadSpec | null {
  if (out.format === 'xdf' && typeof out.text_payload === 'string') {
    return {
      kind: 'text',
      filename: out.filename_hint || 'blind_v3_export.xdf',
      content: out.text_payload,
      mime: 'application/xml',
    };
  }
  if (out.format === 'ols' && Array.isArray(out.bytes)) {
    return {
      kind: 'binary',
      filename: out.filename_hint || 'blind_v3_export.ols',
      bytes: new Uint8Array(out.bytes),
      mime: 'application/octet-stream',
    };
  }
  return null;
}

export async function bridgeBlindV3ScanWorkspaceStream(
  req: BlindV3ScanWorkspaceRequest,
  onProgress: (event: ScanProgressEvent) => void
): Promise<BlindAutoWorkspaceReport | null> {
  if (!isDesktopApp()) return null;
  const channel = new Channel<ScanProgressEvent>(onProgress);
  return await invoke<BlindAutoWorkspaceReport>('blind_v3_scan_workspace_stream', {
    req,
    onProgress: channel,
  });
}

export async function bridgeExportBlindV3Definition(
  report: BlindAutoWorkspaceReport,
  format: BlindExportFormat,
  title?: string
): Promise<BlindExportOutput | null> {
  if (!isDesktopApp()) return null;
  return await invoke<BlindExportOutput>('export_blind_v3_definition_cmd', {
    report,
    format,
    title: title ?? null,
  });
}

export async function bridgeLoadBlindV3IntoWorkspace(
  report: BlindAutoWorkspaceReport,
  replaceExisting = true
): Promise<number | null> {
  if (!isDesktopApp()) return null;
  return await invoke<number>('load_blind_v3_into_workspace_cmd', {
    report,
    replaceExisting,
  });
}

export async function bridgeTrainBlindRulesFromDefs(
  pairs: TrainRulesPairInput[],
  mergeExisting = true
): Promise<TrainRulesOutcome | null> {
  if (!isDesktopApp()) return null;
  return await invoke<TrainRulesOutcome>('train_blind_rules_from_defs_cmd', {
    pairs,
    mergeExisting,
  });
}

export async function bridgeGetBlindRulepackSummary(): Promise<RulepackSummaryDto | null> {
  if (!isDesktopApp()) return null;
  return await invoke<RulepackSummaryDto>('get_blind_rulepack_summary_cmd');
}

export function recommendedBlindV3MaxTables(
  _romSize: number,
  sensitivity: 'strict' | 'balanced' | 'aggressive' = 'balanced'
): number | undefined {
  // Dynamic quality-gated discovery runs uncapped (`undefined`) across all ROM sizes.
  void sensitivity;
  return undefined;
}

export async function bridgeCancelBlindV3Scan(): Promise<number | null> {
  if (!isDesktopApp()) return null;
  try {
    return await invoke<number>('cancel_blind_v3_scan_cmd');
  } catch {
    return null;
  }
}

export async function bridgeClearCustomBlindRules(): Promise<RulepackSummaryDto | null> {
  if (!isDesktopApp()) return null;
  return await invoke<RulepackSummaryDto>('clear_custom_blind_rules_cmd');
}

export type {
  BlindCandidateReviewDecision,
  BlindCandidateReviewRecord,
  SetBlindCandidateReviewInput,
};

export async function bridgeSetBlindCandidateReviewStatus(
  input: SetBlindCandidateReviewInput
): Promise<BlindCandidateReviewRecord[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<BlindCandidateReviewRecord[]>('set_blind_candidate_review_status', { input });
}

export async function bridgeGetBlindCandidateReviews(): Promise<
  BlindCandidateReviewRecord[] | null
> {
  if (!isDesktopApp()) return null;
  return await invoke<BlindCandidateReviewRecord[]>('get_blind_candidate_reviews_cmd');
}
