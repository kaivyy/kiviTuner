use super::types::{now_epoch_ms, ByteWriteInput, CellWriteInput, PatchCommitOutcome};
use crate::commands::rom::{
    base_offset_from_xdf, plan_cell_write_with_context, resolve_authoritative_map_for_mutation,
    rollback_mem_patches,
};
use crate::commands::AppState;
use kivi_core::undo_history::BytePatch;
use kivi_defs::expr::dtype_numeric_bounds;
use kivi_defs::model::{checked_cell_byte_offset, MapDef};
use kivi_defs::xdf::hydrate_maps_axes_from_rom;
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
    let base_offset = base_offset_from_xdf(state)?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let rom_len = mem.len();
    let auth_map = resolve_authoritative_map_for_mutation(map_def, &maps_guard, rom_len, None)?;

    if edits.is_empty() {
        return Ok(PatchCommitOutcome {
            hashes: mem.hashes().clone(),
            applied_cells: 0,
            changed_bytes: 0,
            undo: undo_guard.status(),
            rom_revision: state.revisions().rom_revision,
        });
    }

    let mut planned: Vec<(usize, f64)> = Vec::with_capacity(edits.len());

    for edit in edits {
        planned.push(plan_cell_write_with_context(
            &auth_map,
            mem,
            &maps_guard,
            base_offset,
            edit.row,
            edit.col,
            edit.value,
        )?);
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for &(off, raw) in &planned {
        match mem.write_value_deferred_hash(off, raw, auth_map.dtype, auth_map.endian) {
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
                return Err(e.to_string());
            }
        }
    }

    let hashes = if patches.is_empty() {
        mem.hashes().clone()
    } else {
        let changed_ranges: Vec<(usize, usize)> = patches
            .iter()
            .map(|p| (p.offset, p.offset.saturating_add(p.new_bytes.len())))
            .collect();
        hydrate_maps_axes_from_rom(&mut maps_guard, mem.as_slice());
        let tx_label = label
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Edit {} ({} cell(s))", auth_map.name, edits.len()));
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        let new_hashes = mem.recompute_hashes().clone();
        let rev = state.bump_rom();
        kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
            &mut maps_guard,
            &changed_ranges,
            rev.rom_revision,
            Some(&new_hashes.sha256),
            rev.maps_revision,
        );
        new_hashes
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells: edits.len(),
        changed_bytes,
        undo: undo_guard.status(),
        rom_revision: state.revisions().rom_revision,
    })
}

pub fn patch_rom_bytes_inner(
    writes: &[ByteWriteInput],
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;

    if writes.is_empty() {
        return Ok(PatchCommitOutcome {
            hashes: mem.hashes().clone(),
            applied_cells: 0,
            changed_bytes: 0,
            undo: undo_guard.status(),
            rom_revision: state.revisions().rom_revision,
        });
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

    let hashes = if patches.is_empty() {
        mem.hashes().clone()
    } else {
        let changed_ranges: Vec<(usize, usize)> = patches
            .iter()
            .map(|p| (p.offset, p.offset.saturating_add(p.new_bytes.len())))
            .collect();
        hydrate_maps_axes_from_rom(&mut maps_guard, mem.as_slice());
        let tx_label = label
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Hex Edit ({} byte(s))", changed_bytes));
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        let new_hashes = mem.recompute_hashes().clone();
        let rev = state.bump_rom();
        kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
            &mut maps_guard,
            &changed_ranges,
            rev.rom_revision,
            Some(&new_hashes.sha256),
            rev.maps_revision,
        );
        new_hashes
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells: writes.len(),
        changed_bytes,
        undo: undo_guard.status(),
        rom_revision: state.revisions().rom_revision,
    })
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
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let rom_len = mem.len();
    let auth_map = resolve_authoritative_map_for_mutation(map_def, &maps_guard, rom_len, None)?;

    if edits.is_empty() {
        return Ok(PatchCommitOutcome {
            hashes: mem.hashes().clone(),
            applied_cells: 0,
            changed_bytes: 0,
            undo: undo_guard.status(),
            rom_revision: state.revisions().rom_revision,
        });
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
        planned.push((off, normalized));
    }

    let mut patches: Vec<BytePatch> = Vec::with_capacity(planned.len());
    let mut changed_bytes = 0usize;
    for (off, raw) in planned {
        match mem.write_value_deferred_hash(off, raw, auth_map.dtype, auth_map.endian) {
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
                return Err(e.to_string());
            }
        }
    }

    let hashes = if patches.is_empty() {
        mem.hashes().clone()
    } else {
        let changed_ranges: Vec<(usize, usize)> = patches
            .iter()
            .map(|p| (p.offset, p.offset.saturating_add(p.new_bytes.len())))
            .collect();
        hydrate_maps_axes_from_rom(&mut maps_guard, mem.as_slice());
        let tx_label = label
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Raw edit {} ({} cell(s))", auth_map.name, edits.len()));
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        let new_hashes = mem.recompute_hashes().clone();
        let rev = state.bump_rom();
        kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
            &mut maps_guard,
            &changed_ranges,
            rev.rom_revision,
            Some(&new_hashes.sha256),
            rev.maps_revision,
        );
        new_hashes
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells: edits.len(),
        changed_bytes,
        undo: undo_guard.status(),
        rom_revision: state.revisions().rom_revision,
    })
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
    let mut coords: Vec<(usize, usize)> = match cells {
        Some([]) => Vec::new(),
        Some(list) => {
            if list.len() > MAX_REVERT_CELLS {
                return Err(format!(
                    "Revert cell count {} exceeds maximum supported limit of {} cells",
                    list.len(),
                    MAX_REVERT_CELLS
                ));
            }
            list.to_vec()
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
        return Ok(PatchCommitOutcome {
            hashes: mem.hashes().clone(),
            applied_cells: 0,
            changed_bytes: 0,
            undo: undo_guard.status(),
            rom_revision: state.revisions().rom_revision,
        });
    }

    let mut seen_offsets: HashSet<usize> = HashSet::with_capacity(coords.len());
    let mut planned: Vec<(usize, Vec<u8>)> = Vec::with_capacity(coords.len());
    let orig_slice = orig.as_slice();

    for (r, c) in coords.drain(..) {
        let off = checked_cell_byte_offset(&auth_map, r, c, rom_len)?;
        if seen_offsets.insert(off) {
            planned.push((off, orig_slice[off..off + elem_bytes].to_vec()));
        }
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    let applied_cells = planned.len();
    for (off, bytes) in planned {
        match mem.write_slice_deferred_hash(off, &bytes) {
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
                return Err(e.to_string());
            }
        }
    }

    let hashes = if patches.is_empty() {
        mem.hashes().clone()
    } else {
        let changed_ranges: Vec<(usize, usize)> = patches
            .iter()
            .map(|p| (p.offset, p.offset.saturating_add(p.new_bytes.len())))
            .collect();
        hydrate_maps_axes_from_rom(&mut maps_guard, mem.as_slice());
        let tx_label = label
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Revert {} ({} cell(s)) to stock", auth_map.name, applied_cells));
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        let new_hashes = mem.recompute_hashes().clone();
        let rev = state.bump_rom();
        kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
            &mut maps_guard,
            &changed_ranges,
            rev.rom_revision,
            Some(&new_hashes.sha256),
            rev.maps_revision,
        );
        new_hashes
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells,
        changed_bytes,
        undo: undo_guard.status(),
        rom_revision: state.revisions().rom_revision,
    })
}

