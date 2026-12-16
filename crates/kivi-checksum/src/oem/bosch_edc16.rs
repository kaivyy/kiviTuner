//! Bosch EDC16 (U1 / U31 / U34 / C8 / C31 / C39) checksum verifier & repairer.
//!
//! Ported from ZedSuite's `edc16-checksum.ts`.
//! Protected regions carry magic `FA DE CA FE CA FE AF FE` at `start + 0x3C`, with
//! big-endian bounds `[start_addr, end_addr]` stored immediately before the magic.
//! The sum of big-endian 32-bit words across `[start..=end]` must equal `0xD01FE500`,
//! balanced at the final dword `end + 1 - 4`.

use super::{u32_be, write_u32_be, ChecksumCoverage, OemChecksumBlock, OemChecksumReport};

use std::collections::HashSet;

const EDC16_MAGIC: [u8; 8] = [0xFA, 0xDE, 0xCA, 0xFE, 0xCA, 0xFE, 0xAF, 0xFE];
const MAGIC_OFFSET: usize = 0x3C;
const TARGET_SUM: u32 = 0xD01F_E500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edc16Region {
    pub start: usize,
    pub end: usize,
    pub checksum_offset: usize,
}

fn try_edc16_base(rom: &[u8], start_addr: usize, end_addr: usize, base: usize) -> Option<(usize, usize, bool)> {
    if start_addr < base || end_addr <= start_addr {
        return None;
    }
    let start = start_addr - base;
    let end = end_addr - base;
    if end >= rom.len() || end - start < 0x3F || !((end - start) + 1).is_multiple_of(4) {
        return None;
    }
    let sum = sum_u32_be_inclusive(rom, start, end);
    Some((start, end, sum == TARGET_SUM))
}

/// Locates every valid aligned EDC16 checksum region in `rom` (VAG, BMW, PSA, Opel, Alfa).
pub fn find_edc16_regions(rom: &[u8]) -> Vec<Edc16Region> {
    let mut regions = Vec::new();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    if rom.len() < 8 + EDC16_MAGIC.len() {
        return regions;
    }
    for i in 8..=rom.len() - EDC16_MAGIC.len() {
        if rom[i..i + EDC16_MAGIC.len()] != EDC16_MAGIC {
            continue;
        }
        let start_addr = u32_be(rom, i - 8) as usize;
        let end_addr = u32_be(rom, i - 4) as usize;
        if end_addr <= start_addr
            || end_addr - start_addr < 0x3F
            || !((end_addr - start_addr) + 1).is_multiple_of(4)
        {
            continue;
        }
        let legacy_base = i
            .checked_sub(MAGIC_OFFSET)
            .and_then(|anchor| start_addr.checked_sub(anchor));
        let mut bases = Vec::with_capacity(7);
        if let Some(lb) = legacy_base {
            bases.push(lb);
        }
        bases.extend([0usize, 0x0080_0000, 0x0010_0000, 0x01C0_0000]);
        bases.push(start_addr & !0x000F_FFFF);
        bases.push(start_addr & !0x001F_FFFF);

        let mut chosen: Option<(usize, usize)> = None;
        let mut fallback: Option<(usize, usize)> = None;
        for base in bases {
            if let Some((start, end, matches_sum)) = try_edc16_base(rom, start_addr, end_addr, base) {
                if matches_sum {
                    chosen = Some((start, end));
                    break;
                }
                // Accept edited/stale calibration spans if mapped via standard bases or aligned +0x3C anchor.
                let standard_base = matches!(base, 0 | 0x0080_0000 | 0x0010_0000 | 0x01C0_0000)
                    || (Some(base) == legacy_base
                        && start.is_multiple_of(0x100)
                        && (end + 1).is_multiple_of(0x100));
                if fallback.is_none()
                    && standard_base
                    && ((i & !0xFFFF) == (start & !0xFFFF) || i <= start + 0x100)
                {
                    fallback = Some((start, end));
                }
            }
        }
        if let Some((start, end)) = chosen.or(fallback) {
            if seen.insert((start, end)) {
                regions.push(Edc16Region {
                    start,
                    end,
                    checksum_offset: end + 1 - 4,
                });
            }
        }
    }
    regions
}

fn sum_u32_be_inclusive(rom: &[u8], start: usize, end: usize) -> u32 {
    let mut sum = 0u32;
    let mut i = start;
    while i + 3 <= end && i + 3 < rom.len() {
        sum = sum.wrapping_add(u32_be(rom, i));
        i += 4;
    }
    sum
}

pub fn verify_edc16(rom: &[u8]) -> Option<OemChecksumReport> {
    let regions = find_edc16_regions(rom);
    if regions.is_empty() {
        return None;
    }
    let blocks: Vec<OemChecksumBlock> = regions
        .into_iter()
        .enumerate()
        .map(|(idx, r)| {
            let sum = sum_u32_be_inclusive(rom, r.start, r.end);
            let stored = u32_be(rom, r.checksum_offset);
            let expected = stored.wrapping_add(TARGET_SUM.wrapping_sub(sum));
            let ok = sum == TARGET_SUM;
            OemChecksumBlock {
                label: format!("EDC16 Region {}", idx + 1),
                start: r.start,
                end: r.end,
                store_offset: Some(r.checksum_offset),
                stored: Some(stored),
                computed: Some(expected),
                width_bits: 32,
                correctable: true,
                ok,
                status: if ok { "ok" } else { "stale" }.to_string(),
            }
        })
        .collect();
    let all_ok = blocks.iter().all(|b| b.ok);
    Some(OemChecksumReport {
        algorithm_id: "bosch_edc16".to_string(),
        algorithm_name: "Bosch EDC16U (FADECAFE descriptor)".to_string(),
        family: "Bosch EDC16".to_string(),
        variant: format!("{} KiB", rom.len() / 1024),
        blocks,
        all_ok,
        notes: vec![],
        coverage: ChecksumCoverage::Full,
        flasher_may_be_required: false,
    })
}

pub fn repair_edc16(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let report = verify_edc16(rom).ok_or_else(|| "No Bosch EDC16 FADECAFE regions detected".to_string())?;
    let mut out = rom.to_vec();
    for b in &report.blocks {
        if !b.ok {
            if let (Some(off), Some(expected)) = (b.store_offset, b.computed) {
                write_u32_be(&mut out, off, expected);
            }
        }
    }
    let after = verify_edc16(&out).ok_or_else(|| "EDC16 post-repair verify failed".to_string())?;
    Ok((out, after))
}
