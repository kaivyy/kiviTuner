//! Super-complete cross-generation (`1995` -> `2026`, `128 KiB` -> `8.12 MiB`) Blind Auto V3
//! discovery + XDF/OLS round-trip benchmark spanning motorcycles & cars.

use kivi_core::hex_ingest::ingest_firmware;
use kivi_defs::xdf::{parse_xdf_full, parse_xdf_full_bytes};
use kivi_formats::ols_export::export_ols_project;
use kivi_formats::ols_project::{parse_ols, OlsHeader, OlsMetadata, OlsProject, OlsVersionImage};
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::xdf_export::{export_blind_v3_xdf_xml, BlindXdfExportChecksum};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Instant;

struct SuperBlindCase {
    kind: &'static str,
    era: &'static str,
    label: &'static str,
    rom_path: &'static str,
    xdf_path: Option<&'static str>,
}

const SUPER_CASES: &[SuperBlindCase] = &[
    // Motorcycles (1995 -> 2026)
    SuperBlindCase {
        kind: "MOTO", era: "1995", label: "Ducati_900SS_128K",
        rom_path: "/root/ecu_master_database/01_MOTORCYCLES/DUCATI/SUPERBIKE_MONSTER/AM28F010_DUCATI_900_SS_EU.bin",
        xdf_path: Some("/root/ecu_master_database/01_MOTORCYCLES/DUCATI/SUPERBIKE_MONSTER/Ducati_M15_3.xdf"),
    },
    SuperBlindCase {
        kind: "MOTO", era: "2004", label: "Honda_CBR600RR_256K",
        rom_path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR600RR_CBR1000RR/38770-MEL-613.bin",
        xdf_path: Some("/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR600RR_CBR1000RR/38770-MEL.xdf"),
    },
    SuperBlindCase {
        kind: "MOTO", era: "2009", label: "Suzuki_GSXR750_1M",
        rom_path: "/root/ecu_master_database/01_MOTORCYCLES/SUZUKI/SUPERSPORT_GSXR600_GSXR750/G750K9G.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "MOTO", era: "2018", label: "Honda_CBR1000RR_1M",
        rom_path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR600RR_CBR1000RR/38770-MKF-TK2.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "MOTO", era: "2020+", label: "Honda_CBR250RR_HRC_1M",
        rom_path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR250RR/STOCK_ORIGINAL_38770-K64-R02_Honda_CBR250RR_HRC_Race_ECU_(2017-2024).bin",
        xdf_path: Some("/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf"),
    },
    SuperBlindCase {
        kind: "MOTO", era: "2023", label: "Yamaha_Aerox_Conn_1M",
        rom_path: "/root/ecu_master_database/01_MOTORCYCLES/YAMAHA/MATIC_AEROX_CONNECTED/YAMAHA_ALL_NEW_AEROX_CONNECTED_155_VVA_2021-2024_BBP-H594A-11.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "MOTO", era: "2024", label: "Suzuki_Busa_Gen3_EU_2M",
        rom_path: "/root/ecu_master_database/01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin",
        xdf_path: Some("/root/ecu_master_database/01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf"),
    },
    SuperBlindCase {
        kind: "MOTO", era: "2024", label: "Suzuki_Busa_Gen3_Enc_2M",
        rom_path: "/root/ecu_master_database/01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/Hayabusa gen 3 stock.bin",
        xdf_path: Some("/root/ecu_master_database/01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/Suzuki-GSXR1300-32910-10LX0.xdf"),
    },

    // Cars (1995 -> 2026, up to 8.12 MiB)
    SuperBlindCase {
        kind: "CAR", era: "1995", label: "Porsche_993_Turbo_128K",
        rom_path: "/root/ecu_master_database/02_CARS/PORSCHE/PORSCHE_993_3_6L_TWIN_TURBO/Porsche 933 3.6T 408HP 99361868285 0261204377 355728.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/PORSCHE/PORSCHE_993_3_6L_TWIN_TURBO/TunerPro BRO Por 993 Turbo MAF only.xdf"),
    },
    SuperBlindCase {
        kind: "CAR", era: "2004", label: "BMW_M3_CSL_MSS54_1M",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/M_POWER_MSS54_M3_CSL/02_BIN_FULL_DUMPS/MSS54HP_TO_CSL_CONVERSION/Full 211323000401PD31_TERRA.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2004", label: "Ferrari_360_ME73_512K",
        rom_path: "/root/ecu_master_database/02_CARS/FERRARI/FERRARI_360_MODENA_CHALLENGE_ME73/Ferrari 360 Challenge.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2006", label: "Subaru_25i_E2VH202C_1M",
        rom_path: "/root/ecu_master_database/02_CARS/SUBARU/IMPREZA_WRX_STI_EJ20_EJ25/Subaru_Impreza_2006_2.5i_E2VH202C_stock.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2007", label: "Audi_S6_V10_MED91_2M",
        rom_path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S6_V10_R8_V8_MED91/Audi_S6_V10_MED9.1_Right_0261S02367_387930.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2008", label: "Audi_R8_V8_MED91_2M",
        rom_path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S6_V10_R8_V8_MED91/Audi_R8_4.2_V8_MED9.1_0261S02234_390288.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2008", label: "Audi_Q7_42TDI_EDC16_2M",
        rom_path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_Q7_42TDI_EDC16CP34/Audi_Q7_4.2TDI_EDC16CP34_4L0910560D_EU.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2007", label: "Peugeot_SID803A_2M",
        rom_path: "/root/ecu_master_database/02_CARS/EUROPEAN_OTHER/PSA_PEUGEOT_CITROEN_HDI_EDC15_EDC16/Peugeot_2.0HDI_SID803A_5WS40612B_9664626680.ORI",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2007", label: "Alfa_159_EDC16C39_2M",
        rom_path: "/root/ecu_master_database/02_CARS/ALFA_ROMEO/BOSCH_EDC15C_EDC16C39_ORIGINAL_DUMPS/Alfa_159_1.9JTDM_EDC16C39_0281013138_380494.ori",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2008", label: "BMW_E90_N54_INA0S_2M",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/BMW_N54_MSD80_MSD81_335I_135I/bmw-n54-ina0s-original.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/BMW/BMW_N54_MSD80_MSD81_335I_135I/INA0S.xdf"),
    },
    SuperBlindCase {
        kind: "CAR", era: "2010", label: "BMW_530d_EDC17CP09_2M",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/EDC17_CP02_CP09_330D_530D_X5D/BMW_EDC17CP09_530D_WinOLS_Stock.ori",
        xdf_path: Some("/root/ecu_master_database/02_CARS/BMW/EDC17_CP02_CP09_330D_530D_X5D/EDC17CP09_HW0281017487_SW10375506116137U6A_Community_v1.2.xdf"),
    },
    SuperBlindCase {
        kind: "CAR", era: "2011", label: "BMW_E92_M3_MSS60_5M.hex",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/M_POWER_MSS60_M3_V8/INJ_E90_BG11_US_HS_011 _530_3_2710_inj_2.hex",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2011", label: "VW_EDC17C46_20TDI_2M",
        rom_path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/VW_EDC17C46_20TDI/VW_2.0TDI_CFGB_EDC17C46_03L906018BC_9784.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2012", label: "GM_E39a_3M",
        rom_path: "/root/ecu_master_database/02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/E39a_3072KiB_12664221.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2015", label: "Subaru_WRX_S4_2M.hex",
        rom_path: "/root/ecu_master_database/02_CARS/SUBARU/IMPREZA_WRX_STI_EJ20_EJ25/LV9N100B-2015-JDM-Subaru-Impreza-WRX-S4.hex",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2016", label: "Audi_A5_Simos18_4M",
        rom_path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_SIMOS18_1/Audi_A5_2.0TFSI_Simos18.1_8T2907115_0007_SC800H1400_Stock.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2018", label: "GM_Sierra_E92A_4M",
        rom_path: "/root/ecu_master_database/02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/E92A-2018-Sierra-5.3-auto-ECM.bin",
        xdf_path: None,
    },
    SuperBlindCase {
        kind: "CAR", era: "2018", label: "BMW_F80_M3_S55_4M",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/M_POWER_S55_F80_M3_F82_M4/ORIGINAL_BINS/00005BA8135A01_original.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/BMW/M_POWER_S55_F80_M3_F82_M4/TUNERPRO_XDFS/00005BA8135A01.xdf"),
    },
    SuperBlindCase {
        kind: "CAR", era: "2019", label: "Hyundai_i30N_SIM2K250",
        rom_path: "/root/ecu_master_database/02_CARS/HYUNDAI_KIA/SIM2K_250_HYUNDAI_N_SERIES/Original [OSPNKM___T3A].bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/HYUNDAI_KIA/SIM2K_250_HYUNDAI_N_SERIES/OSPNKM___T3A.xdf"),
    },
    SuperBlindCase {
        kind: "CAR", era: "2018", label: "BMW_B58_MG1CS003_7.75M",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/MG_FLASHER_B58_B48_S58_S55_XDFS/B48 B58 Gen 1/BMW_B58_3.0T_BOSCH_MG1CS003_10SW002828_iRom_original.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/BMW/MG_FLASHER_B58_B48_S58_S55_XDFS/B48 B58 Gen 1/BMW_B58_MG1CS003_R0C9J772B.xdf"),
    },
    SuperBlindCase {
        kind: "CAR", era: "2021", label: "BMW_B58_Gen2_8M",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/B58_3_0L_TURBO_GEN1_GEN2/00005D55506406_b58o1_original.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/BMW/B58_3_0L_TURBO_GEN1_GEN2/00005D55506406.xdf"),
    },
    SuperBlindCase {
        kind: "CAR", era: "2021", label: "BMW_F90_M5_S63_8M",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/S63_TWIN_TURBO_V8_M5_M6_X5M/00004ACF289605_original.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/BMW/S63_TWIN_TURBO_V8_M5_M6_X5M/00004ACF289605.xdf"),
    },
    SuperBlindCase {
        kind: "CAR", era: "2022", label: "BMW_G80_M3_S58_8M",
        rom_path: "/root/ecu_master_database/02_CARS/BMW/M_POWER_S58_G80_M3_M4/00005C64145A05_original.bin",
        xdf_path: Some("/root/ecu_master_database/02_CARS/BMW/M_POWER_S58_G80_M3_M4/00005C64145A05.xdf"),
    },
    SuperBlindCase {
        kind: "CAR", era: "2024", label: "Toyota_Veloz_RH850_1M",
        rom_path: "/root/ecu_master_database/02_CARS/TOYOTA_DAIHATSU/YARIS_CROSS_VELOZ_2NR_VE/TOYOTA_RH850_P1M_E_SECOC_8965B4512000.bin",
        xdf_path: None,
    },
];

fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().into()
}

fn spans_match(a_start: usize, a_end: usize, b_start: usize, b_end: usize) -> bool {
    if a_start.abs_diff(b_start) <= 8 {
        return true;
    }
    let overlap = a_end.min(b_end).saturating_sub(a_start.max(b_start));
    let min_len = (a_end - a_start).min(b_end - b_start).max(1);
    overlap * 2 >= min_len
}

#[test]
fn blind_v3_supercomplete_moto_and_car_cross_era_benchmark() {
    if !Path::new("/root/ecu_master_database").exists() {
        eprintln!("SKIP: /root/ecu_master_database absent");
        return;
    }

    println!("\n=== BLIND AUTO V3 SUPERCOMPLETE CROSS-ERA BENCHMARK (1995-2026, 128K-8M) ===");
    println!(
        "{:<4} | {:<5} | {:<23} | {:>7} | {:<11} | {:>5} | {:>5} | {:>4} | {:>4} | {:>6} | {:>12} | Family",
        "Type", "Era", "ROM Case", "KiB", "Arch", "Tbls", "Cls", "Lim", "DTC", "Time", "GT Recall"
    );

    let mut tested = 0usize;
    let mut ols_checked = 0usize;
    let mut xdf_pairs_checked = 0usize;

    for case in SUPER_CASES {
        let p = Path::new(case.rom_path);
        if !p.exists() {
            println!("{:<4} | {:<5} | {:<23} | MISSING", case.kind, case.era, case.label);
            continue;
        }
        let raw = std::fs::read(p).expect("read ecu");
        let sha_before = sha256_bytes(&raw);
        let ing = ingest_firmware(&raw, 0xFF).expect("ingest");
        let rom = &ing.bytes;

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
        let rep = discover_blind_v3(rom, &opts);
        let elapsed = t0.elapsed();

        let recall_str = if let Some(xdf_p) = case.xdf_path.map(Path::new).filter(|x| x.exists()) {
            let xdf_bytes = std::fs::read(xdf_p).expect("read xdf");
            match parse_xdf_full_bytes(&xdf_bytes) {
                Ok(defs) => {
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
                        xdf_pairs_checked += 1;
                        format!("{hits}/{} ({:.0}%)", gt_2d.len(), (hits as f64 * 100.0) / gt_2d.len() as f64)
                    }
                }
                Err(_) => "enc-xdf".to_string(),
            }
        } else {
            "-".to_string()
        };

        // Validate XDF XML export roundtrip on every scanned ROM
        let xdf_out = export_blind_v3_xdf_xml(
            case.label,
            &rep.tables,
            &rep.limiters,
            &rep.dtc_tables,
            &[] as &[BlindXdfExportChecksum],
        );
        let reparsed_xdf = parse_xdf_full(&xdf_out).expect("exported blind V3 XDF must re-parse");
        assert_eq!(reparsed_xdf.maps.len(), rep.tables.len(), "XDF export count mismatch on {}", case.label);

        // Validate .ols project export roundtrip on representative bike & 8 MiB modern car ECUs
        if matches!(case.label, "Suzuki_Busa_Gen3_EU_2M" | "BMW_G80_M3_S58_8M" | "Audi_A5_Simos18_4M") {
            let proj = OlsProject {
                header: OlsHeader { magic: 0x0B, format_version: 200, declared_size: 0 },
                metadata: OlsMetadata {
                    make: rep.priors.fingerprint.manufacturer.clone(),
                    model: case.label.to_string(),
                    ..Default::default()
                },
                versions: vec![OlsVersionImage {
                    index: 0,
                    name: "Stock".to_string(),
                    segments: Vec::new(),
                    base_address: rep.priors.inferred_flash_base,
                    rom_data: rom.clone(),
                }],
                maps: Vec::new(),
                warnings: Vec::new(),
            };
            let ols_bytes = export_ols_project(&proj).expect("export ols");
            let reparsed_ols = parse_ols(&ols_bytes).expect("reparse ols");
            assert_eq!(reparsed_ols.versions[0].rom_data.len(), rom.len());
            ols_checked += 1;
        }

        println!(
            "{:<4} | {:<5} | {:<23} | {:>7} | {:<11} | {:>5} | {:>5} | {:>4} | {:>4} | {:>5.2}s | {:>12} | {}",
            case.kind,
            case.era,
            case.label,
            rom.len() / 1024,
            format!("{:?}", rep.priors.arch),
            rep.tables.len(),
            rep.classified_count,
            rep.limiters.len(),
            rep.dtc_tables.len(),
            elapsed.as_secs_f64(),
            recall_str,
            rep.priors.fingerprint.family,
        );

        assert_eq!(sha256_bytes(&std::fs::read(p).unwrap()), sha_before, "Input mutated on {}", case.label);
        tested += 1;
    }

    println!(
        "\nSUMMARY: tested={tested}, xdf_pairs_checked={xdf_pairs_checked}, ols_roundtrips={ols_checked}"
    );
    assert!(tested >= 28, "expected >=28 large/cross-era ECUs tested, got {tested}");
    assert!(xdf_pairs_checked >= 8, "expected >=8 XDF GT recall pairs checked, got {xdf_pairs_checked}");
    assert_eq!(ols_checked, 3, "expected 3 large/moto .ols export roundtrips");
}
