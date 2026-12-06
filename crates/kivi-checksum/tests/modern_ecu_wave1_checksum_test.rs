use kivi_checksum::oem::diagnostics::{
    diagnose_oem_checksum_support, OemChecksumDiagnostic, OemChecksumOutcomeBreakdown,
    OemChecksumSupportStatus,
};
use kivi_checksum::oem::gm_pcm::verify_gm_pcm;
use kivi_checksum::oem::registry::auto_detect_oem_checksums;
use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_or_local, CorpusResolution,
};

fn corpus_file(rel: &str) -> Option<Vec<u8>> {
    match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(base) => {
            let p = require_corpus_file(&base, rel);
            Some(
                std::fs::read(&p)
                    .unwrap_or_else(|e| panic!("failed reading corpus fixture {}: {e}", p.display())),
            )
        }
        CorpusResolution::NotConfigured => None,
    }
}

#[test]
fn gm_e92_and_e39_reject_zeroed_non_gm_4mib_buffers() {
    let all_zeros = vec![0u8; 0x40_0000];
    assert!(
        verify_gm_pcm(&all_zeros).is_none(),
        "all-zero 4 MiB buffer must not falsely verify as GM E92"
    );
    let zeros_3m = vec![0u8; 0x30_0000];
    assert!(
        verify_gm_pcm(&zeros_3m).is_none(),
        "all-zero 3 MiB buffer must not falsely verify as GM E39"
    );

    // Zeroed pointer table with non-zero payload must still be rejected.
    let mut mixed_4m = vec![0xA5u8; 0x40_0000];
    mixed_4m[0x0000..0x0200].fill(0);
    mixed_4m[0xC0000..0xC0400].fill(0);
    assert!(verify_gm_pcm(&mixed_4m).is_none());

    // Real Mercedes MED17.7.2 (4 MiB) must never false-match gm_e92.
    if let Some(med1772) = corpus_file(
        "02_CARS/MERCEDES_BENZ/AMG_45_M133_MED17_7_2/MED17.7.2_10SW003580_003580_Original.bin",
    ) {
        assert!(verify_gm_pcm(&med1772).is_none());
        let reports = auto_detect_oem_checksums(&med1772);
        assert!(
            !reports.iter().any(|r| r.algorithm_id == "gm_e92"),
            "MED17.7.2 falsely matched gm_e92: {:?}",
            reports.iter().map(|r| &r.algorithm_id).collect::<Vec<_>>()
        );
        assert!(reports
            .iter()
            .any(|r| r.algorithm_id == "bosch_tricore_med17_auto" && r.all_ok));
    }
}

#[test]
fn gm_e38_e39a_e92a_verify_on_real_corpus_files() {
    if let Some(e92a) = corpus_file(
        "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/E92A-2018-Sierra-5.3-auto-ECM.bin",
    ) {
        let rep = verify_gm_pcm(&e92a).expect("real GM E92A should verify");
        assert_eq!(rep.algorithm_id, "gm_e92");
        assert!(rep.all_ok, "expected GM E92A 12/12 OK");
        assert_eq!(rep.blocks.len(), 12);
    }
    if let Some(e39a) = corpus_file(
        "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/E39a_3072KiB_12664221.bin",
    ) {
        let rep = verify_gm_pcm(&e39a).expect("real GM E39a should verify");
        assert_eq!(rep.algorithm_id, "gm_e39");
        assert!(rep.all_ok);
    }
}

#[test]
fn bmw_msv80_bimmerlabs_255952_dump_detects_as_bmw_msd80_not_vag_simos() {
    // Synthetic 255,952 B Bimmerlabs MSV80 partial with trailer
    let mut syn = vec![0x37u8; 255_952];
    syn[0x300..0x304].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    syn[0x308..0x30C].copy_from_slice(&1u32.to_le_bytes());
    syn[0x30C..0x310].copy_from_slice(&0xA004_0700u32.to_le_bytes());
    syn[0x310..0x314].copy_from_slice(&0xA007_E6FFu32.to_le_bytes());
    syn[255_744..255_754].copy_from_slice(b"BIMMERLABS");
    let (fixed, rep) = kivi_checksum::oem::continental_mpeg2::repair_msd80(&syn).unwrap();
    assert!(rep.all_ok);
    let det = auto_detect_oem_checksums(&fixed);
    assert!(det.iter().any(|r| r.algorithm_id == "bmw_msd80" && r.all_ok));
    assert!(!det.iter().any(|r| r.algorithm_id == "vag_simos_crc32"));

    // Real corpus BMW MSV80 255,952 B partial
    if let Some(msv80) = corpus_file(
        "02_CARS/BMW/BMW_MSV80_N52_N53/BMW_MSV80_CA9QKMI2_0049QK0MI20S_S8608327.bin",
    ) {
        let det = auto_detect_oem_checksums(&msv80);
        let msd = det
            .iter()
            .find(|r| r.algorithm_id == "bmw_msd80")
            .expect("MSV80 partial must be recognized by bmw_msd80");
        assert!(msd.all_ok, "expected BMW MSV80 partial CRC32-MPEG2 OK");
        assert!(
            !det.iter().any(|r| r.algorithm_id == "vag_simos_crc32"),
            "BMW MSV80 must not be mislabeled as vag_simos_crc32"
        );
    }
}

#[test]
fn simos18_multi_block_descriptors_resolve_64k_vbase_and_reject_noise() {
    if let Some(s1810) = corpus_file(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/SIMOS_18_EA888_GEN3_GOLF_R_GTI_S3/SIMOS18.10_5G0906259N_SCG0054000000_Original.bin",
    ) {
        let det = auto_detect_oem_checksums(&s1810);
        let sim = det
            .iter()
            .find(|r| r.algorithm_id == "vag_simos_crc32")
            .expect("Simos 18.10 must detect vag_simos_crc32");
        assert_eq!(sim.blocks.len(), 4, "expected 4 blocks on Simos 18.10");
        assert!(sim.all_ok, "expected all 4 Simos 18.10 blocks OK: {:?}", sim.blocks);
    }

    if let Some(s181) = corpus_file(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/SIMOS_18_EA888_GEN3_GOLF_R_GTI_S3/SIMOS18_5G0906259B_SC800H5100000_Original.bin",
    ) {
        let det = auto_detect_oem_checksums(&s181);
        let sim = det
            .iter()
            .find(|r| r.algorithm_id == "vag_simos_crc32")
            .expect("Simos 18.1 must detect vag_simos_crc32");
        assert_eq!(
            sim.blocks.len(),
            2,
            "noise @0x61340 must be filtered; expected 2 real blocks: {:?}",
            sim.blocks
        );
        assert!(sim.all_ok, "expected 2/2 OK on Simos 18.1: {:?}", sim.blocks);
    }
}

#[test]
fn unsupported_and_partial_ecus_report_honest_diagnostics_never_false_ok() {
    let cases = [
        (
            "02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_SIEMENS_PPD1_TDI/VW_Passat_2.0TDI_140HP_03G906018FG_PPD1_5.ori",
            OemChecksumSupportStatus::PartialReadMissingDescriptors,
        ),
        (
            "02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_SIEMENS_PCR2_1_TDI/9983-03L906023A-SM2G0P.bin",
            OemChecksumSupportStatus::UnsupportedFamily,
        ),
        (
            "02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_GTE_TEMIC_DQ400E_TCU/Volkswagen_Golf_2012_VII_MKI_1.4_TSI_GTE_204_hp_Temic_DQ400E_OBD_VR_0DD300045K.bin",
            OemChecksumSupportStatus::UnsupportedFamily,
        ),
        (
            "02_CARS/TOYOTA_DAIHATSU/INNOVA_REBORN_FORTUNER_VRZ_1GD_2GD/Toyota_2GD_FTV_89663-F0284_BitBox_VR_ORI.bin",
            OemChecksumSupportStatus::UnsupportedFamily,
        ),
        (
            "02_CARS/ISUZU/ISUZU_DENSO_SH7058_DIESEL/Isuzu_Denso_SH7058_898149-4410_275800-8053.bin",
            OemChecksumSupportStatus::UnsupportedFamily,
        ),
        (
            "02_CARS/GM_CHEVROLET/CHEVROLET_CAPTIVA_2_2_AWD/CHEVROLET_CAPTIVA_2013_2.2L_VCDI_AWD_DELPHI_DCM37.ori",
            OemChecksumSupportStatus::UnsupportedFamily,
        ),
    ];

    for (rel, expected_status) in cases {
        if let Some(rom) = corpus_file(rel) {
            let diag = diagnose_oem_checksum_support(&rom);
            assert_eq!(diag.status, expected_status, "unexpected status for {rel}: {:?}", diag);
            assert!(diag.detected_reports.is_empty());
        }
    }

    if let Some(mg1) = corpus_file(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/VAG_Audi_MG1CS002_TC298_10SW002412_10SW070448_Original.ori",
    ) {
        let diag = diagnose_oem_checksum_support(&mg1);
        assert_eq!(diag.status, OemChecksumSupportStatus::SupportedFailedOrStale);
        let rep = diag
            .detected_reports
            .iter()
            .find(|r| r.algorithm_id == "bosch_mg1_auto")
            .unwrap();
        assert_eq!(rep.blocks.iter().filter(|b| b.ok).count(), 10);
        assert_eq!(rep.blocks.len(), 11);
        assert!(rep.notes.iter().any(|n| n.contains("PKI certificate")));
    }
}

#[test]
fn oem_checksum_outcome_breakdown_separates_five_pipeline_gates() {
    let unsupported = diagnose_oem_checksum_support(&vec![0u8; 0x1_0000]);
    assert_eq!(
        unsupported.outcome_breakdown(),
        OemChecksumOutcomeBreakdown {
            algorithm_recognized: false,
            structural_prerequisites_valid: false,
            checksum_calculated: false,
            checksum_matched: false,
            repair_permitted: false,
        }
    );

    let partial_ppd = OemChecksumDiagnostic {
        status: OemChecksumSupportStatus::PartialReadMissingDescriptors,
        matched_family_hint: Some("vag_ppd1".to_string()),
        reason: "Partial OBD read missing full descriptor table".to_string(),
        detected_reports: Vec::new(),
    };
    assert_eq!(
        partial_ppd.outcome_breakdown(),
        OemChecksumOutcomeBreakdown {
            algorithm_recognized: true,
            structural_prerequisites_valid: false,
            checksum_calculated: false,
            checksum_matched: false,
            repair_permitted: false,
        }
    );

    // Verified MSV80 partial with repairable CRC32-MPEG2 descriptor
    let mut syn = vec![0x37u8; 255_952];
    syn[0x300..0x304].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    syn[0x308..0x30C].copy_from_slice(&1u32.to_le_bytes());
    syn[0x30C..0x310].copy_from_slice(&0xA004_0700u32.to_le_bytes());
    syn[0x310..0x314].copy_from_slice(&0xA007_E6FFu32.to_le_bytes());
    syn[255_744..255_754].copy_from_slice(b"BIMMERLABS");
    let stale_diag = diagnose_oem_checksum_support(&syn);
    assert_eq!(
        stale_diag.outcome_breakdown(),
        OemChecksumOutcomeBreakdown {
            algorithm_recognized: true,
            structural_prerequisites_valid: true,
            checksum_calculated: true,
            checksum_matched: false,
            repair_permitted: true,
        }
    );
    let (fixed, _) = kivi_checksum::oem::continental_mpeg2::repair_msd80(&syn).unwrap();
    let ok_diag = diagnose_oem_checksum_support(&fixed);
    assert_eq!(
        ok_diag.outcome_breakdown(),
        OemChecksumOutcomeBreakdown {
            algorithm_recognized: true,
            structural_prerequisites_valid: true,
            checksum_calculated: true,
            checksum_matched: true,
            repair_permitted: true,
        }
    );
}
