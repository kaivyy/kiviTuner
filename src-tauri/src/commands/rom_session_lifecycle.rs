use super::super::lock_or_err;
use super::super::window_io::now_epoch_ms;
use super::super::AppState;
use kivi_checksum::plugins::honda_keihin::{compute_keihin_checksum_byte, verify_keihin_checksum};
use kivi_core::hash::BinaryHashes;
use kivi_core::ingest::ingest_binary;
use kivi_core::undo_history::BytePatch;
use kivi_defs::xdf::{hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom};

pub(crate) fn load_bin_data_with_meta(
    data: &[u8],
    label: Option<&str>,
    file_path: Option<&str>,
    state: &AppState,
) -> Result<BinaryHashes, String> {
    let mem = ingest_binary(data).map_err(|e| e.to_string())?;
    let hashes = mem.hashes().clone();
    let mut docs_guard = lock_or_err(&state.documents, "documents")?;
    let mut mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = lock_or_err(&state.undo, "undo")?;
    let mut commits_guard = lock_or_err(&state.project_commits, "project_commits")?;
    let mut savepoints_guard = lock_or_err(&state.savepoints, "savepoints")?;
    let mut reviews_guard = lock_or_err(&state.blind_reviews, "blind_reviews")?;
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
    savepoints_guard.clear_savepoints();
    reviews_guard.clear();
    Ok(hashes)
}

pub fn load_bin_data_inner(data: &[u8], state: &AppState) -> Result<BinaryHashes, String> {
    load_bin_data_with_meta(data, None, None, state)
}

/// Reads the base address of the loaded ROM, or `None` when unknown.
///
/// A raw `.bin` has no inherent absolute address, so this is `None` until the
/// user states one via [`set_rom_base_address_inner`].
pub fn get_rom_base_address_inner(state: &AppState) -> Result<Option<u32>, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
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
    let mut guard = lock_or_err(&state.memory, "memory")?;
    match guard.as_mut() {
        Some(mem) => {
            mem.set_base_address(base);
            state.bump_rom();
            Ok(())
        }
        None => Err("No binary loaded".to_string()),
    }
}


pub fn verify_checksum_keihin_inner(state: &AppState) -> Result<bool, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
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
    let mut mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut undo_guard = lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    if fix_keihin_locked(mem, &mut undo_guard, "Fix Keihin Checksum")? {
        state.bump_rom();
    }
    Ok(true)
}

pub fn save_bin_data_inner(state: &AppState) -> Result<Vec<u8>, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    if let Some(ref mem) = *guard {
        Ok(mem.as_slice().to_vec())
    } else {
        Err("No binary loaded".to_string())
    }
}

