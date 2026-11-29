use kivi_scanner::mcu_arch::{detect_mcu_arch, McuArch};

#[test]
fn detects_c166_mcs51_and_mcs96_architectures_from_opcodes() {
    // Synthetic C166 instruction stream: MOV DPP0, #0x204 (E6 00 04 02) + MOV R4, mem (F2 F4 10 00) repeated
    let mut c166_rom = vec![0xFFu8; 0x200];
    for off in (0..0x80).step_by(8) {
        c166_rom[off..off + 4].copy_from_slice(&[0xE6, 0x00, 0x04, 0x02]);
        c166_rom[off + 4..off + 8].copy_from_slice(&[0xF2, 0xF4, 0x10, 0x00]);
    }
    let det_c166 = detect_mcu_arch(&c166_rom);
    assert_eq!(det_c166.arch, McuArch::C166);
    assert!(det_c166.reference_count >= 16);

    // Synthetic MCS-51 (8051) stream: MOV DPTR, #0x0180 (90 01 80) + MOVX A,@DPTR (E0)
    let mut mcs51_rom = vec![0xFFu8; 0x200];
    for off in (0..0x80).step_by(4) {
        mcs51_rom[off..off + 4].copy_from_slice(&[0x90, 0x01, 0x80, 0xE0]);
    }
    let det_8051 = detect_mcu_arch(&mcs51_rom);
    assert_eq!(det_8051.arch, McuArch::Mcs51);
    assert!(det_8051.reference_count >= 16);

    // Synthetic MCS-96 stream: LD R10, #0x0140 (A1 40 01 10) + NOP (FD)
    let mut mcs96_rom = vec![0xFFu8; 0x200];
    for off in (0..0x80).step_by(5) {
        mcs96_rom[off..off + 5].copy_from_slice(&[0xA1, 0x40, 0x01, 0x10, 0xFD]);
    }
    let det_96 = detect_mcu_arch(&mcs96_rom);
    assert_eq!(det_96.arch, McuArch::Mcs96);
    assert!(det_96.reference_count >= 16);
}

#[test]
fn parses_ford_phf_container_via_kivi_formats() {
    let payload = vec![0xDE, 0xAD, 0xBE, 0xEF];
    let phf = kivi_core::phf::serialize_ford_phf_binary_records("FORD_CAL_HDR\n", &[(0x0002_0000, payload.clone())]);
    let parsed = kivi_formats::phf::parse_ford_phf(&phf).expect("parse phf via kivi-formats");
    assert_eq!(parsed.header_text.trim(), "FORD_CAL_HDR");
    assert_eq!(parsed.segments, vec![(0x0002_0000, payload)]);
}
