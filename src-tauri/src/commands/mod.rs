use crate::datalog_manager::DatalogManager;
use crate::telemetry_manager::TelemetryManager;
use kivi_core::memory_map::MemoryMap;
use kivi_core::undo_history::UndoHistory;
use kivi_defs::model::MapDef;
use kivi_scanner::blind_v3::BlindCandidateReviewRecord;
use std::sync::{Mutex, MutexGuard};

pub const MAX_FILE_READ_BYTES: u64 = kivi_core::ingest::MAX_BINARY_SIZE as u64;

/// Acquire a mutex or surface an explicit error if a prior panic poisoned it.
pub fn lock_or_err<'a, T>(mutex: &'a Mutex<T>, name: &str) -> Result<MutexGuard<'a, T>, String> {
    mutex.lock().map_err(|_| {
        format!("Internal state lock '{name}' was poisoned after a previous error")
    })
}

/// Read a regular file with pre-read metadata bounds and a hard `Read::take` cap.
pub fn read_bounded_file_bytes(path: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file =
        std::fs::File::open(path).map_err(|e| format!("Failed to open file {}: {}", path, e))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Failed to inspect file {}: {}", path, e))?;
    if !meta.is_file() {
        return Err(format!("Path {} is not a regular file", path));
    }
    if meta.len() > max_bytes {
        return Err(format!(
            "File {} size ({} bytes) exceeds limit ({} bytes)",
            path,
            meta.len(),
            max_bytes
        ));
    }
    let cap = usize::try_from(meta.len().min(16 * 1024 * 1024)).unwrap_or(0);
    let mut buf = Vec::with_capacity(cap);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed to read file {}: {}", path, e))?;
    if (buf.len() as u64) > max_bytes {
        return Err(format!(
            "File {} exceeds maximum allowed size ({} bytes)",
            path, max_bytes
        ));
    }
    Ok(buf)
}

/// Read a bounded UTF-8 text file safely without unbounded allocation.
pub fn read_bounded_file_string(path: &str, max_bytes: u64) -> Result<String, String> {
    let bytes = read_bounded_file_bytes(path, max_bytes)?;
    String::from_utf8(bytes).map_err(|e| format!("File {} is not valid UTF-8: {}", path, e))
}

/// Write bytes atomically via a same-directory temporary file, `sync_all`, and rename.
pub fn write_file_atomic(path: &str, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    let target = std::path::Path::new(path);
    let parent = match target.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => std::path::Path::new("."),
    };
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("rom.bin");
    let seq = NEXT_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.{}.{}.tmp", std::process::id(), seq));

    let write_res = (|| -> std::io::Result<()> {
        let mut tmp = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        tmp.write_all(bytes)?;
        tmp.sync_all()?;
        drop(tmp);
        #[cfg(windows)]
        {
            let mut last_err: Option<std::io::Error> = None;
            for attempt in 0..4 {
                match std::fs::rename(&tmp_path, target) {
                    Ok(()) => {
                        last_err = None;
                        break;
                    }
                    Err(e)
                        if e.kind() == std::io::ErrorKind::PermissionDenied && attempt < 3 =>
                    {
                        last_err = Some(e);
                        std::thread::sleep(std::time::Duration::from_millis(25));
                    }
                    Err(e) => return Err(e),
                }
            }
            if let Some(e) = last_err {
                return Err(e);
            }
        }
        #[cfg(not(windows))]
        std::fs::rename(&tmp_path, target)?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Failed to write file {}: {}", path, err));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceRevisions {
    pub workspace_revision: u64,
    pub rom_revision: u64,
    pub maps_revision: u64,
}

pub struct AppState {
    pub memory: Mutex<Option<MemoryMap>>,
    pub original_memory: Mutex<Option<MemoryMap>>,
    pub maps: Mutex<Vec<MapDef>>,
    pub xdf_definitions: Mutex<Option<kivi_defs::model::Definitions>>,
    pub undo: Mutex<UndoHistory>,
    pub project_commits: Mutex<Vec<kivi_project::delta::Commit>>,
    pub savepoints: Mutex<kivi_project::savepoints::SavepointManager>,
    pub blind_reviews: Mutex<Vec<BlindCandidateReviewRecord>>,
    pub documents: Mutex<window_io::RomDocumentStore>,
    pub ui_session_cache: Mutex<crate::workspace_session::WorkspaceUiSessionSnapshot>,
    pub session_disk_lock: Mutex<()>,
    pub session_save_seq: std::sync::atomic::AtomicU64,
    pub session_written_seq: std::sync::atomic::AtomicU64,
    pub session_hydrated: std::sync::atomic::AtomicBool,
    pub telemetry: TelemetryManager,
    pub datalog: DatalogManager,
    pub workspace_revision: std::sync::atomic::AtomicU64,
    pub rom_revision: std::sync::atomic::AtomicU64,
    pub maps_revision: std::sync::atomic::AtomicU64,
    pub scan_generation: std::sync::atomic::AtomicU64,
}

impl AppState {
    pub fn revisions(&self) -> WorkspaceRevisions {
        use std::sync::atomic::Ordering;
        WorkspaceRevisions {
            workspace_revision: self.workspace_revision.load(Ordering::SeqCst),
            rom_revision: self.rom_revision.load(Ordering::SeqCst),
            maps_revision: self.maps_revision.load(Ordering::SeqCst),
        }
    }

    pub fn begin_scan_generation(&self) -> u64 {
        use std::sync::atomic::Ordering;
        self.scan_generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn cancel_active_scans(&self) -> u64 {
        use std::sync::atomic::Ordering;
        self.scan_generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current_scan_generation(&self) -> u64 {
        use std::sync::atomic::Ordering;
        self.scan_generation.load(Ordering::SeqCst)
    }

    pub fn bump_rom(&self) -> WorkspaceRevisions {
        use std::sync::atomic::Ordering;
        self.scan_generation.fetch_add(1, Ordering::SeqCst);
        let rom_revision = self.rom_revision.fetch_add(1, Ordering::SeqCst) + 1;
        let workspace_revision = self.workspace_revision.fetch_add(1, Ordering::SeqCst) + 1;
        WorkspaceRevisions {
            workspace_revision,
            rom_revision,
            maps_revision: self.maps_revision.load(Ordering::SeqCst),
        }
    }

    pub fn bump_maps(&self) -> WorkspaceRevisions {
        use std::sync::atomic::Ordering;
        let maps_revision = self.maps_revision.fetch_add(1, Ordering::SeqCst) + 1;
        let workspace_revision = self.workspace_revision.fetch_add(1, Ordering::SeqCst) + 1;
        WorkspaceRevisions {
            workspace_revision,
            rom_revision: self.rom_revision.load(Ordering::SeqCst),
            maps_revision,
        }
    }

    pub fn bump_both(&self) -> WorkspaceRevisions {
        use std::sync::atomic::Ordering;
        self.scan_generation.fetch_add(1, Ordering::SeqCst);
        let rom_revision = self.rom_revision.fetch_add(1, Ordering::SeqCst) + 1;
        let maps_revision = self.maps_revision.fetch_add(1, Ordering::SeqCst) + 1;
        let workspace_revision = self.workspace_revision.fetch_add(1, Ordering::SeqCst) + 1;
        WorkspaceRevisions {
            workspace_revision,
            rom_revision,
            maps_revision,
        }
    }
}

#[tauri::command]
pub fn get_workspace_revisions_cmd(state: tauri::State<'_, AppState>) -> WorkspaceRevisions {
    state.revisions()
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            memory: Mutex::new(None),
            original_memory: Mutex::new(None),
            maps: Mutex::new(Vec::new()),
            xdf_definitions: Mutex::new(None),
            undo: Mutex::new(UndoHistory::default()),
            project_commits: Mutex::new(Vec::new()),
            savepoints: Mutex::new(kivi_project::savepoints::SavepointManager::default()),
            blind_reviews: Mutex::new(Vec::new()),
            documents: Mutex::new(window_io::RomDocumentStore::default()),
            ui_session_cache: Mutex::new(crate::workspace_session::WorkspaceUiSessionSnapshot::default()),
            session_disk_lock: Mutex::new(()),
            session_save_seq: std::sync::atomic::AtomicU64::new(0),
            session_written_seq: std::sync::atomic::AtomicU64::new(0),
            session_hydrated: std::sync::atomic::AtomicBool::new(false),
            telemetry: TelemetryManager::default(),
            datalog: DatalogManager::default(),
            workspace_revision: std::sync::atomic::AtomicU64::new(0),
            rom_revision: std::sync::atomic::AtomicU64::new(0),
            maps_revision: std::sync::atomic::AtomicU64::new(0),
            scan_generation: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

pub mod analysis;
pub mod definitions;
pub mod ecu_tools;
pub mod external_dll;
pub mod formats;
pub mod project;
pub mod rom;
pub mod scanner;
pub mod scanner_v3;
pub mod smart_import;
pub mod smart_import_xdf;
pub mod telemetry;
pub mod window_io;

pub use analysis::*;
pub use definitions::*;
pub use ecu_tools::*;
pub use external_dll::*;
pub use formats::*;
pub use project::*;
pub use rom::*;
pub use scanner::*;
pub use scanner_v3::*;
pub use smart_import::*;
pub use smart_import_xdf::*;
pub use telemetry::*;
pub use window_io::*;
