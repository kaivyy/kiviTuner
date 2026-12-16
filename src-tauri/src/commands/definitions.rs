use super::window_io::mutate_active_rom_with_undo;
use super::AppState;
use kivi_core::undo_history::UndoStatus;
use serde::{Deserialize, Serialize};
use tauri::State;

// ---------------------------------------------------------------------------
// Definition import (A2L / DAMOS), map editing algebra, similarity & classifier
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct A2lMapSummary {
    pub name: String,
    pub description: String,
    pub kind: String,
    pub address: u32,
    pub rows: usize,
    pub cols: usize,
    pub record_layout: String,
    pub conversion: String,
    pub unit: String,
    #[serde(default)]
    pub equation: String,
    #[serde(default)]
    pub dtype: String,
    #[serde(default)]
    pub endian: String,
    #[serde(default)]
    pub column_major: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct A2lImportSummary {
    pub ecu_base_suggestions: Vec<u32>,
    pub characteristic_count: usize,
    pub map_count: usize,
    pub curve_count: usize,
    pub value_count: usize,
    pub axis_pts_count: usize,
    pub memory_segment_count: usize,
    pub entries: Vec<A2lMapSummary>,
    pub diagnostics: Vec<String>,
}

pub fn parse_a2l_content_inner(src: &str) -> Result<A2lImportSummary, String> {
    use kivi_scanner::a2l_parse::{parse_a2l, A2lCharacteristicType};

    if src.trim().is_empty() {
        return Err("A2L input is empty".to_string());
    }
    let doc = parse_a2l(src).map_err(|e| e.to_string())?;
    let mut map_count = 0usize;
    let mut curve_count = 0usize;
    let mut value_count = 0usize;
    let mut entries = Vec::with_capacity(doc.characteristics.len());

    for c in &doc.characteristics {
        let kind_str = match c.kind {
            A2lCharacteristicType::Map => {
                map_count += 1;
                "MAP"
            }
            A2lCharacteristicType::Curve => {
                curve_count += 1;
                "CURVE"
            }
            A2lCharacteristicType::Value => {
                value_count += 1;
                "VALUE"
            }
            A2lCharacteristicType::Ascii => "ASCII",
            A2lCharacteristicType::ValBlk => "VAL_BLK",
            A2lCharacteristicType::Unknown => "UNKNOWN",
        };
        let (rows, cols) = c.dimensions().unwrap_or((1, 1));
        let conv = doc.conversion_for(&c.conversion);
        let unit = conv.map(|cv| cv.unit.clone()).unwrap_or_default();
        let equation = conv.map(|cv| cv.to_equation()).unwrap_or_else(|| "X".to_string());
        let rl = doc.record_layout_for(&c.record_layout);
        let dtype = match rl.and_then(|r| r.fnc_datatype.as_deref()) {
            Some("UBYTE") => "u8",
            Some("SBYTE") => "i8",
            Some("UWORD") => "u16",
            Some("SWORD") => "i16",
            Some("ULONG") => "u32",
            Some("SLONG") => "i32",
            Some("FLOAT32_IEEE") => "f32",
            _ => "u16",
        }
        .to_string();
        let eff_bo = c.byte_order.or(doc.default_byte_order);
        let endian = if eff_bo.is_none_or(|b| b.is_little_endian()) {
            "little"
        } else {
            "big"
        }
        .to_string();
        let column_major = rl.is_some_and(|r| r.is_column_dir());
        entries.push(A2lMapSummary {
            name: c.name.clone(),
            description: c.description.clone(),
            kind: kind_str.to_string(),
            address: c.address,
            rows,
            cols,
            record_layout: c.record_layout.clone(),
            conversion: c.conversion.clone(),
            unit,
            equation,
            dtype,
            endian,
            column_major,
        });
    }

    let mut ecu_base_suggestions: Vec<u32> = Vec::new();
    for seg in &doc.memory_segments {
        if seg.size > 0
            && !matches!(seg.prg_type.as_str(), "VARIABLES" | "SERAM" | "OFFLINE_DATA")
            && !matches!(seg.memory_type.as_str(), "RAM" | "REGISTER")
            && !ecu_base_suggestions.contains(&seg.address)
        {
            ecu_base_suggestions.push(seg.address);
        }
    }

    Ok(A2lImportSummary {
        ecu_base_suggestions,
        characteristic_count: doc.characteristics.len(),
        map_count,
        curve_count,
        value_count,
        axis_pts_count: doc.axis_pts.len(),
        memory_segment_count: doc.memory_segments.len(),
        entries,
        diagnostics: doc.diagnostics,
    })
}

pub fn parse_a2l_file_inner(path: &str) -> Result<A2lImportSummary, String> {
    let bytes = super::read_bounded_file_bytes(path, super::MAX_FILE_READ_BYTES)?;
    let text = String::from_utf8_lossy(&bytes);
    parse_a2l_content_inner(&text)
}

#[tauri::command]
pub fn parse_a2l_content(content: String) -> Result<A2lImportSummary, String> {
    parse_a2l_content_inner(&content)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DamosEntrySummary {
    pub source: String,
    pub name: String,
    pub description: String,
    pub address: u32,
    pub rows: usize,
    pub cols: usize,
    pub elem_bytes: usize,
    pub is_signed: bool,
    pub is_2d_map: bool,
    pub is_1d_curve: bool,
    #[serde(default)]
    pub equation: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub endian: String,
    #[serde(default)]
    pub column_major: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DamosImportSummary {
    pub ecu: Option<String>,
    pub family: Option<String>,
    pub base_address: Option<u32>,
    pub ump_count: usize,
    pub spz_total_count: usize,
    pub spz_2d_map_count: usize,
    pub spz_1d_curve_count: usize,
    pub characteristic_count: usize,
    pub entries: Vec<DamosEntrySummary>,
}

pub fn parse_damos_content_inner(src: &str) -> Result<DamosImportSummary, String> {
    use kivi_scanner::damos_parse::parse_damos;

    let doc = parse_damos(src).map_err(|e| e.to_string())?;
    let mut spz_2d_map_count = 0usize;
    let mut spz_1d_curve_count = 0usize;
    let mut entries = Vec::with_capacity(doc.spz_objects.len() + doc.maps.len());

    let endian = match doc.byte_order {
        Some(kivi_core::types::Endian::Big) => "big",
        Some(kivi_core::types::Endian::Little) => "little",
        None => "",
    }
    .to_string();

    for o in &doc.spz_objects {
        let is_2d = o.is_2d_map();
        let is_1d = o.is_1d_curve();
        if is_2d {
            spz_2d_map_count += 1;
        }
        if is_1d {
            spz_1d_curve_count += 1;
        }
        let conv = o.z_conv_idx.and_then(|idx| doc.conversion_by_index(idx));
        entries.push(DamosEntrySummary {
            source: format!("SPZ_TYPE_{}", o.spz_kind),
            name: o.name.clone(),
            description: o.description.clone(),
            address: o.address,
            rows: o.rows,
            cols: o.cols,
            elem_bytes: o.elem_bytes,
            is_signed: o.is_signed,
            is_2d_map: is_2d,
            is_1d_curve: is_1d,
            equation: conv.map(|c| c.to_equation()).unwrap_or_else(|| "X".to_string()),
            unit: conv.map(|c| c.unit.clone()).unwrap_or_default(),
            endian: endian.clone(),
            column_major: is_2d,
        });
    }
    for m in &doc.maps {
        let (rows, cols, is_2d, is_1d) = if m.is_scalar_dim {
            (1, 1, false, false)
        } else {
            (m.rows, m.cols, m.rows > 1 && m.cols > 1, m.cols >= 4 && m.rows <= 1)
        };
        let conv = doc.conversion_by_name(&m.conversion);
        entries.push(DamosEntrySummary {
            source: "UMP".to_string(),
            name: m.name.clone(),
            description: m.description.clone(),
            address: m.address,
            rows,
            cols,
            elem_bytes: m.elem_bytes,
            is_signed: m.is_signed,
            is_2d_map: is_2d,
            is_1d_curve: is_1d,
            equation: conv.map(|c| c.to_equation()).unwrap_or_else(|| "X".to_string()),
            unit: conv.map(|c| c.unit.clone()).unwrap_or_default(),
            endian: endian.clone(),
            column_major: false,
        });
    }

    Ok(DamosImportSummary {
        ecu: doc.ecu,
        family: doc.family,
        base_address: doc.base_address,
        ump_count: doc.maps.len(),
        spz_total_count: doc.spz_objects.len(),
        spz_2d_map_count,
        spz_1d_curve_count,
        characteristic_count: doc.characteristics.len(),
        entries,
    })
}

pub fn parse_damos_file_inner(path: &str) -> Result<DamosImportSummary, String> {
    let bytes = super::read_bounded_file_bytes(path, super::MAX_FILE_READ_BYTES)?;
    let text = super::smart_import::decode_utf8_or_latin1(&bytes);
    parse_damos_content_inner(&text)
}

#[tauri::command]
pub fn parse_damos_content(content: String) -> Result<DamosImportSummary, String> {
    parse_damos_content_inner(&content)
}

/// Converts an A2L document into full workspace `MapDef`s (scaling, record layout, axes, constants)
/// without artificial truncation, hydrating axes when a workspace ROM is loaded.
pub fn import_a2l_definitions_inner(
    src: &str,
    base_offset: Option<u32>,
    load_into_workspace: bool,
    state: &AppState,
) -> Result<Vec<kivi_defs::model::MapDef>, String> {
    use kivi_core::address_translation::{MemoryAddressTranslator, MemorySegmentRule};
    use kivi_defs::xdf::{definitions_to_workspace_maps, hydrate_maps_axes_from_rom};
    use kivi_scanner::a2l_parse::parse_a2l;

    if src.trim().is_empty() {
        return Err("A2L input is empty".to_string());
    }
    let doc = parse_a2l(src).map_err(|e| e.to_string())?;
    let sha = kivi_scanner::confidence_provenance::sha256_hex(src.as_bytes());
    let source_id = format!("a2l:{}", &sha[..12.min(sha.len())]);
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let translator = match base_offset.filter(|&b| b > 0) {
        Some(base) => Some(MemoryAddressTranslator {
            segments: vec![MemorySegmentRule {
                name: format!("Explicit A2L Base @0x{base:08X}"),
                cpu_start_address: base,
                cpu_end_address: u32::MAX,
                raw_file_offset: 0,
            }],
        }),
        None => mem_guard
            .as_ref()
            .and_then(|m| doc.build_translator_for_rom(m.len())),
    };
    let defs = doc.to_definitions(translator.as_ref());
    let mut flat = definitions_to_workspace_maps(&defs);
    if let Some(mem) = mem_guard.as_ref() {
        hydrate_maps_axes_from_rom(&mut flat, mem.as_slice());
    }
    if load_into_workspace {
        let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
        let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
        let mut pending_a2l_guard =
            super::lock_or_err(&state.pending_a2l_source, "pending_a2l_source")?;
        let meta = kivi_scanner::workspace_reconcile::ImportSourceMeta::new(
            source_id.clone(),
            "ASAP2 (.a2l)",
            "a2l",
            Some(sha.clone()),
            true,
        );
        let reconciled = super::rom::reconcile_maps_with_source(
            maps_guard.clone(),
            flat.clone(),
            meta,
            mem_guard.as_ref(),
            kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
        );
        let out_maps = reconciled.maps.clone();
        *maps_guard = reconciled.maps;
        *xdf_defs_guard = None;
        if mem_guard.is_none() {
            *pending_a2l_guard = Some(crate::commands::PendingA2lImport {
                source_text: src.to_string(),
                base_offset,
                source_id,
                source_name: "ASAP2 (.a2l)".to_string(),
                source_sha256: Some(sha),
            });
        } else {
            *pending_a2l_guard = None;
        }
        state.bump_maps();
        return Ok(out_maps);
    }
    Ok(flat)
}

#[tauri::command]
pub fn import_a2l_definitions_cmd(
    content: String,
    base_offset: Option<u32>,
    load_into_workspace: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Vec<kivi_defs::model::MapDef>, String> {
    import_a2l_definitions_inner(&content, base_offset, load_into_workspace.unwrap_or(false), &state)
}

/// Converts a DAMOS document into full workspace `MapDef`s with `/REG`+`/REP` equations and linked
/// Type-6 SST axes, hydrating axis values when a workspace ROM is loaded.
pub fn import_damos_definitions_inner(
    src: &str,
    base_offset: Option<u32>,
    load_into_workspace: bool,
    state: &AppState,
) -> Result<Vec<kivi_defs::model::MapDef>, String> {
    use kivi_defs::xdf::{definitions_to_workspace_maps, hydrate_maps_axes_from_rom};
    use kivi_scanner::damos_parse::parse_damos;

    let doc = parse_damos(src).map_err(|e| e.to_string())?;
    let defs = doc.to_definitions(base_offset);
    let mut flat = definitions_to_workspace_maps(&defs);
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    if let Some(mem) = mem_guard.as_ref() {
        hydrate_maps_axes_from_rom(&mut flat, mem.as_slice());
    }
    if load_into_workspace {
        let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
        let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
        let sha = kivi_scanner::confidence_provenance::sha256_hex(src.as_bytes());
        let source_id = format!("damos:{}", &sha[..12.min(sha.len())]);
        let meta = kivi_scanner::workspace_reconcile::ImportSourceMeta::new(
            source_id,
            "DAMOS (.dam)",
            "damos",
            Some(sha),
            true,
        );
        let reconciled = super::rom::reconcile_maps_with_source(
            maps_guard.clone(),
            flat.clone(),
            meta,
            mem_guard.as_ref(),
            kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
        );
        let out_maps = reconciled.maps.clone();
        *maps_guard = reconciled.maps;
        *xdf_defs_guard = None;
        state.bump_maps();
        return Ok(out_maps);
    }
    Ok(flat)
}

#[tauri::command]
pub fn import_damos_definitions_cmd(
    content: String,
    base_offset: Option<u32>,
    load_into_workspace: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Vec<kivi_defs::model::MapDef>, String> {
    import_damos_definitions_inner(&content, base_offset, load_into_workspace.unwrap_or(false), &state)
}



#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairChecksumResult {
    pub rom: Vec<u8>,
    pub match_info: kivi_checksum::multi_ecu::DetectedChecksumMatch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairChecksumWorkspaceResult {
    pub sha256: String,
    pub match_info: kivi_checksum::multi_ecu::DetectedChecksumMatch,
    pub undo: UndoStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyXdfPatchResult {
    pub rom: Vec<u8>,
    pub status_after: kivi_defs::patch::PatchStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyXdfPatchWorkspaceResult {
    pub sha256: String,
    pub status_after: kivi_defs::patch::PatchStatus,
    pub undo: UndoStatus,
}

pub fn list_checksum_engines_inner() -> Vec<kivi_checksum::multi_ecu::ChecksumEngineInfo> {
    kivi_checksum::multi_ecu::list_supported_checksum_engines()
}

#[tauri::command]
pub fn list_checksum_engines() -> Vec<kivi_checksum::multi_ecu::ChecksumEngineInfo> {
    list_checksum_engines_inner()
}

pub fn auto_detect_checksums_inner(
    rom: Option<&[u8]>,
    state: &AppState,
) -> Result<Vec<kivi_checksum::multi_ecu::DetectedChecksumMatch>, String> {
    if let Some(bytes) = rom {
        return Ok(kivi_checksum::multi_ecu::auto_detect_checksums(bytes));
    }
    let guard = super::lock_or_err(&state.memory, "memory")?;
    let mem = guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    Ok(kivi_checksum::multi_ecu::auto_detect_checksums(
        mem.as_slice(),
    ))
}

#[tauri::command]
pub fn auto_detect_checksums(
    rom: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<Vec<kivi_checksum::multi_ecu::DetectedChecksumMatch>, String> {
    auto_detect_checksums_inner(rom.as_deref(), &state)
}

pub fn repair_checksum_inner(
    rom: Option<&[u8]>,
    algorithm_id: &str,
    mode: kivi_checksum::multi_ecu::ChecksumRepairMode,
    state: &AppState,
) -> Result<RepairChecksumResult, String> {
    if let Some(bytes) = rom {
        let (fixed, match_info) =
            kivi_checksum::multi_ecu::repair_checksum_by_id(bytes, algorithm_id, mode)?;
        return Ok(RepairChecksumResult {
            rom: fixed,
            match_info,
        });
    }

    let (fixed, _hashes, _undo, match_info) = mutate_active_rom_with_undo(
        state,
        &format!("Repair checksum ({algorithm_id})"),
        |bytes| kivi_checksum::multi_ecu::repair_checksum_by_id(bytes, algorithm_id, mode),
    )?;
    Ok(RepairChecksumResult {
        rom: fixed,
        match_info,
    })
}

#[tauri::command]
pub fn repair_checksum(
    rom: Option<Vec<u8>>,
    algorithm_id: String,
    mode: kivi_checksum::multi_ecu::ChecksumRepairMode,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<RepairChecksumResult, String> {
    if rom.is_none() {
        return super::window_io::with_expected_doc_guard(
            &state,
            expected_doc_id.as_deref(),
            || repair_checksum_inner(None, &algorithm_id, mode, &state),
        );
    }
    repair_checksum_inner(rom.as_deref(), &algorithm_id, mode, &state)
}

#[tauri::command]
pub fn repair_checksum_workspace(
    algorithm_id: String,
    mode: kivi_checksum::multi_ecu::ChecksumRepairMode,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<RepairChecksumWorkspaceResult, String> {
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        let (_fixed, hashes, undo, match_info) = mutate_active_rom_with_undo(
            &state,
            &format!("Repair checksum ({algorithm_id})"),
            |bytes| kivi_checksum::multi_ecu::repair_checksum_by_id(bytes, &algorithm_id, mode),
        )?;
        Ok(RepairChecksumWorkspaceResult {
            sha256: hashes.sha256,
            match_info,
            undo,
        })
    })
}

fn gate_workbench_definitions_if_needed(
    rom: &[u8],
    defs: &kivi_defs::model::Definitions,
    file_name: Option<&str>,
    force_apply: bool,
) -> Result<(), String> {
    if force_apply {
        return Ok(());
    }
    let has_table_or_sig = !defs.maps.is_empty()
        || !defs.constants.is_empty()
        || !defs.flags.is_empty()
        || defs.patches.iter().any(|p| p.is_default_signature);
    if !has_table_or_sig {
        return Ok(());
    }
    let eval = super::rom::evaluate_definitions_safety_gate(rom, defs, file_name, None);
    if let Some(reason) = eval.gate_reason {
        return Err(format!("Blocked unsafe XDF load: {reason}"));
    }
    Ok(())
}

pub fn parse_xdf_full_details_inner(
    xml: &str,
    state: &AppState,
) -> Result<kivi_defs::model::Definitions, String> {
    let mut defs = kivi_defs::xdf::parse_xdf_full(xml).map_err(|e| e.to_string())?;
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    if let Some(ref mem) = *mem_guard {
        gate_workbench_definitions_if_needed(mem.as_slice(), &defs, None, false)?;
        kivi_defs::xdf::hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
    }
    let src_meta = super::rom::xdf_import_source_meta(&defs, None, "xdf", xml.as_bytes());
    let workspace_maps = super::rom::reconcile_maps_with_source(
        maps_guard.clone(),
        kivi_defs::xdf::definitions_to_workspace_maps(&defs),
        src_meta,
        mem_guard.as_ref(),
        kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
    )
    .maps;
    *maps_guard = workspace_maps;
    *xdf_defs_guard = Some(defs.clone());
    state.bump_maps();
    Ok(defs)
}

#[tauri::command]
pub fn parse_xdf_full_details(
    xml: String,
    state: State<'_, AppState>,
) -> Result<kivi_defs::model::Definitions, String> {
    parse_xdf_full_details_inner(&xml, &state)
}

pub fn apply_xdf_patch_inner(
    rom: Option<&[u8]>,
    patch: &kivi_defs::model::PatchDef,
    revert: bool,
    state: &AppState,
) -> Result<ApplyXdfPatchResult, String> {
    if patch.read_only {
        return Err(format!(
            "XDF patch '{}' is marked read-only and cannot be applied",
            patch.name
        ));
    }
    if let Some(bytes) = rom {
        let fixed = kivi_defs::patch::apply_patch_safe(bytes, patch, revert)?;
        let status_after = kivi_defs::patch::inspect_patch_status(&fixed, patch);
        return Ok(ApplyXdfPatchResult {
            rom: fixed,
            status_after,
        });
    }

    let eff_patch = {
        let defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
        if let Some(ref defs) = *defs_guard {
            if let Some(auth) = defs.patches.iter().find(|p| p.id == patch.id || p.name == patch.name) {
                if auth.read_only {
                    return Err(format!(
                        "XDF patch '{}' is marked read-only in workspace definitions",
                        auth.name
                    ));
                }
                auth.clone()
            } else {
                patch.clone()
            }
        } else {
            patch.clone()
        }
    };

    let action = if revert { "Revert" } else { "Apply" };
    let (fixed, _hashes, _undo, status_after) = mutate_active_rom_with_undo(
        state,
        &format!("{action} XDF patch {}", eff_patch.name),
        |bytes| {
            let fixed = kivi_defs::patch::apply_patch_safe(bytes, &eff_patch, revert)?;
            let status_after = kivi_defs::patch::inspect_patch_status(&fixed, &eff_patch);
            Ok((fixed, status_after))
        },
    )?;
    Ok(ApplyXdfPatchResult {
        rom: fixed,
        status_after,
    })
}

#[tauri::command]
pub fn apply_xdf_patch(
    rom: Option<Vec<u8>>,
    patch: kivi_defs::model::PatchDef,
    revert: bool,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<ApplyXdfPatchResult, String> {
    if rom.is_none() {
        return super::window_io::with_expected_doc_guard(
            &state,
            expected_doc_id.as_deref(),
            || apply_xdf_patch_inner(None, &patch, revert, &state),
        );
    }
    apply_xdf_patch_inner(rom.as_deref(), &patch, revert, &state)
}

#[tauri::command]
pub fn apply_xdf_patch_workspace(
    patch: kivi_defs::model::PatchDef,
    revert: bool,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<ApplyXdfPatchWorkspaceResult, String> {
    if patch.read_only {
        return Err(format!(
            "XDF patch '{}' is marked read-only and cannot be applied",
            patch.name
        ));
    }
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        let eff_patch = {
            let defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
            if let Some(ref defs) = *defs_guard {
                if let Some(auth) =
                    defs.patches.iter().find(|p| p.id == patch.id || p.name == patch.name)
                {
                    if auth.read_only {
                        return Err(format!(
                            "XDF patch '{}' is marked read-only in workspace definitions",
                            auth.name
                        ));
                    }
                    auth.clone()
                } else {
                    patch.clone()
                }
            } else {
                patch.clone()
            }
        };
        let action = if revert { "Revert" } else { "Apply" };
        let (_fixed, hashes, undo, status_after) = mutate_active_rom_with_undo(
            &state,
            &format!("{action} XDF patch {}", eff_patch.name),
            |bytes| {
                let fixed = kivi_defs::patch::apply_patch_safe(bytes, &eff_patch, revert)?;
                let status_after = kivi_defs::patch::inspect_patch_status(&fixed, &eff_patch);
                Ok((fixed, status_after))
            },
        )?;
        Ok(ApplyXdfPatchWorkspaceResult {
            sha256: hashes.sha256,
            status_after,
            undo,
        })
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkEditWorkspaceOutcome {
    pub report: kivi_defs::bulk_edit::BulkEditReport,
    pub maps: Vec<kivi_defs::model::MapDef>,
    pub maps_revision: u64,
}

#[tauri::command]
pub async fn parse_adx_definition_cmd(
    bytes: Vec<u8>,
    state: State<'_, AppState>,
) -> Result<kivi_telemetry::adx::AdxDocument, String> {
    let doc = kivi_telemetry::adx::parse_adx_bytes(&bytes)?;
    state.telemetry.set_active_adx(Some(doc.clone())).await;
    Ok(doc)
}

#[tauri::command]
pub fn parse_delimited_xdf_cmd(
    content: String,
    delimiter: Option<String>,
    apply_to_workspace: bool,
    force_apply: Option<bool>,
    state: State<'_, AppState>,
) -> Result<super::rom::XdfWorkspacePayload, String> {
    let delim_char = delimiter.as_deref().and_then(|s| s.chars().next());
    let mut defs = kivi_defs::csv_import::parse_delimited_xdf(&content, delim_char)?;
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    if apply_to_workspace {
        if let Some(ref mem) = *mem_guard {
            gate_workbench_definitions_if_needed(
                mem.as_slice(),
                &defs,
                None,
                force_apply.unwrap_or(false),
            )?;
        }
    }
    if let Some(ref mem) = *mem_guard {
        kivi_defs::xdf::hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
    }
    let workspace_maps = if apply_to_workspace {
        let src_meta =
            super::rom::xdf_import_source_meta(&defs, None, "csv_xdf", content.as_bytes());
        super::rom::reconcile_maps_with_source(
            maps_guard.clone(),
            kivi_defs::xdf::definitions_to_workspace_maps(&defs),
            src_meta,
            mem_guard.as_ref(),
            kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
        )
        .maps
    } else {
        kivi_defs::xdf::definitions_to_workspace_maps(&defs)
    };
    if apply_to_workspace {
        *maps_guard = workspace_maps.clone();
        *xdf_defs_guard = Some(defs.clone());
        state.bump_maps();
    }
    Ok(super::rom::XdfWorkspacePayload {
        maps: workspace_maps,
        patches: defs.patches,
        checksums: defs.checksums,
        functions: defs.functions,
        header: defs.header,
        lookup_tables: defs.lookup_tables,
        sync_groups: defs.sync_groups,
        includes: defs.includes,
        include_overrides: defs.include_overrides,
        merges: defs.merges,
        signature_match: None,
        verification: None,
        identity_verification: None,
        compatibility_report: None,
        map_confirmations: None,
    })
}

#[tauri::command]
pub fn bulk_edit_workspace_maps_cmd(
    target_ids: Option<Vec<String>>,
    op: kivi_defs::bulk_edit::BulkEditOp,
    force_read_only: bool,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<BulkEditWorkspaceOutcome, String> {
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        let mem_guard = super::lock_or_err(&state.memory, "memory")?;
        let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
        let mut xdf_defs_guard =
            super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
        let old_maps = maps_guard.clone();
        let report = kivi_defs::bulk_edit::bulk_edit_maps(
            &mut maps_guard,
            target_ids.as_deref(),
            &op,
            force_read_only,
        );
        if let Some(ref mem) = *mem_guard {
            kivi_defs::xdf::hydrate_maps_axes_from_rom(&mut maps_guard, mem.as_slice());
        }
        let rom_rev = state.revisions().rom_revision;
        let rev = state.bump_maps().maps_revision;
        let rom_slice = mem_guard.as_ref().map(|m| m.as_slice());
        let base_addr = mem_guard.as_ref().and_then(|m| m.base_address()).unwrap_or(0) as usize;
        for new_map in maps_guard.iter_mut() {
            new_map.canonical_key = Some(
                kivi_scanner::workspace_reconcile::compute_workspace_canonical_key(
                    new_map, rom_slice, base_addr,
                ),
            );
            if let Some(prev) = old_maps.iter().find(|p| p.id == new_map.id) {
                kivi_scanner::workspace_reconcile::apply_field_edit_invalidation(
                    prev, new_map, rom_rev, rev,
                );
            }
        }
        if let Some(ref mut defs) = *xdf_defs_guard {
            super::rom::merge_workspace_maps_into_definitions(defs, maps_guard.clone());
        }
        Ok(BulkEditWorkspaceOutcome {
            report,
            maps: maps_guard.clone(),
            maps_revision: rev,
        })
    })
}

#[tauri::command]
pub fn detect_xdf_circular_refs_cmd(
    maps: Option<Vec<kivi_defs::model::MapDef>>,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let resolved = match maps {
        Some(m) => m,
        None => super::lock_or_err(&state.maps, "maps")?.clone(),
    };
    let defs = kivi_defs::xdf::maps_to_definitions(resolved);
    Ok(kivi_defs::expr::detect_circular_references(&defs))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XdfResolveIncludesOutcome {
    pub payload: super::rom::XdfWorkspacePayload,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XdfApplyMergeOutcome {
    pub merged_count: usize,
    pub payload: super::rom::XdfWorkspacePayload,
    pub maps_revision: u64,
}

fn payload_from_definitions(
    defs: &mut kivi_defs::model::Definitions,
    mem: Option<&kivi_core::memory_map::MemoryMap>,
) -> super::rom::XdfWorkspacePayload {
    if let Some(m) = mem {
        kivi_defs::xdf::hydrate_definitions_axes_from_rom(defs, m.as_slice());
    }
    let workspace_maps = kivi_defs::xdf::definitions_to_workspace_maps(defs);
    let signature_match = mem.map(|m| kivi_defs::patch::match_default_def_signatures(m.as_slice(), defs));
    super::rom::XdfWorkspacePayload {
        maps: workspace_maps,
        patches: defs.patches.clone(),
        checksums: defs.checksums.clone(),
        functions: defs.functions.clone(),
        header: defs.header.clone(),
        lookup_tables: defs.lookup_tables.clone(),
        sync_groups: defs.sync_groups.clone(),
        includes: defs.includes.clone(),
        include_overrides: defs.include_overrides.clone(),
        merges: defs.merges.clone(),
        signature_match,
        verification: None,
        identity_verification: None,
        compatibility_report: None,
        map_confirmations: None,
    }
}

fn current_definitions_locked(state: &AppState) -> Result<kivi_defs::model::Definitions, String> {
    let maps = super::lock_or_err(&state.maps, "maps")?.clone();
    let xdf_defs = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    if let Some(ref stored) = *xdf_defs {
        let mut combined = stored.clone();
        let rebuilt = kivi_defs::xdf::maps_to_definitions(maps);
        combined.maps = rebuilt.maps;
        combined.constants = rebuilt.constants;
        combined.flags = rebuilt.flags;
        Ok(combined)
    } else {
        Ok(kivi_defs::xdf::maps_to_definitions(maps))
    }
}

#[tauri::command]
pub fn resolve_xdf_includes_cmd(
    root_xml: String,
    base_dir: Option<String>,
    include_files: Option<std::collections::HashMap<String, String>>,
    apply_to_workspace: bool,
    force_apply: Option<bool>,
    state: State<'_, AppState>,
) -> Result<XdfResolveIncludesOutcome, String> {
    let canonical_base = base_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::fs::canonicalize)
        .transpose()
        .map_err(|e| format!("Invalid include base directory: {e}"))?;

    let resolved_includes = std::cell::RefCell::new(Vec::<(String, String)>::new());
    let (mut defs, warnings) = kivi_defs::xdf::resolve_xdf_includes(&root_xml, |inc_path| {
        if let Some(ref inline_map) = include_files {
            if let Some(xml) = inline_map.get(inc_path).or_else(|| {
                let norm = inc_path.replace('\\', "/");
                inline_map.iter().find(|(k, _)| k.replace('\\', "/").eq_ignore_ascii_case(&norm)).map(|(_, v)| v)
            }) {
                resolved_includes.borrow_mut().push((inc_path.to_string(), xml.clone()));
                return Ok(xml.clone());
            }
        }
        let Some(ref root) = canonical_base else {
            return Err("No base directory or inline include map supplied".to_string());
        };
        let joined = std::fs::canonicalize(root.join(inc_path))
            .map_err(|e| format!("Failed to resolve include '{}': {e}", inc_path))?;
        if !joined.starts_with(root) {
            return Err(format!("Blocked path traversal outside base directory: '{}'", inc_path));
        }
        let inc_xml = super::read_bounded_file_string(&joined.to_string_lossy(), super::MAX_FILE_READ_BYTES)?;
        resolved_includes.borrow_mut().push((inc_path.to_string(), inc_xml.clone()));
        Ok(inc_xml)
    })
    .map_err(|e| e.to_string())?;

    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    if apply_to_workspace {
        if let Some(ref mem) = *mem_guard {
            gate_workbench_definitions_if_needed(
                mem.as_slice(),
                &defs,
                None,
                force_apply.unwrap_or(false),
            )?;
        }
    }
    let mut payload = payload_from_definitions(&mut defs, mem_guard.as_ref());
    if apply_to_workspace {
        let mut combined_src = root_xml.clone();
        for (p, inc_xml) in resolved_includes.borrow().iter() {
            combined_src.push('\n');
            combined_src.push_str(p);
            combined_src.push('\n');
            combined_src.push_str(inc_xml);
        }
        let src_meta =
            super::rom::xdf_import_source_meta(&defs, None, "xdf", combined_src.as_bytes());
        payload.maps = super::rom::reconcile_maps_with_source(
            maps_guard.clone(),
            payload.maps,
            src_meta,
            mem_guard.as_ref(),
            kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
        )
        .maps;
        *maps_guard = payload.maps.clone();
        *xdf_defs_guard = Some(defs);
        state.bump_maps();
    }
    Ok(XdfResolveIncludesOutcome { payload, warnings })
}

#[tauri::command]
pub fn preview_xdf_merge_cmd(
    incoming_xml: String,
    state: State<'_, AppState>,
) -> Result<Vec<kivi_defs::xdf::XdfMergePreviewEntry>, String> {
    let incoming = kivi_defs::xdf::parse_xdf_full(&incoming_xml).map_err(|e| e.to_string())?;
    let target = current_definitions_locked(&state)?;
    Ok(kivi_defs::xdf::preview_xdf_merge(&target, &incoming))
}

pub fn apply_xdf_merge_inner(
    incoming_xml: &str,
    source_file: &str,
    selected_ids: Option<&[String]>,
    overwrite_existing: bool,
    force_apply: bool,
    state: &AppState,
) -> Result<XdfApplyMergeOutcome, String> {
    let incoming = kivi_defs::xdf::parse_xdf_full(incoming_xml).map_err(|e| e.to_string())?;
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = super::lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = super::lock_or_err(&state.xdf_definitions, "xdf_definitions")?;

    if let Some(ref mem) = *mem_guard {
        gate_workbench_definitions_if_needed(
            mem.as_slice(),
            &incoming,
            Some(source_file),
            force_apply,
        )?;
    }

    let mut target = if let Some(ref stored) = *xdf_defs_guard {
        let mut combined = stored.clone();
        let rebuilt = kivi_defs::xdf::maps_to_definitions(maps_guard.clone());
        combined.maps = rebuilt.maps;
        combined.constants = rebuilt.constants;
        combined.flags = rebuilt.flags;
        combined
    } else {
        kivi_defs::xdf::maps_to_definitions(maps_guard.clone())
    };

    let allow_selected = |uid: &str, id: &str| {
        selected_ids.is_none_or(|list| list.iter().any(|s| s == uid || s == id))
    };
    let mut selected_incoming = kivi_defs::model::Definitions {
        header: incoming.header.clone(),
        lookup_tables: incoming.lookup_tables.clone(),
        maps: incoming
            .maps
            .iter()
            .filter(|m| {
                let uid = m.unique_id.as_deref().unwrap_or(&m.id);
                allow_selected(uid, &m.id)
                    && (overwrite_existing
                        || !target
                            .maps
                            .iter()
                            .any(|x| x.unique_id.as_deref() == Some(uid) || x.id == m.id))
            })
            .cloned()
            .collect(),
        constants: incoming
            .constants
            .iter()
            .filter(|c| {
                let uid = c.unique_id.as_deref().unwrap_or(&c.id);
                allow_selected(uid, &c.id)
                    && (overwrite_existing
                        || !target
                            .constants
                            .iter()
                            .any(|x| x.unique_id.as_deref() == Some(uid) || x.id == c.id))
            })
            .cloned()
            .collect(),
        flags: incoming
            .flags
            .iter()
            .filter(|f| {
                let uid = f.unique_id.as_deref().unwrap_or(&f.id);
                allow_selected(uid, &f.id)
                    && (overwrite_existing
                        || !target
                            .flags
                            .iter()
                            .any(|x| x.unique_id.as_deref() == Some(uid) || x.id == f.id))
            })
            .cloned()
            .collect(),
        ..Default::default()
    };

    let merged_count = kivi_defs::xdf::apply_xdf_merge(
        &mut target,
        &incoming,
        source_file,
        selected_ids,
        overwrite_existing,
    );
    let mut payload = payload_from_definitions(&mut target, mem_guard.as_ref());
    let incoming_payload = payload_from_definitions(&mut selected_incoming, mem_guard.as_ref());
    let incoming_flat = incoming_payload.maps;
    let src_meta =
        super::rom::xdf_import_source_meta(&incoming, Some(source_file), "xdf", incoming_xml.as_bytes());
    let base_maps: Vec<_> = if overwrite_existing {
        let replaced_ids: std::collections::HashSet<&str> =
            incoming_flat.iter().map(|m| m.id.as_str()).collect();
        maps_guard
            .iter()
            .filter(|m| !replaced_ids.contains(m.id.as_str()) || super::rom::is_non_definition_map(m))
            .cloned()
            .collect()
    } else {
        maps_guard.clone()
    };
    payload.maps = super::rom::reconcile_maps_with_source(
        base_maps,
        incoming_flat,
        src_meta,
        mem_guard.as_ref(),
        kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
    )
    .maps;
    *maps_guard = payload.maps.clone();
    *xdf_defs_guard = Some(target);
    let rev = state.bump_maps().maps_revision;
    Ok(XdfApplyMergeOutcome {
        merged_count,
        payload,
        maps_revision: rev,
    })
}

#[tauri::command]
pub fn apply_xdf_merge_cmd(
    incoming_xml: String,
    source_file: String,
    selected_ids: Option<Vec<String>>,
    overwrite_existing: bool,
    force_apply: Option<bool>,
    state: State<'_, AppState>,
) -> Result<XdfApplyMergeOutcome, String> {
    apply_xdf_merge_inner(
        &incoming_xml,
        &source_file,
        selected_ids.as_deref(),
        overwrite_existing,
        force_apply.unwrap_or(false),
        &state,
    )
}
