use crate::commands::project::ProjectCommitSummary;
use crate::commands::rom::{build_xdf_workspace_payload, XdfWorkspacePayload};
use crate::commands::window_io::{
    build_session_summary_locked, compute_diff_patches, now_epoch_ms, RomDocumentEntry,
    RomSessionSummary,
};
use crate::commands::{
    lock_or_err, read_bounded_file_bytes, read_bounded_file_string, write_file_atomic, AppState,
    PendingA2lImport, MAX_FILE_READ_BYTES,
};
use kivi_core::hash::compute_hashes;
use kivi_core::ingest::ingest_binary;
use kivi_core::memory_map::MemoryMap;
use kivi_core::undo_history::UndoHistory;
use kivi_defs::model::{Definitions, MapDef};
use kivi_defs::patch::match_default_def_signatures;
use kivi_project::delta::Commit;
use kivi_project::savepoints::{MapAnnotation, SavepointManager, SavepointMeta, SavepointRecord};
use kivi_scanner::blind_v3::{validate_blind_review_record, BlindCandidateReviewRecord};
use kivi_scanner::definition_generator::KiviNativeDefinitionDocument;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::Manager;

const SESSION_DIR_NAME: &str = "workspace_session";
const HISTORY_FILE_NAME: &str = "history.json";
const BLOBS_DIR_NAME: &str = "blobs";
const HISTORY_SCHEMA_VERSION: u32 = 1;
const MAX_RECENT_ROMS: usize = 16;
const MAX_HISTORY_JSON_BYTES: u64 = 128 * 1024 * 1024;
const MAX_PERSISTED_DOCS: usize = 32;
const MAX_SAVEPOINTS_PER_DOC: usize = 64;
const MAX_TOTAL_RESTORED_BYTES: usize = 256 * 1024 * 1024;

fn default_split_ratio() -> f64 {
    0.52
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecentRomRecord {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub file_path: Option<String>,
    pub size: usize,
    pub sha256: String,
    pub loaded_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersistedWorkspaceTab {
    pub id: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub doc_id: Option<String>,
    #[serde(default)]
    pub map_id: Option<String>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub closable: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PersistedDocumentTabsSnapshot {
    pub tabs: Vec<PersistedWorkspaceTab>,
    #[serde(default)]
    pub active_tab_id: Option<String>,
    #[serde(default)]
    pub split_tab_id: Option<String>,
    #[serde(default = "default_split_ratio")]
    pub split_ratio: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceUiSessionSnapshot {
    #[serde(default)]
    pub recent_roms: Vec<RecentRomRecord>,
    #[serde(default)]
    pub tabs_by_doc_id: BTreeMap<String, PersistedDocumentTabsSnapshot>,
    #[serde(default)]
    pub doc_meta: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedRomDocument {
    id: String,
    label: String,
    #[serde(default)]
    file_path: Option<String>,
    #[serde(default)]
    base_address: Option<u32>,
    #[serde(default)]
    current_sha256: Option<String>,
    #[serde(default)]
    current_size: Option<usize>,
    #[serde(default)]
    original_sha256: Option<String>,
    #[serde(default)]
    original_size: Option<usize>,
    #[serde(default)]
    maps: Vec<MapDef>,
    #[serde(default)]
    xdf_definitions: Option<Definitions>,
    #[serde(default)]
    project_commits: Vec<Commit>,
    #[serde(default)]
    savepoints: Vec<SavepointRecord>,
    #[serde(default)]
    annotations: BTreeMap<String, MapAnnotation>,
    #[serde(default)]
    undo_history: Option<UndoHistory>,
    #[serde(default)]
    blind_reviews: Vec<BlindCandidateReviewRecord>,
    #[serde(default)]
    generated_definition_draft: Option<KiviNativeDefinitionDocument>,
    #[serde(default)]
    pending_a2l_source: Option<PendingA2lImport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedWorkspaceHistory {
    version: u32,
    saved_at_ms: u64,
    #[serde(default)]
    active_doc_id: Option<String>,
    #[serde(default)]
    next_doc_seq: usize,
    #[serde(default)]
    recent_roms: Vec<RecentRomRecord>,
    #[serde(default)]
    tabs_by_doc_id: BTreeMap<String, PersistedDocumentTabsSnapshot>,
    #[serde(default)]
    doc_meta: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    documents: Vec<PersistedRomDocument>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoredWorkspaceSession {
    pub session: RomSessionSummary,
    pub maps: Vec<MapDef>,
    #[serde(default)]
    pub xdf_details: Option<XdfWorkspacePayload>,
    #[serde(default)]
    pub commits: Vec<ProjectCommitSummary>,
    #[serde(default)]
    pub savepoints: Vec<SavepointMeta>,
    #[serde(default)]
    pub annotations: Vec<MapAnnotation>,
    #[serde(default)]
    pub blind_reviews: Vec<BlindCandidateReviewRecord>,
    #[serde(default)]
    pub generated_definition_draft: Option<KiviNativeDefinitionDocument>,
    #[serde(default)]
    pub recent_roms: Vec<RecentRomRecord>,
    #[serde(default)]
    pub tabs_by_doc_id: BTreeMap<String, PersistedDocumentTabsSnapshot>,
    #[serde(default)]
    pub doc_meta: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

struct PendingBlobWrite {
    sha256: String,
    bytes: Vec<u8>,
}

fn is_valid_sha256_hex(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn normalize_recent_roms(items: Vec<RecentRomRecord>) -> Vec<RecentRomRecord> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(items.len().min(MAX_RECENT_ROMS));
    for mut rec in items {
        let key = if let Some(ref p) = rec.file_path {
            if !p.trim().is_empty() {
                format!("path:{p}")
            } else if !rec.sha256.is_empty() {
                format!("sha:{}", rec.sha256)
            } else {
                format!("id:{}", rec.id)
            }
        } else if !rec.sha256.is_empty() {
            format!("sha:{}", rec.sha256)
        } else {
            format!("id:{}", rec.id)
        };
        if !seen.insert(key) {
            continue;
        }
        rec.label = if rec.label.trim().is_empty() {
            "ROM".to_string()
        } else {
            rec.label
        };
        out.push(rec);
        if out.len() >= MAX_RECENT_ROMS {
            break;
        }
    }
    out
}

fn queue_memory_blob(
    mem: Option<&MemoryMap>,
    blobs_dir: &Path,
    pending_blobs: &mut Vec<PendingBlobWrite>,
    referenced_hashes: &mut HashSet<String>,
) -> (Option<String>, Option<usize>, Option<u32>) {
    let Some(mem) = mem else {
        return (None, None, None);
    };
    let sha = mem.hashes().sha256.clone();
    let size = Some(mem.len());
    let base_addr = mem.base_address();
    if is_valid_sha256_hex(&sha) {
        if referenced_hashes.insert(sha.clone())
            && !blobs_dir.join(format!("{sha}.bin")).exists()
        {
            pending_blobs.push(PendingBlobWrite {
                sha256: sha.clone(),
                bytes: mem.as_slice().to_vec(),
            });
        }
        (Some(sha), size, base_addr)
    } else {
        (None, size, base_addr)
    }
}

fn dehydrate_savepoints(
    savepoints: &SavepointManager,
    blobs_dir: &Path,
    pending_blobs: &mut Vec<PendingBlobWrite>,
    referenced_hashes: &mut HashSet<String>,
) -> (Vec<SavepointRecord>, BTreeMap<String, MapAnnotation>) {
    let mut records = Vec::with_capacity(savepoints.raw_savepoints().len());
    for sp in savepoints.raw_savepoints() {
        let mut copy = sp.clone();
        if !sp.rom_bytes.is_empty()
            && is_valid_sha256_hex(&sp.rom_sha256)
            && referenced_hashes.insert(sp.rom_sha256.clone())
            && !blobs_dir.join(format!("{}.bin", sp.rom_sha256)).exists()
        {
            pending_blobs.push(PendingBlobWrite {
                sha256: sp.rom_sha256.clone(),
                bytes: sp.rom_bytes.clone(),
            });
        }
        copy.rom_bytes.clear();
        records.push(copy);
    }
    let annotations = savepoints
        .list_annotations()
        .into_iter()
        .map(|ann| (ann.map_id.clone(), ann))
        .collect();
    (records, annotations)
}

fn parse_doc_seq(doc_id: &str) -> Option<usize> {
    doc_id
        .strip_prefix("rom-")
        .and_then(|suffix| suffix.parse::<usize>().ok())
}

fn commits_to_summaries(commits: &[Commit]) -> Vec<ProjectCommitSummary> {
    commits
        .iter()
        .map(|c| ProjectCommitSummary {
            id: c.id,
            message: c.message.clone(),
            timestamp: c.timestamp,
            delta_count: c.deltas.len(),
        })
        .collect()
}

fn load_verified_blob(
    blobs_dir: &Path,
    expected_sha256: &str,
    base_address: Option<u32>,
) -> Result<(Vec<u8>, MemoryMap), String> {
    if !is_valid_sha256_hex(expected_sha256) {
        return Err(format!("Invalid persisted ROM blob digest: {expected_sha256}"));
    }
    let blob_path = blobs_dir.join(format!("{expected_sha256}.bin"));
    let path_str = blob_path.to_string_lossy().to_string();
    let bytes = read_bounded_file_bytes(&path_str, MAX_FILE_READ_BYTES)?;
    let actual_sha = compute_hashes(&bytes).sha256;
    if actual_sha != expected_sha256 {
        return Err(format!(
            "Persisted ROM blob integrity mismatch for {expected_sha256} (got {actual_sha})"
        ));
    }
    let mut mem = ingest_binary(&bytes).map_err(|e| format!("Invalid persisted ROM bytes: {e}"))?;
    mem.set_base_address(base_address);
    Ok((bytes, mem))
}

fn rehydrate_savepoints(
    blobs_dir: &Path,
    persisted: Vec<SavepointRecord>,
    annotations: BTreeMap<String, MapAnnotation>,
    remaining_budget: &mut usize,
) -> SavepointManager {
    let mut restored_records = Vec::new();
    for mut rec in persisted.into_iter().take(MAX_SAVEPOINTS_PER_DOC) {
        if rec.rom_bytes.is_empty() && is_valid_sha256_hex(&rec.rom_sha256) {
            let blob_path = blobs_dir.join(format!("{}.bin", rec.rom_sha256));
            let path_str = blob_path.to_string_lossy().to_string();
            match read_bounded_file_bytes(&path_str, MAX_FILE_READ_BYTES) {
                Ok(bytes) => {
                    if bytes.len() > *remaining_budget {
                        eprintln!(
                            "[workspace_session] Restore memory budget reached; skipping remaining savepoints"
                        );
                        break;
                    }
                    let actual_sha = compute_hashes(&bytes).sha256;
                    if actual_sha == rec.rom_sha256 {
                        *remaining_budget -= bytes.len();
                        rec.rom_bytes = bytes;
                        restored_records.push(rec);
                    } else {
                        eprintln!(
                            "[workspace_session] Savepoint '{}' SHA mismatch; skipping",
                            rec.id
                        );
                    }
                }
                Err(err) => {
                    eprintln!(
                        "[workspace_session] Savepoint '{}' blob unavailable ({err}); skipping",
                        rec.id
                    );
                }
            }
        } else if !rec.rom_bytes.is_empty()
            && rec.rom_bytes.len() <= *remaining_budget
            && compute_hashes(&rec.rom_bytes).sha256 == rec.rom_sha256
        {
            *remaining_budget -= rec.rom_bytes.len();
            restored_records.push(rec);
        }
    }
    let mut mgr = SavepointManager::default();
    mgr.restore_raw(restored_records, annotations);
    mgr
}

pub fn save_workspace_session_in_dir(
    state: &AppState,
    ui_override: Option<WorkspaceUiSessionSnapshot>,
    dir: &Path,
) -> Result<(), String> {
    let _ = save_workspace_session_impl(state, ui_override, dir, false)?;
    Ok(())
}

fn save_workspace_session_impl(
    state: &AppState,
    ui_override: Option<WorkspaceUiSessionSnapshot>,
    dir: &Path,
    non_blocking: bool,
) -> Result<bool, String> {
    let _disk_guard = if non_blocking {
        match state.session_disk_lock.try_lock() {
            Ok(g) => g,
            Err(_) => return Ok(false),
        }
    } else {
        state
            .session_disk_lock
            .lock()
            .map_err(|_| "Workspace session disk lock poisoned".to_string())?
    };
    let blobs_dir = dir.join(BLOBS_DIR_NAME);
    let mut pending_blobs: Vec<PendingBlobWrite> = Vec::new();
    let mut referenced_hashes: HashSet<String> = HashSet::new();

    let (history, seq) = {
        macro_rules! acq {
            ($m:expr, $name:expr) => {
                if non_blocking {
                    match $m.try_lock() {
                        Ok(g) => g,
                        Err(_) => return Ok(false),
                    }
                } else {
                    lock_or_err(&$m, $name)?
                }
            };
        }
        let docs_guard = acq!(state.documents, "documents");
        let mem_guard = acq!(state.memory, "memory");
        let orig_guard = acq!(state.original_memory, "original_memory");
        let maps_guard = acq!(state.maps, "maps");
        let xdf_defs_guard = acq!(state.xdf_definitions, "xdf_definitions");
        let undo_guard = acq!(state.undo, "undo");
        let commits_guard = acq!(state.project_commits, "project_commits");
        let savepoints_guard = acq!(state.savepoints, "savepoints");
        let reviews_guard = acq!(state.blind_reviews, "blind_reviews");
        let draft_guard = acq!(state.generated_definition_draft, "generated_definition_draft");
        let pending_a2l_guard = acq!(state.pending_a2l_source, "pending_a2l_source");
        let mut ui_guard = acq!(state.ui_session_cache, "ui_session_cache");

        let has_override = ui_override.is_some();
        if let Some(mut next_ui) = ui_override {
            next_ui.recent_roms = normalize_recent_roms(next_ui.recent_roms);
            *ui_guard = next_ui;
        }
        if has_override || !docs_guard.docs.is_empty() || mem_guard.is_some() {
            state.session_hydrated.store(true, Ordering::SeqCst);
        }

        let active_id = docs_guard.active_id.clone();
        let mut persisted_docs = Vec::with_capacity(docs_guard.docs.len());

        for entry in &docs_guard.docs {
            let is_active = active_id.as_deref() == Some(entry.id.as_str());
            if is_active {
                let (current_sha256, current_size, base_cur) = queue_memory_blob(
                    mem_guard.as_ref(),
                    &blobs_dir,
                    &mut pending_blobs,
                    &mut referenced_hashes,
                );
                let (original_sha256, original_size, base_orig) = queue_memory_blob(
                    orig_guard.as_ref(),
                    &blobs_dir,
                    &mut pending_blobs,
                    &mut referenced_hashes,
                );
                let (savepoints, annotations) = dehydrate_savepoints(
                    &savepoints_guard,
                    &blobs_dir,
                    &mut pending_blobs,
                    &mut referenced_hashes,
                );
                persisted_docs.push(PersistedRomDocument {
                    id: entry.id.clone(),
                    label: entry.label.clone(),
                    file_path: entry.file_path.clone(),
                    base_address: base_cur.or(base_orig),
                    current_sha256,
                    current_size,
                    original_sha256,
                    original_size,
                    maps: maps_guard.clone(),
                    xdf_definitions: xdf_defs_guard.clone(),
                    project_commits: commits_guard.clone(),
                    savepoints,
                    annotations,
                    undo_history: Some(undo_guard.export_bounded_snapshot(
                        UndoHistory::DEFAULT_PERSISTED_MAX_STEPS,
                        UndoHistory::DEFAULT_PERSISTED_MAX_BYTES,
                    )),
                    blind_reviews: reviews_guard.clone(),
                    generated_definition_draft: draft_guard.clone(),
                    pending_a2l_source: pending_a2l_guard.clone(),
                });
            } else {
                let (current_sha256, current_size, base_cur) = queue_memory_blob(
                    entry.memory.as_ref(),
                    &blobs_dir,
                    &mut pending_blobs,
                    &mut referenced_hashes,
                );
                let (original_sha256, original_size, base_orig) = queue_memory_blob(
                    entry.original_memory.as_ref(),
                    &blobs_dir,
                    &mut pending_blobs,
                    &mut referenced_hashes,
                );
                let (savepoints, annotations) = dehydrate_savepoints(
                    &entry.savepoints,
                    &blobs_dir,
                    &mut pending_blobs,
                    &mut referenced_hashes,
                );
                persisted_docs.push(PersistedRomDocument {
                    id: entry.id.clone(),
                    label: entry.label.clone(),
                    file_path: entry.file_path.clone(),
                    base_address: base_cur.or(base_orig),
                    current_sha256,
                    current_size,
                    original_sha256,
                    original_size,
                    maps: entry.maps.clone(),
                    xdf_definitions: entry.xdf_definitions.clone(),
                    project_commits: entry.project_commits.clone(),
                    savepoints,
                    annotations,
                    undo_history: Some(entry.undo.export_bounded_snapshot(
                        UndoHistory::DEFAULT_PERSISTED_MAX_STEPS,
                        UndoHistory::DEFAULT_PERSISTED_MAX_BYTES,
                    )),
                    blind_reviews: entry.blind_reviews.clone(),
                    generated_definition_draft: entry.generated_definition_draft.clone(),
                    pending_a2l_source: entry.pending_a2l_source.clone(),
                });
            }
        }

        if persisted_docs.is_empty() && mem_guard.is_some() {
            let (current_sha256, current_size, base_cur) = queue_memory_blob(
                mem_guard.as_ref(),
                &blobs_dir,
                &mut pending_blobs,
                &mut referenced_hashes,
            );
            let (original_sha256, original_size, base_orig) = queue_memory_blob(
                orig_guard.as_ref(),
                &blobs_dir,
                &mut pending_blobs,
                &mut referenced_hashes,
            );
            let (savepoints, annotations) = dehydrate_savepoints(
                &savepoints_guard,
                &blobs_dir,
                &mut pending_blobs,
                &mut referenced_hashes,
            );
            persisted_docs.push(PersistedRomDocument {
                id: "rom-1".to_string(),
                label: "Primary ROM".to_string(),
                file_path: None,
                base_address: base_cur.or(base_orig),
                current_sha256,
                current_size,
                original_sha256,
                original_size,
                maps: maps_guard.clone(),
                xdf_definitions: xdf_defs_guard.clone(),
                project_commits: commits_guard.clone(),
                savepoints,
                annotations,
                undo_history: Some(undo_guard.export_bounded_snapshot(
                    UndoHistory::DEFAULT_PERSISTED_MAX_STEPS,
                    UndoHistory::DEFAULT_PERSISTED_MAX_BYTES,
                )),
                blind_reviews: reviews_guard.clone(),
                generated_definition_draft: draft_guard.clone(),
                pending_a2l_source: pending_a2l_guard.clone(),
            });
        }

        let valid_doc_ids: HashSet<&str> = persisted_docs.iter().map(|d| d.id.as_str()).collect();
        let filtered_tabs = ui_guard
            .tabs_by_doc_id
            .iter()
            .filter(|(doc_id, _)| valid_doc_ids.contains(doc_id.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let filtered_meta = ui_guard
            .doc_meta
            .iter()
            .filter(|(doc_id, _)| valid_doc_ids.contains(doc_id.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        let seq = state.session_save_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let history = PersistedWorkspaceHistory {
            version: HISTORY_SCHEMA_VERSION,
            saved_at_ms: now_epoch_ms(),
            active_doc_id: active_id.or_else(|| persisted_docs.first().map(|d| d.id.clone())),
            next_doc_seq: docs_guard.next_seq.max(persisted_docs.len()),
            recent_roms: normalize_recent_roms(ui_guard.recent_roms.clone()),
            tabs_by_doc_id: filtered_tabs,
            doc_meta: filtered_meta,
            documents: persisted_docs,
        };
        (history, seq)
    };

    if seq < state.session_written_seq.load(Ordering::SeqCst) {
        return Ok(false);
    }

    std::fs::create_dir_all(&blobs_dir)
        .map_err(|e| format!("Failed to create workspace session blobs dir: {e}"))?;

    for blob in pending_blobs {
        let blob_path = blobs_dir.join(format!("{}.bin", blob.sha256));
        if !blob_path.exists() {
            write_file_atomic(&blob_path.to_string_lossy(), &blob.bytes)?;
        }
    }

    let json = serde_json::to_string(&history)
        .map_err(|e| format!("Failed to serialize workspace session history: {e}"))?;
    let history_path = dir.join(HISTORY_FILE_NAME);
    write_file_atomic(&history_path.to_string_lossy(), json.as_bytes())?;
    state.session_written_seq.store(seq, Ordering::SeqCst);

    if let Ok(entries) = std::fs::read_dir(&blobs_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("bin") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !referenced_hashes.contains(stem) {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    Ok(true)
}

struct RestoredPayloadRefs<'a> {
    docs_guard: &'a crate::commands::window_io::RomDocumentStore,
    mem_guard: &'a Option<MemoryMap>,
    orig_guard: &'a Option<MemoryMap>,
    maps_guard: &'a [MapDef],
    xdf_defs_guard: &'a Option<Definitions>,
    undo_guard: &'a UndoHistory,
    commits_guard: &'a [Commit],
    savepoints_guard: &'a SavepointManager,
    reviews_guard: &'a [BlindCandidateReviewRecord],
    draft_guard: &'a Option<KiviNativeDefinitionDocument>,
    ui_guard: &'a WorkspaceUiSessionSnapshot,
    revisions: crate::commands::WorkspaceRevisions,
    warnings: Vec<String>,
}

fn build_restored_payload_locked(refs: RestoredPayloadRefs<'_>) -> RestoredWorkspaceSession {
    let session = crate::commands::window_io::attach_baseline_sha(
        build_session_summary_locked(
            refs.docs_guard,
            refs.mem_guard,
            refs.maps_guard,
            refs.undo_guard,
            refs.revisions,
        ),
        refs.orig_guard,
    );
    let xdf_details = refs.xdf_defs_guard.as_ref().map(|defs| {
        let sig_match = refs.mem_guard.as_ref().and_then(|mem| {
            if defs.patches.is_empty() {
                None
            } else {
                Some(match_default_def_signatures(mem.as_slice(), defs))
            }
        });
        build_xdf_workspace_payload(defs, refs.maps_guard.to_vec(), sig_match)
    });
    RestoredWorkspaceSession {
        session,
        maps: refs.maps_guard.to_vec(),
        xdf_details,
        commits: commits_to_summaries(refs.commits_guard),
        savepoints: refs.savepoints_guard.list_savepoints(),
        annotations: refs.savepoints_guard.list_annotations(),
        blind_reviews: refs.reviews_guard.to_vec(),
        generated_definition_draft: refs.draft_guard.clone(),
        recent_roms: refs.ui_guard.recent_roms.clone(),
        tabs_by_doc_id: refs.ui_guard.tabs_by_doc_id.clone(),
        doc_meta: refs.ui_guard.doc_meta.clone(),
        warnings: refs.warnings,
    }
}

pub fn restore_workspace_session_in_dir(
    state: &AppState,
    dir: &Path,
) -> Result<Option<RestoredWorkspaceSession>, String> {
    let _disk_guard = state
        .session_disk_lock
        .lock()
        .map_err(|_| "Workspace session disk lock poisoned".to_string())?;
    let history_path = dir.join(HISTORY_FILE_NAME);
    let blobs_dir = dir.join(BLOBS_DIR_NAME);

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
    let mut ui_guard = lock_or_err(&state.ui_session_cache, "ui_session_cache")?;

    let mut history_clean_or_absent = true;
    let disk_history: Option<PersistedWorkspaceHistory> = if history_path.is_file() {
        match read_bounded_file_string(&history_path.to_string_lossy(), MAX_HISTORY_JSON_BYTES)
            .and_then(|raw| {
                serde_json::from_str::<PersistedWorkspaceHistory>(&raw)
                    .map_err(|e| format!("Invalid history JSON: {e}"))
            }) {
            Ok(parsed) if parsed.version == HISTORY_SCHEMA_VERSION => Some(parsed),
            Ok(parsed) => {
                history_clean_or_absent = false;
                eprintln!(
                    "[workspace_session] Unsupported history schema version {}; ignoring",
                    parsed.version
                );
                None
            }
            Err(err) => {
                history_clean_or_absent = false;
                eprintln!("[workspace_session] Failed to load history: {err}");
                None
            }
        }
    } else {
        None
    };

    if !docs_guard.docs.is_empty() || mem_guard.is_some() {
        state.session_hydrated.store(true, Ordering::SeqCst);
        if ui_guard.recent_roms.is_empty() {
            if let Some(ref history) = disk_history {
                ui_guard.recent_roms = normalize_recent_roms(history.recent_roms.clone());
            }
        }
        return Ok(Some(build_restored_payload_locked(RestoredPayloadRefs {
            docs_guard: &docs_guard,
            mem_guard: &mem_guard,
            orig_guard: &orig_guard,
            maps_guard: &maps_guard,
            xdf_defs_guard: &xdf_defs_guard,
            undo_guard: &undo_guard,
            commits_guard: &commits_guard,
            savepoints_guard: &savepoints_guard,
            reviews_guard: &reviews_guard,
            draft_guard: &draft_guard,
            ui_guard: &ui_guard,
            revisions: state.revisions(),
            warnings: Vec::new(),
        })));
    }

    if history_clean_or_absent {
        state.session_hydrated.store(true, Ordering::SeqCst);
    }

    let Some(history) = disk_history else {
        return Ok(None);
    };

    let mut restored_entries: Vec<RomDocumentEntry> = Vec::new();
    let mut restore_warnings: Vec<String> = Vec::new();
    let mut max_parsed_seq = history.next_doc_seq;
    let mut remaining_budget = MAX_TOTAL_RESTORED_BYTES;
    for doc in history.documents.into_iter().take(MAX_PERSISTED_DOCS) {
        let cur_loaded = match doc.current_sha256 {
            Some(ref sha) => match load_verified_blob(&blobs_dir, sha, doc.base_address) {
                Ok((bytes, mem)) => {
                    if bytes.len() > remaining_budget {
                        let msg = format!(
                            "Session restore memory budget exhausted while loading '{}'",
                            doc.label
                        );
                        eprintln!("[workspace_session] {msg}");
                        restore_warnings.push(msg);
                        break;
                    }
                    remaining_budget -= bytes.len();
                    Some((bytes, mem))
                }
                Err(err) => {
                    let msg = format!("Skipped persisted document '{}' ({err})", doc.label);
                    eprintln!("[workspace_session] {msg}");
                    restore_warnings.push(msg);
                    None
                }
            },
            None => None,
        };
        if doc.current_sha256.is_some() && cur_loaded.is_none() {
            continue;
        }
        let orig_mem = match doc.original_sha256 {
            Some(ref sha) => {
                if cur_loaded
                    .as_ref()
                    .is_some_and(|(_, cur)| cur.hashes().sha256 == *sha)
                {
                    cur_loaded.as_ref().map(|(_, mem)| mem.clone())
                } else {
                    match load_verified_blob(&blobs_dir, sha, doc.base_address) {
                        Ok((bytes, mem)) if bytes.len() <= remaining_budget => {
                            remaining_budget -= bytes.len();
                            Some(mem)
                        }
                        Ok(_) => {
                            let msg = format!(
                                "Stock baseline ROM for '{}' skipped due to restore budget; original baseline unavailable",
                                doc.label
                            );
                            eprintln!("[workspace_session] {msg}");
                            restore_warnings.push(msg);
                            cur_loaded.as_ref().map(|(_, mem)| mem.clone())
                        }
                        Err(err) => {
                            let msg = format!(
                                "Stock baseline ROM missing for '{}' ({err}); falling back to current buffer",
                                doc.label
                            );
                            eprintln!("[workspace_session] {msg}");
                            restore_warnings.push(msg);
                            cur_loaded.as_ref().map(|(_, mem)| mem.clone())
                        }
                    }
                }
            }
            None => cur_loaded.as_ref().map(|(_, mem)| mem.clone()),
        };

        let cur_mem = cur_loaded.map(|(_, mem)| mem);
        let baseline_sha = orig_mem
            .as_ref()
            .map(|m| m.hashes().sha256.clone())
            .or_else(|| cur_mem.as_ref().map(|m| m.hashes().sha256.clone()));
        let valid_reviews: Vec<BlindCandidateReviewRecord> = if let Some(ref cur) = cur_mem {
            doc.blind_reviews
                .into_iter()
                .filter(|rec| {
                    validate_blind_review_record(rec, cur.len(), baseline_sha.as_deref()).is_ok()
                })
                .collect()
        } else {
            Vec::new()
        };

        let mut undo = UndoHistory::default();
        if let Some(ref cur) = cur_mem {
            let mut restored_step_history = false;
            if let Some(hist_snap) = doc.undo_history {
                match UndoHistory::restore_validated(hist_snap, cur.as_slice()) {
                    Ok(valid_hist) => {
                        undo = valid_hist;
                        restored_step_history = true;
                    }
                    Err(reason) => {
                        eprintln!(
                            "[workspace_session] Persisted undo history invalid for '{}': {reason}; reconstructing baseline diff",
                            doc.label
                        );
                    }
                }
            }
            if !restored_step_history {
                if let Some(ref orig) = orig_mem {
                    let patches = compute_diff_patches(orig.as_slice(), cur.as_slice());
                    if !patches.is_empty() {
                        undo.push("Restored session edits".to_string(), history.saved_at_ms, patches);
                    }
                }
            }
        }

        let sp_mgr = rehydrate_savepoints(
            &blobs_dir,
            doc.savepoints,
            doc.annotations,
            &mut remaining_budget,
        );
        if let Some(n) = parse_doc_seq(&doc.id) {
            max_parsed_seq = max_parsed_seq.max(n);
        }
        let mut restored_maps = doc.maps;
        kivi_scanner::workspace_reconcile::sanitize_restored_workspace_conflicts(&mut restored_maps);
        restored_entries.push(RomDocumentEntry {
            id: doc.id,
            label: doc.label,
            file_path: doc.file_path,
            memory: cur_mem,
            original_memory: orig_mem,
            maps: restored_maps,
            xdf_definitions: doc.xdf_definitions,
            undo,
            project_commits: doc.project_commits,
            savepoints: sp_mgr,
            blind_reviews: valid_reviews,
            generated_definition_draft: doc.generated_definition_draft,
            pending_a2l_source: doc.pending_a2l_source,
        });
    }

    let restored_ids: HashSet<String> = restored_entries.iter().map(|e| e.id.clone()).collect();
    let active_id = history
        .active_doc_id
        .filter(|id| restored_ids.contains(id))
        .or_else(|| restored_entries.first().map(|e| e.id.clone()));

    docs_guard.docs = restored_entries;
    docs_guard.active_id = active_id.clone();
    docs_guard.next_seq = max_parsed_seq.max(docs_guard.docs.len());

    if let Some(ref target_id) = active_id {
        if let Some(idx) = docs_guard.docs.iter().position(|d| &d.id == target_id) {
            docs_guard.activate_slot(
                idx,
                crate::commands::window_io::types::ActiveDocSlots {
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
    } else {
        crate::commands::window_io::RomDocumentStore::clear_active_slots(
            crate::commands::window_io::types::ActiveDocSlots {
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

    ui_guard.recent_roms = normalize_recent_roms(history.recent_roms);
    ui_guard.tabs_by_doc_id = history
        .tabs_by_doc_id
        .into_iter()
        .filter(|(doc_id, _)| restored_ids.contains(doc_id))
        .collect();
    ui_guard.doc_meta = history
        .doc_meta
        .into_iter()
        .filter(|(doc_id, _)| restored_ids.contains(doc_id))
        .collect();

    if docs_guard.docs.is_empty() && ui_guard.recent_roms.is_empty() {
        return Ok(None);
    }

    let revisions = if !docs_guard.docs.is_empty() {
        state.bump_both()
    } else {
        state.revisions()
    };

    Ok(Some(build_restored_payload_locked(RestoredPayloadRefs {
        docs_guard: &docs_guard,
        mem_guard: &mem_guard,
        orig_guard: &orig_guard,
        maps_guard: &maps_guard,
        xdf_defs_guard: &xdf_defs_guard,
        undo_guard: &undo_guard,
        commits_guard: &commits_guard,
        savepoints_guard: &savepoints_guard,
        reviews_guard: &reviews_guard,
        draft_guard: &draft_guard,
        ui_guard: &ui_guard,
        revisions,
        warnings: restore_warnings,
    })))
}

pub fn clear_workspace_recent_roms_in_dir(state: &AppState, dir: &Path) -> Result<(), String> {
    {
        let mut ui_guard = lock_or_err(&state.ui_session_cache, "ui_session_cache")?;
        ui_guard.recent_roms.clear();
        state.session_hydrated.store(true, Ordering::SeqCst);
    }
    save_workspace_session_in_dir(state, None, dir)
}

pub fn save_workspace_session_if_hydrated_in_dir(
    state: &AppState,
    dir: &Path,
) -> Result<bool, String> {
    if !state.session_hydrated.load(Ordering::SeqCst) {
        return Ok(false);
    }
    save_workspace_session_in_dir(state, None, dir)?;
    Ok(true)
}

pub(crate) fn resolve_session_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?;
    Ok(base.join(SESSION_DIR_NAME))
}

pub(crate) fn save_workspace_session_best_effort(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(dir) = resolve_session_dir(app) else {
        return;
    };
    if let Err(err) = save_workspace_session_if_hydrated_in_dir(&state, &dir) {
        eprintln!("[workspace_session] Failed to flush session on shutdown: {err}");
    }
}

/// Non-blocking session save intended for panic hooks: skips cleanly without
/// deadlocking if any `AppState` mutex is currently held or poisoned.
pub(crate) fn try_save_workspace_session_non_blocking(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if !state.session_hydrated.load(Ordering::SeqCst) {
        return;
    }
    let Ok(dir) = resolve_session_dir(app) else {
        return;
    };
    let _ = save_workspace_session_impl(&state, None, &dir, true);
}

#[tauri::command]
pub fn save_workspace_session_cmd(
    snapshot: WorkspaceUiSessionSnapshot,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let dir = resolve_session_dir(&app)?;
    save_workspace_session_in_dir(&state, Some(snapshot), &dir)
}

#[tauri::command]
pub fn restore_workspace_session_cmd(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Option<RestoredWorkspaceSession>, String> {
    let dir = resolve_session_dir(&app)?;
    restore_workspace_session_in_dir(&state, &dir)
}

#[tauri::command]
pub fn clear_workspace_recent_roms_cmd(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let dir = resolve_session_dir(&app)?;
    clear_workspace_recent_roms_in_dir(&state, &dir)
}
