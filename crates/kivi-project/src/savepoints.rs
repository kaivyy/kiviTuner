use kivi_core::hash::compute_hashes;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAX_SAVEPOINTS: usize = 64;
pub const MAX_SAVEPOINTS_BYTES: usize = 64 * 1024 * 1024;

fn default_max_savepoints() -> usize {
    MAX_SAVEPOINTS
}

fn default_max_savepoints_bytes() -> usize {
    MAX_SAVEPOINTS_BYTES
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavepointMeta {
    pub id: String,
    pub label: String,
    pub rom_sha256: String,
    pub created_at_ms: u64,
    pub byte_len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavepointRecord {
    pub id: String,
    pub label: String,
    pub rom_sha256: String,
    pub created_at_ms: u64,
    pub byte_len: usize,
    pub rom_bytes: Vec<u8>,
}

impl SavepointRecord {
    pub fn meta(&self) -> SavepointMeta {
        SavepointMeta {
            id: self.id.clone(),
            label: self.label.clone(),
            rom_sha256: self.rom_sha256.clone(),
            created_at_ms: self.created_at_ms,
            byte_len: self.byte_len,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapAnnotation {
    pub map_id: String,
    pub author: String,
    pub note: String,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavepointManager {
    next_seq: u64,
    savepoints: Vec<SavepointRecord>,
    annotations: BTreeMap<String, MapAnnotation>,
    #[serde(default = "default_max_savepoints")]
    max_entries: usize,
    #[serde(default = "default_max_savepoints_bytes")]
    max_bytes: usize,
}

impl Default for SavepointManager {
    fn default() -> Self {
        Self::with_limits(MAX_SAVEPOINTS, MAX_SAVEPOINTS_BYTES)
    }
}

impl SavepointManager {
    pub fn with_limits(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            next_seq: 0,
            savepoints: Vec::new(),
            annotations: BTreeMap::new(),
            max_entries: max_entries.max(1),
            max_bytes: max_bytes.max(1),
        }
    }

    fn enforce_budget(&mut self) {
        let max_entries = if self.max_entries == 0 {
            MAX_SAVEPOINTS
        } else {
            self.max_entries
        };
        let max_bytes = if self.max_bytes == 0 {
            MAX_SAVEPOINTS_BYTES
        } else {
            self.max_bytes
        };
        if self.savepoints.len() > max_entries {
            let drain_count = self.savepoints.len() - max_entries;
            self.savepoints.drain(..drain_count);
        }
        let mut total_bytes: usize = self.savepoints.iter().map(|s| s.rom_bytes.len()).sum();
        while self.savepoints.len() > 1 && total_bytes > max_bytes {
            let removed = self.savepoints.remove(0);
            total_bytes = total_bytes.saturating_sub(removed.rom_bytes.len());
        }
    }

    pub fn create_savepoint(
        &mut self,
        label: &str,
        rom: &[u8],
        created_at_ms: u64,
    ) -> SavepointMeta {
        self.next_seq = self.next_seq.saturating_add(1);
        let id = format!("sp-{}", self.next_seq);
        let rom_sha256 = compute_hashes(rom).sha256;
        let clean_label = if label.trim().is_empty() {
            format!("Savepoint {}", self.next_seq)
        } else {
            label.trim().to_string()
        };
        let record = SavepointRecord {
            id,
            label: clean_label,
            rom_sha256,
            created_at_ms,
            byte_len: rom.len(),
            rom_bytes: rom.to_vec(),
        };
        let meta = record.meta();
        self.savepoints.push(record);
        self.enforce_budget();
        meta
    }

    pub fn list_savepoints(&self) -> Vec<SavepointMeta> {
        self.savepoints.iter().map(SavepointRecord::meta).collect()
    }

    pub fn restore_savepoint(&self, id: &str) -> Result<Vec<u8>, String> {
        let rec = self
            .savepoints
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| format!("Savepoint '{id}' not found"))?;
        let actual_sha = compute_hashes(&rec.rom_bytes).sha256;
        if actual_sha != rec.rom_sha256 {
            return Err(format!(
                "Savepoint '{id}' integrity mismatch (expected {}, actual {actual_sha})",
                rec.rom_sha256
            ));
        }
        Ok(rec.rom_bytes.clone())
    }

    pub fn delete_savepoint(&mut self, id: &str) -> bool {
        let before = self.savepoints.len();
        self.savepoints.retain(|s| s.id != id);
        self.savepoints.len() != before
    }

    pub fn clear_savepoints(&mut self) {
        self.savepoints.clear();
    }

    pub fn clear_all(&mut self) {
        self.next_seq = 0;
        self.savepoints.clear();
        self.annotations.clear();
    }

    pub fn set_annotation(
        &mut self,
        map_id: &str,
        author: &str,
        note: &str,
        updated_at_ms: u64,
    ) {
        let id = map_id.trim();
        if id.is_empty() {
            return;
        }
        if note.trim().is_empty() {
            self.annotations.remove(id);
            return;
        }
        self.annotations.insert(
            id.to_string(),
            MapAnnotation {
                map_id: id.to_string(),
                author: if author.trim().is_empty() {
                    "tuner".to_string()
                } else {
                    author.trim().to_string()
                },
                note: note.trim().to_string(),
                updated_at_ms,
            },
        );
    }

    pub fn get_annotation(&self, map_id: &str) -> Option<&MapAnnotation> {
        self.annotations.get(map_id)
    }

    pub fn list_annotations(&self) -> Vec<MapAnnotation> {
        self.annotations.values().cloned().collect()
    }

    pub fn raw_savepoints(&self) -> &[SavepointRecord] {
        &self.savepoints
    }

    pub fn restore_raw(
        &mut self,
        savepoints: Vec<SavepointRecord>,
        annotations: BTreeMap<String, MapAnnotation>,
    ) {
        let max_seq = savepoints
            .iter()
            .filter_map(|sp| sp.id.rsplit('-').next()?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        self.next_seq = max_seq.max(savepoints.len() as u64);
        self.savepoints = savepoints;
        self.annotations = annotations;
        self.enforce_budget();
    }

    pub fn export_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Failed to serialize savepoints: {e}"))
    }

    pub fn import_json(raw: &str) -> Result<Self, String> {
        let mut mgr: Self = serde_json::from_str(raw)
            .map_err(|e| format!("Invalid savepoint bundle JSON: {e}"))?;
        mgr.max_entries = mgr.max_entries.clamp(1, 64);
        mgr.max_bytes = mgr.max_bytes.min(MAX_SAVEPOINTS_BYTES.saturating_mul(2));
        mgr.enforce_budget();
        for rec in &mgr.savepoints {
            let actual = compute_hashes(&rec.rom_bytes).sha256;
            if actual != rec.rom_sha256 {
                return Err(format!(
                    "Savepoint '{}' failed SHA-256 verification on import",
                    rec.id
                ));
            }
        }
        Ok(mgr)
    }
}
