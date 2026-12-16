use crate::datalog_manager::DatalogManager;
use crate::telemetry_manager::TelemetryManager;
use kivi_core::memory_map::MemoryMap;
use kivi_core::undo_history::UndoHistory;
use kivi_defs::model::MapDef;
use kivi_scanner::blind_v3::BlindCandidateReviewRecord;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};

pub const MAX_FILE_READ_BYTES: u64 = kivi_core::ingest::MAX_BINARY_SIZE as u64;

/// Acquire a mutex or surface an explicit error if a prior panic poisoned it.
pub fn lock_or_err<'a, T>(mutex: &'a Mutex<T>, name: &str) -> Result<MutexGuard<'a, T>, String> {
    mutex.lock().map_err(|_| {
        format!("Internal state lock '{name}' was poisoned after a previous error")
    })
}

fn is_unc_network_path(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with(r"\\?\unc\") {
        return true;
    }
    raw.starts_with(r"\\") && !lower.starts_with(r"\\?\")
}

fn is_protected_os_system_path(canon: &std::path::Path, for_write: bool) -> bool {
    let s = canon.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    let stripped = s.strip_prefix("//?/").unwrap_or(s.as_str());
    let without_drive = if stripped.len() >= 2
        && stripped.as_bytes()[0].is_ascii_alphabetic()
        && stripped.as_bytes()[1] == b':'
    {
        &stripped[2..]
    } else {
        stripped
    };

    const ALWAYS_SENSITIVE: &[&str] = &[
        "/proc",
        "/sys",
        "/dev",
        "/etc",
        "/private/etc",
        "/windows/system32",
        "/windows/syswow64",
        "/windows/system",
        "/windows/winsxs",
    ];
    for prefix in ALWAYS_SENSITIVE {
        if without_drive == *prefix || without_drive.starts_with(&format!("{prefix}/")) {
            return true;
        }
    }
    if for_write {
        const WRITE_PROTECTED: &[&str] = &[
            "/usr",
            "/bin",
            "/sbin",
            "/system",
            "/program files",
            "/program files (x86)",
        ];
        for prefix in WRITE_PROTECTED {
            if without_drive == *prefix || without_drive.starts_with(&format!("{prefix}/")) {
                return true;
            }
        }
        if without_drive == "/windows"
            || (without_drive.starts_with("/windows/") && !without_drive.starts_with("/windows/temp/"))
        {
            return true;
        }
    }
    false
}

/// Validates an untrusted user/IPC file path for reading (no traversal, UNC, device/system files).
pub fn validate_safe_user_read_path(
    raw: &str,
    allowed_roots: Option<&[std::path::PathBuf]>,
) -> Result<std::path::PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Empty or invalid file path".to_string());
    }
    if is_unc_network_path(trimmed) {
        return Err(format!("Blocked UNC network path '{trimmed}'"));
    }
    let candidate = std::path::Path::new(trimmed);
    for comp in candidate.components() {
        if matches!(comp, std::path::Component::ParentDir) {
            return Err(format!("Blocked path traversal segment in '{trimmed}'"));
        }
    }
    let canon = std::fs::canonicalize(candidate)
        .map_err(|e| format!("Failed to resolve path '{trimmed}': {e}"))?;
    if !canon.is_file() {
        return Err(format!("Path '{trimmed}' is not a regular file"));
    }
    if is_protected_os_system_path(&canon, false) {
        return Err(format!("Blocked access to protected OS path '{trimmed}'"));
    }
    if let Some(roots) = allowed_roots {
        let ok = roots.iter().any(|r| {
            std::fs::canonicalize(r)
                .map(|cr| canon.starts_with(cr))
                .unwrap_or(false)
        });
        if !ok {
            return Err(format!(
                "Blocked path traversal outside allowed directories: '{trimmed}'"
            ));
        }
    }
    Ok(canon)
}

/// Validates an untrusted user/IPC destination path for writing.
pub fn validate_safe_user_write_path(raw: &str) -> Result<std::path::PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Empty or invalid output file path".to_string());
    }
    if is_unc_network_path(trimmed) {
        return Err(format!("Blocked UNC output path '{trimmed}'"));
    }
    let candidate = std::path::Path::new(trimmed);
    for comp in candidate.components() {
        if matches!(comp, std::path::Component::ParentDir) {
            return Err(format!("Blocked path traversal segment in '{trimmed}'"));
        }
    }
    if let Ok(meta) = std::fs::symlink_metadata(candidate) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(format!(
                "Refusing to write to symlink or non-regular destination '{trimmed}'"
            ));
        }
        let canon = std::fs::canonicalize(candidate)
            .map_err(|e| format!("Failed to resolve output path '{trimmed}': {e}"))?;
        if is_protected_os_system_path(&canon, true) {
            return Err(format!("Blocked write to protected OS location '{trimmed}'"));
        }
        return Ok(canon);
    }

    let parent = match candidate.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => std::path::Path::new("."),
    };
    let canon_parent = std::fs::canonicalize(parent)
        .map_err(|e| format!("Output parent directory does not exist for '{trimmed}': {e}"))?;
    if is_protected_os_system_path(&canon_parent, true) {
        return Err(format!("Blocked write to protected OS location '{trimmed}'"));
    }
    let file_name = candidate
        .file_name()
        .ok_or_else(|| format!("Output path '{trimmed}' has no file name"))?;
    Ok(canon_parent.join(file_name))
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PendingA2lImport {
    pub source_text: String,
    #[serde(default)]
    pub base_offset: Option<u32>,
    pub source_id: String,
    pub source_name: String,
    #[serde(default)]
    pub source_sha256: Option<String>,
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
    pub generated_definition_draft:
        Mutex<Option<kivi_scanner::definition_generator::KiviNativeDefinitionDocument>>,
    pub pending_a2l_source: Mutex<Option<PendingA2lImport>>,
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
    pub scan_generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pub analysis_pool: std::sync::Arc<crate::worker_pool::BoundedWorkerPool>,
    pub rom_snapshot_cache: Mutex<Option<(u64, std::sync::Arc<[u8]>)>>,
    pub external_plugin_allowlist: Mutex<std::collections::HashSet<std::path::PathBuf>>,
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

    pub fn invalidate_rom_snapshot_cache(&self) {
        if let Ok(mut guard) = self.rom_snapshot_cache.lock() {
            *guard = None;
        }
    }

    /// Returns a shared immutable snapshot of the active ROM bytes for `rom_revision`,
    /// reusing cached `Arc<[u8]>` memory across repeated read-only scans at zero clone cost.
    pub fn shared_rom_snapshot(&self) -> Result<(std::sync::Arc<[u8]>, u64), String> {
        let mem_guard = lock_or_err(&self.memory, "memory")?;
        let mem = mem_guard
            .as_ref()
            .ok_or_else(|| "No binary loaded".to_string())?;
        let rev = self.revisions().rom_revision;
        let mut cache = lock_or_err(&self.rom_snapshot_cache, "rom_snapshot_cache")?;
        if let Some((cached_rev, cached_bytes)) = cache.as_ref() {
            if *cached_rev == rev && cached_bytes.len() == mem.len() {
                return Ok((std::sync::Arc::clone(cached_bytes), rev));
            }
        }
        let shared = mem.shared_flat_arc();
        *cache = Some((rev, std::sync::Arc::clone(&shared)));
        Ok((shared, rev))
    }

    pub fn bump_rom(&self) -> WorkspaceRevisions {
        use std::sync::atomic::Ordering;
        self.invalidate_rom_snapshot_cache();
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
        self.invalidate_rom_snapshot_cache();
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
            generated_definition_draft: Mutex::new(None),
            pending_a2l_source: Mutex::new(None),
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
            scan_generation: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            analysis_pool: std::sync::Arc::new(crate::worker_pool::BoundedWorkerPool::default()),
            rom_snapshot_cache: Mutex::new(None),
            external_plugin_allowlist: Mutex::new(std::collections::HashSet::new()),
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

#[cfg(test)]
mod snapshot_cache_tests {
    use super::*;

    #[test]
    fn shared_rom_snapshot_reuses_arc_and_clears_on_rom_bump() {
        let state = AppState::default();
        assert!(state.shared_rom_snapshot().is_err());

        {
            let mut g = lock_or_err(&state.memory, "memory").expect("lock memory");
            *g = Some(MemoryMap::new(vec![0x42u8; 4096]));
        }

        let (snap1, rev1) = state.shared_rom_snapshot().expect("first snapshot");
        let (snap2, rev2) = state.shared_rom_snapshot().expect("second snapshot");
        assert_eq!(rev1, rev2);
        assert!(std::sync::Arc::ptr_eq(&snap1, &snap2));

        {
            let mut g = lock_or_err(&state.memory, "memory").expect("lock memory");
            g.as_mut()
                .expect("loaded memory")
                .write_slice_deferred_hash(0, &[0x99])
                .expect("mutate byte");
        }
        state.bump_rom();
        let (snap3, rev3) = state.shared_rom_snapshot().expect("post-bump snapshot");
        assert!(rev3 > rev1);
        assert_eq!(snap3[0], 0x99);
        assert!(!std::sync::Arc::ptr_eq(&snap1, &snap3));
    }
}
