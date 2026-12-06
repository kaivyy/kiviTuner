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
  EvidenceRecord,
  MapConfirmationCounts,
  MapConfirmationReport,
  McuArchitectureAssessment,
} from '../confidenceProvenanceContract.ts';
import type { BlindTable, MapClassification } from '../workbenchBridge.ts';
import type { MapDef } from '../../types/kivi.ts';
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

export type CategorySource =
  | 'MANUAL_REVIEWED'
  | 'STRONG_SEMANTIC_EVIDENCE'
  | 'WEAK_HEURISTIC'
  | 'GENERIC_RULE_LABEL'
  | 'UNCLASSIFIED';

export interface CanonicalMapIdentity {
  canonical_key: string;
  review_identity_key?: string | null;
  extended_review_key?: string | null;
  rom_sha256?: string | null;
  ecu_family?: string | null;
  ecu_identity_status?: string | null;
  memory_segment?: string | null;
  absolute_address: number;
  normalized_address: number;
  base_address?: number | null;
  rows: number;
  cols: number;
  dimensionality: number;
  element_count: number;
  dtype: string;
  is_signed: boolean;
  little_endian: boolean;
  is_curve: boolean;
  is_column_major: boolean;
  major_stride_bits: number;
  minor_stride_bits: number;
  byte_span_end: number;
  x_axis_address?: number | null;
  x_axis_len?: number | null;
  x_axis_fingerprint?: string | null;
  y_axis_address?: number | null;
  y_axis_len?: number | null;
  y_axis_fingerprint?: string | null;
  raw_data_fingerprint?: string | null;
  rule_provenance?: string | null;
  detector_source: string;
}

export interface NormalizedMapLabel {
  canonical_identity_key: string;
  raw_detected_name: string;
  normalized_display_name: string;
  normalized_stem: string;
  semantic_category: string;
  folder_group: string;
  original_rule_label?: string | null;
  user_reviewed_label?: string | null;
  category_source: CategorySource;
  category_confidence: number;
}

export type MapRelationshipKind =
  | 'EXACT_DUPLICATE'
  | 'SAME_DATA_DIFFERENT_ADDRESS'
  | 'SAME_ADDRESS_DIFFERENT_LAYOUT'
  | 'OVERLAPPING_CANDIDATE'
  | 'POSSIBLE_ALIAS'
  | 'SAME_NAME_DIFFERENT_MAP'
  | 'SAME_MAP_DIFFERENT_NAME'
  | 'AXIS_SHARED'
  | 'MIRRORED_OR_COPY_CANDIDATE'
  | 'DISTINCT_MAP'
  | 'INSUFFICIENT_EVIDENCE';

export interface MapRelationshipRecord {
  left_key: string;
  right_key: string;
  left_address: number;
  right_address: number;
  relationship: MapRelationshipKind;
  compared_fields: string[];
  matching_fields: string[];
  conflicting_fields: string[];
  evidence_sources: string[];
  confidence_state: 'DETERMINISTIC' | 'STRONG' | 'TENTATIVE' | 'INSUFFICIENT_EVIDENCE';
  explanation: string;
  safe_to_auto_group: boolean;
  requires_human_review: boolean;
}

export interface DuplicateAnalysisSummary {
  raw_candidate_count: number;
  unique_canonical_count: number;
  exact_duplicate_count: number;
  same_data_different_address_count: number;
  mirrored_or_copy_count: number;
  same_address_different_layout_count: number;
  overlapping_count: number;
  possible_alias_count: number;
  axis_shared_count: number;
  same_name_different_map_count: number;
  same_map_different_name_count: number;
  distinct_map_count: number;
  insufficient_evidence_count: number;
  suppressed_count: number;
  duplicates_by_ecu_family?: Record<string, number>;
}

export interface BlindV3TableEntry {
  table: BlindTable;
  classification: MapClassification | null;
  confirmation?: MapConfirmationReport | null;
  structure_diagnostics?: BlindStructureDiagnostics | null;
  canonical_identity?: CanonicalMapIdentity | null;
  normalized_label?: NormalizedMapLabel | null;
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
  relationships?: MapRelationshipRecord[];
  duplicate_summary?: DuplicateAnalysisSummary | null;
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

export type BlindExportFormat = 'xdf' | 'ols' | 'kivi_json' | 'a2l_draft';

export type ExportLossSeverity = 'info' | 'warning' | 'unsupported';

export interface ExportLossItem {
  severity: ExportLossSeverity;
  code: string;
  field_or_feature: string;
  message: string;
}

export interface ExportLossReport {
  target_format: string;
  exported_map_count: number;
  dropped_or_downgraded_count: number;
  is_lossless: boolean;
  items?: ExportLossItem[];
}

export type DefinitionMaturityState =
  | 'raw_candidate'
  | 'unverified_draft'
  | 'structurally_verified'
  | 'cross_rom_corroborated'
  | 'live_read_only_corroborated'
  | 'user_reviewed_draft'
  | 'oem_authenticated'
  | 'rejected_or_conflicting';

export interface AxisInferenceCandidate {
  equation: string;
  unit?: string | null;
  pattern: string;
  confidence: number;
  rationale: string;
}

export interface AxisInferenceReport {
  axis_role: string;
  address: number;
  points: number;
  is_monotonic_increasing: boolean;
  is_monotonic_decreasing: boolean;
  min_raw?: number | null;
  max_raw?: number | null;
  pattern_hint: string;
  unit?: string | null;
  equation: string;
  alternatives?: AxisInferenceCandidate[];
  uncertainty_flags?: string[];
}

export interface ScalingAlternative {
  equation: string;
  unit?: string | null;
  decimals: number;
  source: string;
  rationale: string;
  corroborated: boolean;
}

export interface ScalingInferenceReport {
  equation: string;
  unit?: string | null;
  decimals: number;
  is_corroborated: boolean;
  alternatives?: ScalingAlternative[];
  uncertainty_flags?: string[];
}

export interface SemanticHypothesisReport {
  role_name: string;
  category: string;
  rule_id?: string | null;
  specificity_tier?: string | null;
  has_conflict: boolean;
  is_ambiguous: boolean;
  conflicting_reasons?: string[];
  competing_rule_ids?: string[];
  rationale: string;
}

export interface GeneratedMapDraft {
  canonical_identity: CanonicalMapIdentity;
  normalized_label: NormalizedMapLabel;
  maturity: DefinitionMaturityState;
  map_def: MapDef;
  x_axis_inference?: AxisInferenceReport | null;
  y_axis_inference?: AxisInferenceReport | null;
  scaling_inference: ScalingInferenceReport;
  semantic_hypothesis: SemanticHypothesisReport;
  related_canonical_ids?: string[];
  user_edited: boolean;
  user_notes?: string | null;
  evidence_records?: EvidenceRecord[];
}

export interface KiviNativeDefinitionDocument {
  format_id: string;
  schemaVersion: number;
  title: string;
  generator_version: string;
  rom_sha256: string;
  rom_size: number;
  ecu_family: string;
  mcu_arch: string;
  base_address?: number | null;
  generated_at_epoch_ms: number;
  maps: GeneratedMapDraft[];
  workspace_maps: MapDef[];
  relationships?: MapRelationshipRecord[];
  duplicate_summary?: DuplicateAnalysisSummary;
  verification_summary?: DefinitionVerificationReport | null;
  warnings?: string[];
}

export interface VerificationIssue {
  severity: 'info' | 'warning' | 'error';
  kind: 'structural' | 'cross_rom' | 'plausibility' | 'anti_circularity';
  code: string;
  map_id?: string | null;
  canonical_key?: string | null;
  message: string;
}

export interface DefinitionVerificationReport {
  rom_sha256: string;
  rom_size: number;
  total_maps: number;
  passed_count: number;
  warning_count: number;
  error_count: number;
  passed: boolean;
  issues?: VerificationIssue[];
}

export interface DefinitionDraftVerificationOutcome {
  draft: KiviNativeDefinitionDocument;
  report: DefinitionVerificationReport;
}

export interface TelemetryChannelSample {
  channel_name: string;
  unit?: string | null;
  min_value: number;
  max_value: number;
  sample_count: number;
}

export interface TelemetryCorroborationInput {
  log_id: string;
  recorded_at_ms?: number | null;
  channels: TelemetryChannelSample[];
}

export interface TelemetryCorroborationReport {
  log_count: number;
  matched_map_count: number;
  promoted_map_count: number;
  blocked_or_unchanged_count: number;
  warnings?: string[];
}

export interface TelemetryCorroborationOutcome {
  draft: KiviNativeDefinitionDocument;
  report: TelemetryCorroborationReport;
}

export interface BlindExportOutput {
  format: BlindExportFormat;
  filename_hint: string;
  text_payload: string | null;
  bytes: number[] | null;
  loss_report?: ExportLossReport | null;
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
  if (out.format === 'kivi_json' && typeof out.text_payload === 'string') {
    return {
      kind: 'text',
      filename: out.filename_hint || 'blind_v3_draft.kivi.json',
      content: out.text_payload,
      mime: 'application/json',
    };
  }
  if (out.format === 'a2l_draft' && typeof out.text_payload === 'string') {
    return {
      kind: 'text',
      filename: out.filename_hint || 'blind_v3_draft.a2l',
      content: out.text_payload,
      mime: 'text/plain;charset=utf-8',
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

export async function bridgeGenerateBlindDefinitionDraft(
  report: BlindAutoWorkspaceReport,
  title?: string
): Promise<KiviNativeDefinitionDocument | null> {
  if (!isDesktopApp()) return null;
  return await invoke<KiviNativeDefinitionDocument>('generate_blind_definition_draft_cmd', {
    report,
    title: title ?? null,
  });
}

export async function bridgeVerifyDefinitionDraft(
  draft?: KiviNativeDefinitionDocument | null,
  applyUpdates = true
): Promise<DefinitionDraftVerificationOutcome | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DefinitionDraftVerificationOutcome>('verify_definition_draft_cmd', {
    draft: draft ?? null,
    applyUpdates,
  });
}

export async function bridgeExportDefinitionDraft(
  format: BlindExportFormat,
  draft?: KiviNativeDefinitionDocument | null,
  title?: string
): Promise<BlindExportOutput | null> {
  if (!isDesktopApp()) return null;
  return await invoke<BlindExportOutput>('export_definition_draft_cmd', {
    format,
    title: title ?? null,
    draft: draft ?? null,
  });
}

export async function bridgeCorroborateDefinitionTelemetry(
  inputs: TelemetryCorroborationInput[],
  draft?: KiviNativeDefinitionDocument | null
): Promise<TelemetryCorroborationOutcome | null> {
  if (!isDesktopApp()) return null;
  return await invoke<TelemetryCorroborationOutcome>('corroborate_definition_telemetry_cmd', {
    inputs,
    draft: draft ?? null,
  });
}
