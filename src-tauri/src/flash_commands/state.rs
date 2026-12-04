use super::types::{
    AttachedBench, DumpAuditReport, FlashAuditReport, RecoveryJournalSnapshot, SafetyContext,
    TransportChoice,
};
use crate::commands::lock_or_err;
use kivi_flashing::device::Device;
use kivi_flashing::flash_safety::FlashTarget;
use kivi_flashing::flight_recorder::BusFlightRecorder;
use kivi_flashing::hardware_kernel_session::SharedDevice;
use kivi_flashing::kernel_session::KernelSession;
use kivi_flashing::recovery_journal::{JournalStage, RecoveryJournalManager};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub(super) struct FlashSessionState {
    pub(super) bench: Option<AttachedBench>,
    pub(super) cleanup_count: usize,
    pub(super) transport: Option<TransportChoice>,
    pub(super) safety: SafetyContext,
    pub(super) selected_seed_key_algo: Option<String>,
    pub(super) stock_backup_bytes: Option<Vec<u8>>,
    pub(super) stock_backup_sha256: Option<String>,
    pub(super) recovery_journal: Option<RecoveryJournalManager>,
    pub(super) last_dump_audit: Option<DumpAuditReport>,
    pub(super) last_flash_audit: Option<FlashAuditReport>,
}

impl FlashSessionState {
    pub(super) fn reset_hardware_session(&mut self) {
        if let Some(mut old) = self.bench.take() {
            let _ = old.device.close();
        }
        self.cleanup_count = 0;
        self.transport = None;
        self.safety = SafetyContext::default();
        self.selected_seed_key_algo = None;
        self.stock_backup_bytes = None;
        self.stock_backup_sha256 = None;
        self.recovery_journal = None;
        self.last_dump_audit = None;
        self.last_flash_audit = None;
    }
}

/// Owns the attached flash transport, safety unlock gate, and bus flight recorder.
#[derive(Clone)]
pub struct FlashEngineState {
    pub(super) session: Arc<Mutex<FlashSessionState>>,
    pub(super) flight_recorder: Arc<BusFlightRecorder>,
    pub(super) allow_experimental_write: Arc<AtomicBool>,
}

impl Default for FlashEngineState {
    fn default() -> Self {
        Self {
            session: Arc::new(Mutex::new(FlashSessionState::default())),
            flight_recorder: Arc::new(BusFlightRecorder::default()),
            allow_experimental_write: Arc::new(AtomicBool::new(false)),
        }
    }
}

pub(super) fn journal_stage_label(stage: JournalStage) -> &'static str {
    match stage {
        JournalStage::Initialized => "Initialized",
        JournalStage::ErasingSectors => "ErasingSectors",
        JournalStage::WritingBlocks => "WritingBlocks",
        JournalStage::VerifyingChecksum => "VerifyingChecksum",
        JournalStage::FlashCompleted => "FlashCompleted",
        JournalStage::InterruptedAbnormally => "InterruptedAbnormally",
    }
}

pub(super) fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl FlashEngineState {
    pub(crate) fn clone_handle(&self) -> Self {
        self.clone()
    }

    /// Returns a handle to the bounded bus flight recorder.
    pub fn flight_recorder(&self) -> Arc<BusFlightRecorder> {
        Arc::clone(&self.flight_recorder)
    }

    /// Reads the live hardware expert/bench write-unlock flag (defaults to `false`).
    pub fn is_experimental_write_unlocked(&self) -> bool {
        self.allow_experimental_write.load(Ordering::Acquire)
    }

    /// Updates the live hardware expert/bench write-unlock flag.
    pub fn set_experimental_write_unlocked(&self, enabled: bool) -> bool {
        self.allow_experimental_write
            .store(enabled, Ordering::Release);
        enabled
    }

    /// Runs `f` against the currently attached hardware or test [`Device`].
    pub(crate) fn with_attached_device<T>(
        &self,
        f: impl FnOnce(&mut dyn Device) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut guard = lock_or_err(&self.session, "flash_session")?;
        let bench = guard.bench.as_mut().ok_or("No flash/OBD device attached")?;
        f(&mut *bench.device)
    }

    /// Returns the kind of hardware transport currently attached, if any.
    pub fn selected_transport(&self) -> Option<TransportChoice> {
        self.session.lock().ok().and_then(|s| s.transport)
    }

    /// Injects a caller-provided [`Device`] and [`KernelSession`] (used by integration tests).
    ///
    /// Preserves any pre-configured `safety` and `stock_backup_*` context so safety gate
    /// integration tests can set safety state before attaching a virtual ECU transport.
    pub fn attach_custom_transport(
        &self,
        device: Box<dyn Device + Send>,
        session: Box<dyn KernelSession + Send>,
        choice: TransportChoice,
    ) {
        if let Ok(mut s) = self.session.lock() {
            s.cleanup_count = 0;
            s.recovery_journal = None;
            s.last_flash_audit = None;
            s.selected_seed_key_algo = None;
            s.bench = Some(AttachedBench {
                device,
                session,
                shared: None,
            });
            s.transport = Some(choice);
        }
    }

    /// Injects a shareable [`SharedDevice`] and [`KernelSession`] for integration tests
    /// that exercise [`configure_flash_session_inner`] protocol switching.
    pub fn attach_shared_transport(
        &self,
        shared: SharedDevice,
        session: Box<dyn KernelSession + Send>,
        choice: TransportChoice,
    ) {
        if let Ok(mut s) = self.session.lock() {
            s.cleanup_count = 0;
            s.recovery_journal = None;
            s.last_flash_audit = None;
            s.selected_seed_key_algo = None;
            s.bench = Some(AttachedBench {
                device: Box::new(shared.clone()),
                session,
                shared: Some(shared),
            });
            s.transport = Some(choice);
        }
    }

    /// Detaches the currently active device, closes its hardware handle, and clears session state.
    pub fn detach(&self) {
        if let Ok(mut s) = self.session.lock() {
            s.reset_hardware_session();
        }
    }

    /// Build a [`FlashTarget`] from the recorded safety context for an image of `image_len`.
    pub fn flash_target(&self, image_len: usize) -> FlashTarget {
        let ctx = self.session.lock().map(|s| s.safety).unwrap_or_default();
        FlashTarget {
            rom_size: ctx.expected_rom_size.unwrap_or(image_len),
            base_address: ctx.base_address,
            is_known_ecu: ctx.is_known_ecu,
            has_stock_backup: ctx.has_stock_backup,
            stock_written_first: ctx.stock_written_first,
            checksum_correction_enabled: ctx.checksum_correction_enabled,
        }
    }

    pub fn set_safety_context(&self, ctx: SafetyContext) {
        if let Ok(mut s) = self.session.lock() {
            s.safety = ctx;
        }
    }

    pub fn mark_stock_backup(&self) {
        if let Ok(mut s) = self.session.lock() {
            s.safety.has_stock_backup = true;
        }
    }

    pub fn mark_stock_written(&self) {
        if let Ok(mut s) = self.session.lock() {
            s.safety.stock_written_first = true;
        }
    }

    pub fn has_device(&self) -> bool {
        self.session
            .lock()
            .map(|s| s.bench.is_some())
            .unwrap_or(false)
    }

    pub fn cleanup_count(&self) -> usize {
        self.session.lock().map(|s| s.cleanup_count).unwrap_or(0)
    }

    pub fn stock_backup_sha256(&self) -> Option<String> {
        self.session
            .lock()
            .ok()
            .and_then(|s| s.stock_backup_sha256.clone())
    }

    pub fn stock_backup_bytes(&self) -> Option<Vec<u8>> {
        self.session
            .lock()
            .ok()
            .and_then(|s| s.stock_backup_bytes.clone())
    }

    pub fn last_dump_audit(&self) -> Option<DumpAuditReport> {
        self.session
            .lock()
            .ok()
            .and_then(|s| s.last_dump_audit.clone())
    }

    pub fn last_flash_audit(&self) -> Option<FlashAuditReport> {
        self.session
            .lock()
            .ok()
            .and_then(|s| s.last_flash_audit.clone())
    }

    pub fn recovery_journal_snapshot(&self) -> Option<RecoveryJournalSnapshot> {
        self.session.lock().ok().and_then(|s| {
            s.recovery_journal.as_ref().map(|j| RecoveryJournalSnapshot {
                target_ecm_id: j.checkpoint.target_ecm_id.clone(),
                target_rom_crc32: j.checkpoint.target_rom_crc32,
                total_rom_size: j.checkpoint.total_rom_size,
                active_sector_index: j.checkpoint.active_sector_index,
                bytes_written: j.checkpoint.bytes_written,
                stage: journal_stage_label(j.checkpoint.stage).to_string(),
            })
        })
    }
}

