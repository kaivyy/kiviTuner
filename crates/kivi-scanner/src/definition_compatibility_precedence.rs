//! Strict `P0 -> P5b` compatibility precedence rules and provenance evidence recording.

use kivi_defs::patch::{SignatureEvaluation, SignatureMatchResult, SignatureRequirement};

use crate::confidence_provenance::{
    sha256_hex, ArtifactKind, ConfidenceDimension, DimensionConfidence, EvidenceOrigin,
    EvidencePayloadDescriptor, EvidencePolarity, EvidenceRecord, EvidenceStore, OriginArtifact,
    SignalRoot, SourceAuthorityTier, TechnicalReproducibility, VerificationStatus,
};
use crate::rom_identity::{IdentityStatus, IdentityVerification};

use super::safety_matrix::build_safety_action_matrix;
use super::schema::*;

fn has_primary_identity(identity: &IdentityVerification, sig: &SignatureMatchResult) -> bool {
    identity.status == IdentityStatus::Confirmed
        || (sig.requirement == SignatureRequirement::Required
            && sig.evaluation == SignatureEvaluation::Matched)
}

/// Deterministic priority engine evaluating `P0 -> P1 -> P2 -> P3 -> P4 -> P5a -> P5b`
/// strictly in order from an exact [`CompatibilityMetricsSnapshot`].
pub fn evaluate_compatibility_from_snapshot(
    mut snapshot: CompatibilityMetricsSnapshot,
    identity: IdentityVerification,
    signature: SignatureMatchResult,
    source_tier: SourceAuthorityTier,
    definition_kind: ArtifactKind,
    definition_label: &str,
    force_apply: bool,
) -> DefinitionCompatibilityReport {
    snapshot.recompute_fractions();
    let ax = &snapshot.axis_summary;
    let has_primary_id = has_primary_identity(&identity, &signature);

    let (grade, rule_id, reason): (DefinitionCompatibilityGrade, &'static str, String) = if snapshot
        .parse_failed
        || snapshot.encrypted_without_key
    {
        (
            DefinitionCompatibilityGrade::InsufficientEvidence,
            "P0.1",
            "Definition failed parsing or requires decryption password".to_string(),
        )
    } else if snapshot.n_flash_expected == 0 {
        (
            DefinitionCompatibilityGrade::InsufficientEvidence,
            "P0.2",
            "Zero expected flash declarations after excluding metadata/RAM records".to_string(),
        )
    } else if identity.status == IdentityStatus::Conflict {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.1",
            identity.conflict_detail.clone().unwrap_or_else(|| {
                "ECU or variant identity conflict between ROM and definition".to_string()
            }),
        )
    } else if signature.requirement == SignatureRequirement::Required
        && signature.evaluation == SignatureEvaluation::Failed
    {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.2",
            "Default Def Signature check failed against loaded ROM bytes".to_string(),
        )
    } else if snapshot.tables_in_rom == 0
        || rational_lt(snapshot.tables_in_rom, snapshot.n_flash_expected, 35, 100)
    {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.3",
            format!(
                "Projected in-ROM flash coverage {}/{} is 0 or below 0.35 minimum",
                snapshot.tables_in_rom, snapshot.n_flash_expected
            ),
        )
    } else if snapshot.size_mismatch
        && rational_lt(snapshot.tables_in_rom, snapshot.n_flash_expected, 50, 100)
    {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.4",
            "ROM size mismatch with < 0.50 expected flash tables inside ROM".to_string(),
        )
    } else if rational_gt(
        snapshot.n_unprojectable_or_oob + snapshot.n_blank_erased_in_rom,
        snapshot.n_flash_expected,
        65,
        100,
    ) {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.5",
            "Systemic out-of-bounds or blank-erased flash definitions (> 0.65)".to_string(),
        )
    } else if rational_ge(
        snapshot.n_code_overlap_in_rom,
        snapshot.tables_in_rom,
        50,
        100,
    ) {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.6",
            format!(
                "Systemic executable CODE/BootVectors overlap ({}/{})",
                snapshot.n_code_overlap_in_rom, snapshot.tables_in_rom
            ),
        )
    } else if rational_ge(
        snapshot.n_blank_erased_in_rom,
        snapshot.tables_in_rom,
        50,
        100,
    ) {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.7",
            "Systemic 0xFF/erased flash landings (>= 0.50)".to_string(),
        )
    } else if ax.state == AxisEvaluationState::CheckedInvalid && ax.axes_rom_checked >= 2 {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.8",
            format!(
                "Systemic ROM-backed axis failure ({}/{} valid)",
                ax.axes_rom_valid, ax.axes_rom_checked
            ),
        )
    } else if rational_ge(
        snapshot.n_bad_dtype_or_scaling,
        snapshot.n_flash_expected,
        50,
        100,
    ) {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.9",
            "Systemic invalid element widths or scaling expressions (>= 0.50)".to_string(),
        )
    } else if snapshot.n_multi_cell_in_rom >= 4
        && rational_lt(
            snapshot.n_smooth_multi_cell,
            snapshot.n_multi_cell_in_rom,
            40,
            100,
        )
    {
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.10",
            format!(
                "Conclusive content smoothness mismatch ({}/{})",
                snapshot.n_smooth_multi_cell, snapshot.n_multi_cell_in_rom
            ),
        )
    } else if snapshot.competing_flash_bases_tie_within_10pct {
        (
            DefinitionCompatibilityGrade::AmbiguousCompatibility,
            "P2.1",
            "Competing flash base offsets scored within 10% tie tolerance".to_string(),
        )
    } else if snapshot.competing_unresolved_variant_tokens {
        (
            DefinitionCompatibilityGrade::AmbiguousCompatibility,
            "P2.2",
            "Competing unresolved ECU variant identifiers detected".to_string(),
        )
    } else if !has_primary_id
        && snapshot.n_multi_cell_in_rom >= 4
        && rational_ge(
            snapshot.n_smooth_multi_cell,
            snapshot.n_multi_cell_in_rom,
            40,
            100,
        )
        && rational_lt(
            snapshot.n_smooth_multi_cell,
            snapshot.n_multi_cell_in_rom,
            65,
            100,
        )
    {
        (
            DefinitionCompatibilityGrade::AmbiguousCompatibility,
            "P2.3",
            "Unconfirmed ECU identity with borderline 0.40..0.65 smoothness".to_string(),
        )
    } else if !has_primary_id
        && ((signature.requirement == SignatureRequirement::OptionalAdvisory
            && signature.evaluation == SignatureEvaluation::Failed)
            || signature.requirement == SignatureRequirement::UnsupportedOrUnrecognized)
    {
        (
            DefinitionCompatibilityGrade::AmbiguousCompatibility,
            "P2.4",
            "Advisory or unrecognized signature without primary ROM identity confirmation"
                .to_string(),
        )
    } else if snapshot.size_mismatch {
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.1",
            "ROM image size differs from definition header with >= 50% maps in bounds".to_string(),
        )
    } else if snapshot.known_revision_delta {
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.2",
            "Matching base ECU family with shifted calibration software revision".to_string(),
        )
    } else if snapshot.n_multi_cell_in_rom >= 1
        && rational_lt(
            snapshot.n_smooth_multi_cell,
            snapshot.n_multi_cell_in_rom,
            65,
            100,
        )
    {
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.3",
            format!(
                "Partial content smoothness degradation ({}/{} < 0.65)",
                snapshot.n_smooth_multi_cell, snapshot.n_multi_cell_in_rom
            ),
        )
    } else if rational_lt(snapshot.tables_in_rom, snapshot.n_flash_expected, 90, 100) {
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.4",
            format!(
                "Incomplete flash projection {}/{} (< 0.90)",
                snapshot.tables_in_rom, snapshot.n_flash_expected
            ),
        )
    } else if snapshot.bad_maps >= 3
        || rational_ge(snapshot.bad_maps, snapshot.n_flash_expected, 10, 100)
    {
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.5",
            format!(
                "Non-isolated structural defects ({} bad maps / {} expected)",
                snapshot.bad_maps, snapshot.n_flash_expected
            ),
        )
    } else if rational_ge(
        snapshot.n_unprojectable_or_oob + snapshot.n_blank_erased_in_rom,
        snapshot.n_flash_expected,
        10,
        100,
    ) || rational_ge(
        snapshot.n_bad_dtype_or_scaling,
        snapshot.n_flash_expected,
        10,
        100,
    ) || rational_ge(
        snapshot.n_blank_erased_in_rom,
        snapshot.tables_in_rom,
        10,
        100,
    ) {
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.6",
            "Minority OOB, blank erasure, or dtype/scaling faults >= 0.10".to_string(),
        )
    } else if rational_ge(
        snapshot.n_code_overlap_in_rom,
        snapshot.tables_in_rom,
        5,
        100,
    ) {
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.7",
            format!(
                "Non-isolated CODE/BootVectors overlap ({}/{} >= 0.05)",
                snapshot.n_code_overlap_in_rom, snapshot.tables_in_rom
            ),
        )
    } else if (ax.state == AxisEvaluationState::CheckedPartiallyValid
        && rational_lt(ax.axes_rom_valid, ax.axes_rom_checked, 70, 100))
        || (ax.state == AxisEvaluationState::CheckedInvalid && ax.axes_rom_checked == 1)
    {
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.8",
            "Partial ROM-backed axis validity (< 0.70) or single checked ROM axis failure"
                .to_string(),
        )
    } else if ax.state == AxisEvaluationState::NotPresent && !has_primary_id {
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.9",
            "Axis declarations absent on axis-requiring maps without primary identity".to_string(),
        )
    } else if snapshot.tables_in_rom < 4 && !has_primary_id {
        (
            DefinitionCompatibilityGrade::InsufficientEvidence,
            "P4.1",
            format!(
                "Only {} projected tables (< 4) without primary ECU identity confirmation",
                snapshot.tables_in_rom
            ),
        )
    } else if snapshot.n_multi_cell_in_rom == 0 && !has_primary_id {
        (
            DefinitionCompatibilityGrade::InsufficientEvidence,
            "P4.2",
            "Scalar-only definition without primary ECU identity confirmation".to_string(),
        )
    } else {
        let axis_ok_for_p5a = ax.state == AxisEvaluationState::NotRequired
            || ax.state == AxisEvaluationState::CheckedAllValid
            || (ax.state == AxisEvaluationState::CheckedPartiallyValid
                && rational_ge(ax.axes_rom_valid, ax.axes_rom_checked, 70, 100));
        let sig_ok_for_p5a = signature.requirement == SignatureRequirement::Absent
            || (matches!(
                signature.requirement,
                SignatureRequirement::Required | SignatureRequirement::OptionalAdvisory
            ) && signature.evaluation == SignatureEvaluation::Matched);
        if snapshot.tables_in_rom >= 4
            && has_primary_id
            && (snapshot.n_multi_cell_in_rom >= 1 || ax.state == AxisEvaluationState::NotRequired)
            && axis_ok_for_p5a
            && sig_ok_for_p5a
        {
            (
                DefinitionCompatibilityGrade::ExactVerifiedMatch,
                "P5a",
                "All structural, ROM-backed axis, primary identity, and signature gates satisfied"
                    .to_string(),
            )
        } else {
            (
                    DefinitionCompatibilityGrade::StrongProbableMatch,
                    "P5b",
                    "Structurally clean match capped at StrongProbableMatch due to unconfirmed identity, virtual/missing axes, <4 tables, or advisory signature gap"
                        .to_string(),
                )
        }
    };

    let is_community_xdf =
        definition_kind == ArtifactKind::DefinitionXdf && source_tier == SourceAuthorityTier::TierC;
    let action_matrix = build_safety_action_matrix(
        grade,
        force_apply,
        is_community_xdf,
        snapshot.tables_in_rom >= 4,
    );

    let mut store = EvidenceStore::new();
    let def_id = format!("def:{}", sha256_hex(definition_label.as_bytes()));
    let target_key = format!("pair:{def_id}");
    store.register_artifact(OriginArtifact {
        artifact_id: def_id.clone(),
        artifact_kind: definition_kind,
        source_ref: definition_label.to_string(),
        source_dataset_id: None,
        source_sha256: None,
        normalized_content_sha256: None,
        content_hash_available: false,
        observed_timestamp: None,
        timestamp_is_cryptographic_proof: false,
    });

    let (polarity, ver_status, cap) = match grade {
        DefinitionCompatibilityGrade::ExactVerifiedMatch => (
            EvidencePolarity::Supports,
            VerificationStatus::CheckedValid,
            DimensionConfidence::Verified,
        ),
        DefinitionCompatibilityGrade::StrongProbableMatch => (
            EvidencePolarity::Supports,
            VerificationStatus::CheckedValid,
            DimensionConfidence::Probable,
        ),
        DefinitionCompatibilityGrade::PartialCompatibility
        | DefinitionCompatibilityGrade::AmbiguousCompatibility => (
            EvidencePolarity::Supports,
            VerificationStatus::Unverified,
            DimensionConfidence::WeakEvidence,
        ),
        DefinitionCompatibilityGrade::IncompatibleDefinition => (
            EvidencePolarity::Contradicts,
            VerificationStatus::CheckedFailed,
            DimensionConfidence::Contradicted,
        ),
        DefinitionCompatibilityGrade::InsufficientEvidence => (
            EvidencePolarity::Supports,
            VerificationStatus::NotEvaluated,
            DimensionConfidence::Unknown,
        ),
    };
    let compat_desc = EvidencePayloadDescriptor {
        dimension: ConfidenceDimension::DefinitionCompatibility,
        polarity,
        addr_range: None,
        rows_cols: None,
        layout_tag: Some(rule_id.to_string()),
        axis_tag: Some(format!("{:?}", ax.state)),
        dtype: None,
        endian: None,
        signed_tag: None,
        equation: None,
        unit: None,
        semantic_label: Some(format!("{grade:?}")),
        extra_detail: Some(reason.clone()),
    };
    store.insert_record(EvidenceRecord {
        evidence_id: format!("ev_compat_{def_id}"),
        evidence_type: "definition_compatibility".to_string(),
        producer_id: "definition_compatibility".to_string(),
        canonical_artifact_digest: def_id.clone(),
        canonical_target_key: target_key.clone(),
        normalized_payload_digest: compat_desc.digest(),
        dimension: ConfidenceDimension::DefinitionCompatibility,
        polarity,
        source_tier,
        reproducibility: TechnicalReproducibility::DeterministicStructural,
        origin: EvidenceOrigin::AutoInferred,
        origin_artifact_id: def_id,
        source_ref: definition_label.to_string(),
        ecu_rom_ref: None,
        definition_ref: Some(definition_label.to_string()),
        verification_method: format!("P0-P5 rule {rule_id}"),
        verification_status: ver_status,
        signal_roots: vec![SignalRoot::DefinitionHeaderMeta {
            artifact_id: definition_label.to_string(),
            field: rule_id.to_string(),
        }],
        relations: Vec::new(),
        derived_only: false,
        max_cap: cap,
        summary: format!("{grade:?} via {rule_id}: {reason}"),
        contradictions: Vec::new(),
        duplicate_aliases: Vec::new(),
        provenance_complete: true,
        benchmark_or_test_ref: None,
    });
    let confidence_profile = store.build_profile(&target_key);

    let mut diagnostics = Vec::new();
    if !ax.inspected_against_rom && ax.axis_required_maps > 0 {
        diagnostics.push(
            "No ROM-backed axes verified (virtual/linked/missing axes keep axis_valid_fraction as None)"
                .to_string(),
        );
    }
    if snapshot.n_excluded_non_flash > 0 {
        diagnostics.push(format!(
            "total_coverage_disclosure: {:.2}% ({}/{} raw items projected as expected flash items; {} non-flash RAM/register items excluded)",
            snapshot.total_coverage_disclosure * 100.0,
            snapshot.n_flash_expected,
            snapshot.n_raw_declared,
            snapshot.n_excluded_non_flash
        ));
    }
    if !signature.unsupported_reasons.is_empty() {
        diagnostics.extend(signature.unsupported_reasons.clone());
    }

    DefinitionCompatibilityReport {
        grade,
        winning_rule_id: rule_id.to_string(),
        winning_reason: reason,
        provisional_thresholds_note:
            "All numerical cutoffs (0.35, 0.40, 0.45, 0.50, 0.65, 0.70, 0.90, 0.05, 0.10, 4 tables, 3 bad maps) remain provisional uncalibrated design thresholds".to_string(),
        axis_summary: snapshot.axis_summary.clone(),
        metrics: snapshot,
        signature,
        identity,
        action_matrix,
        confidence_profile,
        diagnostics,
        item_assessments: Vec::new(),
    }
}
