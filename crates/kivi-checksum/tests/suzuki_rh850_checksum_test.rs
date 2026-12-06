use kivi_checksum::denso_descriptor::{
    correct_descriptor_checksums_at, discover_denso_descriptor_table, parse_descriptor_table,
};
use kivi_checksum::oem::gm_pcm::{repair_gm_pcm, verify_gm_pcm};
use kivi_checksum::oem::registry::{auto_detect_oem_checksums, repair_oem_by_id, verify_oem_by_id};
use kivi_checksum::oem::suzuki_rh850::{repair_suzuki_rh850, verify_suzuki_rh850};
use kivi_checksum::oem::ChecksumCoverage;
use kivi_checksum::primitives::crc16_ccitt;

fn make_synthetic_rh850_rom() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 0x20_0000];
    // Deterministic low-entropy calibration-like payload in 0x10000..0x1FFAE4
    for (i, b) in rom[0x10000..0x1FFAE4].iter_mut().enumerate() {
        *b = (((i >> 3) + (i >> 11)) & 0x3F) as u8;
    }
    rom[0x1FFAE4..0x1FFAEF].copy_from_slice(b"ECM-010L0-0");
    rom[0x1FFAEF..0x1FFAF4].fill(0xFF);
    rom[0x1FFAF4..0x1FFAF8].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    rom[0x1FFAF8..0x1FFAFC].copy_from_slice(&0x001F_FAFBu32.to_le_bytes());
    rom[0x1FFAFC..0x1FFAFE].copy_from_slice(&[0x00, 0x00]);
    rom[0x1FFBFC..0x1FFC00].copy_from_slice(&[0x5A, 0xA5, 0xA5, 0x5A]);
    rom[0x1FFE00..0x1FFE04].copy_from_slice(&[0x5A, 0xA5, 0xA5, 0x5A]);
    let crc = crc16_ccitt(&rom[0x10000..=0x1FFAFB]);
    rom[0x1FFAFE..0x1FFB00].copy_from_slice(&crc.to_be_bytes());
    rom
}

#[test]
fn synthetic_suzuki_rh850_roundtrip_and_encrypted_guard() {
    let rom = make_synthetic_rh850_rom();
    let rep = verify_suzuki_rh850(&rom).expect("detect synthetic rh850");
    assert!(rep.all_ok);
    assert_eq!(rep.coverage, ChecksumCoverage::Partial);
    assert!(rep.flasher_may_be_required);

    let mut mutated = rom.clone();
    mutated[0x150000] ^= 0x55;
    let stale = verify_suzuki_rh850(&mutated).unwrap();
    assert!(!stale.all_ok);
    assert_eq!(stale.blocks[0].status, "stale");

    let (repaired, after) = repair_suzuki_rh850(&mutated).expect("repair rh850");
    assert!(after.all_ok);
    assert!(verify_oem_by_id(&repaired, "suzuki_denso_rh850").unwrap().all_ok);

    // High-entropy encrypted code block must disable repair.
    let mut enc = rom;
    let mut rng = 0x1234_5678_9ABC_DEF0u64;
    for b in &mut enc[0x10000..0x60000] {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *b = (rng >> 56) as u8;
    }
    let enc_rep = verify_suzuki_rh850(&enc).expect("trailer still recognized");
    assert!(!enc_rep.all_ok);
    assert!(!enc_rep.blocks[0].correctable);
    assert_eq!(enc_rep.blocks[0].status, "encrypted_segment");
    assert!(repair_suzuki_rh850(&enc).is_err());
}

#[test]
fn real_suzuki_rh850_corpus_and_non_suzuki_negative_guard() {
    if let kivi_core::corpus_test_support::CorpusResolution::Available(root) =
        kivi_core::corpus_test_support::resolve_ecu_master_db_or_local()
    {
        let clean_files = [
            "32990-10L1x_-_5JCZSJ10.bin",
            "32990-48L00.bin",
            "32990-48L10-US.bin",
            "32990-48L20-EU.bin",
            "32990-48L30.bin",
            "5JCZSJB0.bin",
            "5JCZSNC0.bin",
        ];
        for name in clean_files {
            let p = kivi_core::corpus_test_support::require_corpus_file(
                &root,
                &format!("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/{name}"),
            );
            let rom = std::fs::read(&p).unwrap();
            let det = auto_detect_oem_checksums(&rom);
            let rh = det
                .iter()
                .find(|r| r.algorithm_id == "suzuki_denso_rh850")
                .unwrap_or_else(|| panic!("expected suzuki_denso_rh850 on {name}"));
            assert!(rh.all_ok, "expected Factory OK on {name}");
            assert_eq!(rh.coverage, ChecksumCoverage::Partial);
            assert!(rh.flasher_may_be_required);
        }

        let enc_path = kivi_core::corpus_test_support::require_corpus_file(
            &root,
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCXSJ10.bin",
        );
        let rom = std::fs::read(&enc_path).unwrap();
        let rep = verify_suzuki_rh850(&rom).expect("trailer detected on 5JCXSJ10");
        assert_eq!(rep.blocks[0].status, "encrypted_segment");
        assert!(repair_suzuki_rh850(&rom).is_err());
    }

    // Stray 3-byte MKH in non-Keihin 512 KiB ROMs must NOT false-trigger.
    let mut ms42_mock = vec![0x33u8; 0x80000];
    let n = ms42_mock.len();
    ms42_mock[n - 16..n].fill(0xFF);
    ms42_mock[0x4CFE4..0x4CFEE].copy_from_slice(b"MKHQUH8\x10\0P");
    assert!(auto_detect_oem_checksums(&ms42_mock).is_empty());
}

#[test]
fn gm_e54_non_overlapping_and_modified_3_entry_denso_discovery() {
    // GM E54 synthetic ROM: verify repair keeps BOTH Engine Diagnostics and Fuel valid in 1 pass.
    let mut e54 = vec![0x11u8; 0x80000];
    e54[0x1FFFE..0x20000].copy_from_slice(&[0x4A, 0xFC]);
    e54[0x7FFFE..0x80000].copy_from_slice(&[0x4A, 0xFC]);
    e54[0x3FFC..0x4000].copy_from_slice(&[0, 0, 0, 0]);
    let (repaired_e54, rep_e54) = repair_gm_pcm(&e54).expect("repair E54");
    assert_eq!(rep_e54.algorithm_id, "gm_e54");
    assert!(rep_e54.all_ok, "all E54 segments must stay valid after single repair");
    assert!(verify_gm_pcm(&repaired_e54).unwrap().all_ok);

    // 3-entry Subaru Denso table: mutate entry 1 payload -> discovery must still find & repair it.
    let mut sub = vec![0x22u8; 0x10_0000];
    let table_off = 0x0FF800usize;
    let ranges = [(0x00000u32, 0x0FFFFu32), (0x10000u32, 0x3FFFFu32), (0x40000u32, 0x7FFFFu32)];
    for (idx, (s, e)) in ranges.iter().enumerate() {
        let p = table_off + idx * 12;
        sub[p..p + 4].copy_from_slice(&s.to_be_bytes());
        sub[p + 4..p + 8].copy_from_slice(&e.to_be_bytes());
    }
    let entries = parse_descriptor_table(&sub, table_off, 3).unwrap();
    let mut fixed = correct_descriptor_checksums_at(&sub, &entries, table_off).unwrap();
    fixed[0x12000] ^= 0x77; // invalidate entry 1, leaving 2 valid entries
    let found = discover_denso_descriptor_table(&fixed).expect("must discover modified 3-entry table");
    assert_eq!(found.0, table_off);
    let (repaired_sub, sub_rep) = repair_oem_by_id(&fixed, "subaru_denso_sh7xxx").unwrap();
    assert!(sub_rep.all_ok);
    assert!(verify_oem_by_id(&repaired_sub, "subaru_denso_sh7xxx").unwrap().all_ok);
}
