//! IPC handlers for Phase 2–4 native ECU engines:
//! fingerprinting, Denso SH descriptor scanning, DTC table/switch scanning,
//! 22+ OEM checksum engines, blind checksum sweep, XDF `<XDFCHECKSUM>`,
//! unified Seed/Key challenge solver, and motorcycle flash boundary checks.

use crate::flash_commands::{guard_physical_flash_against_simulator, FlashEngineState};
use super::window_io::{mutate_active_rom_with_undo, ScanProgressEvent};
use super::AppState;
use kivi_checksum::custom_plugin::{
    parse_custom_checksum_plugin, repair_custom_checksum_plugin,
    sample_custom_checksum_plugin_json, verify_custom_checksum_plugin, CustomChecksumReport,
};
use kivi_checksum::oem::bosch_edc17::{
    blind_checksum_sweep, repair_edc17_crc32c_owned, verify_edc17_crc32c_owned,
    OwnedTriCoreCrcBlockSpec,
};
use kivi_checksum::oem::registry::{
    auto_detect_oem_checksums, list_oem_algorithms, repair_oem_by_id, verify_oem_by_id,
};
use kivi_checksum::oem::{OemAlgorithmInfo, OemChecksumReport, SweepMatch};
use kivi_checksum::xdf_checksum::{
    parse_xdf_checksums, repair_xdf_checksums, verify_xdf_checksum, XdfChecksumResult,
    XdfChecksumSpec,
};
use kivi_flashing::ecu_capabilities::{build_ecu_capability_matrix, EcuCapabilityMatrix};
use kivi_flashing::moto_ecu_db::{
    check_moto_write_boundaries, list_moto_ecu_profiles, MotoEcuProfile,
};
use kivi_flashing::seed_key_registry::{
    algorithm_requires_rom, compute_oem_seed_key, list_seed_key_algorithms, SeedKeyEngineInfo,
    SeedKeyResult,
};
use kivi_protocol::ostrich::{
    validate_ostrich_baud, validate_ostrich_port, OstrichClient, OstrichError,
    OstrichTransferSummary, OstrichTransport, OstrichVerifyReport, OstrichVersion,
    SerialOstrichTransport, OSTRICH_DEFAULT_BAUD, OSTRICH_MAX_BANK,
};
use kivi_scanner::denso_descriptor_maps::{
    scan_denso_sh_descriptor_maps, DensoDescriptorMapHit,
};
use kivi_scanner::dtc_table_scan::{scan_dtc_tables, DtcTableCandidate};
use kivi_scanner::ecu_fingerprint::{identify_ecu_rom, EcuFingerprint};
use serde::{Deserialize, Serialize};
use tauri::State;

static OSTRICH_HARDWARE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Snapshots the active ROM buffer alongside its current revision and SHA-256 hash.
fn snapshot_active_rom_with_rev(state: &AppState) -> Result<(Vec<u8>, u64, String), String> {
    let guard = super::lock_or_err(&state.memory, "memory")?;
    let rev = state.revisions().rom_revision;
    let mem = guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    Ok((mem.as_slice().to_vec(), rev, mem.hashes().sha256.clone()))
}

/// Applies a validated ROM repair to active workspace memory (when `apply_to_loaded && data.is_none()`)
/// or computes the repaired bytes on a temporary clone without touching workspace memory.
fn apply_or_return_repaired<T, P>(
    apply_to_loaded: bool,
    data: Option<&[u8]>,
    state: &AppState,
    undo_label: &str,
    op: impl FnOnce(&[u8]) -> Result<(Vec<u8>, T), String>,
    build: impl FnOnce(T, Option<Vec<u8>>, Option<String>) -> P,
) -> Result<P, String> {
    if apply_to_loaded && data.is_none() {
        let (_repaired, hashes, _undo, report) =
            mutate_active_rom_with_undo(state, undo_label, op)?;
        return Ok(build(report, None, Some(hashes.sha256)));
    }
    let (repaired, report) = with_workspace_rom(data, state, op)?;
    Ok(build(report, Some(repaired), None))
}

/// Executes a read-only closure over either explicit bytes or the active workspace ROM without cloning.
fn with_workspace_rom<T>(
    data: Option<&[u8]>,
    state: &AppState,
    f: impl FnOnce(&[u8]) -> Result<T, String>,
) -> Result<T, String> {
    if let Some(bytes) = data {
        if bytes.is_empty() {
            return Err("ROM buffer cannot be empty".to_string());
        }
        return f(bytes);
    }
    let guard = super::lock_or_err(&state.memory, "memory")?;
    let mem = guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    f(mem.as_slice())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OemRepairPayload {
    pub report: OemChecksumReport,
    pub repaired_bytes: Option<Vec<u8>>,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct XdfRepairPayload {
    pub results: Vec<XdfChecksumResult>,
    pub repaired_bytes: Option<Vec<u8>>,
    pub sha256: Option<String>,
}

// ---------------------------------------------------------------------------
// Fingerprinting, Denso descriptors, and DTC scanner
// ---------------------------------------------------------------------------

pub fn fingerprint_ecu_rom_inner(
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<EcuFingerprint, String> {
    with_workspace_rom(data.as_deref(), state, |bytes| {
        let fp = identify_ecu_rom(bytes);
        let mcu = kivi_scanner::mcu_arch::detect_mcu_arch(bytes);
        let xref = kivi_scanner::code_xref::analyze_code_xrefs(bytes, &[]);
        Ok(kivi_scanner::map_classifier::reconcile_fingerprint_with_isa(
            fp,
            mcu.arch,
            Some(&xref),
            Some(bytes.len()),
        ))
    })
}

#[tauri::command]
pub fn fingerprint_ecu_rom(
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<EcuFingerprint, String> {
    fingerprint_ecu_rom_inner(data, &state)
}

pub fn scan_denso_sh_descriptors_inner(
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<Vec<DensoDescriptorMapHit>, String> {
    with_workspace_rom(data.as_deref(), state, |bytes| {
        Ok(scan_denso_sh_descriptor_maps(bytes))
    })
}

#[tauri::command]
pub fn scan_denso_sh_descriptors(
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<Vec<DensoDescriptorMapHit>, String> {
    scan_denso_sh_descriptors_inner(data, &state)
}

pub fn scan_dtc_tables_inner(
    min_entries: Option<usize>,
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<Vec<DtcTableCandidate>, String> {
    let min = min_entries.unwrap_or(6).max(2);
    with_workspace_rom(data.as_deref(), state, |bytes| Ok(scan_dtc_tables(bytes, min)))
}

#[tauri::command]
pub fn scan_dtc_tables_cmd(
    min_entries: Option<usize>,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<Vec<DtcTableCandidate>, String> {
    scan_dtc_tables_inner(min_entries, data, &state)
}

// ---------------------------------------------------------------------------
// OEM Checksums, Blind Checksum Sweep, and XDF Checksums
// ---------------------------------------------------------------------------

pub fn list_oem_checksum_engines_inner() -> Vec<OemAlgorithmInfo> {
    list_oem_algorithms()
}

#[tauri::command]
pub fn list_oem_checksum_engines() -> Vec<OemAlgorithmInfo> {
    list_oem_checksum_engines_inner()
}

pub fn auto_detect_oem_checksums_inner(
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<Vec<OemChecksumReport>, String> {
    with_workspace_rom(data.as_deref(), state, |bytes| Ok(auto_detect_oem_checksums(bytes)))
}

#[tauri::command]
pub fn auto_detect_oem_checksums_cmd(
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<Vec<OemChecksumReport>, String> {
    auto_detect_oem_checksums_inner(data, &state)
}

pub fn verify_oem_checksum_inner(
    algorithm_id: &str,
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<OemChecksumReport, String> {
    with_workspace_rom(data.as_deref(), state, |bytes| verify_oem_by_id(bytes, algorithm_id))
}

#[tauri::command]
pub fn verify_oem_checksum_cmd(
    algorithm_id: String,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<OemChecksumReport, String> {
    verify_oem_checksum_inner(&algorithm_id, data, &state)
}

pub fn repair_oem_checksum_inner(
    algorithm_id: &str,
    data: Option<Vec<u8>>,
    apply_to_loaded: bool,
    state: &AppState,
) -> Result<OemRepairPayload, String> {
    apply_or_return_repaired(
        apply_to_loaded,
        data.as_deref(),
        state,
        &format!("Repair OEM Checksum ({algorithm_id})"),
        |bytes| repair_oem_by_id(bytes, algorithm_id),
        |report, repaired_bytes, sha256| OemRepairPayload {
            report,
            repaired_bytes,
            sha256,
        },
    )
}

#[tauri::command]
pub fn repair_oem_checksum_cmd(
    algorithm_id: String,
    data: Option<Vec<u8>>,
    apply_to_loaded: Option<bool>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<OemRepairPayload, String> {
    let apply = apply_to_loaded.unwrap_or(true);
    if apply && data.is_none() {
        return super::window_io::with_expected_doc_guard(
            &state,
            expected_doc_id.as_deref(),
            || repair_oem_checksum_inner(&algorithm_id, None, true, &state),
        );
    }
    repair_oem_checksum_inner(&algorithm_id, data, apply, &state)
}

#[tauri::command]
pub fn verify_edc17_crc32c_cmd(
    specs: Vec<OwnedTriCoreCrcBlockSpec>,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<OemChecksumReport, String> {
    if specs.is_empty() {
        return Err("At least one EDC17 CRC-32C block spec is required".to_string());
    }
    with_workspace_rom(data.as_deref(), &state, |bytes| {
        Ok(verify_edc17_crc32c_owned(bytes, &specs))
    })
}

#[tauri::command]
pub fn repair_edc17_crc32c_cmd(
    specs: Vec<OwnedTriCoreCrcBlockSpec>,
    data: Option<Vec<u8>>,
    apply_to_loaded: Option<bool>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<OemRepairPayload, String> {
    if specs.is_empty() {
        return Err("At least one EDC17 CRC-32C block spec is required".to_string());
    }
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        apply_or_return_repaired(
            apply_to_loaded.unwrap_or(true),
            data.as_deref(),
            &state,
            "Repair EDC17 CRC-32C",
            |bytes| repair_edc17_crc32c_owned(bytes, &specs),
            |report, repaired_bytes, sha256| OemRepairPayload {
                report,
                repaired_bytes,
                sha256,
            },
        )
    })
}

pub fn sweep_blind_checksums_inner(
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<Vec<SweepMatch>, String> {
    with_workspace_rom(data.as_deref(), state, |bytes| Ok(blind_checksum_sweep(bytes)))
}

#[tauri::command]
pub fn sweep_blind_checksums_cmd(
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<Vec<SweepMatch>, String> {
    sweep_blind_checksums_inner(data, &state)
}

#[tauri::command]
pub async fn sweep_blind_checksums_stream(
    on_progress: tauri::ipc::Channel<ScanProgressEvent>,
    state: State<'_, AppState>,
) -> Result<Vec<SweepMatch>, String> {
    let (snapshot, start_rom_rev) = state.shared_rom_snapshot()?;
    let _ = on_progress.send(ScanProgressEvent {
        stage: "sweeping".to_string(),
        percent: 25,
        message: format!("Sweeping {} bytes across checksum polynomials", snapshot.len()),
    });
    let result = tauri::async_runtime::spawn_blocking(move || blind_checksum_sweep(&snapshot))
        .await
        .map_err(|e| format!("Checksum sweep worker failed: {e}"))?;
    let is_stale = state.revisions().rom_revision != start_rom_rev;
    let _ = on_progress.send(ScanProgressEvent {
        stage: if is_stale {
            "stale".to_string()
        } else {
            "complete".to_string()
        },
        percent: 100,
        message: if is_stale {
            format!(
                "ROM changed during sweep; {} matches belong to stale revision {}",
                result.len(),
                start_rom_rev
            )
        } else {
            format!("Sweep finished ({} candidate matches)", result.len())
        },
    });
    if is_stale {
        return Err(format!(
            "ROM changed during blind checksum sweep (started at revision {start_rom_rev}); re-run sweep"
        ));
    }
    Ok(result)
}

pub fn verify_xdf_checksums_inner(
    xml: &str,
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<Vec<XdfChecksumResult>, String> {
    let specs = parse_xdf_checksums(xml)?;
    with_workspace_rom(data.as_deref(), state, |bytes| {
        specs
            .iter()
            .map(|spec| verify_xdf_checksum(bytes, spec))
            .collect()
    })
}

#[tauri::command]
pub fn verify_xdf_checksums_cmd(
    xml: String,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<Vec<XdfChecksumResult>, String> {
    verify_xdf_checksums_inner(&xml, data, &state)
}

pub fn repair_xdf_checksums_inner(
    xml: &str,
    apply_to_loaded: bool,
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<XdfRepairPayload, String> {
    let specs = parse_xdf_checksums(xml)?;
    apply_or_return_repaired(
        apply_to_loaded,
        data.as_deref(),
        state,
        "Repair XDF Checksums",
        |bytes| repair_xdf_checksums(bytes, &specs),
        |results, repaired_bytes, sha256| XdfRepairPayload {
            results,
            repaired_bytes,
            sha256,
        },
    )
}

#[tauri::command]
pub fn repair_xdf_checksums_cmd(
    xml: String,
    apply_to_loaded: Option<bool>,
    data: Option<Vec<u8>>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<XdfRepairPayload, String> {
    let apply = apply_to_loaded.unwrap_or(true);
    if apply && data.is_none() {
        return super::window_io::with_expected_doc_guard(
            &state,
            expected_doc_id.as_deref(),
            || repair_xdf_checksums_inner(&xml, true, None, &state),
        );
    }
    repair_xdf_checksums_inner(&xml, apply, data, &state)
}

pub fn verify_xdf_checksum_specs_inner(
    specs: &[XdfChecksumSpec],
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<Vec<XdfChecksumResult>, String> {
    if specs.is_empty() {
        return Ok(Vec::new());
    }
    with_workspace_rom(data.as_deref(), state, |bytes| {
        specs
            .iter()
            .map(|spec| verify_xdf_checksum(bytes, spec))
            .collect()
    })
}

#[tauri::command]
pub fn verify_xdf_checksum_specs_cmd(
    specs: Vec<XdfChecksumSpec>,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<Vec<XdfChecksumResult>, String> {
    verify_xdf_checksum_specs_inner(&specs, data, &state)
}

pub fn repair_xdf_checksum_specs_inner(
    specs: &[XdfChecksumSpec],
    apply_to_loaded: bool,
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<XdfRepairPayload, String> {
    if specs.is_empty() {
        return Err("No XDF checksum definitions supplied".to_string());
    }
    apply_or_return_repaired(
        apply_to_loaded,
        data.as_deref(),
        state,
        "Repair XDF Checksums",
        |bytes| repair_xdf_checksums(bytes, specs),
        |results, repaired_bytes, sha256| XdfRepairPayload {
            results,
            repaired_bytes,
            sha256,
        },
    )
}

#[tauri::command]
pub fn repair_xdf_checksum_specs_cmd(
    specs: Vec<XdfChecksumSpec>,
    apply_to_loaded: Option<bool>,
    data: Option<Vec<u8>>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<XdfRepairPayload, String> {
    let apply = apply_to_loaded.unwrap_or(true);
    if apply && data.is_none() {
        return super::window_io::with_expected_doc_guard(
            &state,
            expected_doc_id.as_deref(),
            || repair_xdf_checksum_specs_inner(&specs, true, None, &state),
        );
    }
    repair_xdf_checksum_specs_inner(&specs, apply, data, &state)
}

pub fn inspect_xdf_patches_inner(
    patches: &[kivi_defs::model::PatchDef],
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<Vec<kivi_defs::patch::PatchStatus>, String> {
    if patches.is_empty() {
        return Ok(Vec::new());
    }
    with_workspace_rom(data.as_deref(), state, |bytes| {
        Ok(patches
            .iter()
            .map(|p| kivi_defs::patch::inspect_patch_status(bytes, p))
            .collect())
    })
}

#[tauri::command]
pub fn inspect_xdf_patches_cmd(
    patches: Vec<kivi_defs::model::PatchDef>,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<Vec<kivi_defs::patch::PatchStatus>, String> {
    inspect_xdf_patches_inner(&patches, data, &state)
}

// ---------------------------------------------------------------------------
// Unified OEM Seed/Key & Motorcycle ECU Flash Boundaries
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_seed_key_algorithms_cmd() -> Vec<SeedKeyEngineInfo> {
    list_seed_key_algorithms()
}

/// Solves a Seed/Key challenge on the Rust backend, reading active workspace ROM bytes
/// directly when `algorithm_id` requires ROM signatures (never raw bytes from the UI).
pub fn compute_oem_seed_key_inner(
    algorithm_id: &str,
    seed_hex: &str,
    algo_index: u16,
    extra_hex: Option<&str>,
    expected_doc_id: Option<&str>,
    expected_rom_revision: Option<u64>,
    state: &AppState,
) -> Result<SeedKeyResult, String> {
    let algo_id = algorithm_id.trim();
    if !algorithm_requires_rom(algo_id) {
        return compute_oem_seed_key(algo_id, seed_hex, algo_index, extra_hex, None);
    }

    // Acquire documents before memory to match canonical workspace lock order.
    let docs_guard = super::lock_or_err(&state.documents, "documents")?;
    let mem_guard = super::lock_or_err(&state.memory, "memory")?;

    if let Some(expected_doc) = expected_doc_id.map(str::trim).filter(|s| !s.is_empty()) {
        if docs_guard.active_id.as_deref() != Some(expected_doc) {
            return Err(format!(
                "Active ROM document changed (expected '{expected_doc}', current {:?}); retry against the active ROM",
                docs_guard.active_id
            ));
        }
    }
    if let Some(expected_rev) = expected_rom_revision {
        let current_rev = state.revisions().rom_revision;
        if current_rev != expected_rev {
            return Err(format!(
                "Loaded ROM revision changed (expected {expected_rev}, current {current_rev}); retry against the current ROM"
            ));
        }
    }

    let mem = mem_guard
        .as_ref()
        .ok_or_else(|| format!("Algorithm '{algo_id}' requires a loaded workspace ROM binary"))?;
    let rom = mem.as_slice();
    if rom.is_empty() {
        return Err(format!("Loaded workspace ROM binary is empty for '{algo_id}'"));
    }

    compute_oem_seed_key(algo_id, seed_hex, algo_index, extra_hex, Some(rom))
}

#[tauri::command]
pub fn compute_oem_seed_key_cmd(
    algorithm_id: String,
    seed_hex: String,
    algo_index: u16,
    extra_hex: Option<String>,
    expected_doc_id: Option<String>,
    expected_rom_revision: Option<u64>,
    state: State<'_, AppState>,
) -> Result<SeedKeyResult, String> {
    compute_oem_seed_key_inner(
        &algorithm_id,
        &seed_hex,
        algo_index,
        extra_hex.as_deref(),
        expected_doc_id.as_deref(),
        expected_rom_revision,
        &state,
    )
}

#[tauri::command]
pub fn list_moto_ecu_profiles_cmd(query: Option<String>) -> Vec<MotoEcuProfile> {
    let profiles = list_moto_ecu_profiles();
    let Some(q) = query.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()) else {
        return profiles;
    };
    profiles
        .into_iter()
        .filter(|p| {
            p.id.to_ascii_lowercase().contains(&q)
                || p.make.to_ascii_lowercase().contains(&q)
                || p.model.to_ascii_lowercase().contains(&q)
                || p.part_number.to_ascii_lowercase().contains(&q)
                || p.mcu.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

#[tauri::command]
pub fn check_moto_write_boundaries_cmd(
    profile_id: String,
    write_start: u32,
    write_len: usize,
) -> Result<(), String> {
    check_moto_write_boundaries(&profile_id, write_start, write_len)
}

#[tauri::command]
pub fn get_ecu_capability_matrix_cmd() -> EcuCapabilityMatrix {
    build_ecu_capability_matrix()
}

// ---------------------------------------------------------------------------
// Declarative JSON custom checksum plugins
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn sample_custom_checksum_plugin_cmd() -> String {
    sample_custom_checksum_plugin_json()
}

pub fn verify_custom_checksum_plugin_inner(
    plugin_json: &str,
    data: Option<&[u8]>,
    state: &AppState,
) -> Result<CustomChecksumReport, String> {
    let plugin = parse_custom_checksum_plugin(plugin_json)?;
    with_workspace_rom(data, state, |bytes| verify_custom_checksum_plugin(bytes, &plugin))
}

#[tauri::command]
pub fn verify_custom_checksum_plugin_cmd(
    plugin_json: String,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<CustomChecksumReport, String> {
    verify_custom_checksum_plugin_inner(&plugin_json, data.as_deref(), &state)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomChecksumRepairPayload {
    pub report: CustomChecksumReport,
    pub repaired_bytes: Option<Vec<u8>>,
    pub sha256: Option<String>,
}

pub fn repair_custom_checksum_plugin_inner(
    plugin_json: &str,
    apply_to_loaded: bool,
    data: Option<Vec<u8>>,
    state: &AppState,
) -> Result<CustomChecksumRepairPayload, String> {
    let plugin = parse_custom_checksum_plugin(plugin_json)?;
    apply_or_return_repaired(
        apply_to_loaded,
        data.as_deref(),
        state,
        &format!("Repair Custom Checksum ({})", plugin.id),
        |bytes| {
            let mut working = bytes.to_vec();
            let report = repair_custom_checksum_plugin(&mut working, &plugin)?;
            if !report.all_valid {
                return Err(format!(
                    "Custom plugin '{}' verification remained invalid after repair",
                    plugin.name
                ));
            }
            Ok((working, report))
        },
        |report, repaired_bytes, sha256| CustomChecksumRepairPayload {
            report,
            repaired_bytes,
            sha256,
        },
    )
}

#[tauri::command]
pub fn repair_custom_checksum_plugin_workspace_cmd(
    plugin_json: String,
    apply_to_loaded: Option<bool>,
    data: Option<Vec<u8>>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<CustomChecksumRepairPayload, String> {
    super::window_io::with_expected_doc_guard(&state, expected_doc_id.as_deref(), || {
        repair_custom_checksum_plugin_inner(
            &plugin_json,
            apply_to_loaded.unwrap_or(true),
            data,
            &state,
        )
    })
}

// ---------------------------------------------------------------------------
// Ostrich 2.0 Real-Time EPROM Emulator
// ---------------------------------------------------------------------------

pub fn validate_ostrich_connection_params(
    port: &str,
    baud_rate: Option<u32>,
) -> Result<(&str, u32), String> {
    let valid_port = validate_ostrich_port(port).map_err(|e| e.to_string())?;
    let valid_baud =
        validate_ostrich_baud(baud_rate.unwrap_or(OSTRICH_DEFAULT_BAUD)).map_err(|e| e.to_string())?;
    Ok((valid_port, valid_baud))
}

fn validate_ostrich_sram_window(bank: u8, start_addr: u16, len: usize) -> Result<(), String> {
    if len == 0 {
        return Err(OstrichError::EmptyPayload.to_string());
    }
    if bank > OSTRICH_MAX_BANK {
        return Err(OstrichError::InvalidBank(bank).to_string());
    }
    let end = (start_addr as usize)
        .checked_add(len)
        .ok_or_else(|| OstrichError::AddressOverflow {
            start: start_addr,
            len,
        }.to_string())?;
    if end > 0x1_0000 {
        return Err(
            OstrichError::AddressOverflow {
                start: start_addr,
                len,
            }
            .to_string(),
        );
    }
    Ok(())
}

pub async fn ostrich_probe_with_transport<T: OstrichTransport>(
    transport: T,
) -> Result<OstrichVersion, String> {
    let mut client = OstrichClient::new(transport);
    client.probe().await.map_err(|e| e.to_string())
}

pub async fn ostrich_write_range_with_transport<T: OstrichTransport>(
    transport: T,
    bank: u8,
    start_addr: u16,
    bytes: &[u8],
) -> Result<OstrichTransferSummary, String> {
    validate_ostrich_sram_window(bank, start_addr, bytes.len())?;
    let mut client = OstrichClient::new(transport);
    client
        .write_range(bank, start_addr, bytes)
        .await
        .map_err(|e| e.to_string())
}

pub async fn ostrich_verify_range_with_transport<T: OstrichTransport>(
    transport: T,
    bank: u8,
    start_addr: u16,
    expected: &[u8],
) -> Result<OstrichVerifyReport, String> {
    validate_ostrich_sram_window(bank, start_addr, expected.len())?;
    let mut client = OstrichClient::new(transport);
    client
        .verify_range(bank, start_addr, expected)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ostrich_probe_cmd(
    port: String,
    baud_rate: Option<u32>,
) -> Result<OstrichVersion, String> {
    let _hw_guard = OSTRICH_HARDWARE_LOCK.lock().await;
    let (valid_port, valid_baud) = validate_ostrich_connection_params(&port, baud_rate)?;
    let transport = SerialOstrichTransport::open(valid_port, valid_baud).map_err(|e| e.to_string())?;
    ostrich_probe_with_transport(transport).await
}

fn guard_ostrich_write_operation(
    flash_state: &FlashEngineState,
    app_state: &AppState,
) -> Result<(), String> {
    guard_physical_flash_against_simulator(app_state)?;
    if flash_state.is_flash_in_progress() {
        return Err(
            "Cannot write to Ostrich 2.0 while an ECU flash operation is in progress.".to_string(),
        );
    }
    if !flash_state.is_experimental_write_unlocked() {
        return Err(
            "Live hardware write is locked by default while targets are ExperimentalUntested. Enable 'Bench / Expert Write Unlock' before writing Ostrich 2.0 SRAM."
                .to_string(),
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn ostrich_write_range_cmd(
    port: String,
    bank: u8,
    start_addr: u16,
    bytes: Vec<u8>,
    baud_rate: Option<u32>,
    flash_state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<OstrichTransferSummary, String> {
    guard_ostrich_write_operation(&flash_state, &app_state)?;
    let _hw_guard = OSTRICH_HARDWARE_LOCK.lock().await;
    let (valid_port, valid_baud) = validate_ostrich_connection_params(&port, baud_rate)?;
    validate_ostrich_sram_window(bank, start_addr, bytes.len())?;
    let transport = SerialOstrichTransport::open(valid_port, valid_baud).map_err(|e| e.to_string())?;
    ostrich_write_range_with_transport(transport, bank, start_addr, &bytes).await
}

#[tauri::command]
pub async fn ostrich_upload_active_rom_cmd(
    port: String,
    bank: u8,
    base_addr: Option<u16>,
    baud_rate: Option<u32>,
    expected_doc_id: Option<String>,
    state: State<'_, AppState>,
    flash_state: State<'_, FlashEngineState>,
) -> Result<OstrichTransferSummary, String> {
    guard_ostrich_write_operation(&flash_state, &state)?;
    let _hw_guard = OSTRICH_HARDWARE_LOCK.lock().await;
    let (valid_port, valid_baud) = validate_ostrich_connection_params(&port, baud_rate)?;
    let start_addr = base_addr.unwrap_or(0);
    let (rom_bytes, pre_rev, pre_sha) = super::window_io::with_expected_doc_guard(
        &state,
        expected_doc_id.as_deref(),
        || snapshot_active_rom_with_rev(&state),
    )?;
    validate_ostrich_sram_window(bank, start_addr, rom_bytes.len())?;
    let transport = SerialOstrichTransport::open(valid_port, valid_baud).map_err(|e| e.to_string())?;
    let summary = ostrich_write_range_with_transport(transport, bank, start_addr, &rom_bytes).await?;
    let (_, post_rev, post_sha) = snapshot_active_rom_with_rev(&state)?;
    if post_rev != pre_rev || post_sha != pre_sha {
        return Err(format!(
            "Active workspace ROM changed during Ostrich upload (started rev {pre_rev}, now rev {post_rev}); re-upload current ROM"
        ));
    }
    Ok(summary)
}

#[tauri::command]
pub async fn ostrich_verify_active_rom_cmd(
    port: String,
    bank: u8,
    base_addr: Option<u16>,
    baud_rate: Option<u32>,
    state: State<'_, AppState>,
) -> Result<OstrichVerifyReport, String> {
    let _hw_guard = OSTRICH_HARDWARE_LOCK.lock().await;
    let (valid_port, valid_baud) = validate_ostrich_connection_params(&port, baud_rate)?;
    let start_addr = base_addr.unwrap_or(0);
    let (rom_bytes, pre_rev, pre_sha) = snapshot_active_rom_with_rev(&state)?;
    validate_ostrich_sram_window(bank, start_addr, rom_bytes.len())?;
    let transport = SerialOstrichTransport::open(valid_port, valid_baud).map_err(|e| e.to_string())?;
    let report = ostrich_verify_range_with_transport(transport, bank, start_addr, &rom_bytes).await?;
    let (_, post_rev, post_sha) = snapshot_active_rom_with_rev(&state)?;
    if post_rev != pre_rev || post_sha != pre_sha {
        return Err(format!(
            "Active workspace ROM changed during Ostrich verify (started rev {pre_rev}, now rev {post_rev}); re-verify current ROM"
        ));
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// ISO 3779 VIN Decoder
// ---------------------------------------------------------------------------

pub fn decode_vin_inner(vin: &str) -> Result<kivi_flashing::vid_block::VinDecodeInfo, String> {
    kivi_flashing::vid_block::decode_iso3779_vin(vin).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn decode_vin_cmd(vin: String) -> Result<kivi_flashing::vid_block::VinDecodeInfo, String> {
    decode_vin_inner(&vin)
}

// ---------------------------------------------------------------------------
// Identity <-> MCU Architecture <-> Checksum Coherence Evaluation
// ---------------------------------------------------------------------------

pub fn check_ecu_coherence_inner(
    data: Option<&[u8]>,
    state: &AppState,
) -> Result<kivi_scanner::coherence::CoherenceReport, String> {
    with_workspace_rom(data, state, |bytes| {
        let raw_identity = kivi_scanner::ecu_fingerprint::identify_ecu_rom(bytes);
        let arch = kivi_scanner::mcu_arch::detect_mcu_arch(bytes);
        let xref = kivi_scanner::code_xref::analyze_code_xrefs(bytes, &[]);
        let identity = kivi_scanner::map_classifier::reconcile_fingerprint_with_isa(
            raw_identity,
            arch.arch,
            Some(&xref),
            Some(bytes.len()),
        );
        let checksum_obs: Vec<kivi_scanner::coherence::CoherenceChecksumObservation> =
            auto_detect_oem_checksums(bytes)
                .into_iter()
                .map(|r| kivi_scanner::coherence::CoherenceChecksumObservation {
                    detector: r.algorithm_id,
                    family_hint: r.family,
                    verified: r.all_ok,
                })
                .collect();
        Ok(kivi_scanner::coherence::evaluate_coherence_with_xref(
            &identity,
            &arch,
            &checksum_obs,
            Some(&xref),
        ))
    })
}

#[tauri::command]
pub fn check_ecu_coherence_cmd(
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<kivi_scanner::coherence::CoherenceReport, String> {
    check_ecu_coherence_inner(data.as_deref(), &state)
}

pub fn verify_bin_eof_crc32_inner(
    little_endian: bool,
    data: Option<&[u8]>,
    state: &AppState,
) -> Result<kivi_checksum::primitives::BinEofCrc32Report, String> {
    with_workspace_rom(data, state, |bytes| {
        kivi_checksum::primitives::verify_bin_eof_crc32(bytes, little_endian)
    })
}

#[tauri::command]
pub fn verify_bin_eof_crc32_cmd(
    little_endian: Option<bool>,
    data: Option<Vec<u8>>,
    state: State<'_, AppState>,
) -> Result<kivi_checksum::primitives::BinEofCrc32Report, String> {
    verify_bin_eof_crc32_inner(little_endian.unwrap_or(true), data.as_deref(), &state)
}

pub fn parse_onboard_flash_log_inner(
    raw_bytes: &[u8],
) -> Result<Vec<kivi_telemetry::onboard_logger::OnboardLogSession>, String> {
    kivi_telemetry::onboard_logger::OnboardFlashLogParser::parse_flash_dump(raw_bytes)
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct XcpFrameBundle {
    pub connect: Vec<u8>,
    pub set_mta: Vec<u8>,
    pub short_upload: Vec<u8>,
    pub download: Option<Vec<u8>>,
}

pub fn build_xcp_session_frames_inner(
    address: u32,
    address_extension: u8,
    read_len: u8,
    write_data: Option<&[u8]>,
    little_endian: bool,
) -> Result<XcpFrameBundle, String> {
    let session = kivi_telemetry::xcp::XcpSession {
        is_little_endian: little_endian,
        ..Default::default()
    };
    let download = match write_data {
        Some(bytes) if !bytes.is_empty() => Some(
            session
                .build_download_cmd(bytes)
                .map_err(|e| e.to_string())?,
        ),
        _ => None,
    };
    Ok(XcpFrameBundle {
        connect: session.build_connect_cmd(),
        set_mta: session.build_set_mta_cmd(address, address_extension),
        short_upload: session.build_short_upload_cmd(read_len, address, address_extension),
        download,
    })
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LiveEmulatorTraceReport {
    pub read_bytes: Vec<u8>,
    pub hit_counts: std::collections::BTreeMap<u32, u32>,
    pub afterglow_by_addr: std::collections::BTreeMap<u32, f64>,
}

pub fn inspect_live_emulator_trace_inner(
    reads: &[u32],
    timestamps_ms: &[u64],
    afterglow_ms: u64,
    state: &AppState,
) -> Result<LiveEmulatorTraceReport, String> {
    let (orig_bytes, mod_bytes) = {
        let mem_guard = super::lock_or_err(&state.memory, "memory")?;
        let orig_guard = super::lock_or_err(&state.original_memory, "original_memory")?;
        let cur = mem_guard
            .as_ref()
            .ok_or_else(|| "No binary loaded".to_string())?
            .as_slice()
            .to_vec();
        let orig = orig_guard
            .as_ref()
            .map(|m| m.as_slice().to_vec())
            .unwrap_or_else(|| cur.clone());
        (orig, cur)
    };

    let mut emu = kivi_telemetry::live_emulator::LiveEmulator::new(orig_bytes, mod_bytes);
    emu.afterglow_duration_ms = afterglow_ms.max(1);
    emu.active_bank = kivi_telemetry::live_emulator::ActiveEmulationBank::BankModified;

    let mut read_bytes = Vec::with_capacity(reads.len());
    let mut latest_ts = 0u64;
    for (idx, &addr) in reads.iter().enumerate() {
        let ts = timestamps_ms.get(idx).copied().unwrap_or(latest_ts);
        latest_ts = latest_ts.max(ts);
        if let Some(b) = emu.ecu_read_byte(addr, ts) {
            read_bytes.push(b);
        }
    }

    let mut hit_counts = std::collections::BTreeMap::new();
    let mut afterglow_by_addr = std::collections::BTreeMap::new();
    for (&addr, entry) in &emu.address_hits {
        hit_counts.insert(addr, entry.hit_count);
        afterglow_by_addr.insert(addr, emu.get_afterglow_intensity(addr, latest_ts));
    }

    Ok(LiveEmulatorTraceReport {
        read_bytes,
        hit_counts,
        afterglow_by_addr,
    })
}

pub fn list_flash_modules_catalog_inner(
    query: Option<&str>,
) -> Vec<kivi_flashing::module_registry::FlashModuleDescriptor> {
    let reg = kivi_flashing::module_registry::UnifiedFlashModuleRegistry::new_standard_catalog();
    match query.map(str::trim).filter(|q| !q.is_empty()) {
        Some(q) => reg.search_modules(q).into_iter().cloned().collect(),
        None => reg.list_modules().to_vec(),
    }
}

#[cfg(test)]
mod vin_cmd_tests {
    use super::{check_ecu_coherence_inner, decode_vin_inner};

    #[test]
    fn decodes_valid_iso3779_vin_and_rejects_malformed_vin() {
        let info = decode_vin_inner("1FA6P8CF2H5200001").expect("valid Mustang VIN");
        assert_eq!(info.wmi, "1FA");
        assert_eq!(info.manufacturer, "Ford");
        assert!(info.check_digit_valid);

        assert!(decode_vin_inner("BAD_VIN_123").is_err());
    }

    #[test]
    fn evaluates_rom_coherence_status_for_synthetic_denso_sh() {
        let mut rom = vec![0xFFu8; 4096];
        rom[0..4].copy_from_slice(&0x0000_0200u32.to_be_bytes());
        rom[4..8].copy_from_slice(&0xFFFF_F000u32.to_be_bytes());
        for k in 0..24 {
            let off = 0x200 + k * 16;
            rom[off..off + 2].copy_from_slice(&0x4F22u16.to_be_bytes());
            rom[off + 6..off + 8].copy_from_slice(&0x000Bu16.to_be_bytes());
            rom[off + 8..off + 10].copy_from_slice(&0x0009u16.to_be_bytes());
        }
        rom[0x80..0x8B].copy_from_slice(b"275800-8812");
        let state = crate::AppState::default();
        let report = check_ecu_coherence_inner(Some(&rom), &state).expect("coherence");
        assert_eq!(
            report.detected_arch,
            kivi_scanner::mcu_arch::McuArch::SuperH
        );
        assert_eq!(
            report.expected_arch,
            Some(kivi_scanner::mcu_arch::McuArch::SuperH)
        );
    }

    #[test]
    fn stale_project_label_cannot_override_reconciled_conflict_or_unknown_identity() {
        let mut unknown_rom = vec![0xA5u8; 64 * 1024];
        let tag = b"NO_KNOWN_ECU!";
        unknown_rom[0x40..0x40 + tag.len()].copy_from_slice(tag);
        let state = crate::AppState::default();
        {
            let mem = kivi_core::ingest::ingest_binary(&unknown_rom).expect("ingest");
            let orig = kivi_core::ingest::ingest_binary(&unknown_rom).expect("orig");
            *state.memory.lock().expect("memory") = Some(mem);
            *state.original_memory.lock().expect("original_memory") = Some(orig);
        }
        let exported = crate::commands::project::export_kiviproj_bundle_inner(
            Some("fake_ME9_0261207_project.bin"),
            Vec::new(),
            &state,
        )
        .expect("export .kiviproj");

        let reloaded = crate::AppState::default();
        let outcome = crate::commands::project::import_kiviproj_bundle_inner(&exported, &reloaded)
            .expect("import .kiviproj");
        assert_eq!(
            outcome.session.documents[0].label,
            "fake_ME9_0261207_project.bin"
        );

        let fp = super::fingerprint_ecu_rom_inner(None, &reloaded).expect("fingerprint");
        assert_eq!(
            fp.identity_status,
            kivi_scanner::ecu_fingerprint::EcuIdentityStatus::Unknown,
            "stale project label must never upgrade unknown ROM bytes to ME9"
        );
        let coh = check_ecu_coherence_inner(None, &reloaded).expect("coherence");
        assert_eq!(
            coh.status,
            kivi_scanner::coherence::CoherenceStatus::Gap,
            "unknown ROM must remain Gap even when project label names ME9"
        );
    }
}
