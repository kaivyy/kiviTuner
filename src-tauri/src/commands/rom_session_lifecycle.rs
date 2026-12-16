use super::super::lock_or_err;
use super::super::window_io::{commit_patch_transaction_locked, compute_diff_patches};
use super::super::AppState;
use kivi_checksum::multi_ecu::{
    repair_checksum_by_id, verify_checksum_by_id, ChecksumRepairMode,
};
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
    let mut draft_guard = lock_or_err(
        &state.generated_definition_draft,
        "generated_definition_draft",
    )?;
    let pending_a2l = lock_or_err(&state.pending_a2l_source, "pending_a2l_source")?.take();
    let had_prev_rom = mem_guard.is_some();

    docs_guard.ensure_active_metadata(label, file_path);

    if let Some(pending) = pending_a2l {
        if let Ok(a2l_doc) = kivi_scanner::a2l_parse::parse_a2l(&pending.source_text) {
            let translator = match pending.base_offset.filter(|&b| b > 0) {
                Some(base) => Some(kivi_core::address_translation::MemoryAddressTranslator {
                    segments: vec![kivi_core::address_translation::MemorySegmentRule {
                        name: format!("Explicit A2L Base @0x{base:08X}"),
                        cpu_start_address: base,
                        cpu_end_address: u32::MAX,
                        raw_file_offset: 0,
                    }],
                }),
                None => a2l_doc.build_translator_for_rom(mem.len()),
            };
            let a2l_defs = a2l_doc.to_definitions(translator.as_ref());
            let mut a2l_maps = kivi_defs::xdf::definitions_to_workspace_maps(&a2l_defs);
            hydrate_maps_axes_from_rom(&mut a2l_maps, mem.as_slice());
            let mut retained = Vec::with_capacity(maps_guard.len());
            for mut m in maps_guard.drain(..) {
                let had_pending = m.source_records.iter().any(|r| r.source_id == pending.source_id);
                if had_pending {
                    m.source_records.retain(|r| r.source_id != pending.source_id);
                    if m.source_records.is_empty() {
                        continue;
                    }
                    if m.source_records.iter().all(|r| !r.is_active) {
                        if let Some(first) = m.source_records.first_mut() {
                            first.is_active = true;
                        }
                    }
                }
                retained.push(m);
            }
            kivi_scanner::workspace_reconcile::sanitize_restored_workspace_conflicts(&mut retained);
            let meta = kivi_scanner::workspace_reconcile::ImportSourceMeta::new(
                pending.source_id,
                pending.source_name,
                "a2l",
                pending.source_sha256,
                true,
            );
            let reconciled = super::rom_xdf_workspace::reconcile_maps_with_source(
                std::mem::take(&mut retained),
                a2l_maps,
                meta,
                Some(&mem),
                kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
            );
            *maps_guard = reconciled.maps;
        }
    }

    if let Some(ref mut defs) = *xdf_defs_guard {
        hydrate_definitions_axes_from_rom(defs, mem.as_slice());
    }
    let rev = if !maps_guard.is_empty() {
        hydrate_maps_axes_from_rom(&mut maps_guard, mem.as_slice());
        let base_addr = mem.base_address().unwrap_or(0) as usize;
        for m in maps_guard.iter_mut() {
            m.canonical_key = Some(
                kivi_scanner::workspace_reconcile::compute_workspace_canonical_key(
                    m,
                    Some(mem.as_slice()),
                    base_addr,
                ),
            );
        }
        state.bump_both()
    } else {
        state.bump_rom()
    };
    if !maps_guard.is_empty() {
        kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
            &mut maps_guard,
            &[],
            rev.rom_revision,
            Some(&hashes.sha256),
            rev.maps_revision,
        );
    }
    *orig_guard = Some(mem.clone());
    *mem_guard = Some(mem);
    undo_guard.clear();
    commits_guard.clear();
    savepoints_guard.clear_savepoints();
    reviews_guard.clear();
    if had_prev_rom {
        *draft_guard = None;
    }
    drop((
        docs_guard,
        mem_guard,
        orig_guard,
        maps_guard,
        xdf_defs_guard,
        undo_guard,
        commits_guard,
        savepoints_guard,
        reviews_guard,
        draft_guard,
    ));
    if had_prev_rom {
        crate::procwatch::maybe_trim_allocator_heap(2_000);
    }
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


pub(crate) fn compute_keihin_repair_patches(bytes: &[u8]) -> Result<(Vec<u8>, Vec<BytePatch>), String> {
    if bytes.is_empty() {
        return Err("Cannot repair Keihin checksum on an empty ROM image".to_string());
    }
    if let Ok((repaired, _)) = repair_checksum_by_id(bytes, "honda_keihin_moto", ChecksumRepairMode::UpdateChecksum) {
        let patches = compute_diff_patches(bytes, &repaired);
        return Ok((repaired, patches));
    }
    // Fallback for generic/synthetic 8-bit Keihin sums that store checksum at `len - 1`.
    let target = compute_keihin_checksum_byte(bytes).map_err(|e| e.to_string())?;
    let mut repaired = bytes.to_vec();
    let last_idx = repaired.len() - 1;
    repaired[last_idx] = target;
    let patches = compute_diff_patches(bytes, &repaired);
    Ok((repaired, patches))
}

pub fn verify_checksum_keihin_inner(state: &AppState) -> Result<bool, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    if let Some(ref mem) = *guard {
        if let Ok(matched) = verify_checksum_by_id(mem.as_slice(), "honda_keihin_moto") {
            return Ok(matched.all_ok);
        }
        Ok(verify_keihin_checksum(mem.as_slice()))
    } else {
        Err("No binary loaded".to_string())
    }
}

pub fn fix_checksum_keihin_inner(state: &AppState) -> Result<bool, String> {
    let mut mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let (_repaired, patches) = compute_keihin_repair_patches(mem.as_slice())?;
    let changed_bytes: usize = patches.iter().map(|p| p.new_bytes.len()).sum();
    if !patches.is_empty() {
        apply_byte_patches_to_mem(mem, &patches)?;
        commit_patch_transaction_locked(
            patches,
            0,
            changed_bytes,
            "Fix Keihin Checksum".to_string(),
            mem,
            &mut maps_guard,
            xdf_defs_guard.as_mut(),
            &mut undo_guard,
            state,
        );
    }
    Ok(true)
}

pub(crate) fn apply_byte_patches_to_mem(
    mem: &mut kivi_core::memory_map::MemoryMap,
    patches: &[BytePatch],
) -> Result<(), String> {
    let mut applied: Vec<(usize, Vec<u8>)> = Vec::with_capacity(patches.len());
    for patch in patches {
        match mem.write_slice_deferred_hash(patch.offset, &patch.new_bytes) {
            Ok((old_bytes, _)) => applied.push((patch.offset, old_bytes)),
            Err(e) => {
                for (off, old_bytes) in applied.into_iter().rev() {
                    let _ = mem.write_slice_deferred_hash(off, &old_bytes);
                }
                return Err(e.to_string());
            }
        }
    }
    Ok(())
}

pub fn save_bin_data_inner(state: &AppState) -> Result<Vec<u8>, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    if let Some(ref mem) = *guard {
        Ok(mem.as_slice().to_vec())
    } else {
        Err("No binary loaded".to_string())
    }
}

