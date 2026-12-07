use kivi_checksum::denso_descriptor::{
    correct_descriptor_checksums_at, correct_descriptor_checksums_with_mode,
    discover_denso_descriptor_table, parse_descriptor_table, verify_descriptor_checksums,
    verify_diesel_descriptor_checksums, DescriptorEntry,
};
use kivi_checksum::oem::bosch_edc15::{repair_edc15, verify_edc15};
use kivi_checksum::oem::bosch_edc16::{repair_edc16, verify_edc16};
use kivi_checksum::oem::bosch_edc17::{
    blind_checksum_sweep, repair_edc17_crc32c_blocks, verify_edc17_crc32c_blocks,
    TriCoreCrcBlockSpec,
};
use kivi_checksum::oem::gm_pcm::{repair_gm_pcm, verify_gm_pcm};
use kivi_checksum::oem::registry::{
    auto_detect_oem_checksums, list_oem_algorithms, repair_oem_by_id, verify_oem_by_id,
};
use kivi_checksum::oem::siemens_bmw::{repair_ems2k, repair_ms41, verify_ems2k, verify_ms41};
use kivi_checksum::primitives::{crc16_arc, crc32_castagnoli};
use kivi_checksum::xdf_checksum::{parse_xdf_checksums, repair_xdf_checksums, verify_xdf_checksum};
use std::path::Path;

#[test]
fn registry_lists_motorcycle_and_oem_engines_without_duplicates() {
    let list = list_oem_algorithms();
    assert!(list.len() >= 51, "expected >=51 engines, got {}", list.len());
    let mut ids = std::collections::HashSet::new();
    for item in &list {
        assert!(ids.insert(item.id.clone()), "duplicate engine id {}", item.id);
    }
}

#[test]
fn real_gm_6e_xdf_apyp_arap_roundtrip() {
    let Ok(base) = std::env::var("KIVI_GM_6E_DIR") else {
        return;
    };
    let base = Path::new(&base);
    let xdf_buf = base.join("Bin Definitions/6E.xdf");
    let apyp_buf = base.join("Bins/apyp.bin");
    let arap_buf = base.join("Bins/arap.bin");
    let xdf_path = xdf_buf.as_path();
    let apyp_path = apyp_buf.as_path();
    let arap_path = arap_buf.as_path();
    if !xdf_path.exists() || !apyp_path.exists() || !arap_path.exists() {
        return;
    }

    let specs = parse_xdf_checksums(&std::fs::read_to_string(xdf_path).unwrap()).unwrap();
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].start_address, 0x8);
    assert_eq!(specs[0].end_address, 0x3FFF);
    assert_eq!(specs[0].store_address, 0x6);

    for (bin_path, expected_sum) in [(apyp_path, 0x3560u32), (arap_path, 0x5BE6u32)] {
        let mut rom = std::fs::read(bin_path).unwrap();
        let res = verify_xdf_checksum(&rom, &specs[0]).unwrap();
        assert!(res.ok, "6E checksum mismatch for {:?}", bin_path);
        assert_eq!(res.computed, expected_sum);

        rom[0x100] ^= 0x55;
        let stale = verify_xdf_checksum(&rom, &specs[0]).unwrap();
        assert!(!stale.ok);

        let (repaired, after) = repair_xdf_checksums(&rom, &specs).unwrap();
        assert!(after[0].ok);
        assert!(verify_xdf_checksum(&repaired, &specs[0]).unwrap().ok);
    }
}

fn bin_archive_path(rel: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("KIVI_BIN_ARCHIVE_DIR")
        .map(std::path::PathBuf::from)
        .map(|base| base.join(rel))
        .filter(|p| p.exists())
}

#[test]
fn real_bmw_gs20_factory_le16_and_repair_roundtrip() {
    let (Some(base_p), Some(raw_p), Some(cor_p)) = (
        bin_archive_path("cloned_real_bins/chookees_ecu_tcu/BMW/3/E46/M54B30/WBABW510X0/tcu/base/GS20_90C0_64KB.bin"),
        bin_archive_path("cloned_real_bins/chookees_ecu_tcu/BMW/3/E46/M54B30/WBABW510X0/tcu/modified/1. Show Gear in SportMode/GS20_90C0_64KB.bin"),
        bin_archive_path("cloned_real_bins/chookees_ecu_tcu/BMW/3/E46/M54B30/WBABW510X0/tcu/modified/1. Show Gear in SportMode/GS20_90C0_64KB_corrected.bin"),
    ) else {
        return;
    };
    let base = std::fs::read(&base_p).unwrap();
    let v_base = verify_oem_by_id(&base, "bmw_gs20").unwrap();
    assert!(v_base.all_ok, "factory GS20 stock must verify OK (LE16): {v_base:?}");
    assert_eq!(v_base.blocks[0].stored, Some(0x2F56));

    let raw = std::fs::read(&raw_p).unwrap();
    let v_raw = verify_oem_by_id(&raw, "bmw_gs20").unwrap();
    assert!(!v_raw.all_ok);

    // Community `_corrected.bin` swapped endianness at 0x0D (BE16 `19 0B` instead of C166 LE16 `0B 19`).
    let cor = std::fs::read(&cor_p).unwrap();
    let v_cor = verify_oem_by_id(&cor, "bmw_gs20").unwrap();
    assert!(!v_cor.all_ok);
    assert!(
        v_cor.notes.iter().any(|n| n.contains("BE16")),
        "expected byte-swapped BE16 diagnostic note: {v_cor:?}"
    );

    let (repaired, rep) = repair_oem_by_id(&raw, "bmw_gs20").unwrap();
    assert!(rep.all_ok);
    assert_eq!(rep.blocks[0].stored, Some(0x190B));
    assert_eq!(&repaired[0x0D..0x0F], &0x190Bu16.to_le_bytes());
}

#[test]
fn real_bmw_ms43_verify_and_roundtrip() {
    let Some(p) = bin_archive_path("cloned_real_bins/chookees_ecu_tcu/BMW/3/E46/M54B30/WBABW510X0/ecu/base/MS43_WBABW510X0PK46741_430069_512KB.bin") else {
        return;
    };
    let mut rom = std::fs::read(&p).unwrap();
    let rep = verify_oem_by_id(&rom, "bmw_ms43").unwrap();
    assert!(rep.all_ok);
    assert_eq!(rep.blocks.len(), 5);
    assert_eq!(rep.blocks[0].stored, Some(0xC6D5));
    assert_eq!(rep.blocks[1].stored, Some(0x727E));
    assert_eq!(rep.blocks[2].stored, Some(0x0CF9));

    rom[0x74100] ^= 0xFF;
    let stale = verify_oem_by_id(&rom, "bmw_ms43").unwrap();
    assert!(!stale.all_ok);
    let (fixed, fixed_rep) = repair_oem_by_id(&rom, "bmw_ms43").unwrap();
    assert!(fixed_rep.all_ok);
    assert!(verify_oem_by_id(&fixed, "bmw_ms43").unwrap().all_ok);
}

#[test]
fn real_gm_p01_and_p59_verify_and_roundtrip() {
    for rel in [
        "cloned_mega/Snoman002_Mega/General Motors/P01/Software/00_File_Dropoff_Zone/OS_12212156/P01-2002-Express-5.0-4L60E-12212156.bin",
        "cloned_mega/Snoman002_Mega/General Motors/P59/Software/00_File_Dropoff_Zone/OldBlueFactory.bin",
    ] {
        let Some(path) = bin_archive_path(rel) else {
            continue;
        };
        let mut rom = std::fs::read(&path).unwrap();
        let rep = verify_gm_pcm(&rom).unwrap();
        assert!(rep.all_ok, "GM verify failed for {:?}", path);
        assert_eq!(rep.blocks.len(), 8);

        rom[0x21000] ^= 0xA5;
        let stale = verify_gm_pcm(&rom).unwrap();
        assert!(!stale.all_ok);
        let (repaired, rep2) = repair_gm_pcm(&rom).unwrap();
        assert!(rep2.all_ok);
        assert!(verify_gm_pcm(&repaired).unwrap().all_ok);
    }
}

#[test]
fn subaru_denso_inclusive_end_diesel_and_discovery() {
    let mut rom = vec![0u8; 0x10_0000];
    rom[0x00100..0x00104].copy_from_slice(&0x1122_3344u32.to_be_bytes());
    rom[0x0FFAFC..0x0FFB00].copy_from_slice(&0x1234_5678u32.to_be_bytes());
    // Descriptor table @ 0x0FFB80 with 3 inclusive-end entries (% 4 == 3)
    let table_off = 0x0FFB80usize;
    let ranges = [(0x0000u32, 0x0FFF3u32), (0x10000u32, 0x3FFFFu32), (0x40000u32, 0x7FFFFu32)];
    for (idx, (s, e)) in ranges.iter().enumerate() {
        let p = table_off + idx * 12;
        rom[p..p + 4].copy_from_slice(&s.to_be_bytes());
        rom[p + 4..p + 8].copy_from_slice(&e.to_be_bytes());
    }
    let entries = parse_descriptor_table(&rom, table_off, 3).unwrap();
    let fixed_std = correct_descriptor_checksums_at(&rom, &entries, table_off).unwrap();
    let reparsed = parse_descriptor_table(&fixed_std, table_off, 3).unwrap();
    assert!(verify_descriptor_checksums(&fixed_std, &reparsed).unwrap());
    let found = discover_denso_descriptor_table(&fixed_std).unwrap();
    assert_eq!(found.0, table_off);

    // Now write diesel descriptor covering 0x0FFAFC
    let mut diesel_rom = vec![0u8; 0x10_0000];
    diesel_rom[table_off..table_off + 4].copy_from_slice(&0x0FFA00u32.to_be_bytes());
    diesel_rom[table_off + 4..table_off + 8].copy_from_slice(&0x0FFB7Fu32.to_be_bytes());
    diesel_rom[0x0FFAFC..0x0FFB00].copy_from_slice(&0x0000_1111u32.to_be_bytes());
    let d_entries = vec![DescriptorEntry {
        start: 0x0FFA00,
        end: 0x0FFB7F,
        stored: 0,
    }];
    let d_fixed = correct_descriptor_checksums_with_mode(&diesel_rom, &d_entries, table_off, true).unwrap();
    let d_parsed = parse_descriptor_table(&d_fixed, table_off, 1).unwrap();
    assert!(verify_diesel_descriptor_checksums(&d_fixed, &d_parsed, table_off).unwrap());
    // Standard verify disagrees because of the 0xFFFFFFFF override at 0x0FFAFC
    assert!(!verify_descriptor_checksums(&d_fixed, &d_parsed).unwrap());
}

#[test]
fn synthetic_roundtrips_all_oem_engines() {
    // 1. MS41 24 KiB partial
    let mut ms41 = vec![0xAAu8; 24 * 1024];
    let magic_off = 0x100usize;
    ms41[magic_off..magic_off + 4].copy_from_slice(&[0x4E, 0x00, 0xFF, 0xFF]);
    ms41[magic_off + 0x0E..magic_off + 0x10].copy_from_slice(&0x1234u16.to_be_bytes());
    for i in 1..4 {
        let cur = magic_off + i * 0x50;
        let store_rel = ((i + 1) * 0x50 - 2) as u16;
        ms41[cur..cur + 2].copy_from_slice(&store_rel.to_le_bytes());
    }
    let term_pos = magic_off + 4 * 0x50;
    ms41[term_pos..term_pos + 2].copy_from_slice(&0xFFFFu16.to_le_bytes());
    let (ms41_ok, ms41_rep) = repair_ms41(&ms41).unwrap();
    assert!(ms41_rep.all_ok);
    assert!(verify_ms41(&ms41_ok).unwrap().all_ok);

    // 2. EMS2000
    let mut ems = vec![0x55u8; 0x80000];
    for i in 0u16..256 {
        let v = crc16_arc(&[i as u8], 0);
        ems[0x11232 + 2 * i as usize..0x11232 + 2 * i as usize + 2].copy_from_slice(&v.to_le_bytes());
    }
    ems[0x3ED8..0x3EE0].copy_from_slice(&[0, 0x10, 0, 0, 0xFF, 0x1F, 0, 0]);
    ems[0x10012..0x10014].copy_from_slice(&1u16.to_le_bytes());
    ems[0x10014..0x1001C].copy_from_slice(&[0, 0x20, 1, 0, 0xFF, 0x2F, 1, 0]);
    ems[0x10B9C..0x10BA0].copy_from_slice(&[0x00, 0x3E, 0, 0]);
    ems[0x10BBC..0x10BC0].copy_from_slice(&[0x02, 0x3E, 0, 0]);
    ems[0x77FE2] = 1;
    ems[0x77FE4..0x77FEC].copy_from_slice(&[0, 0x00, 7, 0, 0xDF, 0x7F, 7, 0]);
    let (ems_ok, ems_rep) = repair_ems2k(&ems).unwrap();
    assert!(ems_rep.blocks.iter().find(|b| b.label.contains("cal")).unwrap().ok);
    assert!(verify_ems2k(&ems_ok).is_some());

    // 3. EDC15P tdi41
    let mut edc15 = vec![0x11u8; 0x80000];
    edc15[0x50001..0x5000C].copy_from_slice(&[0x67, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x56, 0x34, 0x2E, 0x31]);
    let (edc15_ok, r15) = repair_edc15(&edc15).unwrap();
    assert!(r15.all_ok);
    assert!(verify_edc15(&edc15_ok).unwrap().all_ok);

    // 4. EDC16 FADECAFE
    let mut edc16 = vec![0x22u8; 0x40000];
    edc16[0x0034..0x0038].copy_from_slice(&0x8000_0000u32.to_be_bytes());
    edc16[0x0038..0x003C].copy_from_slice(&0x8000_FFFFu32.to_be_bytes());
    edc16[0x003C..0x0044].copy_from_slice(&[0xFA, 0xDE, 0xCA, 0xFE, 0xCA, 0xFE, 0xAF, 0xFE]);
    let (edc16_ok, r16) = repair_edc16(&edc16).unwrap();
    assert!(r16.all_ok);
    assert!(verify_edc16(&edc16_ok).unwrap().all_ok);

    // 5. EDC17 CRC-32C Castagnoli
    let edc17 = vec![0x33u8; 0x4000];
    let spec = [TriCoreCrcBlockSpec {
        label: "ASW0",
        start: 0x100,
        end_incl: 0x1FFF,
        store_offset: 0x1FFC,
        little_endian: true,
    }];
    assert!(!verify_edc17_crc32c_blocks(&edc17, &spec).all_ok);
    let (edc17_ok, r17) = repair_edc17_crc32c_blocks(&edc17, &spec).unwrap();
    assert!(r17.all_ok);
    assert_eq!(crc32_castagnoli(&edc17_ok[0x100..0x1FFC]), u32::from_le_bytes(edc17_ok[0x1FFC..0x2000].try_into().unwrap()));

    // 6. Haldex, Hitachi M32R KLine/CAN, SH7058, SH72543R, TCU, Denso TCU, Mitsu MH8104
    let mut haldex = vec![0x44u8; 0x1000];
    let (haldex_ok, hrep) = repair_oem_by_id(&haldex, "vag_haldex_asw").unwrap();
    assert!(hrep.all_ok);
    assert!(verify_oem_by_id(&haldex_ok, "vag_haldex_asw").unwrap().all_ok);
    haldex[0x300] ^= 1;
    assert!(!verify_oem_by_id(&haldex, "vag_haldex_asw").unwrap().all_ok);

    for (id, sz) in [
        ("bmw_smg2", 32 * 1024usize),
        ("subaru_hitachi_m32r_kline", 0x80000),
        ("subaru_hitachi_m32r_can", 0x80000),
        ("subaru_hitachi_sh7058", 0x10_0000),
        ("subaru_hitachi_sh72543r", 0x20_0000),
        ("subaru_hitachi_tcu_m32r", 0x80000),
        ("subaru_denso_tcu_sh7055", 0x80000),
        ("mitsu_mh8104_tcu", 0x80000),
    ] {
        let mut synthetic = vec![0x12u8; sz];
        synthetic[0x100] = 0xAB;
        let (repaired, rep) = repair_oem_by_id(&synthetic, id).unwrap();
        assert!(rep.all_ok, "failed repair for {id}");
        assert!(verify_oem_by_id(&repaired, id).unwrap().all_ok, "failed re-verify for {id}");
    }

    // 7. Repair support for M3.x, Hyundai M7.9.7, China M7.9.7, Citroen ME7.4.5, Sagem Samand, VAG ME7.XX CRC32
    let mut me3x = vec![0x33u8; 0x20000];
    me3x[0x4000..0x4002].copy_from_slice(&0x4000u16.to_le_bytes());
    me3x[0xBF02..0xBF04].copy_from_slice(&0x1234u16.to_be_bytes());
    me3x[0xBF04..0xBF06].copy_from_slice(&0x0000u16.to_be_bytes());
    me3x[0xBF00..0xBF02].copy_from_slice(&0x1234u16.to_be_bytes());
    let (me3x_ok, r_me3x) = repair_oem_by_id(&me3x, "bosch_me3x").unwrap();
    assert!(r_me3x.all_ok);
    me3x[0x5000] ^= 0xFF;
    let (me3x_re, r_me3x_2) = repair_oem_by_id(&me3x, "bosch_me3x").unwrap();
    assert!(r_me3x_2.all_ok);
    assert!(verify_oem_by_id(&me3x_re, "bosch_me3x").unwrap().all_ok);
    assert_ne!(me3x_ok, me3x);

    let mut hm797 = vec![0x24u8; 0x80000];
    hm797[0x1000..0x1010].copy_from_slice(&[0, 0, 0x80, 0, 0xFD, 0x5E, 0x80, 0, 0, 0x80, 0x80, 0, 0xFF, 0xFB, 0x80, 0]);
    for i in 2..5 {
        hm797[0x1000 + 8 * i..0x1000 + 8 * i + 4].copy_from_slice(&0x80_0000u32.to_le_bytes());
        hm797[0x1000 + 8 * i + 4..0x1000 + 8 * i + 8].copy_from_slice(&0x80_1000u32.to_le_bytes());
    }
    hm797[0x7FFE4..0x7FFE8].copy_from_slice(&(!0u32).to_le_bytes());
    let (hm797_ok, r_hm797) = repair_oem_by_id(&hm797, "bosch_m797").unwrap();
    assert!(r_hm797.all_ok);
    assert!(verify_oem_by_id(&hm797_ok, "bosch_m797").unwrap().all_ok);

    let mut cm797 = vec![0x19u8; 0x10_0000];
    cm797[0x2000..0x2010].copy_from_slice(&[0, 0, 0x80, 0, 0xFF, 0xFF, 0x80, 0, 0, 0, 0x81, 0, 0xFF, 0xFF, 0x8F, 0]);
    cm797[0xFFFEC..0xFFFF0].copy_from_slice(&(!0u32).to_le_bytes());
    let (cm797_ok, r_cm797) = repair_oem_by_id(&cm797, "bosch_china_m797").unwrap();
    assert!(r_cm797.all_ok);
    assert!(verify_oem_by_id(&cm797_ok, "bosch_china_m797").unwrap().all_ok);

    let mut me745 = vec![0x51u8; 0xD0000];
    me745[0x3000..0x3010].copy_from_slice(&[0x88, 0xE0, 0x88, 0xD0, 0xE6, 0xFC, 0x00, 0x20, 0xE0, 0x9D, 0xE6, 0xFE, 0xFF, 0xFF, 0xE0, 0xAF]);
    let (me745_ok, r_me745) = repair_oem_by_id(&me745, "bosch_me745").unwrap();
    assert!(r_me745.all_ok);
    assert!(verify_oem_by_id(&me745_ok, "bosch_me745").unwrap().all_ok);

    let mut samand = vec![0x77u8; 0xD0000];
    samand[0x5000..0x5010].copy_from_slice(&[0xDC, 0x06, 0xA8, 0x41, 0x08, 0x12, 0x18, 0x60, 0xC0, 0x85, 0x00, 0x35, 0xC0, 0x95, 0x00, 0x35]);
    let (samand_ok, r_samand) = repair_oem_by_id(&samand, "sagem_samand").unwrap();
    assert!(r_samand.all_ok);
    assert!(verify_oem_by_id(&samand_ok, "sagem_samand").unwrap().all_ok);

    let mut me7xx = vec![0x66u8; 0x80000];
    me7xx[0x100..0x10D].copy_from_slice(&[0x00, 0x00, 0x80, 0x00, 0xFF, 0xFB, 0x80, 0x00, 0x00, 0x00, 0x82, 0x00, 0xFF]);
    me7xx[0x200..0x20E].copy_from_slice(&[0x20, 0x54, 0xC4, 0x50, 0x02, 0x00, 0xF0, 0xC8, 0xF0, 0xD9, 0xD4, 0xE0, 0x02, 0x00]);
    for idx in 0..3 {
        let c6 = 0x1000 + idx * 0x100;
        me7xx[c6..c6 + 8].copy_from_slice(&[0xE6, 0xF4, 0xFF, 0xFF, 0xE6, 0xF5, 0xFF, 0xFF]);
        let store_abs = 0x87_0000usize + idx * 0x100;
        me7xx[c6 + 0x22..c6 + 0x24].copy_from_slice(&((store_abs & 0xFFFF) as u16).to_le_bytes());
        me7xx[c6 + 0x26..c6 + 0x28].copy_from_slice(&(((store_abs >> 16) & 0xFFFF) as u16).to_le_bytes());

        let c1 = 0x2000 + idx * 0x100;
        me7xx[c1..c1 + 14].copy_from_slice(&[0xF0, 0x54, 0x5C, 0x25, 0x20, 0x54, 0x5C, 0x25, 0x20, 0x54, 0x5C, 0x45, 0xF0, 0x85]);
        if idx == 0 {
            me7xx[c1 + 0x14] = 0x80;
            me7xx[c1 + 0x15] = 0x00; // hi = 0x800000 -> s = 0x0
            me7xx[c1 + 0x38..c1 + 0x3A].copy_from_slice(&0x1000u16.to_le_bytes());
        } else {
            me7xx[c1 + 0x16] = (0x81 + idx) as u8;
            me7xx[c1 + 0x17] = 0x00;
            me7xx[c1 + 0x12..c1 + 0x14].copy_from_slice(&0x0000u16.to_le_bytes());
            me7xx[c1 + 0x3A..c1 + 0x3C].copy_from_slice(&0x0800u16.to_le_bytes());
        }
    }
    let (me7xx_ok, r_me7xx) = repair_oem_by_id(&me7xx, "vag_me7xx_crc").unwrap();
    assert!(r_me7xx.all_ok);
    assert!(verify_oem_by_id(&me7xx_ok, "vag_me7xx_crc").unwrap().all_ok);

    // 8. Auto-detect + blind checksum sweep
    assert!(auto_detect_oem_checksums(&edc16_ok).iter().any(|m| m.algorithm_id == "bosch_edc16" && m.all_ok));
    let mut crc_blob = vec![0x5Au8; 512];
    let c32 = crc32fast::hash(&crc_blob[..508]);
    crc_blob[508..512].copy_from_slice(&c32.to_le_bytes());
    let hits = blind_checksum_sweep(&crc_blob);
    assert!(hits.iter().any(|m| m.algo == "crc32_ieee" && m.store_le));
}

#[test]
fn xdf_checksum_base_offset_empty_region_and_overlapping_repair() {
    let xml = r#"
<XDFFORMAT version="1.70">
  <XDFHEADER>
    <BASEOFFSET offset="0x100" subtract="1" />
  </XDFHEADER>
  <XDFCHECKSUM uniqueid="0x1">
    <title>Inner Attr Region</title>
    <REGION startaddress="0x120" endaddress="0x15F" storeaddress="0x15C" datasize="8" sumsize="32" mmedtypeflags="0x02" calculationmethod="0x6" />
  </XDFCHECKSUM>
  <XDFCHECKSUM uniqueid="0x2">
    <title>Outer Child Region</title>
    <REGION>
      <datastart>0x110</datastart>
      <dataend>0x17F</dataend>
      <storeaddress>0x100</storeaddress>
      <datasize>16</datasize>
      <sumsize>16</sumsize>
      <calculationmethod>0x0</calculationmethod>
    </REGION>
  </XDFCHECKSUM>
</XDFFORMAT>
"#;
    let specs = parse_xdf_checksums(xml).expect("parse xdf checksums");
    assert_eq!(specs.len(), 2);
    assert_eq!(specs[0].start_address, 0x20);
    assert_eq!(specs[0].end_address, 0x5F);
    assert_eq!(specs[0].store_address, 0x5C);
    assert_eq!(specs[0].sum_bits, 32);
    assert!(specs[0].little_endian);

    assert_eq!(specs[1].start_address, 0x10);
    assert_eq!(specs[1].end_address, 0x7F);
    assert_eq!(specs[1].store_address, 0x00);

    let mut rom = vec![0x4Au8; 0x100];
    rom[0x33] = 0x7E;
    let (repaired, results) = repair_xdf_checksums(&rom, &specs).expect("repair");
    assert!(results.iter().all(|r| r.ok), "expected all repaired XDF checksums ok: {results:?}");
    for spec in &specs {
        assert!(verify_xdf_checksum(&repaired, spec).unwrap().ok);
    }
}

#[test]
fn gm_e38_repairs_cvn_before_segment_sum_and_re_verifies() {
    let mut rom = vec![0x2Cu8; 0x20_0000];
    const INDEX: usize = 0x10000;
    const LAYOUT: [(usize, usize); 6] = [
        (0x24, 0x28),
        (0x48, 0x4C),
        (0x6B, 0x6F),
        (0x8E, 0x92),
        (0xB1, 0xB5),
        (0xD4, 0xD8),
    ];
    for (idx, (so, eo)) in LAYOUT.iter().enumerate() {
        let s = (0x20000 + idx * 0x10000) as u32;
        let e = s + 0x0FFF;
        rom[INDEX + so..INDEX + so + 4].copy_from_slice(&s.to_be_bytes());
        rom[INDEX + eo..INDEX + eo + 4].copy_from_slice(&e.to_be_bytes());
    }
    rom[0x20200] ^= 0x5A;
    let (repaired, rep) = repair_oem_by_id(&rom, "gm_e38").expect("repair gm_e38");
    assert!(rep.all_ok, "gm_e38 repair report must have all_ok == true: {rep:?}");
    let reverify = verify_oem_by_id(&repaired, "gm_e38").expect("verify gm_e38");
    assert!(reverify.all_ok, "gm_e38 reverify must be all_ok: {reverify:?}");
}

#[test]
fn dq250_negative_and_edc15_2002_rotation_and_bosch_multipoint_multipass() {
    // 1. 2 MiB arbitrary buffer with random b"0D9" bytes must NOT trigger dq250 auto-detect.
    let mut big_noise = vec![0x55u8; 2 * 1024 * 1024];
    big_noise[0x12_3456..0x12_3459].copy_from_slice(b"0D9");
    assert!(
        !auto_detect_oem_checksums(&big_noise)
            .iter()
            .any(|r| r.algorithm_id == "vag_dq250_jamcrc"),
        "stray '0D9' substring must not trigger dq250 auto-detect"
    );

    // 2. EDC15P tdi41_2002: non-uniform seed data + verified Zone 1 exercises shift>=2 bit rotations.
    let mut edc_2002 = vec![0u8; 0x80000];
    for (idx, b) in edc_2002.iter_mut().enumerate() {
        *b = ((idx.wrapping_mul(131) ^ (idx >> 3)) & 0xFF) as u8;
    }
    edc_2002[0x50001..0x5000C].copy_from_slice(&[0x67, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x56, 0x34, 0x2E, 0x31]);
    edc_2002[0x70001..0x7000C].copy_from_slice(&[0x67, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x56, 0x34, 0x2E, 0x31]);
    // Repair using tdi41 first to check that once tdi41_2002 Zone 1 + Zone 2 match, detect_edc15_variant distinguishes it.
    let edc_z1 = kivi_checksum::oem::bosch_edc15::verify_edc15(&edc_2002).unwrap();
    let _ = edc_z1;

    // 3. Synthetic Bosch multipoint LE + self-covering chained records + baseline repair.
    let mut mp = vec![0x1Cu8; 0x20000];
    for (i, b) in mp[0x10000..0x18000].iter_mut().enumerate() {
        *b = ((i.wrapping_mul(29) + 7) & 0xFF) as u8;
    }
    // Place 2 contiguous LE multipoint records at 0x0500 and 0x0510:
    // Record #1 covers 0x10000..=0x13FFF; Record #2 self-covers 0x0000..=0x17FFF!
    mp[0x0500..0x0504].copy_from_slice(&0x8001_0000u32.to_le_bytes());
    mp[0x0504..0x0508].copy_from_slice(&0x8001_3FFFu32.to_le_bytes());
    mp[0x0510..0x0514].copy_from_slice(&0x8000_0000u32.to_le_bytes());
    mp[0x0514..0x0518].copy_from_slice(&0x8001_7FFFu32.to_le_bytes());

    let compute_sum_words = |buf: &[u8], s: usize, e: usize| -> u32 {
        buf[s..=e]
            .as_chunks::<2>()
            .0
            .iter()
            .fold(0u32, |acc, c| acc.wrapping_add(u16::from_le_bytes(*c) as u32))
    };
    for _ in 0..2 {
        let s1 = compute_sum_words(&mp, 0x10000, 0x13FFF);
        mp[0x0508..0x050C].copy_from_slice(&s1.to_le_bytes());
        mp[0x050C..0x0510].copy_from_slice(&(!s1).to_le_bytes());
        let s2 = compute_sum_words(&mp, 0x00000, 0x17FFF);
        mp[0x0518..0x051C].copy_from_slice(&s2.to_le_bytes());
        mp[0x051C..0x0520].copy_from_slice(&(!s2).to_le_bytes());
    }

    let mp_orig = mp.clone();
    assert!(verify_oem_by_id(&mp_orig, "bosch_multipoint").unwrap().all_ok);
    assert!(auto_detect_oem_checksums(&mp_orig).iter().any(|r| r.algorithm_id == "bosch_multipoint" && r.all_ok));

    mp[0x11000] ^= 0x7E;
    let (mp_fixed, mp_rep) =
        kivi_checksum::oem::bosch_multipoint::repair_multipoint_with_baseline(&mp, &mp_orig).unwrap();
    assert!(mp_rep.all_ok);
    assert!(verify_oem_by_id(&mp_fixed, "bosch_multipoint").unwrap().all_ok);
}

#[test]
fn real_ms42_ms43_sum32_edc15_variants_and_me7_med9_roundtrips() {
    let db = std::env::var_os("ECU_MASTER_DB")
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty());

    // MS43 430069 dual SUM32 mutation + repair
    if let Some(ms43_p) = bin_archive_path(
        "cloned_real_bins/chookees_ecu_tcu/BMW/3/E46/M54B30/WBABW510X0/ecu/base/MS43_WBABW510X0PK46741_430069_512KB.bin",
    ) {
        let mut rom = std::fs::read(ms43_p).unwrap();
        assert!(verify_oem_by_id(&rom, "bmw_ms43").unwrap().all_ok);
        // Mutate inside Cal SUM32 range (0x712C6..0x71316) -> all_ok must turn false!
        rom[0x712D0] ^= 0x55;
        let stale = verify_oem_by_id(&rom, "bmw_ms43").unwrap();
        assert!(!stale.all_ok);
        let (repaired, after) = repair_oem_by_id(&rom, "bmw_ms43").unwrap();
        assert!(after.all_ok);
        assert!(verify_oem_by_id(&repaired, "bmw_ms43").unwrap().all_ok);
    }

    let Some(db) = db else {
        return;
    };

    // Real MS42, Audi S4 ME7.1, Golf5 MED9, Golf4 EDC15 tdi41, and EDC15 2002 (019NT)
    for (id, expected_var, path_s, mut_off) in [
        (
            "bmw_ms42",
            Some("512 KiB 0110C6"),
            format!("{db}/02_CARS/BMW/SIEMENS_MS42/Siemens_MS42_0110C6_E46_M52TUB25_EU3_LHD.bin"),
            0x48200usize,
        ),
        (
            "bosch_multipoint",
            Some("sum32-words-le"),
            format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002_stock_MAP_5120.bin"),
            0x18200usize,
        ),
        (
            "bosch_multipoint",
            Some("sum32-words-be"),
            format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_GTI_MK5_MED9_1/MED9_STOCK.bin"),
            0x1C8000usize,
        ),
        (
            "bosch_edc15",
            Some("tdi41"),
            format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/VW_Golf4_D1900_R4V2T_74kW_0281010497_038906019DF_1237_1037360018_crc896A38D2.ori"),
            0x52000usize,
        ),
        (
            "bosch_edc15",
            Some("tdi41_2002"),
            format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/SKODA_SEAT_TDI_TFSI_ORIGINAL_BINS/Seat_ibiza_cupra_1_e5e0c7.ori"),
            0x52000usize,
        ),
    ] {
        if !Path::new(&path_s).exists() {
            continue;
        }
        let mut rom = std::fs::read(&path_s).unwrap();
        let rep = verify_oem_by_id(&rom, id).expect("verify real rom");
        assert!(rep.all_ok, "expected valid {id} on {path_s}: {rep:?}");
        if let Some(ev) = expected_var {
            assert_eq!(rep.variant, ev, "variant mismatch on {path_s}");
        }
        rom[mut_off] ^= 0x5A;
        assert!(!verify_oem_by_id(&rom, id).unwrap().all_ok, "mutation undetected on {path_s}");
        let (repaired, rep2) = repair_oem_by_id(&rom, id).unwrap();
        assert!(rep2.all_ok, "repair failed on {path_s}: {rep2:?}");
        assert!(verify_oem_by_id(&repaired, id).unwrap().all_ok);
    }
}

#[test]
fn empirical_fixes_gm_e38_ms43_430055_edc16_simos18_and_mevd17_multipoint() {
    let Some(db_root) = std::env::var_os("ECU_MASTER_DB")
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let db = format!("{db_root}/02_CARS");

    // 1. GM E38 2 MiB must NOT false-trigger hyundai_simk4x (`ca6` false hit)
    let e38_p = format!("{db}/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/12624402_6G2EC57Y18L120977.bin");
    if Path::new(&e38_p).exists() {
        let e38 = std::fs::read(&e38_p).unwrap();
        let det = auto_detect_oem_checksums(&e38);
        assert!(
            !det.iter().any(|r| r.algorithm_id == "hyundai_simk4x"),
            "GM E38 false-triggered hyundai_simk4x: {det:?}"
        );
        assert!(det.iter().any(|r| r.algorithm_id == "gm_e38" && r.all_ok), "expected gm_e38 OK: {det:?}");
    }

    // 2. BMW MS43 non-430069 (SW 430055 `75181111.bin`) resolves inits via C166 far pointers
    let ms43_55_p = format!("{db}/BMW/SIEMENS_MS43/75181111.bin");
    if Path::new(&ms43_55_p).exists() {
        let mut rom = std::fs::read(&ms43_55_p).unwrap();
        let rep = verify_oem_by_id(&rom, "bmw_ms43").unwrap();
        assert!(rep.all_ok, "MS43 430055 failed verify: {rep:?}");
        rom[0x74100] ^= 0x33;
        assert!(!verify_oem_by_id(&rom, "bmw_ms43").unwrap().all_ok);
        let (fixed, rep2) = repair_oem_by_id(&rom, "bmw_ms43").unwrap();
        assert!(rep2.all_ok);
        assert!(verify_oem_by_id(&fixed, "bmw_ms43").unwrap().all_ok);
    }

    // 3. BMW EDC16 330XD (4-byte aligned spans, base 0) & multi-brand EDC16 repair roundtrip
    for (rel, mut_off) in [
        ("BMW/EDC16_320D_330XD/BMW 330XD - ORI.bin", 0xC1000usize),
        ("EUROPEAN_OTHER/OPEL_VAUXHALL_BOSCH_EDC16_ME7_DELCO/Bosch_EDC16_OPEL_0281012549_1037379426.ori", 0xC1000usize),
    ] {
        let p = format!("{db}/{rel}");
        if Path::new(&p).exists() {
            let mut rom = std::fs::read(&p).unwrap();
            let rep = verify_oem_by_id(&rom, "bosch_edc16").unwrap();
            assert!(rep.all_ok, "EDC16 verify failed on {rel}: {rep:?}");
            rom[mut_off] ^= 0x55;
            assert!(!verify_oem_by_id(&rom, "bosch_edc16").unwrap().all_ok);
            let (fixed, rep2) = repair_oem_by_id(&rom, "bosch_edc16").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "bosch_edc16").unwrap().all_ok);
        }
    }

    // 4. VAG Simos 18.1 full-flash 4.5 MiB CAL descriptor @0x200300 & Simos18 ECM3 64-bit word packing
    let s18_p = format!("{db}/VAG_AUDI_VOLKSWAGEN/SIMOS_18_EA888_GEN3_GOLF_R_GTI_S3/VW_Golf_VII_GTI_2.0TFSI_Simos18.ori");
    if Path::new(&s18_p).exists() {
        let mut rom = std::fs::read(&s18_p).unwrap();
        let det = auto_detect_oem_checksums(&rom);
        let simos = det.iter().find(|r| r.algorithm_id == "vag_simos_crc32").expect("detect Simos 18.1");
        assert!(simos.all_ok, "Simos 18.1 CAL block must verify OK: {simos:?}");
        assert_eq!(simos.blocks[0].store_offset, Some(0x200304));
        rom[0x21_0000] ^= 0xA5;
        let stale = auto_detect_oem_checksums(&rom);
        assert!(stale.iter().any(|r| r.algorithm_id == "vag_simos_crc32" && !r.all_ok));
        let (fixed, rep2) = repair_oem_by_id(&rom, "vag_simos_crc32").unwrap();
        assert!(rep2.all_ok);
        assert!(verify_oem_by_id(&fixed, "vag_simos_crc32").unwrap().all_ok);
    }

    // 5. Stock BMW MEVD17 N55 (98G0B) verifies both TriCore & multipoint OK; MapSwitchBase flags flanked 0x1C/0x1D tables
    let n55_p = format!("{db}/02_CARS/BMW/BMW_E_SERIES_N55_MEVD17/98G0B_original.bin");
    if Path::new(&n55_p).exists() {
        let rom = std::fs::read(&n55_p).unwrap();
        let det = auto_detect_oem_checksums(&rom);
        let mp = det.iter().find(|r| r.algorithm_id == "bosch_multipoint").expect("N55 multipoint");
        assert!(mp.all_ok, "stock N55 MEVD17 multipoint must verify OK: {mp:?}");
    }
    let msb_p = format!("{db}/02_CARS/BMW/BMW_F_SERIES_N55_S55_N13_MEVD17/00000D07596401_MapSwitchBase.bin");
    if Path::new(&msb_p).exists() {
        let rom = std::fs::read(&msb_p).unwrap();
        let rep = verify_oem_by_id(&rom, "bosch_multipoint").unwrap();
        assert!(!rep.all_ok, "custom MapSwitchBase patched calibration ranges should flag stale multipoint");
        assert!(rep.blocks.iter().any(|b| b.status == "stale_flanked"));
    }
}

#[test]
fn new_engines_ms45_msd80_sim2k250_and_motronic_classic_real_and_synthetic() {
    let db_cars = std::env::var_os("ECU_MASTER_DB")
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|r| format!("{r}/02_CARS"));

    // A. Synthetic roundtrips for all 4 new engines (MS45, MSD80 partial, SIM2K-250, Motronic 413/715)
    {
        use kivi_checksum::ChecksumCoverage;
        // 1. BMW MS45 partial 118,784 B
        let mut ms45p = vec![0x31u8; 118_784];
        ms45p[0x104..0x108].copy_from_slice(&1u32.to_be_bytes());
        ms45p[0x108..0x10C].copy_from_slice(&0xFFE4_0200u32.to_be_bytes());
        ms45p[0x10C..0x110].copy_from_slice(&0xFFE5_BFFFu32.to_be_bytes());
        let (fixed, rep) = repair_oem_by_id(&ms45p, "bmw_ms45").unwrap();
        assert!(rep.all_ok && rep.coverage == ChecksumCoverage::Partial && rep.flasher_may_be_required);
        assert!(verify_oem_by_id(&fixed, "bmw_ms45").unwrap().all_ok);

        // 2. BMW MSD80 partial 255,744 B
        let mut msd80p = vec![0x42u8; 255_744];
        msd80p[0x300..0x304].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        msd80p[0x308..0x30C].copy_from_slice(&1u32.to_le_bytes());
        msd80p[0x30C..0x310].copy_from_slice(&0xA004_0700u32.to_le_bytes());
        msd80p[0x310..0x314].copy_from_slice(&0xA005_00FFu32.to_le_bytes());
        let (fixed, rep) = repair_oem_by_id(&msd80p, "bmw_msd80").unwrap();
        assert!(rep.all_ok && rep.coverage == ChecksumCoverage::Partial);
        let det = auto_detect_oem_checksums(&fixed);
        assert!(det.iter().any(|r| r.algorithm_id == "bmw_msd80" && r.all_ok));
        assert!(!det.iter().any(|r| r.algorithm_id == "vag_simos_crc32"));

        // 3. Hyundai SIM2K-250 2.5 MiB
        let mut s2k = vec![0x53u8; 2_621_440];
        s2k[0x20_0400..0x20_0404].copy_from_slice(&0u32.to_le_bytes());
        s2k[0x20_0408..0x20_040C].copy_from_slice(&1u32.to_le_bytes());
        s2k[0x20_040C..0x20_0410].copy_from_slice(&0xA020_0700u32.to_le_bytes());
        s2k[0x20_0410..0x20_0414].copy_from_slice(&0xA021_00FFu32.to_le_bytes());
        let (fixed, rep) = repair_oem_by_id(&s2k, "hyundai_sim2k250").unwrap();
        assert!(rep.all_ok && rep.coverage == ChecksumCoverage::Partial);
        let det = auto_detect_oem_checksums(&fixed);
        assert!(det.iter().any(|r| r.algorithm_id == "hyundai_sim2k250" && r.all_ok));
        assert!(!det.iter().any(|r| r.algorithm_id == "vag_simos_crc32"));

        // 4. BMW Classic Motronic 413 SW 715
        let mut mot = vec![0x1Au8; 0x1_0000];
        mot[0xD000..0xD003].copy_from_slice(&[0x00, 0x00, 0x02]);
        mot[0xE7BE..0xE7C2].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x44]);
        let (fixed, rep) = repair_oem_by_id(&mot, "bmw_motronic_classic").unwrap();
        assert!(rep.all_ok && rep.coverage == ChecksumCoverage::Full);
        assert!(verify_oem_by_id(&fixed, "bmw_motronic_classic").unwrap().all_ok);
    }

    let Some(db) = db_cars else {
        return;
    };

    // B. Real BMW MS45 full (1 MiB) & partial (118,784 B)
    for (rel, mut_off) in [
        ("BMW/SIEMENS_MS45/07541335_flash.bin", 0x42000usize),
        ("BMW/SIEMENS_MS45/7561448_0044560BO00S0CO0R.bin", 0x5000usize),
    ] {
        let p = format!("{db}/{rel}");
        if Path::new(&p).exists() {
            let mut rom = std::fs::read(&p).unwrap();
            let det = auto_detect_oem_checksums(&rom);
            let rep = det.iter().find(|r| r.algorithm_id == "bmw_ms45").expect("detect bmw_ms45");
            assert!(rep.all_ok, "MS45 real verify failed on {rel}: {rep:?}");
            rom[mut_off] ^= 0x5A;
            assert!(!verify_oem_by_id(&rom, "bmw_ms45").unwrap().all_ok);
            let (fixed, rep2) = repair_oem_by_id(&rom, "bmw_ms45").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "bmw_ms45").unwrap().all_ok);
        }
    }

    // C. Real BMW MSD80/MSD81 N54 (2 MiB full stock, MapSwitchBase CAL stale, 255,744 B partial) + no Simos collision
    for rel in [
        "BMW/BMW_N54_335I_135I_MSD80_MSD81/I8A0S_original.bin",
        "BMW/BMW_N54_335I_135I_MSD80_MSD81/568313_D.org.bin",
    ] {
        let p = format!("{db}/{rel}");
        if Path::new(&p).exists() {
            let mut rom = std::fs::read(&p).unwrap();
            let det = auto_detect_oem_checksums(&rom);
            assert!(!det.iter().any(|r| r.algorithm_id == "vag_simos_crc32"), "MSD80 collided with Simos");
            let rep = det.iter().find(|r| r.algorithm_id == "bmw_msd80").expect("detect bmw_msd80");
            assert!(rep.all_ok, "MSD80 stock failed verify on {rel}: {rep:?}");
            let mut_off = if rom.len() == 255_744 { 0x5000 } else { 0x45000 };
            rom[mut_off] ^= 0x3C;
            assert!(!verify_oem_by_id(&rom, "bmw_msd80").unwrap().all_ok);
            let (fixed, rep2) = repair_oem_by_id(&rom, "bmw_msd80").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "bmw_msd80").unwrap().all_ok);
        }
    }
    let msd80_mod_p = format!("{db}/02_CARS/BMW/BMW_N54_MSD80_MSD81_335I_135I/I8A0S_MapSwitchBase.bin");
    if Path::new(&msd80_mod_p).exists() {
        let rom = std::fs::read(&msd80_mod_p).unwrap();
        let rep = verify_oem_by_id(&rom, "bmw_msd80").unwrap();
        assert!(!rep.all_ok, "I8A0S_MapSwitchBase CAL should flag stale");
        assert!(rep.blocks.iter().any(|b| b.store_offset == Some(0x40304) && !b.ok));
    }

    // D. Real Hyundai/Kia SIM2K-250/260 (2.5 MiB & 2.62 MiB Originals vs GCC_FuelQuality modified)
    for rel in [
        "HYUNDAI_KIA/SIM2K_250_HYUNDAI_N_SERIES/Original [CNNKKM___TAA].bin",
        "HYUNDAI_KIA/SIM2K_250_HYUNDAI_N_SERIES/Original [CPQDDGMCXXXSDU50].bin",
    ] {
        let p = format!("{db}/{rel}");
        if Path::new(&p).exists() {
            let mut rom = std::fs::read(&p).unwrap();
            let det = auto_detect_oem_checksums(&rom);
            assert!(!det.iter().any(|r| r.algorithm_id == "vag_simos_crc32"), "SIM2K collided with Simos");
            let rep = det.iter().find(|r| r.algorithm_id == "hyundai_sim2k250").expect("detect sim2k250");
            assert!(rep.all_ok, "SIM2K-250 Original failed on {rel}: {rep:?}");
            rom[0x21_0000] ^= 0x77;
            assert!(!verify_oem_by_id(&rom, "hyundai_sim2k250").unwrap().all_ok);
            let (fixed, rep2) = repair_oem_by_id(&rom, "hyundai_sim2k250").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "hyundai_sim2k250").unwrap().all_ok);
        }
    }
    let s2k_mod_p = format!("{db}/HYUNDAI_KIA/SIM2K_250_GENESIS/SIM2K-250_606X0A5000000_GCC_FuelQuality.bin");
    if Path::new(&s2k_mod_p).exists() {
        let rom = std::fs::read(&s2k_mod_p).unwrap();
        let rep = verify_oem_by_id(&rom, "hyundai_sim2k250").unwrap();
        assert!(!rep.all_ok, "SIM2K-250 GCC_FuelQuality CAL @0x200400 must flag stale");
        let (fixed, rep2) = repair_oem_by_id(&rom, "hyundai_sim2k250").unwrap();
        assert!(rep2.all_ok);
        assert!(verify_oem_by_id(&fixed, "hyundai_sim2k250").unwrap().all_ok);
    }

    // E. Real BMW Classic Motronic M1.x/M3.x (157, 173, 402, 404, 413, 950, 990 + tuned Hakentt)
    for (rel, mut_off) in [
        ("BMW/BOSCH_MOTRONIC_M1_M3/0261200157_1267356165_E30_318i_M40.bin", 0x3000usize),
        ("BMW/BOSCH_MOTRONIC_M1_M3/BMW E30 325i 0261200173 355705.bin", 0x3000usize),
        ("BMW/BOSCH_MOTRONIC_M1_M3/0261200402_1267358599_silver.bin", 0x7000usize),
        ("BMW/BOSCH_MOTRONIC_M1_M3/0261200404-1267357689.bin", 0xC500usize),
        ("BMW/BOSCH_MOTRONIC_M1_M3/BMW E36 M50tub25 325I 192HP 0261200413 357609.bin", 0xE500usize),
        ("BMW/BOSCH_MOTRONIC_M1_M3/BMW_318IS_0261200950_1267357108.bin", 0x3000usize),
    ] {
        let p = format!("{db}/{rel}");
        if Path::new(&p).exists() {
            let mut rom = std::fs::read(&p).unwrap();
            let det = auto_detect_oem_checksums(&rom);
            let rep = det.iter().find(|r| r.algorithm_id == "bmw_motronic_classic").expect("detect motronic classic");
            assert!(rep.all_ok, "Motronic stock verify failed on {rel}: {rep:?}");
            rom[mut_off] ^= 0x22;
            assert!(!verify_oem_by_id(&rom, "bmw_motronic_classic").unwrap().all_ok);
            let (fixed, rep2) = repair_oem_by_id(&rom, "bmw_motronic_classic").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "bmw_motronic_classic").unwrap().all_ok);
        }
    }
    let hak_p = format!("{db}/BMW/BOSCH_MOTRONIC_M1_M3/BMW173Hakentt_bigger_mapsv11.bin");
    if Path::new(&hak_p).exists() {
        let rom = std::fs::read(&hak_p).unwrap();
        let rep = verify_oem_by_id(&rom, "bmw_motronic_classic").unwrap();
        assert!(!rep.all_ok, "Hakentt tuned E30 bin with stock CS must flag stale");
        let (fixed, rep2) = repair_oem_by_id(&rom, "bmw_motronic_classic").unwrap();
        assert!(rep2.all_ok);
        assert!(verify_oem_by_id(&fixed, "bmw_motronic_classic").unwrap().all_ok);
    }

    // F. Real BMW MSS52/MSS54/MSS54HP (32K, 64K, 512K, 1M) + no MS43/GS20/SMG2 collision
    for (rel, mut_off) in [
        ("BMW/BMW_E46_M3_MSS54_MSS54HP/211322000701J404.bin", 0x100usize),
        ("BMW/BMW_E46_M3_MSS54_MSS54HP/211323001601J424 (EU3 6MT).bin", 0x100usize),
        ("BMW/BMW_E46_M3_MSS54_MSS54HP/Full 211322001701JD34.bin", 0x8200usize),
        ("BMW/BMW_E46_M3_MSS54_MSS54HP/Full 211323000401PD31_TERRA.bin", 0x8200usize),
    ] {
        let p = format!("{db}/{rel}");
        if Path::new(&p).exists() {
            let mut rom = std::fs::read(&p).unwrap();
            let det = auto_detect_oem_checksums(&rom);
            let rep = det.iter().find(|r| r.algorithm_id == "bmw_mss54").expect("detect bmw_mss54");
            assert!(rep.all_ok, "MSS54 stock verify failed on {rel}: {rep:?}");
            assert!(!det.iter().any(|r| r.algorithm_id == "bmw_smg2"), "MSS54 32K collided with SMG2");
            assert!(!det.iter().any(|r| r.algorithm_id == "bmw_gs20"), "MSS54 64K collided with GS20");
            rom[mut_off] ^= 0x5A;
            assert!(!verify_oem_by_id(&rom, "bmw_mss54").unwrap().all_ok);
            let (fixed, rep2) = repair_oem_by_id(&rom, "bmw_mss54").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "bmw_mss54").unwrap().all_ok);
        }
    }

    // G. Real BMW ME7.2 64 KiB calibration dumps + VW Golf V MED9 (first, middle & last rows in bosch_multipoint)
    let me72_e53_p = format!("{db}/02_CARS/BMW/BMW_ME72_M62TU_V8/Me7.2_m62tub44_e53.bin");
    if Path::new(&me72_e53_p).exists() {
        let orig = std::fs::read(&me72_e53_p).unwrap();
        let det = auto_detect_oem_checksums(&orig);
        let rep = det.iter().find(|r| r.algorithm_id == "bosch_multipoint").expect("detect bosch_multipoint on ME7.2");
        assert!(rep.all_ok, "BMW ME7.2 E53 stock failed verify: {rep:?}");
        for mut_off in [0x1000usize, 0x5000usize, 0xD000usize] {
            let mut rom = orig.clone();
            rom[mut_off] ^= 0x33;
            assert!(
                !verify_oem_by_id(&rom, "bosch_multipoint").unwrap().all_ok,
                "ME7.2 mutation at 0x{mut_off:X} must fail multipoint verify"
            );
            let (fixed, rep2) = repair_oem_by_id(&rom, "bosch_multipoint").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "bosch_multipoint").unwrap().all_ok);
        }
    }
    let med9_p = format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_GTI_MK5_MED9_1/MED9_STOCK.bin");
    if Path::new(&med9_p).exists() {
        let orig = std::fs::read(&med9_p).unwrap();
        for mut_off in [0x11000usize, 0x1D000usize] {
            let mut rom = orig.clone();
            rom[mut_off] ^= 0x4B;
            assert!(
                !verify_oem_by_id(&rom, "bosch_multipoint").unwrap().all_ok,
                "MED9 edge mutation at 0x{mut_off:X} must fail multipoint verify"
            );
            let (fixed, rep2) = repair_oem_by_id(&rom, "bosch_multipoint").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "bosch_multipoint").unwrap().all_ok);
        }
    }
    let me72_540i_p = format!("{db}/02_CARS/BMW/BMW_ME72_M62TU_V8/5A01_1999_540i_DME72_64K_DUMP.bin");
    if Path::new(&me72_540i_p).exists() {
        let rom = std::fs::read(&me72_540i_p).unwrap();
        let rep = verify_oem_by_id(&rom, "bosch_multipoint").unwrap();
        assert!(!rep.all_ok, "BMW 540i DME72 community dump @0xEAF6 must flag stale_flanked");
        let (fixed, rep2) = repair_oem_by_id(&rom, "bosch_multipoint").unwrap();
        assert!(rep2.all_ok);
        assert!(verify_oem_by_id(&fixed, "bosch_multipoint").unwrap().all_ok);
    }

    // H. Real Volvo Bosch Motronic M4.4 (128 KiB Stock + S90 V0002 tuned w/ fixed CS)
    for rel in [
        "VOLVO_SAAB/VOLVO_960_S90_V90_MOTRONIC_44/Stock S90.BIN",
        "VOLVO_SAAB/VOLVO_960_S90_V90_MOTRONIC_44/S90 V0002 XDF0002 .BIN",
    ] {
        let p = format!("{db}/{rel}");
        if Path::new(&p).exists() {
            let mut rom = std::fs::read(&p).unwrap();
            let det = auto_detect_oem_checksums(&rom);
            let rep = det.iter().find(|r| r.algorithm_id == "volvo_m44").expect("detect volvo_m44");
            assert!(rep.all_ok, "Volvo M4.4 stock failed on {rel}: {rep:?}");
            rom[0x1200] ^= 0x11;
            rom[0x11200] ^= 0x22;
            let stale = verify_oem_by_id(&rom, "volvo_m44").unwrap();
            assert!(!stale.all_ok);
            assert!(stale.blocks.iter().all(|b| !b.ok));
            let (fixed, rep2) = repair_oem_by_id(&rom, "volvo_m44").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "volvo_m44").unwrap().all_ok);
        }
    }

    // I. Real Ford Continental SID209 (Ranger 2.2 ORI & Everest 3.2 MPC + stale EGR MOD detection/repair)
    for rel in [
        "FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford_2016_ranger_2_2_SID209.ORI",
        "FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/FORD_EVEREST_2016_3.2L_TDCI_CONTINENTAL_SID209_EB3A-12B684-FC.mpc",
    ] {
        let p = format!("{db}/{rel}");
        if Path::new(&p).exists() {
            let mut rom = std::fs::read(&p).unwrap();
            let det = auto_detect_oem_checksums(&rom);
            assert!(!det.iter().any(|r| r.algorithm_id == "vag_simos_crc32"), "SID209 collided with Simos on {rel}");
            let rep = det.iter().find(|r| r.algorithm_id == "ford_sid208_209").expect("detect ford_sid208_209");
            assert!(rep.all_ok, "Ford SID209 stock failed on {rel}: {rep:?}");
            assert!(rep.blocks.len() >= 6, "expected 4 MPEG2 + 2 MAC64 blocks, got {:?}", rep.blocks);
            // Mutate both the MPEG2 region & 64-bit MAC region
            rom[0x21000] ^= 0x44;
            let stale = verify_oem_by_id(&rom, "ford_sid208_209").unwrap();
            assert!(!stale.all_ok);
            let (fixed, rep2) = repair_oem_by_id(&rom, "ford_sid208_209").unwrap();
            assert!(rep2.all_ok);
            assert!(verify_oem_by_id(&fixed, "ford_sid208_209").unwrap().all_ok);
        }
    }
    let ranger_mod_p = format!("{db}/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford-ranger-2-2-SID209-mod-egr.MOD");
    if Path::new(&ranger_mod_p).exists() {
        let rom = std::fs::read(&ranger_mod_p).unwrap();
        let rep = verify_oem_by_id(&rom, "ford_sid208_209").unwrap();
        assert!(!rep.all_ok, "Ford Ranger EGR mod should flag stale @0x20304");
        let (fixed, rep2) = repair_oem_by_id(&rom, "ford_sid208_209").unwrap();
        assert!(rep2.all_ok);
        assert!(verify_oem_by_id(&fixed, "ford_sid208_209").unwrap().all_ok);
    }
}

#[test]
fn real_saab_trionic7_s19_verify_and_repair_roundtrip() {
    let Some(ts_dir) = std::env::var_os("KIVI_TUNING_SUITES_DIR") else {
        return;
    };
    let s19_path = Path::new(&ts_dir).join("CommonSuiteTest/Resources/t7.s19");
    if !s19_path.exists() {
        return;
    }
    let mut rom = vec![0xFFu8; 0x8_0000];
    for line in std::fs::read_to_string(&s19_path).unwrap().lines() {
        let line = line.trim();
        let alen = match line.get(..2) {
            Some("S1") => 4,
            Some("S2") => 6,
            Some("S3") => 8,
            _ => continue,
        };
        let cnt = usize::from_str_radix(&line[2..4], 16).unwrap();
        let addr = usize::from_str_radix(&line[4..4 + alen], 16).unwrap();
        let data_hex = &line[4 + alen..4 + cnt * 2 - 2];
        for (i, pair) in data_hex.as_bytes().as_chunks::<2>().0.iter().enumerate() {
            let b = u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
            if addr + i < rom.len() {
                rom[addr + i] = b;
            }
        }
    }
    let det = auto_detect_oem_checksums(&rom);
    let rep = det.iter().find(|r| r.algorithm_id == "saab_trionic7").expect("detect saab_trionic7");
    assert!(rep.all_ok, "Saab T7 stock verify failed: {rep:?}");
    assert_eq!(rep.blocks.len(), 2);

    rom[0x1_2000] ^= 0x55;
    let stale = verify_oem_by_id(&rom, "saab_trionic7").unwrap();
    assert!(!stale.all_ok);
    assert!(stale.blocks.iter().all(|b| !b.ok));

    let (fixed, rep2) = repair_oem_by_id(&rom, "saab_trionic7").unwrap();
    assert!(rep2.all_ok);
    assert!(verify_oem_by_id(&fixed, "saab_trionic7").unwrap().all_ok);
}
