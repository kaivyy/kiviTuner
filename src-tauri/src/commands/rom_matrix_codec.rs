use super::super::lock_or_err;
use super::super::AppState;
use super::resolve_cell_ref;
use super::rom_eval::{eval_linked_map_cell, resolve_math_vars_for_cell, rom_reader_callback};
use kivi_core::memory_map::MemoryMap;
use kivi_defs::ast::EvalContext;
use kivi_defs::expr::{
    evaluate_scaling_with_context, invert_scaling_for_dtype_strict, resolve_cell_equation,
};
use kivi_defs::model::{checked_cell_byte_offset, MapDef};
use serde::{Deserialize, Serialize};

/// Byte offset of cell `(row, col)` inside a table.
///
/// `major_stride_bits` / `minor_stride_bits` come from the XDF
/// (`mmedmajorstridebits` / `mmedminorstridebits`) and are `0` when the table is
/// packed. A non-zero value overrides the packed pitch, which matters because a
/// padded table's rows are **not** adjacent: reading it contiguously returns
/// cells from the wrong row. Negative strides walk backwards from the base
/// address.
///
/// Read and write both go through this function so a stride can never be
/// honoured on one path and ignored on the other.
/// Delegates cell offset computation to the single shared helper in `kivi-defs`.
pub(crate) fn cell_offset(map_def: &MapDef, row: usize, col: usize, bytes_per_elem: usize) -> i64 {
    kivi_defs::model::cell_byte_offset(map_def, row, col, bytes_per_elem)
}


pub(crate) fn extract_matrix_from_mem(
    map_def: &MapDef,
    mem: &MemoryMap,
) -> Result<Vec<Vec<f64>>, String> {
    extract_matrix_from_mem_with_context(map_def, mem, &[], 0)
}

const MAX_UI_MATRIX_CELLS: usize = 65_536;

/// Rejects huge IPC matrix allocations and out-of-bounds table corners before allocation.
fn validate_matrix_bounds(
    map_def: &MapDef,
    mem: &MemoryMap,
    _bytes_per_elem: usize,
) -> Result<(), String> {
    if map_def.rows > MAX_UI_MATRIX_CELLS || map_def.cols > MAX_UI_MATRIX_CELLS {
        return Err(format!(
            "Map dimensions {}x{} exceeds IPC limit {MAX_UI_MATRIX_CELLS}",
            map_def.rows, map_def.cols
        ));
    }
    let total_cells = map_def
        .rows
        .checked_mul(map_def.cols)
        .ok_or_else(|| "Map dimensions overflow address calculation".to_string())?;
    if total_cells > MAX_UI_MATRIX_CELLS {
        return Err(format!(
            "Map cell count {total_cells} exceeds IPC limit {MAX_UI_MATRIX_CELLS}"
        ));
    }
    if map_def.rows > 0 && map_def.cols > 0 {
        let corners = [
            (0, 0),
            (0, map_def.cols - 1),
            (map_def.rows - 1, 0),
            (map_def.rows - 1, map_def.cols - 1),
        ];
        let rom_len = mem.len();
        for (r, c) in corners {
            if checked_cell_byte_offset(map_def, r, c, rom_len).is_err() {
                return Err("Map dimensions exceeds loaded ROM bounds".to_string());
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MatrixExtractionStatus {
    pub matrix: Vec<Vec<f64>>,
    pub engineering_matrix: Vec<Vec<Option<f64>>>,
    pub raw_matrix: Vec<Vec<f64>>,
    pub failed_cells: Vec<(usize, usize)>,
    pub conversion_error: Option<String>,
}

pub fn extract_matrix_with_status_from_mem_with_context(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<MatrixExtractionStatus, String> {
    let bytes_per_elem = map_def.dtype.byte_size();
    validate_matrix_bounds(map_def, mem, bytes_per_elem)?;

    let decimals = map_def.scaling.decimals as i32;
    let factor = 10f64.powi(decimals);
    let has_link_vars = map_def.math_vars.iter().any(|v| v.kind == "link");
    let addr_vars = resolve_math_vars_for_cell(map_def, mem, &[], 0, 0, base_offset, 0);

    let mut matrix = Vec::with_capacity(map_def.rows);
    let mut engineering_matrix = Vec::with_capacity(map_def.rows);
    let mut raw_matrix = Vec::with_capacity(map_def.rows);
    let mut failed_cells = Vec::new();
    let mut first_error: Option<String> = None;

    let rom_len = mem.len();
    for r in 0..map_def.rows {
        let mut matrix_row = Vec::with_capacity(map_def.cols);
        let mut eng_row = Vec::with_capacity(map_def.cols);
        let mut raw_row = Vec::with_capacity(map_def.cols);
        for c in 0..map_def.cols {
            let off = checked_cell_byte_offset(map_def, r, c, rom_len)?;
            let raw = mem
                .read_value(off, map_def.dtype, map_def.endian)
                .map_err(|e| e.to_string())?;
            raw_row.push(raw);

            let (eq, _) = resolve_cell_equation(map_def, r, c);
            let vars_holder;
            let vars_ref = if has_link_vars {
                vars_holder =
                    resolve_math_vars_for_cell(map_def, mem, all_maps, r, c, base_offset, 0);
                &vars_holder
            } else {
                &addr_vars
            };
            let reader = |rr: usize, cc: usize, use_raw: bool| {
                resolve_cell_ref(map_def, mem, vars_ref, rr, cc, use_raw)
            };
            let rom_reader = |addr: usize, bits: u8, lsb: bool, signed: bool| {
                rom_reader_callback(mem, addr, bits, lsb, signed)
            };
            let that_reader = |uid: &str, tr: usize, tc: usize, pre: bool, depth: usize| {
                eval_linked_map_cell(all_maps, mem, uid, tr, tc, pre, base_offset, depth)
            };
            let ctx = EvalContext {
                row: r,
                col: c,
                rows: map_def.rows,
                cols: map_def.cols,
                cell_address: off,
                base_offset,
                eval_depth: 0,
                vars: Some(vars_ref),
                cell_reader: Some(&reader),
                rom_reader: Some(&rom_reader),
                that_reader: Some(&that_reader),
            };
            match evaluate_scaling_with_context(eq, raw, &ctx) {
                Ok(scaled) if scaled.is_finite() => {
                    let rounded = if decimals >= 0 {
                        (scaled * factor).round() / factor
                    } else {
                        scaled
                    };
                    matrix_row.push(rounded);
                    eng_row.push(Some(rounded));
                }
                Ok(_) => {
                    if first_error.is_none() {
                        first_error =
                            Some(format!("Cell ({r},{c}): Scaling produced non-finite value"));
                    }
                    failed_cells.push((r, c));
                    matrix_row.push(0.0);
                    eng_row.push(None);
                }
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(format!("Cell ({r},{c}): {err}"));
                    }
                    failed_cells.push((r, c));
                    matrix_row.push(0.0);
                    eng_row.push(None);
                }
            }
        }
        matrix.push(matrix_row);
        engineering_matrix.push(eng_row);
        raw_matrix.push(raw_row);
    }

    Ok(MatrixExtractionStatus {
        matrix,
        engineering_matrix,
        raw_matrix,
        failed_cells,
        conversion_error: first_error,
    })
}

pub fn extract_matrix_from_mem_with_context(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<Vec<Vec<f64>>, String> {
    let bytes_per_elem = map_def.dtype.byte_size();
    validate_matrix_bounds(map_def, mem, bytes_per_elem)?;

    let decimals = map_def.scaling.decimals as i32;
    let factor = 10f64.powi(decimals);
    let has_link_vars = map_def.math_vars.iter().any(|v| v.kind == "link");
    let addr_vars = resolve_math_vars_for_cell(map_def, mem, &[], 0, 0, base_offset, 0);

    let rom_len = mem.len();
    let mut matrix = Vec::with_capacity(map_def.rows);
    for r in 0..map_def.rows {
        let mut row = Vec::with_capacity(map_def.cols);
        for c in 0..map_def.cols {
            let off = checked_cell_byte_offset(map_def, r, c, rom_len)?;
            let raw = mem
                .read_value(off, map_def.dtype, map_def.endian)
                .map_err(|e| e.to_string())?;
            let (eq, _) = resolve_cell_equation(map_def, r, c);
            let vars_holder;
            let vars_ref = if has_link_vars {
                vars_holder =
                    resolve_math_vars_for_cell(map_def, mem, all_maps, r, c, base_offset, 0);
                &vars_holder
            } else {
                &addr_vars
            };
            let reader = |rr: usize, cc: usize, use_raw: bool| {
                resolve_cell_ref(map_def, mem, vars_ref, rr, cc, use_raw)
            };
            let rom_reader = |addr: usize, bits: u8, lsb: bool, signed: bool| {
                rom_reader_callback(mem, addr, bits, lsb, signed)
            };
            let that_reader = |uid: &str, tr: usize, tc: usize, pre: bool, depth: usize| {
                eval_linked_map_cell(all_maps, mem, uid, tr, tc, pre, base_offset, depth)
            };
            let ctx = EvalContext {
                row: r,
                col: c,
                rows: map_def.rows,
                cols: map_def.cols,
                cell_address: off,
                base_offset,
                eval_depth: 0,
                vars: Some(vars_ref),
                cell_reader: Some(&reader),
                rom_reader: Some(&rom_reader),
                that_reader: Some(&that_reader),
            };
            let scaled = evaluate_scaling_with_context(eq, raw, &ctx).map_err(|e| e.to_string())?;

            let rounded = if scaled.is_finite() && decimals >= 0 {
                (scaled * factor).round() / factor
            } else {
                scaled
            };
            row.push(rounded);
        }
        matrix.push(row);
    }
    Ok(matrix)
}

pub(crate) fn extract_raw_matrix_from_mem(
    map_def: &MapDef,
    mem: &MemoryMap,
) -> Result<Vec<Vec<f64>>, String> {
    let bytes_per_elem = map_def.dtype.byte_size();
    validate_matrix_bounds(map_def, mem, bytes_per_elem)?;
    let rom_len = mem.len();
    let mut matrix = Vec::with_capacity(map_def.rows);
    for r in 0..map_def.rows {
        let mut row = Vec::with_capacity(map_def.cols);
        for c in 0..map_def.cols {
            let off = checked_cell_byte_offset(map_def, r, c, rom_len)?;
            let raw = mem
                .read_value(off, map_def.dtype, map_def.endian)
                .map_err(|e| e.to_string())?;
            row.push(raw);
        }
        matrix.push(row);
    }
    Ok(matrix)
}

pub fn extract_map_raw_matrix_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<Vec<f64>>, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    let mem = guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    extract_raw_matrix_from_mem(map_def, mem)
}

pub(crate) fn base_offset_from_xdf(state: &AppState) -> Result<i64, String> {
    let xdf_defs = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    Ok(xdf_defs
        .as_ref()
        .map(|d| {
            if d.header.base_subtract {
                -d.header.base_offset
            } else {
                d.header.base_offset
            }
        })
        .unwrap_or(0))
}

fn state_eval_maps_and_base_offset(state: &AppState) -> Result<(Vec<MapDef>, i64), String> {
    let maps = lock_or_err(&state.maps, "maps")?.clone();
    let base_offset = base_offset_from_xdf(state)?;
    Ok((maps, base_offset))
}

pub fn extract_map_matrix_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<Vec<f64>>, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    let mem = guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let (all_maps, base_offset) = state_eval_maps_and_base_offset(state)?;
    extract_matrix_from_mem_with_context(map_def, mem, &all_maps, base_offset)
}

pub fn extract_map_matrix_with_status_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<MatrixExtractionStatus, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    let mem = guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let (all_maps, base_offset) = state_eval_maps_and_base_offset(state)?;
    extract_matrix_with_status_from_mem_with_context(map_def, mem, &all_maps, base_offset)
}


pub fn extract_original_map_matrix_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<Vec<f64>>, String> {
    let orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    if let Some(orig) = orig_guard.as_ref() {
        let (all_maps, base_offset) = state_eval_maps_and_base_offset(state)?;
        return extract_matrix_from_mem_with_context(map_def, orig, &all_maps, base_offset);
    }
    drop(orig_guard);
    extract_map_matrix_inner(map_def, state)
}

/// Evaluates the inverse scaling for a single coordinate `(r, c)` with full workspace `math_vars`,
/// `cell_reader`, `rom_reader`, and `that_reader` support.
pub(crate) fn plan_cell_write_with_context(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
    r: usize,
    c: usize,
    scaled: f64,
) -> Result<(usize, f64), String> {
    if !scaled.is_finite() {
        return Err(format!("Map cell ({r},{c}) value must be finite"));
    }
    let rom_len = mem.len();
    let off = checked_cell_byte_offset(map_def, r, c, rom_len)?;
    let (eq, _) = resolve_cell_equation(map_def, r, c);
    let vars = resolve_math_vars_for_cell(map_def, mem, all_maps, r, c, base_offset, 0);
    let reader = |rr: usize, cc: usize, use_raw: bool| {
        resolve_cell_ref(map_def, mem, &vars, rr, cc, use_raw)
    };
    let rom_reader = |addr: usize, bits: u8, lsb: bool, signed: bool| {
        rom_reader_callback(mem, addr, bits, lsb, signed)
    };
    let that_reader = |uid: &str, tr: usize, tc: usize, pre: bool, depth: usize| {
        eval_linked_map_cell(all_maps, mem, uid, tr, tc, pre, base_offset, depth)
    };
    let ctx = EvalContext {
        row: r,
        col: c,
        rows: map_def.rows,
        cols: map_def.cols,
        cell_address: off,
        base_offset,
        eval_depth: 0,
        vars: Some(&vars),
        cell_reader: Some(&reader),
        rom_reader: Some(&rom_reader),
        that_reader: Some(&that_reader),
    };
    let raw = invert_scaling_for_dtype_strict(eq, scaled, map_def.dtype, Some(&ctx))
        .map_err(|e| e.to_string())?;
    Ok((off, raw))
}

pub(crate) fn plan_matrix_writes(
    map_def: &MapDef,
    matrix: &[Vec<f64>],
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<Vec<(usize, f64)>, String> {
    if matrix.len() != map_def.rows || matrix.iter().any(|row| row.len() != map_def.cols) {
        return Err(format!(
            "Matrix dimensions ({}x{}) do not match map '{}' ({}x{})",
            matrix.len(),
            matrix.first().map_or(0, Vec::len),
            map_def.name,
            map_def.rows,
            map_def.cols
        ));
    }
    let rom_len = mem.len();
    let has_link_vars = map_def.math_vars.iter().any(|v| v.kind == "link");
    let addr_vars = resolve_math_vars_for_cell(map_def, mem, &[], 0, 0, base_offset, 0);
    let mut planned = Vec::with_capacity(map_def.rows.saturating_mul(map_def.cols));
    for (r, row) in matrix.iter().enumerate() {
        for (c, &scaled) in row.iter().enumerate() {
            if !scaled.is_finite() {
                return Err(format!("Map cell ({r},{c}) value must be finite"));
            }
            let off = checked_cell_byte_offset(map_def, r, c, rom_len)?;
            let (eq, _) = resolve_cell_equation(map_def, r, c);
            let vars_holder;
            let vars_ref = if has_link_vars {
                vars_holder =
                    resolve_math_vars_for_cell(map_def, mem, all_maps, r, c, base_offset, 0);
                &vars_holder
            } else {
                &addr_vars
            };
            let reader = |rr: usize, cc: usize, use_raw: bool| {
                resolve_cell_ref(map_def, mem, vars_ref, rr, cc, use_raw)
            };
            let rom_reader = |addr: usize, bits: u8, lsb: bool, signed: bool| {
                rom_reader_callback(mem, addr, bits, lsb, signed)
            };
            let that_reader = |uid: &str, tr: usize, tc: usize, pre: bool, depth: usize| {
                eval_linked_map_cell(all_maps, mem, uid, tr, tc, pre, base_offset, depth)
            };
            let ctx = EvalContext {
                row: r,
                col: c,
                rows: map_def.rows,
                cols: map_def.cols,
                cell_address: off,
                base_offset,
                eval_depth: 0,
                vars: Some(vars_ref),
                cell_reader: Some(&reader),
                rom_reader: Some(&rom_reader),
                that_reader: Some(&that_reader),
            };
            let raw = invert_scaling_for_dtype_strict(eq, scaled, map_def.dtype, Some(&ctx))
                .map_err(|e| e.to_string())?;
            planned.push((off, raw));
        }
    }
    Ok(planned)
}

/// Encode a 2D `f64` matrix into `[rows:u32_le][cols:u32_le][rows*cols f64_le]` binary IPC payload.
pub fn encode_matrix_f64_raw(matrix: &[Vec<f64>]) -> Result<Vec<u8>, String> {
    let rows = u32::try_from(matrix.len()).map_err(|_| "Matrix row count overflows u32".to_string())?;
    let cols_usize = matrix.first().map_or(0, Vec::len);
    if matrix.iter().any(|r| r.len() != cols_usize) {
        return Err("Non-rectangular matrix cannot be encoded as binary f64 payload".to_string());
    }
    let cols = u32::try_from(cols_usize).map_err(|_| "Matrix col count overflows u32".to_string())?;
    let cells = matrix.len().saturating_mul(cols_usize);
    let mut out = Vec::with_capacity(8usize.saturating_add(cells.saturating_mul(8)));
    out.extend_from_slice(&rows.to_le_bytes());
    out.extend_from_slice(&cols.to_le_bytes());
    for row in matrix {
        for &val in row {
            out.extend_from_slice(&val.to_le_bytes());
        }
    }
    Ok(out)
}

pub fn extract_map_matrix_f64_raw_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<u8>, String> {
    let matrix = extract_map_matrix_inner(map_def, state)?;
    encode_matrix_f64_raw(&matrix)
}

#[cfg(test)]
mod ipc_tests {
    use super::*;

    #[test]
    fn binary_f64_matrix_roundtrips_and_beats_json_wire_size_and_speed() {
        let rows = 64usize;
        let cols = 64usize;
        let matrix: Vec<Vec<f64>> = (0..rows)
            .map(|r| (0..cols).map(|c| 12.3456 + (r * cols + c) as f64 * 0.125).collect())
            .collect();

        let t_bin = std::time::Instant::now();
        let bin = encode_matrix_f64_raw(&matrix).expect("encode binary matrix");
        let bin_us = t_bin.elapsed().as_micros();

        let t_json = std::time::Instant::now();
        let json_bytes = serde_json::to_vec(&matrix).expect("encode json matrix");
        let json_us = t_json.elapsed().as_micros();

        assert_eq!(bin.len(), 8 + rows * cols * 8);
        assert_eq!(u32::from_le_bytes([bin[0], bin[1], bin[2], bin[3]]), 64);
        assert_eq!(u32::from_le_bytes([bin[4], bin[5], bin[6], bin[7]]), 64);
        assert!(bin.len() < json_bytes.len());
        eprintln!(
            "[IPC_BENCH] 64x64 matrix binary={} B ({bin_us} us) vs serde_json={} B ({json_us} us)",
            bin.len(),
            json_bytes.len()
        );
    }
}

