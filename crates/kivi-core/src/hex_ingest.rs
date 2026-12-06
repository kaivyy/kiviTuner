//! Intel HEX and Motorola S-Record ingest.
//!
//! Ported from `ecu_engine_rust::formats::{intel_hex, srec}`. Parsing semantics
//! follow the source for valid input; the two documented safety deviations
//! below replace source panics with typed errors.
//!
//! ## Intentional safety deviations
//!
//! 1. **Intel HEX oversized byte count.** The source computes
//!    `bytes[4..4 + byte_count]` without validating that the record actually
//!    carries that many bytes, so a truncated record **panics**. This module
//!    validates the length first and returns [`HexIngestError::RecordTooShort`].
//! 2. **S-Record bare `S` line.** The source calls `line.chars().nth(1).unwrap()`,
//!    which **panics** on a line consisting of only `S`. This module validates
//!    the minimum line shape and returns [`HexIngestError::MalformedLine`].
//!
//! Both were confirmed against the unmodified source via a disposable oracle.
//!
//! ## Contiguous reconstruction
//!
//! The returned `bytes` is a **contiguous reconstruction** of the sparse record
//! addresses, starting at `base_address`. Gaps between segments are filled with
//! the caller-supplied padding byte. It is therefore **not** a lossless copy of
//! the original text file.
//!
//! ## Not implemented (deferred)
//!
//! Physical-base rebasing (`to_rebased_full_bin`) and serialization/export are
//! deliberately out of scope. Physical addresses such as `0x80000000` are never
//! silently rebased.

use crate::ingest::MAX_BINARY_SIZE;
use thiserror::Error;

/// Upper bound on the reconstructed contiguous span.
///
/// Reuses the application's existing ROM size cap so HEX/SREC input cannot
/// allocate more than a raw binary would be allowed to.
pub const MAX_FIRMWARE_SPAN: usize = MAX_BINARY_SIZE;

/// Detected on-disk firmware container format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FirmwareFormat {
    /// Intel HEX (`:`-prefixed records).
    IntelHex,
    /// Motorola S-Record (`S`-prefixed records).
    SRecord,
    /// Raw binary; bytes are passed through unchanged.
    RawBinary,
}

/// Outcome of ingesting a firmware container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HexIngestResult {
    /// Detected container format.
    pub format: FirmwareFormat,
    /// Lowest address present in the records, or `None` when the input carried
    /// no data records at all.
    ///
    /// `Some(0)` is a *known* base of zero — it is not interchangeable with
    /// `None`, which means "no address information". Raw binary always yields
    /// `None`: a bare `.bin` has no inherent absolute address.
    pub base_address: Option<u32>,
    /// Contiguous reconstruction; gaps filled with the requested padding byte.
    pub bytes: Vec<u8>,
    /// Number of parsed data records (0 for raw binary).
    pub record_count: usize,
    /// Entry point, only when a valid start-address record supplied one.
    pub entry_point: Option<u32>,
}

/// One coalesced contiguous address segment parsed from a sparse container.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FirmwareSegment {
    pub start_address: u32,
    pub data: Vec<u8>,
}

/// Sparse-aware container ingest result preserving multi-region flash segments
/// even when the raw `[min_addr ..= max_addr]` address span exceeds [`MAX_FIRMWARE_SPAN`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SparseHexIngestResult {
    pub format: FirmwareFormat,
    pub segments: Vec<FirmwareSegment>,
    pub base_address: Option<u32>,
    pub bytes: Vec<u8>,
    pub primary_segment_index: usize,
    pub total_payload_bytes: usize,
    pub address_span: u64,
    pub sparse_truncated_flat: bool,
    pub omitted_segments: Vec<(u32, usize)>,
    pub warnings: Vec<String>,
    pub record_count: usize,
    pub entry_point: Option<u32>,
}

/// Errors produced by the ingest functions.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HexIngestError {
    /// An Intel HEX record could not be parsed.
    #[error("{0}")]
    Hex(String),
    /// An S-Record could not be parsed.
    #[error("{0}")]
    Srec(String),
    /// A line was too short to carry a record type.
    #[error("Line {line}: record is too short to parse")]
    MalformedLine {
        /// 1-based line number.
        line: usize,
    },
    /// A record declared more payload bytes than it carried.
    ///
    /// This is the intentional deviation from the source, which panics here.
    #[error("Line {line}: declared byte count {declared} exceeds available payload {available}")]
    RecordTooShort {
        /// 1-based line number.
        line: usize,
        /// Byte count declared by the record.
        declared: usize,
        /// Payload bytes actually present.
        available: usize,
    },
    /// The contiguous address span would exceed [`MAX_FIRMWARE_SPAN`].
    #[error("Address span {span} bytes exceeds the {limit} byte limit")]
    AddressRangeTooLarge {
        /// Requested span in bytes.
        span: usize,
        /// Configured limit.
        limit: usize,
    },
}

// ---------------------------------------------------------------------------
// Format detection
// ---------------------------------------------------------------------------

/// Returns `true` when the leading slice looks like ASCII text lines rather than
/// raw binary firmware (which may happen to start with `0x3A` or `0x53`).
fn looks_like_ascii_container(data: &[u8]) -> bool {
    let sample_len = data.len().min(600);
    let sample = &data[..sample_len];
    if !sample
        .iter()
        .all(|&b| b.is_ascii_graphic() || b == b' ' || b == b'\t' || b == b'\r' || b == b'\n')
    {
        return false;
    }
    // Real Intel HEX / S-Record files terminate record lines well within 600 bytes.
    if data.len() > 600 && !sample.iter().any(|&b| b == b'\n' || b == b'\r') {
        return false;
    }
    true
}

/// Validates line-1 syntax and checksum strictly so raw ASCII/binary blobs are not
/// confused with Intel HEX / S-Record during smart file inspection.
pub fn sniff_valid_hex_or_srec(data: &[u8]) -> FirmwareFormat {
    if !looks_like_ascii_container(data) {
        return FirmwareFormat::RawBinary;
    }
    let Ok(text) = std::str::from_utf8(&data[..data.len().min(4096)]) else {
        return FirmwareFormat::RawBinary;
    };
    let first_line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with(';') && !l.starts_with('$'));
    let Some(first_line) = first_line else {
        return FirmwareFormat::RawBinary;
    };
    if let Some(hex_str) = first_line.strip_prefix(':') {
        if hex_str.len() >= 10
            && hex_str.len().is_multiple_of(2)
            && hex_str.bytes().all(|b| b.is_ascii_hexdigit())
        {
            let bytes: Vec<u8> = (0..hex_str.len())
                .step_by(2)
                .filter_map(|i| u8::from_str_radix(&hex_str[i..i + 2], 16).ok())
                .collect();
            if bytes.len() >= 5
                && bytes.len() == 5 + bytes[0] as usize
                && bytes.iter().fold(0u8, |a, &b| a.wrapping_add(b)) == 0
            {
                return FirmwareFormat::IntelHex;
            }
        }
        return FirmwareFormat::RawBinary;
    }
    if let Some(rest) = first_line.strip_prefix('S') {
        let rb = rest.as_bytes();
        if rb.len() >= 5
            && rb[0].is_ascii_digit()
            && rb[1..].len().is_multiple_of(2)
            && rb[1..].iter().all(|b| b.is_ascii_hexdigit())
        {
            let hex_payload = &rest[1..];
            let bytes: Vec<u8> = (0..hex_payload.len())
                .step_by(2)
                .filter_map(|i| u8::from_str_radix(&hex_payload[i..i + 2], 16).ok())
                .collect();
            if !bytes.is_empty()
                && bytes.len() == bytes[0] as usize + 1
                && bytes.iter().fold(0u8, |a, &b| a.wrapping_add(b)) == 0xFF
            {
                return FirmwareFormat::SRecord;
            }
        }
    }
    FirmwareFormat::RawBinary
}

/// Classifies `data` as Intel HEX, S-Record, or raw binary.
///
/// Detection inspects the first non-whitespace byte of ASCII-line containers:
/// `:` selects Intel HEX and `S` selects S-Record. Raw binary images starting
/// with `0x3A` or `0x53` containing non-text bytes are returned as [`FirmwareFormat::RawBinary`].
pub fn detect_format(data: &[u8]) -> FirmwareFormat {
    if !looks_like_ascii_container(data) {
        return FirmwareFormat::RawBinary;
    }
    if let Ok(text) = std::str::from_utf8(&data[..data.len().min(4096)]) {
        if let Some(line) = text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with(';') && !l.starts_with('$'))
        {
            return match line.as_bytes().first() {
                Some(b':') => FirmwareFormat::IntelHex,
                Some(b'S') => FirmwareFormat::SRecord,
                _ => FirmwareFormat::RawBinary,
            };
        }
    }
    match data.iter().find(|b| !b.is_ascii_whitespace()) {
        Some(b':') => FirmwareFormat::IntelHex,
        Some(b'S') => FirmwareFormat::SRecord,
        _ => FirmwareFormat::RawBinary,
    }
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Decodes a whitespace-tolerant hex string (even number of nibbles) into bytes.
pub fn decode_hex_bytes(hex: &str) -> Result<Vec<u8>, String> {
    let clean: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if !clean.len().is_multiple_of(2) {
        return Err("Hex string must contain an even number of nibbles".to_string());
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for pair in clean.as_bytes().as_chunks::<2>().0 {
        let s = std::str::from_utf8(pair).map_err(|e| e.to_string())?;
        let b = u8::from_str_radix(s, 16).map_err(|e| format!("Invalid hex byte '{s}': {e}"))?;
        out.push(b);
    }
    Ok(out)
}

fn decode_ascii_hex_pairs_into(hex_str: &str, out: &mut Vec<u8>) -> Result<(), String> {
    out.clear();
    let bytes = hex_str.as_bytes();
    for i in (0..bytes.len()).step_by(2) {
        let s = std::str::from_utf8(&bytes[i..i + 2]).map_err(|e| e.to_string())?;
        let b = u8::from_str_radix(s, 16).map_err(|e| e.to_string())?;
        out.push(b);
    }
    Ok(())
}

#[derive(Default)]
struct SparseMemoryBuffer {
    segments: Vec<(u32, Vec<u8>)>,
    min_addr: u32,
    max_addr: u32,
    has_data: bool,
}

impl SparseMemoryBuffer {
    fn write_slice(&mut self, addr: u32, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let Some(last_off) = addr.checked_add((data.len() - 1) as u32) else {
            let head_len = (u32::MAX - addr) as usize + 1;
            self.write_slice(addr, &data[..head_len]);
            self.write_slice(0, &data[head_len..]);
            return;
        };
        if !self.has_data {
            self.min_addr = addr;
            self.max_addr = last_off;
            self.has_data = true;
        } else {
            self.min_addr = self.min_addr.min(addr);
            self.max_addr = self.max_addr.max(last_off);
        }
        if let Some((seg_start, seg_buf)) = self.segments.last_mut() {
            if seg_start.checked_add(seg_buf.len() as u32) == Some(addr) {
                seg_buf.extend_from_slice(data);
                return;
            }
        }
        self.segments.push((addr, data.to_vec()));
    }

    fn into_coalesced_segments(mut self) -> Vec<FirmwareSegment> {
        if self.segments.is_empty() {
            return Vec::new();
        }
        self.segments.sort_by_key(|(addr, _)| *addr);
        let mut out: Vec<FirmwareSegment> = Vec::new();
        for (start, data) in self.segments {
            if data.is_empty() {
                continue;
            }
            if let Some(prev) = out.last_mut() {
                let prev_end = prev.start_address as u64 + prev.data.len() as u64;
                let cur_start = start as u64;
                if cur_start <= prev_end {
                    let overlap = (prev_end - cur_start) as usize;
                    let off = (cur_start - prev.start_address as u64) as usize;
                    if overlap >= data.len() {
                        prev.data[off..off + data.len()].copy_from_slice(&data);
                    } else {
                        prev.data[off..].copy_from_slice(&data[..overlap]);
                        prev.data.extend_from_slice(&data[overlap..]);
                    }
                    continue;
                }
            }
            out.push(FirmwareSegment {
                start_address: start,
                data,
            });
        }
        out
    }
}

fn build_sparse_ingest_result(
    format: FirmwareFormat,
    memory: SparseMemoryBuffer,
    record_count: usize,
    entry_point: Option<u32>,
    pad_byte: u8,
) -> Result<SparseHexIngestResult, HexIngestError> {
    if !memory.has_data {
        return Ok(SparseHexIngestResult {
            format,
            segments: Vec::new(),
            base_address: None,
            bytes: Vec::new(),
            primary_segment_index: 0,
            total_payload_bytes: 0,
            address_span: 0,
            sparse_truncated_flat: false,
            omitted_segments: Vec::new(),
            warnings: Vec::new(),
            record_count,
            entry_point,
        });
    }

    let address_span = (memory.max_addr as u64)
        .checked_sub(memory.min_addr as u64)
        .and_then(|d| d.checked_add(1))
        .unwrap_or(u64::MAX);
    let segments = memory.into_coalesced_segments();
    let total_payload_bytes: usize = segments.iter().map(|s| s.data.len()).sum();
    if total_payload_bytes > MAX_FIRMWARE_SPAN {
        return Err(HexIngestError::AddressRangeTooLarge {
            span: total_payload_bytes,
            limit: MAX_FIRMWARE_SPAN,
        });
    }

    if address_span <= MAX_FIRMWARE_SPAN as u64 {
        let min_addr = segments.first().map(|s| s.start_address).unwrap_or(0);
        let mut flat = vec![pad_byte; address_span as usize];
        for seg in &segments {
            let off = (seg.start_address - min_addr) as usize;
            flat[off..off + seg.data.len()].copy_from_slice(&seg.data);
        }
        return Ok(SparseHexIngestResult {
            format,
            segments,
            base_address: Some(min_addr),
            bytes: flat,
            primary_segment_index: 0,
            total_payload_bytes,
            address_span,
            sparse_truncated_flat: false,
            omitted_segments: Vec::new(),
            warnings: Vec::new(),
            record_count,
            entry_point,
        });
    }

    let primary_idx = segments
        .iter()
        .enumerate()
        .max_by_key(|(_, s)| (s.data.len(), s.start_address))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let primary = &segments[primary_idx];
    let mut cluster_indices = vec![primary_idx];
    let mut cluster_min = primary.start_address as u64;
    let mut cluster_max_excl = cluster_min + primary.data.len() as u64;
    for (idx, seg) in segments.iter().enumerate() {
        if idx == primary_idx {
            continue;
        }
        let s = seg.start_address as u64;
        let e = s + seg.data.len() as u64;
        let cand_min = cluster_min.min(s);
        let cand_max = cluster_max_excl.max(e);
        if cand_max.saturating_sub(cand_min) <= MAX_FIRMWARE_SPAN as u64 {
            cluster_min = cand_min;
            cluster_max_excl = cand_max;
            cluster_indices.push(idx);
        }
    }

    let flat_len = (cluster_max_excl - cluster_min) as usize;
    let mut flat = vec![pad_byte; flat_len];
    for &idx in &cluster_indices {
        let seg = &segments[idx];
        let off = (seg.start_address as u64 - cluster_min) as usize;
        flat[off..off + seg.data.len()].copy_from_slice(&seg.data);
    }

    let omitted: Vec<(u32, usize)> = segments
        .iter()
        .enumerate()
        .filter(|(idx, _)| !cluster_indices.contains(idx))
        .map(|(_, seg)| (seg.start_address, seg.data.len()))
        .collect();
    let omitted_desc: Vec<String> = omitted
        .iter()
        .map(|(a, len)| format!("0x{a:08X} ({len} B)"))
        .collect();
    let warnings = vec![format!(
        "Sparse firmware span {} B exceeds {} B flat buffer limit; loaded primary contiguous region 0x{:08X}..0x{:08X} ({} B) and preserved {} total segments (excluded from flat buffer: {})",
        address_span,
        MAX_FIRMWARE_SPAN,
        cluster_min as u32,
        (cluster_max_excl - 1) as u32,
        flat.len(),
        segments.len(),
        omitted_desc.join(", "),
    )];

    Ok(SparseHexIngestResult {
        format,
        segments,
        base_address: Some(cluster_min as u32),
        bytes: flat,
        primary_segment_index: primary_idx,
        total_payload_bytes,
        address_span,
        sparse_truncated_flat: !omitted.is_empty(),
        omitted_segments: omitted,
        warnings,
        record_count,
        entry_point,
    })
}

/// Converts sparse segments into a contiguous vector, enforcing the span limit.
///
/// Returns `None` for the base address when no data records were seen.
fn flatten(
    memory: SparseMemoryBuffer,
    pad_byte: u8,
) -> Result<(Option<u32>, Vec<u8>), HexIngestError> {
    if !memory.has_data {
        return Ok((None, Vec::new()));
    }

    let min_addr = memory.min_addr;
    let max_addr = memory.max_addr;

    let span = (max_addr as u64)
        .checked_sub(min_addr as u64)
        .and_then(|d| d.checked_add(1))
        .ok_or(HexIngestError::AddressRangeTooLarge {
            span: usize::MAX,
            limit: MAX_FIRMWARE_SPAN,
        })?;

    if span > MAX_FIRMWARE_SPAN as u64 {
        return Err(HexIngestError::AddressRangeTooLarge {
            span: span as usize,
            limit: MAX_FIRMWARE_SPAN,
        });
    }

    let total = span as usize;
    let mut flat = vec![pad_byte; total];
    for (start, data) in memory.segments {
        let off = (start - min_addr) as usize;
        flat[off..off + data.len()].copy_from_slice(&data);
    }
    Ok((Some(min_addr), flat))
}

// ---------------------------------------------------------------------------
// Intel HEX
// ---------------------------------------------------------------------------

/// Parses Intel HEX text into a contiguous buffer.
///
/// Supported record types: data (`0x00`), end-of-file (`0x01`), extended
/// segment address (`0x02`), start segment address (`0x03`), extended linear
/// address (`0x04`), start linear address (`0x05`). Unrecognised types are
/// ignored, matching the source.
///
/// Unlike the source, a record whose declared byte count exceeds the available
/// payload returns [`HexIngestError::RecordTooShort`] instead of panicking.
fn parse_hex_into_memory(
    text: &str,
) -> Result<(SparseMemoryBuffer, usize, Option<u32>), HexIngestError> {
    let mut memory = SparseMemoryBuffer::default();
    let mut bytes = Vec::with_capacity(260);
    let mut base_upper_address: u32 = 0;
    let mut entry_point: Option<u32> = None;
    let mut record_count = 0usize;

    for (idx, raw_line) in text.lines().enumerate() {
        let line_num = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('$') {
            continue;
        }
        if !line.starts_with(':') {
            return Err(HexIngestError::Hex(format!(
                "Line {}: missing leading colon ':'",
                line_num
            )));
        }
        if !line.is_ascii() {
            return Err(HexIngestError::Hex(format!(
                "Line {}: contains non-ASCII characters",
                line_num
            )));
        }

        let hex_str = &line[1..];
        if hex_str.len() < 10 || hex_str.len() % 2 != 0 {
            return Err(HexIngestError::Hex(format!(
                "Line {}: invalid line length",
                line_num
            )));
        }

        decode_ascii_hex_pairs_into(hex_str, &mut bytes).map_err(|e| {
            HexIngestError::Hex(format!("Line {}: invalid hex digit: {}", line_num, e))
        })?;

        // Two's complement checksum: sum of all bytes (incl. checksum) == 0.
        let sum: u8 = bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
        if sum != 0 {
            return Err(HexIngestError::Hex(format!(
                "Line {}: checksum mismatch (sum = 0x{:02X})",
                line_num, sum
            )));
        }

        let byte_count = bytes[0] as usize;

        // Every Intel HEX record requires len(1) + addr(2) + type(1) + data[byte_count] + checksum(1).
        if bytes.len() < 5 + byte_count {
            return Err(HexIngestError::RecordTooShort {
                line: line_num,
                declared: byte_count,
                available: bytes.len().saturating_sub(5),
            });
        }
        if bytes.len() != 5 + byte_count {
            return Err(HexIngestError::Hex(format!(
                "Line {}: unexpected trailing bytes (declared {}, record bytes {})",
                line_num,
                byte_count,
                bytes.len()
            )));
        }

        let offset_addr = u16::from_be_bytes([bytes[1], bytes[2]]) as u32;
        let record_type = bytes[3];
        let data = &bytes[4..4 + byte_count];

        match record_type {
            // 0x00 = standard data; 0x10 = BMW WinKFP/SP-Daten (.0pa) block-commit payload record
            0x00 | 0x10 => {
                let full_addr = base_upper_address.wrapping_add(offset_addr);
                memory.write_slice(full_addr, data);
                record_count += 1;
            }
            0x01 => break,
            0x02 => {
                if data.len() == 2 {
                    let segment = u16::from_be_bytes([data[0], data[1]]) as u32;
                    base_upper_address = segment << 4;
                }
            }
            0x04 => {
                if data.len() == 2 {
                    let upper = u16::from_be_bytes([data[0], data[1]]) as u32;
                    base_upper_address = upper << 16;
                }
            }
            0x05 => {
                if let [a, b, c, d] = data {
                    entry_point = Some(u32::from_be_bytes([*a, *b, *c, *d]));
                }
            }
            _ => {}
        }
    }

    Ok((memory, record_count, entry_point))
}

pub fn ingest_hex_text(text: &str, pad_byte: u8) -> Result<HexIngestResult, HexIngestError> {
    let (memory, record_count, entry_point) = parse_hex_into_memory(text)?;
    let (base_address, bytes) = flatten(memory, pad_byte)?;
    Ok(HexIngestResult {
        format: FirmwareFormat::IntelHex,
        base_address,
        bytes,
        record_count,
        entry_point,
    })
}

/// Parses Intel HEX text while preserving sparse multi-region flash segments (> 64 MiB span).
pub fn ingest_hex_text_sparse(
    text: &str,
    pad_byte: u8,
) -> Result<SparseHexIngestResult, HexIngestError> {
    let (memory, record_count, entry_point) = parse_hex_into_memory(text)?;
    build_sparse_ingest_result(
        FirmwareFormat::IntelHex,
        memory,
        record_count,
        entry_point,
        pad_byte,
    )
}

// ---------------------------------------------------------------------------
// Motorola S-Record
// ---------------------------------------------------------------------------

/// Parses Motorola S-Record text into a contiguous buffer.
///
/// Supported types: `S0` header, `S1` (16-bit), `S2` (24-bit), `S3` (32-bit)
/// data, and `S7`/`S8`/`S9` termination. Other types are ignored, matching the
/// source.
///
/// Unlike the source, a line too short to carry a record type returns
/// [`HexIngestError::MalformedLine`] instead of panicking.
fn parse_srec_into_memory(
    text: &str,
) -> Result<(SparseMemoryBuffer, usize), HexIngestError> {
    let mut memory = SparseMemoryBuffer::default();
    let mut bytes = Vec::with_capacity(260);
    let mut record_count = 0usize;

    for (idx, raw_line) in text.lines().enumerate() {
        let line_num = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('$') {
            continue;
        }
        if !line.starts_with('S') {
            return Err(HexIngestError::Srec(format!(
                "Line {}: missing leading 'S'",
                line_num
            )));
        }

        // SAFETY DEVIATION: the source calls `line.chars().nth(1).unwrap()`,
        // which panics on a bare "S". Validate the shape first.
        if !line.is_ascii() || line.len() < 2 {
            return Err(HexIngestError::MalformedLine { line: line_num });
        }
        let record_type = line.as_bytes()[1] as char;

        let hex_payload = &line[2..];
        if hex_payload.len() < 4 || hex_payload.len() % 2 != 0 {
            return Err(HexIngestError::Srec(format!(
                "Line {}: invalid payload length",
                line_num
            )));
        }

        decode_ascii_hex_pairs_into(hex_payload, &mut bytes)
            .map_err(|e| HexIngestError::Srec(format!("Line {}: invalid hex: {}", line_num, e)))?;

        // One's complement checksum: sum of all bytes == 0xFF.
        let sum: u8 = bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
        if sum != 0xFF {
            return Err(HexIngestError::Srec(format!(
                "Line {}: checksum mismatch (sum = 0x{:02X}, expected 0xFF)",
                line_num, sum
            )));
        }

        let count = bytes[0] as usize;
        if bytes.len() != count + 1 {
            return Err(HexIngestError::Srec(format!(
                "Line {}: byte count field mismatch",
                line_num
            )));
        }

        match record_type {
            '0' => {}
            '1' => {
                if bytes.len() < 4 {
                    return Err(HexIngestError::RecordTooShort {
                        line: line_num,
                        declared: count,
                        available: bytes.len().saturating_sub(1),
                    });
                }
                let addr = u16::from_be_bytes([bytes[1], bytes[2]]) as u32;
                let data = &bytes[3..bytes.len() - 1];
                memory.write_slice(addr, data);
                record_count += 1;
            }
            '2' => {
                if bytes.len() < 5 {
                    return Err(HexIngestError::RecordTooShort {
                        line: line_num,
                        declared: count,
                        available: bytes.len().saturating_sub(1),
                    });
                }
                let addr = ((bytes[1] as u32) << 16) | ((bytes[2] as u32) << 8) | (bytes[3] as u32);
                let data = &bytes[4..bytes.len() - 1];
                memory.write_slice(addr, data);
                record_count += 1;
            }
            '3' => {
                if bytes.len() < 6 {
                    return Err(HexIngestError::RecordTooShort {
                        line: line_num,
                        declared: count,
                        available: bytes.len().saturating_sub(1),
                    });
                }
                let addr = u32::from_be_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
                let data = &bytes[5..bytes.len() - 1];
                memory.write_slice(addr, data);
                record_count += 1;
            }
            '7' | '8' | '9' => break,
            _ => {}
        }
    }

    Ok((memory, record_count))
}

pub fn ingest_srec_text(text: &str, pad_byte: u8) -> Result<HexIngestResult, HexIngestError> {
    let (memory, record_count) = parse_srec_into_memory(text)?;
    let (base_address, bytes) = flatten(memory, pad_byte)?;
    Ok(HexIngestResult {
        format: FirmwareFormat::SRecord,
        base_address,
        bytes,
        record_count,
        entry_point: None,
    })
}

/// Parses Motorola S-Record text while preserving sparse segments.
pub fn ingest_srec_text_sparse(
    text: &str,
    pad_byte: u8,
) -> Result<SparseHexIngestResult, HexIngestError> {
    let (memory, record_count) = parse_srec_into_memory(text)?;
    build_sparse_ingest_result(FirmwareFormat::SRecord, memory, record_count, None, pad_byte)
}

// ---------------------------------------------------------------------------
// Unified entry point
// ---------------------------------------------------------------------------

/// Detects the container format and parses accordingly.
///
/// Raw binary input is returned byte-for-byte unchanged with
/// [`FirmwareFormat::RawBinary`]. Text that begins with `:` or `S` is always
/// treated as HEX/SREC and will surface a parse error rather than being
/// compared as ASCII.
pub fn ingest_firmware(data: &[u8], pad_byte: u8) -> Result<HexIngestResult, HexIngestError> {
    match detect_format(data) {
        FirmwareFormat::IntelHex => {
            let text = std::str::from_utf8(data)
                .map_err(|e| HexIngestError::Hex(format!("input is not valid UTF-8: {}", e)))?;
            ingest_hex_text(text, pad_byte)
        }
        FirmwareFormat::SRecord => {
            let text = std::str::from_utf8(data)
                .map_err(|e| HexIngestError::Srec(format!("input is not valid UTF-8: {}", e)))?;
            ingest_srec_text(text, pad_byte)
        }
        FirmwareFormat::RawBinary => Ok(HexIngestResult {
            format: FirmwareFormat::RawBinary,
            // A raw BIN has no inherent absolute address.
            base_address: None,
            bytes: data.to_vec(),
            record_count: 0,
            entry_point: None,
        }),
    }
}

/// Sparse-aware container ingest preserving discontiguous multi-region flash segments
/// (e.g. TriCore MG1/MD1 `.hex` spanning > 64 MiB) without failing or allocating > 64 MiB.
pub fn ingest_firmware_sparse(
    data: &[u8],
    pad_byte: u8,
) -> Result<SparseHexIngestResult, HexIngestError> {
    match detect_format(data) {
        FirmwareFormat::IntelHex => {
            let text = std::str::from_utf8(data)
                .map_err(|e| HexIngestError::Hex(format!("input is not valid UTF-8: {}", e)))?;
            ingest_hex_text_sparse(text, pad_byte)
        }
        FirmwareFormat::SRecord => {
            let text = std::str::from_utf8(data)
                .map_err(|e| HexIngestError::Srec(format!("input is not valid UTF-8: {}", e)))?;
            ingest_srec_text_sparse(text, pad_byte)
        }
        FirmwareFormat::RawBinary => Ok(SparseHexIngestResult {
            format: FirmwareFormat::RawBinary,
            segments: if data.is_empty() {
                Vec::new()
            } else {
                vec![FirmwareSegment {
                    start_address: 0,
                    data: data.to_vec(),
                }]
            },
            base_address: None,
            bytes: data.to_vec(),
            primary_segment_index: 0,
            total_payload_bytes: data.len(),
            address_span: data.len() as u64,
            sparse_truncated_flat: false,
            omitted_segments: Vec::new(),
            warnings: Vec::new(),
            record_count: 0,
            entry_point: None,
        }),
    }
}
