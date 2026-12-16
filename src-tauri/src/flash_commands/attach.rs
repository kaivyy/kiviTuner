use super::drivers::read_library_binary_info;
use super::state::FlashEngineState;
use super::types::{AttachedBench, SessionProtocolChoice, TransportChoice};
use crate::commands::{lock_or_err, AppState};
use kivi_flashing::device::Device;
use kivi_flashing::doip_device::DoIpDevice;
use kivi_flashing::flight_recorder::RecordingDevice;
use kivi_flashing::hardware_kernel_session::{SharedDevice, UdsHardwareKernelSession};
use kivi_flashing::honda_kline::{HondaEcuType, HondaEcuVendor};
use kivi_flashing::j2534_bridge::{find_j2534_bridge_32_path, BridgedJ2534Device};
use kivi_flashing::j2534_loader::can_load_via_32bit_bridge;
use kivi_flashing::j2534_types::ProtocolId;
use kivi_flashing::kernel_session::KernelSession;
use kivi_flashing::kline_serial_device::{RawKLineDevice, DEFAULT_KLINE_BAUD};
use kivi_flashing::openport2_serial::LiveOpenPort2Device;
use kivi_flashing::ram_kernel::KernelArchitecture;
use kivi_flashing::seed_key_registry::is_seed_key_verified_for_live;
use kivi_flashing::serial_elm_device::{
    derive_elm_rx_can_id, ElmBusProfile, SerialElmDevice, WifiElmDevice, ELM_AUTO_BAUD_CANDIDATES,
};
use kivi_flashing::socketcan_device::SocketCanDevice;
use kivi_flashing::specialized_kernel_sessions::{
    HondaKLineKernelSession, RamKernelHardwareSession,
};

fn try_open_and_connect(
    device: &mut (dyn Device + Send),
    choice: TransportChoice,
    protocol: ProtocolId,
    baud_rate: u32,
) -> Result<(), String> {
    device
        .open()
        .map_err(|e| format!("could not open {} transport: {e}", choice.as_str()))?;
    if let Err(e) = device.connect(protocol, baud_rate) {
        let _ = device.close();
        return Err(format!("could not connect {} channel: {e}", choice.as_str()));
    }
    Ok(())
}

fn shares_hardware_port_family(a: Option<TransportChoice>, b: TransportChoice) -> bool {
    match a {
        Some(prev) if prev == b => true,
        Some(TransportChoice::Serial | TransportChoice::OpenPort2 | TransportChoice::KLineSerial)
            if matches!(
                b,
                TransportChoice::Serial | TransportChoice::OpenPort2 | TransportChoice::KLineSerial
            ) =>
        {
            true
        }
        _ => false,
    }
}

fn is_missing_driver_or_target(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("no such file")
        || lower.contains("cannot open shared object")
        || lower.contains("not found")
        || lower.contains("does not exist")
}

fn attach_real_device(
    state: &FlashEngineState,
    device: Box<dyn Device + Send>,
    choice: TransportChoice,
    protocol: ProtocolId,
    baud_rate: u32,
) -> Result<(), String> {
    if state.is_flash_in_progress() {
        return Err(
            "Cannot attach or switch flash transport while an ECU flash operation is in progress."
                .to_string(),
        );
    }
    let mut device: Box<dyn Device + Send> =
        Box::new(RecordingDevice::new(device, state.flight_recorder()));
    if let Err(first_err) = try_open_and_connect(&mut *device, choice, protocol, baud_rate) {
        let can_retry_after_closing = if is_missing_driver_or_target(&first_err) {
            false
        } else {
            let mut s = lock_or_err(&state.session, "flash_session")?;
            let has_conflicting_real = s
                .bench
                .as_ref()
                .is_some_and(|b| !b.device.is_mock())
                && shares_hardware_port_family(s.transport, choice);
            if has_conflicting_real && !state.is_flash_in_progress() {
                s.reset_hardware_session();
                true
            } else {
                false
            }
        };
        if !can_retry_after_closing {
            return Err(first_err);
        }
        try_open_and_connect(&mut *device, choice, protocol, baud_rate)?;
    }

    let shared = SharedDevice::new(device);
    let session = UdsHardwareKernelSession::new(shared.clone(), 0x40_0000);

    // Fast-fail before taking the session lock if a flash began during the slow port open.
    if state.is_flash_in_progress() {
        if let Ok(mut dev) = shared.0.lock() {
            let _ = dev.close();
        }
        return Err(
            "Cannot attach or switch flash transport while an ECU flash operation is in progress."
                .to_string(),
        );
    }

    let mut s = match lock_or_err(&state.session, "flash_session") {
        Ok(guard) => guard,
        Err(err) => {
            if let Ok(mut dev) = shared.0.lock() {
                let _ = dev.close();
            }
            return Err(err);
        }
    };
    // Re-check under the session lock to close the TOCTOU window.
    if state.is_flash_in_progress() {
        if let Ok(mut dev) = shared.0.lock() {
            let _ = dev.close();
        }
        return Err(
            "Cannot attach or switch flash transport while an ECU flash operation is in progress."
                .to_string(),
        );
    }
    s.reset_hardware_session();
    s.bench = Some(AttachedBench {
        device: Box::new(shared.clone()),
        session: Box::new(session),
        shared: Some(shared),
    });
    s.transport = Some(choice);
    Ok(())
}

fn parse_kernel_arch(raw: &str) -> Result<KernelArchitecture, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "m68k" | "motorola68k" => Ok(KernelArchitecture::Motorola68k),
        "mpc5xx" | "powerpc_mpc5xx" => Ok(KernelArchitecture::PowerPcMpc5xx),
        "e200z6" | "powerpc_e200z6" => Ok(KernelArchitecture::PowerPce200z6),
        "m32r" | "mitsubishi_m32r" => Ok(KernelArchitecture::MitsubishiM32R),
        "tricore" | "infineon_tricore" => Ok(KernelArchitecture::InfineonTriCore),
        "superh" | "renesas_superh" | "sh7058" => Ok(KernelArchitecture::RenesasSuperH),
        other => Err(format!("Unsupported RAM kernel architecture '{other}'")),
    }
}

pub fn configure_flash_session_inner(
    protocol: SessionProtocolChoice,
    image_size: usize,
    flash_state: &FlashEngineState,
    app_state: Option<&AppState>,
) -> Result<(), String> {
    // Snapshot any needed ROM bytes *before* taking `flash_session` so we never hold
    // `flash_session -> app.memory` across subsystem lock hierarchies.
    let shindengen_rom = if let Some(app) = app_state {
        if matches!(protocol, SessionProtocolChoice::HondaShindengenKLine { .. }) {
            let mem_guard = lock_or_err(&app.memory, "memory")?;
            mem_guard.as_ref().map(|mem| mem.as_slice().to_vec())
        } else {
            None
        }
    } else {
        None
    };
    let mut guard = flash_state.lock_session_for_mutation("reconfigure the flash session")?;
    let prev_tx = guard.effective_tx_can_id();
    let prev_rx = guard.configured_rx_can_id;
    let bench = guard.bench.as_mut().ok_or("No flash device attached")?;
    let shared = bench.shared.clone().ok_or_else(|| {
        "Session protocol switching requires a hardware transport attached via attach_*".to_string()
    })?;
    let sz = image_size.max(1024);

    let mut selected_seed_key_algo = None;
    let mut updated_can_ids: Option<(u32, Option<u32>)> = None;
    let new_session: Box<dyn KernelSession + Send> = match protocol {
        SessionProtocolChoice::UdsStandard {
            tx_can_id,
            seed_key_algo_id,
            seed_key_param,
            security_level,
        } => {
            let eff_tx = tx_can_id.unwrap_or(prev_tx);
            let eff_rx = if tx_can_id.is_some() && tx_can_id != Some(prev_tx) {
                Some(derive_elm_rx_can_id(eff_tx))
            } else {
                prev_rx
            };
            if tx_can_id.is_some() {
                updated_can_ids = Some((eff_tx, eff_rx));
            }
            let mut s = UdsHardwareKernelSession::new(shared, sz).with_tx_can_id(eff_tx);
            if let Some(rx) = eff_rx {
                s = s.with_rx_can_id(rx);
            }
            if let Some(lvl) = security_level {
                s = s.with_security_level(lvl);
            }
            if let Some(algo) = seed_key_algo_id {
                if !bench.device.is_mock() && !is_seed_key_verified_for_live(&algo) {
                    return Err(format!(
                        "Seed-key algorithm '{algo}' is marked simulated/unverified and is blocked on live hardware."
                    ));
                }
                selected_seed_key_algo = Some(algo.clone());
                s = s.with_seed_key(algo, seed_key_param.unwrap_or(0));
            }
            Box::new(s)
        }
        SessionProtocolChoice::HondaKeihinKLine { fast_baud } => Box::new(
            HondaKLineKernelSession::new(
                shared,
                HondaEcuVendor::Keihin,
                HondaEcuType::KeihinM32R,
                sz,
            )
            .with_fast_baud(fast_baud.unwrap_or(true)),
        ),
        SessionProtocolChoice::HondaShindengenKLine { fast_baud } => {
            let mut s = HondaKLineKernelSession::new(
                shared,
                HondaEcuVendor::Shindengen,
                HondaEcuType::ShindengenRH850,
                sz,
            )
            .with_fast_baud(fast_baud.unwrap_or(true));
            if let Some(rom) = shindengen_rom {
                s = s.with_shindengen_key_rom(rom);
                // Track the ROM-derived Seed-Key algo for explicit live-write preflight attribution
                // while keeping read-only diagnostics available without rejecting session attach.
                selected_seed_key_algo = Some("honda_shindengen_rom".to_string());
            }
            Box::new(s)
        }
        SessionProtocolChoice::RamKernel {
            arch,
            ram_load_address,
            kernel_payload,
            tx_can_id,
        } => {
            let parsed_arch = parse_kernel_arch(&arch)?;
            let eff_tx = tx_can_id.unwrap_or(prev_tx);
            let eff_rx = if tx_can_id.is_some() && tx_can_id != Some(prev_tx) {
                Some(derive_elm_rx_can_id(eff_tx))
            } else {
                prev_rx
            };
            if tx_can_id.is_some() {
                updated_can_ids = Some((eff_tx, eff_rx));
            }
            let mut s = RamKernelHardwareSession::new(
                shared,
                parsed_arch,
                ram_load_address,
                kernel_payload,
                sz,
            )
            .with_tx_can_id(eff_tx);
            if let Some(rx) = eff_rx {
                s = s.with_rx_can_id(rx);
            }
            Box::new(s)
        }
    };

    bench.session = new_session;
    if let Some((eff_tx, eff_rx)) = updated_can_ids {
        let resolved_rx = eff_rx.unwrap_or_else(|| derive_elm_rx_can_id(eff_tx));
        let _ = bench.device.configure_can_ids(eff_tx, resolved_rx);
        guard.configured_tx_can_id = Some(eff_tx);
        guard.configured_rx_can_id = eff_rx;
    }
    guard.selected_seed_key_algo = selected_seed_key_algo;
    Ok(())
}

/// Attach a real SAE J2534 pass-thru driver (`op20pt32`, `smj2534`, etc.).
///
/// Automatically routes 32-bit x86 J2534 DLLs through the companion 32-bit
/// out-of-process bridge when running inside a 64-bit Windows build.
fn validate_and_canonicalize_j2534_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("J2534 driver path must not be empty".to_string());
    }
    let path = std::path::Path::new(trimmed);
    let unc = trimmed.starts_with("//")
        || (trimmed.starts_with(r"\\") && !trimmed.starts_with(r"\\?\"))
        || trimmed.starts_with(r"\\?\UNC\")
        || path.components().any(|c| {
            matches!(
                c,
                std::path::Component::Prefix(p)
                    if matches!(
                        p.kind(),
                        std::path::Prefix::UNC(..) | std::path::Prefix::VerbatimUNC(..)
                    )
            )
        });
    if unc {
        return Err(format!("Refusing remote UNC/network J2534 driver path '{trimmed}'"));
    }
    if !path.is_absolute() {
        return Err(format!(
            "Refusing relative J2534 driver path '{trimmed}'; require an absolute path"
        ));
    }
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "Refusing J2534 driver path with traversal '{trimmed}'"
        ));
    }
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("J2534 driver library '{trimmed}' cannot be accessed: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "Refusing symlinked J2534 driver path '{trimmed}'"
        ));
    }
    if !meta.is_file() {
        return Err(format!("J2534 driver path '{trimmed}' is not a regular file"));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let allowed_ext = if cfg!(target_os = "windows") {
        ext == "dll"
    } else if cfg!(target_os = "macos") {
        matches!(ext.as_str(), "dylib" | "so")
    } else {
        ext == "so" || path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains(".so."))
    };
    if !allowed_ext {
        return Err(format!(
            "Refusing non-library file extension on J2534 driver path '{trimmed}'"
        ));
    }
    let canonical = std::fs::canonicalize(path)
        .map_err(|e| format!("Failed canonicalizing J2534 driver path '{trimmed}': {e}"))?;
    Ok(canonical.to_string_lossy().into_owned())
}

pub fn attach_j2534_inner(path: &str, state: &FlashEngineState) -> Result<(), String> {
    let canonical_path = validate_and_canonicalize_j2534_path(path)?;
    if let Ok(info) = read_library_binary_info(&canonical_path) {
        if let Some(bridge_exe) = find_j2534_bridge_32_path() {
            if can_load_via_32bit_bridge(
                &info,
                std::env::consts::OS,
                std::env::consts::ARCH,
                true,
            ) {
                return attach_real_device(
                    state,
                    Box::new(BridgedJ2534Device::new(bridge_exe, &canonical_path)),
                    TransportChoice::J2534,
                    ProtocolId::Iso15765,
                    500_000,
                );
            }
        }
    }
    #[cfg(feature = "j2534-ffi")]
    {
        use kivi_flashing::j2534_device::J2534Device;
        attach_real_device(
            state,
            Box::new(J2534Device::unloaded(canonical_path)),
            TransportChoice::J2534,
            ProtocolId::Iso15765,
            500_000,
        )
    }
    #[cfg(not(feature = "j2534-ffi"))]
    {
        let _ = (canonical_path, state);
        Err("this build has no J2534 support; rebuild with --features j2534-ffi".to_string())
    }
}

/// Attach a native Tactrix OpenPort 2.0 USB-CDC serial device (`/dev/ttyACM*` or `COMx`).
pub fn attach_openport2_inner(port: &str, state: &FlashEngineState) -> Result<(), String> {
    attach_real_device(
        state,
        Box::new(LiveOpenPort2Device::new(port)),
        TransportChoice::OpenPort2,
        ProtocolId::Iso15765,
        500_000,
    )
}

/// Attach an ELM327 / STN1110 / OBDLink serial or Bluetooth SPP adapter (auto-probing common baud rates).
pub fn attach_serial_inner(port: &str, state: &FlashEngineState) -> Result<(), String> {
    attach_serial_configured_inner(port, None, Some(ElmBusProfile::Auto), state).map(|_| ())
}

/// Attach an ELM327 / STN1110 serial adapter at a custom baud rate.
pub fn attach_serial_with_baud_inner(
    port: &str,
    baud_rate: u32,
    state: &FlashEngineState,
) -> Result<(), String> {
    attach_serial_configured_inner(port, Some(baud_rate), None, state).map(|_| ())
}

/// Attach an ELM327 USB / Bluetooth SPP adapter with optional baud auto-probe and vehicle bus profile.
pub fn attach_serial_configured_inner(
    port: &str,
    baud_rate: Option<u32>,
    bus_profile: Option<ElmBusProfile>,
    state: &FlashEngineState,
) -> Result<u32, String> {
    let profile = bus_profile.unwrap_or(ElmBusProfile::Auto);
    let target_proto = profile.protocol_id();
    let target_bus_baud = profile.bus_baud_rate();

    if let Some(baud) = baud_rate.filter(|&b| b > 0) {
        let mut dev = SerialElmDevice::new(port, baud);
        if let Some(p) = bus_profile {
            dev = dev.with_bus_profile(p);
        }
        attach_real_device(
            state,
            Box::new(dev),
            TransportChoice::Serial,
            target_proto,
            target_bus_baud,
        )?;
        return Ok(baud);
    }

    let mut last_err = String::from("ELM327 serial adapter did not respond on any baud rate");
    for &baud in ELM_AUTO_BAUD_CANDIDATES {
        let dev = SerialElmDevice::new(port, baud).with_bus_profile(profile);
        match attach_real_device(
            state,
            Box::new(dev),
            TransportChoice::Serial,
            target_proto,
            target_bus_baud,
        ) {
            Ok(()) => return Ok(baud),
            Err(e) => {
                let lower = e.to_ascii_lowercase();
                if is_missing_driver_or_target(&e)
                    || lower.contains("permission denied")
                    || lower.contains("access is denied")
                    || lower.contains("flash operation is in progress")
                {
                    return Err(e);
                }
                last_err = e;
            }
        }
    }
    Err(last_err)
}

/// Attach a Wi-Fi TCP ELM327 / STN adapter (`192.168.0.10:35000` default).
pub fn attach_elm_wifi_inner(
    host_port: &str,
    bus_profile: Option<ElmBusProfile>,
    state: &FlashEngineState,
) -> Result<(), String> {
    let profile = bus_profile.unwrap_or(ElmBusProfile::Auto);
    let mut dev = WifiElmDevice::new(host_port);
    dev = dev.with_bus_profile(profile);
    attach_real_device(
        state,
        Box::new(dev),
        TransportChoice::ElmWifi,
        profile.protocol_id(),
        profile.bus_baud_rate(),
    )
}

/// Attach a raw USB-UART K-Line cable (FTDI / CH340 KKL 409.1) for Honda/Yamaha K-Line ECUs.
pub fn attach_kline_serial_inner(
    port: &str,
    baud_rate: Option<u32>,
    state: &FlashEngineState,
) -> Result<(), String> {
    let baud = baud_rate.filter(|&b| b > 0).unwrap_or(DEFAULT_KLINE_BAUD);
    attach_real_device(
        state,
        Box::new(RawKLineDevice::new(port, baud)),
        TransportChoice::KLineSerial,
        ProtocolId::Iso14230,
        baud,
    )
}

fn parse_protocol_name(raw: &str) -> Result<ProtocolId, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "iso15765" | "isotp" | "can_isotp" => Ok(ProtocolId::Iso15765),
        "can" | "raw_can" => Ok(ProtocolId::Can),
        "iso14230" | "kwp2000" | "kwp" => Ok(ProtocolId::Iso14230),
        "iso9141" | "kline" => Ok(ProtocolId::Iso9141),
        "j1850_vpw" | "vpw" => Ok(ProtocolId::J1850Vpw),
        "j1850_pwm" | "pwm" => Ok(ProtocolId::J1850Pwm),
        other => Err(format!("Unsupported transport protocol '{other}'")),
    }
}

/// Reconfigures protocol, bus baud rate, CAN TX/RX arbitration IDs, and K-Line checksum mode on the attached device.
pub fn reconfigure_transport_protocol_inner(
    protocol: &str,
    baud_rate: u32,
    tx_can_id: Option<u32>,
    rx_can_id: Option<u32>,
    kline_no_checksum: Option<bool>,
    state: &FlashEngineState,
) -> Result<(), String> {
    let proto = parse_protocol_name(protocol)?;
    let mut guard = state.lock_session_for_mutation("reconfigure the transport protocol")?;
    let default_tx = guard.effective_tx_can_id();
    let prev_rx = guard.configured_rx_can_id;
    let effective_tx = tx_can_id.unwrap_or(default_tx);
    let effective_rx = rx_can_id.unwrap_or_else(|| {
        if tx_can_id.is_none() {
            prev_rx.unwrap_or_else(|| derive_elm_rx_can_id(effective_tx))
        } else {
            derive_elm_rx_can_id(effective_tx)
        }
    });
    let update_can = tx_can_id.is_some() || rx_can_id.is_some();
    {
        let bench = guard.bench.as_mut().ok_or("No flash/OBD device attached")?;
        if let Some(no_cs) = kline_no_checksum {
            bench.device.set_kline_no_checksum(no_cs);
        }
        if update_can {
            bench
                .device
                .configure_can_ids(effective_tx, effective_rx)
                .map_err(|e| e.to_string())?;
        }
        let _ = bench.device.disconnect();
        bench
            .device
            .connect(proto, baud_rate)
            .map_err(|e| e.to_string())?;
        if update_can {
            bench.session.set_can_ids(effective_tx, Some(effective_rx));
        }
    }
    if update_can {
        guard.configured_tx_can_id = Some(effective_tx);
        guard.configured_rx_can_id = Some(effective_rx);
    }
    Ok(())
}

/// Attach an ISO 13400 DoIP gateway over TCP (`host:13400`).
pub fn attach_doip_inner(
    host_port: &str,
    source_addr: u16,
    target_addr: u16,
    state: &FlashEngineState,
) -> Result<(), String> {
    attach_real_device(
        state,
        Box::new(DoIpDevice::new(host_port, source_addr, target_addr)),
        TransportChoice::DoIp,
        ProtocolId::Iso15765,
        500_000,
    )
}

/// Attach a native Linux SocketCAN interface (`can0`, `vcan0`, etc.).
pub fn attach_socketcan_inner(interface: &str, state: &FlashEngineState) -> Result<(), String> {
    attach_real_device(
        state,
        Box::new(SocketCanDevice::new(interface)),
        TransportChoice::SocketCan,
        ProtocolId::Can,
        500_000,
    )
}

/// Detach any currently attached flash transport.
pub fn detach_transport_inner(state: &FlashEngineState) -> Result<(), String> {
    state.try_detach()
}
