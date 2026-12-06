//! Blind Auto V3 discovery test across a varied cross-brand set of real ECU dumps
//! (`.bin`, `.ori`, `.mpc`, `.MOD`, `.s19`, `.rom`, `.hex`) disjoint from the existing
//! 14-pair held-out suite, including 4 new `ROM + XDF` ground-truth recall pairs.

use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_or_local, CorpusResolution, CorpusRunSummary,
    CorpusTestState,
};
use kivi_core::hex_ingest::ingest_firmware;
use kivi_defs::xdf::parse_xdf_full_bytes;
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use sha2::{Digest, Sha256};
use std::time::Instant;

struct DiverseRomCase {
    label: &'static str,
    rom_path: &'static str,
    xdf_path: Option<&'static str>,
}

const DIVERSE_CASES: &[DiverseRomCase] = &[
    DiverseRomCase {
        label: "BMW_ME72_M62TU_E53.bin",
        rom_path: "02_CARS/BMW/BMW_ME72_M62TU_V8/Me7.2_m62tub44_e53.bin",
        xdf_path: Some("02_CARS/BMW/BMW_ME72_M62TU_V8/Me7.2_m62tub44_e53.xdf"),
    },
    DiverseRomCase {
        label: "Volvo_M44_S90.BIN",
        rom_path: "02_CARS/VOLVO_SAAB/VOLVO_960_S90_V90_MOTRONIC_44/Stock_S90.bin",
        xdf_path: Some("02_CARS/VOLVO_SAAB/VOLVO_960_S90_V90_MOTRONIC_44/M44_B6304_S90_0002.xdf"),
    },
    DiverseRomCase {
        label: "VW_GTI_Mk5_MED9.bin",
        rom_path: "02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_GTI_MK5_MED9_1/MED9_STOCK.bin",
        xdf_path: Some("02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_GTI_MK5_MED9_1/1K090711S.xdf"),
    },
    DiverseRomCase {
        label: "Audi_B5_S4_ME71.bin",
        rom_path: "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.bin",
        xdf_path: Some("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_B5_S4_A4_18T_ME7/8D0907551M-20190711.xdf"),
    },
    DiverseRomCase {
        label: "BMW_E46_M3_MSS54.bin",
        rom_path: "02_CARS/BMW/BMW_E46_M3_MSS54_MSS54HP/Full_211322001701JD34.bin",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Ford_Ranger_SID209.ORI",
        rom_path: "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford_2016_ranger_2_2_SID209.ORI",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Ford_Everest_SID209.mpc",
        rom_path: "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford_everest_3_2_HW-EB3A-12B684-FC.MPC",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Ford_Ranger_EGR.MOD",
        rom_path: "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford-ranger-2-2-SID209-mod-egr.MOD",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Ford_Focus_MED17_2.ori",
        rom_path: "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/ford_backup.ori",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "VAG_EDC17CP14.MPC",
        rom_path: "02_CARS/VAG_AUDI_VOLKSWAGEN/BOSCH_EDC17CP14_2_0TDI/edc17cp14-new.MPC",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Honda_PGMFI_PR4.rom",
        rom_path: "02_CARS/HONDA_ACURA/INTEGRA_TYPE_R/pr4-q02-54.rom",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Saab_Trionic7_t7.s19",
        rom_path: "$KIVI_TUNING_SUITES_DIR/CommonSuiteTest/Resources/t7.s19",
        xdf_path: None,
    },
];

fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().into()
}

fn spans_match(a_start: usize, a_end: usize, b_start: usize, b_end: usize) -> bool {
    if a_start.abs_diff(b_start) <= 4 {
        return true;
    }
    let overlap = a_end.min(b_end).saturating_sub(a_start.max(b_start));
    let min_len = (a_end - a_start).min(b_end - b_start).max(1);
    overlap * 2 >= min_len
}

#[test]
fn blind_v3_scans_diverse_real_ecu_formats() {
    let root = match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(p) => p,
        CorpusResolution::NotConfigured => {
            println!(
                "{}",
                CorpusRunSummary {
                    state: CorpusTestState::NotRunExternalCorpus,
                    expected: DIVERSE_CASES.len(),
                    discovered: 0,
                    valid: 0,
                    executed: 0,
                    skipped: 0,
                    failed: 0,
                    missing: 0,
                    duplicate_rows_skipped: 0,
                }
                .format_line("blind_v3_diverse_roms")
            );
            return;
        }
    };

    println!("\n=== BLIND AUTO V3 DIVERSE ROM FORMAT BENCHMARK ===");
    println!(
        "{:<24} | {:>9} | {:>12} | {:>6} | {:>6} | {:>4} | {:>6} | {:>12}",
        "ROM Case", "Size", "Arch", "Tables", "Cls", "DTC", "Time", "GT Recall"
    );

    let mut tested = 0usize;
    let mut skipped_optional = 0usize;
    for case in DIVERSE_CASES {
        let p = if let Some(rel) = case.rom_path.strip_prefix("$KIVI_TUNING_SUITES_DIR/") {
            let Some(ts_dir) = std::env::var_os("KIVI_TUNING_SUITES_DIR") else {
                skipped_optional += 1;
                continue;
            };
            let cand = std::path::Path::new(&ts_dir).join(rel);
            if cand.is_file() {
                cand
            } else {
                skipped_optional += 1;
                continue;
            }
        } else {
            require_corpus_file(&root, case.rom_path)
        };
        let raw = std::fs::read(&p).expect("read diverse rom");
        let sha_before = sha256_bytes(&raw);
        let ing = ingest_firmware(&raw, 0xFF).expect("ingest diverse rom");
        let rom = ing.bytes;

        let opts = BlindV3ScanOptions {
            include_curves: true,
            include_8bit: None,
            include_32bit: None,
            include_flat: false,
            max_tables: None,
            dtc_min_entries: 8,
            custom_rules_json: None,
        };

        let t0 = Instant::now();
        let rep = discover_blind_v3(&rom, &opts);
        let elapsed = t0.elapsed();

        let recall_str = if let Some(xdf_p) = case.xdf_path.map(|x| require_corpus_file(&root, x)) {
            let xdf_bytes = std::fs::read(&xdf_p).expect("read xdf");
            let defs = parse_xdf_full_bytes(&xdf_bytes).expect("parse xdf");
            let gt_2d: Vec<_> = defs
                .maps
                .iter()
                .filter(|m| m.rows * m.cols >= 4 && m.address < rom.len())
                .collect();
            let hits = gt_2d
                .iter()
                .filter(|gt| {
                    let gs = gt.address;
                    let ge = gs + gt.rows.max(1) * gt.cols.max(1) * gt.dtype.byte_size().max(1);
                    rep.tables.iter().any(|e| {
                        let ts = e.table.address;
                        let te = ts
                            + e.table.rows * e.table.cols * (e.table.cell_bits as usize / 8).max(1);
                        spans_match(gs, ge, ts, te)
                    })
                })
                .count();
            if gt_2d.is_empty() {
                "n/a".to_string()
            } else {
                format!("{hits}/{} ({:.0}%)", gt_2d.len(), (hits as f64 * 100.0) / gt_2d.len() as f64)
            }
        } else {
            "-".to_string()
        };

        println!(
            "{:<24} | {:>9} | {:>12} | {:>6} | {:>6} | {:>4} | {:>5.2}s | {:>12}",
            case.label,
            rom.len(),
            format!("{:?}", rep.priors.arch),
            rep.tables.len(),
            rep.classified_count,
            rep.dtc_tables.len(),
            elapsed.as_secs_f64(),
            recall_str
        );

        assert_eq!(sha256_bytes(&raw), sha_before, "ROM input mutated on {}", case.label);
        tested += 1;
    }
    let expected_corpus_cases = DIVERSE_CASES
        .iter()
        .filter(|c| !c.rom_path.starts_with("$KIVI_TUNING_SUITES_DIR/"))
        .count();
    assert!(
        tested >= expected_corpus_cases,
        "INVALID_FIXTURE: expected all {expected_corpus_cases} corpus diverse ROMs tested, got {tested}"
    );
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: DIVERSE_CASES.len(),
            discovered: tested + skipped_optional,
            valid: tested,
            executed: tested,
            skipped: skipped_optional,
            failed: 0,
            missing: 0,
            duplicate_rows_skipped: 0,
        }
        .format_line("blind_v3_diverse_roms")
    );
}
