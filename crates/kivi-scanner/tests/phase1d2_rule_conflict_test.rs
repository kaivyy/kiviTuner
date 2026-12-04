//! Phase 1D.2 conflict-aware evaluation & deterministic tie/contradiction tests (F-04).

use kivi_scanner::blind_automap::{BlindTable, SuggestedScaling};
use kivi_scanner::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::map_classifier::{
    classify_blind_table_with_context, is_accepted_classification, prepare_classifier_with_context,
    ClassificationDecision, ClassificationProposal, ClassificationStatus,
    ClassifierIdentityContext, ConditionGroup, IdentityRequirement, MapClassifierDb, MapCondition,
    MapRule, RuleGroup, SpecificityTier,
};
use kivi_scanner::mcu_arch::McuArch;

fn sample_table(addr: usize) -> BlindTable {
    let mut matrix = vec![vec![200.0; 8]; 8];
    matrix[0][7] = 1500.0;
    BlindTable {
        address: addr,
        rows: 8,
        cols: 8,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: 200.0,
        raw_max: 1500.0,
        matrix,
        x_axis: None,
        y_axis: None,
        suggested_scaling: SuggestedScaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 0,
            rationale: "synthetic".to_string(),
        },
        label: "Sample".to_string(),
        is_signed: false,
        is_float: false,
        is_curve: false,
        detector_source: "synthetic".to_string(),
        is_flat: false,
        quality_score: 0.9,
    }
}

fn family_ctx(family: &str, arch: McuArch) -> ClassifierIdentityContext {
    ClassifierIdentityContext::from_parts(
        Some(EcuFingerprint {
            manufacturer: "TestOEM".to_string(),
            family: family.to_string(),
            variant: Some("TestVar".to_string()),
            cal_ids: vec!["CAL001".to_string()],
            hw_numbers: Vec::new(),
            sw_numbers: Vec::new(),
            part_numbers: vec!["PART001".to_string()],
            confidence: 0.95,
            evidence: vec!["synthetic".to_string()],
            identity_status: EcuIdentityStatus::Confirmed,
            secondary_part_numbers: Vec::new(),
            conflicts: Vec::new(),
        }),
        arch,
        Some(0x10_0000),
        None,
    )
}

#[test]
fn contradictory_tied_rules_return_ambiguous_never_silent_alphabetical_first() {
    let db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Tied Rules".to_string(),
            identity_requirement: IdentityRequirement::StructuralOnly,
            specificity_tier: Some(SpecificityTier::RomStructural),
            rules: vec![
                MapRule {
                    id: "alpha_iap".to_string(),
                    description: "Overlapping range claiming IAP".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::AddressRange {
                            min_addr: Some(0x10000),
                            max_addr: Some(0x20000),
                        }],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Suspected Fuel IAP".to_string(),
                        category: "Fuel & Injection".to_string(),
                        priority: 120,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                MapRule {
                    id: "zeta_torque".to_string(),
                    description: "Overlapping range claiming Torque".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::AddressRange {
                            min_addr: Some(0x12000),
                            max_addr: Some(0x24000),
                        }],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Suspected Torque Limit".to_string(),
                        category: "Torque & Limiters".to_string(),
                        priority: 120,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    };
    let tbl = sample_table(0x15000);
    let ctx = ClassifierIdentityContext::unknown(Some(0x10_0000));
    let dec = classify_blind_table_with_context(&tbl, None, &db, &ctx);
    match dec {
        ClassificationDecision::Ambiguous(ref cls) => {
            assert_eq!(cls.status, ClassificationStatus::Ambiguous);
            assert!(!cls.is_proposal);
            assert_eq!(
                cls.competing_rule_ids,
                vec!["alpha_iap".to_string(), "zeta_torque".to_string()]
            );
        }
        other => panic!("expected Ambiguous outcome, got {other:?}"),
    }

    // Order independence: reverse rule order produces the identical Ambiguous result & sorted IDs.
    let mut rev_db = db.clone();
    rev_db.groups[0].rules.reverse();
    let dec_rev = classify_blind_table_with_context(&tbl, None, &rev_db, &ctx);
    assert_eq!(dec, dec_rev);
}

#[test]
fn mutually_exclusive_rules_and_conflicting_domains_return_explicit_conflict() {
    let ctx = family_ctx("Bosch ME7", McuArch::C166);
    let tbl = sample_table(0x1000);

    // 1. Mutually exclusive rules in the winning tier -> Conflict even when priorities differ.
    let mutex_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Mutex".to_string(),
            identity_requirement: IdentityRequirement::FamilyLevel,
            specificity_tier: Some(SpecificityTier::EcuFamily),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::EcuFamily(vec!["Bosch ME7".to_string()])],
            }],
            rules: vec![
                MapRule {
                    id: "rule_a".to_string(),
                    description: "A".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    }],
                    mutually_exclusive_with: vec!["rule_b".to_string()],
                    proposal: ClassificationProposal {
                        role_name: "Suspected Fuel".to_string(),
                        category: "Fuel".to_string(),
                        priority: 150,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                MapRule {
                    id: "rule_b".to_string(),
                    description: "B".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Suspected Spark".to_string(),
                        category: "Ignition".to_string(),
                        priority: 120,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    };
    let res = classify_blind_table_with_context(&tbl, None, &mutex_db, &ctx);
    assert!(matches!(
        res,
        ClassificationDecision::Conflict(ref c)
            if c.status == ClassificationStatus::Conflict
                && !c.is_proposal
                && c.competing_rule_ids == vec!["rule_a".to_string(), "rule_b".to_string()]
    ));

    // 2. Ambiguity across multi-family groups when both match the active context.
    let fam_conflict_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![
            RuleGroup {
                name: "Fam1".to_string(),
                identity_requirement: IdentityRequirement::FamilyLevel,
                preconditions: vec![ConditionGroup {
                    any_of: vec![MapCondition::EcuFamily(vec!["Bosch ME7".to_string()])],
                }],
                rules: vec![MapRule {
                    id: "r_me7".to_string(),
                    description: "ME7".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::IsCurve(false)],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Suspected Fuel".to_string(),
                        category: "Fuel".to_string(),
                        priority: 100,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                ..Default::default()
            },
            RuleGroup {
                name: "Fam2Disjoint".to_string(),
                identity_requirement: IdentityRequirement::FamilyLevel,
                preconditions: vec![ConditionGroup {
                    any_of: vec![MapCondition::EcuFamily(vec![
                        "Bosch ME7".to_string(),
                        "BMW MS43".to_string(),
                    ])],
                }],
                rules: vec![MapRule {
                    id: "r_other_arch".to_string(),
                    description: "Disjoint arch".to_string(),
                    condition_groups: vec![
                        ConditionGroup {
                            any_of: vec![MapCondition::McuArch(vec![McuArch::C166])],
                        },
                        ConditionGroup {
                            any_of: vec![MapCondition::EcuFamily(vec!["Bosch ME7".to_string()])],
                        },
                    ],
                    proposal: ClassificationProposal {
                        role_name: "Suspected Spark".to_string(),
                        category: "Ignition".to_string(),
                        priority: 100,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
    };
    let prep_tie = prepare_classifier_with_context(None, &fam_conflict_db, ctx);
    assert!(matches!(
        prep_tie.classify_detailed(&tbl),
        ClassificationDecision::Ambiguous(_)
    ));

    // 3. Conflicting identity context cannot be bypassed by a fallback rule.
    let conflict_ctx = ClassifierIdentityContext::from_parts(
        Some(EcuFingerprint {
            manufacturer: "Bosch / Siemens".to_string(),
            family: "Bosch ME7".to_string(),
            variant: None,
            cal_ids: vec!["CAL1".to_string()],
            hw_numbers: Vec::new(),
            sw_numbers: Vec::new(),
            part_numbers: Vec::new(),
            confidence: 0.9,
            evidence: Vec::new(),
            identity_status: EcuIdentityStatus::Conflict,
            secondary_part_numbers: Vec::new(),
            conflicts: vec!["Contradictory Bosch + Siemens signals".to_string()],
        }),
        McuArch::C166,
        Some(0x10_0000),
        None,
    );
    let fallback_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Builtin Generic ECU Heuristics".to_string(),
            identity_requirement: IdentityRequirement::StructuralOnly,
            specificity_tier: Some(SpecificityTier::GenericFallback),
            rules: vec![MapRule {
                id: "broad_fallback".to_string(),
                description: "Generic fallback".to_string(),
                condition_groups: vec![ConditionGroup {
                    any_of: vec![MapCondition::IsCurve(false)],
                }],
                proposal: ClassificationProposal {
                    role_name: "Suspected Generic Table".to_string(),
                    category: "Generic".to_string(),
                    priority: 999,
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        }],
    };
    let fallback_vs_conflict = classify_blind_table_with_context(&tbl, None, &fallback_db, &conflict_ctx);
    assert!(matches!(fallback_vs_conflict, ClassificationDecision::Conflict(_)));
}

#[test]
fn flat_table_identity_conflict_precedence_and_valid_flat_behavior() {
    let mut flat_flagged = sample_table(0x3000);
    flat_flagged.is_flat = true;

    let mut flat_zero_span = sample_table(0x3200);
    flat_zero_span.is_flat = false;
    flat_zero_span.raw_min = 500.0;
    flat_zero_span.raw_max = 500.0;
    flat_zero_span.matrix = vec![vec![500.0; 8]; 8];

    let non_flat = sample_table(0x3400);

    let builtin_db = MapClassifierDb::builtin_starter_db();
    let custom_non_builtin_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Custom Non-Builtin Structural".to_string(),
            identity_requirement: IdentityRequirement::StructuralOnly,
            specificity_tier: Some(SpecificityTier::RomStructural),
            rules: vec![MapRule {
                id: "custom_2d_table".to_string(),
                description: "Custom structural match".to_string(),
                condition_groups: vec![ConditionGroup {
                    any_of: vec![MapCondition::IsCurve(false)],
                }],
                proposal: ClassificationProposal {
                    role_name: "Custom 2D Table".to_string(),
                    category: "Custom".to_string(),
                    unit: "u".to_string(),
                    factor: 1.0,
                    offset: 0.0,
                    decimals: 1,
                    priority: 150,
                },
                ..Default::default()
            }],
            ..Default::default()
        }],
    };

    let conflict_ctx = ClassifierIdentityContext::from_parts(
        Some(EcuFingerprint {
            manufacturer: "Bosch / Siemens".to_string(),
            family: "Bosch ME7".to_string(),
            variant: None,
            cal_ids: vec!["CAL1".to_string()],
            hw_numbers: Vec::new(),
            sw_numbers: Vec::new(),
            part_numbers: vec!["0261207435".to_string()],
            confidence: 0.9,
            evidence: Vec::new(),
            identity_status: EcuIdentityStatus::Conflict,
            secondary_part_numbers: Vec::new(),
            conflicts: vec!["Contradictory Bosch + Siemens signals".to_string()],
        }),
        McuArch::C166,
        Some(0x10_0000),
        None,
    );

    let confirmed_ctx = ClassifierIdentityContext::from_parts(
        Some(EcuFingerprint {
            manufacturer: "Suzuki".to_string(),
            family: "Suzuki Denso RH850".to_string(),
            variant: Some("32990-48L20".to_string()),
            cal_ids: Vec::new(),
            hw_numbers: Vec::new(),
            sw_numbers: Vec::new(),
            part_numbers: vec!["32990-48L20".to_string()],
            confidence: 0.95,
            evidence: vec!["32990-48L20".to_string()],
            identity_status: EcuIdentityStatus::Confirmed,
            secondary_part_numbers: Vec::new(),
            conflicts: Vec::new(),
        }),
        McuArch::Rh850,
        Some(0x20_0000),
        None,
    );

    let unknown_ctx = ClassifierIdentityContext::unknown(Some(0x10_0000));

    // 1. Flat table (both is_flat=true and raw_min==raw_max) + Conflict -> MUST emit Conflict, never Matched(flat_unused_table)
    for flat in [&flat_flagged, &flat_zero_span] {
        let dec = classify_blind_table_with_context(flat, None, &builtin_db, &conflict_ctx);
        match dec {
            ClassificationDecision::Conflict(ref cls) => {
                assert_eq!(cls.status, ClassificationStatus::Conflict);
                assert_eq!(cls.rule_id, "ecu_identity_conflict");
                assert!(!cls.is_proposal);
                assert!(!is_accepted_classification(cls));
            }
            other => panic!("Expected Conflict for flat table on conflicted identity, got {other:?}"),
        }
    }

    // 2. Non-flat table + Conflict -> Conflict, non-promotable
    match classify_blind_table_with_context(&non_flat, None, &builtin_db, &conflict_ctx) {
        ClassificationDecision::Conflict(ref cls) => {
            assert_eq!(cls.status, ClassificationStatus::Conflict);
            assert!(!cls.is_proposal);
            assert!(!is_accepted_classification(cls));
        }
        other => panic!("Expected Conflict for non-flat table on conflicted identity, got {other:?}"),
    }

    // 3. Flat table + Confirmed identity + builtin DB -> valid flat_unused_table structural match
    for flat in [&flat_flagged, &flat_zero_span] {
        match classify_blind_table_with_context(flat, None, &builtin_db, &confirmed_ctx) {
            ClassificationDecision::Matched(ref cls) => {
                assert_eq!(cls.rule_id, "flat_unused_table");
                assert_eq!(cls.category, "Unused & Flat");
                assert_eq!(cls.specificity_tier, SpecificityTier::RomStructural);
                assert!(cls.is_proposal);
                assert!(is_accepted_classification(cls));
            }
            other => panic!("Expected flat_unused_table for Confirmed identity, got {other:?}"),
        }
    }

    // 4. Flat table + Unknown identity + builtin DB -> valid flat_unused_table structural match
    for flat in [&flat_flagged, &flat_zero_span] {
        match classify_blind_table_with_context(flat, None, &builtin_db, &unknown_ctx) {
            ClassificationDecision::Matched(ref cls) => {
                assert_eq!(cls.rule_id, "flat_unused_table");
                assert_eq!(cls.specificity_tier, SpecificityTier::RomStructural);
                assert!(cls.is_proposal);
                assert!(is_accepted_classification(cls));
            }
            other => panic!("Expected flat_unused_table for Unknown identity, got {other:?}"),
        }
    }

    // 5. Flat table + non-builtin DB + Confirmed identity -> normal custom rule evaluation
    match classify_blind_table_with_context(&flat_flagged, None, &custom_non_builtin_db, &confirmed_ctx) {
        ClassificationDecision::Matched(ref cls) => {
            assert_eq!(cls.rule_id, "custom_2d_table");
            assert!(cls.is_proposal);
            assert!(is_accepted_classification(cls));
        }
        other => panic!("Expected custom rule match on non-builtin DB, got {other:?}"),
    }
}
