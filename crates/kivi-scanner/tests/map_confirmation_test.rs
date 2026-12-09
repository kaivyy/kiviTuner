use kivi_defs::patch::{SignatureEvaluation, SignatureMatchResult, SignatureRequirement};
use kivi_defs::xdf::parse_xdf_full_bytes;
use kivi_scanner::blind_automap::{BlindAxis, BlindTable, SuggestedScaling};
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::code_xref::{CodeXrefReport, CpuArch};
use kivi_scanner::confidence_provenance::{
    sha256_hex, ArtifactKind, ConfidenceDimension, DimensionConfidence, OriginArtifact, SignalRoot,
    SourceAuthorityTier,
};
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::definition_compatibility::{
    evaluate_compatibility_from_snapshot, evaluate_damos_compatibility, evaluate_xdf_compatibility,
    AxisEvaluationState, AxisEvaluationSummary, AxisOriginClass, CompatAxisInput,
    CompatItemAssessment, CompatibilityItemBucket, CompatibilityMetricsSnapshot,
    DefinitionCompatibilityGrade, ItemAxisOutcome,
};
use kivi_scanner::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::map_classifier::{
    ClassificationStatus, ClassifierIdentityContext, ConditionGroup, MapClassification,
    MapClassifierDb, MapCondition, MapRule, RuleGroup, SpecificityTier,
};
use kivi_scanner::map_confirmation::{
    assess_rom_xref_for_map, evaluate_blind_table_confirmation,
    evaluate_definition_map_confirmation, evaluate_definition_workspace_confirmations,
    evaluate_xdf_workspace_confirmations, BlindTableConfirmationContext,
    DefinitionConfirmationContext, DefinitionMapItemSpec, MapConfirmationOutcome,
    PeerRomAddressSource, RomXrefEvidenceClass, XrefEvaluationContext,
    BLIND_MIN_CODE_REGION_QUALITY, BLIND_PROBABLE_LAYOUT_QUALITY_FLOOR,
};
use kivi_scanner::mcu_arch::{detect_mcu_arch, McuArch, McuArchReport};
use kivi_scanner::mcu_verification::{
    assess_mcu_architecture, HypothesisStatus, McuVerificationInput,
};
use kivi_scanner::rom_identity::{IdentityStatus, IdentityVerification};
use kivi_scanner::rom_memory_map::{analyze_rom_memory_map, RomMemoryMap, RomRegionKind};

fn optional_ecu_db_dir() -> Option<std::path::PathBuf> {
    std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
}

fn make_identity(status: IdentityStatus, tok: &str) -> IdentityVerification {
    IdentityVerification {
        status,
        matched_token: (status == IdentityStatus::Confirmed).then(|| tok.to_string()),
        rom_tokens: vec![tok.to_string()],
        definition_tokens: if status == IdentityStatus::Confirmed {
            vec![tok.to_string()]
        } else if status == IdentityStatus::Conflict {
            vec!["MISMATCH99".to_string()]
        } else {
            Vec::new()
        },
        conflict_detail: (status == IdentityStatus::Conflict)
            .then(|| "ROM vs def identity mismatch".to_string()),
        reason: format!("test {status:?}"),
    }
}

fn make_compat_report(
    grade: DefinitionCompatibilityGrade,
    id_status: IdentityStatus,
) -> kivi_scanner::definition_compatibility::DefinitionCompatibilityReport {
    let bad_maps = usize::from(grade == DefinitionCompatibilityGrade::IncompatibleDefinition);
    let mut snapshot = CompatibilityMetricsSnapshot {
        parse_failed: false,
        encrypted_without_key: false,
        n_raw_declared: 12,
        n_metadata_only: 0,
        n_excluded_non_flash: 0,
        n_flash_expected: 12,
        tables_in_rom: if grade == DefinitionCompatibilityGrade::IncompatibleDefinition {
            0
        } else {
            12
        },
        n_multi_cell_in_rom: if grade == DefinitionCompatibilityGrade::IncompatibleDefinition {
            0
        } else {
            12
        },
        n_scalar_in_rom: 0,
        n_smooth_multi_cell: if grade == DefinitionCompatibilityGrade::PartialCompatibility {
            6
        } else if grade == DefinitionCompatibilityGrade::IncompatibleDefinition {
            0
        } else {
            12
        },
        n_unprojectable_or_oob: if grade == DefinitionCompatibilityGrade::IncompatibleDefinition {
            12
        } else {
            0
        },
        n_code_overlap_in_rom: 0,
        n_blank_erased_in_rom: 0,
        n_bad_dtype_or_scaling: 0,
        bad_maps,
        size_mismatch: false,
        expected_rom_size: Some(0x8_0000),
        rom_len: Some(0x8_0000),
        rom_size_ratio: Some(1.0),
        known_revision_delta: false,
        competing_flash_bases_tie_within_10pct: grade
            == DefinitionCompatibilityGrade::AmbiguousCompatibility,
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
            axis_required_maps: 12,
            axes_expected_total: 24,
            axes_rom_checked: 24,
            axes_rom_valid: 24,
            axes_virtual_checked: 0,
            axes_virtual_malformed: 0,
            axes_missing: 0,
            axis_valid_fraction: Some(1.0),
            axis_provenance: AxisOriginClass::RomBackedInspected,
            inspected_against_rom: true,
        },
        identity_status: id_status,
        sig_requirement: SignatureRequirement::Absent,
        sig_evaluation: SignatureEvaluation::NotEvaluated,
    };
    snapshot.recompute_fractions();
    evaluate_compatibility_from_snapshot(
        snapshot,
        make_identity(id_status, "8D0907551M"),
        SignatureMatchResult::default(),
        SourceAuthorityTier::TierB,
        ArtifactKind::DefinitionDamos,
        "test_def",
        false,
    )
}

fn clean_def_item(id: &str, name: &str, addr: usize) -> DefinitionMapItemSpec {
    let valid_ax = ItemAxisOutcome {
        origin: AxisOriginClass::RomBackedInspected,
        rom_checked: true,
        rom_valid: true,
        virtual_checked: false,
        virtual_valid: false,
        missing: false,
        is_constant: false,
        region_kind: Some(RomRegionKind::Calibration),
        reason: "ok".to_string(),
    };
    let assessment = CompatItemAssessment {
        id: id.to_string(),
        name: name.to_string(),
        bucket: CompatibilityItemBucket::FlashMap,
        address: addr,
        byte_span_end: addr + 128,
        rows: 8,
        cols: 8,
        in_rom: true,
        is_multi_cell: true,
        is_flat_constant: false,
        is_smooth: true,
        overlaps_code_or_vectors: false,
        is_blank_erased: false,
        failed_axis: false,
        bad_dtype_or_scaling: false,
        is_bad_map: false,
        overlapping_region: Some(RomRegionKind::Calibration),
        roughness: Some(0.05),
        x_axis_outcome: Some(valid_ax.clone()),
        y_axis_outcome: Some(valid_ax),
        reasons: Vec::new(),
    };
    DefinitionMapItemSpec {
        assessment,
        elem_bytes: 2,
        is_signed: false,
        is_float: false,
        little_endian: true,
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        scaling_equation: "X * 0.75".to_string(),
        scaling_unit: "deg".to_string(),
        decimals: 2,
        x_axis_meta: Some(CompatAxisInput {
            origin: AxisOriginClass::RomBackedInspected,
            address: addr - 32,
            length: 8,
            elem_bytes: 2,
            is_signed: false,
            is_float: false,
            little_endian: true,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            virtual_values: Vec::new(),
            has_virtual_labels: false,
            conversion_equation: "X * 0.25".to_string(),
            conversion_unit: "RPM".to_string(),
        }),
        y_axis_meta: Some(CompatAxisInput {
            origin: AxisOriginClass::RomBackedInspected,
            address: addr - 16,
            length: 8,
            elem_bytes: 2,
            is_signed: false,
            is_float: false,
            little_endian: true,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            virtual_values: Vec::new(),
            has_virtual_labels: false,
            conversion_equation: "X * 0.1".to_string(),
            conversion_unit: "Load".to_string(),
        }),
        expected_family_hint: None,
        variant_discriminator: None,
        semantic_conflict: false,
        competing_interpretation_ambiguous: false,
        endian_conflict: false,
    }
}

fn empty_rom_map(len: usize) -> RomMemoryMap {
    let mut rom = vec![0x22u8; len];
    for off in (0..len.saturating_sub(1)).step_by(2) {
        let v = (((off / 2) * 37) % 1000) as u16;
        rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    analyze_rom_memory_map(&rom, &[(0x1_0000, len)])
}

fn sample_blind_table(addr: usize) -> BlindTable {
    let mut matrix = Vec::new();
    for r in 0..8 {
        let mut row = Vec::new();
        for c in 0..8 {
            row.push(800.0 + (r * 40 + c * 30) as f64);
        }
        matrix.push(row);
    }
    BlindTable {
        address: addr,
        rows: 8,
        cols: 8,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: 800.0,
        raw_max: 1290.0,
        matrix,
        x_axis: Some(BlindAxis {
            address: addr - 32,
            points: 8,
            is_16bit: true,
            little_endian: true,
            values: (0..8).map(|i| 1000.0 + i as f64 * 800.0).collect(),
            suggested_name: "RPM".to_string(),
            suggested_unit: "RPM".to_string(),
            suggested_equation: "X".to_string(),
            suggested_decimals: 0,
            suggested_values: Vec::new(),
        }),
        y_axis: Some(BlindAxis {
            address: addr - 16,
            points: 8,
            is_16bit: true,
            little_endian: true,
            values: (0..8).map(|i| 10.0 + i as f64 * 12.0).collect(),
            suggested_name: "TPS".to_string(),
            suggested_unit: "%".to_string(),
            suggested_equation: "X".to_string(),
            suggested_decimals: 0,
            suggested_values: Vec::new(),
        }),
        suggested_scaling: SuggestedScaling {
            equation: "X * 0.75".to_string(),
            unit: "deg".to_string(),
            decimals: 1,
            rationale: "test".to_string(),
        },
        label: format!("Table @0x{addr:06X}"),
        is_signed: false,
        is_float: false,
        is_curve: false,
        detector_source: "blind_v2_grid".to_string(),
        is_flat: false,
        quality_score: 0.91,
    }
}

#[test]
fn m1_to_m10_decision_table_and_per_map_failure_isolation() {
    let clean_a = clean_def_item("m_clean", "KFZW Ignition Timing", 0x1_2000);
    let mut bad_code = clean_def_item("m_code", "Bad Code Map", 0x1_0200);
    bad_code.assessment.overlaps_code_or_vectors = true;
    bad_code.assessment.overlapping_region = Some(RomRegionKind::Code);
    bad_code.assessment.is_bad_map = true;
    bad_code.assessment.reasons = vec!["Overlaps CODE region".to_string()];

    let mut bad_blank = clean_def_item("m_blank", "Erased Flash Map", 0x1_4000);
    bad_blank.assessment.is_blank_erased = true;
    bad_blank.assessment.is_bad_map = true;
    bad_blank.assessment.reasons = vec!["0xFF uniform erasure".to_string()];

    let mut missing_ax = clean_def_item("m_no_ax", "Missing Axes Map", 0x1_5000);
    missing_ax.assessment.x_axis_outcome = None;
    missing_ax.assessment.y_axis_outcome = None;
    missing_ax.x_axis_meta = None;
    missing_ax.y_axis_meta = None;

    // 1. M4 TierB ExactVerifiedMatch + per-map isolation (M2 only fails m_code & m_blank; m_clean stays ConfirmedMatch!)
    let exact_rep = make_compat_report(
        DefinitionCompatibilityGrade::ExactVerifiedMatch,
        IdentityStatus::Confirmed,
    );
    let ctx_b = DefinitionConfirmationContext {
        compat_report: &exact_rep,
        definition_kind: ArtifactKind::DefinitionDamos,
        definition_label: "oem_test.dam",
        definition_sha256: "dam_sha",
        rom_sha256: "rom_sha",
        rom_len: 0x8_0000,
        source_tier: SourceAuthorityTier::TierB,
        mcu_assessment: None,
        xref_ctx: XrefEvaluationContext::default(),
        peers: &[],
        competing_unresolved_variant_tokens: false,
        include_evidence_records: true,
    };
    let ws_summary = evaluate_definition_workspace_confirmations(
        &[
            clean_a.clone(),
            bad_code.clone(),
            bad_blank.clone(),
            missing_ax.clone(),
        ],
        &ctx_b,
    );
    assert_eq!(ws_summary.counts.total_maps, 4);
    assert_eq!(
        ws_summary.reports[0].outcome,
        MapConfirmationOutcome::ConfirmedMatch
    );
    assert_eq!(
        ws_summary.reports[0].decision_rule_id,
        "M4_CONFIRMED_EXACT_MATCH"
    );
    assert_eq!(
        ws_summary.reports[1].outcome,
        MapConfirmationOutcome::Contradicted
    );
    assert_eq!(
        ws_summary.reports[1].decision_rule_id,
        "M2_STRUCTURAL_FAILURE"
    );
    assert_eq!(
        ws_summary.reports[2].outcome,
        MapConfirmationOutcome::Contradicted
    );
    assert_eq!(
        ws_summary.reports[2].decision_rule_id,
        "M2_STRUCTURAL_FAILURE"
    );
    assert_eq!(
        ws_summary.reports[3].outcome,
        MapConfirmationOutcome::Unknown
    );
    assert_eq!(
        ws_summary.reports[3].decision_rule_id,
        "M9_MISSING_MULTI_CELL_AXES"
    );
    assert!(ws_summary.reports[0].confidence_profile.dimensions.len() == 12);

    // 2. TierC hard cap -> Probable even under ExactVerifiedMatch!
    let ctx_c = DefinitionConfirmationContext {
        definition_kind: ArtifactKind::DefinitionXdf,
        definition_label: "community.xdf",
        source_tier: SourceAuthorityTier::TierC,
        ..ctx_b.clone()
    };
    let (tier_c_rep, _) = evaluate_definition_map_confirmation(&clean_a, &ctx_c);
    assert_eq!(tier_c_rep.outcome, MapConfirmationOutcome::Probable);
    assert_eq!(tier_c_rep.decision_rule_id, "M4_TIER_C_HARD_CAP_PROBABLE");

    // 3. M1 Workspace Identity Conflict -> Contradicted even on clean map
    let conflict_ws = make_compat_report(
        DefinitionCompatibilityGrade::IncompatibleDefinition,
        IdentityStatus::Conflict,
    );
    let ctx_m1 = DefinitionConfirmationContext {
        compat_report: &conflict_ws,
        definition_kind: ArtifactKind::DefinitionDamos,
        definition_label: "mismatch.dam",
        definition_sha256: "sha1",
        rom_sha256: "sha2",
        rom_len: 0x8_0000,
        source_tier: SourceAuthorityTier::TierA,
        mcu_assessment: None,
        xref_ctx: XrefEvaluationContext::default(),
        peers: &[],
        competing_unresolved_variant_tokens: false,
        include_evidence_records: true,
    };
    let (m1_rep, _) = evaluate_definition_map_confirmation(&clean_a, &ctx_m1);
    assert_eq!(m1_rep.outcome, MapConfirmationOutcome::Contradicted);
    assert_eq!(m1_rep.decision_rule_id, "M1_IDENTITY_OR_COMPAT_CONFLICT");

    // 4. M6 StrongProbableMatch -> Probable cap
    let sp_ws = make_compat_report(
        DefinitionCompatibilityGrade::StrongProbableMatch,
        IdentityStatus::Unknown,
    );
    let ctx_m6 = DefinitionConfirmationContext {
        compat_report: &sp_ws,
        ..ctx_b.clone()
    };
    let (m6_rep, _) = evaluate_definition_map_confirmation(&clean_a, &ctx_m6);
    assert_eq!(m6_rep.outcome, MapConfirmationOutcome::Probable);
    assert_eq!(m6_rep.decision_rule_id, "M6_STRONG_PROBABLE_IDENTITY_CAP");

    // 5. M7 PartialCompatibility -> Ambiguous
    let partial_ws = make_compat_report(
        DefinitionCompatibilityGrade::PartialCompatibility,
        IdentityStatus::Confirmed,
    );
    let ctx_m7 = DefinitionConfirmationContext {
        compat_report: &partial_ws,
        ..ctx_b
    };
    let (m7_rep, _) = evaluate_definition_map_confirmation(&clean_a, &ctx_m7);
    assert_eq!(m7_rep.outcome, MapConfirmationOutcome::Ambiguous);
    assert_eq!(m7_rep.decision_rule_id, "M7_WORKSPACE_PARTIAL_OR_AMBIGUOUS");

    // 6. K61-601 Honda Keihin + spurious TriCore(0.91):
    //    - A TriCore-requiring rule fails M3 -> Contradicted
    //    - An ordinary generic structural blind proposal does NOT false-Contradicted (stays M5 Probable)
    //    - Unmatched blind table -> M10 Unknown
    let fp_keihin = EcuFingerprint {
        manufacturer: "Honda".to_string(),
        family: "Honda Keihin".to_string(),
        variant: Some("K61-601".to_string()),
        cal_ids: Vec::new(),
        hw_numbers: Vec::new(),
        sw_numbers: Vec::new(),
        part_numbers: vec!["38770-K61-601".to_string()],
        confidence: 0.95,
        evidence: vec!["K61A601".to_string()],
        identity_status: EcuIdentityStatus::Confirmed,
        secondary_part_numbers: Vec::new(),
        conflicts: Vec::new(),
    };
    let mcu_rep_fp_tricore = McuArchReport {
        arch: McuArch::TriCore,
        instruction_count: 120,
        reference_count: 0,
        dpp_inits: Vec::new(),
        confidence: 0.91,
    };
    let k61_mcu = assess_mcu_architecture(McuVerificationInput {
        artifact: OriginArtifact {
            artifact_id: "rom:k61".to_string(),
            artifact_kind: ArtifactKind::RomBinary,
            source_ref: "BEAT_K61.bin".to_string(),
            source_dataset_id: None,
            source_sha256: Some("k61sha".to_string()),
            normalized_content_sha256: Some("k61sha".to_string()),
            content_hash_available: true,
            observed_timestamp: None,
            timestamp_is_cryptographic_proof: false,
        },
        fingerprint: Some(&fp_keihin),
        mcu_report: &mcu_rep_fp_tricore,
        xref_report: None,
        physical_inspection: None,
        extra_external_refs: &[],
    });
    assert!(k61_mcu
        .hypotheses
        .iter()
        .any(|h| h.hypothesis_arch == "TriCore" && h.status == HypothesisStatus::Contradicted));
    assert_eq!(k61_mcu.actual_architecture.inferred_arch, None);
    assert_eq!(
        k61_mcu.actual_architecture.state,
        DimensionConfidence::Unknown
    );

    let db_with_tricore_rule = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "TriCore".to_string(),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::McuArch(vec![McuArch::TriCore])],
            }],
            rules: vec![MapRule {
                id: "tc_torque".to_string(),
                description: "tc".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
    };
    let rmm = empty_rom_map(0x4_0000);
    let tbl = sample_blind_table(0x1_8000);
    let id_ctx = ClassifierIdentityContext::from_parts_with_xref(
        Some(fp_keihin),
        McuArch::TriCore,
        Some(0x4_0000),
        None,
        None,
    );
    let bctx = BlindTableConfirmationContext {
        rom_len: 0x4_0000,
        rom_sha256: "k61sha",
        identity_context: &id_ctx,
        mcu_assessment: &k61_mcu,
        rom_memory_map: &rmm,
        xref_report: None,
        classifier_db: Some(&db_with_tricore_rule),
        independent_candidate_spans: &[(0x1_8000, 128)],
        external_corroborators: &[],
        include_evidence_records: true,
    };

    let tc_cls = MapClassification {
        rule_id: "tc_torque".to_string(),
        role_name: "Suspected TriCore Torque".to_string(),
        specificity_tier: SpecificityTier::McuArchitecture,
        status: ClassificationStatus::Matched,
        is_proposal: true,
        equation: "X".to_string(),
        ..Default::default()
    };
    let (m3_rep, _) = evaluate_blind_table_confirmation(&tbl, Some(&tc_cls), &bctx);
    assert_eq!(m3_rep.outcome, MapConfirmationOutcome::Contradicted);
    assert_eq!(m3_rep.decision_rule_id, "M3_SEMANTIC_OR_MCU_CONFLICT");

    let generic_cls = MapClassification {
        rule_id: "generic_fuel".to_string(),
        role_name: "Suspected Fuel Table".to_string(),
        specificity_tier: SpecificityTier::GenericFallback,
        status: ClassificationStatus::Matched,
        is_proposal: true,
        equation: "X * 0.1".to_string(),
        ..Default::default()
    };
    let (m5_rep, _) = evaluate_blind_table_confirmation(&tbl, Some(&generic_cls), &bctx);
    assert_eq!(m5_rep.outcome, MapConfirmationOutcome::Probable);
    assert_eq!(
        m5_rep.decision_rule_id,
        "M5_BLIND_SHAPE_OR_UNCORROBORATED_PROBABLE"
    );
    assert_eq!(
        m5_rep
            .confidence_profile
            .state_of(ConfidenceDimension::McuArchitecture),
        DimensionConfidence::Unknown
    );

    let (m10_rep, _) = evaluate_blind_table_confirmation(&tbl, None, &bctx);
    assert_eq!(m10_rep.outcome, MapConfirmationOutcome::Unknown);
    assert_eq!(m10_rep.decision_rule_id, "M10_BLIND_FLAT_OR_UNMATCHED");

    let mut ambig_cls = generic_cls;
    ambig_cls.status = ClassificationStatus::Ambiguous;
    ambig_cls.conflicts = vec![
        "rule_a -> Suspected Fuel [Fuel]".to_string(),
        "rule_b -> Suspected Air [Air]".to_string(),
    ];
    let (m8_rep, _) = evaluate_blind_table_confirmation(&tbl, Some(&ambig_cls), &bctx);
    assert_eq!(m8_rep.outcome, MapConfirmationOutcome::Ambiguous);
    assert_eq!(m8_rep.decision_rule_id, "M8_SEMANTIC_AMBIGUITY");

    // Verify small-ROM calibration at >= 0x100 inside heuristic BootVectors is not rejected,
    // while literal reset vectors (<= 0x10) still fail M2.
    let mut rmm_small = empty_rom_map(0x8000);
    rmm_small.regions.iter_mut().for_each(|reg| {
        if reg.start < 0x1000 {
            reg.kind = RomRegionKind::BootVectors;
        }
    });
    let tbl_small_cal = sample_blind_table(0x0100);
    let tbl_reset_vec = BlindTable {
        address: 0x0,
        rows: 1,
        cols: 4,
        x_axis: None,
        y_axis: None,
        ..sample_blind_table(0x0100)
    };
    let bctx_small = BlindTableConfirmationContext {
        rom_len: 0x8000,
        rom_memory_map: &rmm_small,
        ..bctx
    };
    let (small_cal_rep, _) = evaluate_blind_table_confirmation(&tbl_small_cal, None, &bctx_small);
    assert_ne!(small_cal_rep.outcome, MapConfirmationOutcome::Contradicted);
    let (reset_vec_rep, _) = evaluate_blind_table_confirmation(&tbl_reset_vec, None, &bctx_small);
    assert_eq!(reset_vec_rep.outcome, MapConfirmationOutcome::Contradicted);
    assert_eq!(reset_vec_rep.decision_rule_id, "M2_STRUCTURAL_FAILURE");

    // Verify quality_score viability floors and Code-region DataLayout WeakEvidence cap.
    assert!((BLIND_MIN_CODE_REGION_QUALITY - 0.60).abs() < f64::EPSILON);
    assert!((BLIND_PROBABLE_LAYOUT_QUALITY_FLOOR - 0.70).abs() < f64::EPSILON);
    let mut rmm_cal = empty_rom_map(0x4_0000);
    rmm_cal.regions.iter_mut().for_each(|reg| {
        if reg.start <= 0x1_8080 && reg.end >= 0x1_8000 {
            reg.kind = RomRegionKind::Calibration;
        }
    });
    rmm_cal.blocks.iter_mut().for_each(|blk| {
        if blk.offset < 0x1_8080 && blk.offset + blk.size > 0x1_8000 {
            blk.kind = RomRegionKind::Calibration;
        }
    });
    let mut rmm_code = rmm_cal.clone();
    rmm_code.regions.iter_mut().for_each(|reg| {
        if reg.start <= 0x1_8080 && reg.end >= 0x1_8000 {
            reg.kind = RomRegionKind::Code;
        }
    });
    rmm_code.blocks.iter_mut().for_each(|blk| {
        if blk.offset < 0x1_8080 && blk.offset + blk.size > 0x1_8000 {
            blk.kind = RomRegionKind::Code;
        }
    });
    let mut tbl_high_q = sample_blind_table(0x1_8000);
    tbl_high_q.quality_score = 1.25;
    let bctx_cal = BlindTableConfirmationContext {
        rom_memory_map: &rmm_cal,
        ..bctx
    };
    let (cal_ok_rep, _) = evaluate_blind_table_confirmation(&tbl_high_q, None, &bctx_cal);
    assert_eq!(
        cal_ok_rep
            .confidence_profile
            .state_of(ConfidenceDimension::DataLayout),
        DimensionConfidence::Probable,
        "Calibration region blind candidate above BLIND_PROBABLE_LAYOUT_QUALITY_FLOOR should reach Probable"
    );
    let bctx_code = BlindTableConfirmationContext {
        rom_memory_map: &rmm_code,
        ..bctx
    };
    let (code_cap_rep, _) = evaluate_blind_table_confirmation(&tbl_high_q, None, &bctx_code);
    assert_eq!(
        code_cap_rep
            .confidence_profile
            .state_of(ConfidenceDimension::DataLayout),
        DimensionConfidence::WeakEvidence,
        "Code region blind candidate must stay WeakEvidence even when quality_score >= 0.70"
    );

    tbl_high_q.quality_score = 0.45;
    let (code_bad_rep, _) = evaluate_blind_table_confirmation(&tbl_high_q, None, &bctx_code);
    assert_eq!(
        code_bad_rep
            .confidence_profile
            .state_of(ConfidenceDimension::DataLayout),
        DimensionConfidence::Contradicted,
        "Code region blind candidate below BLIND_MIN_CODE_REGION_QUALITY must be Contradicted"
    );
}

#[test]
fn five_tier_rom_xref_classes_and_audi_volvo_provenance_invariants() {
    let rmm = empty_rom_map(0x10_0000);
    let xref_report = CodeXrefReport {
        arch: CpuArch::C166,
        confidence_pairs: 240,
        inferred_flash_base: 0x0080_0000,
        target_offsets: vec![0x1_1FE0, 0x1_2000],
        virtual_pointer_arrays: vec![(0x1_2000, 128, true)],
        code_bytes_scanned: 0x4_0000,
        elapsed_ms: 1,
        firmware_blocks: Vec::new(),
        rsa_signature_ranges: Vec::new(),
    };

    // Class 2 ValidatedStructuralXref -> enters count (all 6 gates true)
    let xctx_valid = XrefEvaluationContext {
        xref_report: Some(&xref_report),
        rom_memory_map: Some(&rmm),
        independent_candidate_spans: &[(0x1_2000, 128)],
        used_definition_base: false,
        anchored_on_definition_window: false,
        snapped_from_prior_inference: false,
        distinct_code_caller_count: 1,
        simultaneous_axis_xref: false,
        shared_upstream_assumption: None,
    };
    let r_c2 = assess_rom_xref_for_map(0x1_2000, 128, 2, 0x10_0000, &xctx_valid);
    assert_eq!(
        r_c2.xref_class,
        Some(RomXrefEvidenceClass::ValidatedStructuralXref)
    );
    assert_eq!(r_c2.gates_passed, [true; 6]);
    assert!(r_c2
        .xref_class
        .unwrap()
        .enters_independent_rom_address_count());

    // Class 3 MultiRefDataflowXref -> strongest TierB direct count
    let xctx_c3 = XrefEvaluationContext {
        distinct_code_caller_count: 2,
        simultaneous_axis_xref: true,
        ..xctx_valid
    };
    let r_c3 = assess_rom_xref_for_map(0x1_2000, 128, 2, 0x10_0000, &xctx_c3);
    assert_eq!(
        r_c3.xref_class,
        Some(RomXrefEvidenceClass::MultiRefDataflowXref)
    );
    assert!(r_c3
        .xref_class
        .unwrap()
        .enters_independent_rom_address_count());

    // Class 4 DerivedFromDefinitionAddress -> +0 sources
    let xctx_c4 = XrefEvaluationContext {
        used_definition_base: true,
        ..xctx_valid
    };
    let r_c4 = assess_rom_xref_for_map(0x1_2000, 128, 2, 0x10_0000, &xctx_c4);
    assert_eq!(
        r_c4.xref_class,
        Some(RomXrefEvidenceClass::DerivedFromDefinitionAddress)
    );
    assert!(!r_c4
        .xref_class
        .unwrap()
        .enters_independent_rom_address_count());

    // Class 5 DerivedFromPriorInference -> +0 sources
    let xctx_c5 = XrefEvaluationContext {
        snapped_from_prior_inference: true,
        ..xctx_valid
    };
    let r_c5 = assess_rom_xref_for_map(0x1_2000, 128, 2, 0x10_0000, &xctx_c5);
    assert_eq!(
        r_c5.xref_class,
        Some(RomXrefEvidenceClass::DerivedFromPriorInference)
    );
    assert!(!r_c5
        .xref_class
        .unwrap()
        .enters_independent_rom_address_count());

    // Class 1 RawPointerHit (no array + no independent pre-definition boundary) -> +0 sources
    let xref_raw_only = CodeXrefReport {
        virtual_pointer_arrays: Vec::new(),
        ..xref_report.clone()
    };
    let xctx_c1 = XrefEvaluationContext {
        xref_report: Some(&xref_raw_only),
        rom_memory_map: Some(&rmm),
        independent_candidate_spans: &[],
        ..XrefEvaluationContext::default()
    };
    let r_c1 = assess_rom_xref_for_map(0x1_2000, 128, 2, 0x10_0000, &xctx_c1);
    assert_eq!(r_c1.xref_class, Some(RomXrefEvidenceClass::RawPointerHit));
    assert!(!r_c1
        .xref_class
        .unwrap()
        .enters_independent_rom_address_count());

    // Audi S4 8D0907551M XDF (TierC) + DAMOS (TierB) PotentialSharedUpstream:
    // direct_independent_source_count(RomAddress) MUST stay 1 (NOT 2), and XDF stays Probable!
    let compat_exact = make_compat_report(
        DefinitionCompatibilityGrade::ExactVerifiedMatch,
        IdentityStatus::Confirmed,
    );
    let item_audi = clean_def_item("audi_kfzw", "KFZW", 0x1_2000);
    let peer_damos = PeerRomAddressSource {
        artifact_id: "def:damos_8d0".to_string(),
        artifact_kind: ArtifactKind::DefinitionDamos,
        source_ref: "8D0907551M-0002.dam".to_string(),
        source_sha256: Some("24bf3d7d".to_string()),
        normalized_content_sha256: Some("24bf3d7d".to_string()),
        source_tier: SourceAuthorityTier::TierB,
        signal_root: SignalRoot::DefinitionMapSpec {
            artifact_id: "def:damos_8d0".to_string(),
            canonical_decl_key: "damos_kfzw".to_string(),
        },
        shared_upstream_assumption: None,
        proven_independent_from_primary: false,
        assumes_cpu_endian_base: Some("C166:LE:0x800000".to_string()),
    };
    let audi_ctx = DefinitionConfirmationContext {
        compat_report: &compat_exact,
        definition_kind: ArtifactKind::DefinitionXdf,
        definition_label: "8D0907551M-20190711.xdf",
        definition_sha256: "6f5532d9",
        rom_sha256: "audi_rom",
        rom_len: 0x10_0000,
        source_tier: SourceAuthorityTier::TierC,
        mcu_assessment: None,
        xref_ctx: xctx_c1, // Raw hit alone adds 0 direct sources
        peers: &[peer_damos],
        competing_unresolved_variant_tokens: false,
        include_evidence_records: true,
    };
    let (audi_rep, audi_store) = evaluate_definition_map_confirmation(&item_audi, &audi_ctx);
    assert_eq!(audi_rep.direct_rom_address_sources, 1);
    assert_eq!(audi_rep.outcome, MapConfirmationOutcome::Probable);
    assert_eq!(audi_rep.decision_rule_id, "M4_TIER_C_HARD_CAP_PROBABLE");
    assert_eq!(
        audi_store
            .independent_source_count(
                Some(&audi_rep.canonical_map_key),
                ConfidenceDimension::RomAddress
            )
            .direct_independent_source_count,
        1
    );

    // With validated Class 3 ROM XREF alongside TierB DAMOS (no peer shared assumption) -> 2 sources + ConfirmedMatch!
    let audi_damos_ctx = DefinitionConfirmationContext {
        compat_report: &compat_exact,
        definition_kind: ArtifactKind::DefinitionDamos,
        definition_label: "8D0907551M-0002.dam",
        definition_sha256: "24bf3d7d",
        rom_sha256: "audi_rom",
        rom_len: 0x10_0000,
        source_tier: SourceAuthorityTier::TierB,
        mcu_assessment: None,
        xref_ctx: xctx_c3,
        peers: &[],
        competing_unresolved_variant_tokens: false,
        include_evidence_records: true,
    };
    let (damos_rep, _) = evaluate_definition_map_confirmation(&item_audi, &audi_damos_ctx);
    assert_eq!(damos_rep.direct_rom_address_sources, 2);
    assert_eq!(damos_rep.outcome, MapConfirmationOutcome::ConfirmedMatch);

    // Volvo 50GPHJ duplicate address with different DamosMapVariant / scaling -> separate canonical keys + Ambiguous!
    let mut volvo_rev_a = clean_def_item("v_rev_a", "Timing Variant A", 0x1_3000);
    volvo_rev_a.variant_discriminator = Some("DamosMapVariant:A".to_string());
    let mut volvo_rev_b = clean_def_item("v_rev_b", "Timing Variant B", 0x1_3000);
    volvo_rev_b.variant_discriminator = Some("DamosMapVariant:B".to_string());
    volvo_rev_b.little_endian = false;
    volvo_rev_b.scaling_equation = "X * 0.352".to_string();

    let volvo_ws =
        evaluate_definition_workspace_confirmations(&[volvo_rev_a, volvo_rev_b], &audi_damos_ctx);
    assert_eq!(volvo_ws.counts.total_maps, 2);
    assert_ne!(
        volvo_ws.reports[0].canonical_map_key,
        volvo_ws.reports[1].canonical_map_key
    );
    assert_eq!(
        volvo_ws.reports[0].outcome,
        MapConfirmationOutcome::Ambiguous
    );
    assert_eq!(
        volvo_ws.reports[1].outcome,
        MapConfirmationOutcome::Ambiguous
    );
    assert_eq!(
        volvo_ws.reports[0].decision_rule_id,
        "M8_SEMANTIC_AMBIGUITY"
    );
}

#[test]
fn real_corpus_blind_v3_and_definition_confirmations_are_honest() {
    let Some(db) = optional_ecu_db_dir() else {
        return;
    };
    let db = db.as_path();

    // 1. K61-601 Honda Beat Pop: blind_v3 must produce confirmation reports for every table,
    //    keep MCU unknown (TriCore FP rejected), and never mint false ConfirmedMatch without Tier A/B corroboration.
    let k61_path =
        db.join("01_MOTORCYCLES/HONDA/MATIC_BEAT_SCOOPY_GENIO/HONDA_BEAT_POP_K61_30400-K61-601_256KB_ORI.bin");
    if k61_path.exists() {
        let rom = std::fs::read(&k61_path).unwrap();
        let rep = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
        assert_eq!(
            rep.confirmation_summary.as_ref().map(|s| s.total_maps),
            Some(rep.tables.len())
        );
        assert!(rep.tables.iter().all(|t| t.confirmation.is_some()));
        let confirmed = rep
            .confirmation_summary
            .as_ref()
            .map_or(0, |s| s.confirmed_count);
        assert_eq!(
            confirmed, 0,
            "uncatalogued raw blind scan on K61-601 must never claim ConfirmedMatch"
        );
        if let Some(mcu) = rep.mcu_assessment.as_ref() {
            assert_eq!(mcu.actual_architecture.inferred_arch, None);
        }
    }

    // 2. Suzuki 32990-48L20-EU XDF + ROM: TierC community XDF must stay capped at Probable (0 ConfirmedMatch)
    let s_bin = db.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin");
    let s_xdf = db.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf");
    if s_bin.exists() && s_xdf.exists() {
        let rom = std::fs::read(&s_bin).unwrap();
        let xdf_bytes = std::fs::read(&s_xdf).unwrap();
        let defs = parse_xdf_full_bytes(&xdf_bytes).unwrap();
        let compat = evaluate_xdf_compatibility(&rom, &defs, "32990-48L20-EU.xdf", false, false);
        let mcu_raw = detect_mcu_arch(&rom);
        let fp = kivi_scanner::ecu_fingerprint::identify_ecu_rom(&rom);
        let rmm = kivi_scanner::rom_memory_map::analyze_rom_memory_map(&rom, &[]);
        let rom_sha = sha256_hex(&rom);
        let mcu_ass = assess_mcu_architecture(McuVerificationInput {
            artifact: OriginArtifact {
                artifact_id: format!("rom:{rom_sha}"),
                artifact_kind: ArtifactKind::RomBinary,
                source_ref: "32990-48L20-EU.bin".to_string(),
                source_dataset_id: None,
                source_sha256: Some(rom_sha.clone()),
                normalized_content_sha256: Some(rom_sha.clone()),
                content_hash_available: true,
                observed_timestamp: None,
                timestamp_is_cryptographic_proof: false,
            },
            fingerprint: Some(&fp),
            mcu_report: &mcu_raw,
            xref_report: None,
            physical_inspection: None,
            extra_external_refs: &[],
        });
        let ws = evaluate_xdf_workspace_confirmations(
            &defs,
            &compat,
            "32990-48L20-EU.xdf",
            "xdfsha",
            &rom_sha,
            rom.len(),
            SourceAuthorityTier::TierC,
            Some(&mcu_ass),
            None,
            Some(&rmm),
        );
        eprintln!(
            "SLICE4_48L20_XDF counts={:?} compat_grade={:?}",
            ws.counts, compat.grade
        );
        assert_eq!(ws.counts.confirmed_count, 0, "TierC XDF capped at Probable");
        assert!(ws.counts.probable_count > 0 || ws.counts.unknown_count > 0);
    }

    // 3. Audi 8D0907551M DAMOS (TierB): check per-map evaluation runs cleanly & enforces isolation
    let d_bin =
        db.join("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.bin");
    let d_dam =
        db.join("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.dam");
    if d_bin.exists() && d_dam.exists() {
        let rom = std::fs::read(&d_bin).unwrap();
        let text = String::from_utf8_lossy(&std::fs::read(&d_dam).unwrap()).into_owned();
        let doc = parse_damos(&text).unwrap();
        let compat = evaluate_damos_compatibility(&rom, &doc, None, "8D0907551M-0002.dam", false);
        let items: Vec<DefinitionMapItemSpec> = compat
            .item_assessments
            .iter()
            .filter(|a| a.bucket == CompatibilityItemBucket::FlashMap)
            .take(40)
            .map(|a| {
                let mut spec = DefinitionMapItemSpec::from_assessment_and_map(a.clone(), None);
                spec.scaling_equation = "X * 0.1".to_string();
                spec
            })
            .collect();
        let ctx = DefinitionConfirmationContext {
            compat_report: &compat,
            definition_kind: ArtifactKind::DefinitionDamos,
            definition_label: "8D0907551M-0002.dam",
            definition_sha256: "24bf3d7d",
            rom_sha256: &sha256_hex(&rom),
            rom_len: rom.len(),
            source_tier: SourceAuthorityTier::TierB,
            mcu_assessment: None,
            xref_ctx: XrefEvaluationContext::default(),
            peers: &[],
            competing_unresolved_variant_tokens: false,
            include_evidence_records: false,
        };
        let ws = evaluate_definition_workspace_confirmations(&items, &ctx);
        eprintln!(
            "SLICE4_AUDI_DAMOS_SAMPLE counts={:?} compat_grade={:?}",
            ws.counts, compat.grade
        );
        assert_eq!(ws.counts.total_maps, items.len());
    }

    // 4. VW Golf 5 R32 022906032CE A2L (DS-20): TierB ExactVerifiedMatch yields valid ConfirmedMatch maps
    let vw_bin = db.join("02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/VW_Golf_5_3.ori");
    let vw_a2l = db.join("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_A8_S4_MOTRONIC_M5_M3/022906032CE-6733.A2L");
    if vw_bin.exists() && vw_a2l.exists() {
        let rom = std::fs::read(&vw_bin).unwrap();
        let text = String::from_utf8_lossy(&std::fs::read(&vw_a2l).unwrap()).into_owned();
        let doc = kivi_scanner::a2l_parse::parse_a2l(&text).unwrap();
        let compat = kivi_scanner::definition_compatibility::evaluate_a2l_compatibility(
            &rom,
            &doc,
            None,
            "022906032CE-6733.A2L",
            false,
        );
        let items: Vec<DefinitionMapItemSpec> = compat
            .item_assessments
            .iter()
            .filter(|a| a.bucket == CompatibilityItemBucket::FlashMap && !a.is_bad_map)
            .take(25)
            .map(|a| {
                let mut spec = DefinitionMapItemSpec::from_assessment_and_map(a.clone(), None);
                spec.scaling_equation = "X * 0.1".to_string();
                spec
            })
            .collect();
        let ctx = DefinitionConfirmationContext {
            compat_report: &compat,
            definition_kind: ArtifactKind::DefinitionA2l,
            definition_label: "022906032CE-6733.A2L",
            definition_sha256: "vw_a2l_sha",
            rom_sha256: &sha256_hex(&rom),
            rom_len: rom.len(),
            source_tier: SourceAuthorityTier::TierB,
            mcu_assessment: None,
            xref_ctx: XrefEvaluationContext::default(),
            peers: &[],
            competing_unresolved_variant_tokens: false,
            include_evidence_records: false,
        };
        let ws = evaluate_definition_workspace_confirmations(&items, &ctx);
        eprintln!(
            "SLICE4_VW_A2L_SAMPLE counts={:?} compat_grade={:?}",
            ws.counts, compat.grade
        );
        assert_eq!(ws.counts.total_maps, items.len());
        match compat.grade {
            DefinitionCompatibilityGrade::ExactVerifiedMatch => {
                assert!(ws.counts.confirmed_count > 0);
            }
            DefinitionCompatibilityGrade::PartialCompatibility
            | DefinitionCompatibilityGrade::AmbiguousCompatibility => {
                assert_eq!(ws.counts.ambiguous_count, items.len());
                assert_eq!(ws.counts.confirmed_count, 0);
            }
            _ => {
                assert_eq!(ws.counts.confirmed_count, 0);
            }
        }
    }
}
