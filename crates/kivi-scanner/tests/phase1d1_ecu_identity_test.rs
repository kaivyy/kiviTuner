use kivi_scanner::coherence::evaluate_coherence;
use kivi_scanner::ecu_families_ext::identify_extended_ecu_family;
use kivi_scanner::ecu_fingerprint::{identify_ecu_rom, EcuIdentityStatus};
use kivi_scanner::mcu_arch::{detect_mcu_arch, McuArch};

fn optional_env_dir(name: &str) -> Option<std::path::PathBuf> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
}

#[test]
fn full_rom_scan_discovers_identity_past_5000_ascii_runs() {
    // Construct a 4 MiB ROM with > 5,200 filler printable ASCII runs before the actual ECU identity string.
    let mut rom = vec![0xFFu8; 4 * 1024 * 1024];
    for i in 0..5200usize {
        let off = 0x100 + i * 16;
        rom[off..off + 6].copy_from_slice(b"FILLER");
    }
    let late_off = 0x100 + 5300 * 16;
    rom[late_off..late_off + 8].copy_from_slice(b"EDC17CP1");
    rom[late_off + 16..late_off + 26].copy_from_slice(b"0281016789");

    let fp = identify_ecu_rom(&rom);
    assert_eq!(fp.manufacturer, "Bosch", "expected Bosch EDC17 past 5000 runs, got {fp:?}");
    assert!(fp.family.contains("EDC17"), "got {:?}", fp.family);
    assert!(
        fp.hw_numbers.iter().any(|h| h == "0281016789"),
        "expected late HW number, got {:?}",
        fp.hw_numbers
    );

    // Same full-ROM check via identify_extended_ecu_family directly.
    let mut ext_rom = vec![0xFFu8; 4 * 1024 * 1024];
    for i in 0..5200usize {
        let off = 0x100 + i * 16;
        ext_rom[off..off + 6].copy_from_slice(b"FILLER");
    }
    let ext_late = 0x100 + 5300 * 16;
    ext_rom[ext_late..ext_late + 7].copy_from_slice(b"SID803A");
    let ext = identify_extended_ecu_family(&ext_rom).expect("late extended signature found");
    assert!(ext.family.contains("SID803"));
}

#[test]
fn rejects_false_positive_substrings_such_as_arbitrary_0110_and_midword_tokens() {
    // F-03: Arbitrary "0110" in 512 KiB and 32 KiB ROMs MUST NOT identify as BMW MS42.
    for size in [512 * 1024usize, 32 * 1024usize] {
        let mut rom = vec![0xFFu8; size];
        rom[0x100..0x108].copy_from_slice(b"0110ABCD");
        rom[0x200..0x20B].copy_from_slice(b"FOO0110BARX");
        let fp = identify_ecu_rom(&rom);
        assert_eq!(fp.manufacturer, "Unknown", "0110 false-positive on size={size}: {fp:?}");
        assert_ne!(fp.family, "BMW MS42");
        assert_eq!(fp.identity_status, EcuIdentityStatus::Unknown);
    }

    // Valid Siemens MS42 calibration format (01100AD / MS42) MUST still identify.
    let mut ms42 = vec![0xFFu8; 512 * 1024];
    ms42[0x100..0x10C].copy_from_slice(b"01100AD01000");
    let ms42_fp = identify_ecu_rom(&ms42);
    assert_eq!(ms42_fp.family, "BMW MS42", "valid MS42 must still match: {ms42_fp:?}");
    assert_eq!(ms42_fp.identity_status, EcuIdentityStatus::Confirmed);

    // Mid-word/ambiguous extended tokens ("GAME99", "XM3.1Z", bare 4-digit "0281") must stay Unknown.
    let mut noise = vec![0xFFu8; 512 * 1024];
    noise[0x100..0x106].copy_from_slice(b"GAME99");
    noise[0x200..0x206].copy_from_slice(b"XM3.1Z");
    noise[0x300..0x308].copy_from_slice(b"0281TEXT");
    let noise_fp = identify_ecu_rom(&noise);
    assert_eq!(noise_fp.manufacturer, "Unknown", "noise matched incorrectly: {noise_fp:?}");
    assert_eq!(noise_fp.identity_status, EcuIdentityStatus::Unknown);
}

#[test]
fn detects_contradictory_multi_oem_signals_as_conflict_distinct_from_unknown() {
    let mut conflict_rom = vec![0xFFu8; 512 * 1024];
    conflict_rom[0x100..0x108].copy_from_slice(b"EDC17CP1");
    conflict_rom[0x200..0x20A].copy_from_slice(b"0281016123");
    conflict_rom[0x300..0x304].copy_from_slice(b"MS43");
    conflict_rom[0x310..0x31A].copy_from_slice(b"4300690001");

    let fp = identify_ecu_rom(&conflict_rom);
    assert_eq!(fp.identity_status, EcuIdentityStatus::Conflict, "expected Conflict: {fp:?}");
    assert!(!fp.conflicts.is_empty(), "expected non-empty conflict details: {fp:?}");
    assert!(fp.confidence <= 0.50);
}

#[test]
fn isolates_suzuki_rh850_32990_from_embedded_32920_platform_strings() {
    let mut synth = vec![0xFFu8; 0x20_0000];
    synth[0x10_0000..0x10_0010].copy_from_slice(b"32990-48L2*00000");
    synth[0x10_0040..0x10_004A].copy_from_slice(b"32920-48L2");
    synth[0x10_0080..0x10_008B].copy_from_slice(b"ECM-010L0-0");

    let fp = identify_ecu_rom(&synth);
    assert_eq!(fp.family, "Suzuki Denso RH850");
    assert_eq!(fp.identity_status, EcuIdentityStatus::Confirmed);
    assert!(fp.conflicts.is_empty(), "32920 inside 32990 is normal, not conflict: {fp:?}");
    assert!(fp.part_numbers.iter().all(|p| p.starts_with("32990")), "{:?}", fp.part_numbers);
    assert!(fp.part_numbers.iter().any(|p| p == "32990-48L2*"));
    assert!(
        fp.secondary_part_numbers.iter().any(|p| p.starts_with("32920")),
        "32920 should be isolated to secondary_part_numbers: {:?}",
        fp.secondary_part_numbers
    );
    let arch = detect_mcu_arch(&synth);
    assert_eq!(arch.arch, McuArch::Rh850);
    let coh = evaluate_coherence(&fp, &arch, &[]);
    assert!(!coh.conflict);

    if let Some(ecu_db_dir) = optional_env_dir("ECU_MASTER_DB") {
        let real_eu = ecu_db_dir.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin");
        if real_eu.exists() {
        let bytes = std::fs::read(real_eu).unwrap();
        let rfp = identify_ecu_rom(&bytes);
        assert_eq!(rfp.family, "Suzuki Denso RH850", "{rfp:?}");
        assert_eq!(rfp.identity_status, EcuIdentityStatus::Confirmed, "{rfp:?}");
        assert!(rfp.conflicts.is_empty(), "{rfp:?}");
        assert!(rfp.part_numbers.iter().any(|p| p.starts_with("32990-48L2")), "{rfp:?}");
        assert!(
            !rfp.part_numbers.iter().any(|p| p.starts_with("32920")),
            "32920 leaked into primary part_numbers: {:?}",
            rfp.part_numbers
        );
            assert!(
                rfp.secondary_part_numbers.iter().any(|p| p.starts_with("32920")),
                "{:?}",
                rfp.secondary_part_numbers
            );
        }
    }
}

#[test]
fn identifies_honda_shindengen_rh850_v850_and_keihin_fixtures() {
    // Synthetic Shindengen RH850 & V850 & Keihin K61 images always execute even without external disk corpus.
    let mut rh850 = vec![0xFFu8; 256 * 1024];
    rh850[0x100..0x112].copy_from_slice(b"SH850T01R100_PV103");
    rh850[0x1000..0x1007].copy_from_slice(&[0x11, 0x12, 0x13, 0x14, 0x15, 0x15, 0x17]);
    let n_rh = rh850.len();
    rh850[n_rh - 4..n_rh].copy_from_slice(&[0x5A, 0x5A, 0x5A, 0x5A]);
    let fp_rh = identify_ecu_rom(&rh850);
    assert_eq!(fp_rh.manufacturer, "Shindengen");
    assert!(fp_rh.family.contains("RH850"), "{fp_rh:?}");
    assert_eq!(fp_rh.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(detect_mcu_arch(&rh850).arch, McuArch::Rh850);

    let mut v850 = vec![0xFFu8; 384 * 1024];
    v850[0x100..0x112].copy_from_slice(b"SV850T06C121RV101 ");
    v850[0x1000..0x1007].copy_from_slice(&[0x11, 0x12, 0x13, 0x14, 0x15, 0x15, 0x17]);
    let n_v = v850.len();
    v850[n_v - 4..n_v].copy_from_slice(&[0x5A, 0x5A, 0x5A, 0x5A]);
    let fp_v = identify_ecu_rom(&v850);
    assert_eq!(fp_v.manufacturer, "Shindengen");
    assert!(fp_v.family.contains("V850"), "{fp_v:?}");
    assert_eq!(fp_v.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(detect_mcu_arch(&v850).arch, McuArch::V850);

    let mut k61 = vec![0xFFu8; 256 * 1024];
    k61[0..4].copy_from_slice(&[0x00, 0x5A, 0x00, 0x5A]);
    k61[0x3D16C..0x3D174].copy_from_slice(b"K61A601 ");
    let csum = 0u8.wrapping_sub(k61.iter().enumerate().filter(|&(i, _)| i != 0x3FFF8).fold(0u8, |a, (_, &b)| a.wrapping_add(b)));
    k61[0x3FFF8] = csum;
    let fp_k61 = identify_ecu_rom(&k61);
    assert_eq!(fp_k61.manufacturer, "Keihin", "{fp_k61:?}");
    assert!(fp_k61.cal_ids.iter().any(|c| c == "K61A601"), "{fp_k61:?}");

    // Validate all 7 real Analist Pro V5 Honda ROM fixtures when present.
    if let Some(ap_dir) = optional_env_dir("ANALIST_PRO_DIR") {
        let expected: &[(&str, &str, &str, McuArch)] = &[
            ("_3D_Chart_Graph.BEAT KIA-30400-N01.bin", "Shindengen", "RH850", McuArch::Rh850),
            ("_3D_Chart_Graph.BEAT KIA-30400-N11.bin", "Shindengen", "RH850", McuArch::Rh850),
            ("_3D_Chart_Graph.BEAT KIA-30400-N12.bin", "Shindengen", "RH850", McuArch::Rh850),
            ("_3D_Chart_Graph.BEAT POP K61-601.bin", "Keihin", "Keihin", McuArch::Unknown),
            ("_3D_Chart_Graph.PCX 150 - K97G-N01.bin", "Shindengen", "V850", McuArch::V850),
            ("_3D_Chart_Graph.PCX 150 - K97G-N31.bin", "Shindengen", "V850", McuArch::V850),
            ("_3D_Chart_Graph.VARIO 125 K60R-B71.bin", "Shindengen", "V850", McuArch::V850),
        ];
        for &(fname, exp_mfr, exp_fam, exp_arch) in expected {
            let p = ap_dir.join(fname);
            let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("read {p:?}: {e}"));
            let fp = identify_ecu_rom(&bytes);
            assert_eq!(fp.manufacturer, exp_mfr, "fixture {fname}: {fp:?}");
            assert!(fp.family.contains(exp_fam), "fixture {fname}: {fp:?}");
            assert_eq!(fp.identity_status, EcuIdentityStatus::Confirmed, "fixture {fname}: {fp:?}");
            if exp_arch != McuArch::Unknown {
                assert_eq!(detect_mcu_arch(&bytes).arch, exp_arch, "fixture {fname}");
            } else {
                assert!(fp.cal_ids.iter().any(|c| c == "K61A601"), "fixture {fname}: {fp:?}");
            }
        }
    }
}
