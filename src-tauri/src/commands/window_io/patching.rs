use super::types::{now_epoch_ms, ByteWriteInput, CellWriteInput, PatchCommitOutcome};
use crate::commands::rom::{cell_offset, resolve_cell_ref, resolve_math_vars};
use crate::commands::AppState;
use kivi_core::undo_history::BytePatch;
use kivi_defs::ast::EvalContext;
use kivi_defs::expr::{dtype_numeric_bounds, invert_scaling_for_dtype, resolve_cell_equation};
use kivi_defs::model::MapDef;
use std::collections::HashSet;

pub fn patch_map_cells_inner(
    map_def: &MapDef,
    edits: &[CellWriteInput],
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    crate::commands::rom::ensure_writable_map(map_def)?;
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

    let elem_bytes = map_def.dtype.byte_size();
    let rom_len = mem.len();
    let vars = resolve_math_vars(map_def, mem);
    let mut planned: Vec<(usize, f64)> = Vec::with_capacity(edits.len());

    for edit in edits {
        if edit.row >= map_def.rows || edit.col >= map_def.cols {
            return Err(format!(
                "Cell ({},{}) is outside map bounds ({}x{})",
                edit.row, edit.col, map_def.rows, map_def.cols
            ));
        }
        let offset = cell_offset(map_def, edit.row, edit.col, elem_bytes);
        if offset < 0 {
            return Err(format!(
                "Map cell ({},{}) resolves to negative offset",
                edit.row, edit.col
            ));
        }
        let off = offset as usize;
        if off.saturating_add(elem_bytes) > rom_len {
            return Err(format!(
                "Cell ({},{}) at 0x{:X} exceeds ROM length 0x{:X}",
                edit.row, edit.col, off, rom_len
            ));
        }
        let (eq, _) = resolve_cell_equation(map_def, edit.row, edit.col);
        let reader = |rr: usize, cc: usize, use_raw: bool| {
            resolve_cell_ref(map_def, mem, &vars, rr, cc, use_raw)
        };
        let ctx = EvalContext {
            row: edit.row,
            col: edit.col,
            rows: map_def.rows,
            cols: map_def.cols,
            cell_address: off,
            vars: Some(&vars),
            cell_reader: Some(&reader),
            ..Default::default()
        };
        let raw = invert_scaling_for_dtype(eq, edit.value, map_def.dtype, Some(&ctx))
            .map_err(|e| e.to_string())?;
        planned.push((off, raw));
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for &(off, raw) in &planned {
        let (written_off, old_bytes, new_bytes) = mem
            .write_value_deferred_hash(off, raw, map_def.dtype, map_def.endian)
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
            .unwrap_or_else(|| format!("Edit {} ({} cell(s))", map_def.name, edits.len()));
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        state.bump_rom();
        mem.recompute_hashes().clone()
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells: edits.len(),
        changed_bytes,
        undo: undo_guard.status(),
    })
}

pub fn patch_rom_bytes_inner(
    writes: &[ByteWriteInput],
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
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
        let tx_label = label
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Hex Edit ({} byte(s))", changed_bytes));
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        state.bump_rom();
        mem.recompute_hashes().clone()
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells: writes.len(),
        changed_bytes,
        undo: undo_guard.status(),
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

    let elem_bytes = map_def.dtype.byte_size();
    let rom_len = mem.len();
    let (lo, hi, is_int) = dtype_numeric_bounds(map_def.dtype);
    let mut planned: Vec<(usize, f64)> = Vec::with_capacity(edits.len());

    for edit in edits {
        if edit.row >= map_def.rows || edit.col >= map_def.cols {
            return Err(format!(
                "Cell ({},{}) is outside map bounds ({}x{})",
                edit.row, edit.col, map_def.rows, map_def.cols
            ));
        }
        if !edit.value.is_finite() {
            return Err(format!("Non-finite raw cell value at ({},{})", edit.row, edit.col));
        }
        let offset = cell_offset(map_def, edit.row, edit.col, elem_bytes);
        if offset < 0 {
            return Err(format!(
                "Map cell ({},{}) resolves to negative offset",
                edit.row, edit.col
            ));
        }
        let off = offset as usize;
        if off.saturating_add(elem_bytes) > rom_len {
            return Err(format!(
                "Cell ({},{}) at 0x{:X} exceeds ROM length 0x{:X}",
                edit.row, edit.col, off, rom_len
            ));
        }
        let clamped = edit.value.clamp(lo, hi);
        let normalized = if is_int { clamped.round() } else { clamped };
        planned.push((off, normalized));
    }

    let mut patches: Vec<BytePatch> = Vec::with_capacity(planned.len());
    let mut changed_bytes = 0usize;
    for (off, raw) in planned {
        let (written_off, old_bytes, new_bytes) = mem
            .write_value_deferred_hash(off, raw, map_def.dtype, map_def.endian)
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
            .unwrap_or_else(|| format!("Raw edit {} ({} cell(s))", map_def.name, edits.len()));
        undo_guard.push(tx_label, now_epoch_ms(), patches);
        state.bump_rom();
        mem.recompute_hashes().clone()
    };

    Ok(PatchCommitOutcome {
        hashes,
        applied_cells: edits.len(),
        changed_bytes,
        undo: undo_guard.status(),
    })
}


pub fn revert_map_cells_to_original_inner(
    map_def: &MapDef,
    cells: Option<&[(usize, usize)]>,
    label: Option<&str>,
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    crate::commands::rom::ensure_writable_map(map_def)?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let orig_guard = crate::commands::lock_or_err(&state.original_memory, "original_memory")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;

    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let orig = orig_guard
        .as_ref()
        .ok_or_else(|| "No stock baseline binary loaded".to_string())?;

    let elem_bytes = map_def.dtype.byte_size();
    let rom_len = mem.len().min(orig.len());
    let mut coords: Vec<(usize, usize)> = match cells {
        Some(list) if !list.is_empty() => list.to_vec(),
        Some(_) => Vec::new(),
        None => {
            if map_def.rows == 0 || map_def.cols == 0 {
                Vec::new()
            } else {
                let total = map_def.rows.saturating_mul(map_def.cols).min(65_536);
                let mut all = Vec::with_capacity(total);
                'rows: for r in 0..map_def.rows {
                    for c in 0..map_def.cols {
                        if all.len() >= 65_536 {
                            break 'rows;
                        }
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
        });
    }

    let mut seen_offsets: HashSet<usize> = HashSet::with_capacity(coords.len());
    let mut planned: Vec<(usize, Vec<u8>)> = Vec::with_capacity(coords.len());
    let orig_slice = orig.as_slice();

    for (r, c) in coords.drain(..) {
        if r >= map_def.rows || c >= map_def.cols {
            return Err(format!(
                "Cell ({r},{c}) is outside map bounds ({}x{})",
                map_def.rows, map_def.cols
            ));
        }
        let off_i = cell_offset(map_def, r, c, elem_bytes);
        if off_i < 0 {
            return Err(format!("Cell ({r},{c}) resolves to negative offset"));
        }
        let off = off_i as usize;
        if off.saturating_add(elem_bytes) > rom_len {
            return Err(format!(
                "Cell ({r},{c}) at 0x{:X} exceeds ROM length 0x{:X}",
                off, rom_len
            ));
        }
        if seen_offsets.insert(off) {
            planned.push((off, orig_slice[off..off + elem_bytes].to_vec()));
        }
    }

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    let applied_cells = planned.len();
    for (off, bytes) in planned {
        let (old_bytes, new_bytes) = mem
            .write_slice_deferred_hash(off, &bytes)
            .map_err(|e| e.to_string())?;
        if old_bytes != new_bytes {
            changed_bytes += new_bytes.len();
            patches.push(BytePatch {
                offset: off,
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
            .unwrap_or_else(|| format!("Revert {} ({} cell(s)) to stock", map_def.name, applied_cells));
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

