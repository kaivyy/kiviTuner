//! Feature-gated (`hardware-backend`) integration adapter over `kivi-flashing`.
//!
//! Safety invariants:
//! - Safe Rust only (inherits crate-level `#![forbid(unsafe_code)]`).
//! - Uses `kivi-flashing` with `default-features = false` (no `j2534-ffi` DLL loader).
//! - Physical hardware attachment and live ECU writes unconditionally return errors.
//! - End-to-end virtual-double dump/flash orchestration exists exclusively behind
//!   `hardware-sim-backend` using `MockDevice` and `MockKernelSession`.

use std::fmt;

use kivi_flashing::flash_safety::{
    check_flash_safety, FlashSafetyError as DomainFlashSafetyError,
    FlashSafetyPolicy as DomainFlashSafetyPolicy, FlashTarget, VoltagePolicy,
};
use kivi_flashing::flight_recorder::{BusDirection, BusFlightRecorder};
use kivi_flashing::hardware_matrix::{
    hardware_verification_matrix, is_tier_write_locked_by_default, HardwareTargetCapability,
    HardwareVerificationTier,
};
use kivi_flashing::recovery_journal::{JournalStage, RecoveryJournalManager};

/// Errors emitted by the feature-gated backend adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendError {
    PhysicalHardwareDisabled,
    WriteOperationBlocked,
    SafetyRejected(String),
    JournalError(String),
    #[cfg(feature = "hardware-sim-backend")]
    SimulationError(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PhysicalHardwareDisabled => {
                write!(f, "Physical hardware access is unconditionally disabled")
            }
            Self::WriteOperationBlocked => {
                write!(f, "Live ECU writes/flashing/0x27/0x2F remain blocked")
            }
            Self::SafetyRejected(msg) => write!(f, "Safety check rejected: {msg}"),
            Self::JournalError(msg) => write!(f, "Recovery journal error: {msg}"),
            #[cfg(feature = "hardware-sim-backend")]
            Self::SimulationError(msg) => write!(f, "Virtual simulation error: {msg}"),
        }
    }
}

/// UI-friendly snapshot row sourced directly from `kivi_flashing::hardware_matrix`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatrixRowSummary {
    pub id: String,
    pub name: String,
    pub category: String,
    pub tier_label: &'static str,
    pub write_locked: bool,
}

/// Returns the canonical `kivi-flashing` hardware verification matrix rows.
pub fn verification_matrix_rows() -> Vec<MatrixRowSummary> {
    hardware_verification_matrix()
        .into_iter()
        .map(map_capability_row)
        .collect()
}

fn map_capability_row(cap: HardwareTargetCapability) -> MatrixRowSummary {
    let tier_label = match cap.tier {
        HardwareVerificationTier::BenchVerified => "BenchVerified",
        HardwareVerificationTier::ReadOnlyVerified => "ReadOnlyVerified",
        HardwareVerificationTier::ExperimentalUntested => "ExperimentalUntested",
    };
    let write_locked = cap.requires_write_unlock || is_tier_write_locked_by_default(cap.tier);
    MatrixRowSummary {
        id: cap.id,
        name: cap.name,
        category: cap.category,
        tier_label,
        write_locked,
    }
}

/// Unconditionally rejects physical hardware attachment in pilot builds.
pub fn attach_physical_transport(_target_id: &str) -> Result<(), BackendError> {
    Err(BackendError::PhysicalHardwareDisabled)
}

/// Unconditionally rejects live ECU write or flash execution in pilot builds.
pub fn execute_live_ecu_write(_target_id: &str, _image: &[u8]) -> Result<(), BackendError> {
    Err(BackendError::WriteOperationBlocked)
}

/// Confirms at runtime that both physical attachment and live writes stay hard-locked.
pub fn verify_hardware_lock_gate() -> bool {
    matches!(
        attach_physical_transport("lock-check"),
        Err(BackendError::PhysicalHardwareDisabled)
    ) && matches!(
        execute_live_ecu_write("lock-check", &[]),
        Err(BackendError::WriteOperationBlocked)
    )
}

/// Evaluates `kivi_flashing::flash_safety::check_flash_safety` with strict policy
/// plus 12V nominal voltage floor checking.
pub fn validate_dry_run_safety(
    target: &FlashTarget,
    image: &[u8],
    battery_mv: u32,
) -> Result<(), BackendError> {
    let vpol = VoltagePolicy::default();
    if battery_mv < vpol.min_mv || battery_mv > vpol.max_mv {
        return Err(BackendError::SafetyRejected(format!(
            "Battery {battery_mv} mV outside safe window {}..={} mV",
            vpol.min_mv, vpol.max_mv
        )));
    }
    let policy = DomainFlashSafetyPolicy::strict();
    check_flash_safety(target, image, &policy)
        .map_err(|err: DomainFlashSafetyError| BackendError::SafetyRejected(err.to_string()))
}

/// Creates a serialized CRC32-protected recovery journal checkpoint bytes buffer.
pub fn build_recovery_checkpoint_bytes(
    ecm_id: &str,
    rom_bytes: &[u8],
    sector_idx: usize,
    bytes_written: usize,
    epoch_secs: u64,
) -> Vec<u8> {
    let mut mgr = RecoveryJournalManager::new(ecm_id, rom_bytes);
    mgr.record_sector_erase_start(sector_idx, epoch_secs);
    if bytes_written > 0 {
        mgr.record_block_written(bytes_written, epoch_secs);
    }
    mgr.serialize_checkpoint()
}

/// Validates and decodes a recovery journal checkpoint buffer for `expected_ecm_id`.
pub fn inspect_recovery_checkpoint(
    bytes: &[u8],
    expected_ecm_id: &str,
) -> Result<(JournalStage, usize, bool), BackendError> {
    let mgr = RecoveryJournalManager::deserialize_checkpoint(bytes, expected_ecm_id)
        .map_err(|e| BackendError::JournalError(e.to_owned()))?;
    Ok((
        mgr.checkpoint.stage,
        mgr.compute_resume_offset(),
        mgr.is_recovery_required(),
    ))
}

/// Bounded `kivi_flashing::flight_recorder::BusFlightRecorder` summary wrapper.
pub fn record_virtual_event_jsonl(
    recorder: &BusFlightRecorder,
    protocol: &str,
    dir: BusDirection,
    payload: &[u8],
    note: &str,
) -> String {
    recorder.record(protocol, 500_000, dir, payload, Some(note.to_owned()));
    recorder.export_jsonl()
}

/// Summary of an end-to-end in-memory mock dump/flash orchestration run.
#[cfg(feature = "hardware-sim-backend")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualCycleSummary {
    pub dumped_bytes: usize,
    pub dump_blocks: usize,
    pub written_bytes: usize,
    pub written_blocks: usize,
    pub verified: bool,
    pub cleanup_calls: usize,
    pub stages_seen: usize,
    pub journal_resume_offset: usize,
    pub flight_frames: usize,
}

/// Runs a deterministic read -> checkpoint -> differential write -> verify cycle
/// strictly against `MockDevice` and `MockKernelSession` (zero OS hardware I/O).
#[cfg(feature = "hardware-sim-backend")]
pub fn run_virtual_ecu_cycle(
    stock_image: &[u8],
    tuned_image: &[u8],
    block_size: usize,
) -> Result<VirtualCycleSummary, BackendError> {
    use kivi_flashing::device::{
        Device, DeviceKind, MockDevice, ScriptedReply, TransportKind as DomainTransportKind,
    };
    use kivi_flashing::flash_engine::{
        dump_ecu_with_progress, flash_ecu_with_options_and_progress, FlashExecutionOptions,
        FlashPlan, FlashTransferStage,
    };
    use kivi_flashing::j2534_types::ProtocolId;
    use kivi_flashing::kernel_session::MockKernelSession;

    if stock_image.is_empty() || stock_image.len() != tuned_image.len() || block_size == 0 {
        return Err(BackendError::SimulationError(
            "Invalid virtual ROM dimensions or block size".to_owned(),
        ));
    }

    let mut device = MockDevice::new(
        DeviceKind::Mock,
        "kivi-virtual-bench",
        DomainTransportKind::InMemory,
    );
    device.set_voltage_millivolts(13_400);
    device.set_script(vec![ScriptedReply::Message(
        kivi_flashing::j2534_types::PassThruMsg::new(
            ProtocolId::Iso15765,
            vec![0x00, 0x00, 0x07, 0xE8, 0x50, 0x01],
        ),
    )]);
    device
        .open()
        .map_err(|e| BackendError::SimulationError(e.to_string()))?;
    device
        .connect(ProtocolId::Iso15765, 500_000)
        .map_err(|e| BackendError::SimulationError(e.to_string()))?;

    let mut session = MockKernelSession::new(stock_image.len());
    let mut off = 0usize;
    while off < stock_image.len() {
        let end = (off + block_size).min(stock_image.len());
        session.set_block_data(off as u32, stock_image[off..end].to_vec());
        off = end;
    }

    let recorder = BusFlightRecorder::new(64);
    recorder.record(
        "UDS-MOCK",
        500_000,
        BusDirection::Control,
        &[],
        Some("virtual_cycle_start".to_owned()),
    );

    let dump = dump_ecu_with_progress(
        &mut device,
        &mut session,
        0,
        stock_image.len(),
        block_size,
        |_, _, _| {},
    )
    .map_err(|e| BackendError::SimulationError(e.to_string()))?;

    let target = FlashTarget {
        rom_size: stock_image.len(),
        base_address: 0,
        is_known_ecu: true,
        has_stock_backup: dump.bytes == stock_image,
        stock_written_first: true,
        checksum_correction_enabled: true,
    };
    let voltage_mv = device
        .read_voltage_millivolts()
        .map_err(|e| BackendError::SimulationError(e.to_string()))?;
    validate_dry_run_safety(&target, tuned_image, voltage_mv)?;

    let journal_bytes = build_recovery_checkpoint_bytes(
        "SIM-MOCK-ECU",
        &dump.bytes,
        0,
        block_size.min(dump.bytes.len()),
        1_700_000_000,
    );
    let (_, resume_offset, recovery_needed) =
        inspect_recovery_checkpoint(&journal_bytes, "SIM-MOCK-ECU")?;
    if !recovery_needed {
        return Err(BackendError::JournalError(
            "Expected active recovery checkpoint".to_owned(),
        ));
    }

    let plan = FlashPlan::full(0, tuned_image.len());
    let mut stages_seen = 0usize;
    let mut last_stage: Option<FlashTransferStage> = None;
    let outcome = flash_ecu_with_options_and_progress(
        &mut device,
        &mut session,
        &plan,
        tuned_image,
        block_size,
        &FlashExecutionOptions::strict_default(),
        |stage, _done, _total, _blocks| {
            if last_stage != Some(stage) {
                stages_seen += 1;
                last_stage = Some(stage);
            }
        },
    )
    .map_err(|e| BackendError::SimulationError(e.to_string()))?;

    recorder.record(
        "UDS-MOCK",
        500_000,
        BusDirection::Control,
        &[],
        Some("virtual_cycle_complete".to_owned()),
    );
    let _ = device.disconnect();
    let _ = device.close();

    Ok(VirtualCycleSummary {
        dumped_bytes: dump.bytes.len(),
        dump_blocks: dump.blocks_read,
        written_bytes: outcome.bytes_written,
        written_blocks: outcome.blocks_written,
        verified: outcome.verified,
        cleanup_calls: session.cleanup_count(),
        stages_seen,
        journal_resume_offset: resume_offset,
        flight_frames: recorder.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_matrix_is_experimental_and_write_locked() {
        let rows = verification_matrix_rows();
        assert!(!rows.is_empty());
        assert!(rows
            .iter()
            .all(|r| r.tier_label == "ExperimentalUntested" && r.write_locked));
    }

    #[test]
    fn backend_unconditionally_blocks_physical_attach_and_live_write() {
        assert_eq!(
            attach_physical_transport("transport_j2534"),
            Err(BackendError::PhysicalHardwareDisabled)
        );
        assert_eq!(
            execute_live_ecu_write("transport_openport2", &[0xAA; 64]),
            Err(BackendError::WriteOperationBlocked)
        );
    }

    #[test]
    fn backend_safety_gate_journal_and_flight_recorder_work() {
        let rom = vec![0x42u8; 1024];
        let ok_target = FlashTarget {
            rom_size: rom.len(),
            base_address: 0,
            is_known_ecu: true,
            has_stock_backup: true,
            stock_written_first: true,
            checksum_correction_enabled: true,
        };
        assert!(validate_dry_run_safety(&ok_target, &rom, 13_200).is_ok());
        assert!(validate_dry_run_safety(&ok_target, &rom, 11_000).is_err());
        assert!(validate_dry_run_safety(&ok_target, &rom[..512], 13_200).is_err());
        let no_backup = FlashTarget {
            has_stock_backup: false,
            ..ok_target
        };
        assert!(validate_dry_run_safety(&no_backup, &rom, 13_200).is_err());

        let cp = build_recovery_checkpoint_bytes("ECU-SIM", &rom, 2, 256, 1_700_000_000);
        let (stage, offset, needs_rec) =
            inspect_recovery_checkpoint(&cp, "ECU-SIM").expect("valid journal");
        assert_eq!(stage, JournalStage::WritingBlocks);
        assert_eq!(offset, 256);
        assert!(needs_rec);
        assert!(inspect_recovery_checkpoint(&cp, "OTHER-ECU").is_err());

        let rec = BusFlightRecorder::new(4);
        let jsonl =
            record_virtual_event_jsonl(&rec, "UDS-SIM", BusDirection::Tx, &[0x22, 0xF1], "ok");
        assert!(jsonl.contains("UDS-SIM"));
        assert_eq!(rec.len(), 1);
    }

    #[cfg(feature = "hardware-sim-backend")]
    #[test]
    fn backend_mock_device_and_kernel_session_complete_virtual_cycle_and_cleanup() {
        use kivi_flashing::device::{DeviceKind, MockDevice, TransportKind as DomainTransportKind};
        use kivi_flashing::flash_engine::{
            flash_ecu_with_options_and_progress, FlashExecutionOptions, FlashPlan,
        };
        use kivi_flashing::kernel_session::{KernelError, MockKernelSession};

        let stock = vec![0xAAu8; 512];
        let mut tuned = stock.clone();
        tuned[128] = 0x55;
        let summary = run_virtual_ecu_cycle(&stock, &tuned, 128).expect("virtual cycle");
        assert_eq!(summary.dumped_bytes, 512);
        assert_eq!(summary.dump_blocks, 4);
        assert_eq!(summary.written_bytes, 512);
        assert_eq!(summary.written_blocks, 4);
        assert!(summary.verified);
        assert!(summary.cleanup_calls >= 2);
        assert_eq!(summary.stages_seen, 3);
        assert_eq!(summary.journal_resume_offset, 128);
        assert_eq!(summary.flight_frames, 2);

        // Failure path still runs CleanupGuard::drop cleanup.
        let mut dev = MockDevice::new(DeviceKind::Mock, "fail-mock", DomainTransportKind::InMemory);
        let mut sess = MockKernelSession::new(512);
        sess.fail_start_with(KernelError::UploadRejected);
        let res = flash_ecu_with_options_and_progress(
            &mut dev,
            &mut sess,
            &FlashPlan::full(0, 512),
            &tuned,
            128,
            &FlashExecutionOptions::strict_default(),
            |_, _, _, _| {},
        );
        assert!(res.is_err());
        assert_eq!(sess.cleanup_count(), 1);
    }
}
