use kivi_scanner::mcu_arch::{detect_mcu_arch, McuArch};

fn make_cortex_m_firmware() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 4096];
    // Vector table @ 0x0000: SP = 0x2000_8000, Reset = 0x0800_0101 (Thumb bit set), NMI/HF = 0x0800_0201
    let vectors: [u32; 8] = [
        0x2000_8000,
        0x0800_0101,
        0x0800_0201,
        0x0800_0201,
        0x0800_0201,
        0x0800_0201,
        0x0800_0201,
        0x0800_0201,
    ];
    for (i, w) in vectors.iter().enumerate() {
        rom[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    // Thumb-2 prologues + BX LR + peripheral MMIO pointers in 0x4000_xxxx / 0xE000_Exxx
    for k in 0..24 {
        let off = 0x100 + k * 16;
        rom[off..off + 2].copy_from_slice(&0xB510u16.to_le_bytes()); // PUSH {R4, LR}
        rom[off + 2..off + 4].copy_from_slice(&0x4802u16.to_le_bytes()); // LDR R0, [PC+8]
        rom[off + 4..off + 6].copy_from_slice(&0x4770u16.to_le_bytes()); // BX LR
        rom[off + 8..off + 12].copy_from_slice(&(0x4001_0000u32 + (k as u32) * 4).to_le_bytes());
        rom[off + 12..off + 16].copy_from_slice(&(0xE000_E100u32 + (k as u32) * 4).to_le_bytes());
    }
    rom
}

fn make_cortex_r_firmware() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 4096];
    // 8 ARM exception vector slots with B instructions (0xEA0000xx LE)
    for i in 0..8usize {
        let instr = 0xEA00_0040u32 + (i as u32) * 4;
        rom[i * 4..i * 4 + 4].copy_from_slice(&instr.to_le_bytes());
    }
    // ARM32 prologues STMFD SP!, {R4-R7, LR} (0xE92D40F0) and BX LR (0xE12FFF1E)
    for k in 0..20 {
        let off = 0x120 + k * 16;
        rom[off..off + 4].copy_from_slice(&0xE92D_40F0u32.to_le_bytes());
        rom[off + 4..off + 8].copy_from_slice(&0xE59F_0010u32.to_le_bytes());
        rom[off + 8..off + 12].copy_from_slice(&0xE12F_FF1Eu32.to_le_bytes());
        rom[off + 12..off + 16].copy_from_slice(&0xFFF7_FC00u32.to_le_bytes());
    }
    rom
}

fn make_superh_firmware() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 4096];
    // SH705x BE32 vector table: Reset PC @0x00 = 0x0000_0200, SP @0x04 = 0xFFFF_F000
    rom[0..4].copy_from_slice(&0x0000_0200u32.to_be_bytes());
    rom[4..8].copy_from_slice(&0xFFFF_F000u32.to_be_bytes());
    rom[8..12].copy_from_slice(&0x0000_0240u32.to_be_bytes());
    rom[12..16].copy_from_slice(&0xFFFF_F000u32.to_be_bytes());
    for k in 0..24 {
        let off = 0x200 + k * 16;
        rom[off..off + 2].copy_from_slice(&0x4F22u16.to_be_bytes()); // STS.L PR,@-R15
        rom[off + 2..off + 4].copy_from_slice(&0xD002u16.to_be_bytes()); // MOV.L @(disp,PC),R0
        rom[off + 4..off + 6].copy_from_slice(&0x4F26u16.to_be_bytes()); // LDS.L @R15+,PR
        rom[off + 6..off + 8].copy_from_slice(&0x000Bu16.to_be_bytes()); // RTS
        rom[off + 8..off + 10].copy_from_slice(&0x0009u16.to_be_bytes()); // NOP
        rom[off + 12..off + 16].copy_from_slice(&(0xFFFF_E000u32 + (k as u32) * 4).to_be_bytes());
    }
    rom
}

fn make_tricore_firmware() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 4096];
    // Boot Mode Header / PFlash code pointers (0x8000_xxxx) + TriCore RET (0x00 0x90) & MOVH.A / LEA / CALL32
    rom[0..4].copy_from_slice(&0x8000_0100u32.to_le_bytes());
    rom[4..8].copy_from_slice(&0x0059_B359u32.to_le_bytes()); // BMHD ID B359 0059 LE halfwords
    for k in 0..24 {
        let off = 0x100 + k * 16;
        rom[off..off + 4].copy_from_slice(&0x0000_8091u32.to_le_bytes()); // MOVH.A a15, 0x8000
        rom[off + 4..off + 8].copy_from_slice(&0x0010_006Du32.to_le_bytes()); // CALL32
        rom[off + 8..off + 12].copy_from_slice(&(0x8004_0000u32 + (k as u32) * 8).to_le_bytes());
        rom[off + 12..off + 14].copy_from_slice(&[0x00, 0x90]); // RET
        rom[off + 14..off + 16].copy_from_slice(&[0x00, 0x00]);
    }
    rom
}

fn make_m68k_firmware() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 4096];
    // M68K BE Reset vector: SSP @0x00 = 0x00FF_FE00, PC @0x04 = 0x0000_0200
    rom[0..4].copy_from_slice(&0x00FF_FE00u32.to_be_bytes());
    rom[4..8].copy_from_slice(&0x0000_0200u32.to_be_bytes());
    rom[8..12].copy_from_slice(&0x0000_0300u32.to_be_bytes());
    for k in 0..24 {
        let off = 0x200 + k * 16;
        rom[off..off + 2].copy_from_slice(&0x4E56u16.to_be_bytes()); // LINK A6,#-4
        rom[off + 2..off + 4].copy_from_slice(&0xFFFCu16.to_be_bytes());
        rom[off + 4..off + 6].copy_from_slice(&0x48E7u16.to_be_bytes()); // MOVEM.L
        rom[off + 6..off + 8].copy_from_slice(&0x3F3Eu16.to_be_bytes());
        rom[off + 8..off + 10].copy_from_slice(&0x4E5Eu16.to_be_bytes()); // UNLK A6
        rom[off + 10..off + 12].copy_from_slice(&0x4E75u16.to_be_bytes()); // RTS
    }
    rom
}

#[test]
fn detects_cortex_m_cortex_r_superh_tricore_and_m68k_architectures() {
    let cm = detect_mcu_arch(&make_cortex_m_firmware());
    assert_eq!(cm.arch, McuArch::ArmCortexM, "expected ArmCortexM: {cm:?}");

    let cr = detect_mcu_arch(&make_cortex_r_firmware());
    assert_eq!(cr.arch, McuArch::ArmCortexR, "expected ArmCortexR: {cr:?}");

    let sh = detect_mcu_arch(&make_superh_firmware());
    assert_eq!(sh.arch, McuArch::SuperH, "expected SuperH: {sh:?}");

    let tc = detect_mcu_arch(&make_tricore_firmware());
    assert_eq!(tc.arch, McuArch::TriCore, "expected TriCore: {tc:?}");

    let m68 = detect_mcu_arch(&make_m68k_firmware());
    assert_eq!(m68.arch, McuArch::M68k, "expected M68k: {m68:?}");
}
