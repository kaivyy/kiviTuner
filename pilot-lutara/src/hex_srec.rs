//! Offline Intel HEX and Motorola S-Record ingest and atomic export reusing
//! `kivi_core::hex_ingest` and `kivi_core::hex_export`.
//!
//! Safety invariants:
//! - Bounded input length (`MAX_HEX_TEXT_BYTES`) and bounded contiguous span (`MAX_FIRMWARE_SPAN`).
//! - Extended addressing (`02`/`04` for Intel HEX, `S1`/`S2`/`S3` for S-Record), record checksums,
//!   sparse segment gaps, overlaps, unsupported records, and overflow are validated explicitly.
//! - Original source files are never overwritten; exports flow through `write_bytes_atomic`.

use std::fs;
use std::path::Path;

use kivi_core::hex_export::{serialize_to_i32hex, serialize_to_s37};
use kivi_core::hex_ingest::{
    detect_format, ingest_firmware_sparse, sniff_valid_hex_or_srec, FirmwareFormat, FirmwareSegment,
    MAX_FIRMWARE_SPAN,
};

use crate::file_workflow::{write_bytes_atomic, SaveError};

/// Maximum raw ASCII text size accepted for HEX/SREC ingest (96 MiB).
pub const MAX_HEX_TEXT_BYTES: usize = 96 * 1024 * 1024;
/// Default padding byte used for sparse gaps (unprogrammed flash value).
pub const DEFAULT_FLASH_PAD_BYTE: u8 = 0xFF;

/// Parsed Intel HEX or Motorola S-Record image ready for offline editing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirmwareImage {
    pub format: FirmwareFormat,
    pub format_label: String,
    pub base_address: Option<u32>,
    pub entry_point: Option<u32>,
    pub bytes: Vec<u8>,
    pub segments: Vec<FirmwareSegment>,
    pub record_count: usize,
    pub total_payload_bytes: usize,
    pub address_span: u64,
    pub sparse_truncated_flat: bool,
    pub overlap_count: usize,
    pub warnings: Vec<String>,
}

/// Validates and counts overlapping record address ranges across raw Intel HEX / SREC lines.
fn scan_record_diagnostics(text: &str, fmt: FirmwareFormat) -> (usize, Vec<String>) {
    let mut warnings = Vec::new();
    let mut spans: Vec<(u64, u64)> = Vec::new();
    let mut upper_base: u64 = 0;

    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let line_no = idx + 1;
        match fmt {
            FirmwareFormat::IntelHex => {
                if !line.starts_with(':') {
                    if warnings.len() < 16 {
                        warnings.push(format!("Line {line_no}: ignored non-Intel-HEX line"));
                    }
                    continue;
                }
                if line.len() < 11 {
                    continue;
                }
                let Ok(count) = u8::from_str_radix(&line[1..3], 16) else {
                    continue;
                };
                let Ok(addr16) = u16::from_str_radix(&line[3..7], 16) else {
                    continue;
                };
                let Ok(rec_type) = u8::from_str_radix(&line[7..9], 16) else {
                    continue;
                };
                match rec_type {
                    0x00 if count > 0 => {
                        let start = upper_base.saturating_add(u64::from(addr16));
                        let end = start.saturating_add(u64::from(count));
                        spans.push((start, end));
                    }
                    0x02 if count == 2 && line.len() >= 15 => {
                        if let Ok(seg) = u16::from_str_radix(&line[9..13], 16) {
                            upper_base = u64::from(seg) << 4;
                        }
                    }
                    0x04 if count == 2 && line.len() >= 15 => {
                        if let Ok(hi) = u16::from_str_radix(&line[9..13], 16) {
                            upper_base = u64::from(hi) << 16;
                        }
                    }
                    0x01 | 0x03 | 0x05 => {}
                    other => {
                        if warnings.len() < 16 {
                            warnings.push(format!(
                                "Line {line_no}: unsupported Intel HEX record type 0x{other:02X}"
                            ));
                        }
                    }
                }
            }
            FirmwareFormat::SRecord => {
                let bytes = line.as_bytes();
                if bytes.len() < 4 || bytes[0] != b'S' {
                    if warnings.len() < 16 {
                        warnings.push(format!("Line {line_no}: ignored non-S-Record line"));
                    }
                    continue;
                }
                let kind = bytes[1];
                let Ok(count) = u8::from_str_radix(&line[2..4], 16) else {
                    continue;
                };
                let addr_bytes = match kind {
                    b'1' => 2usize,
                    b'2' => 3usize,
                    b'3' => 4usize,
                    b'0' | b'5' | b'6' | b'7' | b'8' | b'9' => continue,
                    other => {
                        if warnings.len() < 16 {
                            warnings.push(format!(
                                "Line {line_no}: unsupported S-Record type S{}",
                                other as char
                            ));
                        }
                        continue;
                    }
                };
                let payload_len = usize::from(count).saturating_sub(addr_bytes + 1);
                let hex_end = 4 + addr_bytes * 2;
                if payload_len > 0 && line.len() >= hex_end {
                    if let Ok(start) = u64::from_str_radix(&line[4..hex_end], 16) {
                        let end = start.saturating_add(payload_len as u64);
                        spans.push((start, end));
                    }
                }
            }
            FirmwareFormat::RawBinary => {}
        }
    }

    spans.sort_unstable_by_key(|&(s, e)| (s, e));
    let mut overlaps = 0usize;
    let mut prev_end = 0u64;
    for (idx, &(s, e)) in spans.iter().enumerate() {
        if idx > 0 && s < prev_end {
            overlaps = overlaps.saturating_add(1);
        }
        prev_end = prev_end.max(e);
    }
    if overlaps > 0 && warnings.len() < 16 {
        warnings.push(format!(
            "Detected {overlaps} overlapping record range(s); later records overwrite earlier bytes"
        ));
    }
    (overlaps, warnings)
}

/// Returns true when bytes look like a valid Intel HEX or Motorola S-Record header.
pub fn is_valid_hex_or_srec_prefix(head: &[u8]) -> Option<FirmwareFormat> {
    match sniff_valid_hex_or_srec(head) {
        FirmwareFormat::IntelHex => Some(FirmwareFormat::IntelHex),
        FirmwareFormat::SRecord => Some(FirmwareFormat::SRecord),
        FirmwareFormat::RawBinary => None,
    }
}

/// Parses Intel HEX or Motorola S-Record bytes using sparse-aware `kivi_core::hex_ingest`.
pub fn import_hex_or_srec_bytes(data: &[u8], pad_byte: u8) -> Result<FirmwareImage, String> {
    if data.is_empty() {
        return Err("HEX/SREC input is empty (0 bytes)".to_owned());
    }
    if data.len() > MAX_HEX_TEXT_BYTES {
        return Err(format!(
            "HEX/SREC file exceeds {} MiB safety limit",
            MAX_HEX_TEXT_BYTES / (1024 * 1024)
        ));
    }
    let fmt = detect_format(data);
    if fmt == FirmwareFormat::RawBinary {
        return Err("Input is not recognized as Intel HEX or Motorola S-Record".to_owned());
    }
    let text = std::str::from_utf8(data)
        .map_err(|e| format!("HEX/SREC input must be valid UTF-8 text: {e}"))?;
    let (overlap_count, diag_warnings) = scan_record_diagnostics(text, fmt);

    let sparse = ingest_firmware_sparse(data, pad_byte).map_err(|e| e.to_string())?;
    if sparse.bytes.is_empty() {
        return Err("HEX/SREC file contained no data records".to_owned());
    }
    if sparse.bytes.len() > MAX_FIRMWARE_SPAN {
        return Err(format!(
            "Reconstructed firmware span ({} B) exceeds {} MiB safety limit",
            sparse.bytes.len(),
            MAX_FIRMWARE_SPAN / (1024 * 1024)
        ));
    }

    let mut warnings = sparse.warnings;
    for w in diag_warnings {
        if warnings.len() < 32 && !warnings.contains(&w) {
            warnings.push(w);
        }
    }
    if sparse.sparse_truncated_flat && warnings.len() < 32 {
        warnings.push(format!(
            "Sparse address span ({} B) exceeded flat cap; mounted primary segment ({} B)",
            sparse.address_span,
            sparse.bytes.len()
        ));
    }
    let format_label = match sparse.format {
        FirmwareFormat::IntelHex => "Intel HEX",
        FirmwareFormat::SRecord => "Motorola S-Record",
        FirmwareFormat::RawBinary => "BIN",
    }
    .to_owned();

    Ok(FirmwareImage {
        format: sparse.format,
        format_label,
        base_address: sparse.base_address,
        entry_point: sparse.entry_point,
        bytes: sparse.bytes,
        segments: sparse.segments,
        record_count: sparse.record_count,
        total_payload_bytes: sparse.total_payload_bytes,
        address_span: sparse.address_span,
        sparse_truncated_flat: sparse.sparse_truncated_flat,
        overlap_count,
        warnings,
    })
}

/// Loads and validates an Intel HEX or Motorola S-Record file from disk.
pub fn import_hex_or_srec_path(path: &Path) -> Result<FirmwareImage, String> {
    let meta =
        fs::metadata(path).map_err(|e| format!("Cannot inspect '{}': {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("'{}' is not a regular file", path.display()));
    }
    if meta.len() == 0 {
        return Err("HEX/SREC file is empty (0 bytes)".to_owned());
    }
    if meta.len() > MAX_HEX_TEXT_BYTES as u64 {
        return Err(format!(
            "HEX/SREC file exceeds {} MiB safety limit",
            MAX_HEX_TEXT_BYTES / (1024 * 1024)
        ));
    }
    let data = fs::read(path).map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
    import_hex_or_srec_bytes(&data, DEFAULT_FLASH_PAD_BYTE)
}

/// Atomically exports shadow bytes as Intel HEX (`I32HEX`, 32 bytes/record).
/// Requires an explicit `base_address` so physical offsets are never silently zeroed.
pub fn export_shadow_to_ihex_atomic(
    dest: &Path,
    source_path: Option<&Path>,
    bytes: &[u8],
    base_address: u32,
    overwrite: bool,
) -> Result<usize, SaveError> {
    let text = serialize_to_i32hex(base_address, bytes, 32)
        .map_err(|e| SaveError::Io(format!("Intel HEX export failed: {e}")))?;
    write_bytes_atomic(text.as_bytes(), source_path, dest, overwrite)
}

/// Atomically exports shadow bytes as Motorola S-Record (`S37`, 32 bytes/record).
/// Requires an explicit `base_address` so physical offsets are never silently zeroed.
pub fn export_shadow_to_srec_atomic(
    dest: &Path,
    source_path: Option<&Path>,
    bytes: &[u8],
    base_address: u32,
    overwrite: bool,
) -> Result<usize, SaveError> {
    let text = serialize_to_s37(base_address, bytes, 32)
        .map_err(|e| SaveError::Io(format!("Motorola S-Record export failed: {e}")))?;
    write_bytes_atomic(text.as_bytes(), source_path, dest, overwrite)
}
