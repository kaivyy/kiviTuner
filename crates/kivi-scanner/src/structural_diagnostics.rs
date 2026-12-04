//! Structural layout, axis spacing/provenance, and datatype ambiguity diagnostics (Phase 2).
//!
//! Keeps layout/axis/datatype structural uncertainty separated from downstream semantic
//! rulepack classification and ECU/MCU identity evidence so `confidence_provenance` and
//! `map_confirmation` never overstate weak or ambiguous blind detections.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Competing structural 2-D memory layout hypothesis for a discovered table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutHypothesis {
    pub rows: usize,
    pub cols: usize,
    pub is_column_major: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    pub smoothness_mdsd: f64,
    pub autocorrelation: f64,
    pub score: f64,
    pub rationale: String,
}

/// Competing cell datatype / endianness / signedness interpretation over the same byte span.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DtypeHypothesis {
    pub dtype_label: String,
    pub elem_bytes: usize,
    pub little_endian: bool,
    pub is_signed: bool,
    pub is_float: bool,
    pub smoothness_mdsd: f64,
    pub autocorrelation: f64,
    pub packed_bitfield_score: f64,
    pub score: f64,
    pub rationale: String,
}

/// Breakpoint spacing regularity classification for discovered calibration axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AxisSpacingKind {
    #[default]
    Unknown,
    Uniform,
    ProgressiveNonUniform,
    PiecewiseStepAnomaly,
}

/// Epistemic source of an axis unit/equation label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AxisUnitProvenance {
    #[default]
    None,
    StructuralDescriptor,
    HeuristicRangeEstimate,
    RulepackInferred,
}

/// Diagnostic evidence and reuse telemetry for an attached axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AxisDiagnostics {
    pub address: usize,
    pub points: usize,
    pub spacing_kind: AxisSpacingKind,
    pub linearity: f64,
    pub unit_provenance: AxisUnitProvenance,
    pub shared_ref_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Result of classifying a candidate axis breakpoint vector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisSpacingAnalysis {
    pub spacing_kind: AxisSpacingKind,
    pub linearity: f64,
    pub mean_step: f64,
    pub min_step: f64,
    pub max_step: f64,
    pub is_coincidental_counter: bool,
    pub has_isolated_cliff: bool,
}

/// Combined P2-01 (layout), P2-02 (axis), and P2-03 (datatype) diagnostics for a blind candidate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BlindStructureDiagnostics {
    pub is_column_major: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    pub layout_ambiguous: bool,
    pub dtype_ambiguous: bool,
    pub endianness_ambiguous: bool,
    pub signedness_ambiguous: bool,
    pub packed_bitfield_suspected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compound_split_col: Option<usize>,
    pub partial_or_truncated: bool,
    pub has_high_erasure_fraction: bool,
    pub alignment_valid: bool,
    pub scaling_is_heuristic: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub structural_warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layout_hypotheses: Vec<LayoutHypothesis>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dtype_hypotheses: Vec<DtypeHypothesis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_diag: Option<AxisDiagnostics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis_diag: Option<AxisDiagnostics>,
}

#[derive(Debug, Clone, Copy)]
struct SurfaceMetrics {
    mdsd: f64,
    ac: f64,
    byte_shifted_penalty: f64,
    erased_fraction: f64,
    valid: bool,
}

/// Evaluates whether a monotonic breakpoint sequence is uniform, smoothly progressive
/// non-uniform (common in ECU RPM/TPS/load axes), or a coincidental concatenated jump/counter.
pub fn analyze_axis_spacing(
    values: &[f64],
    elem_bytes: usize,
    is_signed: bool,
) -> AxisSpacingAnalysis {
    if values.len() < 2 || values.iter().any(|v| !v.is_finite()) {
        return AxisSpacingAnalysis {
            spacing_kind: AxisSpacingKind::Unknown,
            linearity: 0.0,
            mean_step: 0.0,
            min_step: 0.0,
            max_step: 0.0,
            is_coincidental_counter: false,
            has_isolated_cliff: false,
        };
    }

    let mut steps = Vec::with_capacity(values.len() - 1);
    let mut sum = 0.0f64;
    let mut min_s = f64::MAX;
    let mut max_s = f64::MIN;
    let mut flat_count = 0usize;
    for w in values.windows(2) {
        let s = (w[1] - w[0]).abs();
        steps.push(s);
        sum += s;
        if s < min_s {
            min_s = s;
        }
        if s > max_s {
            max_s = s;
        }
        if s < 1e-9 {
            flat_count += 1;
        }
    }

    let mean_step = sum / steps.len() as f64;
    if mean_step <= 1e-9 {
        return AxisSpacingAnalysis {
            spacing_kind: AxisSpacingKind::Unknown,
            linearity: 0.0,
            mean_step: 0.0,
            min_step: 0.0,
            max_step: 0.0,
            is_coincidental_counter: false,
            has_isolated_cliff: false,
        };
    }

    let linearity = (1.0 - (max_s - min_s) / (mean_step * 4.0)).clamp(0.0, 1.0);

    let mut sorted_nonzero: Vec<f64> = steps.iter().copied().filter(|&s| s > 1e-9).collect();
    sorted_nonzero.sort_by(|a, b| a.total_cmp(b));
    let med_step = if sorted_nonzero.is_empty() {
        mean_step
    } else {
        sorted_nonzero[sorted_nonzero.len() / 2]
    };

    // Detect isolated cliff transitions (> 3.8x median AND sudden neighbor jump > 4.2x)
    // that split two unrelated adjacent arrays vs gradual monotonic ECU scaling (2x..2.5x per decade).
    let mut jump_anomalies = 0usize;
    for i in 0..steps.len() {
        let s = steps[i].max(1e-9);
        let prev = if i > 0 { Some(steps[i - 1].max(1e-9)) } else { None };
        let next = if i + 1 < steps.len() {
            Some(steps[i + 1].max(1e-9))
        } else {
            None
        };
        let ratio_prev = prev.map(|p| (s / p).max(p / s)).unwrap_or(1.0);
        let ratio_next = next.map(|n| (s / n).max(n / s)).unwrap_or(1.0);
        let extreme_vs_med = med_step > 0.0 && (s > med_step * 4.2 || s * 4.2 < med_step);
        if (ratio_prev > 4.2 && ratio_next <= 2.2) || (extreme_vs_med && ratio_prev.max(ratio_next) > 3.5) {
            jump_anomalies += 1;
        }
    }

    let has_isolated_cliff = jump_anomalies > 0 && flat_count <= 1;

    let ratio_span = if min_s > 1e-9 {
        max_s / min_s
    } else {
        f64::INFINITY
    };

    let spacing_kind = if has_isolated_cliff {
        AxisSpacingKind::PiecewiseStepAnomaly
    } else if ratio_span <= 1.35 {
        AxisSpacingKind::Uniform
    } else {
        // Genuine ECU progressive breakpoints grow or compress smoothly without erratic spikes.
        let adj_ok = steps.windows(2).all(|w| {
            let a = w[0].max(1e-9);
            let b = w[1].max(1e-9);
            (a / b).max(b / a) <= 3.2
        });
        if adj_ok {
            AxisSpacingKind::ProgressiveNonUniform
        } else {
            AxisSpacingKind::PiecewiseStepAnomaly
        }
    };

    // Guard against sequential index counters (`0, 1, 2, ...`, `[4, 8, 12, 16]`) or ASCII ramps.
    let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let constant_step = ratio_span <= 1.01;
    let is_coincidental_counter = if !is_signed && constant_step {
        if elem_bytes == 1 {
            let is_ascii_seq = values.iter().all(|&v| (48.0..=122.0).contains(&v))
                && mean_step <= 1.05;
            let trivial_idx = lo < 8.0 && mean_step <= 1.05;
            is_ascii_seq || trivial_idx
        } else if (2..=4).contains(&elem_bytes) {
            (lo == 0.0 || (lo - mean_step).abs() <= 1e-6)
                && mean_step <= 2.05
                && hi <= values.len() as f64 * 2.5
        } else {
            false
        }
    } else {
        false
    };

    AxisSpacingAnalysis {
        spacing_kind,
        linearity,
        mean_step,
        min_step: min_s,
        max_step: max_s,
        is_coincidental_counter,
        has_isolated_cliff,
    }
}

/// Detects ASCII identifier/header banners (e.g. `"CALIBRATION_HDR_..."`) so 8-bit/16-bit
/// structural scanners and axis pools do not misinterpret metadata text as calibrations.
pub fn is_ascii_banner_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 8 {
        return false;
    }
    let mut upper_or_sep = 0usize;
    let mut upper_count = 0usize;
    let mut sep_or_digit = 0usize;
    for &b in bytes {
        if b.is_ascii_uppercase() {
            upper_or_sep += 1;
            upper_count += 1;
        } else if b.is_ascii_digit() || matches!(b, b'_' | b'-' | b' ') {
            upper_or_sep += 1;
            sep_or_digit += 1;
        } else if b.is_ascii_lowercase() {
            upper_or_sep += 1;
        }
    }
    upper_count >= 3 && sep_or_digit >= 1 && (upper_or_sep * 100) >= bytes.len() * 90
}

/// Detects raw monotonic byte index counters (`[0, 1, 2, ..., N]`) so 16-bit curve
/// scanners do not decode byte-counter padding as `u16_le` (`+0x0202` step) curves.
pub fn is_seq_byte_counter(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    let unit_steps = bytes
        .windows(2)
        .filter(|w| w[1] == w[0].wrapping_add(1) || w[0] == w[1].wrapping_add(1))
        .count();
    unit_steps * 10 >= (bytes.len() - 1) * 9
}

/// Scores `[0.0, 1.0]` likelihood that raw integer values represent bitfields / discrete flags
/// (e.g. DTC bitmasks or feature switches) rather than a continuous calibration surface.
pub fn assess_bitfield_or_flag_block(raw_u64: &[u64]) -> f64 {
    let n = raw_u64.len();
    if n < 12 {
        return 0.0;
    }
    let mut distinct = BTreeSet::new();
    let mut pow2_or_zero = 0usize;
    let mut max_val = 0u64;
    for &v in raw_u64 {
        distinct.insert(v);
        if v == 0 || v.is_power_of_two() {
            pow2_or_zero += 1;
        }
        if v > max_val {
            max_val = v;
        }
    }
    if distinct.len() <= 1 {
        return 0.0;
    }
    let pow2_frac = pow2_or_zero as f64 / n as f64;
    if distinct.len() <= 6 && pow2_frac >= 0.85 && max_val >= 4 {
        return 0.90;
    }
    if pow2_frac >= 0.85 && distinct.len() <= 17 && max_val >= 8 {
        return 0.80;
    }
    if pow2_frac >= 0.80 && distinct.len() <= 8 && max_val >= 16 {
        return 0.72;
    }
    0.0
}

fn read_cell(
    rom: &[u8],
    offset: usize,
    eb: usize,
    le: bool,
    is_signed: bool,
    is_float: bool,
) -> Option<(f64, u64, bool)> {
    let end = offset.checked_add(eb)?;
    if end > rom.len() {
        return None;
    }
    let bytes = &rom[offset..end];
    let all_ff = bytes.iter().all(|&b| b == 0xFF);
    match (eb, is_float, is_signed) {
        (1, false, false) => {
            let v = bytes[0];
            Some((v as f64, v as u64, all_ff))
        }
        (1, false, true) => {
            let v = bytes[0] as i8;
            Some((v as f64, bytes[0] as u64, all_ff))
        }
        (2, false, false) => {
            let arr = [bytes[0], bytes[1]];
            let v = if le {
                u16::from_le_bytes(arr)
            } else {
                u16::from_be_bytes(arr)
            };
            Some((v as f64, v as u64, all_ff))
        }
        (2, false, true) => {
            let arr = [bytes[0], bytes[1]];
            let v = if le {
                i16::from_le_bytes(arr)
            } else {
                i16::from_be_bytes(arr)
            };
            Some((v as f64, (v as u16) as u64, all_ff))
        }
        (4, true, _) => {
            let arr = [bytes[0], bytes[1], bytes[2], bytes[3]];
            let f = if le {
                f32::from_le_bytes(arr)
            } else {
                f32::from_be_bytes(arr)
            } as f64;
            if !f.is_finite() || f.abs() > 1e7 || (f != 0.0 && f.abs() < 1e-6) {
                None
            } else {
                let raw = if le {
                    u32::from_le_bytes(arr)
                } else {
                    u32::from_be_bytes(arr)
                };
                Some((f, raw as u64, all_ff))
            }
        }
        (4, false, false) => {
            let arr = [bytes[0], bytes[1], bytes[2], bytes[3]];
            let v = if le {
                u32::from_le_bytes(arr)
            } else {
                u32::from_be_bytes(arr)
            };
            Some((v as f64, v as u64, all_ff))
        }
        (4, false, true) => {
            let arr = [bytes[0], bytes[1], bytes[2], bytes[3]];
            let v = if le {
                i32::from_le_bytes(arr)
            } else {
                i32::from_be_bytes(arr)
            };
            Some((v as f64, (v as u32) as u64, all_ff))
        }
        _ => None,
    }
}

/// Computes the byte offset of cell `(r, c)`, honoring column-major layout and
/// major/minor bit strides when non-zero.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn cell_byte_offset(
    base_addr: usize,
    rows: usize,
    cols: usize,
    r: usize,
    c: usize,
    elem_bytes: usize,
    is_column_major: bool,
    major_stride_bits: i32,
    minor_stride_bits: i32,
) -> Option<usize> {
    if major_stride_bits > 0 || minor_stride_bits > 0 {
        let maj_b = if major_stride_bits > 0 {
            (major_stride_bits as usize) / 8
        } else if is_column_major {
            rows.checked_mul(elem_bytes)?
        } else {
            cols.checked_mul(elem_bytes)?
        };
        let min_b = if minor_stride_bits > 0 {
            (minor_stride_bits as usize) / 8
        } else {
            elem_bytes
        };
        let rel = if is_column_major {
            c.checked_mul(maj_b)?.checked_add(r.checked_mul(min_b)?)?
        } else {
            r.checked_mul(maj_b)?.checked_add(c.checked_mul(min_b)?)?
        };
        return base_addr.checked_add(rel);
    }
    let idx = if is_column_major {
        c.checked_mul(rows)?.checked_add(r)?
    } else {
        r.checked_mul(cols)?.checked_add(c)?
    };
    base_addr.checked_add(idx.checked_mul(elem_bytes)?)
}

/// Computes the exclusive bounding end byte offset covered by a surface,
/// honoring column-major order and non-zero major/minor bit strides.
#[allow(clippy::too_many_arguments)]
pub fn surface_bounding_end_offset(
    base_addr: usize,
    rows: usize,
    cols: usize,
    elem_bytes: usize,
    is_column_major: bool,
    major_stride_bits: i32,
    minor_stride_bits: i32,
) -> usize {
    let r = rows.max(1);
    let c = cols.max(1);
    let eb = elem_bytes.max(1);
    if major_stride_bits <= 0 && minor_stride_bits <= 0 {
        return base_addr.saturating_add(r.saturating_mul(c).saturating_mul(eb));
    }
    cell_byte_offset(
        base_addr,
        r,
        c,
        r - 1,
        c - 1,
        eb,
        is_column_major,
        major_stride_bits,
        minor_stride_bits,
    )
    .map_or_else(
        || base_addr.saturating_add(r.saturating_mul(c).saturating_mul(eb)),
        |last| last.saturating_add(eb),
    )
}

/// Marks every byte occupied by a (potentially strided) surface in `occupied`.
#[allow(clippy::too_many_arguments)]
pub fn mark_surface_occupied(
    occupied: &mut [bool],
    base_addr: usize,
    rows: usize,
    cols: usize,
    elem_bytes: usize,
    is_column_major: bool,
    major_stride_bits: i32,
    minor_stride_bits: i32,
) {
    let r_n = rows.max(1);
    let c_n = cols.max(1);
    let eb = elem_bytes.max(1);
    if major_stride_bits <= 0 && minor_stride_bits <= 0 {
        let s = base_addr.min(occupied.len());
        let e = base_addr
            .saturating_add(r_n.saturating_mul(c_n).saturating_mul(eb))
            .min(occupied.len());
        if s < e {
            occupied[s..e].fill(true);
        }
        return;
    }
    for r in 0..r_n {
        for c in 0..c_n {
            if let Some(off) = cell_byte_offset(
                base_addr,
                r_n,
                c_n,
                r,
                c,
                eb,
                is_column_major,
                major_stride_bits,
                minor_stride_bits,
            ) {
                let s = off.min(occupied.len());
                let e = off.saturating_add(eb).min(occupied.len());
                if s < e {
                    occupied[s..e].fill(true);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_surface(
    rom: &[u8],
    addr: usize,
    rows: usize,
    cols: usize,
    eb: usize,
    le: bool,
    is_signed: bool,
    is_float: bool,
    is_column_major: bool,
    major_stride_bits: i32,
    minor_stride_bits: i32,
) -> (SurfaceMetrics, Vec<u64>) {
    let n_cells = rows.saturating_mul(cols);
    if n_cells < 4 {
        return (
            SurfaceMetrics {
                mdsd: 1.0,
                ac: 0.0,
                byte_shifted_penalty: 0.0,
                erased_fraction: 0.0,
                valid: false,
            },
            Vec::new(),
        );
    }
    let mut vals = Vec::with_capacity(n_cells);
    let mut raws = Vec::with_capacity(n_cells);
    let mut ff_count = 0usize;
    let mut lsb_zero_count = 0usize;
    let mut non_zero_count = 0usize;

    for r in 0..rows {
        for c in 0..cols {
            let Some(off) = cell_byte_offset(
                addr,
                rows,
                cols,
                r,
                c,
                eb,
                is_column_major,
                major_stride_bits,
                minor_stride_bits,
            ) else {
                return (
                    SurfaceMetrics {
                        mdsd: 1.0,
                        ac: 0.0,
                        byte_shifted_penalty: 0.0,
                        erased_fraction: 0.0,
                        valid: false,
                    },
                    Vec::new(),
                );
            };
            let Some((v, raw, is_ff)) = read_cell(rom, off, eb, le, is_signed, is_float) else {
                return (
                    SurfaceMetrics {
                        mdsd: 1.0,
                        ac: 0.0,
                        byte_shifted_penalty: 0.0,
                        erased_fraction: 0.0,
                        valid: false,
                    },
                    Vec::new(),
                );
            };
            if is_ff {
                ff_count += 1;
            }
            if raw != 0 {
                non_zero_count += 1;
                if (raw & 0xFF) == 0 {
                    lsb_zero_count += 1;
                }
            }
            vals.push(v);
            raws.push(raw);
        }
    }

    let n = vals.len() as f64;
    let mean = vals.iter().sum::<f64>() / n;
    let var = vals.iter().map(|&v| (v - mean) * (v - mean)).sum::<f64>() / n;
    let erased_fraction = ff_count as f64 / n;
    if !var.is_finite() || var < 1e-6 {
        return (
            SurfaceMetrics {
                mdsd: 1.0,
                ac: 0.0,
                byte_shifted_penalty: 0.0,
                erased_fraction,
                valid: false,
            },
            raws,
        );
    }
    let sd = var.sqrt();

    let mut diff_sum = 0.0f64;
    let mut edges = 0usize;
    let mut cov_sum = 0.0f64;

    if rows == 1 || cols == 1 {
        for w in vals.windows(2) {
            diff_sum += (w[1] - w[0]).abs();
            cov_sum += (w[0] - mean) * (w[1] - mean);
            edges += 1;
        }
    } else {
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
    }

    if edges == 0 {
        return (
            SurfaceMetrics {
                mdsd: 1.0,
                ac: 0.0,
                byte_shifted_penalty: 0.0,
                erased_fraction,
                valid: false,
            },
            raws,
        );
    }

    let mdsd = ((diff_sum / edges as f64) / sd).min(2.0);
    let ac = (cov_sum / (edges as f64 * var)).clamp(-1.0, 1.0);

    // Byte-shifted endianness penalty: when >=90% non-zero 16/32-bit cells have low byte == 0
    // (typical when a big-endian 0x00xx calibration is misread as little-endian 0xxx00).
    let byte_shifted_penalty = if eb >= 2 && !is_float && non_zero_count >= 4 {
        let lsb_zero_frac = lsb_zero_count as f64 / non_zero_count as f64;
        if lsb_zero_frac >= 0.90 {
            0.35
        } else {
            0.0
        }
    } else {
        0.0
    };

    (
        SurfaceMetrics {
            mdsd,
            ac,
            byte_shifted_penalty,
            erased_fraction,
            valid: true,
        },
        raws,
    )
}

#[inline]
pub fn dtype_label_for(eb: usize, le: bool, is_signed: bool, is_float: bool) -> &'static str {
    match (eb, is_float, is_signed, le) {
        (1, false, true, _) => "i8",
        (1, false, false, _) => "u8",
        (2, false, true, true) => "i16_le",
        (2, false, true, false) => "i16_be",
        (2, false, false, true) => "u16_le",
        (2, false, false, false) => "u16_be",
        (4, true, _, true) => "f32_le",
        (4, true, _, false) => "f32_be",
        (4, false, true, true) => "i32_le",
        (4, false, true, false) => "i32_be",
        (4, false, false, true) => "u32_le",
        (4, false, false, false) => "u32_be",
        _ => "u16_le",
    }
}

/// Populates competing layout, datatype, endianness, signedness, alignment, bitfield,
/// and boundary-erasure diagnostics for a discovered candidate surface.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_surface_diagnostics(
    rom: &[u8],
    addr: usize,
    rows: usize,
    cols: usize,
    eb: usize,
    le: bool,
    is_signed: bool,
    is_float: bool,
    is_curve: bool,
    is_flat: bool,
    is_column_major: bool,
    major_stride_bits: i32,
    minor_stride_bits: i32,
) -> BlindStructureDiagnostics {
    let alignment_valid = eb <= 1 || addr.is_multiple_of(eb);
    let mut diag = BlindStructureDiagnostics {
        is_column_major,
        major_stride_bits,
        minor_stride_bits,
        alignment_valid,
        ..Default::default()
    };

    if !alignment_valid {
        diag.structural_warnings
            .push(format!("unaligned_natural_width_{eb}B@0x{addr:X}"));
    }

    let (primary_m, primary_raws) = eval_surface(
        rom,
        addr,
        rows,
        cols,
        eb,
        le,
        is_signed,
        is_float,
        is_column_major,
        major_stride_bits,
        minor_stride_bits,
    );

    if primary_m.erased_fraction >= 0.35 {
        diag.has_high_erasure_fraction = true;
        diag.structural_warnings
            .push(format!("high_erasure_fraction_{:.2}", primary_m.erased_fraction));
    }

    // Detect truncation right against erased tail / ROM end.
    let expected_end = surface_bounding_end_offset(
        addr,
        rows,
        cols,
        eb,
        is_column_major,
        major_stride_bits,
        minor_stride_bits,
    );
    let rom_end_clip = expected_end > rom.len();
    let tail_erased = if !is_flat && rows >= 2 && primary_raws.len() >= cols {
        let mask = match eb {
            1 => 0xFFu64,
            2 => 0xFFFFu64,
            _ => 0xFFFF_FFFFu64,
        };
        let last_row = &primary_raws[primary_raws.len() - cols..];
        let first_row = &primary_raws[..cols];
        (last_row.iter().all(|&r| r == mask) && !first_row.iter().all(|&r| r == mask))
            || (first_row.iter().all(|&r| r == mask) && !last_row.iter().all(|&r| r == mask))
    } else {
        false
    };
    if rom_end_clip || (primary_m.erased_fraction >= 0.20 && tail_erased) {
        diag.partial_or_truncated = true;
        diag.structural_warnings
            .push("partial_or_truncated_boundary".to_string());
    }

    if is_flat {
        return diag;
    }

    let bitfield_score = assess_bitfield_or_flag_block(&primary_raws);
    if bitfield_score >= 0.70 {
        diag.packed_bitfield_suspected = true;
        diag.structural_warnings
            .push("packed_or_bitfield_flag_pattern".to_string());
    }

    // Evaluate competing datatype / endianness / signedness interpretations over the same span.
    let mut dtype_candidates: Vec<(bool, bool, bool)> = vec![(le, is_signed, is_float)];
    if eb >= 2 {
        dtype_candidates.push((!le, is_signed, is_float));
    }
    if !is_float {
        dtype_candidates.push((le, !is_signed, false));
        if eb >= 2 {
            dtype_candidates.push((!le, !is_signed, false));
        }
    } else if eb == 4 {
        dtype_candidates.push((le, false, false));
        dtype_candidates.push((le, true, false));
    }
    if eb == 4 && !is_float {
        dtype_candidates.push((le, false, true));
        dtype_candidates.push((!le, false, true));
    }

    let mut seen_labels = BTreeSet::new();
    let mut hyps = Vec::new();
    for (cand_le, cand_signed, cand_float) in dtype_candidates {
        let lbl = dtype_label_for(eb, cand_le, cand_signed, cand_float);
        if !seen_labels.insert(lbl) {
            continue;
        }
        let (m, raws) = eval_surface(
            rom,
            addr,
            rows,
            cols,
            eb,
            cand_le,
            cand_signed,
            cand_float,
            is_column_major,
            major_stride_bits,
            minor_stride_bits,
        );
        if !m.valid {
            continue;
        }
        // Signed interpretation only differs from unsigned when high-bit cells exist.
        if cand_signed != is_signed && !cand_float {
            let high_bit = match eb {
                1 => 0x80u64,
                2 => 0x8000u64,
                _ => 0x8000_0000u64,
            };
            if !raws.iter().any(|&v| (v & high_bit) != 0) {
                continue;
            }
        }
        let bf = assess_bitfield_or_flag_block(&raws);
        let bf_pen = if bf >= 0.70 { 0.20 } else { 0.0 };
        let score = m.ac - 0.65 * m.mdsd - m.byte_shifted_penalty - bf_pen;
        let rationale = if m.byte_shifted_penalty > 0.0 {
            format!("smoothness={:.3}, ac={:.3}, lsb_zero_byte_shift_penalty", m.mdsd, m.ac)
        } else {
            format!("smoothness={:.3}, ac={:.3}", m.mdsd, m.ac)
        };
        hyps.push(DtypeHypothesis {
            dtype_label: lbl.to_string(),
            elem_bytes: eb,
            little_endian: cand_le,
            is_signed: cand_signed,
            is_float: cand_float,
            smoothness_mdsd: m.mdsd,
            autocorrelation: m.ac,
            packed_bitfield_score: bf,
            score,
            rationale,
        });
    }

    hyps.sort_by(|a, b| b.score.total_cmp(&a.score));
    if hyps.len() > 1 {
        let primary_score = hyps
            .iter()
            .find(|h| h.little_endian == le && h.is_signed == is_signed && h.is_float == is_float)
            .map(|h| h.score)
            .unwrap_or(hyps[0].score);
        for h in &hyps {
            if h.dtype_label == dtype_label_for(eb, le, is_signed, is_float) {
                continue;
            }
            if h.smoothness_mdsd < 0.42
                && h.autocorrelation >= 0.30
                && h.score >= primary_score - 0.14
            {
                diag.dtype_ambiguous = true;
                if eb >= 2 && h.little_endian != le && h.is_signed == is_signed && h.is_float == is_float {
                    diag.endianness_ambiguous = true;
                }
                if h.is_signed != is_signed && h.little_endian == le && h.is_float == is_float {
                    diag.signedness_ambiguous = true;
                }
            }
        }
    }
    diag.dtype_hypotheses = hyps;

    // Evaluate competing row-major / col-major / transposed layout hypotheses on 2-D tables.
    if !is_curve && rows >= 2 && cols >= 2 {
        let mut l_hyps = Vec::new();
        let primary_score = primary_m.ac - 0.65 * primary_m.mdsd;
        if primary_m.valid {
            l_hyps.push(LayoutHypothesis {
                rows,
                cols,
                is_column_major,
                major_stride_bits,
                minor_stride_bits,
                smoothness_mdsd: primary_m.mdsd,
                autocorrelation: primary_m.ac,
                score: primary_score,
                rationale: if is_column_major {
                    "column-major strided order"
                } else {
                    "row-major contiguous order"
                }
                .to_string(),
            });
        }

        let alt_col_major = !is_column_major;
        let (alt_maj_bits, alt_min_bits) = if alt_col_major {
            ((rows * eb * 8) as i32, (eb * 8) as i32)
        } else {
            (0, 0)
        };
        let (alt_m, _) = eval_surface(
            rom,
            addr,
            rows,
            cols,
            eb,
            le,
            is_signed,
            is_float,
            alt_col_major,
            alt_maj_bits,
            alt_min_bits,
        );
        if alt_m.valid && alt_m.mdsd < 0.42 && alt_m.ac >= 0.30 {
            let alt_score = alt_m.ac - 0.65 * alt_m.mdsd;
            l_hyps.push(LayoutHypothesis {
                rows,
                cols,
                is_column_major: alt_col_major,
                major_stride_bits: alt_maj_bits,
                minor_stride_bits: alt_min_bits,
                smoothness_mdsd: alt_m.mdsd,
                autocorrelation: alt_m.ac,
                score: alt_score,
                rationale: if alt_col_major {
                    "competing column-major order"
                } else {
                    "competing row-major order"
                }
                .to_string(),
            });
            if alt_score >= primary_score - 0.08 {
                diag.layout_ambiguous = true;
            }
        }

        if rows != cols {
            let (tr_m, _) = eval_surface(
                rom, addr, cols, rows, eb, le, is_signed, is_float, false, 0, 0,
            );
            if tr_m.valid && tr_m.mdsd < 0.42 && tr_m.ac >= 0.30 {
                let tr_score = tr_m.ac - 0.65 * tr_m.mdsd;
                l_hyps.push(LayoutHypothesis {
                    rows: cols,
                    cols: rows,
                    is_column_major: false,
                    major_stride_bits: 0,
                    minor_stride_bits: 0,
                    smoothness_mdsd: tr_m.mdsd,
                    autocorrelation: tr_m.ac,
                    score: tr_score,
                    rationale: format!("transposed {cols}x{rows} row-major candidate"),
                });
                if tr_score >= primary_score - 0.08 {
                    diag.layout_ambiguous = true;
                }
            }
        }

        l_hyps.sort_by(|a, b| b.score.total_cmp(&a.score));
        diag.layout_hypotheses = l_hyps;
    }

    diag
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_spacing_distinguishes_progressive_nonuniform_from_cliff_and_counter() {
        // Real ECU progressive RPM / load axis: step grows smoothly 150..1200.
        let progressive = [600.0, 750.0, 950.0, 1200.0, 1550.0, 2000.0, 2600.0, 3400.0, 4400.0, 5600.0];
        let a = analyze_axis_spacing(&progressive, 2, false);
        assert_eq!(a.spacing_kind, AxisSpacingKind::ProgressiveNonUniform);
        assert!(!a.is_coincidental_counter);
        assert!(!a.has_isolated_cliff);

        // Two unrelated adjacent arrays glued together with a massive sudden step cliff.
        let glued = [100.0, 200.0, 300.0, 400.0, 5000.0, 5100.0, 5200.0, 5300.0];
        let g = analyze_axis_spacing(&glued, 2, false);
        assert_eq!(g.spacing_kind, AxisSpacingKind::PiecewiseStepAnomaly);
        assert!(g.has_isolated_cliff);

        // Linear 0,1,2,3.. sequential counter must be caught as coincidental counter.
        let counter = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
        let c = analyze_axis_spacing(&counter, 2, false);
        assert!(c.is_coincidental_counter);
    }

    #[test]
    fn bitfield_detector_flags_power_of_two_mask_and_allows_continuous_map() {
        let flags = [
            0u64, 1, 2, 4, 8, 16, 32, 0,
            1, 2, 4, 8, 16, 32, 64, 128,
        ];
        assert!(assess_bitfield_or_flag_block(&flags) >= 0.70);

        let smooth_fuel: Vec<u64> = (0..16).map(|i| 100 + i * 7).collect();
        assert!(assess_bitfield_or_flag_block(&smooth_fuel) < 0.25);
    }

    #[test]
    fn endianness_byte_shifted_penalty_separates_be_from_le_zero_lsb() {
        let mut rom = Vec::new();
        for r in 0..4u16 {
            for c in 0..4u16 {
                let v = 10u16 + r * 4 + c;
                rom.extend_from_slice(&v.to_be_bytes());
            }
        }
        let diag = evaluate_surface_diagnostics(
            &rom, 0, 4, 4, 2, false, false, false, false, false, false, 0, 0,
        );
        assert!(
            diag.dtype_hypotheses
                .first()
                .is_some_and(|h| h.dtype_label == "u16_be"),
            "dense u16_be must outrank zero-LSB-shifted u16_le: {:?}",
            diag.dtype_hypotheses
        );
    }
}
