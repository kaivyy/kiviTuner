//! Hyundai/Kia SIMK, Saab Trionic 5, and Isuzu Transtron OEM checksum routines.

use super::{
    find_subslice, u16_be, u16_le, u32_be, write_u16_be, write_u32_be, write_u32_le,
    ChecksumCoverage, OemChecksumBlock, OemChecksumReport,
};
use crate::primitives::crc16_arc;

/// Validates and repairs a chained multi-zone `SIMK` CRC-16/ARC table.
///
/// Reads initial seed (LE `u16`) at `init_address`, chains [`crc16_arc`] across
/// every `(start, stop)` byte range, and stores BE `u16` at `cks_address`.
pub fn simk_zones_checksum(
    rom: &mut [u8],
    cks_address: usize,
    init_address: usize,
    zones: &[(usize, usize)],
) -> Result<(u16, u16, bool), String> {
    if cks_address.checked_add(2).is_none_or(|e| e > rom.len())
        || init_address.checked_add(2).is_none_or(|e| e > rom.len())
    {
        return Err("SIMK checksum or init address out of bounds".to_string());
    }
    let stored_be = u16_be(rom, cks_address);
    let mut crc = u16_le(rom, init_address);

    for &(z_start, z_stop) in zones {
        if z_stop > rom.len() || z_start > z_stop {
            return Err("SIMK zone out of bounds".to_string());
        }
        crc = crc16_arc(&rom[z_start..z_stop], crc);
    }

    let valid = stored_be == crc;
    if !valid {
        write_u16_be(rom, cks_address, crc);
    }
    Ok((stored_be, crc, valid))
}

/// Calculates the Hyundai/Kia `SMARTRA` 6-digit immobilizer PIN from the last 6 digits of the VIN.
pub fn calculate_smartra_pin(last_6_vin_digits: u32) -> u32 {
    let mut output = last_6_vin_digits;
    for _ in 0..=0x27 {
        let msb_set = (output >> 31) != 0;
        output <<= 1;
        if msb_set {
            output ^= 0x7798_2990;
        }
    }
    output % 1_000_000
}

fn find_simk_layout(rom: &[u8]) -> Option<(usize, usize, usize, usize)> {
    if rom.len() > 0x8_0004 {
        return None;
    }
    let has_tag = find_subslice(rom, b"SIMK", 0).is_some()
        || find_subslice(rom, b"5WP4", 0).is_some()
        || find_subslice(rom, b"ca65", 0).is_some()
        || find_subslice(rom, b"ca66", 0).is_some()
        || find_subslice(rom, b"ca67", 0).is_some();
    if rom.len() >= 0x2_0000 && has_tag {
        return Some((0x1FFE0, 0x10000, 0x10004, 0x1FFE0));
    }
    if rom.len() >= 0x4000 && has_tag {
        return Some((rom.len() - 2, 0x100, 0x102, rom.len() - 2));
    }
    None
}

fn simk_report(cks_addr: usize, z_start: usize, z_stop: usize, stored: u16, calc: u16) -> OemChecksumReport {
    let ok = stored == calc;
    OemChecksumReport {
        algorithm_id: "hyundai_simk4x".to_string(),
        algorithm_name: "Hyundai/Kia Siemens SIMK41/43/2K CRC16-ARC".to_string(),
        family: "Siemens Hyundai/Kia".to_string(),
        variant: "SIMK Calibration Chained CRC16-ARC".to_string(),
        blocks: vec![OemChecksumBlock {
            label: "SIMK Calibration Zone CRC16-ARC".to_string(),
            start: z_start,
            end: z_stop.saturating_sub(1),
            store_offset: Some(cks_addr),
            stored: Some(stored as u32),
            computed: Some(calc as u32),
            width_bits: 16,
            correctable: true,
            ok,
            status: if ok { "ok" } else { "stale" }.to_string(),
        }],
        all_ok: ok,
        notes: vec![
            "Calibration CRC16-ARC check; full SIMK program flash zone permutation (.sie lineswap) requires flasher handling.".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    }
}

pub fn verify_simk4x(rom: &[u8]) -> Option<OemChecksumReport> {
    let (cks_addr, init_addr, z_start, z_stop) = find_simk_layout(rom)?;
    let stored = u16_be(rom, cks_addr);
    let init = u16_le(rom, init_addr);
    let calc = crc16_arc(&rom[z_start..z_stop], init);
    Some(simk_report(cks_addr, z_start, z_stop, stored, calc))
}

pub fn auto_detect_simk4x(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() < 0x2_0000 {
        return None;
    }
    verify_simk4x(rom)
}

pub fn repair_simk4x(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let (cks_addr, init_addr, z_start, z_stop) =
        find_simk_layout(rom).ok_or_else(|| "ROM does not match SIMK4x layout signature".to_string())?;
    let mut out = rom.to_vec();
    let (_, calc, _) = simk_zones_checksum(&mut out, cks_addr, init_addr, &[(z_start, z_stop)])?;
    Ok((out, simk_report(cks_addr, z_start, z_stop, calc, calc)))
}

/// Locates Trionic 5 end marker `[0x4E, 0xFA, 0xFB, 0xCC]` and computes BE32 byte sum.
pub fn calculate_trionic5_bin_checksum(bin: &[u8]) -> Result<[u8; 4], &'static str> {
    let marker = [0x4E, 0xFA, 0xFB, 0xCC];
    let pos = bin
        .windows(4)
        .position(|w| w == marker)
        .ok_or("Could not find Trionic 5 end marker (0x4E 0xFA 0xFB 0xCC)")?;
    let code_len = pos + 3;
    let sum: u32 = bin[..=code_len].iter().fold(0u32, |acc, &b| acc.wrapping_add(b as u32));
    Ok(sum.to_be_bytes())
}

fn find_trionic5_layout(rom: &[u8]) -> Option<(usize, usize, u32, u32)> {
    let marker = [0x4E, 0xFA, 0xFB, 0xCC];
    let pos = rom.windows(4).position(|w| w == marker)?;
    let code_end = pos + 3;
    let cks_off = rom.len().checked_sub(4)?;
    if code_end >= cks_off {
        return None;
    }
    let stored = u32_be(rom, cks_off);
    let calc = u32::from_be_bytes(calculate_trionic5_bin_checksum(rom).ok()?);
    Some((code_end, cks_off, stored, calc))
}

fn trionic5_report(code_end: usize, cks_off: usize, stored: u32, calc: u32) -> OemChecksumReport {
    let ok = stored == calc;
    OemChecksumReport {
        algorithm_id: "saab_trionic5".to_string(),
        algorithm_name: "Saab Trionic 5 End-Marker BE32 Sum".to_string(),
        family: "Saab Trionic".to_string(),
        variant: "M68332 Trionic 5".to_string(),
        blocks: vec![OemChecksumBlock {
            label: "Trionic 5 Marker Checksum".to_string(),
            start: 0,
            end: code_end,
            store_offset: Some(cks_off),
            stored: Some(stored),
            computed: Some(calc),
            width_bits: 32,
            correctable: true,
            ok,
            status: if ok { "ok" } else { "stale" }.to_string(),
        }],
        all_ok: ok,
        notes: vec![],
        coverage: ChecksumCoverage::Full,
        flasher_may_be_required: false,
    }
}

pub fn verify_trionic5(rom: &[u8]) -> Option<OemChecksumReport> {
    let (code_end, cks_off, stored, calc) = find_trionic5_layout(rom)?;
    Some(trionic5_report(code_end, cks_off, stored, calc))
}

pub fn auto_detect_trionic5(rom: &[u8]) -> Option<OemChecksumReport> {
    let (code_end, cks_off, stored, calc) = find_trionic5_layout(rom)?;
    if stored == calc || matches!(rom.len(), 0x2_0000 | 0x4_0000) {
        Some(trionic5_report(code_end, cks_off, stored, calc))
    } else {
        None
    }
}

pub fn repair_trionic5(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let (code_end, cks_off, _, calc) =
        find_trionic5_layout(rom).ok_or_else(|| "ROM does not match Trionic 5 marker layout".to_string())?;
    let mut out = rom.to_vec();
    write_u32_be(&mut out, cks_off, calc);
    Ok((out, trionic5_report(code_end, cks_off, calc, calc)))
}

fn transtron_layout(rom: &[u8]) -> Result<(usize, usize, usize), String> {
    let (start, end, csum_off) = match rom.len() {
        0x08_0000 => (0x00_0000usize, 0x08_0000usize, 0x07_FEFCusize),
        0x10_0000 => {
            if rom[0x02_0000] == 0x2F {
                (0x00_0000, 0x10_0000, 0x00_FFEC)
            } else {
                (0x02_0000, 0x10_0000, 0x0F_FEFC)
            }
        }
        0x18_0000 => (0x02_0000, 0x18_0000, 0x17_FEFC),
        0x20_0000 => (0x04_0000, 0x20_0000, 0x1F_FEFC),
        0x28_0000 => {
            if rom[0x07_FFFC..0x08_0000] == [0xFF, 0xFF, 0xFF, 0xFF] {
                (0x08_0000, 0x28_0000, 0x27_FEFC)
            } else {
                (0x03_0000, 0x28_0000, 0x27_FEFC)
            }
        }
        0x3C_0000 => (0x03_0000, 0x3C_0000, 0x3B_FEFC),
        other => return Err(format!("Unsupported Isuzu Transtron ROM size: 0x{other:X}")),
    };
    if !csum_off.is_multiple_of(4) || csum_off.checked_add(4).is_none_or(|e| e > rom.len()) {
        return Err(format!("Unaligned or out-of-bounds Isuzu Transtron checksum offset 0x{csum_off:X}"));
    }
    Ok((start, end, csum_off))
}

fn transtron_sum32(rom: &[u8], start: usize, end: usize) -> u32 {
    rom[start..end]
        .as_chunks::<4>()
        .0
        .iter()
        .fold(0u32, |acc, c| acc.wrapping_add(u32::from_be_bytes(*c)))
}

/// Verifies and corrects Isuzu Transtron BE32 zero-sum checksum across supported ROM sizes.
pub fn correct_isuzu_transtron_rom_checksum(rom: &mut [u8]) -> Result<bool, String> {
    let (start, end, csum_off) = transtron_layout(rom)?;
    let sum32 = transtron_sum32(rom, start, end);
    if sum32 == 0 {
        return Ok(false);
    }
    let old_w = u32_be(rom, csum_off);
    let new_w = old_w.wrapping_sub(sum32);
    write_u32_be(rom, csum_off, new_w);
    Ok(true)
}

fn transtron_report(start: usize, end: usize, csum_off: usize, stored: u32, computed: u32) -> OemChecksumReport {
    let ok = stored == computed;
    OemChecksumReport {
        algorithm_id: "isuzu_transtron".to_string(),
        algorithm_name: "Isuzu Transtron SH705x/SH725xx BE32 Zero-Sum".to_string(),
        family: "Isuzu Transtron".to_string(),
        variant: format!("{} KiB", end / 1024),
        blocks: vec![OemChecksumBlock {
            label: "Transtron BE32 Balanced Word".to_string(),
            start,
            end: end.saturating_sub(1),
            store_offset: Some(csum_off),
            stored: Some(stored),
            computed: Some(computed),
            width_bits: 32,
            correctable: true,
            ok,
            status: if ok { "ok" } else { "stale" }.to_string(),
        }],
        all_ok: ok,
        notes: vec![],
        coverage: ChecksumCoverage::Full,
        flasher_may_be_required: false,
    }
}

pub fn verify_isuzu_transtron(rom: &[u8]) -> Option<OemChecksumReport> {
    let (start, end, csum_off) = transtron_layout(rom).ok()?;
    let sum32 = transtron_sum32(rom, start, end);
    let stored = u32_be(rom, csum_off);
    let expected = stored.wrapping_sub(sum32);
    Some(transtron_report(start, end, csum_off, stored, expected))
}

pub fn auto_detect_isuzu_transtron(rom: &[u8]) -> Option<OemChecksumReport> {
    let rep = verify_isuzu_transtron(rom)?;
    let has_marker = find_subslice(rom, b"TRANSTRON", 0).is_some()
        || find_subslice(rom, b"ISUZU", 0).is_some()
        || find_subslice(rom, b"4JJ1", 0).is_some();
    if rep.all_ok || has_marker {
        Some(rep)
    } else {
        None
    }
}

pub fn repair_isuzu_transtron(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let (start, end, csum_off) = transtron_layout(rom)?;
    let mut out = rom.to_vec();
    let _ = correct_isuzu_transtron_rom_checksum(&mut out)?;
    let val = u32_be(&out, csum_off);
    Ok((out, transtron_report(start, end, csum_off, val, val)))
}

// ===========================================================================
// 5. Saab Trionic 7 (512 KiB M68332, backward TLV footer + FB BE32 + F2 Keyed XOR)
// ===========================================================================

const TRIONIC7_SIZE: usize = 0x8_0000;
const TRIONIC7_KEYS: [u32; 8] = [
    0x8118_4224,
    0x2442_1881,
    0xC33C_6666,
    0x3CC3_C3C3,
    0x1188_2244,
    0x1824_1824,
    0x8421_1248,
    0x1234_5678,
];

struct Trionic7Footer {
    fw_len: usize,
    fb_off: usize,
    fb_stored: u32,
    f2_off: usize,
    f2_stored: u32,
    has_rom_end_tag: bool,
}

fn parse_trionic7_footer(rom: &[u8]) -> Option<Trionic7Footer> {
    if rom.len() != TRIONIC7_SIZE {
        return None;
    }
    let mut pos = TRIONIC7_SIZE;
    let mut fw_len = None;
    let mut fb = None;
    let mut f2 = None;
    let mut has_rom_end_tag = false;
    for _ in 0..24 {
        if pos < 2 {
            break;
        }
        let flen = rom[pos - 1] as usize;
        let fid = rom[pos - 2];
        if flen == 0 || flen > 64 || pos < flen + 2 {
            break;
        }
        let val_start = pos - 2 - flen;
        let val_rev: Vec<u8> = rom[val_start..pos - 2].iter().copied().rev().collect();
        if val_rev.len() == 4 {
            let v = u32::from_be_bytes([val_rev[0], val_rev[1], val_rev[2], val_rev[3]]);
            match fid {
                0xFE => fw_len = Some(v as usize),
                0xFC => has_rom_end_tag = v == 0x0007_FFFF,
                0xFB => fb = Some((val_start, v)),
                0xF2 => f2 = Some((val_start, v)),
                _ => {}
            }
        }
        pos = val_start;
        if pos >= 2 && rom[pos - 1] == 0xFF && rom[pos - 2] == 0xFF {
            break;
        }
    }
    let fw_len = fw_len?;
    if !(0x1_0000..=0x7_FF00).contains(&fw_len) || fw_len % 4 != 0 {
        return None;
    }
    let (fb_off, fb_stored) = fb?;
    let (f2_off, f2_stored) = f2?;
    Some(Trionic7Footer {
        fw_len,
        fb_off,
        fb_stored,
        f2_off,
        f2_stored,
        has_rom_end_tag,
    })
}

fn eval_trionic7_sums(rom: &[u8], fw_len: usize) -> (u32, u32) {
    let mut fb_sum = 0u32;
    let mut f2_acc = 0u32;
    let mut ki = 1usize;
    let mut i = 0usize;
    while i + 4 <= fw_len {
        let w = u32_be(rom, i);
        fb_sum = fb_sum.wrapping_add(w);
        f2_acc = f2_acc.wrapping_add(w ^ TRIONIC7_KEYS[ki]);
        ki = if ki >= 7 { 0 } else { ki + 1 };
        i += 4;
    }
    let f2_calc = (f2_acc ^ 0x4031_4081).wrapping_sub(0x7FEF_DFD0);
    (fb_sum, f2_calc)
}

/// Verifies Saab Trionic 7 (M68332 512 KiB) backward TLV footer and `0xFB` / `0xF2` dual checksums.
pub fn verify_saab_trionic7(rom: &[u8]) -> Option<OemChecksumReport> {
    let ft = parse_trionic7_footer(rom)?;
    let (fb_calc, f2_calc) = eval_trionic7_sums(rom, ft.fw_len);
    let fb_ok = ft.fb_stored == fb_calc;
    let f2_ok = ft.f2_stored == f2_calc;
    let blocks = vec![
        OemChecksumBlock {
            label: "Trionic 7 Layer-1 BE32 Sum (0xFB)".to_string(),
            start: 0,
            end: ft.fw_len.saturating_sub(1),
            store_offset: Some(ft.fb_off),
            stored: Some(ft.fb_stored),
            computed: Some(fb_calc),
            width_bits: 32,
            correctable: true,
            ok: fb_ok,
            status: if fb_ok { "ok" } else { "stale" }.to_string(),
        },
        OemChecksumBlock {
            label: "Trionic 7 Layer-2 Keyed XOR (0xF2)".to_string(),
            start: 0,
            end: ft.fw_len.saturating_sub(1),
            store_offset: Some(ft.f2_off),
            stored: Some(ft.f2_stored),
            computed: Some(f2_calc),
            width_bits: 32,
            correctable: true,
            ok: f2_ok,
            status: if f2_ok { "ok" } else { "stale" }.to_string(),
        },
    ];
    let all_ok = fb_ok && f2_ok;
    Some(OemChecksumReport {
        algorithm_id: "saab_trionic7".to_string(),
        algorithm_name: "Saab Trionic 7 (M68332 Footer 0xFB BE32 + 0xF2 Keyed XOR)".to_string(),
        family: "Saab Trionic".to_string(),
        variant: format!("512 KiB (fw_len=0x{:X})", ft.fw_len),
        blocks,
        all_ok,
        notes: vec![
            "TLV footer parsed backward from 0x80000; both 0xFB and 0xF2 fields stored byte-reversed in footer.".to_string(),
        ],
        coverage: ChecksumCoverage::Full,
        flasher_may_be_required: false,
    })
}

/// Signature-gated Trionic 7 detector for `auto_detect_oem_checksums`.
pub fn auto_detect_saab_trionic7(rom: &[u8]) -> Option<OemChecksumReport> {
    let ft = parse_trionic7_footer(rom)?;
    if ft.has_rom_end_tag {
        verify_saab_trionic7(rom)
    } else {
        None
    }
}

/// Repairs both `0xFB` and `0xF2` Trionic 7 footer checksum fields (byte-reversed in TLV footer).
pub fn repair_saab_trionic7(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let ft = parse_trionic7_footer(rom)
        .ok_or_else(|| "ROM does not match Saab Trionic 7 backward TLV footer layout".to_string())?;
    let mut out = rom.to_vec();
    let (fb_calc, f2_calc) = eval_trionic7_sums(&out, ft.fw_len);
    write_u32_le(&mut out, ft.fb_off, fb_calc);
    write_u32_le(&mut out, ft.f2_off, f2_calc);
    let rep = verify_saab_trionic7(&out)
        .ok_or_else(|| "Saab Trionic 7 post-repair verification failed".to_string())?;
    Ok((out, rep))
}
