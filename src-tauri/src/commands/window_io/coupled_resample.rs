use super::types::{
    now_epoch_ms, CellWriteInput, CoupledSlaveInput, PatchCommitOutcome,
};
use crate::commands::rom::{cell_offset, extract_matrix_from_mem, resolve_cell_ref, resolve_math_vars};
use crate::commands::AppState;
use kivi_core::undo_history::BytePatch;
use kivi_defs::ast::EvalContext;
use kivi_defs::expr::{evaluate_scaling, invert_scaling_for_dtype, resolve_cell_equation};
use kivi_defs::model::{axis_element_byte_offset, AxisDef, AxisSource, MapDef};
use kivi_defs::twin_maps::{apply_synchronized_edit, MapCouplingMode};
use std::collections::HashSet;

fn is_axis_rom_backed(axis: &AxisDef) -> bool {
    axis.length > 0
        && match axis.source {
            AxisSource::InternalPure | AxisSource::LinkedFunction | AxisSource::LinkedTable => true,
            AxisSource::External => axis.address > 0,
        }
}

fn resample_1d_monotonic(
    old_axis: &[f64],
    old_values: &[f64],
    new_axis: &[f64],
) -> Result<Vec<f64>, String> {
    if old_axis.len() != old_values.len() || old_axis.is_empty() {
        return Err("Axis breakpoints and values must have equal non-zero length".to_string());
    }
    if new_axis.is_empty() {
        return Err("New axis cannot be empty".to_string());
    }
    if !old_axis.iter().all(|v| v.is_finite())
        || !old_values.iter().all(|v| v.is_finite())
        || !new_axis.iter().all(|v| v.is_finite())
    {
        return Err("Axis values must be finite".to_string());
    }
    let ascending = old_axis.windows(2).all(|w| w[1] > w[0]);
    let descending = old_axis.windows(2).all(|w| w[1] < w[0]);
    if ascending || old_axis.len() == 1 {
        return kivi_physics::axis_rescaling::AxisResampler::resample_1d(
            old_axis, old_values, new_axis,
        )
        .map_err(|e| e.to_string());
    }
    if descending {
        let rev_axis: Vec<f64> = old_axis.iter().copied().rev().collect();
        let rev_vals: Vec<f64> = old_values.iter().copied().rev().collect();
        return kivi_physics::axis_rescaling::AxisResampler::resample_1d(
            &rev_axis, &rev_vals, new_axis,
        )
        .map_err(|e| e.to_string());
    }
    Err("Axis breakpoints must be strictly monotonic before resampling Z values".to_string())
}

/// Directly writes ROM-backed X or Y axis breakpoints and optionally resamples Z table cells
/// inside a single atomic undo transaction.
pub fn patch_map_axis_and_resample_inner(
    map_def: &MapDef,
    axis_kind: &str,
    new_breakpoints: &[f64],
    resample_z: bool,
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    crate::commands::rom::ensure_writable_map(map_def)?;
    let is_x = match axis_kind {
        "x" | "X" => true,
        "y" | "Y" => false,
        other => return Err(format!("Invalid axis kind '{other}'; expected 'x' or 'y'")),
    };
    let axis = if is_x {
        map_def.x_axis.as_ref()
    } else {
        map_def.y_axis.as_ref()
    }
    .ok_or_else(|| format!("Map '{}' does not define an {axis_kind} axis", map_def.name))?;

    if axis.read_only {
        return Err(format!(
            "{} axis on '{}' is marked read-only and cannot be modified",
            axis_kind.to_ascii_uppercase(),
            map_def.name
        ));
    }

    if !is_axis_rom_backed(axis) {
        return Err(format!(
            "{} axis on '{}' is label-only and cannot be written to ROM",
            axis_kind.to_ascii_uppercase(),
            map_def.name
        ));
    }
    if new_breakpoints.len() != axis.length {
        return Err(format!(
            "Expected {} breakpoint(s) for {} axis, got {}",
            axis.length,
            axis_kind,
            new_breakpoints.len()
        ));
    }
    if !new_breakpoints.iter().all(|v| v.is_finite()) {
        return Err("Axis breakpoints must be finite numbers".to_string());
    }

    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let rom_len = mem.len();
    let axis_bytes = axis.dtype.byte_size();

    let mut old_breakpoints = Vec::with_capacity(axis.length);
    let mut axis_writes = Vec::with_capacity(axis.length);
    for (idx, &new_bp) in new_breakpoints.iter().enumerate() {
        let off = axis_element_byte_offset(axis, idx);
        if off.saturating_add(axis_bytes) > rom_len {
            return Err(format!(
                "Axis point {idx} at 0x{off:X} exceeds ROM length 0x{rom_len:X}"
            ));
        }
        let raw_old = mem
            .read_value(off, axis.dtype, axis.endian)
            .map_err(|e| e.to_string())?;
        let scaled_old = evaluate_scaling(&axis.scaling.equation, raw_old).map_err(|e| e.to_string())?;
        old_breakpoints.push(scaled_old);
        let raw_new = invert_scaling_for_dtype(&axis.scaling.equation, new_bp, axis.dtype, None)
            .map_err(|e| e.to_string())?;
        axis_writes.push((off, raw_new));
    }

    let mut z_writes: Vec<(usize, f64)> = Vec::new();
    if resample_z {
        if is_x && map_def.cols != axis.length {
            return Err(format!(
                "Cannot resample Z along X: map cols ({}) != axis length ({})",
                map_def.cols, axis.length
            ));
        }
        if !is_x && map_def.rows != axis.length {
            return Err(format!(
                "Cannot resample Z along Y: map rows ({}) != axis length ({})",
                map_def.rows, axis.length
            ));
        }
        let cur_z = crate::commands::rom::extract_matrix_from_mem(map_def, mem)?;
        let mut resampled_z = cur_z.clone();
        if is_x {
            for (r, row_vals) in cur_z.iter().enumerate() {
                resampled_z[r] = resample_1d_monotonic(&old_breakpoints, row_vals, new_breakpoints)?;
            }
        } else {
            for c in 0..map_def.cols {
                let col_vals: Vec<f64> = (0..map_def.rows).map(|r| cur_z[r][c]).collect();
                let next_col = resample_1d_monotonic(&old_breakpoints, &col_vals, new_breakpoints)?;
                for (r, val) in next_col.into_iter().enumerate() {
                    resampled_z[r][c] = val;
                }
            }
        }

        let elem_bytes = map_def.dtype.byte_size();
        let vars = resolve_math_vars(map_def, mem);
        for (r, row_vals) in resampled_z.iter().enumerate() {
            for (c, &new_z) in row_vals.iter().enumerate() {
                let off_i64 = cell_offset(map_def, r, c, elem_bytes);
                if off_i64 < 0 {
                    return Err(format!("Map cell ({r},{c}) resolves to negative offset"));
                }
                let off = off_i64 as usize;
                if off.saturating_add(elem_bytes) > rom_len {
                    return Err(format!(
                        "Cell ({r},{c}) at 0x{off:X} exceeds ROM length 0x{rom_len:X}"
                    ));
                }
                let (eq, _) = resolve_cell_equation(map_def, r, c);
                let reader = |rr: usize, cc: usize, use_raw: bool| {
                    resolve_cell_ref(map_def, mem, &vars, rr, cc, use_raw)
                };
                let ctx = EvalContext {
                    row: r,
                    col: c,
                    rows: map_def.rows,
                    cols: map_def.cols,
                    cell_address: off,
                    vars: Some(&vars),
                    cell_reader: Some(&reader),
                    ..Default::default()
                };
                let raw_z = invert_scaling_for_dtype(eq, new_z, map_def.dtype, Some(&ctx))
                    .map_err(|e| e.to_string())?;
                z_writes.push((off, raw_z));
            }
        }
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for (off, raw_new) in axis_writes {
        let (written_off, old_b, new_b) = mem
            .write_value_deferred_hash(off, raw_new, axis.dtype, axis.endian)
            .map_err(|e| e.to_string())?;
        if old_b != new_b {
            changed_bytes += new_b.len();
            patches.push(BytePatch {
                offset: written_off,
                old_bytes: old_b,
                new_bytes: new_b,
            });
        }
    }
    let applied_cells = new_breakpoints.len() + z_writes.len();
    for (off, raw_z) in z_writes {
        let (written_off, old_b, new_b) = mem
            .write_value_deferred_hash(off, raw_z, map_def.dtype, map_def.endian)
            .map_err(|e| e.to_string())?;
        if old_b != new_b {
            changed_bytes += new_b.len();
            patches.push(BytePatch {
                offset: written_off,
                old_bytes: old_b,
                new_bytes: new_b,
            });
        }
    }

    let hashes = if patches.is_empty() {
        mem.hashes().clone()
    } else {
        let tx_label = label
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                if resample_z {
                    format!("Rescale {} {} Axis + Resample Z", map_def.name, axis_kind.to_ascii_uppercase())
                } else {
                    format!("Edit {} {} Axis", map_def.name, axis_kind.to_ascii_uppercase())
                }
            });
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        state.bump_rom();
        mem.recompute_hashes().clone()
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells,
        changed_bytes,
        undo: undo_guard.status(),
    })
}


pub fn patch_coupled_map_cells_inner(
    master_map: &MapDef,
    edits: &[CellWriteInput],
    slaves: &[CoupledSlaveInput],
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    crate::commands::rom::ensure_writable_map(master_map)?;
    for slave in slaves {
        crate::commands::rom::ensure_writable_map(&slave.map_def)?;
    }
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;

    if edits.is_empty() {
        return Ok(PatchCommitOutcome {
            hashes: mem.hashes().clone(),
            applied_cells: 0,
            changed_bytes: 0,
            undo: undo_guard.status(),
        });
    }

    for slave in slaves {
        if slave.map_def.rows != master_map.rows || slave.map_def.cols != master_map.cols {
            return Err(format!(
                "Coupled map '{}' dimensions ({}x{}) do not match master '{}' ({}x{})",
                slave.map_def.name,
                slave.map_def.rows,
                slave.map_def.cols,
                master_map.name,
                master_map.rows,
                master_map.cols
            ));
        }
    }

    let master_before = extract_matrix_from_mem(master_map, mem)?;
    let mut slave_matrices = Vec::with_capacity(slaves.len());
    for slave in slaves {
        slave_matrices.push(extract_matrix_from_mem(&slave.map_def, mem)?);
    }

    let mut master_work = master_before;
    let mut touched_coords: Vec<(usize, usize)> = Vec::with_capacity(edits.len());
    let mut seen_coords: HashSet<(usize, usize)> = HashSet::with_capacity(edits.len());
    for edit in edits {
        if edit.row >= master_map.rows || edit.col >= master_map.cols {
            return Err(format!(
                "Cell ({},{}) is outside map bounds ({}x{})",
                edit.row, edit.col, master_map.rows, master_map.cols
            ));
        }
        let master_snapshot = master_work.clone();
        for (idx, slave) in slaves.iter().enumerate() {
            let mut m_copy = master_snapshot.clone();
            apply_synchronized_edit(
                MapCouplingMode::from(slave.mode),
                master_map.rows,
                master_map.cols,
                &mut m_copy,
                &mut slave_matrices[idx],
                edit.row,
                edit.col,
                edit.value,
            )
            .map_err(str::to_string)?;
        }
        master_work[edit.row][edit.col] = edit.value;
        if seen_coords.insert((edit.row, edit.col)) {
            touched_coords.push((edit.row, edit.col));
        }
    }

    let rom_len = mem.len();
    let mut planned: Vec<(usize, f64, kivi_core::types::DType, kivi_core::types::Endian)> =
        Vec::with_capacity(edits.len() * (1 + slaves.len()));

    let plan_map_writes = |map_def: &MapDef,
                           matrix: &[Vec<f64>],
                           planned: &mut Vec<(usize, f64, kivi_core::types::DType, kivi_core::types::Endian)>|
     -> Result<(), String> {
        let elem_bytes = map_def.dtype.byte_size();
        let vars = resolve_math_vars(map_def, mem);
        for &(r, c) in &touched_coords {
            let offset = cell_offset(map_def, r, c, elem_bytes);
            if offset < 0 {
                return Err(format!("Map cell ({r},{c}) resolves to negative offset"));
            }
            let off = offset as usize;
            if off.saturating_add(elem_bytes) > rom_len {
                return Err(format!(
                    "Cell ({r},{c}) at 0x{:X} exceeds ROM length 0x{:X}",
                    off, rom_len
                ));
            }
            let (eq, _) = resolve_cell_equation(map_def, r, c);
            let reader = |rr: usize, cc: usize, use_raw: bool| {
                resolve_cell_ref(map_def, mem, &vars, rr, cc, use_raw)
            };
            let ctx = EvalContext {
                row: r,
                col: c,
                rows: map_def.rows,
                cols: map_def.cols,
                cell_address: off,
                vars: Some(&vars),
                cell_reader: Some(&reader),
                ..Default::default()
            };
            let raw = invert_scaling_for_dtype(eq, matrix[r][c], map_def.dtype, Some(&ctx))
                .map_err(|e| e.to_string())?;
            planned.push((off, raw, map_def.dtype, map_def.endian));
        }
        Ok(())
    };

    plan_map_writes(master_map, &master_work, &mut planned)?;
    for (idx, slave) in slaves.iter().enumerate() {
        plan_map_writes(&slave.map_def, &slave_matrices[idx], &mut planned)?;
    }

    let applied_cells = planned.len();
    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for (off, raw, dtype, endian) in planned {
        let (written_off, old_bytes, new_bytes) = mem
            .write_value_deferred_hash(off, raw, dtype, endian)
            .map_err(|e| e.to_string())?;
        if old_bytes != new_bytes {
            changed_bytes += new_bytes.len();
            patches.push(BytePatch {
                offset: written_off,
                old_bytes,
                new_bytes,
            });
        }
    }

    let hashes = if patches.is_empty() {
        mem.hashes().clone()
    } else {
        let tx_label = label
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                if slaves.is_empty() {
                    format!("Edit {} ({} cell(s))", master_map.name, edits.len())
                } else {
                    format!(
                        "Coupled Edit {} + {} slave(s) ({} cell(s))",
                        master_map.name,
                        slaves.len(),
                        edits.len()
                    )
                }
            });
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        state.bump_rom();
        mem.recompute_hashes().clone()
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells,
        changed_bytes,
        undo: undo_guard.status(),
    })
}


pub fn copy_map_cells_from_document_inner(
    source_doc_id: &str,
    source_map: &MapDef,
    target_map: &MapDef,
    cells: Option<&[(usize, usize)]>,
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    crate::commands::rom::ensure_writable_map(target_map)?;
    if source_map.rows != target_map.rows || source_map.cols != target_map.cols {
        return Err(format!(
            "Source map dimensions ({}x{}) do not match target map dimensions ({}x{})",
            source_map.rows, source_map.cols, target_map.rows, target_map.cols
        ));
    }

    let docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;

    let source_matrix = if docs_guard.active_id.as_deref() == Some(source_doc_id) {
        let active_mem = mem_guard
            .as_ref()
            .ok_or_else(|| "Active document has no loaded binary".to_string())?;
        extract_matrix_from_mem(source_map, active_mem)?
    } else {
        let entry = docs_guard
            .docs
            .iter()
            .find(|d| d.id == source_doc_id)
            .ok_or_else(|| format!("Source ROM document not found: {source_doc_id}"))?;
        let src_mem = entry
            .memory
            .as_ref()
            .ok_or_else(|| format!("Source document '{source_doc_id}' has no loaded binary"))?;
        extract_matrix_from_mem(source_map, src_mem)?
    };

    let target_mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No active binary loaded".to_string())?;

    let mut coords: Vec<(usize, usize)> = Vec::new();
    match cells {
        Some(list) if !list.is_empty() => {
            let mut seen = HashSet::with_capacity(list.len());
            for &(r, c) in list {
                if r >= target_map.rows || c >= target_map.cols {
                    return Err(format!(
                        "Cell ({r},{c}) is outside target map bounds ({}x{})",
                        target_map.rows, target_map.cols
                    ));
                }
                if seen.insert((r, c)) {
                    coords.push((r, c));
                }
            }
        }
        Some(_) => {
            return Ok(PatchCommitOutcome {
                hashes: target_mem.hashes().clone(),
                applied_cells: 0,
                changed_bytes: 0,
                undo: undo_guard.status(),
            });
        }
        None => {
            for r in 0..target_map.rows {
                for c in 0..target_map.cols {
                    coords.push((r, c));
                }
            }
        }
    }

    let elem_bytes = target_map.dtype.byte_size();
    let rom_len = target_mem.len();
    let vars = resolve_math_vars(target_map, target_mem);
    let mut planned: Vec<(usize, f64)> = Vec::with_capacity(coords.len());
    for &(r, c) in &coords {
        let offset = cell_offset(target_map, r, c, elem_bytes);
        if offset < 0 {
            return Err(format!("Target cell ({r},{c}) resolves to negative offset"));
        }
        let off = offset as usize;
        if off.saturating_add(elem_bytes) > rom_len {
            return Err(format!(
                "Target cell ({r},{c}) at 0x{:X} exceeds ROM length 0x{:X}",
                off, rom_len
            ));
        }
        let (eq, _) = resolve_cell_equation(target_map, r, c);
        let reader = |rr: usize, cc: usize, use_raw: bool| {
            resolve_cell_ref(target_map, target_mem, &vars, rr, cc, use_raw)
        };
        let ctx = EvalContext {
            row: r,
            col: c,
            rows: target_map.rows,
            cols: target_map.cols,
            cell_address: off,
            vars: Some(&vars),
            cell_reader: Some(&reader),
            ..Default::default()
        };
        let raw = invert_scaling_for_dtype(eq, source_matrix[r][c], target_map.dtype, Some(&ctx))
            .map_err(|e| e.to_string())?;
        planned.push((off, raw));
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for &(off, raw) in &planned {
        let (written_off, old_b, new_b) = target_mem
            .write_value_deferred_hash(off, raw, target_map.dtype, target_map.endian)
            .map_err(|e| e.to_string())?;
        if old_b != new_b {
            changed_bytes += new_b.len();
            patches.push(BytePatch {
                offset: written_off,
                old_bytes: old_b,
                new_bytes: new_b,
            });
        }
    }

    let hashes = if patches.is_empty() {
        target_mem.hashes().clone()
    } else {
        let tx_label = label
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                format!(
                    "Copy {} ({} cell(s)) from {}",
                    target_map.name,
                    coords.len(),
                    source_doc_id
                )
            });
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        state.bump_rom();
        target_mem.recompute_hashes().clone()
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells: coords.len(),
        changed_bytes,
        undo: undo_guard.status(),
    })
}

