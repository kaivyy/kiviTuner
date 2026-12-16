use super::state::{journal_stage_label, now_epoch_secs, FlashEngineState, FlashInProgressGuard};
use super::types::{
    DumpAuditReport, DumpResultPayload, FlashAuditReport, FlashExtendedPolicy,
    FlashRecoveryStatusPayload, FlashResultPayload, RecoveryJournalSnapshot, UdsDumpPayload,
};
use crate::commands::{lock_or_err, AppState};
use crate::flash_stream::PreparedFlashPhase;
use kivi_checksum::oem::registry::{
    are_reports_co_layered, auto_detect_oem_checksums, reconcile_oem_reports, repair_oem_by_id,
    verify_oem_by_id,
};
use kivi_checksum::ChecksumCoverage;
use kivi_core::bin_export::validate_dumped_bin_integrity;
use kivi_core::hash::compute_hashes;
use kivi_core::sector::plan_differential_flash;
use kivi_flashing::device::{Device, DeviceError};
use kivi_flashing::flash_engine::{
    dump_ecu_with_progress as engine_dump_ecu_with_progress,
    flash_ecu_with_options_and_progress, FlashExecutionOptions, FlashPlan, FlashTransferStage,
};
use kivi_flashing::flash_safety::{
    check_bootloader_write_boundaries, check_checksum_attestation, check_flash_safety,
    check_vin_match, check_voltage_policy, compute_image_fnv1a64, ChecksumAttestation,
    FlashSafetyPolicy, FlashTarget, VoltagePolicy,
};
use kivi_flashing::flight_recorder::BusFrameRecord;
use kivi_flashing::moto_ecu_db::check_moto_write_boundaries;
use kivi_flashing::quick_diag::read_ecu_identity_for_can_id;
use kivi_flashing::recovery_journal::{JournalStage, RecoveryJournalManager};
use kivi_flashing::seed_key_registry::is_seed_key_verified_for_live;
use kivi_flashing::uds_dump::{dump_via_uds23_with_progress, UdsDumpOptions};

fn record_verified_dump_backup(
    s: &mut super::state::FlashSessionState,
    state: &FlashEngineState,
    is_mock: bool,
    base_address: u32,
    vault_prefix: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let integrity_checked = bytes.len() >= 1024;
    if integrity_checked {
        validate_dumped_bin_integrity(bytes)
            .map_err(|e| format!("Dump integrity check failed: {e}"))?;
    } else if !is_mock && !bytes.is_empty() && bytes.iter().all(|&b| b == 0xFF) {
        return Err("Dump integrity check failed: short live ECU readout is entirely 0xFF (blank/unread)".to_string());
    } else if !is_mock && !bytes.is_empty() && bytes.iter().all(|&b| b == 0x00) {
        return Err("Dump integrity check failed: short live ECU readout is entirely 0x00 (locked/zero)".to_string());
    }

    if !is_mock {
        if let Some(vault_dir) = state.backup_vault_dir() {
            let _ = RecoveryJournalManager::save_unique_backup_to_vault(
                &vault_dir,
                &format!("{vault_prefix}_0x{base_address:06X}"),
                bytes,
            );
        }
    }

    let hashes = compute_hashes(bytes);
    let reports = auto_detect_oem_checksums(bytes);
    let detected_checksum_families: Vec<String> =
        reports.iter().map(|r| r.algorithm_id.clone()).collect();
    let all_checksums_valid = !reports.is_empty() && reports.iter().all(|r| r.all_ok);

    s.stock_backup_bytes = Some(bytes.to_vec());
    s.stock_backup_sha256 = Some(hashes.sha256.clone());
    s.last_flashed_bytes = Some(bytes.to_vec());
    s.last_dump_audit = Some(DumpAuditReport {
        sha256: hashes.sha256,
        integrity_checked,
        detected_checksum_families,
        all_checksums_valid,
    });

    s.safety.has_stock_backup = true;
    s.safety.base_address = base_address;
    s.safety.expected_rom_size = Some(bytes.len());
    Ok(())
}

/// Read `[address, address + length)` from the ECU while streaming per-block progress.
pub fn dump_ecu_inner_with_progress<F>(
    address: u32,
    length: usize,
    block_size: usize,
    state: &FlashEngineState,
    on_progress: F,
) -> Result<DumpResultPayload, String>
where
    F: FnMut(usize, usize, usize),
{
    if length == 0 || block_size == 0 || length > kivi_core::ingest::MAX_BINARY_SIZE {
        return Err(format!(
            "invalid dump options: length must be 1..={} bytes and block size positive",
            kivi_core::ingest::MAX_BINARY_SIZE
        ));
    }
    let mut s = lock_or_err(&state.session, "flash_session")?;
    let (outcome, is_mock) = {
        let bench = s.bench.as_mut().ok_or("No flash device attached")?;
        let is_mock = bench.device.is_mock();
        let result = engine_dump_ecu_with_progress(
            &mut *bench.device,
            &mut *bench.session,
            address,
            length,
            block_size,
            on_progress,
        );
        s.cleanup_count = bench.session.cleanup_count();
        (result.map_err(|e| e.to_string())?, is_mock)
    };

    record_verified_dump_backup(
        &mut s,
        state,
        is_mock,
        outcome.base_address,
        "stock_dump",
        &outcome.bytes,
    )?;

    Ok(DumpResultPayload {
        base_address: outcome.base_address,
        bytes: outcome.bytes,
        blocks_read: outcome.blocks_read,
    })
}

/// Read `[address, address + length)` from the ECU using the attached session.
pub fn dump_ecu_inner(
    address: u32,
    length: usize,
    block_size: usize,
    state: &FlashEngineState,
) -> Result<DumpResultPayload, String> {
    dump_ecu_inner_with_progress(address, length, block_size, state, |_, _, _| {})
}

/// Read `[address, address + length)` via ISO 14229 UDS service `0x23` with per-block progress.
pub fn dump_ecu_uds23_inner_with_progress<F>(
    address: u32,
    length: usize,
    block_size: usize,
    state: &FlashEngineState,
    on_progress: F,
) -> Result<UdsDumpPayload, String>
where
    F: FnMut(usize, usize, usize, usize),
{
    if length == 0 || block_size == 0 || length > kivi_core::ingest::MAX_BINARY_SIZE {
        return Err(format!(
            "invalid dump options: length must be 1..={} bytes and block size positive",
            kivi_core::ingest::MAX_BINARY_SIZE
        ));
    }
    let mut s = lock_or_err(&state.session, "flash_session")?;
    let tx_can_id = s.effective_tx_can_id();
    let rx_can_id = s.configured_rx_can_id;
    let (out, is_mock) = {
        let bench = s.bench.as_mut().ok_or("No flash device attached")?;
        let is_mock = bench.device.is_mock();
        let proto = bench
            .device
            .connected_protocol()
            .unwrap_or(kivi_flashing::j2534_types::ProtocolId::Iso15765);
        let mut opts = UdsDumpOptions::new(address, length, block_size).with_tx_can_id(tx_can_id);
        opts.protocol = proto;
        if let Some(rx) = rx_can_id {
            opts = opts.with_rx_can_id(rx);
        }
        let out = dump_via_uds23_with_progress(&mut *bench.device, &opts, on_progress)
            .map_err(|e| e.to_string())?;
        (out, is_mock)
    };

    record_verified_dump_backup(
        &mut s,
        state,
        is_mock,
        out.base_address,
        "stock_uds23",
        &out.bytes,
    )?;

    Ok(UdsDumpPayload {
        base_address: out.base_address,
        bytes: out.bytes,
        blocks_read: out.blocks_read,
        pending_retries: out.pending_retries,
    })
}

/// Read `[address, address + length)` via ISO 14229 UDS service `0x23`.
pub fn dump_ecu_uds23_inner(
    address: u32,
    length: usize,
    block_size: usize,
    state: &FlashEngineState,
) -> Result<UdsDumpPayload, String> {
    dump_ecu_uds23_inner_with_progress(address, length, block_size, state, |_, _, _, _| {})
}

fn read_safe_voltage_mv(device: &mut (dyn Device + Send)) -> Result<Option<u32>, String> {
    match device.read_voltage_millivolts() {
        Ok(mv) => {
            if mv < 12_000 {
                return Err(format!(
                    "Battery voltage too low for safe flashing: {:.2}V (minimum 12.00V)",
                    mv as f64 / 1000.0
                ));
            }
            if mv > 15_000 {
                return Err(format!(
                    "Battery voltage too high for safe flashing: {:.2}V (maximum 15.00V)",
                    mv as f64 / 1000.0
                ));
            }
            Ok(Some(mv))
        }
        Err(DeviceError::Unsupported(_)) => Ok(None),
        Err(DeviceError::NotOpen) if device.is_mock() => Ok(None),
        Err(e) => Err(format!("Battery voltage read failed: {e}")),
    }
}

fn verify_and_prepare_checksums(
    image: &[u8],
    checksum_correction_enabled: bool,
    preferred_families: Option<&[String]>,
) -> Result<(Vec<u8>, Vec<String>, bool, bool), String> {
    let current = image.to_vec();
    let mut reports = reconcile_oem_reports(auto_detect_oem_checksums(&current));
    if reports.is_empty() {
        return Ok((current, Vec::new(), false, false));
    }

    if reports.len() > 1 {
        if let Some(pref) = preferred_families.filter(|p| !p.is_empty()) {
            let filtered: Vec<_> = reports
                .iter()
                .filter(|r| pref.contains(&r.algorithm_id))
                .cloned()
                .collect();
            if !filtered.is_empty() {
                reports = filtered;
            }
        }
    }
    if reports.len() > 1 && reports.iter().any(|r| !r.all_ok) && !are_reports_co_layered(&reports) {
        let ids: Vec<&str> = reports.iter().map(|r| r.algorithm_id.as_str()).collect();
        return Err(format!(
            "Ambiguous multi-family OEM checksum match [{}]; refusing blind auto-repair without explicit algorithm selection",
            ids.join(", ")
        ));
    }

    let mut families: Vec<String> = reports.iter().map(|r| r.algorithm_id.clone()).collect();
    // Order additive/co-layered families so inner page sums (e.g. bosch_multipoint) settle before outer layers.
    families.sort_by_key(|id| usize::from(id != "bosch_multipoint"));

    if reports.iter().all(|r| r.all_ok) {
        return Ok((current, families, false, true));
    }
    if !checksum_correction_enabled {
        let invalid_ids: Vec<&str> = reports
            .iter()
            .filter(|r| !r.all_ok)
            .map(|r| r.algorithm_id.as_str())
            .collect();
        return Err(format!(
            "Pre-flash checksum verification failed for [{}] and checksum correction is disabled",
            invalid_ids.join(", ")
        ));
    }

    let mut prepared = current;
    let max_passes = if families.len() > 1 { 2 } else { 1 };
    for _pass in 0..max_passes {
        let mut repaired_any = false;
        for id in &families {
            let cur_status = verify_oem_by_id(&prepared, id)
                .map_err(|e| format!("Pre-flash checksum verification failed for '{id}': {e}"))?;
            if cur_status.all_ok {
                continue;
            }
            let (repaired, after) = repair_oem_by_id(&prepared, id)
                .map_err(|e| format!("Pre-flash checksum repair failed for '{id}': {e}"))?;
            if !after.all_ok {
                return Err(format!(
                    "Pre-flash checksum repair verification remained invalid for '{id}'"
                ));
            }
            prepared = repaired;
            repaired_any = true;
        }
        if !repaired_any {
            break;
        }
    }

    for id in &families {
        let recheck = verify_oem_by_id(&prepared, id)
            .map_err(|e| format!("Pre-flash checksum re-verification error for '{id}': {e}"))?;
        if !recheck.all_ok {
            return Err(format!(
                "Pre-flash checksum re-verification failed for '{id}' after repairing sibling zones"
            ));
        }
    }

    Ok((prepared, families, true, true))
}

fn validate_flash_preconditions(
    s: &super::state::FlashSessionState,
    state: &FlashEngineState,
    address: u32,
    image: &[u8],
    block_size: usize,
) -> Result<FlashTarget, String> {
    if image.is_empty() {
        return Err("the flash image is empty".to_string());
    }
    if block_size == 0 {
        return Err("flash block size must be positive".to_string());
    }
    let bench = s.bench.as_ref().ok_or("No flash device attached")?;
    if !bench.device.supports_flashing() {
        return Err(format!(
            "Attached transport '{}' is read/diagnostic-only (cannot sustain ECU ROM flashing).",
            bench.device.info().name
        ));
    }
    if !bench.device.is_mock() {
        if !state.is_experimental_write_unlocked() {
            return Err(
                "Live hardware write is locked by default while targets are ExperimentalUntested. Enable 'Bench / Expert Write Unlock' after confirming power supply, checksums, and stock backup."
                    .to_string(),
            );
        }
        let algo = s.selected_seed_key_algo.as_deref().ok_or_else(|| {
            "Live hardware write refused: no hardware-verified Seed-Key algorithm is selected for the attached session."
                .to_string()
        })?;
        if !is_seed_key_verified_for_live(algo) {
            return Err(format!(
                "Seed-key algorithm '{algo}' is marked simulated/unverified and is blocked on live hardware."
            ));
        }
    }

    if s.safety.has_stock_backup && s.safety.expected_rom_size.is_some() && address != s.safety.base_address {
        return Err(format!(
            "Flash start address 0x{address:08X} does not match expected ECU base 0x{:08X}",
            s.safety.base_address
        ));
    }

    let policy = FlashSafetyPolicy::default();
    let target = FlashTarget {
        rom_size: s.safety.expected_rom_size.unwrap_or(image.len()),
        base_address: s.safety.base_address,
        is_known_ecu: s.safety.is_known_ecu,
        has_stock_backup: s.safety.has_stock_backup,
        stock_written_first: s.safety.stock_written_first,
        checksum_correction_enabled: s.safety.checksum_correction_enabled,
    };
    check_flash_safety(&target, image, &policy).map_err(|e| e.to_string())?;
    kivi_checksum::oem::diagnostics::check_foreign_watermark(image).map_err(|e| e.to_string())?;

    if image.len() >= 1024 {
        validate_dumped_bin_integrity(image)
            .map_err(|e| format!("Refusing to flash corrupted/blank ROM image: {e}"))?;
    } else if !bench.device.is_mock()
        && !image.is_empty()
        && (image.iter().all(|&b| b == 0xFF) || image.iter().all(|&b| b == 0x00))
    {
        return Err(
            "Refusing to flash uniform 0xFF/0x00 payload (< 1024 bytes) onto live hardware"
                .to_string(),
        );
    }
    Ok(target)
}

pub(crate) fn flash_ecu_prepared_guarded_with_progress<F>(
    address: u32,
    image: &[u8],
    block_size: usize,
    state: &FlashEngineState,
    _flash_guard: FlashInProgressGuard,
    mut on_stage: F,
) -> Result<(FlashResultPayload, Vec<u8>), String>
where
    F: FnMut(PreparedFlashPhase, usize, usize, usize),
{
    let total = image.len();
    on_stage(
        PreparedFlashPhase::Preparing("Validating flash safety policy & battery voltage..."),
        0,
        total,
        0,
    );

    let mut s = lock_or_err(&state.session, "flash_session")?;
    let target = validate_flash_preconditions(&s, state, address, image, block_size)?;
    let is_mock = s.bench.as_ref().is_some_and(|b| b.device.is_mock());
    let supports_partial_erase = s
        .bench
        .as_ref()
        .is_some_and(|b| b.session.supports_partial_sector_erase());
    let ext_policy = s.extended_policy.clone();
    let tx_can_id = s.effective_tx_can_id();

    let (voltage_mv, expected_vin_verified) = {
        let bench = s.bench.as_mut().ok_or("No flash device attached")?;
        let mv = read_safe_voltage_mv(&mut *bench.device)?;
        if !is_mock {
            let v_policy = VoltagePolicy {
                allow_unreadable_voltage: ext_policy.allow_unreadable_voltage,
                ..VoltagePolicy::default()
            };
            check_voltage_policy(mv, v_policy).map_err(|e| e.to_string())?;
        }
        let vin_checked = if !is_mock {
            if let Some(ref exp_vin) = ext_policy.expected_vin {
                if !exp_vin.trim().is_empty() {
                    let id = read_ecu_identity_for_can_id(&mut *bench.device, tx_can_id)
                        .map_err(|e| format!("Failed to read live ECU VIN before flash: {e}"))?;
                    check_vin_match(Some(exp_vin.as_str()), id.vin.as_deref())
                        .map_err(|e| e.to_string())?;
                    Some(true)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        (mv, vin_checked)
    };

    let preferred_families: Option<Vec<String>> = s
        .last_dump_audit
        .as_ref()
        .filter(|a| a.all_checksums_valid && !a.detected_checksum_families.is_empty())
        .map(|a| a.detected_checksum_families.clone());
    let pre_repair_sha256 = compute_hashes(image).sha256;
    on_stage(
        PreparedFlashPhase::Preparing("Verifying OEM checksums prior to flash..."),
        0,
        total,
        0,
    );
    let (prepared, checksum_families, checksum_auto_repaired, checksum_verified_ok) =
        verify_and_prepare_checksums(
            image,
            target.checksum_correction_enabled,
            preferred_families.as_deref(),
        )?;
    if prepared.len() != image.len() {
        return Err(format!(
            "Prepared flash image length ({}) differs from source image length ({})",
            prepared.len(),
            image.len()
        ));
    }

    if !is_mock {
        let post_reports = reconcile_oem_reports(auto_detect_oem_checksums(&prepared));
        let relevant_post: Vec<_> = if checksum_families.is_empty() {
            post_reports
        } else {
            post_reports
                .into_iter()
                .filter(|r| checksum_families.contains(&r.algorithm_id))
                .collect()
        };
        let coverage_complete = !relevant_post.is_empty()
            && relevant_post
                .iter()
                .all(|r| r.coverage == ChecksumCoverage::Full);
        let all_post_ok = relevant_post.iter().all(|r| r.all_ok);
        let attestation = ChecksumAttestation {
            image_fnv1a64: compute_image_fnv1a64(&prepared),
            recognized_families: relevant_post.len(),
            coverage_complete,
            all_blocks_verified: (checksum_verified_ok || checksum_families.is_empty()) && all_post_ok,
            allow_partial_or_unrecognized: if relevant_post.is_empty() {
                ext_policy.allow_unrecognized_checksum
            } else {
                ext_policy.allow_partial_checksum
            },
        };
        check_checksum_attestation(&prepared, Some(&attestation)).map_err(|e| e.to_string())?;
    }

    let (plan, differential_sectors_written) =
        if ext_policy.prefer_differential && supports_partial_erase && is_mock {
            if let Some(baseline) = s
                .last_flashed_bytes
                .as_ref()
                .filter(|b| b.len() == prepared.len())
            {
                let sec_size = if prepared.len() < 4096 {
                    prepared.len()
                } else if prepared.len() <= 0x10_0000 {
                    4096
                } else {
                    65_536
                };
                let layout = vec![sec_size; prepared.len().div_ceil(sec_size)];
                if let Ok(plan_entries) = plan_differential_flash(baseline, &prepared, &layout) {
                    let changed_res: Option<Vec<(u32, usize)>> = plan_entries
                        .into_iter()
                        .filter(|sec| sec.is_modified && sec.length > 0)
                        .map(|sec| {
                            address
                                .checked_add(sec.start_address)
                                .map(|abs| (abs, sec.length))
                        })
                        .collect();
                    match changed_res {
                        Some(mut changed_ranges) if !changed_ranges.is_empty() => {
                            // Place any bootloader-adjacent sector (< base + 16 KiB) LAST so interrupted
                            // differential writes preserve vector/boot recovery longer.
                            let boot_cutoff = address.saturating_add(0x4000);
                            changed_ranges.sort_by_key(|&(start, _)| u8::from(start < boot_cutoff));
                            let count = changed_ranges.len();
                            (
                                FlashPlan::differential(address, prepared.len(), &changed_ranges),
                                Some(count),
                            )
                        }
                        _ => (FlashPlan::full(address, prepared.len()), None),
                    }
                } else {
                    (FlashPlan::full(address, prepared.len()), None)
                }
            } else {
                (FlashPlan::full(address, prepared.len()), None)
            }
        } else {
            (FlashPlan::full(address, prepared.len()), None)
        };

    let mut protected_boot_ranges: Vec<(u32, u32)> = Vec::new();
    if let Some(ref pid) = ext_policy.ecm_profile_id {
        let trimmed_pid = pid.trim();
        if !trimmed_pid.is_empty() {
            for &(range_addr, range_len) in &plan.ranges {
                check_moto_write_boundaries(trimmed_pid, range_addr, range_len)?;
            }
            if let Some(profile) = kivi_flashing::moto_ecu_db::find_moto_ecu_profile(trimmed_pid) {
                for (ps, pe) in profile.protected_ranges {
                    if pe >= address {
                        let rel_s = ps.saturating_sub(address);
                        let rel_e = pe.saturating_sub(address).saturating_add(1);
                        protected_boot_ranges.push((rel_s, rel_e));
                    }
                }
            }
        }
    }
    let mut planned_rel_ranges = Vec::with_capacity(plan.ranges.len());
    for &(range_addr, range_len) in &plan.ranges {
        let rel_start = range_addr
            .checked_sub(address)
            .ok_or_else(|| format!("Planned flash range 0x{range_addr:08X} precedes base 0x{address:08X}"))?;
        let len_u32 = u32::try_from(range_len)
            .map_err(|_| "Flash range length exceeds 32-bit address range".to_string())?;
        let rel_end = rel_start
            .checked_add(len_u32)
            .ok_or_else(|| "Flash range end exceeds 32-bit address range".to_string())?;
        planned_rel_ranges.push((rel_start, rel_end));
    }
    check_bootloader_write_boundaries(prepared.len(), &planned_rel_ranges, &protected_boot_ranges)
        .map_err(|e| e.to_string())?;

    let total_payload_bytes = plan
        .checked_total_bytes()
        .map_err(|e| format!("Invalid flash plan length: {e}"))?;
    let mut write_payload = Vec::with_capacity(total_payload_bytes);
    for &(range_addr, range_len) in &plan.ranges {
        let rel_start_u32 = range_addr
            .checked_sub(address)
            .ok_or_else(|| format!("Planned range 0x{range_addr:08X} precedes base 0x{address:08X}"))?;
        let rel_start = usize::try_from(rel_start_u32)
            .map_err(|_| "Flash range offset exceeds usize".to_string())?;
        let rel_end = rel_start
            .checked_add(range_len)
            .ok_or_else(|| "Flash range slice overflow".to_string())?;
        let slice = prepared.get(rel_start..rel_end).ok_or_else(|| {
            format!("Planned range 0x{range_addr:08X}+{range_len} out of prepared ROM bounds")
        })?;
        write_payload.extend_from_slice(slice);
    }

    let flashed_sha256 = compute_hashes(&prepared).sha256;
    let backup_vault_file = if !is_mock {
        if let (Some(vault_dir), Some(stock)) =
            (state.backup_vault_dir(), s.stock_backup_bytes.as_ref())
        {
            let saved = RecoveryJournalManager::save_unique_backup_to_vault(
                &vault_dir,
                &format!("pre_flash_stock_0x{address:06X}"),
                stock,
            )?;
            saved
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
        } else {
            None
        }
    } else {
        None
    };

    let journal_path = state.recovery_journal_path();
    let ecm_id = ext_policy
        .ecm_profile_id
        .clone()
        .unwrap_or_else(|| format!("ecu@0x{address:06X}"));
    let mut local_journal = Some(RecoveryJournalManager::new(&ecm_id, &prepared));
    if !is_mock {
        if let (Some(ref jp), Some(ref mgr)) = (&journal_path, &local_journal) {
            mgr.save_to_path(jp)?;
        }
    }
    s.recovery_journal = None;
    let mut entered_erase = false;

    let exec_opts = FlashExecutionOptions {
        verify_blank_after_erase: !is_mock && !ext_policy.skip_blank_erase,
        erased_byte: 0xFF,
        preserve_kernel_on_post_erase_abort: !is_mock,
    };

    let outcome = {
        let bench = s.bench.as_mut().ok_or("No flash device attached")?;
        let result = flash_ecu_with_options_and_progress(
            &mut *bench.device,
            &mut *bench.session,
            &plan,
            &write_payload,
            block_size,
            &exec_opts,
            |stage, done, needed, blocks| {
                match stage {
                    FlashTransferStage::Erasing if !entered_erase => {
                        entered_erase = true;
                        if let Some(ref mut mgr) = local_journal {
                            mgr.record_sector_erase_start(0, now_epoch_secs());
                            if let Some(ref jp) = journal_path {
                                let _ = mgr.save_to_path(jp);
                            }
                        }
                    }
                    FlashTransferStage::Writing => {
                        if let Some(ref mut mgr) = local_journal {
                            let prev_stage = mgr.checkpoint.stage;
                            let prev_bytes = mgr.checkpoint.bytes_written;
                            mgr.checkpoint.stage = JournalStage::WritingBlocks;
                            mgr.checkpoint.bytes_written = done;
                            mgr.checkpoint.timestamp_epoch_secs = now_epoch_secs();
                            if prev_stage != JournalStage::WritingBlocks
                                || done.saturating_sub(prev_bytes) >= 65_536
                            {
                                if let Some(ref jp) = journal_path {
                                    let _ = mgr.save_to_path(jp);
                                }
                            }
                        }
                    }
                    _ => {}
                }
                on_stage(PreparedFlashPhase::Transfer(stage), done, needed, blocks);
            },
        );
        s.cleanup_count = bench.session.cleanup_count();
        result
    };
    s.recovery_journal = local_journal;

    match outcome {
        Ok(res) => {
            let stage_label = if let Some(ref mut mgr) = s.recovery_journal {
                mgr.checkpoint.bytes_written = res.bytes_written;
                mgr.checkpoint.timestamp_epoch_secs = now_epoch_secs();
                mgr.mark_completed();
                journal_stage_label(mgr.checkpoint.stage).to_string()
            } else {
                "FlashCompleted".to_string()
            };
            if res.verified {
                s.last_flashed_bytes = Some(prepared.clone());
                if let Some(ref jp) = journal_path {
                    let _ = RecoveryJournalManager::remove_at_path(jp);
                }
            } else {
                s.last_flashed_bytes = None;
            }
            s.last_flash_audit = Some(FlashAuditReport {
                voltage_mv,
                checksum_families,
                checksum_auto_repaired,
                checksum_verified_ok,
                pre_repair_sha256,
                flashed_sha256,
                journal_stage: stage_label,
                backup_vault_file,
                differential_sectors_written,
                expected_vin_verified,
            });
            Ok((
                FlashResultPayload {
                    verified: res.verified,
                    bytes_written: res.bytes_written,
                    blocks_written: res.blocks_written,
                },
                prepared,
            ))
        }
        Err(e) => {
            s.last_flashed_bytes = None;
            let stage_label = if entered_erase {
                if let Some(ref mut mgr) = s.recovery_journal {
                    mgr.checkpoint.stage = JournalStage::InterruptedAbnormally;
                    if let Some(ref jp) = journal_path {
                        let _ = mgr.save_to_path(jp);
                    }
                    journal_stage_label(mgr.checkpoint.stage).to_string()
                } else {
                    "InterruptedAbnormally".to_string()
                }
            } else {
                s.recovery_journal = None;
                "AbortedBeforeErase".to_string()
            };
            s.last_flash_audit = Some(FlashAuditReport {
                voltage_mv,
                checksum_families,
                checksum_auto_repaired,
                checksum_verified_ok,
                pre_repair_sha256,
                flashed_sha256,
                journal_stage: stage_label,
                backup_vault_file,
                differential_sectors_written,
                expected_vin_verified,
            });
            Err(e.to_string())
        }
    }
}

pub(crate) fn flash_ecu_prepared_inner_with_progress<F>(
    address: u32,
    image: &[u8],
    block_size: usize,
    state: &FlashEngineState,
    on_stage: F,
) -> Result<(FlashResultPayload, Vec<u8>), String>
where
    F: FnMut(PreparedFlashPhase, usize, usize, usize),
{
    let guard = state.acquire_flash_guard()?;
    flash_ecu_prepared_guarded_with_progress(address, image, block_size, state, guard, on_stage)
}

fn flash_ecu_prepared_inner(
    address: u32,
    image: &[u8],
    block_size: usize,
    state: &FlashEngineState,
) -> Result<(FlashResultPayload, Vec<u8>), String> {
    flash_ecu_prepared_inner_with_progress(address, image, block_size, state, |_, _, _, _| {})
}

/// Write `image` to the ECU starting at `address`, enforcing [`FlashSafetyPolicy::default`].
pub fn flash_ecu_inner(
    address: u32,
    image: &[u8],
    block_size: usize,
    state: &FlashEngineState,
) -> Result<FlashResultPayload, String> {
    let (outcome, _) = flash_ecu_prepared_inner(address, image, block_size, state)?;
    Ok(outcome)
}


/// Confirm ECU identification and stock-write safety prerequisites for the attached device.
pub fn confirm_flash_safety_context_inner(
    is_known_ecu: bool,
    stock_written_first: bool,
    expected_rom_size: Option<usize>,
    checksum_correction_enabled: Option<bool>,
    state: &FlashEngineState,
) -> Result<(), String> {
    let mut s = state.lock_session_for_mutation("modify the flash safety context")?;
    if s.bench.is_none() {
        return Err("No flash device attached".to_string());
    }
    if let Some(stock_len) = s.stock_backup_bytes.as_ref().map(|b| b.len()) {
        if let Some(sz) = expected_rom_size {
            if sz != stock_len {
                return Err(format!(
                    "ROM size mismatch: editor image ({sz} bytes) does not match verified ECU stock backup ({stock_len} bytes)."
                ));
            }
        }
        s.safety.expected_rom_size = Some(stock_len);
    } else if let Some(sz) = expected_rom_size {
        s.safety.expected_rom_size = Some(sz);
    }
    s.safety.is_known_ecu = is_known_ecu;
    s.safety.stock_written_first = stock_written_first;
    if let Some(cc) = checksum_correction_enabled {
        s.safety.checksum_correction_enabled = cc;
    }
    Ok(())
}

pub fn get_experimental_write_unlock_inner(state: &FlashEngineState) -> bool {
    state.is_experimental_write_unlocked()
}

pub fn set_experimental_write_unlock_inner(enabled: bool, state: &FlashEngineState) -> bool {
    state.set_experimental_write_unlocked(enabled)
}

pub fn confirm_flash_extended_policy_inner(
    policy: FlashExtendedPolicy,
    state: &FlashEngineState,
) -> Result<(), String> {
    let mut s = state.lock_session_for_mutation("modify the extended flash policy")?;
    if s.bench.is_none() {
        return Err("No flash device attached".to_string());
    }
    s.extended_policy = policy;
    Ok(())
}

/// Atomically updates both the flash safety context and the extended flash policy under one
/// session lock so a concurrent flash cannot observe a half-applied policy pair.
pub fn confirm_flash_safety_and_policy_inner(
    is_known_ecu: bool,
    stock_written_first: bool,
    expected_rom_size: Option<usize>,
    checksum_correction_enabled: Option<bool>,
    policy: FlashExtendedPolicy,
    state: &FlashEngineState,
) -> Result<(), String> {
    let mut s = state.lock_session_for_mutation("modify the flash safety context")?;
    if s.bench.is_none() {
        return Err("No flash device attached".to_string());
    }
    if let Some(stock_len) = s.stock_backup_bytes.as_ref().map(|b| b.len()) {
        if let Some(sz) = expected_rom_size {
            if sz != stock_len {
                return Err(format!(
                    "ROM size mismatch: editor image ({sz} bytes) does not match verified ECU stock backup ({stock_len} bytes)."
                ));
            }
        }
        s.safety.expected_rom_size = Some(stock_len);
    } else if let Some(sz) = expected_rom_size {
        s.safety.expected_rom_size = Some(sz);
    }
    s.safety.is_known_ecu = is_known_ecu;
    s.safety.stock_written_first = stock_written_first;
    if let Some(cc) = checksum_correction_enabled {
        s.safety.checksum_correction_enabled = cc;
    }
    s.extended_policy = policy;
    Ok(())
}

pub fn get_flash_recovery_status_inner(
    state: &FlashEngineState,
    app_state: &AppState,
) -> Result<FlashRecoveryStatusPayload, String> {
    let journal_path = state.recovery_journal_path();
    let vault_dir = state.backup_vault_dir();
    let mut corrupt_journal_error: Option<String> = None;
    let mut disk_journal: Option<RecoveryJournalSnapshot> = None;
    if let Some(ref jp) = journal_path {
        match RecoveryJournalManager::load_from_path(jp, None) {
            Ok(Some(mgr)) => {
                disk_journal = Some(RecoveryJournalSnapshot {
                    target_ecm_id: mgr.checkpoint.target_ecm_id,
                    target_rom_crc32: mgr.checkpoint.target_rom_crc32,
                    total_rom_size: mgr.checkpoint.total_rom_size,
                    active_sector_index: mgr.checkpoint.active_sector_index,
                    bytes_written: mgr.checkpoint.bytes_written,
                    stage: journal_stage_label(mgr.checkpoint.stage).to_string(),
                });
            }
            Ok(None) => {}
            Err(err) => {
                corrupt_journal_error = Some(err);
            }
        }
    }

    let vault_count = vault_dir
        .as_ref()
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("bin"))
                .count()
        })
        .unwrap_or(0);

    let mem_snapshot = state.recovery_journal_snapshot().filter(|j| {
        matches!(
            j.stage.as_str(),
            "ErasingSectors" | "WritingBlocks" | "InterruptedAbnormally"
        )
    });
    let journal = disk_journal.or(mem_snapshot);
    let has_active_recovery = corrupt_journal_error.is_some()
        || journal.as_ref().is_some_and(|j| {
            matches!(
                j.stage.as_str(),
                "ErasingSectors" | "WritingBlocks" | "InterruptedAbnormally"
            )
        });

    Ok(FlashRecoveryStatusPayload {
        has_active_recovery,
        corrupt_journal_error,
        journal,
        backup_vault_path: vault_dir.map(|p| p.display().to_string()),
        backup_vault_count: vault_count,
        telemetry_bus_active: app_state.telemetry.is_bus_active(),
        flash_in_progress: state.is_flash_in_progress(),
    })
}

pub fn clear_flash_recovery_journal_inner(state: &FlashEngineState) -> Result<(), String> {
    // Take the session lock *before* deleting the journal file, then re-check the flag under
    // that lock: otherwise a flash could start after the check and find its journal gone.
    let mut s = state.lock_session_for_mutation("clear the flash recovery journal")?;
    if let Some(ref jp) = state.recovery_journal_path() {
        RecoveryJournalManager::remove_at_path(jp)?;
    }
    s.recovery_journal = None;
    Ok(())
}

pub fn get_bus_flight_log_inner(limit: Option<usize>, state: &FlashEngineState) -> Vec<BusFrameRecord> {
    state.flight_recorder().snapshot(limit)
}

pub fn export_bus_flight_log_asc_inner(state: &FlashEngineState) -> String {
    state.flight_recorder().export_can_asc()
}

pub fn export_bus_flight_log_jsonl_inner(state: &FlashEngineState) -> String {
    state.flight_recorder().export_jsonl()
}

pub fn clear_bus_flight_log_inner(state: &FlashEngineState) -> usize {
    state.flight_recorder().clear()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum16_words_le(slice: &[u8]) -> u32 {
        slice
            .as_chunks::<2>()
            .0
            .iter()
            .fold(0u32, |acc, &c| acc.wrapping_add(u16::from_le_bytes(c) as u32))
    }

    fn write_mp_record_le(rom: &mut [u8], rec_off: usize, start: u32, end: u32) {
        let sum = sum16_words_le(&rom[start as usize..=end as usize]);
        rom[rec_off..rec_off + 4].copy_from_slice(&start.to_le_bytes());
        rom[rec_off + 4..rec_off + 8].copy_from_slice(&end.to_le_bytes());
        rom[rec_off + 8..rec_off + 12].copy_from_slice(&sum.to_le_bytes());
        rom[rec_off + 12..rec_off + 16].copy_from_slice(&(!sum).to_le_bytes());
    }

    #[test]
    fn verify_and_prepare_checksums_repairs_co_layered_bosch_in_inner_then_outer_order() {
        let mut rom = vec![0x3Cu8; 0x4000];
        for (idx, b) in rom[0x1080..0x1200].iter_mut().enumerate() {
            *b = ((idx * 29 + 7) & 0xFF) as u8;
        }
        // Plant 3 contiguous Bosch multipoint Sum32WordsLe records inside 0x1000..=0x1FFB
        write_mp_record_le(&mut rom, 0x1400, 0x1080, 0x10FF);
        write_mp_record_le(&mut rom, 0x1410, 0x1100, 0x117F);
        write_mp_record_le(&mut rom, 0x1420, 0x1180, 0x11FF);

        // Wrap outer MED17 FADECAFE ADD32 block over 0x1000..=0x1FFB (with footer at 0x1FFC)
        let hdr = 0x1000usize;
        rom[hdr..hdr + 4].copy_from_slice(&0x60u32.to_le_bytes());
        rom[hdr + 4..hdr + 8].copy_from_slice(&0x1000u32.to_le_bytes());
        rom[hdr + 12..hdr + 16].copy_from_slice(&0xA000_1FFCu32.to_le_bytes());
        rom[hdr + 26..hdr + 36].copy_from_slice(b"1037999999");
        rom[hdr + 0x2C..hdr + 0x30].copy_from_slice(&1u32.to_le_bytes());
        rom[hdr + 0x30..hdr + 0x34].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        rom[0x1FFC..0x2000].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        let cs = 0x1034usize;
        rom[cs + 4..cs + 8].copy_from_slice(&0xA000_1000u32.to_le_bytes());
        rom[cs + 8..cs + 12].copy_from_slice(&0xA000_1FFBu32.to_le_bytes());
        rom[cs + 12..cs + 16].copy_from_slice(&0xFADE_CAFEu32.to_le_bytes());
        rom[cs + 16..cs + 20].copy_from_slice(&0xCAFE_AFFEu32.to_le_bytes());
        rom[cs + 28..cs + 30].copy_from_slice(&0x0001u16.to_le_bytes());

        // Repair MED17 once so outer block is initially valid, then edit inside record 1's span
        let (mut valid_dual, _) =
            repair_oem_by_id(&rom, "bosch_tricore_med17_auto").expect("initial MED17 repair");
        valid_dual[0x1120] ^= 0x55;

        let (prepared, families, repaired_flag, verified_flag) =
            verify_and_prepare_checksums(&valid_dual, true, None)
                .expect("co-layered Bosch repair must succeed");
        assert!(repaired_flag);
        assert!(verified_flag);
        assert!(families.contains(&"bosch_multipoint".to_string()));
        assert!(families.contains(&"bosch_tricore_med17_auto".to_string()));

        // Both families must verify cleanly after repair (inner multipoint settled before outer ADD32)
        let post = reconcile_oem_reports(auto_detect_oem_checksums(&prepared));
        assert!(post.iter().all(|r| r.all_ok), "expected all co-layered checks ok: {post:?}");
    }

    #[test]
    fn verify_and_prepare_checksums_refuses_ambiguous_competing_families() {
        let mut rom = vec![0x01u8; 0x4_0000];
        // Marker 1: Saab Trionic 5 (256 KiB + 0x4EFAFBCC marker @0x100)
        rom[0x100..0x104].copy_from_slice(&[0x4E, 0xFA, 0xFB, 0xCC]);
        // Marker 2: VAG DSG DQ250 MQB signature (conflicts with Trionic 5)
        rom[0x200..0x205].copy_from_slice(b"DQ250");

        let err = verify_and_prepare_checksums(&rom, true, None)
            .expect_err("competing non-Bosch families must be refused");
        assert!(
            err.contains("Ambiguous multi-family OEM checksum match"),
            "unexpected error: {err}"
        );
    }
}


