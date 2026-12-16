//! Workspace version control (`ProjectSession` checkpoints) and portable
//! `.kiviproj` project bundle import/export commands.

use super::rom::{build_xdf_workspace_payload, merge_workspace_maps_into_definitions, XdfWorkspacePayload};
use super::window_io::{
    build_session_summary_locked, compute_diff_patches, now_epoch_ms, RomSessionSummary,
};
use super::{lock_or_err, AppState, MAX_FILE_READ_BYTES};
use kivi_core::hash::BinaryHashes;
use kivi_core::ingest::ingest_binary;
use kivi_core::undo_history::{UndoHistory, UndoStatus};
use kivi_defs::model::{Definitions, MapDef};
use kivi_defs::patch::match_default_def_signatures;
use kivi_defs::xdf::hydrate_definitions_axes_from_rom;
use kivi_project::delta::{compute_diff, reconstruct_rom_at_commit, Commit, ProjectSession};
use kivi_scanner::blind_v3::{validate_blind_review_record, BlindCandidateReviewRecord};
use kivi_scanner::definition_generator::KiviNativeDefinitionDocument;
use serde::{Deserialize, Serialize};
use tauri::State;

const KIVIPROJ_FORMAT_VERSION: u32 = 1;
const MAX_PROJECT_COMMITS: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectCommitSummary {
    pub id: usize,
    pub message: String,
    pub timestamp: u64,
    pub delta_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectSnapshotOutcome {
    pub commit: ProjectCommitSummary,
    pub commits: Vec<ProjectCommitSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectCheckoutOutcome {
    pub checked_out_id: usize,
    pub hashes: BinaryHashes,
    pub changed_bytes: usize,
    pub undo: UndoStatus,
    pub commits: Vec<ProjectCommitSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CoupledLinkRecord {
    pub id: String,
    pub master_map_id: String,
    pub slave_map_id: String,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KiviProjectManifest {
    pub format_version: u32,
    pub rom_label: String,
    pub base_address: Option<u32>,
    pub original_rom_b64: String,
    pub commits: Vec<Commit>,
    pub maps: Vec<MapDef>,
    #[serde(default)]
    pub coupled_links: Vec<CoupledLinkRecord>,
    #[serde(default)]
    pub xdf_definitions: Option<Definitions>,
    #[serde(default)]
    pub undo_history: Option<UndoHistory>,
    #[serde(default)]
    pub blind_reviews: Vec<BlindCandidateReviewRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_definition_draft: Option<KiviNativeDefinitionDocument>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedKiviProjectOutcome {
    pub session: RomSessionSummary,
    pub commits: Vec<ProjectCommitSummary>,
    pub maps: Vec<MapDef>,
    pub coupled_links: Vec<CoupledLinkRecord>,
    #[serde(default)]
    pub xdf_details: Option<XdfWorkspacePayload>,
    #[serde(default)]
    pub blind_reviews: Vec<BlindCandidateReviewRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_definition_draft: Option<KiviNativeDefinitionDocument>,
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode_base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64_TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    if !clean.len().is_multiple_of(4) {
        return Err("Invalid base64 payload length".to_string());
    }
    let val_of = |b: u8| -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("Invalid base64 character '{}'", b as char)),
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for (idx, quad) in clean.as_chunks::<4>().0.iter().enumerate() {
        let is_last = idx == (clean.len() / 4) - 1;
        let p2 = quad[2] == b'=';
        let p3 = quad[3] == b'=';
        if (p2 || p3) && !is_last {
            return Err("Unexpected base64 padding before end of stream".to_string());
        }
        if p2 && !p3 {
            return Err("Invalid base64 padding".to_string());
        }
        let a = val_of(quad[0])? as u32;
        let b = val_of(quad[1])? as u32;
        let c = if p2 { 0 } else { val_of(quad[2])? as u32 };
        let d = if p3 { 0 } else { val_of(quad[3])? as u32 };
        let triple = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((triple >> 16) & 0xFF) as u8);
        if !p2 {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if !p3 {
            out.push((triple & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn summarize_commits(history: &[Commit]) -> Vec<ProjectCommitSummary> {
    history
        .iter()
        .map(|c| ProjectCommitSummary {
            id: c.id,
            message: c.message.clone(),
            timestamp: c.timestamp,
            delta_count: c.deltas.len(),
        })
        .collect()
}

pub fn project_commit_snapshot_inner(
    message: &str,
    state: &AppState,
) -> Result<ProjectSnapshotOutcome, String> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Err("Snapshot commit message cannot be empty".to_string());
    }
    if trimmed.len() > 256 {
        return Err("Snapshot commit message exceeds 256 characters".to_string());
    }

    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    let mut commits_guard = lock_or_err(&state.project_commits, "project_commits")?;

    let mem = mem_guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    if commits_guard.len() >= MAX_PROJECT_COMMITS {
        return Err(format!(
            "Project snapshot history limit reached ({MAX_PROJECT_COMMITS})"
        ));
    }

    let orig_slice = orig_guard.as_ref().unwrap_or(mem).as_slice();
    let deltas = if let Some(last_commit) = commits_guard.last() {
        let base_rom = reconstruct_rom_at_commit(orig_slice, &commits_guard, last_commit.id)
            .map_err(|e| e.to_string())?;
        compute_diff(&base_rom, mem.as_slice())
    } else {
        compute_diff(orig_slice, mem.as_slice())
    };
    let commit_id = commits_guard
        .iter()
        .map(|c| c.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let timestamp = now_epoch_ms();
    let commit = Commit {
        id: commit_id,
        message: trimmed.to_string(),
        timestamp,
        deltas,
    };
    let summary = ProjectCommitSummary {
        id: commit.id,
        message: commit.message.clone(),
        timestamp: commit.timestamp,
        delta_count: commit.deltas.len(),
    };
    commits_guard.push(commit);

    let commits = summarize_commits(&commits_guard);
    Ok(ProjectSnapshotOutcome {
        commit: summary,
        commits,
    })
}

pub fn project_list_snapshots_inner(state: &AppState) -> Result<Vec<ProjectCommitSummary>, String> {
    let commits_guard = lock_or_err(&state.project_commits, "project_commits")?;
    Ok(summarize_commits(&commits_guard))
}

pub fn project_checkout_snapshot_inner(
    commit_id: usize,
    state: &AppState,
) -> Result<ProjectCheckoutOutcome, String> {
    let mut mem_guard = lock_or_err(&state.memory, "memory")?;
    let orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = lock_or_err(&state.undo, "undo")?;
    let commits_guard = lock_or_err(&state.project_commits, "project_commits")?;

    let patches = {
        let mem_ref = mem_guard
            .as_ref()
            .ok_or_else(|| "No binary loaded".to_string())?;
        let orig_slice = orig_guard.as_ref().unwrap_or(mem_ref).as_slice();
        if commit_id == 0 {
            if orig_slice.len() != mem_ref.len() {
                return Err("Snapshot ROM size mismatch".to_string());
            }
            compute_diff_patches(mem_ref.as_slice(), orig_slice)
        } else {
            let target_bytes = reconstruct_rom_at_commit(orig_slice, &commits_guard, commit_id)
                .map_err(|e| e.to_string())?;
            if target_bytes.len() != mem_ref.len() {
                return Err("Snapshot ROM size mismatch".to_string());
            }
            compute_diff_patches(mem_ref.as_slice(), &target_bytes)
        }
    };
    let mem = mem_guard
        .as_mut()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let mut changed_bytes = 0usize;
    let hashes = if patches.is_empty() {
        mem.hashes().clone()
    } else {
        let changed_ranges: Vec<(usize, usize)> = patches
            .iter()
            .map(|p| (p.offset, p.offset.saturating_add(p.new_bytes.len())))
            .collect();
        for p in &patches {
            changed_bytes += p.new_bytes.len();
            mem.write_slice_deferred_hash(p.offset, &p.new_bytes)
                .map_err(|e| e.to_string())?;
        }
        let label = if commit_id == 0 {
            "Checkout Original Baseline".to_string()
        } else {
            format!("Checkout Snapshot #{commit_id}")
        };
        undo_guard.push(label, now_epoch_ms(), patches);
        let new_hashes = mem.recompute_hashes().clone();
        kivi_defs::xdf::hydrate_maps_axes_from_rom(&mut maps_guard, mem.as_slice());
        if let Some(ref mut defs) = *xdf_defs_guard {
            hydrate_definitions_axes_from_rom(defs, mem.as_slice());
        }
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

    Ok(ProjectCheckoutOutcome {
        checked_out_id: commit_id,
        hashes,
        changed_bytes,
        undo: undo_guard.status(),
        commits: summarize_commits(&commits_guard),
    })
}

pub fn export_kiviproj_bundle_inner(
    rom_label: Option<&str>,
    coupled_links: Vec<CoupledLinkRecord>,
    state: &AppState,
) -> Result<String, String> {
    let docs_guard = lock_or_err(&state.documents, "documents")?;
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    let maps_guard = lock_or_err(&state.maps, "maps")?;
    let xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let undo_guard = lock_or_err(&state.undo, "undo")?;
    let commits_guard = lock_or_err(&state.project_commits, "project_commits")?;
    let reviews_guard = lock_or_err(&state.blind_reviews, "blind_reviews")?;
    let draft_guard = lock_or_err(&state.generated_definition_draft, "generated_definition_draft")?;

    let mem = mem_guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;
    let orig_slice = orig_guard.as_ref().unwrap_or(mem).as_slice();
    let active_label = rom_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            docs_guard
                .active_id
                .as_ref()
                .and_then(|id| docs_guard.docs.iter().find(|d| &d.id == id))
                .map(|d| d.label.clone())
        })
        .unwrap_or_else(|| "Project ROM".to_string());

    let mut history = commits_guard.clone();
    let mut session = ProjectSession {
        original_rom: orig_slice.to_vec(),
        current_rom: mem.as_slice().to_vec(),
        history: history.clone(),
    };
    let uncommitted = session.diff_uncommitted();
    if !uncommitted.is_empty() {
        session.commit("Saved Workspace State", now_epoch_ms());
        history = session.history;
    }

    let xdf_definitions = xdf_defs_guard.as_ref().map(|defs| {
        let mut synced = defs.clone();
        merge_workspace_maps_into_definitions(&mut synced, maps_guard.clone());
        synced
    });

    let manifest = KiviProjectManifest {
        format_version: KIVIPROJ_FORMAT_VERSION,
        rom_label: active_label,
        base_address: mem.base_address(),
        original_rom_b64: encode_base64(orig_slice),
        commits: history,
        maps: maps_guard.clone(),
        coupled_links,
        xdf_definitions,
        undo_history: Some(undo_guard.export_bounded_snapshot(
            UndoHistory::DEFAULT_PERSISTED_MAX_STEPS,
            UndoHistory::DEFAULT_PERSISTED_MAX_BYTES,
        )),
        blind_reviews: reviews_guard.clone(),
        generated_definition_draft: draft_guard.clone(),
    };
    serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Failed to serialize .kiviproj bundle: {e}"))
}

pub fn import_kiviproj_bundle_inner(
    json_str: &str,
    state: &AppState,
) -> Result<ImportedKiviProjectOutcome, String> {
    if (json_str.len() as u64) > MAX_FILE_READ_BYTES {
        return Err(format!(
            "Project bundle exceeds maximum allowed size of {} bytes",
            MAX_FILE_READ_BYTES
        ));
    }
    let manifest: KiviProjectManifest = serde_json::from_str(json_str)
        .map_err(|e| format!("Invalid .kiviproj JSON bundle: {e}"))?;
    if manifest.format_version != KIVIPROJ_FORMAT_VERSION {
        return Err(format!(
            "Unsupported .kiviproj version {} (expected {})",
            manifest.format_version, KIVIPROJ_FORMAT_VERSION
        ));
    }
    if manifest.commits.len() > MAX_PROJECT_COMMITS {
        return Err("Project bundle contains too many commits".to_string());
    }

    let original_bytes = decode_base64(&manifest.original_rom_b64)?;
    if original_bytes.is_empty() {
        return Err("Project bundle contains an empty baseline ROM".to_string());
    }
    if original_bytes.len() > 64 * 1024 * 1024 {
        return Err("Project bundle ROM exceeds 64 MiB limit".to_string());
    }

    let mut current_bytes = original_bytes.clone();
    for commit in &manifest.commits {
        for delta in &commit.deltas {
            if delta.address >= current_bytes.len() {
                return Err(format!(
                    "Commit #{} delta offset 0x{:X} exceeds ROM length 0x{:X}",
                    commit.id,
                    delta.address,
                    current_bytes.len()
                ));
            }
            current_bytes[delta.address] = delta.new_raw;
        }
    }

    let mut orig_mem = ingest_binary(&original_bytes).map_err(|e| e.to_string())?;
    orig_mem.set_base_address(manifest.base_address);
    let mut cur_mem = ingest_binary(&current_bytes).map_err(|e| e.to_string())?;
    cur_mem.set_base_address(manifest.base_address);

    let mut maps = manifest.maps;
    kivi_defs::xdf::hydrate_maps_axes_from_rom(&mut maps, cur_mem.as_slice());
    let mut restored_xdf = manifest.xdf_definitions;
    let xdf_details = restored_xdf.as_mut().map(|defs| {
        hydrate_definitions_axes_from_rom(defs, cur_mem.as_slice());
        merge_workspace_maps_into_definitions(defs, maps.clone());
        let sig = match_default_def_signatures(cur_mem.as_slice(), defs);
        build_xdf_workspace_payload(defs, maps.clone(), Some(sig))
    });

    let baseline_sha = orig_mem.hashes().sha256.clone();
    let valid_reviews: Vec<BlindCandidateReviewRecord> = manifest
        .blind_reviews
        .into_iter()
        .filter(|rec| validate_blind_review_record(rec, cur_mem.len(), Some(&baseline_sha)).is_ok())
        .collect();
    let restored_undo = manifest
        .undo_history
        .and_then(|snap| UndoHistory::restore_validated(snap, cur_mem.as_slice()).ok())
        .unwrap_or_default();

    let mut docs_guard = lock_or_err(&state.documents, "documents")?;
    let mut mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = lock_or_err(&state.undo, "undo")?;
    let mut commits_guard = lock_or_err(&state.project_commits, "project_commits")?;
    let mut savepoints_guard = lock_or_err(&state.savepoints, "savepoints")?;
    let mut reviews_guard = lock_or_err(&state.blind_reviews, "blind_reviews")?;
    let mut draft_guard =
        lock_or_err(&state.generated_definition_draft, "generated_definition_draft")?;
    let mut pending_a2l_guard =
        lock_or_err(&state.pending_a2l_source, "pending_a2l_source")?;

    docs_guard.park_active_into_slot(super::window_io::types::ActiveDocSlots {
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

    let new_id = docs_guard.alloc_doc_id();
    let resolved_label = if manifest.rom_label.trim().is_empty() {
        format!("Project {new_id}")
    } else {
        manifest.rom_label.trim().to_string()
    };

    docs_guard.docs.push(super::window_io::RomDocumentEntry {
        id: new_id.clone(),
        label: resolved_label,
        file_path: None,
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
    *orig_guard = Some(orig_mem);
    *mem_guard = Some(cur_mem);
    *maps_guard = maps.clone();
    *xdf_defs_guard = restored_xdf;
    *undo_guard = restored_undo;
    *commits_guard = manifest.commits;
    savepoints_guard.clear_all();
    *reviews_guard = valid_reviews.clone();
    *draft_guard = manifest.generated_definition_draft.clone();
    *pending_a2l_guard = None;
    docs_guard.active_id = Some(new_id);
    let rev = state.bump_both();

    let mut session = build_session_summary_locked(
        &docs_guard,
        &mem_guard,
        &maps_guard,
        &undo_guard,
        rev,
    );
    session.baseline_sha256 = orig_guard.as_ref().map(|m| m.hashes().sha256.clone());
    let commits = summarize_commits(&commits_guard);

    Ok(ImportedKiviProjectOutcome {
        session,
        commits,
        maps,
        coupled_links: manifest.coupled_links,
        xdf_details,
        blind_reviews: valid_reviews,
        generated_definition_draft: manifest.generated_definition_draft,
    })
}

#[tauri::command]
pub fn project_commit_snapshot(
    message: String,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<ProjectSnapshotOutcome, String> {
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        project_commit_snapshot_inner(&message, &state)
    })
}

#[tauri::command]
pub fn project_checkout_snapshot(
    commit_id: usize,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<ProjectCheckoutOutcome, String> {
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        project_checkout_snapshot_inner(commit_id, &state)
    })
}

#[tauri::command]
pub fn export_kiviproj_bundle(
    rom_label: Option<String>,
    coupled_links: Vec<CoupledLinkRecord>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    export_kiviproj_bundle_inner(rom_label.as_deref(), coupled_links, &state)
}

#[tauri::command]
pub fn import_kiviproj_bundle(
    json_str: String,
    state: State<'_, AppState>,
) -> Result<ImportedKiviProjectOutcome, String> {
    import_kiviproj_bundle_inner(&json_str, &state)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RestoreSavepointOutcome {
    pub id: String,
    pub hashes: BinaryHashes,
    pub byte_len: usize,
}

pub fn create_savepoint_inner(
    label: Option<&str>,
    state: &AppState,
) -> Result<kivi_project::savepoints::SavepointMeta, String> {
    // Snapshot the document id and its ROM bytes under one `memory` acquisition. Holding
    // the guard until `create_savepoint` has copied the bytes means a document switch in
    // between cannot save Doc A's ROM into Doc B's savepoint list.
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let rom_bytes = mem_guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?
        .as_slice()
        .to_vec();
    let mut sp = lock_or_err(&state.savepoints, "savepoints")?;
    Ok(sp.create_savepoint(
        label.unwrap_or("Savepoint"),
        &rom_bytes,
        now_epoch_ms(),
    ))
}

#[tauri::command]
pub fn create_savepoint_cmd(
    label: Option<String>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<kivi_project::savepoints::SavepointMeta, String> {
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        create_savepoint_inner(label.as_deref(), &state)
    })
}

pub fn list_savepoints_inner(
    state: &AppState,
) -> Result<Vec<kivi_project::savepoints::SavepointMeta>, String> {
    let sp = lock_or_err(&state.savepoints, "savepoints")?;
    Ok(sp.list_savepoints())
}

#[tauri::command]
pub fn list_savepoints_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<kivi_project::savepoints::SavepointMeta>, String> {
    list_savepoints_inner(&state)
}

pub fn restore_savepoint_inner(
    id: &str,
    state: &AppState,
) -> Result<RestoreSavepointOutcome, String> {
    // Acquire locks in canonical workspace order (`memory -> original_memory -> maps ->
    // xdf_definitions -> undo -> savepoints`) in a single critical section so no concurrent
    // ROM swap or edit can interleave between reading the savepoint and applying it.
    let mut mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let mut undo_guard = lock_or_err(&state.undo, "undo")?;
    let sp_guard = lock_or_err(&state.savepoints, "savepoints")?;

    let bytes = sp_guard.restore_savepoint(id)?;
    let hashes = kivi_core::hash::compute_hashes(&bytes);
    let mut mem = ingest_binary(&bytes).map_err(|e| format!("Savepoint binary invalid: {e}"))?;
    let base_addr = mem_guard.as_ref().and_then(|m| m.base_address());
    if let Some(base) = base_addr {
        mem.set_base_address(Some(base));
    }

    let changed_ranges: Vec<(usize, usize)> = if let Some(ref old_mem) = *mem_guard {
        if old_mem.len() == mem.len() {
            let patches = compute_diff_patches(old_mem.as_slice(), mem.as_slice());
            let ranges = patches
                .iter()
                .map(|p| (p.offset, p.offset.saturating_add(p.new_bytes.len())))
                .collect();
            if !patches.is_empty() {
                undo_guard.push("Restore savepoint".to_string(), now_epoch_ms(), patches);
            }
            ranges
        } else {
            undo_guard.clear();
            vec![(0, mem.len())]
        }
    } else {
        undo_guard.clear();
        vec![(0, mem.len())]
    };

    if orig_guard.as_ref().is_none_or(|orig| orig.len() != mem.len()) {
        let mut new_orig =
            ingest_binary(&bytes).map_err(|e| format!("Savepoint binary invalid: {e}"))?;
        if let Some(base) = base_addr {
            new_orig.set_base_address(Some(base));
        }
        *orig_guard = Some(new_orig);
    }

    kivi_defs::xdf::hydrate_maps_axes_from_rom(&mut maps_guard, mem.as_slice());
    if let Some(ref mut defs) = *xdf_defs_guard {
        kivi_defs::xdf::hydrate_definitions_axes_from_rom(defs, mem.as_slice());
    }
    *mem_guard = Some(mem);
    let rev = state.bump_both();
    if !changed_ranges.is_empty() {
        kivi_scanner::workspace_reconcile::invalidate_verification_for_rom_edits(
            &mut maps_guard,
            &changed_ranges,
            rev.rom_revision,
            Some(&hashes.sha256),
            rev.maps_revision,
        );
    }

    Ok(RestoreSavepointOutcome {
        id: id.to_string(),
        hashes,
        byte_len: bytes.len(),
    })
}

#[tauri::command]
pub fn restore_savepoint_cmd(
    id: String,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<RestoreSavepointOutcome, String> {
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        restore_savepoint_inner(&id, &state)
    })
}

pub fn set_map_annotation_inner(
    map_id: &str,
    author: Option<&str>,
    note: &str,
    state: &AppState,
) -> Result<Vec<kivi_project::savepoints::MapAnnotation>, String> {
    let mut sp = lock_or_err(&state.savepoints, "savepoints")?;
    sp.set_annotation(
        map_id,
        author.unwrap_or("tuner"),
        note,
        now_epoch_ms(),
    );
    Ok(sp.list_annotations())
}

#[tauri::command]
pub fn set_map_annotation_cmd(
    map_id: String,
    author: Option<String>,
    note: String,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<kivi_project::savepoints::MapAnnotation>, String> {
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        set_map_annotation_inner(&map_id, author.as_deref(), &note, &state)
    })
}

pub fn list_map_annotations_inner(
    state: &AppState,
) -> Result<Vec<kivi_project::savepoints::MapAnnotation>, String> {
    let sp = lock_or_err(&state.savepoints, "savepoints")?;
    Ok(sp.list_annotations())
}

#[tauri::command]
pub fn list_map_annotations_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<kivi_project::savepoints::MapAnnotation>, String> {
    list_map_annotations_inner(&state)
}

#[cfg(test)]
mod savepoint_guard_tests {
    use super::*;
    use crate::commands::load_bin_data_inner;

    /// A savepoint must be stamped against the document that was active when the command
    /// was issued. A stale `expected_doc_id` is rejected instead of silently saving the
    /// bytes into whatever document happens to be active now.
    #[test]
    fn create_savepoint_rejects_a_stale_expected_document() {
        let state = AppState::default();
        load_bin_data_inner(&vec![0x5Au8; 0x1000], &state).expect("load bin");
        let active = state
            .documents
            .lock()
            .unwrap()
            .active_id
            .clone()
            .expect("an active document");

        let saved = super::super::window_io::with_expected_doc_guard(
            &state,
            Some(active.as_str()),
            || create_savepoint_inner(Some("matching"), &state),
        )
        .expect("matching document must be allowed");
        assert_eq!(saved.label, "matching");

        let err = super::super::window_io::with_expected_doc_guard(
            &state,
            Some("rom-does-not-exist"),
            || create_savepoint_inner(Some("stale"), &state),
        )
        .expect_err("stale document must be rejected");
        assert!(err.contains("Stale document write rejected"), "{err}");

        let labels: Vec<_> = state
            .savepoints
            .lock()
            .unwrap()
            .list_savepoints()
            .into_iter()
            .map(|s| s.label)
            .collect();
        assert_eq!(labels, vec!["matching".to_string()]);
    }

    /// The bytes copied into the savepoint are the current document's ROM bytes, and a
    /// subsequent document load clears the savepoint list rather than mixing documents.
    #[test]
    fn savepoint_snapshots_the_current_document_only() {
        let state = AppState::default();
        let first = vec![0x11u8; 0x400];
        load_bin_data_inner(&first, &state).expect("load first");
        let sp = create_savepoint_inner(Some("doc-a"), &state).expect("savepoint a");
        assert_eq!(sp.byte_len, first.len());

        let restored = state
            .savepoints
            .lock()
            .unwrap()
            .restore_savepoint(&sp.id)
            .expect("restore while doc-a is active");
        assert_eq!(restored.len(), first.len());
        assert!(restored.iter().all(|b| *b == 0x11));

        // Loading a different document resets the savepoint list, so a Doc B restore can
        // never surface Doc A's bytes.
        let second = vec![0x22u8; 0x800];
        load_bin_data_inner(&second, &state).expect("load second");
        assert!(state.savepoints.lock().unwrap().list_savepoints().is_empty());
    }
}
