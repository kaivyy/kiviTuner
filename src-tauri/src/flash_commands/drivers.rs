use super::attach::{
    attach_j2534_inner, attach_openport2_inner, attach_serial_configured_inner,
    attach_socketcan_inner,
};
use super::state::FlashEngineState;
use super::types::{
    AutoConnectOutcome, DiscoveredDriver, FlashDeviceDescriptor, SerialPortRow, TransportChoice,
};
use kivi_flashing::hardware_matrix::{hardware_verification_matrix, HardwareTargetCapability};
use kivi_flashing::j2534_bridge::find_j2534_bridge_32_path;
use kivi_flashing::j2534_loader::{
    can_load_via_32bit_bridge, candidate_score, describe_incompatibility_with_bridge,
    inspect_library_binary, is_binary_compatible_with_host, DriverRegistry, LibraryBinaryInfo,
};
use kivi_flashing::passthru_discovery::{
    list_serial_ports as discover_serial_ports, list_socketcan_interfaces, scan_standard_paths,
};
use kivi_flashing::serial_elm_device::ElmBusProfile;
use std::collections::HashSet;

fn normalized_driver_path_key(path: &str) -> String {
    #[cfg(windows)]
    {
        path.replace('/', "\\").to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        path.to_string()
    }
}

fn push_unique_search_path(
    out: &mut Vec<std::path::PathBuf>,
    seen: &mut HashSet<String>,
    candidate: std::path::PathBuf,
) {
    let key = normalized_driver_path_key(&candidate.to_string_lossy());
    if seen.insert(key) {
        out.push(candidate);
    }
}

fn driver_search_paths() -> Vec<std::path::PathBuf> {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(pf) = std::env::var("ProgramFiles") {
        let base = std::path::PathBuf::from(pf);
        for rel in [
            "J2534",
            r"OpenECU\OpenPort 2.0\drivers\openport 2.0",
            "Scanmatik",
            r"XHorse\MVCI Driver for TOYOTA TIS",
        ] {
            push_unique_search_path(&mut paths, &mut seen, base.join(rel));
        }
    }
    if let Ok(pfx86) = std::env::var("ProgramFiles(x86)") {
        let base = std::path::PathBuf::from(pfx86);
        for rel in [
            "J2534",
            r"OpenECU\OpenPort 2.0\drivers\openport 2.0",
            "Scanmatik",
            r"XHorse\MVCI Driver for TOYOTA TIS",
        ] {
            push_unique_search_path(&mut paths, &mut seen, base.join(rel));
        }
    }
    if let Ok(win) = std::env::var("SystemRoot").or_else(|_| std::env::var("WINDIR")) {
        let base = std::path::PathBuf::from(win);
        push_unique_search_path(&mut paths, &mut seen, base.join("System32"));
        push_unique_search_path(&mut paths, &mut seen, base.join("SysWOW64"));
    }

    for static_path in [
        r"C:\Program Files\J2534",
        r"C:\Program Files (x86)\J2534",
        r"C:\Program Files\OpenECU\OpenPort 2.0\drivers\openport 2.0",
        r"C:\Program Files (x86)\OpenECU\OpenPort 2.0\drivers\openport 2.0",
        r"C:\Program Files\Scanmatik",
        r"C:\Program Files (x86)\Scanmatik",
        r"C:\Program Files\XHorse\MVCI Driver for TOYOTA TIS",
        r"C:\Program Files (x86)\XHorse\MVCI Driver for TOYOTA TIS",
        r"C:\Windows\System32",
        r"C:\Windows\SysWOW64",
        "/usr/local/lib",
        "/usr/lib",
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/opt/homebrew/lib",
        "/Library/Application Support/PassThru",
    ] {
        push_unique_search_path(&mut paths, &mut seen, std::path::PathBuf::from(static_path));
    }

    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        let h = std::path::PathBuf::from(home);
        push_unique_search_path(&mut paths, &mut seen, h.join(".passthru"));
        push_unique_search_path(&mut paths, &mut seen, h.join(".local/lib"));
        push_unique_search_path(
            &mut paths,
            &mut seen,
            h.join("Library/Application Support/PassThru"),
        );
    }
    if let Ok(extra) = std::env::var("KIVI_J2534_DIR") {
        for p in std::env::split_paths(&extra) {
            push_unique_search_path(&mut paths, &mut seen, p);
        }
    }
    paths
}

pub(super) fn read_library_binary_info(path: &str) -> Result<LibraryBinaryInfo, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|_| "File cannot be opened on disk.".to_string())?;
    let mut buf = Vec::with_capacity(4096);
    file.take(65536)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading library header: {e}"))?;
    Ok(inspect_library_binary(&buf))
}

fn inspect_driver_file(path: &str, bridge_available: bool) -> (bool, bool, String, Option<String>) {
    let info = match read_library_binary_info(path) {
        Ok(i) => i,
        Err(reason) => return (false, false, "Unreadable".to_string(), Some(reason)),
    };
    let direct_ok = is_binary_compatible_with_host(&info);
    let via_bridge = !direct_ok
        && can_load_via_32bit_bridge(
            &info,
            std::env::consts::OS,
            std::env::consts::ARCH,
            bridge_available,
        );
    let loadable = direct_ok || via_bridge;
    let reason = describe_incompatibility_with_bridge(
        &info,
        std::env::consts::OS,
        std::env::consts::ARCH,
        bridge_available,
    );
    (loadable, via_bridge, info.label, reason)
}

/// Discover J2534 shared libraries/DLLs from standard OS paths, registry, and `.passthru` manifests.
pub fn list_j2534_drivers_inner() -> Result<Vec<DiscoveredDriver>, String> {
    let dirs = driver_search_paths();
    let refs: Vec<&std::path::Path> = dirs.iter().map(|p| p.as_path()).collect();
    let reg = DriverRegistry::scan_directories(&refs);
    let bridge_available = find_j2534_bridge_32_path().is_some();

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for c in reg.ranked() {
        if seen.insert(normalized_driver_path_key(&c.path)) {
            let (loadable, via_bridge, arch_label, reason) =
                inspect_driver_file(&c.path, bridge_available);
            out.push(DiscoveredDriver {
                name: c.name.clone(),
                path: c.path.clone(),
                score: c.score,
                loadable,
                via_bridge,
                arch_label,
                reason,
            });
        }
    }
    for dev in scan_standard_paths() {
        let path_str = dev.library_path.to_string_lossy().into_owned();
        if seen.insert(normalized_driver_path_key(&path_str)) {
            let score = candidate_score(&dev.name).max(80);
            let (loadable, via_bridge, arch_label, reason) =
                inspect_driver_file(&path_str, bridge_available);
            out.push(DiscoveredDriver {
                name: dev.name,
                path: path_str,
                score,
                loadable,
                via_bridge,
                arch_label,
                reason,
            });
        }
    }
    out.sort_by(|a, b| {
        b.loadable
            .cmp(&a.loadable)
            .then_with(|| a.via_bridge.cmp(&b.via_bridge))
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

/// Enumerate active OS serial ports (`ttyUSB*`, `ttyACM*`, `COM*`).
pub fn list_serial_ports_inner() -> Result<Vec<SerialPortRow>, String> {
    Ok(discover_serial_ports().into_iter().map(SerialPortRow::from).collect())
}

/// Automatically detects and attaches the best available ECU hardware interface.
pub fn auto_connect_flash_transport_inner(state: &FlashEngineState) -> AutoConnectOutcome {
    if state.is_flash_in_progress() {
        return AutoConnectOutcome {
            connected: false,
            transport: state.selected_transport(),
            device_name: None,
            target: None,
            attempts: vec![
                "Skipped auto-connect while an ECU flash operation is in progress.".to_string(),
            ],
        };
    }
    let mut attempts = Vec::new();
    let ports = discover_serial_ports();
    let drivers = list_j2534_drivers_inner().unwrap_or_default();
    let can_ifaces = list_socketcan_interfaces();

    // 1. Confirmed Tactrix OpenPort 2.0 USB-CDC (native driver, needs no 32-bit DLL)
    for p in ports.iter().filter(|p| p.is_openport2) {
        match attach_openport2_inner(&p.port_name, state) {
            Ok(()) => {
                attempts.push(format!("Connected native OpenPort 2.0 on {} ({})", p.port_name, p.description));
                return AutoConnectOutcome {
                    connected: true,
                    transport: Some(TransportChoice::OpenPort2),
                    device_name: Some(format!("OpenPort 2.0 ({})", p.port_name)),
                    target: Some(p.port_name.clone()),
                    attempts,
                };
            }
            Err(e) => attempts.push(format!("OpenPort 2.0 probe on {} failed: {e}", p.port_name)),
        }
    }

    // 2. Native-architecture J2534 shared libraries (.dll x64/x86, Linux .so, macOS .dylib)
    for d in &drivers {
        if !d.loadable {
            attempts.push(format!(
                "Skipped {} [{}]: {}",
                d.name,
                d.arch_label,
                d.reason.as_deref().unwrap_or("incompatible architecture")
            ));
            continue;
        }
        match attach_j2534_inner(&d.path, state) {
            Ok(()) => {
                attempts.push(format!("Connected J2534 driver {} [{}] ({})", d.name, d.arch_label, d.path));
                return AutoConnectOutcome {
                    connected: true,
                    transport: Some(TransportChoice::J2534),
                    device_name: Some(d.name.clone()),
                    target: Some(d.path.clone()),
                    attempts,
                };
            }
            Err(e) => attempts.push(format!("J2534 attach {} failed: {e}", d.name)),
        }
    }

    // 3. Tactrix / cheap J2534 clone USB-CDC bridge candidates (`ati` firmware handshake)
    for p in ports.iter().filter(|p| p.adapter_hint == "tactrix_clone_candidate") {
        match attach_openport2_inner(&p.port_name, state) {
            Ok(()) => {
                attempts.push(format!("Detected OpenPort-compatible clone on {} ({})", p.port_name, p.description));
                return AutoConnectOutcome {
                    connected: true,
                    transport: Some(TransportChoice::OpenPort2),
                    device_name: Some(format!("OpenPort Clone ({})", p.port_name)),
                    target: Some(p.port_name.clone()),
                    attempts,
                };
            }
            Err(e) => attempts.push(format!("USB-CDC probe on {} ({}) skipped: {e}", p.port_name, p.description)),
        }
    }

    // 4. Native Linux SocketCAN interfaces
    for iface in can_ifaces {
        match attach_socketcan_inner(&iface, state) {
            Ok(()) => {
                attempts.push(format!("Connected SocketCAN interface {iface}"));
                return AutoConnectOutcome {
                    connected: true,
                    transport: Some(TransportChoice::SocketCan),
                    device_name: Some(format!("SocketCAN ({iface})")),
                    target: Some(iface),
                    attempts,
                };
            }
            Err(e) => attempts.push(format!("SocketCAN {iface} attach failed: {e}")),
        }
    }

    // 5. Fallback to ELM327 / USB serial / Bluetooth SPP (auto-baud 38400/115200/9600, read-only live data + diag)
    for p in ports.iter().filter(|p| {
        p.adapter_hint == "elm327_candidate"
            || p.adapter_hint == "bluetooth_spp"
            || p.vid.is_some()
    }) {
        match attach_serial_configured_inner(&p.port_name, None, Some(ElmBusProfile::Auto), state) {
            Ok(baud) => {
                attempts.push(format!(
                    "Connected read-only ELM327 adapter on {} @ {baud} bps ({})",
                    p.port_name, p.description
                ));
                return AutoConnectOutcome {
                    connected: true,
                    transport: Some(TransportChoice::Serial),
                    device_name: Some(format!("ELM327 ({} @ {baud} bps)", p.port_name)),
                    target: Some(p.port_name.clone()),
                    attempts,
                };
            }
            Err(e) => attempts.push(format!("Serial ELM327 probe on {} failed: {e}", p.port_name)),
        }
    }

    if attempts.is_empty() {
        attempts.push(
            "No USB OBD/OpenPort serial ports, compatible J2534 libraries (.dll/.so/.dylib), or SocketCAN interfaces detected."
                .to_string(),
        );
    }

    AutoConnectOutcome {
        connected: false,
        transport: None,
        device_name: None,
        target: None,
        attempts,
    }
}

/// Enumerate the currently attached flash device.
pub fn list_flash_devices_inner(state: &FlashEngineState) -> Result<Vec<FlashDeviceDescriptor>, String> {
    let guard = match state.session.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::WouldBlock) => {
            return Err("Flash operation in progress; device query temporarily busy.".to_string());
        }
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
    };
    let Some(bench) = guard.bench.as_ref() else {
        return Ok(Vec::new());
    };
    let info = bench.device.info();
    Ok(vec![FlashDeviceDescriptor {
        id: info.kind.as_str().to_string(),
        name: info.name,
        kind: info.kind.as_str().to_string(),
        transport: info.transport.as_str().to_string(),
        is_mock: bench.device.is_mock(),
    }])
}


pub fn list_hardware_verification_matrix_inner() -> Vec<HardwareTargetCapability> {
    hardware_verification_matrix()
}
