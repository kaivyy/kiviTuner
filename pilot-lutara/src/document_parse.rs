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
            if matches!(def.dtype, DType::F32) || def.dtype.byte_size() >= 8 {
                return Err(EditError::UnsupportedRepresentation(
                    "RawHex editing unsupported for floating-point/64-bit types".into(),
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
                #[allow(unreachable_patterns)]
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
            #[allow(unreachable_patterns)]
            (_, Endian::Big) => parsed.to_be_bytes().to_vec(),
            #[allow(unreachable_patterns)]
            (_, Endian::Little) => parsed.to_le_bytes().to_vec(),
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
        #[allow(unreachable_patterns)]
        _ => {
            return Err(EditError::UnsupportedRepresentation(
                "Bitmask write unsupported for this data type".into(),
            ));
        }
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

/// Clusters modified byte offsets directly in O(k log k) without flattening a large ROM.
pub(crate) fn cluster_from_offsets(
    original: &MemoryMap,
    shadow: &MemoryMap,
    changed_ranges: &[(usize, usize)],
    defs: &[MapDef],
) -> Vec<crate::fixture::DiffCluster> {
    if changed_ranges.is_empty() {
        return Vec::new();
    }
    let gap = 4usize;
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(changed_ranges.len());
    let (mut cs, mut ce) = changed_ranges[0];
    for &(s, e) in &changed_ranges[1..] {
        if s <= ce.saturating_add(gap) {
            ce = ce.max(e);
        } else {
            merged.push((cs, ce));
            cs = s;
            ce = e;
        }
    }
    merged.push((cs, ce));

    merged
        .into_iter()
        .map(|(start, end)| {
            let len = end.saturating_sub(start).min(4096);
            let orig_slice = original.read_window_vec(start, len);
            let shad_slice = shadow.read_window_vec(start, len);
            let mut changed_bytes = 0usize;
            let mut max_delta = 0i32;
            let mut sum_abs = 0u64;
            let mut first_old = 0u8;
            let mut first_new = 0u8;
            for (o, n) in orig_slice.iter().zip(shad_slice.iter()) {
                if o != n {
                    if changed_bytes == 0 {
                        first_old = *o;
                        first_new = *n;
                    }
                    let d = i32::from(*n) - i32::from(*o);
                    if d.abs() > max_delta.abs() {
                        max_delta = d;
                    }
                    sum_abs += u64::from(d.unsigned_abs());
                    changed_bytes += 1;
                }
            }
            let mean_delta = if changed_bytes > 0 {
                sum_abs as f64 / changed_bytes as f64
            } else {
                0.0
            };
            let matched = defs.iter().find(|d| {
                let d_end = d.address.saturating_add(
                    d.rows
                        .saturating_mul(d.cols)
                        .saturating_mul(d.dtype.byte_size()),
                );
                start < d_end && end > d.address
            });
            let (label, kind) = if let Some(m) = matched {
                let kind = match m.kind {
                    MapKind::Table if m.rows == 1 || m.cols == 1 => "Axis 1D",
                    MapKind::Table => "Table 2D",
                    MapKind::Function => "Curve 1D",
                    MapKind::Constant | MapKind::Flag => "Scalar",
                };
                (m.name.clone(), kind)
            } else {
                ("Unmapped ROM region".to_owned(), "Unmapped")
            };
            crate::fixture::DiffCluster {
                start,
                end,
                changed_bytes,
                max_delta,
                mean_delta,
                label,
                kind,
                first_old,
                first_new,
            }
        })
        .collect()
}

/// Streaming IEEE 802.3 CRC32 update backed by `crc32fast` (`initial = 0`, finalized output).
pub(crate) fn crc32_update(crc: u32, data: &[u8]) -> u32 {
    kivi_checksum::compute_crc32_with_initial(data, crc)
}

pub(crate) fn window_mod256(mem: &MemoryMap, ranges: &[(usize, usize)]) -> u8 {
    let mut sum = 0u8;
    for &(s, e) in ranges {
        let len = e.saturating_sub(s);
        if len > 0 {
            for b in mem.read_window_vec(s, len) {
                sum = sum.wrapping_add(b);
            }
        }
    }
    sum
}

pub(crate) fn extract_matrix_from_mem(
    mem: &MemoryMap,
    def: &MapDef,
    scaled: bool,
) -> Result<Vec<Vec<f64>>, EditError> {
    let mut out = Vec::with_capacity(def.rows);
    for r in 0..def.rows {
        let mut row = Vec::with_capacity(def.cols);
        for c in 0..def.cols {
            let off = kivi_defs::model::checked_cell_byte_offset(def, r, c, mem.len())
                .map_err(|_| EditError::CellOutOfBounds { row: r, col: c })?;
            let raw = mem.read_value(off, def.dtype, def.endian).map_err(|_| {
                EditError::OffsetOutOfBounds {
                    offset: off,
                    size: def.dtype.byte_size(),
                }
            })?;
            let val = if scaled {
                kivi_defs::expr::evaluate_scaling(&def.scaling.equation, raw)
                    .map_err(|e| EditError::ScalingError(e.to_string()))?
            } else {
                raw
            };
            row.push(val);
        }
        out.push(row);
    }
    Ok(out)
}

pub(crate) fn plan_selection_writes_for_mem(
    mem: &MemoryMap,
    def: &MapDef,
    sel: CellSelection,
    matrix: &[Vec<f64>],
    scaled: bool,
) -> Result<Vec<(usize, Vec<u8>)>, EditError> {
    let mut planned = Vec::new();
    for (r, row_vals) in matrix
        .iter()
        .enumerate()
        .take(sel.row_end + 1)
        .skip(sel.row_start)
    {
        for (c, &val) in row_vals
            .iter()
            .enumerate()
            .take(sel.col_end + 1)
            .skip(sel.col_start)
        {
            let off = kivi_defs::model::checked_cell_byte_offset(def, r, c, mem.len())
                .map_err(|_| EditError::CellOutOfBounds { row: r, col: c })?;
            if !val.is_finite() {
                return Err(EditError::InvalidNumber("Non-finite cell result".into()));
            }
            let raw = if scaled {
                invert_scaling_for_dtype_strict(&def.scaling.equation, val, def.dtype, None)
                    .map_err(|e| EditError::ValueOutOfRange(e.to_string()))?
            } else {
                let (lo, hi, is_int) = dtype_numeric_bounds(def.dtype);
                if val < lo || val > hi {
                    return Err(EditError::ValueOutOfRange(format!(
                        "{val} outside [{lo}, {hi}]"
                    )));
                }
                if is_int {
                    val.round()
                } else {
                    val
                }
            };
            let encoded = encode_raw_masked(mem, off, raw, def)?;
            planned.push((off, encoded));
        }
    }
    Ok(planned)
}

/// Validates and plans a single ROM-backed axis breakpoint write while enforcing
/// strict ascending monotonicity across neighboring breakpoints.
pub(crate) fn plan_axis_breakpoint_write(
    mem_len: usize,
    def: &MapDef,
    is_y: bool,
    idx: usize,
    new_eng: f64,
) -> Result<(usize, Vec<u8>, f64), EditError> {
    if !new_eng.is_finite() {
        return Err(EditError::InvalidNumber("Axis value must be finite".into()));
    }
    let axis = if is_y {
        def.y_axis.as_ref()
    } else {
        def.x_axis.as_ref()
    }
    .ok_or_else(|| EditError::ReadOnlyMap("Axis metadata missing".into()))?;
    let base_addr = if axis.address > 0 {
        axis.address
    } else {
        return Err(EditError::ReadOnlyMap(
            "Axis has no ROM address (read-only)".into(),
        ));
    };
    if idx >= axis.values.len() {
        return Err(EditError::CellOutOfBounds {
            row: usize::from(is_y) * idx,
            col: usize::from(!is_y) * idx,
        });
    }
    let raw = invert_scaling_for_dtype_strict(&axis.scaling.equation, new_eng, axis.dtype, None)
        .map_err(|e| EditError::ValueOutOfRange(e.to_string()))?;
    let actual_eng = kivi_defs::expr::evaluate_scaling(&axis.scaling.equation, raw)
        .map_err(|e| EditError::ScalingError(e.to_string()))?;
    if !actual_eng.is_finite() {
        return Err(EditError::InvalidNumber(
            "Scaled axis value non-finite".into(),
        ));
    }
    if idx > 0 && actual_eng <= axis.values[idx - 1] {
        return Err(EditError::ValueOutOfRange(format!(
            "Breakpoint {actual_eng:.2} must be > previous ({:.2})",
            axis.values[idx - 1]
        )));
    }
    if idx + 1 < axis.values.len() && actual_eng >= axis.values[idx + 1] {
        return Err(EditError::ValueOutOfRange(format!(
            "Breakpoint {actual_eng:.2} must be < next ({:.2})",
            axis.values[idx + 1]
        )));
    }
    let off = base_addr
        .checked_add(idx.saturating_mul(axis.dtype.byte_size()))
        .ok_or(EditError::OffsetOutOfBounds {
            offset: base_addr,
            size: axis.dtype.byte_size(),
        })?;
    if off
        .checked_add(axis.dtype.byte_size())
        .is_none_or(|e| e > mem_len)
    {
        return Err(EditError::OffsetOutOfBounds {
            offset: off,
            size: axis.dtype.byte_size(),
        });
    }
    let encoded = encode_raw_exact(raw, axis.dtype, axis.endian)?;
    Ok((off, encoded, actual_eng))
}

/// Plans a diff between paged `shadow` and `target_bytes` using bounded 256 KiB chunks
/// so `shadow.flat_cache` is never allocated.
pub(crate) fn plan_snapshot_diff_mem(
    shadow: &MemoryMap,
    target_bytes: &[u8],
) -> Result<Vec<(usize, Vec<u8>)>, EditError> {
    if target_bytes.len() != shadow.len() {
        return Err(EditError::OffsetOutOfBounds {
            offset: target_bytes.len(),
            size: shadow.len(),
        });
    }
    const CHUNK: usize = 256 * 1024;
    let mut planned: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut off = 0usize;
    while off < target_bytes.len() {
        let take = (target_bytes.len() - off).min(CHUNK);
        let cur = shadow.read_window_vec(off, take);
        let tgt = &target_bytes[off..off + take];
        let mut i = 0usize;
        while i < take {
            if cur[i] == tgt[i] {
                i += 1;
                continue;
            }
            let start = i;
            while i < take && cur[i] != tgt[i] {
                i += 1;
            }
            let abs_start = off + start;
            if let Some((last_off, last_vec)) = planned.last_mut() {
                if last_off.saturating_add(last_vec.len()) == abs_start {
                    last_vec.extend_from_slice(&tgt[start..i]);
                    continue;
                }
            }
            planned.push((abs_start, tgt[start..i].to_vec()));
        }
        off += take;
    }
    Ok(planned)
}

pub(crate) fn format_raw_hex(dtype: DType, raw: f64) -> String {
    match dtype {
        DType::U8 => format!("0x{:02X}", raw.round() as u8),
        DType::I8 => format!("0x{:02X}", (raw.round() as i8) as u8),
        DType::U16 => format!("0x{:04X}", raw.round() as u16),
        DType::I16 => format!("0x{:04X}", (raw.round() as i16) as u16),
        DType::U32 => format!("0x{:08X}", raw.round() as u32),
        DType::I32 => format!("0x{:08X}", (raw.round() as i32) as u32),
        DType::F32 => format!("0x{:08X}", (raw as f32).to_bits()),
        #[allow(unreachable_patterns)]
        _ => format!("0x{:016X}", (raw.round() as i64) as u64),
    }
}

pub(crate) fn format_word_hex(raw: &[u8], kind: DType, endian: Endian) -> String {
    match (kind, endian) {
        (DType::U8 | DType::I8, _) => format!("{:02X}", raw[0]),
        (DType::U16 | DType::I16, Endian::Big) => {
            format!("{:04X}", u16::from_be_bytes([raw[0], raw[1]]))
        }
        (DType::U16 | DType::I16, Endian::Little) => {
            format!("{:04X}", u16::from_le_bytes([raw[0], raw[1]]))
        }
        (DType::U32 | DType::I32 | DType::F32, Endian::Big) => {
            format!(
                "{:08X}",
                u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]])
            )
        }
        (DType::U32 | DType::I32 | DType::F32, Endian::Little) => {
            format!(
                "{:08X}",
                u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
            )
        }
        #[allow(unreachable_patterns)]
        (_, Endian::Big) if raw.len() >= 8 => format!(
            "{:016X}",
            u64::from_be_bytes([raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7]])
        ),
        #[allow(unreachable_patterns)]
        (_, Endian::Little) if raw.len() >= 8 => format!(
            "{:016X}",
            u64::from_le_bytes([raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7]])
        ),
        #[allow(unreachable_patterns)]
        _ => raw.iter().map(|b| format!("{b:02X}")).collect(),
    }
}
