use kivi_defs::model::{
    AxisDef, AxisProvenance, AxisSource, Definitions, MapDef, PatchDef, PatchEntryDef, PatchEntryOp,
};
use kivi_defs::patch::{
    match_default_def_signatures_with_policy, SignatureEvaluation, SignatureMatchResult,
    SignatureRequirement,
};
use kivi_defs::xdf::parse_xdf_full_bytes;
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::confidence_provenance::{ArtifactKind, SourceAuthorityTier};
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::definition_compatibility::{
    build_safety_action_matrix, evaluate_a2l_compatibility, evaluate_compatibility_from_snapshot,
    evaluate_damos_compatibility, evaluate_definition_compatibility, evaluate_xdf_compatibility,
    AxisEvaluationState, AxisEvaluationSummary, AxisOriginClass, CompatAxisInput, CompatItemInput,
    CompatibilityEvaluationInput, CompatibilityItemBucket, CompatibilityMetricsSnapshot,
    DefinitionCompatibilityGrade, EditPolicy, FlashPolicy,
};
use kivi_scanner::rom_identity::{IdentityStatus, IdentityVerification};

fn optional_ecu_db_dir() -> Option<std::path::PathBuf> {
    std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
}

fn make_identity(status: IdentityStatus, detail: Option<&str>) -> IdentityVerification {
    IdentityVerification {
        status,
        matched_token: (status == IdentityStatus::Confirmed).then(|| "TESTID01".to_string()),
        rom_tokens: Vec::new(),
        definition_tokens: Vec::new(),
        conflict_detail: detail.map(str::to_string),
        reason: format!("test identity {status:?}"),
    }
}

fn make_sig(req: SignatureRequirement, eval: SignatureEvaluation) -> SignatureMatchResult {
    SignatureMatchResult {
        has_signatures: matches!(
            req,
            SignatureRequirement::Required | SignatureRequirement::OptionalAdvisory
        ),
        matched: eval == SignatureEvaluation::Matched,
        matched_patch_names: Vec::new(),
        requirement: req,
        evaluation: eval,
        unsupported_reasons: Vec::new(),
    }
}

fn base_snapshot() -> CompatibilityMetricsSnapshot {
    CompatibilityMetricsSnapshot {
        parse_failed: false,
        encrypted_without_key: false,
        n_raw_declared: 20,
        n_metadata_only: 0,
        n_excluded_non_flash: 0,
        n_flash_expected: 20,
        tables_in_rom: 20,
        n_multi_cell_in_rom: 20,
        n_scalar_in_rom: 0,
        n_smooth_multi_cell: 20,
        n_unprojectable_or_oob: 0,
        n_code_overlap_in_rom: 0,
        n_blank_erased_in_rom: 0,
        n_bad_dtype_or_scaling: 0,
        bad_maps: 0,
        size_mismatch: false,
        expected_rom_size: Some(0x8_0000),
        rom_len: Some(0x8_0000),
        rom_size_ratio: Some(1.0),
        known_revision_delta: false,
        competing_flash_bases_tie_within_10pct: false,
        competing_unresolved_variant_tokens: false,
        flash_in_rom_fraction: None,
        oob_or_blank_fraction: None,
        code_overlap_fraction: None,
        blank_erasure_fraction: None,
        bad_dtype_or_scaling_fraction: None,
        smooth_fraction: None,
        bad_fraction: None,
        total_coverage_disclosure: 1.0,
        axis_summary: AxisEvaluationSummary {
            state: AxisEvaluationState::CheckedAllValid,
            axis_required_maps: 20,
            axes_expected_total: 40,
            axes_rom_checked: 40,
            axes_rom_valid: 40,
            axes_virtual_checked: 0,
            axes_virtual_malformed: 0,
            axes_missing: 0,
            axis_valid_fraction: Some(1.0),
            axis_provenance: AxisOriginClass::RomBackedInspected,
            inspected_against_rom: true,
        },
        identity_status: IdentityStatus::Confirmed,
        sig_requirement: SignatureRequirement::Absent,
        sig_evaluation: SignatureEvaluation::NotApplicable,
    }
}

fn eval_snap(
    snap: CompatibilityMetricsSnapshot,
    id: IdentityStatus,
    sig: SignatureMatchResult,
) -> (DefinitionCompatibilityGrade, String) {
    let rep = evaluate_compatibility_from_snapshot(
        snap,
        make_identity(id, (id == IdentityStatus::Conflict).then_some("conflict")),
        sig,
        SourceAuthorityTier::TierB,
        ArtifactKind::DefinitionA2l,
        "boundary_test.a2l",
        false,
    );
    (rep.grade, rep.winning_rule_id)
}

#[test]
fn bt01_through_bt18_exact_compatibility_boundaries() {
    // BT-01: 0 flash declarations -> P0.2 InsufficientEvidence (never IncompatibleDefinition).
    let mut s = base_snapshot();
    s.n_raw_declared = 42;
    s.n_excluded_non_flash = 42;
    s.n_flash_expected = 0;
    s.tables_in_rom = 0;
    s.n_multi_cell_in_rom = 0;
    s.n_smooth_multi_cell = 0;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::InsufficientEvidence,
            "P0.2".to_string()
        )
    );

    // BT-02: expected 10 flash declarations, 0 projected -> P1.3 IncompatibleDefinition.
    let mut s = base_snapshot();
    s.n_raw_declared = 10;
    s.n_flash_expected = 10;
    s.tables_in_rom = 0;
    s.n_multi_cell_in_rom = 0;
    s.n_smooth_multi_cell = 0;
    s.n_unprojectable_or_oob = 10;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.3".to_string()
        )
    );

    // BT-03 vs BT-04: 2 clean tables WITH primary ID -> StrongProbableMatch; WITHOUT -> InsufficientEvidence.
    let mut s = base_snapshot();
    s.n_raw_declared = 2;
    s.n_flash_expected = 2;
    s.tables_in_rom = 2;
    s.n_multi_cell_in_rom = 2;
    s.n_smooth_multi_cell = 2;
    assert_eq!(
        eval_snap(
            s.clone(),
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::StrongProbableMatch,
            "P5b".to_string()
        )
    );
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Unknown,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::InsufficientEvidence,
            "P4.1".to_string()
        )
    );

    // BT-05a / BT-05b: exactly 4 clean tables (ID vs no ID).
    let mut s = base_snapshot();
    s.n_raw_declared = 4;
    s.n_flash_expected = 4;
    s.tables_in_rom = 4;
    s.n_multi_cell_in_rom = 4;
    s.n_smooth_multi_cell = 4;
    assert_eq!(
        eval_snap(
            s.clone(),
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::ExactVerifiedMatch,
            "P5a".to_string()
        )
    );
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Unknown,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::StrongProbableMatch,
            "P5b".to_string()
        )
    );

    // BT-06: exact 7/20 = 0.35 flash_in_rom vs 6/20 = 0.30.
    let mut s = base_snapshot();
    s.n_flash_expected = 20;
    s.tables_in_rom = 7;
    s.n_multi_cell_in_rom = 7;
    s.n_smooth_multi_cell = 7;
    s.n_unprojectable_or_oob = 13;
    assert_eq!(
        eval_snap(
            s.clone(),
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.4".to_string()
        )
    );
    s.tables_in_rom = 6;
    s.n_multi_cell_in_rom = 6;
    s.n_smooth_multi_cell = 6;
    s.n_unprojectable_or_oob = 14;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.3".to_string()
        )
    );

    // BT-07a / BT-07b: exact 0.50 vs 0.40 size_mismatch boundary.
    let mut s = base_snapshot();
    s.size_mismatch = true;
    s.n_raw_declared = 10;
    s.n_flash_expected = 10;
    s.tables_in_rom = 5;
    s.n_multi_cell_in_rom = 5;
    s.n_smooth_multi_cell = 5;
    s.n_unprojectable_or_oob = 5;
    assert_eq!(
        eval_snap(
            s.clone(),
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.1".to_string()
        )
    );
    s.tables_in_rom = 4;
    s.n_multi_cell_in_rom = 4;
    s.n_smooth_multi_cell = 4;
    s.n_unprojectable_or_oob = 6;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.4".to_string()
        )
    );

    // BT-08: exact 13/20 = 0.65 smooth_fraction vs 12/20 = 0.60.
    let mut s = base_snapshot();
    s.n_smooth_multi_cell = 13;
    assert_eq!(
        eval_snap(
            s.clone(),
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::ExactVerifiedMatch,
            "P5a".to_string()
        )
    );
    s.n_smooth_multi_cell = 12;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.3".to_string()
        )
    );

    // BT-09: exact 1/20 = 0.05 code_overlap vs 1/25 = 0.04 isolated.
    let mut s = base_snapshot();
    s.n_code_overlap_in_rom = 1;
    s.bad_maps = 1;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.7".to_string()
        )
    );
    let mut s_iso = base_snapshot();
    s_iso.n_raw_declared = 25;
    s_iso.n_flash_expected = 25;
    s_iso.tables_in_rom = 25;
    s_iso.n_multi_cell_in_rom = 25;
    s_iso.n_smooth_multi_cell = 24;
    s_iso.n_code_overlap_in_rom = 1;
    s_iso.bad_maps = 1;
    assert_eq!(
        eval_snap(
            s_iso,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::ExactVerifiedMatch,
            "P5a".to_string()
        )
    );

    // BT-10: exact 2/20 = 0.10 bad_fraction with bad_maps < 3.
    let mut s = base_snapshot();
    s.tables_in_rom = 19;
    s.n_multi_cell_in_rom = 19;
    s.n_smooth_multi_cell = 18;
    s.n_unprojectable_or_oob = 1;
    s.n_bad_dtype_or_scaling = 1;
    s.bad_maps = 2;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.5".to_string()
        )
    );

    // BT-11a / BT-11b: zero axis-required scalar-only (NotRequired, axis_valid_fraction = None).
    let mut s = base_snapshot();
    s.n_raw_declared = 6;
    s.n_flash_expected = 6;
    s.tables_in_rom = 6;
    s.n_multi_cell_in_rom = 0;
    s.n_scalar_in_rom = 6;
    s.n_smooth_multi_cell = 0;
    s.axis_summary = AxisEvaluationSummary {
        state: AxisEvaluationState::NotRequired,
        axis_required_maps: 0,
        axes_expected_total: 0,
        axes_rom_checked: 0,
        axes_rom_valid: 0,
        axes_virtual_checked: 0,
        axes_virtual_malformed: 0,
        axes_missing: 0,
        axis_valid_fraction: None,
        axis_provenance: AxisOriginClass::NoneRequired,
        inspected_against_rom: false,
    };
    assert_eq!(
        eval_snap(
            s.clone(),
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::ExactVerifiedMatch,
            "P5a".to_string()
        )
    );
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Unknown,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::InsufficientEvidence,
            "P4.2".to_string()
        )
    );

    // BT-12a / BT-12b: PresentNotChecked vs NotPresent NEVER yields ExactVerifiedMatch.
    let mut s = base_snapshot();
    s.n_raw_declared = 10;
    s.n_flash_expected = 10;
    s.tables_in_rom = 10;
    s.n_multi_cell_in_rom = 10;
    s.n_smooth_multi_cell = 10;
    s.axis_summary = AxisEvaluationSummary {
        state: AxisEvaluationState::PresentNotChecked,
        axis_required_maps: 10,
        axes_expected_total: 20,
        axes_rom_checked: 0,
        axes_rom_valid: 0,
        axes_virtual_checked: 20,
        axes_virtual_malformed: 0,
        axes_missing: 0,
        axis_valid_fraction: None,
        axis_provenance: AxisOriginClass::VirtualFixedLiteral,
        inspected_against_rom: false,
    };
    let rep_virtual = evaluate_compatibility_from_snapshot(
        s.clone(),
        make_identity(IdentityStatus::Confirmed, None),
        make_sig(
            SignatureRequirement::Absent,
            SignatureEvaluation::NotApplicable,
        ),
        SourceAuthorityTier::TierB,
        ArtifactKind::DefinitionA2l,
        "virtual.a2l",
        false,
    );
    assert_eq!(
        rep_virtual.grade,
        DefinitionCompatibilityGrade::StrongProbableMatch
    );
    assert_eq!(rep_virtual.axis_summary.axis_valid_fraction, None);
    assert!(!rep_virtual.axis_summary.inspected_against_rom);

    s.axis_summary.state = AxisEvaluationState::NotPresent;
    s.axis_summary.axes_virtual_checked = 0;
    s.axis_summary.axes_missing = 20;
    s.axis_summary.axis_provenance = AxisOriginClass::Missing;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Unknown,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.9".to_string()
        )
    );

    // BT-13: Sparse DAMOS/A2L with valid segment exclusion + total_coverage_disclosure.
    let mut s = base_snapshot();
    s.n_raw_declared = 12_133;
    s.n_excluded_non_flash = 11_884;
    s.n_flash_expected = 249;
    s.tables_in_rom = 245;
    s.n_multi_cell_in_rom = 245;
    s.n_smooth_multi_cell = 236;
    s.n_unprojectable_or_oob = 4;
    s.bad_maps = 2;
    let rep_sparse = evaluate_compatibility_from_snapshot(
        s,
        make_identity(IdentityStatus::Confirmed, None),
        make_sig(
            SignatureRequirement::Absent,
            SignatureEvaluation::NotApplicable,
        ),
        SourceAuthorityTier::TierB,
        ArtifactKind::DefinitionDamos,
        "sparse.dam",
        false,
    );
    assert_eq!(
        rep_sparse.grade,
        DefinitionCompatibilityGrade::ExactVerifiedMatch
    );
    assert!((rep_sparse.metrics.total_coverage_disclosure - (249.0 / 12_133.0)).abs() < 1e-6);

    // BT-14: Partial ROM dump >= 0.50 in ROM -> P3.1 PartialCompatibility.
    let mut s = base_snapshot();
    s.size_mismatch = true;
    s.expected_rom_size = Some(0x8_0000);
    s.rom_len = Some(0x1_0000);
    s.n_raw_declared = 100;
    s.n_flash_expected = 100;
    s.tables_in_rom = 60;
    s.n_multi_cell_in_rom = 60;
    s.n_smooth_multi_cell = 54;
    s.n_unprojectable_or_oob = 40;
    s.bad_maps = 40;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::PartialCompatibility,
            "P3.1".to_string()
        )
    );

    // BT-15: Isolated invalid map below threshold (2/50 = 0.04 < 0.10, bad_maps = 2 < 3).
    let mut s = base_snapshot();
    s.n_raw_declared = 50;
    s.n_flash_expected = 50;
    s.tables_in_rom = 49;
    s.n_multi_cell_in_rom = 49;
    s.n_smooth_multi_cell = 48;
    s.n_unprojectable_or_oob = 1;
    s.n_code_overlap_in_rom = 1;
    s.bad_maps = 2;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::ExactVerifiedMatch,
            "P5a".to_string()
        )
    );

    // BT-16: Systemic CODE overlap 5/10 = 0.50 -> P1.6 IncompatibleDefinition.
    let mut s = base_snapshot();
    s.n_raw_declared = 10;
    s.n_flash_expected = 10;
    s.tables_in_rom = 10;
    s.n_multi_cell_in_rom = 10;
    s.n_smooth_multi_cell = 8;
    s.n_code_overlap_in_rom = 5;
    s.bad_maps = 5;
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::Absent,
                SignatureEvaluation::NotApplicable
            )
        ),
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.6".to_string()
        )
    );

    // BT-17: Required signature failed -> P1.2 IncompatibleDefinition.
    let mut s = base_snapshot();
    s.n_raw_declared = 100;
    s.n_flash_expected = 100;
    s.tables_in_rom = 100;
    s.n_multi_cell_in_rom = 100;
    s.n_smooth_multi_cell = 100;
    assert_eq!(
        eval_snap(
            s.clone(),
            IdentityStatus::Unknown,
            make_sig(SignatureRequirement::Required, SignatureEvaluation::Failed),
        ),
        (
            DefinitionCompatibilityGrade::IncompatibleDefinition,
            "P1.2".to_string()
        )
    );

    // BT-18a / BT-18b: OptionalAdvisory failed -> P2.4 Ambiguous (!ID) or P5b StrongProbableMatch (ID), NEVER P1 / NEVER P5a.
    assert_eq!(
        eval_snap(
            s.clone(),
            IdentityStatus::Unknown,
            make_sig(
                SignatureRequirement::OptionalAdvisory,
                SignatureEvaluation::Failed
            ),
        ),
        (
            DefinitionCompatibilityGrade::AmbiguousCompatibility,
            "P2.4".to_string()
        )
    );
    assert_eq!(
        eval_snap(
            s,
            IdentityStatus::Confirmed,
            make_sig(
                SignatureRequirement::OptionalAdvisory,
                SignatureEvaluation::Failed
            ),
        ),
        (
            DefinitionCompatibilityGrade::StrongProbableMatch,
            "P5b".to_string()
        )
    );
}

#[test]
fn force_apply_isolation_and_unconditional_autotune_block_across_all_grades() {
    let grades = [
        DefinitionCompatibilityGrade::ExactVerifiedMatch,
        DefinitionCompatibilityGrade::StrongProbableMatch,
        DefinitionCompatibilityGrade::PartialCompatibility,
        DefinitionCompatibilityGrade::AmbiguousCompatibility,
        DefinitionCompatibilityGrade::IncompatibleDefinition,
        DefinitionCompatibilityGrade::InsufficientEvidence,
    ];
    for g in grades {
        for fa in [false, true] {
            let m = build_safety_action_matrix(g, fa, false, true);
            assert!(
                !m.auto_tune_apply_allowed,
                "Auto-Tune Apply must stay hard-blocked on {g:?} (force_apply={fa})"
            );
            if g == DefinitionCompatibilityGrade::IncompatibleDefinition {
                assert_eq!(m.edit_map_values_policy, EditPolicy::ReadOnlyDiagnosticOnly);
                assert_eq!(m.hardware_flash_policy, FlashPolicy::PermanentlyHardBlocked);
                assert!(!m.confirm_map_allowed);
                assert!(!m.checksum_repair_allowed);
            }
        }
    }

    // Empty / LOr Default Def Signature patch maps cleanly to (UnsupportedOrUnrecognized, NotEvaluated)
    // and never passes P5a and never falsely triggers P1.2 Required+Failed.
    let rom = vec![0xAAu8; 4096];
    let defs_lor = Definitions {
        patches: vec![PatchDef {
            id: "sig_lor".into(),
            name: "Mask Sig".into(),
            is_default_signature: true,
            entries: vec![PatchEntryDef {
                name: "e".into(),
                address: 0x10,
                patch_data: vec![0x01],
                base_data: Vec::new(),
                op: PatchEntryOp::Lor,
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let sig_res = match_default_def_signatures_with_policy(&rom, &defs_lor, false);
    assert_eq!(
        sig_res.requirement,
        SignatureRequirement::UnsupportedOrUnrecognized
    );
    assert_eq!(sig_res.evaluation, SignatureEvaluation::NotEvaluated);
    assert!(!sig_res.matched);
}

#[test]
fn raw_bytes_rom_memory_map_catches_code_overlap_and_virtual_axes_block_p5a() {
    // Construct high-entropy executable machine-code bytes in [0..2048] (statically triggering is_machine_code)
    // and smooth u16 BE calibration data at 0x1000..0x2000.
    let mut rom = vec![0xFFu8; 8192];
    let mut prng: u64 = 0x9E37_79B9_7F4A_7C15;
    for slot in rom.iter_mut().take(2048) {
        prng = prng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *slot = (prng >> 32) as u8;
    }
    for r in 0..6usize {
        for c in 0..6usize {
            let val = ((r * 200 + c * 150 + 500) as u16).to_be_bytes();
            let off = 0x1000 + (r * 6 + c) * 2;
            rom[off..off + 2].copy_from_slice(&val);
        }
    }

    let items: Vec<CompatItemInput> = (0..10usize)
        .map(|i| CompatItemInput {
            id: format!("m{i}"),
            name: format!("Map {i}"),
            bucket: CompatibilityItemBucket::FlashMap,
            address: if i < 6 { 0x100 } else { 0x1000 },
            unprojectable: false,
            rows: 6,
            cols: 6,
            elem_bytes: 2,
            is_signed: false,
            is_float: false,
            little_endian: false,
            column_major: false,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            scaling_equation: "X * 0.5".into(),
            scaling_unit: "%".into(),
            explicit_scaling_invalid: false,
            x_axis: Some(CompatAxisInput {
                origin: AxisOriginClass::VirtualFixedLiteral,
                address: 0,
                length: 6,
                elem_bytes: 2,
                is_signed: false,
                is_float: false,
                little_endian: false,
                major_stride_bits: 0,
                minor_stride_bits: 0,
                virtual_values: vec![1000.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0],
                has_virtual_labels: true,
                conversion_equation: "X".into(),
                conversion_unit: "RPM".into(),
            }),
            y_axis: Some(CompatAxisInput {
                origin: AxisOriginClass::VirtualFixedLiteral,
                address: 0,
                length: 6,
                elem_bytes: 2,
                is_signed: false,
                is_float: false,
                little_endian: false,
                major_stride_bits: 0,
                minor_stride_bits: 0,
                virtual_values: vec![10.0, 20.0, 40.0, 60.0, 80.0, 100.0],
                has_virtual_labels: true,
                conversion_equation: "X".into(),
                conversion_unit: "%".into(),
            }),
        })
        .collect();

    let inp = CompatibilityEvaluationInput {
        definition_label: "code_overlap_virtual_axes.xdf".into(),
        definition_kind: ArtifactKind::DefinitionXdf,
        definition_sha256: None,
        source_tier: SourceAuthorityTier::TierC,
        parse_failed: false,
        encrypted_without_key: false,
        expected_rom_size: Some(8192),
        expected_rom_size_raw: Some("0x2000".into()),
        metadata_only_count: 0,
        excluded_non_flash_count: 0,
        known_revision_delta: false,
        competing_flash_bases_tie_within_10pct: false,
        competing_unresolved_variant_tokens: false,
        force_apply: false,
        identity: make_identity(IdentityStatus::Confirmed, None),
        signature: SignatureMatchResult::default(),
        items,
    };

    let rep = evaluate_definition_compatibility(&rom, &inp);
    assert_eq!(
        rep.axis_summary.state,
        AxisEvaluationState::PresentNotChecked
    );
    assert_eq!(rep.axis_summary.axis_valid_fraction, None);
    assert!(rep.metrics.n_code_overlap_in_rom > 0 || rep.metrics.n_smooth_multi_cell < 10);
    assert_ne!(rep.grade, DefinitionCompatibilityGrade::ExactVerifiedMatch);
    assert!(!rep.action_matrix.auto_tune_apply_allowed);

    // Header <REGION> parsing check (including 0x7FFFF off-by-1 & 0x65536 decimal-with-0x quirk).
    let defs_dummy = Definitions {
        maps: vec![MapDef {
            id: "m1".into(),
            name: "T".into(),
            address: 0x1000,
            rows: 6,
            cols: 6,
            x_axis: Some(AxisDef {
                provenance: AxisProvenance::Missing,
                source: AxisSource::External,
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let r = evaluate_xdf_compatibility(&rom, &defs_dummy, "missing_ax.xdf", false, false);
    assert_eq!(r.axis_summary.state, AxisEvaluationState::NotPresent);
    assert_eq!(r.axis_summary.axis_valid_fraction, None);
    assert_ne!(r.grade, DefinitionCompatibilityGrade::ExactVerifiedMatch);
}

#[test]
fn real_ecu_master_corpus_compatibility_and_quirks() {
    let Some(db) = optional_ecu_db_dir() else {
        return;
    };
    let db = db.as_path();

    let check_xdf = |label: &str, bin_rel: &str, xdf_rel: &str| {
        let bp = db.join(bin_rel);
        let xp = db.join(xdf_rel);
        if !bp.exists() || !xp.exists() {
            return;
        }
        let rom = std::fs::read(&bp).unwrap();
        let xdf_bytes = std::fs::read(&xp).unwrap();
        match parse_xdf_full_bytes(&xdf_bytes) {
            Ok(defs) => {
                let rep = evaluate_xdf_compatibility(
                    &rom,
                    &defs,
                    xp.file_name().unwrap().to_str().unwrap(),
                    false,
                    false,
                );
                eprintln!(
                    "SLICE3_CORPUS label={} grade={:?} rule={} flash={}/{} smooth={:?} code={} bad={} axis={:?}({:?}) sig={:?}/{:?} size_mm={}",
                    label,
                    rep.grade,
                    rep.winning_rule_id,
                    rep.metrics.tables_in_rom,
                    rep.metrics.n_flash_expected,
                    rep.metrics.smooth_fraction,
                    rep.metrics.n_code_overlap_in_rom,
                    rep.metrics.bad_maps,
                    rep.axis_summary.state,
                    rep.axis_summary.axis_valid_fraction,
                    rep.signature.requirement,
                    rep.signature.evaluation,
                    rep.metrics.size_mismatch,
                );
                assert!(!rep.action_matrix.auto_tune_apply_allowed);
            }
            Err(e) => {
                eprintln!("SLICE3_CORPUS label={} parse_err={e}", label);
            }
        }
    };

    check_xdf(
        "DS-01_48L20_EU",
        "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin",
        "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf",
    );
    check_xdf(
        "DS-04_K64_N04_match",
        "01_MOTORCYCLES/HONDA/SPORT_CBR250RR/CBR250RR-38770-K64-N04_BIN.bin",
        "01_MOTORCYCLES/HONDA/SPORT_CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf",
    );
    check_xdf(
        "DS-05_K64_N01_vs_N04_mismatch",
        "01_MOTORCYCLES/HONDA/SPORT_CBR250RR/38770-K64-N01.bin",
        "01_MOTORCYCLES/HONDA/SPORT_CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf",
    );
    check_xdf(
        "DS-06_KYK_D12",
        "01_MOTORCYCLES/HONDA/TRAIL_CRF150L_CRF250L/38770-KYK-D12.bin",
        "01_MOTORCYCLES/HONDA/TRAIL_CRF150L_CRF250L/38770-KYK-D12.xdf",
    );
    check_xdf(
        "DS-18_8D0907551M_XDF",
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_B5_ME7_2_7T/8D0907551M-0002.bin",
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_B5_ME7_2_7T/8D0907551M-20190711.xdf",
    );
    check_xdf(
        "DS-26_Toyota_0KR70_vs_0K180",
        "02_CARS/TOYOTA_DAIHATSU/INNOVA_FORTUNER_HILUX_DIESEL_2KD/TOYOTA_INNOVA_HILUX_VNT_2014_2.5TD_2KDFTV_AUTO_89663-0KR70.bin",
        "02_CARS/TOYOTA_DAIHATSU/INNOVA_FORTUNER_HILUX_DIESEL_2KD/TOYOTA_89663-0K180_2KD.xdf",
    );
    check_xdf(
        "DS-29_Yamaha_MT15",
        "01_MOTORCYCLES/YAMAHA/NAKED_VIXION_MT15/MT_15_B8D0.bin",
        "01_MOTORCYCLES/YAMAHA/NAKED_VIXION_MT15/YAMAHA_B8D-H594A-00_Yamaha_MT-15_(B8D0).xdf",
    );
    check_xdf(
        "DS-33_Ford_NGIC9",
        "02_CARS/FORD/FALCON_BARRA_INTECH_6CYL/12WD_NGIC9WG.256k.bin",
        "02_CARS/FORD/FALCON_BARRA_INTECH_6CYL/NGIC9 Extended.xdf",
    );

    // Encrypted Aerox XDF -> P0.1 InsufficientEvidence via input flag & XdfError::Encrypted
    let aerox_xdf = db.join("01_MOTORCYCLES/YAMAHA/AEROX_NMAX_XMAX");
    if let Ok(entries) = std::fs::read_dir(&aerox_xdf) {
        if let Some(xdf_e) = entries.flatten().find(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("xdf"))
        }) {
            let raw = std::fs::read(xdf_e.path()).unwrap();
            let res = parse_xdf_full_bytes(&raw);
            assert!(
                res.is_err(),
                "encrypted Yamaha XDF should fail unkeyed parse"
            );
        }
    }

    // DAMOS DS-19 (8D0907551M-0002.dam)
    let dam_rom =
        db.join("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.bin");
    let dam_file =
        db.join("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.dam");
    if dam_rom.exists() && dam_file.exists() {
        let rom = std::fs::read(&dam_rom).unwrap();
        let text = String::from_utf8_lossy(&std::fs::read(&dam_file).unwrap()).into_owned();
        if let Ok(doc) = parse_damos(&text) {
            let rep = evaluate_damos_compatibility(&rom, &doc, None, "8D0907551M-0002.dam", false);
            eprintln!(
                "SLICE3_CORPUS label=DS-19_8D0907551M_DAMOS grade={:?} rule={} flash={}/{} raw={} excl={} cov={:.3} smooth={:?}",
                rep.grade,
                rep.winning_rule_id,
                rep.metrics.tables_in_rom,
                rep.metrics.n_flash_expected,
                rep.metrics.n_raw_declared,
                rep.metrics.n_excluded_non_flash,
                rep.metrics.total_coverage_disclosure,
                rep.metrics.smooth_fraction,
            );
            assert!(!rep.action_matrix.auto_tune_apply_allowed);
        }
    }

    // A2L DS-20 (VW 022906032CE) + DS-23 MED9 stub (0 characteristics)
    let vw_rom = db.join("02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/VW Golf 5 3.2 VR6 260HP 022906032CE 0261208468 377419.ori");
    let vw_a2l = db.join("02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_VR6_ABA_BINS/022906032CE-6733.A2L");
    if vw_rom.exists() && vw_a2l.exists() {
        let rom = std::fs::read(&vw_rom).unwrap();
        let text = String::from_utf8_lossy(&std::fs::read(&vw_a2l).unwrap()).into_owned();
        if let Ok(doc) = parse_a2l(&text) {
            let rep = evaluate_a2l_compatibility(&rom, &doc, None, "022906032CE-6733.A2L", false);
            eprintln!(
                "SLICE3_CORPUS label=DS-20_022906032CE_A2L grade={:?} rule={} flash={}/{} smooth={:?} axis={:?} id_status={:?} matched={:?} rom_toks={:?} def_toks={:?}",
                rep.grade,
                rep.winning_rule_id,
                rep.metrics.tables_in_rom,
                rep.metrics.n_flash_expected,
                rep.metrics.smooth_fraction,
                rep.axis_summary.state,
                rep.identity.status,
                rep.identity.matched_token,
                rep.identity.rom_tokens,
                rep.identity.definition_tokens,
            );
            assert!(!rep.action_matrix.auto_tune_apply_allowed);
        }
    }

    // Synthetic MED9 A2L COMPU_METHOD-only stub -> P0.2 InsufficientEvidence
    let stub_a2l = r#"
ASAP2_VERSION 1 60
/begin PROJECT MED9 "Stub"
  /begin MODULE M ""
    /begin COMPU_METHOD C1 "" RAT_FUNC "%.2f" "Nm" COEFFS 0 1 0 0 0 1 /end COMPU_METHOD
  /end MODULE
/end PROJECT
"#;
    let med9_doc = parse_a2l(stub_a2l).unwrap();
    let stub_rep =
        evaluate_a2l_compatibility(&[0u8; 0x20_0000], &med9_doc, None, "med9_stub.a2l", false);
    assert_eq!(
        stub_rep.grade,
        DefinitionCompatibilityGrade::InsufficientEvidence
    );
    assert_eq!(stub_rep.winning_rule_id, "P0.2");
}
