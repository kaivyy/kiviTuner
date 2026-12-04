/**
 * Canonical Rust <-> TypeScript wire schema types and constants for strict rule classification.
 */

import type { BlindTable, MapClassification } from '../workbenchBridge.ts';

export type ClassifierIdentityState =
  | 'confirmed'
  | 'family_match_unverified'
  | 'conflict'
  | 'unknown';

export type IdentityRequirement = 'structural_only' | 'family_level' | 'exact_identity';

export type SpecificityTier =
  | 'generic_fallback'
  | 'rom_structural'
  | 'mcu_architecture'
  | 'ecu_family'
  | 'exact_variant'
  | 'exact_ecu_identity';

export type ClassificationStatus = 'matched' | 'conflict' | 'ambiguous';

export type AxisDirectionKind = 'ascending' | 'descending';

export type SignatureMatchMode =
  | 'exact_token'
  | 'anchored_prefix'
  | 'anchored_suffix'
  | 'explicit_wildcard'
  | 'binary_pattern'
  | 'contextual';

export type HardwareMcuArch =
  | 'c166'
  | 'mcs51'
  | 'mcs96'
  | 'arm_cortex_m'
  | 'arm_cortex_r'
  | 'super_h'
  | 'tri_core'
  | 'm68k'
  | 'rh850'
  | 'v850'
  | 'unknown';

export type ExtremaRegion =
  | 'TopLeft'
  | 'TopEdge'
  | 'TopRight'
  | 'LeftEdge'
  | 'Inner'
  | 'RightEdge'
  | 'BottomLeft'
  | 'BottomEdge'
  | 'BottomRight';

export type AxisSelector = 'X' | 'Y';

export interface SignatureSpec {
  mode: SignatureMatchMode;
  pattern: string;
  primary_mode?: SignatureMatchMode | null;
  case_sensitive?: boolean;
  normalize_whitespace?: boolean;
  min_len?: number | null;
  max_len?: number | null;
  min_occurrences?: number | null;
  addr_min?: number | null;
  addr_max?: number | null;
  min_literal_bytes?: number | null;
  context_patterns?: SignatureSpec[];
  context_window_bytes?: number | null;
}

export type MapCondition =
  | {
      kind: 'Dimensions';
      value: {
        min_rows?: number | null;
        max_rows?: number | null;
        min_cols?: number | null;
        max_cols?: number | null;
      };
    }
  | { kind: 'CellBits'; value: number[] }
  | {
      kind: 'RawRange';
      value: {
        min_lo?: number | null;
        min_hi?: number | null;
        max_lo?: number | null;
        max_hi?: number | null;
      };
    }
  | {
      kind: 'AxisBounds';
      value: {
        axis: AxisSelector;
        first_min?: number | null;
        first_max?: number | null;
        last_min?: number | null;
        last_max?: number | null;
      };
    }
  | { kind: 'MaxPositionMask'; value: boolean[] }
  | { kind: 'MinPositionMask'; value: boolean[] }
  | { kind: 'RomPatternPresent'; value: string }
  | { kind: 'RomAsciiContains'; value: string }
  | { kind: 'Signature'; value: SignatureSpec }
  | { kind: 'EcuFamily'; value: string[] }
  | { kind: 'EcuVariant'; value: string[] }
  | { kind: 'McuArch'; value: HardwareMcuArch[] }
  | {
      kind: 'RomSize';
      value: {
        min_bytes?: number | null;
        max_bytes?: number | null;
        exact_bytes?: number[];
      };
    }
  | {
      kind: 'AddressRange';
      value: {
        min_addr?: number | null;
        max_addr?: number | null;
      };
    }
  | { kind: 'Endianness'; value: { little_endian: boolean } }
  | { kind: 'Signedness'; value: { is_signed: boolean } }
  | { kind: 'FloatData'; value: { is_float: boolean } }
  | { kind: 'AxisDirection'; value: { axis: AxisSelector; direction: AxisDirectionKind } }
  | { kind: 'IsCurve'; value: boolean }
  | { kind: 'Not'; value: MapCondition };

export interface ConditionGroup {
  any_of: MapCondition[];
}

export interface ClassificationProposal {
  role_name: string;
  category: string;
  unit: string;
  factor: number;
  offset: number;
  decimals: number;
  priority: number;
}

export interface MapRule {
  id: string;
  description: string;
  condition_groups: ConditionGroup[];
  proposal: ClassificationProposal;
  identity_requirement?: IdentityRequirement | null;
  specificity_tier?: SpecificityTier | null;
  exclusions?: ConditionGroup[];
  supporting_conditions?: ConditionGroup[];
  any_of_paths?: ConditionGroup[][];
  mutually_exclusive_with?: string[];
}

export interface RuleGroup {
  name: string;
  preconditions: ConditionGroup[];
  rules: MapRule[];
  identity_requirement?: IdentityRequirement;
  specificity_tier?: SpecificityTier | null;
  exclusions?: ConditionGroup[];
}

export interface MapClassifierDb {
  schema_version: number;
  groups: RuleGroup[];
}

export type EcuIdentityStatus = 'confirmed' | 'tentative' | 'conflict' | 'unknown';

export interface EcuFingerprintLike {
  manufacturer: string;
  family: string;
  variant?: string | null;
  cal_ids: string[];
  hw_numbers: string[];
  sw_numbers: string[];
  part_numbers: string[];
  confidence?: number;
  evidence?: string[];
  identity_status?: EcuIdentityStatus;
  secondary_part_numbers?: string[];
  conflicts?: string[];
}

export type IdentityStatusLike = 'confirmed' | 'family_match_unverified' | 'conflict' | 'unknown';

export interface IdentityVerificationLike {
  status: IdentityStatusLike;
  reason: string;
  matched_token?: string | null;
  conflict_detail?: string | null;
}

export type McuArchVerificationState =
  | 'independently_corroborated'
  | 'derived_from_same_signal'
  | 'unverified_raw'
  | 'contradicts_family'
  | 'unknown';

export type CodeXrefCpuArch =
  | 'tricore'
  | 'power_pc_vle'
  | 'power_pc_book_e'
  | 'super_h'
  | 'rh850_v850'
  | 'c166'
  | 'arm_cortex'
  | 'm68k'
  | 'none';

export interface CodeXrefArchSummary {
  arch: CodeXrefCpuArch;
  confidence_pairs: number;
}

export interface ClassifierIdentityContext {
  identity_state: ClassifierIdentityState;
  fingerprint: EcuFingerprintLike | null;
  mcu_arch: HardwareMcuArch;
  mcu_arch_verified?: McuArchVerificationState;
  rom_len: number | null;
  identity_verification: IdentityVerificationLike | null;
  conflicts: string[];
}

export interface RomAsciiToken {
  offset: number;
  raw: string;
  upper: string;
}

export interface RomPrintableRun {
  offset: number;
  raw: string;
  upper: string;
}

export type RuleValidationSeverity = 'error';

export interface RuleValidationIssue {
  severity: RuleValidationSeverity;
  group_name: string;
  rule_id: string | null;
  message: string;
}

export interface RulepackValidationReport {
  is_valid: boolean;
  duplicate_rule_ids: string[];
  rejected_rule_ids: string[];
  issues: RuleValidationIssue[];
}

export type ClassificationDecision =
  | { outcome: 'matched'; data: MapClassification }
  | { outcome: 'conflict'; data: MapClassification }
  | { outcome: 'ambiguous'; data: MapClassification }
  | { outcome: 'unmatched'; data: { blocked_reasons: string[] } };

export interface ClassificationEpoch {
  activeDocId: string | null;
  romRevision: number;
  effectiveRomSize: number;
  hasRom: boolean;
}

export const SPECIFICITY_TIER_RANK: Record<SpecificityTier, number> = {
  generic_fallback: 0,
  rom_structural: 1,
  mcu_architecture: 2,
  ecu_family: 3,
  exact_variant: 4,
  exact_ecu_identity: 5,
};

export const SUPPORTED_RULEPACK_SCHEMA_VERSION = 1;

export const IDENTITY_REQUIREMENT_RANK: Record<IdentityRequirement, number> = {
  structural_only: 0,
  family_level: 1,
  exact_identity: 2,
};

export interface PreparedLocalClassifier {
  validation: RulepackValidationReport;
  identityContext: ClassifierIdentityContext;
  classifyDetailed(table: BlindTable): ClassificationDecision;
  classify(table: BlindTable): MapClassification | null;
}
