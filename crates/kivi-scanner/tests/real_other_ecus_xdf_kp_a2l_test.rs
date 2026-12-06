//! Comprehensive audit of OTHER ECUs (`.bin`, `.ori`, `.s19`, `.hex`, `.xdf`,
//! `.kp`, `.a2l`) across unexplored brands and generations in `$ECU_MASTER_DB`.
//!
//! Covers: BMW ME9/E30/MS45.S19, VW Mk4 1.8T, Renault Clio 16S, Mercedes KE-Jetronic,
//! Chevrolet Corvette LS1 & Captiva DCM3.7, Nissan S13 SR20DET & GT-R R35, Porsche 964,
//! Alfa Romeo 166 V6T, Fiat Coupe 16VT, Mazda MX-5 NC & M2 MZR, Toyota Prius & Yaris,
//! Mitsubishi Evo X & Xpander/Xforce, Subaru 5EAT TCU, Harley Delphi, Lamborghini, McLaren,
//! Land Rover, Chery, Ducati V4, KTM Duke, Kawasaki ZX-25RR, and Moto Guzzi.

use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_or_local, CorpusResolution, CorpusRunSummary,
    CorpusTestState,
};
use kivi_core::hex_ingest::ingest_firmware;
use kivi_defs::xdf::{parse_xdf_full, parse_xdf_full_bytes};
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::code_xref::analyze_code_xrefs;
use kivi_scanner::kp_parse::{parse_kp_any, KpParsedAny};
use kivi_scanner::rom_memory_map::{analyze_rom_memory_map, analyze_rom_memory_map_with_xref};
use kivi_scanner::xdf_export::{export_blind_v3_xdf_xml, BlindXdfExportChecksum};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

struct OtherEcuCase {
    label: &'static str,
    rom_rel: &'static str,
    xdf_rel: Option<&'static str>,
}

const OTHER_CASES: &[OtherEcuCase] = &[
    OtherEcuCase {
        label: "BMW_E60_545i_ME9_128K",
        rom_rel: "02_CARS/BMW/BMW_ME9_VALVETRONIC/WinOLS_BMW_E60-E61_Original_-_7180A560B.bin",
        xdf_rel: Some("02_CARS/BMW/BMW_ME9_VALVETRONIC/WinOLS (BMW E60-E61 (Original) - 7180A560B).xdf"),
    },
    OtherEcuCase {
        label: "BMW_E30_081_8K",
        rom_rel: "02_CARS/BMW/BOSCH_MOTRONIC_M1_M3/BMW_E30_081.bin",
        xdf_rel: Some("02_CARS/BMW/BOSCH_MOTRONIC_M1_M3/BMW_E30_081.xdf"),
    },
    OtherEcuCase {
        label: "BMW_MS45_30600OS2.S19",
        rom_rel: "02_CARS/BMW/SIEMENS_MS45/30600OS2.S19",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "VW_Golf4_18T_M383",
        rom_rel: "02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_MK4_A3_MOTRONIC_1_8T_AGU/06A906018CG.bin",
        xdf_rel: Some("02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_MK4_A3_MOTRONIC_1_8T_AGU/06A906018CG.xdf"),
    },
    OtherEcuCase {
        label: "Renault_Clio_16S_16K",
        rom_rel: "02_CARS/EUROPEAN_OTHER/RENAULT_CLIO_R21_BINS/Clio16S_7494.BIN",
        xdf_rel: Some("02_CARS/EUROPEAN_OTHER/RENAULT_XDFS/Clio16S_7494.xdf"),
    },
    OtherEcuCase {
        label: "Mercedes_300E_KE256_8K",
        rom_rel: "02_CARS/MERCEDES_BENZ/BINS/1988MercBenz_256.bin",
        xdf_rel: Some("02_CARS/MERCEDES_BENZ/XDFS/MB_300E_KEjetronic_ecu256.xdf"),
    },
    OtherEcuCase {
        label: "Mercedes_190E_KE446_32K",
        rom_rel: "02_CARS/MERCEDES_BENZ/BINS/MercBenz_0280800446_soft972.bin",
        xdf_rel: Some("02_CARS/MERCEDES_BENZ/XDFS/MB_190E_KEjetronic_ecu446.xdf"),
    },
    OtherEcuCase {
        label: "Corvette_C5_2004_1M",
        rom_rel: "02_CARS/GM_CHEVROLET/GM_LS_V8_P01_P59_CORVETTE_CAMARO_SILVERADO/2004_Corvette_M6_Stock.bin",
        xdf_rel: Some("02_CARS/GM_CHEVROLET/GM_LS_V8_P01_P59_CORVETTE_CAMARO_SILVERADO/No Password - Operating System 12593358 - 512Kb PCM - Corvette 2001 to 2003 model years_8158ab.xdf"),
    },
    OtherEcuCase {
        label: "Chevy_Captiva_DCM37_2M",
        rom_rel: "02_CARS/GM_CHEVROLET/CHEVROLET_CAPTIVA_2_2_AWD/CHEVROLET_CAPTIVA_2013_2.2L_VCDI_AWD_DELPHI_DCM37.ori",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Nissan_S13_SR20DET_32K",
        rom_rel: "02_CARS/NISSAN_INFINITI/SILVIA_SR20DET_300ZX_VG30DETT/S13_SR20DET_50F00_MT_red_top.bin",
        xdf_rel: Some("02_CARS/NISSAN_INFINITI/NISSAN_S13_240SX/S13RT.xdf"),
    },
    OtherEcuCase {
        label: "Porsche_964_C2_32K",
        rom_rel: "02_CARS/PORSCHE/911_964_928_951_BINS/1992_964C2_181240302612004.bin",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Alfa_166_V6Turbo_256K",
        rom_rel: "02_CARS/ALFA_ROMEO/BOSCH_EDC15C_EDC16C39_ORIGINAL_DUMPS/166_V6Turbo_706_349.ori",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Fiat_Coupe_16VT_32K",
        rom_rel: "02_CARS/EUROPEAN_OTHER/FIAT_COUPE_PUNTO_BINS/FIAT_COUPE_16VT_IMMO.BIN",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Mazda_MX5_NC_MZR_1M",
        rom_rel: "02_CARS/MAZDA/MAZDA_MX5_NC_2_0L_MZR/SW-LFG1EK.BIN",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Mazda_2_13L_MZR_1M",
        rom_rel: "02_CARS/MAZDA/MAZDA_2_SKYACTIV_D_AND_MZR/Mazda_2010_2_1300_MZR_86HP.ori",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Toyota_Prius_1NZ_508K",
        rom_rel: "02_CARS/TOYOTA_DAIHATSU/PRIUS_HYBRID_1NZ_FXE/89663-47051.bin",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Toyota_Yaris_1NZ_736K",
        rom_rel: "02_CARS/TOYOTA_DAIHATSU/YARIS_VIOS_1NZ_2NR/89663-52D30.bin",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Mitsubishi_EvoX_1M.hex",
        rom_rel: "02_CARS/MITSUBISHI/LANCER_EVOLUTION_TEPHRAMOD/52370024.hex",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Subaru_5EAT_TCU_1M",
        rom_rel: "02_CARS/SUBARU/SUBARU_5EAT_TRANSMISSION/5AT_3.272_LEGAS_EJDM2008.bin",
        xdf_rel: None,
    },
    OtherEcuCase {
        label: "Harley_Delphi_164K.ori",
        rom_rel: "01_MOTORCYCLES/HARLEY_DAVIDSON_INDIAN/DELPHI_DYNO_TUNES/1HD1FBM33GB634368_41000057_41000184F_617_00060C0F01_2233.ori",
        xdf_rel: None,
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

fn walk_ext(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    items.sort();
    for p in items {
        if p.is_dir() {
            walk_ext(&p, exts, out);
        } else if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
            let low = ext.to_ascii_lowercase();
            if exts.contains(&low.as_str()) {
                out.push(p);
            }
        }
    }
}

#[test]
fn audit_other_brand_ecus_bin_ori_s19_hex_xdf_blind_and_mini_ghidra() {
    let root_buf = match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(p) => p,
        CorpusResolution::NotConfigured => {
            println!(
                "{}",
                CorpusRunSummary {
                    state: CorpusTestState::NotRunExternalCorpus,
                    expected: OTHER_CASES.len(),
                    discovered: 0,
                    valid: 0,
                    executed: 0,
                    skipped: 0,
                    failed: 0,
                    missing: 0,
                    duplicate_rows_skipped: 0,
                }
                .format_line("other_brand_ecus_xdf_blind")
            );
            return;
        }
    };
    let root = root_buf.as_path();

    println!("\n=== OTHER ECUs CROSS-FORMAT AUDIT (.bin/.ori/.s19/.hex + .xdf) ===");
    println!(
        "{:<24} | {:>6} | {:<11} | {:>5} | {:>5} | {:>4} | {:>5} | {:<12} | MemMap/Family",
        "ECU Label", "KiB", "Arch", "Tbl", "Cls", "Xref", "Time", "XDF Recall"
    );

    let mut tested = 0usize;
    let mut xdf_checked = 0usize;

    for c in OTHER_CASES {
        let p = require_corpus_file(root, c.rom_rel);
        assert!(p.exists(), "missing expected ECU file {}", p.display());
        let raw = std::fs::read(&p).expect("read ecu");
        let sha_before = sha256_bytes(&raw);
        let ing = ingest_firmware(&raw, 0xFF).expect("ingest");
        let rom = &ing.bytes;

        let t0 = Instant::now();
        let rep = discover_blind_v3(
            rom,
            &BlindV3ScanOptions {
                include_curves: true,
                include_8bit: None,
                include_32bit: None,
                include_flat: false,
                max_tables: None,
                dtc_min_entries: 8,
                custom_rules_json: None,
            },
        );
        let elapsed = t0.elapsed();

        let mmap = analyze_rom_memory_map(rom, &[]);
        let xref = analyze_code_xrefs(rom, &[]);
        let _ = analyze_rom_memory_map_with_xref(rom, &[], Some(&xref));

        // Verify exported Blind V3 XDF XML re-parses cleanly on every case
        let xdf_out = export_blind_v3_xdf_xml(
            c.label,
            &rep.tables,
            &rep.limiters,
            &rep.dtc_tables,
            &[] as &[BlindXdfExportChecksum],
        );
        let reparsed_xdf = parse_xdf_full(&xdf_out).expect("re-parse exported blind v3 xdf");
        assert_eq!(reparsed_xdf.maps.len(), rep.tables.len(), "{}", c.label);

        let recall_str = if let Some(xr) = c.xdf_rel {
            let xp = root.join(xr);
            assert!(xp.exists(), "missing expected XDF {}", xp.display());
            let xbytes = std::fs::read(&xp).expect("read xdf");
            match parse_xdf_full_bytes(&xbytes) {
                Ok(defs) => {
                    let gt: Vec<_> = defs
                        .maps
                        .iter()
                        .filter(|m| m.rows * m.cols >= 4 && m.address < rom.len())
                        .collect();
                    let hits = gt
                        .iter()
                        .filter(|g| {
                            let gs = g.address;
                            let ge = gs + g.rows.max(1) * g.cols.max(1) * g.dtype.byte_size().max(1);
                            rep.tables.iter().any(|e| {
                                let ts = e.table.address;
                                let te = ts + e.table.rows * e.table.cols * (e.table.cell_bits as usize / 8).max(1);
                                spans_match(gs, ge, ts, te)
                            })
                        })
                        .count();
                    xdf_checked += 1;
                    if gt.is_empty() {
                        format!("{}consts/{}m", defs.constants.len(), defs.maps.len())
                    } else {
                        format!("{hits}/{} ({:.0}%)", gt.len(), (hits as f64 * 100.0) / gt.len() as f64)
                    }
                }
                Err(e) => format!("xdf-err:{e}"),
            }
        } else {
            "-".to_string()
        };

        println!(
            "{:<24} | {:>6} | {:<11} | {:>5} | {:>5} | {:>4} | {:>5.2} | {:<12} | regions={} {}",
            c.label,
            rom.len() / 1024,
            format!("{:?}", rep.priors.arch),
            rep.tables.len(),
            rep.classified_count,
            xref.target_offsets.len(),
            elapsed.as_secs_f64(),
            recall_str,
            mmap.regions.len(),
            rep.priors.fingerprint.family,
        );

        assert_eq!(sha256_bytes(&std::fs::read(&p).unwrap()), sha_before);
        tested += 1;
    }

    println!(
        "\nOTHER ECUs SUMMARY: tested={tested}, xdf_pairs_checked={xdf_checked}"
    );
    assert_eq!(tested, OTHER_CASES.len());
    assert!(xdf_checked >= 7);
}

#[test]
fn audit_all_real_kp_map_packs_and_representative_a2l_and_other_brand_xdfs() {
    let root_buf = match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(p) => p,
        CorpusResolution::NotConfigured => {
            println!(
                "{}",
                CorpusRunSummary {
                    state: CorpusTestState::NotRunExternalCorpus,
                    expected: 0,
                    discovered: 0,
                    valid: 0,
                    executed: 0,
                    skipped: 0,
                    failed: 0,
                    missing: 0,
                    duplicate_rows_skipped: 0,
                }
                .format_line("other_brand_kp_a2l_xdf")
            );
            return;
        }
    };
    let root = root_buf.as_path();

    // 1. All .kp map packs in database
    let mut kp_files = Vec::new();
    walk_ext(root, &["kp"], &mut kp_files);
    let mut seen_kp = BTreeSet::new();
    let mut kp_bin = 0usize;
    let mut kp_plain = 0usize;
    let mut kp_opaque = 0usize;
    let mut kp_other_err = Vec::new();
    let mut kp_maps_total = 0usize;

    for path in &kp_files {
        let bytes = std::fs::read(path).expect("read kp");
        if !seen_kp.insert((bytes.len(), sha256_bytes(&bytes))) {
            continue;
        }
        match parse_kp_any(&bytes) {
            Ok(KpParsedAny::Binary(f)) => {
                kp_bin += 1;
                kp_maps_total += f.maps.len();
            }
            Ok(KpParsedAny::PlaintextAr(p)) => {
                kp_plain += 1;
                kp_maps_total += p.maps.len();
            }
            Err(e) if e.contains("compressed or encrypted") => {
                kp_opaque += 1;
            }
            Err(e) => {
                let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                kp_other_err.push(format!("{name}: {e}"));
            }
        }
    }
    println!(
        "\nKP SUMMARY: unique={} bin={} plaintext_ar={} opaque_encrypted={} total_maps={} other_err={:?}",
        seen_kp.len(),
        kp_bin,
        kp_plain,
        kp_opaque,
        kp_maps_total,
        kp_other_err
    );
    assert!(seen_kp.len() >= 23);
    assert_eq!(kp_bin + kp_plain, seen_kp.len());
    assert!(kp_other_err.is_empty(), "Unexpected KP parse errors: {kp_other_err:?}");

    // 2. Multi-brand .a2l ASAP2 definitions
    let a2l_rels = [
        "02_CARS/BMW/BMW_ME9_VALVETRONIC/725D601B.a2l",
        "02_CARS/BMW/BMW_ME9_VALVETRONIC/715c4500.a2l",
        "02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R0C9J8B2B_3081-080_017_002_v7.0.2.a2l",
        "02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_GTI_MK5_MED9_1/Bosch_MED9_1_TFSI_Factory_Definitions.a2l",
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/4B0906018CM-0008.A2L",
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_A8_S4_MOTRONIC_M5_M3/022906032CE-6733.A2L",
    ];
    for rel in a2l_rels {
        let p = root.join(rel);
        assert!(p.exists(), "missing A2L {}", p.display());
        let raw = std::fs::read(&p).expect("read a2l");
        let text = String::from_utf8_lossy(&raw);
        let doc = parse_a2l(&text).unwrap_or_else(|e| panic!("A2L parse failed on {rel}: {e}"));
        let translator = doc.build_translator_for_rom(0x80_0000);
        let defs = doc.to_definitions(translator.as_ref());
        println!(
            "A2L {}: chars={} axis={} conv={} segs={} maps={} consts={}",
            p.file_name().and_then(|s| s.to_str()).unwrap_or(""),
            doc.characteristics.len(),
            doc.axis_pts.len(),
            doc.conversions.len(),
            doc.memory_segments.len(),
            defs.maps.len(),
            defs.constants.len()
        );
        assert!(!doc.characteristics.is_empty(), "expected characteristics in {rel}");
        assert!(!defs.maps.is_empty() || !defs.constants.is_empty());
    }

    // 3. Previously untested other-brand XDF definitions across bikes + exotics + modern Asia/EU
    let other_xdf_rels = [
        "02_CARS/LAMBORGHINI/HURACAN_LP610_STO_V10/GENERATIONAL_07L907309B_Lamborghini_Huracan_LP610-4_5.2L_V10_(2014-2024).xdf",
        "02_CARS/LAMBORGHINI/URUS_4_0T_V8_TWIN_TURBO/GENERATIONAL_4M0907557D_Lamborghini_Urus_4.0T_V8_(2018-2026).xdf",
        "02_CARS/MCLAREN/720S_765LT_M840T_TWIN_TURBO/GENERATIONAL_11A0123CP_McLaren_720S_4.0L_Twin_Turbo_(2017-2024).xdf",
        "02_CARS/LAND_ROVER/DEFENDER_L663_INGENIUM_MG1_MED17/GENERATIONAL_LR141852_Land_Rover_Defender_P300_2.0T_Ingenium_(2020-2026).xdf",
        "02_CARS/CHERY/OMODA5_TIGGO_ACTECO_TGDI/GENERATIONAL_F01R00D892_Chery_Omoda_5_1.5T_Acteco_(2023-2026).xdf",
        "02_CARS/NISSAN_INFINITI/GTR_R35_VR38DETT/GENERATIONAL_KB00A_Nissan_GT_R_R35_3.8L_Twin_Turbo_2009_2012_485PS.xdf",
        "02_CARS/MITSUBISHI/XPANDER_4A91_MIVEC/MITSUBISHI_1860Bxxx_XPANDER.xdf",
        "02_CARS/MITSUBISHI/XFORCE_4A91_CVT/GENERATIONAL_1860E035_Mitsubishi_Xforce_1.5_MIVEC_CVT_(2023-2026).xdf",
        "02_CARS/SUZUKI/JIMNY_5DOOR_VITARA_K15B_K15C/GENERATIONAL_33920-78R10_Suzuki_Jimny_5_Door_1.5_K15B_4WD_(2023-2026).xdf",
        "02_CARS/TOYOTA_DAIHATSU/SUPRA_2JZ_1JZ_A80_A90/GENERATIONAL_89661-14480_Toyota_Supra_JZA80_2JZ-GTE_TwinTurbo_JDM_MT_1993_1997.xdf",
        "02_CARS/PORSCHE/911_TURBO_S_3_8L_VTG/GENERATIONAL_99161860700_Porsche_911_Turbo_S_3.8L_VTG_(2013-2026).xdf",
        "01_MOTORCYCLES/DUCATI/PANIGALE_V4_V2/GENERATIONAL_61041871A_Ducati_Panigale_V4___V4S_Desmosedici_Stradale_2018_2025_214PS.xdf",
        "01_MOTORCYCLES/EUROPEAN_KTM/DUKE_790_890/GENERATIONAL_64111010000_KTM_790_Duke___890_Duke_R_Scalpel_2018_2024_105_121PS.xdf",
        "01_MOTORCYCLES/KAWASAKI/NINJA_ZX25R_4CYL/GENERATIONAL_21175-1798_Kawasaki_Ninja_ZX_25RR___SE_Gen_2_TFT_2023_2026.xdf",
        "01_MOTORCYCLES/HONDA/MATIC_STYLO_160/GENERATIONAL_38770-K3V-N01_Honda_All_New_Stylo_160_eSP+_2024_2026.xdf",
        "01_MOTORCYCLES/MOTO_GUZZI/MOTO_GUZZI_CALIBRATION_TUNES/P7_GuzziDiag_16k_V1.26.xdf",
    ];
    for rel in other_xdf_rels {
        let p = root.join(rel);
        assert!(p.exists(), "missing XDF {}", p.display());
        let raw = std::fs::read(&p).expect("read xdf");
        let defs = parse_xdf_full_bytes(&raw).unwrap_or_else(|e| panic!("XDF failed on {rel}: {e}"));
        println!(
            "XDF {}: maps={} consts={} csums={}",
            p.file_name().and_then(|s| s.to_str()).unwrap_or(""),
            defs.maps.len(),
            defs.constants.len(),
            defs.checksums.len()
        );
        assert!(defs.maps.len() + defs.constants.len() > 0, "empty parsed XDF {rel}");
    }

    // 4. All legacy v1.11 XDFs in database
    let mut xdf_files = Vec::new();
    walk_ext(root, &["xdf"], &mut xdf_files);
    let mut v111_total = 0usize;
    let mut v111_items = 0usize;
    for xp in &xdf_files {
        let Ok(raw) = std::fs::read(xp) else {
            continue;
        };
        if !raw.starts_with(b"XDF\n")
            && !raw.starts_with(b"XDF\r\n")
            && !raw[..raw.len().min(256)].windows(10).any(|w| w == b"%%HEADER%%")
        {
            continue;
        }
        v111_total += 1;
        let defs = parse_xdf_full_bytes(&raw)
            .unwrap_or_else(|e| panic!("Legacy v1.11 XDF failed on {}: {e}", xp.display()));
        let cnt = defs.maps.len() + defs.constants.len() + defs.flags.len() + defs.checksums.len();
        v111_items += cnt;
    }
    println!("\nLEGACY XDF v1.11 SUMMARY: files={v111_total} total_items={v111_items}");
    assert!(
        v111_total >= 150,
        "Expected >= 150 unique legacy v1.11 XDF files after global SHA-256 dedup, got {v111_total}"
    );
    assert!(v111_items > 10_000);
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: kp_files.len() + xdf_files.len(),
            discovered: kp_files.len() + xdf_files.len(),
            valid: seen_kp.len() + v111_total,
            executed: kp_bin + kp_plain + kp_opaque + v111_total,
            skipped: kp_files.len().saturating_sub(seen_kp.len()),
            failed: kp_other_err.len(),
            missing: 0,
            duplicate_rows_skipped: kp_files.len().saturating_sub(seen_kp.len()),
        }
        .format_line("other_brand_kp_a2l_xdf")
    );
}
