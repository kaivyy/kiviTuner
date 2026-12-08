use super::super::lock_or_err;
use super::super::AppState;
use super::rom_xdf_safety_gate::{
    compute_workspace_map_confirmations, evaluate_definitions_safety_gate,
};
use kivi_defs::model::{
    Definitions, FunctionDef, MapDef, PatchDef, SyncGroupDef, ValueLookupTableDef,
    XdfChecksumDef, XdfHeaderMeta, XdfIncludeDef, XdfIncludeOverrideDef, XdfMergeDef,
};
use kivi_defs::patch::SignatureMatchResult;
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom, maps_to_definitions,
    parse_xdf_full,
};
use serde::{Deserialize, Serialize};

pub(crate) fn merge_workspace_maps_into_definitions(
    defs: &mut Definitions,
    workspace_maps: Vec<MapDef>,
) {
    let split = maps_to_definitions(workspace_maps);
    defs.maps = split.maps;
    defs.constants = split.constants;
    defs.flags = split.flags;
}

pub(crate) fn build_xdf_workspace_payload(
    defs: &Definitions,
    workspace_maps: Vec<MapDef>,
    signature_match: Option<SignatureMatchResult>,
) -> XdfWorkspacePayload {
    XdfWorkspacePayload {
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

pub(crate) fn build_xdf_workspace_payload_with_safety(
    defs: &Definitions,
    workspace_maps: Vec<MapDef>,
    signature_match: Option<SignatureMatchResult>,
    verification: Option<kivi_scanner::pair_verify::DetailedContentVerdict>,
    identity_verification: Option<kivi_scanner::rom_identity::IdentityVerification>,
    compatibility_report: Option<
        kivi_scanner::definition_compatibility::DefinitionCompatibilityReport,
    >,
    map_confirmations: Option<kivi_scanner::map_confirmation::WorkspaceMapConfirmationSummary>,
) -> XdfWorkspacePayload {
    XdfWorkspacePayload {
        verification,
        identity_verification,
        compatibility_report,
        map_confirmations,
        ..build_xdf_workspace_payload(defs, workspace_maps, signature_match)
    }
}

pub(crate) fn xdf_import_source_meta(
    defs: &Definitions,
    file_name: Option<&str>,
    format: &str,
    raw_bytes: &[u8],
) -> kivi_scanner::workspace_reconcile::ImportSourceMeta {
    let sha = kivi_scanner::confidence_provenance::sha256_hex(raw_bytes);
    let named = file_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            let t = defs.header.title.trim();
            (!t.is_empty()).then(|| t.to_string())
        });
    let (source_id, source_name) = match named {
        Some(lbl) => (format!("{format}:{lbl}"), lbl),
        None => (
            format!("{format}:inline_{}", &sha[..12.min(sha.len())]),
            "workspace.xdf".to_string(),
        ),
    };
    kivi_scanner::workspace_reconcile::ImportSourceMeta::new(
        source_id,
        source_name,
        format,
        Some(sha),
        true,
    )
}

pub(crate) fn reconcile_maps_with_source(
    existing: Vec<MapDef>,
    incoming: Vec<MapDef>,
    source: kivi_scanner::workspace_reconcile::ImportSourceMeta,
    mem: Option<&kivi_core::memory_map::MemoryMap>,
    mode: kivi_scanner::workspace_reconcile::ReconcileMode,
) -> kivi_scanner::workspace_reconcile::WorkspaceReconcileOutcome {
    let rom_slice = mem.map(|m| m.as_slice());
    let base_addr = mem.and_then(|m| m.base_address()).unwrap_or(0) as usize;
    kivi_scanner::workspace_reconcile::reconcile_workspace_maps(
        existing,
        incoming,
        &source,
        rom_slice,
        base_addr,
        mode,
    )
}

pub(crate) fn is_non_definition_map(map: &MapDef) -> bool {
    match map.origin.as_deref() {
        Some("blind_scan")
        | Some("blind_v3")
        | Some("blind_draft")
        | Some("custom")
        | Some("zero_xdf")
        | Some("diff_inferred") => return true,
        Some("definition") => return false,
        _ => {}
    }
    let id_lower = map.id.to_ascii_lowercase();
    let cat_lower = map.category.to_ascii_lowercase();
    id_lower.starts_with("blind_")
        || id_lower.starts_with("v3_tbl_")
        || id_lower.starts_with("v3_lim_")
        || id_lower.starts_with("v3_dtc_")
        || id_lower.starts_with("zero_tbl_")
        || id_lower.starts_with("cand_")
        || id_lower.starts_with("similar_")
        || id_lower.starts_with("migrated_")
        || id_lower.starts_with("map_hex_")
        || id_lower.starts_with("map_custom_")
        || id_lower.starts_with("diff_")
        || cat_lower.starts_with("auto-detected")
        || cat_lower == "similar maps"
        || cat_lower == "migrated maps"
        || cat_lower == "custom tables"
        || cat_lower == "discovered"
        || cat_lower == "diff regions"
        || cat_lower == "diff inferred"
}

fn is_non_definition_source_format(fmt: &str) -> bool {
    matches!(
        fmt,
        "blind_v3" | "blind_v2" | "blind_scan" | "blind_draft" | "custom" | "zero_xdf" | "diff_inferred"
    )
}

pub fn unload_workspace_definitions_inner(state: &AppState) -> Result<Vec<MapDef>, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let rom_slice = mem_guard.as_ref().map(|m| m.as_slice());
    let base_addr = mem_guard.as_ref().and_then(|m| m.base_address()).unwrap_or(0) as usize;
    let mut surviving: Vec<MapDef> = Vec::with_capacity(maps_guard.len());
    for mut m in maps_guard.iter().cloned() {
        if is_non_definition_map(&m) {
            m.source_records
                .retain(|r| is_non_definition_source_format(r.source_format.as_str()));
            if m.source_records.iter().all(|r| !r.is_active) {
                if let Some(first) = m.source_records.first_mut() {
                    first.is_active = true;
                }
            }
            m.conflict_records.clear();
            surviving.push(m);
            continue;
        }
        let non_def_sources: Vec<kivi_defs::model::MapSourceRecord> = m
            .source_records
            .iter()
            .filter(|r| is_non_definition_source_format(r.source_format.as_str()))
            .cloned()
            .collect();
        if let Some(first) = non_def_sources.first().cloned() {
            if !first.original_id.is_empty() {
                m.id = first.original_id.clone();
            }
            if !first.original_name.is_empty() {
                m.name = first.original_name.clone();
            }
            if !first.category.is_empty() {
                m.category = first.category.clone();
            }
            if !first.equation.is_empty() {
                m.scaling.equation = first.equation.clone();
            }
            m.scaling.unit = first.unit.clone();
            m.origin = Some(match first.source_format.as_str() {
                "kivi_json" | "blind_draft" => "blind_draft".to_string(),
                "blind_v2" => "blind_scan".to_string(),
                other => other.to_string(),
            });
            m.read_only = false;
            m.base_flags = 0;
            m.lookup_ref_id = None;
            m.inline_lookup = None;
            m.da_link_id = None;
            m.disable_arbitrary_input = false;
            m.source_records = non_def_sources;
            if let Some(active) = m.source_records.first_mut() {
                active.is_active = true;
            }
            m.canonical_key = Some(
                kivi_scanner::workspace_reconcile::compute_workspace_canonical_key(
                    &m, rom_slice, base_addr,
                ),
            );
            m.conflict_records.clear();
            surviving.push(m);
        }
    }
    kivi_scanner::workspace_reconcile::sanitize_restored_workspace_conflicts(&mut surviving);
    *maps_guard = surviving.clone();
    *xdf_defs_guard = None;
    state.bump_maps();
    Ok(surviving)
}


pub fn parse_xdf_content_checked_inner(
    xml: &str,
    file_name: Option<&str>,
    force_apply: bool,
    state: &AppState,
) -> Result<Vec<MapDef>, String> {
    let mut defs = parse_xdf_full(xml).map_err(|e| e.to_string())?;
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    if let Some(ref mem) = *mem_guard {
        let eval = evaluate_definitions_safety_gate(mem.as_slice(), &defs, file_name, None);
        if !force_apply {
            if let Some(reason) = eval.gate_reason {
                return Err(format!("Blocked unsafe XDF load: {reason}"));
            }
        }
        hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
    }
    let incoming = definitions_to_workspace_maps(&defs);
    let src = xdf_import_source_meta(&defs, file_name, "xdf", xml.as_bytes());
    let prev_maps = std::mem::take(&mut *maps_guard);
    let reconciled = reconcile_maps_with_source(
        prev_maps,
        incoming,
        src,
        mem_guard.as_ref(),
        kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
    );
    let merged = reconciled.maps;
    *maps_guard = merged.clone();
    *xdf_defs_guard = Some(defs);
    state.bump_maps();
    Ok(merged)
}

pub fn parse_xdf_content_inner(xml: &str, state: &AppState) -> Result<Vec<MapDef>, String> {
    parse_xdf_content_checked_inner(xml, None, false, state)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XdfWorkspacePayload {
    pub maps: Vec<MapDef>,
    pub patches: Vec<PatchDef>,
    pub checksums: Vec<XdfChecksumDef>,
    pub functions: Vec<FunctionDef>,
    #[serde(default)]
    pub header: XdfHeaderMeta,
    #[serde(default)]
    pub lookup_tables: Vec<ValueLookupTableDef>,
    #[serde(default)]
    pub sync_groups: Vec<SyncGroupDef>,
    #[serde(default)]
    pub includes: Vec<XdfIncludeDef>,
    #[serde(default)]
    pub include_overrides: Vec<XdfIncludeOverrideDef>,
    #[serde(default)]
    pub merges: Vec<XdfMergeDef>,
    #[serde(default)]
    pub signature_match: Option<SignatureMatchResult>,
    #[serde(default)]
    pub verification: Option<kivi_scanner::pair_verify::DetailedContentVerdict>,
    #[serde(default)]
    pub identity_verification: Option<kivi_scanner::rom_identity::IdentityVerification>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility_report:
        Option<kivi_scanner::definition_compatibility::DefinitionCompatibilityReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_confirmations: Option<kivi_scanner::map_confirmation::WorkspaceMapConfirmationSummary>,
}


pub fn load_xdf_workspace_checked_inner(
    xml_content: &str,
    file_name: Option<&str>,
    force_apply: bool,
    state: &AppState,
) -> Result<XdfWorkspacePayload, String> {
    let mut defs = parse_xdf_full(xml_content).map_err(|e| e.to_string())?;
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let (
        signature_match,
        verification,
        identity_verification,
        compatibility_report,
        map_confirmations,
    ) = match mem_guard.as_ref() {
        Some(mem) => {
            let eval = evaluate_definitions_safety_gate(mem.as_slice(), &defs, file_name, None);
            if !force_apply {
                if let Some(reason) = eval.gate_reason {
                    return Err(format!("Blocked unsafe XDF load: {reason}"));
                }
            }
            hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
            let compat_final = if force_apply {
                kivi_scanner::definition_compatibility::evaluate_xdf_compatibility(
                    mem.as_slice(),
                    &defs,
                    file_name.unwrap_or(""),
                    false,
                    true,
                )
            } else if let Some(compat) = eval.compatibility_report {
                compat
            } else {
                kivi_scanner::definition_compatibility::evaluate_xdf_compatibility(
                    mem.as_slice(),
                    &defs,
                    file_name.unwrap_or(""),
                    false,
                    false,
                )
            };
            let sig = compat_final.signature.clone();
            let confirmations = compute_workspace_map_confirmations(
                mem.as_slice(),
                &defs,
                file_name.unwrap_or("workspace.xdf"),
                xml_content.as_bytes(),
                &compat_final,
                kivi_scanner::confidence_provenance::SourceAuthorityTier::TierC,
            );
            (
                Some(sig),
                Some(eval.verification),
                Some(eval.identity),
                Some(compat_final),
                Some(confirmations),
            )
        }
        None => (None, None, None, None, None),
    };
    let new_def_maps = definitions_to_workspace_maps(&defs);
    let src = xdf_import_source_meta(&defs, file_name, "xdf", xml_content.as_bytes());
    let prev_maps = std::mem::take(&mut *maps_guard);
    let reconciled = reconcile_maps_with_source(
        prev_maps,
        new_def_maps,
        src,
        mem_guard.as_ref(),
        kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
    );
    let merged_maps = reconciled.maps;
    *maps_guard = merged_maps.clone();
    let payload = build_xdf_workspace_payload_with_safety(
        &defs,
        merged_maps,
        signature_match,
        verification,
        identity_verification,
        compatibility_report,
        map_confirmations,
    );
    *xdf_defs_guard = Some(defs);
    state.bump_maps();
    Ok(payload)
}

pub fn load_xdf_workspace_inner(
    xml_content: &str,
    state: &AppState,
) -> Result<XdfWorkspacePayload, String> {
    load_xdf_workspace_checked_inner(xml_content, None, false, state)
}

pub fn resolve_map_conflict_inner(
    target_map_id: &str,
    chosen_source_id: &str,
    keep_alternate: bool,
    state: &AppState,
) -> Result<Vec<MapDef>, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    let revs = state.revisions();
    let next_maps_rev = revs.maps_revision.saturating_add(1);
    let rom_slice = mem_guard.as_ref().map(|m| m.as_slice());
    let base_addr = mem_guard.as_ref().and_then(|m| m.base_address()).unwrap_or(0) as usize;
    kivi_scanner::workspace_reconcile::resolve_map_conflict(
        &mut maps_guard,
        target_map_id,
        chosen_source_id,
        keep_alternate,
        rom_slice,
        base_addr,
        revs.rom_revision,
        next_maps_rev,
    )?;
    if let Some(rom) = rom_slice {
        hydrate_maps_axes_from_rom(&mut maps_guard, rom);
    }
    if let Some(ref mut defs) = *xdf_defs_guard {
        merge_workspace_maps_into_definitions(defs, maps_guard.clone());
    }
    state.bump_maps();
    Ok(maps_guard.clone())
}

fn resolve_incremental_source_meta(
    map: &MapDef,
    rom_sha_prefix: Option<&str>,
    source_id: Option<&str>,
    source_name: Option<&str>,
    source_format: Option<&str>,
    authoritative: Option<bool>,
) -> kivi_scanner::workspace_reconcile::ImportSourceMeta {
    let origin = map.origin.as_deref();
    let (default_id, default_name, default_fmt, default_auth) = match origin {
        Some("blind_v3") => (
            match rom_sha_prefix {
                Some(sha) => format!("blind_v3:{sha}"),
                None => "blind_v3".to_string(),
            },
            "Blind Auto V3".to_string(),
            "blind_v3".to_string(),
            false,
        ),
        Some("blind_draft") => (
            "blind_draft".to_string(),
            "Blind V3 Draft".to_string(),
            "kivi_json".to_string(),
            false,
        ),
        Some("blind_scan") | Some("zero_xdf") => (
            "blind_scan".to_string(),
            "Blind Scan".to_string(),
            "blind_scan".to_string(),
            false,
        ),
        Some("custom") | Some("diff_inferred") => (
            "custom".to_string(),
            "Custom Map".to_string(),
            "custom".to_string(),
            true,
        ),
        Some("definition") => (
            "definition:workbench".to_string(),
            "Imported Definition".to_string(),
            "definition".to_string(),
            true,
        ),
        _ if is_non_definition_map(map) => (
            "blind_scan".to_string(),
            "Blind Scan".to_string(),
            "blind_scan".to_string(),
            false,
        ),
        _ => (
            "definition:workbench".to_string(),
            "Imported Definition".to_string(),
            "definition".to_string(),
            true,
        ),
    };

    kivi_scanner::workspace_reconcile::ImportSourceMeta::new(
        source_id.filter(|s| !s.trim().is_empty()).unwrap_or(&default_id),
        source_name.filter(|s| !s.trim().is_empty()).unwrap_or(&default_name),
        source_format.filter(|s| !s.trim().is_empty()).unwrap_or(&default_fmt),
        None,
        authoritative.unwrap_or(default_auth),
    )
}

/// Incrementally reconciles newly added maps (Blind V3 Add Map / Import Filtered, Workbench, Custom)
/// against the active workspace without evicting existing entries from the same source.
pub fn reconcile_workspace_maps_inner(
    mut incoming: Vec<MapDef>,
    source_id: Option<&str>,
    source_name: Option<&str>,
    source_format: Option<&str>,
    authoritative: Option<bool>,
    state: &AppState,
) -> Result<Vec<MapDef>, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;
    if incoming.is_empty() {
        return Ok(maps_guard.clone());
    }

    let rom_slice = mem_guard.as_ref().map(|m| m.as_slice());
    if let Some(rom) = rom_slice {
        hydrate_maps_axes_from_rom(&mut incoming, rom);
    }

    let rom_sha = mem_guard
        .as_ref()
        .map(|m| m.hashes().sha256[..12.min(m.hashes().sha256.len())].to_string());

    let mut current_maps = maps_guard.clone();
    if source_id.is_some_and(|s| !s.trim().is_empty()) {
        let meta = resolve_incremental_source_meta(
            &incoming[0],
            rom_sha.as_deref(),
            source_id,
            source_name,
            source_format,
            authoritative,
        );
        current_maps = reconcile_maps_with_source(
            current_maps,
            incoming,
            meta,
            mem_guard.as_ref(),
            kivi_scanner::workspace_reconcile::ReconcileMode::MergeIncremental,
        )
        .maps;
    } else {
        let mut idx = 0usize;
        while idx < incoming.len() {
            let meta = resolve_incremental_source_meta(
                &incoming[idx],
                rom_sha.as_deref(),
                None,
                source_name,
                source_format,
                authoritative,
            );
            let mut batch = vec![incoming[idx].clone()];
            idx += 1;
            while idx < incoming.len() {
                let next_meta = resolve_incremental_source_meta(
                    &incoming[idx],
                    rom_sha.as_deref(),
                    None,
                    source_name,
                    source_format,
                    authoritative,
                );
                if next_meta.source_id != meta.source_id {
                    break;
                }
                batch.push(incoming[idx].clone());
                idx += 1;
            }
            current_maps = reconcile_maps_with_source(
                current_maps,
                batch,
                meta,
                mem_guard.as_ref(),
                kivi_scanner::workspace_reconcile::ReconcileMode::MergeIncremental,
            )
            .maps;
        }
    }

    if let Some(rom) = rom_slice {
        hydrate_maps_axes_from_rom(&mut current_maps, rom);
    }
    *maps_guard = current_maps.clone();
    if let Some(ref mut defs) = *xdf_defs_guard {
        merge_workspace_maps_into_definitions(defs, current_maps.clone());
    }
    state.bump_maps();
    Ok(current_maps)
}

pub fn hydrate_workspace_axes_inner(
    mut maps: Vec<MapDef>,
    state: &AppState,
) -> Result<Vec<MapDef>, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    if let Some(ref mem) = *mem_guard {
        hydrate_maps_axes_from_rom(&mut maps, mem.as_slice());
    }
    drop(mem_guard);
    Ok(maps)
}

