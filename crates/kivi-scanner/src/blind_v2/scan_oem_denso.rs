use crate::axis_anchored::AxisKind;
use crate::nms_score::{composite_quality_score, ScoreInputs};
use rayon::prelude::*;

use super::axes::{axis_linearity, read_f32, read_u16, read_u32};
use super::gates::{passes_anchored_curve_gates, passes_statistical_curve_gates};
use super::prefix::F32PrefixIndex;
use super::scan_oem_structs::{
    count_turning_points, read_monotonic_f32_axis, read_monotonic_u16_axis, read_monotonic_u8_axis,
    try_decode_z_surface, DecodedZSurface, ZSurfaceSpec,
};
use super::{AxisDirection, BlindV2Axis, BlindV2Candidate, BlindV2Options, DiscoveryStatus};

fn decode_denso_byte_hdr_axis(
    rom: &[u8],
    offset: usize,
    pts: usize,
    elem_bytes: usize,
) -> Option<BlindV2Axis> {
    if elem_bytes == 2 {
        return read_monotonic_u16_axis(rom, offset, pts, false);
    }
    if elem_bytes != 1 || !(3..=64).contains(&pts) || offset.checked_add(pts)? > rom.len() {
        return None;
    }
    if let Some(ax) = read_monotonic_u8_axis(rom, offset, pts) {
        return Some(ax);
    }
    // Denso SuperH byte-header 8-bit axes may exceed 32 pts (e.g. 33-pt tables) or clamp at 255.
    let bytes = &rom[offset..offset + pts];
    let non_dec = bytes.windows(2).all(|w| w[1] >= w[0] && (w[1] - w[0]) <= 64);
    let non_inc = bytes.windows(2).all(|w| w[0] >= w[1] && (w[0] - w[1]) <= 64);
    if !non_dec && !non_inc {
        return None;
    }
    let strict_steps = if non_dec {
        bytes.windows(2).filter(|w| w[1] > w[0]).count()
    } else {
        bytes.windows(2).filter(|w| w[0] > w[1]).count()
    };
    if strict_steps * 3 < (pts - 1) * 2 {
        return None;
    }
    let vals: Vec<f64> = bytes.iter().map(|&b| b as f64).collect();
    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = hi - lo;
    let (lin, mean_step) = axis_linearity(&vals);
    if span < 12.0 || lin < 0.40 || (lo <= 1.0 && mean_step <= 1.05) {
        return None;
    }
    Some(BlindV2Axis {
        offset,
        length: pts,
        elem_bytes: 1,
        little_endian: false,
        direction: if non_dec {
            AxisDirection::Increasing
        } else {
            AxisDirection::Decreasing
        },
        kind: if hi >= 120.0 && mean_step >= 4.0 {
            AxisKind::Rpm
        } else {
            AxisKind::Load
        },
        values: vals,
    })
}

fn eval_denso_byte_hdr_2d_z(
    rom: &[u8],
    offset: usize,
    rows: usize,
    cols: usize,
    eb: usize,
) -> Option<(bool, f64, f64, &'static str)> {
    let label = if eb == 1 { "u8" } else { "u16_be" };
    if let Some(d) = try_decode_z_surface(
        rom,
        ZSurfaceSpec {
            offset,
            rows,
            cols,
            elem_bytes: eb,
            le: false,
            is_signed: false,
            is_float: false,
        },
    ) {
        return Some((false, d.ac, d.mdsd, d.label));
    }
    let cells = rows.checked_mul(cols)?;
    let span = cells.checked_mul(eb)?;
    if offset.checked_add(span)? > rom.len() {
        return None;
    }
    let raw_slice = &rom[offset..offset + span];
    if raw_slice.iter().all(|&b| b == 0xFF) {
        return None;
    }
    let mut vals = Vec::with_capacity(cells);
    for idx in 0..cells {
        let o = offset + idx * eb;
        let v = if eb == 2 {
            read_u16(rom, o, false)? as f64
        } else {
            rom[o] as f64
        };
        vals.push(v);
    }
    let nf = cells as f64;
    let mean = vals.iter().sum::<f64>() / nf;
    let var = vals.iter().map(|&v| (v - mean) * (v - mean)).sum::<f64>() / nf;
    let sd = var.sqrt();
    if !sd.is_finite() || sd < 1e-9 {
        return Some((true, 0.0, 0.0, label));
    }
    let mut tot_d = 0.0f64;
    let mut edges = 0usize;
    let mut cov = 0.0f64;
    let mut h_pairs = 0usize;
    for r in 0..rows {
        let base = r * cols;
        for c in 0..cols {
            let v = vals[base + c];
            if c + 1 < cols {
                let vn = vals[base + c + 1];
                tot_d += (vn - v).abs();
                edges += 1;
                cov += (v - mean) * (vn - mean);
                h_pairs += 1;
            }
            if r + 1 < rows {
                let vn = vals[base + cols + c];
                tot_d += (vn - v).abs();
                edges += 1;
            }
        }
    }
    if edges == 0 {
        return None;
    }
    let mdsd = (tot_d / edges as f64) / sd;
    let ac = if h_pairs > 0 && var > 1e-9 {
        (cov / h_pairs as f64) / var
    } else {
        0.0
    };
    if mdsd.is_finite() && mdsd < 0.65 && ac.is_finite() && ac >= 0.25 {
        Some((false, ac, mdsd, label))
    } else {
        None
    }
}

/// Bridges SuperH Denso pointer descriptors (`u16_be`, `u8`, `i8`, `i16_be`, and `f32_be` tables).
pub(super) fn scan_denso_sh_descriptors_v2(
    rom: &[u8],
    opts: &BlindV2Options,
) -> Vec<BlindV2Candidate> {
    let len = rom.len();
    if !(65_536..=8_500_000).contains(&len) {
        return Vec::new();
    }

    const DESC_TILE: usize = 128 * 1024;
    let max_off = len.saturating_sub(15);
    let desc_tiles: Vec<(usize, usize)> = (0..max_off)
        .step_by(DESC_TILE)
        .map(|s| (s, (s + DESC_TILE).min(max_off)))
        .collect();

    let mut out: Vec<BlindV2Candidate> = desc_tiles
        .par_iter()
        .flat_map_iter(|&(t_start, t_end)| {
            let mut local = Vec::new();
            let mut off = (t_start + 3) & !3;
            while off < t_end {
                let sx = u16::from_be_bytes([rom[off], rom[off + 1]]) as usize;
                let sy = u16::from_be_bytes([rom[off + 2], rom[off + 3]]) as usize;
                if (2..=64).contains(&sx) && (2..=64).contains(&sy) && sx * sy >= 12 {
                    let px = read_u32(rom, off + 4, false).unwrap_or(0) as usize;
                    let py = read_u32(rom, off + 8, false).unwrap_or(0) as usize;
                    let pz = read_u32(rom, off + 12, false).unwrap_or(0) as usize;
                    if px >= 0x400
                        && py >= 0x400
                        && pz >= 0x400
                        && px != py
                        && py != pz
                        && px != pz
                        && px < len
                        && py < len
                        && pz < len
                    {
                        let mut matched_u16 = false;
                        {
                            if let (Some(x_ax), Some(y_ax)) = (
                                read_monotonic_u16_axis(rom, px, sx, false),
                                read_monotonic_u16_axis(rom, py, sy, false),
                            ) {
                                let tries = if opts.include_8bit {
                                    [(2usize, false), (2, true), (1, false)].as_slice()
                                } else {
                                    [(2usize, false), (2, true)].as_slice()
                                };
                                for &(eb, is_signed) in tries {
                                    if let Some(decoded) = try_decode_z_surface(
                                        rom,
                                        ZSurfaceSpec {
                                            offset: pz,
                                            rows: sy,
                                            cols: sx,
                                            elem_bytes: eb,
                                            le: false,
                                            is_signed,
                                            is_float: false,
                                        },
                                    ) {
                                        let DecodedZSurface { ac, mdsd, label } = decoded;
                                        let score = composite_quality_score(&ScoreInputs {
                                            rows: sy,
                                            cols: sx,
                                            z_address: pz,
                                            smoothness: mdsd,
                                            confidence_score: (1.0 - mdsd.min(0.9)) * ac,
                                            has_x_axis: true,
                                            has_y_axis: true,
                                            axes_contiguous: false,
                                            first_row_is_flat: false,
                                        }) + 0.06;
                                        local.push(BlindV2Candidate {
                                            address: pz,
                                            rows: sy,
                                            cols: sx,
                                            elem_bytes: eb,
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
                                            detection_source: format!("denso_sh_descriptor({label})"),
                                            diagnostics: Default::default(),
                                        });
                                        matched_u16 = true;
                                        break;
                                    }
                                }
                            }
                        }

                        if !matched_u16
                            && opts.include_32bit
                            && (3..=48).contains(&sx)
                            && sx * sy >= 12
                            && px.is_multiple_of(4)
                            && py.is_multiple_of(4)
                        {
                            match rom.get(off + 16).copied() {
                                Some(t @ (0x00 | 0x04 | 0x08 | 0x0C | 0x10)) => {
                                    let type_info = match t {
                                        0x04 => opts.include_8bit.then_some((1usize, false, false, "u8")),
                                        0x08 => Some((2usize, false, false, "u16_be")),
                                        0x0C => opts.include_8bit.then_some((1usize, true, false, "i8")),
                                        0x10 => Some((2usize, true, false, "i16_be")),
                                        _ => Some((4usize, false, true, "f32_be")),
                                    };
                                    if let Some((eb, is_signed, is_float, label)) = type_info {
                                        let cells = sy * sx;
                                        let byte_len = cells * eb;
                                        if (eb == 1 || pz.is_multiple_of(eb))
                                            && pz.checked_add(byte_len).is_some_and(|e| e <= len)
                                            && !rom[pz..pz + byte_len].iter().all(|&b| b == 0xFF)
                                        {
                                            if let (Some(x_ax), Some(y_ax)) = (
                                                read_monotonic_f32_axis(rom, px, sx, false),
                                                read_monotonic_f32_axis(rom, py, sy, false),
                                            ) {
                                                let mut flat = Vec::with_capacity(cells);
                                                let mut valid = true;
                                                for k in 0..cells {
                                                    let o = pz + k * eb;
                                                    let v = if is_float {
                                                        let Some(fv) = read_f32(rom, o, false) else {
                                                            valid = false;
                                                            break;
                                                        };
                                                        if !F32PrefixIndex::is_valid_cal_float(fv) {
                                                            valid = false;
                                                            break;
                                                        }
                                                        fv as f64
                                                    } else if eb == 2 && is_signed {
                                                        i16::from_be_bytes([rom[o], rom[o + 1]]) as f64
                                                    } else if eb == 2 {
                                                        read_u16(rom, o, false).unwrap_or(0) as f64
                                                    } else if is_signed {
                                                        (rom[o] as i8) as f64
                                                    } else {
                                                        rom[o] as f64
                                                    };
                                                    flat.push(v);
                                                }
                                                if valid {
                                                    let n = cells as f64;
                                                    let mean = flat.iter().sum::<f64>() / n;
                                                    let sd = (flat
                                                        .iter()
                                                        .map(|v| (v - mean) * (v - mean))
                                                        .sum::<f64>()
                                                        / n)
                                                        .sqrt();
                                                    let mdsd = if !sd.is_finite() || sd < 1e-9 {
                                                        0.0
                                                    } else {
                                                        let mut tot_d = 0.0f64;
                                                        for r in 0..sy {
                                                            let b = r * sx;
                                                            for c in 0..sx - 1 {
                                                                tot_d += (flat[b + c + 1] - flat[b + c]).abs();
                                                            }
                                                        }
                                                        for r in 0..sy - 1 {
                                                            let b = r * sx;
                                                            let nxt = b + sx;
                                                            for c in 0..sx {
                                                                tot_d += (flat[nxt + c] - flat[b + c]).abs();
                                                            }
                                                        }
                                                        let edges = (sy * (sx - 1) + (sy - 1) * sx) as f64;
                                                        ((tot_d / edges) / sd).min(1.0)
                                                    };
                                                    let score = composite_quality_score(&ScoreInputs {
                                                        rows: sy,
                                                        cols: sx,
                                                        z_address: pz,
                                                        smoothness: mdsd,
                                                        confidence_score: (1.0 - mdsd.min(0.9)) * 0.95,
                                                        has_x_axis: true,
                                                        has_y_axis: true,
                                                        axes_contiguous: false,
                                                        first_row_is_flat: false,
                                                    }) + 0.25;
                                                    local.push(BlindV2Candidate {
                                                        address: pz,
                                                        rows: sy,
                                                        cols: sx,
                                                        elem_bytes: eb,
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
                                                        detection_source: format!("denso_sh_descriptor({label})"),
                                                        diagnostics: Default::default(),
                                                    });
                                                }
                                            }
                                        }
                                    }
                                }
                                _ => {
                                    if pz.is_multiple_of(4) {
                                        if let (Some(x_ax), Some(y_ax)) = (
                                            read_monotonic_f32_axis(rom, px, sx, false),
                                            read_monotonic_f32_axis(rom, py, sy, false),
                                        ) {
                                        if let Some(decoded) = try_decode_z_surface(
                                            rom,
                                            ZSurfaceSpec {
                                                offset: pz,
                                                rows: sy,
                                                cols: sx,
                                                elem_bytes: 4,
                                                le: false,
                                                is_signed: false,
                                                is_float: true,
                                            },
                                        ) {
                                            let DecodedZSurface { ac, mdsd, label } = decoded;
                                            let score = composite_quality_score(&ScoreInputs {
                                                rows: sy,
                                                cols: sx,
                                                z_address: pz,
                                                smoothness: mdsd,
                                                confidence_score: (1.0 - mdsd.min(0.9)) * ac,
                                                has_x_axis: true,
                                                has_y_axis: true,
                                                axes_contiguous: false,
                                                first_row_is_flat: false,
                                            }) + 0.06;
                                            local.push(BlindV2Candidate {
                                                address: pz,
                                                rows: sy,
                                                cols: sx,
                                                elem_bytes: 4,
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
                                                detection_source: format!("denso_sh_descriptor({label})"),
                                                diagnostics: Default::default(),
                                            });
                                        }
                                    }
                                    }
                                }
                            }
                        }
                    }
                }
                off += 4;
            }
            // Also scan Denso SuperH 20-byte byte-header 2D descriptors:
            // [00 00 00 00] [tb: u8] [cols: u8] [rows: u8] [00] [px: u32_be] [py: u32_be] [pz: u32_be]
            let mut off2 = (t_start + 3) & !3;
            while off2 + 20 <= len && off2 < t_end {
                if rom[off2..off2 + 4] == [0, 0, 0, 0] && rom[off2 + 7] == 0 {
                    let tb = rom[off2 + 4];
                    let cols = rom[off2 + 5] as usize;
                    let rows = rom[off2 + 6] as usize;
                    let valid_tb = matches!(tb, 0x15 | 0x16 | 0x19 | 0x1A | 0x25 | 0x26 | 0x29 | 0x2A);
                    if valid_tb && (2..=64).contains(&cols) && (2..=64).contains(&rows) && cols * rows >= 8 {
                        let x_eb = if (tb & 0x0C) == 0x04 { 1 } else { 2 };
                        let y_eb = if (tb & 0x30) == 0x10 { 1 } else { 2 };
                        let z_eb = if (tb & 0x03) == 1 { 1 } else { 2 };
                        if z_eb > 1 || opts.include_8bit {
                            let px = read_u32(rom, off2 + 8, false).unwrap_or(0) as usize;
                            let py = read_u32(rom, off2 + 12, false).unwrap_or(0) as usize;
                            let pz = read_u32(rom, off2 + 16, false).unwrap_or(0) as usize;
                            let aligned = (x_eb == 1 || px.is_multiple_of(2))
                                && (y_eb == 1 || py.is_multiple_of(2))
                                && (z_eb == 1 || pz.is_multiple_of(2));
                            let expected_ax_span = cols * x_eb + rows * y_eb + 16;
                            if aligned
                                && px >= 0x400
                                && px < py
                                && py < pz
                                && pz.checked_add(rows * cols * z_eb).is_some_and(|e| e <= len)
                                && (pz - px) <= expected_ax_span
                            {
                                if let (Some(x_ax), Some(y_ax)) = (
                                    decode_denso_byte_hdr_axis(rom, px, cols, x_eb),
                                    decode_denso_byte_hdr_axis(rom, py, rows, y_eb),
                                ) {
                                    if let Some((is_flat, ac, mdsd, label)) =
                                        eval_denso_byte_hdr_2d_z(rom, pz, rows, cols, z_eb)
                                    {
                                        let score = if is_flat {
                                            0.01
                                        } else {
                                            composite_quality_score(&ScoreInputs {
                                                rows,
                                                cols,
                                                z_address: pz,
                                                smoothness: mdsd,
                                                confidence_score: (1.0 - mdsd.min(0.9)) * ac.max(0.5),
                                                has_x_axis: true,
                                                has_y_axis: true,
                                                axes_contiguous: true,
                                                first_row_is_flat: false,
                                            }) + 0.06
                                        };
                                        local.push(BlindV2Candidate {
                                            address: pz,
                                            rows,
                                            cols,
                                            elem_bytes: z_eb,
                                            little_endian: false,
                                            dtype_label: label.to_string(),
                                            is_curve: false,
                                            is_flat,
                                            x_axis: Some(x_ax),
                                            y_axis: Some(y_ax),
                                            smoothness: mdsd,
                                            p23: None,
                                            quality_score: score,
                                            status: DiscoveryStatus::StructurallySupported,
                                            detection_source: format!("denso_sh_descriptor({label})"),
                                            diagnostics: Default::default(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
                off2 += 4;
            }
            local
        })
        .collect();

    out.sort_by(|a, b| {
        a.address
            .cmp(&b.address)
            .then(b.rows.cmp(&a.rows))
            .then(b.cols.cmp(&a.cols))
            .then(a.elem_bytes.cmp(&b.elem_bytes))
            .then_with(|| a.dtype_label.cmp(&b.dtype_label))
    });
    out
}

/// Scans SuperH Denso 1-D curve pointer descriptors `[len:u16_be][flags:u16_be][px:u32_be][pz:u32_be]`
/// where `px` references a monotonic `f32_be` axis and `pz` stores unoccupied `f32_be`, `u8`, `i8`, `u16_be`, or `i16_be` values.
pub(super) fn scan_denso_sh_curves_v2(
    rom: &[u8],
    include_8bit: bool,
    occupied: &mut [bool],
) -> Vec<BlindV2Candidate> {
    let len = rom.len();
    if !(65_536..=8_500_000).contains(&len) {
        return Vec::new();
    }

    const DESC_TILE: usize = 128 * 1024;
    let max_off = len.saturating_sub(11);
    let desc_tiles: Vec<(usize, usize)> = (0..max_off)
        .step_by(DESC_TILE)
        .map(|s| (s, (s + DESC_TILE).min(max_off)))
        .collect();

    let mut raw_hits: Vec<BlindV2Candidate> = desc_tiles
        .par_iter()
        .flat_map_iter(|&(t_start, t_end)| {
            let mut local = Vec::new();
            let mut off = (t_start + 3) & !3;
            while off < t_end {
                let pts = u16::from_be_bytes([rom[off], rom[off + 1]]) as usize;
                let flags = u16::from_be_bytes([rom[off + 2], rom[off + 3]]);
                if (4..=64).contains(&pts)
                    && (flags == 0
                        || flags == 0x0400
                        || flags == 0x0800
                        || flags == 0x0C00
                        || flags == 0x1000
                        || flags <= 2)
                {
                    let px = read_u32(rom, off + 4, false).unwrap_or(0) as usize;
                    let pz = read_u32(rom, off + 8, false).unwrap_or(0) as usize;
                    let mut matched_f32_ax = false;

                    if (flags & 0xFF) == 0 && px != 0 && pz != 0 && px != pz && px.is_multiple_of(4) && px < len {
                        let type_spec = match flags >> 8 {
                            0x00 => Some((4usize, false, true, "f32_be")),
                            0x04 if include_8bit => Some((1usize, false, false, "u8")),
                            0x08 => Some((2usize, false, false, "u16_be")),
                            0x0C if include_8bit => Some((1usize, true, false, "i8")),
                            0x10 => Some((2usize, true, false, "i16_be")),
                            _ => None,
                        };
                        if let Some((eb, is_signed, is_float, label)) = type_spec {
                            let span = pts * eb;
                            if (eb == 1 || pz.is_multiple_of(eb))
                                && pz.checked_add(span).is_some_and(|e| e <= occupied.len() && e <= len)
                                && !occupied[pz..pz + span].iter().any(|&b| b)
                                && !rom[pz..pz + span].iter().all(|&b| b == 0xFF)
                            {
                                if let Some(x_ax) = read_monotonic_f32_axis(rom, px, pts, false) {
                                    let mut vals = Vec::with_capacity(pts);
                                    let mut ok = true;
                                    for k in 0..pts {
                                        let o = pz + k * eb;
                                        let v = if is_float {
                                            let Some(fv) = read_f32(rom, o, false) else {
                                                ok = false;
                                                break;
                                            };
                                            if !F32PrefixIndex::is_valid_cal_float(fv) {
                                                ok = false;
                                                break;
                                            }
                                            fv as f64
                                        } else if eb == 2 && is_signed {
                                            i16::from_be_bytes([rom[o], rom[o + 1]]) as f64
                                        } else if eb == 2 {
                                            read_u16(rom, o, false).unwrap_or(0) as f64
                                        } else if is_signed {
                                            (rom[o] as i8) as f64
                                        } else {
                                            rom[o] as f64
                                        };
                                        vals.push(v);
                                    }
                                    if ok {
                                        let n = pts as f64;
                                        let mean = vals.iter().sum::<f64>() / n;
                                        let var = vals.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n;
                                        let sd = var.sqrt();
                                        let is_flat = !sd.is_finite() || sd < 1e-9;
                                        let smooth = if is_flat {
                                            1.0
                                        } else {
                                            let delta_sum: f64 = vals.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
                                            (delta_sum / (pts - 1) as f64) / sd
                                        };
                                        local.push(BlindV2Candidate {
                                            address: pz,
                                            rows: 1,
                                            cols: pts,
                                            elem_bytes: eb,
                                            little_endian: false,
                                            dtype_label: label.to_string(),
                                            is_curve: true,
                                            is_flat,
                                            x_axis: Some(x_ax),
                                            y_axis: None,
                                            smoothness: smooth,
                                            p23: None,
                                            quality_score: if is_flat {
                                                0.01
                                            } else {
                                                (pts as f64).sqrt() / (smooth + 0.05) + 10.0
                                            },
                                            status: DiscoveryStatus::StructurallySupported,
                                            detection_source: format!("denso_sh_curve_descriptor({label})"),
                                            diagnostics: Default::default(),
                                        });
                                        matched_f32_ax = true;
                                    }
                                }
                            }
                        }
                    }

                    if !matched_f32_ax && px != 0 && pz != 0 && px != pz && px.is_multiple_of(2) && px < len {
                        if let Some(x_ax) = read_monotonic_u16_axis(rom, px, pts, false) {
                            let z_tries: &[(usize, &str)] = match flags {
                                0x0400 if include_8bit => &[(1, "u8")],
                                0x0400 => &[],
                                0x0800 => &[(2, "u16_be")],
                                _ if include_8bit => &[(2, "u16_be"), (1, "u8")],
                                _ => &[(2, "u16_be")],
                            };
                            for &(eb, label) in z_tries {
                                let span = pts * eb;
                                if (eb == 1 || pz.is_multiple_of(eb))
                                    && pz.checked_add(span).is_some_and(|e| e <= occupied.len() && e <= len)
                                    && !occupied[pz..pz + span].iter().any(|&b| b)
                                {
                                    let mut vals = Vec::with_capacity(pts);
                                    for k in 0..pts {
                                        let o = pz + k * eb;
                                        vals.push(if eb == 2 {
                                            read_u16(rom, o, false).unwrap_or(0) as f64
                                        } else {
                                            rom[o] as f64
                                        });
                                    }
                                    let turns = count_turning_points(&vals);
                                    if passes_anchored_curve_gates(&vals, eb, false, turns) {
                                        let n = pts as f64;
                                        let mean = vals.iter().sum::<f64>() / n;
                                        let sd = (vals.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n).sqrt();
                                        let smooth = if sd > 1e-9 {
                                            let ds: f64 = vals.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
                                            (ds / (pts - 1) as f64) / sd
                                        } else {
                                            0.0
                                        };
                                        local.push(BlindV2Candidate {
                                            address: pz,
                                            rows: 1,
                                            cols: pts,
                                            elem_bytes: eb,
                                            little_endian: false,
                                            dtype_label: label.to_string(),
                                            is_curve: true,
                                            is_flat: false,
                                            x_axis: Some(x_ax),
                                            y_axis: None,
                                            smoothness: smooth,
                                            p23: None,
                                            quality_score: (pts as f64).sqrt() / (smooth + 0.05) + 10.0,
                                            status: DiscoveryStatus::StructurallySupported,
                                            detection_source: format!("denso_sh_curve_descriptor({label})"),
                                            diagnostics: Default::default(),
                                        });
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                off += 4;
            }
            // Also scan Denso SuperH 16-byte byte-header 1D descriptors:
            // [00 00 00 00] [tb: u8] [pts: u8] [00 00] [px: u32_be] [pz: u32_be]
            let mut off1 = (t_start + 3) & !3;
            while off1 + 16 <= len && off1 < t_end {
                if rom[off1..off1 + 4] == [0, 0, 0, 0] && rom[off1 + 6] == 0 && rom[off1 + 7] == 0 {
                    let tb = rom[off1 + 4];
                    let pts = rom[off1 + 5] as usize;
                    let valid_tb = matches!(tb, 0x05 | 0x06 | 0x09 | 0x0A);
                    if valid_tb && (4..=64).contains(&pts) {
                        let x_eb = if (tb & 0x0C) == 0x04 { 1 } else { 2 };
                        let z_eb = if (tb & 0x03) == 1 { 1 } else { 2 };
                        if z_eb > 1 || include_8bit {
                            let px = read_u32(rom, off1 + 8, false).unwrap_or(0) as usize;
                            let pz = read_u32(rom, off1 + 12, false).unwrap_or(0) as usize;
                            let aligned = (x_eb == 1 || px.is_multiple_of(2))
                                && (z_eb == 1 || pz.is_multiple_of(2));
                            let span = pts * z_eb;
                            if aligned
                                && px >= 0x400
                                && pz > px
                                && (pz - px) <= pts * x_eb + 16
                                && pz.checked_add(span).is_some_and(|e| e <= len && e <= occupied.len())
                                && !occupied[pz..pz + span].iter().any(|&b| b)
                                && !rom[pz..pz + span].iter().all(|&b| b == 0xFF)
                            {
                                if let Some(x_ax) = decode_denso_byte_hdr_axis(rom, px, pts, x_eb) {
                                    let mut vals = Vec::with_capacity(pts);
                                    for k in 0..pts {
                                        let o = pz + k * z_eb;
                                        vals.push(if z_eb == 2 {
                                            read_u16(rom, o, false).unwrap_or(0) as f64
                                        } else {
                                            rom[o] as f64
                                        });
                                    }
                                    let nf = pts as f64;
                                    let mean = vals.iter().sum::<f64>() / nf;
                                    let sd = (vals.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / nf).sqrt();
                                    let is_flat = !sd.is_finite() || sd < 1e-9;
                                    let smooth = if is_flat {
                                        0.0
                                    } else {
                                        let ds: f64 = vals.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
                                        (ds / (pts - 1) as f64) / sd
                                    };
                                    let turns = count_turning_points(&vals);
                                    let label = if z_eb == 1 { "u8" } else { "u16_be" };
                                    if is_flat || passes_anchored_curve_gates(&vals, z_eb, false, turns) || smooth < 0.72 {
                                        local.push(BlindV2Candidate {
                                            address: pz,
                                            rows: 1,
                                            cols: pts,
                                            elem_bytes: z_eb,
                                            little_endian: false,
                                            dtype_label: label.to_string(),
                                            is_curve: true,
                                            is_flat,
                                            x_axis: Some(x_ax),
                                            y_axis: None,
                                            smoothness: smooth,
                                            p23: None,
                                            quality_score: if is_flat {
                                                0.01
                                            } else {
                                                (pts as f64).sqrt() / (smooth + 0.05) + 10.0
                                            },
                                            status: DiscoveryStatus::StructurallySupported,
                                            detection_source: format!("denso_sh_curve_descriptor({label})"),
                                            diagnostics: Default::default(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
                off1 += 4;
            }
            local
        })
        .collect();

    raw_hits.sort_by(|a, b| {
        b.quality_score
            .total_cmp(&a.quality_score)
            .then(a.address.cmp(&b.address))
            .then(a.elem_bytes.cmp(&b.elem_bytes))
    });

    let mut accepted = Vec::new();
    for cand in raw_hits {
        let s = cand.address;
        let e = s + cand.cols * cand.elem_bytes;
        if !occupied[s..e].iter().any(|&b| b) {
            occupied[s..e].fill(true);
            accepted.push(cand);
        }
    }
    accepted
}

/// Scans `f32_le` and `f32_be` 1-D calibration curves within kept ranges without hitting `occupied`.
pub(super) fn scan_f32_curves_in_ranges(
    rom: &[u8],
    kept_ranges: &[(usize, usize)],
    occupied: &mut [bool],
) -> Vec<BlindV2Candidate> {
    const MIN_PTS: usize = 8;
    const MAX_PTS: usize = 36;
    const TILE_BYTES: usize = 256 * 1024;
    const HALO_BYTES: usize = MAX_PTS * 4;

    let mut jobs: Vec<(bool, usize, usize, usize)> = Vec::new();
    for le in [true, false] {
        for &(r_start, r_end) in kept_ranges {
            if r_end.saturating_sub(r_start) <= TILE_BYTES + HALO_BYTES {
                jobs.push((le, r_start, r_end, r_end));
            } else {
                let mut cur = r_start;
                while cur < r_end {
                    let main_end = (cur + TILE_BYTES).min(r_end);
                    let scan_end = (main_end + HALO_BYTES).min(r_end);
                    jobs.push((le, cur, main_end, scan_end));
                    cur = main_end;
                }
            }
        }
    }

    let mut raw_hits: Vec<BlindV2Candidate> = jobs
        .par_iter()
        .flat_map_iter(|&(le, r_start, main_end, r_end)| {
            let mut local = Vec::new();
            let start = (r_start + 3) & !3;
            let cells = r_end.saturating_sub(start) / 4;
            let main_cells = main_end.saturating_sub(start) / 4;
            if cells < MIN_PTS || main_cells == 0 {
                return local;
            }
            let idx = F32PrefixIndex::build_from_rom(rom, start, r_end, le);
            if idx.max_valid_run() < MIN_PTS {
                return local;
            }
            let label = if le { "f32_le" } else { "f32_be" };
            let last_start = cells.saturating_sub(MIN_PTS);
            let max_start = if main_end < r_end {
                last_start.min(main_cells.saturating_sub(1))
            } else {
                last_start
            };

            let mut c = 0usize;
            while c <= max_start {
                if let Some(jump) = idx.next_valid_start(c, MIN_PTS) {
                    c = jump;
                    continue;
                }
                let byte_min_start = start + c * 4;
                if occupied[byte_min_start..byte_min_start + MIN_PTS * 4].iter().any(|&b| b) {
                    c += 1;
                    continue;
                }

                // Extend maximal contiguous smooth run first (zero allocations), then run Bartels/VN gates once.
                let max_end = cells.min(c + MAX_PTS);
                let mut best_smooth_end = 0usize;
                let mut best_smooth = f64::INFINITY;
                let mut prev_v = idx.vals[c] as f64;
                let mut delta_sum = 0.0f64;

                let mut end = c + 1;
                while end <= max_end {
                    let cur = idx.vals[end - 1];
                    if !F32PrefixIndex::is_valid_cal_float(cur)
                        || occupied[start + (end - 1) * 4..start + end * 4].iter().any(|&b| b)
                    {
                        break;
                    }
                    let cf = cur as f64;
                    if end > c + 1 {
                        delta_sum += (cf - prev_v).abs();
                        prev_v = cf;
                    }
                    let pts = end - c;
                    if pts >= MIN_PTS {
                        let (_mean, sd) = idx.approx_mean_sd(c, pts);
                        if sd >= 0.01 {
                            let smooth = (delta_sum / (pts - 1) as f64) / sd;
                            if smooth.is_finite() && smooth < 0.35 {
                                best_smooth_end = end;
                                best_smooth = smooth;
                            }
                        }
                    }
                    end += 1;
                }

                let mut best_pts = 0usize;
                if best_smooth_end >= c + MIN_PTS {
                    let vals: Vec<f64> = idx.vals[c..best_smooth_end]
                        .iter()
                        .map(|&v| v as f64)
                        .collect();
                    let turns = count_turning_points(&vals);
                    if passes_statistical_curve_gates(&vals, 4, turns) {
                        best_pts = best_smooth_end - c;
                    }
                }

                if best_pts >= MIN_PTS {
                    let c_start = start + c * 4;
                    local.push(BlindV2Candidate {
                        address: c_start,
                        rows: 1,
                        cols: best_pts,
                        elem_bytes: 4,
                        little_endian: le,
                        dtype_label: label.to_string(),
                        is_curve: true,
                        is_flat: false,
                        x_axis: None,
                        y_axis: None,
                        smoothness: best_smooth,
                        p23: None,
                        quality_score: (best_pts as f64) / (best_smooth + 0.05),
                        status: DiscoveryStatus::Discovered,
                        detection_source: format!("curve_scan_f32_v2({label})"),
                        diagnostics: Default::default(),
                    });
                    c += best_pts;
                } else {
                    c += 1;
                }
            }
            local
        })
        .collect();

    raw_hits.sort_by(|a, b| {
        (!a.little_endian)
            .cmp(&(!b.little_endian))
            .then(a.address.cmp(&b.address))
            .then(b.cols.cmp(&a.cols))
    });

    let mut out = Vec::new();
    for cand in raw_hits {
        let s = cand.address;
        let e = s + cand.cols * 4;
        if e <= occupied.len() && !occupied[s..e].iter().any(|&b| b) {
            occupied[s..e].fill(true);
            out.push(cand);
        }
    }
    out
}


#[path = "scan_oem_denso_rh850.rs"]
mod rh850;
pub(super) use rh850::{scan_denso_rh850_le_curves_v2, scan_denso_rh850_le_descriptors_v2};
