use kivi_scanner::code_xref::{analyze_code_xrefs, CpuArch};

#[test]
fn detects_m68k_lea_or_jsr_xrefs_cleanly() {
    let mut rom = vec![0xFFu8; 0x8000];
    for i in 0..24usize {
        let off = 0x200 + i * 6;
        rom[off..off + 2].copy_from_slice(&0x41F9u16.to_be_bytes()); // LEA abs.l -> A0
        rom[off + 2..off + 6].copy_from_slice(&0x0000_4200u32.to_be_bytes());
    }
    let rep = analyze_code_xrefs(&rom, &[(0x4000, 0x6000)]);
    assert_eq!(rep.arch, CpuArch::M68k);
    assert!(rep.has_target(0x4200), "expected M68k xref 0x4200 in {:?}", rep.target_offsets);
}

#[test]
fn detects_arm_cortex_thumb2_movw_movt_xrefs_cleanly() {
    let mut rom = vec![0xFFu8; 0x8000];
    // Encode 24 Thumb-2 MOVW R0, #0x4400 + MOVT R0, #0x0800 pairs -> 0x0800_4400
    // MOVW R0, #0x4400 (i=0, imm4=4, imm3=4, imm8=0x00, Rd=0): hw0=0xF244, hw1=0x4000
    // MOVT R0, #0x0800 (i=1, imm4=0, imm3=0, imm8=0x00, Rd=0): hw0=0xF6C0, hw1=0x0000
    for i in 0..24usize {
        let off = 0x200 + i * 8;
        rom[off..off + 2].copy_from_slice(&0xF244u16.to_le_bytes());
        rom[off + 2..off + 4].copy_from_slice(&0x4000u16.to_le_bytes());
        rom[off + 4..off + 6].copy_from_slice(&0xF6C0u16.to_le_bytes());
        rom[off + 6..off + 8].copy_from_slice(&0x0000u16.to_le_bytes());
    }
    // Wait: (0x0800_4400 - 0x0800_0000) == 0x4400 inside cal range (0x4000, 0x6000)
    let rep = analyze_code_xrefs(&rom, &[(0x4000, 0x6000)]);
    assert_eq!(rep.arch, CpuArch::ArmCortex);
    assert_eq!(rep.inferred_flash_base, 0x0800_0000);
    assert!(rep.has_target(0x4400), "expected ARM Cortex xref 0x4400 in {:?}", rep.target_offsets);
}
