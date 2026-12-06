//! Broad cross-brand corpus sweep across `.bin`, `.ori`, `.mpc`, `.mod`, `.rom`, `.hex`,
//! and `.s19` firmware dumps plus non-executing static inspection of real PE32 `DEV###.dll` files.

use kivi_checksum::external_dll::{scan_external_plugins_in_dir, ExternalPluginCompat};
use kivi_checksum::oem::registry::auto_detect_oem_checksums;
use kivi_core::corpus_test_support::{
    resolve_ecu_master_db_or_local, CorpusResolution, CorpusRunSummary, CorpusTestState,
};
use kivi_core::hex_ingest::ingest_firmware;
use std::collections::BTreeMap;
use std::path::Path;

#[test]
fn sweep_diverse_formats_and_external_dev_dlls() {
    match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(db_buf) => {
            let db = db_buf.as_path();
        let targets = [
            // .ORI / .ori
            ("Ford_Ranger_SID209.ORI", "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford_2016_ranger_2_2_SID209.ORI", Some("ford_sid208_209"), Some(true)),
            ("Ford_Focus_MED17_2.ori", "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/ford_backup.ori", None, None),
            // .mpc / .MPC
            ("Ford_Everest_SID209.mpc", "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford_everest_3_2_HW-EB3A-12B684-FC.MPC", Some("ford_sid208_209"), Some(true)),
            ("VAG_EDC17CP14.MPC", "02_CARS/VAG_AUDI_VOLKSWAGEN/BOSCH_EDC17CP14_2_0TDI/edc17cp14-new.MPC", Some("bosch_tricore_med17_auto"), None),
            ("VW_T5_EDC16U.mpc", "02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/VW_T5_2.mpc", None, None),
            // .MOD / .mod
            ("Ford_Ranger_EGR.MOD", "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford-ranger-2-2-SID209-mod-egr.MOD", Some("ford_sid208_209"), Some(false)),
            ("Ford_Focus_Tune.MOD", "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford-2012-Focus-mk3-2-0-160hp-quantum-red.MOD", None, None),
            ("Mazda2_SkyActiv.MOD", "02_CARS/MAZDA/MAZDA_2_SKYACTIV_D_AND_MZR/Mazda_2_sky_D_H_Quantum_Green_full.MOD", None, None),
            ("Audi_A2_TDI.mod", "02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/Audi_a2_1_4_tdi_497.mod", Some("bosch_edc15"), None),
            // .bin / .BIN
            ("BMW_MSS54_32K.bin", "02_CARS/BMW/BMW_E46_M3_MSS54_MSS54HP/211322000701J404.bin", Some("bmw_mss54"), Some(true)),
            ("BMW_MSS54_512K.bin", "02_CARS/BMW/BMW_E46_M3_MSS54_MSS54HP/Full_211322001701JD34.bin", Some("bmw_mss54"), Some(true)),
            ("BMW_ME72_E53.bin", "02_CARS/BMW/BMW_ME72_M62TU_V8/Me7.2_m62tub44_e53.bin", Some("bosch_multipoint"), Some(true)),
            ("BMW_ME72_540i.bin", "02_CARS/BMW/BMW_ME72_M62TU_V8/5A01_1999_540i_DME72_64K_DUMP.bin", Some("bosch_multipoint"), Some(false)),
            ("Volvo_M44_S90.BIN", "02_CARS/VOLVO_SAAB/VOLVO_960_S90_V90_MOTRONIC_44/Stock_S90.bin", Some("volvo_m44"), Some(true)),
            ("Hyundai_SIM2K250.bin", "02_CARS/HYUNDAI_KIA/SIM2K_250_260_HYUNDAI_KIA_N_PERFORMANCE/Original_CNNKKM_TAA.bin", Some("hyundai_sim2k250"), Some(true)),
            // .rom / .hex / .S19
            ("Honda_PGMFI_PR4.rom", "02_CARS/HONDA_ACURA/INTEGRA_TYPE_R/pr4-q02-54.rom", None, None),
            ("BMW_MS45_Partial.S19", "02_CARS/BMW/SIEMENS_MS45/30600OS2.S19", None, None),
            ("BMW_EDC16_ihex.hex", "02_CARS/BMW/EDC16_320D_330XD/6m661411.hex", None, None),
        ];

        println!("\n=== DIVERSE REAL-ROM CHECKSUM CORPUS SWEEP ===");
        for (label, rel, expected_id, expected_ok) in targets {
            let path = db.join(rel);
            assert!(path.exists(), "missing corpus target {}", path.display());
            let raw = std::fs::read(&path).unwrap();
            let ing = ingest_firmware(&raw, 0xFF).expect("ingest firmware");
            let reports = auto_detect_oem_checksums(&ing.bytes);
            let ids: Vec<&str> = reports.iter().map(|r| r.algorithm_id.as_str()).collect();
            println!(
                "{:<24} | fmt={:?} len={} | detected={:?} | ok={:?}",
                label,
                ing.format,
                ing.bytes.len(),
                ids,
                reports.iter().map(|r| (r.algorithm_id.as_str(), r.all_ok)).collect::<Vec<_>>()
            );
            if let Some(exp) = expected_id {
                if exp == "ford_sid208_209" {
                    assert!(
                        !ids.contains(&"vag_simos_crc32"),
                        "{label}: Ford SID209 must not collide with vag_simos_crc32 ({ids:?})"
                    );
                }
                let rep = reports
                    .iter()
                    .find(|r| r.algorithm_id == exp)
                    .unwrap_or_else(|| panic!("{label}: expected {exp}, got {ids:?}"));
                if let Some(exp_ok) = expected_ok {
                    assert_eq!(rep.all_ok, exp_ok, "{label}: unexpected all_ok for {exp}: {rep:?}");
                }
            }
        }
        println!(
            "{}",
            CorpusRunSummary {
                state: CorpusTestState::Pass,
                expected: targets.len(),
                discovered: targets.len(),
                valid: targets.len(),
                executed: targets.len(),
                skipped: 0,
                failed: 0,
                missing: 0,
                duplicate_rows_skipped: 0,
            }
            .format_line("diverse_corpus_sweep")
        );
        }
        CorpusResolution::NotConfigured => {
            println!(
                "{}",
                CorpusRunSummary {
                    state: CorpusTestState::NotRunExternalCorpus,
                    expected: 18,
                    discovered: 0,
                    valid: 0,
                    executed: 0,
                    skipped: 0,
                    failed: 0,
                    missing: 0,
                    duplicate_rows_skipped: 0,
                }
                .format_line("diverse_corpus_sweep")
            );
        }
    }

    // Non-executing static classification sweep across real community PE32 DLLs if configured
    if let Some(dll_dir_os) = std::env::var_os("KIVI_CHECKSUM_DLL_DIR") {
        let dll_dir = Path::new(&dll_dir_os);
        if dll_dir.exists() {
            let plugins = scan_external_plugins_in_dir(dll_dir).expect("scan ChecksumDLL dir");
            assert!(plugins.len() >= 140, "expected >=140 DLLs, got {}", plugins.len());
            let mut by_compat: BTreeMap<String, usize> = BTreeMap::new();
            let mut with_native = 0usize;
            for pl in &plugins {
                *by_compat.entry(format!("{:?}", pl.compat)).or_insert(0) += 1;
                if pl.native_equivalent_id.is_some() {
                    with_native += 1;
                }
                // Security invariant: UPX-packed or host-auth DLLs must never classify as OpenDefDll silently if packed/locked
                if pl.upx_packed {
                    assert_eq!(pl.compat, ExternalPluginCompat::PackedUpx, "UPX DLL mismatch: {}", pl.file_name);
                }
            }
            println!(
                "\n=== STATIC PE32 EXTERNAL PLUGIN SWEEP ({} DLLs) ===\ncompat={:?}, native_equivalent_mapped={}",
                plugins.len(),
                by_compat,
                with_native
            );
        }
    }
}
