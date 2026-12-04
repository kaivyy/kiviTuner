//! Six-grade safety posture matrix enforcing unconditional Auto-Tune Apply blocking.

use super::schema::*;

/// Builds the full six-grade safety action matrix (`auto_tune_apply_allowed` is ALWAYS false).
pub fn build_safety_action_matrix(
    grade: DefinitionCompatibilityGrade,
    force_apply: bool,
    is_community_xdf: bool,
    has_sufficient_tables: bool,
) -> SafetyGateActionMatrix {
    match grade {
        DefinitionCompatibilityGrade::ExactVerifiedMatch => SafetyGateActionMatrix {
            grade,
            force_apply_diagnostic_only: false,
            smart_import_auto_apply: true,
            direct_xdf_load_allowed: true,
            inspect_maps_allowed: true,
            edit_map_values_policy: EditPolicy::AllowedValidCalibration,
            confirm_map_allowed: !is_community_xdf,
            auto_tune_apply_allowed: false,
            checksum_verify_allowed: true,
            checksum_repair_allowed: true,
            hardware_flash_policy: FlashPolicy::GatedByOemChecksumAndDiff,
            caution_banner: is_community_xdf.then(|| {
                "Community XDF paired cleanly, but semantic map confirmation stays capped at Probable without Tier A/B corroboration"
                    .to_string()
            }),
        },
        DefinitionCompatibilityGrade::StrongProbableMatch => SafetyGateActionMatrix {
            grade,
            force_apply_diagnostic_only: force_apply,
            smart_import_auto_apply: true,
            direct_xdf_load_allowed: true,
            inspect_maps_allowed: true,
            edit_map_values_policy: EditPolicy::AllowedWithIdentityCaution,
            confirm_map_allowed: false,
            auto_tune_apply_allowed: false,
            checksum_verify_allowed: true,
            checksum_repair_allowed: true,
            hardware_flash_policy: FlashPolicy::BlockedWithoutOemConfirm,
            caution_banner: Some(
                "Strong structural/content match, but ECU identity or ROM-backed axis/advisory proof is incomplete (ConfirmedMatch blocked)"
                    .to_string(),
            ),
        },
        DefinitionCompatibilityGrade::PartialCompatibility => SafetyGateActionMatrix {
            grade,
            force_apply_diagnostic_only: force_apply,
            smart_import_auto_apply: false,
            direct_xdf_load_allowed: force_apply,
            inspect_maps_allowed: true,
            edit_map_values_policy: EditPolicy::GuardedNonDefectiveOnly,
            confirm_map_allowed: false,
            auto_tune_apply_allowed: false,
            checksum_verify_allowed: true,
            checksum_repair_allowed: force_apply,
            hardware_flash_policy: FlashPolicy::BlockedWithoutOemConfirm,
            caution_banner: Some(
                "Partial compatibility: defective or revision-shifted maps must stay quarantined before editing"
                    .to_string(),
            ),
        },
        DefinitionCompatibilityGrade::AmbiguousCompatibility => SafetyGateActionMatrix {
            grade,
            force_apply_diagnostic_only: force_apply,
            smart_import_auto_apply: false,
            direct_xdf_load_allowed: force_apply,
            inspect_maps_allowed: true,
            edit_map_values_policy: EditPolicy::BlockedByDefault,
            confirm_map_allowed: false,
            auto_tune_apply_allowed: false,
            checksum_verify_allowed: true,
            checksum_repair_allowed: false,
            hardware_flash_policy: FlashPolicy::BlockedWhileAmbiguous,
            caution_banner: Some(
                "Ambiguous definition compatibility: competing flash bases or variants unresolved"
                    .to_string(),
            ),
        },
        DefinitionCompatibilityGrade::IncompatibleDefinition => SafetyGateActionMatrix {
            grade,
            force_apply_diagnostic_only: force_apply,
            smart_import_auto_apply: false,
            direct_xdf_load_allowed: force_apply,
            inspect_maps_allowed: true,
            edit_map_values_policy: EditPolicy::ReadOnlyDiagnosticOnly,
            confirm_map_allowed: false,
            auto_tune_apply_allowed: false,
            checksum_verify_allowed: true,
            checksum_repair_allowed: false,
            hardware_flash_policy: FlashPolicy::PermanentlyHardBlocked,
            caution_banner: Some(
                "Incompatible definition: force_apply grants Diagnostic Inspection Mode ONLY; editing & flashing remain blocked"
                    .to_string(),
            ),
        },
        DefinitionCompatibilityGrade::InsufficientEvidence => SafetyGateActionMatrix {
            grade,
            force_apply_diagnostic_only: force_apply,
            smart_import_auto_apply: false,
            direct_xdf_load_allowed: force_apply || has_sufficient_tables,
            inspect_maps_allowed: true,
            edit_map_values_policy: if has_sufficient_tables {
                EditPolicy::GuardedNonDefectiveOnly
            } else {
                EditPolicy::ReadOnlyDiagnosticOnly
            },
            confirm_map_allowed: false,
            auto_tune_apply_allowed: false,
            checksum_verify_allowed: true,
            checksum_repair_allowed: false,
            hardware_flash_policy: FlashPolicy::BlockedWithoutOemConfirm,
            caution_banner: Some(
                "Insufficient evidence (<4 tables without primary ID or 0 flash declarations)"
                    .to_string(),
            ),
        },
    }
}
