//! Core Slice 3 compatibility schema types, snapshot metrics, and rational comparators.

use serde::{Deserialize, Serialize};

use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource};
use kivi_defs::patch::{SignatureEvaluation, SignatureMatchResult, SignatureRequirement};

use crate::confidence_provenance::{ArtifactKind, ConfidenceProfile, SourceAuthorityTier};
use crate::rom_identity::{IdentityStatus, IdentityVerification};
use crate::rom_memory_map::RomRegionKind;

/// Six explicit categorical compatibility grades emitted by Phase 1D.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefinitionCompatibilityGrade {
    ExactVerifiedMatch,
    StrongProbableMatch,
    PartialCompatibility,
    AmbiguousCompatibility,
    IncompatibleDefinition,
    InsufficientEvidence,
}

/// Six explicit axis evaluation states replacing the prior `axes_checked == 0 => 1.0` default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisEvaluationState {
    /// Zero maps in the projected flash population require axes (e.g., pure `1x1` scalars).
    NotRequired,
    /// At least one axis-requiring map has missing axes with zero ROM-backed axes checked.
    NotPresent,
    /// Virtual/fixed literal or unresolved linked axes were inspected, zero ROM-backed axes checked.
    PresentNotChecked,
    /// At least one ROM-backed axis was inspected, 100% passed, and zero axes are missing.
    CheckedAllValid,
    /// At least one ROM-backed axis was inspected with partial validity or missing companion axes.
    CheckedPartiallyValid,
    /// Inspected ROM-backed axes failed below tolerance (with small-sample `n == 1` vs `n >= 2` guard).
    CheckedInvalid,
}

/// Primary provenance class describing how axes in a definition were evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisOriginClass {
    NoneRequired,
    Missing,
    VirtualFixedLiteral,
    UnresolvedLinked,
    RomBackedInspected,
}

/// Explicit summary of axis evaluation across the projected flash map population.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxisEvaluationSummary {
    pub state: AxisEvaluationState,
    pub axis_required_maps: usize,
    pub axes_expected_total: usize,
    pub axes_rom_checked: usize,
    pub axes_rom_valid: usize,
    pub axes_virtual_checked: usize,
    pub axes_virtual_malformed: usize,
    pub axes_missing: usize,
    /// Strictly `None` when `axes_rom_checked == 0` (never `1.0` by default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_valid_fraction: Option<f32>,
    pub axis_provenance: AxisOriginClass,
    pub inspected_against_rom: bool,
}

/// Disjoint item bucket before compatibility ratios are computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityItemBucket {
    MetadataOnly,
    ExcludedNonFlash,
    FlashMap,
}

/// Format-neutral axis declaration input for compatibility and Slice 4 map verification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompatAxisInput {
    pub origin: AxisOriginClass,
    pub address: usize,
    pub length: usize,
    pub elem_bytes: usize,
    pub is_signed: bool,
    pub is_float: bool,
    pub little_endian: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    #[serde(default)]
    pub virtual_values: Vec<f64>,
    #[serde(default)]
    pub has_virtual_labels: bool,
    #[serde(default)]
    pub conversion_equation: String,
    #[serde(default)]
    pub conversion_unit: String,
}

impl CompatAxisInput {
    /// Converts a unified [`AxisDef`] into [`CompatAxisInput`] preserving provenance & virtual literals.
    pub fn from_axis_def(ax: &AxisDef, expected_len: usize) -> Option<Self> {
        let eff = ax.effective_provenance();
        let len = if ax.length > 0 {
            ax.length
        } else if !ax.values.is_empty() {
            ax.values.len()
        } else if !ax.labels.is_empty() {
            ax.labels.len()
        } else {
            expected_len
        };

        let origin = if eff == AxisProvenance::Missing && ax.address == 0 {
            AxisOriginClass::Missing
        } else if ax.address > 0
            && (matches!(ax.source, AxisSource::InternalPure) || eff == AxisProvenance::RomBacked)
        {
            AxisOriginClass::RomBackedInspected
        } else if !ax.values.is_empty() || !ax.labels.is_empty() || eff == AxisProvenance::Fixed {
            AxisOriginClass::VirtualFixedLiteral
        } else if matches!(
            ax.source,
            AxisSource::LinkedTable | AxisSource::LinkedFunction
        ) {
            AxisOriginClass::UnresolvedLinked
        } else {
            AxisOriginClass::Missing
        };

        let mut virtual_values = ax.values.clone();
        if virtual_values.is_empty() && !ax.labels.is_empty() {
            let mut parsed = Vec::with_capacity(ax.labels.len());
            for lbl in &ax.labels {
                if let Ok(v) = lbl.trim().parse::<f64>() {
                    if v.is_finite() {
                        parsed.push(v);
                    }
                }
            }
            if parsed.len() == ax.labels.len() {
                virtual_values = parsed;
            }
        }

        Some(Self {
            origin,
            address: ax.address,
            length: len,
            elem_bytes: ax.dtype.byte_size().max(1),
            is_signed: matches!(ax.dtype, DType::I8 | DType::I16 | DType::I32),
            is_float: matches!(ax.dtype, DType::F32),
            little_endian: ax.endian == Endian::Little,
            major_stride_bits: ax.major_stride_bits,
            minor_stride_bits: ax.minor_stride_bits,
            virtual_values,
            has_virtual_labels: !ax.labels.is_empty() || !ax.values.is_empty(),
            conversion_equation: ax.scaling.equation.clone(),
            conversion_unit: ax.scaling.unit.clone(),
        })
    }
}

/// Format-neutral item specification evaluated by the Phase 1D.3 compatibility engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompatItemInput {
    pub id: String,
    pub name: String,
    pub bucket: CompatibilityItemBucket,
    pub address: usize,
    pub unprojectable: bool,
    pub rows: usize,
    pub cols: usize,
    pub elem_bytes: usize,
    pub is_signed: bool,
    pub is_float: bool,
    pub little_endian: bool,
    pub column_major: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    #[serde(default)]
    pub scaling_equation: String,
    #[serde(default)]
    pub scaling_unit: String,
    #[serde(default)]
    pub explicit_scaling_invalid: bool,
    #[serde(default)]
    pub x_axis: Option<CompatAxisInput>,
    #[serde(default)]
    pub y_axis: Option<CompatAxisInput>,
}

/// Per-axis check outcome retained for Slice 4 map-level verification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemAxisOutcome {
    pub origin: AxisOriginClass,
    pub rom_checked: bool,
    pub rom_valid: bool,
    pub virtual_checked: bool,
    pub virtual_valid: bool,
    pub missing: bool,
    pub is_constant: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region_kind: Option<RomRegionKind>,
    pub reason: String,
}

/// Per-item structural & content evaluation record emitted inside [`DefinitionCompatibilityReport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompatItemAssessment {
    pub id: String,
    pub name: String,
    pub bucket: CompatibilityItemBucket,
    pub address: usize,
    pub byte_span_end: usize,
    pub rows: usize,
    pub cols: usize,
    pub in_rom: bool,
    pub is_multi_cell: bool,
    pub is_flat_constant: bool,
    pub is_smooth: bool,
    pub overlaps_code_or_vectors: bool,
    pub is_blank_erased: bool,
    pub failed_axis: bool,
    pub bad_dtype_or_scaling: bool,
    pub is_bad_map: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlapping_region: Option<RomRegionKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_outcome: Option<ItemAxisOutcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis_outcome: Option<ItemAxisOutcome>,
    pub reasons: Vec<String>,
}

/// Explicit counts & computed fractions across the eight Phase 1D.3 compatibility metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompatibilityMetricsSnapshot {
    pub parse_failed: bool,
    pub encrypted_without_key: bool,
    pub n_raw_declared: usize,
    pub n_metadata_only: usize,
    pub n_excluded_non_flash: usize,
    pub n_flash_expected: usize,
    pub tables_in_rom: usize,
    pub n_multi_cell_in_rom: usize,
    pub n_scalar_in_rom: usize,
    pub n_smooth_multi_cell: usize,
    pub n_unprojectable_or_oob: usize,
    pub n_code_overlap_in_rom: usize,
    pub n_blank_erased_in_rom: usize,
    pub n_bad_dtype_or_scaling: usize,
    pub bad_maps: usize,
    pub size_mismatch: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_rom_size: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rom_len: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rom_size_ratio: Option<f64>,
    pub known_revision_delta: bool,
    pub competing_flash_bases_tie_within_10pct: bool,
    pub competing_unresolved_variant_tokens: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash_in_rom_fraction: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oob_or_blank_fraction: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_overlap_fraction: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank_erasure_fraction: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bad_dtype_or_scaling_fraction: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smooth_fraction: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bad_fraction: Option<f64>,
    pub total_coverage_disclosure: f64,
    pub axis_summary: AxisEvaluationSummary,
    pub identity_status: IdentityStatus,
    pub sig_requirement: SignatureRequirement,
    pub sig_evaluation: SignatureEvaluation,
}

impl CompatibilityMetricsSnapshot {
    /// Recomputes derived percentage metrics cleanly from exact integer counts.
    pub fn recompute_fractions(&mut self) {
        self.flash_in_rom_fraction = ratio_opt(self.tables_in_rom, self.n_flash_expected);
        self.oob_or_blank_fraction = ratio_opt(
            self.n_unprojectable_or_oob + self.n_blank_erased_in_rom,
            self.n_flash_expected,
        );
        self.code_overlap_fraction = ratio_opt(self.n_code_overlap_in_rom, self.tables_in_rom);
        self.blank_erasure_fraction = ratio_opt(self.n_blank_erased_in_rom, self.tables_in_rom);
        self.bad_dtype_or_scaling_fraction =
            ratio_opt(self.n_bad_dtype_or_scaling, self.n_flash_expected);
        self.smooth_fraction = ratio_opt(self.n_smooth_multi_cell, self.n_multi_cell_in_rom);
        self.bad_fraction = ratio_opt(self.bad_maps, self.n_flash_expected);
        self.total_coverage_disclosure =
            self.n_flash_expected as f64 / (self.n_raw_declared.max(1) as f64);
        self.rom_size_ratio = match (self.rom_len, self.expected_rom_size) {
            (Some(actual), Some(exp)) if exp > 0 => Some(actual as f64 / exp as f64),
            _ => None,
        };
        if let Some(checked) =
            (self.axis_summary.axes_rom_checked > 0).then_some(self.axis_summary.axes_rom_checked)
        {
            self.axis_summary.axis_valid_fraction =
                Some(self.axis_summary.axes_rom_valid as f32 / checked as f32);
            self.axis_summary.inspected_against_rom = true;
        } else {
            self.axis_summary.axis_valid_fraction = None;
            self.axis_summary.inspected_against_rom = false;
        }
    }
}

/// Allowed editing behavior per [`DefinitionCompatibilityGrade`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditPolicy {
    AllowedValidCalibration,
    AllowedWithIdentityCaution,
    GuardedNonDefectiveOnly,
    BlockedByDefault,
    ReadOnlyDiagnosticOnly,
}

/// Hardware flash gate posture per [`DefinitionCompatibilityGrade`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlashPolicy {
    GatedByOemChecksumAndDiff,
    BlockedWithoutOemConfirm,
    BlockedWhileAmbiguous,
    PermanentlyHardBlocked,
}

/// Safety matrix implementing Deliverable §A4 across all six grades with strict `force_apply` isolation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafetyGateActionMatrix {
    pub grade: DefinitionCompatibilityGrade,
    pub force_apply_diagnostic_only: bool,
    pub smart_import_auto_apply: bool,
    pub direct_xdf_load_allowed: bool,
    pub inspect_maps_allowed: bool,
    pub edit_map_values_policy: EditPolicy,
    pub confirm_map_allowed: bool,
    /// Unconditionally `false` across ALL six grades even when `force_apply: true`.
    pub auto_tune_apply_allowed: bool,
    pub checksum_verify_allowed: bool,
    pub checksum_repair_allowed: bool,
    pub hardware_flash_policy: FlashPolicy,
    pub caution_banner: Option<String>,
}

/// Inputs required by [`evaluate_definition_compatibility`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatibilityEvaluationInput {
    pub definition_label: String,
    pub definition_kind: ArtifactKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition_sha256: Option<String>,
    pub source_tier: SourceAuthorityTier,
    pub parse_failed: bool,
    pub encrypted_without_key: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_rom_size: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_rom_size_raw: Option<String>,
    pub metadata_only_count: usize,
    pub excluded_non_flash_count: usize,
    pub known_revision_delta: bool,
    pub competing_flash_bases_tie_within_10pct: bool,
    pub competing_unresolved_variant_tokens: bool,
    pub force_apply: bool,
    pub identity: IdentityVerification,
    pub signature: SignatureMatchResult,
    pub items: Vec<CompatItemInput>,
}

/// Complete explainable compatibility report produced by Slice 3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefinitionCompatibilityReport {
    pub grade: DefinitionCompatibilityGrade,
    pub winning_rule_id: String,
    pub winning_reason: String,
    pub provisional_thresholds_note: String,
    pub metrics: CompatibilityMetricsSnapshot,
    pub axis_summary: AxisEvaluationSummary,
    pub signature: SignatureMatchResult,
    pub identity: IdentityVerification,
    pub action_matrix: SafetyGateActionMatrix,
    pub confidence_profile: ConfidenceProfile,
    #[serde(default)]
    pub diagnostics: Vec<String>,
    #[serde(default)]
    pub item_assessments: Vec<CompatItemAssessment>,
}

pub(super) fn ratio_opt(num: usize, den: usize) -> Option<f64> {
    if den == 0 {
        None
    } else {
        Some(num as f64 / den as f64)
    }
}

/// Exact integer rational comparisons (`num / den < p / q`) eliminating binary FP drift on
/// boundaries like `7/20 = 0.35`, `13/20 = 0.65`, `1/20 = 0.05`, and `2/20 = 0.10`.
pub(super) fn rational_lt(num: usize, den: usize, p: usize, q: usize) -> bool {
    den > 0 && (num as u128).saturating_mul(q as u128) < (p as u128).saturating_mul(den as u128)
}

pub(super) fn rational_gt(num: usize, den: usize, p: usize, q: usize) -> bool {
    den > 0 && (num as u128).saturating_mul(q as u128) > (p as u128).saturating_mul(den as u128)
}

pub(super) fn rational_ge(num: usize, den: usize, p: usize, q: usize) -> bool {
    den > 0 && (num as u128).saturating_mul(q as u128) >= (p as u128).saturating_mul(den as u128)
}
