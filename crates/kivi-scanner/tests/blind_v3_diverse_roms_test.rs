//! Blind Auto V3 discovery test across a varied cross-brand set of real ECU dumps
//! (`.bin`, `.ori`, `.mpc`, `.MOD`, `.s19`, `.rom`, `.hex`) disjoint from the existing
//! 14-pair held-out suite, including 4 new `ROM + XDF` ground-truth recall pairs.

use kivi_core::hex_ingest::ingest_firmware;
use kivi_defs::xdf::parse_xdf_full_bytes;
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Instant;

const ECU_MASTER_ROOT: &str = "/root/ecu_master_database";

struct DiverseRomCase {
    label: &'static str,
    rom_path: &'static str,
    xdf_path: Option<&'static str>,
}

const DIVERSE_CASES: &[DiverseRomCase] = &[
    DiverseRomCase {
        label: "BMW_ME72_M62TU_E53.bin",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/BOSCH_ME72_V8_M62TU_X5_E39/Me7.2_m62tub44_e53.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/BMW/BMW_ME72_M62TU_V8/Me7.2_m62tub44_e53.xdf"),
    },
    DiverseRomCase {
        label: "Volvo_M44_S90.BIN",
        rom_path: "/root/ecu_master_database/02_CARS/VOLVO_SAAB/VOLVO_960_S90_V90_MOTRONIC_44/Stock S90.BIN",
        xdf_path: Some("/root/ecu_master_database/02_CARS/VOLVO_SAAB/VOLVO_960_S90_V90_MOTRONIC_44/M44_B6304_S90_0002.xdf"),
    },
    DiverseRomCase {
        label: "VW_GTI_Mk5_MED9.bin",
        rom_path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_GTI_MK5_MED9_2_0TFSI/MED9_STOCK.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_GTI_MK5_MED9_2_0TFSI/1K090711S.xdf"),
    },
    DiverseRomCase {
        label: "Audi_B5_S4_ME71.bin",
        rom_path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_B5_S4_A4_18T_ME7/audi-s4-b5-27t-8d0907551m-stock.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_B5_S4_A4_18T_ME7/8D0907551M-20190711.xdf"),
    },
    DiverseRomCase {
        label: "BMW_E46_M3_MSS54.bin",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/BMW_E46_M3_MSS54_MSS54HP/Full 211322001701JD34.bin",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Ford_Ranger_SID209.ORI",
        rom_path: "/root/ecu_master_database/02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford_2016_ranger_2_2_SID209.ORI",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Ford_Everest_SID209.mpc",
        rom_path: "/root/ecu_master_database/02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/FORD_EVEREST_2016_3.2L_TDCI_CONTINENTAL_SID209_EB3A-12B684-FC.mpc",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Ford_Ranger_EGR.MOD",
        rom_path: "/root/ecu_master_database/02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford-ranger-2-2-SID209-mod-egr.MOD",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Ford_Focus_MED17_2.ori",
        rom_path: "/root/ecu_master_database/02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford_2012_Focus_mk3_2_0_160hp.ori",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "VAG_EDC17CP14.MPC",
        rom_path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/BOSCH_EDC17CP14_2_0TDI/edc17cp14-new.MPC",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Honda_PGMFI_PR4.rom",
        rom_path: "/root/ecu_master_database/02_CARS/HONDA_ACURA/INTEGRA_TYPE_R/pr4-q02-54.rom",
        xdf_path: None,
    },
    DiverseRomCase {
        label: "Saab_Trionic7_t7.s19",
        rom_path: "/root/repos/ecu/TuningSuites/CommonSuiteTest/Resources/t7.s19",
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
    if !Path::new(ECU_MASTER_ROOT).exists() {
        eprintln!("SKIP: {ECU_MASTER_ROOT} not present on this host");
        return;
    }

    println!("\n=== BLIND AUTO V3 DIVERSE ROM FORMAT BENCHMARK ===");
    println!(
        "{:<24} | {:>9} | {:>12} | {:>6} | {:>6} | {:>4} | {:>6} | {:>12}",
        "ROM Case", "Size", "Arch", "Tables", "Cls", "DTC", "Time", "GT Recall"
    );

    let mut tested = 0usize;
    for case in DIVERSE_CASES {
        let p = Path::new(case.rom_path);
        if !p.exists() {
            continue;
        }
        let raw = std::fs::read(p).expect("read diverse rom");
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

        let recall_str = if let Some(xdf_p) = case.xdf_path.map(Path::new).filter(|x| x.exists()) {
            let xdf_bytes = std::fs::read(xdf_p).expect("read xdf");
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
    assert!(tested >= 10, "expected >=10 diverse ROMs tested, got {tested}");
}
