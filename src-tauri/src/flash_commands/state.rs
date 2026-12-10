use super::types::{
    AttachedBench, DumpAuditReport, FlashAuditReport, FlashExtendedPolicy,
    RecoveryJournalSnapshot, SafetyContext, TransportChoice,
};
use crate::commands::lock_or_err;
use kivi_flashing::device::Device;
use kivi_flashing::flash_safety::FlashTarget;
use kivi_flashing::flight_recorder::BusFlightRecorder;
use kivi_flashing::hardware_kernel_session::SharedDevice;
use kivi_flashing::j2534_types::{tx_flags, PassThruMsg, ProtocolId};
use kivi_flashing::kernel_session::KernelSession;
use kivi_flashing::recovery_journal::{JournalStage, RecoveryJournalManager};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub(super) struct FlashSessionState {
    pub(super) bench: Option<AttachedBench>,
    pub(super) cleanup_count: usize,
    pub(super) transport: Option<TransportChoice>,
    pub(super) safety: SafetyContext,
    pub(super) extended_policy: FlashExtendedPolicy,
    pub(super) active_io_controls: Vec<(u32, u16)>,
    pub(super) selected_seed_key_algo: Option<String>,
    pub(super) stock_backup_bytes: Option<Vec<u8>>,
    pub(super) stock_backup_sha256: Option<String>,
    pub(super) last_flashed_bytes: Option<Vec<u8>>,
    pub(super) recovery_journal: Option<RecoveryJournalManager>,
    pub(super) last_dump_audit: Option<DumpAuditReport>,
    pub(super) last_flash_audit: Option<FlashAuditReport>,
    pub(super) configured_tx_can_id: Option<u32>,
    pub(super) configured_rx_can_id: Option<u32>,
}

impl FlashSessionState {
    pub(super) fn effective_tx_can_id(&self) -> u32 {
        self.configured_tx_can_id.unwrap_or(0x07E0)
    }

    pub(super) fn reset_hardware_session(&mut self) {
        let pending_controls = std::mem::take(&mut self.active_io_controls);
        if let Some(mut old) = self.bench.take() {
            if !pending_controls.is_empty() && !old.device.is_mock() {
                let proto = old
                    .device
                    .connected_protocol()
                    .unwrap_or(ProtocolId::Iso15765);
                let use_prefix = old.device.uses_can_id_prefix()
                    && (proto.is_iso15765() || matches!(proto, ProtocolId::Can));
                for (tx_can_id, did) in pending_controls {
                    let mut entry_flags = 0u32;
                    if use_prefix {
                        if proto.is_iso15765() {
                            entry_flags |= tx_flags::ISO15765_FRAME_PAD;
                        }
                        if tx_can_id > 0x7FF {
                            entry_flags |= tx_flags::CAN_29BIT_ID;
                        }
                    }
                    let mut pdu = Vec::with_capacity(8);
                    if use_prefix {
                        pdu.extend_from_slice(&tx_can_id.to_be_bytes());
                    }
                    pdu.extend_from_slice(&[0x2F, (did >> 8) as u8, (did & 0xFF) as u8, 0x00]);
                    let msg = PassThruMsg::with_flags(proto, entry_flags, pdu);
                    let _ = old.device.send(&msg);
                    let _ = old.device.receive();
                }
            }
            let _ = old.device.close();
        }
        self.cleanup_count = 0;
        self.transport = None;
        self.safety = SafetyContext::default();
        self.extended_policy = FlashExtendedPolicy::default();
        self.selected_seed_key_algo = None;
        self.stock_backup_bytes = None;
        self.stock_backup_sha256 = None;
        self.last_flashed_bytes = None;
        self.recovery_journal = None;
        self.last_dump_audit = None;
        self.last_flash_audit = None;
        self.configured_tx_can_id = None;
        self.configured_rx_can_id = None;
    }
}

/// Owns the attached flash transport, safety unlock gate, and bus flight recorder.
#[derive(Clone)]
pub struct FlashEngineState {
    pub(super) session: Arc<Mutex<FlashSessionState>>,
    pub(super) flight_recorder: Arc<BusFlightRecorder>,
    pub(super) allow_experimental_write: Arc<AtomicBool>,
    pub(super) flash_in_progress: Arc<AtomicBool>,
    pub(super) recovery_dir: Arc<Mutex<Option<PathBuf>>>,
}

impl Default for FlashEngineState {
    fn default() -> Self {
        Self {
            session: Arc::new(Mutex::new(FlashSessionState::default())),
            flight_recorder: Arc::new(BusFlightRecorder::default()),
            allow_experimental_write: Arc::new(AtomicBool::new(false)),
            flash_in_progress: Arc::new(AtomicBool::new(false)),
            recovery_dir: Arc::new(Mutex::new(None)),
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

    /// Returns the kind of hardware transport currently attached, if any (non-blocking during flash).
    pub fn selected_transport(&self) -> Option<TransportChoice> {
        self.session.try_lock().ok().and_then(|s| s.transport)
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
    ///
    /// Fails fast if a flash operation is in progress and re-checks under the session lock so a
    /// concurrent flash cannot have its transport torn out from under it.
    pub fn try_detach(&self) -> Result<(), String> {
        let mut s = self.lock_session_for_mutation("detach flash transport")?;
        s.reset_hardware_session();
        Ok(())
    }

    /// Best-effort detach wrapper for callers that do not surface a result.
    pub fn detach(&self) {
        let _ = self.try_detach();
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
        self.session.try_lock().ok().and_then(|s| {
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


pub(crate) struct FlashInProgressGuard {
    flag: Arc<AtomicBool>,
}

impl Drop for FlashInProgressGuard {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Release);
    }
}

impl FlashEngineState {
    /// Returns `true` when an active flash transaction holds the hardware write lock.
    pub fn is_flash_in_progress(&self) -> bool {
        self.flash_in_progress.load(Ordering::Acquire)
    }

    /// Non-blocking check returning `true` if a physical transport or bench session is attached
    /// (conservatively returns `true` when the session mutex is currently contended).
    pub fn is_transport_attached_nonblocking(&self) -> bool {
        match self.session.try_lock() {
            Ok(guard) => guard.transport.is_some() || guard.bench.is_some(),
            Err(_) => true,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_transport_choice_for_test(&self, choice: Option<TransportChoice>) {
        if let Ok(mut guard) = self.session.lock() {
            guard.transport = choice;
        }
    }

    /// Fast-fails if `is_flash_in_progress()` is already set (avoiding blocking behind a
    /// long-running flash that holds `self.session`), then acquires `self.session` and
    /// re-checks `is_flash_in_progress()` under the lock to close the TOCTOU window.
    pub(super) fn lock_session_for_mutation(
        &self,
        what: &str,
    ) -> Result<std::sync::MutexGuard<'_, FlashSessionState>, String> {
        if self.is_flash_in_progress() {
            return Err(format!(
                "Cannot {what} while an ECU flash operation is in progress."
            ));
        }
        let guard = lock_or_err(&self.session, "flash_session")?;
        if self.is_flash_in_progress() {
            return Err(format!(
                "Cannot {what} while an ECU flash operation is in progress."
            ));
        }
        Ok(guard)
    }

    pub(crate) fn acquire_flash_guard(&self) -> Result<FlashInProgressGuard, String> {
        self.flash_in_progress
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| FlashInProgressGuard {
                flag: Arc::clone(&self.flash_in_progress),
            })
            .map_err(|_| "Another ECU flash operation is already in progress.".to_string())
    }

    /// Configures the root directory used for atomic flash recovery journals and backup vault files.
    pub fn set_recovery_dir(&self, dir: PathBuf) {
        let mut g = self.recovery_dir.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(dir);
    }

    pub fn recovery_dir(&self) -> Option<PathBuf> {
        let g = self.recovery_dir.lock().unwrap_or_else(|e| e.into_inner());
        g.clone()
    }

    pub fn recovery_journal_path(&self) -> Option<PathBuf> {
        self.recovery_dir().map(|d| d.join("active.journal"))
    }

    pub fn backup_vault_dir(&self) -> Option<PathBuf> {
        self.recovery_dir().map(|d| d.join("vault"))
    }

    pub(crate) fn record_active_io_control(&self, tx_can_id: u32, did: u16) {
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if !s.active_io_controls.contains(&(tx_can_id, did)) {
            s.active_io_controls.push((tx_can_id, did));
        }
    }

    pub(crate) fn clear_active_io_control(&self, tx_can_id: u32, did: u16) {
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        s.active_io_controls
            .retain(|&(id, d)| !(id == tx_can_id && d == did));
    }

    pub(crate) fn take_active_io_controls(&self) -> Vec<(u32, u16)> {
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut s.active_io_controls)
    }
}

#[cfg(test)]
mod flash_guard_tests {
    use super::*;

    /// `lock_session_for_mutation` must refuse while the flash flag is held, and must not
    /// hand out the guard. This is the check that used to run *before* the lock.
    #[test]
    fn session_mutation_is_refused_while_a_flash_holds_the_flag() {
        let state = FlashEngineState::default();
        let guard = state.acquire_flash_guard().expect("acquire flash guard");
        let err = match state.lock_session_for_mutation("modify the flash safety context") {
            Ok(_) => panic!("must refuse while flashing"),
            Err(err) => err,
        };
        assert!(err.contains("while an ECU flash operation is in progress"), "{err}");
        drop(guard);
        assert!(state.lock_session_for_mutation("modify the flash safety context").is_ok());
    }

    /// A concurrent `acquire_flash_guard` cannot start while a mutation holds the session
    /// lock; the mutation sees the flag only after the flash guard has been released.
    #[test]
    fn only_one_flash_guard_can_be_held_at_a_time() {
        let state = FlashEngineState::default();
        let first = state.acquire_flash_guard().expect("first");
        assert!(state.acquire_flash_guard().is_err());
        assert!(state.is_flash_in_progress());
        drop(first);
        assert!(!state.is_flash_in_progress(), "dropping the guard clears the flag");
    }

    /// `detach` / `try_detach` must refuse while a flash holds the flag and even when
    /// `self.session` is already locked by the running flash (no deadlock / hang).
    #[test]
    fn detach_does_not_tear_down_a_running_flash() {
        let state = FlashEngineState::default();
        let guard = state.acquire_flash_guard().expect("acquire");
        state.set_transport_choice_for_test(Some(TransportChoice::OpenPort2));

        // Simulate a running flash holding the session mutex concurrently:
        // both `lock_session_for_mutation` and `try_detach` must fast-fail without blocking.
        let held_session = state.session.lock().expect("lock session");
        assert!(state.lock_session_for_mutation("clear journal").is_err());
        assert!(state.try_detach().is_err());
        drop(held_session);

        assert!(state.try_detach().is_err());
        state.detach();
        let still_selected = state
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .transport
            .is_some();
        assert!(still_selected, "detach must leave the transport in place mid-flash");
        drop(guard);
        assert!(state.try_detach().is_ok());
        assert!(state
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .transport
            .is_none());
    }
}
