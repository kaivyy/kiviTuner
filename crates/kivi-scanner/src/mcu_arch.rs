//! Legacy ECU microcontroller instruction-walker & address-reference detector
//! covering Infineon C166, Intel MCS-51 (8051), and Intel MCS-96 (8096/80196).
//!
//! Opcode length tables and direct-memory reference extractors adapted from
//! `openremap-core` (`openremap/_rs/src/arch/{c166,mcs51,mcs96}.rs`), licensed
//! under the MIT License (Copyright (c) 2026 v-arapidis).
//! Adapted to pure offline Rust slices with strict bounds checking and zero
//! runtime panics.

use serde::{Deserialize, Serialize};

/// Identified legacy automotive MCU instruction set family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McuArch {
    C166,
    Mcs51,
    Mcs96,
    ArmCortexM,
    ArmCortexR,
    SuperH,
    TriCore,
    M68k,
    Rh850,
    V850,
    Unknown,
}

/// Summary report emitted by [`detect_mcu_arch`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McuArchReport {
    pub arch: McuArch,
    pub instruction_count: u32,
    pub reference_count: usize,
    pub dpp_inits: Vec<(u8, u16)>,
    pub confidence: f32,
}

/// Collects active (non-erased) `[start, end)` byte ranges inside `rom` so
/// long repeated `0xFF` or `0x00` padding gaps do not desynchronize variable-length opcode walks.
fn active_code_regions(rom: &[u8], cap_bytes: usize) -> Vec<(usize, usize)> {
    let limit = rom.len().min(cap_bytes);
    let mut regions = Vec::new();
    let mut i = 0usize;
    let mut reg_start: Option<usize> = None;
    let mut fill_byte: Option<u8> = None;
    let mut fill_run = 0usize;
    while i < limit {
        let b = rom[i];
        if b == 0xFF || b == 0x00 {
            if fill_byte == Some(b) {
                fill_run += 1;
            } else {
                fill_byte = Some(b);
                fill_run = 1;
                if reg_start.is_none() {
                    reg_start = Some(i);
                }
            }
            if fill_run >= 16 {
                if let Some(s) = reg_start.take() {
                    let e = i + 1 - fill_run;
                    if e > s {
                        regions.push((s, e));
                    }
                }
            }
        } else {
            fill_byte = None;
            fill_run = 0;
            if reg_start.is_none() {
                reg_start = Some(i);
            }
        }
        i += 1;
    }
    if let Some(s) = reg_start {
        let trailing_fill = if fill_run >= 16 { fill_run } else { 0 };
        let e = limit.saturating_sub(trailing_fill);
        if e > s {
            regions.push((s, e));
        }
    }
    regions
}

fn c166_insn_size(b0: u8) -> usize {
    if b0 & 0x0F == 0x0D {
        return 2;
    }
    match b0 {
        0x02 | 0x03 | 0x04 | 0x05 | 0x06 | 0x07 | 0x0A | 0x12 | 0x13 | 0x14 | 0x15 | 0x16
        | 0x17 | 0x1A | 0x22 | 0x23 | 0x24 | 0x25 | 0x26 | 0x27 | 0x2A | 0x32 | 0x33 | 0x34
        | 0x35 | 0x36 | 0x37 | 0x3A | 0x42 | 0x43 | 0x46 | 0x47 | 0x4A | 0x52 | 0x53 | 0x54
        | 0x55 | 0x56 | 0x57 | 0x5A | 0x62 | 0x63 | 0x64 | 0x65 | 0x66 | 0x67 | 0x6A | 0x72
        | 0x73 | 0x74 | 0x75 | 0x76 | 0x77 | 0x7A | 0x82 | 0x84 | 0x85 | 0x86 | 0x87 | 0x8A
        | 0x92 | 0x94 | 0x96 | 0x97 | 0x9A | 0xA2 | 0xA4 | 0xA5 | 0xA6 | 0xA7 | 0xAA | 0xB2
        | 0xB4 | 0xB5 | 0xB6 | 0xB7 | 0xBA | 0xC2 | 0xC4 | 0xC5 | 0xC6 | 0xCA | 0xD2 | 0xD4
        | 0xD5 | 0xD6 | 0xD7 | 0xDA | 0xE2 | 0xE4 | 0xE6 | 0xE7 | 0xEA | 0xF2 | 0xF3 | 0xF4
        | 0xF5 | 0xF6 | 0xF7 | 0xFA => 4,
        _ => 2,
    }
}

fn c166_is_direct_mem(b0: u8) -> bool {
    matches!(b0, 0x84 | 0x94 | 0xA4 | 0xB4 | 0xF2 | 0xF3 | 0xF6 | 0xF7)
}

/// Extracts C166 direct-memory references (`(operand16, insn_file_offset)`) and
/// decoded instruction count across the given `[start, end)` regions.
pub fn c166_references(data: &[u8], regions: &[(usize, usize)]) -> (Vec<(u32, u32)>, u32) {
    let mut out = Vec::new();
    let mut insn_count = 0u32;
    for &(s, e) in regions {
        let mut off = s;
        let end = e.min(data.len());
        while let Some(&b0) = data.get(off) {
            let size = c166_insn_size(b0);
            if off.saturating_add(size) > end {
                break;
            }
            insn_count = insn_count.saturating_add(1);
            if c166_is_direct_mem(b0) && size >= 4 {
                if let (Some(&lo), Some(&hi)) = (data.get(off + 2), data.get(off + 3)) {
                    let operand = u16::from_le_bytes([lo, hi]) as u32;
                    if operand != 0 && operand != 0xFFFF {
                        out.push((operand, off as u32));
                    }
                }
            }
            off += size;
        }
    }
    (out, insn_count)
}

/// Extracts `MOV DPPn, #imm16` (`E6 00..03 lo hi`) initializers from C166 code regions.
pub fn c166_dpp_inits(data: &[u8], regions: &[(usize, usize)]) -> Vec<(u8, u16)> {
    let mut inits = Vec::new();
    for &(s, e) in regions {
        let mut off = s;
        let end = e.min(data.len());
        while let Some(&b0) = data.get(off) {
            let size = c166_insn_size(b0);
            if off.saturating_add(size) > end {
                break;
            }
            if b0 == 0xE6 && size >= 4 {
                if let (Some(&sfr), Some(&lo), Some(&hi)) =
                    (data.get(off + 1), data.get(off + 2), data.get(off + 3))
                {
                    if sfr <= 0x03 {
                        inits.push((sfr, u16::from_le_bytes([lo, hi])));
                    }
                }
            }
            off += size;
        }
    }
    inits
}

fn mcs51_insn_size(b0: u8) -> usize {
    match b0 {
        0x02 | 0x12 | 0x10 | 0x20 | 0x30 | 0x43 | 0x53 | 0x63 | 0x75 | 0x85 | 0x90 | 0xB4
        | 0xB5 | 0xB6 | 0xB7 | 0xD5 => 3,
        0xB8..=0xBF => 3,
        0x01 | 0x11 | 0x21 | 0x31 | 0x41 | 0x51 | 0x61 | 0x71 | 0x81 | 0x91 | 0xA1 | 0xB1
        | 0xC1 | 0xD1 | 0xE1 | 0xF1 => 2,
        0x05 | 0x15 | 0x24 | 0x34 | 0x44 | 0x54 | 0x64 | 0x74 | 0x94 | 0x25 | 0x35 | 0x45
        | 0x55 | 0x65 | 0x95 | 0xE5 | 0x42 | 0x52 | 0x62 | 0x40 | 0x50 | 0x60 | 0x70 | 0x80
        | 0x72 | 0x82 | 0x92 | 0xA0 | 0xA2 | 0xB0 | 0xB2 | 0xC0 | 0xC2 | 0xD0 | 0xD2 | 0x76
        | 0x77 | 0x86 | 0x87 | 0xA6 | 0xA7 | 0xC5 | 0xF5 => 2,
        0x78..=0x7F | 0x88..=0x8F | 0xA8..=0xAF | 0xD8..=0xDF => 2,
        _ => 1,
    }
}

/// Extracts MCS-51 `MOV DPTR, #data16` (`90 hi lo`) data references.
pub fn mcs51_references(data: &[u8], regions: &[(usize, usize)]) -> (Vec<(u32, u32)>, u32) {
    let mut out = Vec::new();
    let mut insn_count = 0u32;
    for &(s, e) in regions {
        let mut off = s;
        let end = e.min(data.len());
        while let Some(&b0) = data.get(off) {
            let size = mcs51_insn_size(b0);
            if off.saturating_add(size) > end {
                break;
            }
            insn_count = insn_count.saturating_add(1);
            if b0 == 0x90 && size >= 3 {
                if let (Some(&hi), Some(&lo)) = (data.get(off + 1), data.get(off + 2)) {
                    let addr = ((hi as u32) << 8) | (lo as u32);
                    if addr != 0 && addr != 0xFFFF {
                        out.push((addr, off as u32));
                    }
                }
            }
            off += size;
        }
    }
    (out, insn_count)
}

const MCS96_SIZES: [u8; 256] = [
    0, 1, 1, 1, 2, 1, 1, 1, 2, 2, 2, 0, 2, 2, 2, 2,
    0, 1, 1, 1, 2, 1, 1, 1, 2, 2, 2, 0, 0, 0, 0, 0,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    3, 4, 131, 133, 3, 4, 131, 133, 3, 4, 131, 133, 3, 4, 131, 133,
    3, 3, 3, 133, 3, 3, 3, 133, 3, 3, 3, 133, 3, 3, 3, 133,
    2, 3, 2, 132, 2, 3, 2, 132, 2, 3, 2, 132, 2, 3, 2, 132,
    2, 2, 2, 132, 2, 2, 2, 132, 2, 2, 2, 132, 2, 2, 2, 132,
    2, 3, 2, 132, 2, 3, 2, 132, 2, 3, 2, 132, 2, 3, 2, 132,
    2, 2, 2, 132, 2, 2, 2, 132, 2, 2, 2, 132, 2, 2, 2, 132,
    2, 3, 2, 132, 2, 3, 2, 132, 2, 3, 2, 132, 2, 2, 2, 132,
    2, 2, 2, 132, 2, 2, 2, 132, 2, 2, 2, 132, 2, 2, 2, 132,
    2, 2, 2, 132, 2, 2, 2, 132, 1, 2, 1, 131, 1, 2, 1, 131,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    2, 2, 0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 2,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

const MCS96_PREFIX: [u8; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 131, 133,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 133,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 3, 2, 132,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 132,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 3, 2, 132,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 132,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

fn mcs96_insn_size_checked(data: &[u8], off: usize, end: usize) -> Option<usize> {
    let &b0 = data.get(off)?;
    let (pre, info) = if b0 == 0xFE {
        let &b1 = data.get(off.checked_add(1)?)?;
        (2usize, MCS96_PREFIX[b1 as usize])
    } else {
        (1usize, MCS96_SIZES[b0 as usize])
    };
    let long_amode = (info & 0x7F) as usize;
    let indexed = info & 0x80 != 0;
    let amode = if indexed {
        let &base = data.get(off.checked_add(pre)?)?;
        if base & 0x01 != 0 {
            long_amode
        } else {
            long_amode.saturating_sub(1)
        }
    } else {
        long_amode
    };
    let size = pre.checked_add(amode)?;
    if size == 0 || off.checked_add(size)? > end {
        None
    } else {
        Some(size)
    }
}

/// Extracts MCS-96 `LD reg, #imm16` (`0xA1`), `LJMP` (`0xE7`), and `LCALL` (`0xEF`) references.
pub fn mcs96_references(data: &[u8], regions: &[(usize, usize)]) -> (Vec<(u32, u32)>, u32) {
    let mut out = Vec::new();
    let mut insn_count = 0u32;
    for &(s, e) in regions {
        let mut off = s;
        let end = e.min(data.len());
        while off < end {
            let Some(size) = mcs96_insn_size_checked(data, off, end) else {
                break;
            };
            let b0 = data[off];
            insn_count = insn_count.saturating_add(1);
            if matches!(b0, 0xA1 | 0xE7 | 0xEF) && size >= 3 {
                if let (Some(&lo), Some(&hi)) = (data.get(off + 1), data.get(off + 2)) {
                    let addr = (lo as u32) | ((hi as u32) << 8);
                    if addr != 0 && addr != 0xFFFF {
                        out.push((addr, off as u32));
                    }
                }
            }
            off += size;
        }
    }
    (out, insn_count)
}

fn read_le_u16(b: &[u8], off: usize) -> Option<u16> {
    let slice = b.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_le_u32(b: &[u8], off: usize) -> Option<u32> {
    let slice = b.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_be_u16(b: &[u8], off: usize) -> Option<u16> {
    let slice = b.get(off..off + 2)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_be_u32(b: &[u8], off: usize) -> Option<u32> {
    let slice = b.get(off..off + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn is_cortex_m_sram_sp(word: u32) -> bool {
    word & 0x3 == 0
        && ((0x1FFF_0000..=0x200F_FFFF).contains(&word)
            || (0x2400_0000..=0x240F_FFFF).contains(&word)
            || (0x1000_0000..=0x100F_FFFF).contains(&word))
}

fn is_cortex_m_flash_vec(word: u32) -> bool {
    (word & 1 == 1)
        && ((0x0000_0020..=0x00FF_FFFF).contains(&word)
            || (0x0800_0020..=0x0FFF_FFFF).contains(&word))
}

fn detect_honda_or_suzuki_v850_rh850(rom: &[u8]) -> Option<McuArchReport> {
    if rom.len() >= 0x10000 && rom.ends_with(&[0x5A, 0x5A, 0x5A, 0x5A]) {
        const W_KEYSIG: [u8; 7] = [0x11, 0x12, 0x13, 0x14, 0x15, 0x15, 0x17];
        const R_KEYSIG: [u8; 6] = [0x91, 0x91, 0x0D, 0x00, 0x9E, 0x8D];
        let has_wk = rom.windows(W_KEYSIG.len()).any(|w| w == W_KEYSIG);
        let has_rk = rom.windows(R_KEYSIG.len()).any(|w| w == R_KEYSIG);
        let sv_pos = rom.windows(5).position(|w| w == b"SV850");
        let sh_pos = rom
            .windows(5)
            .position(|w| w == b"SH850" || w == b"DH850");

        if let Some(sv) = sv_pos {
            if sh_pos.is_none_or(|sh| sv <= sh) {
                return Some(McuArchReport {
                    arch: McuArch::V850,
                    instruction_count: u32::from(has_wk) + u32::from(has_rk) + 1,
                    reference_count: 1 + usize::from(has_wk) + usize::from(has_rk),
                    dpp_inits: Vec::new(),
                    confidence: if has_wk || has_rk { 0.94 } else { 0.88 },
                });
            }
        }
        if sh_pos.is_some() {
            return Some(McuArchReport {
                arch: McuArch::Rh850,
                instruction_count: u32::from(has_wk) + u32::from(has_rk) + 1,
                reference_count: 1 + usize::from(has_wk) + usize::from(has_rk),
                dpp_inits: Vec::new(),
                confidence: if has_wk || has_rk { 0.94 } else { 0.88 },
            });
        }
        if has_wk || has_rk {
            return Some(McuArchReport {
                arch: McuArch::V850,
                instruction_count: u32::from(has_wk) + u32::from(has_rk),
                reference_count: usize::from(has_wk) + usize::from(has_rk),
                dpp_inits: Vec::new(),
                confidence: 0.86,
            });
        }
    }

    if rom.len() >= 0x80000
        && (rom.windows(6).any(|w| w == b"32990-")
            || rom.windows(9).any(|w| w == b"ECM-010L0"))
    {
        return Some(McuArchReport {
            arch: McuArch::Rh850,
            instruction_count: 1,
            reference_count: 1,
            dpp_inits: Vec::new(),
            confidence: 0.90,
        });
    }

    None
}

fn count_rh850_v850_isa_pairs(rom: &[u8], regions: &[(usize, usize)]) -> usize {
    let mut pairs = 0usize;
    for &(s, e) in regions {
        let mut off = s & !1;
        let limit = e.min(rom.len()).saturating_sub(8);
        while off < limit {
            let h0 = read_le_u16(rom, off).unwrap_or(0);
            if ((h0 >> 5) & 0x3F) == 0x32 && (h0 & 0x1F) == 0 {
                let r_w = (h0 >> 11) & 0x1F;
                if r_w != 0 {
                    let h2 = read_le_u16(rom, off + 4).unwrap_or(0);
                    if matches!((h2 >> 5) & 0x3F, 0x31 | 0x38 | 0x39 | 0x3A | 0x3B)
                        && (h2 & 0x1F) == r_w
                    {
                        pairs += 1;
                    }
                }
            }
            if read_le_u16(rom, off + 2) == Some(0x007F) && (rom[off + 1] & 0xFE) == 0x06 {
                pairs += 1;
            }
            off += 2;
        }
    }
    pairs
}

fn has_c166_jmps_vector_table(rom: &[u8]) -> bool {
    if rom.len() < 0x4000 {
        return false;
    }
    let jmps_count = (0..8usize).filter(|&i| rom.get(i * 4) == Some(&0xFA)).count();
    jmps_count >= 4
}

fn detect_structural_32bit_or_m68k(rom: &[u8], regions: &[(usize, usize)]) -> Option<McuArchReport> {
    if rom.len() < 32 {
        return None;
    }

    // 1. ARM Cortex-M: initial SRAM SP @ 0 + Thumb Reset/NMI/HardFault vector + Thumb prologues/MMIO
    let sp0 = read_le_u32(rom, 0).unwrap_or(0);
    let reset = read_le_u32(rom, 4).unwrap_or(0);
    let nmi = read_le_u32(rom, 8).unwrap_or(0);
    let hf = read_le_u32(rom, 12).unwrap_or(0);
    if is_cortex_m_sram_sp(sp0) && is_cortex_m_flash_vec(reset) && (is_cortex_m_flash_vec(nmi) || is_cortex_m_flash_vec(hf)) {
        let mut thumb_prologues = 0usize;
        let mut mmio_refs = 0usize;
        for &(start, end) in regions {
            let mut off = start & !1;
            while off + 2 <= end {
                let hw = read_le_u16(rom, off).unwrap_or(0);
                if (hw & 0xFF00) == 0xB500 || hw == 0x4770 || hw == 0xE92D {
                    thumb_prologues += 1;
                }
                if off + 4 <= end && (off & 3) == 0 {
                    let w = read_le_u32(rom, off).unwrap_or(0);
                    if (0x4000_0000..=0x400F_FFFF).contains(&w)
                        || (0xE000_E000..=0xE000_EFFF).contains(&w)
                    {
                        mmio_refs += 1;
                    }
                }
                off += 2;
            }
        }
        if thumb_prologues + mmio_refs >= 6 {
            let refs = thumb_prologues + mmio_refs;
            return Some(McuArchReport {
                arch: McuArch::ArmCortexM,
                instruction_count: thumb_prologues as u32,
                reference_count: refs,
                dpp_inits: Vec::new(),
                confidence: (0.72 + (refs.min(40) as f32) * 0.006).min(0.98),
            });
        }
    }

    // 2. ARM Cortex-R: exception vector branch table @ 0x00..=0x1C + ARM32 prologues
    let mut branch_vecs = 0usize;
    for slot in 0..8usize {
        let w = read_le_u32(rom, slot * 4).unwrap_or(0);
        if (w >> 24) == 0xEA || (w & 0xFFFF_F000) == 0xE59F_F000 {
            branch_vecs += 1;
        }
    }
    if branch_vecs >= 5 {
        let mut arm_ops = 0usize;
        for &(start, end) in regions {
            let mut off = (start + 3) & !3;
            while off + 4 <= end {
                let w = read_le_u32(rom, off).unwrap_or(0);
                if (w & 0xFFFF_F000) == 0xE92D_4000
                    || w == 0xE12F_FF1E
                    || (w >> 20) == 0xE59
                {
                    arm_ops += 1;
                }
                off += 4;
            }
        }
        if arm_ops >= 8 {
            return Some(McuArchReport {
                arch: McuArch::ArmCortexR,
                instruction_count: arm_ops as u32,
                reference_count: branch_vecs + arm_ops,
                dpp_inits: Vec::new(),
                confidence: 0.90,
            });
        }
    }

    // 3. SuperH SH-2/SH-4 BE32 (SH705x): reset PC even @0, RAM SP 0xFFFF_xxxx @4 + STS.L PR / RTS;NOP
    let sh_pc = read_be_u32(rom, 0).unwrap_or(0);
    let sh_sp = read_be_u32(rom, 4).unwrap_or(0);
    if sh_pc != 0 && (sh_pc & 1) == 0 && (sh_pc as usize) < rom.len().max(0x0010_0000) && (sh_sp >> 16) == 0xFFFF {
        let mut sh_ops = 0usize;
        let mut sh_refs = 0usize;
        for &(start, end) in regions {
            let mut off = start & !1;
            while off + 4 <= end {
                let hw = read_be_u16(rom, off).unwrap_or(0);
                if hw == 0x4F22 || hw == 0x4F26 {
                    sh_ops += 1;
                }
                if hw == 0x000B && read_be_u16(rom, off + 2) == Some(0x0009) {
                    sh_ops += 2;
                }
                if (off & 3) == 0 {
                    let w = read_be_u32(rom, off).unwrap_or(0);
                    if (0xFFFF_8000..=0xFFFF_FFFC).contains(&w) {
                        sh_refs += 1;
                    }
                }
                off += 2;
            }
        }
        if sh_ops + sh_refs >= 10 {
            return Some(McuArchReport {
                arch: McuArch::SuperH,
                instruction_count: sh_ops as u32,
                reference_count: sh_ops + sh_refs,
                dpp_inits: Vec::new(),
                confidence: 0.92,
            });
        }
    }

    let has_bmhd = rom.windows(4).take(0x4000).any(|w| w == [0x59, 0xB3, 0x59, 0x00]);

    // 4. Renesas RH850 / V850 multi-word opcode pairs (independent of 32990- ASCII markers)
    let rh850_pairs = count_rh850_v850_isa_pairs(rom, regions);
    if rh850_pairs >= 20 {
        let is_rh850 = rom.windows(11).any(|w| w == b"BSW_RH_CORE")
            || rom.windows(5).any(|w| w == b"RV850")
            || (rom.len() >= 0x10_0000 && rom[..0x10000].iter().all(|&b| b == 0xFF));
        return Some(McuArchReport {
            arch: if is_rh850 { McuArch::Rh850 } else { McuArch::V850 },
            instruction_count: rh850_pairs as u32,
            reference_count: rh850_pairs,
            dpp_inits: Vec::new(),
            confidence: (0.78 + (rh850_pairs.min(200) as f32) * 0.001).min(0.97),
        });
    }

    // 5. Motorola 68K / 683xx (GM P01/P59 & BMW MSS54 Full): check BEFORE loose TriCore byte scan
    let m68_ssp = read_be_u32(rom, 0).unwrap_or(0);
    let m68_pc = read_be_u32(rom, 4).unwrap_or(0);
    let valid_ssp = (0x00FF_0000..=0x00FF_FFFF).contains(&m68_ssp)
        || (0xFFFF_0000..=0xFFFF_FFFF).contains(&m68_ssp);
    let zero_ssp_full = m68_ssp == 0 && rom.len() >= 0x8_0000 && (0x100..rom.len()).contains(&(m68_pc as usize));
    if (m68_ssp & 1) == 0
        && (m68_pc & 1) == 0
        && m68_pc != 0
        && (m68_pc as usize) < rom.len().max(0x0020_0000)
        && (valid_ssp || zero_ssp_full)
    {
        let mut m68_ops = 0usize;
        for &(start, end) in regions {
            let mut off = start & !1;
            while off + 2 <= end {
                let hw = read_be_u16(rom, off).unwrap_or(0);
                if matches!(hw, 0x4E75 | 0x4E56 | 0x4E5E | 0x48E7 | 0x4CDF) {
                    m68_ops += 1;
                }
                off += 2;
            }
        }
        let min_ops = if zero_ssp_full { 40 } else { 10 };
        if m68_ops >= min_ops {
            return Some(McuArchReport {
                arch: McuArch::M68k,
                instruction_count: m68_ops as u32,
                reference_count: m68_ops,
                dpp_inits: Vec::new(),
                confidence: 0.90,
            });
        }
    }

    // 6. Infineon C166 with explicit 0xFA JMPS interrupt vector table at 0x0000 (e.g. BMW MS42/MS43)
    if !has_bmhd && has_c166_jmps_vector_table(rom) {
        let dpp_inits = c166_dpp_inits(rom, regions);
        let (c166_refs, c166_insns) = c166_references(rom, regions);
        if dpp_inits.len() >= 2 && (c166_refs.len() * 3 + dpp_inits.len() * 6) >= 12 {
            return Some(McuArchReport {
                arch: McuArch::C166,
                instruction_count: c166_insns,
                reference_count: c166_refs.len(),
                dpp_inits,
                confidence: 0.92,
            });
        }
    }

    // 7. Infineon TriCore (TC17xx/TC2xx): BMHD or PFlash 0x8000_xxxx refs paired with RET (00 90) & MOVH.A/CALL32
    let mut tc_pflash_refs = 0usize;
    let mut tc_ops = 0usize;
    for &(start, end) in regions {
        let mut off = start & !1;
        while off + 4 <= end {
            let b0 = rom[off];
            let b1 = rom[off + 1];
            if (b0 == 0x00 && b1 == 0x90) || matches!(b0, 0x91 | 0x6D | 0xED | 0xC5) {
                tc_ops += 1;
            }
            if (off & 3) == 0 {
                let w = read_le_u32(rom, off).unwrap_or(0);
                if (0x8000_0000..=0x80FF_FFFF).contains(&w)
                    || (0xA000_0000..=0xA0FF_FFFF).contains(&w)
                {
                    tc_pflash_refs += 1;
                }
            }
            off += 2;
        }
    }
    if tc_pflash_refs >= 8 && tc_ops >= 8 && (has_bmhd || tc_pflash_refs >= 16) {
        return Some(McuArchReport {
            arch: McuArch::TriCore,
            instruction_count: tc_ops as u32,
            reference_count: tc_pflash_refs + tc_ops,
            dpp_inits: Vec::new(),
            confidence: 0.91,
        });
    }

    None
}

/// Identifies the most probable legacy MCU ISA (`C166`, `Mcs51`, `Mcs96`,
/// `ArmCortexM`, `ArmCortexR`, `SuperH`, `TriCore`, `M68k`) from
/// structural vector tables, instruction walks, and address reference density.
pub fn detect_mcu_arch(rom: &[u8]) -> McuArchReport {
    if rom.len() < 16 {
        return McuArchReport {
            arch: McuArch::Unknown,
            instruction_count: 0,
            reference_count: 0,
            dpp_inits: Vec::new(),
            confidence: 0.0,
        };
    }

    if let Some(renesas_850) = detect_honda_or_suzuki_v850_rh850(rom) {
        return renesas_850;
    }

    let regions = active_code_regions(rom, 0x10_0000);
    if regions.is_empty() {
        return McuArchReport {
            arch: McuArch::Unknown,
            instruction_count: 0,
            reference_count: 0,
            dpp_inits: Vec::new(),
            confidence: 0.0,
        };
    }

    if let Some(structural) = detect_structural_32bit_or_m68k(rom, &regions) {
        return structural;
    }

    let (c166_refs, c166_insns) = c166_references(rom, &regions);
    let dpp_inits = c166_dpp_inits(rom, &regions);
    let (mcs51_refs, mcs51_insns) = mcs51_references(rom, &regions);
    let (mcs96_refs, mcs96_insns) = mcs96_references(rom, &regions);

    let c166_score = c166_refs.len() * 3 + dpp_inits.len() * 6;
    let mcs51_score = mcs51_refs.len() * 3;
    let mcs96_score = mcs96_refs.len() * 3;

    let best_score = c166_score.max(mcs51_score).max(mcs96_score);
    if best_score < 12 {
        return McuArchReport {
            arch: McuArch::Unknown,
            instruction_count: c166_insns.max(mcs51_insns).max(mcs96_insns),
            reference_count: 0,
            dpp_inits,
            confidence: 0.1,
        };
    }

    let (arch, insns, refs, dpp) = if c166_score >= mcs51_score && c166_score >= mcs96_score {
        (McuArch::C166, c166_insns, c166_refs.len(), dpp_inits)
    } else if mcs51_score >= mcs96_score {
        (McuArch::Mcs51, mcs51_insns, mcs51_refs.len(), Vec::new())
    } else {
        (McuArch::Mcs96, mcs96_insns, mcs96_refs.len(), Vec::new())
    };

    let sum_scores = (c166_score + mcs51_score + mcs96_score).max(1) as f32;
    let dominance = (best_score as f32) / sum_scores;
    let density = ((refs as f32) / (insns.max(1) as f32)).min(1.0);
    let confidence = (0.45 * dominance + 0.45 * (density * 2.5).min(1.0) + 0.10).clamp(0.0, 0.99);

    McuArchReport {
        arch,
        instruction_count: insns,
        reference_count: refs,
        dpp_inits: dpp,
        confidence,
    }
}
