//! Verifies a BIN <-> definition pair by **content**, not by name.
//!
//! ## Why identity matching is not enough
//!
//! Measured across 3 630 binaries: a file's own name appears inside its ROM for
//! only 36% of BMW, 15% of Honda and 0% of Nissan, Honda (bike) and Yamaha.
//! Identity matching therefore cannot be the only criterion.
//!
//! ## What this measures instead
//!
//! If a definition really describes a ROM, the tables and 1D curves it declares
//! must land on calibration-shaped data with valid embedded axes rather than
//! erased flash (`0xFF`), random code noise, out-of-range offsets, or broken axes.

use std::collections::HashSet;

use kivi_core::address_translation::MemoryAddressTranslator;
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{
    axis_element_byte_offset, cell_byte_offset, AxisDef, AxisProvenance, AxisSource, MapDef,
};

use crate::a2l_parse::A2lDocument;
use crate::damos_parse::DamosDocument;
use crate::xdf_parse::ParsedXdf;

/// Outcome of a quick structural content check (`verify_by_content`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ContentVerdict {
    /// Tables whose address lies inside the ROM.
    pub tables_in_rom: usize,
    /// Of those, how many hold varying data.
    pub tables_varying: usize,
    /// Of those, how many hold a smooth surface.
    pub tables_smooth: usize,
    /// Fraction of in-ROM tables that are smooth.
    pub smooth_fraction: f64,
    /// True when enough tables were checked to make a judgement.
    pub conclusive: bool,
}

impl ContentVerdict {
    /// A pair is accepted when at least half of the checked tables are smooth
    /// surfaces and at least four tables could be checked.
    pub fn is_consistent(&self) -> bool {
        self.conclusive && self.smooth_fraction >= 0.5
    }
}

/// Per-table classification produced by [`verify_tables_detailed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableVerifyStatus {
    Smooth,
    FlatConstant,
    FlatErasure,
    Noisy,
    AxisInvalid,
    OutOfRange,
}

/// High-level pair verification confidence grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchLevel {
    Verified,
    Warning,
    Mismatch,
    Inconclusive,
}

/// Axis descriptor for [`VerifyTableSpec`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct VerifyAxisSpec {
    pub address: usize,
    pub length: usize,
    pub elem_bytes: usize,
    pub is_signed: bool,
    pub is_float: bool,
    pub little_endian: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
}

/// Format-neutral table/curve descriptor accepted by [`verify_tables_detailed`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct VerifyTableSpec {
    pub id: String,
    pub name: String,
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub elem_bytes: usize,
    pub is_signed: bool,
    pub is_float: bool,
    pub little_endian: bool,
    pub column_major: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    pub x_axis: Option<VerifyAxisSpec>,
    pub y_axis: Option<VerifyAxisSpec>,
}

/// Per-table diagnostic record returned in [`DetailedContentVerdict::per_table`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TableVerifyDiagnostic {
    pub id: String,
    pub name: String,
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub status: TableVerifyStatus,
    pub roughness: Option<f64>,
    pub axes_checked: usize,
    pub axes_valid: usize,
    pub reason: String,
}

/// Comprehensive pair verification report with per-table & axis health diagnostics.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DetailedContentVerdict {
    pub match_level: MatchLevel,
    pub tables_total: usize,
    pub tables_in_rom: usize,
    pub tables_varying: usize,
    pub tables_smooth: usize,
    pub tables_flat_constant: usize,
    pub tables_flat_erasure: usize,
    pub tables_noisy: usize,
    pub tables_axis_invalid: usize,
    pub tables_out_of_range: usize,
    pub axes_checked: usize,
    pub axes_valid: usize,
    pub smooth_fraction: f64,
    pub axis_valid_fraction: f64,
    pub confidence_score: f64,
    pub conclusive: bool,
    pub summary: String,
    pub per_table: Vec<TableVerifyDiagnostic>,
}

/// Mean absolute neighbour difference divided by standard deviation (1D + 2D).
pub(crate) fn roughness(grid: &[Vec<f64>]) -> f64 {
    let rows = grid.len();
    if rows == 0 {
        return f64::INFINITY;
    }
    let cols = grid[0].len();
    let flat: Vec<f64> = grid.iter().flatten().copied().collect();
    let n = flat.len() as f64;
    if n < 2.0 {
        return f64::INFINITY;
    }
    let mean = flat.iter().sum::<f64>() / n;
    let var = flat.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n;
    let sd = var.sqrt();
    if !sd.is_finite() || sd < 1e-9 {
        return f64::INFINITY;
    }
    let mut total = 0.0;
    let mut count = 0.0;
    for r in 0..rows {
        for c in 0..cols {
            if c + 1 < cols {
                total += (grid[r][c + 1] - grid[r][c]).abs();
                count += 1.0;
            }
            if r + 1 < rows {
                total += (grid[r + 1][c] - grid[r][c]).abs();
                count += 1.0;
            }
        }
    }
    if count == 0.0 {
        return f64::INFINITY;
    }
    (total / count) / sd
}

/// Normalized second-difference smoothness for short 1D curves (handles linear ramps cleanly).
pub(crate) fn second_diff_roughness(grid: &[Vec<f64>]) -> f64 {
    let flat: Vec<f64> = if grid.len() == 1 {
        grid[0].clone()
    } else if grid.first().is_some_and(|r| r.len() == 1) {
        grid.iter().map(|r| r[0]).collect()
    } else {
        return f64::INFINITY;
    };
    if flat.len() < 3 {
        return f64::INFINITY;
    }
    let n = flat.len() as f64;
    let mean = flat.iter().sum::<f64>() / n;
    let sd = (flat.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n).sqrt();
    if !sd.is_finite() || sd < 1e-9 {
        return f64::INFINITY;
    }
    let mut acc = 0.0;
    let mut cnt = 0.0;
    for w in flat.windows(3) {
        let d2 = (w[2] - 2.0 * w[1] + w[0]).abs();
        acc += d2;
        cnt += 1.0;
    }
    if cnt == 0.0 {
        f64::INFINITY
    } else {
        (acc / cnt) / sd
    }
}

pub(crate) fn dtype_from_spec(elem_bytes: usize, is_signed: bool, is_float: bool) -> DType {
    if is_float && elem_bytes == 4 {
        return DType::F32;
    }
    match (elem_bytes, is_signed) {
        (1, false) => DType::U8,
        (1, true) => DType::I8,
        (2, false) => DType::U16,
        (2, true) => DType::I16,
        (4, false) => DType::U32,
        (4, true) => DType::I32,
        _ => DType::U8,
    }
}

pub(crate) fn decode_scalar(
    rom: &[u8],
    off: usize,
    elem_bytes: usize,
    is_signed: bool,
    is_float: bool,
    little_endian: bool,
) -> Option<f64> {
    if off.checked_add(elem_bytes)? > rom.len() {
        return None;
    }
    match (elem_bytes, is_signed, is_float, little_endian) {
        (1, false, _, _) => Some(rom[off] as f64),
        (1, true, _, _) => Some((rom[off] as i8) as f64),
        (2, false, _, true) => Some(u16::from_le_bytes([rom[off], rom[off + 1]]) as f64),
        (2, false, _, false) => Some(u16::from_be_bytes([rom[off], rom[off + 1]]) as f64),
        (2, true, _, true) => Some(i16::from_le_bytes([rom[off], rom[off + 1]]) as f64),
        (2, true, _, false) => Some(i16::from_be_bytes([rom[off], rom[off + 1]]) as f64),
        (4, _, true, true) => {
            let v = f32::from_le_bytes([rom[off], rom[off + 1], rom[off + 2], rom[off + 3]]) as f64;
            (v.is_finite() && v.abs() <= 1e9).then_some(v)
        }
        (4, _, true, false) => {
            let v = f32::from_be_bytes([rom[off], rom[off + 1], rom[off + 2], rom[off + 3]]) as f64;
            (v.is_finite() && v.abs() <= 1e9).then_some(v)
        }
        (4, false, false, true) => {
            Some(u32::from_le_bytes([rom[off], rom[off + 1], rom[off + 2], rom[off + 3]]) as f64)
        }
        (4, false, false, false) => {
            Some(u32::from_be_bytes([rom[off], rom[off + 1], rom[off + 2], rom[off + 3]]) as f64)
        }
        (4, true, false, true) => {
            Some(i32::from_le_bytes([rom[off], rom[off + 1], rom[off + 2], rom[off + 3]]) as f64)
        }
        (4, true, false, false) => {
            Some(i32::from_be_bytes([rom[off], rom[off + 1], rom[off + 2], rom[off + 3]]) as f64)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AxisCheckResult {
    Monotonic,
    Constant,
    Invalid,
}

pub(crate) fn check_embedded_axis(rom: &[u8], spec: &VerifyAxisSpec) -> AxisCheckResult {
    if spec.length < 2 || spec.address == 0 || spec.address >= rom.len() {
        return AxisCheckResult::Invalid;
    }
    let eb = spec.elem_bytes.max(1);
    let ax = AxisDef {
        address: spec.address,
        length: spec.length,
        dtype: dtype_from_spec(eb, spec.is_signed, spec.is_float),
        endian: if spec.little_endian {
            Endian::Little
        } else {
            Endian::Big
        },
        major_stride_bits: spec.major_stride_bits,
        minor_stride_bits: spec.minor_stride_bits,
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    };

    let mut vals = Vec::with_capacity(spec.length);
    let mut all_ff = true;
    for i in 0..spec.length {
        let off = axis_element_byte_offset(&ax, i);
        let Some(end) = off.checked_add(eb) else {
            return AxisCheckResult::Invalid;
        };
        if end > rom.len() {
            return AxisCheckResult::Invalid;
        }
        if !rom[off..end].iter().all(|&b| b == 0xFF) {
            all_ff = false;
        }
        let Some(v) = decode_scalar(
            rom,
            off,
            eb,
            spec.is_signed,
            spec.is_float,
            spec.little_endian,
        ) else {
            return AxisCheckResult::Invalid;
        };
        vals.push(v);
    }
    if all_ff {
        return AxisCheckResult::Invalid;
    }

    let (Some(&first), Some(&last)) = (vals.first(), vals.last()) else {
        return AxisCheckResult::Invalid;
    };
    if vals.iter().all(|&v| (v - first).abs() < 1e-9) {
        return AxisCheckResult::Constant;
    }
    if (last - first).abs() < 1e-9 {
        return AxisCheckResult::Invalid;
    }
    let non_dec = vals.windows(2).all(|w| w[1] >= w[0]);
    let non_inc = vals.windows(2).all(|w| w[0] >= w[1]);
    if non_dec || non_inc {
        AxisCheckResult::Monotonic
    } else {
        AxisCheckResult::Invalid
    }
}

/// Checks whether the tables a definition declares look like calibration data in
/// this ROM (`tables` is `(address, rows, cols, bits, little_endian, major_stride_bits)`).
pub fn verify_by_content(rom: &[u8], tables: &[(usize, usize, usize, usize, bool, i32)]) -> ContentVerdict {
    let mut in_rom = 0usize;
    let mut varying = 0usize;
    let mut smooth = 0usize;

    for &(addr, rows, cols, bits, le, major) in tables {
        let cell = (bits / 8).max(1);
        let row_bits: i64 = if major == 0 {
            (cols * bits) as i64
        } else {
            major as i64
        };
        let span = rows.saturating_mul(cols).saturating_mul(cell);
        if addr >= rom.len() || addr + span > rom.len() {
            continue;
        }
        in_rom += 1;

        let mut grid: Vec<Vec<f64>> = Vec::with_capacity(rows);
        let mut ok = true;
        for r in 0..rows {
            let mut row = Vec::with_capacity(cols);
            for c in 0..cols {
                let bit = addr as i64 * 8 + r as i64 * row_bits + (c * bits) as i64;
                let o = bit.div_euclid(8) as usize;
                if o + cell > rom.len() {
                    ok = false;
                    break;
                }
                let v = match (cell, le) {
                    (1, _) => rom[o] as f64,
                    (2, true) => u16::from_le_bytes([rom[o], rom[o + 1]]) as f64,
                    (2, false) => u16::from_be_bytes([rom[o], rom[o + 1]]) as f64,
                    (4, true) => u32::from_le_bytes([rom[o], rom[o + 1], rom[o + 2], rom[o + 3]]) as f64,
                    (4, false) => u32::from_be_bytes([rom[o], rom[o + 1], rom[o + 2], rom[o + 3]]) as f64,
                    _ => {
                        ok = false;
                        break;
                    }
                };
                row.push(v);
            }
            if !ok {
                break;
            }
            grid.push(row);
        }
        if !ok || grid.len() != rows {
            continue;
        }

        let flat: Vec<f64> = grid.iter().flatten().copied().collect();
        let distinct: HashSet<u64> = flat.iter().map(|v| v.to_bits()).collect();
        if distinct.len() <= 1 {
            continue;
        }
        varying += 1;
        if roughness(&grid) < 0.48 {
            smooth += 1;
        }
    }

    let smooth_fraction = if in_rom > 0 {
        smooth as f64 / in_rom as f64
    } else {
        0.0
    };
    ContentVerdict {
        tables_in_rom: in_rom,
        tables_varying: varying,
        tables_smooth: smooth,
        smooth_fraction,
        conclusive: in_rom >= 4,
    }
}

/// Runs detailed multi-dimensional verification over structured table/curve definitions.
pub fn verify_tables_detailed(rom: &[u8], specs: &[VerifyTableSpec]) -> DetailedContentVerdict {
    let mut tables_total = 0usize;
    let mut tables_in_rom = 0usize;
    let mut tables_varying = 0usize;
    let mut tables_smooth = 0usize;
    let mut tables_flat_constant = 0usize;
    let mut tables_flat_erasure = 0usize;
    let mut tables_noisy = 0usize;
    let mut tables_axis_invalid = 0usize;
    let mut tables_out_of_range = 0usize;
    let mut total_axes_checked = 0usize;
    let mut total_axes_valid = 0usize;
    let mut per_table = Vec::with_capacity(specs.len());

    for spec in specs {
        let rows = spec.rows.max(1);
        let cols = spec.cols.max(1);
        if rows.max(cols) < 2 {
            continue;
        }
        tables_total += 1;

        let eb = spec.elem_bytes.max(1);
        let map_def = MapDef {
            address: spec.address,
            rows,
            cols,
            dtype: dtype_from_spec(eb, spec.is_signed, spec.is_float),
            endian: if spec.little_endian {
                Endian::Little
            } else {
                Endian::Big
            },
            column_major: spec.column_major,
            major_stride_bits: spec.major_stride_bits,
            minor_stride_bits: spec.minor_stride_bits,
            ..Default::default()
        };

        let mut grid = Vec::with_capacity(rows);
        let mut all_ff = true;
        let mut all_zero = true;
        let mut out_of_range = spec.address >= rom.len() || !matches!(eb, 1 | 2 | 4);
        let mut decode_nan = false;

        if !out_of_range {
            for r in 0..rows {
                let mut row_vals = Vec::with_capacity(cols);
                for c in 0..cols {
                    let byte_off = cell_byte_offset(&map_def, r, c, eb);
                    if byte_off < 0 || (byte_off as usize).saturating_add(eb) > rom.len() {
                        out_of_range = true;
                        break;
                    }
                    let uoff = byte_off as usize;
                    let slice = &rom[uoff..uoff + eb];
                    if !slice.iter().all(|&b| b == 0xFF) {
                        all_ff = false;
                    }
                    if !slice.iter().all(|&b| b == 0x00) {
                        all_zero = false;
                    }
                    match decode_scalar(
                        rom,
                        uoff,
                        eb,
                        spec.is_signed,
                        spec.is_float,
                        spec.little_endian,
                    ) {
                        Some(v) => row_vals.push(v),
                        None => {
                            decode_nan = true;
                            break;
                        }
                    }
                }
                if out_of_range || decode_nan {
                    break;
                }
                grid.push(row_vals);
            }
        }

        if out_of_range {
            tables_out_of_range += 1;
            per_table.push(TableVerifyDiagnostic {
                id: spec.id.clone(),
                name: spec.name.clone(),
                address: spec.address,
                rows,
                cols,
                status: TableVerifyStatus::OutOfRange,
                roughness: None,
                axes_checked: 0,
                axes_valid: 0,
                reason: format!("Table bytes exceed ROM size (0x{:X} bytes)", rom.len()),
            });
            continue;
        }

        tables_in_rom += 1;

        let mut ax_checked = 0usize;
        let mut ax_valid = 0usize;
        let mut ax_const = 0usize;
        for ax in [&spec.x_axis, &spec.y_axis].into_iter().flatten() {
            if ax.length >= 2 && ax.address > 0 {
                match check_embedded_axis(rom, ax) {
                    AxisCheckResult::Monotonic => {
                        ax_checked += 1;
                        ax_valid += 1;
                    }
                    AxisCheckResult::Constant => {
                        ax_const += 1;
                    }
                    AxisCheckResult::Invalid => {
                        ax_checked += 1;
                    }
                }
            }
        }

        if all_ff {
            total_axes_checked += ax_checked;
            total_axes_valid += ax_valid;
            tables_flat_erasure += 1;
            per_table.push(TableVerifyDiagnostic {
                id: spec.id.clone(),
                name: spec.name.clone(),
                address: spec.address,
                rows,
                cols,
                status: TableVerifyStatus::FlatErasure,
                roughness: None,
                axes_checked: ax_checked,
                axes_valid: ax_valid,
                reason: "Cells contain uniform flash erasure (0xFF)".to_string(),
            });
            continue;
        }

        if decode_nan {
            total_axes_checked += ax_checked + ax_const;
            total_axes_valid += ax_valid;
            tables_varying += 1;
            tables_noisy += 1;
            per_table.push(TableVerifyDiagnostic {
                id: spec.id.clone(),
                name: spec.name.clone(),
                address: spec.address,
                rows,
                cols,
                status: TableVerifyStatus::Noisy,
                roughness: Some(f64::INFINITY),
                axes_checked: ax_checked + ax_const,
                axes_valid: ax_valid,
                reason: "Cells contain invalid/non-finite float encodings".to_string(),
            });
            continue;
        }

        let flat: Vec<f64> = grid.iter().flatten().copied().collect();
        let distinct: HashSet<u64> = flat.iter().map(|v| v.to_bits()).collect();
        if distinct.len() <= 1 {
            if all_zero && ax_checked > 0 && ax_valid == 0 {
                total_axes_checked += ax_checked;
                total_axes_valid += ax_valid;
                tables_flat_erasure += 1;
                per_table.push(TableVerifyDiagnostic {
                    id: spec.id.clone(),
                    name: spec.name.clone(),
                    address: spec.address,
                    rows,
                    cols,
                    status: TableVerifyStatus::FlatErasure,
                    roughness: None,
                    axes_checked: ax_checked,
                    axes_valid: ax_valid,
                    reason: "Zero-filled block with invalid axis metadata".to_string(),
                });
            } else {
                // Constant stock tables (or unpatched custom slots) may also have constant axes.
                total_axes_checked += ax_checked;
                total_axes_valid += ax_valid;
                tables_flat_constant += 1;
                per_table.push(TableVerifyDiagnostic {
                    id: spec.id.clone(),
                    name: spec.name.clone(),
                    address: spec.address,
                    rows,
                    cols,
                    status: TableVerifyStatus::FlatConstant,
                    roughness: None,
                    axes_checked: ax_checked,
                    axes_valid: ax_valid,
                    reason: "Table holds a constant stock value across all cells".to_string(),
                });
            }
            continue;
        }

        // For varying tables, constant axes also count as non-monotonic failures.
        let eff_ax_checked = ax_checked + ax_const;
        total_axes_checked += eff_ax_checked;
        total_axes_valid += ax_valid;

        tables_varying += 1;
        let r1 = roughness(&grid);
        let r2 = second_diff_roughness(&grid);
        let is_1d = rows == 1 || cols == 1;

        if eff_ax_checked > 0 && ax_valid == 0 {
            tables_axis_invalid += 1;
            per_table.push(TableVerifyDiagnostic {
                id: spec.id.clone(),
                name: spec.name.clone(),
                address: spec.address,
                rows,
                cols,
                status: TableVerifyStatus::AxisInvalid,
                roughness: r1.is_finite().then_some(r1),
                axes_checked: eff_ax_checked,
                axes_valid: ax_valid,
                reason: "Embedded axis breakpoints are non-monotonic, constant, or out of ROM"
                    .to_string(),
            });
            continue;
        }

        let is_mono_1d = is_1d
            && flat.len() >= 3
            && (flat.windows(2).all(|w| w[1] >= w[0])
                || flat.windows(2).all(|w| w[0] >= w[1]));

        let smooth_ok = if is_1d {
            is_mono_1d || (r1.is_finite() && r1 < 0.65) || (r2.is_finite() && r2 < 0.50)
        } else if rows * cols <= 16 {
            r1.is_finite() && r1 < 0.60
        } else {
            r1.is_finite() && r1 < 0.54
        };

        if smooth_ok {
            tables_smooth += 1;
            per_table.push(TableVerifyDiagnostic {
                id: spec.id.clone(),
                name: spec.name.clone(),
                address: spec.address,
                rows,
                cols,
                status: TableVerifyStatus::Smooth,
                roughness: r1.is_finite().then_some(r1),
                axes_checked: eff_ax_checked,
                axes_valid: ax_valid,
                reason: "Smooth calibration data with consistent layout".to_string(),
            });
        } else {
            tables_noisy += 1;
            per_table.push(TableVerifyDiagnostic {
                id: spec.id.clone(),
                name: spec.name.clone(),
                address: spec.address,
                rows,
                cols,
                status: TableVerifyStatus::Noisy,
                roughness: r1.is_finite().then_some(r1),
                axes_checked: eff_ax_checked,
                axes_valid: ax_valid,
                reason: format!("Discontinuous or random byte pattern (roughness {r1:.2})"),
            });
        }
    }

    let non_constant_checked = tables_varying + tables_flat_erasure + tables_axis_invalid;
    let smooth_fraction = if non_constant_checked > 0 {
        tables_smooth as f64 / non_constant_checked as f64
    } else {
        0.0
    };
    let axis_valid_fraction = if total_axes_checked > 0 {
        total_axes_valid as f64 / total_axes_checked as f64
    } else {
        1.0
    };
    let in_rom_fraction = if tables_total > 0 {
        tables_in_rom as f64 / tables_total as f64
    } else {
        0.0
    };

    let all_out_of_range = tables_total >= 4 && tables_in_rom == 0;
    let conclusive = all_out_of_range
        || (tables_in_rom >= 4
            && (non_constant_checked >= 4 || tables_flat_erasure >= 4));

    let confidence_score = if all_out_of_range {
        0.0
    } else if total_axes_checked >= 4 {
        (0.60 * smooth_fraction + 0.30 * axis_valid_fraction + 0.10 * in_rom_fraction)
            .clamp(0.0, 1.0)
    } else if total_axes_checked > 0 {
        (0.65 * smooth_fraction + 0.25 * axis_valid_fraction + 0.10 * in_rom_fraction)
            .clamp(0.0, 1.0)
    } else {
        (0.85 * smooth_fraction + 0.15 * in_rom_fraction).clamp(0.0, 1.0)
    };

    let match_level = if all_out_of_range {
        MatchLevel::Mismatch
    } else if !conclusive {
        MatchLevel::Inconclusive
    } else if in_rom_fraction < 0.35 || tables_smooth == 0 {
        MatchLevel::Mismatch
    } else if total_axes_checked > 0 && axis_valid_fraction < 0.45 {
        MatchLevel::Mismatch
    } else if smooth_fraction >= 0.65
        && (total_axes_checked == 0 || axis_valid_fraction >= 0.70)
        && in_rom_fraction >= 0.70
    {
        MatchLevel::Verified
    } else if smooth_fraction >= 0.40
        && (total_axes_checked == 0 || axis_valid_fraction >= 0.45)
    {
        MatchLevel::Warning
    } else {
        MatchLevel::Mismatch
    };

    let summary = format!(
        "{} of {} tables in ROM ({} smooth, {} constant, {} noisy, {} invalid axes, {} out of range); smooth {:.0}%, axes {:.0}%",
        tables_in_rom,
        tables_total,
        tables_smooth,
        tables_flat_constant,
        tables_noisy + tables_flat_erasure,
        tables_axis_invalid,
        tables_out_of_range,
        smooth_fraction * 100.0,
        axis_valid_fraction * 100.0,
    );

    DetailedContentVerdict {
        match_level,
        tables_total,
        tables_in_rom,
        tables_varying,
        tables_smooth,
        tables_flat_constant,
        tables_flat_erasure,
        tables_noisy,
        tables_axis_invalid,
        tables_out_of_range,
        axes_checked: total_axes_checked,
        axes_valid: total_axes_valid,
        smooth_fraction,
        axis_valid_fraction,
        confidence_score,
        conclusive,
        summary,
        per_table,
    }
}

fn axis_spec_from_def(ax: &AxisDef) -> Option<VerifyAxisSpec> {
    if ax.source != AxisSource::InternalPure || ax.address == 0 || ax.length < 2 {
        return None;
    }
    Some(VerifyAxisSpec {
        address: ax.address,
        length: ax.length,
        elem_bytes: ax.dtype.byte_size().max(1),
        is_signed: matches!(ax.dtype, DType::I8 | DType::I16 | DType::I32),
        is_float: matches!(ax.dtype, DType::F32),
        little_endian: ax.endian == Endian::Little,
        major_stride_bits: ax.major_stride_bits,
        minor_stride_bits: ax.minor_stride_bits,
    })
}

/// Converts unified `kivi_defs::model::MapDef` slices into [`VerifyTableSpec`] entries.
pub fn specs_from_map_defs(maps: &[MapDef]) -> Vec<VerifyTableSpec> {
    maps.iter()
        .filter(|m| m.rows.max(m.cols) >= 2)
        .map(|m| VerifyTableSpec {
            id: m.id.clone(),
            name: m.name.clone(),
            address: m.address,
            rows: m.rows.max(1),
            cols: m.cols.max(1),
            elem_bytes: m.dtype.byte_size().max(1),
            is_signed: matches!(m.dtype, DType::I8 | DType::I16 | DType::I32),
            is_float: matches!(m.dtype, DType::F32),
            little_endian: m.endian == Endian::Little,
            column_major: m.column_major,
            major_stride_bits: m.major_stride_bits,
            minor_stride_bits: m.minor_stride_bits,
            x_axis: m.x_axis.as_ref().and_then(axis_spec_from_def),
            y_axis: m.y_axis.as_ref().and_then(axis_spec_from_def),
        })
        .collect()
}

/// Converts a [`ParsedXdf`] into [`VerifyTableSpec`] entries.
pub fn specs_from_parsed_xdf(parsed: &ParsedXdf) -> Vec<VerifyTableSpec> {
    parsed
        .tables
        .iter()
        .filter_map(|t| {
            let rows = t.y_axis.as_ref().map(|a| a.index_count).unwrap_or(1).max(1);
            let cols = t.x_axis.as_ref().map(|a| a.index_count).unwrap_or(1).max(1);
            if rows.max(cols) < 2 {
                return None;
            }
            let z = &t.z_axis;
            let eb = (z.element_size_bits / 8).max(1);
            let make_ax = |ax_opt: Option<&crate::xdf_parse::ParsedXdfAxis>| {
                let ax = ax_opt?;
                if ax.embed_type.is_some_and(|t| t != 1)
                    || ax.address == 0
                    || ax.index_count < 2
                    || ax.element_size_bits == 0
                {
                    return None;
                }
                let a_eb = (ax.element_size_bits / 8).max(1);
                Some(VerifyAxisSpec {
                    address: ax.address,
                    length: ax.index_count,
                    elem_bytes: a_eb,
                    is_signed: (ax.type_flags & 0x01) != 0,
                    is_float: (ax.type_flags & 0x10000) != 0 && ax.element_size_bits == 32,
                    little_endian: (ax.type_flags & 0x02) != 0,
                    major_stride_bits: ax.major_stride_bits,
                    minor_stride_bits: ax.minor_stride_bits,
                })
            };
            Some(VerifyTableSpec {
                id: format!("0x{:X}", t.unique_id),
                name: t.title.clone(),
                address: z.address,
                rows,
                cols,
                elem_bytes: eb,
                is_signed: (z.type_flags & 0x01) != 0,
                is_float: (z.type_flags & 0x10000) != 0 && z.element_size_bits == 32,
                little_endian: (z.type_flags & 0x02) != 0,
                column_major: (z.type_flags & 0x04) != 0,
                major_stride_bits: z.major_stride_bits,
                minor_stride_bits: z.minor_stride_bits,
                x_axis: make_ax(t.x_axis.as_ref()),
                y_axis: make_ax(t.y_axis.as_ref()),
            })
        })
        .collect()
}

/// Converts an [`A2lDocument`] into [`VerifyTableSpec`] entries using optional address translation.
pub fn specs_from_a2l(
    doc: &A2lDocument,
    translator: Option<&MemoryAddressTranslator>,
) -> Vec<VerifyTableSpec> {
    let defs = doc.to_definitions(translator);
    specs_from_map_defs(&defs.maps)
}

/// Converts a [`DamosDocument`] into [`VerifyTableSpec`] entries using optional ROM base offset.
pub fn specs_from_damos(doc: &DamosDocument, base_offset: Option<u32>) -> Vec<VerifyTableSpec> {
    let defs = doc.to_definitions(base_offset);
    specs_from_map_defs(&defs.maps)
}
