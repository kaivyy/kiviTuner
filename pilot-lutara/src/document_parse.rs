//! Parsing, encoding, masking, and range-coalescing helpers for [`crate::document`].

use kivi_core::memory_map::MemoryMap;
use kivi_core::types::{DType, Endian};
use kivi_defs::expr::{dtype_numeric_bounds, invert_scaling_for_dtype_strict};
use kivi_defs::map_ops::CellSelection;
use kivi_defs::model::{MapDef, MapKind};

use crate::app::DisplayMode;
use crate::document::EditError;

pub(crate) fn validate_selection_bounds(def: &MapDef, sel: CellSelection) -> Result<(), EditError> {
    if sel.row_start > sel.row_end
        || sel.col_start > sel.col_end
        || sel.row_end >= def.rows
        || sel.col_end >= def.cols
    {
        return Err(EditError::InvalidSelection(format!(
            "({}..={}, {}..={}) outside {}x{}",
            sel.row_start, sel.row_end, sel.col_start, sel.col_end, def.rows, def.cols
        )));
    }
    Ok(())
}

pub(crate) fn parse_cell_input(
    text: &str,
    mode: DisplayMode,
    def: &MapDef,
    orig_eng: f64,
) -> Result<f64, EditError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(EditError::InvalidNumber("Empty input".into()));
    }
    let (lo, hi, is_int) = dtype_numeric_bounds(def.dtype);
    match mode {
        DisplayMode::RawHex => {
            if def.dtype == DType::F32 {
                return Err(EditError::UnsupportedRepresentation(
                    "RawHex editing unsupported for F32".into(),
                ));
            }
            let clean = trimmed
                .strip_prefix("0x")
                .or_else(|| trimmed.strip_prefix("0X"))
                .unwrap_or(trimmed);
            if clean.is_empty() || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(EditError::InvalidNumber("Expected hex digits".into()));
            }
            let max_bits = u64::try_from(def.dtype.byte_size() * 8).unwrap_or(32);
            let max_unsigned = if max_bits >= 64 {
                u64::MAX
            } else {
                (1u64 << max_bits) - 1
            };
            let parsed = u64::from_str_radix(clean, 16)
                .map_err(|_| EditError::ValueOutOfRange("Hex value overflows integer".into()))?;
            if parsed > max_unsigned {
                return Err(EditError::ValueOutOfRange(format!(
                    "0x{parsed:X} exceeds 0x{max_unsigned:X}"
                )));
            }
            Ok(match def.dtype {
                DType::I8 => f64::from(parsed as u8 as i8),
                DType::I16 => f64::from(parsed as u16 as i16),
                DType::I32 => f64::from(parsed as u32 as i32),
                _ => parsed as f64,
            })
        }
        DisplayMode::RawDec => {
            let v = trimmed
                .parse::<f64>()
                .map_err(|_| EditError::InvalidNumber(trimmed.to_owned()))?;
            if !v.is_finite() {
                return Err(EditError::InvalidNumber("Value must be finite".into()));
            }
            if is_int && (v - v.round()).abs() > 1e-9 {
                return Err(EditError::InvalidNumber(format!(
                    "Integer {:?} rejects fractional value {v}",
                    def.dtype
                )));
            }
            if v < lo || v > hi {
                return Err(EditError::ValueOutOfRange(format!(
                    "{v} outside [{lo}, {hi}]"
                )));
            }
            if def.dtype == DType::F32 && !(v as f32).is_finite() {
                return Err(EditError::ValueOutOfRange("Overflows F32 range".into()));
            }
            Ok(if is_int { v.round() } else { v })
        }
        DisplayMode::Eng | DisplayMode::Delta | DisplayMode::PctDelta => {
            let cleaned = if mode == DisplayMode::PctDelta {
                trimmed.strip_suffix('%').unwrap_or(trimmed).trim()
            } else {
                trimmed
            };
            let parsed = cleaned
                .parse::<f64>()
                .map_err(|_| EditError::InvalidNumber(cleaned.to_owned()))?;
            if !parsed.is_finite() {
                return Err(EditError::InvalidNumber("Value must be finite".into()));
            }
            let target_eng = match mode {
                DisplayMode::Delta => orig_eng + parsed,
                DisplayMode::PctDelta => orig_eng * (1.0 + parsed / 100.0),
                _ => parsed,
            };
            if !target_eng.is_finite() {
                return Err(EditError::InvalidNumber(
                    "Scaled target is non-finite".into(),
                ));
            }
            invert_scaling_for_dtype_strict(&def.scaling.equation, target_eng, def.dtype, None)
                .map_err(|e| EditError::ValueOutOfRange(e.to_string()))
        }
    }
}

pub(crate) fn parse_hex_word_input(
    text: &str,
    kind: DType,
    endian: Endian,
    decimal: bool,
) -> Result<Vec<u8>, EditError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(EditError::InvalidNumber("Empty input".into()));
    }
    let size = kind.byte_size();
    if decimal {
        let v = trimmed
            .parse::<f64>()
            .map_err(|_| EditError::InvalidNumber(trimmed.to_owned()))?;
        if !v.is_finite() {
            return Err(EditError::InvalidNumber("Value must be finite".into()));
        }
        let (lo, hi, is_int) = dtype_numeric_bounds(kind);
        if is_int && (v - v.round()).abs() > 1e-9 {
            return Err(EditError::InvalidNumber(format!(
                "Integer {kind:?} rejects fractional value {v}"
            )));
        }
        if v < lo || v > hi {
            return Err(EditError::ValueOutOfRange(format!(
                "{v} outside [{lo}, {hi}]"
            )));
        }
        encode_raw_exact(if is_int { v.round() } else { v }, kind, endian)
    } else {
        let clean = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);
        let compact: String = clean.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        if compact.is_empty() || !compact.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(EditError::InvalidNumber("Expected hex digits".into()));
        }
        if compact.len() > size * 2 {
            return Err(EditError::ValueOutOfRange(format!(
                "Exceeds {size}-byte width ({} hex digits)",
                size * 2
            )));
        }
        let parsed = u64::from_str_radix(&compact, 16)
            .map_err(|_| EditError::ValueOutOfRange("Hex value overflows word".into()))?;
        let out = match (kind, endian) {
            (DType::U8 | DType::I8, _) => vec![parsed as u8],
            (DType::U16 | DType::I16, Endian::Big) => (parsed as u16).to_be_bytes().to_vec(),
            (DType::U16 | DType::I16, Endian::Little) => (parsed as u16).to_le_bytes().to_vec(),
            (DType::U32 | DType::I32 | DType::F32, Endian::Big) => {
                (parsed as u32).to_be_bytes().to_vec()
            }
            (DType::U32 | DType::I32 | DType::F32, Endian::Little) => {
                (parsed as u32).to_le_bytes().to_vec()
            }
        };
        Ok(out)
    }
}

pub(crate) fn encode_raw_exact(
    raw: f64,
    dtype: DType,
    endian: Endian,
) -> Result<Vec<u8>, EditError> {
    let mut buf = vec![0u8; dtype.byte_size()];
    dtype
        .write_f64(raw, &mut buf, endian)
        .map_err(|e| EditError::ValueOutOfRange(e.to_string()))?;
    Ok(buf)
}

pub(crate) fn encode_raw_masked(
    mem: &MemoryMap,
    off: usize,
    raw: f64,
    def: &MapDef,
) -> Result<Vec<u8>, EditError> {
    let eff_mask = if def.kind == MapKind::Flag {
        Some(def.bit_mask.filter(|&m| m != 0).unwrap_or(1))
    } else {
        def.bit_mask.filter(|&m| m != 0)
    };
    let Some(mask) = eff_mask else {
        return encode_raw_exact(raw, def.dtype, def.endian);
    };
    if def.dtype == DType::F32 {
        return Err(EditError::UnsupportedRepresentation(
            "Bitmask write unsupported on F32".into(),
        ));
    }
    let sz = def.dtype.byte_size();
    let cur = mem.read_window_vec(off, sz);
    if cur.len() < sz {
        return Err(EditError::OffsetOutOfBounds {
            offset: off,
            size: sz,
        });
    }
    let cur_bits = match (def.dtype, def.endian) {
        (DType::U8 | DType::I8, _) => u32::from(cur[0]),
        (DType::U16 | DType::I16, Endian::Big) => u32::from(u16::from_be_bytes([cur[0], cur[1]])),
        (DType::U16 | DType::I16, Endian::Little) => {
            u32::from(u16::from_le_bytes([cur[0], cur[1]]))
        }
        (DType::U32 | DType::I32, Endian::Big) => {
            u32::from_be_bytes([cur[0], cur[1], cur[2], cur[3]])
        }
        (DType::U32 | DType::I32, Endian::Little) => {
            u32::from_le_bytes([cur[0], cur[1], cur[2], cur[3]])
        }
        (DType::F32, _) => unreachable!(),
    };
    let target_bits = raw.round() as i64 as u32;
    let next_bits = (cur_bits & !mask) | (target_bits & mask);
    encode_raw_exact(f64::from(next_bits), def.dtype, def.endian)
}

pub(crate) fn coalesce_ranges(ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut valid: Vec<(usize, usize)> = ranges.iter().copied().filter(|&(s, e)| s < e).collect();
    if valid.is_empty() {
        return Vec::new();
    }
    valid.sort_unstable_by_key(|&(s, e)| (s, e));
    let mut out = Vec::with_capacity(valid.len());
    let (mut cs, mut ce) = valid[0];
    for (s, e) in valid.into_iter().skip(1) {
        if s <= ce {
            ce = ce.max(e);
        } else {
            out.push((cs, ce));
            cs = s;
            ce = e;
        }
    }
    out.push((cs, ce));
    out
}
