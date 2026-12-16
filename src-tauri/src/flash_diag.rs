//! Tauri commands for quick OBD-II / UDS diagnostics over any attached transport
//! (including ELM327 USB/serial cables, OpenPort 2.0, J2534, DoIP, and SocketCAN).

use crate::commands::AppState;
use crate::flash_commands::{guard_physical_flash_against_simulator, FlashEngineState};
use kivi_flashing::dtc_dictionary::{
    lookup_dtc_description, lookup_dtc_description_with_user_tsv, DtcDescription,
};
use kivi_flashing::moto_diag::{
    honda_kline_read_ecm_id, list_moto_cable_pinouts, moto_clear_dtcs, moto_read_dtcs,
    moto_read_live_sensors, HondaEcmIdentity, MotoCablePinout, MotoLiveSnapshot,
    MotoProtocolFamily,
};
use kivi_flashing::quick_diag::{
    clear_dtcs_for_can_id, ecu_reset_for_can_id, read_dtcs_for_can_id, read_ecu_identity_for_can_id,
    DtcClearOutcome, DtcReadOutcome, EcuIdentitySummary, EcuResetMode, EcuResetOutcome,
};
use kivi_flashing::serial_elm_device::{probe_elm_capabilities, ElmCapabilityReport};
use kivi_flashing::uds_diagnostics::{
    read_freeze_frame, read_im_readiness, read_mode06_monitors, read_obd_live_snapshot,
    read_obd_live_snapshot_batched, scan_ecu_modules, uds_enter_session, uds_io_control,
    uds_read_standard_dids, uds_routine_control, DiscoveredEcuModule, FreezeFrameSummary,
    ImReadinessSummary, Mode06TestResult, ObdLiveSnapshot, UdsDidValue, UdsIoControlOutcome,
    UdsRoutineOutcome,
};
use kivi_protocol::kw1281::{decode_kw1281_wire_summary, Kw1281DecodedSummary};
use kivi_protocol::slcan::SlcanFrame;
use tauri::State;

/// Reads battery voltage, VIN, Calibration ID, and CVN from the specified or default (`0x7E0`) ECU.
pub fn diag_read_ecu_info_for_can_id_inner(
    tx_can_id: Option<u32>,
    state: &FlashEngineState,
) -> Result<EcuIdentitySummary, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| read_ecu_identity_for_can_id(dev, target).map_err(|e| e.to_string()))
}

/// Reads battery voltage, VIN, Calibration ID, and CVN using the active adapter (`0x7E0`).
pub fn diag_read_ecu_info_inner(state: &FlashEngineState) -> Result<EcuIdentitySummary, String> {
    diag_read_ecu_info_for_can_id_inner(None, state)
}

/// Reads stored/confirmed and pending DTCs via UDS `0x19` with OBD Mode `03`/`07` fallback.
pub fn diag_read_dtcs_for_can_id_inner(
    tx_can_id: Option<u32>,
    state: &FlashEngineState,
) -> Result<DtcReadOutcome, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| read_dtcs_for_can_id(dev, target).map_err(|e| e.to_string()))
}

/// Reads stored/confirmed and pending DTCs from the default (`0x7E0`) ECU.
pub fn diag_read_dtcs_inner(state: &FlashEngineState) -> Result<DtcReadOutcome, String> {
    diag_read_dtcs_for_can_id_inner(None, state)
}

/// Clears DTCs and freeze frames via UDS `0x14` with OBD Mode `04` fallback.
pub fn diag_clear_dtcs_for_can_id_inner(
    tx_can_id: Option<u32>,
    state: &FlashEngineState,
) -> Result<DtcClearOutcome, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| clear_dtcs_for_can_id(dev, target).map_err(|e| e.to_string()))
}

/// Clears DTCs and freeze frames from the default (`0x7E0`) ECU.
pub fn diag_clear_dtcs_inner(state: &FlashEngineState) -> Result<DtcClearOutcome, String> {
    diag_clear_dtcs_for_can_id_inner(None, state)
}

fn ensure_diag_write_unlocked(
    dev: &dyn kivi_flashing::device::Device,
    state: &FlashEngineState,
    op: &str,
) -> Result<(), String> {
    if !dev.is_mock() && !state.is_experimental_write_unlocked() {
        return Err(format!(
            "Blocked by Protocol Firewall: {op} on live hardware requires Expert Write Unlock."
        ));
    }
    Ok(())
}

/// Issues a UDS `0x11` ECU reset (`Hard`, `KeyOffOn`, or `Soft`) to the target ECU.
pub fn diag_ecu_reset_for_can_id_inner(
    mode: EcuResetMode,
    tx_can_id: Option<u32>,
    state: &FlashEngineState,
) -> Result<EcuResetOutcome, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| {
        ensure_diag_write_unlocked(dev, state, "UDS ECUReset (0x11)")?;
        ecu_reset_for_can_id(dev, target, mode).map_err(|e| e.to_string())
    })
}

/// Issues a UDS `0x11` ECU reset (`Hard`, `KeyOffOn`, or `Soft`) to `0x7E0`.
pub fn diag_ecu_reset_inner(
    mode: EcuResetMode,
    state: &FlashEngineState,
) -> Result<EcuResetOutcome, String> {
    diag_ecu_reset_for_can_id_inner(mode, None, state)
}

/// Looks up offline J2012 / OEM DTC descriptions.
pub fn diag_lookup_dtc_inner(code: &str) -> DtcDescription {
    lookup_dtc_description(code)
}

/// Looks up DTC descriptions with optional user `.tsv` override (`CODE<TAB>DESCRIPTION`).
pub fn diag_lookup_dtc_with_tsv_inner(code: &str, tsv: Option<&str>) -> DtcDescription {
    lookup_dtc_description_with_user_tsv(code, tsv)
}

/// Reads supported OBD Mode 01 live sensor PIDs (`0x04..=0x63`).
pub fn diag_read_live_pids_inner(
    tx_can_id: Option<u32>,
    pids: Option<Vec<u8>>,
    state: &FlashEngineState,
) -> Result<ObdLiveSnapshot, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| {
        read_obd_live_snapshot(dev, target, pids.as_deref()).map_err(|e| e.to_string())
    })
}

/// Reads Mode 01 PID `0x01` I/M readiness monitors and Mode `0x0A` permanent DTCs.
pub fn diag_read_im_readiness_inner(
    tx_can_id: Option<u32>,
    state: &FlashEngineState,
) -> Result<ImReadinessSummary, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| read_im_readiness(dev, target).map_err(|e| e.to_string()))
}

/// Reads Mode 02 Freeze Frame snapshot (frame `0x00`).
pub fn diag_read_freeze_frame_inner(
    tx_can_id: Option<u32>,
    state: &FlashEngineState,
) -> Result<FreezeFrameSummary, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| read_freeze_frame(dev, target).map_err(|e| e.to_string()))
}

/// Reads Mode 06 CAN on-board monitor test values.
pub fn diag_read_mode06_monitors_inner(
    tx_can_id: Option<u32>,
    mids: Option<Vec<u8>>,
    state: &FlashEngineState,
) -> Result<Vec<Mode06TestResult>, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| {
        read_mode06_monitors(dev, target, mids.as_deref()).map_err(|e| e.to_string())
    })
}

/// Scans standard 11-bit (`0x7E0..=0x7E7`) and optional 29-bit ECUs on the active bus.
pub fn diag_scan_ecu_modules_inner(
    include_29bit: bool,
    state: &FlashEngineState,
) -> Result<Vec<DiscoveredEcuModule>, String> {
    state.with_attached_device(|dev| scan_ecu_modules(dev, include_29bit).map_err(|e| e.to_string()))
}

/// Switches UDS DiagnosticSessionControl (`0x10`).
pub fn diag_uds_enter_session_inner(
    tx_can_id: Option<u32>,
    session_subfunction: u8,
    state: &FlashEngineState,
) -> Result<String, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| {
        if !matches!(session_subfunction, 0x01 | 0x03) {
            ensure_diag_write_unlocked(
                dev,
                state,
                &format!("non-read diagnostic session 0x{session_subfunction:02X} (0x10)"),
            )?;
        }
        uds_enter_session(dev, target, session_subfunction).map_err(|e| e.to_string())
    })
}

/// Reads standard or custom UDS DIDs via service `0x22`.
pub fn diag_uds_read_dids_inner(
    tx_can_id: Option<u32>,
    dids: Option<Vec<u16>>,
    state: &FlashEngineState,
) -> Result<Vec<UdsDidValue>, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| {
        uds_read_standard_dids(dev, target, dids.as_deref()).map_err(|e| e.to_string())
    })
}

/// Runs UDS RoutineControl (`0x31`) for service resets and adaptations.
pub fn diag_uds_routine_control_inner(
    tx_can_id: Option<u32>,
    subfunction: u8,
    routine_id: u16,
    option_record: Option<Vec<u8>>,
    state: &FlashEngineState,
) -> Result<UdsRoutineOutcome, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    let rec = option_record.unwrap_or_default();
    state.with_attached_device(|dev| {
        ensure_diag_write_unlocked(dev, state, "UDS RoutineControl (0x31)")?;
        uds_routine_control(dev, target, subfunction, routine_id, &rec).map_err(|e| e.to_string())
    })
}

/// Runs UDS InputOutputControlByIdentifier (`0x2F`) for actuator tests.
pub fn diag_uds_io_control_inner(
    tx_can_id: Option<u32>,
    did: u16,
    control_param: u8,
    control_state: Option<Vec<u8>>,
    state: &FlashEngineState,
) -> Result<UdsIoControlOutcome, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    let st = control_state.unwrap_or_default();
    let outcome = state.with_attached_device(|dev| {
        if control_param != 0x00 {
            ensure_diag_write_unlocked(dev, state, "UDS InputOutputControl (0x2F)")?;
        }
        uds_io_control(dev, target, did, control_param, &st).map_err(|e| e.to_string())
    })?;
    if outcome.acknowledged {
        if matches!(control_param, 0x02 | 0x03) {
            state.record_active_io_control(target, did);
        } else if control_param == 0x00 {
            state.clear_active_io_control(target, did);
        }
    }
    Ok(outcome)
}

/// Issues UDS `0x2F ReturnControlToECU` (`0x00`) for all currently active IO controls.
pub fn diag_uds_return_all_io_controls_inner(
    state: &FlashEngineState,
) -> Result<Vec<UdsIoControlOutcome>, String> {
    let active = state.take_active_io_controls();
    if active.is_empty() {
        return Ok(Vec::new());
    }
    let mut outcomes = Vec::with_capacity(active.len());
    let mut failed: Vec<(u32, u16, String)> = Vec::new();
    let dev_res = state.with_attached_device(|dev| {
        for &(tx_id, did) in &active {
            match uds_io_control(dev, tx_id, did, 0x00, &[]) {
                Ok(out) => outcomes.push(out),
                Err(e) => failed.push((tx_id, did, e.to_string())),
            }
        }
        Ok(())
    });
    if let Err(err) = dev_res {
        for (tx_id, did) in active {
            state.record_active_io_control(tx_id, did);
        }
        return Err(err);
    }
    if !failed.is_empty() {
        let mut details = Vec::with_capacity(failed.len());
        for (tx_id, did, msg) in failed {
            state.record_active_io_control(tx_id, did);
            details.push(format!("0x{:X}/0x{:04X}: {}", tx_id, did, msg));
        }
        return Err(format!(
            "Failed returning {} of {} active 0x2F IO control(s) ({})",
            details.len(),
            active.len(),
            details.join("; ")
        ));
    }
    Ok(outcomes)
}

/// Lists modified motorcycle-to-OBD16 DLC pinout guides.
pub fn diag_moto_list_pinouts_inner() -> Vec<MotoCablePinout> {
    list_moto_cable_pinouts()
}

/// Reads live motorcycle telemetry sensors for the selected brand/protocol family.
pub fn diag_moto_read_live_sensors_inner(
    family: MotoProtocolFamily,
    state: &FlashEngineState,
) -> Result<MotoLiveSnapshot, String> {
    state.with_attached_device(|dev| moto_read_live_sensors(dev, family).map_err(|e| e.to_string()))
}

/// Reads motorcycle DTCs or Honda PGM-FI blink codes.
pub fn diag_moto_read_dtcs_inner(
    family: MotoProtocolFamily,
    state: &FlashEngineState,
) -> Result<DtcReadOutcome, String> {
    state.with_attached_device(|dev| moto_read_dtcs(dev, family).map_err(|e| e.to_string()))
}

/// Clears motorcycle DTC memory for the selected protocol family.
pub fn diag_moto_clear_dtcs_inner(
    family: MotoProtocolFamily,
    state: &FlashEngineState,
) -> Result<DtcClearOutcome, String> {
    state.with_attached_device(|dev| moto_clear_dtcs(dev, family).map_err(|e| e.to_string()))
}

/// Reads the 5-byte Honda PGM-FI ECM Identifier and matches motorcycle flash boundary profiles.
pub fn diag_moto_honda_ecm_id_inner(state: &FlashEngineState) -> Result<HondaEcmIdentity, String> {
    state.with_attached_device(|dev| honda_kline_read_ecm_id(dev).map_err(|e| e.to_string()))
}

/// Probes ELM327 / STN clone firmware capabilities (`ATSH`, `ATCAF0`, K-Line, `STDI`).
pub fn diag_probe_elm_capabilities_inner(
    state: &FlashEngineState,
) -> Result<ElmCapabilityReport, String> {
    state.with_attached_device(|dev| probe_elm_capabilities(dev).map_err(|e| e.to_string()))
}

fn is_allowed_readonly_at_or_st(compact: &str) -> bool {
    if matches!(
        compact,
        "ATI"
            | "ATZ"
            | "ATRV"
            | "ATDP"
            | "ATDPN"
            | "AT@1"
            | "AT@2"
            | "ATD"
            | "ATD0"
            | "ATE0"
            | "ATE1"
            | "ATL0"
            | "ATL1"
            | "ATS0"
            | "ATS1"
            | "ATH0"
            | "ATH1"
            | "ATCAF0"
            | "ATCAF1"
            | "ATAL"
            | "STDI"
            | "STSLCS"
            | "STPRS"
    ) {
        return true;
    }
    let hex_suffix = |rest: &str| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_hexdigit());
    if let Some(rest) = compact.strip_prefix("ATSP") {
        return matches!(rest, "0" | "00") || (rest.len() <= 2 && hex_suffix(rest));
    }
    if let Some(rest) = compact.strip_prefix("ATSH") {
        return matches!(rest.len(), 3 | 6 | 8) && hex_suffix(rest);
    }
    if let Some(rest) = compact.strip_prefix("ATCRA") {
        return rest.is_empty() || (matches!(rest.len(), 3 | 8) && hex_suffix(rest));
    }
    if let Some(rest) = compact.strip_prefix("ATFCSH") {
        return matches!(rest.len(), 3 | 8) && hex_suffix(rest);
    }
    if let Some(rest) = compact.strip_prefix("ATFCSD") {
        return rest.len() <= 16 && rest.len().is_multiple_of(2) && hex_suffix(rest);
    }
    if let Some(rest) = compact.strip_prefix("ATFCSM") {
        return rest.len() <= 2 && hex_suffix(rest);
    }
    false
}

/// Protocol firewall enforcing a strict read-only allowlist for raw ELM / K-Line / UDS terminal commands.
pub fn validate_raw_diag_command(cmd: &str) -> Result<(), String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return Err("Raw command must not be empty".to_string());
    }
    if trimmed
        .bytes()
        .any(|b| !b.is_ascii() || b < 0x20 || b == 0x7F || b == b';')
    {
        return Err(
            "Blocked by Protocol Firewall: control characters, semicolons, and non-ASCII bytes are forbidden in raw commands."
                .to_string(),
        );
    }

    let compact: String = trimmed
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if compact.starts_with("ATPP") {
        return Err(
            "Blocked by Protocol Firewall: AT Programmable Parameter (ATPP) commands are disabled in safe mode."
                .to_string(),
        );
    }

    let tokens: Vec<String> = trimmed
        .split_whitespace()
        .map(|t| t.to_ascii_uppercase())
        .collect();
    if tokens.is_empty() {
        return Err("Raw command must not be empty".to_string());
    }

    let (has_can_id, hex_stream) = if let Some(stripped) = compact.strip_prefix("ATAL") {
        if stripped.is_empty() {
            return Ok(());
        }
        (false, stripped.to_string())
    } else if compact.starts_with("AT") || compact.starts_with("ST") {
        if is_allowed_readonly_at_or_st(&compact) {
            return Ok(());
        }
        return Err(format!(
            "Blocked by Protocol Firewall: adapter command '{compact}' is not in the read-only AT/ST safe allowlist."
        ));
    } else if (tokens[0].len() == 3 || tokens[0].len() == 8)
        && tokens.len() >= 2
        && tokens[0].bytes().all(|b| b.is_ascii_hexdigit())
    {
        (true, tokens[1..].concat())
    } else {
        (false, compact)
    };

    if hex_stream.len() < 2
        || !hex_stream.len().is_multiple_of(2)
        || !hex_stream.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(
            "Blocked by Protocol Firewall: raw frame in safe mode must be an even-length hex PDU or read-only AT/ST query."
                .to_string(),
        );
    }

    let mut bytes = Vec::with_capacity(hex_stream.len() / 2);
    for pair in hex_stream.as_bytes().as_chunks::<2>().0 {
        let s = std::str::from_utf8(pair).map_err(|_| "invalid hex".to_string())?;
        let val = u8::from_str_radix(s, 16).map_err(|_| "invalid hex".to_string())?;
        bytes.push(val);
    }

    let is_safe_pdu = |slice: &[u8]| -> bool {
        let Some(&sid) = slice.first() else {
            return false;
        };
        let sub = slice.get(1).copied();
        match sid {
            0x01 | 0x02 | 0x03 | 0x06 | 0x07 | 0x09 | 0x0A | 0x19 | 0x21 | 0x22 | 0x3E => true,
            0x10 => matches!(sub, Some(0x01 | 0x03)),
            _ => false,
        }
    };

    let pdu: &[u8] = if has_can_id {
        if (0x01..=0x07).contains(&bytes[0]) {
            if bytes.len() == (bytes[0] as usize) + 1 {
                &bytes[1..]
            } else {
                return Err(
                    "Blocked by Protocol Firewall: malformed ISO-TP single-frame length byte."
                        .to_string(),
                );
            }
        } else if (0x10..=0x3F).contains(&bytes[0]) && !is_safe_pdu(&bytes) {
            return Err(
                "Blocked by Protocol Firewall: multi-frame ISO-TP control frames require Expert Write Unlock and unsafe override."
                    .to_string(),
            );
        } else {
            &bytes
        }
    } else if (0x02..=0x07).contains(&bytes[0]) && bytes.len() == (bytes[0] as usize) + 1 {
        if !is_safe_pdu(&bytes) || !is_safe_pdu(&bytes[1..]) {
            return Err(
                "Blocked by Protocol Firewall: unsafe diagnostic service identifier inside frame."
                    .to_string(),
            );
        }
        &bytes
    } else if (0x10..=0x3F).contains(&bytes[0]) && !is_safe_pdu(&bytes) {
        return Err(
            "Blocked by Protocol Firewall: unsafe UDS service or ISO-TP control frame requires Expert Write Unlock."
                .to_string(),
        );
    } else {
        &bytes
    };

    let sid = pdu.first().copied().ok_or_else(|| {
        "Blocked by Protocol Firewall: empty diagnostic service identifier".to_string()
    })?;
    if !is_safe_pdu(pdu) {
        return Err(format!(
            "Blocked by Protocol Firewall: raw UDS/OBD service 0x{sid:02X} is outside the read-only allowlist and requires Expert Write Unlock and explicit unsafe override."
        ));
    }

    Ok(())
}

/// Sends a raw ASCII AT / OBD / K-Line text command with Protocol Firewall enforcement.
pub fn diag_send_raw_command_checked_inner(
    command: &str,
    allow_unsafe: bool,
    state: &FlashEngineState,
) -> Result<String, String> {
    if command.trim().is_empty() {
        return Err("Raw command must not be empty".to_string());
    }
    let bypass = allow_unsafe && state.is_experimental_write_unlocked();
    if !bypass {
        validate_raw_diag_command(command)?;
    }
    state.with_attached_device(|dev| dev.send_raw_command(command).map_err(|e| e.to_string()))
}

/// Sends a raw ASCII AT / OBD / K-Line text command on an attached ELM327 bridge.
pub fn diag_send_raw_command_inner(
    command: &str,
    state: &FlashEngineState,
) -> Result<String, String> {
    diag_send_raw_command_checked_inner(command, false, state)
}

#[tauri::command]
pub fn diag_read_ecu_info(
    tx_can_id: Option<u32>,
    state: State<'_, FlashEngineState>,
) -> Result<EcuIdentitySummary, String> {
    diag_read_ecu_info_for_can_id_inner(tx_can_id, &state)
}

#[tauri::command]
pub fn diag_read_dtcs(
    tx_can_id: Option<u32>,
    state: State<'_, FlashEngineState>,
) -> Result<DtcReadOutcome, String> {
    diag_read_dtcs_for_can_id_inner(tx_can_id, &state)
}

#[tauri::command]
pub fn diag_clear_dtcs(
    tx_can_id: Option<u32>,
    state: State<'_, FlashEngineState>,
) -> Result<DtcClearOutcome, String> {
    diag_clear_dtcs_for_can_id_inner(tx_can_id, &state)
}

#[tauri::command]
pub fn diag_ecu_reset(
    mode: EcuResetMode,
    tx_can_id: Option<u32>,
    state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<EcuResetOutcome, String> {
    guard_physical_flash_against_simulator(&app_state)?;
    diag_ecu_reset_for_can_id_inner(mode, tx_can_id, &state)
}

#[tauri::command]
pub fn diag_lookup_dtc(code: String) -> DtcDescription {
    diag_lookup_dtc_inner(&code)
}

#[tauri::command]
pub fn diag_lookup_dtc_with_tsv(code: String, tsv: Option<String>) -> DtcDescription {
    diag_lookup_dtc_with_tsv_inner(&code, tsv.as_deref())
}

#[tauri::command]
pub fn diag_read_live_pids(
    tx_can_id: Option<u32>,
    pids: Option<Vec<u8>>,
    state: State<'_, FlashEngineState>,
) -> Result<ObdLiveSnapshot, String> {
    diag_read_live_pids_inner(tx_can_id, pids, &state)
}

#[tauri::command]
pub fn diag_read_im_readiness(
    tx_can_id: Option<u32>,
    state: State<'_, FlashEngineState>,
) -> Result<ImReadinessSummary, String> {
    diag_read_im_readiness_inner(tx_can_id, &state)
}

#[tauri::command]
pub fn diag_read_freeze_frame(
    tx_can_id: Option<u32>,
    state: State<'_, FlashEngineState>,
) -> Result<FreezeFrameSummary, String> {
    diag_read_freeze_frame_inner(tx_can_id, &state)
}

#[tauri::command]
pub fn diag_read_mode06_monitors(
    tx_can_id: Option<u32>,
    mids: Option<Vec<u8>>,
    state: State<'_, FlashEngineState>,
) -> Result<Vec<Mode06TestResult>, String> {
    diag_read_mode06_monitors_inner(tx_can_id, mids, &state)
}

#[tauri::command]
pub fn diag_scan_ecu_modules(
    include_29bit: Option<bool>,
    state: State<'_, FlashEngineState>,
) -> Result<Vec<DiscoveredEcuModule>, String> {
    diag_scan_ecu_modules_inner(include_29bit.unwrap_or(false), &state)
}

#[tauri::command]
pub fn diag_uds_enter_session(
    tx_can_id: Option<u32>,
    session_subfunction: u8,
    state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<String, String> {
    guard_physical_flash_against_simulator(&app_state)?;
    diag_uds_enter_session_inner(tx_can_id, session_subfunction, &state)
}

#[tauri::command]
pub fn diag_uds_read_dids(
    tx_can_id: Option<u32>,
    dids: Option<Vec<u16>>,
    state: State<'_, FlashEngineState>,
) -> Result<Vec<UdsDidValue>, String> {
    diag_uds_read_dids_inner(tx_can_id, dids, &state)
}

#[tauri::command]
pub fn diag_uds_routine_control(
    tx_can_id: Option<u32>,
    subfunction: u8,
    routine_id: u16,
    option_record: Option<Vec<u8>>,
    state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<UdsRoutineOutcome, String> {
    guard_physical_flash_against_simulator(&app_state)?;
    diag_uds_routine_control_inner(tx_can_id, subfunction, routine_id, option_record, &state)
}

#[tauri::command]
pub fn diag_uds_io_control(
    tx_can_id: Option<u32>,
    did: u16,
    control_param: u8,
    control_state: Option<Vec<u8>>,
    state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<UdsIoControlOutcome, String> {
    guard_physical_flash_against_simulator(&app_state)?;
    diag_uds_io_control_inner(tx_can_id, did, control_param, control_state, &state)
}

#[tauri::command]
pub fn diag_uds_return_all_io_controls(
    state: State<'_, FlashEngineState>,
) -> Result<Vec<UdsIoControlOutcome>, String> {
    diag_uds_return_all_io_controls_inner(&state)
}

#[tauri::command]
pub fn diag_moto_list_pinouts() -> Vec<MotoCablePinout> {
    diag_moto_list_pinouts_inner()
}

#[tauri::command]
pub fn diag_moto_read_live_sensors(
    family: MotoProtocolFamily,
    state: State<'_, FlashEngineState>,
) -> Result<MotoLiveSnapshot, String> {
    diag_moto_read_live_sensors_inner(family, &state)
}

#[tauri::command]
pub fn diag_moto_read_dtcs(
    family: MotoProtocolFamily,
    state: State<'_, FlashEngineState>,
) -> Result<DtcReadOutcome, String> {
    diag_moto_read_dtcs_inner(family, &state)
}

#[tauri::command]
pub fn diag_moto_clear_dtcs(
    family: MotoProtocolFamily,
    state: State<'_, FlashEngineState>,
) -> Result<DtcClearOutcome, String> {
    diag_moto_clear_dtcs_inner(family, &state)
}

#[tauri::command]
pub fn diag_moto_honda_ecm_id(state: State<'_, FlashEngineState>) -> Result<HondaEcmIdentity, String> {
    diag_moto_honda_ecm_id_inner(&state)
}

#[tauri::command]
pub fn diag_probe_elm_capabilities(
    state: State<'_, FlashEngineState>,
) -> Result<ElmCapabilityReport, String> {
    diag_probe_elm_capabilities_inner(&state)
}

#[tauri::command]
pub fn diag_send_raw_command(
    command: String,
    allow_unsafe: Option<bool>,
    state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<String, String> {
    guard_physical_flash_against_simulator(&app_state)?;
    diag_send_raw_command_checked_inner(&command, allow_unsafe.unwrap_or(false), &state)
}

#[tauri::command]
pub fn diag_read_live_pids_batched(
    tx_can_id: Option<u32>,
    pids: Vec<u8>,
    state: State<'_, FlashEngineState>,
) -> Result<ObdLiveSnapshot, String> {
    let target = tx_can_id.unwrap_or(0x0000_07E0);
    state.with_attached_device(|dev| {
        read_obd_live_snapshot_batched(dev, target, &pids).map_err(|e| e.to_string())
    })
}

/// Decodes a hex-encoded read-only VAG KW1281 K-Line block (`[len, ctr, title, ..., 0x03]`).
pub fn diag_decode_kw1281_hex_inner(hex_str: &str) -> Result<Kw1281DecodedSummary, String> {
    let clean: String = hex_str.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() || !clean.len().is_multiple_of(2) {
        return Err("Enter an even number of hex nibbles for KW1281 block decoding".to_string());
    }
    let mut bytes = Vec::with_capacity(clean.len() / 2);
    for pair in clean.as_bytes().as_chunks::<2>().0 {
        let s = std::str::from_utf8(pair).map_err(|e| e.to_string())?;
        let b = u8::from_str_radix(s, 16).map_err(|e| format!("Invalid hex byte '{s}': {e}"))?;
        bytes.push(b);
    }
    decode_kw1281_wire_summary(&bytes).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn diag_decode_kw1281_hex(hex_str: String) -> Result<Kw1281DecodedSummary, String> {
    diag_decode_kw1281_hex_inner(&hex_str)
}

/// Parses one Lawicel SLCAN ASCII frame (`t iiil dd..` or `T iiiiiiiil dd..`).
pub fn diag_parse_slcan_line_inner(line: &str) -> Result<SlcanFrame, String> {
    SlcanFrame::parse_line(line).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn diag_parse_slcan_line(line: String) -> Result<SlcanFrame, String> {
    diag_parse_slcan_line_inner(&line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash_commands::TransportChoice;
    use kivi_flashing::device::{Device, DeviceKind, MockDevice, ScriptedReply, TransportKind};
    use kivi_flashing::hardware_kernel_session::{SharedDevice, UdsHardwareKernelSession};
    use kivi_flashing::j2534_types::{PassThruMsg, ProtocolId};

    fn attach_scripted_elm(script: Vec<ScriptedReply>) -> FlashEngineState {
        let mut dev = MockDevice::new(DeviceKind::Serial, "ELM327 Test", TransportKind::Serial);
        dev.open().unwrap();
        dev.connect(ProtocolId::Iso15765, 500_000).unwrap();
        dev.set_voltage_millivolts(12_650);
        dev.set_script(script);

        let dummy = MockDevice::new(DeviceKind::Serial, "Dummy Session", TransportKind::Serial);
        let session = UdsHardwareKernelSession::new(SharedDevice::new(Box::new(dummy)), 0x10_000);

        let state = FlashEngineState::default();
        state.attach_custom_transport(Box::new(dev), Box::new(session), TransportChoice::Serial);
        state
    }

    fn reply(bytes: Vec<u8>) -> ScriptedReply {
        ScriptedReply::Message(PassThruMsg::new(ProtocolId::Iso15765, bytes))
    }

    #[test]
    fn requires_an_attached_device_before_running_diagnostics() {
        let state = FlashEngineState::default();
        let err = diag_read_dtcs_inner(&state).unwrap_err();
        assert!(err.contains("No flash/OBD device attached"), "got {err}");
    }

    #[test]
    fn tauri_diag_wrappers_roundtrip_info_dtc_clear_and_reset() {
        let mut vin = vec![0x62, 0xF1, 0x90];
        vin.extend_from_slice(b"MLHJC7500L5000123");

        let state = attach_scripted_elm(vec![
            // read_ecu_identity: UDS VIN + Mode09 Cal-ID + Mode09 CVN
            reply(vin),
            reply({
                let mut r = vec![0x49, 0x04, 0x01];
                r.extend_from_slice(b"38770-K15-901");
                r
            }),
            reply(vec![0x49, 0x06, 0x01, 0xAA, 0xBB, 0xCC, 0xDD]),
            // read_dtcs: UDS 0x19 -> 1 DTC P0171
            reply(vec![0x59, 0x02, 0xFF, 0x01, 0x71, 0x00, 0x08]),
            // clear_dtcs: UDS 0x14 positive
            reply(vec![0x54]),
            // ecu_reset: Soft reset positive
            reply(vec![0x51, 0x03]),
        ]);

        let info = diag_read_ecu_info_inner(&state).unwrap();
        assert_eq!(info.battery_mv, Some(12_650));
        assert_eq!(info.vin.as_deref(), Some("MLHJC7500L5000123"));
        assert_eq!(info.cal_id.as_deref(), Some("38770-K15-901"));
        assert_eq!(info.cvn.as_deref(), Some("AABBCCDD"));

        let dtc_res = diag_read_dtcs_inner(&state).unwrap();
        assert_eq!(dtc_res.dtcs.len(), 1);
        assert_eq!(dtc_res.dtcs[0].code, "P0171");

        let clear_res = diag_clear_dtcs_inner(&state).unwrap();
        assert!(clear_res.cleared);

        let reset_res = diag_ecu_reset_inner(EcuResetMode::Soft, &state).unwrap();
        assert!(reset_res.acknowledged);
        assert_eq!(reset_res.mode, EcuResetMode::Soft);
    }

    #[test]
    fn raw_command_and_capability_probe_handle_elm_and_non_elm_transports() {
        let mock_state = attach_scripted_elm(vec![]);
        let blank_err = diag_send_raw_command_inner("   ", &mock_state).unwrap_err();
        assert!(blank_err.contains("must not be empty"), "got {blank_err}");
        let probe_err = diag_probe_elm_capabilities_inner(&mock_state).unwrap_err();
        assert!(!probe_err.is_empty());

        struct CloneElmStub(MockDevice);
        impl Device for CloneElmStub {
            fn open(&mut self) -> Result<(), kivi_flashing::device::DeviceError> {
                self.0.open()
            }
            fn close(&mut self) -> Result<(), kivi_flashing::device::DeviceError> {
                self.0.close()
            }
            fn connect(
                &mut self,
                p: ProtocolId,
                b: u32,
            ) -> Result<(), kivi_flashing::device::DeviceError> {
                self.0.connect(p, b)
            }
            fn disconnect(&mut self) -> Result<(), kivi_flashing::device::DeviceError> {
                self.0.disconnect()
            }
            fn send(&mut self, m: &PassThruMsg) -> Result<(), kivi_flashing::device::DeviceError> {
                self.0.send(m)
            }
            fn receive(&mut self) -> Result<PassThruMsg, kivi_flashing::device::DeviceError> {
                self.0.receive()
            }
            fn read_voltage_millivolts(&mut self) -> Result<u32, kivi_flashing::device::DeviceError> {
                self.0.read_voltage_millivolts()
            }
            fn info(&self) -> kivi_flashing::device::DeviceInfo {
                self.0.info()
            }
            fn is_open(&self) -> bool {
                self.0.is_open()
            }
            fn is_connected(&self) -> bool {
                self.0.is_connected()
            }
            fn connected_protocol(&self) -> Option<ProtocolId> {
                self.0.connected_protocol()
            }
            fn is_mock(&self) -> bool {
                true
            }
            fn supports_flashing(&self) -> bool {
                false
            }
            fn send_raw_command(
                &mut self,
                cmd: &str,
            ) -> Result<String, kivi_flashing::device::DeviceError> {
                match cmd.trim() {
                    "ATI" => Ok("ELM327 v2.1".to_string()),
                    "ATDPN" => Ok("A6".to_string()),
                    "STDI" | "ATCAF0" | "ATTP5" | "ATBI" => Ok("?".to_string()),
                    _ => Ok("OK".to_string()),
                }
            }
        }

        let mut raw_dev = MockDevice::new(DeviceKind::Serial, "Clone ELM Stub", TransportKind::Serial);
        raw_dev.open().unwrap();
        raw_dev.connect(ProtocolId::Iso15765, 500_000).unwrap();
        let dummy = MockDevice::new(DeviceKind::Serial, "Dummy", TransportKind::Serial);
        let session = UdsHardwareKernelSession::new(SharedDevice::new(Box::new(dummy)), 0x10_000);
        let state = FlashEngineState::default();
        state.attach_custom_transport(
            Box::new(CloneElmStub(raw_dev)),
            Box::new(session),
            TransportChoice::Serial,
        );

        assert_eq!(diag_send_raw_command_inner("ATI", &state).unwrap(), "ELM327 v2.1");
        let caps = diag_probe_elm_capabilities_inner(&state).unwrap();
        assert_eq!(caps.adapter_banner, "ELM327 v2.1");
        assert_eq!(caps.chip_tier, "limited_clone_v21");
        assert!(caps.supports_atsh);
        assert!(!caps.supports_atcaf0);
        assert!(!caps.supports_kline_atsp5);
        assert!(!caps.supports_atbi);
        assert!(!caps.supports_st_commands);
        assert!(caps.warnings.len() >= 2);
    }

    #[test]
    fn phase2_diag_wrappers_cover_dtc_lookup_live_pids_readiness_and_uds_services() {
        let info = diag_lookup_dtc_inner("P0300");
        assert!(info.summary.contains("Misfire"));
        let ovr = diag_lookup_dtc_with_tsv_inner("P1296", Some("P1296\tCustom VAG cooling check"));
        assert_eq!(ovr.summary, "Custom VAG cooling check");

        let state = attach_scripted_elm(vec![
            // live pids: bitmap 01-20 (RPM only) + RPM 2500
            reply(vec![0x41, 0x00, 0x00, 0x10, 0x00, 0x00]),
            reply(vec![0x41, 0x0C, 0x27, 0x10]),
            // readiness 01 01 + mode 0A empty
            reply(vec![0x41, 0x01, 0x00, 0x07, 0x01, 0x00]),
            reply(vec![0x4A, 0x00]),
            // uds session 0x03 + did 0xF187 + routine 0xFF00 + io 0x1234
            reply(vec![0x50, 0x03, 0x00, 0x32]),
            reply(vec![0x62, 0xF1, 0x87, b'K', b'I', b'V', b'I']),
            reply(vec![0x71, 0x01, 0xFF, 0x00]),
            reply(vec![0x6F, 0x12, 0x34, 0x00]),
        ]);

        let live = diag_read_live_pids_inner(None, None, &state).unwrap();
        assert_eq!(live.readings.len(), 1);
        assert_eq!(live.readings[0].value, 2500.0);

        let readiness = diag_read_im_readiness_inner(None, &state).unwrap();
        assert!(!readiness.mil_on);
        assert_eq!(readiness.monitors.len(), 4);

        let sess = diag_uds_enter_session_inner(None, 0x03, &state).unwrap();
        assert!(sess.contains("0x03"));
        let dids = diag_uds_read_dids_inner(None, Some(vec![0xF187]), &state).unwrap();
        assert_eq!(dids[0].ascii.as_deref(), Some("KIVI"));
        let routine = diag_uds_routine_control_inner(None, 0x01, 0xFF00, None, &state).unwrap();
        assert!(routine.acknowledged);
        let io = diag_uds_io_control_inner(None, 0x1234, 0x00, None, &state).unwrap();
        assert!(io.acknowledged);

        assert!(diag_moto_list_pinouts_inner().len() >= 6);
        let mut moto_dev = MockDevice::new(DeviceKind::KLineSerial, "Moto KKL", TransportKind::Serial);
        moto_dev.open().unwrap();
        moto_dev.connect(ProtocolId::Iso14230, 10_400).unwrap();
        moto_dev.set_script(vec![
            ScriptedReply::Message(PassThruMsg::new(ProtocolId::Iso14230, vec![0x02, 0x04, 0x00, 0xFA])),
            ScriptedReply::Message(PassThruMsg::new(
                ProtocolId::Iso14230,
                vec![0x02, 0x0A, 0x71, 0x00, 0x01, 0x00, 0x2B, 0x01, 0x01, 0x57],
            )),
        ]);
        let dummy = MockDevice::new(DeviceKind::KLineSerial, "Dummy", TransportKind::Serial);
        let sess = UdsHardwareKernelSession::new(SharedDevice::new(Box::new(dummy)), 0x10_000);
        let moto_state = FlashEngineState::default();
        moto_state.attach_custom_transport(
            Box::new(moto_dev),
            Box::new(sess),
            TransportChoice::KLineSerial,
        );
        let ecm = diag_moto_honda_ecm_id_inner(&moto_state).unwrap();
        assert_eq!(ecm.ecm_id_hex, "01002B0101");

        let kw = diag_decode_kw1281_hex_inner("0901F64B495649203103").expect("kw1281 decode");
        assert_eq!(kw.title, 0xF6);
        assert!(kw.read_only);
        assert_eq!(kw.ascii_id.as_deref(), Some("KIVI 1"));

        let sl = diag_parse_slcan_line_inner("t7E83410C1AF8").expect("slcan parse");
        assert_eq!(sl.id, 0x7E8);
        assert_eq!(sl.data, vec![0x41, 0x0C, 0x1A]);
    }

    #[test]
    fn raw_command_firewall_blocks_destructive_frames_unless_unlocked_and_overridden() {
        assert!(validate_raw_diag_command("0100").is_ok());
        assert!(validate_raw_diag_command("ATI").is_ok());
        assert!(validate_raw_diag_command("27 01").is_err());
        assert!(validate_raw_diag_command("7E0 2E F1 90 41").is_err());
        assert!(validate_raw_diag_command("31 01 FF 00").is_err());
        assert!(validate_raw_diag_command("34 00 44").is_err());
        assert!(validate_raw_diag_command("ATPP 0C SV 01").is_err());
        assert!(validate_raw_diag_command("AT PP 0C ON").is_err());
        assert!(validate_raw_diag_command("0100\r\n2701").is_err());
        assert!(validate_raw_diag_command("7E0 €").is_err());
        assert!(validate_raw_diag_command("2 7 01").is_err());
        assert!(validate_raw_diag_command("02 27 01").is_err());

        let dev = MockDevice::new(DeviceKind::Mock, "Mock ELM", TransportKind::Serial);
        let dummy = MockDevice::new(DeviceKind::Mock, "Dummy", TransportKind::Serial);
        let sess = UdsHardwareKernelSession::new(SharedDevice::new(Box::new(dummy)), 0x10_000);
        let state = FlashEngineState::default();
        state.attach_custom_transport(Box::new(dev), Box::new(sess), TransportChoice::Serial);

        // Even with allow_unsafe=true, locked state must reject raw SID 0x2E.
        assert!(diag_send_raw_command_checked_inner("2E F1 90 41", true, &state).is_err());
        state.set_experimental_write_unlocked(true);
        // Once unlocked and allow_unsafe=false, still blocked; allow_unsafe=true passes firewall (MockDevice lacks raw UART bridge).
        assert!(diag_send_raw_command_checked_inner("2E F1 90 41", false, &state).is_err());
        let unlocked_err = diag_send_raw_command_checked_inner("2E F1 90 41", true, &state).unwrap_err();
        assert!(!unlocked_err.contains("Protocol Firewall"), "got: {unlocked_err}");
    }

    #[test]
    fn uds_io_control_tracks_active_overrides_and_returns_all() {
        let state = attach_scripted_elm(vec![
            reply(vec![0x6F, 0x12, 0x34, 0x03]),
            reply(vec![0x6F, 0x12, 0x34, 0x00]),
        ]);
        let start = diag_uds_io_control_inner(Some(0x7E0), 0x1234, 0x03, Some(vec![0x01]), &state)
            .expect("start io control");
        assert!(start.acknowledged);

        let returned = diag_uds_return_all_io_controls_inner(&state).expect("return all io controls");
        assert_eq!(returned.len(), 1);
        assert_eq!(returned[0].did, 0x1234);
        assert_eq!(returned[0].control_param, 0x00);

        // Second call is an idempotent empty list once all tracked overrides were returned.
        assert!(diag_uds_return_all_io_controls_inner(&state).unwrap().is_empty());
    }

    #[test]
    fn uds_return_all_io_controls_preserves_pairs_when_detached_or_partially_failed() {
        let state = attach_scripted_elm(vec![
            reply(vec![0x6F, 0x12, 0x34, 0x03]),
            reply(vec![0x6F, 0x56, 0x78, 0x03]),
            // Return attempt 1: first succeeds, second returns NRC 0x22 (conditions not correct)
            reply(vec![0x6F, 0x12, 0x34, 0x00]),
            reply(vec![0x7F, 0x2F, 0x22]),
            // Return attempt 2 after fixing failure: only failed DID 0x5678 remains!
            reply(vec![0x6F, 0x56, 0x78, 0x00]),
        ]);

        diag_uds_io_control_inner(Some(0x7E0), 0x1234, 0x03, Some(vec![0x01]), &state)
            .expect("start 0x1234");
        diag_uds_io_control_inner(Some(0x7E0), 0x5678, 0x03, Some(vec![0x02]), &state)
            .expect("start 0x5678");

        let partial_err = diag_uds_return_all_io_controls_inner(&state)
            .expect_err("partial failure should surface failed DID");
        assert!(partial_err.contains("0x5678"), "got: {partial_err}");

        let retry = diag_uds_return_all_io_controls_inner(&state)
            .expect("retry returns remaining failed DID only");
        assert_eq!(retry.len(), 1);
        assert_eq!(retry[0].did, 0x5678);

        assert!(diag_uds_return_all_io_controls_inner(&state).unwrap().is_empty());

        // Also verify detached device keeps active IO controls tracked for reconnect.
        let detached = FlashEngineState::default();
        detached.record_active_io_control(0x7E0, 0xABCD);
        assert!(diag_uds_return_all_io_controls_inner(&detached).is_err());
        assert_eq!(detached.take_active_io_controls(), vec![(0x7E0, 0xABCD)]);
    }

    #[test]
    fn raw_diag_command_allowlist_blocks_writes_and_resets() {
        assert!(validate_raw_diag_command("ATI").is_ok());
        assert!(validate_raw_diag_command("ATRV").is_ok());
        assert!(validate_raw_diag_command("01 00").is_ok());
        assert!(validate_raw_diag_command("22 F1 90").is_ok());

        for unsafe_cmd in ["11 01", "2E F1 90 41", "3D 00 10 00 04", "27 01", "ATWS"] {
            assert!(
                validate_raw_diag_command(unsafe_cmd).is_err(),
                "expected raw diag allowlist to reject '{unsafe_cmd}'"
            );
        }
    }
}
