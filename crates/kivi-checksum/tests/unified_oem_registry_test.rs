use kivi_checksum::oem::asia_and_trionic::simk_zones_checksum;
use kivi_checksum::oem::registry::{
    are_reports_co_layered, auto_detect_oem_checksums, list_oem_algorithms,
    reconcile_oem_reports, repair_oem_by_id, verify_oem_by_id,
};
use kivi_checksum::oem::OemChecksumReport;
use kivi_checksum::oem::simos_vag_dsg::{
    simos_block_crc32_header, simos_ecm3_64bit, verify_and_fix_dq381_block,
};
use kivi_checksum::oem::ChecksumCoverage;
use kivi_checksum::primitives::{compute_crc32, crc32_unreflected};

#[test]
fn registry_exposes_simos_dq250_dq381_simk_trionic5_and_transtron() {
    let ids: Vec<String> = list_oem_algorithms().into_iter().map(|a| a.id).collect();
    assert_eq!(ids.len(), 56, "unexpected total registered OEM engines: {ids:?}");
    for expected in [
        "yamaha_aerox_rh850",
        "bosch_mg1_auto",
        "psa_sid803",
        "bmw_mss60",
        "vag_simos_crc32",
        "vag_dq250_jamcrc",
        "vag_dq381_crc32",
        "hyundai_simk4x",
        "hyundai_sim2k250",
        "ford_sid208_209",
        "bmw_ms45",
        "bmw_msd80",
        "bmw_mss54",
        "bmw_motronic_classic",
        "volvo_m44",
        "saab_trionic5",
        "saab_trionic7",
        "isuzu_transtron",
    ] {
        assert!(ids.iter().any(|id| id == expected), "missing {expected}");
    }
}

#[test]
fn registry_verifies_and_repairs_dq250_jamcrc_and_dq381_block() {
    let mut dq250 = vec![0x11u8; 4096];
    let (fixed, rep) = repair_oem_by_id(&dq250, "vag_dq250_jamcrc").unwrap();
    assert!(rep.all_ok);
    assert_eq!(rep.coverage, ChecksumCoverage::Partial);
    let check = verify_oem_by_id(&fixed, "vag_dq250_jamcrc").unwrap();
    assert!(check.all_ok);

    // Mutate byte to verify detection of stale JAMCRC
    dq250[12] ^= 0xFF;
    let stale = verify_oem_by_id(&dq250, "vag_dq250_jamcrc").unwrap();
    assert!(!stale.all_ok);

    // Valid DQ250 image of >= 4 KiB also surfaces in auto_detect
    let auto = auto_detect_oem_checksums(&fixed);
    assert!(auto.iter().any(|r| r.algorithm_id == "vag_dq250_jamcrc" && r.all_ok));

    // DQ381 block @0x38..0x48
    let mut dq381 = vec![0xAAu8; 0x80];
    dq381[0x38..0x3C].copy_from_slice(&0x8001_0048u32.to_be_bytes());
    dq381[0x3C..0x40].copy_from_slice(&0x8001_007Fu32.to_be_bytes());
    let (dq381_fixed, rep381) = repair_oem_by_id(&dq381, "vag_dq381_crc32").unwrap();
    assert!(rep381.all_ok);
    let expected_crc = compute_crc32(&dq381_fixed[0x48..0x80]);
    assert_eq!(&dq381_fixed[0x44..0x48], &expected_crc.to_be_bytes());
    let check381 = verify_oem_by_id(&dq381_fixed, "vag_dq381_crc32").unwrap();
    assert!(check381.all_ok);

    let mut dq381_direct = dq381.clone();
    let (_, c, valid) = verify_and_fix_dq381_block(&mut dq381_direct, 0x8001_0000).unwrap();
    assert!(!valid);
    assert_eq!(c, expected_crc);
}

#[test]
fn registry_verifies_and_repairs_simos_crc32_trionic5_transtron_and_simk4x() {
    // 1. Simos block CRC32 descriptor table @0x300
    let mut simos = vec![0u8; 0x400];
    simos[0x308] = 1;
    simos[0x30C..0x310].copy_from_slice(&0x320u32.to_le_bytes());
    simos[0x310..0x314].copy_from_slice(&0x3FFu32.to_le_bytes());
    simos[0x320] = 0x5A;
    simos[0x321] = 0xA5;
    let (simos_fixed, rep_simos) = repair_oem_by_id(&simos, "vag_simos_crc32").unwrap();
    assert!(rep_simos.all_ok);
    assert_eq!(rep_simos.coverage, ChecksumCoverage::Partial);
    assert!(verify_oem_by_id(&simos_fixed, "vag_simos_crc32").unwrap().all_ok);
    let expected_mpeg = crc32_unreflected(&simos_fixed[0x320..0x400], 0x04C1_1DB7, 0, 0);
    assert_eq!(&simos_fixed[0x304..0x308], &expected_mpeg.to_le_bytes());

    let mut direct_simos = simos.clone();
    let (_, direct_crc, ok0) = simos_block_crc32_header(&mut direct_simos, 0, false).unwrap();
    assert!(!ok0);
    assert_eq!(direct_crc, expected_mpeg);

    let mut ecm3 = vec![0u8; 0x500];
    let (_, ecm3_sum, ecm3_ok) = simos_ecm3_64bit(&mut ecm3, 0, &[(0, 0x3FF)], 0x10).unwrap();
    assert!(!ecm3_ok);
    assert_eq!(ecm3_sum, 0x10);

    // 2. Saab Trionic 5 (0x4E 0xFA 0xFB 0xCC end marker + BE32 footer sum)
    let mut t5 = vec![0x01u8; 0x400];
    t5[0x100..0x104].copy_from_slice(&[0x4E, 0xFA, 0xFB, 0xCC]);
    let (t5_fixed, rep_t5) = repair_oem_by_id(&t5, "saab_trionic5").unwrap();
    assert!(rep_t5.all_ok);
    assert!(verify_oem_by_id(&t5_fixed, "saab_trionic5").unwrap().all_ok);
    let mut t5_corrupt = t5_fixed.clone();
    t5_corrupt[0x20] ^= 0x55;
    assert!(!verify_oem_by_id(&t5_corrupt, "saab_trionic5").unwrap().all_ok);

    // 3. Isuzu Transtron (512 KiB SH7055/7058 BE32 word-sum = 0 balance @0x07FEFC)
    let mut isuzu = vec![0x11u8; 0x08_0000];
    assert!(!verify_oem_by_id(&isuzu, "isuzu_transtron").unwrap().all_ok);
    let (isuzu_fixed, rep_isuzu) = repair_oem_by_id(&isuzu, "isuzu_transtron").unwrap();
    assert!(rep_isuzu.all_ok);
    assert!(verify_oem_by_id(&isuzu_fixed, "isuzu_transtron").unwrap().all_ok);
    isuzu[0x100] ^= 0x01;
    assert!(!verify_oem_by_id(&isuzu, "isuzu_transtron").unwrap().all_ok);

    // 4. Hyundai/Kia SIMK4x (clean self-locating header + parameterized multi-zone primitive)
    let mut simk = vec![0x22u8; 0x8_0000];
    simk[0x00..0x06].copy_from_slice(b"SIMK43");
    simk[0x10000..0x10002].copy_from_slice(&0x0000u16.to_le_bytes());
    let (simk_fixed, rep_simk) = repair_oem_by_id(&simk, "hyundai_simk4x").unwrap();
    assert!(rep_simk.all_ok);
    assert!(verify_oem_by_id(&simk_fixed, "hyundai_simk4x").unwrap().all_ok);

    let mut zone_buf = vec![0x42u8; 0x1000];
    zone_buf[0x10..0x12].copy_from_slice(&0xFFFFu16.to_le_bytes());
    let (_, _, simk_z_ok) = simk_zones_checksum(&mut zone_buf, 0x20, 0x10, &[(0x100, 0x400)]).unwrap();
    assert!(!simk_z_ok);
}

fn synthetic_report(id: &str, coverage: ChecksumCoverage, all_ok: bool) -> OemChecksumReport {
    OemChecksumReport {
        algorithm_id: id.to_string(),
        algorithm_name: id.to_string(),
        family: "Test".to_string(),
        variant: "Test".to_string(),
        blocks: Vec::new(),
        all_ok,
        notes: Vec::new(),
        coverage,
        flasher_may_be_required: coverage == ChecksumCoverage::Partial,
    }
}

#[test]
fn reconcile_and_co_layer_rules_behave_cleanly() {
    let me7 = synthetic_report("vag_me7xx_crc", ChecksumCoverage::Partial, true);
    let mp = synthetic_report("bosch_multipoint", ChecksumCoverage::Partial, false);
    let med17 = synthetic_report("bosch_tricore_med17_auto", ChecksumCoverage::Partial, true);
    let ms43 = synthetic_report("bmw_ms43", ChecksumCoverage::Full, false);
    let exp_rh850 = synthetic_report("subaru_hitachi_rh850", ChecksumCoverage::Experimental, false);

    // Partial VAG ME7.x report preserves co-layered bosch_multipoint calibration coverage.
    let reconciled_me7 = reconcile_oem_reports(vec![me7.clone(), mp.clone()]);
    assert_eq!(reconciled_me7.len(), 2);
    assert!(are_reports_co_layered(&reconciled_me7));
    assert!(are_reports_co_layered(&[mp.clone(), me7.clone()]));

    // Stale experimental RH850 heuristics yield to confirmed families cleanly.
    let reconciled_rh850 = reconcile_oem_reports(vec![ms43.clone(), exp_rh850]);
    assert_eq!(reconciled_rh850.len(), 1);
    assert_eq!(reconciled_rh850[0].algorithm_id, "bmw_ms43");

    // Additive Bosch TriCore FADECAFE + multipoint co-layering is preserved and permitted.
    let co_layered = reconcile_oem_reports(vec![med17.clone(), mp.clone()]);
    assert_eq!(co_layered.len(), 2);
    assert!(are_reports_co_layered(&co_layered));
    assert!(are_reports_co_layered(&[mp.clone(), med17.clone()]));
    assert!(are_reports_co_layered(std::slice::from_ref(&me7)));
    assert!(are_reports_co_layered(&[]));

    // Unrelated competing families must never be treated as co-layered.
    assert!(!are_reports_co_layered(&[ms43.clone(), mp.clone()]));
    assert!(!are_reports_co_layered(&[med17, mp, ms43]));

    // Real multi_ecu errors propagate intact instead of turning into unknown-algorithm errors.
    let err = repair_oem_by_id(&[0u8; 64], "honda_keihin_moto")
        .expect_err("real multi_ecu error must propagate");
    assert!(
        err.contains("Keihin"),
        "expected genuine Keihin error, got: {err}"
    );
}
