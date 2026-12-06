//! Integration tests covering `.bin`, `.ori`, ASCII Intel `.hex`, raw-binary `.hex`,
//! Motorola `.s19` / `.srec`, container round-trips, checksum repair, and RSA zone preservation.

use kivi_checksum::oem::bosch_edc17::analyze_tricore_blocks_and_signatures;
use kivi_checksum::oem::registry::{auto_detect_oem_checksums, repair_oem_by_id, verify_oem_by_id};
use kivi_checksum::oem::ChecksumCoverage;
use kivi_checksum::primitives::compute_crc32;
use kivi_core::hex_export::{serialize_to_i32hex, serialize_to_s37};
use kivi_core::hex_ingest::{ingest_firmware, FirmwareFormat};
use std::path::Path;

fn pick_covered_byte_offset(report: &kivi_checksum::oem::OemChecksumReport, fallback: usize) -> usize {
    for b in &report.blocks {
        if !b.ok || !b.correctable || b.end <= b.start + 16 {
            continue;
        }
        let store_s = b.store_offset.unwrap_or(usize::MAX);
        let store_e = store_s.saturating_add((b.width_bits as usize / 8).max(4));
        for cand in [b.start + 8, (b.start + b.end) / 2, b.end - 8] {
            if cand > b.start && cand < b.end && !(store_s..store_e).contains(&cand) {
                return cand;
            }
        }
    }
    fallback
}

fn assert_repair_roundtrip(rom: &[u8], expected_id: &str, fallback_mutate_off: usize) {
    let before = verify_oem_by_id(rom, expected_id).expect("verify initial");
    assert!(before.all_ok, "expected stock {expected_id} valid: {before:?}");

    let mutate_off = pick_covered_byte_offset(&before, fallback_mutate_off);
    let mut mutated = rom.to_vec();
    mutated[mutate_off] ^= 0x1D;
    let stale = verify_oem_by_id(&mutated, expected_id).expect("verify mutated");
    assert!(!stale.all_ok, "expected {expected_id} to detect byte change at 0x{mutate_off:X}");

    let (repaired, after) = repair_oem_by_id(&mutated, expected_id).expect("repair");
    assert!(after.all_ok, "expected {expected_id} valid after repair: {after:?}");
    let recheck = verify_oem_by_id(&repaired, expected_id).expect("recheck");
    assert!(recheck.all_ok, "re-verify failed for {expected_id}");
}

#[test]
fn synthetic_multi_format_hex_srec_bin_roundtrip_and_rsa_preservation() {
    // Construct a TriCore image combining FADECAFE/CAFEAFFE blocks and a non-blank RSA trailer.
    let mut rom = vec![0x3Cu8; 0x10000];
    for (i, b) in rom[0x0080..0x0180].iter_mut().enumerate() {
        *b = ((i * 53 + 11) & 0xFF) as u8;
    }

    // Header for Block 1 @0x0000..=0x0FFF -> CRC32 (0x00)
    rom[0x0000..0x0004].copy_from_slice(&0x10u32.to_le_bytes());
    rom[0x0004..0x0008].copy_from_slice(&0x1000u32.to_le_bytes());
    rom[0x000C..0x0010].copy_from_slice(&0x8000_0FFCu32.to_le_bytes());
    rom[0x001A..0x0024].copy_from_slice(b"1037999999");
    rom[0x002C..0x0030].copy_from_slice(&1u32.to_le_bytes());
    rom[0x0030..0x0034].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    rom[0x0FFC..0x1000].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    rom[0x0038..0x003C].copy_from_slice(&0x8000_0000u32.to_le_bytes());
    rom[0x003C..0x0040].copy_from_slice(&0x8000_0FFBu32.to_le_bytes());
    rom[0x0040..0x0044].copy_from_slice(&0xFADE_CAFEu32.to_le_bytes());
    rom[0x0044..0x0048].copy_from_slice(&0xCAFE_AFFEu32.to_le_bytes());
    rom[0x0050..0x0052].copy_from_slice(&0x0000u16.to_le_bytes());

    // Plant TPROT & RSA signature zone that must never be overwritten during CRC repair
    rom[0x8000..0x8008].copy_from_slice(b"MED17.5 ");
    rom[0x8010..0x8018].copy_from_slice(b"TPROT_V8");
    rom[0xF000..0xF00C].copy_from_slice(b"RSA_SIG_2048");
    for (i, b) in rom[0xF010..0xF110].iter_mut().enumerate() {
        *b = ((i * 97 + 3) & 0xFF) as u8;
    }
    let rsa_snapshot = rom[0xF000..0xF110].to_vec();

    let (valid_bin, rep) =
        repair_oem_by_id(&rom, "bosch_tricore_med17_auto").expect("initial MED17 repair");
    assert!(rep.all_ok);
    assert_eq!(rep.coverage, ChecksumCoverage::Partial);
    assert!(rep.flasher_may_be_required);

    // 1. Raw .bin ingest
    let bin_in = ingest_firmware(&valid_bin, 0xFF).expect("bin ingest");
    assert_eq!(bin_in.format, FirmwareFormat::RawBinary);
    assert_eq!(bin_in.base_address, None);
    assert_eq!(bin_in.bytes, valid_bin);

    // 2. Intel .hex (I32HEX) @0x8000_0000 round-trip -> mutate -> repair -> re-export
    let ihex_text = serialize_to_i32hex(0x8000_0000, &valid_bin, 32).expect("serialize ihex");
    let hex_in = ingest_firmware(ihex_text.as_bytes(), 0xFF).expect("ihex ingest");
    assert_eq!(hex_in.format, FirmwareFormat::IntelHex);
    assert_eq!(hex_in.base_address, Some(0x8000_0000));
    assert_eq!(hex_in.bytes, valid_bin);

    let mut bad_from_hex = hex_in.bytes;
    bad_from_hex[0x0100] ^= 0xA5;
    assert!(!verify_oem_by_id(&bad_from_hex, "bosch_tricore_med17_auto").unwrap().all_ok);
    let (repaired_from_hex, after_hex) =
        repair_oem_by_id(&bad_from_hex, "bosch_tricore_med17_auto").expect("repair from hex");
    assert!(after_hex.all_ok);
    assert_eq!(&repaired_from_hex[0xF000..0xF110], rsa_snapshot.as_slice());

    // 3. Motorola .s19 (S3/S7) @0x8000_0000 round-trip -> re-ingest -> verify
    let s19_text = serialize_to_s37(0x8000_0000, &repaired_from_hex, 32).expect("serialize s37");
    let s19_in = ingest_firmware(s19_text.as_bytes(), 0xFF).expect("s19 ingest");
    assert_eq!(s19_in.format, FirmwareFormat::SRecord);
    assert_eq!(s19_in.base_address, Some(0x8000_0000));
    assert_eq!(s19_in.bytes, repaired_from_hex);
    let auto = auto_detect_oem_checksums(&s19_in.bytes);
    assert!(auto.iter().any(|r| r.algorithm_id == "bosch_tricore_med17_auto" && r.all_ok));

    let analysis = analyze_tricore_blocks_and_signatures(&s19_in.bytes).expect("tricore guard");
    assert!(analysis.tprot_detected);
    assert!(!analysis.rsa_signature_zones.is_empty());
}

#[test]
fn synthetic_simos_and_trionic5_roundtrip_across_ihex_and_s19() {
    let mut t5 = vec![0x24u8; 0x2_0000];
    t5[0x100..0x104].copy_from_slice(&[0x4E, 0xFA, 0xFB, 0xCC]);
    let (t5_valid, rep_t5) = repair_oem_by_id(&t5, "saab_trionic5").expect("repair T5");
    assert!(rep_t5.all_ok);

    let s19 = serialize_to_s37(0x0000_0000, &t5_valid, 32).expect("T5 to S37");
    let parsed_t5 = ingest_firmware(s19.as_bytes(), 0xFF).expect("T5 S37 ingest").bytes;
    assert_eq!(parsed_t5.len(), 0x2_0000);
    assert_repair_roundtrip(&parsed_t5, "saab_trionic5", 0x0040);

    // Simos CRC-32 descriptor buffer round-tripped through Intel HEX
    let mut simos = vec![0u8; 0x800];
    simos[0x308..0x30C].copy_from_slice(&1u32.to_le_bytes());
    simos[0x30C..0x310].copy_from_slice(&0x320u32.to_le_bytes());
    simos[0x310..0x314].copy_from_slice(&0x7FFu32.to_le_bytes());
    simos[0x340] = 0xAA;
    let (simos_valid, _) = repair_oem_by_id(&simos, "vag_simos_crc32").expect("repair Simos");
    let ihex = serialize_to_i32hex(0x0000_0000, &simos_valid, 32).expect("Simos ihex");
    let parsed_simos = ingest_firmware(ihex.as_bytes(), 0xFF).expect("Simos ingest").bytes;
    assert_repair_roundtrip(&parsed_simos, "vag_simos_crc32", 0x340);

    // Quick CRC32 sanity check so primitives import stays exercised cleanly
    assert_ne!(compute_crc32(&parsed_simos), 0);
}

#[test]
fn real_disk_varied_formats_ori_hex_s19_and_bin_roundtrip() {
    let db_root = std::env::var_os("ECU_MASTER_DB")
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(ref db) = db_root {
        let db = Path::new(db);
        // 1. Real .ori (Opel Bosch EDC16)
        let opel_ori = db.join("02_CARS/EUROPEAN_OTHER/OPEL_VAUXHALL_BOSCH_EDC16_ME7_DELCO/Bosch_EDC16_OPEL_0281012549_1037379426.ori");
        if opel_ori.exists() {
            let raw = std::fs::read(&opel_ori).unwrap();
            let ing = ingest_firmware(&raw, 0xFF).unwrap();
            assert_eq!(ing.format, FirmwareFormat::RawBinary);
            assert_repair_roundtrip(&ing.bytes, "bosch_edc16", 0x10_1000);
        }

        // 2. Real raw-binary .hex (Subaru Impreza STI Denso)
        let subaru_hex = db.join("02_CARS/SUBARU/IMPREZA_WRX_STI_EJ20_EJ25/AZ1G800V-2012-JDM-Subaru-Impreza-STI-S206.hex");
        if subaru_hex.exists() {
            let raw = std::fs::read(&subaru_hex).unwrap();
            let ing = ingest_firmware(&raw, 0xFF).unwrap();
            assert_eq!(ing.format, FirmwareFormat::RawBinary);
            assert_repair_roundtrip(&ing.bytes, "subaru_denso_sh7xxx", 0x12_0000);
        }

        // 3. Real ASCII Intel .hex (BMW EDC17 tuned tune-only calibration @0x8000_0000)
        let bmw_edc17_hex = db.join("02_CARS/BMW/EDC16_320D_330XD/X_78KBMN022A.hex");
        if bmw_edc17_hex.exists() {
            let raw = std::fs::read(&bmw_edc17_hex).unwrap();
            let mut ing = ingest_firmware(&raw, 0xFF).expect("EDC17 ihex ingest");
            assert_eq!(ing.format, FirmwareFormat::IntelHex);
            assert_eq!(ing.base_address, Some(0x8000_0000));
            if ing.bytes.len() == 0x1F_FFFF {
                ing.bytes.push(0xFF);
            }
            let detected = auto_detect_oem_checksums(&ing.bytes);
            let rep = detected
                .iter()
                .find(|r| r.algorithm_id == "bosch_tricore_med17_auto")
                .expect("expected EDC17 ASCII .hex to match bosch_tricore_med17_auto");
            assert_eq!(rep.coverage, ChecksumCoverage::Partial);
            assert!(rep.flasher_may_be_required);
            assert!(!rep.all_ok, "tuned X_78KBMN022A.hex should flag stale Dataset #0 before repair");

            let tprot_snapshot = ing.bytes[0x1756C..0x17580].to_vec();
            let (repaired_edc17, after_rep) =
                repair_oem_by_id(&ing.bytes, "bosch_tricore_med17_auto").expect("EDC17 ihex repair");
            assert!(after_rep.all_ok, "repaired EDC17 .hex blocks should verify OK: {after_rep:?}");
            assert_eq!(&repaired_edc17[0x1756C..0x17580], tprot_snapshot.as_slice());

            // Round-trip repaired EDC17 back through I32HEX @0x8000_0000 and verify again
            let re_hex = serialize_to_i32hex(0x8000_0000, &repaired_edc17, 32).expect("re-export ihex");
            let re_ing = ingest_firmware(re_hex.as_bytes(), 0xFF).expect("re-ingest ihex");
            assert_eq!(re_ing.format, FirmwareFormat::IntelHex);
            assert_eq!(re_ing.base_address, Some(0x8000_0000));
            assert!(verify_oem_by_id(&re_ing.bytes, "bosch_tricore_med17_auto").unwrap().all_ok);
        }

        // 4. Real Motorola .S19 partial calibration container (BMW MS45)
        let ms45_s19 = db.join("02_CARS/BMW/SIEMENS_MS45/30600OS2.S19");
        if ms45_s19.exists() {
            let raw = std::fs::read(&ms45_s19).unwrap();
            let ing = ingest_firmware(&raw, 0xFF).expect("MS45 S19 ingest");
            assert_eq!(ing.format, FirmwareFormat::SRecord);
            assert_eq!(ing.base_address, Some(0x0006_0000));
            assert_eq!(ing.bytes.len(), 0x00EE40);
        }

        // 5. Real BMW MS45 .bin -> Motorola S37 & Intel HEX container round-trip -> mutate -> repair
        let ms45_bin = db.join("02_CARS/BMW/SIEMENS_MS45/29bl802c_Flash_ms45.bin");
        if ms45_bin.exists() {
            let raw = std::fs::read(&ms45_bin).unwrap();
            let s37 = serialize_to_s37(0x0000_0000, &raw, 32).expect("MS45 to S37");
            let parsed_s19 = ingest_firmware(s37.as_bytes(), 0xFF).expect("MS45 S37 ingest");
            assert_eq!(parsed_s19.format, FirmwareFormat::SRecord);
            assert_eq!(parsed_s19.bytes, raw);
            assert_repair_roundtrip(&parsed_s19.bytes, "bmw_ms45", 0x4_1000);
        }
    }

    // 4b. Real Saab T7 .s19 (when KIVI_TUNING_SUITES_DIR is set)
    if let Some(ts_dir) = std::env::var_os("KIVI_TUNING_SUITES_DIR") {
        let t7_s19 = Path::new(&ts_dir).join("CommonSuiteTest/Resources/t7.s19");
        if t7_s19.exists() {
            let raw = std::fs::read(&t7_s19).unwrap();
            let ing = ingest_firmware(&raw, 0xFF).expect("T7 S19 ingest");
            assert_eq!(ing.format, FirmwareFormat::SRecord);
            assert_eq!(ing.base_address, Some(0));
            assert_eq!(ing.bytes.len(), 0x8_0000);
        }
    }
}
