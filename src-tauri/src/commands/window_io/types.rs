use kivi_core::hash::BinaryHashes;
use kivi_core::memory_map::MemoryMap;
use kivi_core::undo_history::{UndoHistory, UndoStatus};
use kivi_defs::model::MapDef;
use kivi_defs::twin_maps::MapCouplingMode;
use kivi_project::delta::Commit;
use kivi_project::savepoints::SavepointManager;
use kivi_scanner::blind_v3::BlindCandidateReviewRecord;
use serde::{Deserialize, Serialize};

pub(crate) fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub(super) const MAX_WINDOW_READ_BYTES: usize = 1024 * 1024;
pub(super) const MAX_WAVEFORM_BUCKETS: usize = 4096;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CellWriteInput {
    pub row: usize,
    pub col: usize,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ByteWriteInput {
    pub offset: usize,
    pub bytes: Vec<u8>,
}

fn default_true() -> bool {
    true
}

/// Normalizes byte `[start, end)` ranges into sorted, non-overlapping disjoint intervals.
pub fn coalesce_dirty_ranges(ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut cleaned: Vec<(usize, usize)> = ranges
        .iter()
        .copied()
        .filter(|&(start, end)| start < end)
        .collect();
    if cleaned.len() <= 1 {
        return cleaned;
    }
    cleaned.sort_unstable_by_key(|&(start, end)| (start, end));
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(cleaned.len());
    for (start, end) in cleaned {
        if let Some(last) = merged.last_mut() {
            if start <= last.1 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        merged.push((start, end));
    }
    merged
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PatchCommitOutcome {
    pub hashes: BinaryHashes,
    pub applied_cells: usize,
    pub changed_bytes: usize,
    pub undo: UndoStatus,
    #[serde(default)]
    pub rom_revision: u64,
    #[serde(default = "default_true")]
    pub axes_changed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dirty_ranges: Vec<(usize, usize)>,
}

impl PatchCommitOutcome {
    pub fn unchanged(hashes: BinaryHashes, undo: UndoStatus, rom_revision: u64) -> Self {
        Self {
            hashes,
            applied_cells: 0,
            changed_bytes: 0,
            undo,
            rom_revision,
            axes_changed: false,
            dirty_ranges: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UndoRedoOutcome {
    pub applied: bool,
    pub description: Option<String>,
    pub changed_offsets: Vec<usize>,
    pub hashes: BinaryHashes,
    pub undo: UndoStatus,
    #[serde(default)]
    pub rom_revision: u64,
    #[serde(default = "default_true")]
    pub axes_changed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dirty_ranges: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RomSearchResult {
    pub offsets: Vec<usize>,
    pub truncated: bool,
    pub total_len: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScanProgressEvent {
    pub stage: String,
    pub percent: u8,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RomDocumentSummary {
    pub id: String,
    pub label: String,
    pub file_path: Option<String>,
    pub loaded: bool,
    pub size: usize,
    pub sha256: Option<String>,
    pub md5: Option<String>,
    pub base_address: Option<u32>,
    pub map_count: usize,
    pub undo: UndoStatus,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RomSessionSummary {
    pub active_doc_id: Option<String>,
    pub loaded: bool,
    pub size: usize,
    pub hashes: Option<BinaryHashes>,
    pub base_address: Option<u32>,
    pub map_count: usize,
    pub undo: UndoStatus,
    #[serde(default)]
    pub workspace_revision: u64,
    #[serde(default)]
    pub rom_revision: u64,
    #[serde(default)]
    pub maps_revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_sha256: Option<String>,
    pub documents: Vec<RomDocumentSummary>,
}

pub struct RomDocumentEntry {
    pub id: String,
    pub label: String,
    pub file_path: Option<String>,
    pub memory: Option<MemoryMap>,
    pub original_memory: Option<MemoryMap>,
    pub maps: Vec<MapDef>,
    pub xdf_definitions: Option<kivi_defs::model::Definitions>,
    pub undo: UndoHistory,
    pub project_commits: Vec<Commit>,
    pub savepoints: SavepointManager,
    pub blind_reviews: Vec<BlindCandidateReviewRecord>,
    pub generated_definition_draft:
        Option<kivi_scanner::definition_generator::KiviNativeDefinitionDocument>,
    pub pending_a2l_source: Option<crate::commands::PendingA2lImport>,
}

pub(crate) struct ActiveDocSlots<'a> {
    pub memory: &'a mut Option<MemoryMap>,
    pub original_memory: &'a mut Option<MemoryMap>,
    pub maps: &'a mut Vec<MapDef>,
    pub xdf_definitions: &'a mut Option<kivi_defs::model::Definitions>,
    pub undo: &'a mut UndoHistory,
    pub project_commits: &'a mut Vec<Commit>,
    pub savepoints: &'a mut SavepointManager,
    pub blind_reviews: &'a mut Vec<BlindCandidateReviewRecord>,
    pub generated_definition_draft:
        &'a mut Option<kivi_scanner::definition_generator::KiviNativeDefinitionDocument>,
    pub pending_a2l_source: &'a mut Option<crate::commands::PendingA2lImport>,
}

#[derive(Default)]
pub struct RomDocumentStore {
    pub docs: Vec<RomDocumentEntry>,
    pub active_id: Option<String>,
    pub next_seq: usize,
}

impl RomDocumentStore {
    pub fn check_expected_active(&self, expected_doc_id: Option<&str>) -> Result<(), String> {
        if let Some(exp) = expected_doc_id {
            if self.active_id.as_deref() != Some(exp) {
                return Err(format!(
                    "Stale document write rejected: expected active document '{exp}', actual '{:?}'",
                    self.active_id
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn alloc_doc_id(&mut self) -> String {
        self.next_seq += 1;
        format!("rom-{}", self.next_seq)
    }

    pub fn ensure_active_metadata(&mut self, label: Option<&str>, file_path: Option<&str>) -> String {
        if let Some(active_id) = self.active_id.clone() {
            if let Some(entry) = self.docs.iter_mut().find(|d| d.id == active_id) {
                if let Some(lbl) = label {
                    entry.label = lbl.to_string();
                }
                if file_path.is_some() {
                    entry.file_path = file_path.map(ToString::to_string);
                }
                return active_id;
            }
        }
        let id = self.alloc_doc_id();
        self.docs.push(RomDocumentEntry {
            id: id.clone(),
            label: label.unwrap_or("Primary ROM").to_string(),
            file_path: file_path.map(ToString::to_string),
            memory: None,
            original_memory: None,
            maps: Vec::new(),
            xdf_definitions: None,
            undo: UndoHistory::default(),
            project_commits: Vec::new(),
            savepoints: SavepointManager::default(),
            blind_reviews: Vec::new(),
            generated_definition_draft: None,
            pending_a2l_source: None,
        });
        self.active_id = Some(id.clone());
        id
    }

    pub(crate) fn park_active_into_slot(&mut self, active: ActiveDocSlots<'_>) {
        if let Some(active_id) = self.active_id.as_ref() {
            if let Some(entry) = self.docs.iter_mut().find(|d| &d.id == active_id) {
                entry.memory = active.memory.take();
                entry.original_memory = active.original_memory.take();
                entry.maps = std::mem::take(active.maps);
                entry.xdf_definitions = active.xdf_definitions.take();
                entry.undo = std::mem::take(active.undo);
                entry.project_commits = std::mem::take(active.project_commits);
                entry.savepoints = std::mem::take(active.savepoints);
                entry.blind_reviews = std::mem::take(active.blind_reviews);
                entry.generated_definition_draft = active.generated_definition_draft.take();
                entry.pending_a2l_source = active.pending_a2l_source.take();
            }
        }
    }

    pub(crate) fn activate_slot(&mut self, idx: usize, active: ActiveDocSlots<'_>) -> String {
        let entry = &mut self.docs[idx];
        let id = entry.id.clone();
        *active.memory = entry.memory.take();
        *active.original_memory = entry.original_memory.take();
        *active.maps = std::mem::take(&mut entry.maps);
        *active.xdf_definitions = entry.xdf_definitions.take();
        *active.undo = std::mem::take(&mut entry.undo);
        *active.project_commits = std::mem::take(&mut entry.project_commits);
        *active.savepoints = std::mem::take(&mut entry.savepoints);
        *active.blind_reviews = std::mem::take(&mut entry.blind_reviews);
        *active.generated_definition_draft = entry.generated_definition_draft.take();
        *active.pending_a2l_source = entry.pending_a2l_source.take();
        self.active_id = Some(id.clone());
        id
    }

    pub(crate) fn clear_active_slots(active: ActiveDocSlots<'_>) {
        *active.memory = None;
        *active.original_memory = None;
        active.maps.clear();
        *active.xdf_definitions = None;
        active.undo.clear();
        active.project_commits.clear();
        active.savepoints.clear_all();
        active.blind_reviews.clear();
        *active.generated_definition_draft = None;
        *active.pending_a2l_source = None;
    }
}


#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RomDeltaCluster {
    pub start: usize,
    pub end: usize,
    pub changed_bytes: usize,
    pub first_old: u8,
    pub first_new: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct RomDeltaLedgerSummary {
    pub total_changed_bytes: usize,
    pub total_cluster_count: usize,
    pub clusters: Vec<RomDeltaCluster>,
    pub truncated: bool,
}


#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MapCouplingModeInput {
    Absolute,
    Delta,
    Percent,
}

impl From<MapCouplingModeInput> for MapCouplingMode {
    fn from(val: MapCouplingModeInput) -> Self {
        match val {
            MapCouplingModeInput::Absolute => MapCouplingMode::AbsoluteSync,
            MapCouplingModeInput::Delta => MapCouplingMode::IdenticalDelta,
            MapCouplingModeInput::Percent => MapCouplingMode::PercentageDelta,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoupledSlaveInput {
    pub map_def: MapDef,
    pub mode: MapCouplingModeInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RomExportPreflightReport {
    pub rom_size: usize,
    pub modified_byte_count: usize,
    pub modified_cluster_count: usize,
    pub detected_checksum_families: Vec<String>,
    pub all_checksums_valid: bool,
    pub coverage: String,
    pub flasher_may_be_required: bool,
    pub warnings: Vec<String>,
}
