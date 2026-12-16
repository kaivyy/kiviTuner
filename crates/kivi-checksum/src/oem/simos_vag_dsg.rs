//! VAG Continental Simos (8/12/18) and DSG (`DQ250`/`DQ381`) checksum and cipher routines.

use super::{
    find_subslice, u32_be, u32_le, write_u32_be, write_u32_le, ChecksumCoverage,
    OemChecksumBlock, OemChecksumReport,
};
use crate::primitives::{compute_crc32, crc32_mpeg2};

/// Exact 256-byte substitution table extracted from `DQ250_MQB_0D9300012L_4516` (`0x8001053C`).
pub const MQB_DSG_SBOX: [u8; 256] = [
    0x45, 0x93, 0xCA, 0x72, 0x84, 0x5D, 0x11, 0xE9, 0x78, 0xB9, 0x9F, 0xA2, 0x65, 0xE2, 0x8B, 0xE5,
    0xC9, 0x77, 0xCD, 0x59, 0xF7, 0x89, 0x01, 0xBF, 0x02, 0xF3, 0x68, 0xE0, 0xDC, 0x30, 0xC4, 0xD4,
    0xF5, 0x25, 0xCC, 0x87, 0x23, 0xC8, 0xEE, 0x3A, 0x12, 0xAB, 0x70, 0x61, 0x00, 0x41, 0xD3, 0x0D,
    0xC0, 0xF4, 0x22, 0xAF, 0xD1, 0xCB, 0xB0, 0xB7, 0x15, 0x27, 0x8F, 0xD9, 0x09, 0xAC, 0x5C, 0xF2,
    0xF1, 0xC7, 0x2A, 0x21, 0x56, 0x8C, 0x06, 0x35, 0x08, 0xE7, 0xC3, 0x73, 0x49, 0x39, 0xCF, 0x40,
    0x43, 0x6B, 0xC6, 0x6E, 0xEA, 0x90, 0x6D, 0x1B, 0xB4, 0x53, 0xD2, 0x5F, 0xB6, 0x74, 0x16, 0xD7,
    0x2B, 0x97, 0x5A, 0x8A, 0x58, 0xC5, 0x33, 0x75, 0xFC, 0xAD, 0x3B, 0x60, 0xCE, 0x62, 0x91, 0x2D,
    0x0C, 0x3C, 0xDA, 0x42, 0x26, 0x92, 0x83, 0xFA, 0x18, 0x28, 0x32, 0x07, 0x4A, 0xBB, 0x54, 0x2C,
    0xB8, 0x9D, 0x4C, 0xE4, 0xA4, 0x71, 0x5E, 0xA7, 0xED, 0x2F, 0x37, 0x76, 0x34, 0xD8, 0xC1, 0x8E,
    0x44, 0x63, 0x64, 0x51, 0xF6, 0x1E, 0xC2, 0xF8, 0x69, 0x0A, 0xDF, 0xE6, 0xF9, 0x9E, 0x4E, 0xA8,
    0xFF, 0x88, 0x9A, 0x5B, 0x0F, 0x1F, 0x3F, 0x24, 0xE3, 0xFE, 0x9B, 0xB3, 0xA5, 0x80, 0x86, 0x96,
    0x1D, 0x50, 0xDE, 0x04, 0xA6, 0x55, 0x3D, 0x05, 0x9C, 0xEB, 0x8D, 0xB5, 0xEF, 0x94, 0x6C, 0x31,
    0xA0, 0x20, 0x14, 0x13, 0x4F, 0x66, 0xF0, 0x29, 0x46, 0xBD, 0xD6, 0x4B, 0xDB, 0xBE, 0x36, 0x0B,
    0x85, 0xA1, 0xB2, 0xB1, 0x19, 0x10, 0xFD, 0x1C, 0x81, 0xE1, 0x0E, 0x7D, 0xA9, 0xE8, 0x47, 0xD5,
    0x1A, 0x03, 0x57, 0x38, 0xBC, 0xAE, 0x98, 0xFB, 0xAA, 0x7E, 0x6A, 0x52, 0x6F, 0x17, 0xA3, 0x67,
    0x7A, 0x7B, 0xDD, 0xEC, 0x2E, 0x3E, 0x7F, 0x7C, 0x48, 0xD0, 0x99, 0xBA, 0x79, 0x95, 0x4D, 0x82,
];

/// Non-reflected `CRC32` (`poly = 0x04C11DB7`, `init = init_crc`, `xor_out = 0x0`) used by Simos 8/12/18.
pub fn crc32_vw_mpeg2(data: &[u8], init_crc: u32) -> u32 {
    crc32_mpeg2(data, init_crc)
}

/// Simos Counter-XOR stream transformation: `out[i] = data[i] ^ (i as u8)`.
pub fn simos_counter_xor(data: &[u8]) -> Vec<u8> {
    data.iter().enumerate().map(|(i, &b)| b ^ (i as u8)).collect()
}

fn infer_flash_base(start_abs: u32, end_abs: u32, block_len: usize, min_rel: usize) -> Option<u32> {
    let candidates = [
        0u32,
        start_abs & 0xFFFF_0000,
        start_abs & 0xFFF0_0000,
        start_abs & 0xFFFF_F000,
    ];
    for base in candidates {
        if start_abs >= base && end_abs >= start_abs {
            let s_rel = (start_abs - base) as usize;
            let e_rel = usize::try_from((end_abs as u64 - base as u64) + 1).ok()?;
            if s_rel >= min_rel && e_rel <= block_len {
                return Some(base);
            }
        }
    }
    None
}

fn compute_simos_block_ranges(
    block_data: &[u8],
    base_address: u32,
    hoff: usize,
) -> Result<(u32, u32, usize, usize), String> {
    if block_data.len() < hoff + 20 {
        return Err("Simos block too small for CRC32 descriptor table".to_string());
    }
    let init_crc = u32_le(block_data, hoff);
    let stored_crc = u32_le(block_data, hoff + 4);
    let n_areas = block_data[hoff + 8] as usize;
    if n_areas == 0
        || n_areas > 16
        || (hoff + 12).checked_add(n_areas * 8).is_none_or(|end| end > block_data.len())
    {
        return Err(format!("Invalid Simos CRC32 area count: {n_areas}"));
    }

    let mut calc_crc = init_crc;
    let mut min_start = usize::MAX;
    let mut max_end = 0usize;
    for i in 0..n_areas {
        let off = hoff + 12 + i * 8;
        let start_abs = u32_le(block_data, off);
        let end_abs = u32_le(block_data, off + 4);
        if start_abs < base_address || end_abs < start_abs {
            return Err("Simos CRC32 range below base_address".to_string());
        }
        let s_rel = (start_abs - base_address) as usize;
        let e_rel = usize::try_from((end_abs as u64 - base_address as u64) + 1)
            .map_err(|_| "Simos CRC32 range overflows platform address space".to_string())?;
        if e_rel > block_data.len() {
            return Err("Simos CRC32 range exceeds block bounds".to_string());
        }
        min_start = min_start.min(s_rel);
        max_end = max_end.max(e_rel);
        calc_crc = crc32_vw_mpeg2(&block_data[s_rel..e_rel], calc_crc);
    }
    Ok((stored_crc, calc_crc, min_start, max_end))
}

/// Validates and fixes the Simos block `CRC32` table at `header_offset` (`0x300` standard or `0x340` `CBOOT_TEMP`).
pub fn simos_block_crc32_header(
    block_data: &mut [u8],
    base_address: u32,
    is_cboot_temp: bool,
) -> Result<(u32, u32, bool), String> {
    let hoff = if is_cboot_temp { 0x340usize } else { 0x300usize };
    let (stored_crc, calc_crc, _, _) = compute_simos_block_ranges(block_data, base_address, hoff)?;
    let was_valid = stored_crc == calc_crc;
    if !was_valid {
        write_u32_le(block_data, hoff + 4, calc_crc);
    }
    Ok((stored_crc, calc_crc, was_valid))
}

/// Validates and fixes the Simos `ECM3` 64-bit runtime monitor checksum (`CAL + 0x400`).
///
/// Confirmed from `VW_Flash/lib/checksum.py` and factory `Simos18.1 @0x200400`:
/// TriCore Simos packs the 64-bit sum as `[hi32_le, lo32_le]` (two 32-bit LE words).
pub fn simos_ecm3_64bit(
    cal_data: &mut [u8],
    cal_base_address: u32,
    cal_regions: &[(u32, u32)],
    asw1_base_sum: u64,
) -> Result<(u64, u64, bool), String> {
    if cal_data.len() < 0x408 {
        return Err("Simos CAL block too small for ECM3 64-bit checksum at 0x400".to_string());
    }
    let hi_stored = u32_le(cal_data, 0x400) as u64;
    let lo_stored = u32_le(cal_data, 0x404) as u64;
    let stored_sum = (hi_stored << 32) | lo_stored;

    let mut total_sum = asw1_base_sum;
    for &(start_abs, end_abs) in cal_regions {
        if start_abs < cal_base_address || end_abs < start_abs {
            return Err("ECM3 CAL region out of range".to_string());
        }
        let s_rel = (start_abs - cal_base_address) as usize;
        let e_rel = usize::try_from((end_abs as u64 - cal_base_address as u64) + 1)
            .map_err(|_| "ECM3 CAL region overflows platform address space".to_string())?;
        if e_rel > cal_data.len() || !(e_rel - s_rel).is_multiple_of(4) {
            return Err("ECM3 CAL region bounds or 4-byte alignment invalid".to_string());
        }
        for chunk in cal_data[s_rel..e_rel].as_chunks::<4>().0 {
            let word = u32::from_le_bytes(*chunk) as u64;
            total_sum = total_sum.wrapping_add(word);
        }
    }

    let valid = stored_sum == total_sum;
    if !valid {
        write_u32_le(cal_data, 0x400, (total_sum >> 32) as u32);
        write_u32_le(cal_data, 0x404, (total_sum & 0xFFFF_FFFF) as u32);
    }
    Ok((stored_sum, total_sum, valid))
}

/// Decrypts a `DQ250 MQB` payload using the progressive substitution cipher.
pub fn dq250_decrypt(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut offset: u32 = 0;
    let mut rolling_stream_offset: u32 = 0;
    let mut last_data: u32 = 0;

    for &b in data {
        let idx = ((b as u32).wrapping_add(offset) & 0xFF) as usize;
        let plain = MQB_DSG_SBOX[idx];
        offset = offset.wrapping_add(plain as u32);
        offset = offset.wrapping_add(last_data);
        rolling_stream_offset = rolling_stream_offset.wrapping_add(0x167);
        let sbox_roll = MQB_DSG_SBOX[((rolling_stream_offset >> 8) & 0xFF) as usize] as u32;
        offset = offset.wrapping_add(sbox_roll);
        last_data = plain as u32;
        out.push(plain);
    }
    out
}

/// Encrypts a `DQ250 MQB` payload using the inverse progressive substitution cipher.
pub fn dq250_encrypt(data: &[u8]) -> Vec<u8> {
    let mut inv_sbox = [0u8; 256];
    for (i, &val) in MQB_DSG_SBOX.iter().enumerate() {
        inv_sbox[val as usize] = i as u8;
    }

    let mut out = Vec::with_capacity(data.len());
    let mut offset: u32 = 0;
    let mut rolling_stream_offset: u32 = 0;
    let mut last_data: u32 = 0;

    for &plain in data {
        let match_index = inv_sbox[plain as usize] as u32;
        let cipher_byte = (match_index.wrapping_sub(offset) & 0xFF) as u8;
        offset = offset.wrapping_add(plain as u32);
        offset = offset.wrapping_add(last_data);
        rolling_stream_offset = rolling_stream_offset.wrapping_add(0x167);
        let sbox_roll = MQB_DSG_SBOX[((rolling_stream_offset >> 8) & 0xFF) as usize] as u32;
        offset = offset.wrapping_add(sbox_roll);
        last_data = plain as u32;
        out.push(cipher_byte);
    }
    out
}

/// Validates and fixes `DQ250` JAMCRC (`0xFFFF_FFFF - crc32_ieee(data[..len-4])`) stored as LE `u32` at `len - 4`.
pub fn validate_and_fix_dsg_jamcrc(data: &mut [u8]) -> Result<(u32, u32, bool), String> {
    if data.len() < 8 {
        return Err("DSG block too short for JAMCRC".to_string());
    }
    let cks_off = data.len() - 4;
    let stored = u32_le(data, cks_off);
    let calc = 0xFFFF_FFFFu32.wrapping_sub(compute_crc32(&data[..cks_off]));
    let valid = stored == calc;
    if !valid {
        write_u32_le(data, cks_off, calc);
    }
    Ok((stored, calc, valid))
}

/// Validates and fixes the `DQ381` block checksum: BE IEEE `CRC32` stored at `0x44`.
pub fn verify_and_fix_dq381_block(
    data: &mut [u8],
    base_address: u32,
) -> Result<(u32, u32, bool), String> {
    if data.len() < 0x48 {
        return Err("DQ381 block too short for 0x38..0x48 header".to_string());
    }
    let start_abs = u32_be(data, 0x38);
    let end_abs = u32_be(data, 0x3C);
    let stored = u32_be(data, 0x44);

    if start_abs < base_address || end_abs < start_abs {
        return Err("DQ381 checksum range below base_address".to_string());
    }
    let s_rel = (start_abs - base_address) as usize;
    let e_rel = usize::try_from((end_abs as u64 - base_address as u64) + 1)
        .map_err(|_| "DQ381 checksum range overflows platform address space".to_string())?;
    if e_rel > data.len() {
        return Err("DQ381 checksum range exceeds block length".to_string());
    }

    let calc = compute_crc32(&data[s_rel..e_rel]);
    let valid = stored == calc;
    if !valid {
        write_u32_be(data, 0x44, calc);
    }
    Ok((stored, calc, valid))
}

#[derive(Debug, Clone)]
struct SimosDescriptorBlock {
    hoff: usize,
    blk_start: usize,
    vbase: u32,
    stored: u32,
    calc: u32,
    start: usize,
    end: usize,
}

fn eval_simos_descriptor_at(rom: &[u8], hoff: usize, blk_start: usize) -> Option<SimosDescriptorBlock> {
    if hoff + 20 > rom.len() {
        return None;
    }
    let init = u32_le(rom, hoff);
    let stored = u32_le(rom, hoff + 4);
    let n_areas = rom[hoff + 8] as usize;
    if !(1..=16).contains(&n_areas)
        || rom[hoff + 9..hoff + 12] != [0, 0, 0]
        || (hoff + 12).checked_add(n_areas * 8).is_none_or(|end| end > rom.len())
        || stored == 0xFFFF_FFFF
    {
        return None;
    }
    let first_start = u32_le(rom, hoff + 12);
    let first_end = u32_le(rom, hoff + 16);
    if first_end <= first_start {
        return None;
    }

    let mut vbase_candidates: Vec<u32> = Vec::new();
    if blk_start == 0 {
        for cand in [
            0u32,
            first_start & 0xFFFF_0000,
            first_start & 0xFFF8_0000,
            first_start & 0xFFF0_0000,
            first_start & 0xFFFF_F000,
        ] {
            if !vbase_candidates.contains(&cand) {
                vbase_candidates.push(cand);
            }
        }
    } else {
        // Simos 8/12/18 block descriptors (@0x20300, @0x40300, @0x200300, @0x200340, @0x220300)
        // anchor their first covered range directly at the block's 64 KiB (or 4 KiB) base.
        if (blk_start & 0xFFFF) != 0 {
            vbase_candidates.push(first_start & 0xFFFF_F000);
        }
        for cand in [
            first_start & 0xFFFF_0000,
            first_start & 0xFFF8_0000,
            first_start & 0xFFF0_0000,
            first_start,
        ] {
            if !vbase_candidates.contains(&cand) {
                vbase_candidates.push(cand);
            }
        }
    }

    for vbase in vbase_candidates {
        let mut calc = init;
        let mut min_start = usize::MAX;
        let mut max_end = 0usize;
        let mut valid = true;
        for i in 0..n_areas {
            let off = hoff + 12 + i * 8;
            let s_abs = u32_le(rom, off);
            let e_abs = u32_le(rom, off + 4);
            if s_abs < vbase || e_abs <= s_abs {
                valid = false;
                break;
            }
            let Some(s_rel) = blk_start.checked_add((s_abs - vbase) as usize) else {
                valid = false;
                break;
            };
            let Some(e_rel) = blk_start.checked_add((e_abs - vbase) as usize + 1) else {
                valid = false;
                break;
            };
            if e_rel > rom.len() || s_rel >= e_rel {
                valid = false;
                break;
            }
            min_start = min_start.min(s_rel);
            max_end = max_end.max(e_rel);
            calc = crc32_mpeg2(&rom[s_rel..e_rel], calc);
        }
        if valid {
            // Standalone block@0: descriptor hoff must fit within block bounds (e.g. 0x300/0x340).
            // Full-flash blocks must span >= 1 KiB and start at a 4 KiB-aligned sector boundary
            // to eliminate machine-code pointer-table false matches (@0x46340, @0x61340).
            let full_flash_sane = blk_start == 0
                || (max_end.saturating_sub(min_start) >= 0x400 && (first_start & 0x0FFF) == 0);
            if full_flash_sane && (blk_start > 0 || max_end > hoff) {
                return Some(SimosDescriptorBlock {
                    hoff,
                    blk_start,
                    vbase,
                    stored,
                    calc,
                    start: min_start,
                    end: max_end,
                });
            }
        }
    }
    None
}

fn find_simos_blocks(rom: &[u8]) -> Vec<SimosDescriptorBlock> {
    let mut blocks = Vec::new();
    // 1. Standalone Simos binary blocks (descriptor at 0x300 / 0x340 relative to start)
    if rom.len() < 0x4_0000 {
        for hoff in [0x300usize, 0x340usize] {
            if let Some(b) = eval_simos_descriptor_at(rom, hoff, 0) {
                blocks.push(b);
                return blocks;
            }
        }
        return blocks;
    }
    // 2. Full-flash TriCore Simos 8/10/12/18 images (blocks aligned on 0x1000 boundaries, desc at +0x300/+0x340)
    let mut blk = 0usize;
    while blk + 0x400 <= rom.len() {
        for rel in [0x300usize, 0x340usize] {
            let hoff = blk + rel;
            if let Some(b) = eval_simos_descriptor_at(rom, hoff, blk) {
                // Require TriCore flash virtual address space (0x8xxxxxxx or 0xAxxxxxxx) to prevent noise hits
                if (b.vbase >> 28) == 0x8 || (b.vbase >> 28) == 0xA {
                    blocks.push(b);
                }
            }
        }
        blk += 0x1000;
    }
    blocks
}

fn simos_report(blocks_found: &[SimosDescriptorBlock]) -> OemChecksumReport {
    let variant = if blocks_found.len() == 1 && blocks_found[0].hoff == 0x340 {
        "CBOOT_TEMP @0x340".to_string()
    } else if blocks_found.len() == 1 && blocks_found[0].hoff == 0x300 {
        "Standard Block @0x300".to_string()
    } else {
        format!("Full-Flash Container ({} block(s))", blocks_found.len())
    };
    let blocks: Vec<OemChecksumBlock> = blocks_found
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let ok = b.stored == b.calc;
            OemChecksumBlock {
                label: if blocks_found.len() == 1 {
                    "Simos Descriptor CRC32-MPEG2".to_string()
                } else {
                    format!("Simos Block #{} CRC32-MPEG2 @0x{:X}", i + 1, b.hoff)
                },
                start: b.start,
                end: b.end.saturating_sub(1),
                store_offset: Some(b.hoff + 4),
                stored: Some(b.stored),
                computed: Some(b.calc),
                width_bits: 32,
                correctable: true,
                ok,
                status: if ok { "ok" } else { "stale" }.to_string(),
            }
        })
        .collect();
    let all_ok = blocks.iter().all(|b| b.ok);
    OemChecksumReport {
        algorithm_id: "vag_simos_crc32".to_string(),
        algorithm_name: "VAG Continental Simos 8/12/18 Block CRC-32".to_string(),
        family: "VAG Continental Simos".to_string(),
        variant,
        blocks,
        all_ok,
        notes: vec![
            "Simos 8/12/18 CRC32-MPEG2 block integrity only; ECM3 64-bit CAL monitor and RSA boot signatures require flasher unlock.".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    }
}

pub fn verify_simos_crc32(rom: &[u8]) -> Option<OemChecksumReport> {
    let found = find_simos_blocks(rom);
    if found.is_empty() {
        return None;
    }
    Some(simos_report(&found))
}

pub fn auto_detect_simos_crc32(rom: &[u8]) -> Option<OemChecksumReport> {
    if super::continental_mpeg2::verify_msd80(rom).is_some()
        || super::continental_mpeg2::verify_sim2k250(rom).is_some()
        || super::continental_mpeg2::verify_ford_sid208_209(rom).is_some()
    {
        return None;
    }
    let found = find_simos_blocks(rom);
    if found.is_empty() {
        return None;
    }
    let has_sig = find_subslice(rom, b"SIMOS", 0).is_some()
        || find_subslice(rom, b"SC800", 0).is_some()
        || find_subslice(rom, b"SC100", 0).is_some()
        || find_subslice(rom, b"SCG00", 0).is_some()
        || find_subslice(rom, b"CBOOT", 0).is_some();
    if found
        .iter()
        .any(|b| b.stored == b.calc && b.stored != 0 && b.end.saturating_sub(b.start) >= 0x400)
        || has_sig
    {
        Some(simos_report(&found))
    } else {
        None
    }
}

pub fn repair_simos_crc32(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let found = find_simos_blocks(rom);
    if found.is_empty() {
        return Err("ROM does not match Simos descriptor layout".to_string());
    }
    let mut out = rom.to_vec();
    for b in &found {
        let slice = &mut out[b.blk_start..];
        let is_cboot = (b.hoff - b.blk_start) == 0x340;
        let _ = simos_block_crc32_header(slice, b.vbase, is_cboot)?;
    }
    let rep = verify_simos_crc32(&out).ok_or_else(|| "Simos post-repair verification failed".to_string())?;
    Ok((out, rep))
}

fn dq250_report(stored: u32, calc: u32, cks_off: usize) -> OemChecksumReport {
    let ok = stored == calc;
    OemChecksumReport {
        algorithm_id: "vag_dq250_jamcrc".to_string(),
        algorithm_name: "VAG DSG DQ250 MQB Trailer JAMCRC".to_string(),
        family: "VAG DSG".to_string(),
        variant: "DQ250 MQB".to_string(),
        blocks: vec![OemChecksumBlock {
            label: "DQ250 Trailer JAMCRC".to_string(),
            start: 0,
            end: cks_off.saturating_sub(1),
            store_offset: Some(cks_off),
            stored: Some(stored),
            computed: Some(calc),
            width_bits: 32,
            correctable: true,
            ok,
            status: if ok { "ok" } else { "stale" }.to_string(),
        }],
        all_ok: ok,
        notes: vec![
            "DQ250 JAMCRC trailer only; progressive S-box transfer cipher & RSA header apply during flashing.".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    }
}

pub fn verify_dq250_jamcrc(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() < 8 {
        return None;
    }
    let cks_off = rom.len() - 4;
    let stored = u32_le(rom, cks_off);
    let calc = 0xFFFF_FFFFu32.wrapping_sub(compute_crc32(&rom[..cks_off]));
    Some(dq250_report(stored, calc, cks_off))
}

pub fn auto_detect_dq250_jamcrc(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() < 0x1000 {
        return None;
    }
    let rep = verify_dq250_jamcrc(rom)?;
    let has_dq250_sig = find_subslice(rom, b"0D9300", 0).is_some()
        || find_subslice(rom, b"0D9927", 0).is_some()
        || find_subslice(rom, b"DQ250", 0).is_some()
        || find_subslice(rom, &MQB_DSG_SBOX[..16], 0).is_some();
    if rep.all_ok || has_dq250_sig {
        Some(rep)
    } else {
        None
    }
}

pub fn repair_dq250_jamcrc(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let mut out = rom.to_vec();
    let (_, calc, _) = validate_and_fix_dsg_jamcrc(&mut out)?;
    let cks_off = out.len() - 4;
    Ok((out, dq250_report(calc, calc, cks_off)))
}

fn find_dq381_layout(rom: &[u8]) -> Option<(u32, usize, usize, u32, u32)> {
    if rom.len() < 0x48 {
        return None;
    }
    let start_abs = u32_be(rom, 0x38);
    let end_abs = u32_be(rom, 0x3C);
    let base = infer_flash_base(start_abs, end_abs, rom.len(), 0x48)?;
    let s_rel = (start_abs - base) as usize;
    let e_rel = usize::try_from((end_abs as u64 - base as u64) + 1).ok()?;
    let stored = u32_be(rom, 0x44);
    let calc = compute_crc32(&rom[s_rel..e_rel]);
    Some((base, s_rel, e_rel, stored, calc))
}

fn dq381_report(start: usize, end: usize, stored: u32, calc: u32) -> OemChecksumReport {
    let ok = stored == calc;
    OemChecksumReport {
        algorithm_id: "vag_dq381_crc32".to_string(),
        algorithm_name: "VAG DSG DQ381 Header Block CRC-32".to_string(),
        family: "VAG DSG".to_string(),
        variant: "DQ381 @0x38..0x48".to_string(),
        blocks: vec![OemChecksumBlock {
            label: "DQ381 Block CRC32-IEEE BE".to_string(),
            start,
            end: end.saturating_sub(1),
            store_offset: Some(0x44),
            stored: Some(stored),
            computed: Some(calc),
            width_bits: 32,
            correctable: true,
            ok,
            status: if ok { "ok" } else { "stale" }.to_string(),
        }],
        all_ok: ok,
        notes: vec![
            "DQ381 header block IEEE CRC-32 only; external flasher signature verification still applies.".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    }
}

pub fn verify_dq381_crc32(rom: &[u8]) -> Option<OemChecksumReport> {
    let (_, start, end, stored, calc) = find_dq381_layout(rom)?;
    Some(dq381_report(start, end, stored, calc))
}

pub fn auto_detect_dq381_crc32(rom: &[u8]) -> Option<OemChecksumReport> {
    let (_, start, end, stored, calc) = find_dq381_layout(rom)?;
    if stored == calc || find_subslice(rom, b"DQ381", 0).is_some() {
        Some(dq381_report(start, end, stored, calc))
    } else {
        None
    }
}

pub fn repair_dq381_crc32(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let (base, start, end, _, _) =
        find_dq381_layout(rom).ok_or_else(|| "ROM does not match DQ381 header layout".to_string())?;
    let mut out = rom.to_vec();
    let (_, calc, _) = verify_and_fix_dq381_block(&mut out, base)?;
    Ok((out, dq381_report(start, end, calc, calc)))
}
