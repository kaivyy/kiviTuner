//! Phase 6B-6A simulated hardware abstraction, safety gates, and redacted flight recorder.
//!
//! Safety invariants:
//! - Pure safe Rust (`#![forbid(unsafe_code)]`), zero external/hardware/network dependencies.
//! - Mirrors `kivi-protocol` and `kivi-flashing::flash_safety` contracts while keeping
//!   `tokio`, `serialport`, `kivi-protocol`, and `kivi-flashing` outside the offline binary.
//! - Physical hardware access, flashing, security-access (`0x27`), actuator control (`0x2F`),
//!   and raw diagnostic writes remain unconditionally blocked at runtime.
//! - The background simulator thread is spawned lazily ONLY on explicit simulator connect and
//!   never ticks or wakes the event loop while disconnected.

use std::collections::VecDeque;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use kivi_core::flash_target::{describe_flash_target, is_block_write_safe};
use kivi_core::sector::{plan_differential_flash, total_bytes_to_flash};

use crate::file_workflow::{write_bytes_atomic, SaveError};

pub const MAX_FLIGHT_FRAMES: usize = 512;
pub const MIN_SAFE_BATTERY_MV: u32 = 12_200;
const SIM_TIMEOUT_MS: u64 = 1_500;

/// Transport selector separating simulator bench from blocked physical backends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub enum TransportKind {
    #[default]
    SimulatorBench,
    PhysicalJ2534Blocked,
    PhysicalSerialBlocked,
    PhysicalCanBlocked,
    PhysicalBleBlocked,
}

#[allow(dead_code)]
impl TransportKind {
    pub const fn is_physical(self) -> bool {
        !matches!(self, Self::SimulatorBench)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::SimulatorBench => "Simulator Bench (Offline)",
            Self::PhysicalJ2534Blocked => "J2534 PassThru (Blocked)",
            Self::PhysicalSerialBlocked => "Serial K-Line (Blocked)",
            Self::PhysicalCanBlocked => "CAN Adapter (Blocked)",
            Self::PhysicalBleBlocked => "Bluetooth/Wi-Fi (Blocked)",
        }
    }
}

/// Fault-injection modes for offline qualification of error and recovery paths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SimFault {
    #[default]
    None,
    Timeout,
    UnexpectedDisconnect,
    TransportFailure,
    InvalidResponse,
    DeviceUnavailable,
}

impl SimFault {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Timeout,
        Self::UnexpectedDisconnect,
        Self::TransportFailure,
        Self::InvalidResponse,
        Self::DeviceUnavailable,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "Nominal",
            Self::Timeout => "Timeout",
            Self::UnexpectedDisconnect => "Disconnect",
            Self::TransportFailure => "Transport Fail",
            Self::InvalidResponse => "Invalid Resp",
            Self::DeviceUnavailable => "Unavailable",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "sim_flt_none",
            Self::Timeout => "sim_flt_timeout",
            Self::UnexpectedDisconnect => "sim_flt_disc",
            Self::TransportFailure => "sim_flt_tx",
            Self::InvalidResponse => "sim_flt_bad",
            Self::DeviceUnavailable => "sim_flt_unavail",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub enum SimMode {
    #[default]
    Nominal,
    SlowBus,
    UnstableLink,
}

/// Synthetic-only bench ECU identity (never carries real VIN or customer metadata).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcuIdentity {
    pub part_number: String,
    pub sw_version: String,
    pub protocol: String,
    pub flash_size_bytes: usize,
    pub vin_redacted: String,
    pub is_simulator: bool,
}

impl EcuIdentity {
    pub fn synthetic(flash_size_bytes: usize) -> Self {
        Self {
            part_number: "SIM-BENCH-ME7-001".to_owned(),
            sw_version: "SIM-1.0.0".to_owned(),
            protocol: "UDS-ISO15765-SIM".to_owned(),
            flash_size_bytes,
            vin_redacted: "SIM**************".to_owned(),
            is_simulator: true,
        }
    }
}

/// Connection lifecycle mirrored from production `kivi-protocol::session`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ConnectionState {
    #[default]
    Disconnected,
    Connecting {
        op_id: u64,
    },
    Connected(EcuIdentity),
    Reading {
        op_id: u64,
        progress_pct: u8,
    },
    Faulted(SimFault),
    Cancelled,
}

impl ConnectionState {
    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Connected(_) | Self::Reading { .. })
    }

    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Connecting { .. } | Self::Reading { .. })
    }

    pub fn short_label(&self) -> String {
        match self {
            Self::Disconnected => "DISCONNECTED".to_owned(),
            Self::Connecting { .. } => "CONNECTING...".to_owned(),
            Self::Connected(id) => format!("SIM CONNECTED ({})", id.part_number),
            Self::Reading { progress_pct, .. } => format!("SIM READING ({progress_pct}%)"),
            Self::Faulted(f) => format!("FAULT: {}", f.label()),
            Self::Cancelled => "CANCELLED".to_owned(),
        }
    }
}

/// Safety errors mirroring `kivi-flashing::flash_safety`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum FlashSafetyError {
    PhysicalHardwareDisabled,
    WriteOperationBlocked,
    NotConnected,
    LowBatteryVoltage { mv: u32, min_mv: u32 },
    TargetSizeMismatch { doc_bytes: usize, ecu_bytes: usize },
    RawDiagWriteBlocked { sid: u8 },
    SectorPlanFailed(String),
    UnsafeBootBlock { index: usize },
}

impl fmt::Display for FlashSafetyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PhysicalHardwareDisabled => {
                write!(
                    f,
                    "Physical hardware access is disabled (Phase 6B-6B/6C gate)"
                )
            }
            Self::WriteOperationBlocked => {
                write!(
                    f,
                    "ECU write/flash/security-access blocked in offline/sim build"
                )
            }
            Self::NotConnected => write!(f, "Simulator transport is not connected"),
            Self::LowBatteryVoltage { mv, min_mv } => {
                write!(f, "Battery voltage {mv} mV below safe floor {min_mv} mV")
            }
            Self::TargetSizeMismatch {
                doc_bytes,
                ecu_bytes,
            } => write!(
                f,
                "Document size ({doc_bytes} B) mismatches target ECU ({ecu_bytes} B)"
            ),
            Self::RawDiagWriteBlocked { sid } => {
                write!(
                    f,
                    "Diagnostic write/security SID 0x{sid:02X} blocked by firewall"
                )
            }
            Self::SectorPlanFailed(msg) => write!(f, "Differential sector plan error: {msg}"),
            Self::UnsafeBootBlock { index } => {
                write!(f, "Flash block #{index} is protected (boot/NVM region)")
            }
        }
    }
}

/// Policy enforcing strict separation of read-only simulation vs blocked writes.
#[derive(Clone, Debug)]
pub struct FlashSafetyPolicy {
    pub allow_physical_hw: bool,
    #[allow(dead_code)]
    pub allow_ecu_writes: bool,
    pub min_battery_mv: u32,
}

impl Default for FlashSafetyPolicy {
    fn default() -> Self {
        Self {
            allow_physical_hw: false,
            allow_ecu_writes: false,
            min_battery_mv: MIN_SAFE_BATTERY_MV,
        }
    }
}

impl FlashSafetyPolicy {
    /// Always rejects physical hardware attachment during Phase 6B-6A.
    pub fn authorize_transport(&self, kind: TransportKind) -> Result<(), FlashSafetyError> {
        if kind.is_physical() || self.allow_physical_hw {
            return Err(FlashSafetyError::PhysicalHardwareDisabled);
        }
        Ok(())
    }

    /// Always rejects live ECU write, flashing, or security-access operations.
    #[cfg(test)]
    pub fn authorize_write(&self) -> Result<(), FlashSafetyError> {
        let _ = self.allow_ecu_writes;
        Err(FlashSafetyError::WriteOperationBlocked)
    }

    /// Executes a non-mutating pre-flash dry-run plan check against `kivi-core`.
    pub fn check_dry_run_plan(
        &self,
        conn: &ConnectionState,
        battery_mv: u32,
        original: &[u8],
        shadow: &[u8],
        jedec_chip_id: Option<u32>,
    ) -> Result<String, FlashSafetyError> {
        let identity = match conn {
            ConnectionState::Connected(id) => id,
            _ => return Err(FlashSafetyError::NotConnected),
        };
        if battery_mv < self.min_battery_mv {
            return Err(FlashSafetyError::LowBatteryVoltage {
                mv: battery_mv,
                min_mv: self.min_battery_mv,
            });
        }
        if shadow.len() != identity.flash_size_bytes || original.len() != shadow.len() {
            return Err(FlashSafetyError::TargetSizeMismatch {
                doc_bytes: shadow.len(),
                ecu_bytes: identity.flash_size_bytes,
            });
        }
        let sector_size = 4096usize.min(shadow.len().max(1));
        let sector_count = shadow.len().div_ceil(sector_size).max(1);
        let sector_sizes = vec![sector_size; sector_count];
        let plan = plan_differential_flash(original, shadow, &sector_sizes)
            .map_err(|e| FlashSafetyError::SectorPlanFailed(e.to_string()))?;
        let dirty_sectors = plan.iter().filter(|s| s.is_modified).count();
        let flash_bytes = total_bytes_to_flash(&plan);
        let mut chip_note = String::new();
        if let Some(cid) = jedec_chip_id {
            if let Ok(info) = describe_flash_target(cid) {
                for (i, blk) in info.blocks.iter().enumerate() {
                    let blk_start = u64::from(blk.start_address);
                    let blk_end = blk_start.saturating_add(u64::from(blk.length));
                    let touches_dirty = plan.iter().any(|s| {
                        let s_start = u64::from(s.start_address);
                        let s_end = s_start.saturating_add(s.length as u64);
                        s.is_modified && s_start < blk_end && s_end > blk_start
                    });
                    if !is_block_write_safe(blk) && touches_dirty {
                        return Err(FlashSafetyError::UnsafeBootBlock { index: i });
                    }
                }
                let safe_cnt = info
                    .blocks
                    .iter()
                    .filter(|b| is_block_write_safe(b))
                    .count();
                chip_note = format!(
                    " | {} ({safe_cnt}/{} writable blocks)",
                    info.model_name,
                    info.blocks.len()
                );
            }
        }
        Ok(format!(
            "DRY-RUN PASS (writes STILL BLOCKED): {dirty_sectors}/{} dirty sectors ({flash_bytes} B), batt {:.1} V{chip_note}",
            plan.len(),
            f64::from(battery_mv) / 1000.0
        ))
    }
}

/// Firewall separating read-only diagnostics from write/security/control UDS SIDs.
#[derive(Clone, Copy, Debug, Default)]
pub struct DiagFirewallPolicy;

impl DiagFirewallPolicy {
    pub fn check_uds_sid(&self, sid: u8) -> Result<(), FlashSafetyError> {
        let forbidden = matches!(
            sid,
            0x11 | 0x27 | 0x2E | 0x2F | 0x31 | 0x34 | 0x35 | 0x36 | 0x37 | 0x3D
        );
        if forbidden {
            return Err(FlashSafetyError::RawDiagWriteBlocked { sid });
        }
        Ok(())
    }
}

/// One redacted CAN/UDS/OBD flight-recorder entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BusFrame {
    pub seq: u64,
    pub timestamp_ms: u64,
    pub dir: &'static str,
    pub arb_id: u32,
    pub protocol: &'static str,
    pub payload_redacted: String,
}

/// Redacts VIN-like 17-char identifiers and secret/token/password patterns before logging.
pub fn redact_sensitive_payload(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for token in raw.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        let is_secret = lower.contains("key=")
            || lower.contains("token=")
            || lower.contains("secret=")
            || lower.contains("pass=")
            || lower.contains("bearer");
        let is_vin = token.len() == 17
            && token.bytes().all(|b| b.is_ascii_alphanumeric())
            && token.bytes().any(|b| b.is_ascii_alphabetic())
            && token.bytes().any(|b| b.is_ascii_digit());
        if !out.is_empty() {
            out.push(' ');
        }
        if is_secret {
            out.push_str("[REDACTED]");
        } else if is_vin {
            out.push_str(&token[..3]);
            out.push_str("**************");
        } else {
            out.push_str(token);
        }
    }
    out
}

/// Bounded flight recorder supporting sanitized offline `.ASC` and `.JSONL` export.
#[derive(Clone, Debug)]
pub struct FlightRecorder {
    frames: VecDeque<BusFrame>,
    next_seq: u64,
    max_frames: usize,
}

impl Default for FlightRecorder {
    fn default() -> Self {
        Self {
            frames: VecDeque::new(),
            next_seq: 1,
            max_frames: MAX_FLIGHT_FRAMES,
        }
    }
}

impl FlightRecorder {
    pub fn record(&mut self, dir: &'static str, arb_id: u32, protocol: &'static str, raw: &str) {
        if self.frames.len() >= self.max_frames {
            self.frames.pop_front();
        }
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.frames.push_back(BusFrame {
            seq,
            timestamp_ms: seq.saturating_mul(25),
            dir,
            arb_id,
            protocol,
            payload_redacted: redact_sensitive_payload(raw),
        });
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn clear(&mut self) {
        self.frames.clear();
    }

    pub fn recent_lines(&self, limit: usize) -> Vec<String> {
        let skip = self.frames.len().saturating_sub(limit);
        self.frames
            .iter()
            .skip(skip)
            .map(|f| {
                format!(
                    "#{} {} 0x{:03X} [{}] {}",
                    f.seq, f.dir, f.arb_id, f.protocol, f.payload_redacted
                )
            })
            .collect()
    }

    pub fn to_asc(&self) -> String {
        let mut s = String::from(
            "date 1970-01-01 00:00:00\nbase hex  timestamps absolute\n// kiviTuner offline simulator (redacted, deterministic header)\n",
        );
        for f in &self.frames {
            let secs = f.timestamp_ms as f64 / 1000.0;
            let d = if f.dir == "TX" { "Tx" } else { "Rx" };
            s.push_str(&format!(
                "{secs:8.3} 1  {:03X}  {d}  // {} {}\n",
                f.arb_id, f.protocol, f.payload_redacted
            ));
        }
        s
    }

    pub fn to_jsonl(&self) -> String {
        let mut s = String::new();
        for f in &self.frames {
            let obj = serde_json::json!({
                "seq": f.seq,
                "t_ms": f.timestamp_ms,
                "dir": f.dir,
                "id": format!("0x{:03X}", f.arb_id),
                "proto": f.protocol,
                "payload": f.payload_redacted,
            });
            if let Ok(line) = serde_json::to_string(&obj) {
                s.push_str(&line);
                s.push('\n');
            }
        }
        s
    }

    pub fn export_asc_atomic(&self, dest: &Path, overwrite: bool) -> Result<usize, SaveError> {
        write_bytes_atomic(self.to_asc().as_bytes(), None, dest, overwrite)
    }

    pub fn export_jsonl_atomic(&self, dest: &Path, overwrite: bool) -> Result<usize, SaveError> {
        write_bytes_atomic(self.to_jsonl().as_bytes(), None, dest, overwrite)
    }
}

/// Deterministic simulated telemetry sample for `modals/telemetry.rs`.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct SimTelemetryTick {
    pub seq: u64,
    pub rpm: f64,
    pub map_kpa: f64,
    pub afr: f64,
    pub ect_c: f64,
    pub tps_pct: f64,
    pub batt_v: f64,
}

enum SimCmd {
    Connect {
        op_id: u64,
        flash_size: usize,
        fault: SimFault,
        mode: SimMode,
        cancel: Arc<AtomicBool>,
        reply: Sender<SimEvent>,
    },
    ReadRom {
        op_id: u64,
        total_bytes: usize,
        fault: SimFault,
        cancel: Arc<AtomicBool>,
        reply: Sender<SimEvent>,
    },
    DiagQuery {
        op_id: u64,
        protocol: &'static str,
        sid: u8,
        payload: String,
        fault: SimFault,
        cancel: Arc<AtomicBool>,
        reply: Sender<SimEvent>,
    },
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum SimEvent {
    Connected {
        op_id: u64,
        identity: EcuIdentity,
    },
    ReadProgress {
        op_id: u64,
        pct: u8,
    },
    ReadComplete {
        op_id: u64,
        bytes_read: usize,
    },
    DiagResponse {
        op_id: u64,
        protocol: &'static str,
        response: String,
    },
    Fault {
        op_id: u64,
        fault: SimFault,
        message: String,
    },
    Cancelled {
        op_id: u64,
    },
}

fn execute_sim_cmd(cmd: SimCmd) {
    match cmd {
        SimCmd::Connect {
            op_id,
            flash_size,
            fault,
            mode,
            cancel,
            reply,
        } => {
            let start = Instant::now();
            let delay = match mode {
                SimMode::Nominal => 15,
                SimMode::SlowBus => 90,
                SimMode::UnstableLink => 40,
            };
            thread::sleep(Duration::from_millis(delay));
            if cancel.load(Ordering::Relaxed) {
                let _ = reply.send(SimEvent::Cancelled { op_id });
                return;
            }
            if start.elapsed() > Duration::from_millis(SIM_TIMEOUT_MS) || fault == SimFault::Timeout
            {
                let _ = reply.send(SimEvent::Fault {
                    op_id,
                    fault: SimFault::Timeout,
                    message: "Simulated connect timed out".to_owned(),
                });
                return;
            }
            match fault {
                SimFault::None => {
                    let _ = reply.send(SimEvent::Connected {
                        op_id,
                        identity: EcuIdentity::synthetic(flash_size),
                    });
                }
                other => {
                    let _ = reply.send(SimEvent::Fault {
                        op_id,
                        fault: other,
                        message: format!("Simulated connect fault: {}", other.label()),
                    });
                }
            }
        }
        SimCmd::ReadRom {
            op_id,
            total_bytes,
            fault,
            cancel,
            reply,
        } => {
            for step in 1..=4u8 {
                if cancel.load(Ordering::Relaxed) {
                    let _ = reply.send(SimEvent::Cancelled { op_id });
                    return;
                }
                thread::sleep(Duration::from_millis(12));
                if step == 2 && fault != SimFault::None {
                    let _ = reply.send(SimEvent::Fault {
                        op_id,
                        fault,
                        message: format!("Simulated ROM read aborted: {}", fault.label()),
                    });
                    return;
                }
                let _ = reply.send(SimEvent::ReadProgress {
                    op_id,
                    pct: step * 25,
                });
            }
            let _ = reply.send(SimEvent::ReadComplete {
                op_id,
                bytes_read: total_bytes,
            });
        }
        SimCmd::DiagQuery {
            op_id,
            protocol,
            sid,
            payload,
            fault,
            cancel,
            reply,
        } => {
            thread::sleep(Duration::from_millis(10));
            if cancel.load(Ordering::Relaxed) {
                let _ = reply.send(SimEvent::Cancelled { op_id });
                return;
            }
            if fault != SimFault::None {
                let _ = reply.send(SimEvent::Fault {
                    op_id,
                    fault,
                    message: format!("{protocol} fault: {}", fault.label()),
                });
                return;
            }
            let response = match sid {
                0x01 => "41 0C 1F 40  (SIM RPM=2000, ECT=86C, BATT=13.8V)".to_owned(),
                0x22 => "62 F1 90  53 49 4D 2A  (SIM CAL-ID: SIM-1.0.0)".to_owned(),
                0x03 => "43 00  (SIM 0 stored DTCs)".to_owned(),
                _ => format!(
                    "SIM-ECHO [{protocol}] {}",
                    redact_sensitive_payload(&payload)
                ),
            };
            let _ = reply.send(SimEvent::DiagResponse {
                op_id,
                protocol,
                response,
            });
        }
        SimCmd::Shutdown => {}
    }
}

/// Complete Phase 6B-6A simulated hardware subsystem owned by `PilotApp`.
/// Spawns NO thread until an explicit simulator operation is requested.
pub struct SimulatedTransport {
    pub transport: TransportKind,
    pub state: ConnectionState,
    pub mode: SimMode,
    pub fault: SimFault,
    pub policy: FlashSafetyPolicy,
    pub firewall: DiagFirewallPolicy,
    pub recorder: FlightRecorder,
    pub last_message: String,
    pub terminal_input: String,
    pub telemetry_seq: u64,
    pub battery_mv: u32,
    active_op_id: u64,
    cancel: Arc<AtomicBool>,
    tx: Option<Sender<SimCmd>>,
    rx: Option<Receiver<SimEvent>>,
    worker: Option<JoinHandle<()>>,
}

impl Default for SimulatedTransport {
    fn default() -> Self {
        Self {
            transport: TransportKind::SimulatorBench,
            state: ConnectionState::Disconnected,
            mode: SimMode::Nominal,
            fault: SimFault::None,
            policy: FlashSafetyPolicy::default(),
            firewall: DiagFirewallPolicy,
            recorder: FlightRecorder::default(),
            last_message: "Simulator idle. Physical hardware remains blocked.".to_owned(),
            terminal_input: "01 0C".to_owned(),
            telemetry_seq: 0,
            battery_mv: 13_400,
            active_op_id: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            tx: None,
            rx: None,
            worker: None,
        }
    }
}

impl Drop for SimulatedTransport {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(SimCmd::Shutdown);
        }
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl SimulatedTransport {
    fn ensure_worker(&mut self) -> &Sender<SimCmd> {
        if self.tx.is_none() {
            let (tx, rx) = mpsc::channel::<SimCmd>();
            let handle = thread::spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    if matches!(cmd, SimCmd::Shutdown) {
                        break;
                    }
                    execute_sim_cmd(cmd);
                }
            });
            self.tx = Some(tx);
            self.worker = Some(handle);
        }
        self.tx.as_ref().expect("simulator worker ready")
    }

    pub fn has_worker(&self) -> bool {
        self.worker.is_some()
    }

    pub fn connect_simulator(&mut self, flash_size: usize) -> Result<u64, FlashSafetyError> {
        self.policy.authorize_transport(self.transport)?;
        self.cancel_active();
        let op_id = self.active_op_id.wrapping_add(1);
        self.active_op_id = op_id;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Arc::clone(&cancel);
        let (reply, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.state = ConnectionState::Connecting { op_id };
        self.last_message = format!("Connecting simulator ({})...", self.fault.label());
        self.recorder
            .record("TX", 0x7DF, "SIM", "CONNECT UDS-ISO15765-SIM");
        let fault = self.fault;
        let mode = self.mode;
        let tx = self.ensure_worker();
        let _ = tx.send(SimCmd::Connect {
            op_id,
            flash_size,
            fault,
            mode,
            cancel,
            reply,
        });
        Ok(op_id)
    }

    pub fn disconnect(&mut self) {
        self.cancel_active();
        self.state = ConnectionState::Disconnected;
        self.last_message = "Simulator disconnected cleanly.".to_owned();
        self.recorder.record("TX", 0x7DF, "SIM", "DISCONNECT");
    }

    pub fn cancel_active(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.active_op_id = self.active_op_id.wrapping_add(1);
        self.rx = None;
        if self.state.is_busy() {
            self.state = ConnectionState::Cancelled;
            self.last_message = "Active simulator operation cancelled.".to_owned();
            self.recorder.record("TX", 0x7DF, "SIM", "CANCEL");
        }
    }

    pub fn start_simulated_read(&mut self, total_bytes: usize) -> Result<u64, FlashSafetyError> {
        if !self.state.is_connected() {
            return Err(FlashSafetyError::NotConnected);
        }
        let op_id = self.active_op_id.wrapping_add(1);
        self.active_op_id = op_id;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Arc::clone(&cancel);
        let (reply, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.state = ConnectionState::Reading {
            op_id,
            progress_pct: 0,
        };
        self.recorder
            .record("TX", 0x7E0, "UDS-SIM", &format!("READ_ROM {total_bytes}B"));
        let fault = self.fault;
        let tx = self.ensure_worker();
        let _ = tx.send(SimCmd::ReadRom {
            op_id,
            total_bytes,
            fault,
            cancel,
            reply,
        });
        Ok(op_id)
    }

    pub fn send_diag_query(
        &mut self,
        protocol: &'static str,
        sid: u8,
        payload: &str,
    ) -> Result<u64, FlashSafetyError> {
        self.firewall.check_uds_sid(sid)?;
        if !self.state.is_connected() {
            return Err(FlashSafetyError::NotConnected);
        }
        let op_id = self.active_op_id.wrapping_add(1);
        self.active_op_id = op_id;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Arc::clone(&cancel);
        let (reply, rx) = mpsc::channel();
        self.rx = Some(rx);
        let clean = redact_sensitive_payload(payload);
        self.recorder.record("TX", 0x7E0, protocol, &clean);
        let fault = self.fault;
        let tx = self.ensure_worker();
        let _ = tx.send(SimCmd::DiagQuery {
            op_id,
            protocol,
            sid,
            payload: clean,
            fault,
            cancel,
            reply,
        });
        Ok(op_id)
    }

    pub fn step_telemetry(&mut self) -> Result<SimTelemetryTick, FlashSafetyError> {
        if !self.state.is_connected() {
            return Err(FlashSafetyError::NotConnected);
        }
        self.telemetry_seq = self.telemetry_seq.saturating_add(1);
        let t = self.telemetry_seq as f64;
        let tick = SimTelemetryTick {
            seq: self.telemetry_seq,
            rpm: 1800.0 + (t * 0.35).sin().abs() * 4400.0,
            map_kpa: 55.0 + (t * 0.3).sin().abs() * 95.0,
            afr: 12.6 + (t * 0.25).cos() * 1.4,
            ect_c: 86.0 + (t * 0.05).sin() * 3.0,
            tps_pct: 18.0 + (t * 0.35).sin().abs() * 72.0,
            batt_v: f64::from(self.battery_mv) / 1000.0,
        };
        self.recorder.record(
            "RX",
            0x7E8,
            "SIM-TEL",
            &format!(
                "seq={} rpm={:.0} map={:.1} afr={:.2}",
                tick.seq, tick.rpm, tick.map_kpa, tick.afr
            ),
        );
        self.last_message = format!(
            "Sim frame #{}: {:.0} RPM · {:.1} kPa · AFR {:.2}",
            tick.seq, tick.rpm, tick.map_kpa, tick.afr
        );
        Ok(tick)
    }

    /// Non-blocking poll draining any pending simulator worker events.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        let mut done = false;
        while let Some(rx) = self.rx.as_ref() {
            match rx.try_recv() {
                Ok(ev) => {
                    changed = true;
                    match ev {
                        SimEvent::Connected { op_id, identity } if op_id == self.active_op_id => {
                            self.last_message = format!(
                                "Connected {} ({}, VIN {})",
                                identity.part_number, identity.protocol, identity.vin_redacted
                            );
                            self.recorder
                                .record("RX", 0x7E8, "SIM", &self.last_message.clone());
                            self.state = ConnectionState::Connected(identity);
                            done = true;
                        }
                        SimEvent::ReadProgress { op_id, pct } if op_id == self.active_op_id => {
                            self.state = ConnectionState::Reading {
                                op_id,
                                progress_pct: pct,
                            };
                            self.last_message = format!("Simulated read-only dump: {pct}%");
                        }
                        SimEvent::ReadComplete { op_id, bytes_read }
                            if op_id == self.active_op_id =>
                        {
                            self.state =
                                ConnectionState::Connected(EcuIdentity::synthetic(bytes_read));
                            self.last_message = format!(
                                "Simulated read-only dump complete ({bytes_read} B, zero HW writes)"
                            );
                            self.recorder.record(
                                "RX",
                                0x7E8,
                                "UDS-SIM",
                                &self.last_message.clone(),
                            );
                            done = true;
                        }
                        SimEvent::DiagResponse {
                            op_id,
                            protocol,
                            response,
                        } if op_id == self.active_op_id => {
                            self.last_message = format!("{protocol}: {response}");
                            self.recorder.record("RX", 0x7E8, protocol, &response);
                            done = true;
                        }
                        SimEvent::Fault {
                            op_id,
                            fault,
                            message,
                        } if op_id == self.active_op_id => {
                            self.state = ConnectionState::Faulted(fault);
                            self.last_message = message.clone();
                            self.recorder.record("RX", 0x7E8, "ERR", &message);
                            done = true;
                        }
                        SimEvent::Cancelled { op_id } if op_id == self.active_op_id => {
                            self.state = ConnectionState::Cancelled;
                            self.last_message = "Simulator operation cancelled.".to_owned();
                            done = true;
                        }
                        _ => {}
                    }
                    if done {
                        break;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    done = true;
                    break;
                }
            }
        }
        if done {
            self.rx = None;
        }
        changed
    }
}
