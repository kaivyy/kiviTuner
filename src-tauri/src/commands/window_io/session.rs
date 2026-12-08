use super::types::{
    now_epoch_ms, PatchCommitOutcome, RomDeltaCluster, RomDeltaLedgerSummary, RomDocumentEntry,
    RomDocumentStore, RomDocumentSummary, RomExportPreflightReport, RomSearchResult,
    RomSessionSummary, UndoRedoOutcome, MAX_WAVEFORM_BUCKETS, MAX_WINDOW_READ_BYTES,
};
use crate::commands::rom::extract_matrix_from_mem;
use crate::commands::{write_file_atomic, AppState, WorkspaceRevisions};
use kivi_checksum::oem::registry::{auto_detect_oem_checksums, reconcile_oem_reports};
use kivi_checksum::plugins::honda_keihin::compute_keihin_checksum_byte;
use kivi_checksum::ChecksumCoverage;
use kivi_core::hash::BinaryHashes;
use kivi_core::ingest::ingest_binary;
use kivi_core::memory_map::MemoryMap;
use kivi_core::undo_history::{BytePatch, UndoHistory, UndoStatus};
use kivi_defs::model::MapDef;
use kivi_scanner::pattern_search::MaskedSignatureScanner;

/// Coalesces contiguous differing regions between two equal-length buffers.
pub(crate) fn compute_diff_patches(before: &[u8], after: &[u8]) -> Vec<BytePatch> {
    let len = before.len().min(after.len());
    let mut patches = Vec::new();
    let mut i = 0;
    while i < len {
        if before[i] == after[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < len && before[i] != after[i] {
            i += 1;
        }
        patches.push(BytePatch {
            offset: start,
            old_bytes: before[start..i].to_vec(),
            new_bytes: after[start..i].to_vec(),
        });
    }
    patches
}

fn apply_slice_patches_locked(
    mem: &mut MemoryMap,
    maps: &mut [MapDef],
    xdf_defs: &mut Option<kivi_defs::model::Definitions>,
    undo: &mut UndoHistory,
    state: &AppState,
    after: &[u8],
    label: &str,
) -> Result<BinaryHashes, String> {
    let patches = compute_diff_patches(mem.as_slice(), after);
    if patches.is_empty() {
        return Ok(mem.hashes().clone());
    }
    let total_len = mem.len();
    let changed_ranges = super::coalesce_dirty_ranges(
        &patches
            .iter()
            .map(|p| (p.offset, p.offset.saturating_add(p.new_bytes.len())))
            .collect::<Vec<_>>(),
    );
    for patch in &patches {
        if patch.offset.checked_add(patch.new_bytes.len()).is_none_or(|e| e > total_len) {
            return Err(format!(
                "Patch at 0x{:X}..+{} exceeds ROM length {}",
                patch.offset,
                patch.new_bytes.len(),
                total_len
            ));
        }
    }
    for patch in &patches {
        mem.write_slice_deferred_hash(patch.offset, &patch.new_bytes)
            .map_err(|e| e.to_string())?;
    }
    undo.push(label.to_string(), now_epoch_ms(), patches);
    let new_hashes = mem.recompute_hashes().clone();
    let _ = crate::commands::rom::hydrate_workspace_axes_if_affected(
        maps,
        mem,
        xdf_defs.as_mut(),
        &changed_ranges,
    );
    let rev = state.bump_rom();
    kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
        maps,
        &changed_ranges,
        rev.rom_revision,
        Some(&new_hashes.sha256),
        rev.maps_revision,
    );
    Ok(new_hashes)
}

/// Finalizes an in-place patch batch under canonical lock order, coalescing `dirty_ranges`,
/// selectively re-hydrating affected axes, recording undo history, and invalidating stale maps.
#[allow(clippy::too_many_arguments)]
pub(crate) fn commit_patch_transaction_locked(
    patches: Vec<BytePatch>,
    applied_cells: usize,
    changed_bytes: usize,
    tx_label: String,
    mem: &mut MemoryMap,
    maps: &mut [MapDef],
    xdf_defs: Option<&mut kivi_defs::model::Definitions>,
    undo: &mut UndoHistory,
    state: &AppState,
) -> PatchCommitOutcome {
    if patches.is_empty() {
        return PatchCommitOutcome {
            hashes: mem.hashes().clone(),
            applied_cells,
            changed_bytes,
            undo: undo.status(),
            rom_revision: state.revisions().rom_revision,
            axes_changed: false,
            dirty_ranges: Vec::new(),
        };
    }
    let raw_ranges: Vec<(usize, usize)> = patches
        .iter()
        .map(|p| (p.offset, p.offset.saturating_add(p.new_bytes.len())))
        .collect();
    let dirty_ranges = super::coalesce_dirty_ranges(&raw_ranges);
    undo.push(tx_label, now_epoch_ms(), patches);
    let new_hashes = mem.recompute_hashes().clone();
    let axes_changed = crate::commands::rom::hydrate_workspace_axes_if_affected(
        maps,
        mem,
        xdf_defs,
        &dirty_ranges,
    );
    let rev = state.bump_rom();
    kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
        maps,
        &dirty_ranges,
        rev.rom_revision,
        Some(&new_hashes.sha256),
        rev.maps_revision,
    );
    PatchCommitOutcome {
        hashes: new_hashes,
        applied_cells,
        changed_bytes,
        undo: undo.status(),
        rom_revision: rev.rom_revision,
        axes_changed,
        dirty_ranges,
    }
}

/// Atomically reads, computes a repaired image, diffs, writes back, and pushes an undo entry
/// under canonical `(memory, maps, xdf_definitions, undo)` lock acquisition.
pub(crate) fn mutate_active_rom_with_undo<T>(
    state: &AppState,
    label: &str,
    compute: impl FnOnce(&[u8]) -> Result<(Vec<u8>, T), String>,
) -> Result<(Vec<u8>, BinaryHashes, UndoStatus, T), String> {
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard =
        crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let (after, meta) = compute(mem.as_slice())?;
    if after.len() != mem.len() {
        return Err(format!(
            "Repaired image length ({}) does not match active ROM length ({})",
            after.len(),
            mem.len()
        ));
    }
    let hashes = apply_slice_patches_locked(
        mem,
        &mut maps_guard,
        &mut xdf_defs_guard,
        &mut undo_guard,
        state,
        &after,
        label,
    )?;
    let undo = undo_guard.status();
    Ok((after, hashes, undo, meta))
}

/// Applies `after` only if the active ROM document ID and pre-flash SHA-256 still match.
/// Returns `Ok(None)` when the workspace switched documents or changed while hardware was flashing.
pub(crate) fn apply_repaired_slice_if_unchanged(
    state: &AppState,
    after: &[u8],
    expected_doc_id: Option<&str>,
    expected_sha256: &str,
    label: &str,
) -> Result<Option<BinaryHashes>, String> {
    let docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard =
        crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    if docs_guard.active_id.as_deref() != expected_doc_id {
        return Ok(None);
    }
    let Some(mem) = mem_guard.as_mut() else {
        return Ok(None);
    };
    if mem.hashes().sha256 != expected_sha256 || after.len() != mem.len() {
        return Ok(None);
    }
    let hashes = apply_slice_patches_locked(
        mem,
        &mut maps_guard,
        &mut xdf_defs_guard,
        &mut undo_guard,
        state,
        after,
        label,
    )?;
    Ok(Some(hashes))
}

pub fn read_rom_window_inner(
    offset: usize,
    length: usize,
    state: &AppState,
) -> Result<Vec<u8>, String> {
    let guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mem = guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    let capped = length.min(MAX_WINDOW_READ_BYTES);
    Ok(mem.read_window_vec(offset, capped))
}

pub fn read_original_rom_window_inner(
    offset: usize,
    length: usize,
    state: &AppState,
) -> Result<Vec<u8>, String> {
    let guard = crate::commands::lock_or_err(&state.original_memory, "original_memory")?;
    let orig = guard
        .as_ref()
        .ok_or_else(|| "No stock baseline binary loaded".to_string())?;
    let capped = length.min(MAX_WINDOW_READ_BYTES);
    Ok(orig.read_window_vec(offset, capped))
}


pub fn get_rom_delta_ledger_inner(
    max_clusters: usize,
    state: &AppState,
) -> Result<RomDeltaLedgerSummary, String> {
    // Same lock order (memory before original_memory) as revert_map_cells_to_original_inner.
    let mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let orig_guard = crate::commands::lock_or_err(&state.original_memory, "original_memory")?;
    let (Some(mem), Some(orig)) = (mem_guard.as_ref(), orig_guard.as_ref()) else {
        return Ok(RomDeltaLedgerSummary::default());
    };
    if mem.len().min(orig.len()) == 0 {
        return Ok(RomDeltaLedgerSummary::default());
    }
    let cap = max_clusters.clamp(1, 256);
    const CLUSTER_GAP: usize = 4;

    let mut total_changed_bytes = 0usize;
    let mut total_cluster_count = 0usize;
    let mut clusters: Vec<RomDeltaCluster> = Vec::new();
    let mut active: Option<RomDeltaCluster> = None;

    for (i, orig_b, cur_b) in mem.diff_bytes_against(orig) {
        total_changed_bytes += 1;
        if let Some(ref mut act) = active {
            if i - act.end <= CLUSTER_GAP {
                act.end = i;
                act.changed_bytes += 1;
                continue;
            }
            if clusters.len() < cap {
                clusters.push(act.clone());
            }
        }
        total_cluster_count += 1;
        active = Some(RomDeltaCluster {
            start: i,
            end: i,
            changed_bytes: 1,
            first_old: orig_b,
            first_new: cur_b,
        });
    }
    if let Some(last) = active {
        if clusters.len() < cap {
            clusters.push(last);
        }
    }

    Ok(RomDeltaLedgerSummary {
        total_changed_bytes,
        total_cluster_count,
        truncated: total_cluster_count > clusters.len(),
        clusters,
    })
}

pub fn build_waveform_buckets_bytes(
    start_offset: Option<usize>,
    end_offset: Option<usize>,
    bucket_count: usize,
    state: &AppState,
) -> Result<Vec<u8>, String> {
    let guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mem = guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    let data = mem.as_slice();
    let total_len = data.len();
    let start = start_offset.unwrap_or(0).min(total_len);
    let end = end_offset.unwrap_or(total_len).clamp(start, total_len);
    let view = &data[start..end];
    let target_bins = bucket_count.clamp(1, MAX_WAVEFORM_BUCKETS);

    let actual_bins = if view.is_empty() {
        0
    } else {
        target_bins.min(view.len())
    };
    let mut out = Vec::with_capacity(16 + actual_bins * 3);
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(start as u32).to_le_bytes());
    out.extend_from_slice(&(end as u32).to_le_bytes());
    out.extend_from_slice(&(actual_bins as u32).to_le_bytes());

    if actual_bins > 0 {
        let span = view.len();
        for b in 0..actual_bins {
            let s = (b * span) / actual_bins;
            let e = (((b + 1) * span) / actual_bins).max(s + 1).min(span);
            let mut min_v = u8::MAX;
            let mut max_v = 0u8;
            let mut sum: u64 = 0;
            for &byte in &view[s..e] {
                if byte < min_v {
                    min_v = byte;
                }
                if byte > max_v {
                    max_v = byte;
                }
                sum += byte as u64;
            }
            let avg = (sum / ((e - s) as u64)) as u8;
            out.push(min_v);
            out.push(max_v);
            out.push(avg);
        }
    }
    Ok(out)
}

pub fn search_rom_pattern_inner(
    pattern: &[u8],
    start_offset: usize,
    max_hits: usize,
    state: &AppState,
) -> Result<RomSearchResult, String> {
    if pattern.is_empty() {
        return Err("Search pattern cannot be empty".to_string());
    }
    if pattern.len() > 256 {
        return Err("Search pattern is limited to 256 bytes".to_string());
    }
    let guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mem = guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    let capped = max_hits.clamp(1, 2000);
    let mut offsets = mem.search_pattern(pattern, start_offset, capped + 1);
    let truncated = offsets.len() > capped;
    if truncated {
        offsets.truncate(capped);
    }
    Ok(RomSearchResult {
        offsets,
        truncated,
        total_len: mem.len(),
    })
}

/// Bounded masked wildcard (`??` / `?`) hex byte search across the active ROM.
///
/// Scans in fixed chunks so even multi-megabyte ROMs stay bounded up to `max_hits`.
pub fn search_rom_masked_pattern_inner(
    pattern_str: &str,
    start_offset: usize,
    max_hits: usize,
    state: &AppState,
) -> Result<RomSearchResult, String> {
    let parsed = MaskedSignatureScanner::parse_pattern(pattern_str).map_err(str::to_string)?;
    if parsed.len() > 256 {
        return Err("Search pattern is limited to 256 bytes".to_string());
    }
    let guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mem = guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    let slice = mem.as_slice();
    let total_len = slice.len();
    let capped = max_hits.clamp(1, 2000);
    if start_offset >= total_len || slice.len().saturating_sub(start_offset) < parsed.len() {
        return Ok(RomSearchResult {
            offsets: Vec::new(),
            truncated: false,
            total_len,
        });
    }

    const CHUNK_BYTES: usize = 65_536;
    let pat_len = parsed.len();
    let mut offsets: Vec<usize> = Vec::new();
    let mut pos = start_offset;
    let mut truncated = false;

    while pos + pat_len <= total_len {
        let win_end = (pos + CHUNK_BYTES).min(total_len);
        let hits = MaskedSignatureScanner::find_all(&slice[pos..win_end], &parsed);
        for rel in hits {
            let abs = pos + rel;
            if offsets.last().copied() != Some(abs) {
                if offsets.len() >= capped {
                    truncated = true;
                    break;
                }
                offsets.push(abs);
            }
        }
        if truncated || win_end == total_len {
            break;
        }
        pos = win_end - (pat_len - 1);
    }

    Ok(RomSearchResult {
        offsets,
        truncated,
        total_len,
    })
}

pub fn with_expected_doc_guard<T>(
    state: &AppState,
    expected_doc_id: Option<&str>,
    f: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let _docs_guard = if expected_doc_id.is_some() {
        let g = crate::commands::lock_or_err(&state.documents, "documents")?;
        g.check_expected_active(expected_doc_id)?;
        Some(g)
    } else {
        None
    };
    f()
}

pub fn undo_rom_edit_inner(state: &AppState) -> Result<UndoRedoOutcome, String> {
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;

    if !undo_guard.status().can_undo {
        return Ok(UndoRedoOutcome {
            applied: false,
            description: None,
            changed_offsets: Vec::new(),
            hashes: mem.hashes().clone(),
            undo: undo_guard.status(),
            rom_revision: state.revisions().rom_revision,
            axes_changed: false,
            dirty_ranges: Vec::new(),
        });
    }

    let dirty_ranges = super::coalesce_dirty_ranges(&undo_guard.next_undo_ranges());
    let outcome = undo_guard.undo(mem).map_err(|e| e.to_string())?;
    let axes_changed = crate::commands::rom::hydrate_workspace_axes_if_affected(
        &mut maps_guard,
        mem,
        xdf_defs_guard.as_mut(),
        &dirty_ranges,
    );
    let rev = state.bump_rom();
    kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
        &mut maps_guard,
        &dirty_ranges,
        rev.rom_revision,
        Some(&outcome.hashes.sha256),
        rev.maps_revision,
    );
    Ok(UndoRedoOutcome {
        applied: true,
        description: Some(outcome.applied_label),
        changed_offsets: outcome.changed_offsets,
        hashes: outcome.hashes,
        undo: outcome.undo,
        rom_revision: rev.rom_revision,
        axes_changed,
        dirty_ranges,
    })
}

pub fn redo_rom_edit_inner(state: &AppState) -> Result<UndoRedoOutcome, String> {
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;

    if !undo_guard.status().can_redo {
        return Ok(UndoRedoOutcome {
            applied: false,
            description: None,
            changed_offsets: Vec::new(),
            hashes: mem.hashes().clone(),
            undo: undo_guard.status(),
            rom_revision: state.revisions().rom_revision,
            axes_changed: false,
            dirty_ranges: Vec::new(),
        });
    }

    let dirty_ranges = super::coalesce_dirty_ranges(&undo_guard.next_redo_ranges());
    let outcome = undo_guard.redo(mem).map_err(|e| e.to_string())?;
    let axes_changed = crate::commands::rom::hydrate_workspace_axes_if_affected(
        &mut maps_guard,
        mem,
        xdf_defs_guard.as_mut(),
        &dirty_ranges,
    );
    let rev = state.bump_rom();
    kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
        &mut maps_guard,
        &dirty_ranges,
        rev.rom_revision,
        Some(&outcome.hashes.sha256),
        rev.maps_revision,
    );
    Ok(UndoRedoOutcome {
        applied: true,
        description: Some(outcome.applied_label),
        changed_offsets: outcome.changed_offsets,
        hashes: outcome.hashes,
        undo: outcome.undo,
        rom_revision: rev.rom_revision,
        axes_changed,
        dirty_ranges,
    })
}

pub fn get_undo_status_inner(state: &AppState) -> Result<UndoStatus, String> {
    Ok(crate::commands::lock_or_err(&state.undo, "undo")?.status())
}

static SAVE_FILE_IO_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn create_non_overwriting_bak(path: &str) -> Result<(), String> {
    let dest = std::path::Path::new(path);
    if !dest.exists() {
        return Ok(());
    }
    let existing = std::fs::read(dest)
        .map_err(|e| format!("Failed reading existing ROM '{path}' for backup: {e}"))?;
    for idx in 1usize..=1000 {
        let bak_path = if idx == 1 {
            std::path::PathBuf::from(format!("{path}.bak"))
        } else {
            std::path::PathBuf::from(format!("{path}.bak.{idx}"))
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&bak_path)
        {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(&existing).map_err(|e| {
                    format!("Failed writing backup '{}': {e}", bak_path.display())
                })?;
                f.sync_all().map_err(|e| {
                    format!("Failed syncing backup '{}': {e}", bak_path.display())
                })?;
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!(
                    "Failed creating backup '{}': {e}",
                    bak_path.display()
                ));
            }
        }
    }
    Err(format!("Exhausted .bak backup slots for '{path}'"))
}

pub fn save_bin_file_inner(
    path: &str,
    fix_keihin: bool,
    create_backup: bool,
    state: &AppState,
) -> Result<BinaryHashes, String> {
    let (active_doc_id, pre_rom_rev, pre_sha256, keihin_patch, out_bytes, pre_hashes) = {
        let docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
        let mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
        let rom_rev = state.revisions().rom_revision;
        let mem = mem_guard
            .as_ref()
            .ok_or_else(|| "No binary loaded".to_string())?;
        let mut bytes = mem.as_slice().to_vec();
        if bytes.is_empty() {
            return Err("Cannot save an empty ROM image".to_string());
        }
        let patch = if fix_keihin {
            let len = bytes.len();
            let target = compute_keihin_checksum_byte(&bytes).map_err(|e| e.to_string())?;
            let last_idx = len - 1;
            let old = bytes[last_idx];
            if old != target {
                bytes[last_idx] = target;
                Some((last_idx, vec![old], vec![target]))
            } else {
                None
            }
        } else {
            None
        };
        (
            docs_guard.active_id.clone(),
            rom_rev,
            mem.hashes().sha256.clone(),
            patch,
            bytes,
            mem.hashes().clone(),
        )
    };

    {
        let _save_guard = crate::commands::lock_or_err(&SAVE_FILE_IO_LOCK, "save_file_io")?;
        if create_backup {
            create_non_overwriting_bak(path)?;
        }
        write_file_atomic(path, &out_bytes)?;
    }

    let mut docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;

    let same_active_snapshot = docs_guard.active_id == active_doc_id
        && state.revisions().rom_revision == pre_rom_rev
        && mem_guard.as_ref().is_some_and(|m| m.hashes().sha256 == pre_sha256);

    let saved_hashes = if let Some((last_idx, _old_bytes, ref new_bytes)) = keihin_patch {
        if same_active_snapshot {
            if let Some(mem) = mem_guard.as_mut() {
                let (old_actual, new_actual) = mem
                    .write_slice_deferred_hash(last_idx, new_bytes)
                    .map_err(|e| e.to_string())?;
                if old_actual != new_actual {
                    undo_guard.push(
                        "Fix Keihin Checksum (Save)".to_string(),
                        now_epoch_ms(),
                        vec![BytePatch {
                            offset: last_idx,
                            old_bytes: old_actual,
                            new_bytes: new_actual,
                        }],
                    );
                    state.bump_rom();
                    mem.recompute_hashes().clone()
                } else {
                    mem.hashes().clone()
                }
            } else {
                kivi_core::hash::compute_hashes(&out_bytes)
            }
        } else {
            kivi_core::hash::compute_hashes(&out_bytes)
        }
    } else {
        pre_hashes
    };

    if same_active_snapshot {
        if let Some(ref saved_id) = active_doc_id {
            if let Some(entry) = docs_guard.docs.iter_mut().find(|d| &d.id == saved_id) {
                entry.file_path = Some(path.to_string());
            }
        }
    }
    Ok(saved_hashes)
}

pub(super) fn summarize_docs_locked(
    docs_guard: &RomDocumentStore,
    mem_guard: &Option<MemoryMap>,
    maps_guard: &[MapDef],
    undo_guard: &UndoHistory,
) -> Vec<RomDocumentSummary> {
    docs_guard
        .docs
        .iter()
        .map(|entry| {
            let is_active = docs_guard.active_id.as_deref() == Some(entry.id.as_str());
            if is_active {
                let hashes = mem_guard.as_ref().map(|m| m.hashes());
                RomDocumentSummary {
                    id: entry.id.clone(),
                    label: entry.label.clone(),
                    file_path: entry.file_path.clone(),
                    loaded: mem_guard.is_some(),
                    size: mem_guard.as_ref().map_or(0, |m| m.len()),
                    sha256: hashes.map(|h| h.sha256.clone()),
                    md5: hashes.map(|h| h.md5.clone()),
                    base_address: mem_guard.as_ref().and_then(|m| m.base_address()),
                    map_count: maps_guard.len(),
                    undo: undo_guard.status(),
                    is_active: true,
                }
            } else {
                let hashes = entry.memory.as_ref().map(|m| m.hashes());
                RomDocumentSummary {
                    id: entry.id.clone(),
                    label: entry.label.clone(),
                    file_path: entry.file_path.clone(),
                    loaded: entry.memory.is_some(),
                    size: entry.memory.as_ref().map_or(0, |m| m.len()),
                    sha256: hashes.map(|h| h.sha256.clone()),
                    md5: hashes.map(|h| h.md5.clone()),
                    base_address: entry.memory.as_ref().and_then(|m| m.base_address()),
                    map_count: entry.maps.len(),
                    undo: entry.undo.status(),
                    is_active: false,
                }
            }
        })
        .collect()
}

pub(crate) fn build_session_summary_locked(
    docs_guard: &RomDocumentStore,
    mem_guard: &Option<MemoryMap>,
    maps_guard: &[MapDef],
    undo_guard: &UndoHistory,
    revisions: WorkspaceRevisions,
) -> RomSessionSummary {
    let documents = summarize_docs_locked(docs_guard, mem_guard, maps_guard, undo_guard);
    RomSessionSummary {
        active_doc_id: docs_guard.active_id.clone(),
        loaded: mem_guard.is_some(),
        size: mem_guard.as_ref().map_or(0, |m| m.len()),
        hashes: mem_guard.as_ref().map(|m| m.hashes().clone()),
        base_address: mem_guard.as_ref().and_then(|m| m.base_address()),
        map_count: maps_guard.len(),
        undo: undo_guard.status(),
        workspace_revision: revisions.workspace_revision,
        rom_revision: revisions.rom_revision,
        maps_revision: revisions.maps_revision,
        baseline_sha256: None,
        documents,
    }
}

pub(crate) fn attach_baseline_sha(
    mut summary: RomSessionSummary,
    original_memory: &Option<MemoryMap>,
) -> RomSessionSummary {
    summary.baseline_sha256 = original_memory
        .as_ref()
        .map(|m| m.hashes().sha256.clone());
    summary
}

pub fn get_rom_session_summary_inner(state: &AppState) -> Result<RomSessionSummary, String> {
    let docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
    let mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let orig_guard = crate::commands::lock_or_err(&state.original_memory, "original_memory")?;
    let maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    Ok(attach_baseline_sha(
        build_session_summary_locked(
            &docs_guard,
            &mem_guard,
            &maps_guard,
            &undo_guard,
            state.revisions(),
        ),
        &orig_guard,
    ))
}

pub fn open_rom_document_bytes_inner(
    doc_id: Option<&str>,
    label: Option<&str>,
    file_path: Option<&str>,
    data: &[u8],
    state: &AppState,
) -> Result<RomSessionSummary, String> {
    let mem = ingest_binary(data).map_err(|e| e.to_string())?;
    let mut docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut orig_guard = crate::commands::lock_or_err(&state.original_memory, "original_memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mut commits_guard = crate::commands::lock_or_err(&state.project_commits, "project_commits")?;
    let mut savepoints_guard = crate::commands::lock_or_err(&state.savepoints, "savepoints")?;
    let mut reviews_guard = crate::commands::lock_or_err(&state.blind_reviews, "blind_reviews")?;
    let mut draft_guard = crate::commands::lock_or_err(
        &state.generated_definition_draft,
        "generated_definition_draft",
    )?;
    let mut pending_a2l_guard =
        crate::commands::lock_or_err(&state.pending_a2l_source, "pending_a2l_source")?;

    docs_guard.park_active_into_slot(super::types::ActiveDocSlots {
        memory: &mut mem_guard,
        original_memory: &mut orig_guard,
        maps: &mut maps_guard,
        xdf_definitions: &mut xdf_defs_guard,
        undo: &mut undo_guard,
        project_commits: &mut commits_guard,
        savepoints: &mut savepoints_guard,
        blind_reviews: &mut reviews_guard,
        generated_definition_draft: &mut draft_guard,
        pending_a2l_source: &mut pending_a2l_guard,
    });

    let target_id = doc_id
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| docs_guard.alloc_doc_id());
    let resolved_label = label
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("ROM {}", target_id));

    if let Some(pos) = docs_guard.docs.iter().position(|d| d.id == target_id) {
        let entry = &mut docs_guard.docs[pos];
        entry.label = resolved_label;
        entry.file_path = file_path.map(ToString::to_string);
        entry.memory = None;
        entry.original_memory = None;
        entry.maps.clear();
        entry.xdf_definitions = None;
        entry.undo.clear();
        entry.project_commits.clear();
        entry.savepoints.clear_all();
        entry.blind_reviews.clear();
        entry.generated_definition_draft = None;
        entry.pending_a2l_source = None;
        *orig_guard = Some(mem.clone());
        *mem_guard = Some(mem);
        maps_guard.clear();
        *xdf_defs_guard = None;
        undo_guard.clear();
        commits_guard.clear();
        savepoints_guard.clear_all();
        reviews_guard.clear();
        *draft_guard = None;
        *pending_a2l_guard = None;
    } else {
        docs_guard.docs.push(RomDocumentEntry {
            id: target_id.clone(),
            label: resolved_label,
            file_path: file_path.map(ToString::to_string),
            memory: None,
            original_memory: None,
            maps: Vec::new(),
            xdf_definitions: None,
            undo: UndoHistory::default(),
            project_commits: Vec::new(),
            savepoints: Default::default(),
            blind_reviews: Vec::new(),
            generated_definition_draft: None,
            pending_a2l_source: None,
        });
        *orig_guard = Some(mem.clone());
        *mem_guard = Some(mem);
        maps_guard.clear();
        *xdf_defs_guard = None;
        undo_guard.clear();
        commits_guard.clear();
        savepoints_guard.clear_all();
        reviews_guard.clear();
        *draft_guard = None;
        *pending_a2l_guard = None;
    }
    docs_guard.active_id = Some(target_id);
    let rev = state.bump_both();
    let summary = attach_baseline_sha(
        build_session_summary_locked(
            &docs_guard,
            &mem_guard,
            &maps_guard,
            &undo_guard,
            rev,
        ),
        &orig_guard,
    );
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
        pending_a2l_guard,
    ));
    crate::procwatch::maybe_trim_allocator_heap(2_000);
    Ok(summary)
}

pub fn switch_rom_document_inner(doc_id: &str, state: &AppState) -> Result<RomSessionSummary, String> {
    let mut docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut orig_guard = crate::commands::lock_or_err(&state.original_memory, "original_memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mut commits_guard = crate::commands::lock_or_err(&state.project_commits, "project_commits")?;
    let mut savepoints_guard = crate::commands::lock_or_err(&state.savepoints, "savepoints")?;
    let mut reviews_guard = crate::commands::lock_or_err(&state.blind_reviews, "blind_reviews")?;
    let mut draft_guard = crate::commands::lock_or_err(
        &state.generated_definition_draft,
        "generated_definition_draft",
    )?;
    let mut pending_a2l_guard =
        crate::commands::lock_or_err(&state.pending_a2l_source, "pending_a2l_source")?;

    let switched = docs_guard.active_id.as_deref() != Some(doc_id);
    if switched {
        let target_idx = docs_guard
            .docs
            .iter()
            .position(|d| d.id == doc_id)
            .ok_or_else(|| format!("ROM document not found: {doc_id}"))?;
        docs_guard.park_active_into_slot(super::types::ActiveDocSlots {
            memory: &mut mem_guard,
            original_memory: &mut orig_guard,
            maps: &mut maps_guard,
            xdf_definitions: &mut xdf_defs_guard,
            undo: &mut undo_guard,
            project_commits: &mut commits_guard,
            savepoints: &mut savepoints_guard,
            blind_reviews: &mut reviews_guard,
            generated_definition_draft: &mut draft_guard,
            pending_a2l_source: &mut pending_a2l_guard,
        });
        docs_guard.activate_slot(
            target_idx,
            super::types::ActiveDocSlots {
                memory: &mut mem_guard,
                original_memory: &mut orig_guard,
                maps: &mut maps_guard,
                xdf_definitions: &mut xdf_defs_guard,
                undo: &mut undo_guard,
                project_commits: &mut commits_guard,
                savepoints: &mut savepoints_guard,
                blind_reviews: &mut reviews_guard,
                generated_definition_draft: &mut draft_guard,
                pending_a2l_source: &mut pending_a2l_guard,
            },
        );
    }
    let rev = if switched {
        state.bump_both()
    } else {
        state.revisions()
    };
    Ok(attach_baseline_sha(
        build_session_summary_locked(
            &docs_guard,
            &mem_guard,
            &maps_guard,
            &undo_guard,
            rev,
        ),
        &orig_guard,
    ))
}

pub fn close_rom_document_inner(doc_id: &str, state: &AppState) -> Result<RomSessionSummary, String> {
    let mut docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
    let mut mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut orig_guard = crate::commands::lock_or_err(&state.original_memory, "original_memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let mut commits_guard = crate::commands::lock_or_err(&state.project_commits, "project_commits")?;
    let mut savepoints_guard = crate::commands::lock_or_err(&state.savepoints, "savepoints")?;
    let mut reviews_guard = crate::commands::lock_or_err(&state.blind_reviews, "blind_reviews")?;
    let mut draft_guard = crate::commands::lock_or_err(
        &state.generated_definition_draft,
        "generated_definition_draft",
    )?;
    let mut pending_a2l_guard =
        crate::commands::lock_or_err(&state.pending_a2l_source, "pending_a2l_source")?;

    let pos = docs_guard
        .docs
        .iter()
        .position(|d| d.id == doc_id)
        .ok_or_else(|| format!("ROM document not found: {doc_id}"))?;
    let was_active = docs_guard.active_id.as_deref() == Some(doc_id);
    docs_guard.docs.remove(pos);

    if was_active {
        if let Some(next_idx) = if docs_guard.docs.is_empty() {
            None
        } else {
            Some(pos.min(docs_guard.docs.len() - 1))
        } {
            docs_guard.activate_slot(
                next_idx,
                super::types::ActiveDocSlots {
                    memory: &mut mem_guard,
                    original_memory: &mut orig_guard,
                    maps: &mut maps_guard,
                    xdf_definitions: &mut xdf_defs_guard,
                    undo: &mut undo_guard,
                    project_commits: &mut commits_guard,
                    savepoints: &mut savepoints_guard,
                    blind_reviews: &mut reviews_guard,
                    generated_definition_draft: &mut draft_guard,
                    pending_a2l_source: &mut pending_a2l_guard,
                },
            );
        } else {
            RomDocumentStore::clear_active_slots(super::types::ActiveDocSlots {
                memory: &mut mem_guard,
                original_memory: &mut orig_guard,
                maps: &mut maps_guard,
                xdf_definitions: &mut xdf_defs_guard,
                undo: &mut undo_guard,
                project_commits: &mut commits_guard,
                savepoints: &mut savepoints_guard,
                blind_reviews: &mut reviews_guard,
                generated_definition_draft: &mut draft_guard,
                pending_a2l_source: &mut pending_a2l_guard,
            });
            docs_guard.active_id = None;
        }
    }
    let rev = if was_active {
        state.bump_both()
    } else {
        state.revisions()
    };
    let summary = attach_baseline_sha(
        build_session_summary_locked(
            &docs_guard,
            &mem_guard,
            &maps_guard,
            &undo_guard,
            rev,
        ),
        &orig_guard,
    );
    drop((
        pending_a2l_guard,
        draft_guard,
        reviews_guard,
        savepoints_guard,
        commits_guard,
        undo_guard,
        xdf_defs_guard,
        maps_guard,
        orig_guard,
        mem_guard,
        docs_guard,
    ));
    if was_active {
        state.invalidate_rom_snapshot_cache();
        crate::procwatch::maybe_trim_allocator_heap(5_000);
    }
    Ok(summary)
}

pub fn rename_rom_document_inner(
    doc_id: &str,
    label: &str,
    state: &AppState,
) -> Result<RomSessionSummary, String> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Err("Document label cannot be empty".to_string());
    }
    let mut docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
    let mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let undo_guard = crate::commands::lock_or_err(&state.undo, "undo")?;
    let entry = docs_guard
        .docs
        .iter_mut()
        .find(|d| d.id == doc_id)
        .ok_or_else(|| format!("ROM document not found: {doc_id}"))?;
    entry.label = trimmed.to_string();
    Ok(build_session_summary_locked(
        &docs_guard,
        &mem_guard,
        &maps_guard,
        &undo_guard,
        state.revisions(),
    ))
}

pub fn sync_workspace_maps_inner(mut maps: Vec<MapDef>, state: &AppState) -> Result<usize, String> {
    let mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = crate::commands::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let revs = state.revisions();
    let next_maps_rev = revs.maps_revision.saturating_add(1);
    let rom_slice = mem_guard.as_ref().map(|m| m.as_slice());
    let base_addr = mem_guard.as_ref().and_then(|m| m.base_address()).unwrap_or(0) as usize;
    if let Some(rom) = rom_slice {
        kivi_defs::xdf::hydrate_maps_axes_from_rom(&mut maps, rom);
    }
    let prev_by_id: std::collections::HashMap<&str, &MapDef> =
        maps_guard.iter().map(|p| (p.id.as_str(), p)).collect();
    for next_map in &mut maps {
        next_map.canonical_key = Some(
            kivi_scanner::workspace_reconcile::compute_workspace_canonical_key(
                next_map, rom_slice, base_addr,
            ),
        );
        if let Some(&prev) = prev_by_id.get(next_map.id.as_str()) {
            kivi_scanner::workspace_reconcile::apply_field_edit_invalidation(
                prev,
                next_map,
                revs.rom_revision,
                next_maps_rev,
            );
        }
    }
    let count = maps.len();
    if let Some(ref mut defs) = *xdf_defs_guard {
        crate::commands::rom::merge_workspace_maps_into_definitions(defs, maps.clone());
    }
    *maps_guard = maps;
    state.bump_maps();
    Ok(count)
}

pub fn get_workspace_maps_inner(state: &AppState) -> Result<Vec<MapDef>, String> {
    let maps_guard = crate::commands::lock_or_err(&state.maps, "maps")?;
    Ok(maps_guard.clone())
}


pub fn extract_map_from_document_inner(
    doc_id: &str,
    map_def: &MapDef,
    state: &AppState,
) -> Result<Vec<Vec<f64>>, String> {
    let docs_guard = crate::commands::lock_or_err(&state.documents, "documents")?;
    let mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    if docs_guard.active_id.as_deref() == Some(doc_id) {
        let mem = mem_guard
            .as_ref()
            .ok_or_else(|| "Active document has no loaded binary".to_string())?;
        return extract_matrix_from_mem(map_def, mem);
    }
    let entry = docs_guard
        .docs
        .iter()
        .find(|d| d.id == doc_id)
        .ok_or_else(|| format!("ROM document not found: {doc_id}"))?;
    let mem = entry
        .memory
        .as_ref()
        .ok_or_else(|| format!("Document '{doc_id}' has no loaded binary"))?;
    extract_matrix_from_mem(map_def, mem)
}

pub fn get_rom_export_preflight_inner(state: &AppState) -> Result<RomExportPreflightReport, String> {
    let ledger = get_rom_delta_ledger_inner(1, state)?;
    let mem_guard = crate::commands::lock_or_err(&state.memory, "memory")?;
    let mem = mem_guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let slice = mem.as_slice();
    let reports = reconcile_oem_reports(auto_detect_oem_checksums(slice));
    let detected_checksum_families: Vec<String> =
        reports.iter().map(|r| r.algorithm_id.clone()).collect();
    let all_checksums_valid = !reports.is_empty() && reports.iter().all(|r| r.all_ok);
    let flasher_may_be_required = reports.iter().any(|r| r.flasher_may_be_required);
    let coverage = if reports.is_empty() {
        "Unrecognized".to_string()
    } else if reports
        .iter()
        .all(|r| r.coverage == ChecksumCoverage::Full)
    {
        "Full".to_string()
    } else if reports
        .iter()
        .any(|r| r.coverage == ChecksumCoverage::Partial)
    {
        "Partial".to_string()
    } else {
        "Experimental".to_string()
    };

    let mut warnings = Vec::new();
    if ledger.total_changed_bytes == 0 {
        warnings.push("ROM buffer has no byte modifications relative to baseline.".to_string());
    }
    if reports.is_empty() {
        warnings.push(
            "No native OEM checksum layout detected; verify XDF/plugin checksums before writing to an ECU."
                .to_string(),
        );
    } else if !all_checksums_valid {
        warnings.push(
            "One or more detected OEM checksum blocks are stale and require repair prior to export."
                .to_string(),
        );
    }
    if flasher_may_be_required {
        warnings.push(
            "Partial or RSA-signed ECU coverage: flashing tool may re-sign boot/program regions on write."
                .to_string(),
        );
    }

    Ok(RomExportPreflightReport {
        rom_size: slice.len(),
        modified_byte_count: ledger.total_changed_bytes,
        modified_cluster_count: ledger.total_cluster_count,
        detected_checksum_families,
        all_checksums_valid,
        coverage,
        flasher_may_be_required,
        warnings,
    })
}

