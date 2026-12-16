use super::types::{CellWriteInput, CoupledSlaveInput, PatchCommitOutcome};
use crate::commands::rom::{
    byte_ranges_overlap, collect_axis_byte_ranges, collect_map_cell_ranges_for_overlap,
    evaluate_axis_point_with_context, extract_unrounded_matrix_from_mem_with_context,
    extract_unrounded_matrix_with_status_from_mem_with_context, invert_axis_point_with_context,
    plan_cell_write_with_context, resolve_authoritative_map_for_mutation, rollback_mem_patches,
    write_map_cell_deferred_hash, xdf_base_offset,
};
use crate::commands::AppState;
use kivi_core::types::DType;
use kivi_core::undo_history::BytePatch;
use kivi_defs::model::{
    checked_axis_element_byte_offset, checked_cell_byte_offset, AxisDef, AxisProvenance,
    AxisSource, MapDef, MapKind,
};
use kivi_defs::twin_maps::{apply_synchronized_edit, MapCouplingMode};
use kivi_defs::xdf::hydrate_maps_axes_from_rom;
use std::collections::HashSet;

fn describe_non_editable_axis(axis: &AxisDef, axis_label: &str, map_name: &str) -> String {
    if axis.read_only {
        return format!("{axis_label} axis on '{map_name}' is marked read-only and cannot be modified");
    }
    if let Some(ref err) = axis.conversion_error {
        return format!(
            "{axis_label} axis on '{map_name}' has a scaling conversion error ({err}); engineering axis editing is disabled"
        );
    }
    if axis.address == 0
        && (axis.provenance == AxisProvenance::RomBacked || axis.source == AxisSource::InternalPure)
    {
        return format!(
            "{axis_label} axis on '{map_name}' references ROM offset 0x00, which is blocked for ROM axis editing"
        );
    }
    if let Some(ref reason) = axis.state_reason {
        if !reason.trim().is_empty() {
            return format!(
                "{axis_label} axis on '{map_name}' is not editable ({reason}); ROM axis editing is disabled"
            );
        }
    }
    let prov = axis.effective_provenance();
    if prov == AxisProvenance::RomBacked && axis.provenance_unverified {
        return format!(
            "{axis_label} axis on '{map_name}' comes from a legacy XDF without verified provenance metadata and is read-only until verified"
        );
    }
    let kind = match prov {
        AxisProvenance::Fixed => "fixed label-only definition metadata",
        AxisProvenance::Virtual => "a virtual index axis",
        AxisProvenance::Inferred => "an unverified inferred blind-scan axis",
        AxisProvenance::Missing if axis.source == AxisSource::External => {
            "a label-only axis (missing ROM address metadata)"
        }
        AxisProvenance::Missing => "missing ROM address metadata",
        AxisProvenance::Unsupported => "an unsupported axis representation",
        AxisProvenance::RomBacked => "non-writable or invalid length",
    };
    format!("{axis_label} axis on '{map_name}' is {kind} and cannot be written to ROM")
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

fn axis_ranges_have_internal_overlap(ranges: &[(usize, usize)]) -> bool {
    for (i, &(s1, e1)) in ranges.iter().enumerate() {
        for &(s2, e2) in &ranges[i + 1..] {
            if s1 < e2 && s2 < e1 {
                return true;
            }
        }
    }
    false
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

    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let base_offset = xdf_base_offset(xdf_defs_guard.as_ref());
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let rom_len = mem.len();

    let caller_uid = map_def
        .unique_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let registered_in_workspace = maps_guard.iter().any(|m| {
        m.id == map_def.id
            || caller_uid.is_some_and(|u| {
                m.unique_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    == Some(u)
            })
    });
    let mut auth_map =
        resolve_authoritative_map_for_mutation(map_def, &maps_guard, rom_len, None)?;
    if registered_in_workspace {
        hydrate_maps_axes_from_rom(std::slice::from_mut(&mut auth_map), mem.as_slice());
    }

    let axis = if is_x {
        auth_map.x_axis.as_ref()
    } else {
        auth_map.y_axis.as_ref()
    }
    .ok_or_else(|| format!("Map '{}' does not define an {axis_kind} axis", auth_map.name))?;

    if !axis.is_rom_editable() {
        return Err(describe_non_editable_axis(
            axis,
            &axis_kind.to_ascii_uppercase(),
            &auth_map.name,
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

    let axis_bytes = axis.dtype.byte_size().max(1);
    let mut axis_ranges = Vec::with_capacity(axis.length);
    for idx in 0..axis.length {
        let off = checked_axis_element_byte_offset(axis, idx, rom_len).map_err(|err| {
            format!("Axis point {idx} exceeds ROM length 0x{rom_len:X} ({err})")
        })?;
        axis_ranges.push((off, off + axis_bytes));
    }
    if axis_ranges_have_internal_overlap(&axis_ranges) {
        return Err("Axis breakpoint byte ranges overlap; check axis stride".to_string());
    }
    if !registered_in_workspace && !maps_guard.is_empty() {
        for ws_map in maps_guard.iter() {
            if ws_map.read_only {
                let ro_z_ranges = collect_map_cell_ranges_for_overlap(ws_map, rom_len);
                if byte_ranges_overlap(&axis_ranges, &ro_z_ranges) {
                    return Err(format!(
                        "Target axis overlaps read-only workspace definition '{}'",
                        ws_map.name
                    ));
                }
            }
            for ws_ax in [ws_map.x_axis.as_ref(), ws_map.y_axis.as_ref()].into_iter().flatten() {
                if !ws_ax.is_rom_editable_for_len(rom_len) {
                    let protected = collect_axis_byte_ranges(ws_ax, rom_len);
                    if byte_ranges_overlap(&axis_ranges, &protected) {
                        return Err(format!(
                            "Target axis overlaps non-editable workspace axis on '{}'",
                            ws_map.name
                        ));
                    }
                }
            }
        }
    }

    let mut old_breakpoints = Vec::with_capacity(axis.length);
    let mut actual_new_breakpoints = Vec::with_capacity(axis.length);
    let mut axis_writes = Vec::with_capacity(axis.length);
    for (idx, (&new_bp, &(off, _))) in new_breakpoints.iter().zip(axis_ranges.iter()).enumerate() {
        let raw_old = mem
            .read_value(off, axis.dtype, axis.endian)
            .map_err(|e| e.to_string())?;
        let scaled_old = evaluate_axis_point_with_context(
            axis,
            mem,
            &maps_guard,
            idx,
            off,
            base_offset,
            raw_old,
        )?;
        old_breakpoints.push(scaled_old);
        let raw_new = invert_axis_point_with_context(
            axis,
            mem,
            &maps_guard,
            idx,
            off,
            base_offset,
            new_bp,
        )?;
        let quantized_raw = match axis.dtype {
            DType::F32 => {
                let f = raw_new as f32;
                if !f.is_finite() {
                    return Err(format!(
                        "Axis breakpoint[{idx}] raw value {raw_new} overflows IEEE-754 f32"
                    ));
                }
                f as f64
            }
            _ => raw_new.round(),
        };
        let actual_bp = evaluate_axis_point_with_context(
            axis,
            mem,
            &maps_guard,
            idx,
            off,
            base_offset,
            quantized_raw,
        )?;
        actual_new_breakpoints.push(actual_bp);
        axis_writes.push((off, quantized_raw));
    }

    let mut z_writes: Vec<(usize, f64)> = Vec::new();
    if resample_z {
        if actual_new_breakpoints.len() >= 2 {
            let strictly_asc = actual_new_breakpoints.windows(2).all(|w| w[1] > w[0]);
            let strictly_desc = actual_new_breakpoints.windows(2).all(|w| w[1] < w[0]);
            if !strictly_asc && !strictly_desc {
                return Err(
                    "New axis breakpoints must be strictly monotonic after hardware quantization when resampling Z values"
                        .to_string(),
                );
            }
        }
        if is_x && auth_map.cols != axis.length {
            return Err(format!(
                "Cannot resample Z along X: map cols ({}) != axis length ({})",
                auth_map.cols, axis.length
            ));
        }
        if !is_x && auth_map.rows != axis.length {
            return Err(format!(
                "Cannot resample Z along Y: map rows ({}) != axis length ({})",
                auth_map.rows, axis.length
            ));
        }

        let elem_bytes = auth_map.dtype.byte_size().max(1);
        let mut z_ranges = Vec::with_capacity(auth_map.rows.saturating_mul(auth_map.cols));
        for r in 0..auth_map.rows {
            for c in 0..auth_map.cols {
                let off = checked_cell_byte_offset(&auth_map, r, c, rom_len)?;
                z_ranges.push((off, off + elem_bytes));
            }
        }
        if byte_ranges_overlap(&axis_ranges, &z_ranges) {
            return Err(
                "Axis write byte range overlaps Z table byte range; refusing overlapping axis/Z resample"
                    .to_string(),
            );
        }

        let status = extract_unrounded_matrix_with_status_from_mem_with_context(
            &auth_map,
            mem,
            &maps_guard,
            base_offset,
        )?;
        if let Some(ref err) = status.conversion_error {
            return Err(format!(
                "Cannot resample Z: map engineering conversion failed ({err})"
            ));
        }
        if !status.failed_cells.is_empty() {
            return Err(
                "Cannot resample Z: map engineering conversion failed for one or more cells"
                    .to_string(),
            );
        }
        let cur_z = status.matrix;
        let mut resampled_z = cur_z.clone();
        if is_x {
            for (r, row_vals) in cur_z.iter().enumerate() {
                resampled_z[r] =
                    resample_1d_monotonic(&old_breakpoints, row_vals, &actual_new_breakpoints)?;
            }
        } else {
            for c in 0..auth_map.cols {
                let col_vals: Vec<f64> = (0..auth_map.rows).map(|r| cur_z[r][c]).collect();
                let next_col =
                    resample_1d_monotonic(&old_breakpoints, &col_vals, &actual_new_breakpoints)?;
                for (r, val) in next_col.into_iter().enumerate() {
                    resampled_z[r][c] = val;
                }
            }
        }

        for (r, row_vals) in resampled_z.iter().enumerate() {
            for (c, &new_z) in row_vals.iter().enumerate() {
                z_writes.push(plan_cell_write_with_context(
                    &auth_map,
                    mem,
                    &maps_guard,
                    base_offset,
                    r,
                    c,
                    new_z,
                )?);
            }
        }
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for (off, raw_new) in axis_writes {
        match mem.write_value_deferred_hash(off, raw_new, axis.dtype, axis.endian) {
            Ok((written_off, old_b, new_b)) => {
                if old_b != new_b {
                    changed_bytes += new_b.len();
                    patches.push(BytePatch {
                        offset: written_off,
                        old_bytes: old_b,
                        new_bytes: new_b,
                    });
                }
            }
            Err(e) => {
                rollback_mem_patches(mem, &patches);
                return Err(e.to_string());
            }
        }
    }
    let applied_cells = new_breakpoints.len() + z_writes.len();
    for (off, raw_z) in z_writes {
        match mem.write_value_deferred_hash(off, raw_z, auth_map.dtype, auth_map.endian) {
            Ok((written_off, old_b, new_b)) => {
                if old_b != new_b {
                    changed_bytes += new_b.len();
                    patches.push(BytePatch {
                        offset: written_off,
                        old_bytes: old_b,
                        new_bytes: new_b,
                    });
                }
            }
            Err(e) => {
                rollback_mem_patches(mem, &patches);
                return Err(e.to_string());
            }
        }
    }

    let tx_label = label
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            if resample_z {
                format!(
                    "Rescale {} {} Axis + Resample Z",
                    auth_map.name,
                    axis_kind.to_ascii_uppercase()
                )
            } else {
                format!(
                    "Edit {} {} Axis",
                    auth_map.name,
                    axis_kind.to_ascii_uppercase()
                )
            }
        });
    Ok(super::session::commit_patch_transaction_locked(
        patches,
        applied_cells,
        changed_bytes,
        tx_label,
        mem,
        &mut maps_guard,
        xdf_defs_guard.as_mut(),
        &mut undo_guard,
        state,
    ))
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
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let base_offset = xdf_base_offset(xdf_defs_guard.as_ref());
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let rom_len = mem.len();
    let auth_master =
        resolve_authoritative_map_for_mutation(master_map, &maps_guard, rom_len, None)?;
    let mut auth_slaves = Vec::with_capacity(slaves.len());
    for slave in slaves {
        auth_slaves.push(resolve_authoritative_map_for_mutation(
            &slave.map_def,
            &maps_guard,
            rom_len,
            None,
        )?);
    }

    if edits.is_empty() {
        return Ok(PatchCommitOutcome::unchanged(
            mem.hashes().clone(),
            undo_guard.status(),
            state.revisions().rom_revision,
        ));
    }

    for auth_slave in &auth_slaves {
        if auth_slave.rows != auth_master.rows || auth_slave.cols != auth_master.cols {
            return Err(format!(
                "Coupled map '{}' dimensions ({}x{}) do not match master '{}' ({}x{})",
                auth_slave.name,
                auth_slave.rows,
                auth_slave.cols,
                auth_master.name,
                auth_master.rows,
                auth_master.cols
            ));
        }
    }

    let master_before = extract_unrounded_matrix_from_mem_with_context(
        &auth_master,
        mem,
        &maps_guard,
        base_offset,
    )?;
    let mut slave_matrices = Vec::with_capacity(auth_slaves.len());
    for auth_slave in &auth_slaves {
        slave_matrices.push(extract_unrounded_matrix_from_mem_with_context(
            auth_slave,
            mem,
            &maps_guard,
            base_offset,
        )?);
    }

    let mut master_work = master_before;
    let mut touched_coords: Vec<(usize, usize)> = Vec::with_capacity(edits.len());
    let mut seen_coords: HashSet<(usize, usize)> = HashSet::with_capacity(edits.len());
    for edit in edits {
        if !edit.value.is_finite() {
            return Err(format!("Non-finite cell value at ({},{})", edit.row, edit.col));
        }
        if edit.row >= auth_master.rows || edit.col >= auth_master.cols {
            return Err(format!(
                "Cell ({},{}) is outside map bounds ({}x{})",
                edit.row, edit.col, auth_master.rows, auth_master.cols
            ));
        }
        let prev_master = master_work[edit.row][edit.col];
        for (idx, slave) in slaves.iter().enumerate() {
            apply_synchronized_edit(
                MapCouplingMode::from(slave.mode),
                auth_master.rows,
                auth_master.cols,
                &mut master_work,
                &mut slave_matrices[idx],
                edit.row,
                edit.col,
                edit.value,
            )
            .map_err(str::to_string)?;
            // Restore original master coordinate before applying next slave
            master_work[edit.row][edit.col] = prev_master;
        }
        master_work[edit.row][edit.col] = edit.value;
        if seen_coords.insert((edit.row, edit.col)) {
            touched_coords.push((edit.row, edit.col));
        }
    }

    let mut planned: Vec<(usize, f64, &MapDef)> =
        Vec::with_capacity(edits.len() * (1 + auth_slaves.len()));

    fn push_map_writes<'b>(
        map_def: &'b MapDef,
        matrix: &[Vec<f64>],
        touched_coords: &[(usize, usize)],
        mem: &kivi_core::memory_map::MemoryMap,
        all_maps: &[MapDef],
        base_offset: i64,
        planned: &mut Vec<(usize, f64, &'b MapDef)>,
    ) -> Result<(), String> {
        for &(r, c) in touched_coords {
            let (off, raw) = plan_cell_write_with_context(
                map_def,
                mem,
                all_maps,
                base_offset,
                r,
                c,
                matrix[r][c],
            )?;
            planned.push((off, raw, map_def));
        }
        Ok(())
    }

    push_map_writes(
        &auth_master,
        &master_work,
        &touched_coords,
        mem,
        &maps_guard,
        base_offset,
        &mut planned,
    )?;
    for (idx, auth_slave) in auth_slaves.iter().enumerate() {
        push_map_writes(
            auth_slave,
            &slave_matrices[idx],
            &touched_coords,
            mem,
            &maps_guard,
            base_offset,
            &mut planned,
        )?;
    }

    let applied_cells = planned.len();
    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for (off, raw, target_def) in planned {
        match write_map_cell_deferred_hash(mem, off, raw, target_def, true) {
            Ok((written_off, old_bytes, new_bytes)) => {
                if old_bytes != new_bytes {
                    changed_bytes += new_bytes.len();
                    patches.push(BytePatch {
                        offset: written_off,
                        old_bytes,
                        new_bytes,
                    });
                }
            }
            Err(e) => {
                rollback_mem_patches(mem, &patches);
                return Err(e);
            }
        }
    }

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
    Ok(super::session::commit_patch_transaction_locked(
        patches,
        applied_cells,
        changed_bytes,
        tx_label,
        mem,
        &mut maps_guard,
        xdf_defs_guard.as_mut(),
        &mut undo_guard,
        state,
    ))
}


pub fn copy_map_cells_from_document_checked_inner(
    source_doc_id: &str,
    source_map: &MapDef,
    target_map: &MapDef,
    cells: Option<&[(usize, usize)]>,
    label: Option<&str>,
    expected_doc_id: Option<&str>,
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
    docs_guard.check_expected_active(expected_doc_id)?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let base_offset = xdf_base_offset(xdf_defs_guard.as_ref());
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;

    let source_matrix = if docs_guard.active_id.as_deref() == Some(source_doc_id) {
        let active_mem = mem_guard
            .as_ref()
            .ok_or_else(|| "Active document has no loaded binary".to_string())?;
        extract_unrounded_matrix_from_mem_with_context(
            source_map,
            active_mem,
            &maps_guard,
            base_offset,
        )?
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
        let src_base = entry
            .xdf_definitions
            .as_ref()
            .map(|d| {
                if d.header.base_subtract {
                    -d.header.base_offset
                } else {
                    d.header.base_offset
                }
            })
            .unwrap_or(0);
        extract_unrounded_matrix_from_mem_with_context(source_map, src_mem, &entry.maps, src_base)?
    };

    let target_mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No active binary loaded".to_string())?;
    let rom_len = target_mem.len();
    let auth_target =
        resolve_authoritative_map_for_mutation(target_map, &maps_guard, rom_len, None)?;

    let mut coords: Vec<(usize, usize)> = Vec::new();
    match cells {
        Some(list) if !list.is_empty() => {
            let mut seen = HashSet::with_capacity(list.len());
            for &(r, c) in list {
                if r >= auth_target.rows || c >= auth_target.cols {
                    return Err(format!(
                        "Cell ({r},{c}) is outside target map bounds ({}x{})",
                        auth_target.rows, auth_target.cols
                    ));
                }
                if seen.insert((r, c)) {
                    coords.push((r, c));
                }
            }
        }
        Some(_) => {
            return Ok(PatchCommitOutcome::unchanged(
                target_mem.hashes().clone(),
                undo_guard.status(),
                state.revisions().rom_revision,
            ));
        }
        None => {
            for r in 0..auth_target.rows {
                for c in 0..auth_target.cols {
                    coords.push((r, c));
                }
            }
        }
    }

    let is_flag_transfer = auth_target.kind == MapKind::Flag || source_map.kind == MapKind::Flag;
    let src_flag_mask = source_map.bit_mask.filter(|&m| m != 0).unwrap_or(1);
    let target_flag_mask = auth_target.bit_mask.filter(|&m| m != 0).unwrap_or(1);
    let mut planned: Vec<(usize, f64)> = Vec::with_capacity(coords.len());
    for &(r, c) in &coords {
        let copied_val = if is_flag_transfer && source_map.kind == MapKind::Flag {
            let src_bits = source_matrix[r][c].round() as i64 as u32;
            if (src_bits & src_flag_mask) != 0 {
                f64::from(target_flag_mask)
            } else {
                0.0
            }
        } else {
            source_matrix[r][c]
        };
        planned.push(plan_cell_write_with_context(
            &auth_target,
            target_mem,
            &maps_guard,
            base_offset,
            r,
            c,
            copied_val,
        )?);
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for &(off, raw) in &planned {
        match write_map_cell_deferred_hash(target_mem, off, raw, &auth_target, !is_flag_transfer) {
            Ok((written_off, old_b, new_b)) => {
                if old_b != new_b {
                    changed_bytes += new_b.len();
                    patches.push(BytePatch {
                        offset: written_off,
                        old_bytes: old_b,
                        new_bytes: new_b,
                    });
                }
            }
            Err(e) => {
                rollback_mem_patches(target_mem, &patches);
                return Err(e);
            }
        }
    }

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
    Ok(super::session::commit_patch_transaction_locked(
        patches,
        coords.len(),
        changed_bytes,
        tx_label,
        target_mem,
        &mut maps_guard,
        xdf_defs_guard.as_mut(),
        &mut undo_guard,
        state,
    ))
}

pub fn copy_map_cells_from_document_inner(
    source_doc_id: &str,
    source_map: &MapDef,
    target_map: &MapDef,
    cells: Option<&[(usize, usize)]>,
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    copy_map_cells_from_document_checked_inner(
        source_doc_id,
        source_map,
        target_map,
        cells,
        label,
        None,
        state,
    )
}

