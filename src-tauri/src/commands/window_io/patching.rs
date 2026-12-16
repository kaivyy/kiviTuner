use super::types::{ByteWriteInput, CellWriteInput, PatchCommitOutcome};
use crate::commands::rom::{
    plan_cell_write_with_context, resolve_authoritative_map_for_mutation,
    revert_map_cell_deferred_hash, rollback_mem_patches, sync_group_peer_maps,
    validate_map_cell_lookup_constraint, write_map_cell_deferred_hash, xdf_base_offset,
};
use crate::commands::AppState;
use kivi_core::undo_history::BytePatch;
use kivi_defs::expr::dtype_numeric_bounds;
use kivi_defs::model::{checked_cell_byte_offset, MapDef};
use std::collections::HashSet;

pub fn patch_map_cells_inner(
    map_def: &MapDef,
    edits: &[CellWriteInput],
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    crate::commands::rom::ensure_writable_map(map_def)?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let base_offset = xdf_base_offset(xdf_defs_guard.as_ref());
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let rom_len = mem.len();
    let auth_map = resolve_authoritative_map_for_mutation(map_def, &maps_guard, rom_len, None)?;

    if edits.is_empty() {
        return Ok(PatchCommitOutcome::unchanged(
            mem.hashes().clone(),
            undo_guard.status(),
            state.revisions().rom_revision,
        ));
    }

    let mut planned: Vec<(usize, f64, &MapDef)> = Vec::with_capacity(edits.len());

    for edit in edits {
        let (off, raw) = plan_cell_write_with_context(
            &auth_map,
            mem,
            &maps_guard,
            base_offset,
            edit.row,
            edit.col,
            edit.value,
        )?;
        validate_map_cell_lookup_constraint(
            &auth_map,
            raw,
            Some(edit.value),
            xdf_defs_guard.as_ref(),
        )?;
        planned.push((off, raw, &auth_map));
    }
    let sync_peers = sync_group_peer_maps(&auth_map, xdf_defs_guard.as_ref(), &maps_guard);
    let mut peer_planned: Vec<(usize, f64, MapDef)> =
        Vec::with_capacity(edits.len().saturating_mul(sync_peers.len()));
    for peer in &sync_peers {
        for edit in edits {
            let (off, raw) = plan_cell_write_with_context(
                peer,
                mem,
                &maps_guard,
                base_offset,
                edit.row,
                edit.col,
                edit.value,
            )?;
            validate_map_cell_lookup_constraint(
                peer,
                raw,
                Some(edit.value),
                xdf_defs_guard.as_ref(),
            )?;
            peer_planned.push((off, raw, peer.clone()));
        }
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for &(off, raw, target_def) in &planned {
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
    for (off, raw, peer_def) in &peer_planned {
        match write_map_cell_deferred_hash(mem, *off, *raw, peer_def, true) {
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
        .unwrap_or_else(|| format!("Edit {} ({} cell(s))", auth_map.name, edits.len()));
    Ok(super::session::commit_patch_transaction_locked(
        patches,
        edits.len(),
        changed_bytes,
        tx_label,
        mem,
        &mut maps_guard,
        xdf_defs_guard.as_mut(),
        &mut undo_guard,
        state,
    ))
}

pub fn patch_rom_bytes_inner(
    writes: &[ByteWriteInput],
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;

    if writes.is_empty() {
        return Ok(PatchCommitOutcome::unchanged(
            mem.hashes().clone(),
            undo_guard.status(),
            state.revisions().rom_revision,
        ));
    }

    let rom_len = mem.len();
    for w in writes {
        if w.offset.saturating_add(w.bytes.len()) > rom_len {
            return Err(format!(
                "Byte write at 0x{:X}..0x{:X} exceeds ROM length 0x{:X}",
                w.offset,
                w.offset.saturating_add(w.bytes.len()),
                rom_len
            ));
        }
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for w in writes {
        if w.bytes.is_empty() {
            continue;
        }
        let (old_bytes, new_bytes) = mem
            .write_slice_deferred_hash(w.offset, &w.bytes)
            .map_err(|e| e.to_string())?;
        if old_bytes != new_bytes {
            changed_bytes += new_bytes.len();
            patches.push(BytePatch {
                offset: w.offset,
                old_bytes,
                new_bytes,
            });
        }
    }

    let tx_label = label
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("Hex Edit ({} byte(s))", changed_bytes));
    Ok(super::session::commit_patch_transaction_locked(
        patches,
        writes.len(),
        changed_bytes,
        tx_label,
        mem,
        &mut maps_guard,
        xdf_defs_guard.as_mut(),
        &mut undo_guard,
        state,
    ))
}


/// Patches cells directly from raw unscaled numeric values (no inverse equation drift).
pub fn patch_map_raw_cells_inner(
    map_def: &MapDef,
    edits: &[CellWriteInput],
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    crate::commands::rom::ensure_writable_map(map_def)?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let rom_len = mem.len();
    let auth_map = resolve_authoritative_map_for_mutation(map_def, &maps_guard, rom_len, None)?;

    if edits.is_empty() {
        return Ok(PatchCommitOutcome::unchanged(
            mem.hashes().clone(),
            undo_guard.status(),
            state.revisions().rom_revision,
        ));
    }

    let (lo, hi, is_int) = dtype_numeric_bounds(auth_map.dtype);
    let mut planned: Vec<(usize, f64)> = Vec::with_capacity(edits.len());

    for edit in edits {
        if !edit.value.is_finite() {
            return Err(format!("Non-finite raw cell value at ({},{})", edit.row, edit.col));
        }
        let off = checked_cell_byte_offset(&auth_map, edit.row, edit.col, rom_len)?;
        if edit.value < lo || edit.value > hi {
            return Err(format!(
                "Raw cell value {} at ({},{}) is outside range [{}, {}]",
                edit.value, edit.row, edit.col, lo, hi
            ));
        }
        let normalized = if is_int { edit.value.round() } else { edit.value };
        validate_map_cell_lookup_constraint(&auth_map, normalized, None, xdf_defs_guard.as_ref())?;
        planned.push((off, normalized));
    }
    let sync_peers = sync_group_peer_maps(&auth_map, xdf_defs_guard.as_ref(), &maps_guard);
    let mut peer_planned: Vec<(usize, f64, MapDef)> =
        Vec::with_capacity(edits.len().saturating_mul(sync_peers.len()));
    for peer in &sync_peers {
        let (plo, phi, pis_int) = dtype_numeric_bounds(peer.dtype);
        for edit in edits {
            let off = checked_cell_byte_offset(peer, edit.row, edit.col, rom_len)?;
            if edit.value < plo || edit.value > phi {
                return Err(format!(
                    "Raw cell value {} exceeds synced peer '{}' range [{}, {}]",
                    edit.value, peer.name, plo, phi
                ));
            }
            let norm = if pis_int { edit.value.round() } else { edit.value };
            validate_map_cell_lookup_constraint(peer, norm, None, xdf_defs_guard.as_ref())?;
            peer_planned.push((off, norm, peer.clone()));
        }
    }

    let mut patches: Vec<BytePatch> = Vec::with_capacity(planned.len() + peer_planned.len());
    let mut changed_bytes = 0usize;
    for (off, raw) in planned {
        match write_map_cell_deferred_hash(mem, off, raw, &auth_map, true) {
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
    for (off, raw, peer_def) in peer_planned {
        match write_map_cell_deferred_hash(mem, off, raw, &peer_def, true) {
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
        .unwrap_or_else(|| format!("Raw edit {} ({} cell(s))", auth_map.name, edits.len()));
    Ok(super::session::commit_patch_transaction_locked(
        patches,
        edits.len(),
        changed_bytes,
        tx_label,
        mem,
        &mut maps_guard,
        xdf_defs_guard.as_mut(),
        &mut undo_guard,
        state,
    ))
}


/// Maximum number of cells permitted in a single map revert request, matching
/// `kivi_defs::xdf::types::MAX_TABLE_CELLS` and `commands::rom::MAX_UI_MATRIX_CELLS`.
pub const MAX_REVERT_CELLS: usize = 65_536;

pub fn revert_map_cells_to_original_inner(
    map_def: &MapDef,
    cells: Option<&[(usize, usize)]>,
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    crate::commands::rom::ensure_writable_map(map_def)?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let orig_guard = crate::commands::lock_or_err(&state.original_memory, "original_memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;

    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let orig = orig_guard
        .as_ref()
        .ok_or_else(|| "No stock baseline binary loaded".to_string())?;

    let rom_len = mem.len().min(orig.len());
    let auth_map = resolve_authoritative_map_for_mutation(map_def, &maps_guard, rom_len, None)?;
    let elem_bytes = auth_map.dtype.byte_size();
    let coords: Vec<(usize, usize)> = match cells {
        Some([]) => Vec::new(),
        Some(list) => {
            if list.len() > MAX_REVERT_CELLS {
                return Err(format!(
                    "Revert cell count {} exceeds maximum supported limit of {} cells",
                    list.len(),
                    MAX_REVERT_CELLS
                ));
            }
            let mut seen = std::collections::HashSet::with_capacity(list.len());
            list.iter().copied().filter(|&rc| seen.insert(rc)).collect()
        }
        None => {
            if auth_map.rows == 0 || auth_map.cols == 0 {
                Vec::new()
            } else {
                let total = auth_map.rows.checked_mul(auth_map.cols).ok_or_else(|| {
                    format!(
                        "Map dimensions {}x{} overflow revert cell count",
                        auth_map.rows, auth_map.cols
                    )
                })?;
                if total > MAX_REVERT_CELLS {
                    return Err(format!(
                        "Map cell count {total} exceeds maximum supported revert limit of {MAX_REVERT_CELLS} cells"
                    ));
                }
                let mut all = Vec::with_capacity(total);
                for r in 0..auth_map.rows {
                    for c in 0..auth_map.cols {
                        all.push((r, c));
                    }
                }
                all
            }
        }
    };

    if coords.is_empty() {
        return Ok(PatchCommitOutcome::unchanged(
            mem.hashes().clone(),
            undo_guard.status(),
            state.revisions().rom_revision,
        ));
    }

    let mut seen_offsets: HashSet<(usize, u32)> = HashSet::with_capacity(coords.len());
    let mut planned: Vec<(usize, Vec<u8>, MapDef)> = Vec::with_capacity(coords.len());
    let orig_slice = orig.as_slice();
    let auth_mask = auth_map.bit_mask.unwrap_or(0);

    for &(r, c) in &coords {
        let off = checked_cell_byte_offset(&auth_map, r, c, rom_len)?;
        if seen_offsets.insert((off, auth_mask)) {
            planned.push((off, orig_slice[off..off + elem_bytes].to_vec(), auth_map.clone()));
        }
    }
    let sync_peers = sync_group_peer_maps(&auth_map, xdf_defs_guard.as_ref(), &maps_guard);
    for peer in &sync_peers {
        let pelem = peer.dtype.byte_size();
        let pmask = peer.bit_mask.unwrap_or(0);
        for &(r, c) in &coords {
            let off = checked_cell_byte_offset(peer, r, c, rom_len)?;
            if seen_offsets.insert((off, pmask)) {
                planned.push((off, orig_slice[off..off + pelem].to_vec(), peer.clone()));
            }
        }
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    let applied_cells = coords.len();
    for (off, bytes, target_def) in planned {
        match revert_map_cell_deferred_hash(mem, off, &bytes, &target_def) {
            Ok((old_bytes, new_bytes)) => {
                if old_bytes != new_bytes {
                    changed_bytes += new_bytes.len();
                    patches.push(BytePatch {
                        offset: off,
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
        .unwrap_or_else(|| format!("Revert {} ({} cell(s)) to stock", auth_map.name, applied_cells));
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

