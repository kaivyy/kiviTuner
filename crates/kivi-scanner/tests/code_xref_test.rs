use kivi_scanner::blind_v2::prefilter::calibration_ranges_v2_public;
use kivi_scanner::code_xref::{analyze_code_xrefs, CpuArch};

fn db_root() -> Option<std::path::PathBuf> {
    std::env::var_os("ECU_MASTER_DB")
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir())
}

fn encode_tricore_movha(reg: u32, hi16: u16) -> [u8; 4] {
    let w = (reg << 28) | ((hi16 as u32) << 12) | 0x091;
    w.to_le_bytes()
}

fn encode_tricore_lea_bol(dest: u32, base: u32, off16: i16) -> [u8; 4] {
    let u = off16 as u16 as u32;
    let hi6 = (u >> 10) & 0x3F;
    let mid4 = (u >> 6) & 0x0F;
    let lo6 = u & 0x3F;
    let w = (mid4 << 28) | (hi6 << 22) | (lo6 << 16) | (base << 12) | (dest << 8) | 0xD9;
    w.to_le_bytes()
}

fn encode_ppc_vle_elis(rd: u32, hi16: u16) -> [u8; 4] {
    let hi5 = ((hi16 as u32) >> 11) & 0x1F;
    let lo11 = (hi16 as u32) & 0x7FF;
    let w = (28u32 << 26) | (rd << 21) | (hi5 << 16) | (28u32 << 11) | lo11;
    w.to_be_bytes()
}

fn encode_ppc_vle_eor2i(rd: u32, lo16: u16) -> [u8; 4] {
    let hi5 = ((lo16 as u32) >> 11) & 0x1F;
    let lo11 = (lo16 as u32) & 0x7FF;
    let w = (28u32 << 26) | (rd << 21) | (hi5 << 16) | (24u32 << 11) | lo11;
    w.to_be_bytes()
}

#[test]
fn synthetic_tricore_ppc_vle_virtual_base_and_pointer_arrays() {
    // 1. Synthetic TriCore image with virtual base 0x8000_0000 and calibration at 0x8000..0xB000
    let mut tri_rom = vec![0xFFu8; 0x10000];
    // Code region 0x0200..0x1800 referencing 0x8000_8200 .. 0x8000_9000
    let mut off = 0x0200usize;
    for k in 0..32usize {
        let va = 0x8000_8200u32 + (k as u32) * 0x40;
        let hi = (va >> 16) as u16;
        let lo = (va & 0xFFFF) as i16;
        let (eff_hi, eff_lo) = if lo < 0 { (hi.wrapping_add(1), lo) } else { (hi, lo) };
        tri_rom[off..off + 4].copy_from_slice(&encode_tricore_movha(4, eff_hi));
        tri_rom[off + 4..off + 8].copy_from_slice(&encode_tricore_lea_bol(4, 4, eff_lo));
        off += 8;
    }
    // Add virtual constant-stride pointer array at 0x0600 -> 0x8000_9000, stride 0x100
    for k in 0..4u32 {
        let va = 0x8000_9000u32 + k * 0x100;
        tri_rom[0x0600 + (k as usize) * 4..0x0600 + (k as usize) * 4 + 4]
            .copy_from_slice(&va.to_le_bytes());
    }
    // Populate smooth calibration bytes in 0x8000..0xB000
    for i in 0..0x1800usize {
        let v = ((i % 64) * 32) as u16;
        tri_rom[0x8000 + i * 2..0x8000 + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }

    let rep = analyze_code_xrefs(&tri_rom, &[(0x8000, 0xB000)]);
    assert_eq!(rep.arch, CpuArch::Tricore);
    assert_eq!(rep.inferred_flash_base, 0x8000_0000);
    assert!(rep.has_target(0x8200), "expected target 0x8200 in {:?}", rep.target_offsets);
    assert!(
        rep.virtual_pointer_arrays
            .iter()
            .any(|&(t, stride, le)| t == 0x9000 && stride == 0x100 && le),
        "expected virtual pointer array at 0x9000 stride 0x100, got {:?}",
        rep.virtual_pointer_arrays
    );

    // 2. Synthetic PowerPC VLE image with flash base 0x0100_0000
    let mut vle_rom = vec![0xFFu8; 0x10000];
    let mut voff = 0x0200usize;
    for k in 0..24usize {
        let va = 0x0100_9000u32 + (k as u32) * 0x80;
        let hi = (va >> 16) as u16;
        let lo = (va & 0xFFFF) as u16;
        vle_rom[voff..voff + 4].copy_from_slice(&encode_ppc_vle_elis(5, hi));
        vle_rom[voff + 4..voff + 8].copy_from_slice(&encode_ppc_vle_eor2i(5, lo));
        voff += 8;
    }
    let rep_vle = analyze_code_xrefs(&vle_rom, &[(0x9000, 0xB000)]);
    assert_eq!(rep_vle.arch, CpuArch::PowerPcVle);
    assert_eq!(rep_vle.inferred_flash_base, 0x0100_0000);
    assert!(rep_vle.has_target(0x9000));

    // 3. Calibration-only / pure smooth dump must safely report CpuArch::None
    let cal_only: Vec<u8> = (0..0x20000).map(|i| ((i / 8) & 0x7F) as u8).collect();
    let rep_none = analyze_code_xrefs(&cal_only, &[(0, 0x20000)]);
    assert_eq!(rep_none.arch, CpuArch::None);
}

#[test]
fn real_ecu_corpus_cpu_architecture_classification_and_timing() {
    let Some(db) = db_root() else {
        return;
    };
    let cases: &[(&str, &str, CpuArch)] = &[
        (
            "Honda_CBR250RR_SH",
            "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/CBR250RR-38770-K64-ND1_BIN.bin",
            CpuArch::SuperH,
        ),
        (
            "BMW_B58_Gen1_PPC_VLE",
            "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/BMW_B58_3.0T_BOSCH_MG1CS003_10SW002828_iRom_original.bin",
            CpuArch::PowerPcVle,
        ),
        (
            "BMW_S58_TriCore",
            "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64144606_original.bin",
            CpuArch::Tricore,
        ),
        (
            "Toyota_Yaris_V850",
            "02_CARS/TOYOTA_DAIHATSU/YARIS_VIOS_1NZ_2NR/89663-52D30.bin",
            CpuArch::Rh850V850,
        ),
        (
            "Volvo_ME7_C166",
            "02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/50WRHJ-23WRA.bin",
            CpuArch::C166,
        ),
        (
            "Audi_RS3_MED17_CalOnly",
            "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_RS3_TTRS_MED17_2_5TFSI_DAZA/MED17_1_62_8S0907404L_0001_STOCK.bin",
            CpuArch::None,
        ),
        (
            "Yamaha_MT15_CalOnly",
            "01_MOTORCYCLES/YAMAHA/NAKED_VIXION_MT15/MT_15_BHM0.bin",
            CpuArch::None,
        ),
    ];

    for &(label, rel, expected) in cases {
        let p = db.join(rel);
        if !p.exists() {
            continue;
        }
        let rom = std::fs::read(&p).unwrap();
        let cal = calibration_ranges_v2_public(&rom);
        let rep = analyze_code_xrefs(&rom, &cal);
        eprintln!(
            "XREF {label}: arch={:?} pairs={} base=0x{:08X} xrefs={} vptrs={} in {}ms",
            rep.arch,
            rep.confidence_pairs,
            rep.inferred_flash_base,
            rep.target_offsets.len(),
            rep.virtual_pointer_arrays.len(),
            rep.elapsed_ms
        );
        assert_eq!(rep.arch, expected, "unexpected arch on {label}: {rep:?}");
        if label == "BMW_B58_Gen1_PPC_VLE" {
            assert_eq!(rep.inferred_flash_base, 0x08FC_0000);
            assert!(
                rep.firmware_blocks
                    .iter()
                    .any(|b| b.family == "Bosch MG1/MD1" && !b.little_endian),
                "expected Bosch MG1 PowerPC BE firmware blocks in Mini-Ghidra report"
            );
            assert!(
                !rep.rsa_signature_ranges.is_empty(),
                "expected FEEDAFFE RSA signature zone in Mini-Ghidra report"
            );
        }
    }
}

#[test]
fn mini_ghidra_extracts_mg1_mss60_sid803_and_classifies_rsa_trailer_regions() {
    use kivi_scanner::blind_v2::prefilter::classify_rom_blocks_v2;
    use kivi_scanner::code_xref::FirmwareBlockRole;
    use kivi_scanner::rom_memory_map::{analyze_rom_memory_map, RomRegionKind};

    // 1. Synthetic Bosch MG1 PowerPC BE container with custom 0x08FC0000 flash base & FEEDAFFE RSA trailer
    let mut mg1 = vec![0xFFu8; 0x2_0000];
    let rec = 0x1_0150usize;
    mg1[rec..rec + 4].copy_from_slice(&0x08FD_0100u32.to_be_bytes());
    mg1[rec + 4..rec + 8].copy_from_slice(&0x08FD_7FF7u32.to_be_bytes());
    mg1[rec + 8..rec + 12].copy_from_slice(&0x0009_0002u32.to_be_bytes());
    mg1[rec + 12..rec + 16].copy_from_slice(&0x08FD_7FF8u32.to_be_bytes());
    mg1[0x1_7FF4..0x1_7FF8].copy_from_slice(&0x1234_5678u32.to_be_bytes());
    mg1[0x0_8000..0x0_80FC].copy_from_slice(&vec![0xA5u8; 0xFC]);
    mg1[0x0_80FC..0x0_8100].copy_from_slice(&[0xFE, 0xED, 0xAF, 0xFE]);

    let cal = classify_rom_blocks_v2(&mg1, 512)
        .into_iter()
        .filter(|b| !b.should_prune)
        .map(|b| (b.offset, b.offset + b.size))
        .collect::<Vec<_>>();
    let xref = analyze_code_xrefs(&mg1, &cal);
    assert_eq!(xref.inferred_flash_base, 0x08FC_0000);
    assert!(xref
        .firmware_blocks
        .iter()
        .any(|b| b.family == "Bosch MG1/MD1" && b.file_start == 0x1_0100 && !b.little_endian));
    assert!(xref
        .rsa_signature_ranges
        .iter()
        .any(|(s, e, desc)| desc.contains("FEEDAFFE") && *s <= 0x80FC && *e >= 0x80FF));

    let mem_map = analyze_rom_memory_map(&mg1, &[]);
    assert!(mem_map
        .blocks
        .iter()
        .any(|c| c.offset <= 0x8000 && c.offset + c.size > 0x8000 && c.kind == RomRegionKind::TrailerChecksum));

    // 2. Synthetic Siemens MSS60 container (5A5A5A5A 33333333)
    let mut mss60 = vec![0xFFu8; 0x3_0000];
    mss60[0..8].copy_from_slice(&[0x5A, 0x5A, 0x5A, 0x5A, 0x33, 0x33, 0x33, 0x33]);
    mss60[0x1C0..0x1C4].copy_from_slice(&1u32.to_be_bytes());
    mss60[0x1C4..0x1C8].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    mss60[0x1C8..0x1CC].copy_from_slice(&0x0002_FFFFu32.to_be_bytes());
    let xref_mss = analyze_code_xrefs(&mss60, &[]);
    assert_eq!(xref_mss.inferred_flash_base, 0x0001_0000);
    assert!(xref_mss
        .firmware_blocks
        .iter()
        .any(|b| b.family == "Siemens MSS60" && b.role == FirmwareBlockRole::Boot));
    assert!(!xref_mss.rsa_signature_ranges.is_empty());

    // 3. Synthetic Keihin 4xAA trailer marker
    let mut keihin = vec![0xFFu8; 0x4_0000];
    keihin[0x3_FFFC..0x4_0000].copy_from_slice(&[0xAA, 0xAA, 0xAA, 0xAA]);
    let xref_k = analyze_code_xrefs(&keihin, &[]);
    assert!(xref_k
        .firmware_blocks
        .iter()
        .any(|b| b.family == "Honda Keihin" && b.role == FirmwareBlockRole::TrailerChecksum));
}
