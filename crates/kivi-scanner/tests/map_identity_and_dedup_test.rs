use kivi_scanner::blind_automap::{BlindAxis, BlindTable, SuggestedScaling};
use kivi_scanner::blind_v3::{
    BlindAutoCoreReport, BlindV3Priors, BlindV3ScanOptions, BlindV3TableEntry,
};
use kivi_scanner::code_xref::CpuArch;
use kivi_scanner::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::map_classifier::{ClassificationStatus, MapClassification, SpecificityTier};
use kivi_scanner::map_identity::{
    analyze_candidate_relationships, build_canonical_map_identity, build_normalized_map_label,
    canonical_workspace_map_id, classify_candidate_pair, normalize_category_name,
    normalize_map_name_stem, CategorySource, MapRelationshipKind,
};
use kivi_scanner::rule_distiller::RulepackSummary;
use kivi_scanner::xdf_export::blind_v3_to_definitions;

fn sample_table(addr: usize, rows: usize, cols: usize, label: &str) -> BlindTable {
    BlindTable {
        address: addr,
        rows,
        cols,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: 100.0,
        raw_max: 2400.0,
        matrix: vec![vec![500.0; cols]; rows],
        x_axis: None,
        y_axis: None,
        suggested_scaling: SuggestedScaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 2,
            rationale: "raw".to_string(),
        },
        label: label.to_string(),
        is_signed: false,
        is_float: false,
        is_curve: rows == 1,
        detector_source: "blind_v3".to_string(),
        is_flat: false,
        quality_score: 0.9,
    }
}

fn sample_rom_with_ramp(size: usize, addr: usize, bytes_len: usize, seed: u16) -> Vec<u8> {
    let mut rom = vec![0xFFu8; size];
    for (idx, chunk) in rom[addr..addr + bytes_len].chunks_exact_mut(2).enumerate() {
        let v = seed.wrapping_add((idx as u16).wrapping_mul(17));
        chunk.copy_from_slice(&v.to_le_bytes());
    }
    rom
}

#[test]
fn h1_canonical_key_deterministic_and_base_address_normalizing() {
    let rom = sample_rom_with_ramp(0x20000, 0x1000, 128, 100);
    let t_file = sample_table(0x1000, 8, 8, "Spark Base");
    let t_cpu = sample_table(0x0800_1000, 8, 8, "Spark Base");

    let id_file_a = build_canonical_map_identity(&rom, None, None, None, Some("CAL"), &t_file, false, None);
    let id_file_b = build_canonical_map_identity(&rom, None, None, None, Some("CAL"), &t_file, false, None);
    let id_cpu = build_canonical_map_identity(
        &rom,
        None,
        None,
        Some(0x0800_0000),
        Some("CAL"),
        &t_cpu,
        false,
        None,
    );

    assert_eq!(id_file_a.canonical_key, id_file_b.canonical_key);
    assert_eq!(id_file_a.normalized_address, 0x1000);
    assert_eq!(id_cpu.normalized_address, 0x1000);
    assert_eq!(id_file_a.canonical_key, id_cpu.canonical_key);
}

#[test]
fn h1_distinct_keys_for_column_major_stride_endian_signed_float() {
    let rom = sample_rom_with_ramp(0x4000, 0x200, 256, 10);
    let base = sample_table(0x200, 8, 8, "Base");
    let mut strided = sample_table(0x200, 8, 8, "Strided");
    strided.major_stride_bits = 192;
    let mut big_end = sample_table(0x200, 8, 8, "BE");
    big_end.little_endian = false;
    let mut signed = sample_table(0x200, 8, 8, "Signed");
    signed.is_signed = true;
    let mut float_t = sample_table(0x200, 8, 8, "Float");
    float_t.cell_bits = 32;
    float_t.is_float = true;

    let keys = [
        build_canonical_map_identity(&rom, None, None, None, None, &base, false, None).canonical_key,
        build_canonical_map_identity(&rom, None, None, None, None, &base, true, None).canonical_key,
        build_canonical_map_identity(&rom, None, None, None, None, &strided, false, None).canonical_key,
        build_canonical_map_identity(&rom, None, None, None, None, &big_end, false, None).canonical_key,
        build_canonical_map_identity(&rom, None, None, None, None, &signed, false, None).canonical_key,
        build_canonical_map_identity(&rom, None, None, None, None, &float_t, false, None).canonical_key,
    ];
    let unique: std::collections::HashSet<&str> = keys.iter().map(String::as_str).collect();
    assert_eq!(unique.len(), 6);
}

#[test]
fn h1_exact_duplicate_and_same_map_different_name() {
    let rom = sample_rom_with_ramp(0x4000, 0x400, 128, 50);
    let t_a = sample_table(0x400, 8, 8, "Main Fuel Map @0x0400");
    let mut t_b = sample_table(0x400, 8, 8, "Main Fuel Map 2");
    t_b.detector_source = "blind_v2".to_string();
    let t_c = sample_table(0x400, 8, 8, "Ignition Timing Map");

    let cls_fuel = MapClassification {
        rule_id: "r_fuel".to_string(),
        role_name: "Main Fuel".to_string(),
        category: "Fuel".to_string(),
        is_proposal: true,
        status: ClassificationStatus::Matched,
        specificity_tier: SpecificityTier::EcuFamily,
        ..Default::default()
    };
    let cls_ign = MapClassification {
        rule_id: "r_ign".to_string(),
        role_name: "Base Spark Advance".to_string(),
        category: "Ignition".to_string(),
        is_proposal: true,
        status: ClassificationStatus::Matched,
        specificity_tier: SpecificityTier::EcuFamily,
        ..Default::default()
    };

    let id_a = build_canonical_map_identity(&rom, None, None, None, None, &t_a, false, Some(&cls_fuel));
    let id_b = build_canonical_map_identity(&rom, None, None, None, None, &t_b, false, Some(&cls_fuel));
    let id_c = build_canonical_map_identity(&rom, None, None, None, None, &t_c, false, Some(&cls_ign));

    let lbl_a = build_normalized_map_label(&id_a, &t_a, Some(&cls_fuel), None);
    let lbl_b = build_normalized_map_label(&id_b, &t_b, Some(&cls_fuel), None);
    let lbl_c = build_normalized_map_label(&id_c, &t_c, Some(&cls_ign), None);

    let dup = classify_candidate_pair(&id_a, Some(&lbl_a), &id_b, Some(&lbl_b));
    assert_eq!(dup.relationship, MapRelationshipKind::ExactDuplicate);

    let diff_name = classify_candidate_pair(&id_a, Some(&lbl_a), &id_c, Some(&lbl_c));
    assert_eq!(diff_name.relationship, MapRelationshipKind::SameMapDifferentName);
    assert!(diff_name.requires_human_review);
}

#[test]
fn h1_same_data_different_address_and_mirrored_copy_delta() {
    let mut rom = vec![0xFFu8; 0x20000];
    let payload: Vec<u8> = (0..64u16).flat_map(|i| (300 + i * 5).to_le_bytes()).collect();
    rom[0x1000..0x1080].copy_from_slice(&payload);
    rom[0x2200..0x2280].copy_from_slice(&payload);
    rom[0x11000..0x11080].copy_from_slice(&payload); // delta = 0x10000 power-of-two bank offset

    let id1 = build_canonical_map_identity(&rom, None, None, None, None, &sample_table(0x1000, 8, 8, "Map A"), false, None);
    let id2 = build_canonical_map_identity(&rom, None, None, None, None, &sample_table(0x2200, 8, 8, "Map B"), false, None);
    let id3 = build_canonical_map_identity(&rom, None, None, None, None, &sample_table(0x11000, 8, 8, "Map C"), false, None);

    assert_eq!(classify_candidate_pair(&id1, None, &id2, None).relationship, MapRelationshipKind::SameDataDifferentAddress);
    assert_eq!(classify_candidate_pair(&id1, None, &id3, None).relationship, MapRelationshipKind::MirroredOrCopyCandidate);
}

#[test]
fn h1_same_address_different_layout() {
    let rom = sample_rom_with_ramp(0x4000, 0x500, 128, 20);
    let t1 = sample_table(0x500, 8, 8, "A");
    let t2 = sample_table(0x500, 16, 4, "B");
    let id1 = build_canonical_map_identity(&rom, None, None, None, None, &t1, false, None);
    let id2 = build_canonical_map_identity(&rom, None, None, None, None, &t2, true, None);
    let rel = classify_candidate_pair(&id1, None, &id2, None);
    assert_eq!(rel.relationship, MapRelationshipKind::SameAddressDifferentLayout);
    assert!(rel.requires_human_review);
}

#[test]
fn h1_overlapping_candidate_and_possible_alias_phase_shift() {
    let rom = sample_rom_with_ramp(0x4000, 0x600, 256, 30);
    let id1 = build_canonical_map_identity(&rom, None, None, None, None, &sample_table(0x600, 8, 8, "A"), false, None);
    let id_phase = build_canonical_map_identity(&rom, None, None, None, None, &sample_table(0x602, 8, 8, "B"), false, None);
    let id_wide_overlap = build_canonical_map_identity(&rom, None, None, None, None, &sample_table(0x620, 8, 8, "C"), false, None);

    assert_eq!(classify_candidate_pair(&id1, None, &id_phase, None).relationship, MapRelationshipKind::PossibleAlias);
    assert_eq!(classify_candidate_pair(&id1, None, &id_wide_overlap, None).relationship, MapRelationshipKind::OverlappingCandidate);
}

#[test]
fn h1_same_name_different_map_and_axis_shared() {
    let mut rom = sample_rom_with_ramp(0x4000, 0x200, 128, 1);
    for (idx, chunk) in rom[0x800..0x880].chunks_exact_mut(2).enumerate() {
        chunk.copy_from_slice(&((2000 + idx * 31) as u16).to_le_bytes());
    }
    let ax = BlindAxis {
        address: 0x100,
        points: 8,
        is_16bit: true,
        little_endian: true,
        values: vec![1000.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0, 7000.0, 8000.0],
        suggested_name: String::new(),
        suggested_unit: String::new(),
        suggested_equation: String::new(),
        suggested_decimals: 0,
        suggested_values: Vec::new(),
    };
    let mut t1 = sample_table(0x200, 8, 8, "Spark Advance");
    t1.x_axis = Some(ax.clone());
    let mut t2 = sample_table(0x800, 8, 8, "Fuel Table");
    t2.x_axis = Some(ax);
    let t3 = sample_table(0x800, 8, 8, "Fuel Map");

    let cls1 = MapClassification {
        rule_id: "r1".to_string(),
        role_name: "Fuel Target".to_string(),
        category: "Fuel".to_string(),
        is_proposal: true,
        status: ClassificationStatus::Matched,
        specificity_tier: SpecificityTier::EcuFamily,
        ..Default::default()
    };

    let id1 = build_canonical_map_identity(&rom, None, None, None, None, &t1, false, None);
    let id2 = build_canonical_map_identity(&rom, None, None, None, None, &t2, false, None);
    assert_eq!(classify_candidate_pair(&id1, None, &id2, None).relationship, MapRelationshipKind::AxisShared);

    let t1_no_ax = sample_table(0x200, 8, 8, "Fuel Target");
    let id1_n = build_canonical_map_identity(&rom, None, None, None, None, &t1_no_ax, false, Some(&cls1));
    let id3_n = build_canonical_map_identity(&rom, None, None, None, None, &t3, false, Some(&cls1));
    let lbl1 = build_normalized_map_label(&id1_n, &t1_no_ax, Some(&cls1), None);
    let lbl3 = build_normalized_map_label(&id3_n, &t3, Some(&cls1), None);
    assert_eq!(classify_candidate_pair(&id1_n, Some(&lbl1), &id3_n, Some(&lbl3)).relationship, MapRelationshipKind::SameNameDifferentMap);
}

#[test]
fn h1_distinct_map_and_insufficient_evidence_empty_rom() {
    let mut rom = sample_rom_with_ramp(0x4000, 0x200, 128, 1);
    for (idx, chunk) in rom[0x1200..0x1280].chunks_exact_mut(2).enumerate() {
        chunk.copy_from_slice(&((5000 + idx * 13) as u16).to_le_bytes());
    }
    let id1 = build_canonical_map_identity(&rom, None, None, None, None, &sample_table(0x200, 8, 8, "A"), false, None);
    let id2 = build_canonical_map_identity(&rom, None, None, None, None, &sample_table(0x1200, 8, 8, "B"), false, None);
    assert_eq!(classify_candidate_pair(&id1, None, &id2, None).relationship, MapRelationshipKind::DistinctMap);

    let id_empty_a = build_canonical_map_identity(&[], None, None, None, None, &sample_table(0x200, 8, 8, "A"), false, None);
    let id_empty_b = build_canonical_map_identity(&[], None, None, None, None, &sample_table(0x1200, 8, 8, "B"), false, None);
    assert_eq!(classify_candidate_pair(&id_empty_a, None, &id_empty_b, None).relationship, MapRelationshipKind::InsufficientEvidence);
}

#[test]
fn h1_no_silent_candidate_deletion_preserves_raw_count() {
    let rom = sample_rom_with_ramp(0x4000, 0x300, 256, 15);
    let inputs = vec![
        sample_table(0x300, 8, 8, "Cand 1"),
        sample_table(0x300, 8, 8, "Cand 1"), // exact duplicate
        sample_table(0x302, 8, 8, "Cand 2"), // phase-shifted alias
    ];
    let ids: Vec<_> = inputs
        .iter()
        .map(|t| build_canonical_map_identity(&rom, None, None, None, None, t, false, None))
        .collect();
    let lbls: Vec<_> = inputs
        .iter()
        .zip(ids.iter())
        .map(|(t, id)| build_normalized_map_label(id, t, None, None))
        .collect();

    let (rels, summary) = analyze_candidate_relationships(&ids, &lbls);
    assert_eq!(summary.raw_candidate_count, 3);
    assert_eq!(summary.suppressed_count, 0);
    assert_eq!(ids.len(), 3);
    assert!(!rels.is_empty());
}

#[test]
fn h1_unknown_unclassified_isolation_and_generic_category_demotion() {
    let rom = sample_rom_with_ramp(0x4000, 0x300, 128, 1);
    let t = sample_table(0x300, 8, 8, "Map_0300");
    let id = build_canonical_map_identity(&rom, None, None, None, None, &t, false, None);

    let lbl_none = build_normalized_map_label(&id, &t, None, None);
    assert_eq!(lbl_none.semantic_category, "Unknown / Unclassified");
    assert_eq!(lbl_none.category_source, CategorySource::Unclassified);

    let generic_fuel = MapClassification {
        rule_id: "gen_fuel".to_string(),
        role_name: "Suspected Fuel".to_string(),
        category: "Fuel".to_string(),
        is_proposal: true,
        status: ClassificationStatus::Matched,
        specificity_tier: SpecificityTier::GenericFallback,
        ..Default::default()
    };
    let lbl_gen = build_normalized_map_label(&id, &t, Some(&generic_fuel), None);
    assert_eq!(lbl_gen.semantic_category, "Unknown / Unclassified");
    assert_eq!(lbl_gen.category_source, CategorySource::GenericRuleLabel);
    assert_eq!(normalize_category_name(""), "Unknown / Unclassified");
}

#[test]
fn h1_canonical_workspace_map_id_parity_for_path_a_xdf_and_blind_v3() {
    let id_col = canonical_workspace_map_id(0x4200, 8, 12, 16, true, false, false, true, 256, 16);
    assert_eq!(id_col, "blind_v3_004200_8x12_i16_be_cm_ms256_ns16");

    let mut tbl = sample_table(0x4200, 8, 12, "Strided Table");
    tbl.little_endian = false;
    tbl.is_signed = true;
    tbl.major_stride_bits = 256;
    tbl.minor_stride_bits = 16;

    let mut diag = kivi_scanner::structural_diagnostics::BlindStructureDiagnostics::default();
    diag.is_column_major = true;

    let entry = BlindV3TableEntry {
        table: tbl,
        classification: None,
        confirmation: None,
        structure_diagnostics: Some(diag),
        canonical_identity: None,
        normalized_label: None,
    };
    let defs = blind_v3_to_definitions("Test", &[entry], &[], &[], &[]);
    assert_eq!(defs.maps.len(), 1);
    assert_eq!(defs.maps[0].id, id_col);
    assert_eq!(defs.maps[0].origin.as_deref(), Some("blind_v3"));
    assert!(defs.maps[0].column_major);
}

#[test]
fn h1_name_stem_normalization_handles_prefixes_suffixes_and_aliases() {
    assert_eq!(normalize_map_name_stem("Main_IGN-Map_01 @0x4000"), "main ignition map");
    assert_eq!(normalize_map_name_stem("main ign map (8x8)"), "main ignition map");
    assert_eq!(normalize_map_name_stem("Unknown Map (0x1200)"), "unknown");
    assert_eq!(normalize_map_name_stem("Trq Limiter 2"), "torque limiter");

    // Touch BlindAutoCoreReport type construction cleanly to ensure default priors alignment
    let _report = BlindAutoCoreReport {
        priors: BlindV3Priors {
            fingerprint: EcuFingerprint {
                manufacturer: "Test".to_string(),
                family: "TestECU".to_string(),
                variant: None,
                cal_ids: Vec::new(),
                hw_numbers: Vec::new(),
                sw_numbers: Vec::new(),
                part_numbers: Vec::new(),
                confidence: 0.5,
                evidence: Vec::new(),
                identity_status: EcuIdentityStatus::Unknown,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
            arch: CpuArch::None,
            inferred_flash_base: 0,
            code_xref_count: 0,
            is_bike: false,
            prefer_little_endian: true,
            preferred_include_8bit: false,
            preferred_include_32bit: false,
            preferred_shapes: Vec::new(),
        },
        tables: Vec::new(),
        classified_count: 0,
        limiters: Vec::new(),
        dtc_tables: Vec::new(),
        rulepack: RulepackSummary {
            total_groups: 0,
            total_rules: 0,
            bundled_v3_rules: 0,
            custom_rules: 0,
            starter_rules: 0,
            group_names: Vec::new(),
            custom_rules_error: None,
        },
        mcu_assessment: None,
        confirmation_summary: None,
        relationships: Vec::new(),
        duplicate_summary: None,
    };
    let _ = BlindV3ScanOptions::default();

    assert_eq!(normalize_category_name("Curves & Compensation"), "Curves & Compensation");
    assert_eq!(normalize_category_name("Valvetrain & Exhaust"), "Valvetrain & Exhaust");
    assert_eq!(normalize_category_name("Engine Calibration"), "Engine Calibration");
    assert_eq!(normalize_category_name("VE / Volumetric"), "Airflow & Load");
}

#[test]
fn c03_byte_span_end_is_normalized_with_address() {
    // A CPU-addressed table (base subtract) and its file-offset twin must land
    // on the same span. Before the fix, `byte_span_end` was computed from the raw
    // CPU address, so the span was shifted up by `base` and the two never matched.
    let rom = sample_rom_with_ramp(0x200_000, 0x10_1000, 256, 7);
    let t_cpu = sample_table(0x0810_1000, 8, 8, "Twins");
    let t_file = sample_table(0x10_1000, 8, 8, "Twins");

    let id_cpu = build_canonical_map_identity(&rom, None, None, Some(0x0800_0000), None, &t_cpu, false, None);
    let id_file = build_canonical_map_identity(&rom, None, None, None, None, &t_file, false, None);

    assert_eq!(id_cpu.normalized_address, id_file.normalized_address);
    assert_eq!(
        id_cpu.byte_span_end, id_file.byte_span_end,
        "span end must live in the same coordinate space as normalized_address"
    );
    assert_eq!(id_cpu.byte_span_end, id_file.normalized_address + 8 * 8 * 2);
    assert!(
        id_cpu.raw_data_fingerprint.is_some(),
        "raw_data_fingerprint must slice using normalized_address, not raw CPU address"
    );
    assert_eq!(id_cpu.raw_data_fingerprint, id_file.raw_data_fingerprint);
}

#[test]
fn c01_analyze_relationships_preserves_distinct_labels_on_shared_canonical_key() {
    let rom = sample_rom_with_ramp(0x4000, 0x400, 128, 50);
    let t_fuel = sample_table(0x400, 8, 8, "Main Fuel Map");
    let t_ign = sample_table(0x400, 8, 8, "Base Spark Advance");

    let cls_fuel = MapClassification {
        rule_id: "r_fuel".to_string(),
        role_name: "Main Fuel".to_string(),
        category: "Fuel".to_string(),
        is_proposal: true,
        status: ClassificationStatus::Matched,
        specificity_tier: SpecificityTier::EcuFamily,
        ..Default::default()
    };
    let cls_ign = MapClassification {
        rule_id: "r_ign".to_string(),
        role_name: "Base Spark Advance".to_string(),
        category: "Ignition".to_string(),
        is_proposal: true,
        status: ClassificationStatus::Matched,
        specificity_tier: SpecificityTier::EcuFamily,
        ..Default::default()
    };

    let id_a = build_canonical_map_identity(&rom, None, None, None, None, &t_fuel, false, Some(&cls_fuel));
    let id_b = build_canonical_map_identity(&rom, None, None, None, None, &t_ign, false, Some(&cls_ign));
    assert_eq!(id_a.canonical_key, id_b.canonical_key);

    let lbl_a = build_normalized_map_label(&id_a, &t_fuel, Some(&cls_fuel), None);
    let lbl_b = build_normalized_map_label(&id_b, &t_ign, Some(&cls_ign), None);

    let (rels, summary) = analyze_candidate_relationships(&[id_a, id_b], &[lbl_a, lbl_b]);
    assert_eq!(summary.same_map_different_name_count, 1);
    assert!(rels.iter().any(|r| r.relationship == MapRelationshipKind::SameMapDifferentName));
}
