//! Content-first smart file inspection, atomic batch import, workspace definition
//! verification, ROM memory map layout analysis, and 1-click cross-ROM definition porting.

use super::definitions::{import_a2l_definitions_inner, import_damos_definitions_inner};
use super::formats::{
    import_ols_project_inner, parse_ecu_ini_inner, parse_ecu_xml_from_path_inner,
    parse_ecu_xml_inner, parse_kp_file_inner,
};
use super::project::import_kiviproj_bundle_inner;
use super::rom::{
    build_xdf_workspace_payload_with_safety, evaluate_definitions_safety_gate,
    evaluate_safety_gate_with_compat, load_bin_data_with_meta, set_rom_base_address_inner,
    XdfWorkspacePayload,
};
use super::smart_import_xdf::inspect_bytes_against_optional_rom;
use super::telemetry::import_datalog_csv_inner;
use super::window_io::{get_rom_session_summary_inner, open_rom_document_bytes_inner, RomSessionSummary};
use super::{lock_or_err, read_bounded_file_bytes, AppState, MAX_FILE_READ_BYTES};
use kivi_core::hash::BinaryHashes;
use kivi_core::hex_ingest::{decode_hex_bytes, ingest_firmware_sparse};
use kivi_core::ingest::ingest_binary;
use kivi_defs::model::MapDef;
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom,
    maps_to_definitions,
};
use kivi_formats::container::SgoContainer;
use kivi_formats::odx_flash::parse_odx_flash;
use kivi_formats::phf::parse_ford_phf;
use kivi_formats::sgo_frf_pack::frf_unpack_odx;
use kivi_formats::vbf::parse_vbf_segments;
use kivi_scanner::auto_port::{auto_port_definitions, AutoPortOptions, AutoPortReport};
use kivi_scanner::pair_verify::{
    specs_from_map_defs, verify_tables_detailed, DetailedContentVerdict, MatchLevel,
};
use kivi_scanner::rom_identity::{IdentityStatus, IdentityVerification};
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
    KiviDefinitionJson,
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
    #[serde(default)]
    pub identity_verification: Option<IdentityVerification>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility_report:
        Option<kivi_scanner::definition_compatibility::DefinitionCompatibilityReport>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SmartImportFileInput {
    pub file_name: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub bytes: Option<Vec<u8>>,
    #[serde(default)]
    pub bytes_b64: Option<String>,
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
    #[serde(default)]
    pub identity_verification: Option<IdentityVerification>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility_report:
        Option<kivi_scanner::definition_compatibility::DefinitionCompatibilityReport>,
    #[serde(default)]
    pub blind_reviews: Vec<kivi_scanner::blind_v3::BlindCandidateReviewRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_definition_draft:
        Option<kivi_scanner::definition_generator::KiviNativeDefinitionDocument>,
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


type SparseSegmentAssembly = Result<(Vec<u8>, Option<u32>, Vec<String>), String>;

fn assemble_sparse_segments(
    segments: &[(u32, &[u8])],
    empty_err: &str,
) -> SparseSegmentAssembly {
    if segments.is_empty() {
        return Err(empty_err.to_string());
    }
    let mut sorted: Vec<(u32, &[u8])> = segments.to_vec();
    sorted.sort_by_key(|(addr, _)| *addr);
    let min_base = sorted[0].0;
    let mut max_end = min_base as u64;
    let mut total_payload_bytes = 0usize;
    let mut prev_end = min_base as u64;
    let mut gap_bytes = 0u64;
    for &(addr, data) in &sorted {
        total_payload_bytes = total_payload_bytes.saturating_add(data.len());
        let start = addr as u64;
        if start > prev_end {
            gap_bytes = gap_bytes.saturating_add(start - prev_end);
        }
        let end = start.saturating_add(data.len() as u64);
        if end > prev_end {
            prev_end = end;
        }
        if end > max_end {
            max_end = end;
        }
    }
    let span = max_end.saturating_sub(min_base as u64) as usize;
    let mut warnings = Vec::new();
    if span > 0 && span <= MAX_CONTAINER_ASSEMBLE_BYTES {
        let mut buf = vec![0xFFu8; span];
        for &(addr, data) in &sorted {
            let off = addr.saturating_sub(min_base) as usize;
            let end = off.saturating_add(data.len()).min(buf.len());
            let copy_len = end.saturating_sub(off);
            buf[off..end].copy_from_slice(&data[..copy_len]);
        }
        if gap_bytes > 0 {
            warnings.push(format!(
                "Sparse container assembled {} segment(s) from base 0x{:X} ({} payload B across {} B span; {} gap B filled with 0xFF).",
                sorted.len(),
                min_base,
                total_payload_bytes,
                span,
                gap_bytes
            ));
        }
        Ok((buf, Some(min_base), warnings))
    } else {
        let mut concat = Vec::new();
        for &(_, data) in &sorted {
            if concat.len().saturating_add(data.len()) > MAX_CONTAINER_ASSEMBLE_BYTES {
                return Err("Container payload exceeds 32 MiB assembly cap".to_string());
            }
            concat.extend_from_slice(data);
        }
        warnings.push(format!(
            "Sparse container span (0x{:X} B from base 0x{:X}) exceeds 32 MiB flat assembly cap; concatenated {} segments ({} B) linearly.",
            span,
            min_base,
            sorted.len(),
            concat.len()
        ));
        Ok((concat, Some(min_base), warnings))
    }
}

#[inline]
fn decode_b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub(crate) fn decode_base64_bytes(input: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = raw.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err("Invalid base64 payload length".to_string());
    }
    let pad = if bytes.ends_with(b"==") {
        2
    } else if bytes.ends_with(b"=") {
        1
    } else {
        0
    };
    let est_len = (bytes.len() / 4) * 3 - pad;
    if est_len > max_bytes {
        return Err(format!(
            "Decoded payload ({est_len} bytes) exceeds maximum allowed size ({max_bytes} bytes)"
        ));
    }
    let mut out = Vec::with_capacity(est_len);
    let last_chunk_start = bytes.len() - 4;
    for (offset, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let idx = offset * 4;
        let is_last = idx == last_chunk_start;
        let a = decode_b64_val(chunk[0]).ok_or_else(|| "Invalid base64 character".to_string())?;
        let b = decode_b64_val(chunk[1]).ok_or_else(|| "Invalid base64 character".to_string())?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] == b'=' {
            if !is_last || chunk[3] != b'=' {
                return Err("Invalid base64 padding".to_string());
            }
            continue;
        }
        let c = decode_b64_val(chunk[2]).ok_or_else(|| "Invalid base64 character".to_string())?;
        out.push((b << 4) | (c >> 2));
        if chunk[3] == b'=' {
            if !is_last {
                return Err("Invalid base64 padding".to_string());
            }
            continue;
        }
        let d = decode_b64_val(chunk[3]).ok_or_else(|| "Invalid base64 character".to_string())?;
        out.push((c << 6) | d);
    }
    if out.len() > max_bytes {
        return Err(format!(
            "Decoded payload ({} bytes) exceeds maximum allowed size ({max_bytes} bytes)",
            out.len()
        ));
    }
    Ok(out)
}

fn resolve_input_bytes(file: &SmartImportFileInput) -> Result<Vec<u8>, String> {
    if let Some(ref b64) = file.bytes_b64 {
        return decode_base64_bytes(b64, MAX_FILE_READ_BYTES as usize);
    }
    if let Some(ref raw) = file.bytes {
        return Ok(raw.clone());
    }
    if let Some(ref p) = file.path {
        let safe = super::validate_safe_user_read_path(p, None)?;
        return read_bounded_file_bytes(&safe.to_string_lossy(), MAX_FILE_READ_BYTES);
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
) -> Result<Vec<String>, String> {
    let mut load_warnings = Vec::new();
    let (rom_bytes, container_base): (Vec<u8>, Option<u32>) = match kind {
        SmartFileKind::RawBinary => (bytes.to_vec(), file.base_address),
        SmartFileKind::HexSrec => {
            let res = ingest_firmware_sparse(bytes, 0xFF).map_err(|e| e.to_string())?;
            load_warnings.extend(res.warnings);
            (res.bytes, file.base_address.or(res.base_address))
        }
        SmartFileKind::Vbf => {
            let (_hdr, segs) = parse_vbf_segments(bytes).map_err(|e| e.to_string())?;
            let spans: Vec<(u32, &[u8])> =
                segs.iter().map(|s| (s.start_address, s.data.as_slice())).collect();
            let (buf, base, seg_warn) =
                assemble_sparse_segments(&spans, "VBF contains no flash segments")?;
            load_warnings.extend(seg_warn);
            (buf, file.base_address.or(base))
        }
        SmartFileKind::Phf => {
            let parsed = parse_ford_phf(bytes)?;
            let spans: Vec<(u32, &[u8])> = parsed
                .segments
                .iter()
                .map(|(addr, data)| (*addr, data.as_slice()))
                .collect();
            let (buf, base, seg_warn) =
                assemble_sparse_segments(&spans, "PHF contains no binary segments")?;
            load_warnings.extend(seg_warn);
            (buf, file.base_address.or(base))
        }
        SmartFileKind::Sgo => {
            let parsed = SgoContainer::parse_sgo(bytes)?;
            let spans: Vec<(u32, &[u8])> = parsed
                .blocks
                .iter()
                .map(|b| (b.block_address, b.data.as_slice()))
                .collect();
            let (buf, base, seg_warn) =
                assemble_sparse_segments(&spans, "SGO contains no data blocks")?;
            load_warnings.extend(seg_warn);
            (buf, file.base_address.or(base))
        }
        SmartFileKind::FrfOdx => {
            let odx_xml_bytes = if file_extension_lower(&file.file_name) == "frf" {
                let key_hex = file.decryption_key_hex.as_deref().ok_or_else(|| {
                    "FRF archive requires a decryption key to extract ODX payload".to_string()
                })?;
                let key = decode_hex_bytes(key_hex)?;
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
            let (buf, base, seg_warn) = assemble_sparse_segments(
                &spans,
                "ODX container has no inline binary flash blocks",
            )?;
            load_warnings.extend(seg_warn);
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
    Ok(load_warnings)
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
    let mut final_identity: Option<IdentityVerification> = None;
    let mut final_compatibility: Option<
        kivi_scanner::definition_compatibility::DefinitionCompatibilityReport,
    > = None;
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
                    Ok(ws_warns) => {
                        warnings.extend(ws_warns);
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
                let (rom_snap, rom_sha_snap, base_opt) = {
                    let _docs = lock_or_err(&state.documents, "documents")?;
                    let g = lock_or_err(&state.memory, "memory")?;
                    (
                        g.as_ref().map(|m| std::sync::Arc::<[u8]>::from(m.as_slice())),
                        g.as_ref().map(|m| m.hashes().sha256.clone()),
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
                if inspection.verification.is_some() {
                    final_verification = inspection.verification.clone();
                }
                if inspection.identity_verification.is_some() {
                    final_identity = inspection.identity_verification.clone();
                }
                if inspection.compatibility_report.is_some() {
                    final_compatibility = inspection.compatibility_report.clone();
                }

                let res: Result<(), String> = match item.kind {
                    SmartFileKind::Xdf => {
                        let pw_opt = item
                            .input
                            .password
                            .as_deref()
                            .or(item.input.decryption_key_hex.as_deref());
                        let mut defs = match kivi_defs::xdf::parse_xdf_full_with_warnings(
                            &item.bytes,
                            pw_opt,
                        ) {
                            Ok(outcome) => {
                                warnings.extend(
                                    outcome
                                        .warnings
                                        .into_iter()
                                        .map(|w| format!("{}: {w}", item.input.file_name)),
                                );
                                outcome.definitions
                            }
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

                        // Evaluate compatibility, hydration, signatures, and confirmations OUTSIDE AppState locks
                        let mut gated_eval = None;
                        if let Some(ref rom_bytes) = rom_snap {
                            let reused_compat = if pw_opt.is_none() {
                                inspection.compatibility_report.clone()
                            } else {
                                None
                            };
                            let eval = if let Some(compat) = reused_compat {
                                let signature =
                                    kivi_defs::patch::match_default_def_signatures(rom_bytes, &defs);
                                let verification = inspection.verification.clone().unwrap_or_else(|| {
                                    let unhydrated = definitions_to_workspace_maps(&defs);
                                    let specs = specs_from_map_defs(&unhydrated);
                                    verify_tables_detailed(rom_bytes, &specs)
                                });
                                let identity = compat.identity.clone();
                                evaluate_safety_gate_with_compat(
                                    verification,
                                    identity,
                                    signature,
                                    Some(compat),
                                )
                            } else {
                                evaluate_definitions_safety_gate(
                                    rom_bytes,
                                    &defs,
                                    Some(&item.input.file_name),
                                    inspection.verification.clone(),
                                )
                            };
                            if eval.signature.has_signatures {
                                signature_match = Some(eval.signature.clone());
                            }
                            final_verification = Some(eval.verification.clone());
                            final_identity = Some(eval.identity.clone());
                            if let Some(mut compat) = eval.compatibility_report.clone() {
                                if item.input.force_apply {
                                    compat.action_matrix.force_apply_diagnostic_only = true;
                                }
                                final_compatibility = Some(compat);
                            }
                            if eval.gate_reason.is_some() && !item.input.force_apply {
                                awaiting_confirmation = true;
                                mismatch_file_name = Some(item.input.file_name.clone());
                                warnings.push(format!(
                                    "Definition '{}' requires confirmation before loading: {}",
                                    item.input.file_name,
                                    eval.gate_reason.as_deref().unwrap_or("safety check failed")
                                ));
                                gated_eval = Some(eval);
                            } else {
                                gated_eval = Some(eval);
                            }
                        }

                        if awaiting_confirmation && mismatch_file_name.as_deref() == Some(item.input.file_name.as_str()) {
                            inspections.push(inspection);
                            continue;
                        }

                        let sig_opt = rom_snap.as_ref().map(|rom_bytes| {
                            hydrate_definitions_axes_from_rom(&mut defs, rom_bytes);
                            kivi_defs::patch::match_default_def_signatures(rom_bytes, &defs)
                        });
                        if let Some(ref sig) = sig_opt {
                            if sig.has_signatures {
                                signature_match = Some(sig.clone());
                            }
                        }
                        if let Some(ref eval) = gated_eval {
                            if eval.verification.match_level == MatchLevel::Inconclusive {
                                warnings.push(format!(
                                    "Definition '{}' loaded with Inconclusive verification ({})",
                                    item.input.file_name, eval.identity.reason
                                ));
                            } else if eval.identity.status == IdentityStatus::Unknown {
                                warnings.push(format!(
                                    "ECU identity for '{}' could not be confirmed from ROM strings (unknown, not a confirmed conflict)",
                                    item.input.file_name
                                ));
                            }
                        }
                        let new_def_maps = definitions_to_workspace_maps(&defs);
                        let compat_opt = gated_eval
                            .as_ref()
                            .and_then(|e| e.compatibility_report.clone());
                        let confirmations_opt = rom_snap.as_ref().zip(compat_opt.as_ref()).map(
                            |(rom_bytes, compat)| {
                                super::rom::compute_workspace_map_confirmations(
                                    rom_bytes,
                                    &defs,
                                    &item.input.file_name,
                                    &item.bytes,
                                    compat,
                                    kivi_scanner::confidence_provenance::SourceAuthorityTier::TierC,
                                )
                            },
                        );

                        let mem_guard = lock_or_err(&state.memory, "memory")?;
                        if mem_guard.as_ref().map(|m| m.hashes().sha256.as_str()) != rom_sha_snap.as_deref() {
                            return Err("Active ROM changed while evaluating XDF safety gate".to_string());
                        }
                        let mut maps_guard = lock_or_err(&state.maps, "maps")?;
                        let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
                        let merged_maps = super::rom::reconcile_maps_with_source(
                            maps_guard.clone(),
                            new_def_maps,
                            super::rom::xdf_import_source_meta(
                                &defs,
                                Some(&item.input.file_name),
                                "xdf",
                                &item.bytes,
                            ),
                            mem_guard.as_ref(),
                            kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
                        )
                        .maps;
                        *maps_guard = merged_maps.clone();
                        xdf_details = Some(build_xdf_workspace_payload_with_safety(
                            &defs,
                            merged_maps,
                            sig_opt,
                            gated_eval.as_ref().map(|e| e.verification.clone()),
                            gated_eval.as_ref().map(|e| e.identity.clone()),
                            compat_opt,
                            confirmations_opt,
                        ));
                        *xdf_defs_guard = Some(defs);
                        state.bump_maps();
                        Ok(())
                    }
                    other_kind => {
                        if let (Some(verdict), Some(ident)) = (
                            inspection.verification.as_ref(),
                            inspection.identity_verification.as_ref(),
                        ) {
                            let eval = evaluate_safety_gate_with_compat(
                                verdict.clone(),
                                ident.clone(),
                                kivi_defs::patch::SignatureMatchResult::default(),
                                inspection.compatibility_report.clone(),
                            );
                            if let Some(ref reason) = eval.gate_reason {
                                if !item.input.force_apply {
                                    awaiting_confirmation = true;
                                    mismatch_file_name = Some(item.input.file_name.clone());
                                    warnings.push(format!(
                                        "Definition '{}' requires confirmation before loading: {}",
                                        item.input.file_name, reason
                                    ));
                                    inspections.push(inspection);
                                    continue;
                                }
                            }
                        } else if let Some(ref ident) = inspection.identity_verification {
                            if ident.status == IdentityStatus::Conflict && !item.input.force_apply {
                                awaiting_confirmation = true;
                                mismatch_file_name = Some(item.input.file_name.clone());
                                warnings.push(format!(
                                    "Definition '{}' conflicts with loaded ROM identity: {}",
                                    item.input.file_name, ident.reason
                                ));
                                inspections.push(inspection);
                                continue;
                            }
                        }

                        match other_kind {
                            SmartFileKind::CsvXdf => {
                                let text = decode_utf8_or_latin1(&item.bytes);
                                let mut defs = kivi_defs::csv_import::parse_delimited_xdf(&text, None)?;
                                let mem_guard = lock_or_err(&state.memory, "memory")?;
                                let mut maps_guard = lock_or_err(&state.maps, "maps")?;
                                let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
                                let sig_opt = mem_guard.as_ref().map(|mem| {
                                    hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
                                    kivi_defs::patch::match_default_def_signatures(mem.as_slice(), &defs)
                                });
                                let new_def_maps = definitions_to_workspace_maps(&defs);
                                let merged_maps = super::rom::reconcile_maps_with_source(
                                    maps_guard.clone(),
                                    new_def_maps,
                                    super::rom::xdf_import_source_meta(
                                        &defs,
                                        Some(&item.input.file_name),
                                        "csv_xdf",
                                        &item.bytes,
                                    ),
                                    mem_guard.as_ref(),
                                    kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
                                )
                                .maps;
                                *maps_guard = merged_maps.clone();
                                let confirmations_opt = mem_guard
                                    .as_ref()
                                    .zip(inspection.compatibility_report.as_ref())
                                    .map(|(mem, compat)| {
                                        super::rom::compute_workspace_map_confirmations(
                                            mem.as_slice(),
                                            &defs,
                                            &item.input.file_name,
                                            &item.bytes,
                                            compat,
                                            kivi_scanner::confidence_provenance::SourceAuthorityTier::TierC,
                                        )
                                    });
                                xdf_details = Some(build_xdf_workspace_payload_with_safety(
                                    &defs,
                                    merged_maps,
                                    sig_opt,
                                    inspection.verification.clone(),
                                    inspection.identity_verification.clone(),
                                    inspection.compatibility_report.clone(),
                                    confirmations_opt,
                                ));
                                *xdf_defs_guard = Some(defs);
                                state.bump_maps();
                                Ok(())
                            }
                            SmartFileKind::A2l => {
                                let text = decode_utf8_or_latin1(&item.bytes);
                                import_a2l_definitions_inner(&text, base_opt, true, state).map(|_| {
                                    if let Ok(mut g) = lock_or_err(&state.xdf_definitions, "xdf_definitions") {
                                        *g = None;
                                    }
                                    xdf_details = None;
                                })
                            }
                            SmartFileKind::Damos => {
                                let text = decode_utf8_or_latin1(&item.bytes);
                                import_damos_definitions_inner(&text, base_opt, true, state).map(|_| {
                                    if let Ok(mut g) = lock_or_err(&state.xdf_definitions, "xdf_definitions") {
                                        *g = None;
                                    }
                                    xdf_details = None;
                                })
                            }
                            SmartFileKind::KpPack => {
                                parse_kp_file_inner(&item.bytes, true, state).map(|_| {
                                    if let Ok(mut g) = lock_or_err(&state.xdf_definitions, "xdf_definitions") {
                                        *g = None;
                                    }
                                    xdf_details = None;
                                })
                            }
                            SmartFileKind::EcuXml => {
                                let outcome = if let Some(ref p) = item.input.path {
                                    parse_ecu_xml_from_path_inner(std::path::Path::new(p), true, state)
                                } else {
                                    let text = decode_utf8_or_latin1(&item.bytes);
                                    parse_ecu_xml_inner(&text, true, state)
                                };
                                match outcome {
                                    Ok(summary) => {
                                        if let Ok(mut g) = lock_or_err(&state.xdf_definitions, "xdf_definitions") {
                                            *g = None;
                                        }
                                        xdf_details = None;
                                        warnings.extend(summary.warnings.into_iter().map(|w| {
                                            format!("{}: {w}", item.input.file_name)
                                        }));
                                        Ok(())
                                    }
                                    Err(e) => Err(e),
                                }
                            }
                            SmartFileKind::EcuIni => {
                                let text = decode_utf8_or_latin1(&item.bytes);
                                parse_ecu_ini_inner(&text, &[], true, state).map(|_| {
                                    if let Ok(mut g) = lock_or_err(&state.xdf_definitions, "xdf_definitions") {
                                        *g = None;
                                    }
                                    xdf_details = None;
                                })
                            }
                            SmartFileKind::KiviDefinitionJson => {
                                let text = decode_utf8_or_latin1(&item.bytes);
                                let mut parsed_draft = serde_json::from_str::<
                                    kivi_scanner::definition_generator::KiviNativeDefinitionDocument,
                                >(&text)
                                .ok();
                                let mut new_def_maps = if let Some(ref mut doc) = parsed_draft {
                                    kivi_scanner::definition_generator::sync_document_workspace_maps(
                                        doc,
                                    );
                                    doc.workspace_maps.clone()
                                } else {
                                    kivi_defs::kivi_json::parse_kivi_json_maps(&text)
                                        .map_err(|e| format!("Invalid kivi definition JSON: {e}"))?
                                };
                                let mem_guard = lock_or_err(&state.memory, "memory")?;
                                let mut maps_guard = lock_or_err(&state.maps, "maps")?;
                                let mut xdf_defs_guard =
                                    lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
                                let mut draft_guard = lock_or_err(
                                    &state.generated_definition_draft,
                                    "generated_definition_draft",
                                )?;
                                *xdf_defs_guard = None;
                                xdf_details = None;
                                if let Some(ref mem) = *mem_guard {
                                    hydrate_maps_axes_from_rom(&mut new_def_maps, mem.as_slice());
                                }
                                let sha =
                                    kivi_scanner::confidence_provenance::sha256_hex(&item.bytes);
                                let is_blind_draft = parsed_draft.is_some();
                                let meta = kivi_scanner::workspace_reconcile::ImportSourceMeta::new(
                                    format!("kivi_json:{}", item.input.file_name),
                                    &item.input.file_name,
                                    if is_blind_draft { "blind_draft" } else { "kivi_json" },
                                    Some(sha),
                                    !is_blind_draft,
                                );
                                *maps_guard = super::rom::reconcile_maps_with_source(
                                    maps_guard.clone(),
                                    new_def_maps,
                                    meta,
                                    mem_guard.as_ref(),
                                    kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
                                )
                                .maps;
                                if let Some(doc) = parsed_draft {
                                    *draft_guard = Some(doc);
                                }
                                state.bump_maps();
                                Ok(())
                            }
                            _ => Err(format!("Unsupported definition format for '{}'", item.input.file_name)),
                        }
                    }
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
    drop(resolved);

    if final_verification.is_none() {
        if let Ok(v) = verify_workspace_definitions_inner(state) {
            final_verification = Some(v);
        }
    }

    let session = get_rom_session_summary_inner(state)?;
    let maps = lock_or_err(&state.maps, "maps")?.clone();
    let blind_reviews = lock_or_err(&state.blind_reviews, "blind_reviews")?.clone();
    let generated_definition_draft =
        lock_or_err(&state.generated_definition_draft, "generated_definition_draft")?.clone();
    crate::procwatch::maybe_trim_allocator_heap(2_000);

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
        identity_verification: final_identity,
        compatibility_report: final_compatibility,
        blind_reviews,
        generated_definition_draft,
    })
}

#[tauri::command]
pub async fn import_files_batch_smart_cmd(
    files: Vec<SmartImportFileInput>,
    expected_doc_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SmartBatchImportOutcome, String> {
    if let Some(ref exp_doc) = expected_doc_id {
        super::window_io::with_expected_doc_guard(&state, Some(exp_doc.as_str()), || Ok(()))?;
    }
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
    let (rom_bytes, rom_rev) = state.shared_rom_snapshot()?;
    let (rom_sha, maps_rev, maps) = {
        let mem_guard = lock_or_err(&state.memory, "memory")?;
        let maps_guard = lock_or_err(&state.maps, "maps")?;
        let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
        let revs = state.revisions();
        (
            mem.hashes().sha256.clone(),
            revs.maps_revision,
            maps_guard.clone(),
        )
    };
    let verdict = verify_map_defs_against_rom(&rom_bytes, &maps);
    let mut per_map = std::collections::BTreeMap::new();
    for entry in &verdict.per_table {
        let status = match entry.status {
            kivi_scanner::pair_verify::TableVerifyStatus::Smooth => "smooth",
            kivi_scanner::pair_verify::TableVerifyStatus::FlatConstant => "flat_constant",
            kivi_scanner::pair_verify::TableVerifyStatus::FlatErasure => "flat_erasure",
            kivi_scanner::pair_verify::TableVerifyStatus::Noisy => "noisy",
            kivi_scanner::pair_verify::TableVerifyStatus::AxisInvalid => "axis_invalid",
            kivi_scanner::pair_verify::TableVerifyStatus::OutOfRange => "out_of_range",
        };
        per_map.insert(entry.id.clone(), (status.to_string(), entry.reason.clone()));
    }
    let cur_revs = state.revisions();
    if cur_revs.rom_revision == rom_rev && cur_revs.maps_revision == maps_rev {
        if let Ok(mut maps_guard) = lock_or_err(&state.maps, "maps") {
            let next_maps_rev = state.bump_maps().maps_revision;
            kivi_scanner::workspace_reconcile::stamp_workspace_verification(
                &mut maps_guard,
                &per_map,
                rom_rev,
                next_maps_rev,
                Some(&rom_sha),
            );
        }
    }
    Ok(verdict)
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
) -> Result<(std::sync::Arc<[u8]>, Vec<MapDef>), String> {
    let docs_guard = lock_or_err(&state.documents, "documents")?;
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
            Ok((std::sync::Arc::from(mem.as_slice()), doc.maps.clone()))
        }
        _ => {
            let maps = maps_guard.clone();
            drop((maps_guard, docs_guard));
            let (rom, _) = state.shared_rom_snapshot()?;
            Ok((rom, maps))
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
            let safe = super::validate_safe_user_read_path(tp, None)?;
            let raw = read_bounded_file_bytes(&safe.to_string_lossy(), MAX_FILE_READ_BYTES)?;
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
        let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
        let port_sha = kivi_scanner::workspace_reconcile::compute_maps_content_sha256(&ported_maps);
        let port_meta = kivi_scanner::workspace_reconcile::ImportSourceMeta::new(
            format!("ported:{}", &target_info.sha256[..12.min(target_info.sha256.len())]),
            "Cross-ROM Ported Definitions",
            "ported",
            Some(port_sha),
            true,
        );

        if target_info.target_doc_id.is_some() {
            let tid = target_info.target_doc_id.as_deref();
            if target_info.is_active && docs_guard.active_id.as_deref() == tid {
                if let Some(mem) = mem_guard.as_ref() {
                    if mem.hashes().sha256 == target_info.sha256 {
                        let reconciled = super::rom::reconcile_maps_with_source(
                            maps_guard.clone(),
                            ported_maps.clone(),
                            port_meta,
                            Some(mem),
                            kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
                        );
                        *maps_guard = reconciled.maps;
                        *xdf_defs_guard = None;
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
                        let reconciled = super::rom::reconcile_maps_with_source(
                            doc.maps.clone(),
                            ported_maps.clone(),
                            port_meta,
                            doc.memory.as_ref(),
                            kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
                        );
                        doc.maps = reconciled.maps;
                        doc.xdf_definitions = None;
                        applied = true;
                    }
                }
            }
        } else {
            // Standalone target ROM bytes/path passed with apply_to_workspace=true:
            // update active workspace definitions only if active ROM matches target SHA-256.
            if let Some(mem) = mem_guard.as_ref() {
                if mem.hashes().sha256 == target_info.sha256 {
                    let reconciled = super::rom::reconcile_maps_with_source(
                        maps_guard.clone(),
                        ported_maps.clone(),
                        port_meta,
                        Some(mem),
                        kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
                    );
                    *maps_guard = reconciled.maps;
                    *xdf_defs_guard = None;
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

#[path = "smart_import_sniff.rs"]
mod sniff;
use sniff::file_extension_lower;
pub use sniff::sniff_file_kind;
pub(crate) use sniff::{category_for_kind, decode_utf8_or_latin1};

#[cfg(test)]
mod tests {
    use super::*;

    fn test_encode_base64(input: &[u8]) -> String {
        const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0] as usize;
            let b1 = if chunk.len() > 1 { chunk[1] as usize } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] as usize } else { 0 };
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[(triple >> 18) & 0x3F] as char);
            out.push(TABLE[(triple >> 12) & 0x3F] as char);
            out.push(if chunk.len() > 1 {
                TABLE[(triple >> 6) & 0x3F] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[triple & 0x3F] as char
            } else {
                '='
            });
        }
        out
    }

    #[test]
    fn decode_base64_bytes_roundtrips_and_rejects_malformed_or_oversized() {
        assert_eq!(decode_base64_bytes("", 1024).unwrap(), Vec::<u8>::new());
        for len in [1usize, 2, 3, 17, 256, 4099] {
            let data: Vec<u8> = (0..len).map(|i| ((i * 31 + 7) & 0xFF) as u8).collect();
            let enc = test_encode_base64(&data);
            assert_eq!(decode_base64_bytes(&enc, 8192).unwrap(), data);
        }
        assert!(decode_base64_bytes("YWJj", 2).is_err());
        assert!(decode_base64_bytes("abc", 1024).is_err());
        assert!(decode_base64_bytes("ab=d", 1024).is_err());
        assert!(decode_base64_bytes("ab?d", 1024).is_err());
    }

    #[tokio::test]
    async fn smart_import_batch_accepts_bytes_b64_rom_without_number_array() {
        let rom: Vec<u8> = (0..2048usize).map(|i| (i & 0xFF) as u8).collect();
        let b64 = test_encode_base64(&rom);
        let state = AppState::default();
        let input = SmartImportFileInput {
            file_name: "compact.bin".to_string(),
            bytes: None,
            bytes_b64: Some(b64),
            ..Default::default()
        };
        let outcome = import_files_batch_smart_inner(&[input], None, &state)
            .await
            .expect("import via bytes_b64");
        assert!(outcome.loaded_rom);
        assert_eq!(outcome.session.size, 2048);
        assert_eq!(state.memory.lock().unwrap().as_ref().unwrap().as_slice(), rom.as_slice());
    }
}
