use super::window_io::now_epoch_ms;
use super::AppState;
use kivi_checksum::plugins::honda_keihin::{compute_keihin_checksum_byte, verify_keihin_checksum};
use kivi_core::hash::BinaryHashes;
use kivi_core::hex_ingest::ingest_firmware;
use kivi_core::ingest::ingest_binary;
use kivi_core::memory_map::MemoryMap;
use kivi_core::types::{DType, Endian};
use kivi_core::undo_history::BytePatch;
use kivi_core::verify::{check_blank, verify_buffer};
use kivi_defs::ast::EvalContext;
use kivi_defs::expr::{
    evaluate_scaling_with_context, invert_scaling_for_dtype, resolve_cell_equation,
};
use kivi_defs::model::{
    Definitions, FunctionDef, MapDef, PatchDef, SyncGroupDef, ValueLookupTableDef,
    XdfChecksumDef, XdfHeaderMeta, XdfIncludeDef, XdfIncludeOverrideDef, XdfMergeDef,
};
use kivi_defs::patch::{match_default_def_signatures, SignatureMatchResult};
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom,
    maps_to_definitions, parse_xdf_full,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tauri::State;

pub(crate) fn load_bin_data_with_meta(
    data: &[u8],
    label: Option<&str>,
    file_path: Option<&str>,
    state: &AppState,
) -> Result<BinaryHashes, String> {
    let mem = ingest_binary(data).map_err(|e| e.to_string())?;
    let hashes = mem.hashes().clone();
    let mut docs_guard = super::lock_or_err(&state.documents, "documents")?;
    let mut mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let mut orig_guard = super::lock_or_err(&state.original_memory, "original_memory")?;
    let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = super::lock_or_err(&state.undo, "undo")?;
    let mut commits_guard = super::lock_or_err(&state.project_commits, "project_commits")?;
    docs_guard.ensure_active_metadata(label, file_path);
    if let Some(ref mut defs) = *xdf_defs_guard {
        hydrate_definitions_axes_from_rom(defs, mem.as_slice());
    }
    if !maps_guard.is_empty() {
        hydrate_maps_axes_from_rom(&mut maps_guard, mem.as_slice());
        state.bump_both();
    } else {
        state.bump_rom();
    }
    *orig_guard = Some(mem.clone());
    *mem_guard = Some(mem);
    undo_guard.clear();
    commits_guard.clear();
    Ok(hashes)
}

pub fn load_bin_data_inner(data: &[u8], state: &AppState) -> Result<BinaryHashes, String> {
    load_bin_data_with_meta(data, None, None, state)
}

pub fn load_bin_file_inner(path: &str, state: &AppState) -> Result<BinaryHashes, String> {
    let data = super::read_bounded_file_bytes(path, super::MAX_FILE_READ_BYTES)?;
    let label = std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    load_bin_data_with_meta(&data, label.as_deref(), Some(path), state)
}

/// Reads the base address of the loaded ROM, or `None` when unknown.
///
/// A raw `.bin` has no inherent absolute address, so this is `None` until the
/// user states one via [`set_rom_base_address_inner`].
pub fn get_rom_base_address_inner(state: &AppState) -> Result<Option<u32>, String> {
    let guard = super::lock_or_err(&state.memory, "memory")?;
    match guard.as_ref() {
        Some(mem) => Ok(mem.base_address()),
        None => Err("No binary loaded".to_string()),
    }
}

/// States the base address of the loaded ROM.
///
/// Passing `None` clears the address back to "unknown". Passing `Some(0)`
/// records a *known* zero address, which is deliberately distinct from unknown.
/// Only metadata changes; the ROM bytes and hashes are untouched.
pub fn set_rom_base_address_inner(base: Option<u32>, state: &AppState) -> Result<(), String> {
    let mut guard = super::lock_or_err(&state.memory, "memory")?;
    match guard.as_mut() {
        Some(mem) => {
            mem.set_base_address(base);
            state.bump_rom();
            Ok(())
        }
        None => Err("No binary loaded".to_string()),
    }
}

pub(crate) fn ensure_writable_map(map_def: &MapDef) -> Result<(), String> {
    if map_def.read_only {
        return Err(format!(
            "Map '{}' is marked read-only and cannot be modified",
            map_def.name
        ));
    }
    Ok(())
}

pub(crate) fn merge_workspace_maps_into_definitions(
    defs: &mut Definitions,
    workspace_maps: Vec<MapDef>,
) {
    let split = maps_to_definitions(workspace_maps);
    defs.maps = split.maps;
    defs.constants = split.constants;
    defs.flags = split.flags;
}

pub(crate) fn build_xdf_workspace_payload(
    defs: &Definitions,
    workspace_maps: Vec<MapDef>,
    signature_match: Option<SignatureMatchResult>,
) -> XdfWorkspacePayload {
    XdfWorkspacePayload {
        maps: workspace_maps,
        patches: defs.patches.clone(),
        checksums: defs.checksums.clone(),
        functions: defs.functions.clone(),
        header: defs.header.clone(),
        lookup_tables: defs.lookup_tables.clone(),
        sync_groups: defs.sync_groups.clone(),
        includes: defs.includes.clone(),
        include_overrides: defs.include_overrides.clone(),
        merges: defs.merges.clone(),
        signature_match,
    }
}

pub fn parse_xdf_content_inner(xml: &str, state: &AppState) -> Result<Vec<MapDef>, String> {
    let mut defs = parse_xdf_full(xml).map_err(|e| e.to_string())?;
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    if let Some(ref mem) = *mem_guard {
        hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
    }
    let maps = defs.maps.clone();
    *maps_guard = maps.clone();
    *xdf_defs_guard = Some(defs);
    state.bump_maps();
    Ok(maps)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XdfWorkspacePayload {
    pub maps: Vec<MapDef>,
    pub patches: Vec<PatchDef>,
    pub checksums: Vec<XdfChecksumDef>,
    pub functions: Vec<FunctionDef>,
    #[serde(default)]
    pub header: XdfHeaderMeta,
    #[serde(default)]
    pub lookup_tables: Vec<ValueLookupTableDef>,
    #[serde(default)]
    pub sync_groups: Vec<SyncGroupDef>,
    #[serde(default)]
    pub includes: Vec<XdfIncludeDef>,
    #[serde(default)]
    pub include_overrides: Vec<XdfIncludeOverrideDef>,
    #[serde(default)]
    pub merges: Vec<XdfMergeDef>,
    #[serde(default)]
    pub signature_match: Option<SignatureMatchResult>,
}

pub fn load_xdf_workspace_inner(
    xml_content: &str,
    state: &AppState,
) -> Result<XdfWorkspacePayload, String> {
    let mut defs = parse_xdf_full(xml_content).map_err(|e| e.to_string())?;
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let signature_match = mem_guard.as_ref().map(|mem| {
        hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
        match_default_def_signatures(mem.as_slice(), &defs)
    });
    let workspace_maps = definitions_to_workspace_maps(&defs);
    *maps_guard = workspace_maps.clone();
    let payload = build_xdf_workspace_payload(&defs, workspace_maps, signature_match);
    *xdf_defs_guard = Some(defs);
    state.bump_maps();
    Ok(payload)
}

pub fn hydrate_workspace_axes_inner(
    mut maps: Vec<MapDef>,
    state: &AppState,
) -> Result<Vec<MapDef>, String> {
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    if let Some(ref mem) = *mem_guard {
        hydrate_maps_axes_from_rom(&mut maps, mem.as_slice());
    }
    drop(mem_guard);
    Ok(maps)
}

pub fn parse_xdf_file_inner(path: &str, state: &AppState) -> Result<Vec<MapDef>, String> {
    let content = super::read_bounded_file_string(path, super::MAX_FILE_READ_BYTES)?;
    parse_xdf_content_inner(&content, state)
}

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
pub(crate) fn cell_offset(
    map_def: &MapDef,
    row: usize,
    col: usize,
    bytes_per_elem: usize,
) -> i64 {
    kivi_defs::model::cell_byte_offset(map_def, row, col, bytes_per_elem)
}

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

fn rom_reader_callback(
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

fn resolve_math_vars_for_cell(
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
fn eval_linked_map_cell(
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
    bytes_per_elem: usize,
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
        for (r, c) in corners {
            let off = cell_offset(map_def, r, c, bytes_per_elem);
            if off < 0 || (off as usize).saturating_add(bytes_per_elem) > mem.len() {
                return Err("Map dimensions exceeds loaded ROM bounds".to_string());
            }
        }
    }
    Ok(())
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

    let mut matrix = Vec::with_capacity(map_def.rows);
    for r in 0..map_def.rows {
        let mut row = Vec::with_capacity(map_def.cols);
        for c in 0..map_def.cols {
            let offset = cell_offset(map_def, r, c, bytes_per_elem);
            if offset < 0 {
                return Err(format!(
                    "Map cell ({r},{c}) resolves to a negative offset; check the declared stride"
                ));
            }
            let off = offset as usize;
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
            let scaled = evaluate_scaling_with_context(eq, raw, &ctx)
                .map_err(|e| e.to_string())?;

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
    let mut matrix = Vec::with_capacity(map_def.rows);
    for r in 0..map_def.rows {
        let mut row = Vec::with_capacity(map_def.cols);
        for c in 0..map_def.cols {
            let offset = cell_offset(map_def, r, c, bytes_per_elem);
            if offset < 0 {
                return Err(format!(
                    "Map cell ({r},{c}) resolves to a negative offset; check the declared stride"
                ));
            }
            let raw = mem
                .read_value(offset as usize, map_def.dtype, map_def.endian)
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
    let guard = super::lock_or_err(&state.memory, "memory")?;
    let mem = guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    extract_raw_matrix_from_mem(map_def, mem)
}

fn state_eval_maps_and_base_offset(state: &AppState) -> Result<(Vec<MapDef>, i64), String> {
    let maps = super::lock_or_err(&state.maps, "maps")?.clone();
    let xdf_defs = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let base_offset = xdf_defs
        .as_ref()
        .map(|d| {
            if d.header.base_subtract {
                -d.header.base_offset
            } else {
                d.header.base_offset
            }
        })
        .unwrap_or(0);
    Ok((maps, base_offset))
}

pub fn extract_map_matrix_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<Vec<f64>>, String> {
    let guard = super::lock_or_err(&state.memory, "memory")?;
    let mem = guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    let (all_maps, base_offset) = state_eval_maps_and_base_offset(state)?;
    extract_matrix_from_mem_with_context(map_def, mem, &all_maps, base_offset)
}

pub fn extract_original_map_matrix_inner(
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<Vec<f64>>, String> {
    let orig_guard = super::lock_or_err(&state.original_memory, "original_memory")?;
    if let Some(orig) = orig_guard.as_ref() {
        let (all_maps, base_offset) = state_eval_maps_and_base_offset(state)?;
        return extract_matrix_from_mem_with_context(map_def, orig, &all_maps, base_offset);
    }
    drop(orig_guard);
    extract_map_matrix_inner(map_def, state)
}

fn plan_matrix_writes(
    map_def: &MapDef,
    matrix: &[Vec<f64>],
    mem: &MemoryMap,
    all_maps: &[MapDef],
    base_offset: i64,
) -> Result<Vec<(usize, f64)>, String> {
    let bytes_per_elem = map_def.dtype.byte_size();
    let rom_len = mem.len();
    let has_link_vars = map_def.math_vars.iter().any(|v| v.kind == "link");
    let addr_vars = resolve_math_vars_for_cell(map_def, mem, &[], 0, 0, base_offset, 0);
    let mut planned = Vec::with_capacity(map_def.rows.saturating_mul(map_def.cols));
    for (r, row) in matrix.iter().enumerate().take(map_def.rows) {
        for (c, &scaled) in row.iter().enumerate().take(map_def.cols) {
            let offset = cell_offset(map_def, r, c, bytes_per_elem);
            if offset < 0 {
                return Err(format!(
                    "Map cell ({r},{c}) resolves to a negative offset; check the declared stride"
                ));
            }
            let off = offset as usize;
            if off.saturating_add(bytes_per_elem) > rom_len {
                return Err(format!(
                    "Map cell ({r},{c}) at 0x{off:X} exceeds ROM length 0x{:X}",
                    rom_len
                ));
            }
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
            let raw = invert_scaling_for_dtype(eq, scaled, map_def.dtype, Some(&ctx))
                .map_err(|e| e.to_string())?;
            planned.push((off, raw));
        }
    }
    Ok(planned)
}

pub fn update_map_matrix_inner(
    map_def: &MapDef,
    matrix: &[Vec<f64>],
    state: &AppState,
) -> Result<(), String> {
    ensure_writable_map(map_def)?;
    let mut mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let (all_maps, base_offset) = state_eval_maps_and_base_offset(state)?;
    let mut undo_guard = super::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let planned = plan_matrix_writes(map_def, matrix, mem, &all_maps, base_offset)?;

    let mut patches = Vec::new();
    for (off, raw) in planned {
        let res = mem.write_value_deferred_hash(off, raw, map_def.dtype, map_def.endian);
        let (written_off, old_bytes, new_bytes) = res.map_err(|e| e.to_string())?;
        if old_bytes != new_bytes {
            patches.push(BytePatch {
                offset: written_off,
                old_bytes,
                new_bytes,
            });
        }
    }
    if !patches.is_empty() {
        undo_guard.push(format!("Edit {} matrix", map_def.name), now_epoch_ms(), patches);
        mem.recompute_hashes();
        state.bump_rom();
    }
    Ok(())
}

pub fn verify_checksum_keihin_inner(state: &AppState) -> Result<bool, String> {
    let guard = super::lock_or_err(&state.memory, "memory")?;
    if let Some(ref mem) = *guard {
        Ok(verify_keihin_checksum(mem.as_slice()))
    } else {
        Err("No binary loaded".to_string())
    }
}

fn fix_keihin_locked(
    mem: &mut kivi_core::memory_map::MemoryMap,
    undo_guard: &mut kivi_core::undo_history::UndoHistory,
    label: &str,
) -> Result<bool, String> {
    let target = compute_keihin_checksum_byte(mem.as_slice()).map_err(|e| e.to_string())?;
    let last_idx = mem.len() - 1;
    let (old_bytes, new_bytes) = mem
        .write_slice_deferred_hash(last_idx, &[target])
        .map_err(|e| e.to_string())?;
    let changed = old_bytes != new_bytes;
    if changed {
        undo_guard.push(
            label.to_string(),
            now_epoch_ms(),
            vec![BytePatch {
                offset: last_idx,
                old_bytes,
                new_bytes,
            }],
        );
        mem.recompute_hashes();
    }
    Ok(changed)
}

pub fn fix_checksum_keihin_inner(state: &AppState) -> Result<bool, String> {
    let mut mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let mut undo_guard = super::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    if fix_keihin_locked(mem, &mut undo_guard, "Fix Keihin Checksum")? {
        state.bump_rom();
    }
    Ok(true)
}

pub fn save_bin_data_inner(state: &AppState) -> Result<Vec<u8>, String> {
    let guard = super::lock_or_err(&state.memory, "memory")?;
    if let Some(ref mem) = *guard {
        Ok(mem.as_slice().to_vec())
    } else {
        Err("No binary loaded".to_string())
    }
}

pub fn save_and_fix_checksum_inner(state: &AppState) -> Result<Vec<u8>, String> {
    let mut mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let mut undo_guard = super::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    if fix_keihin_locked(mem, &mut undo_guard, "Fix Keihin Checksum")? {
        state.bump_rom();
    }
    Ok(mem.as_slice().to_vec())
}

/// Outcome of comparing the active ROM buffer against a reference buffer.
///
/// This is a pure in-memory comparison; it never talks to hardware. The
/// `blank_check` field reports whether the *reference* buffer looks like erased
/// flash (`0xFF` fill), which is useful when validating a backup artifact.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RomVerificationReport {
    /// Whether the two buffers matched over the compared range with equal length.
    pub matches: bool,
    /// Number of recorded differences (capped by `max_differences`).
    pub difference_count: usize,
    /// Recorded differences, truncated per the cap.
    pub differences: Vec<VerifyDifferencePayload>,
    /// Blank-check verdict for the reference buffer.
    pub reference_is_blank: bool,
    /// Length of the active ROM buffer.
    pub active_len: usize,
    /// Length of the reference buffer.
    pub reference_len: usize,
}

/// Serializable mirror of [`kivi_core::verify::VerifyDifference`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VerifyDifferencePayload {
    pub offset: usize,
    pub expected_local_byte: u8,
    pub actual_chip_byte: u8,
}

/// Compares the active ROM buffer against `reference_data`.
///
/// `reference_data` is typically a previously saved backup. `max_differences`
/// caps how many differences are reported back to the caller.
pub fn verify_rom_against_reference_inner(
    reference_data: &[u8],
    max_differences: usize,
    state: &AppState,
) -> Result<RomVerificationReport, String> {
    let guard = super::lock_or_err(&state.memory, "memory")?;
    let mem = guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;

    let active = mem.as_slice();
    let comparison = verify_buffer(active, reference_data, max_differences);

    let (matches, differences) = match comparison {
        Ok(()) => (true, Vec::new()),
        Err(diffs) => (
            false,
            diffs
                .into_iter()
                .map(|d| VerifyDifferencePayload {
                    offset: d.offset,
                    expected_local_byte: d.expected_local_byte,
                    actual_chip_byte: d.actual_chip_byte,
                })
                .collect::<Vec<_>>(),
        ),
    };

    let reference_is_blank = matches!(
        check_blank(reference_data),
        kivi_core::verify::BlankCheckResult::Blank
    );

    Ok(RomVerificationReport {
        matches,
        difference_count: differences.len(),
        differences,
        reference_is_blank,
        active_len: active.len(),
        reference_len: reference_data.len(),
    })
}


// Tauri commands exposed over IPC:

#[tauri::command]
pub fn load_bin_data(data: Vec<u8>, state: State<'_, AppState>) -> Result<BinaryHashes, String> {
    load_bin_data_inner(&data, &state)
}

#[tauri::command]
pub fn load_bin_file(path: String, state: State<'_, AppState>) -> Result<BinaryHashes, String> {
    load_bin_file_inner(&path, &state)
}

#[tauri::command]
pub fn parse_xdf_content(xml: String, state: State<'_, AppState>) -> Result<Vec<MapDef>, String> {
    parse_xdf_content_inner(&xml, &state)
}

#[tauri::command]
pub fn parse_xdf_file(path: String, state: State<'_, AppState>) -> Result<Vec<MapDef>, String> {
    parse_xdf_file_inner(&path, &state)
}

#[tauri::command]
pub fn extract_map_matrix(
    map_def: MapDef,
    state: State<'_, AppState>,
) -> Result<Vec<Vec<f64>>, String> {
    extract_map_matrix_inner(&map_def, &state)
}

#[tauri::command]
pub fn extract_original_map_matrix(
    map_def: MapDef,
    state: State<'_, AppState>,
) -> Result<Vec<Vec<f64>>, String> {
    extract_original_map_matrix_inner(&map_def, &state)
}

#[tauri::command]
pub fn update_map_matrix(
    map_def: MapDef,
    matrix: Vec<Vec<f64>>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    update_map_matrix_inner(&map_def, &matrix, &state)
}

#[tauri::command]
pub fn verify_checksum_keihin(state: State<'_, AppState>) -> Result<bool, String> {
    verify_checksum_keihin_inner(&state)
}

#[tauri::command]
pub fn fix_checksum_keihin(state: State<'_, AppState>) -> Result<bool, String> {
    fix_checksum_keihin_inner(&state)
}

#[tauri::command]
pub fn save_bin_data(state: State<'_, AppState>) -> Result<Vec<u8>, String> {
    save_bin_data_inner(&state)
}

/// Returns the loaded ROM's base address, or `null` when unknown.
#[tauri::command]
pub fn get_rom_base_address(state: State<'_, AppState>) -> Result<Option<u32>, String> {
    get_rom_base_address_inner(&state)
}

/// States the loaded ROM's base address. `null` clears it back to unknown.
#[tauri::command]
pub fn set_rom_base_address(base: Option<u32>, state: State<'_, AppState>) -> Result<(), String> {
    set_rom_base_address_inner(base, &state)
}

#[tauri::command]
pub fn save_and_fix_checksum(state: State<'_, AppState>) -> Result<Vec<u8>, String> {
    save_and_fix_checksum_inner(&state)
}

/// Compares the active ROM buffer against a reference (e.g. a saved backup).
///
/// Pure in-memory comparison; performs no hardware access.
#[tauri::command]
pub fn verify_rom_against_reference(
    reference_data: Vec<u8>,
    max_differences: usize,
    state: State<'_, AppState>,
) -> Result<RomVerificationReport, String> {
    verify_rom_against_reference_inner(&reference_data, max_differences, &state)
}

#[tauri::command]
pub fn compare_rom_binaries(
    base_data: Vec<u8>,
    target_data: Vec<u8>,
    max_gap: usize,
) -> Result<Vec<kivi_diff::model::DiffRegion>, String> {
    Ok(kivi_diff::engine::compare_binaries(&base_data, &target_data, max_gap))
}


#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FirmwareIngestReport {
    /// Detected container format: `IntelHex`, `SRecord`, or `RawBinary`.
    pub format: String,
    /// Lowest record address, or `null` when the input carried no data records
    /// or is a raw binary (which has no inherent address).
    pub base_address: Option<u32>,
    /// Contiguous reconstruction; gaps filled with 0xFF.
    pub bytes: Vec<u8>,
    /// Number of parsed data records.
    pub record_count: usize,
    /// Entry point when a valid start-address record supplied one.
    pub entry_point: Option<u32>,
}

/// Detects and parses a firmware container (Intel HEX, S-Record, or raw BIN).
///
/// **Read-only.** Nothing is written to the ROM, map definitions, or any
/// calibration state; the caller decides what to do with the bytes.
///
/// Raw binary is returned unchanged. Text beginning with `:` or `S` is always
/// parsed as HEX/SREC and surfaces a parse error rather than being compared as
/// ASCII.
pub fn ingest_firmware_inner(data: &[u8]) -> Result<FirmwareIngestReport, String> {
    let r = ingest_firmware(data, 0xFF).map_err(|e| e.to_string())?;
    Ok(FirmwareIngestReport {
        format: format!("{:?}", r.format),
        base_address: r.base_address,
        bytes: r.bytes,
        record_count: r.record_count,
        entry_point: r.entry_point,
    })
}

/// Detects and parses a firmware container.
///
/// Read-only; performs no hardware access.
#[tauri::command]
pub fn ingest_firmware_data(data: Vec<u8>) -> Result<FirmwareIngestReport, String> {
    ingest_firmware_inner(&data)
}

// ---------------------------------------------------------------------------
// Wave 4: VBF container integration
// ---------------------------------------------------------------------------

/// One VBF segment as supplied by, or returned to, the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VbfSegmentPayload {
    /// Load address of the segment.
    pub start_address: u32,
    /// Segment bytes.
    pub data: Vec<u8>,
}

/// Serializes segments into a VBF container.
///
/// **Limitation, surfaced to the caller:** this produces the simplified dialect
/// the ported codec supports (ASCII header + length-prefixed segments). It is
/// **not** validated against real OEM VBF files and makes no compatibility claim
/// beyond round-tripping through [`parse_vbf_inner`].
pub fn serialize_vbf_inner(
    sw_part_number: &str,
    segments: &[VbfSegmentPayload],
) -> Result<Vec<u8>, String> {
    let core: Vec<kivi_formats::vbf::FirmwareMemorySegment> = segments
        .iter()
        .map(|s| kivi_formats::vbf::FirmwareMemorySegment {
            start_address: s.start_address,
            data: s.data.clone(),
            crc16_ccitt: 0, // recomputed by the serializer
        })
        .collect();
    Ok(kivi_formats::vbf::serialize_to_vbf(sw_part_number, &core))
}

/// Parses a VBF container into its header and segments.
///
/// Every declared length is validated before slicing, so truncated or hostile
/// input yields an error rather than a panic.
pub fn parse_vbf_inner(vbf_bytes: &[u8]) -> Result<(String, Vec<VbfSegmentPayload>), String> {
    let (header, segments) =
        kivi_formats::vbf::parse_vbf_segments(vbf_bytes).map_err(|e| e.to_string())?;
    Ok((
        header,
        segments
            .into_iter()
            .map(|s| VbfSegmentPayload {
                start_address: s.start_address,
                data: s.data,
            })
            .collect(),
    ))
}

#[tauri::command]
pub fn parse_vbf(vbf_bytes: Vec<u8>) -> Result<VbfParseReport, String> {
    parse_vbf_inner(&vbf_bytes).map(|(header, segments)| VbfParseReport { header, segments })
}

#[tauri::command]
pub fn serialize_vbf(
    sw_part_number: String,
    segments: Vec<VbfSegmentPayload>,
) -> Result<Vec<u8>, String> {
    serialize_vbf_inner(&sw_part_number, &segments)
}

/// Serializable VBF parse result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VbfParseReport {
    /// Raw ASCII header text.
    pub header: String,
    /// Segments in file order.
    pub segments: Vec<VbfSegmentPayload>,
}

// ---------------------------------------------------------------------------
// Wave 4: address translation integration
// ---------------------------------------------------------------------------

/// Result of an address translation, including which rule matched.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AddressTranslationReport {
    /// Translated value.
    pub value: u32,
    /// True when no rule matched and the input was returned unchanged.
    pub is_identity_fallback: bool,
    /// Name of the rule that matched, or `null`.
    ///
    /// This is what makes ambiguity visible: the RH850 raw range overlaps the
    /// cached window, so a raw offset there resolves through the *cached* rule.
    /// A caller that sees only `value` would never notice.
    pub matched_rule: Option<String>,
}

/// Translates an address in the requested direction.
///
/// `direction` is `"cpu_to_raw"` or `"raw_to_cpu"`.
///
/// **Not a write-address validator.** This maps between the CPU view and the raw
/// file view for analysis only; it confers no permission to write to a device.
pub fn translate_address_inner(
    direction: &str,
    address: u32,
) -> Result<AddressTranslationReport, String> {
    let translator = kivi_core::address_translation::MemoryAddressTranslator::default();

    let (t, matched) = match direction {
        "cpu_to_raw" => {
            let t = kivi_core::address_translation::cpu_to_raw(&translator, address)?;
            let rule = translator
                .segments
                .iter()
                .find(|s| {
                    address >= s.cpu_start_address && address <= s.cpu_end_address
                })
                .map(|s| s.name.clone());
            (t, rule)
        }
        "raw_to_cpu" => {
            let t = kivi_core::address_translation::raw_to_cpu(&translator, address)?;
            let rule = translator
                .segments
                .iter()
                .find(|s| {
                    let size = s.cpu_end_address - s.cpu_start_address;
                    address >= s.raw_file_offset && address <= s.raw_file_offset + size
                })
                .map(|s| s.name.clone());
            (t, rule)
        }
        other => {
            return Err(format!(
                "Unknown translation direction '{}' (expected 'cpu_to_raw' or 'raw_to_cpu')",
                other
            ))
        }
    };

    Ok(AddressTranslationReport {
        value: t.value,
        is_identity_fallback: t.is_identity_fallback,
        matched_rule: matched,
    })
}

#[tauri::command]
pub fn translate_address(
    direction: String,
    address: u32,
) -> Result<AddressTranslationReport, String> {
    translate_address_inner(&direction, address)
}

#[tauri::command]
pub fn load_xdf_workspace(
    xml_content: String,
    state: State<'_, AppState>,
) -> Result<XdfWorkspacePayload, String> {
    load_xdf_workspace_inner(&xml_content, &state)
}

#[tauri::command]
pub fn hydrate_workspace_axes(
    maps: Vec<MapDef>,
    state: State<'_, AppState>,
) -> Result<Vec<MapDef>, String> {
    hydrate_workspace_axes_inner(maps, &state)
}

#[tauri::command]
pub fn extract_map_raw_matrix(
    map_def: MapDef,
    state: State<'_, AppState>,
) -> Result<Vec<Vec<f64>>, String> {
    extract_map_raw_matrix_inner(&map_def, &state)
}

