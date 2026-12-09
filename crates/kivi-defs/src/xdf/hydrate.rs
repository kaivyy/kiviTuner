use super::types::MAX_AXIS_POINTS;
use crate::expr::evaluate_scaling;
use crate::model::{
    checked_axis_element_byte_offset, AxisDef, AxisProvenance, Definitions, MapDef,
};
use kivi_core::types::{DType, Endian};

pub(super) fn read_rom_axis_value(rom: &[u8], off: usize, dtype: DType, endian: Endian) -> Option<f64> {
    let sz = dtype.byte_size();
    if off.checked_add(sz).is_none_or(|end| end > rom.len()) {
        return None;
    }
    let slice = &rom[off..off + sz];
    let val = match (dtype, endian) {
        (DType::U8, _) => slice[0] as f64,
        (DType::I8, _) => (slice[0] as i8) as f64,
        (DType::U16, Endian::Little) => u16::from_le_bytes([slice[0], slice[1]]) as f64,
        (DType::U16, Endian::Big) => u16::from_be_bytes([slice[0], slice[1]]) as f64,
        (DType::I16, Endian::Little) => i16::from_le_bytes([slice[0], slice[1]]) as f64,
        (DType::I16, Endian::Big) => i16::from_be_bytes([slice[0], slice[1]]) as f64,
        (DType::U32, Endian::Little) => {
            u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::U32, Endian::Big) => {
            u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::I32, Endian::Little) => {
            i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::I32, Endian::Big) => {
            i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::F32, Endian::Little) => {
            f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::F32, Endian::Big) => {
            f32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
    };
    val.is_finite().then_some(val)
}

pub(super) fn format_axis_label(val: f64, decimals: u8) -> String {
    let dec = usize::from(decimals.min(6));
    let factor = 10f64.powi(dec as i32);
    let rounded = (val * factor).round() / factor;
    let clean = if rounded.abs() < 1e-12 { 0.0 } else { rounded };
    format!("{:.*}", dec, clean)
}

pub(super) fn hydrate_single_axis(axis: &mut AxisDef, rom: &[u8]) {
    let raw_provenance = axis.provenance;
    let provenance = axis.effective_provenance();
    axis.provenance = provenance;

    let clear_stale_rom_labels = |ax: &mut AxisDef| {
        if ax.labels_from_rom {
            ax.labels.clear();
            ax.labels_from_rom = false;
        } else if ax.provenance == AxisProvenance::RomBacked
            || matches!(
                ax.provenance,
                AxisProvenance::Missing | AxisProvenance::Unsupported
            )
        {
            // Also clear derived/legacy labels when a ROM-backed or unresolved axis fails hydration.
            ax.labels.clear();
        }
    };

    if axis.address == 0 && raw_provenance == AxisProvenance::RomBacked {
        axis.raw_values.clear();
        axis.conversion_error = None;
        axis.provenance_unverified = false;
        if provenance == AxisProvenance::Fixed && !axis.labels_from_rom {
            axis.state_reason = Some(
                "ROM-backed axis at offset 0x00 is blocked; preserving definition values (ROM byte 0x00 access disabled)"
                    .to_string(),
            );
            if axis.labels.is_empty() && !axis.values.is_empty() {
                axis.labels = axis
                    .values
                    .iter()
                    .map(|v| format_axis_label(*v, axis.scaling.decimals))
                    .collect();
            }
        } else {
            axis.values.clear();
            axis.provenance = AxisProvenance::Missing;
            clear_stale_rom_labels(axis);
            axis.state_reason = Some(
                "unresolved ROM-backed axis at offset 0x00 (ROM byte 0x00 access blocked)"
                    .to_string(),
            );
        }
        return;
    }

    if provenance != AxisProvenance::RomBacked {
        axis.provenance_unverified = false;
        if axis.labels_from_rom {
            axis.values.clear();
            axis.raw_values.clear();
            axis.labels.clear();
            axis.labels_from_rom = false;
            axis.conversion_error = None;
            if provenance == AxisProvenance::Missing
                && axis.state_reason.as_ref().is_none_or(|r| r.trim().is_empty())
            {
                axis.state_reason =
                    Some("axis has missing provenance (stale ROM labels cleared)".to_string());
            }
        }
        if matches!(provenance, AxisProvenance::Fixed | AxisProvenance::Inferred)
            && axis.labels.is_empty()
            && !axis.values.is_empty()
        {
            axis.labels = axis
                .values
                .iter()
                .map(|v| format_axis_label(*v, axis.scaling.decimals))
                .collect();
        }
        return;
    }
    if axis.address == 0 {
        axis.values.clear();
        axis.raw_values.clear();
        axis.conversion_error = None;
        axis.provenance = AxisProvenance::Missing;
        axis.provenance_unverified = false;
        clear_stale_rom_labels(axis);
        axis.state_reason = Some(
            "unresolved ROM-backed axis at offset 0x00 (ROM byte 0x00 access blocked)".to_string(),
        );
        return;
    }
    if axis.length == 0 || axis.length > MAX_AXIS_POINTS {
        axis.values.clear();
        axis.raw_values.clear();
        axis.conversion_error = None;
        if axis.length == 0 {
            axis.provenance = AxisProvenance::Missing;
            clear_stale_rom_labels(axis);
            axis.state_reason = Some("ROM-backed axis has length 0".to_string());
        } else {
            axis.provenance = AxisProvenance::Unsupported;
            clear_stale_rom_labels(axis);
            axis.state_reason = Some(format!(
                "axis length {} exceeds MAX_AXIS_POINTS ({MAX_AXIS_POINTS})",
                axis.length
            ));
        }
        return;
    }

    let mut raw_vals = Vec::with_capacity(axis.length);
    for idx in 0..axis.length {
        let off = match checked_axis_element_byte_offset(axis, idx, rom.len()) {
            Ok(off) => off,
            Err(reason) => {
                axis.values.clear();
                axis.raw_values.clear();
                axis.conversion_error = None;
                clear_stale_rom_labels(axis);
                axis.state_reason = Some(reason);
                return;
            }
        };
        let Some(raw) = read_rom_axis_value(rom, off, axis.dtype, axis.endian) else {
            axis.values.clear();
            axis.raw_values.clear();
            axis.conversion_error = None;
            clear_stale_rom_labels(axis);
            axis.state_reason = Some(format!(
                "axis breakpoint[{idx}] at 0x{off:X} exceeds ROM bounds ({} B) or is non-finite",
                rom.len()
            ));
            return;
        };
        raw_vals.push(raw);
    }

    // Preserve raw ROM breakpoints independently from scaling evaluation.
    axis.raw_values = raw_vals;

    let mut scaled_vals = Vec::with_capacity(axis.length);
    for (idx, &raw) in axis.raw_values.iter().enumerate() {
        match evaluate_scaling(&axis.scaling.equation, raw) {
            Ok(scaled) if scaled.is_finite() => scaled_vals.push(scaled),
            Ok(_) => {
                let err = format!(
                    "scaling '{}' produced non-finite value at index {idx} (raw={raw})",
                    axis.scaling.equation
                );
                axis.values.clear();
                clear_stale_rom_labels(axis);
                axis.conversion_error = Some(err.clone());
                axis.state_reason = Some(err);
                return;
            }
            Err(e) => {
                let err = format!("scaling '{}' failed at index {idx}: {e}", axis.scaling.equation);
                axis.values.clear();
                clear_stale_rom_labels(axis);
                axis.conversion_error = Some(err.clone());
                axis.state_reason = Some(err);
                return;
            }
        }
    }

    axis.conversion_error = None;
    axis.state_reason = None;
    axis.labels = scaled_vals
        .iter()
        .map(|v| format_axis_label(*v, axis.scaling.decimals))
        .collect();
    axis.labels_from_rom = true;
    // Preserve physical breakpoints unconditionally (1-point, constant, decreasing, repeated, or non-monotonic).
    axis.values = scaled_vals;
}

/// Hydrates ROM-embedded (`type="1"`) and linked (`type="2|3"`) X/Y axis values & labels from `rom`.
pub fn hydrate_maps_axes_from_rom(maps: &mut [MapDef], rom: &[u8]) {
    for m in maps {
        if let Some(ref mut x) = m.x_axis {
            hydrate_single_axis(x, rom);
        }
        if let Some(ref mut y) = m.y_axis {
            hydrate_single_axis(y, rom);
        }
    }
}

/// Hydrates both map axes and function axes inside [`Definitions`] from `rom`.
pub fn hydrate_definitions_axes_from_rom(defs: &mut Definitions, rom: &[u8]) {
    hydrate_maps_axes_from_rom(&mut defs.maps, rom);
    for f in &mut defs.functions {
        hydrate_single_axis(&mut f.x_axis, rom);
        hydrate_single_axis(&mut f.y_axis, rom);
    }
}

