//! OEM-specific structural & floating-point curve detectors:
//! - Bosch/Siemens length-prefixed `[cols][rows][X][Y][Z]` and Motronic 8-bit `[id][len][axis]` structs
//! - Denso SuperH pointer descriptors (`u16_be`, `u8`, `i16_be`, `f32_be` 2-D/3-D and 1-D curves)
//! - 32-bit `f32` (LE/BE) 1-D calibration curves

use crate::map_quality::{BitWidth, GridFilter};
use crate::nms_score::{composite_quality_score, ScoreInputs};
use crate::scan_metrics::autocorrelation;
use rayon::prelude::*;

use super::axes::{axis_linearity, read_f32, read_i16, read_u16};
use super::gates::{
    gearys_c_flat, max_adj_diff_over_range_flat, mean_delta_over_sd_flat,
    passes_hard_filters_f64, stripe_penalty_u64,
};
use super::prefix::F32PrefixIndex;
use super::{AxisDirection, BlindV2Axis, BlindV2Candidate, BlindV2Options, DiscoveryStatus};
use crate::axis_anchored::AxisKind;

pub(super) struct ZSurfaceSpec {
    pub(super) offset: usize,
    pub(super) rows: usize,
    pub(super) cols: usize,
    pub(super) elem_bytes: usize,
    pub(super) le: bool,
    pub(super) is_signed: bool,
    pub(super) is_float: bool,
}

pub(super) struct DecodedZSurface {
    pub(super) ac: f64,
    pub(super) mdsd: f64,
    pub(super) label: &'static str,
}

#[inline]
fn col_major_autocorr(flat: &[f64], rows: usize, cols: usize) -> f64 {
    if rows < 2 || cols < 2 || flat.len() < rows * cols {
        return 0.0;
    }
    let mut transposed = Vec::with_capacity(rows * cols);
    for c in 0..cols {
        for r in 0..rows {
            transposed.push(flat[r * cols + c]);
        }
    }
    autocorrelation(&transposed, rows)
}

pub(super) fn try_decode_z_surface(rom: &[u8], spec: ZSurfaceSpec) -> Option<DecodedZSurface> {
    let ZSurfaceSpec {
        offset,
        rows,
        cols,
        elem_bytes,
        le,
        is_signed,
        is_float,
    } = spec;
    let cells = rows.checked_mul(cols)?;
    let byte_len = cells.checked_mul(elem_bytes)?;
    if cells < 8 || offset.checked_add(byte_len)? > rom.len() {
        return None;
    }

    let mut flat = Vec::with_capacity(cells);
    let mut raw_bits = Vec::with_capacity(cells);
    let mut has_neg = false;

    for k in 0..cells {
        let o = offset + k * elem_bytes;
        let (v, bits) = if elem_bytes == 1 && is_signed {
            let sv = rom[o] as i8;
            if sv < 0 {
                has_neg = true;
            }
            let vf = sv as f64;
            (vf, vf.round().to_bits())
        } else if elem_bytes == 1 {
            let b = rom[o];
            (b as f64, (b as f64).round().to_bits())
        } else if elem_bytes == 2 && is_signed {
            let sv = if le {
                i16::from_le_bytes([rom[o], rom[o + 1]])
            } else {
                i16::from_be_bytes([rom[o], rom[o + 1]])
            };
            if sv < 0 {
                has_neg = true;
            }
            (sv as f64, (sv as f64).round().to_bits())
        } else if elem_bytes == 2 {
            let uv = read_u16(rom, o, le)?;
            (uv as f64, (uv as f64).round().to_bits())
        } else if elem_bytes == 4 && is_float {
            let fv = read_f32(rom, o, le)?;
            if !F32PrefixIndex::is_valid_cal_float(fv) {
                return None;
            }
            (fv as f64, fv.to_bits() as u64)
        } else {
            return None;
        };
        flat.push(v);
        raw_bits.push(bits);
    }

    if is_signed && !has_neg {
        return None;
    }
    if !passes_hard_filters_f64(&flat, elem_bytes) {
        return None;
    }
    if stripe_penalty_u64(&raw_bits, cols) < 0.5 {
        return None;
    }

    let n = cells as f64;
    let mean = flat.iter().sum::<f64>() / n;
    let var = flat.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n;
    let sd = var.sqrt();
    let min_sd = match elem_bytes {
        1 => 4.0,
        2 => 8.0,
        _ => 0.01,
    };
    if !sd.is_finite() || sd < min_sd || sd > 100_000.0 {
        return None;
    }

    let ac = autocorrelation(&flat, cols).max(col_major_autocorr(&flat, rows, cols));
    if !ac.is_finite() || ac < 0.35 {
        return None;
    }

    let mdsd = mean_delta_over_sd_flat(&flat, rows, cols, sd);
    if !mdsd.is_finite() || mdsd >= 0.48 {
        return None;
    }
    if rows >= 3 && cols >= 3 && max_adj_diff_over_range_flat(&flat, rows, cols) > 0.70 {
        return None;
    }
    let gc = gearys_c_flat(&flat, rows, cols);
    let max_gc = if elem_bytes == 1 { 0.30 } else { 0.34 };
    if !gc.is_finite() || gc >= max_gc {
        return None;
    }
    if elem_bytes <= 2 && !is_signed {
        let bw = if elem_bytes == 1 { BitWidth::Bits8 } else { BitWidth::Bits16 };
        let grid: Vec<Vec<f64>> = (0..rows)
            .map(|r| flat[r * cols..(r + 1) * cols].to_vec())
            .collect();
        if !GridFilter::default().admits(&grid, bw) {
            return None;
        }
    } else if elem_bytes == 4 {
        let mut uniq = raw_bits;
        uniq.sort_unstable();
        uniq.dedup();
        if uniq.len() < 6 {
            return None;
        }
    }

    let label = match (elem_bytes, le, is_signed, is_float) {
        (1, _, true, _) => "i8",
        (1, _, false, _) => "u8",
        (2, true, true, _) => "i16_le",
        (2, false, true, _) => "i16_be",
        (2, true, false, _) => "u16_le",
        (2, false, false, _) => "u16_be",
        (4, true, _, true) => "f32_le",
        _ => "f32_be",
    };
    Some(DecodedZSurface { ac, mdsd, label })
}

pub(super) fn read_monotonic_u16_axis(
    rom: &[u8],
    offset: usize,
    len: usize,
    le: bool,
) -> Option<BlindV2Axis> {
    if !(3..=64).contains(&len) || offset.checked_add(len * 2)? > rom.len() {
        return None;
    }
    let mut vals = Vec::with_capacity(len);
    for i in 0..len {
        vals.push(read_u16(rom, offset + i * 2, le)? as f64);
    }
    let max_step = if len >= 6 { 24_576.0 } else { 16_384.0 };
    let inc = vals.windows(2).all(|w| w[1] > w[0] && (w[1] - w[0]) <= max_step);
    let dec = vals.windows(2).all(|w| w[0] > w[1] && (w[0] - w[1]) <= max_step);
    if !inc && !dec {
        return None;
    }
    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = hi - lo;
    if lo >= 65_535.0 || span < 8.0 {
        return None;
    }
    if lo > 0.0 && span / lo.abs() < 0.05 {
        return None;
    }
    let (lin, mean_step) = axis_linearity(&vals);
    if lin < 0.25 || (lo == 0.0 && mean_step <= 1.01) {
        return None;
    }
    Some(BlindV2Axis {
        offset,
        length: len,
        elem_bytes: 2,
        little_endian: le,
        direction: if inc { AxisDirection::Increasing } else { AxisDirection::Decreasing },
        kind: if (200.0..=3000.0).contains(&lo) && (4000.0..=20000.0).contains(&hi) {
            AxisKind::Rpm
        } else {
            AxisKind::Load
        },
        values: vals,
    })
}

pub(super) fn read_monotonic_i16_axis(
    rom: &[u8],
    offset: usize,
    len: usize,
    le: bool,
) -> Option<BlindV2Axis> {
    if !(3..=64).contains(&len) || offset.checked_add(len * 2)? > rom.len() {
        return None;
    }
    let mut vals = Vec::with_capacity(len);
    for i in 0..len {
        vals.push(read_i16(rom, offset + i * 2, le)? as f64);
    }
    let inc = vals.windows(2).all(|w| w[1] > w[0] && (w[1] - w[0]) <= 16_384.0);
    let dec = vals.windows(2).all(|w| w[0] > w[1] && (w[0] - w[1]) <= 16_384.0);
    if !inc && !dec {
        return None;
    }
    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !((lo < 0.0 && hi > 0.0) || hi <= 0.0) {
        return None;
    }
    let span = hi - lo;
    if span < 8.0 {
        return None;
    }
    let (lin, mean_step) = axis_linearity(&vals);
    if lin < 0.25 || mean_step < 1.0 {
        return None;
    }
    Some(BlindV2Axis {
        offset,
        length: len,
        elem_bytes: 2,
        little_endian: le,
        direction: if inc { AxisDirection::Increasing } else { AxisDirection::Decreasing },
        kind: AxisKind::Load,
        values: vals,
    })
}

pub(super) fn read_monotonic_u8_axis(
    rom: &[u8],
    offset: usize,
    len: usize,
) -> Option<BlindV2Axis> {
    if !(3..=32).contains(&len) || offset.checked_add(len)? > rom.len() {
        return None;
    }
    let bytes = &rom[offset..offset + len];
    let inc = bytes.windows(2).all(|w| w[1] > w[0] && (w[1] - w[0]) <= 64);
    let dec = bytes.windows(2).all(|w| w[0] > w[1] && (w[0] - w[1]) <= 64);
    if !inc && !dec {
        return None;
    }
    let vals: Vec<f64> = bytes.iter().map(|&b| b as f64).collect();
    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = hi - lo;
    let (lin, mean_step) = axis_linearity(&vals);
    let not_counter = (mean_step >= 1.5 || lo >= 8.0) && !(lo <= 1.0 && mean_step <= 1.05);
    if (hi >= 255.0 && lo >= 240.0) || span < 12.0 || lin < 0.45 || !not_counter {
        return None;
    }
    Some(BlindV2Axis {
        offset,
        length: len,
        elem_bytes: 1,
        little_endian: false,
        direction: if inc { AxisDirection::Increasing } else { AxisDirection::Decreasing },
        kind: if hi >= 120.0 && mean_step >= 4.0 {
            AxisKind::Rpm
        } else {
            AxisKind::Load
        },
        values: vals,
    })
}

pub(super) fn read_monotonic_f32_axis(
    rom: &[u8],
    offset: usize,
    len: usize,
    le: bool,
) -> Option<BlindV2Axis> {
    if !(3..=64).contains(&len) || !offset.is_multiple_of(4) || offset.checked_add(len * 4)? > rom.len() {
        return None;
    }
    let mut vals = Vec::with_capacity(len);
    for i in 0..len {
        let fv = read_f32(rom, offset + i * 4, le)?;
        if !fv.is_finite() || fv.is_subnormal() || fv.abs() > 100_000.0 {
            return None;
        }
        vals.push(fv as f64);
    }
    let inc = vals.windows(2).all(|w| w[1] > w[0]);
    let dec = vals.windows(2).all(|w| w[0] > w[1]);
    if !inc && !dec {
        return None;
    }
    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if (hi - lo) < 1e-3 {
        return None;
    }
    let (lin, _) = axis_linearity(&vals);
    if lin <= 0.15 {
        return None;
    }
    Some(BlindV2Axis {
        offset,
        length: len,
        elem_bytes: 4,
        little_endian: le,
        direction: if inc { AxisDirection::Increasing } else { AxisDirection::Decreasing },
        kind: if hi >= 3000.0 { AxisKind::Rpm } else { AxisKind::Load },
        values: vals,
    })
}

fn parse_motronic_u8_axis(rom: &[u8], offset: usize, len: usize) -> Option<BlindV2Axis> {
    if !(4..=24).contains(&len) || offset.checked_add(len)? > rom.len() {
        return None;
    }
    let bytes = &rom[offset..offset + len];
    // Form 1: directly monotonic u8 breakpoints
    let mono_inc = bytes.windows(2).all(|w| w[1] > w[0] && (w[1] - w[0]) <= 64);
    let mono_dec = bytes.windows(2).all(|w| w[0] > w[1] && (w[0] - w[1]) <= 64);
    if mono_inc || mono_dec {
        let vals: Vec<f64> = bytes.iter().map(|&b| b as f64).collect();
        let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let (lin, mean_step) = axis_linearity(&vals);
        if lin >= 0.55 && hi - lo >= 12.0 && (mean_step >= 2.0 || lo >= 8.0) {
            return Some(BlindV2Axis {
                offset,
                length: len,
                elem_bytes: 1,
                little_endian: false,
                direction: if mono_inc { AxisDirection::Increasing } else { AxisDirection::Decreasing },
                kind: if hi >= 120.0 { AxisKind::Rpm } else { AxisKind::Load },
                values: vals,
            });
        }
    }
    // Form 2: Bosch Motronic reverse-delta encoding (each step >= 1, total <= 255)
    if bytes.iter().all(|&b| (1..=80).contains(&b)) {
        let sum: usize = bytes.iter().map(|&b| b as usize).sum();
        if (16..=255).contains(&sum) && bytes[..len - 1].iter().any(|&b| b >= 2) {
            let mut vals = Vec::with_capacity(len);
            let mut cur = 256.0 - sum as f64;
            for &b in bytes.iter().rev() {
                vals.push(cur);
                cur += b as f64;
            }
            return Some(BlindV2Axis {
                offset,
                length: len,
                elem_bytes: 1,
                little_endian: false,
                direction: AxisDirection::Increasing,
                kind: AxisKind::Load,
                values: vals,
            });
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn try_push_2d_struct_layouts(
    rom: &[u8],
    r_end: usize,
    z_off: usize,
    d1: usize,
    d2: usize,
    ax1: &BlindV2Axis,
    ax2: &BlindV2Axis,
    le: bool,
    tries: &[(usize, bool)],
    min_ac: f64,
    max_mdsd: f64,
    source_prefix: &str,
    local: &mut Vec<BlindV2Candidate>,
) -> bool {
    let layouts = [(d2, d1, ax2, ax1), (d1, d2, ax1, ax2)];
    let mut matches: Vec<(f64, BlindV2Candidate)> = Vec::new();
    for &(rows, cols, y_ax, x_ax) in &layouts {
        for &(eb, is_signed) in tries {
            let Some(span) = rows.checked_mul(cols).and_then(|c| c.checked_mul(eb)) else {
                continue;
            };
            if z_off.saturating_add(span) > r_end {
                continue;
            }
            if let Some(decoded) = try_decode_z_surface(
                rom,
                ZSurfaceSpec {
                    offset: z_off,
                    rows,
                    cols,
                    elem_bytes: eb,
                    le: le && eb > 1,
                    is_signed,
                    is_float: false,
                },
            ) {
                let DecodedZSurface { ac, mdsd, label } = decoded;
                if ac < min_ac || mdsd >= max_mdsd || (eb == 2 && mdsd >= 0.45 && ac < 0.45) {
                    continue;
                }
                let score = composite_quality_score(&ScoreInputs {
                    rows,
                    cols,
                    z_address: z_off,
                    smoothness: mdsd,
                    confidence_score: (1.0 - mdsd.min(0.9)) * ac.max(0.5),
                    has_x_axis: true,
                    has_y_axis: true,
                    axes_contiguous: true,
                    first_row_is_flat: false,
                }) + 0.04;
                let obj = ac - 0.65 * mdsd;
                matches.push((
                    obj,
                    BlindV2Candidate {
                        address: z_off,
                        rows,
                        cols,
                        elem_bytes: eb,
                        little_endian: le && eb > 1,
                        dtype_label: label.to_string(),
                        is_curve: false,
                        is_flat: false,
                        x_axis: Some(x_ax.clone()),
                        y_axis: Some(y_ax.clone()),
                        smoothness: mdsd,
                        p23: None,
                        quality_score: score,
                        status: DiscoveryStatus::StructurallySupported,
                        detection_source: format!("{source_prefix}({label})"),
                        diagnostics: Default::default(),
                    },
                ));
            }
        }
    }
    if matches.is_empty() {
        return false;
    }
    matches.sort_by(|a, b| b.0.total_cmp(&a.0));
    let alt_layout_ambiguous = matches
        .iter()
        .skip(1)
        .any(|(o, c)| c.rows != matches[0].1.rows && *o >= matches[0].0 - 0.08);
    let (_, mut best) = matches.into_iter().next().unwrap();
    if alt_layout_ambiguous {
        best.diagnostics.layout_ambiguous = true;
    }
    local.push(best);
    true
}

#[inline]
fn fast_3_mono_u8(rom: &[u8], off: usize) -> bool {
    let (a, b, c) = (rom[off], rom[off + 1], rom[off + 2]);
    (b > a && c > b && b - a <= 64 && c - b <= 64)
        || (a > b && b > c && a - b <= 64 && b - c <= 64)
}

#[inline]
fn fast_3_mono_16(rom: &[u8], off: usize, le: bool) -> bool {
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

/// Scans kept ranges for inline OEM length-prefixed structs:
/// - Bosch ME7/ME9 & Siemens `[cols:u16][rows:u16][X:cols][Y:rows][Z:rows*cols]`
/// - Bosch/Siemens `[d1:u8][d2:u8][ax1][ax2][Z]` (`u8` or `u16`/`i16` axes)
/// - Classic Bosch Motronic 8-bit `[id_y:u8][len_y:u8][axis_y][id_x:u8][len_x:u8][axis_x][Z]`
pub(super) fn scan_bosch_siemens_structs(
    rom: &[u8],
    kept_ranges: &[(usize, usize)],
    opts: &BlindV2Options,
) -> Vec<BlindV2Candidate> {
    const TILE_BYTES: usize = 64 * 1024;
    let mut tiles: Vec<(usize, usize)> = Vec::new();
    for &(r_start, r_end) in kept_ranges {
        let mut cur = r_start;
        while cur < r_end {
            let tile_end = (cur + TILE_BYTES).min(r_end);
            let dec_end = (tile_end + 1024).min(r_end);
            tiles.push((cur, dec_end));
            cur = tile_end;
        }
    }

    let endians = if !opts.scan_both_16bit_endians {
        [true].as_slice()
    } else if rom.len() >= 131_072 {
        match crate::zero_xdf_scan::detect_global_endianness(rom) {
            crate::zero_xdf_scan::Endianness::LittleEndian => [true].as_slice(),
            crate::zero_xdf_scan::Endianness::BigEndian => [false].as_slice(),
        }
    } else {
        [true, false].as_slice()
    };

    let per_tile: Vec<Vec<BlindV2Candidate>> = tiles
        .par_iter()
        .map(|&(r_start, r_end)| {
            let mut local = Vec::new();
            let mut off = (r_start + 1) & !1;
            let main_end = (r_start + TILE_BYTES).min(r_end);
            let tries_16_dom = if opts.include_8bit {
                [(2usize, false), (2, true), (1, false), (1, true)].as_slice()
            } else {
                [(2usize, false), (2, true)].as_slice()
            };
            let tries_8_dom = [(1usize, false), (1, true), (2, false), (2, true)].as_slice();

            while off + 16 <= main_end {
                let mut matched_16 = false;
                for &le in endians {
                    let Some(d1) = read_u16(rom, off, le).map(|v| v as usize) else {
                        break;
                    };
                    if !(3..=32).contains(&d1) {
                        continue;
                    }
                    let Some(d2) = read_u16(rom, off + 2, le).map(|v| v as usize) else {
                        break;
                    };
                    if !(3..=32).contains(&d2) || d1 * d2 < 12 {
                        continue;
                    }
                    let ax1_off = off + 4;
                    let ax2_off = ax1_off + d1 * 2;
                    let z_off = ax2_off + d2 * 2;
                    if z_off + d1 * d2 > r_end {
                        continue;
                    }
                    let Some(ax1) = read_monotonic_u16_axis(rom, ax1_off, d1, le)
                        .or_else(|| read_monotonic_i16_axis(rom, ax1_off, d1, le))
                    else {
                        continue;
                    };
                    let Some(ax2) = read_monotonic_u16_axis(rom, ax2_off, d2, le)
                        .or_else(|| read_monotonic_i16_axis(rom, ax2_off, d2, le))
                    else {
                        continue;
                    };
                    if try_push_2d_struct_layouts(
                        rom,
                        r_end,
                        z_off,
                        d1,
                        d2,
                        &ax1,
                        &ax2,
                        le,
                        tries_16_dom,
                        0.35,
                        0.48,
                        "bosch_siemens_struct",
                        &mut local,
                    ) {
                        matched_16 = true;
                        break;
                    }
                }
                off += if matched_16 { 8 } else { 2 };
            }

            if r_end.saturating_sub(r_start) >= 16 {
                let allow_motronic = opts.include_8bit && rom.len() <= 2_097_152;
                let mut off8 = r_start;
                while off8 + 16 <= main_end && off8 + 16 <= r_end {
                    let mut accepted = false;
                    let d1 = rom[off8] as usize;
                    let d2 = rom[off8 + 1] as usize;
                    if (3..=32).contains(&d1) && (3..=32).contains(&d2) && d1 * d2 >= 12 {
                        let ax1_off = off8 + 2;
                        for &le in endians {
                            if ax1_off + (d1 + d2) * 2 + d1 * d2 <= r_end
                                && fast_3_mono_16(rom, ax1_off, le)
                            {
                                let ax2_off = ax1_off + d1 * 2;
                                let z_off = ax2_off + d2 * 2;
                                if let (Some(ax1), Some(ax2)) = (
                                    read_monotonic_u16_axis(rom, ax1_off, d1, le)
                                        .or_else(|| read_monotonic_i16_axis(rom, ax1_off, d1, le)),
                                    read_monotonic_u16_axis(rom, ax2_off, d2, le)
                                        .or_else(|| read_monotonic_i16_axis(rom, ax2_off, d2, le)),
                                ) {
                                    // Reject only when [d1, d2] AND the preceding word continue monotonically into ax1.
                                    let hdr_is_prev_word = off8 >= 2
                                        && read_u16(rom, off8, le)
                                            .zip(read_u16(rom, off8 - 2, le))
                                            .is_some_and(|(pu, pu_prev)| {
                                                let signed_ax = ax1.values[0] < 0.0;
                                                let to_v = |u: u16| if signed_ax { (u as i16) as f64 } else { u as f64 };
                                                let prev = to_v(pu);
                                                let prev2 = to_v(pu_prev);
                                                let step = ax1.values[1] - ax1.values[0];
                                                let dp = ax1.values[0] - prev;
                                                let dp_prev = prev - prev2;
                                                step.abs() > 1e-9
                                                    && (dp > 0.0) == (step > 0.0)
                                                    && (dp_prev > 0.0) == (step > 0.0)
                                                    && dp.abs() <= step.abs() * 4.0
                                                    && dp.abs() * 4.0 >= step.abs()
                                                    && dp_prev.abs() <= step.abs() * 4.0
                                            });
                                    if hdr_is_prev_word {
                                        continue;
                                    }
                                    if try_push_2d_struct_layouts(
                                        rom,
                                        r_end,
                                        z_off,
                                        d1,
                                        d2,
                                        &ax1,
                                        &ax2,
                                        le,
                                        tries_16_dom,
                                        0.40,
                                        0.44,
                                        "bosch_siemens_struct_u8hdr",
                                        &mut local,
                                    ) {
                                        accepted = true;
                                        break;
                                    }
                                }
                            }
                        }

                        if !accepted
                            && opts.include_8bit
                            && ax1_off + d1 + d2 + d1 * d2 <= r_end
                            && fast_3_mono_u8(rom, ax1_off)
                        {
                            let ax2_off = ax1_off + d1;
                            let z_off = ax2_off + d2;
                            if let (Some(ax1), Some(ax2)) = (
                                read_monotonic_u8_axis(rom, ax1_off, d1),
                                read_monotonic_u8_axis(rom, ax2_off, d2),
                            ) {
                                if try_push_2d_struct_layouts(
                                    rom,
                                    r_end,
                                    z_off,
                                    d1,
                                    d2,
                                    &ax1,
                                    &ax2,
                                    endians[0],
                                    tries_8_dom,
                                    0.40,
                                    0.44,
                                    "bosch_siemens_struct_u8hdr",
                                    &mut local,
                                ) {
                                    accepted = true;
                                }
                            }
                        }

                        // Mixed-width axes: [d1:u8][d2:u8][ax1:u16][ax2:u8][Z] or [d1:u8][d2:u8][ax1:u8][ax2:u16][Z]
                        if !accepted && opts.include_8bit {
                            let le_dom = endians[0];
                            if ax1_off + d1 * 2 + d2 + d1 * d2 <= r_end && fast_3_mono_16(rom, ax1_off, le_dom) {
                                let ax2_off = ax1_off + d1 * 2;
                                let z_off = ax2_off + d2;
                                if let (Some(ax1), Some(ax2)) = (
                                    read_monotonic_u16_axis(rom, ax1_off, d1, le_dom)
                                        .or_else(|| read_monotonic_i16_axis(rom, ax1_off, d1, le_dom)),
                                    read_monotonic_u8_axis(rom, ax2_off, d2),
                                ) {
                                    if try_push_2d_struct_layouts(
                                        rom,
                                        r_end,
                                        z_off,
                                        d1,
                                        d2,
                                        &ax1,
                                        &ax2,
                                        le_dom,
                                        tries_16_dom,
                                        0.42,
                                        0.42,
                                        "bosch_siemens_struct_mixed",
                                        &mut local,
                                    ) {
                                        accepted = true;
                                    }
                                }
                            } else if ax1_off + d1 + d2 * 2 + d1 * d2 <= r_end && fast_3_mono_u8(rom, ax1_off) {
                                let ax2_off = ax1_off + d1;
                                let z_off = ax2_off + d2 * 2;
                                if let (Some(ax1), Some(ax2)) = (
                                    read_monotonic_u8_axis(rom, ax1_off, d1),
                                    read_monotonic_u16_axis(rom, ax2_off, d2, le_dom)
                                        .or_else(|| read_monotonic_i16_axis(rom, ax2_off, d2, le_dom)),
                                ) {
                                    if try_push_2d_struct_layouts(
                                        rom,
                                        r_end,
                                        z_off,
                                        d1,
                                        d2,
                                        &ax1,
                                        &ax2,
                                        le_dom,
                                        tries_16_dom,
                                        0.42,
                                        0.42,
                                        "bosch_siemens_struct_mixed",
                                        &mut local,
                                    ) {
                                        accepted = true;
                                    }
                                }
                            }
                        }
                    }

                    // Bosch Gruppenkennfeld separated-count layout: [n1:u8][ax1:n1*2][n2:u8][ax2:n2*2][Z]
                    if !accepted && (3..=32).contains(&d1) && off8 + 16 <= r_end {
                        let le_dom = endians[0];
                        let ax1_off = off8 + 1;
                        let n2_off = ax1_off + d1 * 2;
                        if n2_off + 2 < r_end && fast_3_mono_16(rom, ax1_off, le_dom) {
                            let n2 = rom[n2_off] as usize;
                            if (3..=32).contains(&n2) && d1 * n2 >= 12 {
                                let ax2_off = n2_off + 1;
                                let z_off = ax2_off + n2 * 2;
                                if z_off + d1 * n2 <= r_end && fast_3_mono_16(rom, ax2_off, le_dom) {
                                    if let (Some(ax1), Some(ax2)) = (
                                        read_monotonic_u16_axis(rom, ax1_off, d1, le_dom)
                                            .or_else(|| read_monotonic_i16_axis(rom, ax1_off, d1, le_dom)),
                                        read_monotonic_u16_axis(rom, ax2_off, n2, le_dom)
                                            .or_else(|| read_monotonic_i16_axis(rom, ax2_off, n2, le_dom)),
                                    ) {
                                        if try_push_2d_struct_layouts(
                                            rom,
                                            r_end,
                                            z_off,
                                            d1,
                                            n2,
                                            &ax1,
                                            &ax2,
                                            le_dom,
                                            tries_16_dom,
                                            0.42,
                                            0.42,
                                            "bosch_gruppenkennfeld",
                                            &mut local,
                                        ) {
                                            accepted = true;
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if !accepted && allow_motronic && off8 + 28 <= main_end && off8 + 28 <= r_end {
                        let id_y = d1 as u8;
                        let len_y = d2;
                        if (0x20..=0x7F).contains(&id_y)
                            && (4..=24).contains(&len_y)
                            && rom[off8 + 2] != 0
                            && rom[off8 + 2] != rom[off8 + 3]
                            && rom[off8 + 2].abs_diff(rom[off8 + 3]) <= 80
                        {
                            let x_hdr = off8 + 2 + len_y;
                            if x_hdr + 4 <= r_end {
                                let id_x = rom[x_hdr];
                                let len_x = rom[x_hdr + 1] as usize;
                                if (0x20..=0x7F).contains(&id_x)
                                    && id_x != id_y
                                    && (4..=24).contains(&len_x)
                                    && len_y * len_x >= 24
                                {
                                    let z_off = x_hdr + 2 + len_x;
                                    if z_off + len_y * len_x <= r_end {
                                        if let (Some(y_ax), Some(x_ax)) = (
                                            parse_motronic_u8_axis(rom, off8 + 2, len_y),
                                            parse_motronic_u8_axis(rom, x_hdr + 2, len_x),
                                        ) {
                                            if let Some(decoded) = try_decode_z_surface(
                                                rom,
                                                ZSurfaceSpec {
                                                    offset: z_off,
                                                    rows: len_y,
                                                    cols: len_x,
                                                    elem_bytes: 1,
                                                    le: false,
                                                    is_signed: false,
                                                    is_float: false,
                                                },
                                            ) {
                                                let DecodedZSurface { ac, mdsd, label } = decoded;
                                                if ac >= 0.40 && mdsd < 0.42 {
                                                    let score = composite_quality_score(&ScoreInputs {
                                                        rows: len_y,
                                                        cols: len_x,
                                                        z_address: z_off,
                                                        smoothness: mdsd,
                                                        confidence_score: (1.0 - mdsd.min(0.9)) * ac,
                                                        has_x_axis: true,
                                                        has_y_axis: true,
                                                        axes_contiguous: true,
                                                        first_row_is_flat: false,
                                                    }) + 0.04;
                                                    local.push(BlindV2Candidate {
                                                        address: z_off,
                                                        rows: len_y,
                                                        cols: len_x,
                                                        elem_bytes: 1,
                                                        little_endian: false,
                                                        dtype_label: label.to_string(),
                                                        is_curve: false,
                                                        is_flat: false,
                                                        x_axis: Some(x_ax),
                                                        y_axis: Some(y_ax),
                                                        smoothness: mdsd,
                                                        p23: None,
                                                        quality_score: score,
                                                        status: DiscoveryStatus::StructurallySupported,
                                                        detection_source: "motronic_8bit_struct".to_string(),
                                                        diagnostics: Default::default(),
                                                    });
                                                    accepted = true;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    off8 += if accepted { 6 } else { 1 };
                }
            }
            local
        })
        .collect();

    per_tile.into_iter().flatten().collect()
}


pub(super) fn count_turning_points(values: &[f64]) -> usize {
    let mut prev_sign = 0i8;
    let mut turns = 0usize;
    for w in values.windows(2) {
        let d = w[1] - w[0];
        let s = if d > 1e-9 {
            1
        } else if d < -1e-9 {
            -1
        } else {
            prev_sign
        };
        if prev_sign != 0 && s != 0 && s != prev_sign {
            turns += 1;
        }
        if s != 0 {
            prev_sign = s;
        }
    }
    turns
}

pub(super) use super::scan_oem_denso::{
    scan_denso_rh850_le_curves_v2, scan_denso_rh850_le_descriptors_v2,
    scan_denso_sh_curves_v2, scan_denso_sh_descriptors_v2, scan_f32_curves_in_ranges,
};
