//! Continental / Siemens MPC555 & TriCore CRC-32/MPEG-2 container checksum engines:
//! - **BMW Siemens MS45 / MS45.1** (`1 MiB` full & `118,784 B` partial calibration)
//! - **BMW Siemens MSD80 / MSD81 / MSV80 / MSV90** (`2 MiB` full & `255,744 B` partial calibration)
//! - **Hyundai / Kia Continental SIM2K-250 / SIM2K-260** (`2.5 MiB` / `2.62 MiB`)
//!
//! All three share Siemens/Continental's `CRC-32/MPEG-2` (`0x04C11DB7`, no xor_out) descriptor table
//! architecture over absolute MCU memory address spans.

use super::{
    find_subslice, u32_be, u32_le, write_u32_be, write_u32_le, ChecksumCoverage, OemChecksumBlock,
    OemChecksumReport,
};
use crate::primitives::crc32_mpeg2;

fn eval_mpeg2_areas(rom: &[u8], init: u32, areas: &[(usize, usize)]) -> u32 {
    let mut crc = init;
    for &(s, e) in areas {
        crc = crc32_mpeg2(&rom[s..=e], crc);
    }
    crc
}

// ===========================================================================
// 1. BMW Siemens MS45 / MS45.1 (1 MiB Full & 118,784 B Partial Calibration)
// ===========================================================================

const MS45_FULL_SIZE: usize = 1_048_576;
const MS45_PARTIAL_SIZE: usize = 118_784;

struct Mpeg2Desc {
    label: String,
    store_offset: usize,
    init: u32,
    stored: u32,
    computed: u32,
    start: usize,
    end: usize,
}

fn parse_ms45_be_desc(
    rom: &[u8],
    hoff: usize,
    init: u32,
    cal_shift: usize,
    label: &str,
) -> Option<Mpeg2Desc> {
    if hoff + 16 > rom.len() {
        return None;
    }
    let stored = u32_be(rom, hoff);
    let cnt = u32_be(rom, hoff + 4) as usize;
    if !(1..=8).contains(&cnt)
        || (hoff + 8).checked_add(cnt * 8).is_none_or(|end| end > rom.len())
        || stored == 0
        || stored == 0xFFFF_FFFF
    {
        return None;
    }
    let mut areas = Vec::with_capacity(cnt);
    let mut min_s = usize::MAX;
    let mut max_e = 0usize;
    for k in 0..cnt {
        let sa = u32_be(rom, hoff + 8 + k * 8);
        let ea = u32_be(rom, hoff + 12 + k * 8);
        if (sa >> 24) < 0xFE || ea < sa {
            return None;
        }
        let s_raw = (sa & 0x000F_FFFF) as usize;
        let e_raw = (ea & 0x000F_FFFF) as usize;
        if s_raw < cal_shift || e_raw < cal_shift {
            return None;
        }
        let sr = s_raw - cal_shift;
        let er = e_raw - cal_shift;
        if sr > er || er >= rom.len() {
            return None;
        }
        min_s = min_s.min(sr);
        max_e = max_e.max(er);
        areas.push((sr, er));
    }
    let computed = eval_mpeg2_areas(rom, init, &areas);
    Some(Mpeg2Desc {
        label: label.to_string(),
        store_offset: hoff,
        init,
        stored,
        computed,
        start: min_s,
        end: max_e,
    })
}

fn find_ms45_descriptors(rom: &[u8]) -> Option<(&'static str, Vec<Mpeg2Desc>)> {
    match rom.len() {
        MS45_FULL_SIZE => {
            let boot = parse_ms45_be_desc(rom, 0x1F800, 0xFFFF_FFFF, 0, "MS45 Boot @0x1F800")?;
            let prog = parse_ms45_be_desc(rom, 0x20000, 0x0001_0001, 0, "MS45 Program @0x20000")?;
            let cal = parse_ms45_be_desc(rom, 0x40100, 0xFFFF_FFFF, 0, "MS45 Calibration @0x40100")?;
            Some(("1 MiB Full", vec![boot, prog, cal]))
        }
        MS45_PARTIAL_SIZE => {
            let cal = parse_ms45_be_desc(rom, 0x100, 0xFFFF_FFFF, 0x4_0000, "MS45 Partial Calibration @0x100")?;
            Some(("118 KiB Partial", vec![cal]))
        }
        _ => None,
    }
}

pub fn verify_ms45(rom: &[u8]) -> Option<OemChecksumReport> {
    let (variant, descs) = find_ms45_descriptors(rom)?;
    let blocks: Vec<OemChecksumBlock> = descs
        .iter()
        .map(|d| {
            let ok = d.stored == d.computed;
            OemChecksumBlock {
                label: d.label.clone(),
                start: d.start,
                end: d.end,
                store_offset: Some(d.store_offset),
                stored: Some(d.stored),
                computed: Some(d.computed),
                width_bits: 32,
                correctable: true,
                ok,
                status: if ok { "ok" } else { "stale" }.to_string(),
            }
        })
        .collect();
    let all_ok = blocks.iter().all(|b| b.ok);
    Some(OemChecksumReport {
        algorithm_id: "bmw_ms45".to_string(),
        algorithm_name: "BMW Siemens MS45 / MS45.1 (CRC-32/MPEG-2)".to_string(),
        family: "Siemens BMW".to_string(),
        variant: variant.to_string(),
        blocks,
        all_ok,
        notes: vec![
            "BMW MPC555 MS45/MS45.1 big-endian CRC-32/MPEG-2 descriptors (Boot/Program/Calibration).".to_string(),
            "Boot/Program descriptors include external RSA-512 signatures preserved unmodified; flasher RSA bypass may be required.".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

pub fn repair_ms45(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let (_, descs) = find_ms45_descriptors(rom)
        .ok_or_else(|| "ROM does not match BMW Siemens MS45 layout".to_string())?;
    let mut out = rom.to_vec();
    for d in descs {
        let mut crc_areas = Vec::new();
        let cnt = u32_be(&out, d.store_offset + 4) as usize;
        let cal_shift = if out.len() == MS45_PARTIAL_SIZE { 0x4_0000 } else { 0 };
        for k in 0..cnt {
            let sr = ((u32_be(&out, d.store_offset + 8 + k * 8) & 0x000F_FFFF) as usize) - cal_shift;
            let er = ((u32_be(&out, d.store_offset + 12 + k * 8) & 0x000F_FFFF) as usize) - cal_shift;
            crc_areas.push((sr, er));
        }
        let calc = eval_mpeg2_areas(&out, d.init, &crc_areas);
        write_u32_be(&mut out, d.store_offset, calc);
    }
    let rep = verify_ms45(&out).ok_or_else(|| "MS45 post-repair verify failed".to_string())?;
    Ok((out, rep))
}

// ===========================================================================
// Shared TriCore LE Descriptor Parser for MSD80/81 & SIM2K-250/260
// ===========================================================================

fn parse_tricore_le_mpeg2_desc(
    rom: &[u8],
    hoff: usize,
    max_cnt: usize,
    addr_mask: u32,
    sub_shift: usize,
    label: &str,
) -> Option<Mpeg2Desc> {
    if hoff + 20 > rom.len() {
        return None;
    }
    let init = u32_le(rom, hoff);
    if !matches!(init, 0x0000_0000 | 0xFFFF_FFFF) {
        return None;
    }
    let stored = u32_le(rom, hoff + 4);
    let cnt = u32_le(rom, hoff + 8) as usize;
    if !(1..=max_cnt).contains(&cnt)
        || rom[hoff + 9..hoff + 12] != [0, 0, 0]
        || (hoff + 12).checked_add(cnt * 8).is_none_or(|end| end > rom.len())
        || stored == 0
        || stored == 0xFFFF_FFFF
    {
        return None;
    }

    let first_s = u32_le(rom, hoff + 12);
    if !matches!(first_s >> 28, 0x8 | 0xA) {
        return None;
    }

    let mut areas = Vec::with_capacity(cnt);
    let mut min_s = usize::MAX;
    let mut max_e = 0usize;
    for k in 0..cnt {
        let sa = u32_le(rom, hoff + 12 + k * 8);
        let ea = u32_le(rom, hoff + 16 + k * 8);
        if !matches!(sa >> 28, 0x8 | 0xA) || ea <= sa {
            return None;
        }
        let s_raw = (sa & addr_mask) as usize;
        let e_raw = (ea & addr_mask) as usize;
        if s_raw < sub_shift || e_raw < sub_shift {
            return None;
        }
        let sr = s_raw - sub_shift;
        let er = e_raw - sub_shift;
        if sr > er || er >= rom.len() {
            return None;
        }
        min_s = min_s.min(sr);
        max_e = max_e.max(er);
        areas.push((sr, er));
    }
    let computed = eval_mpeg2_areas(rom, init, &areas);
    Some(Mpeg2Desc {
        label: label.to_string(),
        store_offset: hoff + 4,
        init,
        stored,
        computed,
        start: min_s,
        end: max_e,
    })
}

fn repair_tricore_mpeg2_descs(
    rom: &[u8],
    descs: &[Mpeg2Desc],
    addr_mask: u32,
    sub_shift: usize,
) -> Vec<u8> {
    let mut out = rom.to_vec();
    for d in descs {
        let hoff = d.store_offset - 4;
        let cnt = u32_le(&out, hoff + 8) as usize;
        let mut areas = Vec::with_capacity(cnt);
        for k in 0..cnt {
            let sr = ((u32_le(&out, hoff + 12 + k * 8) & addr_mask) as usize) - sub_shift;
            let er = ((u32_le(&out, hoff + 16 + k * 8) & addr_mask) as usize) - sub_shift;
            areas.push((sr, er));
        }
        let calc = eval_mpeg2_areas(&out, d.init, &areas);
        write_u32_le(&mut out, d.store_offset, calc);
    }
    out
}

fn descs_to_blocks(descs: Vec<Mpeg2Desc>) -> Vec<OemChecksumBlock> {
    descs
        .into_iter()
        .map(|d| {
            let ok = d.stored == d.computed;
            OemChecksumBlock {
                label: d.label,
                start: d.start,
                end: d.end,
                store_offset: Some(d.store_offset),
                stored: Some(d.stored),
                computed: Some(d.computed),
                width_bits: 32,
                correctable: true,
                ok,
                status: if ok { "ok" } else { "stale" }.to_string(),
            }
        })
        .collect()
}

// ===========================================================================
// 2. BMW Siemens MSD80 / MSD81 / MSV80 / MSV90
// ===========================================================================

const MSD80_FULL_SIZE: usize = 2_097_152;
const MSD80_PARTIAL_SIZE: usize = 255_744;
const MSD80_BIMMERLABS_PARTIAL_SIZE: usize = 255_952;

fn find_msd80_descriptors(rom: &[u8]) -> Option<(&'static str, usize, Vec<Mpeg2Desc>)> {
    match rom.len() {
        MSD80_FULL_SIZE => {
            let mut descs = Vec::new();
            for (hoff, lbl) in [
                (0x00300usize, "MSD80/81 Boot #1 @0x300"),
                (0x0C300usize, "MSD80/81 Boot #2 @0xC300"),
                (0x20300usize, "MSD80/81 Program #1 @0x20300"),
                (0x40300usize, "MSD80/81 Calibration @0x40300"),
                (0x80300usize, "MSD80/81 ASW @0x80300"),
            ] {
                if let Some(d) = parse_tricore_le_mpeg2_desc(rom, hoff, 32, 0x00FF_FFFF, 0, lbl) {
                    descs.push(d);
                }
            }
            // Family guard: MSD80/81 CAL descriptor @0x40300 covers 0xA0040700 (init=0xFFFFFFFF),
            // or ASW descriptor @0x80300 has cnt >= 10 covering 0x80020000.
            let is_msd80 = descs.iter().any(|d| d.store_offset == 0x40304 && d.start == 0x40700)
                || descs.iter().any(|d| d.store_offset == 0x80304 && d.start == 0x20000);
            if !is_msd80 || descs.len() < 2 {
                return None;
            }
            Some(("2 MiB Full Flash", 0, descs))
        }
        MSD80_PARTIAL_SIZE | MSD80_BIMMERLABS_PARTIAL_SIZE => {
            if rom.len() == MSD80_BIMMERLABS_PARTIAL_SIZE
                && !rom[MSD80_PARTIAL_SIZE..].starts_with(b"BIMMERLABS")
            {
                return None;
            }
            let d = parse_tricore_le_mpeg2_desc(
                rom,
                0x300,
                16,
                0x000F_FFFF,
                0x4_0000,
                "MSD80/81/MSV80 Partial Calibration @0x300",
            )?;
            if d.init != 0xFFFF_FFFF || d.start != 0x700 || d.end >= MSD80_PARTIAL_SIZE {
                return None;
            }
            let variant = if rom.len() == MSD80_BIMMERLABS_PARTIAL_SIZE {
                "250 KiB Partial Calibration (+Signature Trailer)"
            } else {
                "250 KiB Partial Calibration"
            };
            Some((variant, 0x4_0000, vec![d]))
        }
        _ => None,
    }
}

pub fn verify_msd80(rom: &[u8]) -> Option<OemChecksumReport> {
    let (variant, _, descs) = find_msd80_descriptors(rom)?;
    let blocks = descs_to_blocks(descs);
    let all_ok = blocks.iter().all(|b| b.ok);
    Some(OemChecksumReport {
        algorithm_id: "bmw_msd80".to_string(),
        algorithm_name: "BMW Siemens MSD80 / MSD81 / MSV80 / MSV90 (CRC-32/MPEG-2)".to_string(),
        family: "Siemens BMW".to_string(),
        variant: variant.to_string(),
        blocks,
        all_ok,
        notes: vec![
            "BMW TriCore MSD80/MSD81/MSV80/MSV90 CRC-32/MPEG-2 block integrity; RSA zones preserved (flasher may still be required).".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

pub fn repair_msd80(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let (_, sub_shift, descs) = find_msd80_descriptors(rom)
        .ok_or_else(|| "ROM does not match BMW Siemens MSD80/MSD81 layout".to_string())?;
    let mask = if sub_shift > 0 { 0x000F_FFFF } else { 0x00FF_FFFF };
    let out = repair_tricore_mpeg2_descs(rom, &descs, mask, sub_shift);
    let rep = verify_msd80(&out).ok_or_else(|| "MSD80 post-repair verify failed".to_string())?;
    Ok((out, rep))
}

// ===========================================================================
// 3. Hyundai / Kia Continental SIM2K-250 / SIM2K-260
// ===========================================================================

const SIM2K250_SIZE_A: usize = 2_621_440;
const SIM2K250_SIZE_B: usize = 2_752_528;

fn find_sim2k250_descriptors(rom: &[u8]) -> Option<Vec<Mpeg2Desc>> {
    if rom.len() != SIM2K250_SIZE_A && rom.len() != SIM2K250_SIZE_B {
        return None;
    }
    let mut descs = Vec::new();
    for (hoff, lbl) in [
        (0x00_0300usize, "SIM2K-250 Boot #1 @0x300"),
        (0x01_0300usize, "SIM2K-250 Boot #2 @0x10300"),
        (0x02_0300usize, "SIM2K-250 ASW #1 @0x20300"),
        (0x04_0300usize, "SIM2K-250 ASW #2 @0x40300"),
        (0x20_0400usize, "SIM2K-250 Calibration @0x200400"),
    ] {
        if let Some(d) = parse_tricore_le_mpeg2_desc(rom, hoff, 16, 0x00FF_FFFF, 0, lbl) {
            descs.push(d);
        }
    }
    // Require Calibration descriptor @0x200400 (0x200700..) to identify SIM2K-250/260 uniquely.
    let has_cal = descs
        .iter()
        .any(|d| d.store_offset == 0x20_0404 && d.start >= 0x20_0000);
    if has_cal {
        Some(descs)
    } else {
        None
    }
}

pub fn verify_sim2k250(rom: &[u8]) -> Option<OemChecksumReport> {
    let descs = find_sim2k250_descriptors(rom)?;
    let variant = if rom.len() == SIM2K250_SIZE_B {
        "2.62 MiB Container"
    } else {
        "2.5 MiB Container"
    };
    let blocks = descs_to_blocks(descs);
    let all_ok = blocks.iter().all(|b| b.ok);
    Some(OemChecksumReport {
        algorithm_id: "hyundai_sim2k250".to_string(),
        algorithm_name: "Hyundai/Kia Continental SIM2K-250 / SIM2K-260 (CRC-32/MPEG-2)".to_string(),
        family: "Continental Hyundai/Kia".to_string(),
        variant: variant.to_string(),
        blocks,
        all_ok,
        notes: vec![
            "SIM2K-250/260 TriCore CRC-32/MPEG-2 block integrity; OEM RSA zones preserved (flasher unlock may still be required).".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

pub fn repair_sim2k250(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let descs = find_sim2k250_descriptors(rom)
        .ok_or_else(|| "ROM does not match Hyundai/Kia SIM2K-250/260 layout".to_string())?;
    let out = repair_tricore_mpeg2_descs(rom, &descs, 0x00FF_FFFF, 0);
    let rep = verify_sim2k250(&out).ok_or_else(|| "SIM2K-250 post-repair verify failed".to_string())?;
    Ok((out, rep))
}

// ===========================================================================
// 5. Ford Continental SID208 / SID209 (TriCore MPEG-2 + 64-bit Accumulator MAC)
// ===========================================================================

const SID209_SIZE: usize = 0x40_0000;
const SID208_SIZE: usize = 0x20_0000;
const SID_MAC_SEED: u64 = 0x0123_4567_89AB_CDEF;
const SID_MAC_SENTINEL: [u8; 8] = [0x67, 0x45, 0x23, 0x01, 0xEF, 0xCD, 0xAB, 0x89];

fn sid20x_addr_to_off(addr: u32, rom_len: usize) -> Option<usize> {
    let off = if matches!(addr, 0x8000_0000..=0x803F_FFFF | 0xA000_0000..=0xA03F_FFFF) {
        (addr & 0x003F_FFFF) as usize
    } else if matches!(addr, 0x8080_0000..=0x809F_FFFF | 0xA080_0000..=0xA09F_FFFF) {
        (addr & 0x007F_FFFF) as usize + 0x20_0000
    } else {
        return None;
    };
    (off < rom_len).then_some(off)
}

struct Sid20xMacSlot {
    store_off: usize,
    blk: OemChecksumBlock,
}

fn compute_sid20x_mac_spans(rom: &[u8], tbl_off: usize) -> Option<(u64, usize, usize)> {
    let mut acc = SID_MAC_SEED;
    let mut spans = 0usize;
    let mut min_s = usize::MAX;
    let mut max_e = 0usize;
    let mut pos = tbl_off;
    while pos + 8 <= rom.len() && spans < 8 {
        let sa = u32_le(rom, pos);
        let ea = u32_le(rom, pos + 4);
        let (Some(o1), Some(o2)) = (sid20x_addr_to_off(sa, rom.len()), sid20x_addr_to_off(ea, rom.len())) else {
            break;
        };
        if o2 <= o1 {
            break;
        }
        min_s = min_s.min(o1);
        max_e = max_e.max(o2);
        let mut p = o1;
        while p + 4 <= o2 {
            acc = acc.wrapping_add(u32_le(rom, p) as u64);
            p += 4;
        }
        spans += 1;
        pos += 8;
    }
    (spans > 0).then_some((acc, min_s, max_e))
}

fn eval_sid20x_mac_slot(rom: &[u8], store_off: usize, tbl_off: usize, label: &str) -> Option<Sid20xMacSlot> {
    if store_off + 16 > rom.len() || rom[store_off + 8..store_off + 16] != SID_MAC_SENTINEL {
        return None;
    }
    let (acc, min_s, max_e) = compute_sid20x_mac_spans(rom, tbl_off)?;
    let hi = u32_le(rom, store_off) as u64;
    let lo = u32_le(rom, store_off + 4) as u64;
    let stored64 = (hi << 32) | lo;
    let ok = stored64 == acc;
    let blk = OemChecksumBlock {
        label: label.to_string(),
        start: min_s,
        end: max_e,
        store_offset: Some(store_off),
        stored: Some(stored64 as u32),
        computed: Some(acc as u32),
        width_bits: 64,
        correctable: true,
        ok,
        status: if ok {
            "ok".to_string()
        } else {
            format!("stale (64-bit stored=0x{stored64:016X} calc=0x{acc:016X})")
        },
    };
    Some(Sid20xMacSlot { store_off, blk })
}

struct Sid20xMpegDesc {
    desc: Mpeg2Desc,
    ranges: Vec<(usize, usize)>,
}

fn find_sid20x_parts(rom: &[u8]) -> Option<(Vec<Sid20xMpegDesc>, Vec<Sid20xMacSlot>)> {
    if rom.len() != SID209_SIZE && rom.len() != SID208_SIZE {
        return None;
    }
    let has_sig = find_subslice(rom, b"SID209", 0).is_some()
        || find_subslice(rom, b"SID208", 0).is_some()
        || find_subslice(rom, b"CONTI_SID20", 0).is_some();
    if !has_sig {
        return None;
    }
    let mut mpeg = Vec::new();
    for (hoff, lbl) in [
        (0x00_0130usize, "SID20x Boot #1 @0x130"),
        (0x01_0300usize, "SID20x Boot #2 @0x10300"),
        (0x02_0300usize, "SID20x Calibration #1 @0x20300"),
        (0x04_0300usize, "SID20x Calibration #2 @0x40300"),
        (0x18_0300usize, "SID20x ASW #1 @0x180300"),
        (0x20_0300usize, "SID20x ASW #2 @0x200300"),
        (0x28_0300usize, "SID20x ASW #3 @0x280300"),
    ] {
        if hoff + 20 > rom.len() {
            continue;
        }
        let init = u32_le(rom, hoff);
        let stored = u32_le(rom, hoff + 4);
        let cnt = u32_le(rom, hoff + 8) as usize;
        if !(1..=12).contains(&cnt)
            || (hoff + 12).checked_add(cnt * 8).is_none_or(|end| end > rom.len())
        {
            continue;
        }
        let mut ranges = Vec::with_capacity(cnt);
        let mut valid = true;
        for i in 0..cnt {
            let sa = u32_le(rom, hoff + 12 + i * 8);
            let ea = u32_le(rom, hoff + 16 + i * 8);
            let (Some(s), Some(e)) = (sid20x_addr_to_off(sa, rom.len()), sid20x_addr_to_off(ea, rom.len())) else {
                valid = false;
                break;
            };
            if e < s {
                valid = false;
                break;
            }
            ranges.push((s, e));
        }
        if valid && !ranges.is_empty() {
            let computed = eval_mpeg2_areas(rom, init, &ranges);
            let start = ranges[0].0;
            let end = ranges.last().map(|r| r.1).unwrap_or(start);
            mpeg.push(Sid20xMpegDesc {
                desc: Mpeg2Desc {
                    label: lbl.to_string(),
                    store_offset: hoff + 4,
                    init,
                    stored,
                    computed,
                    start,
                    end,
                },
                ranges,
            });
        }
    }
    let mut macs = Vec::new();
    for (store_off, tbl_off, lbl) in [
        (0x02_0400usize, 0x18_0528usize, "SID20x MAC64 Cal @0x20400"),
        (0x18_0514usize, 0x18_0568usize, "SID20x MAC64 ASW @0x180514"),
        (0x04_0400usize, 0x20_0528usize, "SID20x MAC64 Alt @0x40400"),
    ] {
        if let Some(m) = eval_sid20x_mac_slot(rom, store_off, tbl_off, lbl) {
            macs.push(m);
        }
    }
    if mpeg.len() < 2 && macs.is_empty() {
        return None;
    }
    Some((mpeg, macs))
}

/// Verifies Ford Continental SID208 / SID209 TriCore dumps (MPEG-2 CRC-32 + 64-bit MAC).
pub fn verify_ford_sid208_209(rom: &[u8]) -> Option<OemChecksumReport> {
    let (mpeg, macs) = find_sid20x_parts(rom)?;
    let mut blocks = descs_to_blocks(mpeg.into_iter().map(|m| m.desc).collect());
    for slot in macs {
        blocks.push(slot.blk);
    }
    let all_ok = blocks.iter().all(|b| b.ok);
    let variant = if rom.len() == SID209_SIZE { "4 MiB SID209" } else { "2 MiB SID208" };
    Some(OemChecksumReport {
        algorithm_id: "ford_sid208_209".to_string(),
        algorithm_name: "Ford Continental SID208 / SID209 (CRC-32/MPEG-2 + 64-bit MAC)".to_string(),
        family: "Continental Ford".to_string(),
        variant: variant.to_string(),
        blocks,
        all_ok,
        notes: vec![
            "TriCore LE CRC-32/MPEG-2 block descriptors plus 64-bit accumulator MAC (seed 0x0123456789ABCDEF). OEM RSA/TPROT blocks preserved.".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

/// Repairs CRC-32/MPEG-2 descriptors and 64-bit accumulator MAC slots on Ford SID208 / SID209 ROMs.
pub fn repair_ford_sid208_209(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let (mpeg, macs) = find_sid20x_parts(rom)
        .ok_or_else(|| "ROM does not match Ford Continental SID208 / SID209 layout".to_string())?;
    let mut out = rom.to_vec();
    for item in &mpeg {
        let calc = eval_mpeg2_areas(&out, item.desc.init, &item.ranges);
        write_u32_le(&mut out, item.desc.store_offset, calc);
    }
    for slot in &macs {
        let tbl_off = match slot.store_off {
            0x02_0400 => 0x18_0528,
            0x18_0514 => 0x18_0568,
            _ => 0x20_0528,
        };
        if let Some((acc, _, _)) = compute_sid20x_mac_spans(&out, tbl_off) {
            write_u32_le(&mut out, slot.store_off, (acc >> 32) as u32);
            write_u32_le(&mut out, slot.store_off + 4, acc as u32);
        }
    }
    let rep = verify_ford_sid208_209(&out)
        .ok_or_else(|| "Ford SID208/209 post-repair verify failed".to_string())?;
    Ok((out, rep))
}

// ===========================================================================
// 6. PSA Peugeot/Citroen Siemens SID803 / SID803A (2 MiB MPC555 CRC-32/MPEG-2)
// ===========================================================================

const SID803_FULL_SIZE: usize = 0x20_0000;
const SID803_DESC_OFFSETS: [(&str, usize); 3] = [
    ("SID803 Boot", 0x00_8000),
    ("SID803 Program", 0x02_0040),
    ("SID803 Calibration", 0x10_0000),
];

fn sid803_addr_to_off(va: u32, rom_len: usize) -> Option<usize> {
    let off = if va < 0x0020_0000 {
        va as usize
    } else if (0x0040_0000..0x0060_0000).contains(&va) {
        (va - 0x0040_0000) as usize
    } else {
        return None;
    };
    (off < rom_len).then_some(off)
}

type Sid803DescList = Vec<(Mpeg2Desc, Vec<(usize, usize)>)>;

fn parse_sid803_desc(rom: &[u8], hoff: usize, label: &str) -> Option<(Mpeg2Desc, Vec<(usize, usize)>)> {
    if hoff + 20 > rom.len() || u32_be(rom, hoff) != 0xFFFF_FFFF {
        return None;
    }
    let stored = u32_be(rom, hoff + 4);
    let cnt = u32_be(rom, hoff + 8) as usize;
    if !(1..=32).contains(&cnt)
        || (hoff + 12).checked_add(cnt * 8).is_none_or(|end| end > rom.len())
        || stored == 0
        || stored == 0xFFFF_FFFF
    {
        return None;
    }
    let mut areas = Vec::with_capacity(cnt);
    let mut min_s = usize::MAX;
    let mut max_e = 0usize;
    for k in 0..cnt {
        let sa = u32_be(rom, hoff + 12 + k * 8);
        let ea = u32_be(rom, hoff + 16 + k * 8);
        let (Some(sr), Some(er)) = (sid803_addr_to_off(sa, rom.len()), sid803_addr_to_off(ea, rom.len())) else {
            return None;
        };
        if er < sr || (sr..=er).contains(&(hoff + 4)) {
            return None;
        }
        min_s = min_s.min(sr);
        max_e = max_e.max(er);
        areas.push((sr, er));
    }
    let computed = eval_mpeg2_areas(rom, 0xFFFF_FFFF, &areas);
    Some((
        Mpeg2Desc {
            label: label.to_string(),
            store_offset: hoff + 4,
            init: 0xFFFF_FFFF,
            stored,
            computed,
            start: min_s,
            end: max_e,
        },
        areas,
    ))
}

fn find_sid803_descriptors(rom: &[u8]) -> Option<Sid803DescList> {
    if rom.len() != SID803_FULL_SIZE {
        return None;
    }
    let mut out = Vec::new();
    for (lbl, hoff) in SID803_DESC_OFFSETS {
        if let Some(d) = parse_sid803_desc(rom, hoff, lbl) {
            out.push(d);
        }
    }
    // Require Boot + Program or >= 2 descriptors with at least Calibration/Boot anchor
    if out.len() >= 2 && out.iter().any(|(d, _)| d.store_offset == 0x10_0004 || d.store_offset == 0x00_8004) {
        Some(out)
    } else {
        None
    }
}

/// Verifies PSA Peugeot/Citroen Siemens SID803 / SID803A (2 MiB MPC555 CRC-32/MPEG-2).
pub fn verify_psa_sid803(rom: &[u8]) -> Option<OemChecksumReport> {
    let descs = find_sid803_descriptors(rom)?;
    let blocks = descs_to_blocks(descs.into_iter().map(|(d, _)| d).collect());
    let all_ok = blocks.iter().all(|b| b.ok);
    Some(OemChecksumReport {
        algorithm_id: "psa_sid803".to_string(),
        algorithm_name: "PSA Siemens SID803 / SID803A (CRC-32/MPEG-2)".to_string(),
        family: "Siemens PSA".to_string(),
        variant: "2 MiB MPC555 Full".to_string(),
        blocks,
        all_ok,
        notes: vec![
            "Boot (@0x8000), Program (@0x20040), and Calibration (@0x100000) BE CRC-32/MPEG-2 verified; secondary 64-bit Cks2 (@0x1000B0) may also require flasher calculation.".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

/// Repairs PSA Siemens SID803 / SID803A CRC-32/MPEG-2 descriptor blocks.
pub fn repair_psa_sid803(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let descs = find_sid803_descriptors(rom)
        .ok_or_else(|| "ROM does not match PSA Siemens SID803 / SID803A layout".to_string())?;
    let mut out = rom.to_vec();
    for (desc, areas) in descs {
        let calc = eval_mpeg2_areas(&out, desc.init, &areas);
        write_u32_be(&mut out, desc.store_offset, calc);
    }
    let rep = verify_psa_sid803(&out)
        .ok_or_else(|| "PSA SID803 post-repair verify failed".to_string())?;
    Ok((out, rep))
}
