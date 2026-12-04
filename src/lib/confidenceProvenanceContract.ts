/**
 * Phase 1D.3 — Rust–TypeScript Confidence, Evidence Provenance, MCU Verification,
 * Definition Compatibility & Map Confirmation Contract
 *
 * Mirrors the exact serde wire schemas emitted by `kivi-scanner`:
 * - `confidence_provenance.rs`
 * - `mcu_verification.rs`
 * - `definition_compatibility.rs`
 * - `map_confirmation.rs`
 * - `kivi-defs/src/patch.rs` (`SignatureRequirement`, `SignatureEvaluation`)
 *
 * Design invariants:
 * 1. Unknown/unrecognized enum values normalize conservatively to `'unknown'` or
 *    fail-closed states (`'insufficient_evidence'`, `'unreproducible_or_missing'`),
 *    NEVER promoting into `'probable'`, `'verified'`, or `'confirmed_match'`.
 * 2. Active contradictions (`'contradicted'`, failing verification, `contradicts`
 *    relations, or rejected MCU hypotheses) are NEVER suppressed or averaged away.
 * 3. `axis_valid_fraction` stays `null` when zero ROM-backed axes were checked
 *    (never coerced to `1.0`).
 * 4. `Auto-Tune Apply` remains unconditionally blocked across ALL 6 compatibility
 *    grades regardless of `force_apply`.
 */

import type { HardwareMcuArch, McuArchVerificationState } from './ruleMatchingContract.ts';
import type { IdentityStatus, IdentityVerification } from './romIdentityLocal.ts';

export const PROVENANCE_CONTRACT_VERSION = 1 as const;

export type DTypeWire = 'u8' | 'i8' | 'u16' | 'i16' | 'u32' | 'i32' | 'f32';
export type EndianWire = 'big' | 'little';

export type ArtifactKind =
  | 'rom_binary'
  | 'definition_xdf'
  | 'definition_a2l'
  | 'definition_damos'
  | 'definition_kp'
  | 'definition_xml'
  | 'rulepack'
  | 'external_ref'
  | 'hardware_inspection'
  | 'telemetry_log';

export type SourceAuthorityTier = 'tier_a' | 'tier_b' | 'tier_c';

export type TechnicalReproducibility =
  | 'deterministic_cryptographic'
  | 'deterministic_structural'
  | 'manual_observation'
  | 'heuristic_automated'
  | 'unreproducible_or_missing';

export type EvidenceOrigin = 'manual_reviewed' | 'auto_inferred';

export type DimensionConfidence =
  | 'unknown'
  | 'unverified'
  | 'weak_evidence'
  | 'probable'
  | 'verified'
  | 'contradicted';

export const DIMENSION_CONFIDENCE_VALUES: readonly DimensionConfidence[] = [
  'unknown',
  'unverified',
  'weak_evidence',
  'probable',
  'verified',
  'contradicted',
];

export type ConfidenceDimension =
  | 'ecu_identity'
  | 'ecu_variant'
  | 'mcu_architecture'
  | 'definition_compatibility'
  | 'rom_address'
  | 'data_dimensions'
  | 'data_layout'
  | 'axis_identification'
  | 'data_type'
  | 'signedness_endianness'
  | 'conversion_scaling'
  | 'semantic_classification';

export const ALL_CONFIDENCE_DIMENSIONS: readonly ConfidenceDimension[] = [
  'ecu_identity',
  'ecu_variant',
  'mcu_architecture',
  'definition_compatibility',
  'rom_address',
  'data_dimensions',
  'data_layout',
  'axis_identification',
  'data_type',
  'signedness_endianness',
  'conversion_scaling',
  'semantic_classification',
];

export type EvidencePolarity = 'supports' | 'contradicts' | 'neutral';

export type VerificationStatus =
  | 'unverified'
  | 'checked_valid'
  | 'checked_failed'
  | 'not_evaluated';

export type OriginArtifact = {
  artifact_id: string;
  artifact_kind: ArtifactKind;
  source_ref: string;
  source_dataset_id?: string | null;
  source_sha256?: string | null;
  normalized_content_sha256?: string | null;
  content_hash_available: boolean;
  observed_timestamp?: string | null;
  timestamp_is_cryptographic_proof: boolean;
};

export type SignalRoot =
  | { kind: 'rom_byte_span'; artifact_id: string; start: number; end: number; tag: string }
  | { kind: 'rom_ascii_token'; artifact_id: string; token: string; offset: number }
  | { kind: 'isa_multi_word_pair_scan'; artifact_id: string; arch_family: string }
  | { kind: 'isa_opcode_vector_scan'; artifact_id: string; arch_family: string }
  | { kind: 'definition_header_meta'; artifact_id: string; field: string }
  | { kind: 'definition_map_spec'; artifact_id: string; canonical_decl_key: string }
  | { kind: 'xdf_default_signature_patch'; artifact_id: string; patch_id: string }
  | { kind: 'memory_region_partition'; artifact_id: string; region_kind: string }
  | { kind: 'rom_xref_pointer_array'; artifact_id: string; xref_class: string; target_address: number }
  | { kind: 'physical_chip_marking'; marking_id: string }
  | { kind: 'recorded_telemetry_channel'; log_id: string; signal: string }
  | { kind: 'external_reference_doc'; ref_id: string }
  | { kind: 'malformed_or_missing'; reason: string };

export type EvidenceRelation =
  | { kind: 'derived_from'; parent_evidence_id: string }
  | { kind: 'shared_origin'; peer_evidence_id: string; shared_root: SignalRoot }
  | { kind: 'potential_shared_upstream'; peer_evidence_id: string; assumption: string }
  | { kind: 'duplicate_content_of'; canonical_evidence_id: string }
  | { kind: 'contradicts'; peer_evidence_id: string; reason: string };

export interface EvidenceRecord {
  evidence_id: string;
  evidence_type: string;
  producer_id: string;
  canonical_artifact_digest: string;
  canonical_target_key: string;
  normalized_payload_digest: string;
  dimension: ConfidenceDimension;
  polarity: EvidencePolarity;
  source_tier: SourceAuthorityTier;
  reproducibility: TechnicalReproducibility;
  origin: EvidenceOrigin;
  origin_artifact_id: string;
  source_ref: string;
  ecu_rom_ref?: string | null;
  definition_ref?: string | null;
  verification_method: string;
  verification_status: VerificationStatus;
  signal_roots: SignalRoot[];
  relations?: EvidenceRelation[];
  derived_only: boolean;
  max_cap: DimensionConfidence;
  summary: string;
  contradictions?: string[];
  duplicate_aliases?: string[];
  provenance_complete?: boolean;
  benchmark_or_test_ref?: string | null;
}

export interface DimensionStateEntry {
  confidence: DimensionConfidence;
  supporting_evidence_ids: string[];
  contradicting_evidence_ids: string[];
  direct_independent_source_count: number;
  corroborating_disjoint_priors: number;
  notes: string[];
}

export interface ConfidenceProfile {
  contract_version: number;
  target_key: string;
  dimensions: Record<ConfidenceDimension, DimensionStateEntry>;
}

export type HypothesisStatus =
  | 'corroborated'
  | 'derived_only'
  | 'unverified_raw'
  | 'contradicted';

export const HYPOTHESIS_STATUS_VALUES: readonly HypothesisStatus[] = [
  'corroborated',
  'derived_only',
  'unverified_raw',
  'contradicted',
];

export interface McuHypothesisRecord {
  hypothesis_arch: string;
  producer_id: string;
  raw_detector_confidence?: number | null;
  status: HypothesisStatus;
  supporting_evidence_ids: string[];
  contradicting_evidence_ids: string[];
  rationale: string;
}

export interface ActualMcuArchitecture {
  inferred_arch?: HardwareMcuArch | null;
  state: DimensionConfidence;
  direct_isa_source_count: number;
  derived_only: boolean;
  has_contradicted_hypothesis: boolean;
  contradicted_arches: string[];
}

export interface PhysicalSiliconStatus {
  inspected: boolean;
  chip_marking?: string | null;
  state: DimensionConfidence;
  note: string;
}

export interface McuArchitectureAssessment {
  verification_state: McuArchVerificationState;
  expected_family_arches: HardwareMcuArch[];
  hypotheses: McuHypothesisRecord[];
  actual_architecture: ActualMcuArchitecture;
  external_supporting_refs: string[];
  physical_silicon: PhysicalSiliconStatus;
  confidence_profile: ConfidenceProfile;
  evidence_records: EvidenceRecord[];
}

export type DefinitionCompatibilityGrade =
  | 'exact_verified_match'
  | 'strong_probable_match'
  | 'partial_compatibility'
  | 'ambiguous_compatibility'
  | 'incompatible_definition'
  | 'insufficient_evidence';

export const DEFINITION_COMPATIBILITY_GRADES: readonly DefinitionCompatibilityGrade[] = [
  'exact_verified_match',
  'strong_probable_match',
  'partial_compatibility',
  'ambiguous_compatibility',
  'incompatible_definition',
  'insufficient_evidence',
];

export type AxisEvaluationState =
  | 'not_required'
  | 'not_present'
  | 'present_not_checked'
  | 'checked_all_valid'
  | 'checked_partially_valid'
  | 'checked_invalid';

export const AXIS_EVALUATION_STATES: readonly AxisEvaluationState[] = [
  'not_required',
  'not_present',
  'present_not_checked',
  'checked_all_valid',
  'checked_partially_valid',
  'checked_invalid',
];

export type AxisOriginClass =
  | 'none_required'
  | 'missing'
  | 'virtual_fixed_literal'
  | 'unresolved_linked'
  | 'rom_backed_inspected';

export type CompatibilityItemBucket =
  | 'metadata_only'
  | 'excluded_non_flash'
  | 'flash_map';

export type RomRegionKindWire =
  | 'boot_vectors'
  | 'code'
  | 'calibration'
  | 'blank_erased'
  | 'blank_zero'
  | 'encrypted_or_compressed'
  | 'descriptor_or_pointers'
  | 'trailer_checksum';

export type SignatureRequirement =
  | 'required'
  | 'optional_advisory'
  | 'absent'
  | 'unsupported_or_unrecognized';

export type SignatureEvaluation =
  | 'matched'
  | 'failed'
  | 'not_evaluated'
  | 'not_applicable';

export interface SignatureMatchSummary {
  has_signatures: boolean;
  matched: boolean;
  matched_patch_names: string[];
  requirement?: SignatureRequirement;
  evaluation?: SignatureEvaluation;
  unsupported_reasons?: string[];
}

export interface AxisEvaluationSummary {
  state: AxisEvaluationState;
  axis_required_maps: number;
  axes_expected_total: number;
  axes_rom_checked: number;
  axes_rom_valid: number;
  axes_virtual_checked: number;
  axes_virtual_malformed: number;
  axes_missing: number;
  /** Strictly `null` when `axes_rom_checked === 0` (never coerced to `1.0`). */
  axis_valid_fraction?: number | null;
  axis_provenance: AxisOriginClass;
  inspected_against_rom: boolean;
}

export interface ItemAxisOutcome {
  origin: AxisOriginClass;
  rom_checked: boolean;
  rom_valid: boolean;
  virtual_checked: boolean;
  virtual_valid: boolean;
  missing: boolean;
  is_constant: boolean;
  region_kind?: RomRegionKindWire | null;
  reason: string;
}

export interface CompatItemAssessment {
  id: string;
  name: string;
  bucket: CompatibilityItemBucket;
  address: number;
  byte_span_end: number;
  rows: number;
  cols: number;
  in_rom: boolean;
  is_multi_cell: boolean;
  is_flat_constant: boolean;
  is_smooth: boolean;
  overlaps_code_or_vectors: boolean;
  is_blank_erased: boolean;
  failed_axis: boolean;
  bad_dtype_or_scaling: boolean;
  is_bad_map: boolean;
  overlapping_region?: RomRegionKindWire | null;
  roughness?: number | null;
  x_axis_outcome?: ItemAxisOutcome | null;
  y_axis_outcome?: ItemAxisOutcome | null;
  reasons: string[];
}

export interface CompatibilityMetricsSnapshot {
  parse_failed: boolean;
  encrypted_without_key: boolean;
  n_raw_declared: number;
  n_metadata_only: number;
  n_excluded_non_flash: number;
  n_flash_expected: number;
  tables_in_rom: number;
  n_multi_cell_in_rom: number;
  n_scalar_in_rom: number;
  n_smooth_multi_cell: number;
  n_unprojectable_or_oob: number;
  n_code_overlap_in_rom: number;
  n_blank_erased_in_rom: number;
  n_bad_dtype_or_scaling: number;
  bad_maps: number;
  size_mismatch: boolean;
  expected_rom_size?: number | null;
  rom_len?: number | null;
  rom_size_ratio?: number | null;
  known_revision_delta: boolean;
  competing_flash_bases_tie_within_10pct: boolean;
  competing_unresolved_variant_tokens: boolean;
  flash_in_rom_fraction?: number | null;
  oob_or_blank_fraction?: number | null;
  code_overlap_fraction?: number | null;
  blank_erasure_fraction?: number | null;
  bad_dtype_or_scaling_fraction?: number | null;
  smooth_fraction?: number | null;
  bad_fraction?: number | null;
  total_coverage_disclosure: number;
  axis_summary: AxisEvaluationSummary;
  identity_status: IdentityStatus;
  sig_requirement: SignatureRequirement;
  sig_evaluation: SignatureEvaluation;
}

export type EditPolicy =
  | 'allowed_valid_calibration'
  | 'allowed_with_identity_caution'
  | 'guarded_non_defective_only'
  | 'blocked_by_default'
  | 'read_only_diagnostic_only';

export type FlashPolicy =
  | 'gated_by_oem_checksum_and_diff'
  | 'blocked_without_oem_confirm'
  | 'blocked_while_ambiguous'
  | 'permanently_hard_blocked';

export interface SafetyGateActionMatrix {
  grade: DefinitionCompatibilityGrade;
  force_apply_diagnostic_only: boolean;
  smart_import_auto_apply: boolean;
  direct_xdf_load_allowed: boolean;
  inspect_maps_allowed: boolean;
  edit_map_values_policy: EditPolicy;
  confirm_map_allowed: boolean;
  /** Unconditionally `false` across ALL six grades even when `force_apply` is true. */
  auto_tune_apply_allowed: boolean;
  checksum_verify_allowed: boolean;
  checksum_repair_allowed: boolean;
  hardware_flash_policy: FlashPolicy;
  caution_banner?: string | null;
}

export interface DefinitionCompatibilityReport {
  grade: DefinitionCompatibilityGrade;
  winning_rule_id: string;
  winning_reason: string;
  provisional_thresholds_note: string;
  metrics: CompatibilityMetricsSnapshot;
  axis_summary: AxisEvaluationSummary;
  signature: SignatureMatchSummary;
  identity: IdentityVerification;
  action_matrix: SafetyGateActionMatrix;
  confidence_profile: ConfidenceProfile;
  diagnostics: string[];
  item_assessments: CompatItemAssessment[];
}

export type MapConfirmationOutcome =
  | 'confirmed_match'
  | 'probable'
  | 'ambiguous'
  | 'unknown'
  | 'contradicted';

export const MAP_CONFIRMATION_OUTCOMES: readonly MapConfirmationOutcome[] = [
  'confirmed_match',
  'probable',
  'ambiguous',
  'unknown',
  'contradicted',
];

export type RomXrefEvidenceClass =
  | 'raw_pointer_hit'
  | 'validated_structural_xref'
  | 'multi_ref_dataflow_xref'
  | 'derived_from_definition_address'
  | 'derived_from_prior_inference';

export const ROM_XREF_EVIDENCE_CLASSES: readonly RomXrefEvidenceClass[] = [
  'raw_pointer_hit',
  'validated_structural_xref',
  'multi_ref_dataflow_xref',
  'derived_from_definition_address',
  'derived_from_prior_inference',
];

export interface RomXrefCandidateReport {
  xref_class?: RomXrefEvidenceClass | null;
  gates_passed: [boolean, boolean, boolean, boolean, boolean, boolean];
  matched_target_offset?: number | null;
  matched_pointer_stride?: number | null;
  aligned: boolean;
  overlaps_protected_region: boolean;
  shared_upstream_assumption?: string | null;
  rationale: string;
}

export interface MapConfirmationReport {
  map_id: string;
  map_name: string;
  canonical_map_key: string;
  address: number;
  rows: number;
  cols: number;
  outcome: MapConfirmationOutcome;
  decision_rule_id: string;
  rationale: string;
  source_tier: SourceAuthorityTier;
  layer1_workspace_gate_ok: boolean;
  layer2_structural_gate_ok: boolean;
  layer3_semantic_gate_ok: boolean;
  direct_rom_address_sources: number;
  conflicting_dimensions: ConfidenceDimension[];
  xref_evidence?: RomXrefCandidateReport | null;
  confidence_profile: ConfidenceProfile;
  evidence_records: EvidenceRecord[];
}

export interface MapConfirmationCounts {
  total_maps: number;
  confirmed_count: number;
  probable_count: number;
  ambiguous_count: number;
  unknown_count: number;
  contradicted_count: number;
}

export interface WorkspaceMapConfirmationSummary {
  counts: MapConfirmationCounts;
  reports: MapConfirmationReport[];
}

export type AnalysisExecutionMode = 'desktop_ipc' | 'browser_local_fallback';

export const BROWSER_LOCAL_FALLBACK_NOTICE =
  'browser_local_fallback: Full Phase 1D.3 ROM memory-map partition, multi-word MCU ISA verification, and 6-grade compatibility scoring require the desktop backend.';

export type ParseResult<T> =
  | { ok: true; value: T; warnings: string[] }
  | { ok: false; error: string };

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function asStringArray(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value.filter((item): item is string => typeof item === 'string');
}

function asFiniteNumberOrNull(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value)) return value;
  return null;
}

function normalizeFromList<T extends string>(
  raw: unknown,
  allowed: readonly T[],
  fallback: T
): { value: T; recognized: boolean } {
  if (typeof raw === 'string' && (allowed as readonly string[]).includes(raw)) {
    return { value: raw as T, recognized: true };
  }
  return { value: fallback, recognized: false };
}

export function normalizeDimensionConfidence(raw: unknown): {
  value: DimensionConfidence;
  recognized: boolean;
} {
  return normalizeFromList(raw, DIMENSION_CONFIDENCE_VALUES, 'unknown');
}

export function normalizeConfidenceDimension(raw: unknown): {
  value: ConfidenceDimension;
  recognized: boolean;
} {
  return normalizeFromList(raw, ALL_CONFIDENCE_DIMENSIONS, 'semantic_classification');
}

export function normalizeHypothesisStatus(raw: unknown): {
  value: HypothesisStatus;
  recognized: boolean;
} {
  return normalizeFromList(raw, HYPOTHESIS_STATUS_VALUES, 'unverified_raw');
}

export function normalizeMcuVerificationState(raw: unknown): {
  value: McuArchVerificationState;
  recognized: boolean;
} {
  const allowed: readonly McuArchVerificationState[] = [
    'independently_corroborated',
    'derived_from_same_signal',
    'unverified_raw',
    'contradicts_family',
    'unknown',
  ];
  return normalizeFromList(raw, allowed, 'unknown');
}

export function normalizeCompatibilityGrade(raw: unknown): {
  value: DefinitionCompatibilityGrade;
  recognized: boolean;
} {
  return normalizeFromList(raw, DEFINITION_COMPATIBILITY_GRADES, 'insufficient_evidence');
}

export function normalizeAxisEvaluationState(raw: unknown): {
  value: AxisEvaluationState;
  recognized: boolean;
} {
  return normalizeFromList(raw, AXIS_EVALUATION_STATES, 'not_present');
}

export function normalizeMapConfirmationOutcome(raw: unknown): {
  value: MapConfirmationOutcome;
  recognized: boolean;
} {
  return normalizeFromList(raw, MAP_CONFIRMATION_OUTCOMES, 'unknown');
}

export function normalizeRomXrefClass(raw: unknown): {
  value: RomXrefEvidenceClass;
  recognized: boolean;
} {
  return normalizeFromList(raw, ROM_XREF_EVIDENCE_CLASSES, 'raw_pointer_hit');
}

export function createUnknownDimensionEntry(note?: string): DimensionStateEntry {
  return {
    confidence: 'unknown',
    supporting_evidence_ids: [],
    contradicting_evidence_ids: [],
    direct_independent_source_count: 0,
    corroborating_disjoint_priors: 0,
    notes: note ? [note] : [],
  };
}

export function createUnknownConfidenceProfile(targetKey: string): ConfidenceProfile {
  const dims = {} as Record<ConfidenceDimension, DimensionStateEntry>;
  for (const dim of ALL_CONFIDENCE_DIMENSIONS) {
    dims[dim] = createUnknownDimensionEntry();
  }
  return {
    contract_version: PROVENANCE_CONTRACT_VERSION,
    target_key: targetKey,
    dimensions: dims,
  };
}

export function parseConfidenceProfile(raw: unknown): ParseResult<ConfidenceProfile> {
  if (!isRecord(raw)) {
    return { ok: false, error: 'ConfidenceProfile must be a non-null JSON object' };
  }
  if (typeof raw.target_key !== 'string' || !raw.target_key.trim()) {
    return { ok: false, error: 'ConfidenceProfile missing non-empty target_key' };
  }
  const version =
    typeof raw.contract_version === 'number' && Number.isInteger(raw.contract_version)
      ? raw.contract_version
      : PROVENANCE_CONTRACT_VERSION;
  if (!isRecord(raw.dimensions)) {
    return { ok: false, error: 'ConfidenceProfile missing dimensions map' };
  }

  const warnings: string[] = [];
  if (version !== PROVENANCE_CONTRACT_VERSION) {
    warnings.push(`Unexpected contract_version ${version}; normalized conservatively`);
  }

  const outDims = {} as Record<ConfidenceDimension, DimensionStateEntry>;
  for (const dim of ALL_CONFIDENCE_DIMENSIONS) {
    const rawEntry = raw.dimensions[dim];
    if (!isRecord(rawEntry)) {
      outDims[dim] = createUnknownDimensionEntry('Missing dimension entry normalized to unknown');
      warnings.push(`Dimension '${dim}' missing; defaulted to unknown`);
      continue;
    }
    const confNorm = normalizeDimensionConfidence(rawEntry.confidence);
    if (!confNorm.recognized) {
      warnings.push(`Unrecognized confidence '${String(rawEntry.confidence)}' on '${dim}'`);
    }
    const supporting = asStringArray(rawEntry.supporting_evidence_ids);
    const contradicting = asStringArray(rawEntry.contradicting_evidence_ids);
    const directCount =
      typeof rawEntry.direct_independent_source_count === 'number' &&
      rawEntry.direct_independent_source_count >= 0
        ? Math.trunc(rawEntry.direct_independent_source_count)
        : 0;
    const priorCount =
      typeof rawEntry.corroborating_disjoint_priors === 'number' &&
      rawEntry.corroborating_disjoint_priors >= 0
        ? Math.trunc(rawEntry.corroborating_disjoint_priors)
        : 0;

    // Never allow contradicting records to be masked as positive confidence.
    const effectiveConfidence: DimensionConfidence =
      contradicting.length > 0 ? 'contradicted' : confNorm.value;

    outDims[dim] = {
      confidence: effectiveConfidence,
      supporting_evidence_ids: supporting,
      contradicting_evidence_ids: contradicting,
      direct_independent_source_count: directCount,
      corroborating_disjoint_priors: priorCount,
      notes: asStringArray(rawEntry.notes),
    };
  }

  return {
    ok: true,
    value: {
      contract_version: PROVENANCE_CONTRACT_VERSION,
      target_key: raw.target_key,
      dimensions: outDims,
    },
    warnings,
  };
}

export function profileContradictedDimensions(
  profile: ConfidenceProfile
): ConfidenceDimension[] {
  return ALL_CONFIDENCE_DIMENSIONS.filter(
    (dim) =>
      profile.dimensions[dim]?.confidence === 'contradicted' ||
      (profile.dimensions[dim]?.contradicting_evidence_ids.length ?? 0) > 0
  );
}

/**
 * Exact TypeScript mirror of Rust `definition_compatibility::build_safety_action_matrix`.
 * Unconditionally blocks `auto_tune_apply_allowed` across ALL six grades even when `force_apply` is true.
 */
export function buildSafetyActionMatrix(
  grade: DefinitionCompatibilityGrade,
  forceApply: boolean,
  isCommunityXdf: boolean,
  hasSufficientTables: boolean
): SafetyGateActionMatrix {
  switch (grade) {
    case 'exact_verified_match':
      return {
        grade,
        force_apply_diagnostic_only: false,
        smart_import_auto_apply: true,
        direct_xdf_load_allowed: true,
        inspect_maps_allowed: true,
        edit_map_values_policy: 'allowed_valid_calibration',
        confirm_map_allowed: !isCommunityXdf,
        auto_tune_apply_allowed: false,
        checksum_verify_allowed: true,
        checksum_repair_allowed: true,
        hardware_flash_policy: 'gated_by_oem_checksum_and_diff',
        caution_banner: isCommunityXdf
          ? 'Community XDF paired cleanly, but semantic map confirmation stays capped at Probable without Tier A/B corroboration'
          : null,
      };
    case 'strong_probable_match':
      return {
        grade,
        force_apply_diagnostic_only: forceApply,
        smart_import_auto_apply: true,
        direct_xdf_load_allowed: true,
        inspect_maps_allowed: true,
        edit_map_values_policy: 'allowed_with_identity_caution',
        confirm_map_allowed: false,
        auto_tune_apply_allowed: false,
        checksum_verify_allowed: true,
        checksum_repair_allowed: true,
        hardware_flash_policy: 'blocked_without_oem_confirm',
        caution_banner:
          'Strong structural/content match, but ECU identity or ROM-backed axis/advisory proof is incomplete (ConfirmedMatch blocked)',
      };
    case 'partial_compatibility':
      return {
        grade,
        force_apply_diagnostic_only: forceApply,
        smart_import_auto_apply: false,
        direct_xdf_load_allowed: forceApply,
        inspect_maps_allowed: true,
        edit_map_values_policy: 'guarded_non_defective_only',
        confirm_map_allowed: false,
        auto_tune_apply_allowed: false,
        checksum_verify_allowed: true,
        checksum_repair_allowed: forceApply,
        hardware_flash_policy: 'blocked_without_oem_confirm',
        caution_banner:
          'Partial compatibility: defective or revision-shifted maps must stay quarantined before editing',
      };
    case 'ambiguous_compatibility':
      return {
        grade,
        force_apply_diagnostic_only: forceApply,
        smart_import_auto_apply: false,
        direct_xdf_load_allowed: forceApply,
        inspect_maps_allowed: true,
        edit_map_values_policy: 'blocked_by_default',
        confirm_map_allowed: false,
        auto_tune_apply_allowed: false,
        checksum_verify_allowed: true,
        checksum_repair_allowed: false,
        hardware_flash_policy: 'blocked_while_ambiguous',
        caution_banner:
          'Ambiguous definition compatibility: competing flash bases or variants unresolved',
      };
    case 'incompatible_definition':
      return {
        grade,
        force_apply_diagnostic_only: forceApply,
        smart_import_auto_apply: false,
        direct_xdf_load_allowed: forceApply,
        inspect_maps_allowed: true,
        edit_map_values_policy: 'read_only_diagnostic_only',
        confirm_map_allowed: false,
        auto_tune_apply_allowed: false,
        checksum_verify_allowed: true,
        checksum_repair_allowed: false,
        hardware_flash_policy: 'permanently_hard_blocked',
        caution_banner:
          'Incompatible definition: force_apply grants Diagnostic Inspection Mode ONLY; editing & flashing remain blocked',
      };
    case 'insufficient_evidence':
      return {
        grade,
        force_apply_diagnostic_only: forceApply,
        smart_import_auto_apply: false,
        direct_xdf_load_allowed: forceApply || hasSufficientTables,
        inspect_maps_allowed: true,
        edit_map_values_policy: hasSufficientTables
          ? 'guarded_non_defective_only'
          : 'read_only_diagnostic_only',
        confirm_map_allowed: false,
        auto_tune_apply_allowed: false,
        checksum_verify_allowed: true,
        checksum_repair_allowed: false,
        hardware_flash_policy: 'blocked_without_oem_confirm',
        caution_banner:
          'Insufficient evidence (<4 tables without primary ID or 0 flash declarations)',
      };
  }
}

export interface AutoTuneSafetyPolicyResult {
  blocked: true;
  auto_tune_apply_allowed: false;
  diagnostic_inspection_only: boolean;
  grade: DefinitionCompatibilityGrade;
  edit_policy: EditPolicy;
  hardware_flash_policy: FlashPolicy;
  reason: string;
}

/**
 * Evaluates Phase 1D.3 safety posture for Auto-Tune Apply across compatibility grades.
 * Always returns `{ blocked: true, auto_tune_apply_allowed: false }` across ALL 6 grades,
 * including when `forceApply === true` or when a compatibility report is absent.
 */
export function evaluateAutoTuneSafetyPolicy(
  grade: DefinitionCompatibilityGrade | null | undefined,
  forceApply = false,
  isCommunityXdf = true
): AutoTuneSafetyPolicyResult {
  const effectiveGrade = grade ?? 'insufficient_evidence';
  const matrix = buildSafetyActionMatrix(
    effectiveGrade,
    forceApply,
    isCommunityXdf,
    effectiveGrade !== 'insufficient_evidence'
  );
  return {
    blocked: true,
    auto_tune_apply_allowed: false,
    diagnostic_inspection_only:
      Boolean(forceApply) && effectiveGrade === 'incompatible_definition',
    grade: effectiveGrade,
    edit_policy: matrix.edit_map_values_policy,
    hardware_flash_policy: matrix.hardware_flash_policy,
    reason:
      matrix.caution_banner ??
      'Phase 1D.3 conservative policy keeps Auto-Tune ROM application disabled across all compatibility grades; review diff recommendations manually.',
  };
}

export function parseMcuArchitectureAssessment(
  raw: unknown
): ParseResult<McuArchitectureAssessment> {
  if (!isRecord(raw)) {
    return { ok: false, error: 'McuArchitectureAssessment must be an object' };
  }
  const profRes = parseConfidenceProfile(raw.confidence_profile);
  if (!profRes.ok) {
    return { ok: false, error: `McuArchitectureAssessment invalid profile: ${profRes.error}` };
  }
  const warnings = [...profRes.warnings];
  const verNorm = normalizeMcuVerificationState(raw.verification_state);
  if (!verNorm.recognized) {
    warnings.push(`Unrecognized verification_state '${String(raw.verification_state)}'`);
  }

  const hypotheses: McuHypothesisRecord[] = [];
  if (Array.isArray(raw.hypotheses)) {
    for (const h of raw.hypotheses) {
      if (!isRecord(h) || typeof h.hypothesis_arch !== 'string' || typeof h.producer_id !== 'string') {
        warnings.push('Skipped malformed hypothesis item');
        continue;
      }
      const stNorm = normalizeHypothesisStatus(h.status);
      if (!stNorm.recognized) {
        warnings.push(`Unrecognized hypothesis status '${String(h.status)}'`);
      }
      hypotheses.push({
        hypothesis_arch: h.hypothesis_arch,
        producer_id: h.producer_id,
        raw_detector_confidence: asFiniteNumberOrNull(h.raw_detector_confidence),
        status: stNorm.value,
        supporting_evidence_ids: asStringArray(h.supporting_evidence_ids),
        contradicting_evidence_ids: asStringArray(h.contradicting_evidence_ids),
        rationale: typeof h.rationale === 'string' ? h.rationale : '',
      });
    }
  }

  const rawAct = isRecord(raw.actual_architecture) ? raw.actual_architecture : {};
  const actStateNorm = normalizeDimensionConfidence(rawAct.state);
  if (!actStateNorm.recognized) {
    warnings.push(`Unrecognized actual_architecture.state '${String(rawAct.state)}'`);
  }
  const contradictedArches = asStringArray(rawAct.contradicted_arches);
  const hasContradictedHyp =
    Boolean(rawAct.has_contradicted_hypothesis) ||
    hypotheses.some((h) => h.status === 'contradicted');

  const rawSilicon = isRecord(raw.physical_silicon) ? raw.physical_silicon : {};
  const siliconStateNorm = normalizeDimensionConfidence(rawSilicon.state);

  return {
    ok: true,
    value: {
      verification_state: verNorm.value,
      expected_family_arches: Array.isArray(raw.expected_family_arches)
        ? (raw.expected_family_arches.filter((x): x is HardwareMcuArch => typeof x === 'string'))
        : [],
      hypotheses,
      actual_architecture: {
        inferred_arch:
          typeof rawAct.inferred_arch === 'string'
            ? (rawAct.inferred_arch as HardwareMcuArch)
            : null,
        state: actStateNorm.value,
        direct_isa_source_count:
          typeof rawAct.direct_isa_source_count === 'number'
            ? Math.max(0, Math.trunc(rawAct.direct_isa_source_count))
            : 0,
        derived_only: Boolean(rawAct.derived_only),
        has_contradicted_hypothesis: hasContradictedHyp,
        contradicted_arches: contradictedArches,
      },
      external_supporting_refs: asStringArray(raw.external_supporting_refs),
      physical_silicon: {
        inspected: Boolean(rawSilicon.inspected),
        chip_marking:
          typeof rawSilicon.chip_marking === 'string' ? rawSilicon.chip_marking : null,
        state: siliconStateNorm.value,
        note: typeof rawSilicon.note === 'string' ? rawSilicon.note : 'Not inspected',
      },
      confidence_profile: profRes.value,
      evidence_records: Array.isArray(raw.evidence_records)
        ? (raw.evidence_records.filter(isRecord) as unknown as EvidenceRecord[])
        : [],
    },
    warnings,
  };
}

export function parseDefinitionCompatibilityReport(
  raw: unknown
): ParseResult<DefinitionCompatibilityReport> {
  if (!isRecord(raw)) {
    return { ok: false, error: 'DefinitionCompatibilityReport must be an object' };
  }
  const gradeNorm = normalizeCompatibilityGrade(raw.grade);
  const warnings: string[] = [];
  if (!gradeNorm.recognized) {
    warnings.push(
      `Unrecognized compatibility grade '${String(raw.grade)}'; normalized to insufficient_evidence`
    );
  }
  if (!isRecord(raw.axis_summary) || !isRecord(raw.metrics)) {
    return {
      ok: false,
      error: 'DefinitionCompatibilityReport missing axis_summary or metrics',
    };
  }
  const profRes = parseConfidenceProfile(raw.confidence_profile);
  if (!profRes.ok) {
    return {
      ok: false,
      error: `DefinitionCompatibilityReport invalid profile: ${profRes.error}`,
    };
  }
  warnings.push(...profRes.warnings);

  const axStateNorm = normalizeAxisEvaluationState(raw.axis_summary.state);
  if (!axStateNorm.recognized) {
    warnings.push(`Unrecognized axis state '${String(raw.axis_summary.state)}'`);
  }
  const axesChecked =
    typeof raw.axis_summary.axes_rom_checked === 'number'
      ? Math.max(0, Math.trunc(raw.axis_summary.axes_rom_checked))
      : 0;
  // Preserve strict null when zero ROM-backed axes were checked (never coerce to 1.0!).
  const axisValidFraction =
    axesChecked > 0 ? asFiniteNumberOrNull(raw.axis_summary.axis_valid_fraction) : null;

  const axisSummary: AxisEvaluationSummary = {
    state: axStateNorm.value,
    axis_required_maps: Number(raw.axis_summary.axis_required_maps ?? 0),
    axes_expected_total: Number(raw.axis_summary.axes_expected_total ?? 0),
    axes_rom_checked: axesChecked,
    axes_rom_valid: Number(raw.axis_summary.axes_rom_valid ?? 0),
    axes_virtual_checked: Number(raw.axis_summary.axes_virtual_checked ?? 0),
    axes_virtual_malformed: Number(raw.axis_summary.axes_virtual_malformed ?? 0),
    axes_missing: Number(raw.axis_summary.axes_missing ?? 0),
    axis_valid_fraction: axisValidFraction,
    axis_provenance:
      typeof raw.axis_summary.axis_provenance === 'string'
        ? (raw.axis_summary.axis_provenance as AxisOriginClass)
        : 'missing',
    inspected_against_rom: Boolean(raw.axis_summary.inspected_against_rom),
  };

  const forceApply = isRecord(raw.action_matrix)
    ? Boolean(raw.action_matrix.force_apply_diagnostic_only)
    : false;
  const hasValidEditPolicy =
    isRecord(raw.action_matrix) &&
    typeof raw.action_matrix.edit_map_values_policy === 'string' &&
    [
      'allowed_valid_calibration',
      'allowed_with_identity_caution',
      'guarded_non_defective_only',
      'blocked_by_default',
      'read_only_diagnostic_only',
    ].includes(raw.action_matrix.edit_map_values_policy);
  const hasValidFlashPolicy =
    isRecord(raw.action_matrix) &&
    typeof raw.action_matrix.hardware_flash_policy === 'string' &&
    [
      'gated_by_oem_checksum_and_diff',
      'blocked_without_oem_confirm',
      'blocked_while_ambiguous',
      'permanently_hard_blocked',
    ].includes(raw.action_matrix.hardware_flash_policy);
  const parsedMatrix =
    hasValidEditPolicy && hasValidFlashPolicy && isRecord(raw.action_matrix)
      ? {
          ...(raw.action_matrix as unknown as SafetyGateActionMatrix),
          grade: gradeNorm.value,
          // Never trust an incoming true auto_tune_apply_allowed flag on the frontend boundary.
          auto_tune_apply_allowed: false,
        }
      : buildSafetyActionMatrix(
          gradeNorm.value,
          forceApply,
          true,
          Number(raw.metrics.tables_in_rom ?? 0) >= 4
        );

  return {
    ok: true,
    value: {
      ...(raw as unknown as DefinitionCompatibilityReport),
      grade: gradeNorm.value,
      winning_rule_id: typeof raw.winning_rule_id === 'string' ? raw.winning_rule_id : 'unknown',
      winning_reason: typeof raw.winning_reason === 'string' ? raw.winning_reason : '',
      provisional_thresholds_note:
        typeof raw.provisional_thresholds_note === 'string'
          ? raw.provisional_thresholds_note
          : '',
      axis_summary: axisSummary,
      metrics: {
        ...(raw.metrics as unknown as CompatibilityMetricsSnapshot),
        axis_summary: axisSummary,
      },
      action_matrix: parsedMatrix,
      confidence_profile: profRes.value,
      diagnostics: asStringArray(raw.diagnostics),
      item_assessments: Array.isArray(raw.item_assessments)
        ? (raw.item_assessments.filter(isRecord) as unknown as CompatItemAssessment[])
        : [],
    },
    warnings,
  };
}

export function parseMapConfirmationReport(
  raw: unknown
): ParseResult<MapConfirmationReport> {
  if (!isRecord(raw) || typeof raw.map_id !== 'string' || typeof raw.map_name !== 'string') {
    return { ok: false, error: 'MapConfirmationReport missing map_id or map_name' };
  }
  const profRes = parseConfidenceProfile(raw.confidence_profile);
  if (!profRes.ok) {
    return {
      ok: false,
      error: `MapConfirmationReport invalid profile: ${profRes.error}`,
    };
  }
  const warnings = [...profRes.warnings];
  const outNorm = normalizeMapConfirmationOutcome(raw.outcome);
  if (!outNorm.recognized) {
    warnings.push(`Unrecognized MapConfirmationOutcome '${String(raw.outcome)}'`);
  }
  const layer1Ok = raw.layer1_workspace_gate_ok !== false;
  const layer2Ok = raw.layer2_structural_gate_ok !== false;
  const layer3Ok = raw.layer3_semantic_gate_ok !== false;
  const contradicted = profileContradictedDimensions(profRes.value);
  let effectiveOutcome = outNorm.value;
  if ((!layer1Ok || !layer2Ok || !layer3Ok || contradicted.length > 0) && effectiveOutcome !== 'contradicted') {
    warnings.push(
      `MapConfirmationReport '${raw.map_id}' failed safety gate or holds contradicted dimension; downgraded from '${effectiveOutcome}' to 'contradicted'`
    );
    effectiveOutcome = 'contradicted';
  }
  const xref = isRecord(raw.xref_evidence)
    ? {
        ...(raw.xref_evidence as unknown as RomXrefCandidateReport),
        xref_class:
          raw.xref_evidence.xref_class != null
            ? normalizeRomXrefClass(raw.xref_evidence.xref_class).value
            : null,
      }
    : null;

  return {
    ok: true,
    value: {
      ...(raw as unknown as MapConfirmationReport),
      layer1_workspace_gate_ok: layer1Ok,
      layer2_structural_gate_ok: layer2Ok,
      layer3_semantic_gate_ok: layer3Ok,
      outcome: effectiveOutcome,
      conflicting_dimensions: contradicted,
      xref_evidence: xref,
      confidence_profile: profRes.value,
      evidence_records: Array.isArray(raw.evidence_records)
        ? (raw.evidence_records.filter(isRecord) as unknown as EvidenceRecord[])
        : [],
    },
    warnings,
  };
}
