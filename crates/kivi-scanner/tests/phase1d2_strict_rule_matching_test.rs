//! Phase 1D.2 strict rule matching, signature semantics, precondition validation,
//! and real-ROM regression guards (cross-generation isolation, TPS/IAP separation, Honda negative controls).

use std::collections::HashSet;
use std::path::Path;

use kivi_defs::xdf::parse_xdf_full_bytes;
use kivi_scanner::blind_automap::{BlindAxis, BlindTable, SuggestedScaling};
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::map_classifier::{
    classify_blind_table, classify_blind_table_with_context, is_accepted_classification,
    prepare_classifier, validate_classifier_db, AxisDirectionKind, AxisSelector,
    ClassificationDecision, ClassificationProposal, ClassificationStatus,
    ClassifierIdentityContext, ClassifierIdentityState, ConditionGroup, IdentityRequirement,
    MapClassifierDb, MapCondition, MapRule, McuArchVerificationState, RuleGroup,
    SignatureMatchMode, SignatureSpec, SpecificityTier,
};
use kivi_scanner::mcu_arch::McuArch;
use kivi_scanner::rule_distiller::load_merged_v3_db;
use kivi_scanner::stock_registry::compute_rom_sha256_hex;

fn synthetic_table(rows: usize, cols: usize, address: usize, min_v: f64, max_v: f64) -> BlindTable {
    let mut matrix = vec![vec![min_v; cols]; rows];
    if rows > 0 && cols > 0 {
        matrix[0][cols - 1] = max_v;
    }
    BlindTable {
        address,
        rows,
        cols,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: min_v,
        raw_max: max_v,
        matrix,
        x_axis: None,
        y_axis: None,
        suggested_scaling: SuggestedScaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 0,
            rationale: "synthetic".to_string(),
        },
        label: "Synthetic".to_string(),
        is_signed: false,
        is_float: false,
        is_curve: rows <= 1,
        detector_source: "synthetic_test".to_string(),
        is_flat: (max_v - min_v).abs() < 1e-9,
        quality_score: 0.9,
    }
}

fn rule_with_conds(id: &str, role: &str, category: &str, priority: u32, conds: Vec<MapCondition>) -> MapRule {
    MapRule {
        id: id.to_string(),
        description: format!("Synthetic {id}"),
        condition_groups: conds
            .into_iter()
            .map(|c| ConditionGroup { any_of: vec![c] })
            .collect(),
        proposal: ClassificationProposal {
            role_name: role.to_string(),
            category: category.to_string(),
            unit: "raw".to_string(),
            factor: 1.0,
            offset: 0.0,
            decimals: 1,
            priority,
        },
        ..Default::default()
    }
}

#[test]
fn negative_signature_matching_rejects_substrings_invalid_wildcards_and_empty_legacy_anchors() {
    let mut rom = vec![0u8; 0x200];
    rom[0x10..0x18].copy_from_slice(b"MS430069");
    rom[0x30..0x3E].copy_from_slice(b"32990-48L20-EU");
    rom[0x60..0x64].copy_from_slice(&[0x01, 0x02, 0x03, 0x04]);

    let tbl = synthetic_table(8, 8, 0x100, 10.0, 250.0);

    // 1. Partial substring must NOT satisfy ExactToken.
    let db_exact = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Exact Test".to_string(),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::Signature(SignatureSpec {
                    mode: SignatureMatchMode::ExactToken,
                    pattern: "MS43".to_string(),
                    ..Default::default()
                })],
            }],
            rules: vec![rule_with_conds("exact_ms43", "Suspected Fuel", "Fuel", 100, vec![MapCondition::IsCurve(false)])],
            ..Default::default()
        }],
    };
    assert!(classify_blind_table(&tbl, Some(&rom), &db_exact).is_none());

    // 2. Generation-bridging wildcard (329*-48L20-EU) fails validation & never matches.
    let db_bad_wc = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Bad Wildcard".to_string(),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::Signature(SignatureSpec {
                    mode: SignatureMatchMode::ExplicitWildcard,
                    pattern: "329*-48L20-EU".to_string(),
                    ..Default::default()
                })],
            }],
            rules: vec![rule_with_conds("bad_wc", "Suspected Fuel", "Fuel", 100, vec![MapCondition::IsCurve(false)])],
            ..Default::default()
        }],
    };
    let report_wc = validate_classifier_db(&db_bad_wc);
    assert!(!report_wc.is_valid);
    assert!(classify_blind_table(&tbl, Some(&rom), &db_bad_wc).is_none());

    // 3. All-wildcard binary pattern & empty RomAsciiContains must fail validation & never match.
    let db_vacuous = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Vacuous".to_string(),
            rules: vec![
                rule_with_conds("all_wild_bin", "Suspected Ign", "Ign", 100, vec![MapCondition::RomPatternPresent("?? ?? ??".to_string())]),
                rule_with_conds("empty_ascii", "Suspected Ign", "Ign", 100, vec![MapCondition::RomAsciiContains("".to_string())]),
                MapRule {
                    id: "empty_any_of".to_string(),
                    description: "vacuous group".to_string(),
                    condition_groups: vec![ConditionGroup { any_of: vec![] }],
                    proposal: ClassificationProposal {
                        role_name: "Suspected Fuel".to_string(),
                        category: "Fuel".to_string(),
                        priority: 100,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    };
    let rep_vac = validate_classifier_db(&db_vacuous);
    assert!(!rep_vac.is_valid);
    assert!(classify_blind_table(&tbl, Some(&rom), &db_vacuous).is_none());
}

#[test]
fn identity_preconditions_enforce_confirmed_family_unverified_conflict_and_unknown() {
    let tbl = synthetic_table(8, 8, 0x2000, 100.0, 2000.0);

    let db = MapClassifierDb {
        schema_version: 1,
        groups: vec![
            RuleGroup {
                name: "Variant Exact Group".to_string(),
                identity_requirement: IdentityRequirement::ExactIdentity,
                specificity_tier: Some(SpecificityTier::ExactVariant),
                preconditions: vec![ConditionGroup {
                    any_of: vec![MapCondition::EcuVariant(vec!["32990-48L20-EU".to_string()])],
                }],
                rules: vec![rule_with_conds(
                    "exact_variant_rule",
                    "Suspected Busa 48L20 Fuel",
                    "Fuel",
                    120,
                    vec![MapCondition::IsCurve(false)],
                )],
                ..Default::default()
            },
            RuleGroup {
                name: "Family Only Group".to_string(),
                identity_requirement: IdentityRequirement::FamilyLevel,
                specificity_tier: Some(SpecificityTier::EcuFamily),
                preconditions: vec![ConditionGroup {
                    any_of: vec![MapCondition::EcuFamily(vec!["Suzuki Denso RH850".to_string()])],
                }],
                rules: vec![rule_with_conds(
                    "family_rule",
                    "Suspected Suzuki RH850 Family Fuel",
                    "Fuel",
                    100,
                    vec![MapCondition::IsCurve(false)],
                )],
                ..Default::default()
            },
            RuleGroup {
                name: "Structural Fallback Group".to_string(),
                identity_requirement: IdentityRequirement::StructuralOnly,
                specificity_tier: Some(SpecificityTier::GenericFallback),
                rules: vec![rule_with_conds(
                    "structural_fallback",
                    "Suspected Generic 2D Map",
                    "Generic",
                    50,
                    vec![MapCondition::IsCurve(false)],
                )],
                ..Default::default()
            },
        ],
    };

    // A) Confirmed exact variant matches ExactVariant rule.
    let confirmed_fp = EcuFingerprint {
        manufacturer: "Denso".to_string(),
        family: "Suzuki Denso RH850".to_string(),
        variant: Some("2048 KiB".to_string()),
        cal_ids: Vec::new(),
        hw_numbers: Vec::new(),
        sw_numbers: Vec::new(),
        part_numbers: vec!["32990-48L20-EU".to_string()],
        confidence: 0.94,
        evidence: vec!["32990-48L20-EU".to_string()],
        identity_status: EcuIdentityStatus::Confirmed,
        secondary_part_numbers: Vec::new(),
        conflicts: Vec::new(),
    };
    let ctx_confirmed = ClassifierIdentityContext::from_parts(Some(confirmed_fp.clone()), McuArch::Rh850, Some(0x20_0000), None);
    let d1 = classify_blind_table_with_context(&tbl, None, &db, &ctx_confirmed);
    assert!(matches!(d1, ClassificationDecision::Matched(ref c) if c.rule_id == "exact_variant_rule"));

    // Wrong variant 32990-48L30 must NOT pass exact_variant_rule; falls to family_rule only.
    let mut wrong_var_fp = confirmed_fp.clone();
    wrong_var_fp.part_numbers = vec!["32990-48L30".to_string()];
    let ctx_wrong_var = ClassifierIdentityContext::from_parts(Some(wrong_var_fp), McuArch::Rh850, Some(0x20_0000), None);
    let d_wrong_var = classify_blind_table_with_context(&tbl, None, &db, &ctx_wrong_var);
    assert!(matches!(d_wrong_var, ClassificationDecision::Matched(ref c) if c.rule_id == "family_rule"));

    // B) FamilyMatchUnverified must NEVER satisfy ExactIdentity, may satisfy FamilyLevel.
    let mut fam_only_fp = confirmed_fp.clone();
    fam_only_fp.part_numbers.clear();
    let ctx_fam = ClassifierIdentityContext::from_parts(Some(fam_only_fp), McuArch::Rh850, Some(0x20_0000), None);
    assert_eq!(ctx_fam.identity_state, ClassifierIdentityState::FamilyMatchUnverified);
    let d2 = classify_blind_table_with_context(&tbl, None, &db, &ctx_fam);
    assert!(matches!(d2, ClassificationDecision::Matched(ref c) if c.rule_id == "family_rule"));

    // C) Unknown blocks FamilyLevel & ExactIdentity; allows ONLY StructuralOnly.
    let ctx_unk = ClassifierIdentityContext::unknown(Some(0x20_0000));
    let d3 = classify_blind_table_with_context(&tbl, None, &db, &ctx_unk);
    assert!(matches!(d3, ClassificationDecision::Matched(ref c) if c.rule_id == "structural_fallback"));

    // D) Conflict blocks identity rules AND broad fallback cannot hide Conflict.
    let mut conflict_fp = confirmed_fp;
    conflict_fp.identity_status = EcuIdentityStatus::Conflict;
    conflict_fp.conflicts = vec!["Contradictory Bosch + Suzuki signatures".to_string()];
    let ctx_conf = ClassifierIdentityContext::from_parts(Some(conflict_fp), McuArch::Unknown, Some(0x20_0000), None);
    let d4 = classify_blind_table_with_context(&tbl, None, &db, &ctx_conf);
    assert!(matches!(d4, ClassificationDecision::Conflict(ref c) if c.status == ClassificationStatus::Conflict && !c.is_proposal));
}

#[test]
fn mandatory_preconditions_address_bounds_exclusions_and_rulepack_validation_fail_safely() {
    let mut tbl = synthetic_table(50, 26, 0x20000, 450.0, 4200.0);
    tbl.x_axis = Some(BlindAxis {
        address: 0x1000,
        points: 26,
        is_16bit: true,
        little_endian: true,
        values: vec![168.0, 2000.0, 42992.0],
        suggested_name: "TPS".to_string(),
        suggested_unit: "deg".to_string(),
        suggested_equation: "X".to_string(),
        suggested_decimals: 1,
        suggested_values: Vec::new(),
    });

    // Duplicate IDs + contradictory rules + inverted address range must ALL fail safely.
    let bad_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Integrity Suite".to_string(),
            rules: vec![
                rule_with_conds("dup_id", "Suspected A", "Cat A", 100, vec![MapCondition::IsCurve(false)]),
                rule_with_conds("dup_id", "Suspected B", "Cat B", 100, vec![MapCondition::IsCurve(false)]),
                rule_with_conds(
                    "inverted_addr",
                    "Suspected C",
                    "Cat C",
                    100,
                    vec![MapCondition::AddressRange { min_addr: Some(0x50000), max_addr: Some(0x10000) }],
                ),
                rule_with_conds(
                    "contradictory_bits",
                    "Suspected D",
                    "Cat D",
                    100,
                    vec![MapCondition::CellBits(vec![8]), MapCondition::CellBits(vec![16])],
                ),
                MapRule {
                    id: "wrong_addr_or_excluded".to_string(),
                    description: "Out of address range & excluded".to_string(),
                    condition_groups: vec![ConditionGroup {
                        any_of: vec![MapCondition::AddressRange {
                            min_addr: Some(0x80000),
                            max_addr: Some(0xFFFFF),
                        }],
                    }],
                    exclusions: vec![ConditionGroup {
                        any_of: vec![MapCondition::AxisDirection {
                            axis: AxisSelector::X,
                            direction: AxisDirectionKind::Ascending,
                        }],
                    }],
                    proposal: ClassificationProposal {
                        role_name: "Suspected X".to_string(),
                        category: "X".to_string(),
                        priority: 100,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    };
    let report = validate_classifier_db(&bad_db);
    assert!(!report.is_valid);
    assert_eq!(report.duplicate_rule_ids, vec!["dup_id".to_string()]);
    assert!(report.rejected_rule_ids.contains(&"inverted_addr".to_string()));
    assert!(report.rejected_rule_ids.contains(&"contradictory_bits".to_string()));
    assert!(classify_blind_table(&tbl, None, &bad_db).is_none());

    // Bundled starter, bundled V3, and merged default V3 DBs must all validate with 0 issues.
    assert!(validate_classifier_db(&MapClassifierDb::builtin_starter_db()).is_valid);
    assert!(validate_classifier_db(&MapClassifierDb::builtin_v3_distilled_db()).is_valid);
    assert!(validate_classifier_db(&MapClassifierDb::default_v3_db()).is_valid);
}

#[test]
fn real_suzuki_32990_isolates_32920_and_suzuki_5jcz_never_mislabels_tps_as_iap() {
    if let Some(ecu_db) = std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
    {
        let ecu_root = Path::new(&ecu_db);
        let busa_32990 = ecu_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin");
        if busa_32990.exists() {
            let rom = std::fs::read(&busa_32990).expect("read 32990-48L20-EU.bin");
            let rep = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
            assert_eq!(rep.priors.fingerprint.family, "Suzuki Denso RH850");
            for entry in &rep.tables {
                if let Some(ref cls) = entry.classification {
                    assert!(
                        !cls.group_name.contains("32920-") && !cls.rule_id.starts_with("v3_32920_"),
                        "Cross-generation 32920- rule leaked onto 32990-48L20-EU: {} in {}",
                        cls.rule_id,
                        cls.group_name
                    );
                }
            }
        }

        let db = load_merged_v3_db(None);
        for (bin_rel, xdf_rel) in [
            (
                "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSJB0.bin",
                "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSJB0.xdf",
            ),
            (
                "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.bin",
                "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.xdf",
            ),
        ] {
            let bin_path = ecu_root.join(bin_rel);
            let xdf_path = ecu_root.join(xdf_rel);
            if !bin_path.exists() || !xdf_path.exists() {
                continue;
            }
            let rom = std::fs::read(&bin_path).expect("read 5JCZ bin");
            let xdf = std::fs::read(&xdf_path).expect("read 5JCZ xdf");
        let defs = parse_xdf_full_bytes(&xdf).expect("parse 5JCZ xdf");
        let prep = prepare_classifier(Some(&rom), &db);

        for m in &defs.maps {
            if !m.name.contains("TPS") || m.rows != 50 || m.cols != 26 {
                continue;
            }
            let tbl = BlindTable {
                address: m.address,
                rows: m.rows,
                cols: m.cols,
                cell_bits: 16,
                little_endian: true,
                major_stride_bits: 0,
                minor_stride_bits: 0,
                raw_min: 449.0,
                raw_max: 5643.0,
                matrix: vec![vec![500.0; 26]; 50],
                x_axis: Some(BlindAxis {
                    address: 0,
                    points: 26,
                    is_16bit: true,
                    little_endian: true,
                    values: (0..26).map(|i| 168.0 + i as f64 * 1700.0).collect(),
                    suggested_name: "TPS".to_string(),
                    suggested_unit: "deg".to_string(),
                    suggested_equation: "X/364.08".to_string(),
                    suggested_decimals: 1,
                    suggested_values: Vec::new(),
                }),
                y_axis: Some(BlindAxis {
                    address: 0,
                    points: 50,
                    is_16bit: true,
                    little_endian: true,
                    values: (0..50).map(|i| 2048.0 + i as f64 * 794.0).collect(),
                    suggested_name: "RPM".to_string(),
                    suggested_unit: "RPM".to_string(),
                    suggested_equation: "X/2.56".to_string(),
                    suggested_decimals: 0,
                    suggested_values: Vec::new(),
                }),
                suggested_scaling: SuggestedScaling {
                    equation: "X".to_string(),
                    unit: String::new(),
                    decimals: 0,
                    rationale: "test".to_string(),
                },
                label: m.name.clone(),
                is_signed: false,
                is_float: false,
                is_curve: false,
                detector_source: "test".to_string(),
                is_flat: false,
                quality_score: 0.9,
            };
            if let Some(cls) = prep.classify(&tbl) {
                    assert!(
                        !cls.role_name.contains("(IAP)"),
                        "50x26 TPS map '{}' on {} must never be classified as IAP: got {} ({})",
                        m.name,
                        bin_path.display(),
                        cls.role_name,
                        cls.rule_id
                    );
                }
            }
        }
    }
}

#[test]
fn honda_seven_rom_negative_control_strict_corpus() {
    struct HondaFixtureSpec {
        filename: &'static str,
        size: usize,
        sha256: &'static str,
        expected_family: &'static str,
        expected_raw_arch: McuArch,
        expected_arch_ver: McuArchVerificationState,
    }

    let corpus_dir = std::env::var("KIVI_HONDA_CORPUS_DIR")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            std::env::var("ANALIST_PRO_DIR")
                .ok()
                .filter(|v| !v.trim().is_empty())
        });

    let allow_missing = std::env::var("KIVI_ALLOW_MISSING_EXTERNAL_CORPUS")
        .ok()
        .as_deref()
        == Some("1");
    let require_corpus = std::env::var("KIVI_REQUIRE_CORPUS").ok().as_deref() == Some("1");

    let Some(corpus_dir) = corpus_dir.filter(|d| Path::new(d).exists()) else {
        if !require_corpus && (allow_missing || std::env::var_os("KIVI_HONDA_CORPUS_DIR").is_none() && std::env::var_os("ANALIST_PRO_DIR").is_none()) {
            eprintln!(
                "SKIPPED honda_seven_rom_negative_control_strict_corpus (external Honda corpus env unset or KIVI_ALLOW_MISSING_EXTERNAL_CORPUS=1)"
            );
            return;
        }
        panic!(
            "Required 7-ROM Honda corpus directory is missing. Set KIVI_HONDA_CORPUS_DIR / ANALIST_PRO_DIR or pass KIVI_ALLOW_MISSING_EXTERNAL_CORPUS=1 to opt out outside CI."
        );
    };

    let fixtures = [
        HondaFixtureSpec {
            filename: "_3D_Chart_Graph.BEAT KIA-30400-N01.bin",
            size: 262_144,
            sha256: "5ee9a7e786bca8c469747ae35be0875605aa50476163b11c0fe8955aaa09ac75",
            expected_family: "Honda PGM-FI / Shindengen RH850",
            expected_raw_arch: McuArch::Rh850,
            expected_arch_ver: McuArchVerificationState::IndependentlyCorroborated,
        },
        HondaFixtureSpec {
            filename: "_3D_Chart_Graph.BEAT KIA-30400-N11.bin",
            size: 262_144,
            sha256: "8bc79882a7e8f45dd64f6bbc67438282c575af415211efe7f1ae3f526d239a3d",
            expected_family: "Honda PGM-FI / Shindengen RH850",
            expected_raw_arch: McuArch::Rh850,
            expected_arch_ver: McuArchVerificationState::IndependentlyCorroborated,
        },
        HondaFixtureSpec {
            filename: "_3D_Chart_Graph.BEAT KIA-30400-N12.bin",
            size: 262_144,
            sha256: "e6a3dc2202d08beaae0ac6bdd461f2b30bfe4a8973c1439f8da4921c7adaea15",
            expected_family: "Honda PGM-FI / Shindengen RH850",
            expected_raw_arch: McuArch::Rh850,
            expected_arch_ver: McuArchVerificationState::IndependentlyCorroborated,
        },
        HondaFixtureSpec {
            filename: "_3D_Chart_Graph.BEAT POP K61-601.bin",
            size: 262_144,
            sha256: "f4762ccf2423ec3ccc1addb093836d66d4de14fd584a1b9d8e1c0b9fbfdd11b7",
            expected_family: "Honda PGM-FI / Keihin",
            expected_raw_arch: McuArch::TriCore,
            expected_arch_ver: McuArchVerificationState::ContradictsFamily,
        },
        HondaFixtureSpec {
            filename: "_3D_Chart_Graph.PCX 150 - K97G-N01.bin",
            size: 393_216,
            sha256: "0c2c0ca4767e2dc6310eb4a7076161c844b56990a55273e3600dc90447de68de",
            expected_family: "Honda PGM-FI / Shindengen V850",
            expected_raw_arch: McuArch::V850,
            expected_arch_ver: McuArchVerificationState::IndependentlyCorroborated,
        },
        HondaFixtureSpec {
            filename: "_3D_Chart_Graph.PCX 150 - K97G-N31.bin",
            size: 393_216,
            sha256: "717bfc2d4d695da5bca6297e92fa626be6724d791af914cd19b464a652a9e8f8",
            expected_family: "Honda PGM-FI / Shindengen V850",
            expected_raw_arch: McuArch::V850,
            expected_arch_ver: McuArchVerificationState::IndependentlyCorroborated,
        },
        HondaFixtureSpec {
            filename: "_3D_Chart_Graph.VARIO 125 K60R-B71.bin",
            size: 393_216,
            sha256: "8beede78b26ef2fb515efe1736131657208ca5dbbeb31ed5495ac304cd35baf1",
            expected_family: "Honda PGM-FI / Shindengen V850",
            expected_raw_arch: McuArch::V850,
            expected_arch_ver: McuArchVerificationState::IndependentlyCorroborated,
        },
    ];

    let foreign_groups: HashSet<&str> = [
        "Suzuki Denso RH850 Heuristics",
        "Distilled ECU Rulepack V3 (0261)",
        "Distilled ECU Rulepack V3 (32920-)",
        "Distilled ECU Rulepack V3 (32990-)",
        "Distilled ECU Rulepack V3 (EDC17)",
        "Distilled ECU Rulepack V3 (ME7.)",
        "Distilled ECU Rulepack V3 (MS43)",
    ]
    .into_iter()
    .collect();

    let k61_tricore_probe_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Synthetic TriCore Guard".to_string(),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::McuArch(vec![McuArch::TriCore])],
            }],
            exclusions: Vec::new(),
            identity_requirement: IdentityRequirement::StructuralOnly,
            specificity_tier: Some(SpecificityTier::McuArchitecture),
            rules: vec![MapRule {
                id: "synthetic_tricore_probe".to_string(),
                description: "Must be contained on Honda Keihin despite raw TriCore hit".to_string(),
                condition_groups: vec![ConditionGroup {
                    any_of: vec![MapCondition::IsCurve(false)],
                }],
                any_of_paths: Vec::new(),
                exclusions: Vec::new(),
                supporting_conditions: Vec::new(),
                mutually_exclusive_with: Vec::new(),
                identity_requirement: Some(IdentityRequirement::StructuralOnly),
                specificity_tier: Some(SpecificityTier::McuArchitecture),
                proposal: ClassificationProposal {
                    role_name: "TriCore Probe Map".to_string(),
                    category: "Fuel".to_string(),
                    unit: "mg".to_string(),
                    factor: 1.0,
                    offset: 0.0,
                    decimals: 1,
                    priority: 100,
                },
            }],
        }],
    };
    let probe_tbl = synthetic_table(8, 8, 0x1000, 10.0, 200.0);

    for spec in &fixtures {
        let full_path = Path::new(&corpus_dir).join(spec.filename);
        assert!(
            full_path.exists(),
            "Required Honda fixture missing: {}",
            full_path.display()
        );
        let rom = std::fs::read(&full_path)
            .unwrap_or_else(|e| panic!("failed reading {}: {e}", full_path.display()));
        assert_eq!(
            rom.len(),
            spec.size,
            "Unexpected byte size for {}",
            spec.filename
        );
        let actual_sha = compute_rom_sha256_hex(&rom);
        assert_eq!(
            actual_sha, spec.sha256,
            "SHA-256 mismatch for Honda fixture {}",
            spec.filename
        );

        let ctx = ClassifierIdentityContext::from_rom(&rom);
        let detected_family = ctx
            .fingerprint
            .as_ref()
            .map(|fp| fp.family.as_str())
            .unwrap_or("<none>");
        assert_eq!(
            detected_family, spec.expected_family,
            "Unexpected family for {}",
            spec.filename
        );
        assert_eq!(
            ctx.identity_state,
            ClassifierIdentityState::Confirmed,
            "Expected Confirmed Honda family identity for {}",
            spec.filename
        );
        assert_eq!(
            ctx.mcu_arch, spec.expected_raw_arch,
            "Unexpected raw McuArch for {}",
            spec.filename
        );
        assert_eq!(
            ctx.mcu_arch_verified, spec.expected_arch_ver,
            "Unexpected mcu_arch_verified state for {}",
            spec.filename
        );

        if spec.filename.contains("K61-601") {
            let probe_dec = classify_blind_table_with_context(
                &probe_tbl,
                Some(&rom),
                &k61_tricore_probe_db,
                &ctx,
            );
            assert!(
                matches!(probe_dec, ClassificationDecision::Unmatched { .. }),
                "K61-601 ContradictsFamily containment must block TriCore rules, got {:?}",
                probe_dec
            );
        }

        let rep = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
        let mut confirmed_non_generic = 0usize;
        let mut generic_fallback = 0usize;
        let mut ambiguous = 0usize;
        let mut conflict = 0usize;
        let mut unmatched = 0usize;
        let mut proposals = 0usize;
        let mut foreign_oem_leaks = 0usize;

        for entry in &rep.tables {
            match entry.classification.as_ref() {
                None => unmatched += 1,
                Some(cls) => {
                    if foreign_groups.contains(cls.group_name.as_str()) {
                        foreign_oem_leaks += 1;
                    }
                    if is_accepted_classification(cls) {
                        proposals += 1;
                    }
                    match cls.status {
                        ClassificationStatus::Ambiguous => ambiguous += 1,
                        ClassificationStatus::Conflict => conflict += 1,
                        ClassificationStatus::Matched => {
                            if cls.specificity_tier == SpecificityTier::GenericFallback {
                                generic_fallback += 1;
                            } else {
                                confirmed_non_generic += 1;
                            }
                        }
                    }
                }
            }
        }

        assert_eq!(
            confirmed_non_generic + generic_fallback + ambiguous + conflict + unmatched,
            rep.tables.len(),
            "Disjoint outcome categories must sum to total tables for {}",
            spec.filename
        );
        assert_eq!(
            foreign_oem_leaks, 0,
            "Foreign OEM rule group leaked onto Honda fixture {}",
            spec.filename
        );
        assert_eq!(
            confirmed_non_generic, 0,
            "Unexpected non-generic OEM/structural match on Honda BIN-only control {}",
            spec.filename
        );

        println!(
            "HONDA_CORPUS_RESULT|file={}|size={}|sha256={}|family={}|raw_arch={:?}|arch_ver={:?}|total={}|confirmed_non_generic={}|generic_fallback={}|ambiguous={}|conflict={}|unmatched={}|proposals={}|foreign_leaks={}",
            spec.filename,
            rom.len(),
            actual_sha,
            detected_family,
            ctx.mcu_arch,
            ctx.mcu_arch_verified,
            rep.tables.len(),
            confirmed_non_generic,
            generic_fallback,
            ambiguous,
            conflict,
            unmatched,
            proposals,
            foreign_oem_leaks
        );
    }
}

#[test]
fn f_v09_mcu_arch_false_positive_containment_blocks_contradictory_arch_and_unverified_promotion() {
    let tricore_only_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "TriCore Structural Rule".to_string(),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::McuArch(vec![McuArch::TriCore])],
            }],
            exclusions: Vec::new(),
            identity_requirement: IdentityRequirement::StructuralOnly,
            specificity_tier: Some(SpecificityTier::McuArchitecture),
            rules: vec![MapRule {
                id: "tricore_structural_map".to_string(),
                description: "TriCore arch map".to_string(),
                condition_groups: vec![ConditionGroup {
                    any_of: vec![MapCondition::Dimensions {
                        min_rows: Some(4),
                        max_rows: Some(32),
                        min_cols: Some(4),
                        max_cols: Some(32),
                    }],
                }],
                any_of_paths: Vec::new(),
                exclusions: Vec::new(),
                supporting_conditions: Vec::new(),
                mutually_exclusive_with: Vec::new(),
                identity_requirement: Some(IdentityRequirement::StructuralOnly),
                specificity_tier: Some(SpecificityTier::McuArchitecture),
                proposal: ClassificationProposal {
                    role_name: "TriCore Calibration Map".to_string(),
                    category: "Fuel".to_string(),
                    unit: "mg".to_string(),
                    factor: 1.0,
                    offset: 0.0,
                    decimals: 1,
                    priority: 100,
                },
            }],
        }],
    };
    let family_only_db = MapClassifierDb {
        schema_version: 1,
        groups: vec![RuleGroup {
            name: "Family Level Rule".to_string(),
            preconditions: vec![ConditionGroup {
                any_of: vec![MapCondition::McuArch(vec![McuArch::TriCore])],
            }],
            exclusions: Vec::new(),
            identity_requirement: IdentityRequirement::FamilyLevel,
            specificity_tier: Some(SpecificityTier::EcuFamily),
            rules: vec![MapRule {
                id: "edc17_family_map".to_string(),
                description: "Requires family identity even when TriCore arch matches".to_string(),
                condition_groups: vec![ConditionGroup {
                    any_of: vec![MapCondition::Dimensions {
                        min_rows: Some(4),
                        max_rows: Some(32),
                        min_cols: Some(4),
                        max_cols: Some(32),
                    }],
                }],
                any_of_paths: Vec::new(),
                exclusions: Vec::new(),
                supporting_conditions: Vec::new(),
                mutually_exclusive_with: Vec::new(),
                identity_requirement: Some(IdentityRequirement::FamilyLevel),
                specificity_tier: Some(SpecificityTier::EcuFamily),
                proposal: ClassificationProposal {
                    role_name: "EDC17 Map".to_string(),
                    category: "Fuel".to_string(),
                    unit: "mg".to_string(),
                    factor: 1.0,
                    offset: 0.0,
                    decimals: 1,
                    priority: 120,
                },
            }],
        }],
    };

    assert!(validate_classifier_db(&tricore_only_db).is_valid);
    assert!(validate_classifier_db(&family_only_db).is_valid);
    let tbl = synthetic_table(16, 16, 0x1000, 100.0, 500.0);

    // Case 1: Honda Keihin family with raw TriCore arch -> ContradictsFamily blocks McuArch([TriCore]),
    // preserves raw mcu_arch evidence, and keeps family identity Confirmed.
    let keihin_fp = EcuFingerprint {
        manufacturer: "Keihin".to_string(),
        family: "Honda PGM-FI / Keihin".to_string(),
        variant: Some("256 KiB".to_string()),
        cal_ids: vec!["K61A601".to_string()],
        hw_numbers: Vec::new(),
        sw_numbers: Vec::new(),
        part_numbers: Vec::new(),
        confidence: 0.93,
        evidence: Vec::new(),
        identity_status: EcuIdentityStatus::Confirmed,
        secondary_part_numbers: Vec::new(),
        conflicts: Vec::new(),
    };
    let keihin_ctx =
        ClassifierIdentityContext::from_parts(Some(keihin_fp), McuArch::TriCore, Some(0x4_0000), None);
    assert_eq!(keihin_ctx.mcu_arch, McuArch::TriCore);
    assert_eq!(keihin_ctx.mcu_arch_verified, McuArchVerificationState::ContradictsFamily);
    assert_eq!(keihin_ctx.identity_state, ClassifierIdentityState::Confirmed);
    assert!(matches!(
        classify_blind_table_with_context(&tbl, None, &tricore_only_db, &keihin_ctx),
        ClassificationDecision::Unmatched { .. }
    ));

    // Case 2: Raw TriCore without any family identity stays UnverifiedRaw + Unknown identity_state;
    // it cannot elevate identity to Confirmed or unlock FamilyLevel rules.
    let raw_ctx = ClassifierIdentityContext::from_parts(None, McuArch::TriCore, Some(0x4_0000), None);
    assert_eq!(raw_ctx.mcu_arch, McuArch::TriCore);
    assert_eq!(raw_ctx.mcu_arch_verified, McuArchVerificationState::UnverifiedRaw);
    assert_eq!(raw_ctx.identity_state, ClassifierIdentityState::Unknown);
    assert!(raw_ctx.allows_requirement(IdentityRequirement::FamilyLevel).is_err());
    assert!(matches!(
        classify_blind_table_with_context(&tbl, None, &family_only_db, &raw_ctx),
        ClassificationDecision::Unmatched { .. }
    ));

    // Case 3: Consistent Bosch EDC17 + TriCore marks IndependentlyCorroborated and matches McuArch([TriCore]) & FamilyLevel.
    let edc17_fp = EcuFingerprint {
        manufacturer: "Bosch".to_string(),
        family: "Bosch EDC17".to_string(),
        variant: Some("2048 KiB TriCore".to_string()),
        cal_ids: Vec::new(),
        hw_numbers: vec!["0281016000".to_string()],
        sw_numbers: Vec::new(),
        part_numbers: Vec::new(),
        confidence: 0.92,
        evidence: Vec::new(),
        identity_status: EcuIdentityStatus::Confirmed,
        secondary_part_numbers: Vec::new(),
        conflicts: Vec::new(),
    };
    let edc17_ctx =
        ClassifierIdentityContext::from_parts(Some(edc17_fp), McuArch::TriCore, Some(0x20_0000), None);
    assert_eq!(edc17_ctx.mcu_arch_verified, McuArchVerificationState::IndependentlyCorroborated);
    assert!(matches!(
        classify_blind_table_with_context(&tbl, None, &tricore_only_db, &edc17_ctx),
        ClassificationDecision::Matched(ref cls) if cls.rule_id == "tricore_structural_map"
    ));
    assert!(matches!(
        classify_blind_table_with_context(&tbl, None, &family_only_db, &edc17_ctx),
        ClassificationDecision::Matched(ref cls) if cls.rule_id == "edc17_family_map"
    ));
}
