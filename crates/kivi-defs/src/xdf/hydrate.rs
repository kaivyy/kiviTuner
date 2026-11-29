use super::types::MAX_AXIS_POINTS;
use crate::expr::evaluate_scaling;
use crate::model::{axis_element_byte_offset, AxisDef, AxisSource, Definitions, MapDef};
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
    let rom_backed = matches!(
        axis.source,
        AxisSource::InternalPure | AxisSource::LinkedFunction | AxisSource::LinkedTable
    ) || (axis.source == AxisSource::External && axis.address > 0);
    if !rom_backed {
        return;
    }
    if axis.length == 0 || axis.length > MAX_AXIS_POINTS {
        return;
    }

    let mut scaled_vals = Vec::with_capacity(axis.length);
    for idx in 0..axis.length {
        let off = axis_element_byte_offset(axis, idx);
        let Some(raw) = read_rom_axis_value(rom, off, axis.dtype, axis.endian) else {
            return;
        };
        let Ok(scaled) = evaluate_scaling(&axis.scaling.equation, raw) else {
            return;
        };
        if !scaled.is_finite() {
            return;
        }
        scaled_vals.push(scaled);
    }

    axis.labels = scaled_vals
        .iter()
        .map(|v| format_axis_label(*v, axis.scaling.decimals))
        .collect();

    let strictly_inc = scaled_vals.len() >= 2 && scaled_vals.windows(2).all(|w| w[1] > w[0]);
    let strictly_dec = scaled_vals.len() >= 2 && scaled_vals.windows(2).all(|w| w[1] < w[0]);
    if strictly_inc || strictly_dec {
        axis.values = scaled_vals;
    } else {
        axis.values.clear();
    }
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

