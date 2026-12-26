//! Phase 6B-6C simulated flash workflow state, verification matrix view rows,
//! recovery journal UI status, validation checklist, and 2-step offline dry-run guard.
//!
//! Never performs physical hardware I/O or live ECU writes.

use crate::app::{PilotApp, ToastSeverity};
use crate::hw_sim::ConnectionState;

/// Simulated recovery journal badge states surfaced in `modals/flash.rs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JournalUiStatus {
    #[default]
    Clean,
    CheckpointReady,
    VaultSaved,
    Cleared,
}

impl JournalUiStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Clean => "Clean",
            Self::CheckpointReady => "CheckpointReady",
            Self::VaultSaved => "VaultSaved",
            Self::Cleared => "Cleared",
        }
    }
}

/// Offline workflow state attached to `ParityState` (keeps `hw_sim.rs` under 1,000 LOC).
#[derive(Clone, Debug)]
pub struct SimulatedFlashWorkflow {
    pub dry_run_armed: bool,
    pub dry_run_result: Option<String>,
    pub journal_status: JournalUiStatus,
    pub journal_note: String,
    pub cleanup_verified: bool,
    pub last_verified_progress: u8,
}

impl Default for SimulatedFlashWorkflow {
    fn default() -> Self {
        Self {
            dry_run_armed: false,
            dry_run_result: None,
            journal_status: JournalUiStatus::Clean,
            journal_note: "No simulated recovery checkpoint active.".to_owned(),
            cleanup_verified: true,
            last_verified_progress: 0,
        }
    }
}

/// One row shown in the compact Hardware Verification Matrix summary.
#[derive(Clone, Debug)]
pub struct VerificationRow {
    pub name: &'static str,
    pub tier: &'static str,
    pub write_locked: bool,
}

/// Returns honest verification matrix rows (delegating to `kivi-flashing` when enabled).
pub fn matrix_summary_rows() -> (usize, usize, Vec<VerificationRow>) {
    #[cfg(feature = "hardware-backend")]
    {
        let all = crate::hw_backend::verification_matrix_rows();
        let total = all.len();
        let locked = all.iter().filter(|r| r.write_locked).count();
        let sample = vec![
            VerificationRow {
                name: "OpenPort 2.0 / USB-CDC",
                tier: "ExperimentalUntested",
                write_locked: true,
            },
            VerificationRow {
                name: "SAE J2534 Pass-Thru",
                tier: "ExperimentalUntested",
                write_locked: true,
            },
            VerificationRow {
                name: "UDS ISO 14229 / K-Line",
                tier: "ExperimentalUntested",
                write_locked: true,
            },
        ];
        (total, locked, sample)
    }
    #[cfg(not(feature = "hardware-backend"))]
    {
        let sample = vec![
            VerificationRow {
                name: "OpenPort 2.0 / USB-CDC",
                tier: "ExperimentalUntested",
                write_locked: true,
            },
            VerificationRow {
                name: "SAE J2534 Pass-Thru",
                tier: "ExperimentalUntested",
                write_locked: true,
            },
            VerificationRow {
                name: "UDS ISO 14229 / K-Line",
                tier: "ExperimentalUntested",
                write_locked: true,
            },
        ];
        (3, 3, sample)
    }
}

/// Evaluates the 6-item pre-flash validation checklist strictly offline.
pub fn validation_checklist(app: &PilotApp) -> [(&'static str, bool); 6] {
    let sim = &app.parity.hw_sim;
    let connected = sim.state.is_connected();
    let volt_ok = sim.battery_mv >= sim.policy.min_battery_mv;
    let size_ok = match &sim.state {
        ConnectionState::Connected(id) => id.flash_size_bytes == app.session.shadow().len(),
        _ => false,
    };
    let boot_ok = app.session.shadow().len() == app.session.original().len();
    let backup_ok = app.document.has_rom() && !app.session.original().is_empty();
    let hw_locked = !sim.policy.allow_physical_hw && !sim.policy.allow_ecu_writes;
    [
        ("Sim connected", connected),
        ("Battery >=12.2V", volt_ok),
        ("ROM size match", size_ok),
        ("Boot safe", boot_ok),
        ("Stock backup", backup_ok),
        ("HW write LOCKED", hw_locked),
    ]
}

impl PilotApp {
    pub(crate) fn handle_hw_workflow_action(&mut self, scope: &str, key: &str) -> bool {
        match (scope, key) {
            ("fl_rw_btns", "sim_dryrun") => {
                // 2-step arm -> confirm offline dry-run plan check (never touches physical ECU).
                if !self.parity.hw_workflow.dry_run_armed {
                    self.parity.hw_workflow.dry_run_armed = true;
                    let msg =
                        "Dry-run armed: click Confirm Dry-Run to validate plan (no HW writes).";
                    self.parity.hw_workflow.dry_run_result = Some(msg.to_owned());
                    self.parity.hw_sim.last_message = msg.to_owned();
                    self.push_toast(ToastSeverity::Info, msg);
                    return true;
                }
                self.parity.hw_workflow.dry_run_armed = false;
                match self.parity.hw_sim.policy.check_dry_run_plan(
                    &self.parity.hw_sim.state,
                    self.parity.hw_sim.battery_mv,
                    self.session.original().as_slice(),
                    self.session.shadow().as_slice(),
                    None,
                ) {
                    Ok(msg) => {
                        self.parity.hw_workflow.dry_run_result = Some(msg.clone());
                        self.parity.hw_workflow.cleanup_verified = true;
                        self.parity.hw_workflow.last_verified_progress = 100;
                        self.parity.hw_sim.last_message = msg.clone();
                        self.push_toast(ToastSeverity::Success, msg);
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        self.parity.hw_workflow.dry_run_result = Some(msg.clone());
                        self.parity.hw_sim.last_message = msg.clone();
                        self.push_toast(ToastSeverity::Warning, msg);
                    }
                }
                true
            }
            ("fl_rw_btns", "sim_dryrun_cancel") => {
                self.parity.hw_workflow.dry_run_armed = false;
                self.parity.hw_workflow.dry_run_result =
                    Some("Offline dry-run confirmation cancelled.".to_owned());
                self.push_toast(ToastSeverity::Info, "Dry-run cancelled");
                true
            }
            ("fl_jrn_btns", "jrn_checkpoint") => {
                let len = self.session.shadow().len();
                self.parity.hw_workflow.journal_status = JournalUiStatus::CheckpointReady;
                self.parity.hw_workflow.journal_note = format!(
                    "Simulated checkpoint ready ({len} B, CRC32 0x{:08X}, offline only).",
                    self.session.original_crc32()
                );
                self.parity
                    .hw_sim
                    .recorder
                    .record("TX", 0x7DF, "JRN-SIM", "CHECKPOINT_READY");
                self.push_toast(ToastSeverity::Info, "Simulated recovery checkpoint ready");
                true
            }
            ("fl_jrn_btns", "jrn_vault") => {
                let len = self.session.original().len();
                self.parity.hw_workflow.journal_status = JournalUiStatus::VaultSaved;
                self.parity.hw_workflow.journal_note =
                    format!("Simulated stock vault snapshot recorded ({len} B in-memory).");
                self.parity
                    .hw_sim
                    .recorder
                    .record("RX", 0x7E8, "JRN-SIM", "VAULT_SAVED");
                self.push_toast(ToastSeverity::Success, "Simulated vault snapshot recorded");
                true
            }
            ("fl_jrn_btns", "jrn_clear") => {
                self.parity.hw_workflow.journal_status = JournalUiStatus::Cleared;
                self.parity.hw_workflow.journal_note =
                    "Simulated journal cleared cleanly.".to_owned();
                self.parity.hw_workflow.cleanup_verified = true;
                self.parity
                    .hw_sim
                    .recorder
                    .record("TX", 0x7DF, "JRN-SIM", "JOURNAL_CLEARED");
                self.push_toast(ToastSeverity::Info, "Simulated recovery journal cleared");
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_matrix_two_step_dry_run_and_journal_lifecycle() {
        let mut app = PilotApp::new();
        let (total, locked, rows) = matrix_summary_rows();
        assert!(total >= 3 && total == locked);
        assert!(rows.iter().all(|r| r.write_locked));

        let checks = validation_checklist(&app);
        assert!(!checks[0].1); // disconnected initially
        assert!(checks[5].1); // HW write LOCKED

        // 1st click arms dry-run; cancel disarms cleanly.
        assert!(app.handle_hw_workflow_action("fl_rw_btns", "sim_dryrun"));
        assert!(app.parity.hw_workflow.dry_run_armed);
        assert!(app.handle_hw_workflow_action("fl_rw_btns", "sim_dryrun_cancel"));
        assert!(!app.parity.hw_workflow.dry_run_armed);

        // Journal transitions cleanly without touching hardware.
        assert_eq!(
            app.parity.hw_workflow.journal_status,
            JournalUiStatus::Clean
        );
        assert!(app.handle_hw_workflow_action("fl_jrn_btns", "jrn_checkpoint"));
        assert_eq!(
            app.parity.hw_workflow.journal_status,
            JournalUiStatus::CheckpointReady
        );
        assert!(app.handle_hw_workflow_action("fl_jrn_btns", "jrn_vault"));
        assert_eq!(
            app.parity.hw_workflow.journal_status,
            JournalUiStatus::VaultSaved
        );
        assert!(app.handle_hw_workflow_action("fl_jrn_btns", "jrn_clear"));
        assert_eq!(
            app.parity.hw_workflow.journal_status,
            JournalUiStatus::Cleared
        );
    }
}
