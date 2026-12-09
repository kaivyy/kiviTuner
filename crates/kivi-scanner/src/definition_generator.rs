//! Autonomous Blind V3 definition generator.
//!
//! Converts Blind V3 discoveries, canonical identities, relationship graphs,
//! structural diagnostics, and manual review records into editable,
//! provenance-aware definition drafts (`KiviNativeDefinitionDocument`, schema v2)
//! without fabricating uncorroborated engineering units or OEM authority.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource, MapDef, MapKind, Scaling};

use crate::blind_automap::{BlindAxis, BlindTable};
use crate::blind_v3::{
    BlindAutoCoreReport, BlindCandidateReviewDecision, BlindCandidateReviewRecord,
    BlindV3TableEntry,
};
use crate::confidence_provenance::{sha256_hex, EvidenceRecord};
use crate::map_classifier::{is_accepted_classification, ClassificationStatus, MapClassification};
use crate::map_confirmation::MapConfirmationOutcome;
use crate::map_identity::{
    analyze_candidate_relationships, build_canonical_map_identity, build_normalized_map_label,
    canonical_workspace_map_id, normalize_category_name, CanonicalMapIdentity,
    DuplicateAnalysisSummary, MapRelationshipRecord, NormalizedMapLabel,
};

pub const KIVI_NATIVE_DEFINITION_FORMAT_ID: &str = "kivi_native_definition";
pub const KIVI_NATIVE_DEFINITION_SCHEMA_VERSION: u32 = 2;

/// Explicit eight-state maturity lifecycle for generated definition entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefinitionMaturityState {
    RawCandidate,
    UnverifiedDraft,
    StructurallyVerified,
    CrossRomCorroborated,
    LiveReadOnlyCorroborated,
    UserReviewedDraft,
    OemAuthenticated,
    RejectedOrConflicting,
}

impl DefinitionMaturityState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RawCandidate => "raw_candidate",
            Self::UnverifiedDraft => "unverified_draft",
            Self::StructurallyVerified => "structurally_verified",
            Self::CrossRomCorroborated => "cross_rom_corroborated",
            Self::LiveReadOnlyCorroborated => "live_read_only_corroborated",
            Self::UserReviewedDraft => "user_reviewed_draft",
            Self::OemAuthenticated => "oem_authenticated",
            Self::RejectedOrConflicting => "rejected_or_conflicting",
        }
    }

    pub fn is_unverified_or_draft(self) -> bool {
        !matches!(self, Self::OemAuthenticated)
    }
}

/// Epistemic basis attempting a state transition on a [`GeneratedMapDraft`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaturityTransitionBasis {
    HeuristicScan,
    StructuralVerification,
    CrossRomVerification,
    RecordedReadOnlyTelemetry,
    ManualUserReview,
    OemAuthoritativeReference,
    ConflictOrRejection,
}

/// Enforces anti-inflation lifecycle rules for [`DefinitionMaturityState`].
///
/// Only [`MaturityTransitionBasis::OemAuthoritativeReference`] may enter
/// [`DefinitionMaturityState::OemAuthenticated`]; manual user review,
/// structural verification, cross-ROM corroboration, and recorded telemetry
/// are strictly blocked from claiming OEM authentication.
pub fn validate_maturity_transition(
    from: DefinitionMaturityState,
    to: DefinitionMaturityState,
    basis: MaturityTransitionBasis,
) -> Result<DefinitionMaturityState, String> {
    if to == DefinitionMaturityState::OemAuthenticated
        && basis != MaturityTransitionBasis::OemAuthoritativeReference
    {
        return Err(format!(
            "Refused invalid promotion from '{}' to 'oem_authenticated' via {:?}",
            from.as_str(),
            basis
        ));
    }

    if basis == MaturityTransitionBasis::ConflictOrRejection {
        return if to == DefinitionMaturityState::RejectedOrConflicting {
            Ok(to)
        } else {
            Err("ConflictOrRejection basis may only transition to 'rejected_or_conflicting'".to_string())
        };
    }

    let allowed = match basis {
        MaturityTransitionBasis::HeuristicScan => {
            matches!(
                (from, to),
                (
                    DefinitionMaturityState::RawCandidate | DefinitionMaturityState::UnverifiedDraft,
                    DefinitionMaturityState::UnverifiedDraft | DefinitionMaturityState::RawCandidate
                )
            )
        }
        MaturityTransitionBasis::StructuralVerification => {
            matches!(
                (from, to),
                (
                    DefinitionMaturityState::RawCandidate
                        | DefinitionMaturityState::UnverifiedDraft
                        | DefinitionMaturityState::StructurallyVerified
                        | DefinitionMaturityState::UserReviewedDraft,
                    DefinitionMaturityState::StructurallyVerified
                )
            ) || (from == to
                && matches!(
                    from,
                    DefinitionMaturityState::CrossRomCorroborated
                        | DefinitionMaturityState::LiveReadOnlyCorroborated
                ))
        }
        MaturityTransitionBasis::CrossRomVerification => {
            matches!(
                (from, to),
                (
                    DefinitionMaturityState::UnverifiedDraft
                        | DefinitionMaturityState::StructurallyVerified
                        | DefinitionMaturityState::CrossRomCorroborated
                        | DefinitionMaturityState::UserReviewedDraft,
                    DefinitionMaturityState::CrossRomCorroborated
                )
            ) || (from == DefinitionMaturityState::LiveReadOnlyCorroborated
                && to == DefinitionMaturityState::LiveReadOnlyCorroborated)
        }
        MaturityTransitionBasis::RecordedReadOnlyTelemetry => matches!(
            (from, to),
            (
                DefinitionMaturityState::UnverifiedDraft
                    | DefinitionMaturityState::StructurallyVerified
                    | DefinitionMaturityState::CrossRomCorroborated
                    | DefinitionMaturityState::LiveReadOnlyCorroborated
                    | DefinitionMaturityState::UserReviewedDraft,
                DefinitionMaturityState::LiveReadOnlyCorroborated
            )
        ),
        MaturityTransitionBasis::ManualUserReview => {
            !matches!(to, DefinitionMaturityState::OemAuthenticated)
                && matches!(
                    to,
                    DefinitionMaturityState::UserReviewedDraft
                        | DefinitionMaturityState::UnverifiedDraft
                        | DefinitionMaturityState::RejectedOrConflicting
                )
        }
        MaturityTransitionBasis::OemAuthoritativeReference => {
            from != DefinitionMaturityState::RejectedOrConflicting
                && to == DefinitionMaturityState::OemAuthenticated
        }
        MaturityTransitionBasis::ConflictOrRejection => unreachable!(),
    };

    if allowed {
        Ok(to)
    } else {
        Err(format!(
            "Disallowed maturity transition '{}' -> '{}' under basis {:?}",
            from.as_str(),
            to.as_str(),
            basis
        ))
    }
}

/// Heuristic breakpoint pattern classification for inferred axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisPatternHint {
    MonotonicRpm,
    MonotonicLoad,
    MonotonicTemp,
    MonotonicPressure,
    MonotonicGeneric,
    NonMonotonic,
    Unknown,
}

/// Ranked candidate interpretation for an axis unit and conversion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxisInferenceCandidate {
    pub equation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub pattern: AxisPatternHint,
    pub confidence: f64,
    pub rationale: String,
}

/// Axis monotonicity, span, and uncertainty report for X/Y axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxisInferenceReport {
    pub axis_role: String,
    pub address: usize,
    pub points: usize,
    pub is_monotonic_increasing: bool,
    pub is_monotonic_decreasing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_raw: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_raw: Option<f64>,
    pub pattern_hint: AxisPatternHint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub equation: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<AxisInferenceCandidate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncertainty_flags: Vec<String>,
}

/// Ranked alternative raw-to-engineering scaling hypothesis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScalingAlternative {
    pub equation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub decimals: u8,
    pub source: String,
    pub rationale: String,
    pub corroborated: bool,
}

/// Raw-by-default scaling summary separating corroborated conversions from guesses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScalingInferenceReport {
    pub equation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub decimals: u8,
    pub is_corroborated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<ScalingAlternative>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncertainty_flags: Vec<String>,
}

/// Individual semantic role hypothesis candidate attached to a map draft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticHypothesis {
    pub role_name: String,
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<String>,
    pub rationale: String,
    pub is_conflict_or_ambiguous: bool,
}

/// Semantic hypothesis report enforcing explicit `"Unknown / Unclassified"` isolation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticHypothesisReport {
    pub role_name: String,
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specificity_tier: Option<String>,
    pub has_conflict: bool,
    pub is_ambiguous: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicting_reasons: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub competing_rule_ids: Vec<String>,
    pub rationale: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<SemanticHypothesis>,
}

/// Editable, provenance-carrying generated definition entry for one discovered map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeneratedMapDraft {
    pub canonical_identity: CanonicalMapIdentity,
    pub normalized_label: NormalizedMapLabel,
    pub maturity: DefinitionMaturityState,
    pub map_def: MapDef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_inference: Option<AxisInferenceReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis_inference: Option<AxisInferenceReport>,
    pub scaling_inference: ScalingInferenceReport,
    pub semantic_hypothesis: SemanticHypothesisReport,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_canonical_ids: Vec<String>,
    pub user_edited: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_notes: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_records: Vec<EvidenceRecord>,
}

/// Severity level for items in an [`ExportLossReport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportLossSeverity {
    Info,
    Warning,
    Unsupported,
}

/// One dropped or downgraded field documented during non-native definition export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportLossItem {
    pub severity: ExportLossSeverity,
    pub code: String,
    pub field_or_feature: String,
    pub message: String,
}

/// Transparent loss accounting emitted alongside `.a2l`, `.xdf`, `.ols`, or DAMOS export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportLossReport {
    pub target_format: String,
    pub exported_map_count: usize,
    pub dropped_or_downgraded_count: usize,
    pub is_lossless: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ExportLossItem>,
}

/// Schema v2 native lossless definition document generated from Blind V3 discoveries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KiviNativeDefinitionDocument {
    pub format_id: String,
    #[serde(rename = "schemaVersion", alias = "schema_version")]
    pub schema_version: u32,
    pub title: String,
    pub generator_version: String,
    pub rom_sha256: String,
    pub rom_size: usize,
    pub ecu_family: String,
    pub mcu_arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_address: Option<u32>,
    pub generated_at_epoch_ms: u64,
    pub maps: Vec<GeneratedMapDraft>,
    #[serde(default)]
    pub workspace_maps: Vec<MapDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relationships: Vec<MapRelationshipRecord>,
    #[serde(default)]
    pub duplicate_summary: DuplicateAnalysisSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_summary: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn dtype_from_blind_table(t: &BlindTable) -> DType {
    if t.is_float && t.cell_bits == 32 {
        DType::F32
    } else if t.cell_bits >= 32 {
        if t.is_signed { DType::I32 } else { DType::U32 }
    } else if t.cell_bits >= 16 {
        if t.is_signed { DType::I16 } else { DType::U16 }
    } else if t.is_signed {
        DType::I8
    } else {
        DType::U8
    }
}

fn infer_axis_pattern(values: &[f64]) -> (bool, bool, Option<f64>, Option<f64>, AxisPatternHint) {
    if values.is_empty() || values.iter().any(|v| !v.is_finite()) {
        return (false, false, None, None, AxisPatternHint::Unknown);
    }
    let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if values.len() < 2 {
        return (true, true, Some(lo), Some(hi), AxisPatternHint::Unknown);
    }
    let inc = values.windows(2).all(|w| w[1] > w[0]);
    let dec = values.windows(2).all(|w| w[1] < w[0]);
    if !inc && !dec {
        return (false, false, Some(lo), Some(hi), AxisPatternHint::NonMonotonic);
    }
    let pattern = if inc && lo >= 300.0 && (1500.0..=18000.0).contains(&hi) {
        AxisPatternHint::MonotonicRpm
    } else if inc && lo >= -50.0 && lo <= 0.0 && (70.0..=160.0).contains(&hi) {
        AxisPatternHint::MonotonicTemp
    } else if inc && lo >= 0.0 && (80.0..=150.0).contains(&hi) {
        AxisPatternHint::MonotonicLoad
    } else if inc && lo >= 10.0 && (180.0..=400.0).contains(&hi) {
        AxisPatternHint::MonotonicPressure
    } else {
        AxisPatternHint::MonotonicGeneric
    };
    (inc, dec, Some(lo), Some(hi), pattern)
}

/// Infers axis monotonicity and candidate interpretations without fabricating unverified units.
pub fn infer_axis_report(axis: &BlindAxis, axis_role: &str) -> AxisInferenceReport {
    let (inc, dec, min_raw, max_raw, pattern_hint) = infer_axis_pattern(&axis.values);
    let mut uncertainty_flags = Vec::new();
    if axis.address == 0 {
        uncertainty_flags.push("axis_address_zero_synthetic".to_string());
    }
    uncertainty_flags.push("axis_unit_uncorroborated".to_string());
    if !inc && !dec && axis.values.len() >= 2 {
        uncertainty_flags.push("axis_non_monotonic".to_string());
    }

    let mut alternatives = Vec::new();
    let heuristic_unit = axis.suggested_unit.trim();
    let heuristic_eq = axis.suggested_equation.trim();
    if !heuristic_unit.is_empty() || !heuristic_eq.is_empty() {
        alternatives.push(AxisInferenceCandidate {
            equation: if heuristic_eq.is_empty() {
                "X".to_string()
            } else {
                heuristic_eq.to_string()
            },
            unit: (!heuristic_unit.is_empty()).then(|| heuristic_unit.to_string()),
            pattern: pattern_hint,
            confidence: 0.35,
            rationale: "Raw heuristic axis suggestion; uncorroborated".to_string(),
        });
    }

    if alternatives.is_empty() && !matches!(pattern_hint, AxisPatternHint::Unknown | AxisPatternHint::NonMonotonic) {
        let hinted_unit = match pattern_hint {
            AxisPatternHint::MonotonicRpm => Some("rpm".to_string()),
            AxisPatternHint::MonotonicLoad => Some("%".to_string()),
            AxisPatternHint::MonotonicTemp => Some("degC".to_string()),
            AxisPatternHint::MonotonicPressure => Some("kPa".to_string()),
            AxisPatternHint::MonotonicGeneric
            | AxisPatternHint::NonMonotonic
            | AxisPatternHint::Unknown => None,
        };
        alternatives.push(AxisInferenceCandidate {
            equation: "X".to_string(),
            unit: hinted_unit,
            pattern: pattern_hint,
            confidence: 0.25,
            rationale: "Breakpoint span pattern hint only; uncorroborated".to_string(),
        });
    }

    AxisInferenceReport {
        axis_role: axis_role.to_string(),
        address: axis.address,
        points: axis.points,
        is_monotonic_increasing: inc,
        is_monotonic_decreasing: dec,
        min_raw,
        max_raw,
        pattern_hint,
        unit: None,
        equation: "X".to_string(),
        alternatives,
        uncertainty_flags,
    }
}

fn infer_scaling_report(
    table: &BlindTable,
    classification: Option<&MapClassification>,
) -> ScalingInferenceReport {
    let mut alternatives = Vec::new();
    let mut seen_keys = BTreeSet::new();
    let mut uncertainty_flags = vec![
        "scaling_raw_default_uncorroborated".to_string(),
        "unit_uncorroborated".to_string(),
    ];

    if let Some(cls) = classification.filter(|c| is_accepted_classification(c)) {
        let unit = cls.unit.trim();
        let eq = if cls.equation.trim().is_empty() {
            "X".to_string()
        } else {
            cls.equation.clone()
        };
        let key = format!("{eq}|{}", unit);
        if seen_keys.insert(key) {
            alternatives.push(ScalingAlternative {
                equation: eq,
                unit: (!unit.is_empty()).then(|| unit.to_string()),
                decimals: cls.decimals,
                source: format!("rulepack:{}", cls.rule_id),
                rationale: cls.rationale.clone(),
                corroborated: false,
            });
        }
    }

    let heur_eq = table.suggested_scaling.equation.trim();
    let heur_unit = table.suggested_scaling.unit.trim();
    if (!heur_eq.is_empty() && heur_eq != "X") || !heur_unit.is_empty() {
        let eq = if heur_eq.is_empty() { "X" } else { heur_eq };
        let key = format!("{eq}|{heur_unit}");
        if seen_keys.insert(key) {
            alternatives.push(ScalingAlternative {
                equation: eq.to_string(),
                unit: (!heur_unit.is_empty()).then(|| heur_unit.to_string()),
                decimals: table.suggested_scaling.decimals,
                source: "blind_range_heuristic".to_string(),
                rationale: table.suggested_scaling.rationale.clone(),
                corroborated: false,
            });
        }
    }

    if alternatives.is_empty() {
        uncertainty_flags.push("no_scaling_alternative_matched".to_string());
    }

    ScalingInferenceReport {
        equation: "X".to_string(),
        unit: None,
        decimals: table.suggested_scaling.decimals,
        is_corroborated: false,
        alternatives,
        uncertainty_flags,
    }
}

fn build_semantic_hypothesis(
    table: &BlindTable,
    label: &NormalizedMapLabel,
    classification: Option<&MapClassification>,
) -> SemanticHypothesisReport {
    let Some(cls) = classification else {
        return SemanticHypothesisReport {
            role_name: label.normalized_display_name.clone(),
            category: "Unknown / Unclassified".to_string(),
            rule_id: None,
            specificity_tier: None,
            has_conflict: false,
            is_ambiguous: false,
            conflicting_reasons: Vec::new(),
            competing_rule_ids: Vec::new(),
            rationale: format!("No rulepack match for detector '{}'", table.detector_source),
            alternatives: Vec::new(),
        };
    };

    let has_conflict = cls.status == ClassificationStatus::Conflict
        || (cls.status != ClassificationStatus::Ambiguous && !cls.conflicts.is_empty());
    let is_ambiguous =
        cls.status == ClassificationStatus::Ambiguous || (!has_conflict && cls.competing_rule_ids.len() > 1);
    let accepted = is_accepted_classification(cls);

    let category = if accepted && !has_conflict && !is_ambiguous {
        normalize_category_name(&cls.category)
    } else {
        "Unknown / Unclassified".to_string()
    };

    let role_name = if accepted {
        cls.role_name.clone()
    } else {
        label.normalized_display_name.clone()
    };

    let mut alternatives = Vec::new();
    for rule_id in &cls.competing_rule_ids {
        alternatives.push(SemanticHypothesis {
            role_name: role_name.clone(),
            category: category.clone(),
            rule_id: Some(rule_id.clone()),
            rationale: "Competing classification candidate".to_string(),
            is_conflict_or_ambiguous: true,
        });
    }

    SemanticHypothesisReport {
        role_name,
        category,
        rule_id: accepted.then(|| cls.rule_id.clone()),
        specificity_tier: Some(cls.specificity_tier.as_str().to_string()),
        has_conflict,
        is_ambiguous,
        conflicting_reasons: cls.conflicts.clone(),
        competing_rule_ids: cls.competing_rule_ids.clone(),
        rationale: cls.rationale.clone(),
        alternatives,
    }
}

fn find_matching_review<'a>(
    reviews: &'a [BlindCandidateReviewRecord],
    identity: &CanonicalMapIdentity,
    table: &BlindTable,
    rom_sha256: &str,
) -> Option<&'a BlindCandidateReviewRecord> {
    reviews.iter().find(|rec| {
        if identity
            .extended_review_key
            .as_deref()
            .is_some_and(|k| k == rec.key)
            || identity
                .review_identity_key
                .as_deref()
                .is_some_and(|k| k == rec.key)
        {
            return true;
        }
        rec.address == table.address
            && rec.rows == table.rows
            && rec.cols == table.cols
            && usize::from(rec.cell_bits) == usize::from(table.cell_bits.min(255))
            && rec.little_endian == table.little_endian
            && rec.is_signed == table.is_signed
            && rec.is_float == table.is_float
            && rec.key.ends_with(&rom_sha256.to_ascii_lowercase())
    })
}

fn blind_axis_to_raw_axis_def(axis: &BlindAxis, default_endian: Endian) -> AxisDef {
    let dtype = if axis.is_16bit { DType::U16 } else { DType::U8 };
    let endian = if axis.little_endian {
        Endian::Little
    } else {
        Endian::Big
    };
    let has_rom_addr = axis.address > 0 && axis.points > 0;
    AxisDef {
        address: axis.address,
        length: axis.points,
        dtype,
        endian: if axis.points > 0 { endian } else { default_endian },
        scaling: Scaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 2,
        },
        values: Vec::new(),
        source: if has_rom_addr {
            AxisSource::InternalPure
        } else {
            AxisSource::External
        },
        provenance: if has_rom_addr {
            AxisProvenance::RomBacked
        } else {
            AxisProvenance::Inferred
        },
        provenance_unverified: true,
        state_reason: Some(if has_rom_addr {
            "Unverified blind draft axis; scaling kept raw until corroborated".to_string()
        } else {
            "Axis breakpoints inferred without verified ROM storage address".to_string()
        }),
        ..Default::default()
    }
}

fn entry_to_draft_map_def(
    entry: &BlindV3TableEntry,
    identity: &CanonicalMapIdentity,
    label: &NormalizedMapLabel,
    semantic: &SemanticHypothesisReport,
) -> MapDef {
    let t = &entry.table;
    let endian = if t.little_endian {
        Endian::Little
    } else {
        Endian::Big
    };
    let dtype = dtype_from_blind_table(t);
    let id = canonical_workspace_map_id(
        t.address,
        t.rows,
        t.cols,
        t.cell_bits,
        t.is_signed,
        t.is_float,
        t.little_endian,
        identity.is_column_major,
        t.major_stride_bits,
        t.minor_stride_bits,
    );
    let is_generic_fallback = entry.classification.as_ref().is_some_and(|c| {
        is_accepted_classification(c) && c.specificity_tier == crate::map_classifier::SpecificityTier::GenericFallback
    });
    let folder = if semantic.category == "Unknown / Unclassified" {
        if semantic.has_conflict {
            "Auto-Detected / Unknown / Unclassified".to_string()
        } else if t.is_curve || t.rows <= 1 {
            "Auto-Detected / Unclassified / 1D Curves".to_string()
        } else {
            "Auto-Detected / Unclassified / 2D Tables".to_string()
        }
    } else if is_generic_fallback && !semantic.has_conflict && !semantic.is_ambiguous {
        format!("Auto-Detected / Suspected / {}", semantic.category)
    } else {
        format!("Auto-Detected / {}", semantic.category)
    };
    let mut description = format!(
        "Generated Blind V3 draft ({}; detector={}, canonical={})",
        t.suggested_scaling.rationale, t.detector_source, identity.canonical_key
    );
    if !semantic.conflicting_reasons.is_empty() {
        description.push_str(&format!(
            " | conflicts: {}",
            semantic.conflicting_reasons.join("; ")
        ));
    }

    MapDef {
        id: id.clone(),
        name: label.normalized_display_name.clone(),
        category: folder,
        address: t.address,
        rows: t.rows.max(1),
        cols: t.cols.max(1),
        dtype,
        endian,
        column_major: identity.is_column_major,
        major_stride_bits: t.major_stride_bits,
        minor_stride_bits: t.minor_stride_bits,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: t.suggested_scaling.decimals,
        },
        x_axis: t.x_axis.as_ref().map(|ax| blind_axis_to_raw_axis_def(ax, endian)),
        y_axis: t.y_axis.as_ref().map(|ax| blind_axis_to_raw_axis_def(ax, endian)),
        description,
        unique_id: Some(identity.canonical_key.clone()),
        kind: MapKind::Table,
        origin: Some("blind_draft".to_string()),
        ..Default::default()
    }
}

/// Synchronizes `workspace_maps` from `doc.maps` after any verification, telemetry, or edit pass.
pub fn sync_document_workspace_maps(doc: &mut KiviNativeDefinitionDocument) {
    for draft in &mut doc.maps {
        draft.map_def.scaling.equation = draft.scaling_inference.equation.clone();
        draft.map_def.scaling.unit = draft
            .scaling_inference
            .unit
            .clone()
            .unwrap_or_default();
        draft.map_def.scaling.decimals = draft.scaling_inference.decimals;
        if let Some(ref x_inf) = draft.x_axis_inference {
            if let Some(ref mut x_ax) = draft.map_def.x_axis {
                x_ax.scaling.equation = x_inf.equation.clone();
                x_ax.scaling.unit = x_inf.unit.clone().unwrap_or_default();
            }
        }
        if let Some(ref y_inf) = draft.y_axis_inference {
            if let Some(ref mut y_ax) = draft.map_def.y_axis {
                y_ax.scaling.equation = y_inf.equation.clone();
                y_ax.scaling.unit = y_inf.unit.clone().unwrap_or_default();
            }
        }
        if draft.map_def.origin.is_none() {
            draft.map_def.origin = Some("blind_draft".to_string());
        }
        let next_key = crate::workspace_reconcile::compute_workspace_canonical_key(
            &draft.map_def,
            None,
            0,
        );
        if draft.map_def.canonical_key.as_deref() != Some(next_key.as_str()) {
            draft.map_def.canonical_key = Some(next_key.clone());
            if let Some(ref mut stamp) = draft.map_def.verification_stamp {
                stamp.stale = true;
                stamp.status = "stale".to_string();
            }
        }
    }
    doc.workspace_maps = doc.maps.iter().map(|d| d.map_def.clone()).collect();
}

/// Generates a schema v2 [`KiviNativeDefinitionDocument`] from a [`BlindAutoCoreReport`].
///
/// Preserves all candidates without silent deletion, links relationship graphs,
/// retains `"Unknown / Unclassified"` semantic isolation, keeps uncorroborated
/// engineering units empty (`None`), and applies [`BlindCandidateReviewRecord`]
/// without bypassing structural contradictions or promoting to `OemAuthenticated`.
pub fn generate_definition_draft_from_blind_v3(
    report: &BlindAutoCoreReport,
    rom: &[u8],
    reviews: &[BlindCandidateReviewRecord],
    title: Option<&str>,
) -> KiviNativeDefinitionDocument {
    let rom_sha256 = sha256_hex(rom);
    let base_address = (report.priors.inferred_flash_base != 0)
        .then_some(report.priors.inferred_flash_base);
    let ecu_family = if report.priors.fingerprint.family.trim().is_empty() {
        "Unknown ECU".to_string()
    } else {
        report.priors.fingerprint.family.clone()
    };
    let mcu_arch = report.priors.arch.as_label().to_string();

    let resolved_identities: Vec<CanonicalMapIdentity> = report
        .tables
        .iter()
        .map(|entry| {
            entry.canonical_identity.clone().unwrap_or_else(|| {
                let col_major = entry
                    .structure_diagnostics
                    .as_ref()
                    .is_some_and(|d| d.is_column_major);
                build_canonical_map_identity(
                    rom,
                    Some(&rom_sha256),
                    Some(&report.priors.fingerprint),
                    base_address,
                    None,
                    &entry.table,
                    col_major,
                    entry.classification.as_ref(),
                )
            })
        })
        .collect();

    let resolved_labels: Vec<NormalizedMapLabel> = report
        .tables
        .iter()
        .zip(resolved_identities.iter())
        .map(|(entry, ident)| {
            entry.normalized_label.clone().unwrap_or_else(|| {
                build_normalized_map_label(
                    ident,
                    &entry.table,
                    entry.classification.as_ref(),
                    None,
                )
            })
        })
        .collect();

    let (relationships, duplicate_summary) = if !report.relationships.is_empty() {
        (
            report.relationships.clone(),
            report.duplicate_summary.clone().unwrap_or_default(),
        )
    } else {
        analyze_candidate_relationships(&resolved_identities, &resolved_labels)
    };

    let mut related_by_key: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for rel in &relationships {
        related_by_key
            .entry(rel.left_key.clone())
            .or_default()
            .insert(rel.right_key.clone());
        related_by_key
            .entry(rel.right_key.clone())
            .or_default()
            .insert(rel.left_key.clone());
    }

    let mut warnings = Vec::new();
    if report.tables.is_empty() {
        warnings.push("No Blind V3 candidate tables available to generate definition draft.".to_string());
    }
    if duplicate_summary.exact_duplicate_count > 0
        || duplicate_summary.overlapping_count > 0
        || duplicate_summary.possible_alias_count > 0
    {
        warnings.push(format!(
            "Preserved all candidates across {} duplicate, {} overlap, and {} alias relationship(s) for review.",
            duplicate_summary.exact_duplicate_count,
            duplicate_summary.overlapping_count,
            duplicate_summary.possible_alias_count
        ));
    }

    let mut maps = Vec::with_capacity(report.tables.len());
    for ((entry, ident), label) in report
        .tables
        .iter()
        .zip(resolved_identities.into_iter())
        .zip(resolved_labels.into_iter())
    {
        let semantic_hypothesis =
            build_semantic_hypothesis(&entry.table, &label, entry.classification.as_ref());
        let scaling_inference =
            infer_scaling_report(&entry.table, entry.classification.as_ref());
        let x_axis_inference = entry
            .table
            .x_axis
            .as_ref()
            .map(|ax| infer_axis_report(ax, "x"));
        let y_axis_inference = entry
            .table
            .y_axis
            .as_ref()
            .map(|ax| infer_axis_report(ax, "y"));

        let structural_contradiction = entry.confirmation.as_ref().is_some_and(|conf| {
            !conf.layer2_structural_gate_ok
                || conf.outcome == MapConfirmationOutcome::Contradicted
        });

        let matched_review = find_matching_review(reviews, &ident, &entry.table, &rom_sha256);
        let mut user_edited = false;
        let mut user_notes = None;
        let maturity = if structural_contradiction || semantic_hypothesis.has_conflict {
            if let Some(rev) = matched_review {
                user_notes = rev.note.clone();
            }
            DefinitionMaturityState::RejectedOrConflicting
        } else if let Some(rev) = matched_review {
            user_notes = rev.note.clone();
            match rev.decision {
                BlindCandidateReviewDecision::Confirmed => {
                    user_edited = true;
                    validate_maturity_transition(
                        DefinitionMaturityState::UnverifiedDraft,
                        DefinitionMaturityState::UserReviewedDraft,
                        MaturityTransitionBasis::ManualUserReview,
                    )
                    .unwrap_or(DefinitionMaturityState::UserReviewedDraft)
                }
                BlindCandidateReviewDecision::Rejected => {
                    DefinitionMaturityState::RejectedOrConflicting
                }
            }
        } else {
            DefinitionMaturityState::UnverifiedDraft
        };

        let map_def = entry_to_draft_map_def(entry, &ident, &label, &semantic_hypothesis);
        let evidence_records = entry
            .confirmation
            .as_ref()
            .map(|c| c.evidence_records.clone())
            .unwrap_or_default();
        let related_canonical_ids = related_by_key
            .get(&ident.canonical_key)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();

        maps.push(GeneratedMapDraft {
            canonical_identity: ident,
            normalized_label: label,
            maturity,
            map_def,
            x_axis_inference,
            y_axis_inference,
            scaling_inference,
            semantic_hypothesis,
            related_canonical_ids,
            user_edited,
            user_notes,
            evidence_records,
        });
    }

    let resolved_title = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("kiviTuner Draft Definition ({ecu_family})"));

    let mut doc = KiviNativeDefinitionDocument {
        format_id: KIVI_NATIVE_DEFINITION_FORMAT_ID.to_string(),
        schema_version: KIVI_NATIVE_DEFINITION_SCHEMA_VERSION,
        title: resolved_title,
        generator_version: env!("CARGO_PKG_VERSION").to_string(),
        rom_sha256,
        rom_size: rom.len(),
        ecu_family,
        mcu_arch,
        base_address,
        generated_at_epoch_ms: now_epoch_ms(),
        maps,
        workspace_maps: Vec::new(),
        relationships,
        duplicate_summary,
        verification_summary: None,
        warnings,
    };
    sync_document_workspace_maps(&mut doc);
    doc
}
