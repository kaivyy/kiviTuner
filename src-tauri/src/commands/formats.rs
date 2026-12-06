//! IPC handlers for Phase 3/4 ECU definitions and container formats:
//! ECU XML, ECU `.ini`, binary/plaintext `.kp` & `.ols`, Intel HEX / Motorola SREC /
//! BMW SP-Daten, GM Delco E92 RLE, and VAG SGO / FRF codecs.

use super::rom::{load_bin_data_with_meta, save_bin_data_inner, set_rom_base_address_inner};
use super::AppState;
use kivi_core::hash::BinaryHashes;
use kivi_core::types::{DType, Endian};
use kivi_defs::ecu_ini::{export_ecu_ini, parse_ecu_ini};
use kivi_defs::ecu_xml::{export_ecu_xml, parse_ecu_xml_for_rom, parse_ecu_xml_from_path};
use kivi_defs::model::{
    AxisDef, AxisProvenance, AxisSource, Definitions, MapDef, MapKind, Scaling,
};
use kivi_defs::xdf::{
    hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom, maps_to_definitions,
};
use kivi_defs::xdf_export::export_xdf_definitions;
use kivi_formats::bmw_spdaten::{
    export_intel_hex, export_motorola_s3, parse_hex_or_srec, HexSegment,
};
use kivi_formats::gm_e92_rle::{
    compress as gm_compress, decompress as gm_decompress, is_wrapped as gm_is_wrapped,
    unwrap as gm_unwrap, wrap as gm_wrap,
};
use kivi_formats::ols_project::{
    export_ols_project, parse_ols, OlsHeader, OlsMetadata, OlsProject, OlsVersionImage,
};
use kivi_formats::sgo_frf_pack::{
    frf_pack_odx, frf_unpack_odx, pack_sgo_container, SgoPackBlockSpec,
};
use kivi_scanner::kp_parse::{export_kp_ar_text, parse_kp_any, KpParsedAny};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tauri::State;

use kivi_core::hex_ingest::decode_hex_bytes;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DefinitionImportSummary {
    pub format: String,
    pub label: String,
    pub table_count: usize,
    pub constant_count: usize,
    pub flag_count: usize,
    pub maps: Vec<MapDef>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EcuIniSummary {
    pub signature: String,
    pub query_command: String,
    pub endianness: String,
    pub page_sizes: Vec<usize>,
    pub blocking_factor: usize,
    pub table_count: usize,
    pub constant_count: usize,
    pub flag_count: usize,
    pub maps: Vec<MapDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OlsMapRow {
    pub name: String,
    pub kind: String,
    pub unit: String,
    pub address: u32,
    pub rows: usize,
    pub cols: usize,
    pub data_size: usize,
    pub scale: f64,
    pub offset: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OlsVersionRow {
    pub index: usize,
    pub name: String,
    pub base_address: u32,
    pub byte_len: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OlsProjectSummary {
    pub format_version: u32,
    pub make: String,
    pub model: String,
    pub ecu_name: String,
    pub hw_number: String,
    pub sw_number: String,
    pub versions: Vec<OlsVersionRow>,
    pub maps: Vec<OlsMapRow>,
    #[serde(default)]
    pub map_defs: Vec<MapDef>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OlsImportOutcome {
    pub summary: OlsProjectSummary,
    pub maps: Vec<MapDef>,
    pub loaded_rom_len: Option<usize>,
    pub hashes: Option<BinaryHashes>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HexSegmentRow {
    pub address: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HexDocumentSummary {
    pub format: String,
    pub metadata: BTreeMap<String, String>,
    pub entry_point: Option<u32>,
    pub segments: Vec<HexSegmentRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FrfUnpackPayload {
    pub entry_name: String,
    pub odx_xml: String,
    pub raw_len: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SgoBlockInput {
    pub block_address: u32,
    pub crypt_mode: u8,
    pub erase_start: u32,
    pub erase_end: u32,
    pub prog_start: u32,
    pub prog_end: u32,
    pub compress_bcb: bool,
    pub raw_data: Vec<u8>,
}

fn commit_maps_if_requested(
    maps: &mut Vec<MapDef>,
    source_id: &str,
    source_name: &str,
    source_format: &str,
    raw_bytes: &[u8],
    load_into_workspace: bool,
    state: &AppState,
) -> Result<Option<BinaryHashes>, String> {
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let hashes = if let Some(mem) = mem_guard.as_ref() {
        hydrate_maps_axes_from_rom(maps, mem.as_slice());
        Some(mem.hashes().clone())
    } else {
        None
    };
    if load_into_workspace {
        let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
        let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
        let sha = kivi_scanner::confidence_provenance::sha256_hex(raw_bytes);
        let meta = kivi_scanner::workspace_reconcile::ImportSourceMeta::new(
            source_id,
            source_name,
            source_format,
            Some(sha),
            true,
        );
        let reconciled = super::rom::reconcile_maps_with_source(
            maps_guard.clone(),
            maps.clone(),
            meta,
            mem_guard.as_ref(),
            kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
        );
        *maps_guard = reconciled.maps;
        *xdf_defs_guard = None;
        state.bump_maps();
    }
    Ok(hashes)
}

fn commit_definitions_if_requested(
    defs: &mut Definitions,
    source_prefix: &str,
    source_name: &str,
    source_format: &str,
    raw_bytes: &[u8],
    load_into_workspace: bool,
    state: &AppState,
) -> Result<(), String> {
    let sha = kivi_scanner::confidence_provenance::sha256_hex(raw_bytes);
    let source_id = format!("{source_prefix}:{}", &sha[..12.min(sha.len())]);
    let mut flat = kivi_defs::xdf::definitions_to_workspace_maps(defs);
    commit_maps_if_requested(
        &mut flat,
        &source_id,
        source_name,
        source_format,
        raw_bytes,
        load_into_workspace,
        state,
    )?;
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    if let Some(mem) = mem_guard.as_ref() {
        hydrate_definitions_axes_from_rom(defs, mem.as_slice());
    }
    Ok(())
}

pub fn parse_ecu_xml_inner(
    xml: &str,
    load_into_workspace: bool,
    state: &AppState,
) -> Result<DefinitionImportSummary, String> {
    let rom_opt = {
        let g = super::lock_or_err(&state.memory, "memory")?;
        g.as_ref().map(|m| m.as_slice().to_vec())
    };
    let mut res = parse_ecu_xml_for_rom(xml, rom_opt.as_deref())?;
    commit_definitions_if_requested(
        &mut res.definitions,
        "ecu_xml",
        if res.rom_id.trim().is_empty() {
            "ECU XML"
        } else {
            res.rom_id.as_str()
        },
        "ecu_xml",
        xml.as_bytes(),
        load_into_workspace,
        state,
    )?;
    Ok(DefinitionImportSummary {
        format: "ecu_xml".to_string(),
        label: res.rom_id,
        table_count: res.definitions.maps.len(),
        constant_count: res.definitions.constants.len(),
        flag_count: res.definitions.flags.len(),
        maps: res.definitions.maps,
        warnings: res.warnings,
    })
}

pub fn parse_ecu_xml_from_path_inner(
    path: &std::path::Path,
    load_into_workspace: bool,
    state: &AppState,
) -> Result<DefinitionImportSummary, String> {
    let rom_opt = {
        let g = super::lock_or_err(&state.memory, "memory")?;
        g.as_ref().map(|m| m.as_slice().to_vec())
    };
    let mut res = parse_ecu_xml_from_path(path, rom_opt.as_deref())?;
    let raw_bytes = std::fs::read(path).unwrap_or_default();
    let label = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| res.rom_id.clone());
    commit_definitions_if_requested(
        &mut res.definitions,
        "ecu_xml",
        &label,
        "ecu_xml",
        &raw_bytes,
        load_into_workspace,
        state,
    )?;
    Ok(DefinitionImportSummary {
        format: "ecu_xml".to_string(),
        label: res.rom_id,
        table_count: res.definitions.maps.len(),
        constant_count: res.definitions.constants.len(),
        flag_count: res.definitions.flags.len(),
        maps: res.definitions.maps,
        warnings: res.warnings,
    })
}

#[tauri::command]
pub fn parse_ecu_xml_cmd(
    xml: String,
    load_into_workspace: Option<bool>,
    state: State<'_, AppState>,
) -> Result<DefinitionImportSummary, String> {
    parse_ecu_xml_inner(&xml, load_into_workspace.unwrap_or(false), &state)
}

pub fn export_ecu_xml_inner(
    rom_id: &str,
    maps: Option<Vec<MapDef>>,
    state: &AppState,
) -> Result<String, String> {
    let defs = resolve_export_definitions(maps, state)?;
    let normalized_id = if rom_id.trim().is_empty() {
        "KIVITUNER_ROM"
    } else {
        rom_id.trim()
    };
    Ok(export_ecu_xml(&defs, normalized_id))
}

#[tauri::command]
pub fn export_ecu_xml_cmd(
    rom_id: Option<String>,
    maps: Option<Vec<MapDef>>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    export_ecu_xml_inner(rom_id.as_deref().unwrap_or("KIVITUNER_ROM"), maps, &state)
}

pub fn parse_ecu_ini_inner(
    ini: &str,
    active_defines: &[String],
    load_into_workspace: bool,
    state: &AppState,
) -> Result<EcuIniSummary, String> {
    let refs: Vec<&str> = active_defines.iter().map(String::as_str).collect();
    let parsed = parse_ecu_ini(ini, &refs);
    let mut defs = parsed.to_definitions();
    commit_definitions_if_requested(
        &mut defs,
        "ecu_ini",
        if parsed.signature.trim().is_empty() {
            "ECU INI"
        } else {
            parsed.signature.as_str()
        },
        "ecu_ini",
        ini.as_bytes(),
        load_into_workspace,
        state,
    )?;
    Ok(EcuIniSummary {
        signature: parsed.signature,
        query_command: parsed.query_command,
        endianness: parsed.endianness,
        page_sizes: parsed.page_sizes,
        blocking_factor: parsed.blocking_factor,
        table_count: defs.maps.len(),
        constant_count: defs.constants.len(),
        flag_count: defs.flags.len(),
        maps: defs.maps,
    })
}

#[tauri::command]
pub fn parse_ecu_ini_cmd(
    ini: String,
    active_defines: Option<Vec<String>>,
    load_into_workspace: Option<bool>,
    state: State<'_, AppState>,
) -> Result<EcuIniSummary, String> {
    parse_ecu_ini_inner(
        &ini,
        &active_defines.unwrap_or_default(),
        load_into_workspace.unwrap_or(false),
        &state,
    )
}

pub fn parse_kp_file_inner(
    data: &[u8],
    load_into_workspace: bool,
    state: &AppState,
) -> Result<DefinitionImportSummary, String> {
    match parse_kp_any(data)? {
        KpParsedAny::Binary(bin) => {
            let mut defs = bin.to_definitions();
            let label = if bin.project_name.is_empty() {
                bin.filename
            } else {
                bin.project_name
            };
            commit_definitions_if_requested(
                &mut defs,
                "kp_binary",
                if label.trim().is_empty() {
                    "KP Map Pack"
                } else {
                    label.as_str()
                },
                "kp_binary",
                data,
                load_into_workspace,
                state,
            )?;
            Ok(DefinitionImportSummary {
                format: "kp_binary".to_string(),
                label,
                table_count: defs.maps.len(),
                constant_count: defs.constants.len(),
                flag_count: defs.flags.len(),
                maps: defs.maps,
                warnings: Vec::new(),
            })
        }
        KpParsedAny::PlaintextAr(pack) => {
            let mut maps: Vec<MapDef> = pack
                .maps
                .into_iter()
                .enumerate()
                .map(|(idx, m)| MapDef {
                    id: format!("kp-ar-{idx}"),
                    name: m.name,
                    category: "KP Map Pack".to_string(),
                    address: m.address as usize,
                    rows: 1,
                    cols: 1,
                    dtype: DType::U8,
                    endian: Endian::Little,
                    column_major: false,
                    major_stride_bits: 0,
                    minor_stride_bits: 0,
                    scaling: Scaling {
                        equation: "X".to_string(),
                        unit: m.unit,
                        decimals: 2,
                    },
                    x_axis: None,
                    y_axis: None,
                    ..Default::default()
                })
                .collect();
            let sha = kivi_scanner::confidence_provenance::sha256_hex(data);
            let source_id = format!("kp_text:{}", &sha[..12.min(sha.len())]);
            commit_maps_if_requested(
                &mut maps,
                &source_id,
                pack.declared_ecu.as_deref().unwrap_or("KP Map Pack"),
                "kp_text",
                data,
                load_into_workspace,
                state,
            )?;
            Ok(DefinitionImportSummary {
                format: "kp_text".to_string(),
                label: pack.declared_ecu.unwrap_or_else(|| "KP Map Pack".to_string()),
                table_count: maps.len(),
                constant_count: 0,
                flag_count: 0,
                maps,
                warnings: Vec::new(),
            })
        }
    }
}

#[tauri::command]
pub fn parse_kp_file_cmd(
    data: Vec<u8>,
    load_into_workspace: Option<bool>,
    state: State<'_, AppState>,
) -> Result<DefinitionImportSummary, String> {
    parse_kp_file_inner(&data, load_into_workspace.unwrap_or(false), &state)
}

fn ols_dtype(data_size: usize, signed: bool, dt_code: u32) -> DType {
    if data_size == 4 && matches!(dt_code, 6 | 7) {
        return DType::F32;
    }
    match (data_size, signed) {
        (2, true) => DType::I16,
        (2, false) => DType::U16,
        (4, true) => DType::I32,
        (4, false) => DType::U32,
        (1, true) => DType::I8,
        _ => DType::U8,
    }
}

fn ols_equation(has_scaling: bool, scale: f64, offset: f64) -> String {
    if !has_scaling {
        "X".to_string()
    } else if offset != 0.0 {
        format!("(X * {scale}) + ({offset})")
    } else if (scale - 1.0).abs() > 1e-12 {
        format!("X * {scale}")
    } else {
        "X".to_string()
    }
}

/// Converts a parsed binary `.ols` project into workspace `Definitions`.
pub fn ols_project_to_definitions(proj: &OlsProject) -> Definitions {
    let v0_base = proj.versions.first().map(|v| v.base_address).unwrap_or(0);
    let v0_len = proj.versions.first().map(|v| v.rom_data.len()).unwrap_or(0);
    let rebase_ax = |raw: u32| -> usize {
        if v0_base > 0 && raw >= v0_base && ((raw - v0_base) as usize) <= v0_len {
            (raw - v0_base) as usize
        } else {
            raw as usize
        }
    };

    let convert_axis = |ax: &kivi_formats::ols_project::OlsAxis, len: usize| -> Option<AxisDef> {
        if !ax.has_pts_address && ax.input_name.trim().is_empty() && ax.unit.trim().is_empty() {
            return None;
        }
        let ax_addr = if ax.has_pts_address {
            rebase_ax(ax.pts_address)
        } else {
            0
        };
        Some(AxisDef {
            address: ax_addr,
            length: ax.pts_count.max(len).max(1),
            dtype: ols_dtype(ax.pts_data_size, ax.pts_signed, ax.pts_data_type),
            endian: if ax.pts_big_endian { Endian::Big } else { Endian::Little },
            scaling: Scaling {
                equation: ols_equation(ax.has_scaling, ax.scale, ax.offset),
                unit: ax.unit.clone(),
                decimals: 2,
            },
            values: Vec::new(),
            source: if ax.has_pts_address && ax_addr > 0 {
                AxisSource::InternalPure
            } else {
                AxisSource::External
            },
            provenance: if ax.has_pts_address && ax_addr > 0 {
                AxisProvenance::RomBacked
            } else {
                AxisProvenance::Missing
            },
            ..Default::default()
        })
    };

    let mut defs = Definitions::default();
    for (idx, m) in proj.maps.iter().enumerate() {
        let rows = m.ny.max(1);
        let cols = m.nx.max(1);
        let kind = if m.kind == "VALUE" && rows == 1 && cols == 1 {
            MapKind::Constant
        } else {
            MapKind::Table
        };
        let x_axis = convert_axis(&m.x_axis, cols);
        let y_axis = if rows > 1 {
            m.y_axis.as_ref().and_then(|y| convert_axis(y, rows))
        } else {
            None
        };
        defs.maps.push(MapDef {
            id: format!("ols_{}_{:x}_{}", m.name, m.address, idx + 1),
            name: m.name.clone(),
            category: match m.kind.as_str() {
                "CURVE" => "OLS Curves".to_string(),
                "VALUE" => "OLS Constants".to_string(),
                _ => "OLS Maps".to_string(),
            },
            address: m.address as usize,
            rows,
            cols,
            dtype: ols_dtype(m.data_size, m.data_signed, m.cell_data_type),
            endian: if m.cell_big_endian { Endian::Big } else { Endian::Little },
            column_major: m.column_major,
            scaling: Scaling {
                equation: ols_equation(m.has_scaling, m.scale, m.offset),
                unit: m.unit.clone(),
                decimals: 2,
            },
            x_axis,
            y_axis,
            description: m.description.clone(),
            kind,
            ..Default::default()
        });
    }
    defs
}

fn build_ols_summary(proj: &OlsProject, map_defs: Vec<MapDef>) -> OlsProjectSummary {
    OlsProjectSummary {
        format_version: proj.header.format_version,
        make: proj.metadata.make.clone(),
        model: proj.metadata.model.clone(),
        ecu_name: proj.metadata.ecu_name.clone(),
        hw_number: proj.metadata.hw_number.clone(),
        sw_number: proj.metadata.sw_number.clone(),
        versions: proj
            .versions
            .iter()
            .map(|v| OlsVersionRow {
                index: v.index,
                name: v.name.clone(),
                base_address: v.base_address,
                byte_len: v.rom_data.len(),
            })
            .collect(),
        maps: proj
            .maps
            .iter()
            .map(|m| OlsMapRow {
                name: m.name.clone(),
                kind: m.kind.clone(),
                unit: m.unit.clone(),
                address: m.address,
                rows: m.ny,
                cols: m.nx,
                data_size: m.data_size,
                scale: m.scale,
                offset: m.offset,
            })
            .collect(),
        map_defs,
        warnings: proj.warnings.clone(),
    }
}

#[tauri::command]
pub fn parse_ols_project_cmd(data: Vec<u8>) -> Result<OlsProjectSummary, String> {
    let proj = parse_ols(&data)?;
    let map_defs = ols_project_to_definitions(&proj).maps;
    Ok(build_ols_summary(&proj, map_defs))
}

/// Parses an `.ols` project, optionally loads the selected embedded ROM version + maps into `AppState`,
/// and hydrates linked ROM axis breakpoints cleanly.
pub fn import_ols_project_inner(
    data: &[u8],
    version_index: Option<usize>,
    load_rom: bool,
    load_maps: bool,
    state: &AppState,
) -> Result<OlsImportOutcome, String> {
    let proj = parse_ols(data)?;
    let mut hashes: Option<BinaryHashes> = None;
    if load_rom {
        let ver_idx = version_index.unwrap_or(0);
        let ver = proj
            .versions
            .get(ver_idx)
            .ok_or_else(|| format!("OLS version #{ver_idx} does not exist"))?;
        if ver.rom_data.is_empty() {
            return Err(format!("OLS version '{}' has no ROM image", ver.name));
        }
        let meta_label = format!("{} {}", proj.metadata.make.trim(), proj.metadata.model.trim())
            .trim()
            .to_string();
        let label = if meta_label.is_empty() {
            format!("OLS {}", ver.name)
        } else {
            format!("{meta_label} ({})", ver.name)
        };
        hashes = Some(load_bin_data_with_meta(&ver.rom_data, Some(&label), None, state)?);
        if ver.base_address > 0 {
            let _ = set_rom_base_address_inner(Some(ver.base_address), state);
        }
    }

    let mut defs = ols_project_to_definitions(&proj);
    let label = if proj.metadata.model.trim().is_empty() {
        "OLS Project".to_string()
    } else {
        proj.metadata.model.clone()
    };
    commit_definitions_if_requested(
        &mut defs,
        "ols",
        &label,
        "ols",
        data,
        load_maps,
        state,
    )?;
    let rom_hashes = {
        let mem_guard = super::lock_or_err(&state.memory, "memory")?;
        mem_guard.as_ref().map(|m| m.hashes().clone())
    };
    let maps = kivi_defs::xdf::definitions_to_workspace_maps(&defs);
    let loaded_rom_len = {
        let mem_guard = super::lock_or_err(&state.memory, "memory")?;
        mem_guard.as_ref().map(|m| m.len())
    };
    if hashes.is_none() {
        hashes = rom_hashes;
    }
    let summary = build_ols_summary(&proj, maps.clone());
    Ok(OlsImportOutcome {
        summary,
        maps,
        loaded_rom_len,
        hashes,
    })
}

#[tauri::command]
pub fn import_ols_project_cmd(
    data: Vec<u8>,
    version_index: Option<usize>,
    load_rom: Option<bool>,
    load_maps: Option<bool>,
    state: State<'_, AppState>,
) -> Result<OlsImportOutcome, String> {
    import_ols_project_inner(
        &data,
        version_index,
        load_rom.unwrap_or(false),
        load_maps.unwrap_or(false),
        &state,
    )
}

#[tauri::command]
pub fn parse_hex_or_srec_cmd(text: String) -> Result<HexDocumentSummary, String> {
    let doc = parse_hex_or_srec(&text)?;
    Ok(HexDocumentSummary {
        format: doc.format,
        metadata: doc.metadata,
        entry_point: doc.entry_point,
        segments: doc
            .segments
            .into_iter()
            .map(|s| HexSegmentRow {
                address: s.address,
                data: s.data,
            })
            .collect(),
    })
}

#[tauri::command]
pub fn export_intel_hex_cmd(
    base_address: u32,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let bytes = match data {
        Some(b) => b,
        None => save_bin_data_inner(&state)?,
    };
    let seg = [HexSegment {
        address: base_address,
        data: bytes,
    }];
    Ok(export_intel_hex(&seg, None, 16))
}

#[tauri::command]
pub fn export_srec_cmd(
    base_address: u32,
    header: Option<String>,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let bytes = match data {
        Some(b) => b,
        None => save_bin_data_inner(&state)?,
    };
    let seg = [HexSegment {
        address: base_address,
        data: bytes,
    }];
    Ok(export_motorola_s3(&seg, header.as_deref(), 16))
}

#[tauri::command]
pub fn gm_e92_rle_compress(data: Vec<u8>, wrap_frame: Option<bool>) -> Vec<u8> {
    let coded = gm_compress(&data);
    if wrap_frame.unwrap_or(false) {
        gm_wrap(&coded)
    } else {
        coded
    }
}

#[tauri::command]
pub fn gm_e92_rle_decompress(data: Vec<u8>) -> Result<Vec<u8>, String> {
    let payload = if gm_is_wrapped(&data) {
        gm_unwrap(&data)?
    } else {
        data.as_slice()
    };
    gm_decompress(payload)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn pack_sgo_container_cmd(
    format_version: u32,
    part_number: String,
    sw_version: String,
    baud_rate: u32,
    diag_start: u32,
    diag_end: u32,
    sa2_hex: Option<String>,
    blocks: Vec<SgoBlockInput>,
) -> Result<Vec<u8>, String> {
    let sa2 = match sa2_hex {
        Some(ref h) if !h.trim().is_empty() => decode_hex_bytes(h)?,
        _ => Vec::new(),
    };
    let specs: Vec<SgoPackBlockSpec> = blocks
        .into_iter()
        .map(|b| SgoPackBlockSpec {
            block_address: b.block_address,
            crypt_mode: b.crypt_mode,
            erase_start: b.erase_start,
            erase_end: b.erase_end,
            prog_start: b.prog_start,
            prog_end: b.prog_end,
            compress_bcb: b.compress_bcb,
            raw_data: b.raw_data,
        })
        .collect();
    Ok(pack_sgo_container(
        format_version,
        &part_number,
        &sw_version,
        baud_rate,
        diag_start,
        diag_end,
        &sa2,
        &specs,
    ))
}

#[tauri::command]
pub fn unpack_frf_odx_cmd(frf_bytes: Vec<u8>, key_hex: String) -> Result<FrfUnpackPayload, String> {
    let key = decode_hex_bytes(&key_hex)?;
    let (entry_name, odx_bytes) = frf_unpack_odx(&frf_bytes, &key)?;
    let raw_len = odx_bytes.len();
    let odx_xml = String::from_utf8_lossy(&odx_bytes).into_owned();
    Ok(FrfUnpackPayload {
        entry_name,
        odx_xml,
        raw_len,
    })
}

#[tauri::command]
pub fn pack_frf_odx_cmd(
    odx_xml: String,
    entry_name: String,
    key_hex: String,
) -> Result<Vec<u8>, String> {
    let key = decode_hex_bytes(&key_hex)?;
    frf_pack_odx(odx_xml.as_bytes(), &entry_name, &key)
}

pub(crate) fn resolve_export_definitions(
    maps: Option<Vec<MapDef>>,
    state: &AppState,
) -> Result<Definitions, String> {
    let resolved_maps = match maps {
        Some(m) => m,
        None => super::lock_or_err(&state.maps, "maps")?.clone(),
    };
    let xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    if let Some(ref stored) = *xdf_defs_guard {
        let mut merged = stored.clone();
        super::rom::merge_workspace_maps_into_definitions(&mut merged, resolved_maps);
        return Ok(merged);
    }
    Ok(maps_to_definitions(resolved_maps))
}

pub fn export_xdf_xml_inner(
    title: Option<&str>,
    maps: Option<Vec<MapDef>>,
    state: &AppState,
) -> Result<String, String> {
    let mut defs = resolve_export_definitions(maps, state)?;
    {
        let mem_guard = super::lock_or_err(&state.memory, "memory")?;
        if let Some(ref mem) = *mem_guard {
            hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
        }
    }
    Ok(export_xdf_definitions(
        &defs,
        title.unwrap_or("kiviTuner Calibration Export"),
    ))
}

#[tauri::command]
pub fn export_xdf_xml_cmd(
    title: Option<String>,
    maps: Option<Vec<MapDef>>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    export_xdf_xml_inner(title.as_deref(), maps, &state)
}

#[tauri::command]
pub fn export_ecu_ini_cmd(
    signature: Option<String>,
    page_size: Option<usize>,
    maps: Option<Vec<MapDef>>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let defs = resolve_export_definitions(maps, &state)?;
    Ok(export_ecu_ini(
        &defs,
        signature.as_deref().unwrap_or("kiviTuner Export 1.0"),
        page_size,
    ))
}

#[tauri::command]
pub fn export_kp_ar_cmd(
    ecu_id: Option<String>,
    maps: Option<Vec<MapDef>>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let defs = resolve_export_definitions(maps, &state)?;
    Ok(export_kp_ar_text(&defs, ecu_id.as_deref()))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BslLayoutDto {
    pub name: String,
    pub block_size: usize,
    pub output_size: usize,
    pub fill_byte: u8,
    pub end_justify: bool,
    pub slots: usize,
}

#[tauri::command]
pub fn parse_bsl_layout_cmd(bsl_text: String) -> Result<BslLayoutDto, String> {
    let layout = kivi_physics::bin_stacker::parse_bsl_layout(&bsl_text)?;
    Ok(BslLayoutDto {
        name: layout.name,
        block_size: layout.block_size,
        output_size: layout.output_size,
        fill_byte: layout.fill_byte,
        end_justify: layout.end_justify,
        slots: layout.slots,
    })
}

#[tauri::command]
pub fn stack_bins_with_bsl_cmd(
    bsl_text: String,
    bins: Vec<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let layout = kivi_physics::bin_stacker::parse_bsl_layout(&bsl_text)?;
    let slices: Vec<&[u8]> = bins.iter().map(Vec::as_slice).collect();
    kivi_physics::bin_stacker::BinStacker::stack_with_bsl(&slices, &layout)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_ols_project_cmd(
    make: Option<String>,
    model: Option<String>,
    ecu_name: Option<String>,
    hw_number: Option<String>,
    sw_number: Option<String>,
    base_address: Option<u32>,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    let rom_bytes = {
        let mem_guard = super::lock_or_err(&state.memory, "memory")?;
        mem_guard
            .as_ref()
            .ok_or_else(|| "No binary loaded".to_string())?
            .as_slice()
            .to_vec()
    };
    let project = OlsProject {
        header: OlsHeader {
            magic: 0x0B,
            format_version: 200,
            declared_size: 0,
        },
        metadata: OlsMetadata {
            make: make.unwrap_or_default(),
            model: model.unwrap_or_default(),
            ecu_name: ecu_name.unwrap_or_default(),
            hw_number: hw_number.unwrap_or_default(),
            sw_number: sw_number.unwrap_or_default(),
            tool_version_string: "kiviTuner".to_string(),
            ..Default::default()
        },
        versions: vec![OlsVersionImage {
            index: 0,
            name: "Version 0".to_string(),
            segments: Vec::new(),
            base_address: base_address.unwrap_or(0),
            rom_data: rom_bytes,
        }],
        maps: Vec::new(),
        warnings: Vec::new(),
    };
    export_ols_project(&project)
}

#[tauri::command]
pub fn export_tuning_report_cmd(
    format: String,
    base_label: Option<String>,
    tuned_label: Option<String>,
    title: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let (orig_mem, cur_mem, maps) = {
        let mem_guard = super::lock_or_err(&state.memory, "memory")?;
        let orig_guard = super::lock_or_err(&state.original_memory, "original_memory")?;
        let maps_guard = super::lock_or_err(&state.maps, "maps")?;
        let cur = mem_guard
            .as_ref()
            .ok_or_else(|| "No binary loaded".to_string())?
            .clone();
        let orig = orig_guard.clone().unwrap_or_else(|| cur.clone());
        (orig, cur, maps_guard.clone())
    };

    let regions = kivi_diff::engine::compare_binaries(
        orig_mem.as_slice(),
        cur_mem.as_slice(),
        kivi_diff::engine::DEFAULT_MAX_GAP,
    );
    let mut changed_maps = Vec::new();
    for map_def in &maps {
        let Ok(base_m) = super::rom::extract_matrix_from_mem(map_def, &orig_mem) else {
            continue;
        };
        let Ok(tuned_m) = super::rom::extract_matrix_from_mem(map_def, &cur_mem) else {
            continue;
        };
        let mut changed_cells = 0usize;
        let mut min_delta = f64::INFINITY;
        let mut max_delta = f64::NEG_INFINITY;
        let mut sum_delta = 0.0f64;
        for (br, tr) in base_m.iter().zip(tuned_m.iter()) {
            for (&bv, &tv) in br.iter().zip(tr.iter()) {
                let d = tv - bv;
                if d.abs() > 1e-6 {
                    changed_cells += 1;
                    min_delta = min_delta.min(d);
                    max_delta = max_delta.max(d);
                    sum_delta += d;
                }
            }
        }
        if changed_cells > 0 {
            changed_maps.push(kivi_diff::report::ChangedMapSummary {
                map_id: map_def.id.clone(),
                map_name: map_def.name.clone(),
                unit: map_def.scaling.unit.clone(),
                changed_cells,
                min_delta,
                max_delta,
                mean_delta: sum_delta / changed_cells as f64,
            });
        }
    }

    let base_sha = Some(kivi_core::hash::compute_hashes(orig_mem.as_slice()).sha256);
    let tuned_sha = Some(kivi_core::hash::compute_hashes(cur_mem.as_slice()).sha256);
    let report_input = kivi_diff::report::TuningCompareReportInput {
        title: title.unwrap_or_else(|| "kiviTuner Calibration Comparison Report".to_string()),
        base_label: base_label.unwrap_or_else(|| "Original".to_string()),
        tuned_label: tuned_label.unwrap_or_else(|| "Tuned".to_string()),
        base_sha256: base_sha,
        tuned_sha256: tuned_sha,
        total_rom_bytes: cur_mem.as_slice().len(),
        regions,
        changed_maps,
    };

    if format.eq_ignore_ascii_case("markdown") || format.eq_ignore_ascii_case("md") {
        Ok(kivi_diff::report::generate_tuning_compare_markdown(&report_input))
    } else {
        Ok(kivi_diff::report::generate_tuning_compare_html(&report_input))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpromBankSplitPayload {
    pub even_lo: Vec<u8>,
    pub odd_hi: Vec<u8>,
}

fn resolve_bin_transform_bytes(
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<Vec<u8>, String> {
    match data {
        Some(b) if b.is_empty() => Err("ROM buffer cannot be empty".to_string()),
        Some(b) => Ok(b),
        None => save_bin_data_inner(state),
    }
}

/// Offline 16-bit byte/word-order swap (`swap_16bit_words`). No hardware access.
pub fn swap_16bit_words_inner(
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<Vec<u8>, String> {
    let bytes = resolve_bin_transform_bytes(data, state)?;
    kivi_core::bin_export::swap_16bit_words(&bytes).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn swap_16bit_words_cmd(
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    swap_16bit_words_inner(data, &state)
}

/// Offline Odd/Even (`.HI`/`.LO`) EPROM bank split. No hardware access.
pub fn split_odd_even_eprom_inner(
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<EpromBankSplitPayload, String> {
    let bytes = resolve_bin_transform_bytes(data, state)?;
    let (even_lo, odd_hi) =
        kivi_core::bin_export::split_odd_even_eprom(&bytes).map_err(|e| e.to_string())?;
    Ok(EpromBankSplitPayload { even_lo, odd_hi })
}

#[tauri::command]
pub fn split_odd_even_eprom_cmd(
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<EpromBankSplitPayload, String> {
    split_odd_even_eprom_inner(data, &state)
}

/// Offline Odd/Even (`.HI`/`.LO`) EPROM bank interleave merge. No hardware access.
pub fn merge_odd_even_eprom_inner(even_lo: &[u8], odd_hi: &[u8]) -> Result<Vec<u8>, String> {
    kivi_core::bin_export::merge_odd_even_eprom(even_lo, odd_hi).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn merge_odd_even_eprom_cmd(even_lo: Vec<u8>, odd_hi: Vec<u8>) -> Result<Vec<u8>, String> {
    merge_odd_even_eprom_inner(&even_lo, &odd_hi)
}

/// Offline partial calibration read merger (`merge_partial_read_into_full_bin`).
///
/// Read-only relative to the active workspace ROM; returns a newly synthesized
/// full-size buffer or an explicit alignment/bounds error without mutating active bytes.
pub fn merge_partial_read_inner(
    use_active_rom_as_base: bool,
    target_rom_size: usize,
    physical_base_address: u32,
    partial_read_address: u32,
    partial_data: &[u8],
    state: &AppState,
) -> Result<Vec<u8>, String> {
    if use_active_rom_as_base {
        let guard = super::lock_or_err(&state.memory, "memory")?;
        let mem = guard
            .as_ref()
            .ok_or_else(|| "No active binary loaded to use as base ROM".to_string())?;
        kivi_core::bin_export::merge_partial_read_into_full_bin(
            Some(mem.as_slice()),
            target_rom_size,
            physical_base_address,
            partial_read_address,
            partial_data,
        )
        .map_err(|e| e.to_string())
    } else {
        kivi_core::bin_export::merge_partial_read_into_full_bin(
            None,
            target_rom_size,
            physical_base_address,
            partial_read_address,
            partial_data,
        )
        .map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn merge_partial_read_cmd(
    use_active_rom_as_base: bool,
    target_rom_size: usize,
    physical_base_address: u32,
    partial_read_address: u32,
    partial_data: Vec<u8>,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    merge_partial_read_inner(
        use_active_rom_as_base,
        target_rom_size,
        physical_base_address,
        partial_read_address,
        &partial_data,
        &state,
    )
}
