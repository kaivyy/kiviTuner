//! Real ISO-14229 UDS hardware [`KernelSession`] over a shared physical [`Device`].
//!
//! Executes standard UDS flashing/readback transitions:
//! `0x10` Session Control -> `0x27` SecurityAccess -> `0x31` Erase Memory ->
//! `0x34` RequestDownload -> `0x36` TransferData -> `0x37` RequestTransferExit ->
//! `0x23`/`0x35` ReadMemoryByAddress -> `0x11` ECUReset on cleanup.

use crate::device::{rx_can_id_matches, Device, DeviceError, DeviceInfo};
use crate::j2534_types::{tx_flags, PassThruMsg, ProtocolId};
use crate::kernel_session::{KernelError, KernelOperation, KernelSession, SessionPhase};
use crate::seed_key_registry::{compute_oem_seed_key, is_seed_key_verified_for_live};
use crate::uds::uds_sid;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_UDS_PENDING_REPLIES: usize = 256;
const MAX_STRAY_CAN_FRAMES: usize = 512;
const UDS_P2_STAR_WAIT: Duration = Duration::from_millis(5_500);
const MAX_UDS_READ_CHUNK: usize = 0x0FF0;
/// Hard wall-clock timeout for one complete UDS request/response cycle (including `NRC 0x78` loops).
pub const TOTAL_REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Shared [`Device`] wrapper so both [`crate::flash_engine`] and [`UdsHardwareKernelSession`]
/// drive the same physical interface safely without ownership splits.
#[derive(Clone)]
pub struct SharedDevice(pub Arc<Mutex<Box<dyn Device + Send>>>);

impl SharedDevice {
    pub fn new(device: Box<dyn Device + Send>) -> Self {
        Self(Arc::new(Mutex::new(device)))
    }
}

impl SharedDevice {
    fn lock_device(&self) -> Result<std::sync::MutexGuard<'_, Box<dyn Device + Send>>, DeviceError> {
        self.0
            .lock()
            .map_err(|_| DeviceError::Transport("shared device mutex poisoned".to_string()))
    }
}

impl Device for SharedDevice {
    fn open(&mut self) -> Result<(), DeviceError> {
        self.lock_device()?.open()
    }
    fn close(&mut self) -> Result<(), DeviceError> {
        self.lock_device()?.close()
    }
    fn connect(&mut self, protocol: ProtocolId, baud_rate: u32) -> Result<(), DeviceError> {
        self.lock_device()?.connect(protocol, baud_rate)
    }
    fn disconnect(&mut self) -> Result<(), DeviceError> {
        self.lock_device()?.disconnect()
    }
    fn send(&mut self, msg: &PassThruMsg) -> Result<(), DeviceError> {
        self.lock_device()?.send(msg)
    }
    fn receive(&mut self) -> Result<PassThruMsg, DeviceError> {
        self.lock_device()?.receive()
    }
    fn read_voltage_millivolts(&mut self) -> Result<u32, DeviceError> {
        self.lock_device()?.read_voltage_millivolts()
    }
    fn info(&self) -> DeviceInfo {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .info()
    }
    fn is_open(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_open()
    }
    fn is_connected(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_connected()
    }
    fn connected_protocol(&self) -> Option<ProtocolId> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .connected_protocol()
    }
    fn is_mock(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_mock()
    }
    fn uses_can_id_prefix(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .uses_can_id_prefix()
    }
    fn supports_flashing(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .supports_flashing()
    }
    fn configure_can_ids(&mut self, tx_id: u32, rx_id: u32) -> Result<(), DeviceError> {
        self.lock_device()?.configure_can_ids(tx_id, rx_id)
    }
    fn set_kline_no_checksum(&mut self, enabled: bool) {
        if let Ok(mut d) = self.lock_device() {
            d.set_kline_no_checksum(enabled);
        }
    }
    fn kline_wakeup_pulse(&mut self, low_ms: u64, high_ms: u64) -> Result<(), DeviceError> {
        self.lock_device()?.kline_wakeup_pulse(low_ms, high_ms)
    }
    fn send_raw_command(&mut self, cmd: &str) -> Result<String, DeviceError> {
        self.lock_device()?.send_raw_command(cmd)
    }
}

pub struct UdsHardwareKernelSession {
    device: SharedDevice,
    tx_can_id: u32,
    rx_can_id: Option<u32>,
    security_level: u8,
    image_size: usize,
    phase: SessionPhase,
    operation: Option<KernelOperation>,
    seed_key_algo_id: String,
    seed_key_param: u16,
    cleanup_count: usize,
    block_counter: u8,
    max_transfer_chunk: usize,
    bus_silenced: bool,
    dependencies_verified: bool,
}

impl UdsHardwareKernelSession {
    pub fn new(device: SharedDevice, image_size: usize) -> Self {
        Self {
            device,
            tx_can_id: 0x07E0,
            rx_can_id: None,
            security_level: 0x01,
            image_size,
            phase: SessionPhase::Idle,
            operation: None,
            seed_key_algo_id: "bosch_me7".to_string(),
            seed_key_param: 0,
            cleanup_count: 0,
            block_counter: 1,
            max_transfer_chunk: 0xFF,
            bus_silenced: false,
            dependencies_verified: false,
        }
    }

    pub fn with_tx_can_id(mut self, tx_can_id: u32) -> Self {
        self.tx_can_id = tx_can_id;
        self
    }

    pub fn with_rx_can_id(mut self, rx_can_id: u32) -> Self {
        self.rx_can_id = Some(rx_can_id);
        self
    }

    pub fn with_security_level(mut self, security_level: u8) -> Self {
        self.security_level = if security_level.is_multiple_of(2) {
            security_level.saturating_sub(1).max(1)
        } else {
            security_level
        };
        self
    }

    pub fn with_seed_key(mut self, algo_id: impl Into<String>, param: u16) -> Self {
        self.seed_key_algo_id = algo_id.into();
        self.seed_key_param = param;
        self
    }

    fn uds_exchange(&mut self, pdu: &[u8]) -> Result<Vec<u8>, KernelError> {
        let mut dev = self
            .device
            .0
            .lock()
            .map_err(|_| KernelError::UploadRejected)?;
        let proto = dev.connected_protocol().unwrap_or(ProtocolId::Iso15765);
        let use_can_prefix =
            dev.uses_can_id_prefix() && (proto.is_iso15765() || matches!(proto, ProtocolId::Can));
        let mut wire = Vec::with_capacity(4 + pdu.len());
        if use_can_prefix {
            wire.extend_from_slice(&self.tx_can_id.to_be_bytes());
        }
        wire.extend_from_slice(pdu);
        let mut flags = 0u32;
        if use_can_prefix {
            if proto.is_iso15765() {
                flags |= tx_flags::ISO15765_FRAME_PAD;
            }
            if self.tx_can_id > 0x7FF {
                flags |= tx_flags::CAN_29BIT_ID;
            }
        }
        let msg = PassThruMsg::with_flags(proto, flags, wire);
        dev.send(&msg).map_err(|_| KernelError::UploadRejected)?;

        let deadline = Instant::now() + TOTAL_REQUEST_TIMEOUT;
        let mut pending_count = 0usize;
        let mut stray_count = 0usize;
        let mut last_pending_at: Option<Instant> = None;
        loop {
            if Instant::now() >= deadline {
                return Err(KernelError::Protocol(format!(
                    "UDS request timed out after {}s",
                    TOTAL_REQUEST_TIMEOUT.as_secs()
                )));
            }
            let reply = match dev.receive() {
                Ok(msg) => msg,
                Err(DeviceError::Timeout) => {
                    // ISO 14229-1 P2*_server_max after NRC 0x78 allows up to 5000ms between responses.
                    if !dev.is_mock()
                        && last_pending_at.is_some_and(|ts| ts.elapsed() < UDS_P2_STAR_WAIT)
                    {
                        continue;
                    }
                    return Err(KernelError::KernelDidNotStart);
                }
                Err(_) => return Err(KernelError::KernelDidNotStart),
            };
            let body = if use_can_prefix {
                if reply.data.len() < 4 {
                    return Err(KernelError::KernelDidNotStart);
                }
                let reply_can_id = u32::from_be_bytes([
                    reply.data[0],
                    reply.data[1],
                    reply.data[2],
                    reply.data[3],
                ]);
                if !rx_can_id_matches(reply_can_id, self.tx_can_id, self.rx_can_id) {
                    stray_count += 1;
                    if stray_count > MAX_STRAY_CAN_FRAMES {
                        return Err(KernelError::KernelDidNotStart);
                    }
                    continue;
                }
                &reply.data[4..]
            } else {
                reply.data.as_slice()
            };
            if body.is_empty() {
                continue;
            }
            if body[0] == uds_sid::NEGATIVE_RESPONSE && body.len() >= 3 {
                if pdu.first().is_some_and(|&req_sid| body[1] != req_sid) {
                    stray_count += 1;
                    if stray_count > MAX_STRAY_CAN_FRAMES {
                        return Err(KernelError::KernelDidNotStart);
                    }
                    continue;
                }
                if body[2] == 0x78 {
                    pending_count += 1;
                    if pending_count > MAX_UDS_PENDING_REPLIES {
                        return Err(KernelError::KernelDidNotStart);
                    }
                    last_pending_at = Some(Instant::now());
                    continue; // NRC 0x78 Response Pending
                }
                return Err(KernelError::NegativeResponse(body[2]));
            }
            return Ok(body.to_vec());
        }
    }

    fn uds_exchange_expect(&mut self, pdu: &[u8]) -> Result<Vec<u8>, KernelError> {
        let rep = self.uds_exchange(pdu)?;
        let expected_sid = pdu.first().copied().unwrap_or(0).wrapping_add(0x40);
        if rep.first().copied() != Some(expected_sid) {
            return Err(KernelError::NegativeResponse(0x22));
        }
        Ok(rep)
    }

    /// Verifies ECU flash programming dependencies (`0x31 01 FF 01`) after transfer exit.
    pub fn check_programming_dependencies(&mut self) -> Result<Vec<u8>, KernelError> {
        if !self.is_kernel_running() {
            return Err(KernelError::KernelNotRunning);
        }
        let rep = self.uds_exchange_expect(&[uds_sid::ROUTINE_CONTROL, 0x01, 0xFF, 0x01])?;
        if rep.len() < 4 || rep[1..4] != [0x01, 0xFF, 0x01] {
            return Err(KernelError::Protocol(
                "CheckProgrammingDependencies (0x31 0x01 0xFF01) echoed unexpected routine header"
                    .to_string(),
            ));
        }
        if let Some(&status) = rep.get(4) {
            if status != 0x00 {
                return Err(KernelError::Protocol(format!(
                    "CheckProgrammingDependencies (0x31 0x01 0xFF01) reported failure status 0x{status:02X}"
                )));
            }
        }
        Ok(rep)
    }
}

impl KernelSession for UdsHardwareKernelSession {
    fn phase(&self) -> SessionPhase {
        self.phase
    }

    fn operation(&self) -> Option<KernelOperation> {
        self.operation
    }

    fn is_kernel_running(&self) -> bool {
        matches!(self.phase, SessionPhase::KernelRunning)
    }

    fn set_can_ids(&mut self, tx_can_id: u32, rx_can_id: Option<u32>) {
        self.tx_can_id = tx_can_id;
        self.rx_can_id = rx_can_id;
    }

    fn start(&mut self, operation: KernelOperation) -> Result<(), KernelError> {
        if matches!(operation, KernelOperation::Write | KernelOperation::ReadModifyWrite) {
            let is_mock = self
                .device
                .0
                .lock()
                .map_err(|_| KernelError::UploadRejected)?
                .is_mock();
            if !is_mock && !is_seed_key_verified_for_live(&self.seed_key_algo_id) {
                return Err(KernelError::UploadRejected);
            }
        }
        self.bus_silenced = false;
        self.dependencies_verified = false;
        if matches!(operation, KernelOperation::Write | KernelOperation::ReadModifyWrite) {
            // Best-effort OEM UDS pre-programming sequence: 0x10 0x03 -> 0x85 0x02 & 0x28 0x03 0x01.
            if self
                .uds_exchange_expect(&[uds_sid::DIAGNOSTIC_SESSION_CONTROL, 0x03])
                .is_ok()
            {
                if self.uds_exchange_expect(&[0x85, 0x02]).is_ok() {
                    self.bus_silenced = true;
                }
                if self.uds_exchange_expect(&[0x28, 0x03, 0x01]).is_ok() {
                    self.bus_silenced = true;
                }
            }
        }
        let session_sub = match operation {
            KernelOperation::Read => 0x03, // Extended diagnostic session for UDS 0x23 reads
            KernelOperation::Write | KernelOperation::ReadModifyWrite => 0x02, // Programming session
        };
        let enter_and_unlock = (|| -> Result<(), KernelError> {
            let _ = self.uds_exchange_expect(&[uds_sid::DIAGNOSTIC_SESSION_CONTROL, session_sub])?;
            if matches!(operation, KernelOperation::Write | KernelOperation::ReadModifyWrite) {
                let seed_sub = self.security_level;
                let key_sub = seed_sub.saturating_add(1);
                let seed_rep = self.uds_exchange_expect(&[uds_sid::SECURITY_ACCESS, seed_sub])?;
                if seed_rep.len() < 3 || seed_rep.get(1).copied() != Some(seed_sub) {
                    return Err(KernelError::UploadRejected);
                }
                if seed_rep[2..].iter().any(|&b| b != 0) {
                    let seed_hex: String =
                        seed_rep[2..].iter().map(|b| format!("{b:02X}")).collect();
                    let solved = compute_oem_seed_key(
                        &self.seed_key_algo_id,
                        &seed_hex,
                        self.seed_key_param,
                        None,
                        None,
                    )
                    .map_err(|_| KernelError::UploadRejected)?;
                    let mut key_req = vec![uds_sid::SECURITY_ACCESS, key_sub];
                    key_req.extend_from_slice(&solved.key_bytes);
                    let _ = self.uds_exchange_expect(&key_req)?;
                }
            }
            Ok(())
        })();
        if let Err(err) = enter_and_unlock {
            if self.bus_silenced {
                // Restore extended diagnostic session best-effort so ECUs that transitioned
                // into 0x10 0x02 programming session before 0x27 failure still accept 0x28/0x85.
                let _ = self.uds_exchange(&[uds_sid::DIAGNOSTIC_SESSION_CONTROL, 0x03]);
                let _ = self.uds_exchange(&[0x28, 0x00, 0x01]);
                let _ = self.uds_exchange(&[0x85, 0x01]);
                let _ = self.uds_exchange(&[uds_sid::DIAGNOSTIC_SESSION_CONTROL, 0x01]);
                self.bus_silenced = false;
            }
            return Err(err);
        }
        self.phase = SessionPhase::KernelRunning;
        self.operation = Some(operation);
        Ok(())
    }

    fn read_memory_block(&mut self, address: u32, length: usize) -> Result<Vec<u8>, KernelError> {
        if !self.is_kernel_running() {
            return Err(KernelError::KernelNotRunning);
        }
        if length == 0 {
            return Ok(Vec::new());
        }
        if length > kivi_core::ingest::MAX_BINARY_SIZE {
            return Err(KernelError::Protocol(format!(
                "read length {length} exceeds maximum binary bound"
            )));
        }
        let mut out = Vec::with_capacity(length);
        let mut offset = 0usize;
        while offset < length {
            let take = (length - offset).min(MAX_UDS_READ_CHUNK);
            let off_u32 = u32::try_from(offset)
                .map_err(|_| KernelError::Protocol("read offset overflows u32".to_string()))?;
            let cur_addr = address
                .checked_add(off_u32)
                .ok_or(KernelError::NegativeResponse(0x31))?;
            let mut pdu = Vec::with_capacity(8);
            pdu.push(0x23);
            if take <= 0xFF {
                pdu.push(0x14);
                pdu.extend_from_slice(&cur_addr.to_be_bytes());
                pdu.push(take as u8);
            } else {
                pdu.push(0x24);
                pdu.extend_from_slice(&cur_addr.to_be_bytes());
                pdu.extend_from_slice(&(take as u16).to_be_bytes());
            }
            let rep = self.uds_exchange_expect(&pdu)?;
            let data = rep.get(1..).ok_or(KernelError::LengthMismatch {
                expected: take,
                got: 0,
            })?;
            if data.len() != take {
                return Err(KernelError::LengthMismatch {
                    expected: take,
                    got: data.len(),
                });
            }
            out.extend_from_slice(data);
            offset += take;
        }
        Ok(out)
    }

    fn erase_range(&mut self, address: u32, length: usize) -> Result<(), KernelError> {
        if !self.is_kernel_running() {
            return Err(KernelError::KernelNotRunning);
        }
        let len_u32 = u32::try_from(length).map_err(|_| KernelError::Protocol(format!(
            "erase length {length} overflows 32-bit wire encoding"
        )))?;
        if let Some(last) = len_u32.checked_sub(1) {
            if address.checked_add(last).is_none() {
                return Err(KernelError::Protocol(format!(
                    "erase range 0x{address:08X}+{len_u32} overflows 32-bit address space"
                )));
            }
        }
        let mut pdu = vec![uds_sid::ROUTINE_CONTROL, 0x01, 0xFF, 0x00, 0x44];
        pdu.extend_from_slice(&address.to_be_bytes());
        pdu.extend_from_slice(&len_u32.to_be_bytes());
        let rep = self.uds_exchange_expect(&pdu)?;
        if rep.len() < 4 || rep[1..4] != [0x01, 0xFF, 0x00] {
            return Err(KernelError::Protocol(
                "EraseMemory (0x31 0x01 0xFF00) echoed unexpected routine header".to_string(),
            ));
        }
        if let Some(&status) = rep.get(4) {
            if status != 0x00 {
                return Err(KernelError::Protocol(format!(
                    "EraseMemory (0x31 0x01 0xFF00) reported failure status 0x{status:02X}"
                )));
            }
        }
        Ok(())
    }

    fn write_range(&mut self, address: u32, data: &[u8]) -> Result<(), KernelError> {
        self.write_logical_range(address, data, usize::MAX, &mut |_, _| {})
            .map(|_| ())
    }

    fn write_logical_range(
        &mut self,
        address: u32,
        data: &[u8],
        preferred_block_size: usize,
        on_chunk: &mut dyn FnMut(usize, usize),
    ) -> Result<usize, KernelError> {
        if !self.is_kernel_running() {
            return Err(KernelError::KernelNotRunning);
        }
        if data.is_empty() {
            return Ok(0);
        }
        let len_u32 = u32::try_from(data.len()).map_err(|_| {
            KernelError::Protocol(format!(
                "write length {} overflows 32-bit wire encoding",
                data.len()
            ))
        })?;
        if let Some(last) = len_u32.checked_sub(1) {
            if address.checked_add(last).is_none() {
                return Err(KernelError::Protocol(format!(
                    "write range 0x{address:08X}+{len_u32} overflows 32-bit address space"
                )));
            }
        }
        let mut dl = vec![uds_sid::REQUEST_DOWNLOAD, 0x00, 0x44];
        dl.extend_from_slice(&address.to_be_bytes());
        dl.extend_from_slice(&len_u32.to_be_bytes());
        let rep = self.uds_exchange_expect(&dl)?;
        let mut negotiated_chunk = self.max_transfer_chunk;
        if rep.len() >= 3 {
            let len_bytes = ((rep[1] >> 4) & 0x0F) as usize;
            if (1..=4).contains(&len_bytes) && rep.len() >= 2 + len_bytes {
                let mut max_blk: usize = 0;
                for &b in &rep[2..2 + len_bytes] {
                    max_blk = (max_blk << 8) | (b as usize);
                }
                if max_blk >= 3 {
                    negotiated_chunk = max_blk - 2;
                    self.max_transfer_chunk = negotiated_chunk;
                }
            }
        }
        self.block_counter = 1;
        let max_chunk = negotiated_chunk
            .min(preferred_block_size.max(1))
            .clamp(1, crate::j2534_abi::PASSTHRU_MSG_DATA_CAPACITY - 6);
        let mut bytes_done = 0usize;
        let mut blocks_done = 0usize;
        for chunk in data.chunks(max_chunk) {
            let mut td = Vec::with_capacity(2 + chunk.len());
            td.push(uds_sid::TRANSFER_DATA);
            td.push(self.block_counter);
            td.extend_from_slice(chunk);
            let td_rep = self.uds_exchange_expect(&td)?;
            if td_rep.len() >= 2 && td_rep[1] != self.block_counter {
                return Err(KernelError::UploadRejected);
            }
            self.block_counter = self.block_counter.wrapping_add(1);
            bytes_done += chunk.len();
            blocks_done += 1;
            on_chunk(bytes_done, blocks_done);
        }
        let _ = self.uds_exchange_expect(&[uds_sid::REQUEST_TRANSFER_EXIT])?;
        Ok(blocks_done)
    }

    fn finalize_write(&mut self) -> Result<(), KernelError> {
        match self.check_programming_dependencies() {
            Ok(_) => {
                self.dependencies_verified = true;
                Ok(())
            }
            Err(KernelError::NegativeResponse(0x11 | 0x12 | 0x31)) => {
                // Controller does not implement routine 0xFF01; fall back to readback verification.
                self.dependencies_verified = false;
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    fn verify_image(&mut self, address: u32, expected: &[u8]) -> Result<bool, KernelError> {
        Ok(self.compare_image(address, expected)?.is_empty())
    }

    fn compare_image(
        &mut self,
        address: u32,
        expected: &[u8],
    ) -> Result<Vec<(u32, u8, u8)>, KernelError> {
        let mut mismatches = Vec::new();
        let mut offset = 0usize;
        while offset < expected.len() {
            let take = (expected.len() - offset).min(0x80);
            let off_u32 = u32::try_from(offset)
                .map_err(|_| KernelError::Protocol("compare offset overflows u32".to_string()))?;
            let chunk_addr = address
                .checked_add(off_u32)
                .ok_or_else(|| KernelError::Protocol("compare address overflow".to_string()))?;
            let got = match self.read_memory_block(chunk_addr, take) {
                Ok(bytes) => bytes,
                Err(KernelError::NegativeResponse(0x11 | 0x7F))
                    if offset == 0 && self.dependencies_verified =>
                {
                    return Ok(Vec::new());
                }
                Err(e) => return Err(e),
            };
            for i in 0..take {
                if got[i] != expected[offset + i] {
                    let abs_addr = chunk_addr.checked_add(i as u32).ok_or_else(|| {
                        KernelError::Protocol("compare address overflow".to_string())
                    })?;
                    mismatches.push((abs_addr, got[i], expected[offset + i]));
                }
            }
            offset += take;
        }
        Ok(mismatches)
    }

    fn cleanup(&mut self) -> Result<(), KernelError> {
        self.cleanup_count += 1;
        if self.is_kernel_running() {
            let pdu: &[u8] = if matches!(self.operation, Some(KernelOperation::Read)) {
                // Read-only dumps must return cleanly to Default Session without stalling a running
                // engine or resetting vehicle modules via Hard Reset (0x11 0x01).
                &[uds_sid::DIAGNOSTIC_SESSION_CONTROL, 0x01]
            } else {
                &[uds_sid::ECU_RESET, 0x01]
            };
            if let Err(e) = self.uds_exchange_expect(pdu) {
                self.bus_silenced = false;
                self.dependencies_verified = false;
                self.phase = SessionPhase::RestoreFailed;
                self.operation = None;
                return Err(KernelError::RestoreFailed(format!(
                    "ECU session restore during cleanup failed: {e:?}"
                )));
            }
        }
        self.bus_silenced = false;
        self.dependencies_verified = false;
        self.phase = SessionPhase::Idle;
        self.operation = None;
        Ok(())
    }

    fn keep_alive(&mut self) -> Result<(), KernelError> {
        if !self.is_kernel_running() {
            return Err(KernelError::KernelNotRunning);
        }
        let _ = self.uds_exchange_expect(&[uds_sid::TESTER_PRESENT, 0x00])?;
        Ok(())
    }

    fn image_size(&self) -> usize {
        self.image_size
    }

    fn protocol(&self) -> Option<ProtocolId> {
        self.device
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .connected_protocol()
    }

    fn cleanup_count(&self) -> usize {
        self.cleanup_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::DeviceKind;
    use crate::flash_engine::{
        flash_ecu_with_options_and_progress, FlashExecutionOptions, FlashPlan,
    };
    use crate::uds::SeedKeyAlgorithm;
    use std::collections::VecDeque;

    struct SharedBootStats {
        request_download_count: usize,
        transfer_data_count: usize,
        transfer_exit_count: usize,
        saw_blk_zero: bool,
        saw_dep_check: bool,
        flash: Vec<u8>,
        sent_msgs: Vec<PassThruMsg>,
        sent_pdus: Vec<Vec<u8>>,
    }

    struct ReactiveUdsBootloader {
        tx_id: u32,
        rx_id: u32,
        max_blk_len: usize,
        forbid_0x23_in_prog: bool,
        support_dep_check: bool,
        dep_check_status: Option<u8>,
        fail_prog_session: bool,
        session: u8,
        unlocked: bool,
        download_cursor: Option<usize>,
        download_end: usize,
        expected_blk: u8,
        stats: Arc<Mutex<SharedBootStats>>,
        rx_queue: VecDeque<PassThruMsg>,
        stray_before_reply: VecDeque<(u32, Vec<u8>)>,
    }

    impl ReactiveUdsBootloader {
        fn new(flash_len: usize, max_blk_len: usize) -> (Self, Arc<Mutex<SharedBootStats>>) {
            let stats = Arc::new(Mutex::new(SharedBootStats {
                request_download_count: 0,
                transfer_data_count: 0,
                transfer_exit_count: 0,
                saw_blk_zero: false,
                saw_dep_check: false,
                flash: vec![0xAA; flash_len],
                sent_msgs: Vec::new(),
                sent_pdus: Vec::new(),
            }));
            let dev = Self {
                tx_id: 0x07E0,
                rx_id: 0x07E8,
                max_blk_len,
                forbid_0x23_in_prog: false,
                support_dep_check: true,
                dep_check_status: None,
                fail_prog_session: false,
                session: 0x01,
                unlocked: false,
                download_cursor: None,
                download_end: 0,
                expected_blk: 1,
                stats: Arc::clone(&stats),
                rx_queue: VecDeque::new(),
                stray_before_reply: VecDeque::new(),
            };
            (dev, stats)
        }

        fn push_can(&mut self, can_id: u32, pdu: Vec<u8>) {
            let mut wire = Vec::with_capacity(4 + pdu.len());
            wire.extend_from_slice(&can_id.to_be_bytes());
            wire.extend_from_slice(&pdu);
            self.rx_queue
                .push_back(PassThruMsg::new(ProtocolId::Iso15765, wire));
        }

        fn push_nrc(&mut self, sid: u8, nrc: u8) {
            self.push_can(self.rx_id, vec![0x7F, sid, nrc]);
        }
    }

    impl Device for ReactiveUdsBootloader {
        fn open(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
        fn close(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
        fn connect(&mut self, _p: ProtocolId, _b: u32) -> Result<(), DeviceError> {
            Ok(())
        }
        fn disconnect(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
        fn send(&mut self, msg: &PassThruMsg) -> Result<(), DeviceError> {
            {
                let mut st = self.stats.lock().unwrap();
                st.sent_msgs.push(msg.clone());
            }
            if msg.data.len() < 5 {
                return Err(DeviceError::Transport("short frame".into()));
            }
            let can_id = u32::from_be_bytes([msg.data[0], msg.data[1], msg.data[2], msg.data[3]]);
            assert_eq!(can_id, self.tx_id);
            while let Some((sid_can, payload)) = self.stray_before_reply.pop_front() {
                self.push_can(sid_can, payload);
            }
            let pdu = &msg.data[4..];
            self.stats.lock().unwrap().sent_pdus.push(pdu.to_vec());
            match pdu[0] {
                0x10 => {
                    if pdu[1] == 0x02 && self.fail_prog_session {
                        self.push_nrc(0x10, 0x22);
                    } else {
                        self.session = pdu[1];
                        self.push_can(self.rx_id, vec![0x50, pdu[1], 0x00, 0x32, 0x01, 0xF4]);
                    }
                }
                0x85 => self.push_can(self.rx_id, vec![0xC5, pdu[1]]),
                0x28 => self.push_can(self.rx_id, vec![0x68, pdu[1]]),
                0x27 => {
                    if pdu[1] == 0x01 {
                        self.push_can(self.rx_id, vec![0x67, 0x01, 0x11, 0x22, 0x33, 0x44]);
                    } else {
                        let expected = SeedKeyAlgorithm::default().compute_key(0x1122_3344);
                        let got = u32::from_be_bytes([pdu[2], pdu[3], pdu[4], pdu[5]]);
                        if got == expected {
                            self.unlocked = true;
                            self.push_can(self.rx_id, vec![0x67, 0x02]);
                        } else {
                            self.push_nrc(0x27, 0x35);
                        }
                    }
                }
                0x23 => {
                    if self.forbid_0x23_in_prog && self.session == 0x02 {
                        self.push_nrc(0x23, 0x11);
                        return Ok(());
                    }
                    let addr = u32::from_be_bytes([pdu[2], pdu[3], pdu[4], pdu[5]]) as usize;
                    let len = if pdu[1] == 0x14 {
                        pdu[6] as usize
                    } else {
                        u16::from_be_bytes([pdu[6], pdu[7]]) as usize
                    };
                    let mut reply = vec![0x63];
                    {
                        let st = self.stats.lock().unwrap();
                        reply.extend_from_slice(&st.flash[addr..addr + len]);
                    }
                    self.push_can(self.rx_id, reply);
                }
                0x31 => {
                    if pdu[1..4] == [0x01, 0xFF, 0x00] {
                        let addr = u32::from_be_bytes([pdu[5], pdu[6], pdu[7], pdu[8]]) as usize;
                        let len = u32::from_be_bytes([pdu[9], pdu[10], pdu[11], pdu[12]]) as usize;
                        self.stats.lock().unwrap().flash[addr..addr + len].fill(0xFF);
                        self.push_can(self.rx_id, vec![0x71, 0x01, 0xFF, 0x00]);
                    } else if pdu[1..4] == [0x01, 0xFF, 0x01] {
                        self.stats.lock().unwrap().saw_dep_check = true;
                        if let Some(status) = self.dep_check_status {
                            self.push_can(self.rx_id, vec![0x71, 0x01, 0xFF, 0x01, status]);
                        } else if self.support_dep_check {
                            self.push_can(self.rx_id, vec![0x71, 0x01, 0xFF, 0x01]);
                        } else {
                            self.push_nrc(0x31, 0x31);
                        }
                    } else {
                        self.push_nrc(0x31, 0x31);
                    }
                }
                0x34 => {
                    self.stats.lock().unwrap().request_download_count += 1;
                    let addr = u32::from_be_bytes([pdu[3], pdu[4], pdu[5], pdu[6]]) as usize;
                    let len = u32::from_be_bytes([pdu[7], pdu[8], pdu[9], pdu[10]]) as usize;
                    self.download_cursor = Some(addr);
                    self.download_end = addr + len;
                    self.expected_blk = 1;
                    let blk_be = (self.max_blk_len as u16).to_be_bytes();
                    self.push_can(self.rx_id, vec![0x74, 0x20, blk_be[0], blk_be[1]]);
                }
                0x36 => {
                    {
                        let mut st = self.stats.lock().unwrap();
                        st.transfer_data_count += 1;
                        if pdu[1] == 0 {
                            st.saw_blk_zero = true;
                        }
                    }
                    assert_eq!(pdu[1], self.expected_blk);
                    let cursor = self.download_cursor.expect("active download");
                    let data = &pdu[2..];
                    assert!(cursor + data.len() <= self.download_end);
                    self.stats.lock().unwrap().flash[cursor..cursor + data.len()]
                        .copy_from_slice(data);
                    self.download_cursor = Some(cursor + data.len());
                    let ack_blk = self.expected_blk;
                    self.expected_blk = self.expected_blk.wrapping_add(1);
                    self.push_can(self.rx_id, vec![0x76, ack_blk]);
                }
                0x37 => {
                    self.stats.lock().unwrap().transfer_exit_count += 1;
                    self.download_cursor = None;
                    self.push_can(self.rx_id, vec![0x77]);
                }
                0x11 => {
                    self.session = 0x01;
                    self.push_can(self.rx_id, vec![0x51, pdu[1]]);
                }
                other => self.push_nrc(other, 0x11),
            }
            Ok(())
        }
        fn receive(&mut self) -> Result<PassThruMsg, DeviceError> {
            self.rx_queue.pop_front().ok_or(DeviceError::Timeout)
        }
        fn read_voltage_millivolts(&mut self) -> Result<u32, DeviceError> {
            Ok(12_800)
        }
        fn info(&self) -> DeviceInfo {
            DeviceInfo {
                kind: DeviceKind::Mock,
                name: "Reactive UDS Bench".into(),
                transport: crate::device::TransportKind::InMemory,
                firmware_version: None,
                dll_version: None,
            }
        }
        fn is_open(&self) -> bool {
            true
        }
        fn is_connected(&self) -> bool {
            true
        }
        fn connected_protocol(&self) -> Option<ProtocolId> {
            Some(ProtocolId::Iso15765)
        }
        fn is_mock(&self) -> bool {
            true
        }
    }

    #[test]
    fn logical_range_uses_single_0x34_0x37_wraps_block_counter_and_runs_0xff01_check() {
        let (mut boot, stats) = ReactiveUdsBootloader::new(1030, 6); // 4B per 0x36 -> 258 blocks (wraps 0xFF -> 0x00)
        boot.forbid_0x23_in_prog = true;
        boot.support_dep_check = true;
        let shared = SharedDevice::new(Box::new(boot));
        let mut dev = shared.clone();
        let mut sess = UdsHardwareKernelSession::new(shared, 1030).with_seed_key("bosch_me7", 0);

        let image: Vec<u8> = (0..1030).map(|i| (i & 0xFF) as u8).collect();
        let plan = FlashPlan::full(0, image.len());
        let opts = FlashExecutionOptions {
            verify_blank_after_erase: true,
            erased_byte: 0xFF,
            preserve_kernel_on_post_erase_abort: true,
        };
        let out = flash_ecu_with_options_and_progress(
            &mut dev,
            &mut sess,
            &plan,
            &image,
            512,
            &opts,
            |_, _, _, _| {},
        )
        .expect("full logical UDS flash with 0x23 disabled in prog session must succeed");

        assert!(out.verified);
        assert_eq!(out.blocks_written, 258);

        let st = stats.lock().unwrap();
        assert_eq!(st.request_download_count, 1);
        assert_eq!(st.transfer_exit_count, 1);
        assert_eq!(st.transfer_data_count, 258);
        assert!(st.saw_blk_zero);
        assert!(st.saw_dep_check);
        assert_eq!(st.flash, image);
    }

    #[test]
    fn uds_session_logical_transfer_and_failure_modes() {
        // Test max_blk = 3 (1-byte TransferData payload) + verify exact flash bytes.
        let image: Vec<u8> = (0..260u16).map(|i| (i & 0xFF) as u8).collect();
        let (boot1, stats1) = ReactiveUdsBootloader::new(260, 3);
        let shared = SharedDevice::new(Box::new(boot1));
        let mut dev = shared.clone();
        let mut sess = UdsHardwareKernelSession::new(shared, 260).with_seed_key("bosch_me7", 0);
        let plan = FlashPlan::full(0, 260);
        let outcome = flash_ecu_with_options_and_progress(
            &mut dev,
            &mut sess,
            &plan,
            &image,
            512,
            &FlashExecutionOptions::default(),
            |_, _, _, _| {},
        )
        .expect("max_blk=3 logical transfer must succeed");
        assert_eq!(outcome.blocks_written, 260);
        assert_eq!(stats1.lock().unwrap().flash, image);

        // When 0x23 is forbidden AND 0x31 0x01 0xFF 0x01 is unsupported, compare_image MUST fail.
        let (mut unsupported_boot, _) = ReactiveUdsBootloader::new(16, 10);
        unsupported_boot.forbid_0x23_in_prog = true;
        unsupported_boot.support_dep_check = false;
        let shared2 = SharedDevice::new(Box::new(unsupported_boot));
        let mut dev2 = shared2.clone();
        let mut sess2 = UdsHardwareKernelSession::new(shared2, 16).with_seed_key("bosch_me7", 0);
        let err = flash_ecu_with_options_and_progress(
            &mut dev2,
            &mut sess2,
            &FlashPlan::full(0, 16),
            &[0x42; 16],
            16,
            &FlashExecutionOptions::default(),
            |_, _, _, _| {},
        )
        .expect_err("must not claim verified if neither 0xFF01 nor 0x23 verified flash");
        assert!(matches!(err, crate::flash_engine::FlashError::Kernel(_)));
    }

    #[test]
    fn uds_exchange_sets_29bit_flag_filters_strays_and_restores_bus_when_prog_fails() {
        // 1. 29-bit CAN ID flag + stray frame filtering
        let (mut boot29, stats29) = ReactiveUdsBootloader::new(64, 66);
        boot29.tx_id = 0x18DA_10F1;
        boot29.rx_id = 0x18DA_F110;
        boot29.stray_before_reply.push_back((0x0000_0123, vec![0xAA, 0xBB]));
        boot29
            .stray_before_reply
            .push_back((0x18DA_F118, vec![0x7F, 0x22, 0x11]));
        let shared29 = SharedDevice::new(Box::new(boot29));
        let mut dev29 = shared29.clone();
        let mut sess29 = UdsHardwareKernelSession::new(shared29, 64)
            .with_tx_can_id(0x18DA_10F1)
            .with_seed_key("bosch_me7", 0);
        let out = flash_ecu_with_options_and_progress(
            &mut dev29,
            &mut sess29,
            &FlashPlan::full(0, 64),
            &[0x33; 64],
            64,
            &FlashExecutionOptions::default(),
            |_, _, _, _| {},
        )
        .expect("29-bit CAN flash with stray frames skipped must succeed");
        assert!(out.verified);
        {
            let st29 = stats29.lock().unwrap();
            assert!(!st29.sent_msgs.is_empty());
            assert!(st29
                .sent_msgs
                .iter()
                .all(|m| m.tx_flags == (tx_flags::ISO15765_FRAME_PAD | tx_flags::CAN_29BIT_ID)));
        }

        // 2. Rollback 0x28 0x00 0x01 and 0x85 0x01 when 0x10 0x02 fails after pre-programming silence
        let (mut rollback_boot, stats_rb) = ReactiveUdsBootloader::new(64, 66);
        rollback_boot.fail_prog_session = true;
        let shared_rb = SharedDevice::new(Box::new(rollback_boot));
        let mut sess_rb = UdsHardwareKernelSession::new(shared_rb, 64).with_seed_key("bosch_me7", 0);
        let start_err = sess_rb.start(KernelOperation::Write).expect_err("0x10 0x02 fails");
        assert_eq!(start_err, KernelError::NegativeResponse(0x22));
        let pdus = &stats_rb.lock().unwrap().sent_pdus;
        assert!(pdus.iter().any(|p| p == &[0x28, 0x00, 0x01]));
        assert!(pdus.iter().any(|p| p == &[0x85, 0x01]));
    }

    #[test]
    fn uds_dep_check_rejects_nonzero_status_and_read_cleanup_avoids_ecu_reset() {
        let (mut dep_boot, _) = ReactiveUdsBootloader::new(16, 10);
        dep_boot.dep_check_status = Some(0x01);
        let shared_dep = SharedDevice::new(Box::new(dep_boot));
        let mut sess_dep = UdsHardwareKernelSession::new(shared_dep, 16);
        sess_dep.start(KernelOperation::Write).unwrap();
        let dep_err = sess_dep
            .check_programming_dependencies()
            .expect_err("0x71 01 FF 01 01 non-zero status must be rejected");
        assert!(
            matches!(dep_err, KernelError::Protocol(ref msg) if msg.contains("0x01")),
            "unexpected error variant: {dep_err:?}"
        );

        let (read_boot, read_stats) = ReactiveUdsBootloader::new(16, 10);
        let shared_read = SharedDevice::new(Box::new(read_boot));
        let mut sess_read = UdsHardwareKernelSession::new(shared_read, 16);
        sess_read.start(KernelOperation::Read).unwrap();
        sess_read.cleanup().unwrap();
        let pdus = &read_stats.lock().unwrap().sent_pdus;
        assert!(pdus.iter().any(|p| p == &[0x10, 0x01]));
        assert!(!pdus.iter().any(|p| p.first() == Some(&0x11)));
    }
}
