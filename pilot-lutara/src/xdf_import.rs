//! XDF and kivi-JSON definition importer reusing `kivi_defs` parsers and validators.
//!
//! Enforces strict size limits, structural validation against the associated ROM length,
//! duplicate-ID deduplication, and explicit diagnostics. Invalid or out-of-bounds maps
//! are never exposed as editable.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use kivi_core::memory_map::MemoryMap;
use kivi_defs::definition::{
    resolve_address, validate_map_structure, DeclaredAddress, StructureStatus,
};
use kivi_defs::expr::evaluate_scaling;
use kivi_defs::kivi_json::maps_from_json;
use kivi_defs::model::{
    checked_axis_element_byte_offset, AxisDef, AxisProvenance, MapDef, MapKind,
};
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_maps_axes_from_rom, parse_xdf_full_with_warnings,
};

/// Hard upper bound for XDF/JSON definition input bytes (32 MiB).
pub const MAX_DEF_FILE_BYTES: usize = 32 * 1024 * 1024;
/// Maximum XML element nesting depth allowed before rejecting pathological XDF files.
pub const MAX_XML_NESTING_DEPTH: usize = 64;
/// Maximum diagnostics retained per import report to bound UI memory.
const MAX_REPORT_DIAGNOSTICS: usize = 64;

/// Fast zero-DOM pre-scan rejecting deeply nested or unbalanced pathological XML.
fn check_xml_nesting_depth(bytes: &[u8], max_depth: usize) -> Result<(), String> {
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let rest = &bytes[i..];
            if rest.starts_with(b"<!--") {
                if let Some(end) = rest[4..].windows(3).position(|w| w == b"-->") {
                    i += 4 + end + 3;
                    continue;
                }
                return Err("Malformed XML comment".to_owned());
            }
            if rest.starts_with(b"<![CDATA[") {
                if let Some(end) = rest[9..].windows(3).position(|w| w == b"]]>") {
                    i += 9 + end + 3;
                    continue;
                }
                return Err("Malformed XML CDATA section".to_owned());
            }
            if rest.starts_with(b"<?") || rest.starts_with(b"<!") {
                if let Some(end) = rest.iter().position(|&b| b == b'>') {
                    i += end + 1;
                    continue;
                }
                return Err("Malformed XML declaration".to_owned());
            }
            let Some(end) = rest.iter().position(|&b| b == b'>') else {
                return Err("Unclosed XML tag".to_owned());
            };
            let is_close = rest.get(1) == Some(&b'/');
            let is_self = end > 1 && rest[end - 1] == b'/';
            if is_close {
                depth = depth.saturating_sub(1);
            } else if !is_self {
                depth = depth.saturating_add(1);
                if depth > max_depth {
                    return Err(format!("XML nesting depth exceeds limit ({max_depth})"));
                }
            }
            i += end + 1;
            continue;
        }
        i += 1;
    }
    Ok(())
}

/// Validation summary produced whenever definitions are imported or associated.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XdfValidationReport {
    pub total_parsed: usize,
    pub valid_count: usize,
    pub warning_count: usize,
    pub rejected_count: usize,
    pub duplicate_ids: usize,
    pub diagnostics: Vec<String>,
}

impl XdfValidationReport {
    fn push_diag(&mut self, msg: String) {
        if self.diagnostics.len() < MAX_REPORT_DIAGNOSTICS {
            self.diagnostics.push(msg);
        }
    }

    pub fn summary_line(&self) -> String {
        format!(
            "{} valid / {} read-only / {} dup / {} warn",
            self.valid_count, self.rejected_count, self.duplicate_ids, self.warning_count
        )
    }
}

/// Loads and validates an `.xdf` file from disk against `rom_bytes`.
pub fn load_xdf_from_path(
    path: &Path,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let meta =
        fs::metadata(path).map_err(|e| format!("Cannot inspect '{}': {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("'{}' is not a regular file", path.display()));
    }
    if meta.len() == 0 {
        return Err("Definition file is empty (0 bytes)".to_owned());
    }
    if meta.len() > MAX_DEF_FILE_BYTES as u64 {
        return Err(format!(
            "Definition file exceeds {} MiB limit",
            MAX_DEF_FILE_BYTES / (1024 * 1024)
        ));
    }
    let bytes = fs::read(path).map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
    parse_xdf_bytes_validated(&bytes, rom_bytes)
}

/// Parses and validates raw `.xdf` bytes directly via `kivi_defs::xdf`.
pub fn parse_xdf_bytes_validated(
    bytes: &[u8],
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if bytes.is_empty() {
        return Err("XDF input is empty (0 bytes)".to_owned());
    }
    if bytes.len() > MAX_DEF_FILE_BYTES {
        return Err(format!(
            "XDF input exceeds {} MiB limit",
            MAX_DEF_FILE_BYTES / (1024 * 1024)
        ));
    }
    if !bytes.starts_with(&[0x05, 0x22, 0x97]) {
        check_xml_nesting_depth(bytes, MAX_XML_NESTING_DEPTH)?;
    }
    let outcome =
        parse_xdf_full_with_warnings(bytes, None).map_err(|e| format!("XDF error: {e}"))?;
    let mut maps = definitions_to_workspace_maps(&outcome.definitions);
    if !rom_bytes.is_empty() {
        hydrate_maps_axes_from_rom(&mut maps, rom_bytes);
    }
    let mut report = XdfValidationReport::default();
    for w in outcome.warnings {
        report.warning_count += 1;
        report.push_diag(w);
    }
    let validated = validate_and_dedup_maps(maps, rom_bytes.len(), &mut report);
    Ok((validated, report))
}

/// Parses and validates `.xdf` bytes directly against a paged [`MemoryMap`] without
/// calling `rom.as_slice()`, guaranteeing `rom.flat_cache_bytes() == 0` on large ROMs.
pub fn parse_xdf_bytes_validated_for_map(
    bytes: &[u8],
    rom: &MemoryMap,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if bytes.is_empty() {
        return Err("XDF input is empty (0 bytes)".to_owned());
    }
    if bytes.len() > MAX_DEF_FILE_BYTES {
        return Err(format!(
            "XDF input exceeds {} MiB limit",
            MAX_DEF_FILE_BYTES / (1024 * 1024)
        ));
    }
    if !bytes.starts_with(&[0x05, 0x22, 0x97]) {
        check_xml_nesting_depth(bytes, MAX_XML_NESTING_DEPTH)?;
    }
    let outcome =
        parse_xdf_full_with_warnings(bytes, None).map_err(|e| format!("XDF error: {e}"))?;
    let mut maps = definitions_to_workspace_maps(&outcome.definitions);
    if !rom.is_empty() {
        for m in &mut maps {
            if let Some(ref mut x) = m.x_axis {
                hydrate_axis_from_map(x, rom);
            }
            if let Some(ref mut y) = m.y_axis {
                hydrate_axis_from_map(y, rom);
            }
        }
    }
    let mut report = XdfValidationReport::default();
    for w in outcome.warnings {
        report.warning_count += 1;
        report.push_diag(w);
    }
    let validated = validate_and_dedup_maps(maps, rom.len(), &mut report);
    Ok((validated, report))
}

fn hydrate_axis_from_map(axis: &mut AxisDef, rom: &MemoryMap) {
    let raw_prov = axis.provenance;
    let prov = axis.effective_provenance();
    axis.provenance = prov;
    if axis.address == 0 {
        if raw_prov == AxisProvenance::RomBacked && prov == AxisProvenance::Fixed {
            return;
        }
        if raw_prov == AxisProvenance::RomBacked {
            axis.values.clear();
            axis.raw_values.clear();
            axis.provenance = AxisProvenance::Missing;
        }
        return;
    }
    if axis.length == 0 || axis.length > 512 {
        return;
    }
    let mut raw_vals = Vec::with_capacity(axis.length);
    for idx in 0..axis.length {
        let Ok(off) = checked_axis_element_byte_offset(axis, idx, rom.len()) else {
            axis.values.clear();
            axis.raw_values.clear();
            return;
        };
        let Ok(v) = rom.read_value(off, axis.dtype, axis.endian) else {
            axis.values.clear();
            axis.raw_values.clear();
            return;
        };
        if !v.is_finite() {
            axis.values.clear();
            axis.raw_values.clear();
            return;
        }
        raw_vals.push(v);
    }
    let mut scaled_vals = Vec::with_capacity(axis.length);
    for &raw in &raw_vals {
        let Ok(s) = evaluate_scaling(&axis.scaling.equation, raw) else {
            axis.values.clear();
            axis.raw_values = raw_vals;
            return;
        };
        if !s.is_finite() {
            axis.values.clear();
            axis.raw_values = raw_vals;
            return;
        }
        scaled_vals.push(s);
    }
    let dec = usize::from(axis.scaling.decimals.min(6));
    axis.labels = scaled_vals.iter().map(|v| format!("{v:.dec$}")).collect();
    axis.labels_from_rom = true;
    axis.raw_values = raw_vals;
    axis.values = scaled_vals;
}

/// Loads and validates a kivi-JSON map definition file against `rom_bytes`.
pub fn load_kivi_json_from_path(
    path: &Path,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let meta =
        fs::metadata(path).map_err(|e| format!("Cannot inspect '{}': {e}", path.display()))?;
    if !meta.is_file() || meta.len() == 0 {
        return Err("JSON definition file is missing or empty".to_owned());
    }
    if meta.len() > MAX_DEF_FILE_BYTES as u64 {
        return Err("JSON definition file exceeds 32 MiB limit".to_owned());
    }
    let text = fs::read_to_string(path)
        .map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
    let maps = maps_from_json(&text).map_err(|e| format!("Invalid kivi JSON: {e}"))?;
    let mut report = XdfValidationReport::default();
    let validated = validate_and_dedup_maps(maps, rom_bytes.len(), &mut report);
    Ok((validated, report))
}

/// Validates every map against `bin_len` and deduplicates duplicate IDs.
/// Out-of-bounds, overflowed, or non-invertible maps are forced `read_only = true`
/// and counted under `rejected_count` so invalid metadata is never silently editable.
pub fn validate_and_dedup_maps(
    maps: Vec<MapDef>,
    bin_len: usize,
    report: &mut XdfValidationReport,
) -> Vec<MapDef> {
    let mut seen_ids = HashSet::with_capacity(maps.len());
    let mut seen_unique_ids = HashSet::with_capacity(maps.len());
    let mut out = Vec::with_capacity(maps.len());
    report.total_parsed = maps.len();

    for (idx, mut map) in maps.into_iter().enumerate() {
        if map.id.trim().is_empty() {
            map.id = format!("map_{idx:04}");
            report.warning_count += 1;
            report.push_diag(format!(
                "Assigned fallback id '{}' to '{}'",
                map.id, map.name
            ));
        }
        let mut is_dup = !seen_ids.insert(map.id.clone());
        if is_dup {
            let orig_id = map.id.clone();
            map.id = format!("{orig_id}__dup_{idx}");
            seen_ids.insert(map.id.clone());
            report.push_diag(format!(
                "Duplicate map id '{orig_id}' renamed to '{}'",
                map.id
            ));
        }
        if let Some(uid) = map.unique_id.as_deref().filter(|s| !s.trim().is_empty()) {
            if !seen_unique_ids.insert(uid.to_ascii_lowercase()) {
                is_dup = true;
                report.push_diag(format!(
                    "Duplicate XDF uniqueid '{uid}' on '{}' (map id '{}')",
                    map.name, map.id
                ));
            }
        }
        if is_dup {
            report.duplicate_ids += 1;
            report.warning_count += 1;
        }
        if map.category.trim().is_empty() {
            map.category = "Uncategorized".to_owned();
        }
        if map.kind == MapKind::Flag && map.bit_mask.is_none() {
            map.bit_mask = Some(0xFFFF);
        }

        let declared = match u32::try_from(map.address) {
            Ok(a) => DeclaredAddress::file_offset(a as usize),
            Err(_) => {
                map.read_only = true;
                report.rejected_count += 1;
                report.push_diag(format!(
                    "'{}' address 0x{:X} exceeds 32-bit file offset",
                    map.name, map.address
                ));
                out.push(map);
                continue;
            }
        };
        let resolved = resolve_address(declared, None, "XdfFileOffset", false, bin_len);
        match validate_map_structure(&map, &resolved, bin_len) {
            StructureStatus::Complete => {
                report.valid_count += 1;
            }
            StructureStatus::ChecksFailed { failures } => {
                map.read_only = true;
                report.rejected_count += 1;
                report.push_diag(format!(
                    "'{}' locked read-only: {:?}",
                    map.name,
                    failures.first()
                ));
            }
            other => {
                map.read_only = true;
                report.warning_count += 1;
                report.push_diag(format!("'{}' locked read-only: {other:?}", map.name));
            }
        }
        out.push(map);
    }

    out
}
