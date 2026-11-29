//! Content-first smart file inspection, atomic batch import, workspace definition
//! verification, ROM memory map layout analysis, and 1-click cross-ROM definition porting.

use super::definitions::{import_a2l_definitions_inner, import_damos_definitions_inner};
use super::formats::{
    import_ols_project_inner, parse_ecu_ini_inner, parse_ecu_xml_inner, parse_kp_file_inner,
};
use super::project::import_kiviproj_bundle_inner;
use super::rom::{
    build_xdf_workspace_payload, load_bin_data_with_meta, set_rom_base_address_inner,
    XdfWorkspacePayload,
};
use super::smart_import_xdf::inspect_bytes_against_optional_rom;
use super::telemetry::import_datalog_csv_inner;
use super::window_io::{get_rom_session_summary_inner, open_rom_document_bytes_inner, RomSessionSummary};
use super::{lock_or_err, read_bounded_file_bytes, AppState, MAX_FILE_READ_BYTES};
use kivi_core::hash::BinaryHashes;
use kivi_core::hex_ingest::{ingest_firmware, sniff_valid_hex_or_srec, FirmwareFormat};
use kivi_core::ingest::ingest_binary;
use kivi_defs::model::MapDef;
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom,
    maps_to_definitions,
};
use kivi_formats::container::SgoContainer;
use kivi_formats::odx_flash::parse_odx_flash;
use kivi_formats::ols_project::parse_ols;
use kivi_formats::phf::{looks_like_ford_phf, parse_ford_phf};
use kivi_formats::sgo_frf_pack::frf_unpack_odx;
use kivi_formats::vbf::parse_vbf_segments;
use kivi_scanner::auto_port::{auto_port_definitions, AutoPortOptions, AutoPortReport};
use kivi_scanner::kp_parse::parse_kp_any;
use kivi_scanner::pair_verify::{
    specs_from_map_defs, verify_tables_detailed, DetailedContentVerdict, MatchLevel,
};
use kivi_scanner::rom_memory_map::{analyze_rom_memory_map, RomMemoryMap};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

const MAX_CONTAINER_ASSEMBLE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmartFileKind {
    RawBinary,
    HexSrec,
    Xdf,
    CsvXdf,
    A2l,
    Damos,
    KpPack,
    EcuXml,
    EcuIni,
    OlsProject,
    Vbf,
    Phf,
    Sgo,
    FrfOdx,
    KiviProject,
    BinStackerLayout,
    DatalogCsv,
    DatalogXdl,
    Adx,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmartFileCategory {
    Rom,
    Definition,
    Project,
    Telemetry,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartFileInspection {
    pub file_name: String,
    pub kind: SmartFileKind,
    pub category: SmartFileCategory,
    pub confidence: f64,
    pub byte_size: usize,
    pub reason: String,
    pub verification: Option<DetailedContentVerdict>,
    pub detected_tables: usize,
    pub summary_label: Option<String>,
    pub needs_base_address: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SmartImportFileInput {
    pub file_name: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub bytes: Option<Vec<u8>>,
    #[serde(default)]
    pub force_apply: bool,
    #[serde(default)]
    pub base_address: Option<u32>,
    #[serde(default)]
    pub decryption_key_hex: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartBatchImportOutcome {
    pub loaded_rom: bool,
    pub loaded_definitions: bool,
    pub loaded_project: bool,
    pub loaded_datalog: bool,
    pub awaiting_confirmation: bool,
    pub mismatch_file_name: Option<String>,
    pub inspections: Vec<SmartFileInspection>,
    pub session: RomSessionSummary,
    pub maps: Vec<MapDef>,
    pub verification: Option<DetailedContentVerdict>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    #[serde(default)]
    pub adx_document: Option<kivi_telemetry::adx::AdxDocument>,
    #[serde(default)]
    pub adx_links: Vec<(String, String)>,
    #[serde(default)]
    pub signature_match: Option<kivi_defs::patch::SignatureMatchResult>,
    #[serde(default)]
    pub xdf_details: Option<XdfWorkspacePayload>,
    #[serde(default)]
    pub password_required_file_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortAcrossRomsRequest {
    #[serde(default)]
    pub source_doc_id: Option<String>,
    #[serde(default)]
    pub source_rom_bytes: Option<Vec<u8>>,
    #[serde(default)]
    pub source_maps: Option<Vec<MapDef>>,
    #[serde(default)]
    pub target_doc_id: Option<String>,
    #[serde(default)]
    pub target_rom_bytes: Option<Vec<u8>>,
    #[serde(default)]
    pub target_rom_path: Option<String>,
    #[serde(default)]
    pub options: Option<AutoPortOptions>,
    #[serde(default)]
    pub apply_to_workspace: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortAcrossRomsOutcome {
    pub report: AutoPortReport,
    pub ported_maps: Vec<MapDef>,
    pub applied_to_workspace: bool,
    pub maps_revision: u64,
}

fn file_extension_lower(file_name: &str) -> String {
    std::path::Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

pub(crate) fn decode_utf8_or_latin1(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

pub(crate) fn category_for_kind(kind: SmartFileKind) -> SmartFileCategory {
    match kind {
        SmartFileKind::RawBinary
        | SmartFileKind::HexSrec
        | SmartFileKind::Vbf
        | SmartFileKind::Phf
        | SmartFileKind::Sgo
        | SmartFileKind::FrfOdx => SmartFileCategory::Rom,
        SmartFileKind::Xdf
        | SmartFileKind::CsvXdf
        | SmartFileKind::A2l
        | SmartFileKind::Damos
        | SmartFileKind::KpPack
        | SmartFileKind::EcuXml
        | SmartFileKind::EcuIni => SmartFileCategory::Definition,
        SmartFileKind::OlsProject | SmartFileKind::KiviProject | SmartFileKind::BinStackerLayout => SmartFileCategory::Project,
        SmartFileKind::DatalogCsv | SmartFileKind::DatalogXdl | SmartFileKind::Adx => SmartFileCategory::Telemetry,
        SmartFileKind::Unknown => SmartFileCategory::Unknown,
    }
}

fn looks_like_datalog_csv(head_text: &str, ext: &str) -> bool {
    let mut lines = head_text.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(header) = lines.next() else {
        return false;
    };
    let delim = if header.contains(',') {
        ','
    } else if header.contains(';') {
        ';'
    } else if header.contains('\t') {
        '\t'
    } else {
        return false;
    };
    let cols: Vec<String> = header
        .split(delim)
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();
    if cols.len() < 2 {
        return false;
    }
    let has_telemetry_col = cols.iter().any(|c| {
        c.contains("time")
            || c.contains("rpm")
            || c.contains("afr")
            || c.contains("lambda")
            || c.contains("tps")
            || c.contains("load")
            || c.contains("boost")
            || c.contains("iat")
            || c.contains("ect")
            || c.contains("maf")
            || c.contains("ign")
            || c.contains("knock")
    });
    if has_telemetry_col {
        return true;
    }
    if matches!(ext, "csv" | "tsv" | "log") {
        if let Some(second) = lines.next() {
            let numeric_cells = second
                .split(delim)
                .filter(|c| c.trim().parse::<f64>().is_ok())
                .count();
            return numeric_cells >= 2;
        }
    }
    false
}

/// Content-first smart format sniffer; uses file extension only as final tie-breaker.
pub fn sniff_file_kind(file_name: &str, bytes: &[u8]) -> (SmartFileKind, f64, String) {
    if bytes.is_empty() {
        return (SmartFileKind::Unknown, 0.0, "File is empty".to_string());
    }
    let ext = file_extension_lower(file_name);

    // 1. Binary container magics first.
    if bytes.len() >= 0x39 && &bytes[0..16] == b"SGML Object File" {
        return (
            SmartFileKind::Sgo,
            0.99,
            "Matched SGML Object File SGO container header".to_string(),
        );
    }
    if bytes.len() >= 24 && bytes[0..4] == 0x0000_000Bu32.to_le_bytes() && parse_ols(bytes).is_ok()
    {
        return (
            SmartFileKind::OlsProject,
            0.99,
            "Matched OLS binary project signature".to_string(),
        );
    }
    if looks_like_ford_phf(bytes) {
        return (
            SmartFileKind::Phf,
            0.98,
            "Matched Ford .phf '$' header and verified binary ':' record".to_string(),
        );
    }

    // 2. Text / XML / structured ASCII signatures (sample first 16 KiB).
    let sample_len = bytes.len().min(16 * 1024);
    let head = decode_utf8_or_latin1(&bytes[..sample_len]);
    let head_lower = head.to_ascii_lowercase();
    let trimmed = head_lower.trim_start();

    if trimmed.starts_with('{')
        && head_lower.contains("\"format_version\"")
        && head_lower.contains("\"original_rom_b64\"")
    {
        return (
            SmartFileKind::KiviProject,
            0.99,
            "Matched kiviTuner portable project manifest".to_string(),
        );
    }

    if head_lower.contains("<xdfformat")
        || (ext != "adx" && bytes.starts_with(&[0x05, 0x22, 0x97, 0x00]))
    {
        return (
            SmartFileKind::Xdf,
            0.99,
            "Matched XDFFORMAT calibration definition header".to_string(),
        );
    }

    if head_lower.contains("<adxformat")
        || (ext == "adx" && bytes.starts_with(&[0x05, 0x22, 0x97, 0x00]))
    {
        return (
            SmartFileKind::Adx,
            0.98,
            "Matched ADX telemetry acquisition definition".to_string(),
        );
    }

    if (head_lower.contains("<rom") || head_lower.contains("<ecuxml"))
        && (head_lower.contains("<table")
            || head_lower.contains("<scaling")
            || head_lower.contains("<romid"))
    {
        return (
            SmartFileKind::EcuXml,
            0.98,
            "Matched ECU XML table definition structure".to_string(),
        );
    }

    if head_lower.contains("<odx")
        || (head_lower.contains("<flash") && head_lower.contains("<datablocks"))
    {
        return (
            SmartFileKind::FrfOdx,
            0.98,
            "Matched ODX flash container XML".to_string(),
        );
    }

    if head_lower.contains("vbf_version") && head.contains('{') {
        return (
            SmartFileKind::Vbf,
            0.98,
            "Matched VBF flash container header".to_string(),
        );
    }

    if head.contains("ASAP2_VERSION")
        || (head.contains("/begin MODULE")
            && (head.contains("/begin CHARACTERISTIC") || head.contains("/begin AXIS_PTS")))
    {
        return (
            SmartFileKind::A2l,
            0.99,
            "Matched ASAP2 / A2L definition blocks".to_string(),
        );
    }

    if head.contains("/DMD")
        || head.contains("/SPZ")
        || (head.contains("/UMP") && head.contains("/ECU"))
    {
        return (
            SmartFileKind::Damos,
            0.98,
            "Matched DAMOS record directives (/DMD /SPZ /UMP)".to_string(),
        );
    }

    if matches!(
        sniff_valid_hex_or_srec(bytes),
        FirmwareFormat::IntelHex | FirmwareFormat::SRecord
    ) {
        return (
            SmartFileKind::HexSrec,
            0.99,
            "Verified Intel HEX / Motorola S-Record checksummed frames".to_string(),
        );
    }

    if (head_lower.contains("[megatune]") || head_lower.contains("[tunerstudio]"))
        || (ext == "ini" && (head_lower.contains("[constants]") || head_lower.contains("signature")))
    {
        return (
            SmartFileKind::EcuIni,
            0.96,
            "Matched ECU INI configuration sections".to_string(),
        );
    }

    if parse_kp_any(bytes).is_ok() {
        return (
            SmartFileKind::KpPack,
            0.95,
            "Verified binary or plaintext KP map pack header".to_string(),
        );
    }

    if head_lower.contains("<xdlformat") {
        return (
            SmartFileKind::DatalogXdl,
            0.99,
            "Matched <XDLFORMAT> XML datalog session".to_string(),
        );
    }

    if head_lower.contains("[binstacker]") && (ext == "bsl" || head_lower.contains("blocksize")) {
        return (
            SmartFileKind::BinStackerLayout,
            0.96,
            "Matched [BinStacker] multi-bank layout (.bsl)".to_string(),
        );
    }

    if (head_lower.contains("objtype") && head_lower.contains("zoffset"))
        || (matches!(ext.as_str(), "csv" | "tsv" | "txt")
            && head_lower.contains("zoffsethex")
            && head_lower.contains("name"))
    {
        return (
            SmartFileKind::CsvXdf,
            0.95,
            "Detected delimited CSV/TSV parameter table with ObjType/ZOffsetHex columns".to_string(),
        );
    }

    if looks_like_datalog_csv(&head, &ext) {
        return (
            SmartFileKind::DatalogCsv,
            0.92,
            "Detected delimited telemetry datalog columns".to_string(),
        );
    }

    // 3. Extension tie-breakers for encrypted containers / legacy text variants / raw binaries.
    match ext.as_str() {
        "frf" => (
            SmartFileKind::FrfOdx,
            0.88,
            "Identified FRF encrypted flash archive by extension".to_string(),
        ),
        "odx" | "pdx" => (
            SmartFileKind::FrfOdx,
            0.85,
            "Identified ODX flash file by extension".to_string(),
        ),
        "vbf" => (
            SmartFileKind::Vbf,
            0.85,
            "Identified VBF flash file by extension".to_string(),
        ),
        "phf" => (
            SmartFileKind::Phf,
            0.85,
            "Identified Ford PHF flash file by extension".to_string(),
        ),
        "sgo" => (
            SmartFileKind::Sgo,
            0.85,
            "Identified SGO flash file by extension".to_string(),
        ),
        "xdf" => (
            SmartFileKind::Xdf,
            0.82,
            "Identified XDF definition file by extension".to_string(),
        ),
        "a2l" => (
            SmartFileKind::A2l,
            0.82,
            "Identified A2L definition file by extension".to_string(),
        ),
        "dam" | "damos" => (
            SmartFileKind::Damos,
            0.82,
            "Identified DAMOS definition file by extension".to_string(),
        ),
        "kp" => (
            SmartFileKind::KpPack,
            0.80,
            "Identified KP map pack by extension".to_string(),
        ),
        "ols" => (
            SmartFileKind::OlsProject,
            0.80,
            "Identified OLS project file by extension".to_string(),
        ),
        "kiviproj" => (
            SmartFileKind::KiviProject,
            0.85,
            "Identified kiviTuner project file by extension".to_string(),
        ),
        "hex" | "s19" | "s28" | "s37" | "srec" | "mot" => (
            SmartFileKind::HexSrec,
            0.78,
            "Identified text firmware container by extension".to_string(),
        ),
        "ini" => (
            SmartFileKind::EcuIni,
            0.75,
            "Identified ECU INI definition by extension".to_string(),
        ),
        "xml" => (
            SmartFileKind::EcuXml,
            0.70,
            "Identified XML file as ECU XML candidate".to_string(),
        ),
        "csv" | "tsv" | "log" => (
            SmartFileKind::DatalogCsv,
            0.72,
            "Identified delimited log file by extension".to_string(),
        ),
        "xdl" => (
            SmartFileKind::DatalogXdl,
            0.82,
            "Identified XML datalog session (.xdl) by extension".to_string(),
        ),
        "bsl" => (
            SmartFileKind::BinStackerLayout,
            0.80,
            "Identified Bin Stacker Layout (.bsl) by extension".to_string(),
        ),
        "adx" => (
            SmartFileKind::Adx,
            0.85,
            "Identified ADX telemetry definition by extension".to_string(),
        ),
        _ => (
            SmartFileKind::RawBinary,
            0.90,
            format!("Raw ROM binary payload ({} bytes)", bytes.len()),
        ),
    }
}

fn assemble_sparse_segments(
    segments: &[(u32, &[u8])],
    empty_err: &str,
) -> Result<(Vec<u8>, Option<u32>), String> {
    if segments.is_empty() {
        return Err(empty_err.to_string());
    }
    let min_base = segments.iter().map(|(a, _)| *a).min().unwrap_or(0);
    let mut max_end = min_base as u64;
    for &(addr, data) in segments {
        let end = (addr as u64).saturating_add(data.len() as u64);
        if end > max_end {
            max_end = end;
        }
    }
    let span = max_end.saturating_sub(min_base as u64) as usize;
    if span > 0 && span <= MAX_CONTAINER_ASSEMBLE_BYTES {
        let mut buf = vec![0xFFu8; span];
        for &(addr, data) in segments {
            let off = addr.saturating_sub(min_base) as usize;
            let end = off.saturating_add(data.len()).min(buf.len());
            let copy_len = end.saturating_sub(off);
            buf[off..end].copy_from_slice(&data[..copy_len]);
        }
        Ok((buf, Some(min_base)))
    } else {
        let mut concat = Vec::new();
        for &(_, data) in segments {
            if concat.len().saturating_add(data.len()) > MAX_CONTAINER_ASSEMBLE_BYTES {
                return Err("Container payload exceeds 32 MiB assembly cap".to_string());
            }
            concat.extend_from_slice(data);
        }
        Ok((concat, Some(min_base)))
    }
}

fn decode_hex_material(hex: &str) -> Result<Vec<u8>, String> {
    let clean: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if !clean.len().is_multiple_of(2) {
        return Err("Decryption key hex must have an even number of nibbles".to_string());
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for pair in clean.as_bytes().as_chunks::<2>().0 {
        let s = std::str::from_utf8(pair).map_err(|e| e.to_string())?;
        let b = u8::from_str_radix(s, 16)
            .map_err(|e| format!("Invalid hex key byte '{s}': {e}"))?;
        out.push(b);
    }
    Ok(out)
}

fn resolve_input_bytes(file: &SmartImportFileInput) -> Result<Vec<u8>, String> {
    if let Some(ref raw) = file.bytes {
        return Ok(raw.clone());
    }
    if let Some(ref p) = file.path {
        return read_bounded_file_bytes(p, MAX_FILE_READ_BYTES);
    }
    Err(format!(
        "No bytes or readable file path supplied for '{}'",
        file.file_name
    ))
}

fn load_rom_container_into_workspace(
    kind: SmartFileKind,
    file: &SmartImportFileInput,
    bytes: &[u8],
    open_as_new_tab: bool,
    state: &AppState,
) -> Result<(), String> {
    let (rom_bytes, container_base): (Vec<u8>, Option<u32>) = match kind {
        SmartFileKind::RawBinary => (bytes.to_vec(), file.base_address),
        SmartFileKind::HexSrec => {
            let res = ingest_firmware(bytes, 0xFF).map_err(|e| e.to_string())?;
            (res.bytes, file.base_address.or(res.base_address))
        }
        SmartFileKind::Vbf => {
            let (_hdr, segs) = parse_vbf_segments(bytes).map_err(|e| e.to_string())?;
            let spans: Vec<(u32, &[u8])> =
                segs.iter().map(|s| (s.start_address, s.data.as_slice())).collect();
            let (buf, base) = assemble_sparse_segments(&spans, "VBF contains no flash segments")?;
            (buf, file.base_address.or(base))
        }
        SmartFileKind::Phf => {
            let parsed = parse_ford_phf(bytes)?;
            let spans: Vec<(u32, &[u8])> = parsed
                .segments
                .iter()
                .map(|(addr, data)| (*addr, data.as_slice()))
                .collect();
            let (buf, base) = assemble_sparse_segments(&spans, "PHF contains no binary segments")?;
            (buf, file.base_address.or(base))
        }
        SmartFileKind::Sgo => {
            let parsed = SgoContainer::parse_sgo(bytes)?;
            let spans: Vec<(u32, &[u8])> = parsed
                .blocks
                .iter()
                .map(|b| (b.block_address, b.data.as_slice()))
                .collect();
            let (buf, base) = assemble_sparse_segments(&spans, "SGO contains no data blocks")?;
            (buf, file.base_address.or(base))
        }
        SmartFileKind::FrfOdx => {
            let odx_xml_bytes = if file_extension_lower(&file.file_name) == "frf" {
                let key_hex = file.decryption_key_hex.as_deref().ok_or_else(|| {
                    "FRF archive requires a decryption key to extract ODX payload".to_string()
                })?;
                let key = decode_hex_material(key_hex)?;
                let (_entry_name, plain) = frf_unpack_odx(bytes, &key)?;
                plain
            } else {
                bytes.to_vec()
            };
            let odx_text = decode_utf8_or_latin1(&odx_xml_bytes);
            let doc = parse_odx_flash(&odx_text).map_err(|e| e.to_string())?;
            let spans: Vec<(u32, &[u8])> = doc
                .data_blocks
                .iter()
                .filter_map(|b| {
                    doc.flash_data
                        .iter()
                        .find(|fd| fd.short_name == b.flashdata_ref)
                        .map(|fd| (b.source_start_address, fd.data.as_slice()))
                })
                .collect();
            let (buf, base) = assemble_sparse_segments(
                &spans,
                "ODX container has no inline binary flash blocks",
            )?;
            (buf, file.base_address.or(base))
        }
        other => {
            return Err(format!("Cannot load non-ROM file kind '{other:?}' as binary ROM"));
        }
    };

    if open_as_new_tab {
        open_rom_document_bytes_inner(
            None,
            Some(&file.file_name),
            file.path.as_deref(),
            &rom_bytes,
            state,
        )?;
    } else {
        load_bin_data_with_meta(&rom_bytes, Some(&file.file_name), file.path.as_deref(), state)?;
    }
    if let Some(base) = container_base {
        set_rom_base_address_inner(Some(base), state)?;
    }
    Ok(())
}

/// Imports one or more mixed ECU files in dependency order:
/// 1) Projects (`kiviproj` / `ols`)
/// 2) ROM images & flash containers (`bin` / `hex` / `srec` / `vbf` / `sgo` / `odx`)
/// 3) Definition files (`xdf` / `a2l` / `damos` / `kp` / `xml` / `ini`) verified against the active ROM
/// 4) Telemetry datalogs (`csv` / `tsv` / `log`)
pub async fn import_files_batch_smart_inner(
    files: &[SmartImportFileInput],
    app: Option<AppHandle>,
    state: &AppState,
) -> Result<SmartBatchImportOutcome, String> {
    if files.is_empty() {
        return Err("No files supplied to smart import".to_string());
    }

    struct ResolvedInput<'a> {
        input: &'a SmartImportFileInput,
        bytes: Vec<u8>,
        kind: SmartFileKind,
        category: SmartFileCategory,
    }

    let mut resolved = Vec::with_capacity(files.len());
    for f in files {
        let bytes = resolve_input_bytes(f)?;
        let (kind, _, _) = sniff_file_kind(&f.file_name, &bytes);
        resolved.push(ResolvedInput {
            input: f,
            bytes,
            kind,
            category: category_for_kind(kind),
        });
    }

    let priority = |cat: SmartFileCategory, kind: SmartFileKind| -> u8 {
        match cat {
            SmartFileCategory::Project => 0,
            SmartFileCategory::Rom => 1,
            SmartFileCategory::Definition => 2,
            SmartFileCategory::Telemetry => 3,
            SmartFileCategory::Unknown => {
                if kind == SmartFileKind::Unknown {
                    4
                } else {
                    2
                }
            }
        }
    };
    resolved.sort_by_key(|r| priority(r.category, r.kind));

    let mut loaded_rom = false;
    let mut loaded_definitions = false;
    let mut loaded_project = false;
    let mut loaded_datalog = false;
    let mut awaiting_confirmation = false;
    let mut mismatch_file_name: Option<String> = None;
    let mut password_required_file_name: Option<String> = None;
    let mut final_verification: Option<DetailedContentVerdict> = None;
    let mut warnings: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut adx_document: Option<kivi_telemetry::adx::AdxDocument> = None;
    let mut adx_links: Vec<(String, String)> = Vec::new();
    let mut signature_match: Option<kivi_defs::patch::SignatureMatchResult> = None;
    let mut xdf_details: Option<XdfWorkspacePayload> = None;
    let mut inspections: Vec<SmartFileInspection> = Vec::with_capacity(resolved.len());

    let existing_doc_count = {
        let docs = lock_or_err(&state.documents, "documents")?;
        docs.docs.len()
    };

    for item in &resolved {
        match item.category {
            SmartFileCategory::Project => {
                match item.kind {
                    SmartFileKind::KiviProject => {
                        let json = decode_utf8_or_latin1(&item.bytes);
                        match import_kiviproj_bundle_inner(&json, state) {
                            Ok(out) => {
                                loaded_project = true;
                                loaded_rom = true;
                                loaded_definitions = true;
                                if let Some(details) = out.xdf_details {
                                    if details.signature_match.as_ref().is_some_and(|s| s.has_signatures) {
                                        signature_match = details.signature_match.clone();
                                    }
                                    xdf_details = Some(details);
                                }
                            }
                            Err(e) => errors.push(format!("{}: {e}", item.input.file_name)),
                        }
                    }
                    SmartFileKind::OlsProject => {
                        match import_ols_project_inner(&item.bytes, Some(0), true, true, state) {
                            Ok(out) => {
                                loaded_project = true;
                                if out.loaded_rom_len.is_some() {
                                    loaded_rom = true;
                                }
                                if !out.maps.is_empty() {
                                    loaded_definitions = true;
                                }
                                *lock_or_err(&state.xdf_definitions, "xdf_definitions")? = None;
                                xdf_details = None;
                                warnings.extend(out.summary.warnings);
                            }
                            Err(e) => errors.push(format!("{}: {e}", item.input.file_name)),
                        }
                    }
                    SmartFileKind::BinStackerLayout => {
                        let text = decode_utf8_or_latin1(&item.bytes);
                        match kivi_physics::bin_stacker::parse_bsl_layout(&text) {
                            Ok(layout) => {
                                warnings.push(format!(
                                    "Parsed .bsl layout '{}' ({} slots × {} B -> {} B, fill 0x{:02X}{})",
                                    layout.name,
                                    layout.slots,
                                    layout.block_size,
                                    layout.output_size,
                                    layout.fill_byte,
                                    if layout.end_justify { ", end-justified" } else { "" }
                                ));
                            }
                            Err(e) => errors.push(format!("{}: {e}", item.input.file_name)),
                        }
                    }
                    _ => {}
                }
                inspections.push(inspect_bytes_against_optional_rom(
                    &item.input.file_name,
                    &item.bytes,
                    None,
                    item.input.base_address,
                ));
            }
            SmartFileCategory::Rom => {
                let open_new_tab = existing_doc_count > 0 || loaded_rom;
                match load_rom_container_into_workspace(
                    item.kind,
                    item.input,
                    &item.bytes,
                    open_new_tab,
                    state,
                ) {
                    Ok(()) => {
                        loaded_rom = true;
                    }
                    Err(e) => errors.push(format!("{}: {e}", item.input.file_name)),
                }
                let (rom_opt, base_opt) = {
                    let g = lock_or_err(&state.memory, "memory")?;
                    (
                        g.as_ref().map(|m| m.as_slice().to_vec()),
                        g.as_ref().and_then(|m| m.base_address()),
                    )
                };
                inspections.push(inspect_bytes_against_optional_rom(
                    &item.input.file_name,
                    &item.bytes,
                    rom_opt.as_deref(),
                    base_opt,
                ));
            }
            SmartFileCategory::Definition => {
                let (rom_snap, base_opt) = {
                    let g = lock_or_err(&state.memory, "memory")?;
                    (
                        g.as_ref().map(|m| m.as_slice().to_vec()),
                        item.input
                            .base_address
                            .or_else(|| g.as_ref().and_then(|m| m.base_address())),
                    )
                };
                let inspection = inspect_bytes_against_optional_rom(
                    &item.input.file_name,
                    &item.bytes,
                    rom_snap.as_deref(),
                    base_opt,
                );
                let is_mismatch = inspection
                    .verification
                    .as_ref()
                    .is_some_and(|v| v.match_level == MatchLevel::Mismatch);
                if inspection.verification.is_some() {
                    final_verification = inspection.verification.clone();
                }

                if is_mismatch && !item.input.force_apply {
                    awaiting_confirmation = true;
                    mismatch_file_name = Some(item.input.file_name.clone());
                    warnings.push(format!(
                        "Definition '{}' appears mismatched with the active ROM; awaiting confirmation before loading",
                        item.input.file_name
                    ));
                    inspections.push(inspection);
                    continue;
                }

                let text = decode_utf8_or_latin1(&item.bytes);
                let res: Result<(), String> = match item.kind {
                    SmartFileKind::Xdf => {
                        let pw_opt = item
                            .input
                            .password
                            .as_deref()
                            .or(item.input.decryption_key_hex.as_deref());
                        let mut defs = match kivi_defs::xdf::parse_xdf_full_with_password(
                            &item.bytes,
                            pw_opt,
                        ) {
                            Ok(d) => d,
                            Err(kivi_defs::xdf::XdfError::Encrypted(msg)) => {
                                awaiting_confirmation = true;
                                password_required_file_name = Some(item.input.file_name.clone());
                                errors.push(format!("{}: {msg}", item.input.file_name));
                                inspections.push(inspection);
                                continue;
                            }
                            Err(e) => {
                                errors.push(format!("{}: {e}", item.input.file_name));
                                inspections.push(inspection);
                                continue;
                            }
                        };
                        let mem_guard = lock_or_err(&state.memory, "memory")?;
                        let mut maps_guard = lock_or_err(&state.maps, "maps")?;
                        let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
                        let sig_opt = mem_guard.as_ref().map(|mem| {
                            hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
                            kivi_defs::patch::match_default_def_signatures(mem.as_slice(), &defs)
                        });
                        if let Some(ref sig) = sig_opt {
                            if sig.has_signatures {
                                signature_match = Some(sig.clone());
                            }
                        }
                        let workspace_maps = definitions_to_workspace_maps(&defs);
                        *maps_guard = workspace_maps.clone();
                        xdf_details = Some(build_xdf_workspace_payload(
                            &defs,
                            workspace_maps,
                            sig_opt,
                        ));
                        *xdf_defs_guard = Some(defs);
                        state.bump_maps();
                        Ok(())
                    }
                    SmartFileKind::CsvXdf => {
                        let mut defs = kivi_defs::csv_import::parse_delimited_xdf(&text, None)?;
                        let mem_guard = lock_or_err(&state.memory, "memory")?;
                        let mut maps_guard = lock_or_err(&state.maps, "maps")?;
                        let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
                        let sig_opt = mem_guard.as_ref().map(|mem| {
                            hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
                            kivi_defs::patch::match_default_def_signatures(mem.as_slice(), &defs)
                        });
                        let workspace_maps = definitions_to_workspace_maps(&defs);
                        *maps_guard = workspace_maps.clone();
                        xdf_details = Some(build_xdf_workspace_payload(
                            &defs,
                            workspace_maps,
                            sig_opt,
                        ));
                        *xdf_defs_guard = Some(defs);
                        state.bump_maps();
                        Ok(())
                    }
                    SmartFileKind::A2l => {
                        *lock_or_err(&state.xdf_definitions, "xdf_definitions")? = None;
                        xdf_details = None;
                        import_a2l_definitions_inner(&text, base_opt, true, state).map(|_| ())
                    }
                    SmartFileKind::Damos => {
                        *lock_or_err(&state.xdf_definitions, "xdf_definitions")? = None;
                        xdf_details = None;
                        import_damos_definitions_inner(&text, base_opt, true, state).map(|_| ())
                    }
                    SmartFileKind::KpPack => {
                        *lock_or_err(&state.xdf_definitions, "xdf_definitions")? = None;
                        xdf_details = None;
                        parse_kp_file_inner(&item.bytes, true, state).map(|_| ())
                    }
                    SmartFileKind::EcuXml => {
                        *lock_or_err(&state.xdf_definitions, "xdf_definitions")? = None;
                        xdf_details = None;
                        parse_ecu_xml_inner(&text, true, state).map(|_| ())
                    }
                    SmartFileKind::EcuIni => {
                        *lock_or_err(&state.xdf_definitions, "xdf_definitions")? = None;
                        xdf_details = None;
                        parse_ecu_ini_inner(&text, &[], true, state).map(|_| ())
                    }
                    _ => Err(format!("Unsupported definition format for '{}'", item.input.file_name)),
                };
                match res {
                    Ok(()) => {
                        loaded_definitions = true;
                        if let Some(ref v) = inspection.verification {
                            if v.match_level == MatchLevel::Warning {
                                warnings.push(v.summary.clone());
                            }
                        }
                    }
                    Err(e) => errors.push(format!("{}: {e}", item.input.file_name)),
                }
                inspections.push(inspection);
            }
            SmartFileCategory::Telemetry => {
                if item.kind == SmartFileKind::Adx {
                    match kivi_telemetry::adx::parse_adx_bytes(&item.bytes) {
                        Ok(doc) => {
                            let ws_maps = lock_or_err(&state.maps, "maps")?.clone();
                            let links = kivi_telemetry::adx::auto_link_xdf_to_adx(&ws_maps, &doc);
                            if !links.is_empty() {
                                warnings.push(format!(
                                    "Auto-linked {} XDF parameters to ADX '{}' channels",
                                    links.len(),
                                    doc.title
                                ));
                            }
                            adx_links = links;
                            state.telemetry.set_active_adx(Some(doc.clone())).await;
                            adx_document = Some(doc);
                            loaded_datalog = true;
                        }
                        Err(e) => errors.push(format!("{}: {e}", item.input.file_name)),
                    }
                } else {
                    let text = decode_utf8_or_latin1(&item.bytes);
                    match import_datalog_csv_inner(text, app.clone(), state).await {
                        Ok(_) => loaded_datalog = true,
                        Err(e) => errors.push(format!("{}: {e}", item.input.file_name)),
                    }
                }
                inspections.push(inspect_bytes_against_optional_rom(
                    &item.input.file_name,
                    &item.bytes,
                    None,
                    None,
                ));
            }
            SmartFileCategory::Unknown => {
                errors.push(format!(
                    "Unrecognized or empty file '{}'",
                    item.input.file_name
                ));
                inspections.push(inspect_bytes_against_optional_rom(
                    &item.input.file_name,
                    &item.bytes,
                    None,
                    None,
                ));
            }
        }
    }

    if final_verification.is_none() {
        if let Ok(v) = verify_workspace_definitions_inner(state) {
            final_verification = Some(v);
        }
    }

    let session = get_rom_session_summary_inner(state)?;
    let maps = lock_or_err(&state.maps, "maps")?.clone();

    Ok(SmartBatchImportOutcome {
        loaded_rom,
        loaded_definitions,
        loaded_project,
        loaded_datalog,
        awaiting_confirmation,
        mismatch_file_name,
        inspections,
        session,
        maps,
        verification: final_verification,
        warnings,
        errors,
        adx_document,
        adx_links,
        signature_match,
        xdf_details,
        password_required_file_name,
    })
}

#[tauri::command]
pub async fn import_file_smart_cmd(
    file: SmartImportFileInput,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SmartBatchImportOutcome, String> {
    import_files_batch_smart_inner(&[file], Some(app), &state).await
}

#[tauri::command]
pub async fn import_files_batch_smart_cmd(
    files: Vec<SmartImportFileInput>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SmartBatchImportOutcome, String> {
    import_files_batch_smart_inner(&files, Some(app), &state).await
}

pub(crate) fn verify_map_defs_against_rom(
    rom_bytes: &[u8],
    maps: &[MapDef],
) -> DetailedContentVerdict {
    let specs = specs_from_map_defs(maps);
    verify_tables_detailed(rom_bytes, &specs)
}

pub fn verify_workspace_definitions_inner(
    state: &AppState,
) -> Result<DetailedContentVerdict, String> {
    let (rom_bytes, maps) = {
        let mem_guard = lock_or_err(&state.memory, "memory")?;
        let maps_guard = lock_or_err(&state.maps, "maps")?;
        let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
        (mem.as_slice().to_vec(), maps_guard.clone())
    };
    Ok(verify_map_defs_against_rom(&rom_bytes, &maps))
}

#[tauri::command]
pub fn verify_workspace_definitions_cmd(
    state: State<'_, AppState>,
) -> Result<DetailedContentVerdict, String> {
    verify_workspace_definitions_inner(&state)
}

fn map_spans_for_rom(maps: &[MapDef], rom_len: usize) -> Vec<(usize, usize)> {
    let mut spans = Vec::with_capacity(maps.len());
    for m in maps {
        let elem = m.dtype.byte_size().max(1);
        let cells = m.rows.saturating_mul(m.cols);
        let bytes_len = if m.major_stride_bits == 0 && m.minor_stride_bits == 0 {
            cells.saturating_mul(elem)
        } else {
            let major_count = if m.column_major { m.cols } else { m.rows };
            let minor_count = if m.column_major { m.rows } else { m.cols };
            let minor_bytes = (m.minor_stride_bits.max((elem * 8) as i32) as usize) / 8;
            let major_bytes =
                (m.major_stride_bits.max((minor_count * minor_bytes * 8) as i32) as usize) / 8;
            major_count.saturating_mul(major_bytes).max(elem)
        };
        if m.address < rom_len && bytes_len > 0 {
            let end = m.address.saturating_add(bytes_len).min(rom_len);
            if end > m.address {
                spans.push((m.address, end));
            }
        }
    }
    spans
}

pub(crate) fn analyze_rom_memory_map_with_maps(
    rom_bytes: &[u8],
    maps: &[MapDef],
) -> RomMemoryMap {
    let spans = map_spans_for_rom(maps, rom_bytes.len());
    analyze_rom_memory_map(rom_bytes, &spans)
}

pub(crate) fn snapshot_doc_rom_and_maps(
    doc_id: Option<&str>,
    state: &AppState,
) -> Result<(Vec<u8>, Vec<MapDef>), String> {
    let docs_guard = lock_or_err(&state.documents, "documents")?;
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let maps_guard = lock_or_err(&state.maps, "maps")?;

    match doc_id {
        Some(id) if docs_guard.active_id.as_deref() != Some(id) => {
            let doc = docs_guard
                .docs
                .iter()
                .find(|d| d.id == id)
                .ok_or_else(|| format!("ROM document not found: {id}"))?;
            let mem = doc
                .memory
                .as_ref()
                .ok_or_else(|| format!("ROM document '{id}' has no binary loaded"))?;
            Ok((mem.as_slice().to_vec(), doc.maps.clone()))
        }
        _ => {
            let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
            Ok((mem.as_slice().to_vec(), maps_guard.clone()))
        }
    }
}

pub fn analyze_workspace_memory_map_inner(
    doc_id: Option<&str>,
    state: &AppState,
) -> Result<RomMemoryMap, String> {
    let (rom_bytes, maps) = snapshot_doc_rom_and_maps(doc_id, state)?;
    Ok(analyze_rom_memory_map_with_maps(&rom_bytes, &maps))
}

#[tauri::command]
pub fn analyze_workspace_memory_map_cmd(
    doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<RomMemoryMap, String> {
    analyze_workspace_memory_map_inner(doc_id.as_deref(), &state)
}

pub fn port_definitions_across_roms_inner(
    req: &PortAcrossRomsRequest,
    state: &AppState,
) -> Result<PortAcrossRomsOutcome, String> {
    struct TargetLockInfo {
        bytes: Vec<u8>,
        sha256: String,
        target_doc_id: Option<String>,
        is_active: bool,
    }

    let (source_rom, source_maps, target_info) = {
        let docs_guard = lock_or_err(&state.documents, "documents")?;
        let mem_guard = lock_or_err(&state.memory, "memory")?;
        let maps_guard = lock_or_err(&state.maps, "maps")?;

        let resolve_doc = |doc_opt: Option<&str>| -> Result<(Vec<u8>, Vec<MapDef>, BinaryHashes, bool), String> {
            match doc_opt {
                Some(id) if docs_guard.active_id.as_deref() != Some(id) => {
                    let entry = docs_guard
                        .docs
                        .iter()
                        .find(|d| d.id == id)
                        .ok_or_else(|| format!("ROM document not found: {id}"))?;
                    let mem = entry
                        .memory
                        .as_ref()
                        .ok_or_else(|| format!("ROM document '{id}' has no binary loaded"))?;
                    Ok((mem.as_slice().to_vec(), entry.maps.clone(), mem.hashes().clone(), false))
                }
                _ => {
                    let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
                    Ok((mem.as_slice().to_vec(), maps_guard.clone(), mem.hashes().clone(), true))
                }
            }
        };

        let (src_bytes, src_doc_maps) = if let Some(ref b) = req.source_rom_bytes {
            let mem = ingest_binary(b).map_err(|e| e.to_string())?;
            (mem.as_slice().to_vec(), maps_guard.clone())
        } else {
            let (b, m, _, _) = resolve_doc(req.source_doc_id.as_deref())?;
            (b, m)
        };
        let resolved_src_maps = req.source_maps.clone().unwrap_or(src_doc_maps);

        let target_info = if let Some(ref tb) = req.target_rom_bytes {
            let mem = ingest_binary(tb).map_err(|e| e.to_string())?;
            TargetLockInfo {
                sha256: mem.hashes().sha256.clone(),
                bytes: mem.as_slice().to_vec(),
                target_doc_id: None,
                is_active: false,
            }
        } else if let Some(ref tp) = req.target_rom_path {
            let raw = read_bounded_file_bytes(tp, MAX_FILE_READ_BYTES)?;
            let mem = ingest_binary(&raw).map_err(|e| e.to_string())?;
            TargetLockInfo {
                sha256: mem.hashes().sha256.clone(),
                bytes: mem.as_slice().to_vec(),
                target_doc_id: None,
                is_active: false,
            }
        } else if req.target_doc_id.is_some() {
            let (b, _, h, is_active) = resolve_doc(req.target_doc_id.as_deref())?;
            TargetLockInfo {
                bytes: b,
                sha256: h.sha256,
                target_doc_id: req.target_doc_id.clone(),
                is_active,
            }
        } else {
            return Err("Either target_doc_id, target_rom_bytes, or target_rom_path must be supplied".to_string());
        };

        (src_bytes, resolved_src_maps, target_info)
    };

    if source_maps.is_empty() {
        return Err("Source definitions list is empty; load or supply definitions to port".to_string());
    }

    let source_defs = maps_to_definitions(source_maps);
    let opts = req.options.clone().unwrap_or_default();
    let report = auto_port_definitions(&source_rom, &source_defs, &target_info.bytes, &opts);
    let mut ported_maps = definitions_to_workspace_maps(&report.ported_definitions);
    hydrate_maps_axes_from_rom(&mut ported_maps, &target_info.bytes);

    let mut applied = false;
    let mut maps_revision = state.revisions().maps_revision;
    if req.apply_to_workspace && !ported_maps.is_empty() {
        let mut docs_guard = lock_or_err(&state.documents, "documents")?;
        let mem_guard = lock_or_err(&state.memory, "memory")?;
        let mut maps_guard = lock_or_err(&state.maps, "maps")?;

        if target_info.target_doc_id.is_some() {
            let tid = target_info.target_doc_id.as_deref();
            if target_info.is_active && docs_guard.active_id.as_deref() == tid {
                if let Some(mem) = mem_guard.as_ref() {
                    if mem.hashes().sha256 == target_info.sha256 {
                        *maps_guard = ported_maps.clone();
                        maps_revision = state.bump_maps().maps_revision;
                        applied = true;
                    }
                }
            } else if let Some(id) = tid {
                if let Some(doc) = docs_guard.docs.iter_mut().find(|d| d.id == id) {
                    if doc
                        .memory
                        .as_ref()
                        .is_some_and(|m| m.hashes().sha256 == target_info.sha256)
                    {
                        doc.maps = ported_maps.clone();
                        applied = true;
                    }
                }
            }
        } else {
            // Standalone target ROM bytes/path passed with apply_to_workspace=true:
            // update active workspace definitions only if active ROM matches target SHA-256.
            if let Some(mem) = mem_guard.as_ref() {
                if mem.hashes().sha256 == target_info.sha256 {
                    *maps_guard = ported_maps.clone();
                    maps_revision = state.bump_maps().maps_revision;
                    applied = true;
                }
            }
        }
    }

    Ok(PortAcrossRomsOutcome {
        report,
        ported_maps,
        applied_to_workspace: applied,
        maps_revision,
    })
}

#[tauri::command]
pub fn port_definitions_across_roms_cmd(
    request: PortAcrossRomsRequest,
    state: State<'_, AppState>,
) -> Result<PortAcrossRomsOutcome, String> {
    port_definitions_across_roms_inner(&request, &state)
}
