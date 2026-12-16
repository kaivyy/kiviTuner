//! Tauri IPC handlers and hardware transport state for ECU dump & flash operations.
//!
//! All production paths attach real hardware transports:
//! - J2534 Pass-Thru DLLs (`J2534Device`)
//! - Native Tactrix OpenPort 2.0 USB-CDC (`LiveOpenPort2Device`)
//! - Serial ELM327 / STN1110 (`SerialElmDevice`)
//! - ISO 13400 Diagnostics over IP (`DoIpDevice`)
//! - Linux SocketCAN (`SocketCanDevice`)
//!
//! Test doubles live strictly under `[dev-dependencies]` and are injected in
//! integration tests via [`FlashEngineState::attach_custom_transport`].

mod attach;
mod drivers;
mod ops;
mod state;
mod types;

pub use crate::flash_stream::{DumpStreamPayload, FlashProgressEvent, UdsDumpStreamPayload};
pub use attach::{
    attach_doip_inner, attach_elm_wifi_inner, attach_j2534_inner, attach_kline_serial_inner,
    attach_openport2_inner, attach_serial_configured_inner, attach_serial_inner,
    attach_serial_with_baud_inner, attach_socketcan_inner, configure_flash_session_inner,
    detach_transport_inner, reconfigure_transport_protocol_inner,
};
pub use drivers::{
    auto_connect_flash_transport_inner, list_flash_devices_inner, list_j2534_drivers_inner,
    list_hardware_verification_matrix_inner, list_serial_ports_inner,
};
pub(crate) use ops::flash_ecu_prepared_guarded_with_progress;
pub use ops::{
    clear_bus_flight_log_inner, clear_flash_recovery_journal_inner,
    confirm_flash_extended_policy_inner, confirm_flash_safety_and_policy_inner,
    confirm_flash_safety_context_inner, dump_ecu_inner,
    dump_ecu_inner_with_progress, dump_ecu_uds23_inner, dump_ecu_uds23_inner_with_progress,
    export_bus_flight_log_asc_inner, export_bus_flight_log_jsonl_inner, flash_ecu_inner,
    get_bus_flight_log_inner, get_experimental_write_unlock_inner,
    get_flash_recovery_status_inner, set_experimental_write_unlock_inner,
};
pub use state::FlashEngineState;
pub use types::{
    describe_transport, AutoConnectOutcome, DiscoveredDriver, DumpAuditReport, DumpResultPayload,
    FlashAuditReport, FlashDeviceDescriptor, FlashExtendedPolicy, FlashRecoveryStatusPayload,
    FlashResultPayload, RecoveryJournalSnapshot, SafetyContext, SerialPortRow,
    SessionProtocolChoice, TransportChoice, UdsDumpPayload,
};

use crate::commands::AppState;
use kivi_flashing::flight_recorder::BusFrameRecord;
use kivi_flashing::hardware_matrix::HardwareTargetCapability;
use kivi_flashing::serial_elm_device::ElmBusProfile;
use tauri::State;

#[tauri::command]
pub fn list_flash_devices(state: State<'_, FlashEngineState>) -> Result<Vec<FlashDeviceDescriptor>, String> {
    list_flash_devices_inner(&state)
}

#[tauri::command]
pub fn list_j2534_drivers() -> Result<Vec<DiscoveredDriver>, String> {
    list_j2534_drivers_inner()
}

#[tauri::command]
pub fn list_serial_ports() -> Result<Vec<SerialPortRow>, String> {
    list_serial_ports_inner()
}

#[tauri::command]
pub fn attach_j2534_transport(path: String, state: State<'_, FlashEngineState>) -> Result<(), String> {
    attach_j2534_inner(&path, &state)
}

#[tauri::command]
pub fn attach_openport2_transport(
    port: String,
    state: State<'_, FlashEngineState>,
) -> Result<(), String> {
    attach_openport2_inner(&port, &state)
}

#[tauri::command]
pub fn attach_serial_transport(
    port: String,
    baud_rate: Option<u32>,
    bus_profile: Option<ElmBusProfile>,
    state: State<'_, FlashEngineState>,
) -> Result<u32, String> {
    attach_serial_configured_inner(&port, baud_rate, bus_profile, &state)
}

#[tauri::command]
pub fn attach_elm_wifi_transport(
    host_port: String,
    bus_profile: Option<ElmBusProfile>,
    state: State<'_, FlashEngineState>,
) -> Result<(), String> {
    attach_elm_wifi_inner(&host_port, bus_profile, &state)
}

#[tauri::command]
pub fn attach_kline_serial_transport(
    port: String,
    baud_rate: Option<u32>,
    state: State<'_, FlashEngineState>,
) -> Result<(), String> {
    attach_kline_serial_inner(&port, baud_rate, &state)
}

#[tauri::command]
pub fn reconfigure_transport_protocol(
    protocol: String,
    baud_rate: u32,
    tx_can_id: Option<u32>,
    rx_can_id: Option<u32>,
    kline_no_checksum: Option<bool>,
    state: State<'_, FlashEngineState>,
) -> Result<(), String> {
    reconfigure_transport_protocol_inner(
        &protocol,
        baud_rate,
        tx_can_id,
        rx_can_id,
        kline_no_checksum,
        &state,
    )
}

#[tauri::command]
pub fn attach_doip_transport(
    host_port: String,
    source_addr: Option<u16>,
    target_addr: Option<u16>,
    state: State<'_, FlashEngineState>,
) -> Result<(), String> {
    attach_doip_inner(
        &host_port,
        source_addr.unwrap_or(0x0E80),
        target_addr.unwrap_or(0x1010),
        &state,
    )
}

#[tauri::command]
pub fn attach_socketcan_transport(
    interface: String,
    state: State<'_, FlashEngineState>,
) -> Result<(), String> {
    attach_socketcan_inner(&interface, &state)
}

#[tauri::command]
pub fn detach_transport(state: State<'_, FlashEngineState>) -> Result<(), String> {
    detach_transport_inner(&state)
}

#[tauri::command]
pub fn selected_transport(state: State<'_, FlashEngineState>) -> Option<TransportChoice> {
    state.selected_transport()
}

#[tauri::command]
pub fn auto_connect_flash_transport(
    state: State<'_, FlashEngineState>,
) -> Result<AutoConnectOutcome, String> {
    Ok(auto_connect_flash_transport_inner(&state))
}

pub fn guard_physical_flash_against_simulator(app_state: &AppState) -> Result<(), String> {
    if app_state.telemetry.is_simulated_active() {
        return Err(
            "Virtual ECU Bench Simulator is active; disconnect virtual_simulator before physical ECU read/flash operations"
                .to_string(),
        );
    }
    if app_state.telemetry.is_bus_active() {
        return Err(
            "Live telemetry polling is active on the vehicle bus; disconnect telemetry streaming before physical ECU read/flash operations"
                .to_string(),
        );
    }
    Ok(())
}

#[tauri::command]
pub fn dump_ecu_uds23(
    address: u32,
    length: usize,
    block_size: usize,
    state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<UdsDumpPayload, String> {
    let _flash_guard = state.acquire_flash_guard()?;
    guard_physical_flash_against_simulator(&app_state)?;
    dump_ecu_uds23_inner(address, length, block_size, &state)
}

#[tauri::command]
pub fn dump_ecu(
    address: u32,
    length: usize,
    block_size: usize,
    state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<DumpResultPayload, String> {
    let _flash_guard = state.acquire_flash_guard()?;
    guard_physical_flash_against_simulator(&app_state)?;
    dump_ecu_inner(address, length, block_size, &state)
}

#[tauri::command]
pub fn flash_ecu(
    address: u32,
    image: Vec<u8>,
    block_size: usize,
    state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<FlashResultPayload, String> {
    let flash_guard = state.acquire_flash_guard()?;
    guard_physical_flash_against_simulator(&app_state)?;
    let (res, _) = flash_ecu_prepared_guarded_with_progress(
        address,
        &image,
        block_size,
        &state,
        flash_guard,
        |_, _, _, _| {},
    )?;
    Ok(res)
}


#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn confirm_flash_safety_context(
    is_known_ecu: bool,
    stock_written_first: bool,
    expected_rom_size: Option<usize>,
    checksum_correction_enabled: Option<bool>,
    allow_unreadable_voltage: Option<bool>,
    allow_unrecognized_checksum: Option<bool>,
    allow_partial_checksum: Option<bool>,
    expected_vin: Option<String>,
    prefer_differential: Option<bool>,
    skip_blank_erase: Option<bool>,
    ecm_profile_id: Option<String>,
    state: State<'_, FlashEngineState>,
) -> Result<(), String> {
    confirm_flash_safety_and_policy_inner(
        is_known_ecu,
        stock_written_first,
        expected_rom_size,
        checksum_correction_enabled,
        FlashExtendedPolicy {
            allow_unreadable_voltage: allow_unreadable_voltage.unwrap_or(false),
            allow_unrecognized_checksum: allow_unrecognized_checksum.unwrap_or(false),
            allow_partial_checksum: allow_partial_checksum.unwrap_or(false),
            expected_vin: expected_vin.filter(|v| !v.trim().is_empty()),
            prefer_differential: prefer_differential.unwrap_or(false),
            skip_blank_erase: skip_blank_erase.unwrap_or(false),
            ecm_profile_id: ecm_profile_id.filter(|v| !v.trim().is_empty()),
        },
        &state,
    )
}

#[tauri::command]
pub fn configure_flash_session(
    protocol: SessionProtocolChoice,
    image_size: Option<usize>,
    flash_state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<(), String> {
    configure_flash_session_inner(
        protocol,
        image_size.unwrap_or(0x40_0000),
        &flash_state,
        Some(&app_state),
    )
}


#[tauri::command]
pub fn list_hardware_verification_matrix() -> Vec<HardwareTargetCapability> {
    list_hardware_verification_matrix_inner()
}


#[tauri::command]
pub fn get_experimental_write_unlock(state: State<'_, FlashEngineState>) -> bool {
    get_experimental_write_unlock_inner(&state)
}


#[tauri::command]
pub fn set_experimental_write_unlock(enabled: bool, state: State<'_, FlashEngineState>) -> bool {
    set_experimental_write_unlock_inner(enabled, &state)
}


#[tauri::command]
pub fn get_bus_flight_log(limit: Option<usize>, state: State<'_, FlashEngineState>) -> Vec<BusFrameRecord> {
    get_bus_flight_log_inner(limit, &state)
}


#[tauri::command]
pub fn export_bus_flight_log_asc(state: State<'_, FlashEngineState>) -> String {
    export_bus_flight_log_asc_inner(&state)
}


#[tauri::command]
pub fn export_bus_flight_log_jsonl(state: State<'_, FlashEngineState>) -> String {
    export_bus_flight_log_jsonl_inner(&state)
}


#[tauri::command]
pub fn clear_bus_flight_log(state: State<'_, FlashEngineState>) -> usize {
    clear_bus_flight_log_inner(&state)
}

#[tauri::command]
pub fn get_flash_recovery_status(
    state: State<'_, FlashEngineState>,
    app_state: State<'_, AppState>,
) -> Result<FlashRecoveryStatusPayload, String> {
    get_flash_recovery_status_inner(&state, &app_state)
}

#[tauri::command]
pub fn clear_flash_recovery_journal(state: State<'_, FlashEngineState>) -> Result<(), String> {
    clear_flash_recovery_journal_inner(&state)
}
