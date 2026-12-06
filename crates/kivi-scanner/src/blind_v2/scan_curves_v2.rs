//! Unified 3-layer 1-D calibration curve discovery for Blind V2:
//! - Layer 1 (Tier 3): OEM length-prefixed (`[len:u16/u8][ax][Z]`) and Denso SuperH pointer 1-D descriptors
//! - Layer 2 (Tier 2): Axis-anchored `[ax][Z]` curves reusing the precomputed 2-D axis pool
//! - Layer 3 (Tier 1): Unoccupied statistical 1-D curve scan (`u16`/`u8`, signed `i16`, `f32`) with seam rescue

use rayon::prelude::*;

use crate::curve_scan::{
    scan_curves_unoccupied_in_ranges, CurveScanOptions, Endian as CurveEndian,
};

use super::axes::{axis_linearity, read_f32, read_i16, read_u16};
use super::gates::{passes_anchored_curve_gates, passes_statistical_curve_gates};
use super::prefix::{F32PrefixIndex, IntKind, IntPrefixIndex};
use super::scan_oem_structs::{
    count_turning_points, read_monotonic_i16_axis, read_monotonic_u16_axis,
    read_monotonic_u8_axis, scan_denso_rh850_le_curves_v2, scan_denso_sh_curves_v2,
    scan_f32_curves_in_ranges,
};
use super::{BlindV2Axis, BlindV2Candidate, DiscoveryStatus};

#[inline]
pub(super) fn curve_smoothness_and_turns(values: &[f64]) -> Option<(f64, usize)> {
    let n = values.len();
    if n < 3 {
        return None;
    }
    let nf = n as f64;
    let mean = values.iter().sum::<f64>() / nf;
    let var = values
        .iter()
        .map(|&v| {
            let d = v - mean;
            d * d
        })
        .sum::<f64>()
        / nf;
    let sd = var.sqrt();
    if !sd.is_finite() || sd < 1e-9 {
        return None;
    }
    let delta_sum: f64 = values.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
    let smooth = (delta_sum / (n - 1) as f64) / sd;
    if !smooth.is_finite() {
        return None;
    }
    Some((smooth, count_turning_points(values)))
}

#[inline]
pub(super) fn fast_3_mono_u8_1d(rom: &[u8], off: usize) -> bool {
    let (a, b, c) = (rom[off], rom[off + 1], rom[off + 2]);
    (b > a && c > b && b - a <= 64 && c - b <= 64)
        || (a > b && b > c && a - b <= 64 && b - c <= 64)
}

#[inline]
pub(super) fn fast_3_mono_16_1d(rom: &[u8], off: usize, le: bool) -> bool {
    let (Some(a), Some(b), Some(c)) = (
        read_u16(rom, off, le),
        read_u16(rom, off + 2, le),
        read_u16(rom, off + 4, le),
    ) else {
        return false;
    };
    let u_ok = (b > a && c > b && (b - a) <= 24_576 && (c - b) <= 24_576)
        || (a > b && b > c && (a - b) <= 24_576 && (b - c) <= 24_576);
    if u_ok {
        return true;
    }
    let (sa, sb, sc) = (a as i16 as i32, b as i16 as i32, c as i16 as i32);
    (sb > sa && sc > sb && (sb - sa) <= 24_576 && (sc - sb) <= 24_576)
        || (sa > sb && sb > sc && (sa - sb) <= 24_576 && (sb - sc) <= 24_576)
}

fn decode_z_1d_slice(
    rom: &[u8],
    offset: usize,
    pts: usize,
    elem_bytes: usize,
    le: bool,
    is_signed: bool,
    is_float: bool,
) -> Option<Vec<f64>> {
    let span = pts.checked_mul(elem_bytes)?;
    if offset.checked_add(span)? > rom.len() {
        return None;
    }
    let mut vals = Vec::with_capacity(pts);
    let mut has_neg = false;
    for k in 0..pts {
        let o = offset + k * elem_bytes;
        let v = if elem_bytes == 1 && is_signed {
            let sv = rom[o] as i8;
            if sv < 0 {
                has_neg = true;
            }
            sv as f64
        } else if elem_bytes == 1 {
            rom[o] as f64
        } else if elem_bytes == 2 && is_signed {
            let sv = read_i16(rom, o, le)?;
            if sv < 0 {
                has_neg = true;
            }
            sv as f64
        } else if elem_bytes == 2 {
            read_u16(rom, o, le)? as f64
        } else if elem_bytes == 4 && is_float {
            let fv = read_f32(rom, o, le)?;
            if !F32PrefixIndex::is_valid_cal_float(fv) {
                return None;
            }
            fv as f64
        } else {
            return None;
        };
        vals.push(v);
    }
    if is_signed && !has_neg {
        return None;
    }
    Some(vals)
}

#[inline]
pub(super) fn dtype_label_1d(elem_bytes: usize, le: bool, is_signed: bool, is_float: bool) -> &'static str {
    match (elem_bytes, le, is_signed, is_float) {
        (1, _, true, _) => "i8",
        (1, _, false, _) => "u8",
        (2, true, true, _) => "i16_le",
        (2, false, true, _) => "i16_be",
        (2, true, false, _) => "u16_le",
        (2, false, false, _) => "u16_be",
        (4, true, _, true) => "f32_le",
        _ => "f32_be",
    }
}

#[inline]
pub(super) fn mark_range_occupied(occupied: &mut [bool], start: usize, end: usize) {
    let s = start.min(occupied.len());
    let e = end.min(occupied.len());
    if s < e {
        occupied[s..e].fill(true);
    }
}

#[inline]
pub(super) fn header_byte_continues_axis(rom: &[u8], ax_off: usize, ax_eb: usize, le: bool, first: f64, second: f64) -> bool {
    let step = second - first;
    if step.abs() < 1e-9 {
        return false;
    }
    if ax_eb == 1 && ax_off >= 2 {
        let prev = rom[ax_off - 2] as f64;
        let d_prev = first - prev;
        return (d_prev > 0.0) == (step > 0.0)
            && d_prev.abs() <= step.abs() * 4.0
            && d_prev.abs() * 4.0 >= step.abs();
    }
    if ax_eb == 2 {
        for prev_off in [ax_off.checked_sub(2), ax_off.checked_sub(3)]
            .into_iter()
            .flatten()
        {
            if let Some(prev_u) = read_u16(rom, prev_off, le) {
                let prev = if first < 0.0 {
                    (prev_u as i16) as f64
                } else {
                    prev_u as f64
                };
                let d_prev = first - prev;
                if (d_prev > 0.0) == (step > 0.0)
                    && d_prev.abs() <= step.abs() * 4.0
                    && d_prev.abs() * 4.0 >= step.abs()
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Layer 2: Axis-anchored 1-D curves `[ax][Z]` reusing the precomputed 2-D axis pool.
fn scan_axis_anchored_1d_v2(
    rom: &[u8],
    axis_pool: &[BlindV2Axis],
    include_8bit: bool,
    occupied_axes: &[bool],
    occupied: &mut [bool],
) -> Vec<BlindV2Candidate> {
    struct Anchored1dHit {
        occ_start: usize,
        occ_end: usize,
        is_reverse: bool,
        cand: BlindV2Candidate,
    }

    let mut raw_hits: Vec<Anchored1dHit> = axis_pool
        .par_iter()
        .flat_map_iter(|ax| {
            let ax_end = ax.offset + ax.length * ax.elem_bytes;
            if ax_end > occupied.len() {
                return [None, None].into_iter().flatten();
            }
            if ax.elem_bytes >= 2 && ax.length < 6 {
                return [None, None].into_iter().flatten();
            }
            if ax.elem_bytes == 1 && ax.length < 8 {
                return [None, None].into_iter().flatten();
            }
            if occupied[ax.offset..ax_end].iter().any(|&b| b)
                || occupied_axes[ax.offset..ax_end].iter().any(|&b| b)
            {
                return [None, None].into_iter().flatten();
            }
            let spacing = crate::structural_diagnostics::analyze_axis_spacing(
                &ax.values,
                ax.elem_bytes,
                false,
            );
            if spacing.is_coincidental_counter
                || spacing.spacing_kind
                    == crate::structural_diagnostics::AxisSpacingKind::PiecewiseStepAnomaly
            {
                return [None, None].into_iter().flatten();
            }
            let min_lin = if ax.elem_bytes == 1 { 0.70 } else { 0.45 };
            let prog_ok = spacing.spacing_kind
                == crate::structural_diagnostics::AxisSpacingKind::ProgressiveNonUniform
                && (ax.elem_bytes >= 2 || spacing.mean_step >= 3.0);
            if spacing.linearity < min_lin && !prog_ok {
                return [None, None].into_iter().flatten();
            }

            let pads: &[usize] = if ax.elem_bytes == 1 { &[0] } else { &[0, 2] };
            let cfgs: Vec<(usize, bool, bool, bool)> = if ax.elem_bytes == 4 {
                vec![
                    (4, ax.little_endian, false, true),
                    (2, ax.little_endian, false, false),
                    (2, ax.little_endian, true, false),
                ]
            } else if ax.elem_bytes == 2 {
                let mut v = vec![
                    (2, ax.little_endian, false, false),
                    (2, ax.little_endian, true, false),
                ];
                if include_8bit {
                    v.push((1, false, false, false));
                    v.push((1, false, true, false));
                }
                v
            } else if include_8bit {
                vec![(1, false, false, false), (1, false, true, false)]
            } else {
                Vec::new()
            };

            let mut best: [Option<(f64, Anchored1dHit)>; 2] = [None, None];
            for &pad in pads {
                for &(eb, le, is_signed, is_float) in &cfgs {
                    let span = ax.length * eb;
                    let candidates_dir: [Option<(usize, usize, usize)>; 2] = [
                        Some((ax_end + pad, ax.offset, ax_end + pad + span)),
                        ax.offset
                            .checked_sub(span + pad)
                            .map(|ds| (ds, ds, ax_end)),
                    ];
                    for (dir_idx, cand_opt) in candidates_dir.into_iter().enumerate() {
                        let Some((data_start, occ_start, occ_end)) = cand_opt else {
                            continue;
                        };
                        if is_float && !data_start.is_multiple_of(4) {
                            continue;
                        }
                        let z_end = data_start + span;
                        if occ_end > rom.len()
                            || occ_end > occupied.len()
                            || occupied[data_start..z_end].iter().any(|&b| b)
                        {
                            continue;
                        }
                        let Some(vals) = decode_z_1d_slice(rom, data_start, ax.length, eb, le, is_signed, is_float) else {
                            continue;
                        };
                        let Some((smooth, turns)) = curve_smoothness_and_turns(&vals) else {
                            continue;
                        };
                        if (ax.length >= 8 && smooth >= 0.42)
                            || !passes_anchored_curve_gates(&vals, eb, is_signed, turns)
                        {
                            continue;
                        }
                        let label = dtype_label_1d(eb, le && eb > 1, is_signed, is_float);
                        let score = (ax.length as f64).sqrt() / (smooth + 0.05) + 4.0;
                        let obj = smooth;
                        if best[dir_idx].as_ref().is_none_or(|(bm, _)| obj < *bm) {
                            best[dir_idx] = Some((
                                obj,
                                Anchored1dHit {
                                    occ_start,
                                    occ_end,
                                    is_reverse: dir_idx == 1,
                                    cand: BlindV2Candidate {
                                        address: data_start,
                                        rows: 1,
                                        cols: ax.length,
                                        elem_bytes: eb,
                                        little_endian: le && eb > 1,
                                        dtype_label: label.to_string(),
                                        is_curve: true,
                                        is_flat: false,
                                        x_axis: Some(ax.clone()),
                                        y_axis: None,
                                        smoothness: smooth,
                                        p23: None,
                                        quality_score: score,
                                        status: DiscoveryStatus::StructurallySupported,
                                        detection_source: format!("axis_anchored_1d({label})"),
                                        diagnostics: Default::default(),
                                    },
                                },
                            ));
                        }
                    }
                }
            }
            [
                if best[0].is_some() {
                    best[0].take().map(|(_, h)| h)
                } else {
                    best[1].take().map(|(_, h)| h)
                },
                None,
            ]
            .into_iter()
            .flatten()
        })
        .collect();

    raw_hits.sort_by(|a, b| {
        a.is_reverse
            .cmp(&b.is_reverse)
            .then_with(|| b.cand.quality_score.total_cmp(&a.cand.quality_score))
            .then(a.cand.address.cmp(&b.cand.address))
    });

    let mut out = Vec::new();
    for hit in raw_hits {
        if hit.occ_end > occupied.len() || occupied[hit.occ_start..hit.occ_end].iter().any(|&b| b) {
            continue;
        }
        mark_range_occupied(occupied, hit.occ_start, hit.occ_end);
        out.push(hit.cand);
    }
    out
}

fn find_u8_seam_len(values: &[f64]) -> usize {
    if values.len() < 4 {
        return values.len();
    }
    let mut diffs: Vec<f64> = values.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    diffs.sort_by(|a, b| a.total_cmp(b));
    let med = diffs[diffs.len() / 2].max(1.0);
    let mut dir = 0i8;
    for j in 0..values.len() - 1 {
        let step = values[j + 1] - values[j];
        let sign = if step > 1e-9 { 1 } else if step < -1e-9 { -1 } else { 0 };
        if j >= 4 && ((dir != 0 && sign != 0 && sign != dir) || step.abs() > med * 2.5) {
            return j + 1;
        }
        if sign != 0 {
            dir = sign;
        }
    }
    values.len()
}

fn rescue_seam_split_curves(
    c: &crate::curve_scan::DiscoveredCurve,
    out: &mut Vec<BlindV2Candidate>,
) {
    let mut pos = 0usize;
    let mut pieces = 0usize;
    let label = match (c.cell_bytes, c.endian) {
        (1, _) => "u8",
        (2, CurveEndian::Little) => "u16_le",
        _ => "u16_be",
    };
    while pieces < 3 && pos + 8 <= c.values.len() {
        let raw_seg_len = if c.cell_bytes == 2 {
            let words: Vec<u16> = c.values[pos..]
                .iter()
                .map(|&v| v.clamp(0.0, 65535.0) as u16)
                .collect();
            crate::boundary_snap::seam_len(&words)
        } else {
            find_u8_seam_len(&c.values[pos..])
        };
        let seg_len = raw_seg_len.min(c.values.len() - pos);
        if seg_len >= 8 {
            let sub = &c.values[pos..pos + seg_len];
            if let Some((smooth, turns)) = curve_smoothness_and_turns(sub) {
                if smooth < 0.48 && passes_statistical_curve_gates(sub, c.cell_bytes, turns) {
                    out.push(BlindV2Candidate {
                        address: c.address + pos * c.cell_bytes,
                        rows: 1,
                        cols: seg_len,
                        elem_bytes: c.cell_bytes,
                        little_endian: matches!(c.endian, CurveEndian::Little),
                        dtype_label: label.to_string(),
                        is_curve: true,
                        is_flat: false,
                        x_axis: None,
                        y_axis: None,
                        smoothness: smooth,
                        p23: None,
                        quality_score: (seg_len as f64).sqrt() / (smooth + 0.05),
                        status: DiscoveryStatus::Discovered,
                        detection_source: "curve_scan_v2_seam".to_string(),
                        diagnostics: Default::default(),
                    });
                    pieces += 1;
                }
            }
        }
        pos += seg_len.max(1);
    }
}

/// Fast signed `i16` 1-D zero-crossing curve scanner over unoccupied calibration bytes.
fn scan_signed_i16_curves_v2(
    rom: &[u8],
    kept_ranges: &[(usize, usize)],
    occupied: &[bool],
) -> Vec<BlindV2Candidate> {
    const TILE_BYTES: usize = 64 * 1024;
    const MIN_PTS: usize = 8;
    const MAX_PTS: usize = 40;
    const HALO_BYTES: usize = MAX_PTS * 2;

    let kinds: &[IntKind] = if rom.len() >= 65_536 {
        match crate::zero_xdf_scan::detect_global_endianness(rom) {
            crate::zero_xdf_scan::Endianness::LittleEndian => &[IntKind::I16Le],
            crate::zero_xdf_scan::Endianness::BigEndian => &[IntKind::I16Be],
        }
    } else {
        &[IntKind::I16Le, IntKind::I16Be]
    };

    let mut jobs = Vec::new();
    for &kind in kinds {
        for &(r_start, r_end) in kept_ranges {
            let mut cur = r_start;
            while cur < r_end {
                let main_end = (cur + TILE_BYTES).min(r_end);
                let dec_end = (main_end + HALO_BYTES).min(r_end);
                jobs.push((kind, cur, main_end, dec_end));
                cur = main_end;
            }
        }
    }

    jobs.par_iter()
        .flat_map_iter(|&(kind, start, main_end, dec_end)| {
            let mut local = Vec::new();
            let align_start = (start + 1) & !1;
            let total_cells = dec_end.saturating_sub(align_start) / 2;
            let main_cells = main_end.saturating_sub(align_start) / 2;
            if total_cells < MIN_PTS || main_cells == 0 {
                return local;
            }
            let idx = IntPrefixIndex::build_from_rom(rom, align_start, dec_end, kind, 4500);
            if idx.tile_has_no_neg() {
                return local;
            }
            let occ_ok = dec_end <= occupied.len();
            let mut i = 0usize;
            while i < main_cells && i + MIN_PTS <= total_cells {
                if let Some(next_i) = idx.bad_jump_next(i, 1, MIN_PTS) {
                    i = next_i;
                    continue;
                }
                if occ_ok {
                    let bs = align_start + i * 2;
                    let be = bs + MIN_PTS * 2;
                    if let Some(rel) = occupied[bs..be].iter().rposition(|&b| b) {
                        i += (rel / 2) + 1;
                        continue;
                    }
                }
                if i > 0 && idx.vals[i - 1] == idx.vals[i] {
                    i += 1;
                    continue;
                }

                let hi_limit = total_cells.min(i + MAX_PTS);
                let mut best: Option<(usize, f64)> = None;
                let mut has_neg = false;
                let mut sum = 0.0f64;
                let mut sum_sq = 0.0f64;
                let mut delta_sum = 0.0f64;

                for end in (i + 1)..=hi_limit {
                    let k = end - 1;
                    let byte_off = align_start + k * 2;
                    if occ_ok && (occupied[byte_off] || occupied[byte_off + 1]) {
                        break;
                    }
                    let v = idx.vals[k];
                    if v < 0 {
                        has_neg = true;
                    }
                    let vf = v as f64;
                    sum += vf;
                    sum_sq += vf * vf;
                    if k > i {
                        let d = v.abs_diff(idx.vals[k - 1]);
                        if d > 4500 {
                            break;
                        }
                        delta_sum += d as f64;
                    }
                    let pts = end - i;
                    if pts >= MIN_PTS && has_neg {
                        let after_ok = end >= total_cells || idx.vals[end] != idx.vals[end - 1];
                        if after_ok {
                            let nf = pts as f64;
                            let mean = sum / nf;
                            let var = ((sum_sq / nf) - mean * mean).max(0.0);
                            let sd = var.sqrt();
                            if sd >= 5.0 {
                                let smooth = (delta_sum / (pts - 1) as f64) / sd;
                                if smooth.is_finite() && smooth < 0.48 {
                                    best = Some((pts, smooth));
                                }
                            }
                        }
                    }
                }

                if let Some((pts, smooth)) = best {
                    let vals: Vec<f64> = idx.vals[i..i + pts].iter().map(|&v| v as f64).collect();
                    let turns = count_turning_points(&vals);
                    if passes_statistical_curve_gates(&vals, 2, turns) {
                        local.push(BlindV2Candidate {
                            address: align_start + i * 2,
                            rows: 1,
                            cols: pts,
                            elem_bytes: 2,
                            little_endian: kind.little_endian(),
                            dtype_label: kind.label().to_string(),
                            is_curve: true,
                            is_flat: false,
                            x_axis: None,
                            y_axis: None,
                            smoothness: smooth,
                            p23: None,
                            quality_score: (pts as f64).sqrt() / (smooth + 0.05),
                            status: DiscoveryStatus::Discovered,
                            detection_source: format!("curve_scan_i16_v2({})", kind.label()),
                            diagnostics: Default::default(),
                        });
                        i += pts;
                        continue;
                    }
                }
                i += 1;
            }
            local
        })
        .collect()
}

pub(super) fn attach_curves_v2_in_ranges(
    rom: &[u8],
    kept_ranges: &[(usize, usize)],
    accepted_2d: &[BlindV2Candidate],
    axis_pool: &[BlindV2Axis],
    include_8bit: bool,
    include_f32: bool,
) -> Vec<BlindV2Candidate> {
    let mut occupied = vec![false; rom.len()];
    let mut deferred_narrow_tier1 = Vec::new();
    let mut occupied_axes = vec![false; rom.len()];
    for t in accepted_2d {
        let is_narrow_tier1 = super::is_narrow_unanchored_tier1(t);
        let t_end = crate::structural_diagnostics::surface_bounding_end_offset(
            t.address,
            t.rows,
            t.cols,
            t.elem_bytes,
            t.diagnostics.is_column_major,
            t.diagnostics.major_stride_bits,
            t.diagnostics.minor_stride_bits,
        );
        if is_narrow_tier1 {
            deferred_narrow_tier1.push((t.address, t_end));
        } else {
            crate::structural_diagnostics::mark_surface_occupied(
                &mut occupied,
                t.address,
                t.rows,
                t.cols,
                t.elem_bytes,
                t.diagnostics.is_column_major,
                t.diagnostics.major_stride_bits,
                t.diagnostics.minor_stride_bits,
            );
        }
        if let Some(ax) = &t.x_axis {
            mark_range_occupied(&mut occupied_axes, ax.offset, ax.offset.saturating_add(ax.length * ax.elem_bytes));
        }
        if let Some(ax) = &t.y_axis {
            mark_range_occupied(&mut occupied_axes, ax.offset, ax.offset.saturating_add(ax.length * ax.elem_bytes));
        }
    }

    let mut out = Vec::new();

    // Layer 1 (Tier 3): OEM structural 1-D descriptors
    if include_f32 && (65_536..=8_500_000).contains(&rom.len()) {
        out.extend(scan_denso_sh_curves_v2(rom, include_8bit, &mut occupied));
    }
    out.extend(scan_denso_rh850_le_curves_v2(
        rom,
        include_8bit,
        &mut occupied,
    ));
    out.extend(scan_bosch_siemens_1d_structs(
        rom,
        kept_ranges,
        include_8bit,
        axis_pool,
        &mut occupied,
    ));

    // Layer 2 (Tier 2): Axis-anchored [ax][Z] 1-D curves
    out.extend(scan_axis_anchored_1d_v2(
        rom,
        axis_pool,
        include_8bit,
        &occupied_axes,
        &mut occupied,
    ));

    // Layer 3 (Tier 1): Standalone blind 1-D curves run before narrow Tier-1 2D strips claim bytes.
    for (o, &ax_b) in occupied.iter_mut().zip(occupied_axes.iter()) {
        *o |= ax_b;
    }

    let raw_curves = if rom.len() >= 65_536 {
        let endian = match crate::zero_xdf_scan::detect_global_endianness(rom) {
            crate::zero_xdf_scan::Endianness::LittleEndian => CurveEndian::Little,
            crate::zero_xdf_scan::Endianness::BigEndian => CurveEndian::Big,
        };
        scan_curves_unoccupied_in_ranges(
            rom,
            kept_ranges,
            Some(&occupied),
            &CurveScanOptions {
                min_points: 8,
                max_points: 64,
                endian,
                include_8bit,
                allow_monotonic: true,
                snap_boundaries: true,
            },
        )
    } else {
        let (mut big, little) = rayon::join(
            || {
                scan_curves_unoccupied_in_ranges(
                    rom,
                    kept_ranges,
                    Some(&occupied),
                    &CurveScanOptions {
                        min_points: 8,
                        max_points: 64,
                        endian: CurveEndian::Big,
                        include_8bit,
                        allow_monotonic: true,
                        snap_boundaries: true,
                    },
                )
            },
            || {
                scan_curves_unoccupied_in_ranges(
                    rom,
                    kept_ranges,
                    Some(&occupied),
                    &CurveScanOptions {
                        min_points: 8,
                        max_points: 64,
                        endian: CurveEndian::Little,
                        include_8bit: false,
                        allow_monotonic: true,
                        snap_boundaries: true,
                    },
                )
            },
        );
        big.extend(little);
        big
    };

    let mut layer3_raw = Vec::new();
    for c in &raw_curves {
        let c_start = c.address;
        let c_end = c_start.saturating_add(c.points * c.cell_bytes);
        if c_start >= c_end || c_end > occupied.len() || occupied[c_start..c_end].iter().any(|&b| b) {
            continue;
        }
        if crate::structural_diagnostics::is_ascii_banner_bytes(&rom[c_start..c_end])
            || crate::structural_diagnostics::is_seq_byte_counter(&rom[c_start..c_end])
        {
            continue;
        }
        if passes_statistical_curve_gates(&c.values, c.cell_bytes, c.turning_points) {
            layer3_raw.push(BlindV2Candidate {
                address: c.address,
                rows: 1,
                cols: c.points,
                elem_bytes: c.cell_bytes,
                little_endian: matches!(c.endian, CurveEndian::Little),
                dtype_label: match (c.cell_bytes, c.endian) {
                    (1, _) => "u8".to_string(),
                    (2, CurveEndian::Little) => "u16_le".to_string(),
                    _ => "u16_be".to_string(),
                },
                is_curve: true,
                is_flat: false,
                x_axis: None,
                y_axis: None,
                smoothness: c.smoothness,
                p23: None,
                quality_score: (c.points as f64).sqrt() / (c.smoothness + 0.05),
                status: DiscoveryStatus::Discovered,
                detection_source: "curve_scan_v2".to_string(),
                diagnostics: Default::default(),
            });
        } else if c.points >= 14 {
            let before_len = layer3_raw.len();
            rescue_seam_split_curves(c, &mut layer3_raw);
            layer3_raw[before_len..].iter_mut().for_each(|sc| {
                let s0 = sc.address;
                let e0 = s0.saturating_add(sc.cols * sc.elem_bytes).min(rom.len());
                if s0 < e0
                    && (crate::structural_diagnostics::is_ascii_banner_bytes(&rom[s0..e0])
                        || crate::structural_diagnostics::is_seq_byte_counter(&rom[s0..e0]))
                {
                    sc.cols = 0;
                }
            });
            layer3_raw.retain(|sc| sc.cols > 0);
        }
    }

    layer3_raw.extend(scan_signed_i16_curves_v2(rom, kept_ranges, &occupied));

    layer3_raw.sort_by(|a, b| {
        let sa = (a.cols as f64).sqrt() / (a.smoothness + 0.05);
        let sb = (b.cols as f64).sqrt() / (b.smoothness + 0.05);
        sb.total_cmp(&sa)
            .then_with(|| a.address.cmp(&b.address))
            .then_with(|| b.cols.cmp(&a.cols))
    });

    for cand in layer3_raw {
        let s = cand.address;
        let e = s.saturating_add(cand.cols * cand.elem_bytes);
        if s < e && e <= occupied.len() && !occupied[s..e].iter().any(|&b| b) {
            mark_range_occupied(&mut occupied, s, e);
            out.push(cand);
        }
    }

    if include_f32 {
        out.extend(scan_f32_curves_in_ranges(rom, kept_ranges, &mut occupied));
    }
    for (s, e) in deferred_narrow_tier1 {
        mark_range_occupied(&mut occupied, s, e);
    }
    out
}

/// Probes `[len][Z]` short 1-D curves (5..32 points) anchored directly at Mini-Ghidra code xrefs.
pub(super) fn scan_xref_seeded_short_curves(
    rom: &[u8],
    xrefs: &crate::code_xref::CodeXrefReport,
    include_8bit: bool,
    occupied: &mut [bool],
) -> Vec<BlindV2Candidate> {
    if xrefs.target_offsets.is_empty() || rom.len() < 64 {
        return Vec::new();
    }
    let dom_le = !matches!(
        xrefs.arch,
        crate::code_xref::CpuArch::PowerPcVle
            | crate::code_xref::CpuArch::PowerPcBookE
            | crate::code_xref::CpuArch::SuperH
            | crate::code_xref::CpuArch::M68k
    );
    let tries: &[(usize, bool, bool)] = if include_8bit {
        &[(2, false, false), (2, true, false), (1, false, false)]
    } else {
        &[(2, false, false), (2, true, false)]
    };

    let mut out = Vec::new();
    for &xref in &xrefs.target_offsets {
        if xref < 0x20 || xref + 12 > rom.len() || occupied.get(xref).copied().unwrap_or(true) {
            continue;
        }
        // Try u16 length prefix at `xref` -> Z at `xref + 2`, or u8 length prefix at `xref` -> Z at `xref + 1`
        let hdr_16 = read_u16(rom, xref, dom_le).map(|v| v as usize);
        let hdr_8 = Some(rom[xref] as usize);
        let mut found = false;

        for (z_start, pts_opt) in [(xref + 2, hdr_16), (xref + 1, hdr_8)] {
            if found {
                break;
            }
            let Some(pts) = pts_opt else {
                continue;
            };
            if !(5..=32).contains(&pts) || z_start.saturating_add(pts) > rom.len() {
                continue;
            }
            for &(eb, is_signed, is_float) in tries {
                if eb == 2 && !z_start.is_multiple_of(2) {
                    continue;
                }
                let span = pts * eb;
                if z_start.saturating_add(span) > rom.len()
                    || z_start.saturating_add(span) > occupied.len()
                    || occupied[z_start..z_start + span].iter().any(|&b| b)
                {
                    continue;
                }
                let Some(vals) = decode_z_1d_slice(rom, z_start, pts, eb, dom_le && eb > 1, is_signed, is_float) else {
                    continue;
                };
                let Some((smooth, turns)) = curve_smoothness_and_turns(&vals) else {
                    continue;
                };
                if pts <= 6 && turns > 0 {
                    continue;
                }
                if smooth < 0.45 && passes_anchored_curve_gates(&vals, eb, is_signed, turns) {
                    let label = dtype_label_1d(eb, dom_le && eb > 1, is_signed, is_float);
                    mark_range_occupied(occupied, xref, z_start + span);
                    out.push(BlindV2Candidate {
                        address: z_start,
                        rows: 1,
                        cols: pts,
                        elem_bytes: eb,
                        little_endian: dom_le && eb > 1,
                        dtype_label: label.to_string(),
                        is_curve: true,
                        is_flat: false,
                        x_axis: None,
                        y_axis: None,
                        smoothness: smooth,
                        p23: None,
                        quality_score: (pts as f64).sqrt() / (smooth + 0.05) + 6.0,
                        status: DiscoveryStatus::StructurallySupported,
                        detection_source: format!("xref_seeded_1d_curve({label})"),
                        diagnostics: Default::default(),
                    });
                    found = true;
                    break;
                }
            }
        }
    }
    out
}

#[path = "scan_curves_v2_oem.rs"]
mod oem_structs;
use oem_structs::scan_bosch_siemens_1d_structs;
