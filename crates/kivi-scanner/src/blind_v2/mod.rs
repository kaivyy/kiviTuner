//! Blind V2 multi-width, bidirectional, multi-detector ROM discovery engine.
//!
//! Closes the quantified Wave 3.3 discovery gaps without mutating frozen Scanner C
//! (`crates/kivi-scanner/src/axis_anchored.rs`):
//! - **`B-AX`:** detects `8-bit` AND `16-bit` axes in BOTH increasing and decreasing
//!   directions, using `y_len * y.elem_bytes` for `y_end`.
//! - **`B-NA`:** integrates prefiltered 2-D `16-bit` and `8-bit` table scans so
//!   tables without separate ROM breakpoint runs (`S4.7`) are discovered.
//! - **`B-DT`:** adds 4-byte-aligned `u32` and finite physical-range `f32` 2-D scanning.
//! - **P2.3 descriptors:** attaches disambiguated finite-difference descriptors to
//!   every 2-D candidate without using `Δxy` as an accept/reject gate.

use serde::{Deserialize, Serialize};

use crate::axis_anchored::AxisKind;
use crate::blind_automap::default_shapes;
use crate::p23_descriptors::P23Descriptors;

mod axes;
pub mod gates;
mod prefix;
pub mod prefilter;
mod scan_32bit;
mod scan_anchored;
mod scan_curves_v2;
mod scan_oem_denso;
mod scan_oem_structs;
mod scan_pointer_stride;
mod scan_prefiltered;

pub use axes::build_axis_pool_v2;
pub use gates::{gearys_c_2d, passes_statistical_curve_gates};
use axes::build_axis_pool_v2_in_ranges;
use prefilter::calibration_ranges_v2;
pub use scan_32bit::scan_32bit_tables;
use scan_32bit::scan_32bit_tables_in_ranges;
pub use scan_anchored::scan_axis_anchored_v2;
use scan_anchored::scan_axis_anchored_v2_with_pool;
use scan_curves_v2::{attach_curves_v2_in_ranges, scan_xref_seeded_short_curves};
use scan_oem_structs::{
    scan_bosch_siemens_structs, scan_denso_rh850_le_descriptors_v2, scan_denso_sh_descriptors_v2,
};
use scan_pointer_stride::{
    scan_pointer_stride_tables_with_virtual, snap_candidates_to_code_xrefs,
    snap_candidates_to_strong_anchors, strong_pointer_anchors_v2,
};
use scan_prefiltered::scan_prefiltered_8_and_16_v2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiscoveryStatus {
    StructurallySupported,
    Discovered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisDirection {
    Increasing,
    Decreasing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindV2Axis {
    pub offset: usize,
    pub length: usize,
    pub elem_bytes: usize,
    pub little_endian: bool,
    pub direction: AxisDirection,
    pub kind: AxisKind,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindV2Candidate {
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub elem_bytes: usize,
    pub little_endian: bool,
    pub dtype_label: String,
    pub is_curve: bool,
    #[serde(default)]
    pub is_flat: bool,
    pub x_axis: Option<BlindV2Axis>,
    pub y_axis: Option<BlindV2Axis>,
    pub smoothness: f64,
    pub p23: Option<P23Descriptors>,
    pub quality_score: f64,
    pub status: DiscoveryStatus,
    pub detection_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlindV2Options {
    pub include_8bit: bool,
    pub include_32bit: bool,
    pub include_curves: bool,
    pub include_prefiltered_2d: bool,
    pub scan_both_16bit_endians: bool,
    pub max_gap: usize,
    pub padding_offsets: Vec<usize>,
    pub extra_shapes: Vec<(usize, usize)>,
}

impl Default for BlindV2Options {
    fn default() -> Self {
        Self {
            include_8bit: true,
            include_32bit: true,
            include_curves: false,
            include_prefiltered_2d: true,
            scan_both_16bit_endians: true,
            max_gap: 64,
            padding_offsets: vec![0, 2, 4],
            extra_shapes: Vec::new(),
        }
    }
}


fn non_blank_ranges(rom: &[u8]) -> Vec<(usize, usize)> {
    const BLK: usize = 4096;
    if rom.len() < BLK {
        return vec![(0, rom.len())];
    }
    let mut out = Vec::new();
    let mut in_run = false;
    let mut run_start = 0usize;
    let blocks = rom.len().div_ceil(BLK);
    for b in 0..blocks {
        let s = b * BLK;
        let e = (s + BLK).min(rom.len());
        let chunk = &rom[s..e];
        let mut counts = [0u16; 256];
        let mut max_c = 0u16;
        for &byte in chunk {
            counts[byte as usize] += 1;
            if counts[byte as usize] > max_c {
                max_c = counts[byte as usize];
            }
        }
        let is_blank = (max_c as usize) * 100 >= chunk.len() * 98;
        if is_blank {
            if in_run {
                in_run = false;
                out.push((run_start, s));
            }
        } else if !in_run {
            in_run = true;
            run_start = s;
        }
    }
    if in_run {
        out.push((run_start, rom.len()));
    }
    out
}

#[inline]
fn detector_tier(src: &str) -> u8 {
    if src.starts_with("denso_sh_descriptor")
        || src.starts_with("denso_rh850_descriptor")
        || src.starts_with("bosch_siemens_struct")
        || src.starts_with("bosch_gruppenkennfeld")
        || src.starts_with("motronic_8bit_struct")
        || src.starts_with("pointer_stride_2d")
    {
        3
    } else if src.starts_with("axis_anchored_v2") {
        2
    } else {
        1
    }
}

pub fn attach_curves_v2(
    rom: &[u8],
    accepted_2d: &[BlindV2Candidate],
    include_8bit: bool,
) -> Vec<BlindV2Candidate> {
    let kept_ranges = calibration_ranges_v2(rom);
    let axis_pool = build_axis_pool_v2_in_ranges(rom, &kept_ranges, include_8bit, false);
    attach_curves_v2_in_ranges(rom, &kept_ranges, accepted_2d, &axis_pool, include_8bit, false)
}

/// Populates P2.3 descriptors for surviving non-flat 2-D tables reusing flat per-thread scratch buffers.
fn populate_p23_descriptors(rom: &[u8], kept: &mut [BlindV2Candidate]) {
    use rayon::prelude::*;
    kept.par_iter_mut().for_each_init(
        || (Vec::<f64>::with_capacity(1024), Vec::<f64>::with_capacity(1024)),
        |(flat, grads), cand| {
            if cand.is_curve || cand.is_flat || cand.p23.is_some() || cand.rows < 2 || cand.cols < 2 {
                return;
            }
            let cells = cand.rows.saturating_mul(cand.cols);
            let span = cells.saturating_mul(cand.elem_bytes);
            if span == 0 || cand.address.saturating_add(span) > rom.len() {
                return;
            }
            let is_float = cand.dtype_label.starts_with("f32");
            let is_signed = cand.dtype_label.starts_with("i16") || cand.dtype_label == "i8";
            flat.clear();
            flat.reserve(cells.saturating_sub(flat.len()));
            for idx in 0..cells {
                let off = cand.address + idx * cand.elem_bytes;
                let v = match cand.elem_bytes {
                    1 if is_signed => (rom[off] as i8) as f64,
                    1 => rom[off] as f64,
                    2 if is_signed => {
                        let b = [rom[off], rom[off + 1]];
                        (if cand.little_endian { i16::from_le_bytes(b) } else { i16::from_be_bytes(b) }) as f64
                    }
                    2 => axes::read_u16(rom, off, cand.little_endian).unwrap_or(0) as f64,
                    4 if is_float => axes::read_f32(rom, off, cand.little_endian).unwrap_or(0.0) as f64,
                    4 => axes::read_u32(rom, off, cand.little_endian).unwrap_or(0) as f64,
                    _ => 0.0,
                };
                flat.push(v);
            }
            cand.p23 = crate::p23_descriptors::compute_p23_descriptors_flat(
                flat,
                cand.rows,
                cand.cols,
                grads,
            );
        },
    );
}

fn nms_2d_candidates(mut all_2d: Vec<BlindV2Candidate>, rom_len: usize) -> (Vec<BlindV2Candidate>, Vec<bool>) {
    all_2d.sort_by(|a, b| {
        detector_tier(&b.detection_source)
            .cmp(&detector_tier(&a.detection_source))
            .then_with(|| (!a.is_flat).cmp(&(!b.is_flat)))
            .then_with(|| b.quality_score.total_cmp(&a.quality_score))
            .then_with(|| a.address.cmp(&b.address))
            .then_with(|| b.rows.cmp(&a.rows))
            .then_with(|| b.cols.cmp(&a.cols))
            .then_with(|| a.elem_bytes.cmp(&b.elem_bytes))
            .then_with(|| a.dtype_label.cmp(&b.dtype_label))
    });

    let mut occupied_2d = vec![false; rom_len];
    let mut kept = Vec::new();
    for cand in all_2d {
        let c_start = cand.address;
        let c_end = c_start.saturating_add(cand.rows * cand.cols * cand.elem_bytes);
        if c_start >= c_end || c_end > occupied_2d.len() {
            continue;
        }
        if occupied_2d[c_start..c_end].iter().any(|&b| b) {
            continue;
        }
        occupied_2d[c_start..c_end].fill(true);
        kept.push(cand);
    }
    (kept, occupied_2d)
}

/// Runs the complete Blind V2 multi-detector discovery pipeline on a raw ROM buffer.
pub fn blind_discover_v2(rom: &[u8], opts: &BlindV2Options) -> Vec<BlindV2Candidate> {
    if rom.len() < 32 {
        return Vec::new();
    }

    // Fast-path: Denso RH850/V850E3 descriptor firmware (e.g. Suzuki 32990-48Lxx) declares exact
    // 2D and 1D descriptors with both axes. Skipping Tier-1/2 heuristic floods eliminates noise and
    // preserves 100% of Tier-3 1D curves in ~10x less time.
    let rh850_2d = scan_denso_rh850_le_descriptors_v2(rom, opts);
    if rh850_2d.len() >= 24 {
        let (mut kept_rh, mut occ_rh) = nms_2d_candidates(rh850_2d, rom.len());
        let rh850_1d = scan_oem_structs::scan_denso_rh850_le_curves_v2(
            rom,
            opts.include_8bit,
            &mut occ_rh,
        );
        if rh850_1d.len() >= 16 {
            populate_p23_descriptors(rom, &mut kept_rh);
            if opts.include_curves {
                kept_rh.extend(rh850_1d);
            }
            kept_rh.sort_by_key(|t| t.address);
            return kept_rh;
        }
    }

    let kept_ranges = calibration_ranges_v2(rom);
    let nb_ranges;
    let anchored_ranges: &[(usize, usize)] = if rom.len() < 524_288 {
        nb_ranges = non_blank_ranges(rom);
        &nb_ranges
    } else {
        &kept_ranges
    };
    let axis_pool =
        build_axis_pool_v2_in_ranges(rom, anchored_ranges, opts.include_8bit, opts.include_32bit);
    let strong_anchors = strong_pointer_anchors_v2(rom);
    let code_xrefs = crate::code_xref::analyze_code_xrefs(rom, &kept_ranges);

    let mut all_2d: Vec<BlindV2Candidate> = Vec::new();
    let denso_sh_2d = scan_denso_sh_descriptors_v2(rom, opts);
    let is_denso_sh_oem = denso_sh_2d.len() >= 16;
    all_2d.extend(denso_sh_2d);
    all_2d.extend(scan_denso_rh850_le_descriptors_v2(rom, opts));
    all_2d.extend(scan_bosch_siemens_structs(rom, &kept_ranges, opts));
    all_2d.extend(scan_pointer_stride_tables_with_virtual(
        rom,
        &strong_anchors,
        &code_xrefs.virtual_pointer_arrays,
        opts,
    ));

    // Reserve Tier-3 Denso SH 1D curves before admitting Tier-1/2 heuristic 2D windows.
    let (tier3_occ, mut reserved_sh_curves) = if is_denso_sh_oem
        && opts.include_curves
        && opts.include_32bit
        && (65_536..=8_500_000).contains(&rom.len())
    {
        let (tier3_kept, mut tier3_occ) = nms_2d_candidates(all_2d, rom.len());
        let sh_curves = scan_oem_structs::scan_denso_sh_curves_v2(rom, opts.include_8bit, &mut tier3_occ);
        all_2d = tier3_kept;
        (tier3_occ, sh_curves)
    } else {
        (Vec::new(), Vec::new())
    };

    let mut anchored_2d = scan_axis_anchored_v2_with_pool(rom, &axis_pool, opts);
    if !reserved_sh_curves.is_empty() {
        anchored_2d.retain(|c| {
            let s = c.address;
            let e = s.saturating_add(c.rows * c.cols * c.elem_bytes);
            e <= tier3_occ.len() && !tier3_occ[s..e].iter().any(|&b| b)
        });
    }
    all_2d.extend(anchored_2d);

    let mut shapes = default_shapes();
    for &(r, c) in &[
        (8, 12),
        (12, 8),
        (8, 16),
        (16, 8),
        (12, 16),
        (16, 12),
        (12, 20),
        (20, 12),
        (16, 15),
        (15, 16),
        (7, 12),
        (12, 7),
        (9, 16),
        (16, 9),
        (4, 16),
        (16, 4),
        (6, 8),
        (8, 6),
        (10, 12),
        (12, 10),
        (20, 16),
        (16, 20),
        (20, 18),
        (18, 20),
    ] {
        if !shapes.contains(&(r, c)) {
            shapes.push((r, c));
        }
    }
    for &(r, c) in &opts.extra_shapes {
        if r >= 2 && c >= 2 && !shapes.contains(&(r, c)) {
            shapes.push((r, c));
        }
    }

    if opts.include_prefiltered_2d {
        let mut pre_2d = scan_prefiltered_8_and_16_v2(rom, &kept_ranges, &shapes, opts);
        snap_candidates_to_strong_anchors(rom, &mut pre_2d, &strong_anchors);
        snap_candidates_to_code_xrefs(rom, &mut pre_2d, &code_xrefs);
        if !reserved_sh_curves.is_empty() {
            pre_2d.retain(|c| {
                let s = c.address;
                let e = s.saturating_add(c.rows * c.cols * c.elem_bytes);
                e <= tier3_occ.len() && !tier3_occ[s..e].iter().any(|&b| b)
            });
        }
        all_2d.extend(pre_2d);
    }

    if opts.include_32bit {
        let mut shapes32 = vec![
            (4, 4),
            (6, 6),
            (8, 8),
            (10, 10),
            (12, 12),
            (16, 16),
            (4, 8),
            (8, 4),
            (6, 8),
            (8, 6),
            (8, 12),
            (12, 8),
            (8, 16),
            (16, 8),
            (12, 16),
            (16, 12),
        ];
        for &s in &opts.extra_shapes {
            if !shapes32.contains(&s) {
                shapes32.push(s);
            }
        }
        let mut t32 = scan_32bit_tables_in_ranges(rom, &kept_ranges, &shapes32);
        if !reserved_sh_curves.is_empty() {
            t32.retain(|c| {
                let s = c.address;
                let e = s.saturating_add(c.rows * c.cols * c.elem_bytes);
                e <= tier3_occ.len() && !tier3_occ[s..e].iter().any(|&b| b)
            });
        }
        all_2d.extend(t32);
    }

    let (mut kept_2d, mut occupied_2d) = nms_2d_candidates(all_2d, rom.len());
    populate_p23_descriptors(rom, &mut kept_2d);

    if !reserved_sh_curves.is_empty() {
        for c in &reserved_sh_curves {
            let s = c.address;
            let e = s.saturating_add(c.cols * c.elem_bytes).min(occupied_2d.len());
            if s < e {
                occupied_2d[s..e].fill(true);
            }
        }
        kept_2d.append(&mut reserved_sh_curves);
    }

    if opts.include_curves {
        let curves = attach_curves_v2_in_ranges(
            rom,
            &kept_ranges,
            &kept_2d,
            &axis_pool,
            opts.include_8bit,
            opts.include_32bit,
        );
        for c in &curves {
            let s = c.address;
            let e = s.saturating_add(c.cols * c.elem_bytes).min(occupied_2d.len());
            if s < e {
                occupied_2d[s..e].fill(true);
            }
        }
        kept_2d.extend(curves);
        let xref_curves =
            scan_xref_seeded_short_curves(rom, &code_xrefs, opts.include_8bit, &mut occupied_2d);
        kept_2d.extend(xref_curves);
    }

    kept_2d.sort_by_key(|t| t.address);
    kept_2d
}

#[inline]
fn is_acceptable_uncapped_candidate(c: &BlindV2Candidate, structured_count: usize) -> bool {
    if detector_tier(&c.detection_source) >= 2 || c.x_axis.is_some() || c.y_axis.is_some() {
        return true;
    }
    if c.is_curve || c.rows <= 1 {
        let min_q = if structured_count >= 160 { 2.4 } else if structured_count >= 40 { 1.8 } else { 0.8 };
        return c.cols >= 8 && c.quality_score >= min_q;
    }
    let cells = c.rows.saturating_mul(c.cols);
    if cells < 16 {
        let micro_floor = if structured_count < 24 { 0.50 } else { 0.62 };
        return c.quality_score >= micro_floor;
    }
    let q_floor = if structured_count >= 160 {
        0.42
    } else if structured_count >= 40 {
        0.28
    } else {
        0.15
    };
    c.quality_score >= q_floor
}

/// Deterministic stratified ranker & filter that keeps high-value varying 2D maps and 1D curves
/// separated from flat/unused tables and avoids tiny micro-tables saturating `max_tables`.
pub fn select_top_blind_v2_candidates(
    candidates: Vec<BlindV2Candidate>,
    max_tables: Option<usize>,
    include_flat: bool,
) -> Vec<BlindV2Candidate> {
    let mut var_2d = Vec::new();
    let mut var_1d = Vec::new();
    let mut flat_all = Vec::new();

    for c in candidates {
        if c.is_flat {
            flat_all.push(c);
        } else if c.is_curve || c.rows <= 1 {
            var_1d.push(c);
        } else {
            var_2d.push(c);
        }
    }

    var_2d.sort_by(|a, b| {
        let b_main = b.rows >= 4 && b.cols >= 4 && b.rows * b.cols >= 24;
        let a_main = a.rows >= 4 && a.cols >= 4 && a.rows * a.cols >= 24;
        detector_tier(&b.detection_source)
            .cmp(&detector_tier(&a.detection_source))
            .then_with(|| (b.x_axis.is_some() && b.y_axis.is_some()).cmp(&(a.x_axis.is_some() && a.y_axis.is_some())))
            .then_with(|| b_main.cmp(&a_main))
            .then_with(|| b.quality_score.total_cmp(&a.quality_score))
            .then_with(|| a.address.cmp(&b.address))
    });

    var_1d.sort_by(|a, b| {
        detector_tier(&b.detection_source)
            .cmp(&detector_tier(&a.detection_source))
            .then_with(|| b.x_axis.is_some().cmp(&a.x_axis.is_some()))
            .then_with(|| b.quality_score.total_cmp(&a.quality_score))
            .then_with(|| a.address.cmp(&b.address))
    });

    flat_all.sort_by(|a, b| {
        a.is_curve
            .cmp(&b.is_curve)
            .then_with(|| detector_tier(&b.detection_source).cmp(&detector_tier(&a.detection_source)))
            .then_with(|| (b.rows * b.cols).cmp(&(a.rows * a.cols)))
            .then_with(|| a.address.cmp(&b.address))
    });

    let allow_flat_backfill = include_flat || (var_2d.is_empty() && var_1d.is_empty());
    let mut out = Vec::new();

    if let Some(limit) = max_tables {
        if limit == 0 {
            return out;
        }
        if !var_2d.is_empty() && !var_1d.is_empty() {
            let cap_2d = ((limit * 7) / 10).max(1).min(limit);
            let take_2d_init = var_2d.len().min(cap_2d);
            let take_1d_init = var_1d.len().min(limit.saturating_sub(take_2d_init));
            let rem = limit.saturating_sub(take_2d_init + take_1d_init);
            let take_2d = var_2d.len().min(take_2d_init + rem);
            let rem2 = limit.saturating_sub(take_2d + take_1d_init);
            let take_1d = var_1d.len().min(take_1d_init + rem2);
            out.extend(var_2d.into_iter().take(take_2d));
            out.extend(var_1d.into_iter().take(take_1d));
        } else {
            out.extend(var_2d.into_iter().take(limit));
            let rem = limit.saturating_sub(out.len());
            out.extend(var_1d.into_iter().take(rem));
        }
        if allow_flat_backfill && out.len() < limit {
            let rem = limit.saturating_sub(out.len());
            out.extend(flat_all.into_iter().take(rem));
        }
    } else {
        let structured_count = var_2d
            .iter()
            .chain(var_1d.iter())
            .filter(|c| detector_tier(&c.detection_source) >= 2 || c.x_axis.is_some() || c.y_axis.is_some())
            .count();
        out.extend(
            var_2d
                .into_iter()
                .filter(|c| is_acceptable_uncapped_candidate(c, structured_count)),
        );
        out.extend(
            var_1d
                .into_iter()
                .filter(|c| is_acceptable_uncapped_candidate(c, structured_count)),
        );
        if allow_flat_backfill {
            out.extend(flat_all);
        }
    }

    out.sort_by_key(|c| c.address);
    out
}


#[cfg(test)]
mod tests;
