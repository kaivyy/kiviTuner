//! Phase 1D.2 specificity tier & precedence tests (F-05).

use kivi_scanner::blind_automap::{BlindTable, SuggestedScaling};
use kivi_scanner::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::map_classifier::{
    classify_blind_table_with_context, ClassificationDecision, ClassificationProposal,
    ClassifierIdentityContext, ConditionGroup, IdentityRequirement, MapClassifierDb, MapCondition,
    MapRule, RuleGroup, SignatureMatchMode, SignatureSpec, SpecificityTier,
};
use kivi_scanner::mcu_arch::McuArch;

fn table() -> BlindTable {
    let mut matrix = vec![vec![50.0; 8]; 8];
    matrix[0][7] = 500.0;
    BlindTable {
        address: 0x1000,
        rows: 8,
        cols: 8,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: 50.0,
        raw_max: 500.0,
        matrix,
        x_axis: None,
        y_axis: None,
        suggested_scaling: SuggestedScaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 0,
            rationale: "test".to_string(),
        },
        label: "Table".to_string(),
        is_signed: false,
        is_float: false,
        is_curve: false,
        detector_source: "test".to_string(),
        is_flat: false,
        quality_score: 0.9,
    }
}

fn rule_at_tier(
    id: &str,
    prio: u32,
    req: IdentityRequirement,
    tier: SpecificityTier,
    pre: Vec<MapCondition>,
) -> RuleGroup {
    RuleGroup {
        name: format!("Group {id}"),
        identity_requirement: req,
        specificity_tier: Some(tier),
        preconditions: pre
            .into_iter()
            .map(|c| ConditionGroup { any_of: vec![c] })
            .collect(),
        rules: vec![MapRule {
            id: id.to_string(),
            description: format!("Rule {id}"),
            condition_groups: vec![ConditionGroup {
                any_of: vec![MapCondition::IsCurve(false)],
            }],
            proposal: ClassificationProposal {
                role_name: format!("Suspected Role {id}"),
                category: "Test".to_string(),
                priority: prio,
                ..Default::default()
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn six_tier_specificity_order_outranks_raw_priority_and_blocks_wrong_family_exact_signature() {
    let mut rom = vec![0u8; 0x10_0000];
    rom[0x80..0x8E].copy_from_slice(b"32990-48L20-EU");

    let confirmed_ctx = ClassifierIdentityContext::from_parts(
        Some(EcuFingerprint {
            manufacturer: "Denso".to_string(),
            family: "Suzuki Denso RH850".to_string(),
            variant: Some("2048 KiB".to_string()),
            cal_ids: Vec::new(),
            hw_numbers: Vec::new(),
            sw_numbers: Vec::new(),
            part_numbers: vec!["32990-48L20-EU".to_string()],
            confidence: 0.95,
            evidence: Vec::new(),
            identity_status: EcuIdentityStatus::Confirmed,
            secondary_part_numbers: Vec::new(),
            conflicts: Vec::new(),
        }),
        McuArch::Rh850,
        Some(0x20_0000),
        None,
    );

    let db = MapClassifierDb {
        schema_version: 1,
        groups: vec![
            rule_at_tier(
                "tier0_generic",
                900,
                IdentityRequirement::StructuralOnly,
                SpecificityTier::GenericFallback,
                Vec::new(),
            ),
            rule_at_tier(
                "tier1_structural",
                800,
                IdentityRequirement::StructuralOnly,
                SpecificityTier::RomStructural,
                vec![MapCondition::Signature(SignatureSpec {
                    mode: SignatureMatchMode::AnchoredPrefix,
                    pattern: "32990-".to_string(),
                    ..Default::default()
                })],
            ),
            rule_at_tier(
                "tier2_mcu",
                700,
                IdentityRequirement::StructuralOnly,
                SpecificityTier::McuArchitecture,
                vec![MapCondition::McuArch(vec![McuArch::Rh850])],
            ),
            rule_at_tier(
                "tier3_family",
                600,
                IdentityRequirement::FamilyLevel,
                SpecificityTier::EcuFamily,
                vec![MapCondition::EcuFamily(vec!["Suzuki Denso RH850".to_string()])],
            ),
            rule_at_tier(
                "wrong_family_exact_sig",
                9999,
                IdentityRequirement::ExactIdentity,
                SpecificityTier::ExactEcuIdentity,
                vec![
                    MapCondition::EcuFamily(vec!["BMW MS43".to_string()]),
                    MapCondition::EcuVariant(vec!["32990-48L20-EU".to_string()]),
                ],
            ),
            rule_at_tier(
                "tier4_variant",
                200,
                IdentityRequirement::ExactIdentity,
                SpecificityTier::ExactVariant,
                vec![
                    MapCondition::EcuFamily(vec!["Suzuki Denso RH850".to_string()]),
                    MapCondition::EcuVariant(vec!["32990-48L20-EU".to_string()]),
                ],
            ),
            rule_at_tier(
                "tier5_exact_identity",
                100,
                IdentityRequirement::ExactIdentity,
                SpecificityTier::ExactEcuIdentity,
                vec![
                    MapCondition::EcuFamily(vec!["Suzuki Denso RH850".to_string()]),
                    MapCondition::EcuVariant(vec!["32990-48L20-EU".to_string()]),
                    MapCondition::McuArch(vec![McuArch::Rh850]),
                ],
            ),
        ],
    };

    let tbl = table();
    // Full Confirmed context picks ExactEcuIdentity (even with lowest numeric priority 100);
    // wrong_family_exact_sig (prio 9999) is disqualified by EcuFamily mismatch.
    let d5 = classify_blind_table_with_context(&tbl, Some(&rom), &db, &confirmed_ctx);
    assert!(matches!(d5, ClassificationDecision::Matched(ref c) if c.rule_id == "tier5_exact_identity" && c.specificity_tier == SpecificityTier::ExactEcuIdentity));

    // Removing tier5 selects tier4_variant cleanly.
    let mut db4 = db.clone();
    db4.groups.pop();
    let d4 = classify_blind_table_with_context(&tbl, Some(&rom), &db4, &confirmed_ctx);
    assert!(matches!(d4, ClassificationDecision::Matched(ref c) if c.rule_id == "tier4_variant" && c.specificity_tier == SpecificityTier::ExactVariant));

    // Under FamilyMatchUnverified: tier4/tier5 blocked (never promoted), so tier3_family wins.
    let fam_ctx = ClassifierIdentityContext::from_parts(
        Some(EcuFingerprint {
            manufacturer: "Denso".to_string(),
            family: "Suzuki Denso RH850".to_string(),
            variant: Some("2048 KiB".to_string()),
            cal_ids: Vec::new(),
            hw_numbers: Vec::new(),
            sw_numbers: Vec::new(),
            part_numbers: Vec::new(),
            confidence: 0.90,
            evidence: Vec::new(),
            identity_status: EcuIdentityStatus::Confirmed,
            secondary_part_numbers: Vec::new(),
            conflicts: Vec::new(),
        }),
        McuArch::Rh850,
        Some(0x20_0000),
        None,
    );
    let d3 = classify_blind_table_with_context(&tbl, Some(&rom), &db, &fam_ctx);
    assert!(matches!(d3, ClassificationDecision::Matched(ref c) if c.rule_id == "tier3_family" && c.specificity_tier == SpecificityTier::EcuFamily));

    // With Unknown identity and no ROM signature: tier2_mcu wins over structural/generic.
    let unk_mcu_ctx = ClassifierIdentityContext::from_parts(None, McuArch::Rh850, Some(0x20_0000), None);
    let d2 = classify_blind_table_with_context(&tbl, None, &db, &unk_mcu_ctx);
    assert!(matches!(d2, ClassificationDecision::Matched(ref c) if c.rule_id == "tier2_mcu" && c.specificity_tier == SpecificityTier::McuArchitecture));

    // With Unknown identity + Unknown arch + matching ROM prefix: tier1_structural beats tier0_generic.
    let unk_ctx = ClassifierIdentityContext::unknown(Some(0x20_0000));
    let d1 = classify_blind_table_with_context(&tbl, Some(&rom), &db, &unk_ctx);
    assert!(matches!(d1, ClassificationDecision::Matched(ref c) if c.rule_id == "tier1_structural" && c.specificity_tier == SpecificityTier::RomStructural));

    // With Unknown identity + Unknown arch + no ROM signature: tier0_generic wins.
    let d0 = classify_blind_table_with_context(&tbl, None, &db, &unk_ctx);
    assert!(matches!(d0, ClassificationDecision::Matched(ref c) if c.rule_id == "tier0_generic" && c.specificity_tier == SpecificityTier::GenericFallback));
}
