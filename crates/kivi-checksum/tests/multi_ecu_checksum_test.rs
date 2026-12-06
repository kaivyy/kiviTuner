use kivi_checksum::multi_ecu::{
    auto_detect_checksums, list_supported_checksum_engines, repair_checksum_by_id,
    verify_checksum_by_id, ChecksumRepairMode,
};
use kivi_checksum::primitives::{compute_crc32, compute_crc32_with_initial};

#[test]
fn mg1_zlib_seed_matches_reference_python_and_js_oracle() {
    assert_eq!(
        compute_crc32_with_initial(b"123456789", 0x533F_71C8),
        0x7C20_A69A
    );
}

#[test]
fn all_ten_checksum_engines_verify_corrupt_repair_and_reverify() {
    assert_eq!(list_supported_checksum_engines().len(), 10);

    // 1. honda_keihin_moto (X-ADV 750)
    {
        let mut rom = vec![0xFFu8; 0x80000];
        rom[0x100..0x108].copy_from_slice(b"MKHF204\0");
        rom[0x2000] = 0x42;
        let (repaired, m1) =
            repair_checksum_by_id(&rom, "honda_keihin_moto", ChecksumRepairMode::UpdateChecksum)
                .expect("repair keihin");
        assert!(m1.all_ok);
        let det = auto_detect_checksums(&repaired);
        assert!(det.iter().any(|d| d.algorithm_id == "honda_keihin_moto" && d.all_ok));

        let mut bad = repaired.clone();
        bad[0x2000] ^= 0x11;
        assert!(!verify_checksum_by_id(&bad, "honda_keihin_moto").unwrap().all_ok);
        let (fixed, m2) =
            repair_checksum_by_id(&bad, "honda_keihin_moto", ChecksumRepairMode::UpdateChecksum)
                .expect("re-repair");
        assert!(m2.all_ok);
        let len = fixed.len();
        assert_eq!(&fixed[..len - 8], &bad[..len - 8]);
        assert_ne!(fixed[len - 8], repaired[len - 8]);
    }

    // 2. yamaha_mt (896 KiB MT-07 2020)
    {
        let n = 0xE0000usize;
        let mut rom = vec![0x12u8; n];
        rom[n - 16..n - 8].copy_from_slice(b"B342Y001");
        rom[n - 6] = 0x64;
        rom[n - 5] = 0x02;
        let (repaired, m1) =
            repair_checksum_by_id(&rom, "yamaha_mt", ChecksumRepairMode::UpdateChecksum)
                .expect("repair yamaha");
        assert!(m1.all_ok);
        assert!(auto_detect_checksums(&repaired)
            .iter()
            .any(|d| d.algorithm_id == "yamaha_mt" && d.all_ok));

        let mut bad = repaired.clone();
        bad[0x5000] ^= 0x55;
        assert!(!verify_checksum_by_id(&bad, "yamaha_mt").unwrap().all_ok);
        let (_, m2) = repair_checksum_by_id(&bad, "yamaha_mt", ChecksumRepairMode::UpdateChecksum)
            .expect("fix yamaha");
        assert!(m2.all_ok);
    }

    // 3. bosch_mse6
    {
        let mut rom = vec![0x33u8; 0x150000];
        let rec_off = 0x140020usize;
        rom[rec_off..rec_off + 4].copy_from_slice(&0x140100u32.to_be_bytes());
        rom[rec_off + 4..rec_off + 8].copy_from_slice(&0x142100u32.to_be_bytes());
        rom[rec_off + 8..rec_off + 12].copy_from_slice(&0u32.to_be_bytes());
        rom[rec_off + 12..rec_off + 16].copy_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
        let (repaired, m1) =
            repair_checksum_by_id(&rom, "bosch_mse6", ChecksumRepairMode::UpdateChecksum)
                .expect("repair mse6");
        assert!(m1.all_ok);

        let mut bad = repaired.clone();
        bad[0x140500] ^= 0x07;
        assert!(!verify_checksum_by_id(&bad, "bosch_mse6").unwrap().all_ok);
        let (_, m2) =
            repair_checksum_by_id(&bad, "bosch_mse6", ChecksumRepairMode::UpdateChecksum)
                .expect("fix mse6");
        assert!(m2.all_ok);
    }

    // 4. bosch_mse8
    {
        let mut rom = vec![0x77u8; 0x80000];
        let block = 0x40000usize;
        rom[block + 0x3FFE0..block + 0x3FFE8]
            .copy_from_slice(&[0x12, 0x34, 0x56, 0x78, 0x12, 0x34, 0x10, 0x08]);
        let crc = compute_crc32(&rom[block..block + 0x3FFF8]) ^ 0xA18A_FC77;
        rom[block + 0x3FFF8..block + 0x3FFFC].copy_from_slice(&crc.to_be_bytes());
        assert!(verify_checksum_by_id(&rom, "bosch_mse8").unwrap().all_ok);

        rom[block + 0x100] ^= 0x22;
        assert!(!verify_checksum_by_id(&rom, "bosch_mse8").unwrap().all_ok);
        let (_, m) =
            repair_checksum_by_id(&rom, "bosch_mse8", ChecksumRepairMode::UpdateChecksum)
                .expect("fix mse8");
        assert!(m.all_ok);
    }

    // 5. bosch_mg1 (both UpdateChecksum & GF(2) CompensateKeepCrc!)
    {
        let mut rom = vec![0u8; 0x80000];
        let block = 0x40000usize;
        rom[block..block + 4].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
        rom[block + 0x1000] = 0x11;
        // Place FA FA x 8 marker and 0x12345678 trailer after 0x20000 so FA.. slot is inside [start..crc_off].
        rom[block + 0x20000..block + 0x20008].copy_from_slice(&[0xFA; 8]);
        let fill_start = block + 0x20EA4;
        for chunk in rom[fill_start..fill_start + 0x15C].as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
        }
        let crc_off = fill_start + 0x15C;
        let (valid_mg1, m1) =
            repair_checksum_by_id(&rom, "bosch_mg1", ChecksumRepairMode::UpdateChecksum)
                .expect("init mg1");
        assert!(m1.all_ok);
        let original_crc_bytes = valid_mg1[crc_off..crc_off + 4].to_vec();

        // Tune calibration byte, then repair using Keep-CRC GF(2) mode!
        let mut tuned = valid_mg1.clone();
        tuned[block + 0x1000] ^= 0x99;
        assert!(!verify_checksum_by_id(&tuned, "bosch_mg1").unwrap().all_ok);

        let (kept_fixed, m_keep) =
            repair_checksum_by_id(&tuned, "bosch_mg1", ChecksumRepairMode::CompensateKeepCrc)
                .expect("keep crc gf2");
        assert!(m_keep.all_ok);
        // Stored CRC bytes MUST remain completely untouched in CompensateKeepCrc mode!
        assert_eq!(&kept_fixed[crc_off..crc_off + 4], &original_crc_bytes[..]);
        assert_ne!(&kept_fixed[block + 0x1FFFC..block + 0x20000], &[0, 0, 0, 0]);
    }

    // 6. dellorto_ecm
    {
        let mut rom = vec![0x44u8; 0xC0000];
        rom[0x100..0x127].copy_from_slice(b"DellOrto 32bit Engine Management System");
        rom[0x80000..0x80002].copy_from_slice(b"JL");
        let (fixed, m) =
            repair_checksum_by_id(&rom, "dellorto_ecm", ChecksumRepairMode::UpdateChecksum)
                .expect("dellorto");
        assert!(m.all_ok);
        assert!(auto_detect_checksums(&fixed)
            .iter()
            .any(|d| d.algorithm_id == "dellorto_ecm" && d.all_ok));
    }

    // 7. italjet_suzuki
    {
        let mut rom = vec![0x21u8; 0x80000];
        rom[0x20100..0x20104].copy_from_slice(&[0xAA, 0x55, 0xCC, 0x33]);
        rom[0x20104..0x20110].copy_from_slice(b"33950-03K00 ");
        // Initialize [loc..loc+4] as valid cs/~cs pair so layout recognises cleanly.
        rom[0x20110..0x20114].copy_from_slice(&[0x00, 0x00, 0xFF, 0xFF]);
        let (fixed, m) =
            repair_checksum_by_id(&rom, "italjet_suzuki", ChecksumRepairMode::UpdateChecksum)
                .expect("italjet");
        assert!(m.all_ok);
        assert!(auto_detect_checksums(&fixed)
            .iter()
            .any(|d| d.algorithm_id == "italjet_suzuki" && d.all_ok));
    }

    // 8. qh250
    {
        let mut rom = vec![0x11u8; 0x140000];
        rom[0] = 0xAA;
        rom[1] = 0xAA;
        rom[0x7FFC..0x8000].copy_from_slice(&[0x55, 0x54, 0xAA, 0x45]);
        let (fixed, m) = repair_checksum_by_id(&rom, "qh250", ChecksumRepairMode::UpdateChecksum)
            .expect("qh250");
        assert!(m.all_ok);
        assert!(auto_detect_checksums(&fixed)
            .iter()
            .any(|d| d.algorithm_id == "qh250" && d.all_ok));
    }

    // 9. continental_m3c (MC9S12X 256 KiB PPAGE descriptors)
    {
        let mut rom = vec![0x2Au8; 0x40000];
        // Descriptor 1 at 0x0104: prefix FF FF FF FF at 0x0100, covers 0xF0:0x9000..0xF0:0x9FFF -> offset 0x1000..0x1FFF
        rom[0x0100..0x0104].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        rom[0x0106..0x0108].copy_from_slice(&1u16.to_be_bytes());
        rom[0x0108..0x010C].copy_from_slice(&0x00F0_9000u32.to_be_bytes());
        rom[0x010C..0x0110].copy_from_slice(&0x00F0_9FFFu32.to_be_bytes());
        // Descriptor 2 at 0x6804: prefix FF FF FF FF at 0x6800, covers 0xF1:0xA810..0xF1:0xAFFF -> offset 0x6810..0x6FFF
        rom[0x6800..0x6804].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        rom[0x6806..0x6808].copy_from_slice(&1u16.to_be_bytes());
        rom[0x6808..0x680C].copy_from_slice(&0x00F1_A810u32.to_be_bytes());
        rom[0x680C..0x6810].copy_from_slice(&0x00F1_AFFFu32.to_be_bytes());

        let (fixed, m) =
            repair_checksum_by_id(&rom, "continental_m3c", ChecksumRepairMode::UpdateChecksum)
                .expect("continental_m3c");
        assert!(m.all_ok);
        assert!(auto_detect_checksums(&fixed)
            .iter()
            .any(|d| d.algorithm_id == "continental_m3c" && d.all_ok));

        let mut bad = fixed;
        bad[0x6900] ^= 0x3C;
        assert!(!verify_checksum_by_id(&bad, "continental_m3c").unwrap().all_ok);
        let (repaired, m2) =
            repair_checksum_by_id(&bad, "continental_m3c", ChecksumRepairMode::UpdateChecksum)
                .expect("re-repair continental_m3c");
        assert!(m2.all_ok);
        assert!(verify_checksum_by_id(&repaired, "continental_m3c").unwrap().all_ok);
    }
}

#[test]
fn real_honda_xadv_38770_mkh_d42_auto_detects_and_verifies_valid_checksum() {
    let Some(ecu_db) = std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let path = std::path::Path::new(&ecu_db)
        .join("01_MOTORCYCLES/HONDA/BIG_BIKE_CBR650_CB1000_XADV/38770-MKH-D22.bin");
    if !path.exists() {
        return;
    }
    let rom = std::fs::read(&path).expect("read X-ADV ROM");
    let matches = auto_detect_checksums(&rom);
    let m = matches
        .iter()
        .find(|d| d.algorithm_id == "honda_keihin_moto")
        .expect("expected honda_keihin_moto on 38770-MKH-D42.bin");
    assert!(m.all_ok, "expected valid stock X-ADV checksum: {m:?}");
}

#[test]
fn expanded_honda_keihin_and_yamaha_aerox_roundtrips_and_negative_collision_checks() {
    // 10. yamaha_aerox_rh850 (`PBL_RH_TMC`, calibration BE32 word balance = 0x695A00A0 @0x0BFBFC)
    let mut aerox = vec![0xFFu8; 0x10_0000];
    aerox[0x24..0x2C].copy_from_slice(&[0xA5, 0x5A, 0x5A, 0xA5, 0xA5, 0x5A, 0x5A, 0xA5]);
    aerox[0x30..0x40].copy_from_slice(b"PBL_RH_TMC_010B_");
    aerox[0x0B_F9F8..0x0B_FA00].copy_from_slice(&[0x5A, 0xA5, 0xA5, 0x5A, 0xA5, 0x5A, 0x5A, 0xA5]);
    aerox[0x0B_FE00..0x0B_FE04].copy_from_slice(&[0x5A, 0xA5, 0xA5, 0x5A]);
    aerox[0x08_0000..0x08_0100].fill(0x33);
    let (aerox_fixed, ma) =
        repair_checksum_by_id(&aerox, "yamaha_aerox_rh850", ChecksumRepairMode::UpdateChecksum)
            .expect("repair aerox");
    assert!(ma.all_ok);
    assert!(auto_detect_checksums(&aerox_fixed)
        .iter()
        .any(|d| d.algorithm_id == "yamaha_aerox_rh850" && d.all_ok));
    let mut aerox_bad = aerox_fixed;
    aerox_bad[0x08_0040] ^= 0x77;
    assert!(!verify_checksum_by_id(&aerox_bad, "yamaha_aerox_rh850").unwrap().all_ok);
    let (_aerox_refixed, ma2) =
        repair_checksum_by_id(&aerox_bad, "yamaha_aerox_rh850", ChecksumRepairMode::UpdateChecksum)
            .expect("re-repair aerox");
    assert!(ma2.all_ok);

    // Honda Keihin 4xAA 1 MiB (CBR1000RR MKF / CBR250RR K64-ND1)
    let mut mkf = vec![0xFFu8; 0x10_0000];
    mkf[0x1000] = 0x5A;
    mkf[0x10_0000 - 4..].copy_from_slice(&[0xAA, 0xAA, 0xAA, 0xAA]);
    let (mkf_fixed, m_mkf) =
        repair_checksum_by_id(&mkf, "honda_keihin_moto", ChecksumRepairMode::UpdateChecksum)
            .expect("repair MKF 4xAA");
    assert!(m_mkf.all_ok);
    assert!(auto_detect_checksums(&mkf_fixed)
        .iter()
        .any(|d| d.algorithm_id == "honda_keihin_moto" && d.all_ok));

    // Honda Keihin 48 KiB Scooter/Wave
    let mut k48 = vec![0xFFu8; 0xC000];
    k48[0xC000 - 16..0xC000 - 1].copy_from_slice(&[
        0x43, 0xE2, 0x00, 0xFF, 0x00, 0xE2, 0x00, 0xFF, 0x00, 0xE2, 0x00, 0xFF, 0x4D, 0xE2, 0x00,
    ]);
    let (k48_fixed, m48) =
        repair_checksum_by_id(&k48, "honda_keihin_moto", ChecksumRepairMode::UpdateChecksum)
            .expect("repair 48K");
    assert!(m48.all_ok);
    assert_eq!(k48_fixed.iter().fold(0u8, |a, &b| a.wrapping_add(b)), 0);

    // Negative collision test: plain 1 MiB / 512 KiB 0xFF ROM without Honda/Aerox markers must not match
    let plain = vec![0xFFu8; 0x10_0000];
    assert!(auto_detect_checksums(&plain).is_empty());
    let plain_512 = vec![0xFFu8; 0x8_0000];
    assert!(auto_detect_checksums(&plain_512).is_empty());
}

#[test]
fn detects_and_repairs_honda_keihin_k61_256k_checksum() {
    let mut k61 = vec![0xFFu8; 0x40000];
    k61[0..4].copy_from_slice(&[0x00, 0x5A, 0x00, 0x5A]);
    k61[0x3D16C..0x3D174].copy_from_slice(b"K61A601 ");
    let (fixed, rep) =
        repair_checksum_by_id(&k61, "honda_keihin_moto", ChecksumRepairMode::UpdateChecksum)
            .expect("repair K61 256K");
    assert!(rep.all_ok);
    assert_eq!(fixed.iter().fold(0u8, |a, &b| a.wrapping_add(b)), 0);

    if let Some(real_k61) = std::env::var("ANALIST_PRO_DIR")
        .ok()
        .filter(|d| !d.trim().is_empty())
        .map(|d| std::path::Path::new(&d).join("_3D_Chart_Graph.BEAT POP K61-601.bin"))
        .filter(|p| p.exists())
    {
        let raw = std::fs::read(&real_k61).expect("read real K61 fixture");
        let matches = auto_detect_checksums(&raw);
        assert!(
            matches
                .iter()
                .any(|m| m.algorithm_id == "honda_keihin_moto" && m.all_ok),
            "expected valid honda_keihin_moto checksum on real K61 fixture, got {matches:?}"
        );
    }
}
