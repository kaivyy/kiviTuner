use kivi_checksum::oem::bosch_edc17::{
    analyze_tricore_blocks_and_signatures, discover_and_verify_tricore_blocks,
};
use kivi_checksum::oem::registry::{auto_detect_oem_checksums, verify_oem_by_id};
use kivi_checksum::oem::ChecksumCoverage;
use kivi_checksum::primitives::compute_crc32;

#[test]
fn detects_tricore_crc_blocks_and_flags_rsa_tprot_zone_honestly() {
    let mut rom = vec![0xFFu8; 256 * 1024];
    rom[0x100..0x10A].copy_from_slice(b"EDC17CP14 ");
    rom[0x200..0x208].copy_from_slice(b"TPROT_V8");
    let rep = discover_and_verify_tricore_blocks(&rom).expect("should detect TriCore markers");
    assert_eq!(rep.coverage, ChecksumCoverage::Partial);
    assert!(rep.flasher_may_be_required);
    assert!(rep.notes.iter().any(|n| n.contains("RSA") || n.contains("TPROT")));
}

#[test]
fn parses_deadbeef_tricore_descriptors_bounds_safely_and_flags_rsa_zones() {
    let mut rom = vec![0xFFu8; 64 * 1024];
    rom[0x80..0x88].copy_from_slice(b"MED17.5 ");
    rom[0x90..0x98].copy_from_slice(b"TPROT_V7");

    // Fill data range 0x1000..=0x10FF and compute IEEE CRC32
    for (idx, b) in rom[0x1000..=0x10FF].iter_mut().enumerate() {
        *b = (idx & 0xFF) as u8;
    }
    let crc = compute_crc32(&rom[0x1000..=0x10FF]);

    // Plant 16-byte Bosch-style descriptor at 0x2000:
    // [DEADBEEF LE, start=0x1000, end=0x10FF, store=0x1100]
    rom[0x2000..0x2004].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    rom[0x2004..0x2008].copy_from_slice(&0x0000_1000u32.to_le_bytes());
    rom[0x2008..0x200C].copy_from_slice(&0x0000_10FFu32.to_le_bytes());
    rom[0x200C..0x2010].copy_from_slice(&0x0000_1100u32.to_le_bytes());
    rom[0x1100..0x1104].copy_from_slice(&crc.to_le_bytes());

    // Plant out-of-bounds descriptor right after to confirm zero panic/OOB slice
    rom[0x2020..0x2024].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    rom[0x2024..0x2028].copy_from_slice(&0x9000_0000u32.to_le_bytes());
    rom[0x2028..0x202C].copy_from_slice(&0x9FFF_FFFFu32.to_le_bytes());
    rom[0x202C..0x2030].copy_from_slice(&0x9FFF_FF00u32.to_le_bytes());

    // Plant non-blank 256-byte RSA signature trailer near end
    rom[0xF000..0xF00C].copy_from_slice(b"RSA_SIG_2048");
    for i in 0..256 {
        rom[0xF010 + i] = ((i * 73 + 19) & 0xFF) as u8;
    }

    let analysis =
        analyze_tricore_blocks_and_signatures(&rom).expect("analysis should find blocks & TPROT");
    assert!(analysis.tprot_detected);
    assert!(!analysis.crc_blocks.is_empty());
    assert!(analysis.crc_blocks[0].ok);
    assert!(!analysis.rsa_signature_zones.is_empty());

    let reg = verify_oem_by_id(&rom, "bosch_tricore_med17_auto").expect("registry id works");
    assert_eq!(reg.coverage, ChecksumCoverage::Partial);
    assert!(reg.flasher_may_be_required);

    let auto = auto_detect_oem_checksums(&rom);
    assert!(auto.iter().any(|r| r.algorithm_id == "bosch_tricore_med17_auto"));
}

#[test]
fn repairs_medc17_fadecafe_crc32_add32_add16_with_carry_and_guards_blank_deadbeef() {
    let mut rom = vec![0x3Cu8; 0x4000];
    for (idx, b) in rom[0x0080..0x0100].iter_mut().enumerate() {
        *b = (idx.wrapping_mul(37) & 0xFF) as u8;
    }
    // Force low-word near-overflow (0xFFFE) at last dword 0x00FC to verify ADD16 bit15->16 carry invariance.
    rom[0x00FC..0x0100].copy_from_slice(&0x0001_FFFEu32.to_le_bytes());

    // Helper to build a FADECAFE/CAFEAFFE block ending with 0xDEADBEEF at +size-4.
    let write_hdr = |buf: &mut [u8], hdr: usize, id: u32, size: u32, block_end: u32, num_cs: u32| {
        buf[hdr..hdr + 4].copy_from_slice(&id.to_le_bytes());
        buf[hdr + 4..hdr + 8].copy_from_slice(&size.to_le_bytes());
        buf[hdr + 12..hdr + 16].copy_from_slice(&block_end.to_le_bytes());
        buf[hdr + 26..hdr + 36].copy_from_slice(b"1037999999");
        buf[hdr + 0x2C..hdr + 0x30].copy_from_slice(&num_cs.to_le_bytes());
        buf[hdr + 0x30..hdr + 0x34].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        let tail = hdr + size as usize - 4;
        buf[tail..tail + 4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    };
    let write_cs = |buf: &mut [u8], off: usize, s: u32, e: u32, algo: u16| {
        buf[off + 4..off + 8].copy_from_slice(&s.to_le_bytes());
        buf[off + 8..off + 12].copy_from_slice(&e.to_le_bytes());
        buf[off + 12..off + 16].copy_from_slice(&0xFADE_CAFEu32.to_le_bytes());
        buf[off + 16..off + 20].copy_from_slice(&0xCAFE_AFFEu32.to_le_bytes());
        buf[off + 28..off + 30].copy_from_slice(&algo.to_le_bytes());
    };

    // Block 1 (Startup 0x10): 0x0000..=0x0FFF -> CRC32 (0x00) + inner ADD16 (0x10)
    write_hdr(&mut rom, 0x0000, 0x10, 0x1000, 0x8000_0FFC, 2);
    write_cs(&mut rom, 0x0034, 0x8000_0000, 0x8000_0FFB, 0x0000);
    write_cs(&mut rom, 0x0054, 0x8000_0080, 0x8000_00FF, 0x0010);
    rom[0x0074..0x0078].copy_from_slice(&0x1122_3344u32.to_le_bytes());

    // Block 2 (Dataset #0 0x60 uncached alias 0xA0): 0x1000..=0x1FFF -> ADD32 (0x01)
    write_hdr(&mut rom, 0x1000, 0x60, 0x1000, 0xA000_1FFC, 1);
    write_cs(&mut rom, 0x1034, 0xA000_1000, 0xA000_1FFB, 0x0001);
    rom[0x1054..0x1058].copy_from_slice(&0x5566_7788u32.to_le_bytes());

    // Block 3 (Application #1 0x50): reserved/unprogrammed partition filled with 0xFF
    rom[0x2000..0x3000].fill(0xFF);
    write_hdr(&mut rom, 0x2000, 0x50, 0x1000, 0x8000_2FFC, 1);
    write_cs(&mut rom, 0x2034, 0x8000_2000, 0x8000_2FFB, 0x0000);
    // Keep adjust & tail checksum as 0xFFFFFFFF (unprogrammed sentinel)
    rom[0x2030..0x2034].fill(0xFF);
    rom[0x2054..0x2058].fill(0xFF);

    // Plant degenerate [DEADBEEF, 0, 0, 0] trailer at 0x3100 to ensure it never triggers bogus blocks
    rom[0x3100..0x3110].copy_from_slice(&[0xEF, 0xBE, 0xAD, 0xDE, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

    let (repaired, rep) =
        kivi_checksum::oem::registry::repair_oem_by_id(&rom, "bosch_tricore_med17_auto")
            .expect("repair MEDC17 FADECAFE");
    assert!(rep.all_ok, "expected all MEDC17 blocks valid after repair: {rep:?}");
    assert_eq!(rep.blocks.len(), 4);
    assert_eq!(rep.blocks[3].status, "unprogrammed");
    assert_eq!(&repaired[0x2200..0x2400], &rom[0x2200..0x2400]);

    // Mutate ADD16, ADD32, and CRC32 data ranges; verify catches all stale blocks & repairs cleanly.
    let mut bad = repaired.clone();
    bad[0x0090] ^= 0x11;
    bad[0x0200] ^= 0x22;
    bad[0x1200] ^= 0x33;
    let stale = verify_oem_by_id(&bad, "bosch_tricore_med17_auto").unwrap();
    assert!(!stale.all_ok);
    assert!(stale.blocks.iter().filter(|b| !b.ok).count() >= 3);

    let (fixed2, rep2) =
        kivi_checksum::oem::registry::repair_oem_by_id(&bad, "bosch_tricore_med17_auto").unwrap();
    assert!(rep2.all_ok);
    assert!(verify_oem_by_id(&fixed2, "bosch_tricore_med17_auto").unwrap().all_ok);
}

#[test]
fn real_medc17_repair_and_mg1_simos_non_false_positive_regression() {
    let root = match kivi_core::corpus_test_support::resolve_ecu_master_db_or_local() {
        kivi_core::corpus_test_support::CorpusResolution::Available(p) => p,
        kivi_core::corpus_test_support::CorpusResolution::NotConfigured => {
            println!("NOT_RUN_EXTERNAL_CORPUS: ECU_MASTER_DB not configured");
            return;
        }
    };
    let immo = kivi_core::corpus_test_support::require_corpus_file(
        &root,
        "02_CARS/BMW/EDC17_CP02_CP09_330D_530D_X5D/X5d_Stock_ImmoOff.bin",
    );
    {
        let rom = std::fs::read(&immo).unwrap();
        let v = verify_oem_by_id(&rom, "bosch_tricore_med17_auto").unwrap();
        assert!(!v.all_ok);
        let (rep_bytes, rep) =
            kivi_checksum::oem::registry::repair_oem_by_id(&rom, "bosch_tricore_med17_auto").unwrap();
        assert!(rep.all_ok);
        assert_eq!(rep.blocks.len(), 11);
        assert!(verify_oem_by_id(&rep_bytes, "bosch_tricore_med17_auto").unwrap().all_ok);
    }

    for mg1_rel in [
        "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/BMW_B58_3.0T_BOSCH_MG1CS003_10SW002828_iRom_original.bin",
        "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64144606_original.bin",
    ] {
        let mg1_path = kivi_core::corpus_test_support::require_corpus_file(&root, mg1_rel);
        {
            let rom = std::fs::read(&mg1_path).unwrap();
            let det = auto_detect_oem_checksums(&rom);
            assert!(
                !det.iter().any(|r| r.algorithm_id == "bosch_tricore_med17_auto"),
                "{} must not false-trigger bosch_tricore_med17_auto: {det:?}",
                mg1_path.display()
            );
            assert!(
                det.len() == 1
                    && det[0].algorithm_id == "bosch_mg1_auto"
                    && det[0].all_ok
                    && det[0].coverage == ChecksumCoverage::Partial
                    && det[0].flasher_may_be_required,
                "{} expected valid bosch_mg1_auto report: {det:?}",
                mg1_path.display()
            );
        }
    }

    let simos18_p = kivi_core::corpus_test_support::require_corpus_file(
        &root,
        "02_CARS/VAG_AUDI_VOLKSWAGEN/SIMOS_18_EA888_GEN3_GOLF_R_GTI_S3/VW_Golf_VII_GTI_2.0TFSI_Simos18.ori",
    );
    {
        let rom = std::fs::read(&simos18_p).unwrap();
        let det = auto_detect_oem_checksums(&rom);
        assert!(
            !det.iter().any(|r| r.algorithm_id == "bosch_tricore_med17_auto"),
            "Simos18.1 must not false-trigger bosch_tricore_med17_auto: {det:?}"
        );
        assert!(
            det.iter().any(|r| r.algorithm_id == "vag_simos_crc32" && r.all_ok),
            "Simos18.1 must verify vag_simos_crc32: {det:?}"
        );
    }
}

#[test]
fn med17_rsa_1024_public_verifier_authenticates_real_edc17_and_detects_modified_immoff() {
    use kivi_checksum::oem::bosch_med17_rsa::{
        calculate_med17_descriptor_digest, parse_med17_public_key_le, verify_med17_rsa_blocks,
        Med17RsaBlockStatus,
    };

    // 1. Standard RIPEMD-160 vector for "abc": 8eb208f7 e05d987a 9b044a8e 98c6b087 f15a0bfc
    let digest = calculate_med17_descriptor_digest(b"abc");
    assert_eq!(
        digest,
        [
            0x8e, 0xb2, 0x08, 0xf7, 0xe0, 0x5d, 0x98, 0x7a, 0x9b, 0x04,
            0x4a, 0x8e, 0x98, 0xc6, 0xb0, 0x87, 0xf1, 0x5a, 0x0b, 0xfc
        ]
    );
    assert!(parse_med17_public_key_le(0).is_some());
    assert!(parse_med17_public_key_le(139).is_some());
    assert!(parse_med17_public_key_le(140).is_none());

    // 2. Real Audi Q5 EDC17CP14 (03L906022NH): 2/2 RSA-1024 signatures VALID under Key #2
    if let kivi_core::corpus_test_support::CorpusResolution::Available(root) =
        kivi_core::corpus_test_support::resolve_ecu_master_db_or_local()
    {
        let q5_p = kivi_core::corpus_test_support::require_corpus_file(
            &root,
            "02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/03L906022NH-1037399332-Q5-2_0_edc17.bin",
        );
        {
            let q5 = std::fs::read(&q5_p).unwrap();
            let rsa = verify_med17_rsa_blocks(&q5);
            assert_eq!(rsa.total_signed_blocks, 2, "expected 2 signed blocks in Q5 EDC17: {rsa:?}");
            assert_eq!(rsa.valid_blocks, 2);
            assert_eq!(rsa.invalid_digest_blocks, 0);
            assert_eq!(rsa.key_indices, vec![2]);
            let rep = verify_oem_by_id(&q5, "bosch_tricore_med17_auto").unwrap();
            assert!(
                rep.notes.iter().any(|n| n.contains("RSA-1024 (e=3) Key #2") && n.contains("2/2 VALID")),
                "expected RSA note on Q5 report: {rep:?}"
            );
        }

        // 3. Real BMW N55 MEVD17 (98G0B): valid OEM RSA signature under Key #25
        let n55_p = kivi_core::corpus_test_support::require_corpus_file(
            &root,
            "02_CARS/BMW/BMW_E_SERIES_N55_MEVD17/98G0B_original.bin",
        );
        {
            let n55 = std::fs::read(&n55_p).unwrap();
            let rsa = verify_med17_rsa_blocks(&n55);
            assert!(rsa.valid_blocks >= 1 && rsa.invalid_digest_blocks == 0, "{rsa:?}");
            assert!(rsa.key_indices.contains(&25), "expected Key #25 on BMW N55: {rsa:?}");
        }

        // 4. Real BMW X5d EDC17CP09 ImmoOff: flags 3 modified blocks INVALID_DIGEST under Key #9 even after CRC repair!
        let immo_p = kivi_core::corpus_test_support::require_corpus_file(
            &root,
            "02_CARS/BMW/EDC17_CP02_CP09_330D_530D_X5D/X5d_Stock_ImmoOff.bin",
        );
        {
            let immo = std::fs::read(&immo_p).unwrap();
            let rsa = verify_med17_rsa_blocks(&immo);
            assert_eq!(rsa.valid_blocks, 3);
            assert_eq!(rsa.invalid_digest_blocks, 3);
            assert!(rsa.key_indices.contains(&9));
            assert!(rsa.blocks.iter().any(|b| b.header_offset == 0x20000 && b.status == Med17RsaBlockStatus::InvalidDigest));
            let (rep_bytes, _) = kivi_checksum::oem::registry::repair_oem_by_id(&immo, "bosch_tricore_med17_auto").unwrap();
            let rsa_after_crc_fix = verify_med17_rsa_blocks(&rep_bytes);
            // CRC repair does not forge RSA signatures; modified blocks still transparently report InvalidDigest.
            assert_eq!(rsa_after_crc_fix.invalid_digest_blocks, 3);
            let rep = verify_oem_by_id(&rep_bytes, "bosch_tricore_med17_auto").unwrap();
            assert!(
                rep.notes.iter().any(|n| n.contains("3 INVALID DIGEST")),
                "expected honest invalid RSA advisory after CRC-only repair: {rep:?}"
            );
        }
    }
}
