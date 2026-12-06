use std::collections::BTreeMap;

use kivi_core::types::{DType, Endian};
use kivi_defs::kivi_json::parse_kivi_json_maps;
use kivi_defs::model::{AxisProvenance, MapDef, Scaling};
use kivi_defs::xdf::parse_xdf_full_bytes;
use kivi_scanner::a2l_export::{
    build_ols_snapshot_loss_report, export_damos_unsupported_notice, export_draft_to_xdf,
    export_limited_a2l_draft,
};
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::blind_automap::{BlindAxis, BlindTable, SuggestedScaling};
use kivi_scanner::blind_v3::{
    blind_candidate_identity_key, BlindAutoCoreReport, BlindCandidateReviewDecision,
    BlindCandidateReviewRecord, BlindV3Priors, BlindV3TableEntry,
};
use kivi_scanner::code_xref::CpuArch;
use kivi_scanner::confidence_provenance::{
    sha256_hex, ConfidenceDimension, ConfidenceProfile, DimensionConfidence, EvidenceOrigin,
    EvidencePayloadDescriptor, EvidencePolarity, EvidenceRelation, EvidenceRecord, SignalRoot,
    SourceAuthorityTier, TechnicalReproducibility, VerificationStatus,
};
use kivi_scanner::definition_generator::{
    generate_definition_draft_from_blind_v3, sync_document_workspace_maps,
    validate_maturity_transition, DefinitionMaturityState, ExportLossSeverity,
    KiviNativeDefinitionDocument, MaturityTransitionBasis,
};
use kivi_scanner::definition_verifier::{
    apply_offline_verification, verify_definition_across_roms, verify_definition_document_offline,
    VerificationCheckKind,
};
use kivi_scanner::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::map_classifier::{ClassificationStatus, MapClassification, SpecificityTier};
use kivi_scanner::map_confirmation::{MapConfirmationOutcome, MapConfirmationReport};
use kivi_scanner::rule_distiller::RulepackSummary;
use kivi_scanner::structural_diagnostics::BlindStructureDiagnostics;
use kivi_scanner::telemetry_corroboration::{
    corroborate_definition_with_recorded_telemetry, TelemetryChannelSample,
    TelemetryCorroborationInput,
};

fn build_test_rom(size: usize) -> Vec<u8> {
    let mut rom = vec![0xFFu8; size];
    // X axis at 0x200: 8 u16 LE RPM values 1000..4500
    for i in 0..8usize {
        let v = (1000 + i * 500) as u16;
        let off = 0x200 + i * 2;
        rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    // Y axis at 0x240: 6 u16 LE Load values 20..120
    for i in 0..6usize {
        let v = (20 + i * 20) as u16;
        let off = 0x240 + i * 2;
        rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    // Smooth 6x8 u16 LE table at 0x1000 (96 bytes)
    for r in 0..6usize {
        for c in 0..8usize {
            let v = (200 + r * 35 + c * 22) as u16;
            let off = 0x1000 + (r * 8 + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    // Smooth 8-point f32 BE curve at 0x1400
    for i in 0..8usize {
        let val = 10.5f32 + (i as f32) * 1.25;
        let off = 0x1400 + i * 4;
        rom[off..off + 4].copy_from_slice(&val.to_be_bytes());
    }
    // Flat constant block at 0x1800
    for off in (0x1800..0x1840).step_by(2) {
        rom[off..off + 2].copy_from_slice(&1234u16.to_le_bytes());
    }
    rom
}

fn mk_table_with_axes(addr: usize, rows: usize, cols: usize, with_x: bool, with_y: bool) -> BlindTable {
    BlindTable {
        address: addr,
        rows,
        cols,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: 200.0,
        raw_max: 550.0,
        matrix: vec![vec![300.0; cols]; rows],
        x_axis: with_x.then(|| BlindAxis {
            address: 0x200,
            points: cols,
            is_16bit: true,
            little_endian: true,
            values: (0..cols).map(|i| 1000.0 + (i as f64) * 500.0).collect(),
            suggested_name: "Engine Speed".to_string(),
            suggested_unit: "RPM".to_string(),
            suggested_equation: "X * 1.0".to_string(),
            suggested_decimals: 0,
            suggested_values: Vec::new(),
        }),
        y_axis: with_y.then(|| BlindAxis {
            address: 0x240,
            points: rows,
            is_16bit: true,
            little_endian: true,
            values: (0..rows).map(|i| 20.0 + (i as f64) * 20.0).collect(),
            suggested_name: "Load".to_string(),
            suggested_unit: "%".to_string(),
            suggested_equation: "X * 1.0".to_string(),
            suggested_decimals: 1,
            suggested_values: Vec::new(),
        }),
        suggested_scaling: SuggestedScaling {
            equation: "X * 0.1".to_string(),
            unit: "deg".to_string(),
            decimals: 1,
            rationale: "Range heuristic".to_string(),
        },
        label: format!("Table @0x{addr:04X}"),
        is_signed: false,
        is_float: false,
        is_curve: rows == 1,
        detector_source: "blind_v3".to_string(),
        is_flat: false,
        quality_score: 0.92,
    }
}

fn mk_core_report(tables: Vec<BlindV3TableEntry>) -> BlindAutoCoreReport {
    BlindAutoCoreReport {
        priors: BlindV3Priors {
            fingerprint: EcuFingerprint {
                manufacturer: "TestOEM".to_string(),
                family: "Bosch ME7".to_string(),
                variant: None,
                cal_ids: Vec::new(),
                hw_numbers: Vec::new(),
                sw_numbers: Vec::new(),
                part_numbers: Vec::new(),
                confidence: 0.6,
                evidence: Vec::new(),
                identity_status: EcuIdentityStatus::Tentative,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
            arch: CpuArch::C166,
            inferred_flash_base: 0,
            code_xref_count: 10,
            is_bike: false,
            prefer_little_endian: true,
            preferred_include_8bit: false,
            preferred_include_32bit: false,
            preferred_shapes: vec![(6, 8)],
        },
        tables,
        classified_count: 0,
        limiters: Vec::new(),
        dtc_tables: Vec::new(),
        rulepack: RulepackSummary {
            total_groups: 1,
            total_rules: 1,
            bundled_v3_rules: 1,
            custom_rules: 0,
            starter_rules: 0,
            group_names: vec!["Test".to_string()],
            custom_rules_error: None,
        },
        mcu_assessment: None,
        confirmation_summary: None,
        relationships: Vec::new(),
        duplicate_summary: None,
    }
}

fn mk_evidence(id: &str, tier: SourceAuthorityTier, root: SignalRoot, relations: Vec<EvidenceRelation>) -> EvidenceRecord {
    let payload = EvidencePayloadDescriptor {
        dimension: ConfidenceDimension::RomAddress,
        polarity: EvidencePolarity::Supports,
        addr_range: Some((0x1000, 0x1060)),
        rows_cols: Some((6, 8)),
        layout_tag: Some("row_major".to_string()),
        axis_tag: None,
        dtype: Some(DType::U16),
        endian: Some(Endian::Little),
        signed_tag: Some(false),
        equation: None,
        unit: None,
        semantic_label: Some("Spark".to_string()),
        extra_detail: None,
    };
    EvidenceRecord {
        evidence_id: id.to_string(),
        evidence_type: "test".to_string(),
        producer_id: "test_prod".to_string(),
        canonical_artifact_digest: "art_sha".to_string(),
        canonical_target_key: "cmap:test".to_string(),
        normalized_payload_digest: payload.digest(),
        dimension: ConfidenceDimension::RomAddress,
        polarity: EvidencePolarity::Supports,
        source_tier: tier,
        reproducibility: TechnicalReproducibility::DeterministicStructural,
        origin: EvidenceOrigin::AutoInferred,
        origin_artifact_id: "art".to_string(),
        source_ref: "src".to_string(),
        ecu_rom_ref: None,
        definition_ref: None,
        verification_method: "test".to_string(),
        verification_status: VerificationStatus::CheckedValid,
        signal_roots: vec![root],
        relations,
        derived_only: false,
        max_cap: DimensionConfidence::Verified,
        summary: "evidence".to_string(),
        contradictions: Vec::new(),
        duplicate_aliases: Vec::new(),
        provenance_complete: true,
        benchmark_or_test_ref: None,
    }
}

#[test]
fn h2_01_maturity_fsm_forbids_non_oem_promotion_to_oem_authenticated() {
    let blocked_bases = [
        MaturityTransitionBasis::HeuristicScan,
        MaturityTransitionBasis::StructuralVerification,
        MaturityTransitionBasis::CrossRomVerification,
        MaturityTransitionBasis::RecordedReadOnlyTelemetry,
        MaturityTransitionBasis::ManualUserReview,
        MaturityTransitionBasis::ConflictOrRejection,
    ];
    let from_states = [
        DefinitionMaturityState::RawCandidate,
        DefinitionMaturityState::UnverifiedDraft,
        DefinitionMaturityState::StructurallyVerified,
        DefinitionMaturityState::CrossRomCorroborated,
        DefinitionMaturityState::LiveReadOnlyCorroborated,
        DefinitionMaturityState::UserReviewedDraft,
    ];
    for &from in &from_states {
        for &basis in &blocked_bases {
            assert!(
                validate_maturity_transition(from, DefinitionMaturityState::OemAuthenticated, basis).is_err(),
                "{from:?} must not promote to OemAuthenticated via {basis:?}"
            );
        }
        assert_eq!(
            validate_maturity_transition(
                from,
                DefinitionMaturityState::OemAuthenticated,
                MaturityTransitionBasis::OemAuthoritativeReference
            )
            .unwrap(),
            DefinitionMaturityState::OemAuthenticated
        );
    }
}

#[test]
fn h2_02_all_eight_maturity_states_serialize_snake_case() {
    let states = [
        (DefinitionMaturityState::RawCandidate, "\"raw_candidate\""),
        (DefinitionMaturityState::UnverifiedDraft, "\"unverified_draft\""),
        (DefinitionMaturityState::StructurallyVerified, "\"structurally_verified\""),
        (DefinitionMaturityState::CrossRomCorroborated, "\"cross_rom_corroborated\""),
        (DefinitionMaturityState::LiveReadOnlyCorroborated, "\"live_read_only_corroborated\""),
        (DefinitionMaturityState::UserReviewedDraft, "\"user_reviewed_draft\""),
        (DefinitionMaturityState::OemAuthenticated, "\"oem_authenticated\""),
        (DefinitionMaturityState::RejectedOrConflicting, "\"rejected_or_conflicting\""),
    ];
    for (s, expected) in states {
        assert_eq!(serde_json::to_string(&s).unwrap(), expected);
    }
}

#[test]
fn h2_03_uncorroborated_units_remain_none_and_scaling_defaults_raw() {
    let rom = build_test_rom(0x2000);
    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, true),
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);

    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], Some("Uncorroborated"));
    assert_eq!(doc.maps.len(), 1);
    let d = &doc.maps[0];
    assert_eq!(d.scaling_inference.equation, "X");
    assert_eq!(d.scaling_inference.unit, None);
    assert!(!d.scaling_inference.is_corroborated);
    assert_eq!(d.map_def.scaling.equation, "X");
    assert_eq!(d.map_def.scaling.unit, "");
    assert_eq!(d.x_axis_inference.as_ref().unwrap().unit, None);
    assert_eq!(d.y_axis_inference.as_ref().unwrap().unit, None);
    assert!(d.x_axis_inference.as_ref().unwrap().is_monotonic_increasing);
}

#[test]
fn h2_04_scaling_alternatives_attach_heuristic_and_rulepack_proposals() {
    let rom = build_test_rom(0x2000);
    let cls = MapClassification {
        rule_id: "ign_main".to_string(),
        role_name: "Main Ignition Advance".to_string(),
        category: "Ignition".to_string(),
        unit: "deg BTDC".to_string(),
        equation: "X * 0.75 - 23.25".to_string(),
        factor: 0.75,
        offset: -23.25,
        decimals: 2,
        is_proposal: true,
        status: ClassificationStatus::Matched,
        specificity_tier: SpecificityTier::EcuFamily,
        ..Default::default()
    };
    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, false),
        classification: Some(cls),
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);

    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    let alts = &doc.maps[0].scaling_inference.alternatives;
    assert_eq!(alts.len(), 2);
    assert!(alts.iter().any(|a| a.source.contains("rulepack:ign_main") && a.unit.as_deref() == Some("deg BTDC")));
    assert!(alts.iter().any(|a| a.source == "blind_range_heuristic"));
    assert_eq!(doc.maps[0].scaling_inference.unit, None);
}

#[test]
fn h2_05_unknown_and_conflicting_classifications_isolate_in_unknown_unclassified() {
    let rom = build_test_rom(0x2000);
    let conflict_cls = MapClassification {
        rule_id: "amb".to_string(),
        role_name: "Fuel vs Boost".to_string(),
        category: "Fuel".to_string(),
        is_proposal: false,
        status: ClassificationStatus::Conflict,
        conflicts: vec!["Axis unit mismatch".to_string()],
        competing_rule_ids: vec!["r1".to_string(), "r2".to_string()],
        ..Default::default()
    };
    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, false, false),
        classification: Some(conflict_cls),
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);

    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    let d = &doc.maps[0];
    assert_eq!(d.semantic_hypothesis.category, "Unknown / Unclassified");
    assert!(d.semantic_hypothesis.has_conflict);
    assert_eq!(d.maturity, DefinitionMaturityState::RejectedOrConflicting);
}

#[test]
fn h2_06_manual_review_confirmed_vs_rejected_and_contradiction_preservation() {
    let rom = build_test_rom(0x2000);
    let sha = sha256_hex(&rom);
    let tbl_ok = mk_table_with_axes(0x1000, 6, 8, true, true);
    let mut tbl_contra = mk_table_with_axes(0x1400, 1, 8, false, false);
    tbl_contra.cell_bits = 32;
    tbl_contra.is_float = true;
    tbl_contra.little_endian = false;

    let mut conf = MapConfirmationReport {
        map_id: "m".to_string(),
        map_name: "c".to_string(),
        canonical_map_key: "ck".to_string(),
        address: 0x1400,
        rows: 1,
        cols: 8,
        outcome: MapConfirmationOutcome::Contradicted,
        decision_rule_id: "L2".to_string(),
        rationale: "Structural gate failed".to_string(),
        source_tier: SourceAuthorityTier::TierC,
        layer1_workspace_gate_ok: true,
        layer2_structural_gate_ok: false,
        layer3_semantic_gate_ok: false,
        direct_rom_address_sources: 0,
        conflicting_dimensions: vec![ConfidenceDimension::DataLayout],
        xref_evidence: None,
        confidence_profile: ConfidenceProfile {
            contract_version: 1,
            target_key: "ck".to_string(),
            dimensions: BTreeMap::new(),
        },
        evidence_records: Vec::new(),
    };
    conf.layer2_structural_gate_ok = false;

    let report = mk_core_report(vec![
        BlindV3TableEntry {
            table: tbl_ok.clone(),
            classification: None,
            confirmation: None,
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
        },
        BlindV3TableEntry {
            table: tbl_contra.clone(),
            classification: None,
            confirmation: Some(conf),
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
        },
    ]);

    let reviews = vec![
        BlindCandidateReviewRecord {
            key: blind_candidate_identity_key(tbl_ok.address, tbl_ok.rows, tbl_ok.cols, 16, true, false, false, &sha),
            address: tbl_ok.address,
            rows: tbl_ok.rows,
            cols: tbl_ok.cols,
            cell_bits: 16,
            little_endian: true,
            is_signed: false,
            is_float: false,
            rom_sha256: sha.clone(),
            note: Some("Verified against bench trace".to_string()),
            decision: BlindCandidateReviewDecision::Confirmed,
            origin: EvidenceOrigin::ManualReviewed,
            reviewed_at_ms: 100,
        },
        BlindCandidateReviewRecord {
            key: blind_candidate_identity_key(tbl_contra.address, tbl_contra.rows, tbl_contra.cols, 32, false, false, true, &sha),
            address: tbl_contra.address,
            rows: tbl_contra.rows,
            cols: tbl_contra.cols,
            cell_bits: 32,
            little_endian: false,
            is_signed: false,
            is_float: true,
            rom_sha256: sha.clone(),
            note: None,
            decision: BlindCandidateReviewDecision::Confirmed,
            origin: EvidenceOrigin::ManualReviewed,
            reviewed_at_ms: 100,
        },
    ];

    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &reviews, None);
    assert_eq!(doc.maps[0].maturity, DefinitionMaturityState::UserReviewedDraft);
    assert_eq!(doc.maps[0].user_notes.as_deref(), Some("Verified against bench trace"));
    assert_eq!(doc.maps[1].maturity, DefinitionMaturityState::RejectedOrConflicting);
}

#[test]
fn h2_07_native_kivi_json_v2_lossless_roundtrip_and_multi_schema_parser() {
    let rom = build_test_rom(0x2000);
    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, true),
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);

    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], Some("Lossless Pack"));
    let json = serde_json::to_string_pretty(&doc).unwrap();
    assert!(json.contains("\"schemaVersion\": 2"));
    let restored: KiviNativeDefinitionDocument = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, doc);

    let parsed_ws = parse_kivi_json_maps(&json).unwrap();
    assert_eq!(parsed_ws.len(), 1);
    assert_eq!(parsed_ws[0].address, 0x1000);

    let v1_json = serde_json::to_string(&serde_json::json!({ "version": 1, "maps": parsed_ws })).unwrap();
    assert_eq!(parse_kivi_json_maps(&v1_json).unwrap().len(), 1);

    let bare_json = serde_json::to_string(&parsed_ws).unwrap();
    assert_eq!(parse_kivi_json_maps(&bare_json).unwrap().len(), 1);
}

#[test]
fn h2_08_limited_a2l_draft_roundtrips_cleanly_through_parse_a2l() {
    let rom = build_test_rom(0x2000);
    let mut diag_cm = BlindStructureDiagnostics::default();
    diag_cm.is_column_major = true;

    let t_both_axes = mk_table_with_axes(0x1000, 6, 8, true, true);
    let t_y_only_cm = mk_table_with_axes(0x1000, 6, 8, false, true);
    let mut t_curve = mk_table_with_axes(0x1400, 1, 8, true, false);
    t_curve.cell_bits = 32;
    t_curve.is_float = true;
    t_curve.little_endian = false;
    let t_no_axes = mk_table_with_axes(0x1800, 4, 4, false, false);
    let t_scalar = mk_table_with_axes(0x1820, 1, 1, false, false);

    let report = mk_core_report(vec![
        BlindV3TableEntry { table: t_both_axes, classification: None, confirmation: None, structure_diagnostics: None, canonical_identity: None, normalized_label: None },
        BlindV3TableEntry { table: t_y_only_cm, classification: None, confirmation: None, structure_diagnostics: Some(diag_cm), canonical_identity: None, normalized_label: None },
        BlindV3TableEntry { table: t_curve, classification: None, confirmation: None, structure_diagnostics: None, canonical_identity: None, normalized_label: None },
        BlindV3TableEntry { table: t_no_axes, classification: None, confirmation: None, structure_diagnostics: None, canonical_identity: None, normalized_label: None },
        BlindV3TableEntry { table: t_scalar, classification: None, confirmation: None, structure_diagnostics: None, canonical_identity: None, normalized_label: None },
    ]);

    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], Some("A2L Roundtrip Pack"));
    let (a2l_text, loss_report) = export_limited_a2l_draft(&doc);
    assert!(!loss_report.is_lossless);
    assert_eq!(loss_report.exported_map_count, 5);
    assert!(loss_report.items.iter().any(|i| i.code == "limited_a2l_draft_only"));

    let parsed = parse_a2l(&a2l_text).expect("generated A2L draft must parse cleanly");
    assert_eq!(parsed.characteristics.len(), 5);
    let defs = parsed.to_definitions(None);
    assert_eq!(defs.maps.len(), 4);
    assert_eq!(defs.constants.len(), 1);
    assert!(defs.maps.iter().any(|m| m.column_major && m.rows == 6 && m.cols == 8));
    assert!(defs.maps.iter().any(|m| m.rows == 4 && m.cols == 4));
    assert_eq!(defs.maps[0].x_axis.as_ref().unwrap().provenance, AxisProvenance::RomBacked);
    assert_eq!(defs.maps[1].x_axis.as_ref().unwrap().provenance, AxisProvenance::Missing);
    assert_eq!(defs.maps[1].y_axis.as_ref().unwrap().provenance, AxisProvenance::RomBacked);
}

#[test]
fn h2_09_xdf_generation_and_loss_report_roundtrip() {
    let rom = build_test_rom(0x2000);
    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, true),
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);
    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], Some("XDF Draft"));
    let (xdf_xml, loss) = export_draft_to_xdf(&doc, &[]);
    assert_eq!(loss.target_format, "xdf");
    assert!(!loss.is_lossless);
    let parsed = parse_xdf_full_bytes(xdf_xml.as_bytes()).expect("XDF XML must parse");
    assert_eq!(parsed.maps.len(), 1);
    assert_eq!(parsed.maps[0].address, 0x1000);
}

#[test]
fn h2_10_damos_unsupported_and_ols_snapshot_map_omission_notices() {
    let rom = build_test_rom(0x2000);
    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, true),
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);
    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);

    let dam = export_damos_unsupported_notice(&doc);
    assert_eq!(dam.target_format, "damos");
    assert_eq!(dam.exported_map_count, 0);
    assert_eq!(dam.items[0].severity, ExportLossSeverity::Unsupported);

    let ols = build_ols_snapshot_loss_report(&doc);
    assert_eq!(ols.target_format, "ols");
    assert_eq!(ols.items[0].severity, ExportLossSeverity::Warning);
    assert_eq!(ols.dropped_or_downgraded_count, 1);
}

#[test]
fn h2_11_d1_structural_verifier_catches_oob_map_oob_axis_and_nan_float() {
    let mut rom = build_test_rom(0x2000);
    rom[0x1400..0x1404].copy_from_slice(&f32::NAN.to_be_bytes());
    let mut report = mk_core_report(vec![
        BlindV3TableEntry {
            table: mk_table_with_axes(0x1000, 6, 8, true, true),
            classification: None,
            confirmation: None,
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
        },
        BlindV3TableEntry {
            table: mk_table_with_axes(0x1FC0, 8, 8, false, false),
            classification: None,
            confirmation: None,
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
        },
    ]);
    report.tables[0].table.x_axis.as_mut().unwrap().address = 0x1FF8; // OOB axis

    let mut doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    let mut nan_entry = doc.maps[0].clone();
    nan_entry.canonical_identity.canonical_key = "cmap:nan".to_string();
    nan_entry.map_def.id = "nan_curve".to_string();
    nan_entry.map_def.address = 0x1400;
    nan_entry.map_def.rows = 1;
    nan_entry.map_def.cols = 4;
    nan_entry.map_def.dtype = DType::F32;
    nan_entry.map_def.endian = Endian::Big;
    nan_entry.map_def.x_axis = None;
    nan_entry.map_def.y_axis = None;
    doc.maps.push(nan_entry);
    sync_document_workspace_maps(&mut doc);

    let v = verify_definition_document_offline(&doc, &rom);
    assert!(!v.passed);
    assert!(v.error_count >= 3);
    assert!(v.issues.iter().any(|i| i.code == "x_axis_bounds_or_decode_error"));
    assert!(v.issues.iter().any(|i| i.code == "structural_decode_or_bounds_error"));
}

#[test]
fn h2_12_d1_structural_verifier_warns_on_constant_flat_surface_and_promotes_valid_draft() {
    let rom = build_test_rom(0x2000);
    let report = mk_core_report(vec![
        BlindV3TableEntry {
            table: mk_table_with_axes(0x1000, 6, 8, true, true),
            classification: None,
            confirmation: None,
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
        },
        BlindV3TableEntry {
            table: mk_table_with_axes(0x1800, 4, 4, false, false),
            classification: None,
            confirmation: None,
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
        },
    ]);
    let mut doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    let res = apply_offline_verification(&mut doc, &rom);
    assert!(res.passed);
    assert_eq!(doc.maps[0].maturity, DefinitionMaturityState::StructurallyVerified);
    assert!(res.issues.iter().any(|i| i.code == "constant_flat_surface"));
}

#[test]
fn h2_13_d2_cross_rom_verification_corroborates_compatible_peer_and_flags_oob_peer() {
    let rom = build_test_rom(0x2000);
    let mut peer_ok = build_test_rom(0x2000);
    peer_ok[0x1000..0x1002].copy_from_slice(&205u16.to_le_bytes());
    let peer_small = vec![0u8; 0x800];

    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, true),
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);
    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);

    let ok_cross = verify_definition_across_roms(&doc, &rom, &[("peer_ok", &peer_ok)]);
    assert_eq!(ok_cross.corroborated_map_ids.len(), 1);
    assert!(ok_cross.checks[0].bounds_ok && ok_cross.checks[0].axis_monotonic_ok);

    let mixed_cross = verify_definition_across_roms(&doc, &rom, &[("peer_ok", &peer_ok), ("peer_small", &peer_small)]);
    assert_eq!(mixed_cross.corroborated_map_ids.len(), 0);
}

#[test]
fn h2_14_d3_plausibility_allows_unit_none_and_flags_non_monotonic_axis_or_outlier() {
    let mut rom = build_test_rom(0x2000);
    rom[0x204..0x206].copy_from_slice(&50u16.to_le_bytes()); // break monotonicity in x axis

    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, true),
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);
    let mut doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    let v_none = verify_definition_document_offline(&doc, &rom);
    assert!(v_none.issues.iter().any(|i| i.code == "x_axis_non_monotonic"));
    assert!(!v_none.issues.iter().any(|i| i.code == "corroborated_unit_range_outlier"));

    // Explicit corroborated outlier unit must trigger plausibility warning
    doc.maps[0].scaling_inference.unit = Some("degC".to_string());
    doc.maps[0].scaling_inference.equation = "X * 100".to_string();
    sync_document_workspace_maps(&mut doc);
    let v_out = verify_definition_document_offline(&doc, &rom);
    assert!(v_out.issues.iter().any(|i| i.code == "corroborated_unit_range_outlier"));
}

#[test]
fn h2_15_d4_anti_circularity_blocks_unfounded_oem_authenticated_and_circular_ancestry() {
    let rom = build_test_rom(0x2000);
    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, true),
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);
    let mut doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    doc.maps[0].maturity = DefinitionMaturityState::OemAuthenticated;
    doc.maps[0].evidence_records.push(mk_evidence(
        "e_self",
        SourceAuthorityTier::TierC,
        SignalRoot::RomByteSpan {
            artifact_id: "rom".to_string(),
            start: 0x1000,
            end: 0x1060,
            tag: "heuristic".to_string(),
        },
        vec![EvidenceRelation::DerivedFrom {
            parent_evidence_id: "e_self".to_string(),
        }],
    ));

    let v = verify_definition_document_offline(&doc, &rom);
    assert!(!v.passed);
    assert!(v.issues.iter().any(|i| i.code == "unfounded_oem_authenticated_claim"));
    assert!(v.issues.iter().any(|i| i.code == "circular_evidence_ancestry"));
    assert!(v.issues.iter().all(|i| i.kind == VerificationCheckKind::AntiCircularity || i.kind == VerificationCheckKind::Structural));
}

#[test]
fn h2_16_d4_anti_circularity_blocks_telemetry_claim_without_recorded_channel_root() {
    let rom = build_test_rom(0x2000);
    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, true),
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);
    let mut doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    doc.maps[0].maturity = DefinitionMaturityState::LiveReadOnlyCorroborated;

    let v = verify_definition_document_offline(&doc, &rom);
    assert!(!v.passed);
    assert!(v.issues.iter().any(|i| i.code == "missing_telemetry_evidence_root"));
}

#[test]
fn h2_17_read_only_telemetry_corroboration_emits_signal_root_and_caps_at_live_read_only() {
    let rom = build_test_rom(0x2000);
    let rom_before = rom.clone();
    let report = mk_core_report(vec![BlindV3TableEntry {
        table: mk_table_with_axes(0x1000, 6, 8, true, true),
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    }]);
    let mut doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    let _ = apply_offline_verification(&mut doc, &rom);
    assert_eq!(doc.maps[0].maturity, DefinitionMaturityState::StructurallyVerified);

    let telemetry = vec![TelemetryCorroborationInput {
        log_id: "dyno_pull_01".to_string(),
        recorded_at_ms: Some(1_700_000_000),
        channels: vec![TelemetryChannelSample {
            channel_name: "Engine_RPM".to_string(),
            unit: Some("rpm".to_string()),
            min_value: 1100.0,
            max_value: 4400.0,
            sample_count: 150,
        }],
    }];
    let rep = corroborate_definition_with_recorded_telemetry(&mut doc, &rom, &telemetry);
    assert_eq!(rep.matched_map_count, 1);
    assert_eq!(rep.promoted_map_count, 1);
    assert_eq!(doc.maps[0].maturity, DefinitionMaturityState::LiveReadOnlyCorroborated);
    assert!(doc.maps[0].evidence_records.iter().any(|ev| ev.signal_roots.iter().any(|r| matches!(r, SignalRoot::RecordedTelemetryChannel { log_id, signal } if log_id == "dyno_pull_01" && signal == "Engine_RPM"))));

    // Must now pass D4 anti-circularity verification
    let v = verify_definition_document_offline(&doc, &rom);
    assert!(v.passed);
    assert_ne!(doc.maps[0].maturity, DefinitionMaturityState::OemAuthenticated);
    assert_eq!(rom, rom_before);
}

#[test]
fn h2_18_read_only_telemetry_does_not_unblock_rejected_or_mutate_on_low_samples() {
    let rom = build_test_rom(0x2000);
    let report = mk_core_report(vec![
        BlindV3TableEntry {
            table: mk_table_with_axes(0x1000, 6, 8, true, true),
            classification: None,
            confirmation: None,
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
        },
        BlindV3TableEntry {
            table: mk_table_with_axes(0x1800, 4, 4, false, false),
            classification: None,
            confirmation: None,
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
        },
    ]);
    let mut doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    doc.maps[0].maturity = DefinitionMaturityState::RejectedOrConflicting;

    let telemetry = vec![TelemetryCorroborationInput {
        log_id: "too_few".to_string(),
        recorded_at_ms: None,
        channels: vec![TelemetryChannelSample {
            channel_name: "Engine_RPM".to_string(),
            unit: Some("rpm".to_string()),
            min_value: 1000.0,
            max_value: 4500.0,
            sample_count: 2, // below MIN_CORROBORATING_SAMPLES = 5
        }],
    }];
    let rep = corroborate_definition_with_recorded_telemetry(&mut doc, &rom, &telemetry);
    assert_eq!(rep.matched_map_count, 0);
    assert_eq!(doc.maps[0].maturity, DefinitionMaturityState::RejectedOrConflicting);
}

#[test]
fn h2_19_a2l_export_column_dir_and_stride_loss_disclosure() {
    let rom = build_test_rom(0x2000);
    let mut tbl = mk_table_with_axes(0x1000, 6, 8, true, true);
    tbl.major_stride_bits = 160;
    let mut diag = BlindStructureDiagnostics::default();
    diag.is_column_major = true;

    let report = mk_core_report(vec![BlindV3TableEntry {
        table: tbl,
        classification: None,
        confirmation: None,
        structure_diagnostics: Some(diag),
        canonical_identity: None,
        normalized_label: None,
    }]);
    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    let (a2l, loss) = export_limited_a2l_draft(&doc);
    assert!(a2l.contains("COLUMN_DIR"));
    assert!(loss
        .items
        .iter()
        .any(|i| i.code == "dropped_non_zero_bit_strides" && i.severity == ExportLossSeverity::Warning));
    assert!(parse_a2l(&a2l).is_ok());
}

#[test]
fn h2_20_duplicate_candidates_preserved_with_linked_canonical_ids_in_generated_draft() {
    let rom = build_test_rom(0x2000);
    let t1 = mk_table_with_axes(0x1000, 6, 8, true, true);
    let mut t2 = mk_table_with_axes(0x1000, 6, 8, true, true);
    t2.detector_source = "blind_v2".to_string();

    let mut report = mk_core_report(vec![
        BlindV3TableEntry { table: t1, classification: None, confirmation: None, structure_diagnostics: None, canonical_identity: None, normalized_label: None },
        BlindV3TableEntry { table: t2, classification: None, confirmation: None, structure_diagnostics: None, canonical_identity: None, normalized_label: None },
    ]);
    report.tables[0].table.label = "Spark A".to_string();
    report.tables[1].table.label = "Fuel B".to_string();

    let doc = generate_definition_draft_from_blind_v3(&report, &rom, &[], None);
    assert_eq!(doc.maps.len(), 2);
    assert_eq!(doc.maps[0].map_def.name, doc.maps[0].normalized_label.normalized_display_name);
    let _: MapDef = doc.workspace_maps[0].clone();
    let _: Scaling = doc.workspace_maps[0].scaling.clone();
}
