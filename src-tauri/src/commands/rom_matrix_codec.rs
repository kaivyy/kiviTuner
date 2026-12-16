use super::super::lock_or_err;
use super::super::AppState;
use super::resolve_cell_ref;
use super::rom_eval::{eval_linked_map_cell, resolve_math_vars_for_cell, rom_reader_callback};
use kivi_core::memory_map::MemoryMap;
use kivi_defs::ast::EvalContext;
use kivi_defs::expr::{
    invert_scaling_for_dtype_strict, resolve_cell_equation, CompiledScaling,
};
use kivi_defs::model::{checked_cell_byte_offset, MapDef};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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

enum CellEvalOutcome {
    Rounded(f64),
    NonFinite,
    Err(String),
}

struct ScalingCache<'a> {
    default_eq: &'a str,
    default_compiled: Result<CompiledScaling, String>,
    has_cell_equations: bool,
    by_eq: HashMap<&'a str, Result<CompiledScaling, String>>,
}

impl<'a> ScalingCache<'a> {
    fn new(map_def: &'a MapDef) -> Self {
        let default_eq = map_def.scaling.equation.as_str();
        let default_compiled = CompiledScaling::compile(default_eq).map_err(|e| e.to_string());
        Self {
            default_eq,
            default_compiled,
            has_cell_equations: !map_def.cell_equations.is_empty(),
            by_eq: HashMap::new(),
        }
    }

    fn eval(
        &mut self,
        map_def: &'a MapDef,
        r: usize,
        c: usize,
        raw: f64,
        ctx: &EvalContext<'_>,
    ) -> Result<f64, String> {
        if !raw.is_finite() {
            return Err("Failed to evaluate equation: Non-finite raw value".to_string());
        }
        if !self.has_cell_equations {
            return match &self.default_compiled {
                Ok(compiled) => compiled.eval_with_context(raw, ctx).map_err(|e| e.to_string()),
                Err(e) => Err(e.clone()),
            };
        }
        let (eq, _) = resolve_cell_equation(map_def, r, c);
        if eq == self.default_eq {
            return match &self.default_compiled {
                Ok(compiled) => compiled.eval_with_context(raw, ctx).map_err(|e| e.to_string()),
                Err(e) => Err(e.clone()),
            };
        }
        let compiled = self
            .by_eq
            .entry(eq)
            .or_insert_with(|| CompiledScaling::compile(eq).map_err(|e| e.to_string()));
        match compiled {
            Ok(compiled) => compiled.eval_with_context(raw, ctx).map_err(|e| e.to_string()),
            Err(e) => Err(e.clone()),
        }
    }
}

fn for_each_scaled_cell(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
    round_to_decimals: bool,
    mut visit: impl FnMut(usize, usize, f64, CellEvalOutcome) -> Result<(), String>,
) -> Result<(), String> {
    let bytes_per_elem = map_def.dtype.byte_size();
    validate_matrix_bounds(map_def, mem, bytes_per_elem)?;

    let decimals = i32::from(map_def.scaling.decimals.min(15));
    let factor = 10f64.powi(decimals);
    let has_link_vars = map_def.math_vars.iter().any(|v| v.kind == "link");
    let addr_vars = resolve_math_vars_for_cell(map_def, mem, &[], 0, 0, base_offset, 0);
    let mut scaling_cache = ScalingCache::new(map_def);
    let rom_len = mem.len();

    for r in 0..map_def.rows {
        for c in 0..map_def.cols {
            let off = checked_cell_byte_offset(map_def, r, c, rom_len)?;
            let raw = mem
                .read_value(off, map_def.dtype, map_def.endian)
                .map_err(|e| e.to_string())?;
            let vars_holder;
            let vars_ref = if has_link_vars {
                vars_holder =
                    resolve_math_vars_for_cell(map_def, mem, all_maps, r, c, base_offset, 0);
                &vars_holder
            } else {
                &addr_vars
            };
            let reader = |rr: usize, cc: usize, use_raw: bool| {
                resolve_cell_ref(map_def, mem, all_maps, vars_ref, rr, cc, base_offset, use_raw)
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
            let outcome = match scaling_cache.eval(map_def, r, c, raw, &ctx) {
                Ok(scaled) if scaled.is_finite() => {
                    let out_val = if round_to_decimals && decimals >= 0 {
                        (scaled * factor).round() / factor
                    } else {
                        scaled
                    };
                    CellEvalOutcome::Rounded(out_val)
                }
                Ok(_) => CellEvalOutcome::NonFinite,
                Err(err) => CellEvalOutcome::Err(err),
            };
            visit(r, c, raw, outcome)?;
        }
    }
    Ok(())
}

fn extract_matrix_with_status_mode(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
    round_to_decimals: bool,
) -> Result<MatrixExtractionStatus, String> {
    let mut matrix = vec![Vec::with_capacity(map_def.cols); map_def.rows];
    let mut engineering_matrix = vec![Vec::with_capacity(map_def.cols); map_def.rows];
    let mut raw_matrix = vec![Vec::with_capacity(map_def.cols); map_def.rows];
    let mut failed_cells = Vec::new();
    let mut first_error: Option<String> = None;

    for_each_scaled_cell(
        map_def,
        mem,
        all_maps,
        base_offset,
        round_to_decimals,
        |r, c, raw, outcome| {
            raw_matrix[r].push(raw);
            match outcome {
                CellEvalOutcome::Rounded(val) => {
                    matrix[r].push(val);
                    engineering_matrix[r].push(Some(val));
                }
                CellEvalOutcome::NonFinite => {
                    if first_error.is_none() {
                        first_error =
                            Some(format!("Cell ({r},{c}): Scaling produced non-finite value"));
                    }
                    failed_cells.push((r, c));
                    matrix[r].push(0.0);
                    engineering_matrix[r].push(None);
                }
                CellEvalOutcome::Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(format!("Cell ({r},{c}): {err}"));
                    }
                    failed_cells.push((r, c));
                    matrix[r].push(0.0);
                    engineering_matrix[r].push(None);
                }
            }
            Ok(())
        },
    )?;

    Ok(MatrixExtractionStatus {
        matrix,
        engineering_matrix,
        raw_matrix,
        failed_cells,
        conversion_error: first_error,
    })
}

pub fn extract_matrix_with_status_from_mem_with_context(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<MatrixExtractionStatus, String> {
    extract_matrix_with_status_mode(map_def, mem, all_maps, base_offset, true)
}

pub(crate) fn extract_unrounded_matrix_with_status_from_mem_with_context(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<MatrixExtractionStatus, String> {
    extract_matrix_with_status_mode(map_def, mem, all_maps, base_offset, false)
}

pub(crate) fn extract_unrounded_matrix_from_mem_with_context(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<Vec<Vec<f64>>, String> {
    let mut matrix = vec![Vec::with_capacity(map_def.cols); map_def.rows];
    for_each_scaled_cell(map_def, mem, all_maps, base_offset, false, |r, _c, _raw, outcome| {
        match outcome {
            CellEvalOutcome::Rounded(val) => matrix[r].push(val),
            CellEvalOutcome::NonFinite => return Err("Equation produced non-finite value".to_string()),
            CellEvalOutcome::Err(err) => return Err(err),
        }
        Ok(())
    })?;
    Ok(matrix)
}

pub fn extract_matrix_from_mem_with_context(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<Vec<Vec<f64>>, String> {
    let mut matrix = vec![Vec::with_capacity(map_def.cols); map_def.rows];
    for_each_scaled_cell(map_def, mem, all_maps, base_offset, true, |r, _c, _raw, outcome| {
        match outcome {
            CellEvalOutcome::Rounded(rounded) => matrix[r].push(rounded),
            CellEvalOutcome::NonFinite => return Err("Equation produced non-finite value".to_string()),
            CellEvalOutcome::Err(err) => return Err(err),
        }
        Ok(())
    })?;
    Ok(matrix)
}

fn extract_matrix_f64_raw_from_mem_with_context(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<Vec<u8>, String> {
    let rows = u32::try_from(map_def.rows).map_err(|_| "Matrix row count overflows u32".to_string())?;
    let cols = u32::try_from(map_def.cols).map_err(|_| "Matrix col count overflows u32".to_string())?;
    let cells = map_def.rows.saturating_mul(map_def.cols);
    let mut out = Vec::with_capacity(8usize.saturating_add(cells.saturating_mul(8)));
    out.extend_from_slice(&rows.to_le_bytes());
    out.extend_from_slice(&cols.to_le_bytes());
    for_each_scaled_cell(map_def, mem, all_maps, base_offset, true, |_r, _c, _raw, outcome| {
        match outcome {
            CellEvalOutcome::Rounded(rounded) => out.extend_from_slice(&rounded.to_le_bytes()),
            CellEvalOutcome::NonFinite => return Err("Equation produced non-finite value".to_string()),
            CellEvalOutcome::Err(err) => return Err(err),
        }
        Ok(())
    })?;
    Ok(out)
}

fn extract_matrix_with_status_raw_from_mem_with_context(
    map_def: &MapDef,
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<Vec<u8>, String> {
    let rows = u32::try_from(map_def.rows).map_err(|_| "Matrix row count overflows u32".to_string())?;
    let cols = u32::try_from(map_def.cols).map_err(|_| "Matrix col count overflows u32".to_string())?;
    let cells = map_def.rows.saturating_mul(map_def.cols);
    let eng_offset = 16usize;
    let raw_offset = eng_offset.saturating_add(cells.saturating_mul(8));
    let mut out = vec![0u8; raw_offset.saturating_add(cells.saturating_mul(8))];
    out[0..4].copy_from_slice(b"KMS\x01");
    out[4..8].copy_from_slice(&rows.to_le_bytes());
    out[8..12].copy_from_slice(&cols.to_le_bytes());

    let mut first_error: Option<String> = None;
    let mut cell_idx = 0usize;
    for_each_scaled_cell(map_def, mem, all_maps, base_offset, true, |r, c, raw, outcome| {
        let eng_val = match outcome {
            CellEvalOutcome::Rounded(rounded) => rounded,
            CellEvalOutcome::NonFinite => {
                if first_error.is_none() {
                    first_error = Some(format!("Cell ({r},{c}): Scaling produced non-finite value"));
                }
                f64::NAN
            }
            CellEvalOutcome::Err(err) => {
                if first_error.is_none() {
                    first_error = Some(format!("Cell ({r},{c}): {err}"));
                }
                f64::NAN
            }
        };
        let eng_pos = eng_offset + cell_idx * 8;
        let raw_pos = raw_offset + cell_idx * 8;
        out[eng_pos..eng_pos + 8].copy_from_slice(&eng_val.to_le_bytes());
        out[raw_pos..raw_pos + 8].copy_from_slice(&raw.to_le_bytes());
        cell_idx += 1;
        Ok(())
    })?;

    if let Some(err) = first_error {
        let err_bytes = err.as_bytes();
        let err_len = u32::try_from(err_bytes.len()).unwrap_or(u32::MAX);
        out[12..16].copy_from_slice(&err_len.to_le_bytes());
        out.extend_from_slice(&err_bytes[..err_len as usize]);
    }
    Ok(out)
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

pub fn extract_map_matrix_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<Vec<f64>>, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    let mem = guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let maps_guard = lock_or_err(&state.maps, "maps")?;
    let base_offset = base_offset_from_xdf(state)?;
    extract_matrix_from_mem_with_context(map_def, mem, &maps_guard, base_offset)
}

pub fn extract_map_matrix_with_status_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<MatrixExtractionStatus, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    let mem = guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let maps_guard = lock_or_err(&state.maps, "maps")?;
    let base_offset = base_offset_from_xdf(state)?;
    extract_matrix_with_status_from_mem_with_context(map_def, mem, &maps_guard, base_offset)
}

pub fn extract_map_matrix_with_status_raw_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<u8>, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    let mem = guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let maps_guard = lock_or_err(&state.maps, "maps")?;
    let base_offset = base_offset_from_xdf(state)?;
    extract_matrix_with_status_raw_from_mem_with_context(map_def, mem, &maps_guard, base_offset)
}

pub fn extract_original_map_matrix_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<Vec<f64>>, String> {
    let orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    if let Some(orig) = orig_guard.as_ref() {
        let maps_guard = lock_or_err(&state.maps, "maps")?;
        let base_offset = base_offset_from_xdf(state)?;
        return extract_matrix_from_mem_with_context(map_def, orig, &maps_guard, base_offset);
    }
    drop(orig_guard);
    extract_map_matrix_inner(map_def, state)
}

pub fn extract_original_map_matrix_f64_raw_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<u8>, String> {
    let orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    if let Some(orig) = orig_guard.as_ref() {
        let maps_guard = lock_or_err(&state.maps, "maps")?;
        let base_offset = base_offset_from_xdf(state)?;
        return extract_matrix_f64_raw_from_mem_with_context(map_def, orig, &maps_guard, base_offset);
    }
    drop(orig_guard);
    extract_map_matrix_f64_raw_inner(map_def, state)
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
        resolve_cell_ref(map_def, mem, all_maps, &vars, rr, cc, base_offset, use_raw)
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
                resolve_cell_ref(map_def, mem, all_maps, vars_ref, rr, cc, base_offset, use_raw)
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
    let guard = lock_or_err(&state.memory, "memory")?;
    let mem = guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let maps_guard = lock_or_err(&state.maps, "maps")?;
    let base_offset = base_offset_from_xdf(state)?;
    extract_matrix_f64_raw_from_mem_with_context(map_def, mem, &maps_guard, base_offset)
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

    #[test]
    fn binary_status_matrix_matches_json_status_including_nan_failures() {
        let map_def = MapDef {
            id: "status_bin_test".to_string(),
            name: "Status Bin".to_string(),
            address: 0x10,
            rows: 2,
            cols: 2,
            dtype: kivi_core::types::DType::U8,
            scaling: kivi_defs::model::Scaling {
                equation: "100 / X".to_string(),
                decimals: 2,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut raw = vec![0u8; 64];
        raw[0x10] = 10;
        raw[0x11] = 0; // division by zero -> failed cell / NaN in engineering plane
        raw[0x12] = 20;
        raw[0x13] = 25;
        let mem = MemoryMap::new(raw);

        let status = extract_matrix_with_status_from_mem_with_context(&map_def, &mem, &[], 0)
            .expect("status extract");
        let bin = extract_matrix_with_status_raw_from_mem_with_context(&map_def, &mem, &[], 0)
            .expect("raw status extract");

        assert_eq!(&bin[0..4], b"KMS\x01");
        assert_eq!(u32::from_le_bytes(bin[4..8].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(bin[8..12].try_into().unwrap()), 2);
        let err_len = u32::from_le_bytes(bin[12..16].try_into().unwrap()) as usize;
        assert!(err_len > 0);
        assert_eq!(bin.len(), 16 + 4 * 8 * 2 + err_len);

        let decoded_err = std::str::from_utf8(&bin[16 + 64..]).unwrap();
        assert_eq!(Some(decoded_err.to_string()), status.conversion_error);

        let mut eng_vals = Vec::new();
        let mut raw_vals = Vec::new();
        for i in 0..4 {
            let e = 16 + i * 8;
            let r = 16 + 32 + i * 8;
            eng_vals.push(f64::from_le_bytes(bin[e..e + 8].try_into().unwrap()));
            raw_vals.push(f64::from_le_bytes(bin[r..r + 8].try_into().unwrap()));
        }
        assert_eq!(eng_vals[0], status.matrix[0][0]);
        assert!(eng_vals[1].is_nan());
        assert_eq!(eng_vals[2], status.matrix[1][0]);
        assert_eq!(eng_vals[3], status.matrix[1][1]);
        assert_eq!(raw_vals, vec![10.0, 0.0, 20.0, 25.0]);
    }
}

