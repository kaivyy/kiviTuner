use kivi_flashing::device::Device;
use kivi_flashing::hardware_kernel_session::SharedDevice;
use kivi_flashing::kernel_session::KernelSession;
use kivi_flashing::passthru_discovery::SerialPortDescriptor;
use serde::{Deserialize, Serialize};

/// One attached flash device, as the frontend receives it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FlashDeviceDescriptor {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub transport: String,
    /// `true` only when a test injects a non-hardware double.
    pub is_mock: bool,
}

/// Result of a dump, as the frontend receives it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DumpResultPayload {
    pub base_address: u32,
    pub bytes: Vec<u8>,
    pub blocks_read: usize,
}

/// Result of a flash.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FlashResultPayload {
    pub verified: bool,
    pub bytes_written: usize,
    pub blocks_written: usize,
}

/// Result of a UDS service 0x23 (`ReadMemoryByAddress`) dump.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UdsDumpPayload {
    pub base_address: u32,
    pub bytes: Vec<u8>,
    pub blocks_read: usize,
    pub pending_retries: usize,
}

/// Enumerated serial port entry returned to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SerialPortRow {
    pub port_name: String,
    pub description: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub is_openport2: bool,
    pub adapter_hint: String,
}

impl From<SerialPortDescriptor> for SerialPortRow {
    fn from(d: SerialPortDescriptor) -> Self {
        Self {
            port_name: d.port_name,
            description: d.description,
            vid: d.vid,
            pid: d.pid,
            is_openport2: d.is_openport2,
            adapter_hint: d.adapter_hint,
        }
    }
}

/// Hardware transport selection attached to [`FlashEngineState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransportChoice {
    /// A SAE J2534 pass-thru interface loaded from a vendor DLL / shared library.
    #[serde(rename = "j2534", alias = "J2534")]
    J2534,
    /// Native Tactrix OpenPort 2.0 USB-CDC (`at...` firmware protocol).
    #[serde(rename = "openport2", alias = "OpenPort2", alias = "open_port2")]
    OpenPort2,
    /// Serial / USB / Bluetooth SPP ELM327 / STN1110 / OBDLink adapter.
    #[serde(rename = "serial", alias = "Serial")]
    Serial,
    /// Wi-Fi TCP ELM327 / STN1110 adapter (`192.168.0.10:35000`).
    #[serde(rename = "elm_wifi", alias = "ElmWifi")]
    ElmWifi,
    /// Raw USB-UART K-Line cable (FTDI / CH340 KKL 409.1).
    #[serde(rename = "kline_serial", alias = "KLineSerial", alias = "k_line_serial")]
    KLineSerial,
    /// ISO 13400 Diagnostics over IP (DoIP) Ethernet gateway.
    #[serde(rename = "doip", alias = "DoIp", alias = "do_ip")]
    DoIp,
    /// Linux SocketCAN (`AF_CAN` raw CAN/ISO-TP interface).
    #[serde(rename = "socketcan", alias = "SocketCan", alias = "socket_can")]
    SocketCan,
}

impl TransportChoice {
    pub fn as_str(self) -> &'static str {
        match self {
            TransportChoice::J2534 => "j2534",
            TransportChoice::OpenPort2 => "openport2",
            TransportChoice::Serial => "serial",
            TransportChoice::ElmWifi => "elm_wifi",
            TransportChoice::KLineSerial => "kline_serial",
            TransportChoice::DoIp => "doip",
            TransportChoice::SocketCan => "socketcan",
        }
    }
}

/// Build the descriptor the UI shows for a transport.
pub fn describe_transport(choice: TransportChoice, name: &str) -> FlashDeviceDescriptor {
    FlashDeviceDescriptor {
        id: choice.as_str().to_string(),
        name: name.to_string(),
        kind: choice.as_str().to_string(),
        transport: match choice {
            TransportChoice::J2534 => "Usb".to_string(),
            TransportChoice::OpenPort2 => "UsbSerial".to_string(),
            TransportChoice::Serial | TransportChoice::KLineSerial => "Serial".to_string(),
            TransportChoice::ElmWifi => "Wifi".to_string(),
            TransportChoice::DoIp => "TcpIp".to_string(),
            TransportChoice::SocketCan => "Can".to_string(),
        },
        is_mock: false,
    }
}

/// What the caller knows about the target, for the safety gate.
#[derive(Debug, Clone, Copy)]
pub struct SafetyContext {
    pub expected_rom_size: Option<usize>,
    pub base_address: u32,
    pub is_known_ecu: bool,
    pub has_stock_backup: bool,
    pub stock_written_first: bool,
    pub checksum_correction_enabled: bool,
}

impl Default for SafetyContext {
    fn default() -> Self {
        Self {
            expected_rom_size: None,
            base_address: 0,
            is_known_ecu: false,
            has_stock_backup: false,
            stock_written_first: false,
            checksum_correction_enabled: true,
        }
    }
}

pub(super) struct AttachedBench {
    pub(super) device: Box<dyn Device + Send>,
    pub(super) session: Box<dyn KernelSession + Send>,
    pub(super) shared: Option<SharedDevice>,
}

/// Active session protocol family selected for the attached transport.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionProtocolChoice {
    UdsStandard {
        tx_can_id: Option<u32>,
        seed_key_algo_id: Option<String>,
        seed_key_param: Option<u16>,
        security_level: Option<u8>,
    },
    HondaKeihinKLine {
        fast_baud: Option<bool>,
    },
    HondaShindengenKLine {
        fast_baud: Option<bool>,
    },
    RamKernel {
        arch: String,
        ram_load_address: u32,
        kernel_payload: Vec<u8>,
        tx_can_id: Option<u32>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DumpAuditReport {
    pub sha256: String,
    pub integrity_checked: bool,
    pub detected_checksum_families: Vec<String>,
    pub all_checksums_valid: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FlashExtendedPolicy {
    pub allow_unreadable_voltage: bool,
    pub allow_unrecognized_checksum: bool,
    pub allow_partial_checksum: bool,
    pub expected_vin: Option<String>,
    pub prefer_differential: bool,
    pub skip_blank_erase: bool,
    pub ecm_profile_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FlashRecoveryStatusPayload {
    pub has_active_recovery: bool,
    pub corrupt_journal_error: Option<String>,
    pub journal: Option<RecoveryJournalSnapshot>,
    pub backup_vault_path: Option<String>,
    pub backup_vault_count: usize,
    pub telemetry_bus_active: bool,
    pub flash_in_progress: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FlashAuditReport {
    pub voltage_mv: Option<u32>,
    pub checksum_families: Vec<String>,
    pub checksum_auto_repaired: bool,
    pub checksum_verified_ok: bool,
    pub pre_repair_sha256: String,
    pub flashed_sha256: String,
    pub journal_stage: String,
    #[serde(default)]
    pub backup_vault_file: Option<String>,
    #[serde(default)]
    pub differential_sectors_written: Option<usize>,
    #[serde(default)]
    pub expected_vin_verified: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecoveryJournalSnapshot {
    pub target_ecm_id: String,
    pub target_rom_crc32: u32,
    pub total_rom_size: usize,
    pub active_sector_index: usize,
    pub bytes_written: usize,
    pub stage: String,
}


#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveredDriver {
    pub name: String,
    pub path: String,
    pub score: u32,
    pub loadable: bool,
    pub via_bridge: bool,
    pub arch_label: String,
    pub reason: Option<String>,
}

/// Summary returned by [`auto_connect_flash_transport`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutoConnectOutcome {
    pub connected: bool,
    pub transport: Option<TransportChoice>,
    pub device_name: Option<String>,
    pub target: Option<String>,
    pub attempts: Vec<String>,
}

