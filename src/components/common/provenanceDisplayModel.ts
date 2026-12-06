/**
 * Pure presentation & formatting helpers for Phase 1D.3 confidence,
 * compatibility, MCU verification, and map confirmation views.
 */

import {
  ALL_CONFIDENCE_DIMENSIONS,
  type AnalysisExecutionMode,
  type AxisEvaluationSummary,
  type ConfidenceDimension,
  type ConfidenceProfile,
  type DefinitionCompatibilityGrade,
  type DimensionConfidence,
  type HypothesisStatus,
  type MapConfirmationOutcome,
  type MapConfirmationReport,
  type McuArchitectureAssessment,
  type SourceAuthorityTier,
} from '../../lib/confidenceProvenanceContract.ts';
import type { EcuFingerprintLike } from '../../lib/classifier/classifierSchema.ts';

export type ReconciledEcuIdentityState =
  | 'confirmed'
  | 'probable'
  | 'ambiguous'
  | 'unknown'
  | 'contradicted';

export interface EcuIdentityDisplayModel {
  state: ReconciledEcuIdentityState;
  badgeLabel: string;
  tone: ProvenanceTone;
  toneClasses: string;
  reconciledLabel: string;
  rawCandidateLabel: string | null;
  conflictReasons: string[];
}

export type ProvenanceTone = 'verified' | 'probable' | 'warn' | 'contradicted' | 'neutral';

export interface BadgeDisplayMeta {
  label: string;
  tone: ProvenanceTone;
  toneClasses: string;
}

const TONE_CLASSES: Record<ProvenanceTone, string> = {
  verified: 'border-kiviGreen/50 bg-kiviGreen/15 text-kiviGreen',
  probable: 'border-kiviAccent/50 bg-kiviAccent/15 text-kiviAccent',
  warn: 'border-kiviWarn/50 bg-kiviWarn/15 text-kiviWarn',
  contradicted: 'border-kiviRed/50 bg-kiviRed/15 text-kiviRed',
  neutral: 'border-kiviBorder bg-kiviSurface text-kiviSecondary',
};

export function toneClassesFor(tone: ProvenanceTone): string {
  return TONE_CLASSES[tone];
}

export function getDimensionConfidenceMeta(state: DimensionConfidence): BadgeDisplayMeta {
  switch (state) {
    case 'verified':
      return { label: 'Verified', tone: 'verified', toneClasses: TONE_CLASSES.verified };
    case 'probable':
      return { label: 'Probable', tone: 'probable', toneClasses: TONE_CLASSES.probable };
    case 'weak_evidence':
      return { label: 'Weak Evidence', tone: 'warn', toneClasses: TONE_CLASSES.warn };
    case 'unverified':
      return { label: 'Unverified', tone: 'warn', toneClasses: TONE_CLASSES.warn };
    case 'contradicted':
      return {
        label: 'Contradicted',
        tone: 'contradicted',
        toneClasses: TONE_CLASSES.contradicted,
      };
    case 'unknown':
    default:
      return { label: 'Unknown', tone: 'neutral', toneClasses: TONE_CLASSES.neutral };
  }
}

export function getCompatibilityGradeMeta(grade: DefinitionCompatibilityGrade): BadgeDisplayMeta {
  switch (grade) {
    case 'exact_verified_match':
      return { label: 'Exact Verified Match', tone: 'verified', toneClasses: TONE_CLASSES.verified };
    case 'strong_probable_match':
      return { label: 'Strong Probable Match', tone: 'probable', toneClasses: TONE_CLASSES.probable };
    case 'partial_compatibility':
      return { label: 'Partial Compatibility', tone: 'warn', toneClasses: TONE_CLASSES.warn };
    case 'ambiguous_compatibility':
      return { label: 'Ambiguous Compatibility', tone: 'warn', toneClasses: TONE_CLASSES.warn };
    case 'incompatible_definition':
      return {
        label: 'Incompatible Definition',
        tone: 'contradicted',
        toneClasses: TONE_CLASSES.contradicted,
      };
    case 'insufficient_evidence':
    default:
      return { label: 'Insufficient Evidence', tone: 'neutral', toneClasses: TONE_CLASSES.neutral };
  }
}

export function getMapConfirmationMeta(outcome: MapConfirmationOutcome): BadgeDisplayMeta {
  switch (outcome) {
    case 'confirmed_match':
      return { label: 'Confirmed Match', tone: 'verified', toneClasses: TONE_CLASSES.verified };
    case 'probable':
      return { label: 'Probable', tone: 'probable', toneClasses: TONE_CLASSES.probable };
    case 'ambiguous':
      return { label: 'Ambiguous', tone: 'warn', toneClasses: TONE_CLASSES.warn };
    case 'contradicted':
      return {
        label: 'Contradicted',
        tone: 'contradicted',
        toneClasses: TONE_CLASSES.contradicted,
      };
    case 'unknown':
    default:
      return { label: 'Unknown', tone: 'neutral', toneClasses: TONE_CLASSES.neutral };
  }
}

export function getHypothesisStatusMeta(status: HypothesisStatus): BadgeDisplayMeta {
  switch (status) {
    case 'corroborated':
      return { label: 'Corroborated', tone: 'verified', toneClasses: TONE_CLASSES.verified };
    case 'derived_only':
      return { label: 'Derived Only', tone: 'warn', toneClasses: TONE_CLASSES.warn };
    case 'unverified_raw':
      return { label: 'Unverified Raw', tone: 'warn', toneClasses: TONE_CLASSES.warn };
    case 'contradicted':
      return {
        label: 'Contradicted',
        tone: 'contradicted',
        toneClasses: TONE_CLASSES.contradicted,
      };
  }
}

export function formatDimensionLabel(dim: ConfidenceDimension): string {
  switch (dim) {
    case 'ecu_identity':
      return 'ECU Identity';
    case 'ecu_variant':
      return 'ECU Variant';
    case 'mcu_architecture':
      return 'MCU Architecture';
    case 'definition_compatibility':
      return 'Definition Compatibility';
    case 'rom_address':
      return 'ROM Address';
    case 'data_dimensions':
      return 'Data Dimensions';
    case 'data_layout':
      return 'Data Layout';
    case 'axis_identification':
      return 'Axis Identification';
    case 'data_type':
      return 'Data Type';
    case 'signedness_endianness':
      return 'Signedness & Endian';
    case 'conversion_scaling':
      return 'Conversion Scaling';
    case 'semantic_classification':
      return 'Semantic Role';
    default:
      return String(dim);
  }
}

export function formatSourceTierLabel(tier: SourceAuthorityTier): string {
  switch (tier) {
    case 'tier_a':
      return 'Tier A (OEM Verified)';
    case 'tier_b':
      return 'Tier B (Factory Format / ISA)';
    case 'tier_c':
      return 'Tier C (Community / Unverified)';
    default:
      return String(tier);
  }
}

export function formatAxisSummaryDisclosure(axis: AxisEvaluationSummary): string {
  if (axis.state === 'not_required') {
    return 'Not required (scalar definitions only)';
  }
  if (!axis.inspected_against_rom || axis.axes_rom_checked === 0 || axis.axis_valid_fraction == null) {
    if (axis.state === 'present_not_checked') {
      return `Present (${axis.axes_virtual_checked} fixed/virtual) - not inspected against ROM`;
    }
    if (axis.state === 'not_present') {
      return `Not present (${axis.axes_missing} missing axis declaration(s)) - not inspected against ROM`;
    }
    return 'Not inspected against ROM';
  }
  const pct = Math.round(axis.axis_valid_fraction * 100);
  return `${axis.axes_rom_valid}/${axis.axes_rom_checked} ROM-backed axes valid (${pct}%)`;
}

export interface ProvenanceSummarySnapshot {
  contradictedDimensions: ConfidenceDimension[];
  hasActiveContradiction: boolean;
  executionNotice: string | null;
}

export function buildProvenanceSummarySnapshot(
  profile: ConfidenceProfile | null | undefined,
  mcu: McuArchitectureAssessment | null | undefined,
  executionMode: AnalysisExecutionMode = 'desktop_ipc'
): ProvenanceSummarySnapshot {
  const contradictedDimensions = profile
    ? ALL_CONFIDENCE_DIMENSIONS.filter(
        (d) =>
          profile.dimensions[d]?.confidence === 'contradicted' ||
          (profile.dimensions[d]?.contradicting_evidence_ids.length ?? 0) > 0
      )
    : [];
  const hasRejectedHypothesis = Boolean(mcu?.actual_architecture.has_contradicted_hypothesis);
  return {
    contradictedDimensions,
    hasActiveContradiction: contradictedDimensions.length > 0 || hasRejectedHypothesis,
    executionNotice:
      executionMode === 'browser_local_fallback'
        ? 'Browser local fallback active: full Phase 1D.3 binary verification requires the desktop backend.'
        : null,
  };
}

export function lookupMapConfirmation(
  reports: readonly MapConfirmationReport[] | undefined | null,
  mapId: string | undefined | null
): MapConfirmationReport | null {
  if (!reports || !mapId) return null;
  return reports.find((r) => r.map_id === mapId) ?? null;
}

export function formatEcuIdentityDisplay(
  fp: EcuFingerprintLike | null | undefined,
  coherence?: { status?: string | null; conflict?: boolean | null } | null
): EcuIdentityDisplayModel {
  if (!fp) {
    return {
      state: 'unknown',
      badgeLabel: 'Unknown',
      tone: 'neutral',
      toneClasses: TONE_CLASSES.neutral,
      reconciledLabel: 'Unknown: No ECU identity loaded',
      rawCandidateLabel: null,
      conflictReasons: [],
    };
  }
  const mfr = fp.manufacturer?.trim() ?? '';
  const fam = fp.family?.trim() ?? '';
  const hasRawCandidate =
    Boolean(fam) &&
    fam.toLowerCase() !== 'unclassified binary' &&
    fam.toLowerCase() !== 'unknown';
  const rawCandidateLabel = hasRawCandidate
    ? `${mfr && mfr.toLowerCase() !== 'unknown' ? `${mfr} ` : ''}${fam}`
    : null;
  const conflictReasons = [...(fp.conflicts ?? [])];
  const isContradicted =
    fp.identity_status === 'conflict' ||
    conflictReasons.length > 0 ||
    Boolean(coherence?.conflict) ||
    coherence?.status === 'conflict';

  if (isContradicted) {
    if (conflictReasons.length === 0) {
      conflictReasons.push(
        rawCandidateLabel
          ? `Raw candidate '${rawCandidateLabel}' contradicted by ISA / ROM coherence evidence`
          : 'ECU identity contradicted by ROM evidence'
      );
    }
    return {
      state: 'contradicted',
      badgeLabel: 'Conflict (Contradicted)',
      tone: 'contradicted',
      toneClasses: TONE_CLASSES.contradicted,
      reconciledLabel: 'Conflict: Contradicted Raw Match Withheld',
      rawCandidateLabel,
      conflictReasons,
    };
  }

  if (fp.identity_status === 'unknown' || !hasRawCandidate) {
    return {
      state: 'unknown',
      badgeLabel: 'Unknown',
      tone: 'neutral',
      toneClasses: TONE_CLASSES.neutral,
      reconciledLabel: 'Unknown: Unclassified Binary',
      rawCandidateLabel: null,
      conflictReasons: [],
    };
  }

  const hasVariantEvidence =
    (fp.part_numbers?.length ?? 0) > 0 ||
    (fp.cal_ids?.length ?? 0) > 0 ||
    (fp.hw_numbers?.length ?? 0) > 0 ||
    (fp.sw_numbers?.length ?? 0) > 0;
  const multipleSecondary = (fp.secondary_part_numbers?.length ?? 0) > 1 && !hasVariantEvidence;

  if (multipleSecondary) {
    return {
      state: 'ambiguous',
      badgeLabel: 'Ambiguous',
      tone: 'warn',
      toneClasses: TONE_CLASSES.warn,
      reconciledLabel: `${rawCandidateLabel} (Ambiguous Candidates)`,
      rawCandidateLabel,
      conflictReasons: [],
    };
  }

  if (fp.identity_status === 'confirmed' && hasVariantEvidence) {
    return {
      state: 'confirmed',
      badgeLabel: 'Confirmed',
      tone: 'verified',
      toneClasses: TONE_CLASSES.verified,
      reconciledLabel: rawCandidateLabel ?? fam,
      rawCandidateLabel,
      conflictReasons: [],
    };
  }

  return {
    state: 'probable',
    badgeLabel: fp.identity_status === 'tentative' ? 'Probable (Tentative)' : 'Probable (Family Only)',
    tone: 'probable',
    toneClasses: TONE_CLASSES.probable,
    reconciledLabel: rawCandidateLabel ?? fam,
    rawCandidateLabel,
    conflictReasons: [],
  };
}
