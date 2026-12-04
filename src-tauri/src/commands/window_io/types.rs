use kivi_core::hash::BinaryHashes;
use kivi_core::memory_map::MemoryMap;
use kivi_core::undo_history::{UndoHistory, UndoStatus};
use kivi_defs::model::MapDef;
use kivi_defs::twin_maps::MapCouplingMode;
use kivi_project::delta::Commit;
use kivi_project::savepoints::SavepointManager;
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PatchCommitOutcome {
    pub hashes: BinaryHashes,
    pub applied_cells: usize,
    pub changed_bytes: usize,
    pub undo: UndoStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UndoRedoOutcome {
    pub applied: bool,
    pub description: Option<String>,
    pub changed_offsets: Vec<usize>,
    pub hashes: BinaryHashes,
    pub undo: UndoStatus,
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
}

#[derive(Default)]
pub struct RomDocumentStore {
    pub docs: Vec<RomDocumentEntry>,
    pub active_id: Option<String>,
    pub next_seq: usize,
}

impl RomDocumentStore {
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
        });
        self.active_id = Some(id.clone());
        id
    }

    pub(crate) fn park_active_into_slot(
        &mut self,
        memory: &mut Option<MemoryMap>,
        original_memory: &mut Option<MemoryMap>,
        maps: &mut Vec<MapDef>,
        xdf_definitions: &mut Option<kivi_defs::model::Definitions>,
        undo: &mut UndoHistory,
        project_commits: &mut Vec<Commit>,
        savepoints: &mut SavepointManager,
    ) {
        if let Some(active_id) = self.active_id.as_ref() {
            if let Some(entry) = self.docs.iter_mut().find(|d| &d.id == active_id) {
                entry.memory = memory.take();
                entry.original_memory = original_memory.take();
                entry.maps = std::mem::take(maps);
                entry.xdf_definitions = xdf_definitions.take();
                entry.undo = std::mem::take(undo);
                entry.project_commits = std::mem::take(project_commits);
                entry.savepoints = std::mem::take(savepoints);
            }
        }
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
