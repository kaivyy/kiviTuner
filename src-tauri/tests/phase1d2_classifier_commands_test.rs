//! Phase 1D.2 — Application-level command parity & custom rulepack validation tests.

use kivi_scanner::blind_automap::{BlindAxis, BlindTable, SuggestedScaling};
use kivi_scanner::map_classifier::{
    ClassificationProposal, ClassificationStatus, ConditionGroup, IdentityRequirement,
    MapClassifierDb, MapCondition, MapRule, RuleGroup, SignatureMatchMode, SignatureSpec,
    SpecificityTier,
};
use kivituner::commands::{
    classify_blind_tables_inner, summarize_rulepack_at, train_blind_rules_from_defs_inner,
    TrainRulesPairInput,
};

fn sample_table(addr: usize) -> BlindTable {
    BlindTable {
        address: addr,
        rows: 8,
        cols: 8,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 16,
        minor_stride_bits: 16,
        raw_min: 100.0,
        raw_max: 800.0,
        matrix: vec![vec![100.0, 400.0], vec![600.0, 800.0]],
        x_axis: Some(BlindAxis {
            address: addr.saturating_sub(0x40),
            points: 8,
            is_16bit: true,
            little_endian: true,
            values: vec![1000.0, 2000.0, 4000.0, 6000.0, 8000.0, 9500.0, 11000.0, 12000.0],
            suggested_name: "RPM".to_string(),
            suggested_unit: "RPM".to_string(),
            suggested_equation: "X".to_string(),
            suggested_decimals: 0,
            suggested_values: Vec::new(),
        }),
        y_axis: Some(BlindAxis {
            address: addr.saturating_sub(0x20),
            points: 8,
            is_16bit: true,
            little_endian: true,
            values: vec![5.0, 15.0, 25.0, 40.0, 55.0, 70.0, 85.0, 100.0],
            suggested_name: "TPS".to_string(),
            suggested_unit: "%".to_string(),
            suggested_equation: "X".to_string(),
            suggested_decimals: 0,
            suggested_values: Vec::new(),
        }),
        suggested_scaling: SuggestedScaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 0,
            rationale: "raw".to_string(),
        },
        label: format!("8x8 U16 Map (0x{addr:X})"),
        is_signed: false,
        is_float: false,
        is_curve: false,
        detector_source: "window_v2".to_string(),
        is_flat: false,
        quality_score: 0.9,
    }
}

fn suzuki_rh850_rom(extra_marker: &[u8]) -> Vec<u8> {
    let mut rom = vec![0xFFu8; 0x8000];
    rom[0x100..0x10B].copy_from_slice(b"32990-48L20");
    rom[0x120..0x125].copy_from_slice(b"RH850");
    let end = (0x200 + extra_marker.len()).min(rom.len());
    rom[0x200..end].copy_from_slice(&extra_marker[..(end - 0x200)]);
    rom
}

#[test]
fn classify_blind_tables_accepts_valid_strict_custom_rulepack_deterministically() {
    let custom_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Custom Strict RH850".to_string(),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::Signature(SignatureSpec {
                    mode: SignatureMatchMode::AnchoredPrefix,
                    pattern: "32990-".to_string(),
                    ..Default::default()
                })],
            }],
            identity_requirement: IdentityRequirement::StructuralOnly,
            specificity_tier: Some(SpecificityTier::RomStructural),
            exclusions: Vec::new(),
            rules: vec![MapRule {
                id: "custom_rh850_fuel_tps".to_string(),
                description: "Custom strict RH850 fuel map".to_string(),
                condition_groups: vec![ConditionGroup {
                    any_of: vec![MapCondition::IsCurve(false)],
                }],
                proposal: ClassificationProposal {
                    role_name: "Fuel Base (TPS)".to_string(),
                    category: "Fuel".to_string(),
                    unit: "ms".to_string(),
                    factor: 0.01,
                    offset: 0.0,
                    decimals: 2,
                    priority: 220,
                },
                ..Default::default()
            }],
        }],
    };
    let json = custom_db.to_json_pretty().unwrap();
    let rom = suzuki_rh850_rom(b"SUZUKI_TEST");
    let tables = vec![sample_table(0x1000)];

    let first = classify_blind_tables_inner(&tables, Some(&rom), Some(&json)).expect("valid custom db");
    let second = classify_blind_tables_inner(&tables, Some(&rom), Some(&json)).expect("deterministic");
    assert_eq!(first, second);
    let cls = first[0].as_ref().expect("classified");
    assert_eq!(cls.status, ClassificationStatus::Matched);
    assert!(cls.is_proposal);
    assert_eq!(cls.rule_id, "custom_rh850_fuel_tps");
}

#[test]
fn classify_blind_tables_fails_closed_on_invalid_or_duplicate_custom_rulepacks() {
    let tables = vec![sample_table(0x1000)];
    let rom = suzuki_rh850_rom(b"TEST");

    // 1. Invalid JSON syntax
    assert!(classify_blind_tables_inner(&tables, Some(&rom), Some("{invalid json")).is_err());

    // 2. Duplicate rule IDs
    let dup_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Dup Group".to_string(),
            preconditions: Vec::new(),
            rules: vec![
                MapRule {
                    id: "dup_id".to_string(),
                    description: "A".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Fuel A".to_string(),
                        category: "Fuel".to_string(),
                        unit: "ms".to_string(),
                        factor: 1.0,
                        offset: 0.0,
                        decimals: 1,
                        priority: 100,
                    },
                    ..Default::default()
                },
                MapRule {
                    id: "dup_id".to_string(),
                    description: "B".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Ignition B".to_string(),
                        category: "Ignition".to_string(),
                        unit: "deg".to_string(),
                        factor: 0.5,
                        offset: 0.0,
                        decimals: 1,
                        priority: 100,
                    },
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    };
    let dup_err = classify_blind_tables_inner(
        &tables,
        Some(&rom),
        Some(&dup_db.to_json_pretty().unwrap()),
    )
    .expect_err("duplicate rule IDs must fail closed");
    assert!(dup_err.contains("dup_id"), "unexpected error: {dup_err}");

    // 3. Malformed wildcard signature
    let bad_wild = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Bad Wildcard".to_string(),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::Signature(SignatureSpec {
                    mode: SignatureMatchMode::ExplicitWildcard,
                    pattern: "*32990*".to_string(),
                    ..Default::default()
                })],
            }],
            rules: vec![MapRule {
                id: "wild_rule".to_string(),
                description: "bad".to_string(),
                condition_groups: vec![ConditionGroup {
                    any_of: vec![MapCondition::IsCurve(false)],
                }],
                proposal: ClassificationProposal {
                    role_name: "Fuel".to_string(),
                    category: "Fuel".to_string(),
                    unit: "ms".to_string(),
                    factor: 1.0,
                    offset: 0.0,
                    decimals: 1,
                    priority: 100,
                },
                ..Default::default()
            }],
            ..Default::default()
        }],
    };
    assert!(classify_blind_tables_inner(
        &tables,
        Some(&rom),
        Some(&bad_wild.to_json_pretty().unwrap()),
    )
    .is_err());

    // 4. All-wildcard binary pattern
    let bad_bin = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Bad Binary".to_string(),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::Signature(SignatureSpec {
                    mode: SignatureMatchMode::BinaryPattern,
                    pattern: "?? ??".to_string(),
                    ..Default::default()
                })],
            }],
            rules: vec![MapRule {
                id: "bin_rule".to_string(),
                description: "bad".to_string(),
                condition_groups: vec![ConditionGroup {
                    any_of: vec![MapCondition::IsCurve(false)],
                }],
                proposal: ClassificationProposal {
                    role_name: "Fuel".to_string(),
                    category: "Fuel".to_string(),
                    unit: "ms".to_string(),
                    factor: 1.0,
                    offset: 0.0,
                    decimals: 1,
                    priority: 100,
                },
                ..Default::default()
            }],
            ..Default::default()
        }],
    };
    assert!(classify_blind_tables_inner(
        &tables,
        Some(&rom),
        Some(&bad_bin.to_json_pretty().unwrap()),
    )
    .is_err());

    // 5. Empty any_of and contradictory conditions
    let bad_contradiction = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Contradiction".to_string(),
            preconditions: Vec::new(),
            rules: vec![MapRule {
                id: "empty_or_contradictory".to_string(),
                description: "bad".to_string(),
                condition_groups: vec![
                    ConditionGroup { any_of: Vec::new() },
                    ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(true)],
                    },
                    ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    },
                ],
                proposal: ClassificationProposal {
                    role_name: "Fuel".to_string(),
                    category: "Fuel".to_string(),
                    unit: "ms".to_string(),
                    factor: 1.0,
                    offset: 0.0,
                    decimals: 1,
                    priority: 100,
                },
                ..Default::default()
            }],
            ..Default::default()
        }],
    };
    assert!(classify_blind_tables_inner(
        &tables,
        Some(&rom),
        Some(&bad_contradiction.to_json_pretty().unwrap()),
    )
    .is_err());
}

#[test]
fn classify_blind_tables_emits_explicit_conflict_and_ambiguous_outcomes() {
    let tables = vec![sample_table(0x1000)];
    let rom = suzuki_rh850_rom(b"TEST");

    // 1. Mutually exclusive rules -> ClassificationStatus::Conflict (is_proposal = false)
    let mutex_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Mutex".to_string(),
            preconditions: Vec::new(),
            rules: vec![
                MapRule {
                    id: "rule_tps".to_string(),
                    description: "TPS".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    }],
                    mutually_exclusive_with: vec!["rule_iap".to_string()],
                    proposal: ClassificationProposal {
                        role_name: "Fuel TPS".to_string(),
                        category: "Fuel".to_string(),
                        unit: "ms".to_string(),
                        factor: 1.0,
                        offset: 0.0,
                        decimals: 1,
                        priority: 180,
                    },
                    ..Default::default()
                },
                MapRule {
                    id: "rule_iap".to_string(),
                    description: "IAP".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Fuel IAP".to_string(),
                        category: "Load".to_string(),
                        unit: "ms".to_string(),
                        factor: 1.0,
                        offset: 0.0,
                        decimals: 1,
                        priority: 180,
                    },
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    };
    let mutex_res = classify_blind_tables_inner(
        &tables,
        Some(&rom),
        Some(&mutex_db.to_json_pretty().unwrap()),
    )
    .expect("mutex evaluation");
    let conflict_cls = mutex_res[0].as_ref().expect("conflict classification");
    assert_eq!(conflict_cls.status, ClassificationStatus::Conflict);
    assert!(!conflict_cls.is_proposal);
    assert!(conflict_cls.competing_rule_ids.contains(&"rule_iap".to_string()));
    assert!(conflict_cls.competing_rule_ids.contains(&"rule_tps".to_string()));

    // 2. Tied differing roles -> ClassificationStatus::Ambiguous (is_proposal = false)
    let ambig_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Tie".to_string(),
            preconditions: Vec::new(),
            rules: vec![
                MapRule {
                    id: "tie_a".to_string(),
                    description: "A".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Fuel Main".to_string(),
                        category: "Fuel".to_string(),
                        unit: "ms".to_string(),
                        factor: 1.0,
                        offset: 0.0,
                        decimals: 1,
                        priority: 150,
                    },
                    ..Default::default()
                },
                MapRule {
                    id: "tie_b".to_string(),
                    description: "B".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Spark Advance".to_string(),
                        category: "Ignition".to_string(),
                        unit: "deg".to_string(),
                        factor: 0.5,
                        offset: 0.0,
                        decimals: 1,
                        priority: 150,
                    },
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    };
    let ambig_res = classify_blind_tables_inner(
        &tables,
        Some(&rom),
        Some(&ambig_db.to_json_pretty().unwrap()),
    )
    .expect("ambiguous evaluation");
    let ambig_cls = ambig_res[0].as_ref().expect("ambiguous classification");
    assert_eq!(ambig_cls.status, ClassificationStatus::Ambiguous);
    assert!(!ambig_cls.is_proposal);
    assert_eq!(ambig_cls.competing_rule_ids, vec!["tie_a", "tie_b"]);

    // 3. Conflicting ROM identity (Suzuki 32990-48L20 + Bosch EDC17) -> Conflict (never silently falls back)
    let mut conflict_rom = vec![0xFFu8; 0x80000];
    conflict_rom[0x100..0x10B].copy_from_slice(b"32990-48L20");
    conflict_rom[0x200..0x205].copy_from_slice(b"EDC17");
    let id_conflict_res = classify_blind_tables_inner(&tables, Some(&conflict_rom), None)
        .expect("conflict detection on built-in db");
    let id_cls = id_conflict_res[0].as_ref().expect("identity conflict record");
    assert_eq!(id_cls.status, ClassificationStatus::Conflict);
    assert_eq!(id_cls.rule_id, "ecu_identity_conflict");
    assert!(!id_cls.is_proposal);
}

#[test]
fn train_blind_rules_validates_and_avoids_generic_cross_family_leakage() {
    let dir = std::env::temp_dir().join(format!("kivi_p1d2_cmd_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let custom_file = dir.join("kivi_custom_rules.json");

    let mut rom = suzuki_rh850_rom(b"DENSO");
    for r in 0..8 {
        for c in 0..8 {
            let v = 100u16 + (r * 25 + c * 15) as u16;
            let off = 0x1000 + (r * 8 + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    let mut xdf = String::from(
        "<XDFFORMAT version=\"1.70\"><XDFHEADER><deftitle>RH850</deftitle></XDFHEADER>",
    );
    xdf.push_str("<XDFTABLE uniqueid=\"0x1\"><title>Main Spark Advance</title><XDFAXIS id=\"x\"><indexcount>8</indexcount></XDFAXIS><XDFAXIS id=\"y\"><indexcount>8</indexcount></XDFAXIS><XDFAXIS id=\"z\"><EMBEDDEDDATA mmedaddress=\"0x1000\" mmedelementsizebits=\"16\" mmedtypeflags=\"0x2\" mmedrowcount=\"8\" mmedcolcount=\"8\" /><MATH equation=\"X * 0.5\" /><units>deg</units><decimalpl>1</decimalpl></XDFAXIS></XDFTABLE></XDFFORMAT>");

    let pair = TrainRulesPairInput {
        def_name: "rh850.xdf".to_string(),
        def_text: Some(xdf),
        rom_bytes: Some(rom),
        ..Default::default()
    };

    let outcome = train_blind_rules_from_defs_inner(
        &[pair],
        &custom_file,
        Some(std::slice::from_ref(&dir)),
        false,
    )
    .expect("train strict custom rules");
    assert!(outcome.distill_report.rules_generated >= 1);

    let saved_json = std::fs::read_to_string(&custom_file).expect("read saved custom rules");
    let saved_db = MapClassifierDb::from_json_str(&saved_json).expect("valid custom json");
    let report = kivi_scanner::map_classifier::validate_classifier_db(&saved_db);
    assert!(report.is_valid, "saved custom rules must pass validation: {:?}", report.issues);
    assert!(
        saved_db
            .groups
            .iter()
            .all(|g| !g.name.to_lowercase().contains("generic")),
        "include_generic_cross_family must be false: {:?}",
        saved_db.groups.iter().map(|g| &g.name).collect::<Vec<_>>()
    );

    // Custom RH850 rules must NOT fire on a foreign Honda ROM
    let mut honda_rom = vec![0xFFu8; 0x80000];
    honda_rom[0x100..0x10C].copy_from_slice(b"38770-K64-ND");
    let tables = vec![sample_table(0x1000)];
    let foreign_res = classify_blind_tables_inner(&tables, Some(&honda_rom), Some(&saved_json))
        .expect("foreign classification");
    assert!(
        foreign_res[0].is_none(),
        "custom Suzuki RH850 rule leaked onto Honda ROM: {:?}",
        foreign_res[0]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rulepack_schema_version_and_corrupt_persisted_custom_rules_surface_diagnostics() {
    let tables = vec![sample_table(0x1000)];
    let rom = suzuki_rh850_rom(b"TEST");

    // 1. Missing and unsupported schema_version fail closed in classify_blind_tables_inner
    assert!(classify_blind_tables_inner(&tables, Some(&rom), Some(r#"{"groups":[]}"#)).is_err());
    for bad_ver in [0, 2, 99] {
        let payload = format!(r#"{{"schema_version":{bad_ver},"groups":[]}}"#);
        let err = classify_blind_tables_inner(&tables, Some(&rom), Some(&payload))
            .expect_err("unsupported schema_version must fail closed");
        assert!(err.contains("schema_version"), "unexpected error: {err}");
    }

    // 2. Corrupt or unsupported on-disk kivi_custom_rules.json preserves built-in rules and surfaces diagnostic in RulepackSummary
    let dir = std::env::temp_dir().join(format!("kivi_p1d2_bad_custom_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let custom_file = dir.join("kivi_custom_rules.json");

    std::fs::write(&custom_file, "{broken json").unwrap();
    let dto_corrupt = summarize_rulepack_at(Some(&custom_file));
    assert!(dto_corrupt.custom_file_exists);
    assert!(dto_corrupt.summary.bundled_v3_rules >= 50);
    assert!(
        dto_corrupt
            .summary
            .custom_rules_error
            .as_deref()
            .is_some_and(|e| e.contains("malformed custom rulepack JSON")),
        "expected diagnostic on corrupt custom file, got {:?}",
        dto_corrupt.summary.custom_rules_error
    );

    std::fs::write(&custom_file, r#"{"schema_version": 2, "groups": []}"#).unwrap();
    let dto_ver = summarize_rulepack_at(Some(&custom_file));
    assert!(
        dto_ver
            .summary
            .custom_rules_error
            .as_deref()
            .is_some_and(|e| e.contains("schema_version")),
        "expected diagnostic on unsupported schema_version, got {:?}",
        dto_ver.summary.custom_rules_error
    );

    // 3. discover_blind_v3 propagates invalid custom_rules_json diagnostics in report.rulepack
    let v3_bad = kivi_scanner::blind_v3::discover_blind_v3(
        &rom,
        &kivi_scanner::blind_v3::BlindV3ScanOptions {
            custom_rules_json: Some(r#"{"schema_version": 2, "groups": []}"#.to_string()),
            ..Default::default()
        },
    );
    assert!(
        v3_bad
            .rulepack
            .custom_rules_error
            .as_deref()
            .is_some_and(|e| e.contains("schema_version")),
        "expected schema_version error in BlindAutoCoreReport.rulepack"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
