//! Offline calibration definition and container importers reusing `kivi-scanner` and `kivi-formats`.
//!
//! Safety invariants:
//! - Every imported `MapDef` passes through `validate_and_dedup_maps` against the active ROM size.
//! - Out-of-bounds, overflowed, or unsupported definitions are forced `read_only = true`.
//! - Firmware containers (`.vbf`, `.frf`, `.sgo`, `.odx`) are inspected read-only; never flashed.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use kivi_core::address_translation::cpu_to_raw;
use kivi_core::ingest::MAX_BINARY_SIZE;
use kivi_core::types::{DType, Endian};
use kivi_defs::csv_import::parse_delimited_xdf;
use kivi_defs::ecu_ini::parse_ecu_ini;
use kivi_defs::ecu_xml::parse_ecu_xml_for_rom;
use kivi_defs::kivi_json::maps_to_json;
use kivi_defs::model::{Definitions, MapDef, MapKind, Scaling};
use kivi_defs::xdf_export::export_xdf_definitions;
use kivi_formats::container::{frf_plaintext_kind, FrfPlaintext, SgoContainer};
use kivi_formats::odx_flash::parse_odx_flash;
use kivi_formats::ols_project::{parse_ols, OlsMap};
use kivi_formats::vbf::parse_vbf_segments;
use kivi_scanner::a2l_parse::{parse_a2l, A2lCharacteristicType, A2lDocument, A2lRecordLayout};
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::kp_parse::{parse_kp_any, KpBinaryMap, KpParsedAny};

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

fn dtype_from_a2l_layout(layout: Option<&A2lRecordLayout>) -> DType {
    match layout.and_then(|l| l.fnc_datatype.as_deref()) {
        Some("UBYTE") => DType::U8,
        Some("SBYTE") => DType::I8,
        Some("SWORD") => DType::I16,
        Some("ULONG") => DType::U32,
        Some("SLONG") => DType::I32,
        Some("FLOAT32_IEEE") => DType::F32,
        _ => DType::U16,
    }
}

fn a2l_category_map(doc: &A2lDocument) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for g in &doc.functions {
        let cat = if g.name.trim().is_empty() {
            "A2L"
        } else {
            g.name.trim()
        };
        for ch in &g.characteristics {
            map.entry(ch.clone()).or_insert_with(|| cat.to_owned());
        }
    }
    map
}

/// Imports and validates an ASAP2 `.a2l` file against `rom_bytes`.
pub fn import_a2l_from_path(
    path: &Path,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let text = read_bounded_text(path, MAX_DEF_FILE_BYTES, "A2L")?;
    parse_a2l_str_validated(&text, rom_bytes)
}

/// Parses ASAP2 `.a2l` text using `kivi_scanner::a2l_parse` and locks invalid/OOB maps read-only.
pub fn parse_a2l_str_validated(
    src: &str,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if src.trim().is_empty() {
        return Err("A2L input is empty".to_owned());
    }
    if src.len() > MAX_DEF_FILE_BYTES {
        return Err("A2L input exceeds 32 MiB safety limit".to_owned());
    }
    let doc = parse_a2l(src).map_err(|e| format!("A2L parse error: {e:?}"))?;
    let translator = doc.build_translator_for_rom(rom_bytes.len());
    let cats = a2l_category_map(&doc);
    let convs: HashMap<&str, _> = doc
        .conversions
        .iter()
        .map(|c| (c.name.as_str(), c))
        .collect();
    let layouts: HashMap<&str, _> = doc
        .record_layouts
        .iter()
        .map(|l| (l.name.as_str(), l))
        .collect();

    let mut report = XdfValidationReport::default();
    for diag in &doc.diagnostics {
        report.warning_count += 1;
        if report.diagnostics.len() < 64 {
            report.diagnostics.push(diag.clone());
        }
    }

    let mut maps = Vec::with_capacity(doc.characteristics.len());
    for (idx, ch) in doc.characteristics.iter().enumerate() {
        let translated_addr = match &translator {
            Some(tr) => cpu_to_raw(tr, ch.address)
                .map(|t| t.value as usize)
                .unwrap_or(ch.address as usize),
            None => ch.address as usize,
        };
        let layout = layouts.get(ch.record_layout.as_str()).copied();
        let dtype = dtype_from_a2l_layout(layout);
        let endian = match ch.byte_order.or(doc.default_byte_order) {
            Some(bo) if bo.is_little_endian() => Endian::Little,
            _ => Endian::Big,
        };
        let (rows, cols, kind, force_ro) = match ch.kind {
            A2lCharacteristicType::Value => (1, 1, MapKind::Constant, false),
            A2lCharacteristicType::Curve => {
                let (_, c) = ch.dimensions().unwrap_or((1, 1));
                (1, c.max(1), MapKind::Function, false)
            }
            A2lCharacteristicType::Map => {
                let (r, c) = ch.dimensions().unwrap_or((1, 1));
                (r.max(1), c.max(1), MapKind::Table, false)
            }
            A2lCharacteristicType::ValBlk => {
                let (r, c) = ch.dimensions().unwrap_or((1, 1));
                (r.max(1), c.max(1), MapKind::Table, false)
            }
            A2lCharacteristicType::Ascii | A2lCharacteristicType::Unknown => {
                (1, 1, MapKind::Constant, true)
            }
        };
        let scaling = convs
            .get(ch.conversion.as_str())
            .map(|c| Scaling {
                equation: c.to_equation(),
                unit: c.unit.clone(),
                decimals: c.decimals.min(6),
            })
            .unwrap_or_else(|| Scaling::raw(dtype));
        let mut def = MapDef {
            id: format!("a2l_{}_{idx}", ch.name.trim()),
            name: ch.name.trim().to_owned(),
            category: cats
                .get(&ch.name)
                .cloned()
                .unwrap_or_else(|| "A2L".to_owned()),
            address: translated_addr,
            rows,
            cols,
            dtype,
            endian,
            column_major: layout.is_some_and(A2lRecordLayout::is_column_dir),
            scaling,
            description: ch.description.clone(),
            kind,
            min_val: ch.lower_limit.is_finite().then_some(ch.lower_limit),
            max_val: ch.upper_limit.is_finite().then_some(ch.upper_limit),
            origin: Some("a2l".to_owned()),
            read_only: force_ro,
            ..MapDef::default()
        };
        if force_ro {
            def.read_only = true;
        }
        maps.push(def);
    }

    let validated = validate_and_dedup_maps(maps, rom_bytes.len(), &mut report);
    Ok((validated, report))
}

fn kp_dtype_and_endian(m: &KpBinaryMap) -> (DType, Endian, bool) {
    match m.elem_type {
        1 => (
            if m.signed { DType::I8 } else { DType::U8 },
            Endian::Big,
            false,
        ),
        2 => (
            if m.signed { DType::I16 } else { DType::U16 },
            Endian::Big,
            false,
        ),
        3 => (
            if m.signed { DType::I16 } else { DType::U16 },
            Endian::Little,
            false,
        ),
        4 => (
            if m.signed { DType::I32 } else { DType::U32 },
            Endian::Big,
            false,
        ),
        5 => (
            if m.signed { DType::I32 } else { DType::U32 },
            Endian::Little,
            false,
        ),
        6 => (DType::F32, Endian::Big, false),
        7 => (DType::F32, Endian::Little, false),
        _ => (DType::U8, Endian::Big, true),
    }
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

/// Imports and validates a binary or plaintext `(AR hex)` `.kp` map pack against `rom_bytes`.
pub fn import_kp_from_path(
    path: &Path,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let bytes = read_bounded_bytes(path, MAX_DEF_FILE_BYTES, "KP")?;
    parse_kp_bytes_validated(&bytes, rom_bytes)
}

/// Parses `.kp` bytes via `kivi_scanner::kp_parse::parse_kp_any` and validates map bounds.
pub fn parse_kp_bytes_validated(
    bytes: &[u8],
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if bytes.is_empty() {
        return Err("KP input is empty".to_owned());
    }
    if bytes.len() > MAX_DEF_FILE_BYTES {
        return Err("KP input exceeds 32 MiB safety limit".to_owned());
    }
    let parsed = parse_kp_any(bytes)?;
    let mut report = XdfValidationReport::default();
    let mut maps = Vec::new();
    match parsed {
        KpParsedAny::Binary(kp) => {
            let folders: HashMap<i32, &str> =
                kp.folders.iter().map(|f| (f.id, f.name.as_str())).collect();
            for (idx, m) in kp.maps.iter().enumerate() {
                let (dtype, endian, unsupported) = kp_dtype_and_endian(m);
                let rows = m.rows.max(1) as usize;
                let cols = m.cols.max(1) as usize;
                let kind = match m.organization {
                    2 => MapKind::Constant,
                    3 => MapKind::Function,
                    _ => MapKind::Table,
                };
                let cat = folders
                    .get(&m.folder_id)
                    .copied()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("KP")
                    .to_owned();
                maps.push(MapDef {
                    id: if m.id.trim().is_empty() {
                        format!("kp_{idx:04}")
                    } else {
                        format!("kp_{}", m.id.trim())
                    },
                    name: if m.name.trim().is_empty() {
                        format!("KP Map {idx}")
                    } else {
                        m.name.trim().to_owned()
                    },
                    category: cat,
                    address: m.start as usize,
                    rows,
                    cols,
                    dtype,
                    endian,
                    column_major: m.organization == 5,
                    scaling: Scaling {
                        equation: linear_equation(m.value.factor, m.value.offset),
                        unit: m.value.units.clone(),
                        decimals: (m.precision.clamp(0, 6)) as u8,
                    },
                    description: m.comment.clone(),
                    kind,
                    origin: Some("kp".to_owned()),
                    read_only: unsupported,
                    ..MapDef::default()
                });
            }
        }
        KpParsedAny::PlaintextAr(pack) => {
            if let Some(ecu) = pack.declared_ecu {
                if report.diagnostics.len() < 64 {
                    report.diagnostics.push(format!("KP declared ECU: {ecu}"));
                }
            }
            for (idx, entry) in pack.maps.iter().enumerate() {
                maps.push(MapDef {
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
                });
            }
        }
    }
    let validated = validate_and_dedup_maps(maps, rom_bytes.len(), &mut report);
    Ok((validated, report))
}

/// Imports and validates a Bosch DAMOS (`.dam`) definition file against `rom_bytes`.
pub fn import_damos_from_path(
    path: &Path,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let text = read_bounded_text(path, MAX_DEF_FILE_BYTES, "DAMOS")?;
    parse_damos_str_validated(&text, rom_bytes)
}

/// Parses DAMOS text via `kivi_scanner::damos_parse::parse_damos` and validates map bounds.
pub fn parse_damos_str_validated(
    src: &str,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    if src.trim().is_empty() {
        return Err("DAMOS input is empty".to_owned());
    }
    if src.len() > MAX_DEF_FILE_BYTES {
        return Err("DAMOS input exceeds 32 MiB safety limit".to_owned());
    }
    let doc = parse_damos(src).map_err(|e| format!("DAMOS parse error: {e:?}"))?;
    let base = doc.base_address.unwrap_or(0);
    let endian = doc.verified_byte_order().unwrap_or(Endian::Big);
    let conv_by_name: HashMap<&str, _> = doc
        .conversions
        .iter()
        .map(|c| (c.name.as_str(), c))
        .collect();
    let conv_by_idx: HashMap<u32, _> = doc.conversions.iter().map(|c| (c.index, c)).collect();

    let mut maps = Vec::with_capacity(doc.maps.len() + doc.spz_objects.len());
    for (idx, m) in doc.maps.iter().enumerate() {
        let addr = m.address.saturating_sub(base) as usize;
        let dtype = match (m.elem_bytes, m.is_signed) {
            (2, true) => DType::I16,
            (2, false) => DType::U16,
            (4, true) => DType::I32,
            (4, false) => DType::U32,
            (_, true) => DType::I8,
            _ => DType::U8,
        };
        let scaling = conv_by_name
            .get(m.conversion.as_str())
            .map(|c| Scaling {
                equation: c.to_equation(),
                unit: c.unit.clone(),
                decimals: c.decimals.min(6),
            })
            .unwrap_or_else(|| Scaling::raw(dtype));
        let (rows, cols, kind) = if m.is_scalar_dim || (m.rows <= 1 && m.cols <= 1) {
            (1, 1, MapKind::Constant)
        } else if m.rows <= 1 {
            (1, m.cols.max(1), MapKind::Function)
        } else {
            (m.rows.max(1), m.cols.max(1), MapKind::Table)
        };
        maps.push(MapDef {
            id: format!("dam_ump_{idx}_{}", m.name),
            name: m.name.clone(),
            category: doc.family.clone().unwrap_or_else(|| "DAMOS".to_owned()),
            address: addr,
            rows,
            cols,
            dtype,
            endian,
            scaling,
            description: m.description.clone(),
            kind,
            bit_mask: (m.mask != 0).then_some(m.mask),
            origin: Some("damos".to_owned()),
            read_only: doc.verified_byte_order().is_none(),
            ..MapDef::default()
        });
    }
    for spz in &doc.spz_objects {
        let addr = spz.address.saturating_sub(base) as usize;
        let dtype = match (spz.elem_bytes, spz.is_signed) {
            (2, true) => DType::I16,
            (2, false) => DType::U16,
            (4, true) => DType::I32,
            (4, false) => DType::U32,
            (_, true) => DType::I8,
            _ => DType::U8,
        };
        let scaling = spz
            .z_conv_idx
            .and_then(|ci| conv_by_idx.get(&ci))
            .map(|c| Scaling {
                equation: c.to_equation(),
                unit: c.unit.clone(),
                decimals: c.decimals.min(6),
            })
            .unwrap_or_else(|| Scaling::raw(dtype));
        let (rows, cols, kind) = if spz.is_2d_map() {
            (spz.rows, spz.cols, MapKind::Table)
        } else if spz.is_1d_curve() {
            (1, spz.cols, MapKind::Function)
        } else {
            (spz.rows.max(1), spz.cols.max(1), MapKind::Constant)
        };
        maps.push(MapDef {
            id: format!("dam_spz_{}_{}", spz.index, spz.name),
            name: spz.name.clone(),
            category: "DAMOS /SPZ".to_owned(),
            address: addr,
            rows,
            cols,
            dtype,
            endian,
            scaling,
            description: spz.description.clone(),
            kind,
            origin: Some("damos_spz".to_owned()),
            read_only: doc.verified_byte_order().is_none(),
            ..MapDef::default()
        });
    }

    let mut report = XdfValidationReport::default();
    let validated = validate_and_dedup_maps(maps, rom_bytes.len(), &mut report);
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
    let mut out = defs.maps;
    for m in &mut out {
        if m.origin.is_none() {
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
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let text = read_bounded_text(path, MAX_DEF_FILE_BYTES, "ECU INI")?;
    parse_ecu_ini_str_validated(&text, rom_bytes)
}

pub fn parse_ecu_ini_str_validated(
    src: &str,
    rom_bytes: &[u8],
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
    Ok((
        validate_and_dedup_maps(maps, rom_bytes.len(), &mut report),
        report,
    ))
}

/// Imports and validates delimited CSV/TSV map definitions.
pub fn import_csv_defs_from_path(
    path: &Path,
    rom_bytes: &[u8],
) -> Result<(Vec<MapDef>, XdfValidationReport), String> {
    let text = read_bounded_text(path, MAX_DEF_FILE_BYTES, "CSV/TSV defs")?;
    let delim = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("tsv"))
        .then_some('\t');
    parse_csv_defs_str_validated(&text, delim, rom_bytes)
}

pub fn parse_csv_defs_str_validated(
    src: &str,
    delimiter: Option<char>,
    rom_bytes: &[u8],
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
    Ok((
        validate_and_dedup_maps(maps, rom_bytes.len(), &mut report),
        report,
    ))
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
