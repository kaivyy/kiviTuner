//! Held-out Blind Auto V3 benchmark against 14 verified `BIN+XDF` pairs in
//! optional local `$ECU_MASTER_DB`.
//!
//! Strictly disjoint from the training split used to generate
//! `data/rulepack_v3_distilled.json`. Asserts read-only SHA-256 integrity,
//! V2-vs-V3 recall & semantic classification coverage, and XDF / `.ols` export round-trips.

use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_strict, CorpusResolution, CorpusRunSummary,
    CorpusTestState,
};
use kivi_defs::expr::extract_raw_matrix_from_bytes;
use kivi_defs::model::MapDef;
use kivi_defs::xdf::{parse_xdf_full, parse_xdf_full_bytes};
use kivi_formats::ols_export::export_ols_project;
use kivi_formats::ols_project::{parse_ols, OlsHeader, OlsMetadata, OlsProject, OlsVersionImage};
use kivi_scanner::blind_automap::blind_v2_candidates_to_tables;
use kivi_scanner::blind_v2::{blind_discover_v2, select_top_blind_v2_candidates, BlindV2Options};
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::map_classifier::{
    is_accepted_classification, prepare_classifier, ClassificationStatus, MapClassifierDb,
};
use kivi_scanner::xdf_export::{export_blind_v3_xdf_xml, BlindXdfExportChecksum};
use sha2::{Digest, Sha256};

fn ecu_master_root_dir() -> Option<std::path::PathBuf> {
    match resolve_ecu_master_db_strict() {
        CorpusResolution::Available(p) => Some(p),
        CorpusResolution::NotConfigured => None,
    }
}

struct HeldOutPair {
    label: &'static str,
    bin_rel: &'static str,
    xdf_rel: &'static str,
}

const HELDOUT_PAIRS: &[HeldOutPair] = &[
    HeldOutPair {
        label: "Honda_CRF150L_KYK",
        bin_rel: "01_MOTORCYCLES/HONDA/TRAIL_CRF150L_CRF250L/38770-KYK-D12.bin",
        xdf_rel: "01_MOTORCYCLES/HONDA/TRAIL_CRF150L_CRF250L/38770-KYK-D12.xdf",
    },
    HeldOutPair {
        label: "Honda_Grom_K26_C31",
        bin_rel: "01_MOTORCYCLES/HONDA/MINI_MOTO_GROM_MONKEY/38770-K26-C31.bin",
        xdf_rel: "01_MOTORCYCLES/HONDA/MINI_MOTO_GROM_MONKEY/38770-K26-C31.xdf",
    },
    HeldOutPair {
        label: "Honda_CBR250RR_K64_N04",
        bin_rel: "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250R_CBR250RR/38770-K64-N04.bin",
        xdf_rel: "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf",
    },
    HeldOutPair {
        label: "Honda_CB150R_K94_T02",
        bin_rel: "01_MOTORCYCLES/HONDA/SPORT_CB150R_CBR150R/HONDA_CB150R_EXMOTION_K94_T02_96KB_ORI.bin",
        xdf_rel: "01_MOTORCYCLES/HONDA/SPORT_CB150R_CBR150R/HONDA_38770-K94-T02_CBR150R_(Indonesia).xdf",
    },
    HeldOutPair {
        label: "Honda_CBR150R_KPP_T03",
        bin_rel: "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR150R/38770-KPP-T03.bin",
        xdf_rel: "01_MOTORCYCLES/HONDA/SPORT_CB150R_CBR150R/HONDA_38770-KPP-T03_CBR150R_(2011-2015).xdf",
    },
    HeldOutPair {
        label: "Suzuki_Busa_48L20_EU",
        bin_rel: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin",
        xdf_rel: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf",
    },
    HeldOutPair {
        label: "Suzuki_Busa_48L30",
        bin_rel: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L30.bin",
        xdf_rel: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L30.xdf",
    },
    HeldOutPair {
        label: "Suzuki_Busa_5JCZSNC0",
        bin_rel: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.bin",
        xdf_rel: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.xdf",
    },
    HeldOutPair {
        label: "Suzuki_GSXR1000_41G00",
        bin_rel: "01_MOTORCYCLES/SUZUKI/GSXR_1000_K5_K6_DENSO_32920_41G00/32920-41G00.bin",
        xdf_rel: "01_MOTORCYCLES/SUZUKI/GSX_R1000_DENSO_41G00/32920-41G00.xdf",
    },
    HeldOutPair {
        label: "Yamaha_MT15_B8D0",
        bin_rel: "01_MOTORCYCLES/YAMAHA/NAKED_VIXION_MT15/MT_15_B8D0.bin",
        xdf_rel: "01_MOTORCYCLES/YAMAHA/NAKED_VIXION_MT15/YAMAHA_B8D-H594A-00_Yamaha_MT-15_(B8D0).xdf",
    },
    HeldOutPair {
        label: "Yamaha_WR155_B3M0",
        bin_rel: "01_MOTORCYCLES/YAMAHA/DUAL_SPORT_WR155/WR155_B3M0.bin",
        xdf_rel: "01_MOTORCYCLES/YAMAHA/TRAIL_WR155/YAMAHA_B3M-H594A-00_Yamaha_WR155R_Dual_Sport_(B3M0).xdf",
    },
    HeldOutPair {
        label: "GM_P01_Silverado_12212156",
        bin_rel: "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/2002_Chevrolet_Silverado_Truck_Manual_LM7_5.bin",
        xdf_rel: "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/OS12212156 - 2002 512kB PCM - v6 - no password.xdf",
    },
    HeldOutPair {
        label: "VW_Digifant_G40",
        bin_rel: "02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_DIGIFANT_G40_G60/G40_Mk2_StockEprom.BIN",
        xdf_rel: "02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_DIGIFANT_G40_G60/G40_Mk2_StockEprom.xdf",
    },
    HeldOutPair {
        label: "Volvo_ME7_50WRHJ",
        bin_rel: "02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/50WRHJ-23WRA.bin",
        xdf_rel: "02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/50WRHJ-23WRA.xdf",
    },
];

fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().into()
}

fn is_nonflat_gt_map(rom: &[u8], m: &MapDef) -> bool {
    if m.rows * m.cols < 4 || m.address >= rom.len() {
        return false;
    }
    let Ok(mat) = extract_raw_matrix_from_bytes(rom, m) else {
        return false;
    };
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for row in &mat {
        for &v in row {
            if v.is_finite() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
    }
    lo.is_finite() && (hi - lo).abs() >= 1.0
}

fn map_byte_span(m: &MapDef) -> (usize, usize) {
    let bsz = m.dtype.byte_size().max(1);
    let len = m.rows.max(1) * m.cols.max(1) * bsz;
    (m.address, m.address.saturating_add(len))
}

fn spans_match(a_start: usize, a_end: usize, b_start: usize, b_end: usize) -> bool {
    if a_start.abs_diff(b_start) <= 4 {
        return true;
    }
    let overlap = a_end.min(b_end).saturating_sub(a_start.max(b_start));
    let min_len = (a_end - a_start).min(b_end - b_start).max(1);
    overlap * 2 >= min_len
}

fn semantic_bucket(text: &str) -> &'static str {
    let s = text.to_ascii_lowercase();
    if s.contains("fuel") || s.contains("inj") || s.contains("lambda") || s.contains("afr") || s.contains("iap") {
        "fuel"
    } else if s.contains("ign") || s.contains("spark") || s.contains("timing") || s.contains("adv") || s.contains("dwell") {
        "ign"
    } else if s.contains("air") || s.contains("ve ") || s.contains("load") || s.contains("maf") {
        "air"
    } else if s.contains("boost") || s.contains("turbo") || s.contains("waste") {
        "boost"
    } else if s.contains("torque") || s.contains("throttle") || s.contains("dbw") || s.contains("etv") || s.contains("pedal") {
        "torque"
    } else if s.contains("vvt") || s.contains("vva") || s.contains("cam") || s.contains("exhaust") || s.contains("pair") || s.contains("egr") {
        "valve"
    } else if s.contains("idle") || s.contains("isc") || s.contains("temp") || s.contains("fan") {
        "thermal"
    } else if s.contains("limit") || s.contains("rev") || s.contains("speed") {
        "limit"
    } else {
        "other"
    }
}

#[test]
fn benchmark_blind_v3_vs_v2_on_14_heldout_ecu_master_pairs() {
    let Some(db_root) = ecu_master_root_dir() else {
        println!(
            "{}",
            CorpusRunSummary {
                state: CorpusTestState::NotRunExternalCorpus,
                expected: HELDOUT_PAIRS.len(),
                discovered: 0,
                valid: 0,
                executed: 0,
                skipped: 0,
                failed: 0,
                missing: 0,
                duplicate_rows_skipped: 0,
            }
            .format_line("blind_v3_ecu_master")
        );
        return;
    };
    let db_root = db_root.as_path();

    let starter_db = MapClassifierDb::builtin_starter_db();
    let v2_opts = BlindV2Options {
        include_curves: true,
        ..Default::default()
    };
    let v3_opts = BlindV3ScanOptions {
        include_curves: true,
        include_8bit: None,
        include_32bit: None,
        include_flat: false,
        max_tables: None,
        dtc_min_entries: 10,
        custom_rules_json: None,
    };

    let mut total_gt = 0usize;
    let mut total_v2_recall = 0usize;
    let mut total_v3_recall = 0usize;
    let mut total_v2_cls = 0usize;
    let mut total_v2_some_cls = 0usize;
    let mut total_v3_cls = 0usize;
    let mut total_v3_some_cls = 0usize;
    let mut total_v3_amb = 0usize;
    let mut total_v2_disc = 0usize;
    let mut total_v3_disc = 0usize;
    let mut total_v3_sem_hits = 0usize;
    let mut total_v3_sem_acc_hits = 0usize;
    let mut total_v2_sem_hits = 0usize;

    println!("\n=== BLIND AUTO V3 vs V2 HELD-OUT BENCHMARK (14 BIN+XDF PAIRS) ===");
    println!(
        "{:<26} | {:>5} | {:>11} | {:>11} | {:>9} | {:>9} | {:>7}",
        "ECU Pair", "GT", "V2 Recall", "V3 Recall", "V2 Sem/Cl", "V3 Sem/Cl", "XDF OK"
    );

    for (pair_idx, pair) in HELDOUT_PAIRS.iter().enumerate() {
        let bin_path = require_corpus_file(db_root, pair.bin_rel);
        let xdf_path = require_corpus_file(db_root, pair.xdf_rel);

        let rom = std::fs::read(&bin_path).expect("read held-out bin");
        let xdf_bytes = std::fs::read(&xdf_path).expect("read held-out xdf");
        let bin_sha_before = sha256_bytes(&rom);
        let xdf_sha_before = sha256_bytes(&xdf_bytes);

        let defs = parse_xdf_full_bytes(&xdf_bytes).expect("parse held-out xdf");
        let gt_maps: Vec<&MapDef> = defs
            .maps
            .iter()
            .filter(|m| is_nonflat_gt_map(&rom, m))
            .collect();

        // V2 baseline (with curves enabled for apples-to-apples comparison)
        let v2_disc = blind_discover_v2(&rom, &v2_opts);
        let v2_sel = select_top_blind_v2_candidates(v2_disc, None, false);
        let v2_tables = blind_v2_candidates_to_tables(&rom, &v2_sel, Some(&starter_db));
        let v2_classifier = prepare_classifier(Some(&rom), &starter_db);
        let v2_classes: Vec<_> = v2_tables
            .iter()
            .map(|t| v2_classifier.classify(t))
            .collect();

        // V3 orchestrator
        let v3_report = discover_blind_v3(&rom, &v3_opts);

        let mut v2_hits = 0usize;
        let mut v3_hits = 0usize;
        let mut v2_sem = 0usize;
        let mut v3_sem = 0usize;
        let mut v3_sem_acc = 0usize;

        for gt in &gt_maps {
            let (gs, ge) = map_byte_span(gt);
            let gt_bucket = semantic_bucket(&format!("{} {}", gt.name, gt.category));

            if let Some((idx, _)) = v2_tables.iter().enumerate().find(|(_, t)| {
                let ts = t.address;
                let te = ts + t.rows * t.cols * (t.cell_bits as usize / 8).max(1);
                spans_match(gs, ge, ts, te)
            }) {
                v2_hits += 1;
                if let Some(cls) = &v2_classes[idx] {
                    if semantic_bucket(&format!("{} {}", cls.role_name, cls.category)) == gt_bucket {
                        v2_sem += 1;
                    }
                }
            }

            if let Some(entry) = v3_report.tables.iter().find(|e| {
                let ts = e.table.address;
                let te = ts + e.table.rows * e.table.cols * (e.table.cell_bits as usize / 8).max(1);
                spans_match(gs, ge, ts, te)
            }) {
                v3_hits += 1;
                if let Some(cls) = &entry.classification {
                    if semantic_bucket(&format!("{} {}", cls.role_name, cls.category)) == gt_bucket {
                        v3_sem += 1;
                        if is_accepted_classification(cls) {
                            v3_sem_acc += 1;
                        }
                    }
                }
            }
        }

        let v2_some_cnt = v2_classes
            .iter()
            .filter(|c| c.as_ref().is_some_and(|m| m.category != "Unused & Flat"))
            .count();
        let v2_c_cnt = v2_classes
            .iter()
            .filter(|c| {
                c.as_ref()
                    .is_some_and(|m| m.category != "Unused & Flat" && is_accepted_classification(m))
            })
            .count();
        let v3_some_cnt = v3_report
            .tables
            .iter()
            .filter(|e| {
                e.classification
                    .as_ref()
                    .is_some_and(|m| m.category != "Unused & Flat")
            })
            .count();
        let v3_c_cnt = v3_report.classified_count;
        let v3_amb_cnt = v3_report
            .tables
            .iter()
            .filter(|e| {
                e.classification
                    .as_ref()
                    .is_some_and(|m| m.status == ClassificationStatus::Ambiguous)
            })
            .count();
        total_gt += gt_maps.len();
        total_v2_recall += v2_hits;
        total_v3_recall += v3_hits;
        total_v2_disc += v2_tables.len();
        total_v3_disc += v3_report.tables.len();
        total_v2_cls += v2_c_cnt;
        total_v2_some_cls += v2_some_cnt;
        total_v3_cls += v3_c_cnt;
        total_v3_some_cls += v3_some_cnt;
        total_v3_amb += v3_amb_cnt;
        total_v2_sem_hits += v2_sem;
        total_v3_sem_hits += v3_sem;
        total_v3_sem_acc_hits += v3_sem_acc;

        // XDF 1.60/1.70 export + roundtrip verification
        let checksum_stub = if rom.len() >= 1024 {
            vec![BlindXdfExportChecksum {
                name: "Auto Range".to_string(),
                start_address: 0,
                end_address: rom.len() - 5,
                store_address: rom.len() - 4,
                data_bits: 16,
                sum_bits: 16,
                little_endian: true,
                calculation_method: "SUM".to_string(),
            }]
        } else {
            Vec::new()
        };
        let exported_xdf = export_blind_v3_xdf_xml(
            pair.label,
            &v3_report.tables,
            &v3_report.limiters,
            &v3_report.dtc_tables,
            &checksum_stub,
        );
        let parsed_back = parse_xdf_full(&exported_xdf).expect("V3 XDF export must re-parse cleanly");
        assert_eq!(
            parsed_back.maps.len(),
            v3_report.tables.len(),
            "Exported XDF map count mismatch on {}",
            pair.label
        );

        // Spot check .ols project container round-trip on first pair
        if pair_idx == 0 {
            let proj = OlsProject {
                header: OlsHeader { magic: 0x0B, format_version: 200, declared_size: 0 },
                metadata: OlsMetadata {
                    make: v3_report.priors.fingerprint.manufacturer.clone(),
                    model: pair.label.to_string(),
                    ..Default::default()
                },
                versions: vec![OlsVersionImage {
                    index: 0,
                    name: "Stock Blind Scan".to_string(),
                    segments: Vec::new(),
                    base_address: v3_report.priors.inferred_flash_base,
                    rom_data: rom.clone(),
                }],
                maps: Vec::new(),
                warnings: Vec::new(),
            };
            let ols_bytes = export_ols_project(&proj).expect("export_ols_project");
            let reparsed_ols = parse_ols(&ols_bytes).expect("reparse exported .ols");
            assert_eq!(reparsed_ols.versions.len(), 1);
            assert_eq!(reparsed_ols.versions[0].rom_data.len(), rom.len());
        }

        // Verify read-only integrity on disk
        assert_eq!(sha256_bytes(&std::fs::read(&bin_path).unwrap()), bin_sha_before);
        assert_eq!(sha256_bytes(&std::fs::read(&xdf_path).unwrap()), xdf_sha_before);

        let v2_pct = if v2_tables.is_empty() { 0.0 } else { (v2_c_cnt as f64) * 100.0 / (v2_tables.len() as f64) };
        let v3_pct = if v3_report.tables.is_empty() { 0.0 } else { (v3_c_cnt as f64) * 100.0 / (v3_report.tables.len() as f64) };
        println!(
            "{:<26} | {:>5} | {:>4}/{:<6} | {:>4}/{:<6} | {:>3}/{:>5.1}% | {:>3}/{:>5.1}% | OK ({}, lim={}, dtc={})",
            pair.label,
            gt_maps.len(),
            v2_hits,
            v2_tables.len(),
            v3_hits,
            v3_report.tables.len(),
            v2_sem,
            v2_pct,
            v3_sem,
            v3_pct,
            v3_report.priors.fingerprint.family,
            v3_report.limiters.len(),
            v3_report.dtc_tables.len(),
        );
    }

    let v2_cls_pct = if total_v2_disc == 0 { 0.0 } else { total_v2_cls as f64 * 100.0 / total_v2_disc as f64 };
    let v3_cls_pct = if total_v3_disc == 0 { 0.0 } else { total_v3_cls as f64 * 100.0 / total_v3_disc as f64 };
    println!("-----------------------------------------------------------------------------------------");
    println!(
        "TOTAL across 14 held-out: GT={} | V2 recall={}/{} sem={} acc={}/{} some={} ({:.1}%) | V3 recall={}/{} sem_all={} sem_acc={} acc={}/{} some={} amb={} ({:.1}%)",
        total_gt,
        total_v2_recall,
        total_gt,
        total_v2_sem_hits,
        total_v2_cls,
        total_v2_disc,
        total_v2_some_cls,
        v2_cls_pct,
        total_v3_recall,
        total_gt,
        total_v3_sem_hits,
        total_v3_sem_acc_hits,
        total_v3_cls,
        total_v3_disc,
        total_v3_some_cls,
        total_v3_amb,
        v3_cls_pct,
    );

    assert!(total_gt > 100, "Expected substantial held-out GT maps");
    assert!(
        total_v3_recall >= total_v2_recall,
        "V3 recall ({total_v3_recall}) must be >= V2 recall ({total_v2_recall})"
    );
    assert!(
        total_v3_some_cls > total_v2_some_cls,
        "V3 total classified candidates ({total_v3_some_cls}) should exceed V2 starter ({total_v2_some_cls}) before safety quarantine ({total_v3_amb} ambiguous)"
    );
    assert!(
        total_v3_amb > 0,
        "V3 must strictly quarantine ambiguous classifications (got {total_v3_amb})"
    );
    assert_eq!(
        total_v3_cls + total_v3_amb,
        total_v3_some_cls,
        "V3 non-flat classifications ({total_v3_some_cls}) must equal accepted ({total_v3_cls}) + ambiguous ({total_v3_amb}) with 0 unexpected drops"
    );
    // Note: floor reflects elimination of ~47 false-positive GenericFallback Boost matches on N/A Honda/Suzuki ECUs
    assert!(
        total_v3_cls >= 3650,
        "Strict accepted V3 yield regression floor (got {total_v3_cls}, expected >= 3650)"
    );
    assert!(
        total_v3_sem_acc_hits > total_v2_sem_hits && total_v3_sem_hits > total_v2_sem_hits,
        "V3 semantic agreement (accepted={total_v3_sem_acc_hits}, all={total_v3_sem_hits}) must beat V2 starter ({total_v2_sem_hits})"
    );
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: HELDOUT_PAIRS.len(),
            discovered: HELDOUT_PAIRS.len(),
            valid: HELDOUT_PAIRS.len(),
            executed: HELDOUT_PAIRS.len(),
            skipped: 0,
            failed: 0,
            missing: 0,
            duplicate_rows_skipped: 0,
        }
        .format_line("blind_v3_ecu_master")
    );
}
