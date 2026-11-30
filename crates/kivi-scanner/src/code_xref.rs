//! Mini-Ghidra CPU cross-reference analyzer for blind calibration discovery.
//!
//! Uses **multi-word sequential instruction pairs** to detect the ECU CPU ISA
//! (immune to single-word / Fisher-Yates intra-calibration shuffling and safe on
//! calibration-only partial OBD dumps via `CpuArch::None`), extracts referenced
//! virtual addresses, infers the flash virtual base mapping against calibration
//! ranges, and scans **virtual constant-stride pointer arrays** (whose raw
//! values contain `(virtual_base + file_offset)`).

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use rayon::prelude::*;

pub use crate::firmware_containers::{
    extract_firmware_containers, ExtractedFirmwareBlock, FirmwareBlockRole,
};

/// Detected ECU instruction-set architecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CpuArch {
    Tricore,
    PowerPcVle,
    PowerPcBookE,
    SuperH,
    Rh850V850,
    C166,
    ArmCortex,
    M68k,
    None,
}

impl CpuArch {
    pub fn as_label(self) -> &'static str {
        match self {
            Self::Tricore => "Infineon TriCore",
            Self::PowerPcVle => "PowerPC e200 VLE",
            Self::PowerPcBookE => "PowerPC Book-E",
            Self::SuperH => "Renesas SuperH",
            Self::Rh850V850 => "Renesas V850 / RH850",
            Self::C166 => "Infineon C166/C167",
            Self::ArmCortex => "ARM Cortex-M/R Thumb-2",
            Self::M68k => "Motorola 68000 / ColdFire",
            Self::None => "Calibration-only / Unidentified",
        }
    }
}

/// Output of Mini-Ghidra cross-reference analysis.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CodeXrefReport {
    pub arch: CpuArch,
    pub confidence_pairs: usize,
    pub inferred_flash_base: u32,
    /// Sorted deduplicated ROM file offsets referenced by executable code.
    pub target_offsets: Vec<usize>,
    /// Virtual constant-stride pointer arrays: `(target_file_offset, stride_bytes, little_endian)`.
    pub virtual_pointer_arrays: Vec<(usize, usize, bool)>,
    pub code_bytes_scanned: usize,
    pub elapsed_ms: u64,
    /// Extracted OEM firmware blocks/containers (MG1/MED17/MSS60/SID803/Denso/Hitachi/Keihin).
    #[serde(default)]
    pub firmware_blocks: Vec<ExtractedFirmwareBlock>,
    /// Read-only OEM RSA/signature protection boundaries `(start_offset, end_offset, label)`.
    #[serde(default)]
    pub rsa_signature_ranges: Vec<(usize, usize, String)>,
}

impl CodeXrefReport {
    pub fn empty() -> Self {
        Self {
            arch: CpuArch::None,
            confidence_pairs: 0,
            inferred_flash_base: 0,
            target_offsets: Vec::new(),
            virtual_pointer_arrays: Vec::new(),
            code_bytes_scanned: 0,
            elapsed_ms: 0,
            firmware_blocks: Vec::new(),
            rsa_signature_ranges: Vec::new(),
        }
    }

    /// Nearest extracted code cross-reference offset within `max_dist` bytes.
    pub fn nearest_target(&self, addr: usize, max_dist: usize) -> Option<usize> {
        if self.target_offsets.is_empty() {
            return None;
        }
        let idx = self.target_offsets.partition_point(|&a| a < addr);
        let mut best: Option<(usize, usize)> = None;
        for cand_idx in [idx.saturating_sub(1), idx] {
            if let Some(&cand) = self.target_offsets.get(cand_idx) {
                let d = cand.abs_diff(addr);
                if d <= max_dist && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((cand, d));
                }
            }
        }
        best.map(|(a, _)| a)
    }

    pub fn has_target(&self, addr: usize) -> bool {
        self.target_offsets.binary_search(&addr).is_ok()
    }
}

#[derive(Default, Clone, Copy)]
struct ArchPairVotes {
    tricore: usize,
    ppc_vle: usize,
    ppc_booke: usize,
    superh_rts_nop: usize,
    superh_pcrel: usize,
    v850: usize,
    c166: usize,
    arm_cortex: usize,
    m68k: usize,
}

#[inline]
fn is_m68k_abs32_loader(hw: u16) -> bool {
    (hw & 0xF1FF) == 0x41F9 || (hw & 0xF1FF) == 0x207C || hw == 0x4EB9 || hw == 0x4EF9
}

#[inline]
fn decode_thumb2_movw_movt(hw0: u16, hw1: u16) -> Option<(u8, u16, bool)> {
    if (hw1 & 0x8000) != 0 {
        return None;
    }
    let is_movw = (hw0 & 0xFBF0) == 0xF240;
    let is_movt = (hw0 & 0xFBF0) == 0xF2C0;
    if !is_movw && !is_movt {
        return None;
    }
    let rd = ((hw1 >> 8) & 0xF) as u8;
    if rd == 13 || rd == 15 {
        return None;
    }
    let imm4 = hw0 & 0xF;
    let i = (hw0 >> 10) & 0x1;
    let imm3 = (hw1 >> 12) & 0x7;
    let imm8 = hw1 & 0xFF;
    let imm16 = (imm4 << 12) | (i << 11) | (imm3 << 8) | imm8;
    Some((rd, imm16, is_movt))
}

#[inline]
fn extract_thumb2_movw_movt_va(rom: &[u8], off: usize, end: usize) -> Option<u32> {
    if off + 8 > end {
        return None;
    }
    let (rd_lo, imm_lo, false) =
        decode_thumb2_movw_movt(u16_le(rom, off), u16_le(rom, off + 2))?
    else {
        return None;
    };
    for delta in [4usize, 6] {
        if off + delta + 4 <= end {
            if let Some((rd_hi, imm_hi, true)) =
                decode_thumb2_movw_movt(u16_le(rom, off + delta), u16_le(rom, off + delta + 2))
            {
                if rd_lo == rd_hi {
                    return Some(((imm_hi as u32) << 16) | (imm_lo as u32));
                }
            }
        }
    }
    None
}

#[inline]
fn u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

#[inline]
fn u16_be(b: &[u8], off: usize) -> u16 {
    u16::from_be_bytes([b[off], b[off + 1]])
}

#[inline]
fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
fn u32_be(b: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
fn is_blank_512(chunk: &[u8]) -> bool {
    if chunk.is_empty() {
        return true;
    }
    let first = chunk[0];
    if (first == 0xFF || first == 0x00 || first == 0xC3)
        && chunk.iter().all(|&b| b == first)
    {
        return true;
    }
    false
}

/// Computes contiguous non-blank executable-code search windows across the image.
/// Uses multi-word sequential instruction bigrams for Fisher-Yates & calibration immunity so
/// 16-bit code regions (SuperH, C166, V850) that pass permissive `cal_ranges` are still scanned.
fn collect_code_windows(rom: &[u8], _cal_ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let n = rom.len();
    if n < 16 {
        return Vec::new();
    }
    const STEP: usize = 512;
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut w_start: Option<usize> = None;
    let mut p = 0usize;
    while p < n {
        let end = (p + STEP).min(n);
        if !is_blank_512(&rom[p..end]) {
            if w_start.is_none() {
                w_start = Some(p);
            }
        } else if let Some(ws) = w_start.take() {
            if p > ws + 8 {
                out.push((ws, p));
            }
        }
        p = end;
    }
    if let Some(ws) = w_start {
        if n > ws + 8 {
            out.push((ws, n));
        }
    }
    out
}

fn tile_windows(windows: &[(usize, usize)], tile_bytes: usize) -> Vec<(usize, usize)> {
    let mut tiles = Vec::new();
    for &(s, e) in windows {
        let mut cur = s;
        while cur < e {
            let end = (cur + tile_bytes + 32).min(e);
            tiles.push((cur, end));
            cur += tile_bytes;
        }
    }
    tiles
}

fn vote_arch_in_window(rom: &[u8], start: usize, end: usize) -> ArchPairVotes {
    let mut v = ArchPairVotes::default();
    let rom_len = rom.len();
    let mut off = (start + 1) & !1;
    let limit = end.saturating_sub(12);

    while off < limit {
        // Skip trivial filler words quickly
        if rom[off] == rom[off + 1]
            && rom[off + 1] == rom[off + 2]
            && rom[off + 2] == rom[off + 3]
        {
            off += 4;
            continue;
        }

        // 1. TriCore: 32-bit MOVH.A a[reg], const16 (lsb 0x91, mid 0) + BOL LEA/LD (lsb in 0xD9/0x19/0x39/0xC9) matching base reg
        if off + 8 <= end {
            let w0_le = u32_le(rom, off);
            if (w0_le & 0x0FF) == 0x091 && ((w0_le >> 8) & 0xF) == 0 {
                let reg = (w0_le >> 28) & 0xF;
                let w1_le = u32_le(rom, off + 4);
                let op1 = w1_le & 0xFF;
                if matches!(op1, 0xD9 | 0x19 | 0x39 | 0xC9) && ((w1_le >> 12) & 0xF) == reg {
                    v.tricore += 1;
                }
            }

            // 2. PowerPC VLE: e_lis rD, imm16 (op6=28, sub=28) followed within +4..+12 by e_or2i/e_add16i/e_lwz on same rD
            let w0_be = u32_be(rom, off);
            if (w0_be >> 26) == 28 && ((w0_be >> 11) & 0x1F) == 28 {
                let r_d = (w0_be >> 21) & 0x1F;
                if r_d != 0 {
                    for delta in [4usize, 6, 8, 10] {
                        if off + delta + 4 <= end {
                            let w1_be = u32_be(rom, off + delta);
                            let p1 = w1_be >> 26;
                            let hit = (p1 == 28 && ((w1_be >> 11) & 0x1F) == 24 && ((w1_be >> 21) & 0x1F) == r_d)
                                || (p1 == 4 && ((w1_be >> 16) & 0x1F) == r_d)
                                || (matches!(p1, 0x12 | 0x14 | 0x16) && ((w1_be >> 16) & 0x1F) == r_d);
                            if hit {
                                v.ppc_vle += 1;
                                break;
                            }
                        }
                    }
                }
            }

            // 3. PowerPC Book-E (word-aligned): lis rD, hi + addi/ori on rD, OR blr
            if off.is_multiple_of(4) {
                if (w0_be >> 26) == 15 && ((w0_be >> 16) & 0x1F) == 0 {
                    let r_d = (w0_be >> 21) & 0x1F;
                    if r_d != 0 {
                        let w1_be = u32_be(rom, off + 4);
                        if matches!(w1_be >> 26, 14 | 24) && ((w1_be >> 16) & 0x1F) == r_d {
                            v.ppc_booke += 1;
                        }
                    }
                }
                if w0_be == 0x4E80_0020 {
                    v.ppc_booke += 1;
                }
            }

            // 5. RH850 / V850: MOVHI imm16, r0, rW + MOVEA/LD/ST with r1==rW, or POP/DISPOSE + JMP [lp]
            let h0 = u16_le(rom, off);
            if ((h0 >> 5) & 0x3F) == 0x32 && (h0 & 0x1F) == 0 {
                let r_w = (h0 >> 11) & 0x1F;
                if r_w != 0 {
                    let h2 = u16_le(rom, off + 4);
                    if matches!((h2 >> 5) & 0x3F, 0x31 | 0x38 | 0x39 | 0x3A | 0x3B)
                        && (h2 & 0x1F) == r_w
                    {
                        v.v850 += 1;
                    }
                }
            }
            if u16_le(rom, off + 2) == 0x007F && (rom[off + 1] & 0xFE) == 0x06 {
                v.v850 += 1;
            }
        }

        // 4. SuperH: RTS + NOP (`0x000B 0x0009`) or PC-rel MOV.L @(disp,PC) pointing into non-trivial ROM address
        if off + 4 <= end && rom[off] == 0x00 && rom[off + 1] == 0x0B && rom[off + 2] == 0x00 && rom[off + 3] == 0x09 {
            v.superh_rts_nop += 1;
        } else if (rom[off] & 0xF0) == 0xD0 {
            let disp = rom[off + 1] as usize;
            let lit = (off & !3) + 4 + disp * 4;
            if lit + 4 <= rom_len {
                let target = u32_be(rom, lit) as usize;
                if (0x400..rom_len).contains(&target) && rom[lit + 4..].get(..2).is_some() {
                    let next_hw = u16_be(rom, off + 2);
                    if (next_hw >> 12) == 0xD || (next_hw >> 12) == 0x4 || (next_hw >> 12) == 0xB {
                        v.superh_pcrel += 1;
                    }
                }
            }
        }

        // 6. C166 / C167: RETS (`0xDB 0x00`) / RET (`0xCB 0x00`) immediately followed by C166 prologue/MOV (`0xE6 0xF.` / `0x88` / `0xF2` / `0xCA 0x00`)
        if off + 4 <= end
            && (rom[off..off + 2] == [0xDB, 0x00] || rom[off..off + 2] == [0xCB, 0x00])
            && (rom[off + 2] == 0xE6 || rom[off + 2] == 0xF2 || rom[off + 2] == 0xCA || rom[off + 2] == 0x88)
        {
            v.c166 += 1;
        }
        if off + 8 <= end && rom[off] == 0xE6 && (rom[off + 1] >> 4) == 0xF && rom[off + 4] == 0xF2 {
            v.c166 += 1;
        }

        // 7. Motorola 68000 / ColdFire (BE): abs.l load/jump followed by valid M68k instruction
        if off + 8 <= end && is_m68k_abs32_loader(u16_be(rom, off)) {
            let ptr = u32_be(rom, off + 2);
            let next_hw = u16_be(rom, off + 6);
            if (0x100..rom_len.max(0x0040_0000) as u32).contains(&ptr)
                && ptr.is_multiple_of(2)
                && (is_m68k_abs32_loader(next_hw)
                    || matches!(next_hw, 0x4E75 | 0x4E73 | 0x4E56 | 0x4E5E)
                    || (next_hw & 0xFF00) == 0x6100
                    || (next_hw & 0xF1F8) == 0x3010
                    || (next_hw & 0xF1F8) == 0x1010)
            {
                v.m68k += 1;
            }
        }

        // 8. ARM Cortex-M/R Thumb-2 (LE): MOVW Rd + MOVT Rd on matching register, or PC-rel LDR
        if extract_thumb2_movw_movt_va(rom, off, end).is_some() {
            v.arm_cortex += 1;
        }
        if off + 4 <= end {
            let hw = u16_le(rom, off);
            if (hw >> 11) == 0b01001 {
                let lit = ((off + 4) & !3) + (hw & 0xFF) as usize * 4;
                if lit + 4 <= rom_len {
                    let target = u32_le(rom, lit);
                    let next_hw = u16_le(rom, off + 2);
                    let looks_flash = (0x0800_0000..0x0900_0000).contains(&target)
                        || (0x400..rom_len).contains(&(target as usize));
                    if looks_flash
                        && (next_hw == 0x4770
                            || (next_hw & 0xFF00) == 0xB500
                            || (next_hw & 0xFBF0) == 0xF240)
                    {
                        v.arm_cortex += 1;
                    }
                }
            }
        }

        off += 2;
    }
    v
}

/// Identifies ECU CPU architecture from executable code windows using multi-word instruction bigrams.
pub fn detect_cpu_arch(rom: &[u8], code_windows: &[(usize, usize)]) -> (CpuArch, usize) {
    let tiles = tile_windows(code_windows, 64 * 1024);
    if tiles.is_empty() {
        return (CpuArch::None, 0);
    }
    let total = tiles
        .par_iter()
        .map(|&(s, e)| vote_arch_in_window(rom, s, e))
        .reduce(ArchPairVotes::default, |mut a, b| {
            a.tricore += b.tricore;
            a.ppc_vle += b.ppc_vle;
            a.ppc_booke += b.ppc_booke;
            a.superh_rts_nop += b.superh_rts_nop;
            a.superh_pcrel += b.superh_pcrel;
            a.v850 += b.v850;
            a.c166 += b.c166;
            a.arm_cortex += b.arm_cortex;
            a.m68k += b.m68k;
            a
        });

    let min_sh_rts = if rom.len() < 65_536 { 2usize } else { 6usize };
    let superh_votes = if total.superh_rts_nop >= min_sh_rts {
        total.superh_rts_nop + total.superh_pcrel
    } else {
        0
    };

    let candidates = [
        (CpuArch::Tricore, total.tricore),
        (CpuArch::PowerPcVle, total.ppc_vle),
        (CpuArch::PowerPcBookE, total.ppc_booke),
        (CpuArch::SuperH, superh_votes),
        (CpuArch::Rh850V850, total.v850),
        (CpuArch::C166, total.c166),
        (CpuArch::ArmCortex, total.arm_cortex),
        (CpuArch::M68k, total.m68k),
    ];

    let min_threshold = if rom.len() < 65_536 { 4usize } else { 20usize };
    candidates
        .into_iter()
        .filter(|&(_, count)| count >= min_threshold)
        .max_by_key(|&(_, count)| count)
        .unwrap_or((CpuArch::None, 0))
}

fn extract_raw_va_candidates(
    rom: &[u8],
    arch: CpuArch,
    code_windows: &[(usize, usize)],
) -> Vec<u32> {
    if arch == CpuArch::None {
        return Vec::new();
    }
    let tiles = tile_windows(code_windows, 64 * 1024);
    let rom_len_u32 = rom.len() as u32;

    tiles
        .par_iter()
        .flat_map_iter(|&(start, end)| {
            let mut local: Vec<u32> = Vec::new();
            let mut off = (start + 1) & !1;
            let limit = end.saturating_sub(8);
            while off < limit {
                match arch {
                    CpuArch::Tricore => {
                        let w0 = u32_le(rom, off);
                        if (w0 & 0x0FF) == 0x091 && ((w0 >> 8) & 0xF) == 0 {
                            let reg = (w0 >> 28) & 0xF;
                            let hi = (w0 >> 12) & 0xFFFF;
                            let w1 = u32_le(rom, off + 4);
                            let op1 = w1 & 0xFF;
                            if matches!(op1, 0xD9 | 0x19 | 0x39 | 0xC9) && ((w1 >> 12) & 0xF) == reg {
                                let off16 = (((w1 >> 22) & 0x3F) << 10)
                                    | (((w1 >> 28) & 0xF) << 6)
                                    | ((w1 >> 16) & 0x3F);
                                let off_s = if off16 >= 0x8000 {
                                    off16 as i32 - 0x10000
                                } else {
                                    off16 as i32
                                };
                                let addr = ((hi << 16) as i64 + off_s as i64) as u32;
                                local.push(addr);
                                off += 8;
                                continue;
                            }
                        }
                    }
                    CpuArch::PowerPcVle => {
                        let w0 = u32_be(rom, off);
                        if (w0 >> 26) == 28 && ((w0 >> 11) & 0x1F) == 28 {
                            let r_d = (w0 >> 21) & 0x1F;
                            if r_d != 0 {
                                let hi = (((w0 >> 16) & 0x1F) << 11) | (w0 & 0x7FF);
                                for delta in [4usize, 6, 8, 10] {
                                    if off + delta + 4 <= end {
                                        let w1 = u32_be(rom, off + delta);
                                        let p1 = w1 >> 26;
                                        if p1 == 28
                                            && ((w1 >> 11) & 0x1F) == 24
                                            && ((w1 >> 21) & 0x1F) == r_d
                                        {
                                            let lo = (((w1 >> 16) & 0x1F) << 11) | (w1 & 0x7FF);
                                            local.push((hi << 16) | lo);
                                            break;
                                        }
                                        if (p1 == 4 && ((w1 >> 16) & 0x1F) == r_d)
                                            || (matches!(p1, 0x12 | 0x14 | 0x16)
                                                && ((w1 >> 16) & 0x1F) == r_d)
                                        {
                                            let lo = (w1 & 0xFFFF) as i16 as i32;
                                            local.push(((hi << 16) as i64 + lo as i64) as u32);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    CpuArch::PowerPcBookE => {
                        if off.is_multiple_of(4) {
                            let w0 = u32_be(rom, off);
                            if (w0 >> 26) == 15 && ((w0 >> 16) & 0x1F) == 0 {
                                let r_d = (w0 >> 21) & 0x1F;
                                if r_d != 0 {
                                    let hi = w0 & 0xFFFF;
                                    let w1 = u32_be(rom, off + 4);
                                    let p1 = w1 >> 26;
                                    if p1 == 24 && ((w1 >> 16) & 0x1F) == r_d {
                                        local.push((hi << 16) | (w1 & 0xFFFF));
                                    } else if p1 == 14 && ((w1 >> 16) & 0x1F) == r_d {
                                        let lo = (w1 & 0xFFFF) as i16 as i32;
                                        local.push(((hi << 16) as i64 + lo as i64) as u32);
                                    }
                                }
                            }
                        }
                    }
                    CpuArch::SuperH => {
                        let hw = u16_be(rom, off);
                        if (hw >> 12) == 0xD {
                            let disp = (hw & 0xFF) as usize;
                            let lit = (off & !3) + 4 + disp * 4;
                            if lit + 4 <= rom.len() {
                                let target = u32_be(rom, lit);
                                if target >= 0x400 && target < rom_len_u32 {
                                    local.push(target);
                                }
                            }
                        }
                    }
                    CpuArch::Rh850V850 => {
                        let h0 = u16_le(rom, off);
                        if ((h0 >> 5) & 0x3F) == 0x32 && (h0 & 0x1F) == 0 {
                            let r_w = (h0 >> 11) & 0x1F;
                            if r_w != 0 {
                                let h1 = u16_le(rom, off + 2) as u32;
                                let h2 = u16_le(rom, off + 4);
                                if matches!((h2 >> 5) & 0x3F, 0x31 | 0x38 | 0x39 | 0x3A | 0x3B)
                                    && (h2 & 0x1F) == r_w
                                {
                                    let h3 = u16_le(rom, off + 6) as i16 as i32;
                                    let addr = ((h1 << 16) as i64 + h3 as i64) as u32;
                                    local.push(addr);
                                    off += 8;
                                    continue;
                                }
                            }
                        }
                    }
                    CpuArch::C166 => {
                        // Direct segment+offset patterns (e.g., MOV Rw, #off16; EXTP #seg) or 16-bit mem refs after DPP setup
                        if off + 4 <= end && rom[off] == 0xE6 && (rom[off + 1] >> 4) == 0xF {
                            let imm = u16_le(rom, off + 2) as u32;
                            if off >= 4 && rom[off - 4] == 0xE6 && rom[off - 3] <= 0x03 {
                                let dpp = (u16_le(rom, off - 2) as u32) & 0x03FF;
                                let full = (dpp << 14) | (imm & 0x3FFF);
                                local.push(full);
                            }
                        }
                    }
                    CpuArch::ArmCortex => {
                        if let Some(va) = extract_thumb2_movw_movt_va(rom, off, end) {
                            local.push(va);
                        }
                        let hw = u16_le(rom, off);
                        if (hw >> 11) == 0b01001 {
                            let lit = ((off + 4) & !3) + (hw & 0xFF) as usize * 4;
                            if lit + 4 <= rom.len() {
                                let target = u32_le(rom, lit);
                                if (0x400..0x1000_0000).contains(&target) {
                                    local.push(target);
                                }
                            }
                        }
                    }
                    CpuArch::M68k => {
                        if off + 6 <= end && is_m68k_abs32_loader(u16_be(rom, off)) {
                            let ptr = u32_be(rom, off + 2);
                            if (0x100..0x4000_0000).contains(&ptr) && ptr.is_multiple_of(2) {
                                local.push(ptr);
                            }
                        }
                    }
                    CpuArch::None => {}
                }
                off += 2;
            }
            local
        })
        .collect()
}

#[inline]
fn offset_in_ranges(off: usize, ranges: &[(usize, usize)]) -> bool {
    let idx = ranges.partition_point(|&(s, _)| s <= off);
    let lo = idx.saturating_sub(2);
    let hi = (idx + 2).min(ranges.len());
    ranges[lo..hi].iter().any(|&(s, e)| off >= s && off < e)
}

/// Automatically infers the virtual flash base mapping `(virtual_base + file_offset)`
/// by maximizing distinct code cross-references landing inside `cal_ranges`.
pub fn resolve_virtual_flash_base(
    rom_len: usize,
    raw_va: &[u32],
    cal_ranges: &[(usize, usize)],
) -> u32 {
    resolve_virtual_flash_base_with_priors(rom_len, raw_va, cal_ranges, &[])
}

fn resolve_virtual_flash_base_with_priors(
    rom_len: usize,
    raw_va: &[u32],
    cal_ranges: &[(usize, usize)],
    priors: &[u32],
) -> u32 {
    if rom_len == 0 {
        return 0;
    }
    if raw_va.is_empty() {
        return priors.first().copied().unwrap_or(0);
    }
    let cal_lo = cal_ranges.first().map(|r| r.0).unwrap_or(0);
    let cal_hi = cal_ranges.last().map(|r| r.1).unwrap_or(rom_len).max(cal_lo + 1);
    let cal_mid = (cal_lo + cal_hi) / 2;

    let mut candidates: Vec<u32> = priors.to_vec();
    for std_c in [
        0x0000_0000,
        0x8000_0000,
        0xA000_0000,
        0x0800_0000,
        0x0100_0000,
        0x0080_0000,
        0x0040_0000,
        0x0024_0000,
        0x0010_0000,
        0x08FC_0000,
        0x0900_0000,
    ] {
        if !candidates.contains(&std_c) {
            candidates.push(std_c);
        }
    }

    // Also add 64 KiB-aligned bank bases derived dynamically from top high-halfword clusters.
    let mut bank_hist: HashMap<u16, usize> = HashMap::new();
    for &va in raw_va {
        *bank_hist.entry((va >> 16) as u16).or_default() += 1;
    }
    let mut top_banks: Vec<(u16, usize)> = bank_hist.into_iter().collect();
    top_banks.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for &(hi, _) in top_banks.iter().take(12) {
        let bank_va = (hi as u32) << 16;
        // Skip obvious peripheral / RAM high-halfword blocks unless inside rom
        if bank_va >= 0xD000_0000 || (0x4000_0000..0x8000_0000).contains(&bank_va) {
            continue;
        }
        let shifted = bank_va.saturating_sub((cal_mid & !0xFFFF) as u32) & !0xFFFF;
        if !candidates.contains(&shifted) {
            candidates.push(shifted);
        }
        let pure_mb = bank_va & !0xF_FFFF;
        if !candidates.contains(&pure_mb) {
            candidates.push(pure_mb);
        }
    }

    let mut best_base = 0u32;
    let mut best_hits = 0usize;

    for &base in &candidates {
        let is_prior = priors.contains(&base);
        let mut hits = 0usize;
        let mut cal_hits = 0usize;
        for &va in raw_va {
            if va >= base {
                let foff = (va - base) as usize;
                if foff < rom_len {
                    hits += 1;
                    if offset_in_ranges(foff, cal_ranges) {
                        cal_hits += 1;
                    }
                }
            }
        }
        // Require a meaningful cluster before inferring a custom non-zero virtual base.
        let min_hits = if is_prior { 4 } else { 16 };
        if base != 0 && hits < min_hits {
            continue;
        }
        let std_bonus = if matches!(base, 0x0000_0000 | 0x8000_0000 | 0xA000_0000) {
            8
        } else {
            0
        };
        let prior_bonus = if is_prior { 48 } else { 0 };
        let score = cal_hits * 4 + hits + std_bonus + prior_bonus;
        if score > best_hits {
            best_hits = score;
            best_base = base;
        }
    }

    if best_base == 0 && !priors.is_empty() {
        return priors[0];
    }
    best_base
}

fn scan_virtual_pointer_arrays(
    rom: &[u8],
    base: u32,
    little_endian: bool,
    min_run: usize,
) -> Vec<(usize, usize, bool)> {
    let n = rom.len();
    if n < 16 {
        return Vec::new();
    }
    let word = |a: usize| -> u32 {
        if little_endian {
            u32_le(rom, a)
        } else {
            u32_be(rom, a)
        }
    };
    let mut out_map: BTreeMap<usize, usize> = BTreeMap::new();
    let mut a = 0usize;
    while a + 4 <= n {
        let raw = word(a);
        let mapped = raw.wrapping_sub(base) as usize;
        if raw < base || mapped < 0x400 || mapped >= n {
            a += 2;
            continue;
        }
        let mut seq = Vec::new();
        let mut p = a;
        while p + 4 <= n && seq.len() < 128 {
            let r = word(p);
            let m = r.wrapping_sub(base) as usize;
            if r < base || m < 0x400 || m >= n {
                break;
            }
            seq.push(m);
            p += 4;
        }
        let mut i = 0usize;
        while i + 1 < seq.len() {
            let d = seq[i + 1] as i64 - seq[i] as i64;
            let mut j = i + 1;
            while j + 1 < seq.len() && seq[j + 1] as i64 - seq[j] as i64 == d {
                j += 1;
            }
            if j - i + 1 >= min_run && (64..=16_384).contains(&d) {
                let stride = d as usize;
                for &t in &seq[i..=j] {
                    if t.is_multiple_of(2) && t.saturating_add(stride) <= n {
                        out_map.entry(t).or_insert(stride);
                    }
                }
            }
            i = if j == i { i + 1 } else { j };
        }
        a = p;
    }

    out_map
        .into_iter()
        .map(|(target, stride)| (target, stride, little_endian))
        .collect()
}

/// Runs Mini-Ghidra CPU architecture detection, virtual base resolution,
/// code cross-reference extraction, firmware container/RSA extraction, and
/// virtual pointer-array detection.
pub fn analyze_code_xrefs(rom: &[u8], cal_ranges: &[(usize, usize)]) -> CodeXrefReport {
    let t0 = Instant::now();
    if rom.len() < 64 {
        return CodeXrefReport::empty();
    }

    let containers = extract_firmware_containers(rom);
    let code_windows = collect_code_windows(rom, cal_ranges);
    let code_bytes_scanned: usize = code_windows.iter().map(|&(s, e)| e - s).sum();
    let (arch, confidence_pairs) = detect_cpu_arch(rom, &code_windows);

    if arch == CpuArch::None {
        return CodeXrefReport {
            arch,
            confidence_pairs: 0,
            inferred_flash_base: containers.base_priors.first().copied().unwrap_or(0),
            target_offsets: Vec::new(),
            virtual_pointer_arrays: Vec::new(),
            code_bytes_scanned,
            elapsed_ms: t0.elapsed().as_millis() as u64,
            firmware_blocks: containers.blocks,
            rsa_signature_ranges: containers.rsa_signature_ranges,
        };
    }

    let raw_va = extract_raw_va_candidates(rom, arch, &code_windows);
    let base = resolve_virtual_flash_base_with_priors(
        rom.len(),
        &raw_va,
        cal_ranges,
        &containers.base_priors,
    );

    let mut targets: Vec<usize> = raw_va
        .into_iter()
        .filter_map(|va| {
            va.checked_sub(base)
                .map(|o| o as usize)
                .filter(|&o| o >= 0x400 && o < rom.len())
        })
        .collect();
    targets.sort_unstable();
    targets.dedup();

    let mut virtual_pointer_arrays = Vec::new();
    if base > 0 {
        let default_le = matches!(
            arch,
            CpuArch::Tricore | CpuArch::Rh850V850 | CpuArch::C166 | CpuArch::ArmCortex
        );
        let le = containers.inferred_endian_le.unwrap_or(default_le);
        virtual_pointer_arrays = scan_virtual_pointer_arrays(rom, base, le, 3);
    }

    CodeXrefReport {
        arch,
        confidence_pairs,
        inferred_flash_base: base,
        target_offsets: targets,
        virtual_pointer_arrays,
        code_bytes_scanned,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        firmware_blocks: containers.blocks,
        rsa_signature_ranges: containers.rsa_signature_ranges,
    }
}
