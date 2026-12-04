use super::state::{journal_stage_label, now_epoch_secs, FlashEngineState};
use super::types::{DumpAuditReport, DumpResultPayload, FlashAuditReport, FlashResultPayload, UdsDumpPayload};
use crate::commands::lock_or_err;
use crate::flash_stream::PreparedFlashPhase;
use kivi_checksum::oem::registry::{
    are_reports_co_layered, auto_detect_oem_checksums, reconcile_oem_reports, repair_oem_by_id,
    verify_oem_by_id,
};
use kivi_core::bin_export::validate_dumped_bin_integrity;
use kivi_core::hash::compute_hashes;
use kivi_flashing::device::{Device, DeviceError};
use kivi_flashing::flash_engine::{
    dump_ecu_with_progress as engine_dump_ecu_with_progress,
    flash_ecu_with_progress as engine_flash_ecu_with_progress, FlashPlan,
};
use kivi_flashing::flash_safety::{check_flash_safety, FlashSafetyPolicy, FlashTarget};
use kivi_flashing::flight_recorder::BusFrameRecord;
use kivi_flashing::recovery_journal::{JournalStage, RecoveryJournalManager};
use kivi_flashing::seed_key_registry::is_seed_key_verified_for_live;
use kivi_flashing::uds_dump::{dump_via_uds23_with_progress, UdsDumpOptions};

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
    let outcome = {
        let bench = s.bench.as_mut().ok_or("No flash device attached")?;
        let result = engine_dump_ecu_with_progress(
            &mut *bench.device,
            &mut *bench.session,
            address,
            length,
            block_size,
            on_progress,
        );
        s.cleanup_count = bench.session.cleanup_count();
        result.map_err(|e| e.to_string())?
    };

    let integrity_checked = outcome.bytes.len() >= 1024;
    if integrity_checked {
        validate_dumped_bin_integrity(&outcome.bytes)
            .map_err(|e| format!("Dump integrity check failed: {e}"))?;
    }

    let hashes = compute_hashes(&outcome.bytes);
    let reports = auto_detect_oem_checksums(&outcome.bytes);
    let detected_checksum_families: Vec<String> =
        reports.iter().map(|r| r.algorithm_id.clone()).collect();
    let all_checksums_valid = !reports.is_empty() && reports.iter().all(|r| r.all_ok);

    s.stock_backup_bytes = Some(outcome.bytes.clone());
    s.stock_backup_sha256 = Some(hashes.sha256.clone());
    s.last_dump_audit = Some(DumpAuditReport {
        sha256: hashes.sha256,
        integrity_checked,
        detected_checksum_families,
        all_checksums_valid,
    });

    s.safety.has_stock_backup = true;
    s.safety.base_address = outcome.base_address;
    s.safety.expected_rom_size = Some(outcome.bytes.len());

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
    let bench = s.bench.as_mut().ok_or("No flash device attached")?;

    let opts = UdsDumpOptions::new(address, length, block_size);
    let out = dump_via_uds23_with_progress(&mut *bench.device, &opts, on_progress)
        .map_err(|e| e.to_string())?;
    s.last_dump_audit = None;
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

    if reports.len() > 1 && reports.iter().any(|r| !r.all_ok) && !are_reports_co_layered(&reports) {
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
        if reports.len() > 1 && reports.iter().any(|r| !r.all_ok) && !are_reports_co_layered(&reports) {
            let ids: Vec<&str> = reports.iter().map(|r| r.algorithm_id.as_str()).collect();
            return Err(format!(
                "Ambiguous multi-family OEM checksum match [{}]; refusing blind auto-repair without explicit algorithm selection",
                ids.join(", ")
            ));
        }
    }

    let families: Vec<String> = reports.iter().map(|r| r.algorithm_id.clone()).collect();
    // Order additive Bosch TriCore layers so inner multipoint tables settle before outer FADECAFE CRC32/ADD32 blocks.
    let mut invalid_ids: Vec<String> = reports
        .iter()
        .filter(|r| !r.all_ok)
        .map(|r| r.algorithm_id.clone())
        .collect();
    invalid_ids.sort_by_key(|id| usize::from(id != "bosch_multipoint"));

    if invalid_ids.is_empty() {
        return Ok((current, families, false, true));
    }
    if !checksum_correction_enabled {
        return Err(format!(
            "Pre-flash checksum verification failed for [{}] and checksum correction is disabled",
            invalid_ids.join(", ")
        ));
    }

    let mut prepared = current;
    for id in &invalid_ids {
        let (repaired, after) = repair_oem_by_id(&prepared, id)
            .map_err(|e| format!("Pre-flash checksum repair failed for '{id}': {e}"))?;
        if !after.all_ok {
            return Err(format!(
                "Pre-flash checksum repair verification remained invalid for '{id}'"
            ));
        }
        prepared = repaired;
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

    if image.len() >= 1024 {
        validate_dumped_bin_integrity(image)
            .map_err(|e| format!("Refusing to flash corrupted/blank ROM image: {e}"))?;
    }
    Ok(target)
}

pub(crate) fn flash_ecu_prepared_inner_with_progress<F>(
    address: u32,
    image: &[u8],
    block_size: usize,
    state: &FlashEngineState,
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

    let voltage_mv = {
        let bench = s.bench.as_mut().ok_or("No flash device attached")?;
        read_safe_voltage_mv(&mut *bench.device)?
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
    let flashed_sha256 = compute_hashes(&prepared).sha256;

    {
        let mut mgr = RecoveryJournalManager::new(&format!("ecu@0x{address:06X}"), &prepared);
        let ts = now_epoch_secs();
        mgr.record_sector_erase_start(0, ts);
        s.recovery_journal = Some(mgr);
    }

    let outcome = {
        let bench = s.bench.as_mut().ok_or("No flash device attached")?;
        let plan = FlashPlan::full(address, prepared.len());
        let result = engine_flash_ecu_with_progress(
            &mut *bench.device,
            &mut *bench.session,
            &plan,
            &prepared,
            block_size,
            |stage, done, needed, blocks| {
                on_stage(PreparedFlashPhase::Transfer(stage), done, needed, blocks);
            },
        );
        s.cleanup_count = bench.session.cleanup_count();
        result
    };

    match outcome {
        Ok(res) => {
            let stage_label = if let Some(ref mut mgr) = s.recovery_journal {
                mgr.record_block_written(res.bytes_written, now_epoch_secs());
                mgr.mark_completed();
                journal_stage_label(mgr.checkpoint.stage).to_string()
            } else {
                "FlashCompleted".to_string()
            };
            s.last_flash_audit = Some(FlashAuditReport {
                voltage_mv,
                checksum_families,
                checksum_auto_repaired,
                checksum_verified_ok,
                pre_repair_sha256,
                flashed_sha256,
                journal_stage: stage_label,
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
            let stage_label = if let Some(ref mut mgr) = s.recovery_journal {
                mgr.checkpoint.stage = JournalStage::InterruptedAbnormally;
                journal_stage_label(mgr.checkpoint.stage).to_string()
            } else {
                "InterruptedAbnormally".to_string()
            };
            s.last_flash_audit = Some(FlashAuditReport {
                voltage_mv,
                checksum_families,
                checksum_auto_repaired,
                checksum_verified_ok,
                pre_repair_sha256,
                flashed_sha256,
                journal_stage: stage_label,
            });
            Err(e.to_string())
        }
    }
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
    let mut s = lock_or_err(&state.session, "flash_session")?;
    if s.bench.is_none() {
        return Err("No flash device attached".to_string());
    }
    s.safety.is_known_ecu = is_known_ecu;
    s.safety.stock_written_first = stock_written_first;
    if let Some(sz) = expected_rom_size {
        s.safety.expected_rom_size = Some(sz);
    }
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


