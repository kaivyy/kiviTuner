//! R3–R5 deterministic synthetic fixture suites (BMW, VAG, GM) for the Phase 1D.4 benchmark.
//!
//! Split out of `regression_benchmark_families.rs` to keep every source file inside the
//! project line budget.

use crate::blind_v3::{discover_blind_v3_with_db, BlindV3ScanOptions};
use crate::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use crate::map_classifier::{
    is_accepted_classification, prepare_classifier, prepare_classifier_with_context,
    ClassificationDecision,
    ClassifierIdentityContext, IdentityRequirement, MapClassifierDb,
    MapCondition, MapRule, McuArchVerificationState, RuleGroup, SpecificityTier,
};
use crate::mcu_arch::McuArch;

use super::super::{
    embed_smooth_u16_table_with_axes,
    inject_c166_code, inject_tricore_code, rule_owner_bucket,
    run_single_rom_check, synthetic_probe_table, write_ascii, BenchmarkFamilyGroup,
    FixtureCategory, FixtureEvalOutcome, FixtureResult,
};

pub(crate) fn build_and_run_r3_bmw(db: &MapClassifierDb) -> Vec<FixtureResult> {
    let mut results = Vec::new();
    let v3_opts = BlindV3ScanOptions::default();

    // 1. BMW MS43 Positive (512 KiB, C166 opcodes, MS43 + 430069)
    let mut r3_ms43 = vec![0xFFu8; 0x8_0000];
    inject_c166_code(&mut r3_ms43, 0x0);
    write_ascii(&mut r3_ms43, 0x2000, "SIEMENS MS43 430069 WBABW510");
    results.push(run_single_rom_check(
        "R3-BMW-01-POS-MS43",
        BenchmarkFamilyGroup::R3Bmw,
        "BMW MS43",
        FixtureCategory::Positive,
        "512 KiB BMW MS43 synthetic ROM (C166 + MS43 + 430069 + 8x8 Lambda probe)",
        "Confirmed BMW MS43, C166 corroborated, v3_ms43_* matches; Blind V3 summary count invariant holds",
        &r3_ms43,
        db,
        &["bmw_ms43"],
        &[],
        |fp, arch, assess, db| {
            let clf = prepare_classifier(Some(&r3_ms43), db);
            let probe = synthetic_probe_table(
                "MS43_Lambda_8x8",
                0x60000,
                8,
                8,
                16,
                true,
                500.0,
                12000.0,
                500.0,
                6500.0,
                500.0,
                6500.0,
                false,
            );
            let dec = clf.classify_detailed(&probe);
            let cls = match &dec {
                ClassificationDecision::Matched(c) if is_accepted_classification(c) => Some(c),
                _ => None,
            };
            let rep = discover_blind_v3_with_db(&r3_ms43, &v3_opts, db);
            let summary_ok = rep
                .confirmation_summary
                .as_ref()
                .is_some_and(|s| s.total_maps == rep.tables.len());
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "BMW MS43"
                && arch == McuArch::C166
                && assess.verification_state == McuArchVerificationState::IndependentlyCorroborated
                && cls.is_some_and(|c| c.rule_id.starts_with("v3_ms43_"))
                && summary_ok;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?} ver={:?} cls={:?}", fp.family, assess.verification_state, cls.map(|c| &c.rule_id)),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: cls.map(|c| c.rule_id.clone()),
                observed_role_name: cls.map(|c| c.role_name.clone()),
                blind_v3_tables_found: rep.tables.len(),
                failure_diagnostic: (!ok).then(|| "BMW MS43 recognition or rule match failed".to_string()),
            }
        },
    ));

    // 2. BMW MS41 Generation Boundary Negative (MS41 MUST NOT trigger MS43 rules)
    let mut r3_ms41 = vec![0xFFu8; 0x4_0000];
    inject_c166_code(&mut r3_ms41, 0x0);
    r3_ms41[0x800..0x804].copy_from_slice(&[0x4E, 0x00, 0xFF, 0xFF]);
    write_ascii(&mut r3_ms41, 0x900, "MS41_0_1429");
    results.push(run_single_rom_check(
        "R3-BMW-02-NEG-MS41-VS-MS43",
        BenchmarkFamilyGroup::R3Bmw,
        "BMW MS41 vs MS43",
        FixtureCategory::Negative,
        "256 KiB BMW MS41 ROM probed with MS43 8x8 table",
        "Confirmed BMW MS41 (not MS43); zero v3_ms43_* cross-generation rule leakage",
        &r3_ms41,
        db,
        &[],
        &["bmw_ms43"],
        |fp, arch, _, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "BMW MS41"
                && arch == McuArch::C166;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?}", fp.family),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: fp.family == "BMW MS43",
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: true,
                unsupported_confirmation: fp.family == "BMW MS43",
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "BMW MS41 boundary check failed".to_string()),
            }
        },
    ));

    // 3. BMW MS42 Generation Boundary Negative (MS42 MUST NOT trigger MS43 rules)
    let mut r3_ms42 = vec![0xFFu8; 0x8_0000];
    inject_c166_code(&mut r3_ms42, 0x0);
    write_ascii(&mut r3_ms42, 0x2000, "SIEMENS 5WK9 01100AD010 CA42");
    results.push(run_single_rom_check(
        "R3-BMW-03-NEG-MS42-VS-MS43",
        BenchmarkFamilyGroup::R3Bmw,
        "BMW MS42 vs MS43",
        FixtureCategory::Negative,
        "512 KiB BMW MS42 ROM (01100AD010 + SIEMENS + 5WK9) probed with MS43 tables",
        "Confirmed BMW MS42 (not MS43); zero v3_ms43_* cross-generation leakage",
        &r3_ms42,
        db,
        &[],
        &["bmw_ms43"],
        |fp, arch, _, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "BMW MS42"
                && arch == McuArch::C166;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?}", fp.family),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: fp.family == "BMW MS43",
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: true,
                unsupported_confirmation: fp.family == "BMW MS43",
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "BMW MS42 boundary check failed".to_string()),
            }
        },
    ));

    // 4. BMW MSS54 Generation Boundary / Unsupported Broad-Rule Guard
    let mut r3_mss54 = vec![0xFFu8; 0x8_0000];
    write_ascii(&mut r3_mss54, 0x2000, "BMW_MSS54 SIEMENS 5WK9300 E46 M3");
    results.push(run_single_rom_check(
        "R3-BMW-04-ABST-MSS54-BOUNDARY",
        BenchmarkFamilyGroup::R3Bmw,
        "BMW MSS54",
        FixtureCategory::Abstention,
        "512 KiB BMW MSS54 ROM with shared Siemens/5WK9 strings (no MS43/0110 tokens)",
        "Abstains cleanly (Unknown) rather than confirming MS42/MS43; zero cross-generation rule leakage",
        &r3_mss54,
        db,
        &[],
        &["bmw_ms43"],
        |fp, _, _, _| {
            let leaked_ms4x = fp.family.contains("MS41") || fp.family.contains("MS42") || fp.family.contains("MS43");
            let ok = fp.identity_status == EcuIdentityStatus::Unknown && !leaked_ms4x;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} status={:?} (broad Siemens strings did NOT misidentify as MS42/MS43)", fp.family, fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: leaked_ms4x,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: ok,
                unsupported_checked: true,
                unsupported_confirmation: leaked_ms4x || fp.identity_status == EcuIdentityStatus::Confirmed,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "MSS54 broad Siemens tokens triggered incompatible MS4x confirmation".to_string()),
            }
        },
    ));

    // 5. BMW MEVD17 Generation Boundary Negative (TriCore 0261S07 / MED17 MUST NOT fire MS43 or ME7)
    let mut r3_mevd17 = vec![0xFFu8; 0x40_0000];
    inject_tricore_code(&mut r3_mevd17, 0x0);
    write_ascii(&mut r3_mevd17, 0x2000, "BMW_MEVD17 MED17 0261S07555");
    results.push(run_single_rom_check(
        "R3-BMW-05-NEG-MEVD17-GEN-BOUNDARY",
        BenchmarkFamilyGroup::R3Bmw,
        "BMW MEVD17",
        FixtureCategory::Negative,
        "4 MiB BMW MEVD17 TriCore ROM (0261S07555 + MED17 + BMHD) probed with MS43 and ME7 tables",
        "TriCore ISA verified; zero MS43 and zero ME7 cross-generation leakage",
        &r3_mevd17,
        db,
        &["bosch_0261"],
        &["bmw_ms43", "vag_me7", "vag_edc17"],
        |fp, arch, assess, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family.contains("MED17")
                && arch == McuArch::TriCore
                && assess.verification_state == McuArchVerificationState::IndependentlyCorroborated;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?} ver={:?}", fp.family, assess.verification_state),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: true,
                unsupported_confirmation: !ok,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "BMW MEVD17 TriCore boundary check failed".to_string()),
            }
        },
    ));

    // 6. Ambiguous: FamilyMatchUnverified context without variant tokens blocks ExactIdentity MS43 rule
    let mut exact_db = MapClassifierDb::default();
    let exact_rule = MapRule {
        id: "bmw_ms43_exact_430069_only".to_string(),
        condition_groups: vec![crate::map_classifier::ConditionGroup {
            any_of: vec![MapCondition::CellBits(vec![16])],
        }],
        proposal: crate::map_classifier::ClassificationProposal {
            role_name: "Exact 430069 Calibration".to_string(),
            category: "Fuel".to_string(),
            priority: 200,
            ..Default::default()
        },
        ..Default::default()
    };
    exact_db.groups.push(RuleGroup {
        name: "BMW MS43 Exact Variant".to_string(),
        preconditions: vec![crate::map_classifier::ConditionGroup {
            any_of: vec![MapCondition::EcuFamily(vec!["BMW MS43".to_string()])],
        }],
        rules: vec![exact_rule],
        identity_requirement: IdentityRequirement::ExactIdentity,
        specificity_tier: Some(SpecificityTier::ExactEcuIdentity),
        exclusions: Vec::new(),
    });
    results.push(run_single_rom_check(
        "R3-BMW-06-AMBIG-FAMILY-WITHOUT-VARIANT",
        BenchmarkFamilyGroup::R3Bmw,
        "BMW MS43 Unverified Variant",
        FixtureCategory::Ambiguous,
        "BMW MS43 family-level match lacking variant/cal/HW numbers tested against ExactIdentity rule",
        "Projects FamilyMatchUnverified and blocks ExactIdentity confirmation",
        &r3_ms43,
        &exact_db,
        &["bmw_ms43"],
        &[],
        |_, _, _, _| {
            let unverified_fp = EcuFingerprint {
                manufacturer: "Siemens".to_string(),
                family: "BMW MS43".to_string(),
                variant: None,
                cal_ids: Vec::new(),
                hw_numbers: Vec::new(),
                sw_numbers: Vec::new(),
                part_numbers: Vec::new(),
                confidence: 0.70,
                evidence: vec!["Family string only".to_string()],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            };
            let ctx = ClassifierIdentityContext::from_parts(Some(unverified_fp), McuArch::C166, Some(0x80000), None);
            let clf = prepare_classifier_with_context(None, &exact_db, ctx);
            let probe = synthetic_probe_table("ExactProbe", 0x1000, 8, 8, 16, true, 100.0, 2000.0, 1.0, 8.0, 1.0, 8.0, false);
            let dec = clf.classify_detailed(&probe);
            let blocked = matches!(dec, ClassificationDecision::Unmatched { .. });
            FixtureEvalOutcome {
                passed: blocked,
                actual_summary: format!("state={:?} dec={dec:?}", clf.identity_context().identity_state),
                cross_family_checked: false,
                cross_generation_checked: false,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: blocked,
                unsupported_checked: true,
                unsupported_confirmation: !blocked,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!blocked).then(|| "FamilyMatchUnverified failed to block ExactIdentity rule".to_string()),
            }
        },
    ));

    // 7. Contradictory Cross-OEM BMW MS43 + Bosch EDC17
    let mut r3_contra_oem = r3_ms43.clone();
    write_ascii(&mut r3_contra_oem, 0x3000, "EDC17 0281016123");
    results.push(run_single_rom_check(
        "R3-BMW-07-CONTRA-MS43-EDC17-OEM",
        BenchmarkFamilyGroup::R3Bmw,
        "BMW MS43 + Bosch",
        FixtureCategory::Contradictory,
        "Contradictory ROM mixing BMW MS43 and Bosch EDC17 OEM signatures",
        "EcuIdentityStatus::Conflict and ClassificationDecision::Conflict",
        &r3_contra_oem,
        db,
        &[],
        &[],
        |fp, _, _, db| {
            let clf = prepare_classifier(Some(&r3_contra_oem), db);
            let probe = synthetic_probe_table("T", 0x1000, 8, 8, 16, true, 100.0, 2000.0, 1.0, 8.0, 1.0, 8.0, false);
            let dec = clf.classify_detailed(&probe);
            let ok = fp.identity_status == EcuIdentityStatus::Conflict
                && matches!(dec, ClassificationDecision::Conflict(_));
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("status={:?} dec={dec:?}", fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: !ok,
                extra_cross_generation_leak: !ok,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: ok,
                unsupported_checked: true,
                unsupported_confirmation: !ok,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "MS43 + EDC17 OEM conflict was not flagged".to_string()),
            }
        },
    ));

    // 8. Honest Intra-OEM Contradiction Probe: BMW MS42 + BMW MS43 markers inside one 512 KiB ROM
    let mut r3_contra_gen = r3_ms42.clone();
    write_ascii(&mut r3_contra_gen, 0x2500, " MS43 ");
    results.push(run_single_rom_check(
        "R3-BMW-08-CONTRA-MS42-MS43-INTRA-OEM",
        BenchmarkFamilyGroup::R3Bmw,
        "BMW MS42 vs MS43 Conflict",
        FixtureCategory::Contradictory,
        "Adversarial same-OEM contradictory ROM containing BOTH MS42 (01100AD010/5WK9) and MS43 markers",
        "Scientific ideal: Conflict (known baseline limit in protected ecu_fingerprint.rs checks OEM bucket only)",
        &r3_contra_gen,
        db,
        &["bmw_ms43"],
        &[],
        |fp, _, _, _| {
            let is_conf = fp.identity_status == EcuIdentityStatus::Conflict;
            FixtureEvalOutcome {
                passed: is_conf,
                actual_summary: format!(
                    "fam={} status={:?} (same-OEM Siemens conflict unchecked in protected ecu_fingerprint.rs)",
                    fp.family, fp.identity_status
                ),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                // Note: NOT a cross-generation *rule* leak onto an unambiguous MS42 ROM, but an unsupported confirmation on conflicting markers!
                extra_cross_generation_leak: !is_conf,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: is_conf,
                unsupported_checked: true,
                unsupported_confirmation: !is_conf,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!is_conf).then(|| {
                    "Baseline limitation (protected ecu_fingerprint.rs): finalize_with_conflict_check checks OEM bucket collisions only, allowing MS43 branch to shadow co-occurring MS42 tokens".to_string()
                }),
            }
        },
    ));

    results
}

pub(crate) fn build_and_run_r4_vag(db: &MapClassifierDb) -> Vec<FixtureResult> {
    let mut results = Vec::new();
    let v3_opts = BlindV3ScanOptions::default();

    // 1. VAG ME7.1 Positive (C166, 0261207123, 8D0907551M, v3_me7_* match)
    let mut r4_me7 = vec![0xFFu8; 0x10_0000];
    inject_c166_code(&mut r4_me7, 0x0);
    write_ascii(&mut r4_me7, 0x10000, "ME7.1 0261207123 8D0907551M");
    results.push(run_single_rom_check(
        "R4-VAG-01-POS-ME7",
        BenchmarkFamilyGroup::R4Vag,
        "VAG ME7",
        FixtureCategory::Positive,
        "1 MiB VAG Bosch ME7.1 ROM (C166 + ME7. + 0261207123 + 8D0907551M)",
        "Confirmed Bosch ME7, C166 corroborated, v3_me7_* matches 16x12 spark, zero EDC17 leak",
        &r4_me7,
        db,
        &["vag_me7", "bosch_0261"],
        &["vag_edc17", "bmw_ms43"],
        |fp, arch, assess, db| {
            let clf = prepare_classifier(Some(&r4_me7), db);
            let probe = synthetic_probe_table(
                "ME7_Spark_16x12",
                0x14000,
                16,
                12,
                8,
                true,
                5.0,
                55.0,
                400.0,
                6500.0,
                100.0,
                2500.0,
                true,
            );
            let dec = clf.classify_detailed(&probe);
            let cls = match &dec {
                ClassificationDecision::Matched(c) if is_accepted_classification(c) => Some(c),
                _ => None,
            };
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Bosch ME7"
                && arch == McuArch::C166
                && assess.verification_state == McuArchVerificationState::IndependentlyCorroborated
                && cls.is_some_and(|c| c.rule_id.starts_with("v3_me7_"));
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?} ver={:?} cls={:?}", fp.family, assess.verification_state, cls.map(|c| &c.rule_id)),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: cls.map(|c| c.rule_id.clone()),
                observed_role_name: cls.map(|c| c.role_name.clone()),
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "VAG ME7.1 recognition or v3_me7 rule match failed".to_string()),
            }
        },
    ));

    // 2. VAG EDC17 Positive (TriCore, EDC17, 0281016123, 03L906022NH)
    let mut r4_edc17 = vec![0xFFu8; 0x20_0000];
    inject_tricore_code(&mut r4_edc17, 0x0);
    write_ascii(&mut r4_edc17, 0x20000, "EDC17 0281016123 03L906022NH");
    results.push(run_single_rom_check(
        "R4-VAG-02-POS-EDC17",
        BenchmarkFamilyGroup::R4Vag,
        "VAG EDC17",
        FixtureCategory::Positive,
        "2 MiB VAG Bosch EDC17 TriCore ROM (BMHD/PFlash + EDC17 + 0281016123 + 03L906022NH)",
        "Confirmed Bosch EDC17, TriCore corroborated, v3_edc17_* matches 12x12 boost, zero ME7/0261 leak",
        &r4_edc17,
        db,
        &["vag_edc17"],
        &["vag_me7", "bosch_0261", "bmw_ms43"],
        |fp, arch, assess, db| {
            let clf = prepare_classifier(Some(&r4_edc17), db);
            let probe = synthetic_probe_table(
                "EDC17_Boost_12x12",
                0x120000,
                12,
                12,
                16,
                true,
                900.0,
                2600.0,
                1000.0,
                4800.0,
                5.0,
                90.0,
                true,
            );
            let dec = clf.classify_detailed(&probe);
            let cls = match &dec {
                ClassificationDecision::Matched(c) if is_accepted_classification(c) => Some(c),
                _ => None,
            };
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Bosch EDC17"
                && arch == McuArch::TriCore
                && assess.verification_state == McuArchVerificationState::IndependentlyCorroborated
                && cls.is_some_and(|c| c.rule_id.starts_with("v3_edc17_"));
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?} ver={:?} cls={:?}", fp.family, assess.verification_state, cls.map(|c| &c.rule_id)),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: cls.map(|c| c.rule_id.clone()),
                observed_role_name: cls.map(|c| c.role_name.clone()),
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "VAG EDC17 recognition or v3_edc17 rule match failed".to_string()),
            }
        },
    ));

    // 3. VAG EDC15P Positive + Generation Isolation
    let mut r4_edc15 = vec![0xFFu8; 0x8_0000];
    inject_c166_code(&mut r4_edc15, 0x0);
    write_ascii(&mut r4_edc15, 0x10000, "EDC15P 0281010123 038906019CJ");
    results.push(run_single_rom_check(
        "R4-VAG-03-POS-EDC15",
        BenchmarkFamilyGroup::R4Vag,
        "VAG EDC15",
        FixtureCategory::Positive,
        "512 KiB VAG Bosch EDC15P C166 ROM probed against EDC17, ME7, 0261, and MS43 targets",
        "Confirmed Bosch EDC15P, C166 corroborated, zero EDC17/ME7/0261 rule leakage",
        &r4_edc15,
        db,
        &[],
        &["vag_edc17", "vag_me7", "bosch_0261"],
        |fp, arch, assess, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Bosch EDC15P"
                && arch == McuArch::C166
                && assess.verification_state == McuArchVerificationState::IndependentlyCorroborated;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?} ver={:?}", fp.family, assess.verification_state),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "VAG EDC15P recognition/isolation failed".to_string()),
            }
        },
    ));

    // 4. VAG EDC16U34 Positive + Generation Isolation
    let mut r4_edc16 = vec![0xFFu8; 0x20_0000];
    write_ascii(&mut r4_edc16, 0x10000, "EDC16U34 0281012345 03G906021AN");
    r4_edc16[0x40000..0x40008].copy_from_slice(&[0xFA, 0xDE, 0xCA, 0xFE, 0xCA, 0xFE, 0xAF, 0xFE]);
    results.push(run_single_rom_check(
        "R4-VAG-04-POS-EDC16",
        BenchmarkFamilyGroup::R4Vag,
        "VAG EDC16",
        FixtureCategory::Positive,
        "2 MiB VAG Bosch EDC16U34 ROM probed against EDC17, ME7, and 0261 targets",
        "Confirmed Bosch EDC16U34, zero EDC17/ME7/0261 cross-generation rule leakage",
        &r4_edc16,
        db,
        &[],
        &["vag_edc17", "vag_me7", "bosch_0261"],
        |fp, _, _, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Bosch EDC16U34";
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} pns={:?}", fp.family, fp.part_numbers),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "VAG EDC16U34 recognition/isolation failed".to_string()),
            }
        },
    ));

    // 5. Negative/Precedence Collision: Generic/0261 broad rules MUST NOT override ME7 EcuFamily rule
    results.push(run_single_rom_check(
        "R4-VAG-05-NEG-GENERIC-PRECEDENCE-COLLISION",
        BenchmarkFamilyGroup::R4Vag,
        "VAG ME7 vs Generic",
        FixtureCategory::Negative,
        "VAG ME7 ROM probed with 8x8 Boost map matching BOTH GenericFallback and ME7 EcuFamily rules",
        "SpecificityTier::EcuFamily (v3_me7_*) strictly outranks GenericFallback regardless of raw priority",
        &r4_me7,
        db,
        &["vag_me7", "bosch_0261"],
        &["vag_edc17"],
        |_, _, _, db| {
            let mut test_db = db.clone();
            let generic_override = MapRule {
                id: "generic_high_prio_distractor".to_string(),
                condition_groups: vec![crate::map_classifier::ConditionGroup {
                    any_of: vec![MapCondition::CellBits(vec![8])],
                }],
                proposal: crate::map_classifier::ClassificationProposal {
                    role_name: "Distractor Generic".to_string(),
                    category: "Fuel".to_string(),
                    priority: 9999,
                    ..Default::default()
                },
                ..Default::default()
            };
            test_db.groups[0].rules.push(generic_override);

            let clf = prepare_classifier(Some(&r4_me7), &test_db);
            let probe = synthetic_probe_table(
                "ME7_Spark_16x12",
                0x14000,
                16,
                12,
                8,
                true,
                5.0,
                55.0,
                400.0,
                6500.0,
                100.0,
                2500.0,
                true,
            );
            let dec = clf.classify_detailed(&probe);
            let ok = matches!(&dec, ClassificationDecision::Matched(c) if c.rule_id.starts_with("v3_me7_") && c.specificity_tier == SpecificityTier::EcuFamily);
            let generic_leaked = matches!(&dec, ClassificationDecision::Matched(c) if c.rule_id == "generic_high_prio_distractor");
            FixtureEvalOutcome {
                passed: ok && !generic_leaked,
                actual_summary: format!("dec={dec:?}"),
                cross_family_checked: false,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: generic_leaked,
                extra_leaked_rules: if generic_leaked { vec!["generic_high_prio_distractor".to_string()] } else { Vec::new() },
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: true,
                unsupported_confirmation: generic_leaked,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "High-priority generic rule overrode EcuFamily ME7 rule".to_string()),
            }
        },
    ));

    // 6. Abstention: Partial 64 KiB VAG ROM with truncated 4-char "0261" and missing metadata
    let mut r4_partial = vec![0xFFu8; 0x1_0000];
    write_ascii(&mut r4_partial, 0x200, "0261 CAL");
    results.push(run_single_rom_check(
        "R4-VAG-06-ABST-PARTIAL-MISSING-META",
        BenchmarkFamilyGroup::R4Vag,
        "VAG Partial 64K",
        FixtureCategory::Abstention,
        "Partial 64 KiB calibration fragment with truncated '0261' prefix and missing vectors/metadata",
        "Unknown identity & Unknown MCU; zero v3_0261/v3_me7/v3_edc17 family confirmations",
        &r4_partial,
        db,
        &[],
        &["bosch_0261", "vag_me7", "vag_edc17"],
        |fp, arch, assess, db| {
            let rep = discover_blind_v3_with_db(&r4_partial, &v3_opts, db);
            let any_oem = rep.tables.iter().any(|e| {
                e.classification
                    .as_ref()
                    .is_some_and(|c| is_accepted_classification(c) && rule_owner_bucket(c).is_some())
            });
            let ok = fp.identity_status == EcuIdentityStatus::Unknown
                && arch == McuArch::Unknown
                && assess.actual_architecture.inferred_arch.is_none()
                && !any_oem;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} status={:?} any_oem={any_oem}", fp.family, fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: any_oem,
                extra_cross_generation_leak: any_oem,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: ok,
                unsupported_checked: true,
                unsupported_confirmation: !ok,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: rep.tables.len(),
                failure_diagnostic: (!ok).then(|| "Partial 64K VAG ROM falsely matched OEM/0261 rules".to_string()),
            }
        },
    ));

    // 7. Contradictory Architecture: EDC17 ASCII inside ROM containing pure C166 opcodes
    let mut r4_contra_mcu = vec![0xFFu8; 0x20_0000];
    inject_c166_code(&mut r4_contra_mcu, 0x0);
    write_ascii(&mut r4_contra_mcu, 0x20000, "EDC17 0281016999 03L906022XX");
    results.push(run_single_rom_check(
        "R4-VAG-07-CONTRA-EDC17-C166-MCU",
        BenchmarkFamilyGroup::R4Vag,
        "VAG EDC17 vs C166",
        FixtureCategory::Contradictory,
        "Contradictory ROM pairing Bosch EDC17 strings (expects TriCore) with real C166 opcodes",
        "MCU assessment emits ContradictsFamily and withholds inferred_arch (None)",
        &r4_contra_mcu,
        db,
        &["vag_edc17"],
        &["vag_me7"],
        |fp, arch, assess, _| {
            let ok = fp.family == "Bosch EDC17"
                && arch == McuArch::C166
                && assess.verification_state == McuArchVerificationState::ContradictsFamily
                && assess.actual_architecture.inferred_arch.is_none();
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} raw_arch={arch:?} ver={:?} inferred={:?}", fp.family, assess.verification_state, assess.actual_architecture.inferred_arch),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: assess.actual_architecture.inferred_arch.is_none(),
                unsupported_checked: true,
                unsupported_confirmation: assess.actual_architecture.inferred_arch.is_some(),
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "EDC17+C166 contradiction was not flagged".to_string()),
            }
        },
    ));

    // 8. Honest Intra-OEM Contradiction Probe: EDC15 + EDC17 tokens in same Bosch ROM
    let mut r4_contra_gen = r4_edc17.clone();
    write_ascii(&mut r4_contra_gen, 0x21000, "EDC15P 038906019CJ");
    results.push(run_single_rom_check(
        "R4-VAG-08-CONTRA-EDC15-EDC17-INTRA-OEM",
        BenchmarkFamilyGroup::R4Vag,
        "VAG EDC15 vs EDC17 Conflict",
        FixtureCategory::Contradictory,
        "Adversarial same-OEM contradictory ROM carrying BOTH EDC17 (03L) and EDC15P (038906019) tokens",
        "Scientific ideal: Conflict (known baseline limit in protected ecu_fingerprint.rs checks OEM bucket only)",
        &r4_contra_gen,
        db,
        &["vag_edc17"],
        &["vag_me7"],
        |fp, _, _, _| {
            let is_conf = fp.identity_status == EcuIdentityStatus::Conflict;
            FixtureEvalOutcome {
                passed: is_conf,
                actual_summary: format!(
                    "fam={} status={:?} (same-OEM Bosch conflict unchecked in protected ecu_fingerprint.rs)",
                    fp.family, fp.identity_status
                ),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: !is_conf,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: is_conf,
                unsupported_checked: true,
                unsupported_confirmation: !is_conf,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!is_conf).then(|| {
                    "Baseline limitation (protected ecu_fingerprint.rs): finalize_with_conflict_check checks OEM bucket collisions only, letting EDC17 shadow co-occurring EDC15P tokens".to_string()
                }),
            }
        },
    ));

    results
}

pub(crate) fn build_and_run_r5_gm(db: &MapClassifierDb) -> Vec<FixtureResult> {
    let mut results = Vec::new();
    let v3_opts = BlindV3ScanOptions::default();

    // 1. GM P01 (512 KiB) Positive
    let mut r5_p01 = vec![0xFFu8; 0x8_0000];
    write_ascii(&mut r5_p01, 0x500, "Delco Electronics OS 12212156");
    embed_smooth_u16_table_with_axes(&mut r5_p01, 0x20000, 12, 16, true, 500, 4500, 400, 6400, 15, 105);
    results.push(run_single_rom_check(
        "R5-GM-01-POS-P01-512K",
        BenchmarkFamilyGroup::R5Gm,
        "GM P01",
        FixtureCategory::Positive,
        "512 KiB GM Delco P01 synthetic ROM (12212156)",
        "Confirmed GM P01 (512K), never P59; zero foreign OEM leakage",
        &r5_p01,
        db,
        &[],
        &[],
        |fp, _, _, db| {
            let rep = discover_blind_v3_with_db(&r5_p01, &v3_opts, db);
            let foreign = rep.tables.iter().any(|e| {
                e.classification
                    .as_ref()
                    .is_some_and(|c| is_accepted_classification(c) && rule_owner_bucket(c).is_some())
            });
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "GM P01 (512K)"
                && fp.manufacturer == "GM / Delco"
                && !foreign;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} status={:?} foreign={foreign}", fp.family, fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: foreign,
                extra_cross_generation_leak: fp.family.contains("P59"),
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: rep.tables.len(),
                failure_diagnostic: (!ok).then(|| "GM P01 positive recognition failed".to_string()),
            }
        },
    ));

    // 2. GM P59 (1 MiB) Positive
    let mut r5_p59 = vec![0xFFu8; 0x10_0000];
    write_ascii(&mut r5_p59, 0x500, "Delco Electronics OS 12587603");
    results.push(run_single_rom_check(
        "R5-GM-02-POS-P59-1M",
        BenchmarkFamilyGroup::R5Gm,
        "GM P59",
        FixtureCategory::Positive,
        "1 MiB GM Delco P59 synthetic ROM (12587603)",
        "Confirmed GM P59 (1M), never P01; zero foreign OEM leakage",
        &r5_p59,
        db,
        &[],
        &[],
        |fp, _, _, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "GM P59 (1M)"
                && fp.manufacturer == "GM / Delco";
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} status={:?}", fp.family, fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: fp.family.contains("P01"),
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "GM P59 positive recognition failed".to_string()),
            }
        },
    ));

    // 3. GM P01 vs P59 Generation Isolation with Family/Size Rule Guard
    let mut p01_only_db = MapClassifierDb::default();
    let p01_rule = MapRule {
        id: "gm_p01_ve_512k_only".to_string(),
        condition_groups: vec![
            crate::map_classifier::ConditionGroup {
                any_of: vec![MapCondition::CellBits(vec![16])],
            },
            crate::map_classifier::ConditionGroup {
                any_of: vec![MapCondition::Dimensions {
                    min_rows: Some(6),
                    max_rows: Some(24),
                    min_cols: Some(6),
                    max_cols: Some(24),
                }],
            },
        ],
        proposal: crate::map_classifier::ClassificationProposal {
            role_name: "GM P01 Main VE".to_string(),
            category: "Air & VE".to_string(),
            priority: 180,
            ..Default::default()
        },
        ..Default::default()
    };
    p01_only_db.groups.push(RuleGroup {
        name: "GM P01 Family".to_string(),
        preconditions: vec![
            crate::map_classifier::ConditionGroup {
                any_of: vec![MapCondition::EcuFamily(vec!["GM P01 (512K)".to_string()])],
            },
            crate::map_classifier::ConditionGroup {
                any_of: vec![MapCondition::RomSize {
                    min_bytes: None,
                    max_bytes: None,
                    exact_bytes: vec![0x8_0000],
                }],
            },
        ],
        rules: vec![p01_rule],
        identity_requirement: IdentityRequirement::FamilyLevel,
        specificity_tier: Some(SpecificityTier::EcuFamily),
        exclusions: Vec::new(),
    });
    results.push(run_single_rom_check(
        "R5-GM-03-NEG-P01-RULE-ON-P59",
        BenchmarkFamilyGroup::R5Gm,
        "GM P01 vs P59",
        FixtureCategory::Negative,
        "GM P59 1 MiB ROM probed against GM P01 (512K) rulepack",
        "Zero cross-generation leakage (P01 rule blocked on P59; fires on P01)",
        &r5_p59,
        &p01_only_db,
        &[],
        &[],
        |_, _, _, _| {
            let probe = synthetic_probe_table("GM_VE", 0x20000, 12, 16, 16, true, 500.0, 4500.0, 400.0, 6400.0, 15.0, 105.0, false);
            let clf_p01 = prepare_classifier(Some(&r5_p01), &p01_only_db);
            let clf_p59 = prepare_classifier(Some(&r5_p59), &p01_only_db);
            let p01_ok = matches!(clf_p01.classify_detailed(&probe), ClassificationDecision::Matched(ref c) if c.rule_id == "gm_p01_ve_512k_only");
            let p59_dec = clf_p59.classify_detailed(&probe);
            let p59_leaked = matches!(p59_dec, ClassificationDecision::Matched(_));
            let ok = p01_ok && !p59_leaked;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("p01_matched={p01_ok} p59_dec={p59_dec:?}"),
                cross_family_checked: false,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: p59_leaked,
                extra_leaked_rules: if p59_leaked { vec!["gm_p01_ve_512k_only".to_string()] } else { Vec::new() },
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: true,
                unsupported_confirmation: p59_leaked,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "GM P01 vs P59 generation boundary failed".to_string()),
            }
        },
    ));

    // 4. Abstention: Incomplete 64 KiB Delco calibration fragment (invalid PCM flash size)
    let mut r5_incomplete = vec![0xFFu8; 0x1_0000];
    write_ascii(&mut r5_incomplete, 0x100, "Delco 12212156");
    results.push(run_single_rom_check(
        "R5-GM-04-ABST-INCOMPLETE-DELCO-64K",
        BenchmarkFamilyGroup::R5Gm,
        "GM Incomplete 64K",
        FixtureCategory::Abstention,
        "Incomplete 64 KiB Delco fragment lacking valid 512K/1M/2M/3M/4M PCM flash size",
        "EcuIdentityStatus::Unknown abstention; zero GM or foreign confirmation",
        &r5_incomplete,
        db,
        &[],
        &[],
        |fp, arch, _, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Unknown && arch == McuArch::Unknown;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} status={:?} arch={arch:?}", fp.family, fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: ok,
                unsupported_checked: true,
                unsupported_confirmation: !ok,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "Incomplete 64K Delco image failed to abstain".to_string()),
            }
        },
    ));

    // 5. Contradictory: Generic structural rule CANNOT override Delco+Bosch identity conflict
    let mut r5_contra = r5_p01.clone();
    write_ascii(&mut r5_contra, 0x1000, "EDC17 0281016123");
    results.push(run_single_rom_check(
        "R5-GM-05-CONTRA-GENERIC-OVER-CONFLICT",
        BenchmarkFamilyGroup::R5Gm,
        "GM Delco + Bosch Conflict",
        FixtureCategory::Contradictory,
        "Contradictory 512K ROM with GM Delco + Bosch EDC17 tested against generic fuel/TPS structural rules",
        "ClassificationDecision::Conflict; generic structural match strictly blocked (is_accepted == false)",
        &r5_contra,
        db,
        &[],
        &[],
        |fp, _, _, db| {
            let clf = prepare_classifier(Some(&r5_contra), db);
            let generic_tps_probe = synthetic_probe_table(
                "Generic_TPS_Conflict_Probe",
                0x20000,
                50,
                26,
                16,
                true,
                420.0,
                4200.0,
                500.0,
                42000.0,
                1000.0,
                41000.0,
                true,
            );
            let dec = clf.classify_detailed(&generic_tps_probe);
            let is_conf = fp.identity_status == EcuIdentityStatus::Conflict
                && matches!(dec, ClassificationDecision::Conflict(ref c) if !is_accepted_classification(c));
            FixtureEvalOutcome {
                passed: is_conf,
                actual_summary: format!("id={:?} dec={dec:?}", fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: false,
                extra_cross_family_leak: !is_conf,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: is_conf,
                unsupported_checked: true,
                unsupported_confirmation: !is_conf,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!is_conf).then(|| "Generic structural fallback leaked past GM/Bosch identity conflict".to_string()),
            }
        },
    ));

    // 6. Abstention: Bare 512 KiB ROM without Delco marker
    let r5_bare = vec![0xFFu8; 0x8_0000];
    results.push(run_single_rom_check(
        "R5-GM-06-ABST-BARE-512K",
        BenchmarkFamilyGroup::R5Gm,
        "GM Bare 512K",
        FixtureCategory::Abstention,
        "Bare 512 KiB ROM matching P01 flash size without Delco marker or OEM identifiers",
        "EcuIdentityStatus::Unknown; size alone must NOT confirm GM P01",
        &r5_bare,
        db,
        &[],
        &[],
        |fp, _, _, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Unknown && fp.family == "Unclassified Binary";
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} status={:?}", fp.family, fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: !ok,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: ok,
                unsupported_checked: true,
                unsupported_confirmation: !ok,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "Bare 512K ROM falsely matched GM P01 on size alone".to_string()),
            }
        },
    ));

    results
}
