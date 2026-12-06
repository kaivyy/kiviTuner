//! Checksum detection, verification, and mutation -> repair roundtrip audit
//! across 20 unexplored automotive & motorcycle ECUs from `$ECU_MASTER_DB`.

use kivi_checksum::oem::registry::{auto_detect_oem_checksums, repair_oem_by_id, verify_oem_by_id};
use kivi_checksum::primitives::{compute_crc32, crc32_castagnoli};
use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_or_local, CorpusResolution, CorpusRunSummary,
    CorpusTestState,
};
use kivi_core::hex_ingest::ingest_firmware;

const CASES: &[(&str, &str)] = &[
    ("BMW_E60_545i_ME9_128K", "02_CARS/BMW/BMW_ME9_VALVETRONIC/WinOLS_BMW_E60-E61_Original_-_7180A560B.bin"),
    ("BMW_E30_081_8K", "02_CARS/BMW/BOSCH_MOTRONIC_M1_M3/BMW_E30_081.bin"),
    ("BMW_MS45_30600OS2.S19", "02_CARS/BMW/SIEMENS_MS45/30600OS2.S19"),
    ("VW_Golf4_18T_M383", "02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_MK4_A3_MOTRONIC_1_8T_AGU/06A906018CG.bin"),
    ("Renault_Clio_16S_16K", "02_CARS/EUROPEAN_OTHER/RENAULT_CLIO_R21_BINS/Clio16S_7494.BIN"),
    ("Mercedes_300E_KE256_8K", "02_CARS/MERCEDES_BENZ/BINS/1988MercBenz_256.bin"),
    ("Mercedes_190E_KE446_32K", "02_CARS/MERCEDES_BENZ/BINS/MercBenz_0280800446_soft972.bin"),
    ("Corvette_C5_2004_1M", "02_CARS/GM_CHEVROLET/GM_LS_V8_P01_P59_CORVETTE_CAMARO_SILVERADO/2004_Corvette_M6_Stock.bin"),
    ("Chevy_Captiva_DCM37_2M", "02_CARS/GM_CHEVROLET/CHEVROLET_CAPTIVA_2_2_AWD/CHEVROLET_CAPTIVA_2013_2.2L_VCDI_AWD_DELPHI_DCM37.ori"),
    ("Nissan_S13_SR20DET_32K", "02_CARS/NISSAN_INFINITI/SILVIA_SR20DET_300ZX_VG30DETT/S13_SR20DET_50F00_MT_red_top.bin"),
    ("Porsche_964_C2_32K", "02_CARS/PORSCHE/911_964_928_951_BINS/1992_964C2_181240302612004.bin"),
    ("Alfa_166_V6Turbo_256K", "02_CARS/ALFA_ROMEO/BOSCH_EDC15C_EDC16C39_ORIGINAL_DUMPS/166_V6Turbo_706_349.ori"),
    ("Fiat_Coupe_16VT_32K", "02_CARS/EUROPEAN_OTHER/FIAT_COUPE_PUNTO_BINS/FIAT_COUPE_16VT_IMMO.BIN"),
    ("Mazda_MX5_NC_MZR_1M", "02_CARS/MAZDA/MAZDA_MX5_NC_2_0L_MZR/SW-LFG1EK.BIN"),
    ("Mazda_2_13L_MZR_1M", "02_CARS/MAZDA/MAZDA_2_SKYACTIV_D_AND_MZR/Mazda_2010_2_1300_MZR_86HP.ori"),
    ("Toyota_Prius_1NZ_508K", "02_CARS/TOYOTA_DAIHATSU/PRIUS_HYBRID_1NZ_FXE/89663-47051.bin"),
    ("Toyota_Yaris_1NZ_736K", "02_CARS/TOYOTA_DAIHATSU/YARIS_VIOS_1NZ_2NR/89663-52D30.bin"),
    ("Mitsubishi_EvoX_1M.hex", "02_CARS/MITSUBISHI/LANCER_EVOLUTION_TEPHRAMOD/52370024.hex"),
    ("Subaru_5EAT_TCU_1M", "02_CARS/SUBARU/SUBARU_5EAT_TRANSMISSION/5AT_3.272_LEGAS_EJDM2008.bin"),
    ("Harley_Delphi_164K.ori", "01_MOTORCYCLES/HARLEY_DAVIDSON_INDIAN/DELPHI_DYNO_TUNES/1HD1FBM33GB634368_41000057_41000184F_617_00060C0F01_2233.ori"),
];

fn fingerprint(bytes: &[u8]) -> (usize, u32, u32) {
    (bytes.len(), compute_crc32(bytes), crc32_castagnoli(bytes))
}

fn safe_interior_offset(
    rom: &[u8],
    rep: &kivi_checksum::oem::OemChecksumReport,
    blk: &kivi_checksum::oem::OemChecksumBlock,
) -> Option<usize> {
    let mut off = blk.start + blk.end.saturating_sub(blk.start) / 2;
    for _ in 0..2048 {
        if off >= blk.start
            && off <= blk.end
            && off < rom.len()
            && !rep
                .blocks
                .iter()
                .any(|b| b.store_offset.is_some_and(|so| off.abs_diff(so) <= 32))
        {
            return Some(off);
        }
        off = off.saturating_add(17);
        if off > blk.end {
            off = blk.start.saturating_add(16);
        }
    }
    None
}

#[test]
fn audit_other_ecus_checksums_and_roundtrips() {
    let root_buf = match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(p) => p,
        CorpusResolution::NotConfigured => {
            println!(
                "{}",
                CorpusRunSummary {
                    state: CorpusTestState::NotRunExternalCorpus,
                    expected: CASES.len(),
                    discovered: 0,
                    valid: 0,
                    executed: 0,
                    skipped: 0,
                    failed: 0,
                    missing: 0,
                    duplicate_rows_skipped: 0,
                }
                .format_line("other_ecus_checksum_audit")
            );
            return;
        }
    };
    let root = root_buf.as_path();

    println!("\n=== OTHER ECUs CHECKSUM & ROUNDTRIP AUDIT (20 ECUs) ===");
    println!(
        "{:<24} | {:>6} | {:<28} | {:<9} | {:<10} | Notes",
        "ECU Label", "KiB", "Detected", "StockOK", "Mut->Fix"
    );

    let mut present = 0usize;
    let mut detected = 0usize;
    let mut stock_ok = 0usize;
    let mut roundtrips_ok = 0usize;
    let mut failures = Vec::new();

    for &(label, rel) in CASES {
        let p = require_corpus_file(root, rel);
        present += 1;
        let raw = std::fs::read(&p).expect("read ecu");
        let fp_before = fingerprint(&raw);
        let ing = ingest_firmware(&raw, 0xFF).expect("ingest");
        let rom = &ing.bytes;

        let reports = auto_detect_oem_checksums(rom);
        if !reports.is_empty() {
            detected += 1;
        }
        if reports.iter().any(|r| r.all_ok) {
            stock_ok += 1;
        }

        let mut mut_fix = "-".to_string();
        if let Some(rep) = reports.iter().find(|r| {
            r.all_ok
                && r.blocks
                    .iter()
                    .any(|b| b.ok && b.correctable && b.end > b.start + 64)
        }) {
            let blk = rep
                .blocks
                .iter()
                .find(|b| b.ok && b.correctable && b.end > b.start + 64)
                .unwrap();
            if let Some(off) = safe_interior_offset(rom, rep, blk) {
                let mut mutated = rom.clone();
                mutated[off] ^= 0x3C;
                let mut_failed = verify_oem_by_id(&mutated, &rep.algorithm_id)
                    .is_ok_and(|v| !v.all_ok);
                match (mut_failed, repair_oem_by_id(&mutated, &rep.algorithm_id)) {
                    (true, Ok((fixed, after_fix))) => {
                        let recheck = verify_oem_by_id(&fixed, &rep.algorithm_id)
                            .expect("reverify");
                        let diff = mutated
                            .iter()
                            .zip(fixed.iter())
                            .filter(|(a, b)| a != b)
                            .count();
                        if after_fix.all_ok && recheck.all_ok && diff > 0 {
                            roundtrips_ok += 1;
                            mut_fix = format!("OK({diff}B)");
                        } else {
                            failures.push(format!("{label} ({}): fix={}/{} diff={diff}", rep.algorithm_id, after_fix.all_ok, recheck.all_ok));
                            mut_fix = "FAIL".to_string();
                        }
                    }
                    (false, _) => {
                        failures.push(format!("{label} ({}): 1B mutation @{off:#x} did not invalidate", rep.algorithm_id));
                        mut_fix = "NO_INV".to_string();
                    }
                    (_, Err(e)) => {
                        failures.push(format!("{label} ({}): repair err={e}", rep.algorithm_id));
                        mut_fix = "ERR".to_string();
                    }
                }
            }
        }

        let det_str = if reports.is_empty() {
            "(none)".to_string()
        } else {
            reports
                .iter()
                .map(|r| r.algorithm_id.as_str())
                .collect::<Vec<_>>()
                .join("+")
        };
        let ok_str = if reports.is_empty() {
            "-".to_string()
        } else {
            reports
                .iter()
                .map(|r| format!("{}:{}", r.algorithm_id, r.all_ok))
                .collect::<Vec<_>>()
                .join(",")
        };
        let notes = reports
            .first()
            .map(|r| format!("{:?}({}blks)", r.coverage, r.blocks.len()))
            .unwrap_or_else(|| "Unverified".to_string());

        println!(
            "{:<24} | {:>6} | {:<28} | {:<9} | {:<10} | {}",
            label,
            rom.len() / 1024,
            det_str,
            ok_str,
            mut_fix,
            notes
        );

        assert_eq!(fingerprint(&std::fs::read(&p).unwrap()), fp_before);
    }

    println!(
        "\nOTHER ECUs CHECKSUM SUMMARY: present={present}, detected={detected}, stock_ok={stock_ok}, roundtrips_ok={roundtrips_ok}, failures={failures:?}"
    );
    assert_eq!(present, CASES.len());
    assert!(failures.is_empty(), "Checksum failures: {failures:#?}");
    assert!(roundtrips_ok >= 1);
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: CASES.len(),
            discovered: present,
            valid: present,
            executed: present,
            skipped: 0,
            failed: failures.len(),
            missing: 0,
            duplicate_rows_skipped: 0,
        }
        .format_line("other_ecus_checksum_audit")
    );
}
