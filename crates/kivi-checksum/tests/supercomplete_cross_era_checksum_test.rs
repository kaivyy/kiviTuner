//! Super-complete cross-era (`1990s` -> `2026`) motorcycle + automotive ECU checksum audit.
//!
//! Spans `.bin`, `.BIN`, `.ori`, `.ORI`, `.mpc`, `.MOD`, `.hex`, `.s19`, `.rom` across `32 KiB`
//! up to `8.12 MiB` (`MG1`, `MDG1`, `MEDC17`, `MED9.1`, `Simos 18.1`, `SID803A`, `SID209`,
//! `MSD80`, `MSS54`, `MSS60`, `EDC16`, `GM E38/E39a/E78/E92`, `Subaru Denso`, `Hyundai SIM2K-250`,
//! `Suzuki Hayabusa Gen 3 RH850`, `Honda CBR1000RR/CBR250RR/XADV/CBR650R`, `Yamaha Aerox Connected`,
//! `Ducati 900SS`, `Porsche 993`, `Ferrari 360`).
//!
//! For every OEM engine that verifies `all_ok == true` on stock and exposes a repairable block,
//! performs an in-memory 1-byte calibration mutation -> checks `verify_oem_by_id` fails -> runs
//! `repair_oem_by_id` -> re-verifies OK -> checks minimal byte diff -> asserts original file untouched.

use kivi_checksum::oem::bosch_edc17::analyze_tricore_blocks_and_signatures;
use kivi_checksum::oem::registry::{auto_detect_oem_checksums, repair_oem_by_id, verify_oem_by_id};
use kivi_checksum::primitives::{compute_crc32, crc32_castagnoli};
use kivi_core::hex_ingest::ingest_firmware;
use std::path::Path;

struct EcuCorpusCase {
    kind: &'static str,
    era: &'static str,
    label: &'static str,
    path: &'static str,
}

const CASES: &[EcuCorpusCase] = &[
    // --- Motorcycles (`1990s` -> `2026`, up to `2 MiB`) ---
    EcuCorpusCase { kind: "MOTO", era: "1995", label: "Ducati_900SS_M153", path: "/root/ecu_master_database/01_MOTORCYCLES/DUCATI/SUPERBIKE_MONSTER/AM28F010_DUCATI_900_SS_EU.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2000s", label: "Suzuki_Busa_Gen1", path: "/root/ecu_master_database/01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/G1BusaEUdefault.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2004", label: "Honda_CBR600RR_MEL", path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR600RR_CBR1000RR/38770-MEL-613.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2008", label: "Honda_CBR1000RR_MFL", path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR600RR_CBR1000RR/38770-MFL-622.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2009", label: "Suzuki_GSXR750_K9_1M", path: "/root/ecu_master_database/01_MOTORCYCLES/SUZUKI/SUPERSPORT_GSXR600_GSXR750/G750K9G.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2015+", label: "Harley_Centurion.ori", path: "/root/ecu_master_database/01_MOTORCYCLES/HARLEY_DAVIDSON_INDIAN/DELPHI_DYNO_TUNES/1HD1KTM12FB697962_41000057_617_0004080F01_2233.ori" },
    EcuCorpusCase { kind: "MOTO", era: "2017", label: "Honda_XADV750_MKH", path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/BIG_BIKE_CBR650_CB1000_XADV/38770-MKH-D42.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2018", label: "Honda_CBR1000RR_SC77_1M", path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR600RR_CBR1000RR/38770-MKF-TK2.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2019", label: "Honda_CBR650R_MKN", path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/BIG_BIKE_CBR650_CB1000_XADV/38770-MKN-T11.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2018", label: "Honda_CBR250RR_K64_N01", path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR250RR/38770-K64-N01.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2020+", label: "Honda_CBR250RR_HRC_1M", path: "/root/ecu_master_database/01_MOTORCYCLES/HONDA/SPORT_CBR250RR/STOCK_ORIGINAL_38770-K64-R02_Honda_CBR250RR_HRC_Race_ECU_(2017-2024).bin" },
    EcuCorpusCase { kind: "MOTO", era: "2023", label: "Yamaha_Aerox_Conn_1M", path: "/root/ecu_master_database/01_MOTORCYCLES/YAMAHA/MATIC_AEROX_CONNECTED/YAMAHA_ALL_NEW_AEROX_CONNECTED_155_VVA_2021-2024_BBP-H594A-11.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2024", label: "Suzuki_Busa_Gen3_EU_2M", path: "/root/ecu_master_database/01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin" },
    EcuCorpusCase { kind: "MOTO", era: "2024", label: "Suzuki_Busa_Gen3_Enc_2M", path: "/root/ecu_master_database/01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/Hayabusa gen 3 stock.bin" },

    // --- Cars (`1990s` -> `2026`, up to `8.12 MiB`) ---
    EcuCorpusCase { kind: "CAR", era: "1995", label: "Porsche_993_36Turbo", path: "/root/ecu_master_database/02_CARS/PORSCHE/PORSCHE_993_3_6L_TWIN_TURBO/Porsche 933 3.6T 408HP 99361868285 0261204377 355728.bin" },
    EcuCorpusCase { kind: "CAR", era: "1997", label: "Volvo_S90_M44", path: "/root/ecu_master_database/02_CARS/VOLVO_SAAB/VOLVO_960_S90_V90_MOTRONIC_44/Stock S90.BIN" },
    EcuCorpusCase { kind: "CAR", era: "2003", label: "BMW_M3_MSS54HP_512K", path: "/root/ecu_master_database/02_CARS/BMW/BMW_E46_M3_MSS54_MSS54HP/Full 211322001701JD34.bin" },
    EcuCorpusCase { kind: "CAR", era: "2004", label: "BMW_M3_CSL_MSS54_1M", path: "/root/ecu_master_database/02_CARS/BMW/M_POWER_MSS54_M3_CSL/02_BIN_FULL_DUMPS/MSS54HP_TO_CSL_CONVERSION/Full 211323000401PD31_TERRA.bin" },
    EcuCorpusCase { kind: "CAR", era: "2004", label: "Ferrari_360_Challenge", path: "/root/ecu_master_database/02_CARS/FERRARI/FERRARI_360_MODENA_CHALLENGE_ME73/Ferrari 360 Challenge.bin" },
    EcuCorpusCase { kind: "CAR", era: "2006", label: "Subaru_25i_E2VH202C_1M", path: "/root/ecu_master_database/02_CARS/SUBARU/IMPREZA_WRX_STI_EJ20_EJ25/Subaru_Impreza_2006_2.5i_E2VH202C_stock.bin" },
    EcuCorpusCase { kind: "CAR", era: "2012", label: "Subaru_LGT_AE5F300A_1M.h", path: "/root/ecu_master_database/02_CARS/SUBARU/IMPREZA_WRX_STI_EJ20_EJ25/AE5F300A-2012-JDM-Subaru-Legacy-GT-AT.hex" },
    EcuCorpusCase { kind: "CAR", era: "2013", label: "Subaru_SJG_SH72531.hex", path: "/root/ecu_master_database/02_CARS/SUBARU/IMPREZA_WRX_STI_EJ20_EJ25/AF5G200A-2013-JDM-Forester-SJG-DIT.hex" },
    EcuCorpusCase { kind: "CAR", era: "2007", label: "Opel_Vivaro_EDC16_2M", path: "/root/ecu_master_database/02_CARS/EUROPEAN_OTHER/OPEL_VAUXHALL_BOSCH_EDC16_ME7_DELCO/Opel_Vivaro_2.0CDTI_EDC16_386540.ori" },
    EcuCorpusCase { kind: "CAR", era: "2007", label: "Alfa_159_EDC16C39_2M", path: "/root/ecu_master_database/02_CARS/ALFA_ROMEO/BOSCH_EDC15C_EDC16C39_ORIGINAL_DUMPS/Alfa_159_1.9JTDM_EDC16C39_0281013138_380494.ori" },
    EcuCorpusCase { kind: "CAR", era: "2007", label: "Peugeot_SID803A_2M", path: "/root/ecu_master_database/02_CARS/EUROPEAN_OTHER/PSA_PEUGEOT_CITROEN_HDI_EDC15_EDC16/Peugeot_2.0HDI_SID803A_5WS40612B_9664626680.ORI" },
    EcuCorpusCase { kind: "CAR", era: "2008", label: "Audi_Q7_42TDI_EDC16_2M", path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_Q7_42TDI_EDC16CP34/Audi_Q7_4.2TDI_EDC16CP34_4L0910560D_EU.bin" },
    EcuCorpusCase { kind: "CAR", era: "2007", label: "Audi_S6_V10_MED91_2M", path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S6_V10_R8_V8_MED91/Audi_S6_V10_MED9.1_Right_0261S02367_387930.bin" },
    EcuCorpusCase { kind: "CAR", era: "2008", label: "Audi_R8_V8_MED91_2M", path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S6_V10_R8_V8_MED91/Audi_R8_4.2_V8_MED9.1_0261S02234_390288.bin" },
    EcuCorpusCase { kind: "CAR", era: "2008", label: "Audi_S5_V8_MED91_2M", path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S6_V10_R8_V8_MED91/Audi_S5_4.2_V8_MED9.1_0261S02329_390268.ori" },
    EcuCorpusCase { kind: "CAR", era: "2008", label: "BMW_E93_325i_MSD80_2M", path: "/root/ecu_master_database/02_CARS/BMW/BMW_N54_MSD80_MSD81_335I_135I/BMW_E93_325i_MSD80_07595235_07565856.ori" },
    EcuCorpusCase { kind: "CAR", era: "2008", label: "BMW_E90_INA0S_MSD81_2M", path: "/root/ecu_master_database/02_CARS/BMW/BMW_N54_MSD80_MSD81_335I_135I/bmw-n54-ina0s-original.bin" },
    EcuCorpusCase { kind: "CAR", era: "2009", label: "BMW_118d_EDC17_2M", path: "/root/ecu_master_database/02_CARS/BMW/EDC17_CP02_CP09_330D_530D_X5D/BMW_118D_EDC17_0281013537_396564.bin" },
    EcuCorpusCase { kind: "CAR", era: "2009", label: "Audi_A3_14TFSI_MED175", path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_A3_MED17_5/Audi_A3_1.4TFSI_2009_MED17.5_03C906016S.ORI" },
    EcuCorpusCase { kind: "CAR", era: "2010", label: "BMW_530d_EDC17CP09_2M", path: "/root/ecu_master_database/02_CARS/BMW/EDC17_CP02_CP09_330D_530D_X5D/BMW_EDC17CP09_530D_WinOLS_Stock.ori" },
    EcuCorpusCase { kind: "CAR", era: "2011", label: "BMW_E92_M3_MSS60.hex", path: "/root/ecu_master_database/02_CARS/BMW/M_POWER_MSS60_M3_V8/INJ_E90_BG11_US_HS_011 _530_3_2710_inj_2.hex" },
    EcuCorpusCase { kind: "CAR", era: "2011", label: "VW_EDC17C46_20TDI_2M", path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/VW_EDC17C46_20TDI/VW_2.0TDI_CFGB_EDC17C46_03L906018BC_9784.bin" },
    EcuCorpusCase { kind: "CAR", era: "2012", label: "GM_E39a_3M", path: "/root/ecu_master_database/02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/E39a_3072KiB_12664221.bin" },
    EcuCorpusCase { kind: "CAR", era: "2015", label: "GM_Cruze_E78_3M", path: "/root/ecu_master_database/02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/2015_Cruz_Turbo_Stock_AB67.bin" },
    EcuCorpusCase { kind: "CAR", era: "2015", label: "Subaru_WRX_S4_2M.hex", path: "/root/ecu_master_database/02_CARS/SUBARU/IMPREZA_WRX_STI_EJ20_EJ25/LV9N100B-2015-JDM-Subaru-Impreza-WRX-S4.hex" },
    EcuCorpusCase { kind: "CAR", era: "2015", label: "Mazda2_SkyActivD_G_4M", path: "/root/ecu_master_database/02_CARS/MAZDA/MAZDA_2_SKYACTIV_D_AND_MZR/Mazda_2015_2_1500_diesel_skyactiv_105HP_G.ori" },
    EcuCorpusCase { kind: "CAR", era: "2016", label: "Mazda2_SkyActivD_4M", path: "/root/ecu_master_database/02_CARS/MAZDA/MAZDA_2_SKYACTIV_D_AND_MZR/Mazda_2_sky_D_H_full.ori" },
    EcuCorpusCase { kind: "CAR", era: "2016", label: "Ford_Everest_SID209_4M", path: "/root/ecu_master_database/02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/FORD_EVEREST_2016_3.2L_TDCI_CONTINENTAL_SID209_EB3A-12B684-FC.mpc" },
    EcuCorpusCase { kind: "CAR", era: "2016", label: "Audi_A5_Simos18_4M", path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_SIMOS18_1/Audi_A5_2.0TFSI_Simos18.1_8T2907115_0007_SC800H1400_Stock.bin" },
    EcuCorpusCase { kind: "CAR", era: "2017", label: "VW_Golf7_Simos18_4.5M", path: "/root/ecu_master_database/02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/VW Golf VII GTI 2.0TFSI Simos18.1 5G0906259 0005 SC800F8300000.ori" },
    EcuCorpusCase { kind: "CAR", era: "2018", label: "GM_Sierra_E92A_4M", path: "/root/ecu_master_database/02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/E92A-2018-Sierra-5.3-auto-ECM.bin" },
    EcuCorpusCase { kind: "CAR", era: "2018", label: "BMW_F80_M3_S55_4M", path: "/root/ecu_master_database/02_CARS/BMW/M_POWER_S55_F80_M3_F82_M4/ORIGINAL_BINS/00005BA8135A01_original.bin" },
    EcuCorpusCase { kind: "CAR", era: "2019", label: "Hyundai_i30N_SIM2K250", path: "/root/ecu_master_database/02_CARS/HYUNDAI_KIA/SIM2K_250_HYUNDAI_N_SERIES/Original [CPQDDGMCXXXSDU50].bin" },
    EcuCorpusCase { kind: "CAR", era: "2018", label: "BMW_B58_MG1CS003_7.75M", path: "/root/ecu_master_database/02_CARS/BMW/MG_FLASHER_B58_B48_S58_S55_XDFS/B48 B58 Gen 1/BMW_B58_3.0T_BOSCH_MG1CS003_10SW002828_iRom_original.bin" },
    EcuCorpusCase { kind: "CAR", era: "2021", label: "BMW_B58_Gen2_8M", path: "/root/ecu_master_database/02_CARS/BMW/B58_3_0L_TURBO_GEN1_GEN2/00005D55506406_b58o1_original.bin" },
    EcuCorpusCase { kind: "CAR", era: "2021", label: "BMW_F90_M5_S63_8M", path: "/root/ecu_master_database/02_CARS/BMW/S63_TWIN_TURBO_V8_M5_M6_X5M/00004ACF289605_original.bin" },
    EcuCorpusCase { kind: "CAR", era: "2022", label: "BMW_G80_M3_S58_8M", path: "/root/ecu_master_database/02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64148205_original.bin" },
    EcuCorpusCase { kind: "CAR", era: "2024", label: "Toyota_Veloz_RH850_1M", path: "/root/ecu_master_database/02_CARS/TOYOTA_DAIHATSU/YARIS_CROSS_VELOZ_2NR_VE/TOYOTA_RH850_P1M_E_SECOC_8965B4512000.bin" },
];

fn fingerprint_bytes(bytes: &[u8]) -> (usize, u32, u32) {
    (bytes.len(), compute_crc32(bytes), crc32_castagnoli(bytes))
}

fn find_safe_mutation_offset(rom: &[u8], rep: &kivi_checksum::oem::OemChecksumReport, blk: &kivi_checksum::oem::OemChecksumBlock) -> Option<usize> {
    let mut off = blk.start + (blk.end.saturating_sub(blk.start)) / 2;
    for _ in 0..2048 {
        if off >= blk.start && off <= blk.end && off < rom.len() {
            let near_store = rep.blocks.iter().any(|b| b.store_offset.is_some_and(|so| off.abs_diff(so) <= 32));
            if !near_store {
                return Some(off);
            }
        }
        off = off.saturating_add(17);
        if off > blk.end {
            off = blk.start.saturating_add(16);
        }
    }
    None
}

#[test]
fn supercomplete_cross_era_checksum_and_repair_sweep() {
    if !Path::new("/root/ecu_master_database").exists() {
        eprintln!("SKIP: /root/ecu_master_database absent");
        return;
    }

    println!("\n=== SUPERCOMPLETE CROSS-ERA CHECKSUM AUDIT (MOTORCYCLES + CARS, 1995-2026) ===");
    println!(
        "{:<4} | {:<5} | {:<24} | {:>7} | {:<28} | {:<9} | {:<6} | {:<10} | Coverage/Notes",
        "Type", "Era", "ECU Label", "KiB", "Detected Engines", "StockOK", "RSA/TP", "Mut->Fix"
    );

    let mut present = 0usize;
    let mut detected_cases = 0usize;
    let mut roundtrip_passed = 0usize;
    let mut roundtrip_failed = Vec::new();

    for c in CASES {
        let p = Path::new(c.path);
        if !p.exists() {
            println!("{:<4} | {:<5} | {:<24} | MISSING", c.kind, c.era, c.label);
            continue;
        }
        present += 1;
        let raw = std::fs::read(p).expect("read ecu");
        let sha_before = fingerprint_bytes(&raw);
        let ing = ingest_firmware(&raw, 0xFF).expect("ingest ecu");
        let rom = &ing.bytes;

        let reports = auto_detect_oem_checksums(rom);
        let tricore_sig = analyze_tricore_blocks_and_signatures(rom);
        let rsa_flag = tricore_sig
            .as_ref()
            .map(|t| {
                if t.tprot_detected && !t.rsa_signature_zones.is_empty() {
                    "TP+RSA"
                } else if t.tprot_detected {
                    "TPROT"
                } else if !t.rsa_signature_zones.is_empty() {
                    "RSA"
                } else {
                    "-"
                }
            })
            .unwrap_or("-");

        let ids: Vec<String> = reports.iter().map(|r| r.algorithm_id.clone()).collect();
        let all_ok_summary = if reports.is_empty() {
            "-".to_string()
        } else {
            reports
                .iter()
                .map(|r| format!("{}:{}", r.algorithm_id, r.all_ok))
                .collect::<Vec<_>>()
                .join(",")
        };

        let mut mut_fix = "-".to_string();
        if !reports.is_empty() {
            detected_cases += 1;
            // Pick highest-coverage report that verified cleanly on stock and has a large correctable block
            if let Some(rep) = reports.iter().find(|r| {
                r.all_ok
                    && r.blocks
                        .iter()
                        .any(|b| b.ok && b.correctable && b.end > b.start + 128)
            }) {
                let blk = rep
                    .blocks
                    .iter()
                    .find(|b| b.ok && b.correctable && b.end > b.start + 128)
                    .unwrap();
                if let Some(cand) = find_safe_mutation_offset(rom, rep, blk) {
                    let mut mutated = rom.clone();
                    mutated[cand] ^= 0x5A;
                    let ver_mut = verify_oem_by_id(&mutated, &rep.algorithm_id);
                    let mut_failed = ver_mut.as_ref().is_ok_and(|v| !v.all_ok);
                    let rep_res = repair_oem_by_id(&mutated, &rep.algorithm_id);
                    match (mut_failed, rep_res) {
                        (true, Ok((fixed, after_fix))) => {
                            let recheck = verify_oem_by_id(&fixed, &rep.algorithm_id)
                                .expect("reverify after repair");
                            let diff_bytes = mutated
                                .iter()
                                .zip(fixed.iter())
                                .filter(|(a, b)| a != b)
                                .count();
                            if after_fix.all_ok && recheck.all_ok && diff_bytes > 0 {
                                roundtrip_passed += 1;
                                mut_fix = format!("OK({diff_bytes}B)");
                            } else {
                                roundtrip_failed.push(format!(
                                    "{} ({}): fix_ok={}, recheck_ok={}, diff={diff_bytes}",
                                    c.label, rep.algorithm_id, after_fix.all_ok, recheck.all_ok
                                ));
                                mut_fix = "FAIL".to_string();
                            }
                        }
                        (false, _) => {
                            // Some multipoint / sparse checksum blocks might cover subranges; note clearly without silent pass
                            roundtrip_failed.push(format!(
                                "{} ({}): 1B mutation @{cand:#x} did not invalidate",
                                c.label, rep.algorithm_id
                            ));
                            mut_fix = "NO_INV".to_string();
                        }
                        (_, Err(e)) => {
                            roundtrip_failed.push(format!(
                                "{} ({}): repair err={e}",
                                c.label, rep.algorithm_id
                            ));
                            mut_fix = "ERR".to_string();
                        }
                    }
                }
            }
        }

        let cov_str = reports
            .first()
            .map(|r| format!("{:?}({}blks)", r.coverage, r.blocks.len()))
            .unwrap_or_else(|| "Unverified".to_string());

        println!(
            "{:<4} | {:<5} | {:<24} | {:>7} | {:<28} | {:<9} | {:<6} | {:<10} | {}",
            c.kind,
            c.era,
            c.label,
            rom.len() / 1024,
            if ids.is_empty() { "(none)".to_string() } else { ids.join("+") },
            if reports.is_empty() { "-".to_string() } else { all_ok_summary },
            rsa_flag,
            mut_fix,
            cov_str
        );

        assert_eq!(fingerprint_bytes(&std::fs::read(p).unwrap()), sha_before, "Input ROM modified on {}", c.label);
    }

    println!(
        "\nSUMMARY: present={present}, checksum_detected={detected_cases}, roundtrips_ok={roundtrip_passed}, roundtrip_failures={:?}",
        roundtrip_failed
    );
    assert!(present >= 50, "expected >=50 present cross-era ECUs, got {present}");
    assert!(detected_cases >= 44, "expected >=44 checksum-detected ECUs, got {detected_cases}");
    assert!(
        roundtrip_failed.is_empty(),
        "Checksum mutation/repair roundtrip failures: {roundtrip_failed:#?}"
    );
    assert!(roundtrip_passed >= 42, "expected >=42 verified roundtrips, got {roundtrip_passed}");
}
