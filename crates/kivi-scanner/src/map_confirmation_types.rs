//! Confirmation outcomes, five-tier ROM XREF DTOs, and definition/blind contexts.

use kivi_core::types::{DType, Endian};
use kivi_defs::model::MapDef;
use serde::{Deserialize, Serialize};

use crate::code_xref::CodeXrefReport;
use crate::confidence_provenance::{
    ArtifactKind, ConfidenceDimension, ConfidenceProfile, EvidenceRecord, SignalRoot,
    SourceAuthorityTier,
};
use crate::definition_compatibility::{
    CompatAxisInput, CompatItemAssessment, CompatItemInput, DefinitionCompatibilityReport,
};
use crate::map_classifier::{ClassifierIdentityContext, MapClassifierDb};
use crate::mcu_verification::McuArchitectureAssessment;
use crate::rom_memory_map::RomMemoryMap;

/// Categorical per-map confirmation outcome emitted across Layer 1–4 verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapConfirmationOutcome {
    ConfirmedMatch,
    Probable,
    Ambiguous,
    Unknown,
    Contradicted,
}

impl MapConfirmationOutcome {
    /// Returns the canonical snake_case wire identifier matching serialized JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ConfirmedMatch => "confirmed_match",
            Self::Probable => "probable",
            Self::Ambiguous => "ambiguous",
            Self::Unknown => "unknown",
            Self::Contradicted => "contradicted",
        }
    }
}

/// Five-tier ROM cross-reference evidence taxonomy from Deliverable 5 §5.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RomXrefEvidenceClass {
    RawPointerHit,
    ValidatedStructuralXref,
    MultiRefDataflowXref,
    DerivedFromDefinitionAddress,
    DerivedFromPriorInference,
}

impl RomXrefEvidenceClass {
    /// Returns the canonical snake_case identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RawPointerHit => "raw_pointer_hit",
            Self::ValidatedStructuralXref => "validated_structural_xref",
            Self::MultiRefDataflowXref => "multi_ref_dataflow_xref",
            Self::DerivedFromDefinitionAddress => "derived_from_definition_address",
            Self::DerivedFromPriorInference => "derived_from_prior_inference",
        }
    }

    /// True only when this XREF class satisfies direct `RomAddress` independence eligibility.
    pub fn enters_independent_rom_address_count(self) -> bool {
        matches!(
            self,
            Self::ValidatedStructuralXref | Self::MultiRefDataflowXref
        )
    }
}

/// Detailed 6-gate assessment of ROM-only cross-reference evidence near a map offset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RomXrefCandidateReport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xref_class: Option<RomXrefEvidenceClass>,
    /// Six Deliverable 5 §5.4 independence criteria:
    /// `[0]` pre-definition ROM-only boundary match,
    /// `[1]` ROM-only virtual base translation (never borrowed from definition),
    /// `[2]` false-positive alignment & non-protected region check,
    /// `[3]` non-circular cross-dimension separation,
    /// `[4]` zero shared upstream assumption with definition under check,
    /// `[5]` disjoint `SignalRoot` & acyclic ancestry.
    pub gates_passed: [bool; 6],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_target_offset: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_pointer_stride: Option<usize>,
    pub aligned: bool,
    pub overlaps_protected_region: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_upstream_assumption: Option<String>,
    pub rationale: String,
}

/// Optional peer definition source claiming the same map for multi-source graph accounting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRomAddressSource {
    pub artifact_id: String,
    pub artifact_kind: ArtifactKind,
    pub source_ref: String,
    #[serde(default)]
    pub source_sha256: Option<String>,
    #[serde(default)]
    pub normalized_content_sha256: Option<String>,
    pub source_tier: SourceAuthorityTier,
    pub signal_root: SignalRoot,
    /// When `Some(...)`, attaches `PotentialSharedUpstream` to primary definition record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_upstream_assumption: Option<String>,
    /// Explicit proof of independent reverse engineering; keeps peer independent when assumption is absent.
    #[serde(default)]
    pub proven_independent_from_primary: bool,
    #[serde(default)]
    pub assumes_cpu_endian_base: Option<String>,
}

/// Supplemental context governing how `code_xref` was computed relative to a map/definition.
#[derive(Debug, Clone, Default)]
pub struct XrefEvaluationContext<'a> {
    pub xref_report: Option<&'a CodeXrefReport>,
    pub rom_memory_map: Option<&'a RomMemoryMap>,
    /// Independently discovered ROM candidate start offsets (pre-definition) paired with byte span.
    pub independent_candidate_spans: &'a [(usize, usize)],
    pub used_definition_base: bool,
    pub anchored_on_definition_window: bool,
    pub snapped_from_prior_inference: bool,
    pub distinct_code_caller_count: usize,
    pub simultaneous_axis_xref: bool,
    pub shared_upstream_assumption: Option<&'a str>,
}

/// Complete explainable per-map confirmation record produced by Layer 1–4 evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapConfirmationReport {
    pub map_id: String,
    pub map_name: String,
    pub canonical_map_key: String,
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub outcome: MapConfirmationOutcome,
    pub decision_rule_id: String,
    pub rationale: String,
    pub source_tier: SourceAuthorityTier,
    pub layer1_workspace_gate_ok: bool,
    pub layer2_structural_gate_ok: bool,
    pub layer3_semantic_gate_ok: bool,
    pub direct_rom_address_sources: usize,
    #[serde(default)]
    pub conflicting_dimensions: Vec<ConfidenceDimension>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xref_evidence: Option<RomXrefCandidateReport>,
    pub confidence_profile: ConfidenceProfile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_records: Vec<EvidenceRecord>,
}

/// Compact summary counts across a workspace of maps without duplicating heavy records.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MapConfirmationCounts {
    pub total_maps: usize,
    pub confirmed_count: usize,
    pub probable_count: usize,
    pub ambiguous_count: usize,
    pub unknown_count: usize,
    pub contradicted_count: usize,
}

/// Full per-workspace map confirmation summary across projected flash maps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceMapConfirmationSummary {
    pub counts: MapConfirmationCounts,
    pub reports: Vec<MapConfirmationReport>,
}

/// Definition-side map metadata paired with its Slice 3 structural assessment.
#[derive(Debug, Clone)]
pub struct DefinitionMapItemSpec {
    pub assessment: CompatItemAssessment,
    pub elem_bytes: usize,
    pub is_signed: bool,
    pub is_float: bool,
    pub little_endian: bool,
    pub column_major: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    pub scaling_equation: String,
    pub scaling_unit: String,
    pub decimals: u8,
    pub x_axis_meta: Option<CompatAxisInput>,
    pub y_axis_meta: Option<CompatAxisInput>,
    /// Optional explicit OEM family required by this specific map rule/symbol.
    pub expected_family_hint: Option<String>,
    /// Optional variant disambiguator token (e.g., `DamosMapVariant` rev A vs rev B).
    pub variant_discriminator: Option<String>,
    pub semantic_conflict: bool,
    pub competing_interpretation_ambiguous: bool,
    pub endian_conflict: bool,
}

impl DefinitionMapItemSpec {
    /// Builds a full [`DefinitionMapItemSpec`] from a paired [`CompatItemInput`] and [`CompatItemAssessment`].
    pub fn from_input_and_assessment(
        input: &CompatItemInput,
        assessment: CompatItemAssessment,
    ) -> Self {
        Self {
            assessment,
            elem_bytes: input.elem_bytes,
            is_signed: input.is_signed,
            is_float: input.is_float,
            little_endian: input.little_endian,
            column_major: input.column_major,
            major_stride_bits: input.major_stride_bits,
            minor_stride_bits: input.minor_stride_bits,
            scaling_equation: input.scaling_equation.clone(),
            scaling_unit: input.scaling_unit.clone(),
            decimals: 2,
            x_axis_meta: input.x_axis.clone(),
            y_axis_meta: input.y_axis.clone(),
            expected_family_hint: None,
            variant_discriminator: None,
            semantic_conflict: false,
            competing_interpretation_ambiguous: false,
            endian_conflict: false,
        }
    }

    /// Reconstructs metadata from a workspace [`CompatItemAssessment`] and optional [`MapDef`].
    pub fn from_assessment_and_map(
        assessment: CompatItemAssessment,
        map_opt: Option<&MapDef>,
    ) -> Self {
        if let Some(m) = map_opt {
            let elem_bytes = m.dtype.byte_size().max(1);
            let is_signed = matches!(m.dtype, DType::I8 | DType::I16 | DType::I32);
            let is_float = m.dtype == DType::F32;
            let x_axis_meta = m
                .x_axis
                .as_ref()
                .and_then(|ax| CompatAxisInput::from_axis_def(ax, assessment.cols));
            let y_axis_meta = m
                .y_axis
                .as_ref()
                .and_then(|ax| CompatAxisInput::from_axis_def(ax, assessment.rows));
            Self {
                assessment,
                elem_bytes,
                is_signed,
                is_float,
                little_endian: m.endian == Endian::Little,
                column_major: m.column_major,
                major_stride_bits: m.major_stride_bits,
                minor_stride_bits: m.minor_stride_bits,
                scaling_equation: m.scaling.equation.clone(),
                scaling_unit: m.scaling.unit.clone(),
                decimals: m.scaling.decimals,
                x_axis_meta,
                y_axis_meta,
                expected_family_hint: None,
                variant_discriminator: None,
                semantic_conflict: false,
                competing_interpretation_ambiguous: false,
                endian_conflict: false,
            }
        } else {
            let cells = assessment.rows.saturating_mul(assessment.cols).max(1);
            let span = assessment.byte_span_end.saturating_sub(assessment.address);
            let eb = if span > 0 && span.is_multiple_of(cells) {
                (span / cells).clamp(1, 4)
            } else {
                2
            };
            Self {
                assessment,
                elem_bytes: eb,
                is_signed: false,
                is_float: false,
                little_endian: true,
                column_major: false,
                major_stride_bits: 0,
                minor_stride_bits: 0,
                scaling_equation: String::new(),
                scaling_unit: String::new(),
                decimals: 2,
                x_axis_meta: None,
                y_axis_meta: None,
                expected_family_hint: None,
                variant_discriminator: None,
                semantic_conflict: false,
                competing_interpretation_ambiguous: false,
                endian_conflict: false,
            }
        }
    }
}

/// Workspace context shared across all definition items being confirmed.
#[derive(Clone)]
pub struct DefinitionConfirmationContext<'a> {
    pub compat_report: &'a DefinitionCompatibilityReport,
    pub definition_kind: ArtifactKind,
    pub definition_label: &'a str,
    pub definition_sha256: &'a str,
    pub rom_sha256: &'a str,
    pub rom_len: usize,
    pub source_tier: SourceAuthorityTier,
    pub mcu_assessment: Option<&'a McuArchitectureAssessment>,
    pub xref_ctx: XrefEvaluationContext<'a>,
    pub peers: &'a [PeerRomAddressSource],
    pub competing_unresolved_variant_tokens: bool,
    /// When `false`, skips serializing bulky per-map raw `evidence_records` vectors on large defs.
    pub include_evidence_records: bool,
}

/// Workspace & scan context for blind discovery per-table confirmation.
#[derive(Clone)]
pub struct BlindTableConfirmationContext<'a> {
    pub rom_len: usize,
    pub rom_sha256: &'a str,
    pub identity_context: &'a ClassifierIdentityContext,
    pub mcu_assessment: &'a McuArchitectureAssessment,
    pub rom_memory_map: &'a RomMemoryMap,
    pub xref_report: Option<&'a CodeXrefReport>,
    pub classifier_db: Option<&'a MapClassifierDb>,
    /// Independent structural table `(start, byte_span)` spans extracted before rule classification.
    pub independent_candidate_spans: &'a [(usize, usize)],
    pub external_corroborators: &'a [PeerRomAddressSource],
    pub include_evidence_records: bool,
}
