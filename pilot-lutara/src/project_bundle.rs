//! Production-compatible `.kiviproj` v1 bundle import/export and checkpoint management
//! reusing `kivi_project::delta`.
//!
//! Safety invariants:
//! - Original stock ROM bytes stored in the manifest are never mutated by checkpoints or checkouts.
//! - Checking out any commit applies through `DocumentSession::apply_shadow_snapshot` (undoable).
//! - Saving `.kiviproj` uses the same atomic, no-symlink, no-source-overwrite guard as `save_shadow_as`.

use std::fs;
use std::path::Path;

use kivi_core::ingest::MAX_BINARY_SIZE;
use kivi_defs::model::MapDef;
use kivi_project::delta::{compute_diff, reconstruct_rom_at_commit, Commit};
#[cfg(test)]
use kivi_project::savepoints::MapAnnotation;
use kivi_project::savepoints::{SavepointManager, SavepointMeta};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::document::{DocumentSession, EditOutcome};
use crate::file_workflow::{write_bytes_atomic, SaveError};
use crate::xdf_import::{validate_and_dedup_maps, XdfValidationReport};

pub const KIVIPROJ_FORMAT_VERSION: u32 = 1;
pub const MAX_PROJECT_COMMITS: usize = 256;
pub const MAX_KIVIPROJ_BYTES: usize = 96 * 1024 * 1024;
pub const MAX_SAVEPOINT_ENTRIES: usize = 16;
pub const MAX_SAVEPOINT_BYTES: usize = 16 * 1024 * 1024;

fn validate_safe_label(raw: &str, field: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.contains('\0')
        || trimmed.contains("..")
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.contains("://")
    {
        return Err(format!("Unsafe {field} in .kiviproj manifest"));
    }
    Ok(trimmed.chars().take(128).collect())
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// JSON schema compatible with production kiviTuner `.kiviproj` v1 files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KiviProjectManifest {
    pub format_version: u32,
    pub rom_label: String,
    pub base_address: Option<u32>,
    pub original_rom_b64: String,
    pub commits: Vec<Commit>,
    pub maps: Vec<MapDef>,
    #[serde(default)]
    pub coupled_links: Vec<Value>,
    #[serde(default)]
    pub xdf_definitions: Option<Value>,
    #[serde(default)]
    pub undo_history: Option<Value>,
    #[serde(default)]
    pub blind_reviews: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_definition_draft: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub savepoints_json: Option<String>,
}

/// Validated `.kiviproj` payload ready to mount into a `DocumentSession`.
#[derive(Debug, Clone)]
pub struct LoadedKiviProject {
    pub rom_label: String,
    pub base_address: Option<u32>,
    pub original_rom: Vec<u8>,
    pub current_rom: Vec<u8>,
    pub commits: Vec<Commit>,
    pub defs: Vec<MapDef>,
    pub report: XdfValidationReport,
    pub savepoints: SavepointManager,
}

/// Creates a bounded named savepoint snapshot from `session`'s current shadow bytes.
pub fn create_session_savepoint(
    mgr: &mut SavepointManager,
    session: &DocumentSession,
    label: &str,
    created_at_ms: u64,
) -> Result<SavepointMeta, String> {
    let clean = if label.trim().is_empty() {
        format!("Savepoint {}", mgr.list_savepoints().len() + 1)
    } else {
        validate_safe_label(label, "savepoint label")?
    };
    Ok(mgr.create_savepoint(&clean, session.shadow().as_slice(), created_at_ms))
}

/// Restores a named savepoint strictly onto shadow RAM as one undoable transaction.
#[allow(dead_code)]
pub fn restore_session_savepoint(
    mgr: &SavepointManager,
    session: &mut DocumentSession,
    id: &str,
) -> Result<EditOutcome, String> {
    let bytes = mgr.restore_savepoint(id)?;
    session
        .apply_shadow_snapshot(&bytes, format!("Restore savepoint {id}"))
        .map_err(|e| e.to_string())
}

/// Attaches a sanitized map annotation to `SavepointManager`.
#[cfg(test)]
pub fn set_map_annotation(
    mgr: &mut SavepointManager,
    map_id: &str,
    author: &str,
    note: &str,
    updated_at_ms: u64,
) -> Result<MapAnnotation, String> {
    let clean_note: String = note.trim().chars().take(512).collect();
    if clean_note.contains('\0') {
        return Err("Annotation note contains invalid control character".to_owned());
    }
    let clean_author: String = author.trim().chars().take(48).collect();
    let author_ref = if clean_author.is_empty() {
        "local"
    } else {
        clean_author.as_str()
    };
    mgr.set_annotation(map_id, author_ref, &clean_note, updated_at_ms);
    mgr.get_annotation(map_id)
        .cloned()
        .ok_or_else(|| "Annotation map_id cannot be empty".to_owned())
}

/// Pure-Rust standard Base64 encoder (RFC 4648).
pub fn encode_base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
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

/// Pure-Rust standard Base64 decoder rejecting invalid characters, length, or mid-stream padding.
pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    if !clean.len().is_multiple_of(4) {
        return Err("Invalid base64 payload length".to_owned());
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
    let total_quads = clean.len() / 4;
    for (idx, quad) in clean.as_chunks::<4>().0.iter().enumerate() {
        let is_last = idx + 1 == total_quads;
        let p2 = quad[2] == b'=';
        let p3 = quad[3] == b'=';
        if (p2 || p3) && !is_last {
            return Err("Unexpected base64 padding before end of stream".to_owned());
        }
        if p2 && !p3 {
            return Err("Invalid base64 padding".to_owned());
        }
        let a = u32::from(val_of(quad[0])?);
        let b = u32::from(val_of(quad[1])?);
        let c = if p2 { 0 } else { u32::from(val_of(quad[2])?) };
        let d = if p3 { 0 } else { u32::from(val_of(quad[3])?) };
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

/// Appends a delta checkpoint computed via `kivi_project::delta::compute_diff`.
pub fn create_checkpoint(
    original: &[u8],
    current: &[u8],
    history: &mut Vec<Commit>,
    message: &str,
    timestamp_ms: u64,
) -> Result<Commit, String> {
    if original.len() != current.len() {
        return Err("Original and shadow ROM lengths differ".to_owned());
    }
    if history.len() >= MAX_PROJECT_COMMITS {
        return Err(format!(
            "Project checkpoint limit ({MAX_PROJECT_COMMITS}) reached"
        ));
    }
    let last_id = history.last().map_or(0, |c| c.id);
    let base = reconstruct_rom_at_commit(original, history, last_id)
        .map_err(|e| format!("Failed reconstructing checkpoint tip: {e}"))?;
    let deltas = compute_diff(&base, current);
    let next_id = history
        .iter()
        .map(|c| c.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let label = if message.trim().is_empty() {
        format!("Checkpoint #{next_id}")
    } else {
        message.trim().chars().take(96).collect()
    };
    let commit = Commit {
        id: next_id,
        message: label,
        timestamp: timestamp_ms,
        deltas,
    };
    history.push(commit.clone());
    Ok(commit)
}

/// Reconstructs `commit_id` (`0` = original baseline) and applies it atomically onto shadow RAM.
pub fn checkout_checkpoint(
    session: &mut DocumentSession,
    history: &[Commit],
    commit_id: usize,
) -> Result<EditOutcome, String> {
    let target = reconstruct_rom_at_commit(session.original().as_slice(), history, commit_id)
        .map_err(|e| format!("Checkpoint checkout failed: {e}"))?;
    let label = if commit_id == 0 {
        "Checkout stock baseline (#0)".to_owned()
    } else {
        format!("Checkout checkpoint #{commit_id}")
    };
    session
        .apply_shadow_snapshot(&target, label)
        .map_err(|e| e.to_string())
}

/// Serializes `session`, `commits`, and optional bounded `savepoints` into `.kiviproj` v1.
#[cfg(test)]
pub fn save_kiviproj_atomic(
    dest: &Path,
    source_path: Option<&Path>,
    session: &DocumentSession,
    commits: &[Commit],
    overwrite: bool,
) -> Result<usize, SaveError> {
    save_kiviproj_with_savepoints_atomic(dest, source_path, session, commits, None, overwrite)
}

pub fn save_kiviproj_with_savepoints_atomic(
    dest: &Path,
    source_path: Option<&Path>,
    session: &DocumentSession,
    commits: &[Commit],
    savepoints: Option<&SavepointManager>,
    overwrite: bool,
) -> Result<usize, SaveError> {
    if commits.len() > MAX_PROJECT_COMMITS {
        return Err(SaveError::Io(format!(
            "Project checkpoint count exceeds {MAX_PROJECT_COMMITS}"
        )));
    }
    let savepoints_json = match savepoints {
        Some(mgr) if !mgr.list_savepoints().is_empty() || !mgr.list_annotations().is_empty() => {
            Some(mgr.export_json().map_err(SaveError::Io)?)
        }
        _ => None,
    };
    let manifest = KiviProjectManifest {
        format_version: KIVIPROJ_FORMAT_VERSION,
        rom_label: session.name.clone(),
        base_address: session.base_address,
        original_rom_b64: encode_base64(session.original().as_slice()),
        commits: commits.to_vec(),
        maps: session.defs.clone(),
        coupled_links: Vec::new(),
        xdf_definitions: None,
        undo_history: None,
        blind_reviews: Vec::new(),
        generated_definition_draft: None,
        savepoints_json,
    };
    let bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| SaveError::Io(format!("Failed serializing .kiviproj: {e}")))?;
    if bytes.len() > MAX_KIVIPROJ_BYTES {
        return Err(SaveError::Io(format!(
            ".kiviproj exceeds {} MiB safety limit",
            MAX_KIVIPROJ_BYTES / (1024 * 1024)
        )));
    }
    write_bytes_atomic(&bytes, source_path, dest, overwrite)
}

/// Parses and validates a `.kiviproj` v1 JSON bundle from raw bytes.
pub fn parse_kiviproj_bytes(bytes: &[u8]) -> Result<LoadedKiviProject, String> {
    if bytes.is_empty() {
        return Err(".kiviproj file is empty (0 bytes)".to_owned());
    }
    if bytes.len() > MAX_KIVIPROJ_BYTES {
        return Err(format!(
            ".kiviproj exceeds {} MiB safety limit",
            MAX_KIVIPROJ_BYTES / (1024 * 1024)
        ));
    }
    let manifest: KiviProjectManifest =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid .kiviproj JSON: {e}"))?;
    if manifest.format_version != KIVIPROJ_FORMAT_VERSION {
        return Err(format!(
            "Unsupported .kiviproj format_version {} (expected {KIVIPROJ_FORMAT_VERSION})",
            manifest.format_version
        ));
    }
    if manifest.commits.len() > MAX_PROJECT_COMMITS {
        return Err(format!(
            ".kiviproj commit count ({}) exceeds limit ({MAX_PROJECT_COMMITS})",
            manifest.commits.len()
        ));
    }
    let original_rom = decode_base64(&manifest.original_rom_b64)?;
    if original_rom.is_empty() {
        return Err(".kiviproj contains an empty base ROM".to_owned());
    }
    if original_rom.len() > MAX_BINARY_SIZE {
        return Err(".kiviproj embedded ROM exceeds 64 MiB safety limit".to_owned());
    }
    for commit in &manifest.commits {
        for delta in &commit.deltas {
            if delta.address >= original_rom.len() {
                return Err(format!(
                    "Commit #{} delta offset 0x{:X} exceeds ROM size 0x{:X}",
                    commit.id,
                    delta.address,
                    original_rom.len()
                ));
            }
        }
    }
    let tip_id = manifest.commits.last().map_or(0, |c| c.id);
    let current_rom = reconstruct_rom_at_commit(&original_rom, &manifest.commits, tip_id)
        .map_err(|e| format!("Failed reconstructing project state: {e}"))?;
    let mut report = XdfValidationReport::default();
    let defs = validate_and_dedup_maps(manifest.maps, original_rom.len(), &mut report);
    let savepoints = match manifest.savepoints_json.as_deref() {
        Some(raw) if !raw.trim().is_empty() => SavepointManager::import_json(raw)?,
        _ => SavepointManager::with_limits(MAX_SAVEPOINT_ENTRIES, MAX_SAVEPOINT_BYTES),
    };
    let clean_label = validate_safe_label(&manifest.rom_label, "rom_label")?;
    let rom_label = if clean_label.is_empty() {
        "project.bin".to_owned()
    } else {
        clean_label
    };
    Ok(LoadedKiviProject {
        rom_label,
        base_address: manifest.base_address,
        original_rom,
        current_rom,
        commits: manifest.commits,
        defs,
        report,
        savepoints,
    })
}

/// Loads and validates a `.kiviproj` v1 file from disk.
pub fn load_kiviproj_from_path(path: &Path) -> Result<LoadedKiviProject, String> {
    let meta =
        fs::metadata(path).map_err(|e| format!("Cannot inspect '{}': {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("'{}' is not a regular file", path.display()));
    }
    if meta.len() == 0 {
        return Err(".kiviproj file is empty (0 bytes)".to_owned());
    }
    if meta.len() > MAX_KIVIPROJ_BYTES as u64 {
        return Err(format!(
            ".kiviproj exceeds {} MiB safety limit",
            MAX_KIVIPROJ_BYTES / (1024 * 1024)
        ));
    }
    let bytes = fs::read(path).map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
    parse_kiviproj_bytes(&bytes)
}
