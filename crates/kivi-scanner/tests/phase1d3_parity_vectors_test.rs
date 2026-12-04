//! Cross-language golden contract tests shared with `src/lib/confidenceProvenanceContract.test.ts`.
//!
//! Verifies all 6 `DimensionConfidence` states, 12 `ConfidenceDimension`s, 6 `DefinitionCompatibilityGrade`s,
//! 6 `AxisEvaluationState`s, 5 `MapConfirmationOutcome`s, 5 `RomXrefEvidenceClass` tiers,
//! 12 `SafetyGateActionMatrix` vectors (`grade x force_apply`), `K61-601` non-circular MCU isolation,
//! and Audi `TierC` shared-upstream accounting against `tests/fixtures/phase1d3_parity_vectors.json`.

use serde::Deserialize;

use kivi_scanner::confidence_provenance::{
    ConfidenceDimension, ConfidenceProfile, DimensionConfidence,
};
use kivi_scanner::definition_compatibility::{
    build_safety_action_matrix, AxisEvaluationState, DefinitionCompatibilityGrade,
    SafetyGateActionMatrix,
};
use kivi_scanner::map_confirmation::{
    MapConfirmationOutcome, MapConfirmationReport, RomXrefEvidenceClass,
};
use kivi_scanner::mcu_verification::McuArchitectureAssessment;

#[derive(Deserialize)]
struct SafetyMatrixVector {
    grade: DefinitionCompatibilityGrade,
    force_apply: bool,
    is_community_xdf: bool,
    has_sufficient_tables: bool,
    expected: ExpectedSafetyFields,
}

#[derive(Deserialize)]
struct ExpectedSafetyFields {
    grade: DefinitionCompatibilityGrade,
    force_apply_diagnostic_only: bool,
    smart_import_auto_apply: bool,
    direct_xdf_load_allowed: bool,
    inspect_maps_allowed: bool,
    edit_map_values_policy: kivi_scanner::definition_compatibility::EditPolicy,
    confirm_map_allowed: bool,
    auto_tune_apply_allowed: bool,
    checksum_verify_allowed: bool,
    checksum_repair_allowed: bool,
    hardware_flash_policy: kivi_scanner::definition_compatibility::FlashPolicy,
}

#[derive(Deserialize)]
struct Phase1D3ParityFixture {
    contract_version: u32,
    dimension_confidence_states: Vec<DimensionConfidence>,
    confidence_dimensions: Vec<ConfidenceDimension>,
    compatibility_grades: Vec<DefinitionCompatibilityGrade>,
    axis_evaluation_states: Vec<AxisEvaluationState>,
    map_confirmation_outcomes: Vec<MapConfirmationOutcome>,
    rom_xref_classes: Vec<RomXrefEvidenceClass>,
    safety_matrix_vectors: Vec<SafetyMatrixVector>,
    profile_all_states: ConfidenceProfile,
    k61_601_mcu_assessment: McuArchitectureAssessment,
    map_confirmation_vectors: Vec<MapConfirmationReport>,
}

#[test]
fn rust_wire_schemas_match_phase1d3_parity_fixture() {
    let raw = include_str!("../../../tests/fixtures/phase1d3_parity_vectors.json");
    let fixture: Phase1D3ParityFixture =
        serde_json::from_str(raw).expect("valid phase1d3 parity JSON");

    assert_eq!(fixture.contract_version, 1);
    assert_eq!(fixture.dimension_confidence_states.len(), 6);
    assert_eq!(fixture.confidence_dimensions.len(), 12);
    assert_eq!(fixture.compatibility_grades.len(), 6);
    assert_eq!(fixture.axis_evaluation_states.len(), 6);
    assert_eq!(fixture.map_confirmation_outcomes.len(), 5);
    assert_eq!(fixture.rom_xref_classes.len(), 5);
    assert_eq!(fixture.safety_matrix_vectors.len(), 12);

    // Every single safety matrix vector matches Rust `build_safety_action_matrix` & blocks Auto-Tune Apply.
    for v in &fixture.safety_matrix_vectors {
        let matrix: SafetyGateActionMatrix = build_safety_action_matrix(
            v.grade,
            v.force_apply,
            v.is_community_xdf,
            v.has_sufficient_tables,
        );
        assert_eq!(matrix.grade, v.expected.grade);
        assert_eq!(
            matrix.force_apply_diagnostic_only,
            v.expected.force_apply_diagnostic_only
        );
        assert_eq!(
            matrix.smart_import_auto_apply,
            v.expected.smart_import_auto_apply
        );
        assert_eq!(
            matrix.direct_xdf_load_allowed,
            v.expected.direct_xdf_load_allowed
        );
        assert_eq!(matrix.inspect_maps_allowed, v.expected.inspect_maps_allowed);
        assert_eq!(
            matrix.edit_map_values_policy,
            v.expected.edit_map_values_policy
        );
        assert_eq!(matrix.confirm_map_allowed, v.expected.confirm_map_allowed);
        assert!(!v.expected.auto_tune_apply_allowed);
        assert!(!matrix.auto_tune_apply_allowed);
        assert_eq!(
            matrix.checksum_verify_allowed,
            v.expected.checksum_verify_allowed
        );
        assert_eq!(
            matrix.checksum_repair_allowed,
            v.expected.checksum_repair_allowed
        );
        assert_eq!(
            matrix.hardware_flash_policy,
            v.expected.hardware_flash_policy
        );
    }

    // All 6 states + non-suppression of active contradiction inside ConfidenceProfile
    assert_eq!(
        fixture
            .profile_all_states
            .state_of(ConfidenceDimension::EcuIdentity),
        DimensionConfidence::Verified
    );
    assert_eq!(
        fixture
            .profile_all_states
            .state_of(ConfidenceDimension::McuArchitecture),
        DimensionConfidence::Contradicted
    );
    assert!(fixture.profile_all_states.has_any_contradiction());

    // K61-601 non-circular MCU isolation parity
    assert_eq!(
        fixture
            .k61_601_mcu_assessment
            .actual_architecture
            .inferred_arch,
        None
    );
    assert_eq!(
        fixture.k61_601_mcu_assessment.actual_architecture.state,
        DimensionConfidence::Unknown
    );
    assert!(!fixture.k61_601_mcu_assessment.physical_silicon.inspected);

    // Audi TierC MapConfirmationReport round-trip parity
    assert_eq!(fixture.map_confirmation_vectors.len(), 1);
    let rep = &fixture.map_confirmation_vectors[0];
    assert_eq!(rep.outcome, MapConfirmationOutcome::Probable);
    assert_eq!(rep.direct_rom_address_sources, 1);

    // Confirm round-trip re-serialization parses cleanly back
    let roundtrip = serde_json::to_string(&fixture.k61_601_mcu_assessment).unwrap();
    let _: McuArchitectureAssessment = serde_json::from_str(&roundtrip).unwrap();
}
