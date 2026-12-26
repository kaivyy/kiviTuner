//! Safe atomic offline file persistence helpers (zero `unsafe`).

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};

use kivi_core::memory_map::MemoryMap;

use crate::file_workflow::IO_CHUNK_BYTES;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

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
pub fn save_shadow_as(
    shadow: &MemoryMap,
    source_path: Option<&Path>,
    dest: &Path,
    overwrite_existing: bool,
) -> Result<usize, SaveError> {
    let total_len = shadow.len();
    save_stream_atomic(source_path, dest, overwrite_existing, |tmp| {
        let mut offset = 0usize;
        while offset < total_len {
            let take = (total_len - offset).min(IO_CHUNK_BYTES);
            let chunk = shadow.read_window_vec(offset, take);
            tmp.write_all(&chunk)?;
            offset += take;
        }
        Ok(total_len)
    })
}

/// Atomically writes raw bytes without constructing a paged `MemoryMap` or hashing them.
pub(crate) fn write_bytes_atomic(
    bytes: &[u8],
    source_path: Option<&Path>,
    dest: &Path,
    overwrite_existing: bool,
) -> Result<usize, SaveError> {
    save_stream_atomic(source_path, dest, overwrite_existing, |tmp| {
        tmp.write_all(bytes)?;
        Ok(bytes.len())
    })
}

fn save_stream_atomic<F>(
    source_path: Option<&Path>,
    dest: &Path,
    overwrite_existing: bool,
    write_body: F,
) -> Result<usize, SaveError>
where
    F: FnOnce(&mut File) -> io::Result<usize>,
{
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
    for anc in parent.ancestors() {
        if anc.as_os_str().is_empty() || is_exempt_root_ancestor(anc) {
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
        #[cfg(windows)]
        {
            if a.exists() && b.exists() {
                return a
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&b.to_string_lossy());
            }
        }
        let _ = (a, b);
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

    let write_res = (|| -> io::Result<usize> {
        let mut tmp = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        let n = write_body(&mut tmp)?;
        tmp.flush()?;
        tmp.sync_all()?;
        Ok(n)
    })();

    let total_len = match write_res {
        Ok(n) => n,
        Err(err) => {
            let _ = fs::remove_file(&tmp_path);
            return Err(SaveError::Io(format!("Temp write failed: {err}")));
        }
    };

    if !overwrite_existing {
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

/// Exempts OS filesystem roots and macOS canonical system root symlinks (`/var`, `/tmp`, `/etc`).
/// Any symlink created inside user directories or below those roots remains strictly rejected.
pub(crate) fn is_exempt_root_ancestor_for_os(os: &str, anc: &Path) -> bool {
    if anc == Path::new("/") {
        return true;
    }
    if os == "windows" {
        if let Some(s) = anc.to_str() {
            let b = s.as_bytes();
            if b.len() >= 2
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && (b.len() == 2 || (b.len() == 3 && (b[2] == b'\\' || b[2] == b'/')))
            {
                return true;
            }
        }
        let mut comps = anc.components();
        return match (comps.next(), comps.next(), comps.next()) {
            (Some(Component::Prefix(_)), Some(Component::RootDir), None)
            | (Some(Component::Prefix(_)), None, None)
            | (Some(Component::RootDir), None, None) => true,
            _ => false,
        };
    }
    if os == "macos" {
        return matches!(anc.to_str(), Some("/var" | "/tmp" | "/etc"));
    }
    false
}

fn is_exempt_root_ancestor(anc: &Path) -> bool {
    is_exempt_root_ancestor_for_os(std::env::consts::OS, anc)
}
