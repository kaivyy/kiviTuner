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
