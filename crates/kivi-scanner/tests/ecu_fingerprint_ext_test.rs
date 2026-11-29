use kivi_scanner::coherence::{
    evaluate_coherence, CoherenceChecksumObservation, CoherenceStatus,
};
use kivi_scanner::ecu_fingerprint::identify_ecu_rom;
use kivi_scanner::mcu_arch::{detect_mcu_arch, McuArch};

fn rom_with_strings(size: usize, strings: &[&[u8]]) -> Vec<u8> {
    let mut rom = vec![0xFFu8; size];
    let mut cursor = 0x100usize;
    for s in strings {
        if cursor + s.len() < rom.len() {
            rom[cursor..cursor + s.len()].copy_from_slice(s);
            cursor += s.len() + 0x40;
        }
    }
    rom
}

fn swap_u16_pairs(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for chunk in bytes.chunks(2) {
        if chunk.len() == 2 {
            out.push(chunk[1]);
            out.push(chunk[0]);
        } else {
            out.push(chunk[0]);
        }
    }
    out
}

#[test]
fn identifies_extended_bosch_siemens_marelli_delphi_denso_and_hitachi_families() {
    let mut edc17 = vec![0xFFu8; 2 * 1024 * 1024];
    edc17[0x100..0x108].copy_from_slice(b"EDC17CP1");
    edc17[0x200..0x20A].copy_from_slice(b"0281016123");
    let fp = identify_ecu_rom(&edc17);
    assert_eq!(fp.manufacturer, "Bosch");
    assert!(fp.family.contains("EDC17"), "got {:?}", fp.family);

    let me7910 = rom_with_strings(1024 * 1024, &[b"ME7.9.10", b"0261S04012", b"1037391234"]);
    let fp = identify_ecu_rom(&me7910);
    assert_eq!(fp.manufacturer, "Bosch");
    assert!(fp.family.contains("ME7.9"), "got {:?}", fp.family);

    let ems2k = rom_with_strings(512 * 1024, &[b"EMS2K", b"S118012001L"]);
    let fp = identify_ecu_rom(&ems2k);
    assert!(fp.manufacturer.contains("Siemens"), "got {:?}", fp.manufacturer);
    assert!(fp.family.contains("EMS2000"), "got {:?}", fp.family);

    let ppd = rom_with_strings(2 * 1024 * 1024, &[b"PPD1.2", b"5WP45501AB"]);
    let fp = identify_ecu_rom(&ppd);
    assert!(fp.manufacturer.contains("Siemens"));
    assert!(fp.family.contains("PPD1"), "got {:?}", fp.family);

    let sid803 = rom_with_strings(2 * 1024 * 1024, &[b"SID803A", b"5WS40320C-T"]);
    let fp = identify_ecu_rom(&sid803);
    assert!(fp.manufacturer.contains("Siemens"));
    assert!(fp.family.contains("SID803"), "got {:?}", fp.family);

    let simtec = rom_with_strings(256 * 1024, &[b"SIMTEC56", b"5WK9071"]);
    let fp = identify_ecu_rom(&simtec);
    assert!(fp.manufacturer.contains("Siemens"));
    assert!(fp.family.contains("Simtec56"), "got {:?}", fp.family);

    // Byte-swapped Magneti Marelli IAW 4LV M68K image (384 KiB or 512 KiB)
    let swapped_tag = swap_u16_pairs(b"IAW4LV  036906034BH ");
    let mut iaw4lv = vec![0xFFu8; 512 * 1024];
    iaw4lv[0x8000..0x8000 + swapped_tag.len()].copy_from_slice(&swapped_tag);
    let fp = identify_ecu_rom(&iaw4lv);
    assert!(fp.manufacturer.contains("Marelli"), "got {:?}", fp.manufacturer);
    assert!(fp.family.contains("IAW 4LV"), "got {:?}", fp.family);

    let mjd = rom_with_strings(512 * 1024, &[b"MJD6JF", b"55195817"]);
    let fp = identify_ecu_rom(&mjd);
    assert!(fp.manufacturer.contains("Marelli"));
    assert!(fp.family.contains("MJD 6JF"), "got {:?}", fp.family);

    let multec_s = rom_with_strings(256 * 1024, &[b"DELCO0100", b"MULTEC S", b"12214869"]);
    let fp = identify_ecu_rom(&multec_s);
    assert!(fp.manufacturer.contains("Delphi"), "got {:?}", fp.manufacturer);
    assert!(fp.family.contains("Multec"), "got {:?}", fp.family);

    let denso_hc = rom_with_strings(256 * 1024, &[b"279700-1234", b"DENSO"]);
    let fp = identify_ecu_rom(&denso_hc);
    assert_eq!(fp.manufacturer, "Denso");
    assert!(fp.family.contains("HC16"), "got {:?}", fp.family);

    let hitachi = rom_with_strings(2 * 1024 * 1024, &[b"DEA030-210", b"23710-1KA0A"]);
    let fp = identify_ecu_rom(&hitachi);
    assert_eq!(fp.manufacturer, "Hitachi");
    assert!(fp.family.contains("SH72546"), "got {:?}", fp.family);

    let m155 = rom_with_strings(128 * 1024, &[b"M1.5.5", b"0261204948"]);
    let fp = identify_ecu_rom(&m155);
    assert_eq!(fp.manufacturer, "Bosch");
    assert!(fp.family.contains("M1.5.5"), "got {:?}", fp.family);

    let edc3 = rom_with_strings(256 * 1024, &[b"EDC1.3.1", b"0281001234"]);
    let fp = identify_ecu_rom(&edc3);
    assert_eq!(fp.manufacturer, "Bosch");
    assert!(fp.family.contains("EDC3"), "got {:?}", fp.family);

    let m5 = rom_with_strings(256 * 1024, &[b"M5.2", b"0261203667"]);
    let fp = identify_ecu_rom(&m5);
    assert_eq!(fp.manufacturer, "Bosch");
    assert!(fp.family.contains("M5"), "got {:?}", fp.family);

    let lh = rom_with_strings(64 * 1024, &[b"LH2.4", b"0280000951"]);
    let fp = identify_ecu_rom(&lh);
    assert_eq!(fp.manufacturer, "Bosch");
    assert!(fp.family.contains("LH-Jetronic"), "got {:?}", fp.family);

    let sid801 = rom_with_strings(512 * 1024, &[b"SID801", b"5WS40023H-T"]);
    let fp = identify_ecu_rom(&sid801);
    assert!(fp.manufacturer.contains("Siemens"), "got {:?}", fp.manufacturer);
    assert!(fp.family.contains("SID801"), "got {:?}", fp.family);

    let iaw1ap = rom_with_strings(128 * 1024, &[b"IAW 1AP.41"]);
    let fp = identify_ecu_rom(&iaw1ap);
    assert!(fp.manufacturer.contains("Marelli"));
    assert!(fp.family.contains("IAW 1AP"), "got {:?}", fp.family);
}

#[test]
fn coherence_cross_checks_identity_arch_and_checksums() {
    let denso_sh = rom_with_strings(1024 * 1024, &[b"DENSO", b"275800-8812"]);
    let fp = identify_ecu_rom(&denso_sh);
    let arch = kivi_scanner::mcu_arch::McuArchReport {
        arch: McuArch::SuperH,
        instruction_count: 120,
        reference_count: 32,
        dpp_inits: Vec::new(),
        confidence: 0.9,
    };
    let ok_cs = vec![CoherenceChecksumObservation {
        detector: "denso_sh705x".to_string(),
        family_hint: "Denso".to_string(),
        verified: true,
    }];
    let agree = evaluate_coherence(&fp, &arch, &ok_cs);
    assert_eq!(agree.status, CoherenceStatus::Agree);
    assert!(!agree.conflict);

    let conflict_arch = kivi_scanner::mcu_arch::McuArchReport {
        arch: McuArch::M68k,
        instruction_count: 120,
        reference_count: 32,
        dpp_inits: Vec::new(),
        confidence: 0.9,
    };
    let conflict = evaluate_coherence(&fp, &conflict_arch, &ok_cs);
    assert_eq!(conflict.status, CoherenceStatus::Conflict);
    assert!(conflict.conflict);

    let unknown_arch = detect_mcu_arch(&[0xFFu8; 64]);
    let stale_cs = vec![CoherenceChecksumObservation {
        detector: "denso_sh705x".to_string(),
        family_hint: "Denso".to_string(),
        verified: false,
    }];
    let stale = evaluate_coherence(&fp, &unknown_arch, &stale_cs);
    assert_eq!(stale.status, CoherenceStatus::Stale);
}
