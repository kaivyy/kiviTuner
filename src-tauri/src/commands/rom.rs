use super::lock_or_err;
use super::window_io::{with_expected_doc_guard, PatchCommitOutcome};
use super::AppState;
use kivi_core::undo_history::BytePatch;
use kivi_defs::model::MapDef;
use tauri::State;

#[path = "rom_eval.rs"]
mod rom_eval;
#[path = "rom_firmware_containers.rs"]
mod rom_firmware_containers;
#[path = "rom_matrix_codec.rs"]
mod rom_matrix_codec;
#[path = "rom_mutation_guard.rs"]
mod rom_mutation_guard;
#[path = "rom_reference_verify.rs"]
mod rom_reference_verify;
#[path = "rom_session_lifecycle.rs"]
mod rom_session_lifecycle;
#[path = "rom_xdf_safety_gate.rs"]
mod rom_xdf_safety_gate;
#[path = "rom_xdf_workspace.rs"]
mod rom_xdf_workspace;

pub(crate) use rom_eval::{
    evaluate_axis_point_with_context, invert_axis_point_with_context, resolve_cell_ref,
};
pub use rom_firmware_containers::{
    ingest_firmware_inner, parse_vbf_inner, serialize_vbf_inner, translate_address_inner,
    AddressTranslationReport, FirmwareIngestReport, VbfParseReport, VbfSegmentPayload,
};
pub use rom_matrix_codec::{
    encode_matrix_f64_raw, extract_map_matrix_f64_raw_inner, extract_map_matrix_inner,
    extract_map_matrix_with_status_inner, extract_map_matrix_with_status_raw_inner,
    extract_map_raw_matrix_inner, extract_matrix_from_mem_with_context,
    extract_matrix_with_status_from_mem_with_context, extract_original_map_matrix_f64_raw_inner,
    extract_original_map_matrix_inner, MatrixExtractionStatus,
};
use rom_matrix_codec::plan_matrix_writes;
#[allow(unused_imports)]
pub(crate) use rom_matrix_codec::{
    cell_offset, extract_matrix_from_mem, extract_raw_matrix_from_mem,
    extract_unrounded_matrix_from_mem_with_context,
    extract_unrounded_matrix_with_status_from_mem_with_context, plan_cell_write_with_context,
};
pub(crate) use rom_mutation_guard::{
    byte_ranges_overlap, collect_axis_byte_ranges, collect_map_cell_ranges_for_overlap,
    ensure_writable_map, hydrate_workspace_axes_if_affected,
    resolve_authoritative_map_for_mutation, revert_map_cell_deferred_hash, rollback_mem_patches,
    sync_group_peer_maps, validate_map_cell_lookup_constraint, write_map_cell_deferred_hash,
};
pub use rom_reference_verify::{
    verify_rom_against_reference_inner, RomVerificationReport, VerifyDifferencePayload,
};
pub use rom_session_lifecycle::{
    fix_checksum_keihin_inner, get_rom_base_address_inner, load_bin_data_inner,
    save_bin_data_inner, set_rom_base_address_inner, verify_checksum_keihin_inner,
};
pub(crate) use rom_session_lifecycle::{
    apply_byte_patches_to_mem, compute_keihin_repair_patches, load_bin_data_with_meta,
};
#[allow(unused_imports)]
pub(crate) use rom_xdf_safety_gate::{
    compute_workspace_map_confirmations, evaluate_definitions_safety_gate,
    evaluate_safety_gate_with_compat, DefinitionsSafetyEvaluation,
};
pub use rom_xdf_workspace::{
    hydrate_workspace_axes_inner, load_xdf_workspace_checked_inner, load_xdf_workspace_inner,
    parse_xdf_content_checked_inner, parse_xdf_content_inner, reconcile_workspace_maps_inner,
    resolve_map_conflict_inner, unload_workspace_definitions_inner, XdfWorkspacePayload,
};
#[allow(unused_imports)]
pub(crate) use rom_xdf_workspace::{
    build_xdf_workspace_payload, build_xdf_workspace_payload_with_safety,
    is_non_definition_map, merge_workspace_maps_into_definitions, reconcile_maps_with_source,
    xdf_import_source_meta,
};

#[tauri::command]
pub fn extract_map_matrix_with_status(
    map_def: MapDef,
    state: tauri::State<'_, AppState>,
) -> Result<MatrixExtractionStatus, String> {
    extract_map_matrix_with_status_inner(&map_def, &state)
}

#[tauri::command]
pub fn extract_map_matrix_with_status_raw(
    map_def: MapDef,
    state: tauri::State<'_, AppState>,
) -> Result<tauri::ipc::Response, String> {
    let bytes = extract_map_matrix_with_status_raw_inner(&map_def, &state)?;
    Ok(tauri::ipc::Response::new(bytes))
}


#[tauri::command]
pub fn parse_xdf_content(
    xml: String,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<MapDef>, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        parse_xdf_content_inner(&xml, &state)
    })
}

#[tauri::command]
pub fn resolve_map_conflict_cmd(
    target_map_id: String,
    chosen_source_id: String,
    keep_alternate: bool,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<MapDef>, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        resolve_map_conflict_inner(&target_map_id, &chosen_source_id, keep_alternate, &state)
    })
}

#[tauri::command]
pub fn reconcile_workspace_maps_cmd(
    incoming: Vec<MapDef>,
    source_id: Option<String>,
    source_name: Option<String>,
    source_format: Option<String>,
    authoritative: Option<bool>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<MapDef>, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        reconcile_workspace_maps_inner(
            incoming,
            source_id.as_deref(),
            source_name.as_deref(),
            source_format.as_deref(),
            authoritative,
            &state,
        )
    })
}

#[tauri::command]
pub fn extract_map_matrix(
    map_def: MapDef,
    state: State<'_, AppState>,
) -> Result<Vec<Vec<f64>>, String> {
    extract_map_matrix_inner(&map_def, &state)
}

#[tauri::command]
pub fn extract_map_matrix_f64_raw(
    map_def: MapDef,
    state: State<'_, AppState>,
) -> Result<tauri::ipc::Response, String> {
    let bytes = extract_map_matrix_f64_raw_inner(&map_def, &state)?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub fn extract_original_map_matrix(
    map_def: MapDef,
    state: State<'_, AppState>,
) -> Result<Vec<Vec<f64>>, String> {
    extract_original_map_matrix_inner(&map_def, &state)
}

#[tauri::command]
pub fn extract_original_map_matrix_f64_raw(
    map_def: MapDef,
    state: State<'_, AppState>,
) -> Result<tauri::ipc::Response, String> {
    let bytes = extract_original_map_matrix_f64_raw_inner(&map_def, &state)?;
    Ok(tauri::ipc::Response::new(bytes))
}

pub(crate) fn xdf_base_offset(defs: Option<&kivi_defs::model::Definitions>) -> i64 {
    defs.map(|d| if d.header.base_subtract { -d.header.base_offset } else { d.header.base_offset })
        .unwrap_or(0)
}

pub fn update_map_matrix_inner(
    map_def: &MapDef,
    matrix: &[Vec<f64>],
    state: &AppState,
) -> Result<PatchCommitOutcome, String> {
    ensure_writable_map(map_def)?;
    let mut mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let base_offset = xdf_base_offset(xdf_defs_guard.as_ref());
    let mut undo_guard = lock_or_err(&state.undo, "undo")?;
    let (auth, applied_cells, planned, peer_plans) = {
        let m = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
        let auth = resolve_authoritative_map_for_mutation(map_def, &maps_guard, m.len(), None)?;
        let planned = plan_matrix_writes(&auth, matrix, m, &maps_guard, base_offset)?;
        if auth.disable_arbitrary_input {
            for (idx, &( _, raw)) in planned.iter().enumerate() {
                let r = idx / auth.cols;
                let c = idx % auth.cols;
                validate_map_cell_lookup_constraint(
                    &auth,
                    raw,
                    Some(matrix[r][c]),
                    xdf_defs_guard.as_ref(),
                )?;
            }
        }
        let sync_peers = rom_mutation_guard::sync_group_peer_maps(
            &auth,
            xdf_defs_guard.as_ref(),
            &maps_guard,
        );
        let mut peer_plans = Vec::with_capacity(sync_peers.len());
        for peer in sync_peers {
            let pp = plan_matrix_writes(&peer, matrix, m, &maps_guard, base_offset)?;
            if peer.disable_arbitrary_input {
                for (idx, &(_, raw)) in pp.iter().enumerate() {
                    let r = idx / peer.cols;
                    let c = idx % peer.cols;
                    validate_map_cell_lookup_constraint(
                        &peer,
                        raw,
                        Some(matrix[r][c]),
                        xdf_defs_guard.as_ref(),
                    )?;
                }
            }
            peer_plans.push((peer, pp));
        }
        (
            auth.clone(),
            auth.rows.saturating_mul(auth.cols),
            planned,
            peer_plans,
        )
    };
    let mem = mem_guard.as_mut().ok_or_else(|| "No binary loaded".to_string())?;

    let mut patches = Vec::new();
    let mut changed_bytes = 0usize;
    for (off, raw) in planned {
        match rom_mutation_guard::write_map_cell_deferred_hash(mem, off, raw, &auth, true) {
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
    for (peer, pp) in peer_plans {
        for (off, raw) in pp {
            match rom_mutation_guard::write_map_cell_deferred_hash(mem, off, raw, &peer, true) {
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
    }
    Ok(crate::commands::window_io::commit_patch_transaction_locked(
        patches,
        applied_cells,
        changed_bytes,
        format!("Edit {} matrix", auth.name),
        mem,
        &mut maps_guard,
        xdf_defs_guard.as_mut(),
        &mut undo_guard,
        state,
    ))
}

#[tauri::command]
pub fn update_map_matrix(
    map_def: MapDef,
    matrix: Vec<Vec<f64>>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<PatchCommitOutcome, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        update_map_matrix_inner(&map_def, &matrix, &state)
    })
}

#[tauri::command]
pub fn verify_checksum_keihin(state: State<'_, AppState>) -> Result<bool, String> {
    verify_checksum_keihin_inner(&state)
}

#[tauri::command]
pub fn fix_checksum_keihin(
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        fix_checksum_keihin_inner(&state)
    })
}

/// Returns the loaded ROM's base address, or `null` when unknown.
#[tauri::command]
pub fn get_rom_base_address(state: State<'_, AppState>) -> Result<Option<u32>, String> {
    get_rom_base_address_inner(&state)
}

/// States the loaded ROM's base address. `null` clears it back to unknown.
#[tauri::command]
pub fn set_rom_base_address(
    base: Option<u32>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        set_rom_base_address_inner(base, &state)
    })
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
    Ok(kivi_diff::engine::compare_binaries(
        &base_data,
        &target_data,
        max_gap,
    ))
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

pub fn serialize_workspace_vbf_inner(
    sw_part_number: &str,
    base_address: u32,
    state: &AppState,
) -> Result<Vec<u8>, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let mem = mem_guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let segments = vec![VbfSegmentPayload {
        start_address: base_address,
        data: mem.as_slice().to_vec(),
    }];
    serialize_vbf_inner(sw_part_number, &segments)
}

#[tauri::command]
pub fn serialize_workspace_vbf(
    sw_part_number: String,
    base_address: u32,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    serialize_workspace_vbf_inner(&sw_part_number, base_address, &state)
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
    file_name: Option<String>,
    force_apply: Option<bool>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<XdfWorkspacePayload, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        load_xdf_workspace_checked_inner(
            &xml_content,
            file_name.as_deref(),
            force_apply.unwrap_or(false),
            &state,
        )
    })
}

#[tauri::command]
pub fn unload_workspace_definitions(
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<MapDef>, String> {
    with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        unload_workspace_definitions_inner(&state)
    })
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
