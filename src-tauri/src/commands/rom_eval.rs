use super::cell_offset;
use kivi_core::memory_map::MemoryMap;
use kivi_core::types::{DType, Endian};
use kivi_defs::ast::EvalContext;
use kivi_defs::expr::{evaluate_scaling_with_context, resolve_cell_equation};
use kivi_defs::model::MapDef;
use std::collections::HashMap;

fn var_dtype_and_endian(size_bits: u8, flags: u32) -> (DType, Endian) {
    let signed = (flags & 0x01) != 0;
    let little = (flags & 0x02) != 0;
    let is_float = (flags & 0x10000) != 0;
    let endian = if little { Endian::Little } else { Endian::Big };
    let dtype = if is_float && size_bits == 32 {
        DType::F32
    } else {
        match size_bits {
            16 => {
                if signed {
                    DType::I16
                } else {
                    DType::U16
                }
            }
            32 => {
                if signed {
                    DType::I32
                } else {
                    DType::U32
                }
            }
            _ => {
                if signed {
                    DType::I8
                } else {
                    DType::U8
                }
            }
        }
    };
    (dtype, endian)
}

fn normalize_uid_match_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        if let Ok(v) = u64::from_str_radix(hex, 16) {
            return format!("num:{v}");
        }
    }
    if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(v) = trimmed.parse::<u64>() {
            return format!("num:{v}");
        }
    }
    format!("str:{}", trimmed.to_ascii_lowercase())
}

fn find_linked_map<'a>(all_maps: &'a [MapDef], uid_or_name: &str) -> Option<&'a MapDef> {
    let key = normalize_uid_match_key(uid_or_name);
    let trimmed = uid_or_name.trim();
    all_maps.iter().find(|candidate| {
        candidate
            .unique_id
            .as_deref()
            .is_some_and(|u| normalize_uid_match_key(u) == key)
            || candidate.id.eq_ignore_ascii_case(trimmed)
            || candidate.name.eq_ignore_ascii_case(trimmed)
    })
}

pub(super) fn rom_reader_callback(
    mem: &MemoryMap,
    addr: usize,
    bits: u8,
    lsb_first: bool,
    signed: bool,
) -> Result<f64, String> {
    let flags = u32::from(signed) | (u32::from(lsb_first) << 1);
    let (dt, end) = var_dtype_and_endian(bits, flags);
    mem.read_value(addr, dt, end).map_err(|e| e.to_string())
}

pub(crate) fn resolve_math_vars(map_def: &MapDef, mem: &MemoryMap) -> HashMap<String, f64> {
    resolve_math_vars_for_cell(map_def, mem, &[], 0, 0, 0, 0)
}

pub(super) fn resolve_math_vars_for_cell(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    row: usize,
    col: usize,
    base_offset: i64,
    depth: usize,
) -> HashMap<String, f64> {
    let mut vars = HashMap::new();
    for v in &map_def.math_vars {
        if v.kind == "address" {
            if let Some(addr) = v.address {
                let (dt, end) = var_dtype_and_endian(v.size_bits, v.flags);
                if let Ok(val) = mem.read_value(addr, dt, end) {
                    if val.is_finite() {
                        vars.insert(v.id.clone(), val);
                    }
                }
            }
        } else if v.kind == "link" && depth < 8 {
            if let Some(ref link_id) = v.link_id {
                if let Ok(val) = eval_linked_map_cell(
                    all_maps,
                    mem,
                    link_id,
                    row,
                    col,
                    false,
                    base_offset,
                    depth + 1,
                ) {
                    if val.is_finite() {
                        vars.insert(v.id.clone(), val);
                    }
                }
            }
        }
    }
    vars
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_linked_map_cell(
    all_maps: &[MapDef],
    mem: &MemoryMap,
    uid_or_name: &str,
    r: usize,
    c: usize,
    precalc: bool,
    base_offset: i64,
    depth: usize,
) -> Result<f64, String> {
    if depth > 8 {
        return Err("THAT() recursion depth limit (8) exceeded".to_string());
    }
    let target = find_linked_map(all_maps, uid_or_name)
        .ok_or_else(|| format!("Linked object '{uid_or_name}' not found"))?;
    let rr = if target.rows <= 1 {
        0
    } else {
        r.min(target.rows - 1)
    };
    let cc = if target.cols <= 1 {
        0
    } else {
        c.min(target.cols - 1)
    };
    let elem_bytes = target.dtype.byte_size();
    let offset = cell_offset(target, rr, cc, elem_bytes);
    if offset < 0 {
        return Err(format!("Linked cell ({rr},{cc}) resolves to negative offset"));
    }
    let off = offset as usize;
    let raw = mem
        .read_value(off, target.dtype, target.endian)
        .map_err(|e| e.to_string())?;
    if precalc {
        return Ok(raw);
    }
    let vars = resolve_math_vars_for_cell(target, mem, all_maps, rr, cc, base_offset, depth);
    let (eq, _) = resolve_cell_equation(target, rr, cc);
    let cell_reader = |cr: usize, cc_idx: usize, use_raw: bool| {
        resolve_cell_ref(target, mem, &vars, cr, cc_idx, use_raw)
    };
    let rom_reader = |addr: usize, bits: u8, lsb: bool, signed: bool| {
        rom_reader_callback(mem, addr, bits, lsb, signed)
    };
    let that_reader = |sub_uid: &str, tr: usize, tc: usize, sub_pre: bool, next_depth: usize| {
        eval_linked_map_cell(all_maps, mem, sub_uid, tr, tc, sub_pre, base_offset, next_depth)
    };
    let ctx = EvalContext {
        row: rr,
        col: cc,
        rows: target.rows,
        cols: target.cols,
        cell_address: off,
        base_offset,
        eval_depth: depth,
        vars: Some(&vars),
        cell_reader: Some(&cell_reader),
        rom_reader: Some(&rom_reader),
        that_reader: Some(&that_reader),
    };
    evaluate_scaling_with_context(eq, raw, &ctx).map_err(|e| e.to_string())
}

pub(crate) fn resolve_cell_ref(
    map_def: &MapDef,
    mem: &MemoryMap,
    vars: &HashMap<String, f64>,
    r: usize,
    col: usize,
    use_raw: bool,
) -> Result<f64, String> {
    if r >= map_def.rows || col >= map_def.cols {
        return Err(format!("Cell ({r},{col}) out of bounds"));
    }
    let elem_bytes = map_def.dtype.byte_size();
    let offset = cell_offset(map_def, r, col, elem_bytes);
    if offset < 0 {
        return Err(format!("Cell ({r},{col}) resolves to negative offset"));
    }
    let off = offset as usize;
    let raw = mem
        .read_value(off, map_def.dtype, map_def.endian)
        .map_err(|e| e.to_string())?;
    if use_raw {
        return Ok(raw);
    }
    let (eq, _) = resolve_cell_equation(map_def, r, col);
    let rom_reader = |addr: usize, bits: u8, lsb: bool, signed: bool| {
        rom_reader_callback(mem, addr, bits, lsb, signed)
    };
    let ctx = EvalContext {
        row: r,
        col,
        rows: map_def.rows,
        cols: map_def.cols,
        cell_address: off,
        vars: Some(vars),
        rom_reader: Some(&rom_reader),
        ..Default::default()
    };
    evaluate_scaling_with_context(eq, raw, &ctx).map_err(|e| e.to_string())
}

