use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

include!(concat!(env!("OUT_DIR"), "/embedded_payload.rs"));

pub const KIVIPKG_MAGIC: &[u8; 8] = b"KIVIPKG1";
const HEADER_LEN: usize = 12;
const CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PayloadEntry {
    pub rel_path: String,
    pub uncompressed_len: u64,
    pub compressed_len: u64,
    pub sha256_hex: String,
    pub offset: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PayloadManifest {
    pub version: String,
    pub arch: String,
    pub total_uncompressed_bytes: u64,
    pub entries: Vec<PayloadEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractOutcome {
    pub version: String,
    pub arch: String,
    pub files_written: usize,
    pub bytes_written: u64,
    pub written_paths: Vec<PathBuf>,
}

#[derive(Debug, Error)]
pub enum PayloadError {
    #[error("No installer payload is embedded in this setup binary")]
    MissingPayload,
    #[error("Corrupt payload container: {0}")]
    CorruptArchive(String),
    #[error("Unsafe relative path in payload: {0}")]
    UnsafePath(String),
    #[error("SHA-256 integrity mismatch for {path}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("Decompression failed: {0}")]
    Decompress(#[from] io::Error),
}

pub fn embedded_payload_bytes() -> Option<&'static [u8]> {
    EMBEDDED_PAYLOAD
}

/// Parses and validates an archive manifest without decompressing entries.
pub fn read_payload_manifest(archive_bytes: &[u8]) -> Result<PayloadManifest, PayloadError> {
    let (manifest, _data_slice) = split_archive(archive_bytes)?;
    for entry in &manifest.entries {
        validate_safe_rel_path(&entry.rel_path)?;
    }
    Ok(manifest)
}

/// Maximum uncompressed bytes accepted from any `.kivipkg` archive (512 MiB).
const MAX_KIVIPKG_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

#[cfg(windows)]
fn has_reparse_point_in_path(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    let mut cur = Some(path);
    while let Some(p) = cur {
        if let Ok(meta) = fs::symlink_metadata(p) {
            if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                return true;
            }
        }
        cur = p.parent();
    }
    false
}

#[cfg(not(windows))]
fn has_reparse_point_in_path(_path: &Path) -> bool {
    false
}

/// Validates every compressed entry against its expected uncompressed size and SHA-256 digest.
pub fn verify_payload_integrity(archive_bytes: &[u8]) -> Result<PayloadManifest, PayloadError> {
    let (manifest, data_slice) = split_archive(archive_bytes)?;
    if manifest.total_uncompressed_bytes > MAX_KIVIPKG_TOTAL_BYTES {
        return Err(PayloadError::CorruptArchive(format!(
            "archive declared uncompressed total ({} bytes) exceeds 512 MiB limit",
            manifest.total_uncompressed_bytes
        )));
    }
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut verified_sum = 0u64;
    for entry in &manifest.entries {
        validate_safe_rel_path(&entry.rel_path)?;
        if entry.uncompressed_len > MAX_KIVIPKG_TOTAL_BYTES {
            return Err(PayloadError::CorruptArchive(format!(
                "entry {} declared size {} exceeds 512 MiB limit",
                entry.rel_path, entry.uncompressed_len
            )));
        }
        let chunk = entry_slice(data_slice, entry)?;
        let mut dec = ZlibDecoder::new(chunk);
        let mut hasher = Sha256::new();
        let mut read_total = 0u64;
        loop {
            let n = dec.read(&mut buf)?;
            if n == 0 {
                break;
            }
            read_total = read_total.saturating_add(n as u64);
            if read_total > entry.uncompressed_len {
                return Err(PayloadError::CorruptArchive(format!(
                    "decompressed stream for {} exceeds declared size {}",
                    entry.rel_path, entry.uncompressed_len
                )));
            }
            hasher.update(&buf[..n]);
        }
        if read_total != entry.uncompressed_len {
            return Err(PayloadError::CorruptArchive(format!(
                "size mismatch for {} (expected {}, got {})",
                entry.rel_path, entry.uncompressed_len, read_total
            )));
        }
        verified_sum = verified_sum.saturating_add(read_total);
        if verified_sum > MAX_KIVIPKG_TOTAL_BYTES {
            return Err(PayloadError::CorruptArchive(
                "total uncompressed archive bytes exceed 512 MiB limit".to_string(),
            ));
        }
        let actual = hex_lower(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(&entry.sha256_hex) {
            return Err(PayloadError::ChecksumMismatch {
                path: entry.rel_path.clone(),
                expected: entry.sha256_hex.clone(),
                actual,
            });
        }
    }
    Ok(manifest)
}

/// Verifies and extracts all entries atomically via staging, rolling back on any failure.
pub fn extract_payload_bytes<F>(
    archive_bytes: &[u8],
    dest_dir: &Path,
    verify_sha256: bool,
    mut on_progress: F,
) -> Result<ExtractOutcome, PayloadError>
where
    F: FnMut(u64, u64, &str),
{
    let (manifest, data_slice) = split_archive(archive_bytes)?;
    if manifest.total_uncompressed_bytes > MAX_KIVIPKG_TOTAL_BYTES {
        return Err(PayloadError::CorruptArchive(
            "archive exceeds 512 MiB limit".to_string(),
        ));
    }
    for entry in &manifest.entries {
        validate_safe_rel_path(&entry.rel_path)?;
        if entry.uncompressed_len > MAX_KIVIPKG_TOTAL_BYTES {
            return Err(PayloadError::CorruptArchive(format!(
                "entry {} exceeds 512 MiB limit",
                entry.rel_path
            )));
        }
    }
    if has_reparse_point_in_path(dest_dir) {
        return Err(PayloadError::UnsafePath(dest_dir.display().to_string()));
    }

    fs::create_dir_all(dest_dir)?;
    let suffix = unique_suffix();
    let staging_dir = dest_dir.join(format!(".kivi_staging_{suffix}"));
    let backup_dir = dest_dir.join(format!(".kivi_backup_{suffix}"));
    fs::create_dir_all(&staging_dir)?;

    let stage_result = stage_entries(
        &manifest,
        data_slice,
        &staging_dir,
        verify_sha256,
        &mut on_progress,
    );
    if let Err(err) = stage_result {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(err);
    }

    let swap_result = swap_staged_into_dest(&manifest.entries, &staging_dir, dest_dir, &backup_dir);
    let _ = fs::remove_dir_all(&staging_dir);
    match swap_result {
        Ok(written_paths) => {
            let _ = fs::remove_dir_all(&backup_dir);
            Ok(ExtractOutcome {
                version: manifest.version,
                arch: manifest.arch,
                files_written: written_paths.len(),
                bytes_written: manifest.total_uncompressed_bytes,
                written_paths,
            })
        }
        Err(err) => {
            let _ = restore_backup(&manifest.entries, dest_dir, &backup_dir);
            let _ = fs::remove_dir_all(&backup_dir);
            Err(err)
        }
    }
}

/// Builds an in-memory `KIVIPKG1` archive for testing and tooling.
pub fn build_kivipkg_bytes(
    version: &str,
    arch: &str,
    files: &[(&str, &[u8])],
) -> Result<Vec<u8>, PayloadError> {
    let mut entries = Vec::with_capacity(files.len());
    let mut blob = Vec::new();
    let mut total_uncompressed = 0u64;

    for (rel_path, raw) in files {
        validate_safe_rel_path(rel_path)?;
        let normalized = rel_path.replace('\\', "/");
        let sha256_hex = hex_lower(&Sha256::digest(raw));
        let offset = blob.len() as u64;

        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
        enc.write_all(raw)?;
        let comp = enc.finish()?;
        let compressed_len = comp.len() as u64;
        let uncompressed_len = raw.len() as u64;
        total_uncompressed += uncompressed_len;
        blob.extend_from_slice(&comp);

        entries.push(PayloadEntry {
            rel_path: normalized,
            uncompressed_len,
            compressed_len,
            sha256_hex,
            offset,
        });
    }

    let manifest = PayloadManifest {
        version: version.to_string(),
        arch: arch.to_string(),
        total_uncompressed_bytes: total_uncompressed,
        entries,
    };
    let manifest_json = serde_json::to_vec(&manifest)
        .map_err(|e| PayloadError::CorruptArchive(format!("manifest encode: {e}")))?;
    let manifest_len = u32::try_from(manifest_json.len())
        .map_err(|_| PayloadError::CorruptArchive("manifest exceeds 4 GiB".to_string()))?;

    let mut out = Vec::with_capacity(HEADER_LEN + manifest_json.len() + blob.len());
    out.extend_from_slice(KIVIPKG_MAGIC);
    out.extend_from_slice(&manifest_len.to_le_bytes());
    out.extend_from_slice(&manifest_json);
    out.extend_from_slice(&blob);
    Ok(out)
}

fn split_archive(archive_bytes: &[u8]) -> Result<(PayloadManifest, &[u8]), PayloadError> {
    if archive_bytes.len() < HEADER_LEN {
        return Err(PayloadError::CorruptArchive(
            "archive shorter than 12-byte header".to_string(),
        ));
    }
    if &archive_bytes[..8] != KIVIPKG_MAGIC {
        return Err(PayloadError::CorruptArchive(
            "invalid payload magic header".to_string(),
        ));
    }
    let manifest_len = u32::from_le_bytes([
        archive_bytes[8],
        archive_bytes[9],
        archive_bytes[10],
        archive_bytes[11],
    ]) as usize;
    let manifest_end = HEADER_LEN
        .checked_add(manifest_len)
        .ok_or_else(|| PayloadError::CorruptArchive("manifest length overflow".to_string()))?;
    if manifest_end > archive_bytes.len() {
        return Err(PayloadError::CorruptArchive(
            "truncated payload manifest".to_string(),
        ));
    }
    let manifest: PayloadManifest = serde_json::from_slice(&archive_bytes[HEADER_LEN..manifest_end])
        .map_err(|e| PayloadError::CorruptArchive(format!("manifest JSON invalid: {e}")))?;
    Ok((manifest, &archive_bytes[manifest_end..]))
}

fn entry_slice<'a>(data_slice: &'a [u8], entry: &PayloadEntry) -> Result<&'a [u8], PayloadError> {
    let start = usize::try_from(entry.offset)
        .map_err(|_| PayloadError::CorruptArchive("entry offset out of range".to_string()))?;
    let len = usize::try_from(entry.compressed_len)
        .map_err(|_| PayloadError::CorruptArchive("entry size out of range".to_string()))?;
    let end = start
        .checked_add(len)
        .ok_or_else(|| PayloadError::CorruptArchive("entry span overflow".to_string()))?;
    data_slice
        .get(start..end)
        .ok_or_else(|| PayloadError::CorruptArchive(format!("truncated entry {}", entry.rel_path)))
}

fn stage_entries<F>(
    manifest: &PayloadManifest,
    data_slice: &[u8],
    staging_dir: &Path,
    verify_sha256: bool,
    on_progress: &mut F,
) -> Result<(), PayloadError>
where
    F: FnMut(u64, u64, &str),
{
    let total = manifest.total_uncompressed_bytes;
    let mut done_total = 0u64;
    let mut buf = vec![0u8; CHUNK_SIZE];

    on_progress(0, total, "");
    for entry in &manifest.entries {
        let rel = validate_safe_rel_path(&entry.rel_path)?;
        let out_path = staging_dir.join(&rel);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let compressed = entry_slice(data_slice, entry)?;
        let mut dec = ZlibDecoder::new(compressed);
        let mut out_file = File::create(&out_path)?;
        let mut hasher = Sha256::new();
        let mut written_entry = 0u64;

        loop {
            let n = dec.read(&mut buf)?;
            if n == 0 {
                break;
            }
            written_entry = written_entry.saturating_add(n as u64);
            if written_entry > entry.uncompressed_len {
                return Err(PayloadError::CorruptArchive(format!(
                    "decompressed stream for {} exceeds declared size {}",
                    entry.rel_path, entry.uncompressed_len
                )));
            }
            done_total = done_total.saturating_add(n as u64);
            if done_total > MAX_KIVIPKG_TOTAL_BYTES {
                return Err(PayloadError::CorruptArchive(
                    "total extracted bytes exceed 512 MiB limit".to_string(),
                ));
            }
            out_file.write_all(&buf[..n])?;
            if verify_sha256 {
                hasher.update(&buf[..n]);
            }
            on_progress(done_total.min(total), total, &entry.rel_path);
        }
        out_file.flush()?;

        if written_entry != entry.uncompressed_len {
            return Err(PayloadError::CorruptArchive(format!(
                "size mismatch for {} (expected {}, got {})",
                entry.rel_path, entry.uncompressed_len, written_entry
            )));
        }

        if verify_sha256 {
            let actual = hex_lower(&hasher.finalize());
            if !actual.eq_ignore_ascii_case(&entry.sha256_hex) {
                return Err(PayloadError::ChecksumMismatch {
                    path: entry.rel_path.clone(),
                    expected: entry.sha256_hex.clone(),
                    actual,
                });
            }
        }
    }

    on_progress(total, total, "");
    Ok(())
}

fn swap_staged_into_dest(
    entries: &[PayloadEntry],
    staging_dir: &Path,
    dest_dir: &Path,
    backup_dir: &Path,
) -> Result<Vec<PathBuf>, PayloadError> {
    let mut moved = Vec::with_capacity(entries.len());
    for entry in entries {
        let rel = validate_safe_rel_path(&entry.rel_path)?;
        let src = staging_dir.join(&rel);
        let dst = dest_dir.join(&rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        if dst.exists() {
            let bak = backup_dir.join(&rel);
            if let Some(bak_parent) = bak.parent() {
                fs::create_dir_all(bak_parent)?;
            }
            fs::rename(&dst, &bak)?;
        }
        fs::rename(&src, &dst)?;
        moved.push(dst);
    }
    Ok(moved)
}

fn restore_backup(entries: &[PayloadEntry], dest_dir: &Path, backup_dir: &Path) -> io::Result<()> {
    for entry in entries {
        if let Ok(rel) = validate_safe_rel_path(&entry.rel_path) {
            let dst = dest_dir.join(&rel);
            let bak = backup_dir.join(&rel);
            if bak.exists() {
                if dst.exists() {
                    let _ = fs::remove_file(&dst);
                }
                if let Some(parent) = dst.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::rename(&bak, &dst);
            }
        }
    }
    Ok(())
}

pub fn validate_safe_rel_path(raw: &str) -> Result<PathBuf, PayloadError> {
    if raw.is_empty() || raw.contains('\0') || raw.contains(':') {
        return Err(PayloadError::UnsafePath(raw.to_string()));
    }
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') {
        return Err(PayloadError::UnsafePath(raw.to_string()));
    }
    let mut clean = PathBuf::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(PayloadError::UnsafePath(raw.to_string()));
        }
        clean.push(seg);
    }
    for comp in clean.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return Err(PayloadError::UnsafePath(raw.to_string())),
        }
    }
    Ok(clean)
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn unique_suffix() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{}_{}", std::process::id(), nanos)
}
