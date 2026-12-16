//! Bosch self-describing multipoint checksum table engine (`[start][end][val][~val]`).
//!
//! Covers Bosch ME7.x (little-endian), MED9/ME9 (big-endian), and related Bosch images whose
//! checksum descriptors store 16-byte `(start, end, expected, ~expected)` tuples across flash
//! address bases (`0x0`, `0x800000`, `0x80000000`, `0xA0000000`, `0x400000`, `0x1000000`).
//! Adapted under GPL-3.0-or-later from `ECU-Studio-AI` (`checksum_tables.py`).

use super::{
    u16_be, u16_le, u32_be, u32_le, write_u32_be, write_u32_le, ChecksumCoverage,
    OemChecksumBlock, OemChecksumReport,
};
use crate::primitives::compute_crc32;
use std::collections::{HashMap, HashSet};

const BASES: [u32; 7] = [
    0x0000_0000,
    0x0080_0000,
    0x0081_0000,
    0x8000_0000,
    0xA000_0000,
    0x0040_0000,
    0x0100_0000,
];
const MAX_RECORDS: usize = 400;
const MAX_PASSES: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MpAlgo {
    Sum32Bytes,
    Sum32WordsLe,
    Sum32WordsBe,
    Sum32DwordsLe,
    Sum32DwordsBe,
    Crc32Ieee,
}

impl MpAlgo {
    fn as_str(self) -> &'static str {
        match self {
            Self::Sum32Bytes => "sum32-bytes",
            Self::Sum32WordsLe => "sum32-words-le",
            Self::Sum32WordsBe => "sum32-words-be",
            Self::Sum32DwordsLe => "sum32-dwords-le",
            Self::Sum32DwordsBe => "sum32-dwords-be",
            Self::Crc32Ieee => "crc32-ieee",
        }
    }

    fn is_sum(self) -> bool {
        !matches!(self, Self::Crc32Ieee)
    }

    fn eval(self, slice: &[u8]) -> Option<u32> {
        match self {
            Self::Sum32Bytes => {
                let mut sum = 0u32;
                for &b in slice {
                    sum = sum.wrapping_add(b as u32);
                }
                Some(sum)
            }
            Self::Sum32WordsLe => {
                if !slice.len().is_multiple_of(2) {
                    return None;
                }
                let mut sum = 0u32;
                let mut i = 0usize;
                while i + 2 <= slice.len() {
                    sum = sum.wrapping_add(u16_le(slice, i) as u32);
                    i += 2;
                }
                Some(sum)
            }
            Self::Sum32WordsBe => {
                if !slice.len().is_multiple_of(2) {
                    return None;
                }
                let mut sum = 0u32;
                let mut i = 0usize;
                while i + 2 <= slice.len() {
                    sum = sum.wrapping_add(u16_be(slice, i) as u32);
                    i += 2;
                }
                Some(sum)
            }
            Self::Sum32DwordsLe => {
                if !slice.len().is_multiple_of(4) {
                    return None;
                }
                let mut sum = 0u32;
                let mut i = 0usize;
                while i + 4 <= slice.len() {
                    sum = sum.wrapping_add(u32_le(slice, i));
                    i += 4;
                }
                Some(sum)
            }
            Self::Sum32DwordsBe => {
                if !slice.len().is_multiple_of(4) {
                    return None;
                }
                let mut sum = 0u32;
                let mut i = 0usize;
                while i + 4 <= slice.len() {
                    sum = sum.wrapping_add(u32_be(slice, i));
                    i += 4;
                }
                Some(sum)
            }
            Self::Crc32Ieee => Some(compute_crc32(slice)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MultipointBlock {
    pub record: usize,
    pub start: usize,
    pub end: usize,
    pub stored: u32,
    pub little_endian: bool,
    pub base: u32,
    pub algorithm: Option<MpAlgo>,
}

impl MultipointBlock {
    fn self_covering(&self) -> bool {
        self.start <= self.record + 15 && self.record + 8 <= self.end
    }
}

fn algo_order(little_endian: bool) -> [MpAlgo; 6] {
    if little_endian {
        [
            MpAlgo::Sum32WordsLe,
            MpAlgo::Sum32WordsBe,
            MpAlgo::Sum32DwordsLe,
            MpAlgo::Sum32DwordsBe,
            MpAlgo::Sum32Bytes,
            MpAlgo::Crc32Ieee,
        ]
    } else {
        [
            MpAlgo::Sum32WordsBe,
            MpAlgo::Sum32WordsLe,
            MpAlgo::Sum32DwordsBe,
            MpAlgo::Sum32DwordsLe,
            MpAlgo::Sum32Bytes,
            MpAlgo::Crc32Ieee,
        ]
    }
}

fn find_multipoint_records(rom: &[u8]) -> Vec<MultipointBlock> {
    let n = rom.len();
    if n < 32 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen: HashSet<(usize, usize, usize)> = HashSet::new();

    for phase in [0usize, 2] {
        let mut off = phase;
        while off + 16 <= n {
            // Bitwise XOR with complement commutes with endianness, letting us skip 99.99999998% in 1 check.
            let v_le = u32_le(rom, off + 8);
            let c_le = u32_le(rom, off + 12);
            if (v_le ^ c_le) == 0xFFFF_FFFF
                && !matches!(
                    v_le,
                    0 | 0xFFFF_FFFF
                        | 0xCAFE_AFFE
                        | 0xFECA_AFFE
                        | 0xFADE_CAFE
                        | 0xDEAD_BEEF
                )
            {
                for little in [true, false] {
                    let (s_raw, e_raw, val) = if little {
                        (u32_le(rom, off), u32_le(rom, off + 4), v_le)
                    } else {
                        (u32_be(rom, off), u32_be(rom, off + 4), u32_be(rom, off + 8))
                    };
                    if val == 0 || val == 0xFFFF_FFFF || e_raw <= s_raw || (e_raw - s_raw) as usize > n {
                        continue;
                    }
                    let mut fallback: Option<MultipointBlock> = None;
                    let mut chosen: Option<MultipointBlock> = None;
                    for &base in &BASES {
                        if s_raw < base {
                            continue;
                        }
                        let a = (s_raw - base) as usize;
                        let b = (e_raw - base) as usize;
                        if a >= b || b >= n {
                            continue;
                        }
                        let slice = &rom[a..=b];
                        let matched = algo_order(little)
                            .into_iter()
                            .find(|alg| alg.eval(slice) == Some(val));
                        let cand = MultipointBlock {
                            record: off,
                            start: a,
                            end: b,
                            stored: val,
                            little_endian: little,
                            base,
                            algorithm: matched,
                        };
                        if matched.is_some() {
                            chosen = Some(cand);
                            break;
                        }
                        if fallback.is_none() {
                            fallback = Some(cand);
                        }
                    }
                    if let Some(pick) = chosen.or(fallback) {
                        if seen.insert((off, pick.start, pick.end)) {
                            out.push(pick);
                        }
                    }
                    if out.len() >= MAX_RECORDS {
                        out.sort_by_key(|r| r.record);
                        return out;
                    }
                }
            }
            off += 4;
        }
    }
    out.sort_by_key(|r| r.record);
    out
}

/// Identifies modified interior records inside verified contiguous +16-strided tables so
/// single-buffer checks can still catch calibration edits without flagging unrelated regions
/// (such as MPC5xx internal-flash descriptors or random code constants).
fn detect_flanked_stale_algos(records: &[MultipointBlock]) -> HashMap<usize, MpAlgo> {
    let mut result = HashMap::new();
    let by_rec: HashMap<usize, usize> = records.iter().enumerate().map(|(i, r)| (r.record, i)).collect();
    let mut cluster_algos: HashMap<(bool, u32), (usize, HashMap<MpAlgo, usize>)> = HashMap::new();
    for r in records {
        if let Some(a) = r.algorithm.filter(|a| a.is_sum()) {
            let entry = cluster_algos.entry((r.little_endian, r.base)).or_default();
            entry.0 += 1;
            *entry.1.entry(a).or_insert(0) += 1;
        }
    }

    for (idx, r) in records.iter().enumerate() {
        if r.algorithm.is_some() {
            continue;
        }
        // Skip sentinel & marker noise (both 16-bit padding and Bosch TriCore FADECAFE/CAFEAFFE/DEADBEEF).
        if matches!(
            r.stored,
            0xFFFF_0000
                | 0x0000_FFFF
                | 0x6666_6666
                | 0x7FFF_8000
                | 0xCAFE_AFFE
                | 0xFECA_AFFE
                | 0xFADE_CAFE
                | 0xDEAD_BEEF
        ) {
            continue;
        }
        // Walk left & right in +16 record steps sharing endianness + base
        let mut peers: Vec<(usize, MpAlgo)> = Vec::new();
        let mut left_adj: Option<&MultipointBlock> = None;
        let mut right_adj: Option<&MultipointBlock> = None;
        for dir in [-1isize, 1] {
            let mut step = 1isize;
            let mut cur = r.record as isize + dir * 16;
            while cur >= 0 {
                let Some(&ni) = by_rec.get(&(cur as usize)) else {
                    break;
                };
                let nb = &records[ni];
                if nb.little_endian != r.little_endian || nb.base != r.base {
                    break;
                }
                if let Some(a) = nb.algorithm {
                    if a.is_sum() {
                        peers.push((dir.signum() as usize, a));
                        if step == 1 {
                            if dir < 0 {
                                left_adj = Some(nb);
                            } else {
                                right_adj = Some(nb);
                            }
                        }
                    }
                }
                step += 1;
                cur += dir * 16;
            }
        }
        let has_left = peers.iter().any(|&(d, _)| d == usize::MAX);
        let has_right = peers.iter().any(|&(d, _)| d == 1);
        let interior_match = has_left && has_right && peers.len() >= 2;
        let contiguous_edge = (has_left ^ has_right)
            && peers.len() >= 2
            && r.end.saturating_sub(r.start) >= 0x200
            && r.stored != r.stored.swap_bytes()
            && (left_adj.is_some_and(|la| la.end < r.start && r.start - la.end <= 0x4000)
                || right_adj.is_some_and(|ra| r.end < ra.start && ra.start - r.end <= 0x4000));
        if interior_match || contiguous_edge {
            let mut counts: HashMap<MpAlgo, usize> = HashMap::new();
            for &(_, a) in &peers {
                *counts.entry(a).or_insert(0) += 1;
            }
            if let Some((&dom_algo, _)) = counts.iter().max_by_key(|kv| kv.1) {
                result.insert(idx, dom_algo);
            }
        } else if r.record + 16 == r.end + 1
            && (r.start & 0xFF) == 0
            && r.end.saturating_sub(r.start) >= 0x400
            && r.stored != r.stored.swap_bytes()
        {
            if let Some((total, counts)) = cluster_algos.get(&(r.little_endian, r.base)) {
                if *total >= 4 {
                    if let Some((&dom_algo, _)) = counts.iter().max_by_key(|kv| kv.1) {
                        result.insert(idx, dom_algo);
                    }
                }
            }
        }
    }
    result
}

fn build_report(
    rom: &[u8],
    proven: &[(usize, MultipointBlock, MpAlgo, bool)],
    unknown_count: usize,
) -> Option<OemChecksumReport> {
    build_report_min(rom, proven, unknown_count, 2)
}

fn build_report_min(
    rom: &[u8],
    proven: &[(usize, MultipointBlock, MpAlgo, bool)],
    unknown_count: usize,
    min_blocks: usize,
) -> Option<OemChecksumReport> {
    if proven.len() < min_blocks {
        return None;
    }
    let mut blocks = Vec::with_capacity(proven.len());
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for (idx, (_, b, algo, is_flanked_stale)) in proven.iter().enumerate() {
        *counts.entry(algo.as_str()).or_insert(0) += 1;
        let computed = algo.eval(&rom[b.start..=b.end]);
        let ok = computed == Some(b.stored);
        let correctable = algo.is_sum() || !b.self_covering();
        blocks.push(OemChecksumBlock {
            label: format!(
                "Multipoint #{} ({}, {}) @0x{:X}",
                idx + 1,
                algo.as_str(),
                if b.little_endian { "LE" } else { "BE" },
                b.record
            ),
            start: b.start,
            end: b.end,
            store_offset: Some(b.record + 8),
            stored: Some(b.stored),
            computed,
            width_bits: 32,
            correctable,
            ok,
            status: if ok {
                "ok"
            } else if *is_flanked_stale {
                "stale_flanked"
            } else {
                "stale"
            }
            .to_string(),
        });
    }
    let all_ok = blocks.iter().all(|b| b.ok);
    let dominant = counts
        .into_iter()
        .max_by_key(|kv| kv.1)
        .map(|(k, _)| k)
        .unwrap_or("multipoint");
    let mut notes = vec![format!(
        "{} verified/tracked Bosch multipoint records (dominant: {dominant}).",
        blocks.len()
    )];
    if unknown_count > 0 {
        notes.push(format!(
            "{unknown_count} unverified/RSA or cross-bank descriptors preserved untouched."
        ));
    }
    Some(OemChecksumReport {
        algorithm_id: "bosch_multipoint".to_string(),
        algorithm_name: "Bosch ME7/MED9 Self-Describing Multipoint Tables".to_string(),
        family: "Bosch ME7/MED9".to_string(),
        variant: dominant.to_string(),
        blocks,
        all_ok,
        notes,
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

pub fn verify_multipoint(rom: &[u8]) -> Option<OemChecksumReport> {
    let records = find_multipoint_records(rom);
    if records.is_empty() {
        return None;
    }
    let flanked_stale = detect_flanked_stale_algos(&records);
    let mut tracked = Vec::new();
    let mut unknown = 0usize;
    for (idx, r) in records.into_iter().enumerate() {
        if let Some(algo) = r.algorithm {
            tracked.push((idx, r, algo, false));
        } else if let Some(&algo) = flanked_stale.get(&idx) {
            tracked.push((idx, r, algo, true));
        } else {
            unknown += 1;
        }
    }
    build_report(rom, &tracked, unknown)
}

fn repair_records_multipass(
    rom: &[u8],
    targets: &[(&MultipointBlock, MpAlgo)],
) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let mut out = rom.to_vec();
    for _ in 0..MAX_PASSES {
        let mut changed = false;
        for &(b, algo) in targets {
            let val = algo
                .eval(&out[b.start..=b.end])
                .ok_or_else(|| format!("multipoint block @0x{:X} length misaligned", b.record))?;
            let stored_now = if b.little_endian {
                u32_le(&out, b.record + 8)
            } else {
                u32_be(&out, b.record + 8)
            };
            let compl_now = if b.little_endian {
                u32_le(&out, b.record + 12)
            } else {
                u32_be(&out, b.record + 12)
            };
            if stored_now != val || compl_now != !val {
                if b.self_covering() && !algo.is_sum() {
                    return Err(format!(
                        "multipoint block @0x{:X} covers its own non-additive CRC",
                        b.record
                    ));
                }
                if b.little_endian {
                    write_u32_le(&mut out, b.record + 8, val);
                    write_u32_le(&mut out, b.record + 12, !val);
                } else {
                    write_u32_be(&mut out, b.record + 8, val);
                    write_u32_be(&mut out, b.record + 12, !val);
                }
                changed = true;
            }
        }
        if !changed {
            let tracked: Vec<(usize, MultipointBlock, MpAlgo, bool)> = targets
                .iter()
                .enumerate()
                .map(|(i, &(b, alg))| (i, (*b).clone(), alg, false))
                .collect();
            let rep = if targets.len() >= 2 {
                verify_multipoint(&out)
            } else {
                build_report_min(&out, &tracked, 0, 1)
            }
            .ok_or_else(|| "multipoint post-repair verification returned empty report".to_string())?;
            if !rep.all_ok {
                return Err("multipoint post-repair verification reported unresolved stale block(s)".to_string());
            }
            return Ok((out, rep));
        }
    }
    Err("multipoint checksum tables did not converge within 6 passes".to_string())
}

pub fn repair_multipoint(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let records = find_multipoint_records(rom);
    let flanked = detect_flanked_stale_algos(&records);
    let targets: Vec<(&MultipointBlock, MpAlgo)> = records
        .iter()
        .enumerate()
        .filter_map(|(idx, r)| r.algorithm.or_else(|| flanked.get(&idx).copied()).map(|a| (r, a)))
        .collect();
    if targets.len() < 2 {
        return Err("ROM does not contain verified Bosch multipoint checksum tables".to_string());
    }
    repair_records_multipass(rom, &targets)
}

/// Uses an unmodified baseline binary to prove all multipoint descriptors and repair edited images.
pub fn repair_multipoint_with_baseline(
    modified: &[u8],
    original: &[u8],
) -> Result<(Vec<u8>, OemChecksumReport), String> {
    if modified.len() != original.len() {
        return Err("modified and original image sizes differ".to_string());
    }
    let orig_records = find_multipoint_records(original);
    let targets: Vec<(&MultipointBlock, MpAlgo)> = orig_records
        .iter()
        .filter_map(|r| r.algorithm.map(|a| (r, a)))
        .collect();
    if targets.is_empty() {
        return Err("original image contains no verified Bosch multipoint checksum tables".to_string());
    }
    repair_records_multipass(modified, &targets)
}
