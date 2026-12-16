//! Content verification, smart file inspection, and workspace safety overview.

use super::definitions::{parse_a2l_content_inner, parse_damos_content_inner};
use super::ecu_tools::list_oem_checksum_engines_inner;
use super::smart_import::{
    analyze_rom_memory_map_with_maps, category_for_kind, decode_utf8_or_latin1, sniff_file_kind,
    verify_map_defs_against_rom, SmartFileCategory, SmartFileInspection, SmartFileKind,
};
use super::{lock_or_err, read_bounded_file_bytes, AppState, MAX_FILE_READ_BYTES};
use kivi_checksum::oem::registry::auto_detect_oem_checksums;
use kivi_defs::xdf::{definitions_to_workspace_maps, parse_xdf_full_bytes};
use kivi_formats::ols_project::parse_ols;
use kivi_formats::phf::parse_ford_phf;
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::definition_compatibility::{
    evaluate_a2l_compatibility, evaluate_damos_compatibility, evaluate_xdf_compatibility,
    DefinitionCompatibilityReport,
};
use kivi_scanner::kp_parse::{parse_kp_any, KpParsedAny};
use kivi_scanner::pair_verify::{
    specs_from_a2l, specs_from_damos, specs_from_map_defs,
    verify_tables_detailed, DetailedContentVerdict,
};
use kivi_scanner::rom_identity::{compare_identity_detailed, IdentityVerification};
use kivi_scanner::rom_memory_map::RomMemoryMap;
use serde::{Deserialize, Serialize};
use tauri::State;

pub(crate) fn verify_specs_against_rom_bytes(
    kind: SmartFileKind,
    bytes: &[u8],
    rom: &[u8],
    base_address: Option<u32>,
) -> Option<DetailedContentVerdict> {
    match kind {
        SmartFileKind::Xdf => {
            if let Ok(defs) = parse_xdf_full_bytes(bytes) {
                let maps = definitions_to_workspace_maps(&defs);
                let specs = specs_from_map_defs(&maps);
                if !specs.is_empty() {
                    return Some(verify_tables_detailed(rom, &specs));
                }
            }
            None
        }
        SmartFileKind::CsvXdf => {
            let text = decode_utf8_or_latin1(bytes);
            if let Ok(defs) = kivi_defs::csv_import::parse_delimited_xdf(&text, None) {
                let maps = definitions_to_workspace_maps(&defs);
                let specs = specs_from_map_defs(&maps);
                if !specs.is_empty() {
                    return Some(verify_tables_detailed(rom, &specs));
                }
            }
            None
        }
        SmartFileKind::A2l => {
            let text = decode_utf8_or_latin1(bytes);
            let doc = parse_a2l(&text).ok()?;
            let translator = base_address
                .filter(|&b| b > 0)
                .map(|base| kivi_core::address_translation::MemoryAddressTranslator {
                    segments: vec![kivi_core::address_translation::MemorySegmentRule {
                        name: format!("A2L Base @0x{base:08X}"),
                        cpu_start_address: base,
                        cpu_end_address: u32::MAX,
                        raw_file_offset: 0,
                    }],
                })
                .or_else(|| doc.build_translator_for_rom(rom.len()));
            let specs = specs_from_a2l(&doc, translator.as_ref());
            Some(verify_tables_detailed(rom, &specs))
        }
        SmartFileKind::Damos => {
            let text = decode_utf8_or_latin1(bytes);
            let doc = parse_damos(&text).ok()?;
            let specs = specs_from_damos(&doc, base_address);
            Some(verify_tables_detailed(rom, &specs))
        }
        SmartFileKind::KpPack => {
            if let Ok(KpParsedAny::Binary(bin)) = parse_kp_any(bytes) {
                let maps = definitions_to_workspace_maps(&bin.to_definitions());
                let specs = specs_from_map_defs(&maps);
                return Some(verify_tables_detailed(rom, &specs));
            }
            None
        }
        SmartFileKind::EcuXml => {
            let text = decode_utf8_or_latin1(bytes);
            let res = kivi_defs::ecu_xml::parse_ecu_xml_for_rom(&text, Some(rom)).ok()?;
            let specs = specs_from_map_defs(&res.definitions.maps);
            Some(verify_tables_detailed(rom, &specs))
        }
        SmartFileKind::EcuIni => {
            let text = decode_utf8_or_latin1(bytes);
            let parsed = kivi_defs::ecu_ini::parse_ecu_ini(&text, &[]);
            let specs = specs_from_map_defs(&parsed.to_definitions().maps);
            Some(verify_tables_detailed(rom, &specs))
        }
        SmartFileKind::KiviDefinitionJson => {
            let text = decode_utf8_or_latin1(bytes);
            if let Ok(maps) = kivi_defs::kivi_json::parse_kivi_json_maps(&text) {
                let specs = specs_from_map_defs(&maps);
                if !specs.is_empty() {
                    return Some(verify_tables_detailed(rom, &specs));
                }
            }
            None
        }
        _ => None,
    }
}

pub(crate) fn inspect_bytes_against_optional_rom(
    file_name: &str,
    bytes: &[u8],
    active_rom: Option<&[u8]>,
    base_address: Option<u32>,
) -> SmartFileInspection {
    let (kind, confidence, reason) = sniff_file_kind(file_name, bytes);
    let category = category_for_kind(kind);

    let mut detected_tables = 0usize;
    let mut summary_label: Option<String> = None;
    let mut needs_base_address = false;
    let mut def_title = String::new();
    let mut compatibility_report: Option<DefinitionCompatibilityReport> = None;

    match kind {
        SmartFileKind::Xdf => {
            if let Ok(defs) = parse_xdf_full_bytes(bytes) {
                detected_tables = defs.maps.len() + defs.constants.len() + defs.flags.len();
                def_title = defs.header.title.clone();
                summary_label = Some(format!("{} definitions", detected_tables));
                if let Some(rom) = active_rom {
                    compatibility_report = Some(evaluate_xdf_compatibility(
                        rom, &defs, file_name, false, false,
                    ));
                }
            }
        }
        SmartFileKind::CsvXdf => {
            let text = decode_utf8_or_latin1(bytes);
            if let Ok(defs) = kivi_defs::csv_import::parse_delimited_xdf(&text, None) {
                detected_tables = defs.maps.len() + defs.constants.len() + defs.flags.len();
                summary_label = Some(format!("{} CSV definitions", detected_tables));
            }
        }
        SmartFileKind::Adx => {
            if let Ok(doc) = kivi_telemetry::adx::parse_adx_bytes(bytes) {
                detected_tables = doc.values.len() + doc.bitmasks.len();
                summary_label = Some(format!(
                    "{} ({} values, {} cmds)",
                    if doc.title.is_empty() {
                        "ADX"
                    } else {
                        doc.title.as_str()
                    },
                    doc.values.len(),
                    doc.commands.len()
                ));
            }
        }
        SmartFileKind::A2l => {
            let text = decode_utf8_or_latin1(bytes);
            if let Ok(summary) = parse_a2l_content_inner(&text) {
                detected_tables = summary.characteristic_count;
                summary_label = Some(format!("{} characteristics", detected_tables));
                needs_base_address =
                    summary.ecu_base_suggestions.is_empty() && base_address.is_none();
                if let Some(rom) = active_rom {
                    if let Ok(doc) = parse_a2l(&text) {
                        compatibility_report = Some(evaluate_a2l_compatibility(
                            rom, &doc, None, file_name, false,
                        ));
                    }
                }
            }
        }
        SmartFileKind::Damos => {
            let text = decode_utf8_or_latin1(bytes);
            if let Ok(summary) = parse_damos_content_inner(&text) {
                detected_tables = summary.spz_total_count + summary.ump_count;
                let ecu_name = summary.ecu.as_deref().unwrap_or("DAMOS");
                summary_label = Some(format!("{ecu_name} ({detected_tables} entries)"));
                needs_base_address = summary.base_address.is_none() && base_address.is_none();
                if let Some(rom) = active_rom {
                    if let Ok(doc) = parse_damos(&text) {
                        compatibility_report = Some(evaluate_damos_compatibility(
                            rom, &doc, base_address, file_name, false,
                        ));
                    }
                }
            }
        }
        SmartFileKind::OlsProject => {
            if let Ok(proj) = parse_ols(bytes) {
                detected_tables = proj.maps.len();
                summary_label = Some(format!(
                    "{} versions, {} maps",
                    proj.versions.len(),
                    proj.maps.len()
                ));
            }
        }
        SmartFileKind::KpPack => {
            if let Ok(parsed) = parse_kp_any(bytes) {
                match parsed {
                    KpParsedAny::Binary(b) => {
                        detected_tables = b.maps.len();
                        summary_label =
                            Some(format!("{} ({} maps)", b.project_name, detected_tables));
                    }
                    KpParsedAny::PlaintextAr(p) => {
                        detected_tables = p.maps.len();
                        summary_label = Some(format!("{} map entries", detected_tables));
                    }
                }
            }
        }
        SmartFileKind::RawBinary => {
            needs_base_address = base_address.is_none();
        }
        SmartFileKind::BinStackerLayout => {
            let text = decode_utf8_or_latin1(bytes);
            if let Ok(layout) = kivi_physics::bin_stacker::parse_bsl_layout(&text) {
                summary_label = Some(format!(
                    "{} ({}×{} B -> {} B)",
                    layout.name, layout.slots, layout.block_size, layout.output_size
                ));
            }
        }
        SmartFileKind::Phf => {
            if let Ok(parsed) = parse_ford_phf(bytes) {
                summary_label = Some(format!("{} binary segments", parsed.segments.len()));
                needs_base_address = parsed.segments.is_empty() && base_address.is_none();
            }
        }
        SmartFileKind::KiviDefinitionJson => {
            let text = decode_utf8_or_latin1(bytes);
            if let Ok(maps) = kivi_defs::kivi_json::parse_kivi_json_maps(&text) {
                detected_tables = maps.len();
                summary_label = Some(format!("{detected_tables} kivi JSON definitions"));
            }
        }
        _ => {}
    }

    let verification =
        active_rom.and_then(|rom| verify_specs_against_rom_bytes(kind, bytes, rom, base_address));
    let identity_verification: Option<IdentityVerification> =
        if category == SmartFileCategory::Definition {
            active_rom.map(|rom| compare_identity_detailed(rom, file_name, &def_title))
        } else {
            None
        };

    SmartFileInspection {
        file_name: file_name.to_string(),
        kind,
        category,
        confidence,
        byte_size: bytes.len(),
        reason,
        verification,
        detected_tables,
        summary_label,
        needs_base_address,
        identity_verification,
        compatibility_report,
    }
}

pub fn inspect_file_smart_inner(
    file_name: &str,
    path: Option<&str>,
    bytes: Option<&[u8]>,
    state: &AppState,
) -> Result<SmartFileInspection, String> {
    let owned_bytes;
    let raw: &[u8] = match bytes {
        Some(b) => b,
        None => {
            let p = path.ok_or_else(|| "Either bytes or path must be provided".to_string())?;
            let safe = super::validate_safe_user_read_path(p, None)?;
            owned_bytes = read_bounded_file_bytes(&safe.to_string_lossy(), MAX_FILE_READ_BYTES)?;
            &owned_bytes
        }
    };
    let active_snap = state.shared_rom_snapshot().ok().map(|(bytes, _)| bytes);
    let base_addr = lock_or_err(&state.memory, "memory")?
        .as_ref()
        .and_then(|m| m.base_address());
    let rom_slice = active_snap.as_deref();
    Ok(inspect_bytes_against_optional_rom(
        file_name, raw, rom_slice, base_addr,
    ))
}

#[tauri::command]
pub fn inspect_file_smart_cmd(
    file_name: String,
    path: Option<String>,
    bytes: Option<Vec<u8>>,
    bytes_b64: Option<String>,
    state: State<'_, AppState>,
) -> Result<SmartFileInspection, String> {
    let decoded = match bytes_b64 {
        Some(ref b64) => Some(super::smart_import::decode_base64_bytes(
            b64,
            MAX_FILE_READ_BYTES as usize,
        )?),
        None => bytes,
    };
    inspect_file_smart_inner(&file_name, path.as_deref(), decoded.as_deref(), &state)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSafetyOverview {
    pub revisions: super::WorkspaceRevisions,
    pub checksum_engines_total: usize,
    pub checksum_matches: Vec<kivi_checksum::oem::OemChecksumReport>,
    pub checksum_coverage: kivi_checksum::ChecksumCoverage,
    pub flasher_may_be_required: bool,
    pub verification: Option<DetailedContentVerdict>,
    pub memory_map: Option<RomMemoryMap>,
}

fn summarize_checksum_coverage(
    matches: &[kivi_checksum::oem::OemChecksumReport],
) -> (kivi_checksum::ChecksumCoverage, bool) {
    use kivi_checksum::ChecksumCoverage;
    if matches.is_empty() {
        return (ChecksumCoverage::Unverified, false);
    }
    let flasher_req = matches.iter().any(|m| m.flasher_may_be_required);
    if matches
        .iter()
        .any(|m| m.coverage == ChecksumCoverage::Experimental)
    {
        return (ChecksumCoverage::Experimental, flasher_req);
    }
    if matches
        .iter()
        .any(|m| m.coverage == ChecksumCoverage::Partial)
    {
        return (ChecksumCoverage::Partial, flasher_req);
    }
    if matches.iter().all(|m| m.coverage == ChecksumCoverage::Full) {
        return (ChecksumCoverage::Full, flasher_req);
    }
    (ChecksumCoverage::Unverified, flasher_req)
}

pub fn get_workspace_safety_overview_inner(
    state: &AppState,
) -> Result<WorkspaceSafetyOverview, String> {
    let shared_rom = state.shared_rom_snapshot().ok();
    let (revisions, maps) = {
        let mem_guard = lock_or_err(&state.memory, "memory")?;
        let maps_guard = lock_or_err(&state.maps, "maps")?;
        let _xdf_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
        let revisions = state.revisions();
        let has_mem = mem_guard.is_some();
        (revisions, has_mem.then(|| maps_guard.clone()))
    };

    let checksum_engines_total = list_oem_checksum_engines_inner().len();
    let (Some((rom_bytes, _)), Some(maps)) = (shared_rom, maps) else {
        return Ok(WorkspaceSafetyOverview {
            revisions,
            checksum_engines_total,
            checksum_matches: Vec::new(),
            checksum_coverage: kivi_checksum::ChecksumCoverage::Unverified,
            flasher_may_be_required: false,
            verification: None,
            memory_map: None,
        });
    };

    let checksum_matches = auto_detect_oem_checksums(&rom_bytes);
    let (checksum_coverage, flasher_may_be_required) =
        summarize_checksum_coverage(&checksum_matches);
    let verification = Some(verify_map_defs_against_rom(&rom_bytes, &maps));
    let memory_map = Some(analyze_rom_memory_map_with_maps(&rom_bytes, &maps));
    Ok(WorkspaceSafetyOverview {
        revisions,
        checksum_engines_total,
        checksum_matches,
        checksum_coverage,
        flasher_may_be_required,
        verification,
        memory_map,
    })
}

#[tauri::command]
pub fn get_workspace_safety_overview_cmd(
    state: State<'_, AppState>,
) -> Result<WorkspaceSafetyOverview, String> {
    get_workspace_safety_overview_inner(&state)
}
