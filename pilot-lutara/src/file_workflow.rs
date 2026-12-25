//! Offline file workflows: format sniffing, bounded BIN loading, safe Save As,
//! lightweight background loading with cancellation, and synthetic dataset generation.
//!
//! Hardware boundary: operates strictly on offline files and isolated synthetic datasets.
//! Source files are never overwritten, and checksums are never auto-repaired for flashing.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use kivi_core::ingest::MAX_BINARY_SIZE;
use kivi_core::memory_map::MemoryMap;

use crate::checksum_engine::extract_xdf_checksums_from_bytes;
use crate::formats_import::{
    import_a2l_from_path, import_csv_defs_from_path, import_damos_from_path,
    import_ecu_ini_from_path, import_ecu_xml_from_path, import_kp_from_path, import_ols_from_path,
    inspect_oem_container_from_path, ContainerSummary, OlsImportOutcome,
};
use crate::hex_srec::{import_hex_or_srec_path, is_valid_hex_or_srec_prefix, FirmwareImage};
use crate::project_bundle::{load_kiviproj_from_path, LoadedKiviProject};
use crate::xdf_import::{load_kivi_json_from_path, load_xdf_from_path, XdfValidationReport};
use kivi_checksum::xdf_checksum::XdfChecksumSpec;
use kivi_defs::model::MapDef;

/// Chunk size used for bounded streaming reads and safe temporary writes (256 KiB).
pub const IO_CHUNK_BYTES: usize = 256 * 1024;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Classified file format for Smart Open and directory browsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SniffedKind {
    Bin,
    FirmwareHex,
    Xdf,
    KiviJson,
    A2l,
    Kp,
    Damos,
    Ols,
    EcuXml,
    EcuIni,
    CsvDefs,
    KiviProj,
    OemContainer(&'static str),
    Unknown,
}

impl SniffedKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bin => "BIN",
            Self::FirmwareHex => "HEX/SREC",
            Self::Xdf => "XDF",
            Self::KiviJson => "JSON",
            Self::A2l => "A2L",
            Self::Kp => "KP",
            Self::Damos => "DAMOS",
            Self::Ols => "OLS",
            Self::EcuXml => "XML",
            Self::EcuIni => "INI",
            Self::CsvDefs => "CSV",
            Self::KiviProj => "KIVIPROJ",
            Self::OemContainer(tag) => tag,
            Self::Unknown => "UNKNOWN",
        }
    }

    pub fn is_supported(self) -> bool {
        !matches!(self, Self::Unknown)
    }
}

/// Content-first and extension-backed format classifier for native Smart Open.
pub fn sniff_format(path: &Path, head: &[u8]) -> SniffedKind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if head.starts_with(&[0x05, 0x22, 0x97, 0x00]) || ext == "xdf" {
        return SniffedKind::Xdf;
    }
    if head.len() >= 15 && &head[4..15] == b"WinOLS File" {
        return SniffedKind::Ols;
    }
    let text_head = std::str::from_utf8(&head[..head.len().min(512)]).unwrap_or("");
    let trimmed = text_head.trim_start_matches('\u{feff}').trim_start();
    if trimmed.starts_with("<XDFFORMAT") || trimmed.contains("<XDFFORMAT") {
        return SniffedKind::Xdf;
    }
    match ext.as_str() {
        "bin" | "rom" | "ori" | "mod" => SniffedKind::Bin,
        "json" => SniffedKind::KiviJson,
        "kiviproj" => SniffedKind::KiviProj,
        "a2l" => SniffedKind::A2l,
        "kp" => SniffedKind::Kp,
        "dam" | "damos" => SniffedKind::Damos,
        "ols" => SniffedKind::Ols,
        "vbf" => SniffedKind::OemContainer("VBF"),
        "frf" => SniffedKind::OemContainer("FRF"),
        "sgo" => SniffedKind::OemContainer("SGO"),
        "odx" => SniffedKind::OemContainer("ODX"),
        "xml" => SniffedKind::EcuXml,
        "ini" => SniffedKind::EcuIni,
        "csv" | "tsv" => SniffedKind::CsvDefs,
        "hex" | "ihex" | "s19" | "s28" | "s37" | "srec" | "mot" => SniffedKind::FirmwareHex,
        _ => {
            if is_valid_hex_or_srec_prefix(head).is_some() {
                SniffedKind::FirmwareHex
            } else if trimmed.starts_with('{') || trimmed.starts_with('[') {
                SniffedKind::KiviJson
            } else if !head.is_empty() {
                SniffedKind::Bin
            } else {
                SniffedKind::Unknown
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileError {
    NotFound(String),
    NotAFile(String),
    EmptyFile,
    TooLarge { size: u64, max: u64 },
    Cancelled,
    Io(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(p) => write!(f, "File not found: {p}"),
            Self::NotAFile(p) => write!(f, "Path is not a regular file: {p}"),
            Self::EmptyFile => write!(f, "File is empty (0 bytes)"),
            Self::TooLarge { size, max } => write!(
                f,
                "File size ({} MiB) exceeds {} MiB safety limit",
                size / (1024 * 1024),
                max / (1024 * 1024)
            ),
            Self::Cancelled => write!(f, "Loading cancelled"),
            Self::Io(msg) => write!(f, "{msg}"),
        }
    }
}

/// Validates file metadata and reads a BIN file in bounded 256 KiB chunks with
/// cooperative cancellation and real byte-progress counters.
pub fn load_bin_from_path(
    path: &Path,
    cancel: &AtomicBool,
    progress: &AtomicU64,
    total: &AtomicU64,
) -> Result<(MemoryMap, PathBuf), FileError> {
    let meta = fs::metadata(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            FileError::NotFound(path.display().to_string())
        } else {
            FileError::Io(e.to_string())
        }
    })?;
    if !meta.is_file() {
        return Err(FileError::NotAFile(path.display().to_string()));
    }
    let size = meta.len();
    if size == 0 {
        return Err(FileError::EmptyFile);
    }
    if size > MAX_BINARY_SIZE as u64 {
        return Err(FileError::TooLarge {
            size,
            max: MAX_BINARY_SIZE as u64,
        });
    }
    total.store(size, Ordering::Relaxed);
    progress.store(0, Ordering::Relaxed);

    let mut file = File::open(path).map_err(|e| FileError::Io(e.to_string()))?;
    let mut bytes = Vec::with_capacity(size as usize);
    let mut chunk = vec![0u8; IO_CHUNK_BYTES];
    let mut read_total = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(FileError::Cancelled);
        }
        let n = file
            .read(&mut chunk)
            .map_err(|e| FileError::Io(e.to_string()))?;
        if n == 0 {
            break;
        }
        read_total = read_total.saturating_add(n as u64);
        if read_total > MAX_BINARY_SIZE as u64 {
            return Err(FileError::TooLarge {
                size: read_total,
                max: MAX_BINARY_SIZE as u64,
            });
        }
        bytes.extend_from_slice(&chunk[..n]);
        progress.store(read_total, Ordering::Relaxed);
    }
    if bytes.is_empty() {
        return Err(FileError::EmptyFile);
    }
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Ok((MemoryMap::new(bytes), canon))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    EmptyPath,
    PathTraversal,
    SymlinkForbidden,
    TargetIsDirectory,
    SourceOverwriteForbidden,
    TargetExists(String),
    ParentMissing(String),
    Io(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPath => write!(f, "Destination path is empty"),
            Self::PathTraversal => write!(f, "Destination path must not contain '..' segments"),
            Self::SymlinkForbidden => write!(f, "Refusing to write through a symlink"),
            Self::TargetIsDirectory => write!(f, "Destination path is a directory"),
            Self::SourceOverwriteForbidden => {
                write!(f, "Cannot overwrite the original immutable source ROM")
            }
            Self::TargetExists(p) => {
                write!(f, "File already exists (enable overwrite to replace): {p}")
            }
            Self::ParentMissing(p) => write!(f, "Parent directory does not exist: {p}"),
            Self::Io(msg) => write!(f, "{msg}"),
        }
    }
}

/// Safely saves offline shadow RAM to a new or explicitly confirmed destination path.
///
/// Safety guarantees (zero `unsafe`):
/// - Rejects empty paths, `..` traversal components, directories, symlinks, and symlinked ancestors.
/// - Refuses overwriting `source_path` or any hard-link alias of it even when `overwrite_existing == true`.
/// - Writes sequentially in 256 KiB chunks to an exclusive sibling temp file (`create_new`), calls `sync_all()`.
/// - Commits via atomic no-clobber `fs::hard_link` + temp unlink when `overwrite_existing == false` (Unix),
///   or re-checked `fs::rename` when `overwrite_existing == true`, plus best-effort parent directory `sync_all()`.
/// - Removes the temporary file cleanly on any failure.
pub fn save_shadow_as(
    shadow: &MemoryMap,
    source_path: Option<&Path>,
    dest: &Path,
    overwrite_existing: bool,
) -> Result<usize, SaveError> {
    if dest.as_os_str().is_empty() {
        return Err(SaveError::EmptyPath);
    }
    if dest.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(SaveError::PathTraversal);
    }
    let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Err(SaveError::ParentMissing(dest.display().to_string()));
    };
    if !parent.is_dir() {
        return Err(SaveError::ParentMissing(parent.display().to_string()));
    }
    // Reject symlinked parent directories at ANY ancestor depth.
    for anc in parent.ancestors() {
        if anc.as_os_str().is_empty() || anc == Path::new("/") {
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(anc) {
            if meta.file_type().is_symlink() {
                return Err(SaveError::SymlinkForbidden);
            }
        }
    }
    let file_name = dest
        .file_name()
        .ok_or(SaveError::EmptyPath)?
        .to_string_lossy()
        .to_string();
    let canon_parent = fs::canonicalize(parent).map_err(|e| SaveError::Io(e.to_string()))?;
    let resolved_dest = canon_parent.join(&file_name);

    let same_file_identity = |a: &Path, b: &Path| -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if let (Ok(ma), Ok(mb)) = (fs::symlink_metadata(a), fs::symlink_metadata(b)) {
                return ma.dev() == mb.dev() && ma.ino() == mb.ino();
            }
        }
        false
    };

    if let Some(src) = source_path {
        let canon_src = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
        if resolved_dest == canon_src || same_file_identity(&resolved_dest, &canon_src) {
            return Err(SaveError::SourceOverwriteForbidden);
        }
    }

    if let Ok(meta) = fs::symlink_metadata(&resolved_dest) {
        if meta.file_type().is_symlink() {
            return Err(SaveError::SymlinkForbidden);
        }
        if meta.is_dir() {
            return Err(SaveError::TargetIsDirectory);
        }
        if !overwrite_existing {
            return Err(SaveError::TargetExists(resolved_dest.display().to_string()));
        }
    }

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = canon_parent.join(format!(".kivituner-tmp-{}-{seq}.part", std::process::id()));
    let total_len = shadow.len();

    let write_res = (|| -> io::Result<()> {
        let mut tmp = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        let mut offset = 0usize;
        while offset < total_len {
            let take = (total_len - offset).min(IO_CHUNK_BYTES);
            let chunk = shadow.read_window_vec(offset, take);
            tmp.write_all(&chunk)?;
            offset += take;
        }
        tmp.flush()?;
        tmp.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io(format!("Temp write failed: {err}")));
    }

    if !overwrite_existing {
        #[cfg(unix)]
        {
            match fs::hard_link(&tmp_path, &resolved_dest) {
                Ok(()) => {
                    let _ = fs::remove_file(&tmp_path);
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(SaveError::TargetExists(resolved_dest.display().to_string()));
                }
                Err(err) => {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(SaveError::Io(format!("No-clobber commit failed: {err}")));
                }
            }
        }
        #[cfg(not(unix))]
        {
            if let Err(err) = fs::rename(&tmp_path, &resolved_dest) {
                let _ = fs::remove_file(&tmp_path);
                return Err(SaveError::Io(format!("Rename commit failed: {err}")));
            }
        }
    } else {
        if let Some(src) = source_path {
            let canon_src = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
            if same_file_identity(&resolved_dest, &canon_src) {
                let _ = fs::remove_file(&tmp_path);
                return Err(SaveError::SourceOverwriteForbidden);
            }
        }
        if let Ok(meta) = fs::symlink_metadata(&resolved_dest) {
            if meta.file_type().is_symlink() {
                let _ = fs::remove_file(&tmp_path);
                return Err(SaveError::SymlinkForbidden);
            }
            if meta.is_dir() {
                let _ = fs::remove_file(&tmp_path);
                return Err(SaveError::TargetIsDirectory);
            }
        }
        if let Err(err) = fs::rename(&tmp_path, &resolved_dest) {
            let _ = fs::remove_file(&tmp_path);
            return Err(SaveError::Io(format!("Rename commit failed: {err}")));
        }
    }
    #[cfg(unix)]
    if let Ok(dir) = File::open(&canon_parent) {
        let _ = dir.sync_all();
    }
    Ok(total_len)
}

pub(crate) fn write_bytes_atomic(
    bytes: &[u8],
    source_path: Option<&Path>,
    dest: &Path,
    overwrite_existing: bool,
) -> Result<usize, SaveError> {
    let mem = MemoryMap::new(bytes.to_vec());
    save_shadow_as(&mem, source_path, dest, overwrite_existing)
}

/// Completed payload delivered by [`AsyncFileLoader`].
pub enum LoadPayload {
    Bin {
        name: String,
        path: PathBuf,
        rom: MemoryMap,
    },
    Defs {
        path: PathBuf,
        defs: Vec<MapDef>,
        report: XdfValidationReport,
        xdf_checksums: Vec<XdfChecksumSpec>,
    },
    Ols {
        path: PathBuf,
        outcome: OlsImportOutcome,
    },
    KiviProj {
        path: PathBuf,
        project: LoadedKiviProject,
    },
    Firmware {
        path: PathBuf,
        image: FirmwareImage,
    },
    Container {
        summary: ContainerSummary,
    },
}

/// Offline import flavor handled on the single bounded background loader thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefImportKind {
    Xdf,
    KiviJson,
    A2l,
    Kp,
    Damos,
    EcuXml,
    EcuIni,
    CsvDefs,
}

pub struct LoadOutcome {
    pub job_id: u64,
    pub result: Result<LoadPayload, String>,
}

enum PathJobKind {
    Ols,
    KiviProj,
    Firmware,
    Container,
}

enum WorkerCmd {
    LoadBin {
        job_id: u64,
        path: PathBuf,
        cancel: Arc<AtomicBool>,
        progress: Arc<AtomicU64>,
        total: Arc<AtomicU64>,
        reply: Sender<LoadOutcome>,
    },
    LoadDefs {
        job_id: u64,
        path: PathBuf,
        rom_bytes: Vec<u8>,
        kind: DefImportKind,
        cancel: Arc<AtomicBool>,
        progress: Arc<AtomicU64>,
        total: Arc<AtomicU64>,
        reply: Sender<LoadOutcome>,
    },
    LoadPath {
        job_id: u64,
        path: PathBuf,
        kind: PathJobKind,
        cancel: Arc<AtomicBool>,
        progress: Arc<AtomicU64>,
        total: Arc<AtomicU64>,
        reply: Sender<LoadOutcome>,
    },
    Shutdown,
}

fn execute_def_import(
    path: PathBuf,
    rom_bytes: &[u8],
    kind: DefImportKind,
) -> Result<LoadPayload, String> {
    let (defs, report, xdf_checksums) = match kind {
        DefImportKind::KiviJson => {
            let (d, r) = load_kivi_json_from_path(&path, rom_bytes)?;
            (d, r, Vec::new())
        }
        DefImportKind::Xdf => {
            let specs = fs::read(&path)
                .map(|b| extract_xdf_checksums_from_bytes(&b))
                .unwrap_or_default();
            let (d, r) = load_xdf_from_path(&path, rom_bytes)?;
            (d, r, specs)
        }
        DefImportKind::A2l => {
            let (d, r) = import_a2l_from_path(&path, rom_bytes)?;
            (d, r, Vec::new())
        }
        DefImportKind::Kp => {
            let (d, r) = import_kp_from_path(&path, rom_bytes)?;
            (d, r, Vec::new())
        }
        DefImportKind::Damos => {
            let (d, r) = import_damos_from_path(&path, rom_bytes)?;
            (d, r, Vec::new())
        }
        DefImportKind::EcuXml => {
            let (d, r) = import_ecu_xml_from_path(&path, rom_bytes)?;
            (d, r, Vec::new())
        }
        DefImportKind::EcuIni => {
            let (d, r) = import_ecu_ini_from_path(&path, rom_bytes)?;
            (d, r, Vec::new())
        }
        DefImportKind::CsvDefs => {
            let (d, r) = import_csv_defs_from_path(&path, rom_bytes)?;
            (d, r, Vec::new())
        }
    };
    Ok(LoadPayload::Defs {
        path,
        defs,
        report,
        xdf_checksums,
    })
}

/// Bounded single-worker background loader using one reusable `std::thread`
/// (zero async runtime bloat, zero unbounded detached worker threads).
/// Cancelling or starting a new job invalidates stale completions via `active_job_id`.
pub struct AsyncFileLoader {
    active_job_id: u64,
    cancel: Arc<AtomicBool>,
    progress_bytes: Arc<AtomicU64>,
    total_bytes: Arc<AtomicU64>,
    active_label: Option<String>,
    cmd_tx: Option<Sender<WorkerCmd>>,
    worker: Option<JoinHandle<()>>,
    rx: Option<Receiver<LoadOutcome>>,
    spawn_count: usize,
}

impl Default for AsyncFileLoader {
    fn default() -> Self {
        Self {
            active_job_id: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            progress_bytes: Arc::new(AtomicU64::new(0)),
            total_bytes: Arc::new(AtomicU64::new(0)),
            active_label: None,
            cmd_tx: None,
            worker: None,
            rx: None,
            spawn_count: 0,
        }
    }
}

impl Drop for AsyncFileLoader {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(tx) = self.cmd_tx.take() {
            let _ = tx.send(WorkerCmd::Shutdown);
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl AsyncFileLoader {
    fn ensure_worker(&mut self) -> &Sender<WorkerCmd> {
        if self.cmd_tx.is_none() {
            let (tx, rx) = mpsc::channel::<WorkerCmd>();
            let handle = thread::spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        WorkerCmd::LoadBin {
                            job_id,
                            path,
                            cancel,
                            progress,
                            total,
                            reply,
                        } => {
                            let result = load_bin_from_path(&path, &cancel, &progress, &total)
                                .map(|(rom, canon)| LoadPayload::Bin {
                                    name: canon
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_else(|| "loaded.bin".to_owned()),
                                    path: canon,
                                    rom,
                                })
                                .map_err(|e| e.to_string());
                            let _ = reply.send(LoadOutcome { job_id, result });
                        }
                        WorkerCmd::LoadDefs {
                            job_id,
                            path,
                            rom_bytes,
                            kind,
                            cancel,
                            progress,
                            total,
                            reply,
                        } => {
                            total.store(1, Ordering::Relaxed);
                            let result = if cancel.load(Ordering::Relaxed) {
                                Err("Loading cancelled".to_owned())
                            } else {
                                execute_def_import(path, &rom_bytes, kind)
                            };
                            progress.store(1, Ordering::Relaxed);
                            let _ = reply.send(LoadOutcome { job_id, result });
                        }
                        WorkerCmd::LoadPath {
                            job_id,
                            path,
                            kind,
                            cancel,
                            progress,
                            total,
                            reply,
                        } => {
                            total.store(1, Ordering::Relaxed);
                            let result = if cancel.load(Ordering::Relaxed) {
                                Err("Loading cancelled".to_owned())
                            } else {
                                match kind {
                                    PathJobKind::Ols => import_ols_from_path(&path)
                                        .map(|outcome| LoadPayload::Ols { path, outcome }),
                                    PathJobKind::KiviProj => load_kiviproj_from_path(&path)
                                        .map(|project| LoadPayload::KiviProj { path, project }),
                                    PathJobKind::Firmware => import_hex_or_srec_path(&path)
                                        .map(|image| LoadPayload::Firmware { path, image }),
                                    PathJobKind::Container => {
                                        inspect_oem_container_from_path(&path)
                                            .map(|summary| LoadPayload::Container { summary })
                                    }
                                }
                            };
                            progress.store(1, Ordering::Relaxed);
                            let _ = reply.send(LoadOutcome { job_id, result });
                        }
                        WorkerCmd::Shutdown => break,
                    }
                }
            });
            self.cmd_tx = Some(tx);
            self.worker = Some(handle);
            self.spawn_count = self.spawn_count.saturating_add(1);
        }
        self.cmd_tx.as_ref().expect("worker initialized")
    }

    #[cfg(test)]
    pub fn worker_spawn_count(&self) -> usize {
        self.spawn_count
    }

    pub fn is_loading(&self) -> bool {
        self.rx.is_some()
    }

    pub fn progress(&self) -> (u64, u64, Option<&str>) {
        (
            self.progress_bytes.load(Ordering::Relaxed),
            self.total_bytes.load(Ordering::Relaxed),
            self.active_label.as_deref(),
        )
    }

    pub fn cancel(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.active_job_id = self.active_job_id.wrapping_add(1);
        self.rx = None;
        self.active_label = None;
    }

    pub fn start_load_bin(&mut self, path: PathBuf) -> u64 {
        self.cancel();
        let job_id = self.active_job_id.wrapping_add(1);
        self.active_job_id = job_id;
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU64::new(0));
        let total = Arc::new(AtomicU64::new(0));
        self.cancel = Arc::clone(&cancel);
        self.progress_bytes = Arc::clone(&progress);
        self.total_bytes = Arc::clone(&total);
        self.active_label = Some(
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string()),
        );
        let (reply, rx) = mpsc::channel();
        self.rx = Some(rx);
        let tx = self.ensure_worker();
        let _ = tx.send(WorkerCmd::LoadBin {
            job_id,
            path,
            cancel,
            progress,
            total,
            reply,
        });
        job_id
    }

    pub fn start_load_defs(&mut self, path: PathBuf, rom_bytes: Vec<u8>, is_json: bool) -> u64 {
        let kind = if is_json {
            DefImportKind::KiviJson
        } else {
            DefImportKind::Xdf
        };
        self.start_load_defs_kind(path, rom_bytes, kind)
    }

    pub fn start_load_defs_kind(
        &mut self,
        path: PathBuf,
        rom_bytes: Vec<u8>,
        kind: DefImportKind,
    ) -> u64 {
        self.cancel();
        let job_id = self.active_job_id.wrapping_add(1);
        self.active_job_id = job_id;
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU64::new(0));
        let total = Arc::new(AtomicU64::new(1));
        self.cancel = Arc::clone(&cancel);
        self.progress_bytes = Arc::clone(&progress);
        self.total_bytes = Arc::clone(&total);
        self.active_label = Some(
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string()),
        );
        let (reply, rx) = mpsc::channel();
        self.rx = Some(rx);
        let tx = self.ensure_worker();
        let _ = tx.send(WorkerCmd::LoadDefs {
            job_id,
            path,
            rom_bytes,
            kind,
            cancel,
            progress,
            total,
            reply,
        });
        job_id
    }

    pub fn start_load_ols(&mut self, path: PathBuf) -> u64 {
        self.start_path_job(path, PathJobKind::Ols)
    }

    pub fn start_load_kiviproj(&mut self, path: PathBuf) -> u64 {
        self.start_path_job(path, PathJobKind::KiviProj)
    }

    pub fn start_load_firmware(&mut self, path: PathBuf) -> u64 {
        self.start_path_job(path, PathJobKind::Firmware)
    }

    pub fn start_inspect_container(&mut self, path: PathBuf) -> u64 {
        self.start_path_job(path, PathJobKind::Container)
    }

    fn start_path_job(&mut self, path: PathBuf, kind: PathJobKind) -> u64 {
        self.cancel();
        let job_id = self.active_job_id.wrapping_add(1);
        self.active_job_id = job_id;
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU64::new(0));
        let total = Arc::new(AtomicU64::new(1));
        self.cancel = Arc::clone(&cancel);
        self.progress_bytes = Arc::clone(&progress);
        self.total_bytes = Arc::clone(&total);
        self.active_label = Some(
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string()),
        );
        let (reply, rx) = mpsc::channel();
        self.rx = Some(rx);
        let tx = self.ensure_worker();
        let _ = tx.send(WorkerCmd::LoadPath {
            job_id,
            path,
            kind,
            cancel,
            progress,
            total,
            reply,
        });
        job_id
    }

    /// Non-blocking poll discarding any stale job outcome automatically.
    pub fn poll(&mut self) -> Option<Result<LoadPayload, String>> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(outcome) => {
                self.rx = None;
                self.active_label = None;
                if outcome.job_id == self.active_job_id {
                    Some(outcome.result)
                } else {
                    None
                }
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.rx = None;
                self.active_label = None;
                Some(Err("Background loader disconnected unexpectedly".to_owned()))
            }
        }
    }
}

/// Entry shown in the native built-in directory browser inside Smart Open.
#[derive(Clone, Debug)]
pub struct BrowserEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub kind: SniffedKind,
}

/// Lists sorted entries inside `dir` (directories first, then supported calibration files).
pub fn list_directory_entries(dir: &Path, limit: usize) -> Result<Vec<BrowserEntry>, String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("Cannot read '{}': {e}", dir.display()))?;
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            dirs.push(BrowserEntry {
                path,
                name,
                is_dir: true,
                size_bytes: 0,
                kind: SniffedKind::Unknown,
            });
        } else if meta.is_file() {
            let mut head = [0u8; 256];
            let read_n = File::open(&path)
                .and_then(|mut f| f.read(&mut head))
                .unwrap_or(0);
            let kind = sniff_format(&path, &head[..read_n]);
            files.push(BrowserEntry {
                path,
                name,
                is_dir: false,
                size_bytes: meta.len(),
                kind,
            });
        }
    }
    dirs.sort_by_key(|a| a.name.to_lowercase());
    files.sort_by(|a, b| {
        b.kind
            .is_supported()
            .cmp(&a.kind.is_supported())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    dirs.extend(files);
    dirs.truncate(limit);
    Ok(dirs)
}

/// Builds a clearly labeled deterministic synthetic ROM + XDF XML for large-dataset
/// benchmarking and stress testing (never disguised as real ECU calibration data).
pub fn build_synthetic_rom_and_xdf(rom_bytes: usize, map_count: usize) -> (Vec<u8>, String) {
    let mut rom = vec![0u8; rom_bytes];
    for (i, b) in rom.iter_mut().enumerate() {
        *b = ((i.wrapping_mul(37) ^ (i >> 8).wrapping_mul(13)) & 0xFF) as u8;
    }
    let cats = [
        "Fuel",
        "Ignition",
        "Boost",
        "Torque",
        "Limiters",
        "Idle",
        "Thermal",
        "Diagnostics",
    ];
    let mut xml = String::with_capacity(map_count * 260 + 256);
    xml.push_str("<XDFFORMAT version=\"1.60\">\n  <XDFHEADER><deftitle>SYNTHETIC BENCH</deftitle></XDFHEADER>\n");
    let usable = rom_bytes.saturating_sub(256).max(64);
    for i in 0..map_count {
        let cat = cats[i % cats.len()];
        let is_scalar = i % 11 == 0;
        let (rows, cols) = if is_scalar {
            (1, 1)
        } else if i % 5 == 0 {
            (1, 8)
        } else {
            (4, 8)
        };
        let span = rows * cols * 2;
        let addr = ((i * 64) % usable.saturating_sub(span).max(1)) & !1;
        let uid = 0x1000 + i;
        if is_scalar {
            xml.push_str(&format!(
                "  <XDFCONSTANT uniqueid=\"0x{uid:X}\">\n    <title>SYNTH Scalar {i:04}</title>\n    <CATEGORYMEM index=\"0\" category=\"{}\"/>\n    <EMBEDDEDDATA mmedaddress=\"0x{addr:X}\" mmedelementsizebits=\"16\" mmedmajorstridebits=\"0\" mmedminorstridebits=\"0\"/>\n    <MATH equation=\"X*0.1\"><VAR id=\"X\"/></MATH>\n  </XDFCONSTANT>\n",
                cat_index(i % cats.len())
            ));
        } else {
            xml.push_str(&format!(
                "  <XDFTABLE uniqueid=\"0x{uid:X}\">\n    <title>SYNTH {cat} Map {i:04}</title>\n    <CATEGORYMEM index=\"0\" category=\"{}\"/>\n    <XDFAXIS id=\"x\" uniqueid=\"0x0\"><indexcount>{cols}</indexcount></XDFAXIS>\n    <XDFAXIS id=\"y\" uniqueid=\"0x0\"><indexcount>{rows}</indexcount></XDFAXIS>\n    <XDFAXIS id=\"z\"><EMBEDDEDDATA mmedaddress=\"0x{addr:X}\" mmedelementsizebits=\"16\" mmedrowcount=\"{rows}\" mmedcolcount=\"{cols}\"/><MATH equation=\"X*0.01\"><VAR id=\"X\"/></MATH></XDFAXIS>\n  </XDFTABLE>\n",
                cat_index(i % cats.len())
            ));
        }
    }
    xml.push_str("</XDFFORMAT>\n");
    (rom, xml)
}

fn cat_index(i: usize) -> usize {
    i + 1
}

/// Generates a minimal XML header referencing `CATEGORY` names (optional helper).
pub fn build_synthetic_xdf_with_categories(
    rom_bytes: usize,
    map_count: usize,
) -> (Vec<u8>, String) {
    let (rom, body) = build_synthetic_rom_and_xdf(rom_bytes, map_count);
    let cats = [
        "Fuel",
        "Ignition",
        "Boost",
        "Torque",
        "Limiters",
        "Idle",
        "Thermal",
        "Diagnostics",
    ];
    let mut header = String::from(
        "<XDFFORMAT version=\"1.60\">\n  <XDFHEADER><deftitle>SYNTHETIC BENCH</deftitle>",
    );
    for (idx, name) in cats.iter().enumerate() {
        header.push_str(&format!(
            "<CATEGORY index=\"0x{:X}\" name=\"{name}\"/>",
            idx + 1
        ));
    }
    header.push_str("</XDFHEADER>\n");
    let rest = body
        .split_once("</XDFHEADER>\n")
        .map_or(body.as_str(), |(_, tail)| tail);
    (rom, format!("{header}{rest}"))
}
