//! Bosch TriCore EDC17/MED17 CRC-32C (Castagnoli) block verification/repair
//! and OpenRemap parameterized native blind checksum sweep engine.

use super::{
    find_subslice, u16_be, u16_le, u32_be, u32_le, write_u32_be, write_u32_le, ChecksumCoverage,
    OemChecksumBlock, OemChecksumReport, SweepMatch,
};
use crate::primitives::{
    compute_crc32, compute_crc32_with_initial, crc16_arc, crc16_ccitt, crc32_castagnoli,
    crc8_maxim,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TricoreBlockDiscoveryReport {
    pub crc_blocks: Vec<OemChecksumBlock>,
    pub rsa_signature_zones: Vec<(usize, usize, String)>,
    pub tprot_detected: bool,
}

fn translate_tricore_range(
    start_raw: u32,
    end_raw: u32,
    store_raw: u32,
    rom_len: usize,
) -> Option<(usize, usize, usize)> {
    // Require non-trivial descriptor spans (>= 32 bytes) to suppress 0xDEADBEEF zero-tuple noise.
    if end_raw <= start_raw || end_raw - start_raw < 31 || store_raw == start_raw {
        return None;
    }
    for base in [0u32, 0x8000_0000, 0xA000_0000, start_raw & 0xFFF0_0000] {
        if start_raw < base || end_raw < start_raw || store_raw < base {
            continue;
        }
        let s = (start_raw - base) as usize;
        let e = (end_raw - base) as usize;
        let st = (store_raw - base) as usize;
        if e - s >= 31 && st != s && st.is_multiple_of(4) && e < rom_len && st.checked_add(4).is_some_and(|x| x <= rom_len) {
            return Some((s, e, st));
        }
    }
    None
}

// ===========================================================================
// Real Bosch MED17 / EDC17 / MEVD17 FADECAFE/CAFEAFFE Block Engine & GF(2) Solver
// ===========================================================================

const MEDC17_MAGIC_PAIR: [u8; 8] = [0xFE, 0xCA, 0xDE, 0xFA, 0xFE, 0xAF, 0xFE, 0xCA];

#[derive(Clone, Debug)]
struct Medc17CsStruct {
    cs_start: u32,
    cs_end: u32,
    cs_start_val: u32,
    cs_expected_val: u32,
    cs_algorithm: u8,
}

#[derive(Clone, Debug)]
struct Medc17Block {
    bin_start: usize,
    bin_end: usize,
    block_start: u32,
    block_name: &'static str,
    is_unprogrammed: bool,
    structures: Vec<Medc17CsStruct>,
}

fn medc17_block_name(type_id: u8) -> Option<&'static str> {
    Some(match type_id {
        0x10 => "Startup Block",
        0x20 => "Tuning protection",
        0x30 => "Customer Block",
        0x40 => "Application software #0",
        0x50 => "Application software #1",
        0x60 => "Dataset #0",
        0x70 => "Dataset #1",
        0x80 => "Variant dataset",
        0x90 => "Customer Tuning protection",
        0xA0 => "Application software #2",
        0xB0 => "Application software #3",
        0xC0 => "Absolute constants #0",
        0xD0 => "Emulation extension chip",
        0xE0 => "Customer specific",
        0xF0 => "Ramloader",
        0xF1 => "Application Attestation",
        _ => return None,
    })
}

fn is_medc17_flash_addr(addr: u32) -> bool {
    matches!(addr >> 28, 0x8 | 0xA)
}

fn medc17_canonical(addr: u32) -> i64 {
    ((addr & 0x0FFF_FFFF) | 0x8000_0000) as i64
}

fn medc17_mem_to_file(mem_addr: u32, block_start_mem: u32, block_start_bin: usize, rom_len: usize) -> Option<usize> {
    let off = medc17_canonical(mem_addr) - medc17_canonical(block_start_mem) + block_start_bin as i64;
    if off < 0 {
        return None;
    }
    let u = off as usize;
    if u < rom_len {
        Some(u)
    } else {
        None
    }
}

fn is_medc17_blank(word: u32) -> bool {
    matches!(word, 0xFFFF_FFFF | 0xAFAF_AFAF)
}

fn parse_medc17_blocks(rom: &[u8]) -> Vec<Medc17Block> {
    let mut blocks = Vec::new();
    let mut search = 0usize;
    while let Some(pos) = find_subslice(rom, &MEDC17_MAGIC_PAIR, search) {
        search = pos + 1;
        if pos < 0x40 {
            continue;
        }
        let hdr = pos - 0x40;
        if hdr + 72 > rom.len() {
            continue;
        }
        let Some(block_name) = medc17_block_name(rom[hdr]) else {
            continue;
        };
        if rom[hdr + 1] != 0 || rom[hdr + 3] != 0 || !matches!(rom[hdr + 15], 0x80 | 0xA0) {
            continue;
        }
        let size = u32_le(rom, hdr + 4) as usize;
        let block_end = u32_le(rom, hdr + 12);
        if size < 0x40 || size > rom.len() || hdr.checked_add(size).is_none_or(|e| e > rom.len()) {
            continue;
        }
        let dead_off = hdr + size - 4;
        if u32_le(rom, dead_off) != 0xDEAD_BEEF || !is_medc17_flash_addr(block_end) {
            continue;
        }
        let num_cs = u32_le(rom, hdr + 0x2C) as usize;
        if !(1..=8).contains(&num_cs) {
            continue;
        }
        let tail_chk_off = hdr + 0x34 + num_cs * 32;
        if tail_chk_off + 4 > rom.len() {
            continue;
        }
        let block_start = block_end.wrapping_add(4).wrapping_sub(size as u32);
        if !is_medc17_flash_addr(block_start) {
            continue;
        }
        let checksum_adjust = u32_le(rom, hdr + 0x30);
        let checksum = u32_le(rom, tail_chk_off);
        let is_unprogrammed = is_medc17_blank(checksum) && is_medc17_blank(checksum_adjust);

        let mut structures = Vec::with_capacity(num_cs);
        for i in 0..num_cs {
            let so = hdr + 0x34 + i * 32;
            structures.push(Medc17CsStruct {
                cs_start: u32_le(rom, so + 4),
                cs_end: u32_le(rom, so + 8),
                cs_start_val: u32_le(rom, so + 12),
                cs_expected_val: u32_le(rom, so + 16),
                cs_algorithm: (u16_le(rom, so + 28) & 0xFF) as u8,
            });
        }
        blocks.push(Medc17Block {
            bin_start: hdr,
            bin_end: hdr + size - 1,
            block_start,
            block_name,
            is_unprogrammed,
            structures,
        });
    }
    blocks.sort_by_key(|b| b.bin_start);
    blocks
}

fn crc32_medc17_step_dword(mut crc: u32, mut dword: u32) -> u32 {
    for _ in 0..32 {
        let xor_bit = (dword ^ crc) & 1;
        dword >>= 1;
        crc >>= 1;
        if xor_bit != 0 {
            crc ^= 0xEDB8_8320;
        }
    }
    crc
}

fn calc_medc17_crc32(rom: &[u8], start: usize, end_incl: usize, initial: u32) -> u32 {
    if end_incl >= rom.len() || start + 3 > end_incl {
        return 0;
    }
    let mut crc = initial;
    let mut pos = start;
    while pos + 3 <= end_incl {
        crc = crc32_medc17_step_dword(crc, u32_le(rom, pos));
        pos += 4;
    }
    crc
}

fn calc_medc17_add32(rom: &[u8], start: usize, end_incl: usize, initial: u32) -> u32 {
    if end_incl >= rom.len() || start + 3 > end_incl {
        return 0;
    }
    let mut sum = initial;
    let mut pos = start;
    while pos + 3 <= end_incl {
        sum = sum.wrapping_add(u32_le(rom, pos));
        pos += 4;
    }
    sum
}

fn calc_medc17_add16(rom: &[u8], start: usize, end_incl: usize, initial: u32) -> u32 {
    if end_incl >= rom.len() || start + 3 > end_incl {
        return 0;
    }
    let mut sum = initial;
    let mut pos = start;
    while pos + 2 <= end_incl {
        sum = sum.wrapping_add(u16_le(rom, pos) as u32);
        pos += 2;
    }
    if pos < end_incl {
        sum = sum.wrapping_add((u16_le(rom, pos) as u32) << 16);
    }
    sum
}

fn gf2_gauss_solve_32(matrix: &[u32; 32], target: u32) -> Option<u32> {
    let mut aug_row = *matrix;
    let mut aug_rhs = [0u8; 32];
    for (i, rhs) in aug_rhs.iter_mut().enumerate() {
        *rhs = ((target >> i) & 1) as u8;
    }
    for col in 0..32 {
        let Some(pivot) = (col..32).find(|&r| ((aug_row[r] >> col) & 1) != 0) else {
            continue;
        };
        if pivot != col {
            aug_row.swap(col, pivot);
            aug_rhs.swap(col, pivot);
        }
        let piv_mask = aug_row[col];
        let piv_rhs = aug_rhs[col];
        for r in 0..32 {
            if r != col && ((aug_row[r] >> col) & 1) != 0 {
                aug_row[r] ^= piv_mask;
                aug_rhs[r] ^= piv_rhs;
            }
        }
    }
    let mut sol = 0u32;
    for r in 0..32 {
        let mask = aug_row[r];
        if mask == 0 {
            if aug_rhs[r] != 0 {
                return None;
            }
            continue;
        }
        let col = mask.trailing_zeros();
        if aug_rhs[r] != 0 {
            sol |= 1u32 << col;
        }
    }
    Some(sol)
}

fn solve_medc17_crc32_gf2(
    rom: &[u8],
    start: usize,
    end_incl: usize,
    patch_offset: usize,
    initial: u32,
    target_crc: u32,
) -> Option<u32> {
    if patch_offset < start
        || patch_offset + 3 > end_incl
        || end_incl >= rom.len()
        || !(patch_offset - start).is_multiple_of(4)
    {
        return None;
    }
    let intermediate = if patch_offset > start {
        calc_medc17_crc32(rom, start, patch_offset - 1, initial)
    } else {
        initial
    };
    let tail_start = patch_offset + 4;
    let propagate_tail = |crc: u32| -> u32 {
        if tail_start + 3 <= end_incl {
            calc_medc17_crc32(rom, tail_start, end_incl, crc)
        } else {
            crc
        }
    };
    let crc_zero = propagate_tail(crc32_medc17_step_dword(intermediate, 0));
    let mut matrix = [0u32; 32];
    for in_bit in 0..32 {
        let crc_bit = propagate_tail(crc32_medc17_step_dword(intermediate, 1u32 << in_bit));
        let effect = crc_bit ^ crc_zero;
        for (out_bit, row) in matrix.iter_mut().enumerate() {
            if ((effect >> out_bit) & 1) != 0 {
                *row |= 1u32 << in_bit;
            }
        }
    }
    gf2_gauss_solve_32(&matrix, target_crc ^ crc_zero)
}

fn compute_excluding_store(rom: &[u8], start: usize, end_incl: usize, store: usize) -> (u32, u32) {
    let store_end = store.saturating_add(4);
    let mut castagnoli_buf = Vec::new();
    if start < store {
        castagnoli_buf.extend_from_slice(&rom[start..=end_incl.min(store.saturating_sub(1))]);
    }
    if store_end <= end_incl {
        castagnoli_buf.extend_from_slice(&rom[start.max(store_end)..=end_incl]);
    }
    (crc32_castagnoli(&castagnoli_buf), compute_crc32(&castagnoli_buf))
}

/// Clean-room Bosch TriCore (`MED17`/`EDC17`/`MEVD17`) descriptor block scanner and read-only
/// RSA/TPROT signature zone detector. Zero private keys are bundled or forged.
pub fn analyze_tricore_blocks_and_signatures(rom: &[u8]) -> Option<TricoreBlockDiscoveryReport> {
    if rom.len() < 256 {
        return None;
    }

    let family_tags: [&[u8]; 4] = [b"EDC17", b"MED17", b"MEVD17", b"MEDG17"];
    let has_family = family_tags.iter().any(|t| find_subslice(rom, t, 0).is_some());

    let mut tprot_detected = false;
    let mut rsa_signature_zones: Vec<(usize, usize, String)> = Vec::new();

    if let Some(tp_off) = find_subslice(rom, b"TPROT", 0) {
        tprot_detected = true;
        let tag_end = (tp_off + 12).min(rom.len());
        let label = String::from_utf8_lossy(&rom[tp_off..tag_end])
            .trim_end_matches(|c: char| !c.is_ascii_graphic())
            .to_string();
        rsa_signature_zones.push((tp_off, tag_end.saturating_sub(1), format!("TPROT guard ({label})")));
    }

    for sig_marker in [&b"RSA_SIG"[..], &b"SIGNATURE"[..]] {
        let mut search_from = 0usize;
        while let Some(off) = find_subslice(rom, sig_marker, search_from) {
            let sig_start = off;
            let sig_end = (off + 255).min(rom.len().saturating_sub(1));
            rsa_signature_zones.push((
                sig_start,
                sig_end,
                format!("{} RSA/Signature block @0x{off:X}", String::from_utf8_lossy(sig_marker)),
            ));
            if rsa_signature_zones.len() >= 16 {
                break;
            }
            search_from = off + sig_marker.len();
        }
    }

    let mut crc_blocks: Vec<OemChecksumBlock> = Vec::new();
    let medc_blocks = parse_medc17_blocks(rom);
    if !medc_blocks.is_empty() {
        for (bi, blk) in medc_blocks.iter().enumerate() {
            let epilog_adjust = blk.bin_end.saturating_sub(7);
            for (ci, cs) in blk.structures.iter().enumerate() {
                let Some(start) = medc17_mem_to_file(cs.cs_start, blk.block_start, blk.bin_start, rom.len()) else {
                    crc_blocks.push(OemChecksumBlock {
                        label: format!("{} #{}.{} (OOB start)", blk.block_name, bi + 1, ci + 1),
                        start: 0,
                        end: 0,
                        store_offset: None,
                        stored: None,
                        computed: None,
                        width_bits: 32,
                        correctable: false,
                        ok: blk.is_unprogrammed,
                        status: if blk.is_unprogrammed { "unprogrammed" } else { "out_of_range" }.to_string(),
                    });
                    continue;
                };
                let Some(end_incl) = medc17_mem_to_file(cs.cs_end, blk.block_start, blk.bin_start, rom.len()) else {
                    crc_blocks.push(OemChecksumBlock {
                        label: format!("{} #{}.{} (OOB end)", blk.block_name, bi + 1, ci + 1),
                        start,
                        end: start,
                        store_offset: None,
                        stored: None,
                        computed: None,
                        width_bits: 32,
                        correctable: false,
                        ok: blk.is_unprogrammed,
                        status: if blk.is_unprogrammed { "unprogrammed" } else { "out_of_range" }.to_string(),
                    });
                    continue;
                };
                if start + 3 > end_incl || end_incl >= rom.len() {
                    crc_blocks.push(OemChecksumBlock {
                        label: format!("{} #{}.{}", blk.block_name, bi + 1, ci + 1),
                        start,
                        end: end_incl,
                        store_offset: None,
                        stored: None,
                        computed: None,
                        width_bits: 32,
                        correctable: false,
                        ok: blk.is_unprogrammed,
                        status: if blk.is_unprogrammed { "unprogrammed" } else { "out_of_range" }.to_string(),
                    });
                    continue;
                }
                if blk.is_unprogrammed {
                    crc_blocks.push(OemChecksumBlock {
                        label: format!("{} #{}.{} (Reserved)", blk.block_name, bi + 1, ci + 1),
                        start,
                        end: end_incl,
                        store_offset: None,
                        stored: Some(cs.cs_expected_val),
                        computed: None,
                        width_bits: 32,
                        correctable: false,
                        ok: true,
                        status: "unprogrammed".to_string(),
                    });
                    continue;
                }
                match cs.cs_algorithm {
                    0x00 => {
                        let target = !cs.cs_expected_val;
                        let computed = calc_medc17_crc32(rom, start, end_incl, cs.cs_start_val);
                        let ok = computed == target;
                        let has_adj = epilog_adjust >= start
                            && epilog_adjust + 3 <= end_incl
                            && (epilog_adjust - start).is_multiple_of(4);
                        let store_off = if has_adj { Some(epilog_adjust) } else { None };
                        let stored_adj = store_off.map(|o| u32_le(rom, o));
                        crc_blocks.push(OemChecksumBlock {
                            label: format!("{} #{}.{} CRC32", blk.block_name, bi + 1, ci + 1),
                            start,
                            end: end_incl,
                            store_offset: store_off,
                            stored: stored_adj.or(Some(target)),
                            computed: Some(computed),
                            width_bits: 32,
                            correctable: has_adj,
                            ok,
                            status: if ok { "ok" } else { "stale" }.to_string(),
                        });
                    }
                    0x01 => {
                        let computed = calc_medc17_add32(rom, start, end_incl, cs.cs_start_val);
                        let ok = computed == cs.cs_expected_val;
                        let adj_off = end_incl - 3;
                        crc_blocks.push(OemChecksumBlock {
                            label: format!("{} #{}.{} ADD32", blk.block_name, bi + 1, ci + 1),
                            start,
                            end: end_incl,
                            store_offset: Some(adj_off),
                            stored: Some(u32_le(rom, adj_off)),
                            computed: Some(computed),
                            width_bits: 32,
                            correctable: true,
                            ok,
                            status: if ok { "ok" } else { "stale" }.to_string(),
                        });
                    }
                    0x10 => {
                        let computed = calc_medc17_add16(rom, start, end_incl, cs.cs_start_val);
                        let ok = computed == cs.cs_expected_val;
                        let adj_off = end_incl - 3;
                        crc_blocks.push(OemChecksumBlock {
                            label: format!("{} #{}.{} ADD16", blk.block_name, bi + 1, ci + 1),
                            start,
                            end: end_incl,
                            store_offset: Some(adj_off),
                            stored: Some(u32_le(rom, adj_off)),
                            computed: Some(computed),
                            width_bits: 32,
                            correctable: true,
                            ok,
                            status: if ok { "ok" } else { "stale" }.to_string(),
                        });
                    }
                    other => {
                        crc_blocks.push(OemChecksumBlock {
                            label: format!("{} #{}.{} Algo0x{other:02X}", blk.block_name, bi + 1, ci + 1),
                            start,
                            end: end_incl,
                            store_offset: None,
                            stored: Some(cs.cs_expected_val),
                            computed: None,
                            width_bits: 32,
                            correctable: false,
                            ok: false,
                            status: format!("unsupported_algo_0x{other:02X}"),
                        });
                    }
                }
            }
        }
    } else {
        let mut off = 0usize;
        while off + 16 <= rom.len() && crc_blocks.len() < 32 {
            let m_le = u32_le(rom, off);
            let m_be = u32_be(rom, off);
            if m_le == 0xDEAD_BEEF || m_be == 0xDEAD_BEEF {
                let little = m_le == 0xDEAD_BEEF;
                let (s_raw, e_raw, st_raw) = if little {
                    (u32_le(rom, off + 4), u32_le(rom, off + 8), u32_le(rom, off + 12))
                } else {
                    (u32_be(rom, off + 4), u32_be(rom, off + 8), u32_be(rom, off + 12))
                };
                if let Some((start, end_incl, store)) = translate_tricore_range(s_raw, e_raw, st_raw, rom.len()) {
                    let stored = if little { u32_le(rom, store) } else { u32_be(rom, store) };
                    if !(stored == 0 && u32_le(rom, start) == 0) {
                        let (castagnoli, ieee) = compute_excluding_store(rom, start, end_incl, store);
                        let (computed, ok) = if stored == ieee {
                            (ieee, true)
                        } else {
                            (castagnoli, stored == castagnoli)
                        };
                        crc_blocks.push(OemChecksumBlock {
                            label: format!("TriCore 0xDEADBEEF Block @0x{off:X}"),
                            start,
                            end: end_incl,
                            store_offset: Some(store),
                            stored: Some(stored),
                            computed: Some(computed),
                            width_bits: 32,
                            correctable: false,
                            ok,
                            status: if ok { "ok" } else { "stale" }.to_string(),
                        });
                        off += 16;
                        continue;
                    }
                }
            }
            off += 4;
        }
    }

    if !has_family && !tprot_detected && rsa_signature_zones.is_empty() && crc_blocks.is_empty() {
        return None;
    }

    Some(TricoreBlockDiscoveryReport {
        crc_blocks,
        rsa_signature_zones,
        tprot_detected,
    })
}

/// Discovers TriCore descriptors and flags read-only RSA/TPROT protection zones honestly.
pub fn discover_and_verify_tricore_blocks(rom: &[u8]) -> Option<OemChecksumReport> {
    let report = analyze_tricore_blocks_and_signatures(rom)?;
    let all_ok = !report.crc_blocks.is_empty() && report.crc_blocks.iter().all(|b| b.ok);
    let has_medc = !parse_medc17_blocks(rom).is_empty();
    let mut notes = vec![if has_medc {
        "Verified Bosch MED17/EDC17 FADECAFE/CAFEAFFE block CRCs & ADD sums; OEM RSA/TPROT signature zones cannot be forged offline — flasher service/boot unlock may still be required.".to_string()
    } else {
        "OEM RSA/TPROT signature blocks cannot be forged offline; flasher boot/service unlock required.".to_string()
    }];
    if has_medc {
        let rsa_summary = super::bosch_med17_rsa::verify_med17_rsa_blocks(rom);
        if let Some(rsa_note) = rsa_summary.format_advisory_note() {
            notes.push(rsa_note);
        }
    }
    if report.tprot_detected {
        notes.push("TPROT tuning protection marker detected in firmware image.".to_string());
    }
    for (s, e, desc) in report.rsa_signature_zones.iter().take(6) {
        notes.push(format!("Signature/TPROT zone [0x{s:X}..0x{e:X}]: {desc}"));
    }

    Some(OemChecksumReport {
        algorithm_id: "bosch_tricore_med17_auto".to_string(),
        algorithm_name: "Bosch TriCore MED17/EDC17 Block Auto-Scanner".to_string(),
        family: "Bosch TriCore".to_string(),
        variant: if has_medc {
            if report.tprot_detected {
                "MED17/EDC17 FADECAFE + TPROT Guard".to_string()
            } else {
                "MED17/EDC17 FADECAFE Blocks".to_string()
            }
        } else if report.tprot_detected {
            "TriCore + TPROT/RSA Zone Guard".to_string()
        } else {
            "TriCore Descriptor Scan".to_string()
        },
        blocks: report.crc_blocks,
        all_ok,
        notes,
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

/// Auto-detect wrapper that avoids emitting 0-block marker stubs on non-MED17 binaries (e.g., MG1/MD1).
pub fn auto_detect_tricore_med17(rom: &[u8]) -> Option<OemChecksumReport> {
    let rep = discover_and_verify_tricore_blocks(rom)?;
    if rep.blocks.is_empty() {
        None
    } else {
        Some(rep)
    }
}

/// Repairs Bosch MED17/EDC17 `ADD32`, `ADD16`, and `CRC32` (GF(2) matrix) block integrity.
/// Keeps OEM RSA/TPROT signature bytes untouched; `ChecksumCoverage::Partial` remains in effect.
pub fn repair_medc17_blocks(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let blocks = parse_medc17_blocks(rom);
    if blocks.is_empty() {
        return Err(
            "bosch_tricore_med17_auto: no repairable Bosch FADECAFE/CAFEAFFE checksum structures found; OEM RSA/TPROT or external TriCore descriptors require explicit CRC specs or flasher unlock."
                .to_string(),
        );
    }
    let mut out = rom.to_vec();

    // Pass 1: ADD32 / ADD16 ordered innermost-first so inner sub-block adjustments settle before outer block sums.
    let mut add_jobs: Vec<(usize, usize, usize, u8, u32, u32)> = Vec::new();
    for blk in &blocks {
        if blk.is_unprogrammed {
            continue;
        }
        for cs in &blk.structures {
            if !matches!(cs.cs_algorithm, 0x01 | 0x10) {
                continue;
            }
            if let (Some(s), Some(e)) = (
                medc17_mem_to_file(cs.cs_start, blk.block_start, blk.bin_start, out.len()),
                medc17_mem_to_file(cs.cs_end, blk.block_start, blk.bin_start, out.len()),
            ) {
                if s + 3 <= e && e < out.len() {
                    add_jobs.push((e - s, s, e, cs.cs_algorithm, cs.cs_start_val, cs.cs_expected_val));
                }
            }
        }
    }
    add_jobs.sort_by_key(|j| j.0);
    for (_, s, e, algo, init, exp) in add_jobs {
        let cur = if algo == 0x01 {
            calc_medc17_add32(&out, s, e, init)
        } else {
            calc_medc17_add16(&out, s, e, init)
        };
        if cur != exp {
            let diff = exp.wrapping_sub(cur);
            let slot = e - 3;
            let next_val = u32_le(&out, slot).wrapping_add(diff);
            write_u32_le(&mut out, slot, next_val);
        }
    }

    // Pass 2: CRC32 solved analytically over GF(2) into the epilog adjust slot (bin_end - 7).
    for blk in &blocks {
        if blk.is_unprogrammed {
            continue;
        }
        let epilog_adjust = blk.bin_end.saturating_sub(7);
        for cs in &blk.structures {
            if cs.cs_algorithm != 0x00 {
                continue;
            }
            let Some(s) = medc17_mem_to_file(cs.cs_start, blk.block_start, blk.bin_start, out.len()) else {
                continue;
            };
            let Some(e) = medc17_mem_to_file(cs.cs_end, blk.block_start, blk.bin_start, out.len()) else {
                continue;
            };
            let target = !cs.cs_expected_val;
            if s + 3 > e || e >= out.len() || calc_medc17_crc32(&out, s, e, cs.cs_start_val) == target {
                continue;
            }
            if epilog_adjust < s || epilog_adjust + 3 > e || !(epilog_adjust - s).is_multiple_of(4) {
                continue;
            }
            let patch = solve_medc17_crc32_gf2(&out, s, e, epilog_adjust, cs.cs_start_val, target)
                .ok_or_else(|| format!("GF(2) CRC32 solver found no solution for '{}' at 0x{s:X}..0x{e:X}", blk.block_name))?;
            write_u32_le(&mut out, epilog_adjust, patch);
            if calc_medc17_crc32(&out, s, e, cs.cs_start_val) != target {
                return Err(format!("Post-write CRC32 verification failed for '{}'", blk.block_name));
            }
        }
    }

    let rep = discover_and_verify_tricore_blocks(&out)
        .ok_or_else(|| "MEDC17 post-repair verification returned empty report".to_string())?;
    Ok((out, rep))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriCoreCrcBlockSpec {
    pub label: &'static str,
    pub start: usize,
    pub end_incl: usize,
    pub store_offset: usize,
    pub little_endian: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedTriCoreCrcBlockSpec {
    pub label: String,
    pub start: usize,
    pub end_incl: usize,
    pub store_offset: usize,
    pub little_endian: bool,
}

fn verify_edc17_slices<'a>(
    rom: &[u8],
    specs: impl Iterator<Item = (&'a str, usize, usize, usize, bool)>,
) -> OemChecksumReport {
    let mut blocks = Vec::new();
    for (label, start, end_incl, store_offset, little_endian) in specs {
        if start > end_incl
            || end_incl >= rom.len()
            || store_offset.checked_add(4).is_none_or(|e| e > rom.len())
        {
            blocks.push(OemChecksumBlock {
                label: label.to_string(),
                start,
                end: end_incl,
                store_offset: Some(store_offset),
                stored: None,
                computed: None,
                width_bits: 32,
                correctable: false,
                ok: false,
                status: "out_of_range".to_string(),
            });
            continue;
        }
        let store_end = store_offset.saturating_add(4);
        let payload: Vec<u8> = (start..=end_incl)
            .filter(|addr| *addr < store_offset || *addr >= store_end)
            .map(|addr| rom[addr])
            .collect();
        let computed = crc32_castagnoli(&payload);
        let stored = if little_endian {
            u32_le(rom, store_offset)
        } else {
            u32_be(rom, store_offset)
        };
        let ok = stored == computed;
        blocks.push(OemChecksumBlock {
            label: label.to_string(),
            start,
            end: end_incl,
            store_offset: Some(store_offset),
            stored: Some(stored),
            computed: Some(computed),
            width_bits: 32,
            correctable: true,
            ok,
            status: if ok { "ok" } else { "stale" }.to_string(),
        });
    }
    let all_ok = !blocks.is_empty() && blocks.iter().all(|b| b.ok);
    OemChecksumReport {
        algorithm_id: "bosch_edc17_crc32c".to_string(),
        algorithm_name: "Bosch TriCore EDC17/MED17 (CRC-32C Castagnoli)".to_string(),
        family: "Bosch TriCore".to_string(),
        variant: "Explicit CRC-32C block descriptors".to_string(),
        blocks,
        all_ok,
        notes: vec![
            "Verifies CRC-32C data integrity blocks; OEM RSA/TPROT signatures are outside CRC repair.".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    }
}

/// Verifies caller-supplied TriCore EDC17/MED17 CRC-32C (Castagnoli) block descriptors.
///
/// Honest boundary: verifies and updates CRC-32C integrity blocks only; RSA/TPROT
/// OEM digital signatures require the OEM private key and are not bypassable offline.
pub fn verify_edc17_crc32c_blocks(rom: &[u8], specs: &[TriCoreCrcBlockSpec]) -> OemChecksumReport {
    verify_edc17_slices(
        rom,
        specs
            .iter()
            .map(|s| (s.label, s.start, s.end_incl, s.store_offset, s.little_endian)),
    )
}

pub fn verify_edc17_crc32c_owned(
    rom: &[u8],
    specs: &[OwnedTriCoreCrcBlockSpec],
) -> OemChecksumReport {
    verify_edc17_slices(
        rom,
        specs
            .iter()
            .map(|s| (s.label.as_str(), s.start, s.end_incl, s.store_offset, s.little_endian)),
    )
}

fn repair_edc17_slices<'a, I>(rom: &[u8], specs_fn: impl Fn() -> I) -> Result<(Vec<u8>, OemChecksumReport), String>
where
    I: Iterator<Item = (&'a str, usize, usize, usize, bool)>,
{
    let mut out = rom.to_vec();
    for _pass in 0..4 {
        let before = out.clone();
        let current = verify_edc17_slices(&out, specs_fn());
        for (b, (_lbl, _s, _e, store_offset, little_endian)) in current.blocks.iter().zip(specs_fn()) {
            if !b.correctable {
                return Err(format!("Block '{}' out of range", b.label));
            }
            if let Some(val) = b.computed {
                if little_endian {
                    write_u32_le(&mut out, store_offset, val);
                } else {
                    write_u32_be(&mut out, store_offset, val);
                }
            }
        }
        let after = verify_edc17_slices(&out, specs_fn());
        if after.all_ok {
            return Ok((out, after));
        }
        if out == before {
            break;
        }
    }
    let after = verify_edc17_slices(&out, specs_fn());
    if !after.all_ok && after.blocks.iter().all(|b| b.correctable) {
        return Err("EDC17 CRC-32C repair failed to converge across nested blocks".to_string());
    }
    Ok((out, after))
}

pub fn repair_edc17_crc32c_blocks(
    rom: &[u8],
    specs: &[TriCoreCrcBlockSpec],
) -> Result<(Vec<u8>, OemChecksumReport), String> {
    repair_edc17_slices(rom, || {
        specs
            .iter()
            .map(|s| (s.label, s.start, s.end_incl, s.store_offset, s.little_endian))
    })
}

pub fn repair_edc17_crc32c_owned(
    rom: &[u8],
    specs: &[OwnedTriCoreCrcBlockSpec],
) -> Result<(Vec<u8>, OemChecksumReport), String> {
    repair_edc17_slices(rom, || {
        specs
            .iter()
            .map(|s| (s.label.as_str(), s.start, s.end_incl, s.store_offset, s.little_endian))
    })
}

// ===========================================================================
// Bosch MG1 / MD1 Auto Descriptor Block Engine (PowerPC BE & TriCore LE)
// ===========================================================================

#[derive(Clone, Debug)]
struct Mg1AutoBlock {
    rec_off: usize,
    start_va: u32,
    start_file: usize,
    end_file: usize,
    store_file: usize,
    little_endian: bool,
}

fn find_mg1_auto_blocks(rom: &[u8]) -> Vec<Mg1AutoBlock> {
    if rom.len() < 0x1_0000 {
        return Vec::new();
    }
    const BE_TAG: [u8; 4] = [0x00, 0x09, 0x00, 0x02];
    const LE_TAG: [u8; 4] = [0x09, 0x00, 0x00, 0x02];
    const FILL: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

    let mut out = Vec::new();
    let mut i = 8usize;
    while i + 8 <= rom.len() {
        if (i & 0xFFF) < 0x400 {
            let tag = &rom[i..i + 4];
            if tag == BE_TAG || tag == LE_TAG {
                let le = tag == LE_TAG;
                let rec = i - 8;
                let (s_va, e_va, st_va) = if le {
                    (u32_le(rom, rec), u32_le(rom, rec + 4), u32_le(rom, rec + 12))
                } else {
                    (u32_be(rom, rec), u32_be(rom, rec + 4), u32_be(rom, rec + 12))
                };
                if e_va > s_va
                    && (e_va - s_va) >= 0x100
                    && e_va.checked_add(1) == Some(st_va)
                    && (s_va & 0xFFF) < 0x400
                {
                    let blk_base = rec & !0xFFF;
                    let delta = (e_va - s_va) as usize;
                    if let Some(sf) = blk_base.checked_add(s_va as usize & 0xFFF) {
                        if let Some(ef) = sf.checked_add(delta) {
                            if let Some(stf) = ef.checked_add(1) {
                                if stf.checked_add(4).is_some_and(|end| end <= rom.len())
                                    && stf >= 4
                                    && rom[stf - 4..stf] == FILL
                                    && out.iter().all(|b: &Mg1AutoBlock| b.store_file != stf)
                                {
                                    out.push(Mg1AutoBlock {
                                        rec_off: rec,
                                        start_va: s_va,
                                        start_file: sf,
                                        end_file: ef,
                                        store_file: stf,
                                        little_endian: le,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        i += 4;
    }
    out
}

/// Verifies automotive Bosch MG1 / MD1 (PowerPC BE SPC5777M & TriCore LE TC298/TC3xx)
/// `0x00090002` / `0x09000002` descriptor CRC-32 IEEE blocks.
fn is_mg1_pki_cert_block(rom: &[u8], blk: &Mg1AutoBlock) -> bool {
    rom.get(blk.start_file) == Some(&0x63)
        && blk.start_file <= blk.end_file
        && blk.end_file < rom.len()
        && find_subslice(&rom[blk.start_file..=blk.end_file], b"RBA", 0).is_some()
}

pub fn verify_bosch_mg1_auto(rom: &[u8]) -> Option<OemChecksumReport> {
    let blks = find_mg1_auto_blocks(rom);
    if blks.is_empty() {
        return None;
    }
    let is_le = blks[0].little_endian;
    let virt_base = blks[0].start_va.wrapping_sub(blks[0].start_file as u32);
    let mut blocks = Vec::with_capacity(blks.len());
    let mut has_pki_cert_block = false;
    for (idx, b) in blks.iter().enumerate() {
        let is_pki = is_mg1_pki_cert_block(rom, b);
        has_pki_cert_block |= is_pki;
        let stored = if b.little_endian {
            u32_le(rom, b.store_file)
        } else {
            u32_be(rom, b.store_file)
        };
        let computed = compute_crc32(&rom[b.start_file..=b.end_file]);
        let ok = stored == computed;
        blocks.push(OemChecksumBlock {
            label: format!("MG1/MD1 Block #{} (@desc 0x{:X})", idx + 1, b.rec_off),
            start: b.start_file,
            end: b.end_file,
            store_offset: Some(b.store_file),
            stored: Some(stored),
            computed: Some(computed),
            width_bits: 32,
            correctable: !is_pki,
            ok,
            status: if ok {
                "ok"
            } else if is_pki {
                "stale (PKI/HSM immutable)"
            } else {
                "stale"
            }
            .to_string(),
        });
    }
    let all_ok = blocks.iter().all(|b| b.ok);
    let has_rsa = find_subslice(rom, &[0xFE, 0xED, 0xAF, 0xFE], 0).is_some()
        || find_subslice(rom, &[0xFE, 0xAF, 0xED, 0xFE], 0).is_some();
    let mut notes = vec![format!(
        "Bosch MG1/MD1 {} IEEE CRC-32 across {} descriptor block(s) (inferred flash base 0x{virt_base:08X}); secondary seeds & OEM RSA signatures are outside CRC repair.",
        if is_le { "TriCore LE" } else { "PowerPC BE" },
        blocks.len()
    )];
    if has_pki_cert_block {
        notes.push("Block(s) with header tag 0x63 / PKI certificate (RBA*) are OEM HSM/security blocks; CRC repair leaves PKI-protected regions untouched.".to_string());
    }
    if has_rsa {
        notes.push("OEM RSA signature trailer (FEEDAFFE/FEAFEDFE) detected — flasher unlock/resign required.".to_string());
    }
    Some(OemChecksumReport {
        algorithm_id: "bosch_mg1_auto".to_string(),
        algorithm_name: "Bosch MG1 / MD1 (PowerPC BE & TriCore LE CRC-32)".to_string(),
        family: "Bosch MG1/MD1".to_string(),
        variant: if is_le { "TriCore LE" } else { "PowerPC BE" }.to_string(),
        blocks,
        all_ok,
        notes,
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

/// Repairs standard IEEE CRC-32 descriptors on Bosch MG1 / MD1 images (RSA/secondary seeds untouched).
pub fn repair_bosch_mg1_auto(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let blks = find_mg1_auto_blocks(rom);
    if blks.is_empty() {
        return Err("ROM does not match Bosch MG1 / MD1 descriptor layout".to_string());
    }
    let mut out = rom.to_vec();
    for b in blks {
        if is_mg1_pki_cert_block(&out, &b) {
            continue;
        }
        let computed = compute_crc32(&out[b.start_file..=b.end_file]);
        if b.little_endian {
            write_u32_le(&mut out, b.store_file, computed);
        } else {
            write_u32_be(&mut out, b.store_file, computed);
        }
    }
    let rep = verify_bosch_mg1_auto(&out)
        .ok_or_else(|| "Bosch MG1 / MD1 post-repair verify failed".to_string())?;
    if rep.blocks.iter().any(|b| b.correctable && !b.ok) {
        return Err("Bosch MG1 / MD1 repair left one or more correctable blocks invalid".to_string());
    }
    Ok((out, rep))
}

// ===========================================================================
// Native Blind Checksum Sweep (ported from OpenRemap checksum.rs + checksum.py)
// ===========================================================================

#[derive(Clone, Copy)]
enum SweepAlgo {
    Sum8,
    Sum16Bytes,
    Sum16Le,
    Sum16Be,
    Xor8,
    Xor16Le,
    Xor16Be,
    Crc8,
    Crc16Ccitt,
    Crc16Arc,
    Crc32Ieee,
    Sum16LeAcc32,
    Sum16BeAcc32,
}

impl SweepAlgo {
    const ALL: [Self; 13] = [
        Self::Sum8,
        Self::Sum16Bytes,
        Self::Sum16Le,
        Self::Sum16Be,
        Self::Xor8,
        Self::Xor16Le,
        Self::Xor16Be,
        Self::Crc8,
        Self::Crc16Ccitt,
        Self::Crc16Arc,
        Self::Crc32Ieee,
        Self::Sum16LeAcc32,
        Self::Sum16BeAcc32,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Sum8 => "sum8",
            Self::Sum16Bytes => "sum16_bytes",
            Self::Sum16Le => "sum16_le",
            Self::Sum16Be => "sum16_be",
            Self::Xor8 => "xor8",
            Self::Xor16Le => "xor16_le",
            Self::Xor16Be => "xor16_be",
            Self::Crc8 => "crc8_maxim",
            Self::Crc16Ccitt => "crc16_ccitt",
            Self::Crc16Arc => "crc16_arc",
            Self::Crc32Ieee => "crc32_ieee",
            Self::Sum16LeAcc32 => "sum16_le_acc32",
            Self::Sum16BeAcc32 => "sum16_be_acc32",
        }
    }

    fn width_bytes(self) -> usize {
        match self {
            Self::Sum8 | Self::Xor8 | Self::Crc8 => 1,
            Self::Sum16Bytes | Self::Sum16Le | Self::Sum16Be | Self::Xor16Le | Self::Xor16Be
            | Self::Crc16Ccitt | Self::Crc16Arc => 2,
            Self::Crc32Ieee | Self::Sum16LeAcc32 | Self::Sum16BeAcc32 => 4,
        }
    }

    fn inits(self) -> [u32; 2] {
        match self.width_bytes() {
            1 => [0x00, 0xFF],
            2 => [0x0000, 0xFFFF],
            _ => [0x0000_0000, 0xFFFF_FFFF],
        }
    }
}

fn eval_sweep(algo: SweepAlgo, data: &[u8], init: u32) -> u32 {
    match algo {
        SweepAlgo::Sum8 => {
            let mut s = init & 0xFF;
            for &b in data {
                s = s.wrapping_add(b as u32);
            }
            s & 0xFF
        }
        SweepAlgo::Sum16Bytes => {
            let mut s = init & 0xFFFF;
            for &b in data {
                s = s.wrapping_add(b as u32);
            }
            s & 0xFFFF
        }
        SweepAlgo::Sum16Le | SweepAlgo::Sum16Be => {
            let le = matches!(algo, SweepAlgo::Sum16Le);
            let mut s = init & 0xFFFF;
            let (chunks, rem) = data.as_chunks::<2>();
            for &chunk in chunks {
                let w = if le { u16::from_le_bytes(chunk) } else { u16::from_be_bytes(chunk) };
                s = s.wrapping_add(w as u32);
            }
            if let Some(&last) = rem.first() {
                s = s.wrapping_add(last as u32);
            }
            s & 0xFFFF
        }
        SweepAlgo::Xor8 => {
            let mut s = init & 0xFF;
            for &b in data {
                s ^= b as u32;
            }
            s
        }
        SweepAlgo::Xor16Le | SweepAlgo::Xor16Be => {
            let le = matches!(algo, SweepAlgo::Xor16Le);
            let mut s = init & 0xFFFF;
            let (chunks, _) = data.as_chunks::<2>();
            for &chunk in chunks {
                let w = if le { u16::from_le_bytes(chunk) } else { u16::from_be_bytes(chunk) };
                s ^= w as u32;
            }
            s
        }
        SweepAlgo::Crc8 => crc8_maxim(data, init as u8) as u32,
        SweepAlgo::Crc16Ccitt => {
            if init == 0xFFFF {
                return crc16_ccitt(data) as u32;
            }
            let mut crc = init as u16;
            for &b in data {
                crc ^= (b as u16) << 8;
                for _ in 0..8 {
                    crc = if (crc & 0x8000) != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
                }
            }
            crc as u32
        }
        SweepAlgo::Crc16Arc => crc16_arc(data, init as u16) as u32,
        SweepAlgo::Crc32Ieee => compute_crc32_with_initial(data, init),
        SweepAlgo::Sum16LeAcc32 | SweepAlgo::Sum16BeAcc32 => {
            let le = matches!(algo, SweepAlgo::Sum16LeAcc32);
            let mut s = init;
            let (chunks, _) = data.as_chunks::<2>();
            for &chunk in chunks {
                let w = if le { u16::from_le_bytes(chunk) } else { u16::from_be_bytes(chunk) };
                s = s.wrapping_add(w as u32);
            }
            s
        }
    }
}

fn is_erased_chunk(chunk: &[u8]) -> bool {
    if chunk.is_empty() {
        return true;
    }
    let mut c00 = 0usize;
    let mut cff = 0usize;
    let mut cc3 = 0usize;
    for &b in chunk {
        match b {
            0x00 => c00 += 1,
            0xFF => cff += 1,
            0xC3 => cc3 += 1,
            _ => {}
        }
    }
    let max = c00.max(cff).max(cc3);
    max * 10 >= chunk.len() * 9
}

fn read_width(buf: &[u8], off: usize, w: usize, le: bool) -> Option<u32> {
    if off + w > buf.len() {
        return None;
    }
    Some(match w {
        1 => buf[off] as u32,
        2 => if le { u16_le(buf, off) as u32 } else { u16_be(buf, off) as u32 },
        4 => if le { u32_le(buf, off) } else { u32_be(buf, off) },
        _ => return None,
    })
}

/// Runs a closed parameterized checksum sweep over whole-file and 16/32/64 KiB page schemes.
pub fn blind_checksum_sweep(rom: &[u8]) -> Vec<SweepMatch> {
    let n = rom.len();
    if n < 16 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for algo in SweepAlgo::ALL {
        let w = algo.width_bytes();
        let mask: u32 = match w {
            1 => 0xFF,
            2 => 0xFFFF,
            _ => 0xFFFF_FFFF,
        };
        for init in algo.inits() {
            // Whole-file store at end
            if n > w {
                let val = eval_sweep(algo, &rom[..n - w], init);
                for x in algo.inits() {
                    let direct = (val ^ x) & mask;
                    let compl = direct.wrapping_neg() & mask;
                    for le in if w == 1 { vec![true] } else { vec![true, false] } {
                        if let Some(stored) = read_width(rom, n - w, w, le) {
                            for (is_comp, expected) in [(false, direct), (true, compl)] {
                                if stored == expected {
                                    out.push(SweepMatch {
                                        algo: algo.name().to_string(),
                                        init,
                                        final_xor: x,
                                        region: "whole".to_string(),
                                        exclude_tail: w,
                                        store_location: "file_end".to_string(),
                                        store_le: le,
                                        complement: is_comp,
                                        pages_matched: 1,
                                        pages_total: 1,
                                        rate_bps: 10_000,
                                    });
                                }
                            }
                        }
                    }
                }
            }
            // Per-page variants (16K, 32K, 64K) when at least 3 non-erased pages exist
            for (ps, label) in [(0x4000usize, "page16"), (0x8000, "page32"), (0x10000, "page64")] {
                if n < 2 * ps {
                    continue;
                }
                let pages: Vec<(usize, usize)> = (0..n - (n % ps))
                    .step_by(ps)
                    .map(|s| (s, (s + ps).min(n)))
                    .filter(|&(s, e)| e - s > w && !is_erased_chunk(&rom[s..e]))
                    .collect();
                if pages.len() < 3 {
                    continue;
                }
                for x in algo.inits() {
                    for le in if w == 1 { vec![true] } else { vec![true, false] } {
                        for is_comp in [false, true] {
                            let matched = pages
                                .iter()
                                .filter(|&&(s, e)| {
                                    let val = (eval_sweep(algo, &rom[s..e - w], init) ^ x) & mask;
                                    let exp = if is_comp { val.wrapping_neg() & mask } else { val };
                                    read_width(rom, e - w, w, le) == Some(exp)
                                })
                                .count();
                            if matched * 10 >= pages.len() * 9 {
                                let rate_bps = ((matched * 10_000) / pages.len()) as u16;
                                out.push(SweepMatch {
                                    algo: algo.name().to_string(),
                                    init,
                                    final_xor: x,
                                    region: label.to_string(),
                                    exclude_tail: w,
                                    store_location: "page_end".to_string(),
                                    store_le: le,
                                    complement: is_comp,
                                    pages_matched: matched,
                                    pages_total: pages.len(),
                                    rate_bps,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.rate_bps.cmp(&a.rate_bps).then_with(|| a.algo.cmp(&b.algo)));
    out
}

#[cfg(test)]
mod regression_tests {
    use super::*;

    #[test]
    fn solve_medc17_crc32_gf2_handles_trailing_dwords_and_mg1_preserves_pki_blocks() {
        // 1. Mid-block GF(2) CRC-32 patch at offset +8 with trailing dwords.
        let mut buf = vec![0x11u8; 32];
        buf[28..32].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        let target = 0xCAFE_BABEu32;
        let patch = solve_medc17_crc32_gf2(&buf, 0, 31, 8, 0x1234_5678, target)
            .expect("GF(2) solve with trailing dwords must succeed");
        buf[8..12].copy_from_slice(&patch.to_le_bytes());
        assert_eq!(calc_medc17_crc32(&buf, 0, 31, 0x1234_5678), target);

        // 2. MG1/MD1 PKI certificate block (0x63 + RBA) stays immutable & flagged even when CRC is stale or ok.
        let mut mg1 = vec![0x00u8; 0x1_0000];
        let write_mg1_block = |rom: &mut [u8], base: usize, start_rel: usize, end_rel: usize, valid_crc: bool| {
            let s_va = 0x8000_0000u32 + (base + start_rel) as u32;
            let e_va = 0x8000_0000u32 + (base + end_rel) as u32;
            let st_va = e_va + 1;
            let desc = base;
            rom[desc..desc + 4].copy_from_slice(&s_va.to_le_bytes());
            rom[desc + 4..desc + 8].copy_from_slice(&e_va.to_le_bytes());
            rom[desc + 8..desc + 12].copy_from_slice(&[0x09, 0x00, 0x00, 0x02]);
            rom[desc + 12..desc + 16].copy_from_slice(&st_va.to_le_bytes());
            let fill_off = base + end_rel + 1 - 4;
            rom[fill_off..fill_off + 4].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
            let crc = compute_crc32(&rom[base + start_rel..=base + end_rel]);
            let stored = if valid_crc { crc } else { crc ^ 0x5555_5555 };
            rom[base + end_rel + 1..base + end_rel + 5].copy_from_slice(&stored.to_le_bytes());
        };
        // Standard block @0x1000 (stale -> must be repaired)
        mg1[0x1100..0x1104].copy_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);
        write_mg1_block(&mut mg1, 0x1000, 0x100, 0x2FF, false);
        // PKI block @0x2000 (0x63 + RBA with stale CRC -> must stay immutable)
        mg1[0x2100] = 0x63;
        mg1[0x2110..0x2113].copy_from_slice(b"RBA");
        write_mg1_block(&mut mg1, 0x2000, 0x100, 0x2FF, false);
        let orig_pki_crc = u32_le(&mg1, 0x2300);

        let pre = verify_bosch_mg1_auto(&mg1).expect("mg1 detect");
        assert!(pre.blocks[0].correctable);
        assert!(!pre.blocks[1].correctable);
        assert!(pre.notes.iter().any(|n| n.contains("PKI")));

        let (repaired, post) = repair_bosch_mg1_auto(&mg1).expect("repair mg1");
        assert!(post.blocks[0].ok);
        assert_eq!(u32_le(&repaired, 0x2300), orig_pki_crc, "PKI store word must remain untouched");
    }
}
