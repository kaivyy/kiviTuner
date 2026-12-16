mod coupled_resample;
mod patching;
mod session;
pub(crate) mod types;

#[cfg(test)]
mod tests;

pub use coupled_resample::{
    copy_map_cells_from_document_checked_inner, copy_map_cells_from_document_inner,
    patch_coupled_map_cells_inner, patch_map_axis_and_resample_inner,
};
pub use patching::{
    patch_map_cells_inner, patch_map_raw_cells_inner, patch_rom_bytes_inner,
    revert_map_cells_to_original_inner, MAX_REVERT_CELLS,
};
pub(crate) use session::{
    apply_repaired_slice_if_unchanged, attach_baseline_sha, build_session_summary_locked,
    commit_patch_transaction_locked, compute_diff_patches, mutate_active_rom_with_undo,
};
pub use types::coalesce_dirty_ranges;
pub use session::{
    build_waveform_buckets_bytes, close_rom_document_inner, extract_map_from_document_inner,
    get_rom_delta_ledger_inner, get_rom_export_preflight_inner, get_rom_session_summary_inner,
    get_undo_status_inner, get_workspace_maps_inner, open_rom_document_bytes_inner,
    read_original_rom_window_inner, read_rom_window_inner, redo_rom_edit_inner,
    rename_rom_document_inner, save_bin_file_inner, search_rom_masked_pattern_inner,
    search_rom_pattern_inner, switch_rom_document_inner, sync_workspace_maps_inner,
    undo_rom_edit_inner, with_expected_doc_guard,
};
pub(crate) use types::now_epoch_ms;
pub use types::{
    ByteWriteInput, CellWriteInput, CoupledSlaveInput, MapCouplingModeInput, PatchCommitOutcome,
    RomDeltaCluster, RomDeltaLedgerSummary, RomDocumentEntry, RomDocumentStore,
    RomDocumentSummary, RomExportPreflightReport, RomSearchResult, RomSessionSummary,
    ScanProgressEvent, UndoRedoOutcome,
};

use crate::commands::rom::load_bin_data_with_meta;
use crate::commands::AppState;
use kivi_core::hash::BinaryHashes;
use kivi_core::undo_history::UndoStatus;
use kivi_defs::model::MapDef;
use tauri::State;

// Tauri IPC commands (raw binary transfer, windowed reads, delta patches)
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn load_bin_raw(
    request: tauri::ipc::Request<'_>,
    state: State<'_, AppState>,
) -> Result<BinaryHashes, String> {
    let label = request
        .headers()
        .get("x-doc-label")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let file_path = request
        .headers()
        .get("x-doc-path")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let expected_doc_id = request
        .headers()
        .get("x-expected-doc-id")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(data) => data.as_slice(),
        tauri::ipc::InvokeBody::Json(_) => {
            return Err("load_bin_raw expects raw binary body".to_string())
        }
    };
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        load_bin_data_with_meta(bytes, label.as_deref(), file_path.as_deref(), &state)
    })
}

#[tauri::command]
pub fn open_rom_document_raw(
    request: tauri::ipc::Request<'_>,
    state: State<'_, AppState>,
) -> Result<RomSessionSummary, String> {
    let doc_id = request
        .headers()
        .get("x-doc-id")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let label = request
        .headers()
        .get("x-doc-label")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let file_path = request
        .headers()
        .get("x-doc-path")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(data) => data.as_slice(),
        tauri::ipc::InvokeBody::Json(_) => {
            return Err("open_rom_document_raw expects raw binary body".to_string())
        }
    };
    open_rom_document_bytes_inner(
        doc_id.as_deref(),
        label.as_deref(),
        file_path.as_deref(),
        bytes,
        &state,
    )
}

#[tauri::command]
pub fn open_rom_document_file(
    doc_id: Option<String>,
    label: Option<String>,
    path: String,
    state: State<'_, AppState>,
) -> Result<RomSessionSummary, String> {
    let safe_path = super::validate_safe_user_read_path(&path, None)?;
    let safe_str = safe_path.to_string_lossy().into_owned();
    let data = super::read_bounded_file_bytes(&safe_str, crate::commands::MAX_FILE_READ_BYTES)?;
    let inferred_label = label.or_else(|| {
        safe_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    });
    open_rom_document_bytes_inner(
        doc_id.as_deref(),
        inferred_label.as_deref(),
        Some(&safe_str),
        &data,
        &state,
    )
}

#[tauri::command]
pub fn switch_rom_document(
    doc_id: String,
    state: State<'_, AppState>,
) -> Result<RomSessionSummary, String> {
    switch_rom_document_inner(&doc_id, &state)
}

#[tauri::command]
pub fn close_rom_document(
    doc_id: String,
    state: State<'_, AppState>,
) -> Result<RomSessionSummary, String> {
    close_rom_document_inner(&doc_id, &state)
}

#[tauri::command]
pub fn rename_rom_document(
    doc_id: String,
    label: String,
    state: State<'_, AppState>,
) -> Result<RomSessionSummary, String> {
    rename_rom_document_inner(&doc_id, &label, &state)
}

#[tauri::command]
pub fn get_rom_session_summary(state: State<'_, AppState>) -> Result<RomSessionSummary, String> {
    get_rom_session_summary_inner(&state)
}

#[tauri::command]
pub fn sync_workspace_maps(
    maps: Vec<MapDef>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        sync_workspace_maps_inner(maps, &state)
    })
}

#[tauri::command]
pub fn get_workspace_maps(state: State<'_, AppState>) -> Result<Vec<MapDef>, String> {
    get_workspace_maps_inner(&state)
}

#[tauri::command]
pub fn save_bin_raw(state: State<'_, AppState>) -> Result<tauri::ipc::Response, String> {
    let bytes = crate::commands::rom::save_bin_data_inner(&state)?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub fn save_bin_file(
    path: String,
    fix_keihin: Option<bool>,
    create_backup: Option<bool>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<BinaryHashes, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        save_bin_file_inner(
            &path,
            fix_keihin.unwrap_or(false),
            create_backup.unwrap_or(false),
            &state,
        )
    })
}

#[tauri::command]
pub fn get_rom_export_preflight(
    state: State<'_, AppState>,
) -> Result<RomExportPreflightReport, String> {
    get_rom_export_preflight_inner(&state)
}

#[tauri::command]
pub fn read_rom_window(
    offset: usize,
    length: usize,
    state: State<'_, AppState>,
) -> Result<tauri::ipc::Response, String> {
    let bytes = read_rom_window_inner(offset, length, &state)?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub fn read_original_rom_window(
    offset: usize,
    length: usize,
    state: State<'_, AppState>,
) -> Result<tauri::ipc::Response, String> {
    let bytes = read_original_rom_window_inner(offset, length, &state)?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub fn get_rom_delta_ledger(
    max_clusters: Option<usize>,
    state: State<'_, AppState>,
) -> Result<RomDeltaLedgerSummary, String> {
    get_rom_delta_ledger_inner(max_clusters.unwrap_or(12), &state)
}

#[tauri::command]
pub fn get_waveform_buckets(
    start_offset: Option<usize>,
    end_offset: Option<usize>,
    bucket_count: Option<usize>,
    state: State<'_, AppState>,
) -> Result<tauri::ipc::Response, String> {
    let bytes = build_waveform_buckets_bytes(
        start_offset,
        end_offset,
        bucket_count.unwrap_or(1024),
        &state,
    )?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub fn search_rom_pattern(
    pattern: Vec<u8>,
    start_offset: Option<usize>,
    max_hits: Option<usize>,
    state: State<'_, AppState>,
) -> Result<RomSearchResult, String> {
    search_rom_pattern_inner(
        &pattern,
        start_offset.unwrap_or(0),
        max_hits.unwrap_or(256),
        &state,
    )
}

#[tauri::command]
pub fn search_rom_masked_pattern(
    pattern: String,
    start_offset: Option<usize>,
    max_hits: Option<usize>,
    state: State<'_, AppState>,
) -> Result<RomSearchResult, String> {
    search_rom_masked_pattern_inner(
        &pattern,
        start_offset.unwrap_or(0),
        max_hits.unwrap_or(256),
        &state,
    )
}

#[tauri::command]
pub fn patch_map_cells(
    map_def: MapDef,
    edits: Vec<CellWriteInput>,
    label: Option<String>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<PatchCommitOutcome, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        patch_map_cells_inner(&map_def, &edits, label.as_deref(), &state)
    })
}

#[tauri::command]
pub fn patch_map_raw_cells(
    map_def: MapDef,
    edits: Vec<CellWriteInput>,
    label: Option<String>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<PatchCommitOutcome, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        patch_map_raw_cells_inner(&map_def, &edits, label.as_deref(), &state)
    })
}

#[tauri::command]
pub fn patch_map_axis_and_resample(
    map_def: MapDef,
    axis_kind: String,
    new_breakpoints: Vec<f64>,
    resample_z: bool,
    label: Option<String>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<PatchCommitOutcome, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        patch_map_axis_and_resample_inner(
            &map_def,
            &axis_kind,
            &new_breakpoints,
            resample_z,
            label.as_deref(),
            &state,
        )
    })
}

#[tauri::command]
pub fn patch_coupled_map_cells(
    master_map: MapDef,
    edits: Vec<CellWriteInput>,
    slaves: Vec<CoupledSlaveInput>,
    label: Option<String>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<PatchCommitOutcome, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        patch_coupled_map_cells_inner(&master_map, &edits, &slaves, label.as_deref(), &state)
    })
}

/// Extracts an engineering matrix for `map_def` from any loaded ROM document tab.
#[tauri::command]
pub fn extract_map_from_document(
    doc_id: String,
    map_def: MapDef,
    state: State<'_, AppState>,
) -> Result<Vec<Vec<f64>>, String> {
    extract_map_from_document_inner(&doc_id, &map_def, &state)
}

/// Copies cell values from `source_doc_id` (`source_map`) into the active document (`target_map`)
/// under a single atomic undo transaction.
#[tauri::command]
pub fn copy_map_cells_from_document(
    source_doc_id: String,
    source_map: MapDef,
    target_map: MapDef,
    cells: Option<Vec<(usize, usize)>>,
    label: Option<String>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<PatchCommitOutcome, String> {
    copy_map_cells_from_document_checked_inner(
        &source_doc_id,
        &source_map,
        &target_map,
        cells.as_deref(),
        label.as_deref(),
        expected_doc_id.as_deref(),
        &state,
    )
}

/// Restores exact original raw ROM bytes for `cells` (or the whole map when `cells` is `None`).
#[tauri::command]
pub fn revert_map_cells_to_original(
    map_def: MapDef,
    cells: Option<Vec<(usize, usize)>>,
    label: Option<String>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<PatchCommitOutcome, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        revert_map_cells_to_original_inner(&map_def, cells.as_deref(), label.as_deref(), &state)
    })
}

#[tauri::command]
pub fn patch_rom_bytes(
    writes: Vec<ByteWriteInput>,
    label: Option<String>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<PatchCommitOutcome, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        patch_rom_bytes_inner(&writes, label.as_deref(), &state)
    })
}

#[tauri::command]
pub fn undo_rom_edit(
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<UndoRedoOutcome, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        undo_rom_edit_inner(&state)
    })
}

#[tauri::command]
pub fn redo_rom_edit(
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<UndoRedoOutcome, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        redo_rom_edit_inner(&state)
    })
}

#[tauri::command]
pub fn get_undo_status(state: State<'_, AppState>) -> Result<UndoStatus, String> {
    get_undo_status_inner(&state)
}

