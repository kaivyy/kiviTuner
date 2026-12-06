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
    #[serde(default)]
    pub diagnostics: crate::structural_diagnostics::BlindStructureDiagnostics,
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
pub(super) fn is_narrow_unanchored_tier1(c: &BlindV2Candidate) -> bool {
    !c.is_curve
        && detector_tier(&c.detection_source) == 1
        && c.x_axis.is_none()
        && c.y_axis.is_none()
        && (c.rows > c.cols.saturating_mul(3)
            || (c.cols <= 3 && c.rows >= 8)
            || (c.cols == 4 && c.rows >= 10))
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
    use crate::structural_diagnostics::cell_byte_offset;
    use rayon::prelude::*;
    kept.par_iter_mut().for_each_init(
        || (Vec::<f64>::with_capacity(1024), Vec::<f64>::with_capacity(1024)),
        |(flat, grads), cand| {
            if cand.is_curve || cand.is_flat || cand.p23.is_some() || cand.rows < 2 || cand.cols < 2 {
                return;
            }
            let cells = cand.rows.saturating_mul(cand.cols);
            if cells == 0 || cand.elem_bytes == 0 {
                return;
            }
            let is_float = cand.dtype_label.starts_with("f32");
            let is_signed = cand.dtype_label.starts_with("i16")
                || cand.dtype_label == "i8"
                || cand.dtype_label.starts_with("i32");
            flat.clear();
            flat.reserve(cells.saturating_sub(flat.len()));
            for r in 0..cand.rows {
                for c in 0..cand.cols {
                    let Some(off) = cell_byte_offset(
                        cand.address,
                        cand.rows,
                        cand.cols,
                        r,
                        c,
                        cand.elem_bytes,
                        cand.diagnostics.is_column_major,
                        cand.diagnostics.major_stride_bits,
                        cand.diagnostics.minor_stride_bits,
                    ) else {
                        return;
                    };
                    if off.saturating_add(cand.elem_bytes) > rom.len() {
                        return;
                    }
                    let v = match cand.elem_bytes {
                        1 if is_signed => (rom[off] as i8) as f64,
                        1 => rom[off] as f64,
                        2 if is_signed => {
                            let b = [rom[off], rom[off + 1]];
                            (if cand.little_endian { i16::from_le_bytes(b) } else { i16::from_be_bytes(b) }) as f64
                        }
                        2 => axes::read_u16(rom, off, cand.little_endian).unwrap_or(0) as f64,
                        4 if is_float => axes::read_f32(rom, off, cand.little_endian).unwrap_or(0.0) as f64,
                        4 if is_signed => {
                            let b = [rom[off], rom[off + 1], rom[off + 2], rom[off + 3]];
                            (if cand.little_endian { i32::from_le_bytes(b) } else { i32::from_be_bytes(b) }) as f64
                        }
                        4 => axes::read_u32(rom, off, cand.little_endian).unwrap_or(0) as f64,
                        _ => 0.0,
                    };
                    flat.push(v);
                }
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

#[allow(clippy::too_many_arguments)]
fn eval_strided_u16_or_u8(
    rom: &[u8],
    addr: usize,
    rows: usize,
    cols: usize,
    eb: usize,
    le: bool,
    is_signed: bool,
    is_float: bool,
    is_col_major: bool,
    maj_bits: i32,
    min_bits: i32,
) -> Option<(f64, f64)> {
    use crate::structural_diagnostics::cell_byte_offset;
    let n = rows.checked_mul(cols)?;
    if n < 4 {
        return None;
    }
    let mut vals = Vec::with_capacity(n);
    for r in 0..rows {
        for c in 0..cols {
            let off = cell_byte_offset(addr, rows, cols, r, c, eb, is_col_major, maj_bits, min_bits)?;
            if off.saturating_add(eb) > rom.len() {
                return None;
            }
            let v = match eb {
                1 if is_signed => (rom[off] as i8) as f64,
                1 => rom[off] as f64,
                2 if is_signed => {
                    let b = [rom[off], rom[off + 1]];
                    (if le { i16::from_le_bytes(b) } else { i16::from_be_bytes(b) }) as f64
                }
                2 => axes::read_u16(rom, off, le)? as f64,
                4 if is_float => {
                    let f = axes::read_f32(rom, off, le)? as f64;
                    if !f.is_finite() {
                        return None;
                    }
                    f
                }
                4 if is_signed => {
                    let b = [rom[off], rom[off + 1], rom[off + 2], rom[off + 3]];
                    (if le { i32::from_le_bytes(b) } else { i32::from_be_bytes(b) }) as f64
                }
                4 => axes::read_u32(rom, off, le)? as f64,
                _ => return None,
            };
            vals.push(v);
        }
    }
    let nf = vals.len() as f64;
    let mean = vals.iter().sum::<f64>() / nf;
    let var = vals.iter().map(|&v| (v - mean) * (v - mean)).sum::<f64>() / nf;
    if !var.is_finite() || var < 1e-6 {
        return None;
    }
    let sd = var.sqrt();
    let mut diff_sum = 0.0f64;
    let mut cov_sum = 0.0f64;
    let mut edges = 0usize;
    for r in 0..rows {
        for c in 0..cols {
            let v = vals[r * cols + c];
            if c + 1 < cols {
                let vn = vals[r * cols + c + 1];
                diff_sum += (vn - v).abs();
                cov_sum += (v - mean) * (vn - mean);
                edges += 1;
            }
            if r + 1 < rows {
                let vn = vals[(r + 1) * cols + c];
                diff_sum += (vn - v).abs();
                cov_sum += (v - mean) * (vn - mean);
                edges += 1;
            }
        }
    }
    if edges == 0 {
        return None;
    }
    let mdsd = ((diff_sum / edges as f64) / sd).min(2.0);
    let ac = (cov_sum / (edges as f64 * var)).clamp(-1.0, 1.0);
    Some((mdsd, ac))
}

fn apply_col_major_and_compound_splits(rom: &[u8], kept: Vec<BlindV2Candidate>) -> Vec<BlindV2Candidate> {
    let mut out = Vec::with_capacity(kept.len());
    for mut cand in kept {
        if cand.is_curve || cand.is_flat || cand.rows < 3 || cand.cols < 3 {
            out.push(cand);
            continue;
        }
        let is_float = cand.dtype_label.starts_with("f32");
        let is_signed = cand.dtype_label.starts_with("i16")
            || cand.dtype_label == "i8"
            || cand.dtype_label.starts_with("i32");

        // Column-major repair when unanchored 2-D surface fits column-major strictly better.
        if cand.diagnostics.major_stride_bits == 0
            && !cand.diagnostics.is_column_major
            && cand.x_axis.is_none()
            && cand.y_axis.is_none()
            && cand.smoothness >= 0.22
        {
            let maj = (cand.rows * cand.elem_bytes * 8) as i32;
            let min = (cand.elem_bytes * 8) as i32;
            if let Some((col_mdsd, col_ac)) = eval_strided_u16_or_u8(
                rom,
                cand.address,
                cand.rows,
                cand.cols,
                cand.elem_bytes,
                cand.little_endian,
                is_signed,
                is_float,
                true,
                maj,
                min,
            ) {
                if col_mdsd + 0.10 <= cand.smoothness && col_ac >= 0.45 && col_mdsd < 0.28 {
                    cand.diagnostics.is_column_major = true;
                    cand.diagnostics.major_stride_bits = maj;
                    cand.diagnostics.minor_stride_bits = min;
                    cand.smoothness = col_mdsd;
                    cand.diagnostics
                        .structural_warnings
                        .push("column_major_layout_detected".to_string());
                }
            }
        }

        // Side-by-side compound table split integration (`table_split::find_split`).
        if cand.cols >= 12
            && !cand.diagnostics.is_column_major
            && cand.diagnostics.major_stride_bits == 0
            && cand.elem_bytes <= 2
            && cand.address.saturating_add(cand.rows * cand.cols * cand.elem_bytes) <= rom.len()
        {
            let shift: i64 = match (cand.elem_bytes, is_signed) {
                (1, true) => 128,
                (2, true) => 32_768,
                _ => 0,
            };
            let mut u32_grid = Vec::with_capacity(cand.rows);
            let mut grid_ok = true;
            for r in 0..cand.rows {
                let mut row_v = Vec::with_capacity(cand.cols);
                for c in 0..cand.cols {
                    let off = cand.address + (r * cand.cols + c) * cand.elem_bytes;
                    let val: i64 = match cand.elem_bytes {
                        1 if is_signed => (rom[off] as i8) as i64 + shift,
                        1 => rom[off] as i64,
                        2 if is_signed => {
                            let b = [rom[off], rom[off + 1]];
                            (if cand.little_endian { i16::from_le_bytes(b) } else { i16::from_be_bytes(b) })
                                as i64
                                + shift
                        }
                        2 => axes::read_u16(rom, off, cand.little_endian).unwrap_or(0) as i64,
                        _ => {
                            grid_ok = false;
                            break;
                        }
                    };
                    row_v.push(val.max(0) as u32);
                }
                if !grid_ok {
                    break;
                }
                u32_grid.push(row_v);
            }
            if grid_ok {
                if let Some(split_k) = crate::table_split::find_split(&u32_grid) {
                    if split_k >= 4 && cand.cols.saturating_sub(split_k) >= 4 {
                        let right_cols = cand.cols - split_k;
                        let stride_bits = (cand.cols * cand.elem_bytes * 8) as i32;
                        let minor_bits = (cand.elem_bytes * 8) as i32;
                        let right_addr = cand.address + split_k * cand.elem_bytes;
                        let left_eval = eval_strided_u16_or_u8(
                            rom,
                            cand.address,
                            cand.rows,
                            split_k,
                            cand.elem_bytes,
                            cand.little_endian,
                            is_signed,
                            is_float,
                            false,
                            stride_bits,
                            minor_bits,
                        );
                        let right_eval = eval_strided_u16_or_u8(
                            rom,
                            right_addr,
                            cand.rows,
                            right_cols,
                            cand.elem_bytes,
                            cand.little_endian,
                            is_signed,
                            is_float,
                            false,
                            stride_bits,
                            minor_bits,
                        );
                        if cand.x_axis.is_none() {
                            if let (Some((l_mdsd, l_ac)), Some((r_mdsd, r_ac))) =
                                (left_eval, right_eval)
                            {
                                // Combined table sd is artificially inflated across two separated regimes,
                                // so check independent half smoothness rather than `l_mdsd < cand.smoothness`.
                                if l_mdsd < 0.36
                                    && r_mdsd < 0.36
                                    && l_ac >= 0.45
                                    && r_ac >= 0.45
                                {
                                    let mut left_c = cand.clone();
                                    left_c.cols = split_k;
                                    left_c.smoothness = l_mdsd;
                                    left_c.p23 = None;
                                    left_c.diagnostics.major_stride_bits = stride_bits;
                                    left_c.diagnostics.minor_stride_bits = minor_bits;
                                    left_c.diagnostics.compound_split_col = Some(split_k);
                                    left_c.diagnostics.structural_warnings.push(format!(
                                        "compound_table_split_left@{split_k}"
                                    ));

                                    let mut right_c = cand;
                                    right_c.address = right_addr;
                                    right_c.cols = right_cols;
                                    right_c.y_axis = None;
                                    right_c.smoothness = r_mdsd;
                                    right_c.p23 = None;
                                    right_c.diagnostics.major_stride_bits = stride_bits;
                                    right_c.diagnostics.minor_stride_bits = minor_bits;
                                    right_c.diagnostics.compound_split_col = Some(split_k);
                                    right_c.diagnostics.structural_warnings.push(format!(
                                        "compound_table_split_right@{split_k}"
                                    ));

                                    out.push(left_c);
                                    out.push(right_c);
                                    continue;
                                }
                            }
                        }
                        cand.diagnostics.compound_split_col = Some(split_k);
                        cand.diagnostics
                            .structural_warnings
                            .push(format!("compound_regime_cliff_at_col_{split_k}"));
                    }
                }
            }
        }
        out.push(cand);
    }
    out
}

fn axis_diag_from_v2(
    ax: &BlindV2Axis,
    source_is_descriptor: bool,
    shared_count: usize,
) -> crate::structural_diagnostics::AxisDiagnostics {
    use crate::structural_diagnostics::{analyze_axis_spacing, AxisDiagnostics, AxisUnitProvenance};
    let sp = analyze_axis_spacing(&ax.values, ax.elem_bytes, false);
    let mut notes = Vec::new();
    if shared_count > 1 {
        notes.push(format!("shared_across_{shared_count}_tables"));
    }
    if source_is_descriptor {
        notes.push("oem_descriptor_geometry".to_string());
    }
    if ax.values.len() > 48 {
        notes.push(format!("extended_axis_len_{}", ax.values.len()));
    }
    AxisDiagnostics {
        address: ax.offset,
        points: ax.length,
        spacing_kind: sp.spacing_kind,
        linearity: sp.linearity,
        // Never assert semantic units from bare binary descriptors alone.
        unit_provenance: AxisUnitProvenance::None,
        shared_ref_count: shared_count,
        notes,
    }
}

/// Attaches immediately adjacent unoccupied pool axes (gap <= 16 B) onto 2-D tables
/// that lacked explicit structural axis pairing, allowing shared flanking axes to be tracked.
fn attach_adjacent_pool_axes_to_2d(
    kept_2d: &mut [BlindV2Candidate],
    axis_pool: &[BlindV2Axis],
    occupied_2d: &[bool],
) {
    const MAX_ADJ_GAP: usize = 16;
    if axis_pool.is_empty() || occupied_2d.is_empty() {
        return;
    }
    let max_span_before = axis_pool
        .iter()
        .filter(|a| a.elem_bytes <= 2)
        .map(|a| a.length * a.elem_bytes)
        .max()
        .unwrap_or(0);
    let mut pool_by_off: Vec<(usize, usize)> = axis_pool
        .iter()
        .enumerate()
        .filter(|(_, a)| a.elem_bytes <= 2)
        .map(|(i, a)| (a.offset, i))
        .collect();
    pool_by_off.sort_unstable();

    for cand in kept_2d.iter_mut() {
        if cand.is_curve
            || cand.is_flat
            || cand.diagnostics.is_column_major
            || cand.diagnostics.major_stride_bits != 0
            || (cand.x_axis.is_some() && cand.y_axis.is_some())
        {
            continue;
        }
        let table_end = cand
            .address
            .saturating_add(cand.rows * cand.cols * cand.elem_bytes);
        let lo_off = cand
            .address
            .saturating_sub(max_span_before.saturating_add(MAX_ADJ_GAP));
        let hi_off = table_end.saturating_add(MAX_ADJ_GAP);
        let win_start = pool_by_off.partition_point(|&(off, _)| off < lo_off);
        let win_end = pool_by_off.partition_point(|&(off, _)| off <= hi_off);
        let window = &pool_by_off[win_start..win_end];

        let find_adj = |needed_pts: usize, avoid_off: Option<usize>| -> Option<BlindV2Axis> {
            window
                .iter()
                .map(|&(_, orig_idx)| (orig_idx, &axis_pool[orig_idx]))
                .filter(|(_, a)| a.length == needed_pts)
                .filter(|(_, a)| avoid_off.is_none_or(|prev| prev != a.offset))
                .filter(|(_, a)| {
                    let a_end = a.offset + a.length * a.elem_bytes;
                    a_end <= occupied_2d.len() && !occupied_2d[a.offset..a_end].iter().any(|&b| b)
                })
                .filter(|(_, a)| {
                    let a_end = a.offset + a.length * a.elem_bytes;
                    let before = a_end <= cand.address && cand.address - a_end <= MAX_ADJ_GAP;
                    let after = a.offset >= table_end && a.offset - table_end <= MAX_ADJ_GAP;
                    before || after
                })
                .min_by_key(|&(orig_idx, a)| {
                    let a_end = a.offset + a.length * a.elem_bytes;
                    let dist = cand
                        .address
                        .saturating_sub(a_end)
                        .min(a.offset.saturating_sub(table_end));
                    (dist, orig_idx)
                })
                .map(|(_, a)| a.clone())
        };
        if cand.x_axis.is_none() {
            cand.x_axis = find_adj(cand.cols, cand.y_axis.as_ref().map(|y| y.offset));
        }
        if cand.y_axis.is_none() {
            cand.y_axis = find_adj(cand.rows, cand.x_axis.as_ref().map(|x| x.offset));
        }
    }
}

fn populate_structural_diagnostics(rom: &[u8], cands: &mut [BlindV2Candidate]) {
    use rayon::prelude::*;
    use std::collections::BTreeMap;

    let mut axis_refs: BTreeMap<(usize, usize, usize), usize> = BTreeMap::new();
    for c in cands.iter() {
        if let Some(ref ax) = c.x_axis {
            *axis_refs
                .entry((ax.offset, ax.length, ax.elem_bytes))
                .or_insert(0) += 1;
        }
        if let Some(ref ay) = c.y_axis {
            *axis_refs
                .entry((ay.offset, ay.length, ay.elem_bytes))
                .or_insert(0) += 1;
        }
    }

    cands.par_iter_mut().for_each(|cand| {
        let is_float = cand.dtype_label.starts_with("f32");
        let is_signed = cand.dtype_label.starts_with("i16")
            || cand.dtype_label == "i8"
            || cand.dtype_label.starts_with("i32");
        let mut fresh = crate::structural_diagnostics::evaluate_surface_diagnostics(
            rom,
            cand.address,
            cand.rows,
            cand.cols,
            cand.elem_bytes,
            cand.little_endian,
            is_signed,
            is_float,
            cand.is_curve || cand.rows <= 1,
            cand.is_flat,
            cand.diagnostics.is_column_major,
            cand.diagnostics.major_stride_bits,
            cand.diagnostics.minor_stride_bits,
        );

        // Preserve cross-detector NMS hypotheses and earlier split/OEM-struct flags.
        for h in &cand.diagnostics.dtype_hypotheses {
            if !fresh
                .dtype_hypotheses
                .iter()
                .any(|f| f.dtype_label == h.dtype_label)
            {
                fresh.dtype_hypotheses.push(h.clone());
                if h.smoothness_mdsd < 0.42 && h.autocorrelation >= 0.30 {
                    fresh.dtype_ambiguous = true;
                    if h.little_endian != cand.little_endian && cand.elem_bytes >= 2 {
                        fresh.endianness_ambiguous = true;
                    }
                    if h.is_signed != is_signed && h.little_endian == cand.little_endian {
                        fresh.signedness_ambiguous = true;
                    }
                }
            }
        }
        fresh.dtype_hypotheses.sort_by(|a, b| b.score.total_cmp(&a.score));

        for lh in &cand.diagnostics.layout_hypotheses {
            if !fresh.layout_hypotheses.iter().any(|f| {
                f.rows == lh.rows
                    && f.cols == lh.cols
                    && f.is_column_major == lh.is_column_major
                    && f.major_stride_bits == lh.major_stride_bits
            }) {
                fresh.layout_hypotheses.push(lh.clone());
            }
        }
        fresh.layout_ambiguous |= cand.diagnostics.layout_ambiguous;
        fresh.compound_split_col = cand.diagnostics.compound_split_col;
        for w in &cand.diagnostics.structural_warnings {
            if !fresh.structural_warnings.contains(w) {
                fresh.structural_warnings.push(w.clone());
            }
        }

        let is_desc = cand.detection_source.contains("descriptor")
            || cand.detection_source.contains("_struct");
        fresh.x_axis_diag = cand.x_axis.as_ref().map(|ax| {
            let cnt = axis_refs
                .get(&(ax.offset, ax.length, ax.elem_bytes))
                .copied()
                .unwrap_or(1);
            axis_diag_from_v2(ax, is_desc, cnt)
        });
        fresh.y_axis_diag = cand.y_axis.as_ref().map(|ay| {
            let cnt = axis_refs
                .get(&(ay.offset, ay.length, ay.elem_bytes))
                .copied()
                .unwrap_or(1);
            axis_diag_from_v2(ay, is_desc, cnt)
        });
        cand.diagnostics = fresh;
    });
}

fn nms_2d_candidates(mut all_2d: Vec<BlindV2Candidate>, rom_len: usize) -> (Vec<BlindV2Candidate>, Vec<bool>) {
    let nms_tier = |c: &BlindV2Candidate| -> u8 {
        if is_narrow_unanchored_tier1(c) {
            0
        } else {
            detector_tier(&c.detection_source)
        }
    };
    all_2d.sort_by(|a, b| {
        nms_tier(b)
            .cmp(&nms_tier(a))
            .then_with(|| (!a.is_flat).cmp(&(!b.is_flat)))
            .then_with(|| b.quality_score.total_cmp(&a.quality_score))
            .then_with(|| a.address.cmp(&b.address))
            .then_with(|| b.rows.cmp(&a.rows))
            .then_with(|| b.cols.cmp(&a.cols))
            .then_with(|| a.elem_bytes.cmp(&b.elem_bytes))
            .then_with(|| a.dtype_label.cmp(&b.dtype_label))
    });

    let mut owner_idx = vec![-1i32; rom_len];
    let mut kept: Vec<BlindV2Candidate> = Vec::new();
    for cand in all_2d {
        let c_start = cand.address;
        let c_end = c_start.saturating_add(cand.rows * cand.cols * cand.elem_bytes);
        if c_start >= c_end || c_end > owner_idx.len() {
            continue;
        }
        if let Some(&first_owner) = owner_idx[c_start..c_end].iter().find(|&&id| id >= 0) {
            let sup = &mut kept[first_owner as usize];
            if sup.address.abs_diff(cand.address) <= 4 {
                let close_score =
                    cand.quality_score >= sup.quality_score * 0.78 && cand.smoothness < 0.42;
                if close_score && cand.dtype_label != sup.dtype_label {
                    let is_float = cand.dtype_label.starts_with("f32");
                    let is_signed = cand.dtype_label.starts_with("i");
                    if sup.diagnostics.dtype_hypotheses.len() < 8
                        && !sup
                            .diagnostics
                            .dtype_hypotheses
                            .iter()
                            .any(|h| h.dtype_label == cand.dtype_label)
                    {
                        sup.diagnostics
                            .dtype_hypotheses
                            .push(crate::structural_diagnostics::DtypeHypothesis {
                                dtype_label: cand.dtype_label.clone(),
                                elem_bytes: cand.elem_bytes,
                                little_endian: cand.little_endian,
                                is_signed,
                                is_float,
                                smoothness_mdsd: cand.smoothness,
                                autocorrelation: 0.45,
                                packed_bitfield_score: 0.0,
                                score: 0.45 - 0.65 * cand.smoothness,
                                rationale: format!(
                                    "suppressed NMS competitor from {}",
                                    cand.detection_source
                                ),
                            });
                    }
                } else if close_score
                    && (cand.rows, cand.cols) != (sup.rows, sup.cols)
                    && sup.diagnostics.layout_hypotheses.len() < 6
                {
                    sup.diagnostics.layout_ambiguous = true;
                    sup.diagnostics.layout_hypotheses.push(
                        crate::structural_diagnostics::LayoutHypothesis {
                            rows: cand.rows,
                            cols: cand.cols,
                            is_column_major: cand.diagnostics.is_column_major,
                            major_stride_bits: cand.diagnostics.major_stride_bits,
                            minor_stride_bits: cand.diagnostics.minor_stride_bits,
                            smoothness_mdsd: cand.smoothness,
                            autocorrelation: 0.45,
                            score: 0.45 - 0.65 * cand.smoothness,
                            rationale: format!(
                                "suppressed {}x{} NMS competitor",
                                cand.rows, cand.cols
                            ),
                        },
                    );
                }
            }
            continue;
        }
        let id = kept.len() as i32;
        owner_idx[c_start..c_end].fill(id);
        kept.push(cand);
    }
    let occupied_2d: Vec<bool> = owner_idx.into_iter().map(|id| id >= 0).collect();
    (kept, occupied_2d)
}

/// Runs the complete Blind V2 multi-detector discovery pipeline on a raw ROM buffer.
pub fn blind_discover_v2(rom: &[u8], opts: &BlindV2Options) -> Vec<BlindV2Candidate> {
    blind_discover_v2_with_context(rom, opts, None, None)
}

/// Runs Blind V2 reusing optional precomputed calibration ranges and [`CodeXrefReport`].
pub fn blind_discover_v2_with_context(
    rom: &[u8],
    opts: &BlindV2Options,
    precomputed_ranges: Option<&[(usize, usize)]>,
    precomputed_xref: Option<&crate::code_xref::CodeXrefReport>,
) -> Vec<BlindV2Candidate> {
    if rom.len() < 32 {
        return Vec::new();
    }

    // Fast-path: Denso RH850/V850E3 descriptor firmware (e.g. Suzuki 32990-48Lxx) declares exact
    // 2D and 1D descriptors with both axes. Skipping Tier-1/2 heuristic floods eliminates noise and
    // preserves 100% of Tier-3 1D curves in ~10x less time.
    let rh850_2d = scan_denso_rh850_le_descriptors_v2(rom, opts);
    if rh850_2d.len() >= 24 {
        let (mut kept_rh, mut occ_rh) = nms_2d_candidates(rh850_2d.clone(), rom.len());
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
            populate_structural_diagnostics(rom, &mut kept_rh);
            kept_rh.sort_by_key(|t| t.address);
            return kept_rh;
        }
    }

    let owned_ranges;
    let kept_ranges: &[(usize, usize)] = match precomputed_ranges {
        Some(r) => r,
        None => {
            owned_ranges = calibration_ranges_v2(rom);
            &owned_ranges
        }
    };
    let nb_ranges;
    let anchored_ranges: &[(usize, usize)] = if rom.len() < 524_288 {
        nb_ranges = non_blank_ranges(rom);
        &nb_ranges
    } else {
        kept_ranges
    };
    let axis_pool =
        build_axis_pool_v2_in_ranges(rom, anchored_ranges, opts.include_8bit, opts.include_32bit);
    let strong_anchors = strong_pointer_anchors_v2(rom);
    let owned_xref;
    let code_xrefs = match precomputed_xref {
        Some(x) => x,
        None => {
            owned_xref = crate::code_xref::analyze_code_xrefs(rom, kept_ranges);
            &owned_xref
        }
    };

    let mut all_2d: Vec<BlindV2Candidate> = Vec::new();
    let denso_sh_2d = scan_denso_sh_descriptors_v2(rom, opts);
    let is_denso_sh_oem = denso_sh_2d.len() >= 16;
    all_2d.extend(denso_sh_2d);
    all_2d.extend(rh850_2d);
    all_2d.extend(scan_bosch_siemens_structs(rom, kept_ranges, opts));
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
        let mut pre_2d = scan_prefiltered_8_and_16_v2(rom, kept_ranges, &shapes, opts);
        snap_candidates_to_strong_anchors(rom, &mut pre_2d, &strong_anchors);
        snap_candidates_to_code_xrefs(rom, &mut pre_2d, code_xrefs);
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
        let mut t32 = scan_32bit_tables_in_ranges(rom, kept_ranges, &shapes32);
        if !reserved_sh_curves.is_empty() {
            t32.retain(|c| {
                let s = c.address;
                let e = s.saturating_add(c.rows * c.cols * c.elem_bytes);
                e <= tier3_occ.len() && !tier3_occ[s..e].iter().any(|&b| b)
            });
        }
        all_2d.extend(t32);
    }

    let (kept_raw, mut occupied_2d) = nms_2d_candidates(all_2d, rom.len());
    let mut kept_2d = apply_col_major_and_compound_splits(rom, kept_raw);
    attach_adjacent_pool_axes_to_2d(&mut kept_2d, &axis_pool, &occupied_2d);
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
            kept_ranges,
            &kept_2d,
            &axis_pool,
            opts.include_8bit,
            opts.include_32bit,
        );
        // Prune narrow unanchored Tier-1 2D false strips (e.g. 17x3 / 16x4 slices) superseded by
        // discovered 1-D calibration curves.
        kept_2d.retain(|t| {
            if !is_narrow_unanchored_tier1(t) {
                return true;
            }
            let ts = t.address;
            let te = crate::structural_diagnostics::surface_bounding_end_offset(
                ts,
                t.rows,
                t.cols,
                t.elem_bytes,
                t.diagnostics.is_column_major,
                t.diagnostics.major_stride_bits,
                t.diagnostics.minor_stride_bits,
            );
            !curves.iter().any(|c| {
                if c.is_flat {
                    return false;
                }
                let cs = c.address;
                let ce = cs.saturating_add(c.cols * c.elem_bytes);
                let ax_hit = c.x_axis.as_ref().is_some_and(|a| {
                    let as_ = a.offset;
                    let ae = as_ + a.length * a.elem_bytes;
                    ts < ae && te > as_
                });
                ax_hit || (ts < ce && te > cs)
            })
        });
        for c in &curves {
            let s = c.address;
            let e = s.saturating_add(c.cols * c.elem_bytes).min(occupied_2d.len());
            if s < e {
                occupied_2d[s..e].fill(true);
            }
        }
        kept_2d.extend(curves);
        let xref_curves =
            scan_xref_seeded_short_curves(rom, code_xrefs, opts.include_8bit, &mut occupied_2d);
        kept_2d.extend(xref_curves);
    }

    populate_structural_diagnostics(rom, &mut kept_2d);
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
