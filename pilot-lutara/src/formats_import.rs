//! Offline calibration definition and container importers reusing `kivi-scanner` and `kivi-formats`.
//!
//! Safety invariants:
//! - Every imported `MapDef` passes through `validate_and_dedup_maps` against the active ROM size.
//! - Out-of-bounds, overflowed, or unsupported definitions are forced `read_only = true`.
//! - Firmware containers (`.vbf`, `.frf`, `.sgo`, `.odx`) are inspected read-only; never flashed.

use std::fs;
use std::path::Path;

use kivi_core::ingest::MAX_BINARY_SIZE;
use kivi_core::types::{DType, Endian};
use kivi_defs::csv_import::parse_delimited_xdf;
use kivi_defs::ecu_ini::parse_ecu_ini;
use kivi_defs::ecu_xml::parse_ecu_xml_for_rom;
use kivi_defs::kivi_json::maps_to_json;
use kivi_defs::model::{Definitions, MapDef, MapKind, Scaling};
use kivi_defs::xdf::definitions_to_workspace_maps;
use kivi_defs::xdf_export::export_xdf_definitions;
use kivi_formats::container::{frf_plaintext_kind, FrfPlaintext, SgoContainer};
use kivi_formats::odx_flash::parse_odx_flash;
use kivi_formats::ols_project::{parse_ols, OlsMap};
use kivi_formats::vbf::parse_vbf_segments;
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::kp_parse::{parse_kp_any, KpParsedAny};

use crate::xdf_import::{validate_and_dedup_maps, XdfValidationReport, MAX_DEF_FILE_BYTES};

/// Read-only inspection report for OEM firmware container files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerSummary {
    pub kind: String,
    pub file_name: String,
    pub segments: usize,
    pub total_bytes: usize,
    pub detail: String,
    pub extracted_rom: Option<Vec<u8>>,
}

/// Result of importing a WinOLS `.ols` project file offline.
#[derive(Clone, Debug)]
pub struct OlsImportOutcome {
    pub rom_name: String,
    pub rom_bytes: Option<Vec<u8>>,
    pub defs: Vec<MapDef>,
    pub report: XdfValidationReport,
}

fn read_bounded_bytes(path: &Path, max_bytes: usize, label: &str) -> Result<Vec<u8>, String> {
    let meta =
        fs::metadata(path).map_err(|e| format!("Cannot inspect '{}': {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("'{}' is not a regular file", path.display()));
    }
    if meta.len() == 0 {
        return Err(format!("{label} file is empty (0 bytes)"));
    }
    if meta.len() > max_bytes as u64 {
        return Err(format!(
            "{label} file exceeds {} MiB safety limit",
            max_bytes / (1024 * 1024)
        ));
    }
    fs::read(path).map_err(|e| format!("Failed reading '{}': {e}", path.display()))
}

fn read_bounded_text(path: &Path, max_bytes: usize, label: &str) -> Result<String, String> {
    let bytes = read_bounded_bytes(path, max_bytes, label)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Imports and validates an ASAP2 `.a2l` file against `rom_len`.
pub fn import_a2l_from_path(
    path: &Path,
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let text = read_bounded_text(path, MAX_DEF_FILE_BYTES, "A2L")?;
    parse_a2l_str_validated_len(&text, rom_len)
}

/// Parses ASAP2 `.a2l` text using `kivi_scanner::a2l_parse::A2lDocument::to_definitions`
/// and locks invalid/OOB maps read-only.
#[cfg(test)]
pub fn parse_a2l_str_validated(
    src: &str,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    parse_a2l_str_validated_len(src, rom_bytes.len())
}

pub fn parse_a2l_str_validated_len(
    src: &str,
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if src.trim().is_empty() {
        return Err("A2L input is empty".to_owned());
    }
    if src.len() > MAX_DEF_FILE_BYTES {
        return Err("A2L input exceeds 32 MiB safety limit".to_owned());
    }
    let doc = parse_a2l(src).map_err(|e| format!("A2L parse error: {e:?}"))?;
    let translator = doc.build_translator_for_rom(rom_len);
    let mut report = XdfValidationReport::default();
    for diag in &doc.diagnostics {
        report.warning_count += 1;
        if report.diagnostics.len() < 64 {
            report.diagnostics.push(diag.clone());
        }
    }
    let maps = flatten_definitions(doc.to_definitions(translator.as_ref()), "a2l");
    let validated = validate_and_dedup_maps(maps, rom_len, &mut report);
    Ok((validated, report))
}

fn linear_equation(scale: f64, offset: f64) -> String {
    if !scale.is_finite() || !offset.is_finite() {
        return "X".to_owned();
    }
    if (scale - 1.0).abs() < 1e-12 && offset.abs() < 1e-12 {
        "X".to_owned()
    } else if offset.abs() < 1e-12 {
        format!("X * {scale}")
    } else {
        format!("(X * {scale}) + ({offset})")
    }
}

/// Imports and validates a binary or plaintext `(AR hex)` `.kp` map pack against `rom_len`.
pub fn import_kp_from_path(
    path: &Path,
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let bytes = read_bounded_bytes(path, MAX_DEF_FILE_BYTES, "KP")?;
    parse_kp_bytes_validated_len(&bytes, rom_len)
}

/// Parses `.kp` bytes via `kivi_scanner::kp_parse::parse_kp_any` and validates map bounds.
#[cfg(test)]
pub fn parse_kp_bytes_validated(
    bytes: &[u8],
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    parse_kp_bytes_validated_len(bytes, rom_bytes.len())
}

pub fn parse_kp_bytes_validated_len(
    bytes: &[u8],
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if bytes.is_empty() {
        return Err("KP input is empty".to_owned());
    }
    if bytes.len() > MAX_DEF_FILE_BYTES {
        return Err("KP input exceeds 32 MiB safety limit".to_owned());
    }
    let parsed = parse_kp_any(bytes)?;
    let mut report = XdfValidationReport::default();
    let maps = match parsed {
        KpParsedAny::Binary(kp) => flatten_definitions(kp.to_definitions(), "kp"),
        KpParsedAny::PlaintextAr(pack) => {
            if let Some(ecu) = pack.declared_ecu {
                if report.diagnostics.len() < 64 {
                    report.diagnostics.push(format!("KP declared ECU: {ecu}"));
                }
            }
            pack.maps
                .iter()
                .enumerate()
                .map(|(idx, entry)| MapDef {
                    id: format!("kp_ar_{idx:04}_{:X}", entry.address),
                    name: entry.name.clone(),
                    category: "KP (AR)".to_owned(),
                    address: entry.address as usize,
                    rows: 1,
                    cols: 1,
                    dtype: DType::U8,
                    endian: Endian::Big,
                    scaling: Scaling {
                        equation: "X".to_owned(),
                        unit: entry.unit.clone(),
                        decimals: 0,
                    },
                    kind: MapKind::Constant,
                    origin: Some("kp_ar".to_owned()),
                    read_only: true,
                    ..MapDef::default()
                })
                .collect()
        }
    };
    let validated = validate_and_dedup_maps(maps, rom_len, &mut report);
    Ok((validated, report))
}

/// Imports and validates a Bosch DAMOS (`.dam`) definition file against `rom_len`.
pub fn import_damos_from_path(
    path: &Path,
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let text = read_bounded_text(path, MAX_DEF_FILE_BYTES, "DAMOS")?;
    parse_damos_str_validated_len(&text, rom_len)
}

/// Parses DAMOS text via `kivi_scanner::damos_parse::parse_damos` and validates map bounds.
#[cfg(test)]
pub fn parse_damos_str_validated(
    src: &str,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    parse_damos_str_validated_len(src, rom_bytes.len())
}

pub fn parse_damos_str_validated_len(
    src: &str,
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if src.trim().is_empty() {
        return Err("DAMOS input is empty".to_owned());
    }
    if src.len() > MAX_DEF_FILE_BYTES {
        return Err("DAMOS input exceeds 32 MiB safety limit".to_owned());
    }
    let doc = parse_damos(src).map_err(|e| format!("DAMOS parse error: {e:?}"))?;
    let lock_ro = doc.verified_byte_order().is_none();
    let mut maps = flatten_definitions(
        doc.to_definitions_with_endian(doc.base_address, Some(Endian::Big)),
        "damos",
    );
    if lock_ro {
        for m in &mut maps {
            m.read_only = true;
        }
    }
    let mut report = XdfValidationReport::default();
    let validated = validate_and_dedup_maps(maps, rom_len, &mut report);
    Ok((validated, report))
}

fn ols_map_to_def(idx: usize, m: &OlsMap) -> MapDef {
    let dtype = match (m.data_size, m.data_signed) {
        (2, true) => DType::I16,
        (2, false) => DType::U16,
        (4, true) => DType::I32,
        (4, false) => DType::U32,
        (_, true) => DType::I8,
        _ => DType::U8,
    };
    let endian = if m.cell_big_endian {
        Endian::Big
    } else {
        Endian::Little
    };
    let rows = m.ny.max(1);
    let cols = m.nx.max(1);
    let kind = if rows == 1 && cols == 1 {
        MapKind::Constant
    } else if rows == 1 {
        MapKind::Function
    } else {
        MapKind::Table
    };
    let eq = if m.has_scaling {
        linear_equation(m.scale, m.offset)
    } else {
        "X".to_owned()
    };
    MapDef {
        id: format!("ols_{idx:04}_{:X}", m.address),
        name: if m.name.trim().is_empty() {
            format!("OLS Map {idx}")
        } else {
            m.name.trim().to_owned()
        },
        category: "OLS".to_owned(),
        address: m.address as usize,
        rows,
        cols,
        dtype,
        endian,
        column_major: m.column_major,
        scaling: Scaling {
            equation: eq,
            unit: m.unit.clone(),
            decimals: 2,
        },
        description: m.description.clone(),
        kind,
        origin: Some("ols".to_owned()),
        ..MapDef::default()
    }
}

/// Imports a WinOLS `.ols` project file offline (read-only extraction).
pub fn import_ols_from_path(path: &Path) -> Result<OlsImportOutcome, String> {
    let bytes = read_bounded_bytes(path, MAX_BINARY_SIZE, "OLS")?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "project.ols".to_owned());
    parse_ols_bytes_validated(&bytes, &name)
}

/// Parses raw `.ols` bytes via `kivi_formats::ols_project::parse_ols`.
pub fn parse_ols_bytes_validated(
    bytes: &[u8],
    fallback_name: &str,
) -> Result<OlsImportOutcome, String> {
    if bytes.is_empty() {
        return Err("OLS input is empty".to_owned());
    }
    if bytes.len() > MAX_BINARY_SIZE {
        return Err("OLS input exceeds 64 MiB safety limit".to_owned());
    }
    let proj = parse_ols(bytes)?;
    let primary = proj.versions.first();
    let rom_bytes = primary
        .filter(|v| !v.rom_data.is_empty())
        .map(|v| v.rom_data.clone());
    let rom_name = primary
        .map(|v| v.name.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name.to_owned());
    let rom_len = rom_bytes.as_deref().map_or(0, <[u8]>::len);
    let defs: Vec<MapDef> = proj
        .maps
        .iter()
        .enumerate()
        .map(|(i, m)| ols_map_to_def(i, m))
        .collect();
    let mut report = XdfValidationReport::default();
    for w in &proj.warnings {
        report.warning_count += 1;
        if report.diagnostics.len() < 64 {
            report.diagnostics.push(w.clone());
        }
    }
    let validated = validate_and_dedup_maps(defs, rom_len, &mut report);
    Ok(OlsImportOutcome {
        rom_name,
        rom_bytes,
        defs: validated,
        report,
    })
}

/// Inspects an OEM firmware container (`.vbf`, `.frf`, `.sgo`, `.odx`) strictly read-only.
pub fn inspect_oem_container_from_path(path: &Path) -> Result<ContainerSummary, String> {
    let bytes = read_bounded_bytes(path, MAX_BINARY_SIZE, "OEM container")?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "container".to_owned());
    inspect_oem_container_bytes(&ext, &name, &bytes)
}

/// Parses `.vbf` segments (CRC16-CCITT verified) or summarizes `.frf`/`.sgo`/`.odx` headers read-only.
pub fn inspect_oem_container_bytes(
    ext: &str,
    name: &str,
    bytes: &[u8],
) -> Result<ContainerSummary, String> {
    if bytes.is_empty() {
        return Err("Container file is empty".to_owned());
    }
    if bytes.len() > MAX_BINARY_SIZE {
        return Err("Container exceeds 64 MiB safety limit".to_owned());
    }
    match ext {
        "vbf" => {
            let (header, segments) =
                parse_vbf_segments(bytes).map_err(|e| format!("VBF parse error: {e}"))?;
            let total_bytes: usize = segments.iter().map(|s| s.data.len()).sum();
            let extracted_rom = segments.first().map(|s| s.data.clone());
            let first_addr = segments
                .first()
                .map(|s| format!("0x{:08X}", s.start_address))
                .unwrap_or_else(|| "none".to_owned());
            let header_line = header.lines().next().unwrap_or("vbf").trim();
            Ok(ContainerSummary {
                kind: "VBF".to_owned(),
                file_name: name.to_owned(),
                segments: segments.len(),
                total_bytes,
                detail: format!(
                    "{header_line} | {} segs | {} B | start {first_addr} | CRC16 verified (read-only)",
                    segments.len(),
                    total_bytes
                ),
                extracted_rom,
            })
        }
        "frf" => {
            let pk = frf_plaintext_kind(bytes);
            let detail = match pk {
                FrfPlaintext::Zip => {
                    format!(
                        "Plaintext ZIP payload detected ({} B, read-only)",
                        bytes.len()
                    )
                }
                FrfPlaintext::Unknown => format!(
                    "Encrypted/opaque FRF container ({} B); decryption and flashing disabled",
                    bytes.len()
                ),
            };
            Ok(ContainerSummary {
                kind: "FRF".to_owned(),
                file_name: name.to_owned(),
                segments: 0,
                total_bytes: bytes.len(),
                detail,
                extracted_rom: None,
            })
        }
        "sgo" => match SgoContainer::parse_sgo(bytes) {
            Ok(sgo) => {
                let total_block_bytes: usize = sgo.blocks.iter().map(|b| b.data.len()).sum();
                Ok(ContainerSummary {
                    kind: "SGO".to_owned(),
                    file_name: name.to_owned(),
                    segments: sgo.blocks.len(),
                    total_bytes: total_block_bytes.max(bytes.len()),
                    detail: format!(
                        "SGO parsed read-only: {} block(s), {} payload B (flashing disabled)",
                        sgo.blocks.len(),
                        total_block_bytes
                    ),
                    extracted_rom: None,
                })
            }
            Err(err) => Ok(ContainerSummary {
                kind: "SGO".to_owned(),
                file_name: name.to_owned(),
                segments: 0,
                total_bytes: bytes.len(),
                detail: format!(
                    "SGO inspected read-only ({} B; non-standard/opaque: {err})",
                    bytes.len()
                ),
                extracted_rom: None,
            }),
        },
        "odx" => match std::str::from_utf8(bytes).map(parse_odx_flash) {
            Ok(Ok(odx)) => {
                let total_block_bytes: usize = odx.flash_data.iter().map(|b| b.data.len()).sum();
                Ok(ContainerSummary {
                    kind: "ODX".to_owned(),
                    file_name: name.to_owned(),
                    segments: odx.data_blocks.len(),
                    total_bytes: total_block_bytes.max(bytes.len()),
                    detail: format!(
                        "ODX parsed read-only: {} block(s), {} payload B (flashing disabled)",
                        odx.data_blocks.len(),
                        total_block_bytes
                    ),
                    extracted_rom: None,
                })
            }
            Ok(Err(err)) => Ok(ContainerSummary {
                kind: "ODX".to_owned(),
                file_name: name.to_owned(),
                segments: 0,
                total_bytes: bytes.len(),
                detail: format!(
                    "ODX inspected read-only ({} B; parse note: {err})",
                    bytes.len()
                ),
                extracted_rom: None,
            }),
            Err(_) => Ok(ContainerSummary {
                kind: "ODX".to_owned(),
                file_name: name.to_owned(),
                segments: 0,
                total_bytes: bytes.len(),
                detail: format!(
                    "ODX binary/non-UTF-8 container ({} B; flashing disabled)",
                    bytes.len()
                ),
                extracted_rom: None,
            }),
        },
        other => Err(format!("Unsupported OEM container extension '.{other}'")),
    }
}

fn flatten_definitions(defs: Definitions, origin: &str) -> Vec<MapDef> {
    let mut out = definitions_to_workspace_maps(&defs);
    for m in &mut out {
        if m.origin.is_none() || m.origin.as_deref() == Some("definition") {
            m.origin = Some(origin.to_owned());
        }
    }
    out
}

/// Imports and validates an ECUFlash/RomRaider XML definition file against `rom_bytes`.
pub fn import_ecu_xml_from_path(
    path: &Path,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let text = read_bounded_text(path, MAX_DEF_FILE_BYTES, "ECU XML")?;
    parse_ecu_xml_str_validated(&text, rom_bytes)
}

pub fn parse_ecu_xml_str_validated(
    xml: &str,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if xml.trim().is_empty() {
        return Err("ECU XML input is empty".to_owned());
    }
    if xml.len() > MAX_DEF_FILE_BYTES {
        return Err("ECU XML input exceeds 32 MiB safety limit".to_owned());
    }
    let res = parse_ecu_xml_for_rom(xml, (!rom_bytes.is_empty()).then_some(rom_bytes))?;
    let mut report = XdfValidationReport::default();
    for w in res.warnings {
        report.warning_count += 1;
        if report.diagnostics.len() < 64 {
            report.diagnostics.push(w);
        }
    }
    let maps = flatten_definitions(res.definitions, "ecu_xml");
    Ok((
        validate_and_dedup_maps(maps, rom_bytes.len(), &mut report),
        report,
    ))
}

/// Imports and validates a TunerStudio/Speeduino/rusEFI `.ini` definition file.
pub fn import_ecu_ini_from_path(
    path: &Path,
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let text = read_bounded_text(path, MAX_DEF_FILE_BYTES, "ECU INI")?;
    parse_ecu_ini_str_validated_len(&text, rom_len)
}

#[cfg(test)]
pub fn parse_ecu_ini_str_validated(
    src: &str,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    parse_ecu_ini_str_validated_len(src, rom_bytes.len())
}

pub fn parse_ecu_ini_str_validated_len(
    src: &str,
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if src.trim().is_empty() {
        return Err("ECU INI input is empty".to_owned());
    }
    if src.len() > MAX_DEF_FILE_BYTES {
        return Err("ECU INI input exceeds 32 MiB safety limit".to_owned());
    }
    let ini = parse_ecu_ini(src, &[]);
    let mut report = XdfValidationReport::default();
    let maps = flatten_definitions(ini.to_definitions(), "ecu_ini");
    Ok((validate_and_dedup_maps(maps, rom_len, &mut report), report))
}

/// Imports and validates delimited CSV/TSV map definitions.
pub fn import_csv_defs_from_path(
    path: &Path,
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let text = read_bounded_text(path, MAX_DEF_FILE_BYTES, "CSV/TSV defs")?;
    let delim = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("tsv"))
        .then_some('\t');
    parse_csv_defs_str_validated_len(&text, delim, rom_len)
}

#[cfg(test)]
pub fn parse_csv_defs_str_validated(
    src: &str,
    delimiter: Option<char>,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    parse_csv_defs_str_validated_len(src, delimiter, rom_bytes.len())
}

pub fn parse_csv_defs_str_validated_len(
    src: &str,
    delimiter: Option<char>,
    rom_len: usize,
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if src.trim().is_empty() {
        return Err("CSV/TSV definition input is empty".to_owned());
    }
    if src.len() > MAX_DEF_FILE_BYTES {
        return Err("CSV/TSV definition input exceeds 32 MiB safety limit".to_owned());
    }
    let defs = parse_delimited_xdf(src, delimiter)?;
    let mut report = XdfValidationReport::default();
    let maps = flatten_definitions(defs, "csv");
    Ok((validate_and_dedup_maps(maps, rom_len, &mut report), report))
}

/// Atomically exports active map definitions as TunerPro XDF 1.70 XML.
pub fn export_defs_to_xdf_atomic(
    dest: &Path,
    source_path: Option<&Path>,
    title: &str,
    maps: &[MapDef],
    overwrite: bool,
) -> Result<usize, crate::file_workflow::SaveError> {
    let defs = Definitions {
        maps: maps.to_vec(),
        ..Definitions::default()
    };
    let xml = export_xdf_definitions(&defs, title);
    crate::file_workflow::write_bytes_atomic(xml.as_bytes(), source_path, dest, overwrite)
}

/// Atomically exports active map definitions as kivi-JSON.
pub fn export_defs_to_json_atomic(
    dest: &Path,
    source_path: Option<&Path>,
    maps: &[MapDef],
    overwrite: bool,
) -> Result<usize, crate::file_workflow::SaveError> {
    let json = maps_to_json(maps)
        .map_err(|e| crate::file_workflow::SaveError::Io(format!("JSON export failed: {e}")))?;
    crate::file_workflow::write_bytes_atomic(json.as_bytes(), source_path, dest, overwrite)
}
