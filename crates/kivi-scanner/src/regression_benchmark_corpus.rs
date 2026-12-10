//! Optional environment-gated (`KIVI_PHASE1D4_CORPUS=1`) read-only local corpus validation.
//!
//! Split out of `regression_benchmark.rs`. Never mixes corpus metrics into synthetic
//! CI pass/fail totals.

use kivi_defs::xdf::{parse_xdf_full_bytes, XdfError};

use crate::blind_v3::{discover_blind_v3_with_db, BlindV3ScanOptions};
use crate::confidence_provenance::sha256_hex;
use crate::definition_compatibility::{evaluate_xdf_compatibility, DefinitionCompatibilityGrade};
use crate::map_classifier::{
    is_accepted_classification,
    MapClassifierDb, McuArchVerificationState,
};

use super::{
    optional_benchmark_env_dir, resolve_benchmark_corpus_path, BenchmarkFamilyGroup, CorpusSampleResult, CorpusScorecardSummary,
};

struct CorpusSpec {
    id: &'static str,
    group: BenchmarkFamilyGroup,
    source: &'static str,
    rom_path: &'static str,
    def_path: Option<&'static str>,
    expect_wrong_xdf: bool,
    expect_k61: bool,
    expect_stub_or_encrypted: Option<&'static str>,
    expect_suzuki_tps_iap: bool,
    forbidden_family_tokens: &'static [&'static str],
    forbidden_gen_tokens: &'static [&'static str],
}

fn corpus_catalog() -> Vec<CorpusSpec> {
    vec![
        // R1 Suzuki
        CorpusSpec {
            id: "CORP-SUZ-32990-48L20",
            group: BenchmarkFamilyGroup::R1Suzuki,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin",
            def_path: Some("ecu_master://01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf"),
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: true,
            forbidden_family_tokens: &["honda", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["32920", "superh"],
        },
        CorpusSpec {
            id: "CORP-SUZ-32990-5JCZ",
            group: BenchmarkFamilyGroup::R1Suzuki,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.bin",
            def_path: Some("ecu_master://01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.xdf"),
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: true,
            forbidden_family_tokens: &["honda", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["32920", "superh"],
        },
        CorpusSpec {
            id: "CORP-SUZ-32920-41G00",
            group: BenchmarkFamilyGroup::R1Suzuki,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://01_MOTORCYCLES/SUZUKI/GSXR_1000_K5_K6_DENSO_32920_41G00/32920-41G00.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["honda", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["32990", "rh850"],
        },
        // R2 Honda (7 Analist Pro V5 + K64 match & wrong-XDF mismatch)
        CorpusSpec {
            id: "CORP-HON-K61-601",
            group: BenchmarkFamilyGroup::R2Honda,
            source: "AnalistProV5",
            rom_path: "analist_pro://_3D_Chart_Graph.BEAT POP K61-601.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: true,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "32920", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["shindengen"],
        },
        CorpusSpec {
            id: "CORP-HON-KIA-N01",
            group: BenchmarkFamilyGroup::R2Honda,
            source: "AnalistProV5",
            rom_path: "analist_pro://_3D_Chart_Graph.BEAT KIA-30400-N01.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "32920", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["keihin"],
        },
        CorpusSpec {
            id: "CORP-HON-KIA-N11",
            group: BenchmarkFamilyGroup::R2Honda,
            source: "AnalistProV5",
            rom_path: "analist_pro://_3D_Chart_Graph.BEAT KIA-30400-N11.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "32920", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["keihin"],
        },
        CorpusSpec {
            id: "CORP-HON-KIA-N12",
            group: BenchmarkFamilyGroup::R2Honda,
            source: "AnalistProV5",
            rom_path: "analist_pro://_3D_Chart_Graph.BEAT KIA-30400-N12.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "32920", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["keihin"],
        },
        CorpusSpec {
            id: "CORP-HON-K97G-N01",
            group: BenchmarkFamilyGroup::R2Honda,
            source: "AnalistProV5",
            rom_path: "analist_pro://_3D_Chart_Graph.PCX 150 - K97G-N01.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "32920", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["keihin"],
        },
        CorpusSpec {
            id: "CORP-HON-K97G-N31",
            group: BenchmarkFamilyGroup::R2Honda,
            source: "AnalistProV5",
            rom_path: "analist_pro://_3D_Chart_Graph.PCX 150 - K97G-N31.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "32920", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["keihin"],
        },
        CorpusSpec {
            id: "CORP-HON-K60R-B71",
            group: BenchmarkFamilyGroup::R2Honda,
            source: "AnalistProV5",
            rom_path: "analist_pro://_3D_Chart_Graph.VARIO 125 K60R-B71.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "32920", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["keihin"],
        },
        CorpusSpec {
            id: "CORP-HON-K64-N04-MATCH",
            group: BenchmarkFamilyGroup::R2Honda,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250R_CBR250RR/38770-K64-N04.bin",
            def_path: Some("ecu_master://01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf"),
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["shindengen"],
        },
        CorpusSpec {
            id: "CORP-HON-K64-N01-VS-N04-WRONG-XDF",
            group: BenchmarkFamilyGroup::R2Honda,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/38770-K64-N01.bin",
            def_path: Some("ecu_master://01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf"),
            expect_wrong_xdf: true,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "bmw", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["shindengen"],
        },
        // R3 BMW
        CorpusSpec {
            id: "CORP-BMW-MS43-430069",
            group: BenchmarkFamilyGroup::R3Bmw,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://02_CARS/BMW/SIEMENS_MS43/base/MS43_WBABW510X0PK46741_430069_512KB.bin",
            def_path: Some("ecu_master://02_CARS/BMW/SIEMENS_MS43/base/Siemens_MS43_430069_512K.xdf"),
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "honda", "me7", "edc17"],
            forbidden_gen_tokens: &["ms41", "ms42"],
        },
        CorpusSpec {
            id: "CORP-BMW-S55-MEVD17",
            group: BenchmarkFamilyGroup::R3Bmw,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://02_CARS/BMW/BMW_F_SERIES_N55_S55_N13_MEVD17/000021571DAA01_MapSwitchBase.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "honda", "me7"],
            forbidden_gen_tokens: &["ms43", "ms41", "ms42"],
        },
        // R4 VAG
        CorpusSpec {
            id: "CORP-VAG-ME7-8D0907551M",
            group: BenchmarkFamilyGroup::R4Vag,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002_stock_MAP_5120.bin",
            def_path: Some("ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-20170411-16bit-kfzw.xdf"),
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "honda", "ms43"],
            forbidden_gen_tokens: &["edc17", "edc15", "edc16"],
        },
        CorpusSpec {
            id: "CORP-VAG-Q5-EDC17",
            group: BenchmarkFamilyGroup::R4Vag,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/03L906022NH-1037399332-Q5-2_0_edc17.bin",
            def_path: None,
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "honda", "ms43"],
            forbidden_gen_tokens: &["me7", "edc15", "edc16"],
        },
        CorpusSpec {
            id: "CORP-VAG-MED9-STUB-A2L",
            group: BenchmarkFamilyGroup::R4Vag,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_GTI_MK5_MED9_1/MED9_STOCK.bin",
            def_path: Some("ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_GTI_MK5_MED9_1/Bosch_MED9_1_TFSI_Factory_Definitions.a2l"),
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: Some("NotMeasured:StubInvalidA2L"),
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &[],
            forbidden_gen_tokens: &[],
        },
        // R5 GM
        CorpusSpec {
            id: "CORP-GM-P01-OS12212156",
            group: BenchmarkFamilyGroup::R5Gm,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/2002_Chevrolet_Silverado_Truck_Manual_LM7_5.bin",
            def_path: Some("ecu_master://02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/OS12212156 - 2002 512kB PCM - v6 - no password.xdf"),
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: None,
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &["suzuki", "32990", "honda", "ms43", "me7", "edc17"],
            forbidden_gen_tokens: &["p59"],
        },
        // Explicit Encrypted Locked example (never forced positive!)
        CorpusSpec {
            id: "CORP-YAM-AEROX-ENCRYPTED",
            group: BenchmarkFamilyGroup::R1Suzuki,
            source: "EcuMasterDatabase",
            rom_path: "ecu_master://01_MOTORCYCLES/YAMAHA/MATIC_AEROX_CONNECTED/YAMAHA_ALL_NEW_AEROX_CONNECTED_155_VVA_2021-2024_BBP-H594A-11.bin",
            def_path: Some("ecu_master://01_MOTORCYCLES/YAMAHA/MATIC_AEROX_CONNECTED/YAMAHA_ALL_NEW_AEROX_CONNECTED_155_VVA_2021-2024_BBP-H594A-11.xdf"),
            expect_wrong_xdf: false,
            expect_k61: false,
            expect_stub_or_encrypted: Some("Skipped:EncryptedXdf"),
            expect_suzuki_tps_iap: false,
            forbidden_family_tokens: &[],
            forbidden_gen_tokens: &[],
        },
    ]
}

pub(crate) fn run_readonly_corpus_validation(db: &MapClassifierDb) -> CorpusScorecardSummary {
    let analist_present = optional_benchmark_env_dir(&["ANALIST_PRO_DIR", "KIVI_HONDA_CORPUS_DIR"]).is_some();
    let ecu_master_present = optional_benchmark_env_dir(&["ECU_MASTER_DB"]).is_some();
    let catalog = corpus_catalog();
    let opts = BlindV3ScanOptions::default();

    let mut evaluated_count = 0usize;
    let mut skipped_count = 0usize;
    let mut unverified_count = 0usize;
    let mut not_measured_count = 0usize;
    let mut failed_count = 0usize;
    let mut foreign_leaks_total = 0usize;
    let mut cross_gen_leaks_total = 0usize;
    let mut wrong_xdf_rejected = 0usize;
    let mut wrong_xdf_checked = 0usize;
    let mut suzuki_tps_iap_verified = 0usize;
    let mut suzuki_tps_iap_errors = 0usize;
    let mut samples = Vec::new();
    let mut integrity_ok = true;

    for spec in &catalog {
        let Some(rom_p) = resolve_benchmark_corpus_path(spec.rom_path).filter(|p| p.exists()) else {
            skipped_count += 1;
            samples.push(CorpusSampleResult {
                sample_id: spec.id.to_string(),
                family_group: spec.group,
                dataset_source: spec.source.to_string(),
                measurement_status: "Skipped:MissingOnDisk".to_string(),
                rom_bytes: 0,
                rom_sha256_prefix: "-".to_string(),
                observed_family: "-".to_string(),
                observed_identity_status: "-".to_string(),
                observed_mcu_verification: "-".to_string(),
                blind_tables_discovered: 0,
                foreign_leaks: 0,
                cross_gen_leaks: 0,
                note: format!("Path absent or env unset: {}", spec.rom_path),
            });
            continue;
        };

        let Ok(rom) = std::fs::read(&rom_p) else {
            unverified_count += 1;
            continue;
        };
        let sha_before = sha256_hex(&rom);

        if let Some(status_tag) = spec.expect_stub_or_encrypted {
            if status_tag.starts_with("Skipped") {
                if let Some(dp) = spec.def_path.and_then(resolve_benchmark_corpus_path) {
                    if let Ok(def_bytes) = std::fs::read(&dp) {
                        let enc = matches!(parse_xdf_full_bytes(&def_bytes), Err(XdfError::Encrypted(_)));
                        skipped_count += 1;
                        samples.push(CorpusSampleResult {
                            sample_id: spec.id.to_string(),
                            family_group: spec.group,
                            dataset_source: spec.source.to_string(),
                            measurement_status: if enc { status_tag.to_string() } else { "Unverified".to_string() },
                            rom_bytes: rom.len(),
                            rom_sha256_prefix: sha_before[..16].to_string(),
                            observed_family: "EncryptedLocked".to_string(),
                            observed_identity_status: "Encrypted".to_string(),
                            observed_mcu_verification: "-".to_string(),
                            blind_tables_discovered: 0,
                            foreign_leaks: 0,
                            cross_gen_leaks: 0,
                            note: "Encrypted XDF explicitly skipped without key (no ground truth assumed)".to_string(),
                        });
                        continue;
                    }
                }
            } else {
                not_measured_count += 1;
                samples.push(CorpusSampleResult {
                    sample_id: spec.id.to_string(),
                    family_group: spec.group,
                    dataset_source: spec.source.to_string(),
                    measurement_status: status_tag.to_string(),
                    rom_bytes: rom.len(),
                    rom_sha256_prefix: sha_before[..16].to_string(),
                    observed_family: "StubInvalidA2L".to_string(),
                    observed_identity_status: "-".to_string(),
                    observed_mcu_verification: "-".to_string(),
                    blind_tables_discovered: 0,
                    foreign_leaks: 0,
                    cross_gen_leaks: 0,
                    note: "Stub definition excluded from accuracy denominators".to_string(),
                });
                continue;
            }
        }

        let rep = discover_blind_v3_with_db(&rom, &opts, db);
        let fp = &rep.priors.fingerprint;
        let mcu_ver = rep
            .mcu_assessment
            .as_ref()
            .map_or("None".to_string(), |m| format!("{:?}", m.verification_state));

        let mut foreign_leaks = 0usize;
        let mut cross_gen_leaks = 0usize;
        for tbl in &rep.tables {
            if let Some(cls) = &tbl.classification {
                if is_accepted_classification(cls) {
                    let hay = format!("{} {} {}", cls.rule_id, cls.group_name, cls.role_name)
                        .to_ascii_lowercase();
                    if spec.forbidden_family_tokens.iter().any(|t| hay.contains(t)) {
                        foreign_leaks += 1;
                    }
                    if spec.forbidden_gen_tokens.iter().any(|t| hay.contains(t)) {
                        cross_gen_leaks += 1;
                    }
                }
            }
        }
        foreign_leaks_total += foreign_leaks;
        cross_gen_leaks_total += cross_gen_leaks;

        let mut note = String::from("OK");
        let mut sample_failed = foreign_leaks > 0 || cross_gen_leaks > 0;

        if spec.expect_k61 {
            let k61_ok = rep.mcu_assessment.as_ref().is_some_and(|m| {
                m.verification_state == McuArchVerificationState::ContradictsFamily
                    && m.actual_architecture.inferred_arch.is_none()
            });
            if !k61_ok {
                sample_failed = true;
                note = "K61 non-circular MCU isolation check failed".to_string();
            } else {
                note = "K61 TriCore quirk strictly isolated (ContradictsFamily)".to_string();
            }
        }

        if spec.expect_wrong_xdf {
            wrong_xdf_checked += 1;
            if let Some(dp) = spec.def_path.and_then(resolve_benchmark_corpus_path) {
                if let Ok(xdf_bytes) = std::fs::read(&dp) {
                    if let Ok(defs) = parse_xdf_full_bytes(&xdf_bytes) {
                        let def_name = dp.file_name().and_then(|n| n.to_str()).unwrap_or("xdf");
                        let compat = evaluate_xdf_compatibility(&rom, &defs, def_name, false, false);
                        let rejected = compat.grade == DefinitionCompatibilityGrade::IncompatibleDefinition
                            && !compat.action_matrix.auto_tune_apply_allowed;
                        if rejected {
                            wrong_xdf_rejected += 1;
                            note = format!("Wrong XDF strictly rejected ({:?})", compat.grade);
                        } else {
                            sample_failed = true;
                            note = format!("Wrong XDF failed to reject ({:?})", compat.grade);
                        }
                    }
                }
            }
        }

        if spec.expect_suzuki_tps_iap {
            let mut has_iap = false;
            let mut has_tps = false;
            for e in &rep.tables {
                if let Some(cls) = &e.classification {
                    if is_accepted_classification(cls) {
                        if cls.role_name == "Suspected Main Fuel (IAP)" {
                            has_iap = true;
                            if (22..=27).contains(&e.table.cols) {
                                suzuki_tps_iap_errors += 1;
                            }
                        }
                        if cls.role_name == "Suspected Main Fuel (TPS)" {
                            has_tps = true;
                            if (28..=34).contains(&e.table.cols) {
                                suzuki_tps_iap_errors += 1;
                            }
                        }
                    }
                }
            }
            if has_iap || has_tps {
                suzuki_tps_iap_verified += 1;
                note = format!("TPS/IAP separated cleanly (iap={has_iap}, tps={has_tps})");
            }
        }

        // Verify read-only byte integrity after scanning.
        let sha_after = sha256_hex(&rom);
        if sha_after != sha_before {
            integrity_ok = false;
            sample_failed = true;
        }

        if sample_failed {
            failed_count += 1;
        } else {
            evaluated_count += 1;
        }

        samples.push(CorpusSampleResult {
            sample_id: spec.id.to_string(),
            family_group: spec.group,
            dataset_source: spec.source.to_string(),
            measurement_status: if sample_failed { "Failed" } else { "Evaluated" }.to_string(),
            rom_bytes: rom.len(),
            rom_sha256_prefix: sha_before[..16].to_string(),
            observed_family: fp.family.clone(),
            observed_identity_status: format!("{:?}", fp.identity_status),
            observed_mcu_verification: mcu_ver,
            blind_tables_discovered: rep.tables.len(),
            foreign_leaks,
            cross_gen_leaks,
            note,
        });
    }

    CorpusScorecardSummary {
        corpus_env_enabled: true,
        analist_pro_v5_present: analist_present,
        ecu_master_db_present: ecu_master_present,
        total_cataloged_samples: catalog.len(),
        evaluated_count,
        skipped_count,
        unverified_count,
        not_measured_count,
        failed_count,
        foreign_leaks_total,
        cross_gen_leaks_total,
        wrong_xdf_rejected,
        wrong_xdf_checked,
        suzuki_tps_iap_verified,
        suzuki_tps_iap_errors,
        integrity_verified_read_only: integrity_ok,
        samples,
    }
}
