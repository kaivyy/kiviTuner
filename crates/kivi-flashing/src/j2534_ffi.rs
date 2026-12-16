//! Real J2534 driver binding, behind the `j2534-ffi` feature.
//!
//! ## What this does
//!
//! Loads a vendor `*.dll` / `*.so` with `libloading`, resolves the fourteen
//! standard `PassThru*` entry points, and exposes them as typed function
//! pointers. This is the piece that turns kiviTuner from "knows what a frame
//! looks like" into "can put that frame on a bus".
//!
//! ## Why it is feature-gated
//!
//! `libloading` and `unsafe` are only needed when a driver is actually loaded.
//! Keeping them behind `j2534-ffi` means the default build stays portable,
//! `unsafe`-free and fully testable offline. That matters because the offline
//! suite is the only verification this project can perform — no ECU exists here.
//!
//! ## Safety
//!
//! Every `unsafe` block below is a call into a C ABI defined by SAE J2534. The
//! contract cannot be checked by the compiler; it is checked by:
//!
//! - the symbol list matching the published API,
//! - the message struct being `#[repr(C)]` with the published layout
//!   (see [`crate::j2534_abi`]),
//! - every pointer being derived from a live, owned value for the duration of
//!   the call.
//!
//! ## What is NOT verified
//!
//! No function here has been called against real hardware. Loading a driver and
//! resolving its symbols is tested; executing `PassThruConnect` against an ECU
//! is not, and must not be claimed.

use crate::j2534_abi::PassthruMsgAbi;
use libloading::{Library, Symbol};
use std::ffi::{c_char, c_void};
use std::path::Path;

/// The fourteen entry points every SAE J2534-1/2 driver must export.
///
/// Defined by the published SAE J2534-1 v04.04 PassThru API specification.
pub const J2534_REQUIRED_SYMBOLS: &[&str] = &[
    "PassThruClose",
    "PassThruConnect",
    "PassThruDisconnect",
    "PassThruGetLastError",
    "PassThruIoctl",
    "PassThruOpen",
    "PassThruReadMsgs",
    "PassThruReadVersion",
    "PassThruSetProgrammingVoltage",
    "PassThruStartMsgFilter",
    "PassThruStartPeriodicMsg",
    "PassThruStopMsgFilter",
    "PassThruStopPeriodicMsg",
    "PassThruWriteMsgs",
];

// SAE J2534-1 v04.04 C ABI signatures: stdcall on Win32, C on Unix (`extern "system"`),
// using exact 32-bit `u32` fields matching LLP64 / Win32 `unsigned long`.
type PassThruOpenFn = unsafe extern "system" fn(*const c_char, *mut u32) -> u32;
type PassThruCloseFn = unsafe extern "system" fn(u32) -> u32;
type PassThruConnectFn =
    unsafe extern "system" fn(u32, u32, u32, u32, *mut u32) -> u32;
type PassThruDisconnectFn = unsafe extern "system" fn(u32) -> u32;
type PassThruReadMsgsFn =
    unsafe extern "system" fn(u32, *mut PassthruMsgAbi, *mut u32, u32) -> u32;
type PassThruWriteMsgsFn =
    unsafe extern "system" fn(u32, *mut PassthruMsgAbi, *mut u32, u32) -> u32;
type PassThruStartMsgFilterFn = unsafe extern "system" fn(
    u32,
    u32,
    *const PassthruMsgAbi,
    *const PassthruMsgAbi,
    *const PassthruMsgAbi,
    *mut u32,
) -> u32;
type PassThruStopMsgFilterFn = unsafe extern "system" fn(u32, u32) -> u32;
type PassThruIoctlFn = unsafe extern "system" fn(u32, u32, *mut c_void, *mut c_void) -> u32;
type PassThruGetLastErrorFn = unsafe extern "system" fn(*mut c_char) -> u32;
type PassThruReadVersionFn =
    unsafe extern "system" fn(u32, *mut c_char, *mut c_char, *mut c_char) -> u32;
type PassThruSetProgrammingVoltageFn = unsafe extern "system" fn(u32, u32, u32) -> u32;
type PassThruStartPeriodicMsgFn =
    unsafe extern "system" fn(u32, *const PassthruMsgAbi, *mut u32, u32) -> u32;
type PassThruStopPeriodicMsgFn = unsafe extern "system" fn(u32, u32) -> u32;

/// Why a driver could not be loaded or used.
#[derive(Debug)]
pub enum FfiError {
    /// The shared library could not be opened.
    Load { path: String, message: String },
    /// A required symbol is missing from the library.
    MissingSymbol { symbol: String, message: String },
    /// The driver returned a non-zero status.
    Driver(u32),
    /// The driver returned a non-zero status and supplied no text.
    DriverWithMessage { code: u32, message: String },
}

impl std::fmt::Display for FfiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FfiError::Load { path, message } => {
                write!(f, "could not load J2534 driver '{path}': {message}")
            }
            FfiError::MissingSymbol { symbol, message } => {
                write!(f, "driver is missing symbol '{symbol}': {message}")
            }
            FfiError::Driver(code) => write!(f, "driver returned status {code:#04x}"),
            FfiError::DriverWithMessage { code, message } => {
                write!(f, "driver returned status {code:#04x}: {message}")
            }
        }
    }
}

impl std::error::Error for FfiError {}

/// Resolved entry points of a loaded J2534 driver.
///
/// The [`Library`] is kept alive for as long as this struct: dropping it would
/// unload the code the function pointers refer to.
pub struct J2534EntryPoints {
    open: PassThruOpenFn,
    close: PassThruCloseFn,
    connect: PassThruConnectFn,
    disconnect: PassThruDisconnectFn,
    read_msgs: PassThruReadMsgsFn,
    write_msgs: PassThruWriteMsgsFn,
    start_msg_filter: PassThruStartMsgFilterFn,
    stop_msg_filter: PassThruStopMsgFilterFn,
    ioctl: PassThruIoctlFn,
    get_last_error: PassThruGetLastErrorFn,
    read_version: PassThruReadVersionFn,
    set_programming_voltage: PassThruSetProgrammingVoltageFn,
    start_periodic_msg: PassThruStartPeriodicMsgFn,
    stop_periodic_msg: PassThruStopPeriodicMsgFn,
    // Field order matters for drop order: Rust drops fields in declaration order,
    // so `_lib` is declared last to outlive all fields before unloading.
    _lib: Library,
}

/// Copy a symbol out of the library, mapping the loader error to [`FfiError`].
unsafe fn resolve<'a, T>(
    lib: &'a Library,
    name: &str,
) -> Result<Symbol<'a, T>, FfiError> {
    lib.get::<T>(name.as_bytes()).map_err(|e| FfiError::MissingSymbol {
        symbol: name.to_string(),
        message: e.to_string(),
    })
}

/// Win32 `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32` (`0x0100 | 0x0800`).
/// Restricts dependent DLL lookup strictly to the vendor DLL directory and `System32`,
/// blocking CWD / PATH DLL hijacking.
pub const SAFE_WINDOWS_LOAD_LIBRARY_FLAGS: u32 = 0x0000_0100 | 0x0000_0800;

/// Validate that a shared-library path is safe to hand to the OS dynamic loader.
///
/// Rejects empty paths, UNC/network shares, non-file targets, parent traversal components (`..`),
/// and relative paths when `require_absolute` is set.
pub fn validate_safe_driver_load_path(path: &Path, require_absolute: bool) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("Driver library path must not be empty".to_string());
    }
    let raw = path.to_string_lossy();
    let is_unc = raw.starts_with("//")
        || (raw.starts_with(r"\\") && !raw.starts_with(r"\\?\"))
        || raw.starts_with(r"\\?\UNC\")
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
    if is_unc {
        return Err(format!(
            "Refusing remote UNC/network J2534 driver path '{}'",
            path.display()
        ));
    }
    if require_absolute && !path.is_absolute() {
        return Err(format!(
            "Refusing relative J2534 driver path '{}'; require an absolute canonical path",
            path.display()
        ));
    }
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "Refusing J2534 driver path with parent directory traversal '{}'",
            path.display()
        ));
    }
    if path.exists() && path.is_dir() {
        return Err(format!(
            "Driver path '{}' is a directory, not a shared library",
            path.display()
        ));
    }
    Ok(())
}

/// SAE J2534 `SBYTE_ARRAY` header for `FIVE_BAUD_INIT` / `SET_CONFIG` IOCTLs.
#[repr(C)]
pub struct J2534ByteArray {
    pub num_of_bytes: u32,
    pub byte_ptr: *mut u8,
}

/// SAE J2534 `SCONFIG` key/value entry for `GET_CONFIG` / `SET_CONFIG` IOCTLs.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct J2534SConfig {
    pub parameter: u32,
    pub value: u32,
}

/// SAE J2534 `SCONFIG_LIST` header passed to `PassThruIoctl(SET_CONFIG)`.
#[repr(C)]
pub struct J2534SConfigList {
    pub num_of_params: u32,
    pub config_ptr: *mut J2534SConfig,
}

/// Standard SAE J2534-1 v04.04 channel configuration parameter IDs.
pub mod sconfig_param {
    pub const DATA_RATE: u32 = 0x01;
    pub const LOOPBACK: u32 = 0x03;
    pub const P1_MAX: u32 = 0x07;
    pub const P3_MIN: u32 = 0x0A;
    pub const ISO15765_BS: u32 = 0x1E;
    pub const ISO15765_STMIN: u32 = 0x1F;
}

/// Sentinel value to disable J2534 VPP programming voltage.
pub const J2534_VOLTAGE_OFF: u32 = 0xFFFF_FFFF;
/// Sentinel value to short J2534 programming pin to ground.
pub const J2534_SHORT_TO_GROUND: u32 = 0xFFFF_FFFE;

/// Validates requested J2534 programming voltage (`VOLTAGE_OFF`, `SHORT_TO_GROUND`, or `5,000..=20,000 mV`).
pub fn validate_programming_voltage_mv(voltage_mv: u32) -> Result<u32, FfiError> {
    if matches!(voltage_mv, J2534_VOLTAGE_OFF | J2534_SHORT_TO_GROUND)
        || (5_000..=20_000).contains(&voltage_mv)
    {
        Ok(voltage_mv)
    } else {
        Err(FfiError::DriverWithMessage {
            code: 0x05,
            message: format!(
                "Programming voltage {voltage_mv} mV outside safe SAE J2534 range (5,000..=20,000 mV, VOLTAGE_OFF, or SHORT_TO_GROUND)"
            ),
        })
    }
}

impl J2534EntryPoints {
    /// Load a driver and resolve every required entry point.
    ///
    /// Fails with [`FfiError::Load`] if the file is not a loadable library and
    /// with [`FfiError::MissingSymbol`] if it is not a J2534 driver.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, FfiError> {
        let path_ref = path.as_ref();
        let display = path_ref.display().to_string();

        if let Err(reason) = validate_safe_driver_load_path(path_ref, true) {
            return Err(FfiError::Load {
                path: display,
                message: reason,
            });
        }

        // SAFETY: `WinLibrary::load_with_flags` runs the OS dynamic loader.
        // On Windows, `SAFE_WINDOWS_LOAD_LIBRARY_FLAGS` (`LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
        // LOAD_LIBRARY_SEARCH_SYSTEM32`) requires an absolute path and never falls back to CWD/PATH.
        #[cfg(target_os = "windows")]
        let lib = unsafe {
            use libloading::os::windows::Library as WinLibrary;
            WinLibrary::load_with_flags(path_ref, SAFE_WINDOWS_LOAD_LIBRARY_FLAGS).map(Library::from)
        }
        .map_err(|e| FfiError::Load {
            path: display,
            message: e.to_string(),
        })?;

        #[cfg(not(target_os = "windows"))]
        let lib = unsafe { Library::new(path_ref) }.map_err(|e| FfiError::Load {
            path: display,
            message: e.to_string(),
        })?;

        // SAFETY: each `resolve` only reads the library's symbol table; the
        // transmute to a function pointer is sound because the C signatures
        // above are transcribed from the published header.
        unsafe {
            let open = *resolve::<PassThruOpenFn>(&lib, "PassThruOpen")?;
            let close = *resolve::<PassThruCloseFn>(&lib, "PassThruClose")?;
            let connect = *resolve::<PassThruConnectFn>(&lib, "PassThruConnect")?;
            let disconnect = *resolve::<PassThruDisconnectFn>(&lib, "PassThruDisconnect")?;
            let read_msgs = *resolve::<PassThruReadMsgsFn>(&lib, "PassThruReadMsgs")?;
            let write_msgs = *resolve::<PassThruWriteMsgsFn>(&lib, "PassThruWriteMsgs")?;
            let start_msg_filter =
                *resolve::<PassThruStartMsgFilterFn>(&lib, "PassThruStartMsgFilter")?;
            let stop_msg_filter =
                *resolve::<PassThruStopMsgFilterFn>(&lib, "PassThruStopMsgFilter")?;
            let ioctl = *resolve::<PassThruIoctlFn>(&lib, "PassThruIoctl")?;
            let get_last_error = *resolve::<PassThruGetLastErrorFn>(&lib, "PassThruGetLastError")?;
            let read_version = *resolve::<PassThruReadVersionFn>(&lib, "PassThruReadVersion")?;
            let set_programming_voltage =
                *resolve::<PassThruSetProgrammingVoltageFn>(&lib, "PassThruSetProgrammingVoltage")?;
            let start_periodic_msg =
                *resolve::<PassThruStartPeriodicMsgFn>(&lib, "PassThruStartPeriodicMsg")?;
            let stop_periodic_msg =
                *resolve::<PassThruStopPeriodicMsgFn>(&lib, "PassThruStopPeriodicMsg")?;

            Ok(Self {
                _lib: lib,
                open,
                close,
                connect,
                disconnect,
                read_msgs,
                write_msgs,
                start_msg_filter,
                stop_msg_filter,
                ioctl,
                get_last_error,
                read_version,
                set_programming_voltage,
                start_periodic_msg,
                stop_periodic_msg,
            })
        }
    }

    /// Open the device. Returns the device handle.
    pub fn open_device(&self, name: Option<&str>) -> Result<u32, FfiError> {
        let c_name = name
            .map(std::ffi::CString::new)
            .transpose()
            .map_err(|e| FfiError::Load {
                path: name.unwrap_or_default().to_string(),
                message: format!("J2534 device name contains interior NUL byte: {e}"),
            })?;
        let name_ptr = c_name
            .as_ref()
            .map(|c| c.as_ptr())
            .unwrap_or(std::ptr::null());
        let mut device_id: u32 = 0;

        let rc = unsafe { (self.open)(name_ptr, &mut device_id) };
        self.check(rc)?;
        Ok(device_id)
    }

    /// Close the device handle.
    pub fn close_device(&self, device_id: u32) -> Result<(), FfiError> {
        let rc = unsafe { (self.close)(device_id) };
        self.check(rc)
    }

    /// Open a channel on `protocol_id`.
    pub fn connect(
        &self,
        device_id: u32,
        protocol_id: u32,
        flags: u32,
        baud_rate: u32,
    ) -> Result<u32, FfiError> {
        let mut channel_id: u32 = 0;
        let rc = unsafe {
            (self.connect)(device_id, protocol_id, flags, baud_rate, &mut channel_id)
        };
        self.check(rc)?;
        Ok(channel_id)
    }

    /// Close the channel.
    pub fn disconnect(&self, channel_id: u32) -> Result<(), FfiError> {
        let rc = unsafe { (self.disconnect)(channel_id) };
        self.check(rc)
    }

    /// Transmit one message. Returns the number of messages the driver accepted.
    pub fn write_msg(&self, channel_id: u32, msg: &PassthruMsgAbi, timeout_ms: u32) -> Result<u32, FfiError> {
        let mut count: u32 = 1;
        let mut local_msg = *msg;
        let rc = unsafe {
            (self.write_msgs)(
                channel_id,
                &mut local_msg as *mut PassthruMsgAbi,
                &mut count,
                timeout_ms,
            )
        };
        self.check(rc)?;
        if count == 0 {
            return Err(FfiError::DriverWithMessage {
                code: 0x07,
                message: "PassThruWriteMsgs returned status 0 but accepted 0 messages".to_string(),
            });
        }
        Ok(count)
    }

    /// Receive one message.
    pub fn read_msg(&self, channel_id: u32, timeout_ms: u32) -> Result<PassthruMsgAbi, FfiError> {
        let mut msg = PassthruMsgAbi::zeroed();
        let mut count: u32 = 1;
        let rc = unsafe { (self.read_msgs)(channel_id, &mut msg, &mut count, timeout_ms) };
        if count > 0 && matches!(rc, 0x00 | 0x09 | 0x12) {
            return Ok(msg);
        }
        self.check(rc)?;
        if count == 0 {
            return Err(FfiError::Driver(0x10));
        }
        Ok(msg)
    }

    /// Read battery voltage in millivolts.
    pub fn read_voltage_millivolts(&self, device_id: u32) -> Result<u32, FfiError> {
        let mut out: u32 = 0;
        let rc = unsafe {
            (self.ioctl)(
                device_id,
                crate::j2534_types::ioctl::READ_VBATT,
                std::ptr::null_mut(),
                &mut out as *mut u32 as *mut c_void,
            )
        };
        self.check(rc)?;
        Ok(out)
    }

    /// Clear the receive buffer.
    pub fn clear_rx_buffer(&self, channel_id: u32) -> Result<(), FfiError> {
        let rc = unsafe {
            (self.ioctl)(
                channel_id,
                crate::j2534_types::ioctl::CLEAR_RX_BUFFER,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        self.check(rc)
    }

    /// Clear the transmit buffer.
    pub fn clear_tx_buffer(&self, channel_id: u32) -> Result<(), FfiError> {
        let rc = unsafe {
            (self.ioctl)(
                channel_id,
                crate::j2534_types::ioctl::CLEAR_TX_BUFFER,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        self.check(rc)
    }

    /// Apply channel configuration parameters via `PassThruIoctl(SET_CONFIG)`.
    pub fn set_config(&self, channel_id: u32, params: &[(u32, u32)]) -> Result<(), FfiError> {
        if params.is_empty() {
            return Ok(());
        }
        let mut items: Vec<J2534SConfig> = params
            .iter()
            .map(|&(parameter, value)| J2534SConfig { parameter, value })
            .collect();
        let mut list = J2534SConfigList {
            num_of_params: u32::try_from(items.len()).unwrap_or(u32::MAX),
            config_ptr: items.as_mut_ptr(),
        };
        let rc = unsafe {
            (self.ioctl)(
                channel_id,
                crate::j2534_types::ioctl::SET_CONFIG,
                &mut list as *mut J2534SConfigList as *mut c_void,
                std::ptr::null_mut(),
            )
        };
        self.check(rc)
    }

    /// Read the driver's firmware / DLL / API version strings.
    pub fn read_version(&self, device_id: u32) -> Result<(String, String, String), FfiError> {
        let mut firmware = [0 as c_char; 80];
        let mut dll = [0 as c_char; 80];
        let mut api = [0 as c_char; 80];
        let rc = unsafe {
            (self.read_version)(
                device_id,
                firmware.as_mut_ptr(),
                dll.as_mut_ptr(),
                api.as_mut_ptr(),
            )
        };
        self.check(rc)?;
        Ok((
            c_buf_to_string(&firmware),
            c_buf_to_string(&dll),
            c_buf_to_string(&api),
        ))
    }

    /// Start a pass/block/flow-control filter.
    pub fn start_msg_filter(
        &self,
        channel_id: u32,
        filter_type: u32,
        mask: Option<&PassthruMsgAbi>,
        pattern: Option<&PassthruMsgAbi>,
        flow_control: Option<&PassthruMsgAbi>,
    ) -> Result<u32, FfiError> {
        let mut filter_id: u32 = 0;
        let m = mask.map(|m| m as *const PassthruMsgAbi).unwrap_or(std::ptr::null());
        let p = pattern
            .map(|p| p as *const PassthruMsgAbi)
            .unwrap_or(std::ptr::null());
        let f = flow_control
            .map(|f| f as *const PassthruMsgAbi)
            .unwrap_or(std::ptr::null());
        let rc = unsafe {
            (self.start_msg_filter)(channel_id, filter_type, m, p, f, &mut filter_id)
        };
        self.check(rc)?;
        Ok(filter_id)
    }

    /// Stop a filter.
    pub fn stop_msg_filter(&self, channel_id: u32, filter_id: u32) -> Result<(), FfiError> {
        let rc = unsafe { (self.stop_msg_filter)(channel_id, filter_id) };
        self.check(rc)
    }

    /// Apply programming voltage to a pin, for bench flashing.
    pub fn set_programming_voltage(
        &self,
        device_id: u32,
        pin: u32,
        voltage_mv: u32,
    ) -> Result<(), FfiError> {
        let valid_mv = validate_programming_voltage_mv(voltage_mv)?;
        let rc = unsafe { (self.set_programming_voltage)(device_id, pin, valid_mv) };
        self.check(rc)
    }

    /// Run ISO 14230-4 KWP2000 fast initialization (`IOCTL 0x05`) on an open K-Line channel.
    pub fn fast_init(&self, channel_id: u32, req: &PassthruMsgAbi) -> Result<PassthruMsgAbi, FfiError> {
        let mut resp = PassthruMsgAbi::zeroed();
        let rc = unsafe {
            (self.ioctl)(
                channel_id,
                crate::j2534_types::ioctl::FAST_INIT,
                req as *const PassthruMsgAbi as *mut c_void,
                &mut resp as *mut PassthruMsgAbi as *mut c_void,
            )
        };
        self.check(rc)?;
        Ok(resp)
    }

    /// Run ISO 9141 / ISO 14230 5-baud initialization (`IOCTL 0x04`) returning ECU keyword bytes.
    pub fn five_baud_init(&self, channel_id: u32, ecu_addr: u8) -> Result<Vec<u8>, FfiError> {
        let mut tx_bytes = [ecu_addr];
        let mut rx_bytes = [0u8; 16];
        let mut input = J2534ByteArray {
            num_of_bytes: 1,
            byte_ptr: tx_bytes.as_mut_ptr(),
        };
        let mut output = J2534ByteArray {
            num_of_bytes: rx_bytes.len() as u32,
            byte_ptr: rx_bytes.as_mut_ptr(),
        };
        let rc = unsafe {
            (self.ioctl)(
                channel_id,
                crate::j2534_types::ioctl::FIVE_BAUD_INIT,
                &mut input as *mut J2534ByteArray as *mut c_void,
                &mut output as *mut J2534ByteArray as *mut c_void,
            )
        };
        self.check(rc)?;
        let count = (output.num_of_bytes as usize).min(rx_bytes.len());
        Ok(rx_bytes[..count].to_vec())
    }

    /// Start a repeating message.
    pub fn start_periodic_msg(
        &self,
        channel_id: u32,
        msg: &PassthruMsgAbi,
        interval_ms: u32,
    ) -> Result<u32, FfiError> {
        let mut msg_id: u32 = 0;
        let rc = unsafe {
            (self.start_periodic_msg)(
                channel_id,
                msg as *const PassthruMsgAbi,
                &mut msg_id,
                interval_ms,
            )
        };
        self.check(rc)?;
        Ok(msg_id)
    }

    /// Stop a repeating message.
    pub fn stop_periodic_msg(&self, channel_id: u32, msg_id: u32) -> Result<(), FfiError> {
        let rc = unsafe { (self.stop_periodic_msg)(channel_id, msg_id) };
        self.check(rc)
    }

    /// Ask the driver for its last error text.
    pub fn last_error_text(&self) -> String {
        let mut buf = [0 as c_char; 256];
        let _ = unsafe { (self.get_last_error)(buf.as_mut_ptr()) };
        c_buf_to_string(&buf)
    }

    /// Map a driver status to `Ok` or [`FfiError`].
    fn check(&self, code: u32) -> Result<(), FfiError> {
        if code == 0 {
            Ok(())
        } else {
            let text = self.last_error_text();
            if text.is_empty() {
                Err(FfiError::Driver(code))
            } else {
                Err(FfiError::DriverWithMessage {
                    code,
                    message: text,
                })
            }
        }
    }
}

/// Read a NUL-terminated C string out of a fixed buffer.
fn c_buf_to_string(buf: &[c_char]) -> String {
    let bytes: Vec<u8> = buf
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    String::from_utf8_lossy(&bytes).to_string()
}

#[cfg(test)]
mod safety_tests {
    use super::*;

    #[test]
    fn windows_dll_flags_and_path_validation_block_relative_and_traversal_paths() {
        assert_eq!(SAFE_WINDOWS_LOAD_LIBRARY_FLAGS, 0x0000_0900);
        assert!(validate_safe_driver_load_path(Path::new(""), true).is_err());
        assert!(validate_safe_driver_load_path(Path::new("op20pt64.dll"), true).is_err());
        assert!(validate_safe_driver_load_path(Path::new("/opt/../evil/op20pt64.dll"), true).is_err());
        assert!(validate_safe_driver_load_path(Path::new(r"\\server\share\op20pt64.dll"), true).is_err());
        assert!(validate_safe_driver_load_path(Path::new("//server/share/op20pt64.dll"), true).is_err());
        assert!(validate_safe_driver_load_path(Path::new("/opt/tactrix/op20pt64.dll"), true).is_ok());
    }

    #[test]
    fn programming_voltage_validator_accepts_sentinels_and_safe_mv_range() {
        assert_eq!(validate_programming_voltage_mv(J2534_VOLTAGE_OFF).unwrap(), J2534_VOLTAGE_OFF);
        assert_eq!(
            validate_programming_voltage_mv(J2534_SHORT_TO_GROUND).unwrap(),
            J2534_SHORT_TO_GROUND
        );
        assert_eq!(validate_programming_voltage_mv(12_000).unwrap(), 12_000);
        assert!(validate_programming_voltage_mv(4_999).is_err());
        assert!(validate_programming_voltage_mv(20_001).is_err());
    }

    #[test]
    fn j2534_sconfig_layout_matches_sae_v0404_abi() {
        assert_eq!(std::mem::size_of::<J2534SConfig>(), 8);
        assert_eq!(sconfig_param::ISO15765_BS, 0x1E);
        assert_eq!(sconfig_param::ISO15765_STMIN, 0x1F);
    }
}
