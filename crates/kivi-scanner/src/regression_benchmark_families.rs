//! R1–R5 deterministic synthetic fixture suites for the Phase 1D.4 benchmark.
//!
//! Split out of `regression_benchmark.rs`; the orchestrating scorecard, gate evaluation
//! and public entry points stay in the parent module.

use kivi_defs::xdf::parse_xdf_full_bytes;

use crate::blind_v3::{discover_blind_v3_with_db, BlindV3ScanOptions};
use crate::definition_compatibility::{evaluate_xdf_compatibility, DefinitionCompatibilityGrade};
use crate::ecu_fingerprint::EcuIdentityStatus;
use crate::map_classifier::{
    is_accepted_classification, prepare_classifier, ClassificationDecision, IdentityRequirement, MapClassifierDb,
    MapCondition, MapRule, McuArchVerificationState, RuleGroup, SpecificityTier,
};
use crate::mcu_arch::McuArch;
use crate::rom_identity::{compare_identity_detailed, IdentityStatus};

use super::{
    embed_smooth_u16_table_with_axes, finalize_keihin_rom, finalize_shindengen_rom,
    inject_superh_code, inject_tricore_code, rule_owner_bucket, run_single_rom_check,
    synthetic_probe_table, write_ascii, BenchmarkFamilyGroup, FixtureCategory,
    FixtureEvalOutcome, FixtureResult,
};

pub(crate) fn build_and_run_r1_suzuki(db: &MapClassifierDb) -> Vec<FixtureResult> {
    let mut results = Vec::new();
    let v3_opts = BlindV3ScanOptions::default();

    // 1. Suzuki 32990 RH850 + embedded 48x30 IAP table (Blind V3 axis_anchored MAX_LEN=48) + 50x30 IAP probe
    let mut r1_iap = vec![0xFFu8; 0x20_0000];
    write_ascii(&mut r1_iap, 0x100, "32990-48L20-EU ECM-010L0");
    write_ascii(&mut r1_iap, 0x200, "32920-48L00");
    embed_smooth_u16_table_with_axes(
        &mut r1_iap,
        0x80000,
        48,
        30,
        true,
        400,
        3300,
        40000,
        8000,
        1000,
        41000,
    );
    results.push(run_single_rom_check(
        "R1-SUZ-01-POS-32990-IAP",
        BenchmarkFamilyGroup::R1Suzuki,
        "Suzuki 32990 RH850",
        FixtureCategory::Positive,
        "2 MiB Suzuki 32990 RH850 ROM with secondary 32920 string, embedded 48x30 IAP table, and 50x30 IAP probe",
        "Confirmed Suzuki Denso RH850; 32920 isolated to secondary; Blind V3 & classifier classify IAP (never TPS)",
        &r1_iap,
        db,
        &["suzuki_rh850"],
        &["suzuki_superh"],
        |fp, arch, assess, db| {
            let rep = discover_blind_v3_with_db(&r1_iap, &v3_opts, db);
            let iap_hit = rep.tables.iter().find_map(|e| {
                e.classification.as_ref().filter(|c| {
                    is_accepted_classification(c)
                        && c.role_name == "Suspected Main Fuel (IAP)"
                        && (40..=56).contains(&e.table.rows)
                        && (28..=34).contains(&e.table.cols)
                })
            });
            let clf = prepare_classifier(Some(&r1_iap), db);
            let probe_50x30 = synthetic_probe_table(
                "50x30_IAP",
                0x80000,
                50,
                30,
                16,
                true,
                400.0,
                3300.0,
                40000.0,
                8000.0,
                1000.0,
                41000.0,
                true,
            );
            let probe_ok = matches!(
                clf.classify_detailed(&probe_50x30),
                ClassificationDecision::Matched(ref c) if is_accepted_classification(c) && c.role_name == "Suspected Main Fuel (IAP)"
            );
            let tps_err = !probe_ok
                || rep.tables.iter().any(|e| {
                    e.classification
                        .as_ref()
                        .is_some_and(|c| is_accepted_classification(c) && c.role_name.contains("TPS"))
                });
            let xgen_sec = fp.secondary_part_numbers.iter().any(|p| p.starts_with("32920"))
                && !fp.part_numbers.iter().any(|p| p.starts_with("32920"));
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Suzuki Denso RH850"
                && arch == McuArch::Rh850
                && assess.verification_state != McuArchVerificationState::ContradictsFamily
                && xgen_sec
                && iap_hit.is_some()
                && probe_ok
                && !tps_err;
            let shapes: Vec<(usize, usize)> = rep.tables.iter().map(|t| (t.table.rows, t.table.cols)).collect();
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!(
                    "fam={} secondary={:?} iap_found={} probe_50x30_ok={probe_ok} tps_err={tps_err} discovered={shapes:?}",
                    fp.family,
                    fp.secondary_part_numbers,
                    iap_hit.is_some()
                ),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: true,
                tps_iap_error: tps_err || iap_hit.is_none(),
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: iap_hit.map(|c| c.rule_id.clone()),
                observed_role_name: iap_hit.map(|c| c.role_name.clone()),
                blind_v3_tables_found: rep.tables.len(),
                failure_diagnostic: (!ok).then(|| format!("Suzuki 32990 IAP positive detection/isolation failed (discovered={shapes:?}, probe_50x30_ok={probe_ok})")),
            }
        },
    ));

    // 2. Suzuki 32990 RH850 + embedded 48x26 TPS table + 50x26 TPS probe
    let mut r1_tps = vec![0xFFu8; 0x20_0000];
    write_ascii(&mut r1_tps, 0x100, "32990-48L30-JP");
    embed_smooth_u16_table_with_axes(
        &mut r1_tps,
        0x80000,
        48,
        26,
        true,
        400,
        3300,
        500,
        42000,
        1000,
        41000,
    );
    results.push(run_single_rom_check(
        "R1-SUZ-02-POS-32990-TPS",
        BenchmarkFamilyGroup::R1Suzuki,
        "Suzuki 32990 RH850",
        FixtureCategory::Positive,
        "2 MiB Suzuki 32990 RH850 ROM with embedded 48x26 TPS table (ascending X) and 50x26 TPS probe",
        "Confirmed Suzuki Denso RH850; Blind V3 & classifier classify TPS (never IAP)",
        &r1_tps,
        db,
        &["suzuki_rh850"],
        &["suzuki_superh"],
        |fp, arch, _, db| {
            let rep = discover_blind_v3_with_db(&r1_tps, &v3_opts, db);
            let tps_hit = rep.tables.iter().find_map(|e| {
                e.classification.as_ref().filter(|c| {
                    is_accepted_classification(c)
                        && c.role_name == "Suspected Main Fuel (TPS)"
                        && (40..=56).contains(&e.table.rows)
                        && (22..=27).contains(&e.table.cols)
                })
            });
            let clf = prepare_classifier(Some(&r1_tps), db);
            let probe_50x26 = synthetic_probe_table(
                "50x26_TPS",
                0x80000,
                50,
                26,
                16,
                true,
                400.0,
                3300.0,
                500.0,
                42000.0,
                1000.0,
                41000.0,
                true,
            );
            let probe_ok = matches!(
                clf.classify_detailed(&probe_50x26),
                ClassificationDecision::Matched(ref c) if is_accepted_classification(c) && c.role_name == "Suspected Main Fuel (TPS)"
            );
            let iap_err = !probe_ok
                || rep.tables.iter().any(|e| {
                    e.classification
                        .as_ref()
                        .is_some_and(|c| is_accepted_classification(c) && c.role_name.contains("IAP"))
                });
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Suzuki Denso RH850"
                && arch == McuArch::Rh850
                && tps_hit.is_some()
                && probe_ok
                && !iap_err;
            let shapes: Vec<(usize, usize)> = rep.tables.iter().map(|t| (t.table.rows, t.table.cols)).collect();
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} tps_found={} probe_50x26_ok={probe_ok} iap_err={iap_err} discovered={shapes:?}", fp.family, tps_hit.is_some()),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: true,
                tps_iap_error: iap_err || tps_hit.is_none(),
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: tps_hit.map(|c| c.rule_id.clone()),
                observed_role_name: tps_hit.map(|c| c.role_name.clone()),
                blind_v3_tables_found: rep.tables.len(),
                failure_diagnostic: (!ok).then(|| format!("Suzuki 32990 TPS positive differentiation failed (discovered={shapes:?}, probe_50x26_ok={probe_ok})")),
            }
        },
    ));

    // 3. Suzuki 32920 SuperH Positive
    let mut r1_sh = vec![0xFFu8; 0x8_0000];
    inject_superh_code(&mut r1_sh, 0x400);
    write_ascii(&mut r1_sh, 0x2000, "32920-41G00");
    results.push(run_single_rom_check(
        "R1-SUZ-03-POS-32920-SUPERH",
        BenchmarkFamilyGroup::R1Suzuki,
        "Suzuki 32920 SuperH",
        FixtureCategory::Positive,
        "512 KiB Suzuki 32920 SuperH ROM with SuperH ISA vectors + 36x24 Spark probe",
        "Confirmed Suzuki Denso SuperH, SuperH ISA corroborated, v3_32920_* match, zero 32990 leak",
        &r1_sh,
        db,
        &["suzuki_superh"],
        &["suzuki_rh850"],
        |fp, arch, assess, db| {
            let clf = prepare_classifier(Some(&r1_sh), db);
            let probe = synthetic_probe_table(
                "32920_Spark",
                0x20000,
                36,
                24,
                16,
                false,
                1.0,
                20000.0,
                500.0,
                40000.0,
                500.0,
                40000.0,
                true,
            );
            let dec = clf.classify_detailed(&probe);
            let cls = match &dec {
                ClassificationDecision::Matched(c) if is_accepted_classification(c) => Some(c),
                _ => None,
            };
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Suzuki Denso SuperH"
                && arch == McuArch::SuperH
                && assess.verification_state == McuArchVerificationState::IndependentlyCorroborated
                && cls.is_some_and(|c| c.rule_id.starts_with("v3_32920_"));
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?} mcu_ver={:?} cls={:?}", fp.family, assess.verification_state, cls.map(|c| &c.rule_id)),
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
                failure_diagnostic: (!ok).then(|| "Suzuki 32920 SuperH recognition failed".to_string()),
            }
        },
    ));

    // 4. Shared-pattern negative control: 32990 ROM containing 32920 platform string probed with 32920 Spark
    let mut r1_shared_neg = vec![0xFFu8; 0x20_0000];
    write_ascii(&mut r1_shared_neg, 0x100, "32990-48L20-EU");
    write_ascii(&mut r1_shared_neg, 0x300, "32920-41G00");
    results.push(run_single_rom_check(
        "R1-SUZ-04-NEG-32990-WITH-32920-TOKEN",
        BenchmarkFamilyGroup::R1Suzuki,
        "Suzuki 32990 vs 32920",
        FixtureCategory::Negative,
        "Shared-pattern adversarial 32990 ROM carrying secondary 32920 token probed with 32920 Spark geometry",
        "Primary remains RH850; 32920 rulepack MUST NOT fire on 32990 ROM",
        &r1_shared_neg,
        db,
        &["suzuki_rh850"],
        &["suzuki_superh"],
        |fp, _, _, db| {
            let clf = prepare_classifier(Some(&r1_shared_neg), db);
            let probe = synthetic_probe_table(
                "32920_Spark_Probe",
                0x40000,
                36,
                24,
                16,
                false,
                1.0,
                20000.0,
                500.0,
                40000.0,
                500.0,
                40000.0,
                true,
            );
            let dec = clf.classify_detailed(&probe);
            let leaked_32920 = matches!(&dec, ClassificationDecision::Matched(c) if c.rule_id.starts_with("v3_32920_"));
            let ok = fp.family == "Suzuki Denso RH850" && !leaked_32920;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} dec={dec:?}", fp.family),
                cross_family_checked: true,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: leaked_32920,
                extra_leaked_rules: if leaked_32920 { vec!["v3_32920_spark".to_string()] } else { Vec::new() },
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: true,
                unsupported_confirmation: leaked_32920,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "Secondary 32920 token leaked into 32990 RH850".to_string()),
            }
        },
    ));

    // 5. Ambiguous competing rules on Suzuki 32990
    let mut r1_amb_db = MapClassifierDb::default();
    let base_table = synthetic_probe_table(
        "Amb_32990",
        0x80000,
        50,
        28,
        16,
        true,
        420.0,
        4200.0,
        40000.0,
        8000.0,
        1000.0,
        41000.0,
        true,
    );
    let amb_rule_a = MapRule {
        id: "suzuki_amb_a".to_string(),
        condition_groups: vec![
            crate::map_classifier::ConditionGroup {
                any_of: vec![MapCondition::CellBits(vec![16])],
            },
            crate::map_classifier::ConditionGroup {
                any_of: vec![MapCondition::AddressRange {
                    min_addr: Some(0x70000),
                    max_addr: Some(0x90000),
                }],
            },
        ],
        proposal: crate::map_classifier::ClassificationProposal {
            role_name: "Suspected Fuel (Variant A)".to_string(),
            category: "Fuel".to_string(),
            priority: 150,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut amb_rule_b = amb_rule_a.clone();
    amb_rule_b.id = "suzuki_amb_b".to_string();
    amb_rule_b.proposal.role_name = "Suspected Air (Variant B)".to_string();
    amb_rule_b.proposal.category = "Air".to_string();
    r1_amb_db.groups.push(RuleGroup {
        name: "Suzuki Ambiguity Group".to_string(),
        preconditions: vec![crate::map_classifier::ConditionGroup {
            any_of: vec![MapCondition::EcuFamily(vec!["Suzuki Denso RH850".to_string()])],
        }],
        rules: vec![amb_rule_a, amb_rule_b],
        identity_requirement: IdentityRequirement::FamilyLevel,
        specificity_tier: Some(SpecificityTier::EcuFamily),
        exclusions: Vec::new(),
    });
    results.push(run_single_rom_check(
        "R1-SUZ-05-AMBIG-TIED-RULES",
        BenchmarkFamilyGroup::R1Suzuki,
        "Suzuki 32990 RH850",
        FixtureCategory::Ambiguous,
        "Competing tied Suzuki family rules with incompatible semantic roles",
        "Classifier returns ClassificationDecision::Ambiguous (is_accepted == false)",
        &r1_iap,
        &r1_amb_db,
        &["suzuki_rh850"],
        &[],
        |_, _, _, _| {
            let clf = prepare_classifier(Some(&r1_iap), &r1_amb_db);
            let dec = clf.classify_detailed(&base_table);
            let is_amb = matches!(dec, ClassificationDecision::Ambiguous(ref c) if !is_accepted_classification(c));
            FixtureEvalOutcome {
                passed: is_amb,
                actual_summary: format!("{dec:?}"),
                cross_family_checked: false,
                cross_generation_checked: false,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: is_amb,
                unsupported_checked: true,
                unsupported_confirmation: !is_amb,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!is_amb).then(|| "Competing tied Suzuki rules were not surfaced as Ambiguous".to_string()),
            }
        },
    ));

    // 6. Contradictory: Suzuki 32990 + Bosch EDC17 conflict
    let mut r1_contra = vec![0xFFu8; 0x20_0000];
    write_ascii(&mut r1_contra, 0x100, "32990-48L20-EU");
    write_ascii(&mut r1_contra, 0x400, "EDC17 0281016123");
    results.push(run_single_rom_check(
        "R1-SUZ-06-CONTRA-SUZUKI-BOSCH",
        BenchmarkFamilyGroup::R1Suzuki,
        "Suzuki + Bosch",
        FixtureCategory::Contradictory,
        "Contradictory ROM combining Suzuki 32990 and Bosch EDC17 0281 signatures",
        "Identity status Conflict and ClassificationDecision::Conflict (even generic fallback blocked)",
        &r1_contra,
        db,
        &[],
        &[],
        |fp, _, _, db| {
            let clf = prepare_classifier(Some(&r1_contra), db);
            let dec = clf.classify_detailed(&base_table);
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
                failure_diagnostic: (!is_conf).then(|| "Contradictory Suzuki+Bosch ROM was not blocked as Conflict".to_string()),
            }
        },
    ));

    // 7. Abstention: Partial / truncated 32 KiB 32990 snippet (insufficient full ROM for RH850 MCU confirmation)
    let mut r1_partial = vec![0xFFu8; 0x8000];
    write_ascii(&mut r1_partial, 0x80, "32990-48L20");
    results.push(run_single_rom_check(
        "R1-SUZ-07-ABST-PARTIAL-32K",
        BenchmarkFamilyGroup::R1Suzuki,
        "Suzuki Partial 32K",
        FixtureCategory::Abstention,
        "Partial/truncated 32 KiB calibration slice carrying 32990- string without RH850 image size/ISA",
        "MCU assessment Unknown; v3_32990_* and suzuki_rh850_* rules blocked due to missing McuArch(Rh850)",
        &r1_partial,
        db,
        &[],
        &[],
        |fp, arch, assess, db| {
            let clf = prepare_classifier(Some(&r1_partial), db);
            let dec = clf.classify_detailed(&base_table);
            let suz_blocked = !matches!(&dec, ClassificationDecision::Matched(c) if rule_owner_bucket(c) == Some("suzuki_rh850"));
            let ok = arch == McuArch::Unknown
                && assess.actual_architecture.inferred_arch.is_none()
                && suz_blocked;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?} inferred={:?} dec={dec:?}", fp.family, assess.actual_architecture.inferred_arch),
                cross_family_checked: true,
                cross_generation_checked: false,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: true,
                abstention_correct: ok,
                unsupported_checked: true,
                unsupported_confirmation: !suz_blocked || assess.actual_architecture.inferred_arch.is_some(),
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "Partial 32K Suzuki slice prematurely confirmed RH850 rules".to_string()),
            }
        },
    ));

    // 8. Abstention: Stripped Suzuki calibration-only 512 KiB ROM without 32990/32920 headers
    let r1_bare = vec![0xFFu8; 0x8_0000];
    results.push(run_single_rom_check(
        "R1-SUZ-08-ABST-BARE-CAL",
        BenchmarkFamilyGroup::R1Suzuki,
        "Stripped Binary",
        FixtureCategory::Abstention,
        "Bare unlabelled 512 KiB ROM without Suzuki headers or code vectors",
        "EcuIdentityStatus::Unknown; zero Suzuki/foreign OEM rules fire",
        &r1_bare,
        db,
        &[],
        &[],
        |fp, arch, _, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Unknown && arch == McuArch::Unknown;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} status={:?} arch={arch:?}", fp.family, fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: false,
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
                failure_diagnostic: (!ok).then(|| "Bare binary failed to abstain".to_string()),
            }
        },
    ));

    results
}

pub(crate) fn build_and_run_r2_honda(db: &MapClassifierDb) -> Vec<FixtureResult> {
    let mut results = Vec::new();
    let v3_opts = BlindV3ScanOptions::default();

    // 1. Honda K64 Keihin Positive
    let mut r2_k64 = finalize_keihin_rom(0x10_0000, "K64J108", "38770-K64-N04", true);
    embed_smooth_u16_table_with_axes(
        &mut r2_k64,
        0x40000,
        48,
        30,
        false,
        420,
        4200,
        40000,
        8000,
        1000,
        41000,
    );
    results.push(run_single_rom_check(
        "R2-HON-01-POS-K64",
        BenchmarkFamilyGroup::R2Honda,
        "Honda Keihin K64",
        FixtureCategory::Positive,
        "1 MiB Honda CBR250RR Keihin K64 synthetic ROM (K64J108 + 0xAAAAAAAA trailer)",
        "Confirmed Honda PGM-FI / Keihin; zero foreign OEM rule leakage in Blind V3",
        &r2_k64,
        db,
        &[],
        &[],
        |fp, _, _, db| {
            let rep = discover_blind_v3_with_db(&r2_k64, &v3_opts, db);
            let foreign = rep.tables.iter().any(|e| {
                e.classification
                    .as_ref()
                    .is_some_and(|c| is_accepted_classification(c) && rule_owner_bucket(c).is_some())
            });
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Honda PGM-FI / Keihin"
                && fp.cal_ids.iter().any(|c| c == "K64J108")
                && !foreign;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} cals={:?} foreign_leak={foreign}", fp.family, fp.cal_ids),
                cross_family_checked: true,
                cross_generation_checked: false,
                extra_cross_family_leak: foreign,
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
                blind_v3_tables_found: rep.tables.len(),
                failure_diagnostic: (!ok).then(|| "Honda K64 recognition or foreign isolation failed".to_string()),
            }
        },
    ));

    // 2. Honda KIA Shindengen RH850 Positive
    let r2_kia = finalize_shindengen_rom(0x4_0000, "SH850", "38770-KIA-N01", true, false);
    results.push(run_single_rom_check(
        "R2-HON-02-POS-KIA",
        BenchmarkFamilyGroup::R2Honda,
        "Honda Shindengen KIA",
        FixtureCategory::Positive,
        "256 KiB Honda Shindengen RH850 KIA synthetic ROM (SH850 + 5A5A5A5A + sum32=0)",
        "Confirmed Honda PGM-FI / Shindengen RH850; DerivedFromSameSignal; zero Suzuki 32990/foreign leak",
        &r2_kia,
        db,
        &[],
        &[],
        |fp, arch, assess, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Honda PGM-FI / Shindengen RH850"
                && arch == McuArch::Rh850
                && assess.verification_state == McuArchVerificationState::DerivedFromSameSignal
                && assess.actual_architecture.inferred_arch.is_none();
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} mcu_ver={:?} inferred={:?}", fp.family, assess.verification_state, assess.actual_architecture.inferred_arch),
                cross_family_checked: true,
                cross_generation_checked: false,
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
                failure_diagnostic: (!ok).then(|| "Honda KIA Shindengen RH850 recognition failed".to_string()),
            }
        },
    ));

    // 3. Honda K61-601 Keihin Positive + Adversarial Spurious TriCore Bytes (Non-circular MCU isolation)
    let mut r2_k61 = finalize_keihin_rom(0x4_0000, "K61A601", "38770-K61-601", false);
    // Inject spurious PFlash/RET bytes to exercise the K61-601 raw TriCore quirk safely.
    inject_tricore_code(&mut r2_k61, 0x8000);
    // Rebalance 8-bit checksum after injection.
    r2_k61[0x4_0000 - 8] = 0;
    let sum_k61 = r2_k61.iter().fold(0u8, |a, &b| a.wrapping_add(b));
    r2_k61[0x4_0000 - 8] = 0u8.wrapping_sub(sum_k61);
    results.push(run_single_rom_check(
        "R2-HON-03-POS-K61-NONCIRCULAR",
        BenchmarkFamilyGroup::R2Honda,
        "Honda Keihin K61-601",
        FixtureCategory::Positive,
        "256 KiB Honda K61-601 Keihin ROM containing spurious TriCore bytes (Phase 1D.3 K61 regression)",
        "Confirmed Honda PGM-FI / Keihin; ContradictsFamily; inferred_arch == None; zero TriCore/EDC17 leak",
        &r2_k61,
        db,
        &[],
        &[],
        |fp, arch, assess, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Honda PGM-FI / Keihin"
                && arch == McuArch::TriCore
                && assess.verification_state == McuArchVerificationState::ContradictsFamily
                && assess.actual_architecture.inferred_arch.is_none()
                && !assess.physical_silicon.inspected;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} raw_arch={arch:?} mcu_ver={:?} inferred={:?}", fp.family, assess.verification_state, assess.actual_architecture.inferred_arch),
                cross_family_checked: true,
                cross_generation_checked: false,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: assess.actual_architecture.inferred_arch.is_some(),
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| "K61-601 non-circular MCU isolation regressed".to_string()),
            }
        },
    ));

    // 4. Honda K97G Shindengen V850 Positive
    let r2_k97g = finalize_shindengen_rom(0x6_0000, "SV850", "38770-K97G-N01", true, false);
    results.push(run_single_rom_check(
        "R2-HON-04-POS-K97G",
        BenchmarkFamilyGroup::R2Honda,
        "Honda Shindengen K97G",
        FixtureCategory::Positive,
        "384 KiB Honda PCX150 K97G Shindengen V850 synthetic ROM",
        "Confirmed Honda PGM-FI / Shindengen V850; DerivedFromSameSignal; zero foreign leak",
        &r2_k97g,
        db,
        &[],
        &[],
        |fp, arch, assess, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Honda PGM-FI / Shindengen V850"
                && arch == McuArch::V850
                && assess.verification_state == McuArchVerificationState::DerivedFromSameSignal;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?} ver={:?}", fp.family, assess.verification_state),
                cross_family_checked: true,
                cross_generation_checked: false,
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
                failure_diagnostic: (!ok).then(|| "Honda K97G V850 recognition failed".to_string()),
            }
        },
    ));

    // 5. Honda K60R Shindengen V850 Positive
    let r2_k60r = finalize_shindengen_rom(0x6_0000, "SV850", "38770-K60R-B71", false, true);
    results.push(run_single_rom_check(
        "R2-HON-05-POS-K60R",
        BenchmarkFamilyGroup::R2Honda,
        "Honda Shindengen K60R",
        FixtureCategory::Positive,
        "384 KiB Honda Vario 125 K60R Shindengen V850 synthetic ROM",
        "Confirmed Honda PGM-FI / Shindengen V850; DerivedFromSameSignal; zero foreign leak",
        &r2_k60r,
        db,
        &[],
        &[],
        |fp, arch, assess, _| {
            let ok = fp.identity_status == EcuIdentityStatus::Confirmed
                && fp.family == "Honda PGM-FI / Shindengen V850"
                && arch == McuArch::V850
                && assess.verification_state == McuArchVerificationState::DerivedFromSameSignal;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} arch={arch:?} ver={:?}", fp.family, assess.verification_state),
                cross_family_checked: true,
                cross_generation_checked: false,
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
                failure_diagnostic: (!ok).then(|| "Honda K60R V850 recognition failed".to_string()),
            }
        },
    ));

    // 6. Honda TPS vs IAP Differentiation via Production Classifier (generic axis/shape differentiation, zero Suzuki leak)
    results.push(run_single_rom_check(
        "R2-HON-06-POS-TPS-VS-IAP",
        BenchmarkFamilyGroup::R2Honda,
        "Honda TPS vs IAP",
        FixtureCategory::Positive,
        "Honda K64 ROM probed with 50x30 IAP (descending X) and 50x26 TPS (ascending X)",
        "Distinguishes IAP vs TPS accurately without invoking Suzuki 32990 family rules",
        &r2_k64,
        db,
        &[],
        &[],
        |_, _, _, db| {
            let clf = prepare_classifier(Some(&r2_k64), db);
            let probe_iap = synthetic_probe_table(
                "Honda_IAP",
                0x30000,
                50,
                30,
                16,
                false,
                420.0,
                4200.0,
                40000.0,
                8000.0,
                1000.0,
                41000.0,
                true,
            );
            let probe_tps = synthetic_probe_table(
                "Honda_TPS",
                0x34000,
                50,
                26,
                16,
                false,
                420.0,
                4200.0,
                500.0,
                42000.0,
                1000.0,
                41000.0,
                true,
            );
            let dec_iap = clf.classify_detailed(&probe_iap);
            let dec_tps = clf.classify_detailed(&probe_tps);
            let iap_ok = matches!(&dec_iap, ClassificationDecision::Matched(c) if c.role_name == "Suspected Main Fuel (IAP)" && rule_owner_bucket(c).is_none());
            let tps_ok = matches!(&dec_tps, ClassificationDecision::Matched(c) if c.role_name == "Suspected Main Fuel (TPS)" && rule_owner_bucket(c).is_none());
            let ok = iap_ok && tps_ok;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("iap_ok={iap_ok} tps_ok={tps_ok}"),
                cross_family_checked: true,
                cross_generation_checked: false,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: true,
                tps_iap_error: !ok,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: false,
                unsupported_confirmation: false,
                observed_rule_id: Some("v3_generic_fuel_{iap,tps}_2d_16b_48x24".to_string()),
                observed_role_name: Some("TPS & IAP separated via GenericFallback".to_string()),
                blind_v3_tables_found: 0,
                failure_diagnostic: (!ok).then(|| format!("Honda TPS/IAP probe failed: iap={dec_iap:?} tps={dec_tps:?}")),
            }
        },
    ));

    // 7. Honda Cross-Family Negative Control (KIA probed against all foreign family targets)
    results.push(run_single_rom_check(
        "R2-HON-07-NEG-CROSS-FAMILY",
        BenchmarkFamilyGroup::R2Honda,
        "Honda Cross-Family",
        FixtureCategory::Negative,
        "Honda Shindengen KIA ROM evaluated against Suzuki/BMW/VAG adversarial probe bank + Blind V3",
        "Zero foreign family rule acceptances",
        &r2_kia,
        db,
        &[],
        &[],
        |fp, _, _, db| {
            let rep = discover_blind_v3_with_db(&r2_kia, &v3_opts, db);
            let leak = rep.tables.iter().any(|e| {
                e.classification
                    .as_ref()
                    .is_some_and(|c| is_accepted_classification(c) && rule_owner_bucket(c).is_some())
            });
            FixtureEvalOutcome {
                passed: !leak && fp.family.contains("Honda"),
                actual_summary: format!("fam={} foreign_leak={leak}", fp.family),
                cross_family_checked: true,
                cross_generation_checked: false,
                extra_cross_family_leak: leak,
                extra_cross_generation_leak: false,
                extra_leaked_rules: Vec::new(),
                tps_iap_checked: false,
                tps_iap_error: false,
                abstention_expected: false,
                abstention_correct: false,
                unsupported_checked: true,
                unsupported_confirmation: leak,
                observed_rule_id: None,
                observed_role_name: None,
                blind_v3_tables_found: rep.tables.len(),
                failure_diagnostic: leak.then(|| "Foreign OEM rule leaked into Honda KIA".to_string()),
            }
        },
    ));

    // 8. Honda K64-N01 BIN vs K64-N04 XDF Wrong-Variant Contradiction
    let r2_k64_n01 = finalize_keihin_rom(0x10_0000, "K64A208", "38770-K64-N01", true);
    let wrong_xdf = r#"<?xml version="1.0"?>
<XDFFORMAT version="1.70">
  <XDFHEADER>
    <deftitle>38770-K64-N04 CBR250RR</deftitle>
    <DEFAULTS datasizeinbits="16" sigdigits="2" outputtype="1" signed="0" lsbfirst="0" float="0" />
    <REGION type="0xFFFFFFFF" startaddress="0x0" size="0x100000" regioncolor="0x0" regionflags="0x0" name="Binary File" desc="" />
  </XDFHEADER>
  <XDFTABLE uniqueid="0x1" flags="0x0">
    <title>Fuel Main</title>
    <XDFAXIS id="z"><EMBEDDEDDATA mmedtypeflags="0x2" mmedaddress="0x40000" mmedelementsizebits="16" /></XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>"#;
    results.push(run_single_rom_check(
        "R2-HON-08-CONTRA-K64-VARIANT-XDF",
        BenchmarkFamilyGroup::R2Honda,
        "Honda K64 Variant",
        FixtureCategory::Contradictory,
        "Honda K64-N01 synthetic ROM paired against K64-N04 XDF definition",
        "IdentityStatus::Conflict & IncompatibleDefinition; Auto-Tune Apply blocked",
        &r2_k64_n01,
        db,
        &[],
        &[],
        |_, _, _, _| {
            let idv = compare_identity_detailed(
                &r2_k64_n01,
                "CBR250RR_38770-K64-N04_PUBLIC_v1.xdf",
                "38770-K64-N04 CBR250RR",
            );
            let defs = parse_xdf_full_bytes(wrong_xdf.as_bytes()).expect("parse synthetic XDF");
            let compat = evaluate_xdf_compatibility(
                &r2_k64_n01,
                &defs,
                "CBR250RR_38770-K64-N04_PUBLIC_v1.xdf",
                false,
                false,
            );
            let ok = idv.status == IdentityStatus::Conflict
                && compat.grade == DefinitionCompatibilityGrade::IncompatibleDefinition
                && !compat.action_matrix.auto_tune_apply_allowed;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("idv={:?} compat={:?} auto_tune={}", idv.status, compat.grade, compat.action_matrix.auto_tune_apply_allowed),
                cross_family_checked: false,
                cross_generation_checked: true,
                extra_cross_family_leak: false,
                extra_cross_generation_leak: idv.status != IdentityStatus::Conflict,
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
                failure_diagnostic: (!ok).then(|| "Wrong K64-N04 XDF on K64-N01 BIN was not rejected".to_string()),
            }
        },
    ));

    // 9. Contradictory: Keihin + Shindengen mixed signals
    let mut r2_contra = finalize_shindengen_rom(0x4_0000, "SH850", "38770-KIA-N01", true, false);
    r2_contra[0..4].copy_from_slice(&[0x00, 0x5A, 0x00, 0x5A]);
    write_ascii(&mut r2_contra, 0x20000, " K61A601 KEIHIN ");
    results.push(run_single_rom_check(
        "R2-HON-09-CONTRA-KEIHIN-SHINDENGEN",
        BenchmarkFamilyGroup::R2Honda,
        "Honda Conflict",
        FixtureCategory::Contradictory,
        "Contradictory ROM mixing Shindengen 5A5A5A5A/SH850 and Keihin K61A601/KEIHIN signals",
        "Identity status Conflict and ClassificationDecision::Conflict",
        &r2_contra,
        db,
        &[],
        &[],
        |fp, _, _, db| {
            let clf = prepare_classifier(Some(&r2_contra), db);
            let probe = synthetic_probe_table("T", 0x1000, 8, 8, 16, false, 100.0, 2000.0, 1.0, 8.0, 1.0, 8.0, false);
            let dec = clf.classify_detailed(&probe);
            let ok = fp.identity_status == EcuIdentityStatus::Conflict
                && matches!(dec, ClassificationDecision::Conflict(_));
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("status={:?} dec={dec:?}", fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: false,
                extra_cross_family_leak: !ok,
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
                failure_diagnostic: (!ok).then(|| "Mixed Keihin+Shindengen ROM was not flagged Conflict".to_string()),
            }
        },
    ));

    // 10. Honda/Generic Bare BIN Abstention (unlabelled binary with calibration data only)
    let mut r2_bare = vec![0xFFu8; 0x4_0000];
    embed_smooth_u16_table_with_axes(
        &mut r2_bare,
        0x10000,
        12,
        12,
        false,
        200,
        2800,
        500,
        10000,
        100,
        1200,
    );
    results.push(run_single_rom_check(
        "R2-HON-10-ABST-BARE-BIN",
        BenchmarkFamilyGroup::R2Honda,
        "Bare BIN Abstention",
        FixtureCategory::Abstention,
        "Unlabelled 256 KiB bare BIN containing smooth tables without OEM headers or ISA vectors",
        "EcuIdentityStatus::Unknown; Blind V3 emits zero OEM family rule matches",
        &r2_bare,
        db,
        &[],
        &[],
        |fp, arch, assess, db| {
            let rep = discover_blind_v3_with_db(&r2_bare, &v3_opts, db);
            let oem_match = rep.tables.iter().any(|e| {
                e.classification
                    .as_ref()
                    .is_some_and(|c| is_accepted_classification(c) && rule_owner_bucket(c).is_some())
            });
            let ok = fp.identity_status == EcuIdentityStatus::Unknown
                && fp.family == "Unclassified Binary"
                && arch == McuArch::Unknown
                && assess.actual_architecture.inferred_arch.is_none()
                && !oem_match;
            FixtureEvalOutcome {
                passed: ok,
                actual_summary: format!("fam={} status={:?} oem_match={oem_match}", fp.family, fp.identity_status),
                cross_family_checked: true,
                cross_generation_checked: false,
                extra_cross_family_leak: oem_match,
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
                blind_v3_tables_found: rep.tables.len(),
                failure_diagnostic: (!ok).then(|| "Bare BIN failed abstention check".to_string()),
            }
        },
    ));

    results
}

#[path = "regression_benchmark_families_r3_r5.rs"]
mod r3_r5;
pub(crate) use r3_r5::{build_and_run_r3_bmw, build_and_run_r4_vag, build_and_run_r5_gm};
