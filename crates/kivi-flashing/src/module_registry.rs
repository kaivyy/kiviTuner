//! Ported from `ecu_engine_rust::flashing::module_registry`.
//!
//! Pure byte-level protocol logic: builders, parsers, encoders, state machines.
//! No I/O, no device access, no `unsafe`. Transport is the caller's concern.
//!
//! Verified by unit tests with hand-derived expectations. **Not** validated
//! against a physical ECU; no such claim is made.

/// Target Electronic Control Unit Category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TargetUnitType {
    EngineEcu,
    TransmissionTcu,
    HybridInverterOrCpc,
}

/// Primary Communication & Boot Transport Bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FlashTransportBus {
    KLineIso9141OrKwp,
    CanIsoTp11BitOr29Bit,
    CanFdIsoTp,
    VagTp20,
    EthernetDoIp,
    J1850PwmOrVpw,
    BenchServiceModeGpt,
    BootPinBslOrAud,
}

/// Verification and hardware readiness classification for a flash module descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ModuleValidationStatus {
    ExperimentalUntested,
    BlockedHardwareUnavailable,
}

/// Action Capability Flags (`[RD]`, `[VR]`, `[WR]`, `[CK]`, `[CLONE]`, `[SERVICE_MODE]`, `[VID]`, `[TCU_REBOOT]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModuleCapabilities {
    pub direct_read: bool,        // [RD]
    pub virtual_read: bool,       // [VR]
    pub write_flash: bool,        // [WR]
    pub checksum_correct: bool,   // [CK]
    pub full_clone_eeprom: bool,  // [CLONE] Flash + EEPROM
    pub cover_free_service: bool, // [SM] GPT1/GPT2 Service Mode without opening ECU
    pub auto_vid_transfer: bool,  // Ford/Mazda VID block auto-transfer
    pub tcu_clone_reboot: bool,   // Dedicated TCU Reboot command
}

impl ModuleCapabilities {
    const fn from_mask(mask: u8) -> Self {
        Self {
            direct_read: (mask & CAP_RD) != 0,
            virtual_read: (mask & CAP_VR) != 0,
            write_flash: (mask & CAP_WR) != 0,
            checksum_correct: (mask & CAP_CK) != 0,
            full_clone_eeprom: (mask & CAP_CLONE) != 0,
            cover_free_service: (mask & CAP_SM) != 0,
            auto_vid_transfer: (mask & CAP_VID) != 0,
            tcu_clone_reboot: (mask & CAP_TCU) != 0,
        }
    }
}

const CAP_RD: u8 = 1 << 0;
const CAP_VR: u8 = 1 << 1;
const CAP_WR: u8 = 1 << 2;
const CAP_CK: u8 = 1 << 3;
const CAP_CLONE: u8 = 1 << 4;
const CAP_SM: u8 = 1 << 5;
const CAP_VID: u8 = 1 << 6;
const CAP_TCU: u8 = 1 << 7;

/// Multi-vendor Flash Module Descriptor.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FlashModuleDescriptor {
    pub kivi_id: &'static str,
    pub module_id: u16,
    pub name: &'static str,
    pub mcu_family: &'static str,
    pub unit_type: TargetUnitType,
    pub transport: FlashTransportBus,
    pub flash_size_bytes: usize,
    pub eeprom_size_bytes: usize,
    pub capabilities: ModuleCapabilities,
    pub pin11_feps_mv: Option<u16>,
    pub pin13_boot_mv: Option<u16>,
    pub pin25_aux_mv: Option<u16>,
    pub validation_status: ModuleValidationStatus,
}

/// Requested Operation on a Flash Module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashOperationRequest {
    DirectRead,
    VirtualRead,
    WriteCalibrationOrFlash,
    CloneFullBackup,
    ServiceModePasswordRead,
    TcuReboot,
}

type CatalogRow = (
    &'static str,
    u16,
    &'static str,
    &'static str,
    TargetUnitType,
    FlashTransportBus,
    usize,
    usize,
    u8,
    Option<u16>,
    Option<u16>,
    Option<u16>,
);

const KIB: usize = 1024;
const MIB: usize = 1024 * 1024;

static STANDARD_CATALOG_ROWS: &[CatalogRow] = &[
    ("kivi_ford_focus_ems2204", 1, "Ford Focus 3 / Fiesta / EcoSport (EMS2204/SID208/MED17)", "Infineon TC1767 / TC1797", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 64 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK | CAP_VID, None, None, None),
    ("kivi_ford_eecv_pwm", 2, "Ford EEC-V / PWM & J1850 FEPS Legacy", "Motorola SC / PowerPC MPC555", TargetUnitType::EngineEcu, FlashTransportBus::J1850PwmOrVpw, 512 * KIB, 0, CAP_RD | CAP_WR | CAP_CK | CAP_VID, Some(18_000), None, None),
    ("kivi_mazda_denso_sh", 3, "Mazda SkyActiv / MZR Denso CAN", "Renesas SH7058 / SH72543", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 0, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_subaru_denso_kline", 4, "Subaru WRX/STI Denso K-Line & CAN", "Renesas SH7055 / SH7058", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, MIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_vag_me7_c166", 5, "VAG / European Bosch ME7.1 / ME7.5 / MED9", "Infineon C166 / C167 / MPC562", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, MIB, 512, CAP_RD | CAP_WR | CAP_CK | CAP_CLONE, None, None, None),
    ("kivi_vag_edc15_kline", 6, "VAG / BMW Bosch EDC15P / EDC15C4 K-Line", "Infineon C167 AM29F400 / 800", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, 512 * KIB, 512, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_vag_edc16_mpc", 7, "Multi-OEM Bosch EDC16C / EDC16U CAN/KWP", "Freescale MPC555 / MPC564", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 4 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK | CAP_CLONE, None, None, None),
    ("kivi_bmw_ms4x_kline", 8, "BMW Siemens MS41 / MS42 / MS43 / MS45", "Infineon C167 / MPC555", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, 512 * KIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_bmw_msd8x_can", 9, "BMW Siemens MSD80 / MSD81 / MSV80", "Infineon TC1796", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 32 * KIB, CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_bmw_mevd17_f", 10, "BMW F/G-Series Bosch MEVD17 / MG1CS003", "Infineon TC1797 / TC298", TargetUnitType::EngineEcu, FlashTransportBus::EthernetDoIp, 4 * MIB, 128 * KIB, CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_kia_hyundai_sim2k", 11, "Hyundai / Kia SIMK43 / SIM2K-24x / SIM2K-25x", "Freescale MPC561 / TC1767 / TC1782", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 64 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_kia_hyundai_kefico", 12, "Hyundai / Kia Kefico CPEGD2 / MEG17.9", "Infineon TC1762 / TC1782", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 1536 * KIB, 32 * KIB, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_suzuki_denso_sh", 13, "Suzuki Denso SH7055 / SH7058 / Bosch ME17.9", "Renesas SH7058 / TC1762", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, MIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_nissan_hitachi_kline", 14, "Nissan Hitachi MEC32 / MEC37 K-Line", "Renesas SH7055", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, 512 * KIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_nissan_hitachi_sh705x", 15, "Nissan / Infiniti K-Line & CAN (Hitachi SH7055/SH7058/SH7059)", "Renesas SH7055 / SH7058 / SH7059", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, MIB, 4 * KIB, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_nissan_hitachi_gen2", 16, "Nissan / Infiniti Gen2 SH72531 / R7F701205 CAN", "Renesas SH72531 / RH850", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 0, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_renault_ems31xx", 17, "Renault / Dacia Continental EMS3120 / EMS3125 / EMS3155", "Infineon TC1738 / TC1782", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 32 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_renault_sid30x", 18, "Renault / Nissan Siemens SID305 / SID307 / SID310", "Infineon TC1766 / TC1767 / TC1791", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 64 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_psa_sid208_807", 19, "PSA / Citroen / Peugeot Continental SID208 / SID807", "Infineon TC1797", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 4 * MIB, 64 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_mb_med17_edc17", 20, "Mercedes-Benz Bosch MED17.7 / EDC17CP10 / CP46", "Infineon TC1796 / TC1797", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 4 * MIB, 128 * KIB, CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_mb_sim271_crd3", 21, "Mercedes-Benz Delphi CRD2 / CRD3 & SIM271", "Freescale MPC5566 / TC1797", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 3 * MIB, 64 * KIB, CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_mitsubishi_mh72_kline", 22, "Mitsubishi MH7201 / MH7202 / MH7203 K-Line", "Mitsubishi H8/53x / M16", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, 256 * KIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, Some(16_500)),
    ("kivi_mitsubishi_mh83_boot", 23, "Mitsubishi MH8206F / MH8305F K-Line Boot", "Mitsubishi M32R", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, 512 * KIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, Some(17_000)),
    ("kivi_mitsubishi_can_mh81xx", 24, "Mitsubishi CAN-bus (MH8104F/MH8106F/MH8115F/MH8601/MH8611)", "Mitsubishi Melco MH810x / MH8115 / MH86xx", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 1280 * KIB, 0, CAP_RD | CAP_WR | CAP_CK | CAP_CLONE, None, None, None),
    ("kivi_mitsubishi_denso_4n1", 25, "Mitsubishi L200 / Pajero Denso SH7058 / SH7059 CAN", "Renesas SH7058 / SH7059", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, MIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_gm_delco_p01_p59", 26, "GM Delco P01 / P59 / P12 J1850 VPW", "Motorola 68332", TargetUnitType::EngineEcu, FlashTransportBus::J1850PwmOrVpw, MIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_gm_delco_e38_e67", 27, "GM Delco E38 / E39 / E67 / E78 / E83 CAN", "Freescale MPC561 / MPC5565", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_gm_delco_e92_e98", 28, "GM Delco E92 / E98 / E80 CAN-FD & RLE", "Freescale MPC5674 / SPC5777", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 4 * MIB, 0, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_fca_gpec2_3", 29, "FCA / Dodge / Jeep Continental GPEC2 / GPEC2A / GPEC3", "Freescale MPC5566 / SPC5674", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 4 * MIB, 0, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_marelli_iaw_m68k", 30, "Fiat / PSA / VW Magneti Marelli IAW 1AP / 4LV / 5SF", "Motorola 68332 / ST10", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, 512 * KIB, 4 * KIB, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_marelli_mjd6_8", 31, "Fiat / Opel / Suzuki Magneti Marelli MJD6 / MJD8 / 8GMF", "MPC555 / MPC5565", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 8 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_ford_simos_mg1", 32, "Ford Explorer / F-150 / Mustang MG1CS015 / MG1CS019", "Infineon Aurix TC277 / TC298", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 8 * MIB, 128 * KIB, CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_jlr_med17_sid208", 33, "Jaguar / Land Rover MED17.9.7 / MEDC17.9 / SID208", "Infineon TC1797", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 4 * MIB, 64 * KIB, CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_volvo_denso_vea", 34, "Volvo VEA Denso MB279700-96xx / MPC5746R", "Freescale MPC5746R / SH72543", TargetUnitType::EngineEcu, FlashTransportBus::EthernetDoIp, 4 * MIB, 0, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_toyota_denso_76f00xx", 35, "Toyota / Lexus / Scion / Hino Gen1 & Gen2 (76F00xx / Denso)", "Fujitsu 76F0038 / 76F0040 / 76F0070 / 76F0085", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 768 * KIB, 0, CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_toyota_denso_gen3_2gd", 36, "Toyota / Lexus Gen 3 1GD/2GD P5-CAN (R7F701202 / 76F0196)", "Renesas RH850 R7F701202", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 0, CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_honda_pgmfi_sh7058", 37, "Honda / Acura CAN-bus & Moto Keihin (PGM-FI SH7058 / SH72543)", "Renesas SH7058 / SH72543", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, MIB, 0, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_honda_moto_shindengen", 38, "Honda Motorcycle Keihin / Shindengen MPC55xx K-Line Recovery", "Freescale MPC5554 / R5F", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, 512 * KIB, 0, CAP_RD | CAP_WR | CAP_CK, None, Some(12_000), None),
    ("kivi_yamaha_moto_denso", 39, "Yamaha R1 / R6 / MT07 / MT09 Denso & Mitsubishi Moto", "Renesas SH7054 / SH7058 / MH8102", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, MIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_kawasaki_moto_denso", 40, "Kawasaki ZX / Z-Series Denso & Mitsubishi Moto CAN/K-Line", "Renesas SH7055 / MH8104", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, MIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_suzuki_moto_sds", 41, "Suzuki GSX-R / Hayabusa Denso SDS K-Line / CAN", "Renesas SH7052 / SH7055", TargetUnitType::EngineEcu, FlashTransportBus::KLineIso9141OrKwp, 512 * KIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_ducati_iaw_me17", 42, "Ducati / Aprilia Marelli IAW5AM / 7SM / Bosch ME17 Moto", "ST10F269 / TC1767 / TC1793", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 1536 * KIB, 16 * KIB, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_brp_rotax_me17", 43, "BRP / Can-Am / Sea-Doo Rotax Bosch ME17.8.5 CAN", "Infineon TC1762 / TC1766", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 1536 * KIB, 32 * KIB, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_vag_edc17_med17_simos_uds", 50, "VAG EDC17 / MED17 / Simos 12 / Simos 18 UDS", "Infineon TC1796 / TC1797 / TC1791", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 4 * MIB, 128 * KIB, CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_tricore_bsl_boot", 53, "Infineon Tricore BSL (TC1724/TC1762/TC1766/TC1767/TC1796/TC1797/TC1791)", "Infineon TriCore BSL", TargetUnitType::EngineEcu, FlashTransportBus::BootPinBslOrAud, 4 * MIB, 128 * KIB, CAP_RD | CAP_WR | CAP_CK | CAP_CLONE, None, Some(3_300), None),
    ("kivi_vag_simos_pcr21_eeprom", 57, "VAG SIMOS 8 / 10 / 11 / 12 / PCR2.1 (EEPROM TPROT Unlock & Write)", "Infineon TC1796 / TC1797", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 8 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK | CAP_CLONE | CAP_SM, None, None, None),
    ("kivi_vag_dsg_cvt_tcu", 58, "VAG DSG / CVT (DQ200 / DQ250 / DQ381 / DQ500 / VL381 / DL501)", "Infineon TC1766 / TC1784 / MPC555", TargetUnitType::TransmissionTcu, FlashTransportBus::BenchServiceModeGpt, 2 * MIB, 64 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK | CAP_CLONE | CAP_SM | CAP_TCU, None, None, None),
    ("kivi_tcu_zf8hp_nag3_dct450", 59, "ZF 8HP / Mercedes VGS-NAG3 / Getrag 6DCT450 TCU", "Infineon TC1797 / SPC5644", TargetUnitType::TransmissionTcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 2 * MIB, 64 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK | CAP_CLONE | CAP_TCU, None, None, None),
    ("kivi_bosch_medc17_gpt_service", 71, "Bosch MEDC17 Bootloader (Cover-Free GPT1/GPT2 Service Mode)", "Infineon TC1724 / TC1728 / TC1762 / TC1766 / TC1767 / TC1782 / TC1791 / TC1793 / TC1796 / TC1797", TargetUnitType::EngineEcu, FlashTransportBus::BenchServiceModeGpt, 4 * MIB, 128 * KIB, CAP_RD | CAP_WR | CAP_CK | CAP_CLONE | CAP_SM, None, None, None),
    ("kivi_truck_cummins_isx_cm2xxx", 81, "Cummins CM2150 / CM2250 / CM2350 J1939 Truck", "Freescale MPC5554 / MPC5566", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 4 * MIB, 0, CAP_RD | CAP_WR | CAP_CK, None, None, None),
    ("kivi_truck_volvo_scania_deere", 82, "Volvo TRW EMS2 / Scania EMS S6-S8 / John Deere Phoenix Truck/Ag", "Freescale MPC5554 / MPC5674", TargetUnitType::EngineEcu, FlashTransportBus::CanIsoTp11BitOr29Bit, 4 * MIB, 64 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_china_canfd_mt92_mg1", 89, "China Delphi / Bosch CAN-FD (PD05 / PD08 / MT92.1 / MG1UA008)", "Infineon Aurix TC2xx / SPC58", TargetUnitType::EngineEcu, FlashTransportBus::CanFdIsoTp, 4 * MIB, 64 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_bosch_mg1_md1_service", 92, "Bosch MD1 / MG1 Bootloader (Aurix TC265/TC275/TC277/TC298/TC299/TC387/TC399 Service Mode)", "Infineon Aurix TC2xx / TC3xx / SPC5777", TargetUnitType::EngineEcu, FlashTransportBus::BenchServiceModeGpt, 8 * MIB, 256 * KIB, CAP_RD | CAP_WR | CAP_CK | CAP_CLONE | CAP_SM, None, None, None),
    ("kivi_toyota_gen4_rh850_p5uds", 95, "Toyota / Lexus Gen 4 P5-UDS (R7F701202 / R7F701216 / R7F702002)", "Renesas RH850 R7F701202 / R7F702002", TargetUnitType::EngineEcu, FlashTransportBus::CanFdIsoTp, 4 * MIB, 0, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
    ("kivi_ev_hybrid_cpc_bms", 99, "EV / Hybrid CPC & Inverter Control (VAG MQB / Toyota HV / Bosch INV)", "Infineon Aurix TC275 / RH850", TargetUnitType::HybridInverterOrCpc, FlashTransportBus::CanFdIsoTp, 4 * MIB, 64 * KIB, CAP_RD | CAP_VR | CAP_WR | CAP_CK, None, None, None),
];

/// Unified Flash Module Dispatcher & Registry.
pub struct UnifiedFlashModuleRegistry {
    modules: Vec<FlashModuleDescriptor>,
}

impl Default for UnifiedFlashModuleRegistry {
    fn default() -> Self {
        Self::new_standard_catalog()
    }
}

impl UnifiedFlashModuleRegistry {
    /// Construct the standard multi-vendor catalog covering powertrain, transmission, moto, truck, and hybrid modules.
    pub fn new_standard_catalog() -> Self {
        let modules = STANDARD_CATALOG_ROWS
            .iter()
            .map(
                |&(
                    kivi_id,
                    module_id,
                    name,
                    mcu_family,
                    unit_type,
                    transport,
                    flash_size_bytes,
                    eeprom_size_bytes,
                    cap_mask,
                    pin11_feps_mv,
                    pin13_boot_mv,
                    pin25_aux_mv,
                )| FlashModuleDescriptor {
                    kivi_id,
                    module_id,
                    name,
                    mcu_family,
                    unit_type,
                    transport,
                    flash_size_bytes,
                    eeprom_size_bytes,
                    capabilities: ModuleCapabilities::from_mask(cap_mask),
                    pin11_feps_mv,
                    pin13_boot_mv,
                    pin25_aux_mv,
                    validation_status: ModuleValidationStatus::BlockedHardwareUnavailable,
                },
            )
            .collect();

        Self { modules }
    }

    pub fn module_count(&self) -> usize {
        self.modules.len()
    }

    pub fn list_modules(&self) -> &[FlashModuleDescriptor] {
        &self.modules
    }

    pub fn get_module_by_kivi_id(&self, kivi_id: &str) -> Option<&FlashModuleDescriptor> {
        self.modules.iter().find(|m| m.kivi_id == kivi_id)
    }

    /// Look up module descriptor by numeric Module ID.
    pub fn get_module(&self, module_id: u16) -> Option<&FlashModuleDescriptor> {
        self.modules.iter().find(|m| m.module_id == module_id)
    }

    /// Search modules matching a keyword (e.g., `"MEDC17"`, `"DSG"`, `"MH8115"`, `"CAN-FD"`).
    pub fn search_modules(&self, query: &str) -> Vec<&FlashModuleDescriptor> {
        let q = query.to_uppercase();
        self.modules
            .iter()
            .filter(|m| {
                m.name.to_uppercase().contains(&q)
                    || m.mcu_family.to_uppercase().contains(&q)
                    || m.kivi_id.to_uppercase().contains(&q)
            })
            .collect()
    }

    /// Validate whether a module supports the requested operation, or suggest fallback (e.g. `VirtualRead`).
    pub fn validate_operation(
        &self,
        module_id: u16,
        op: FlashOperationRequest,
    ) -> Result<&FlashModuleDescriptor, &'static str> {
        let m = self
            .get_module(module_id)
            .ok_or("Module ID not found in registry")?;

        match op {
            FlashOperationRequest::DirectRead => {
                if m.capabilities.direct_read {
                    Ok(m)
                } else if m.capabilities.virtual_read {
                    Err("DIRECT_READ_BLOCKED_USE_VIRTUAL_READ: This ECU blocks direct OBD read; use Virtual Read [VR] or Service Mode Module 71/92")
                } else {
                    Err("Direct Read not supported on this module")
                }
            }
            FlashOperationRequest::VirtualRead => {
                if m.capabilities.virtual_read {
                    Ok(m)
                } else {
                    Err("Virtual Read not supported; use Direct Read [RD]")
                }
            }
            FlashOperationRequest::WriteCalibrationOrFlash => {
                if m.capabilities.write_flash {
                    Ok(m)
                } else {
                    Err("Write operation not supported on this module")
                }
            }
            FlashOperationRequest::CloneFullBackup => {
                if m.capabilities.full_clone_eeprom {
                    Ok(m)
                } else {
                    Err("Full EEPROM/Flash cloning requires Service Mode or BSL Module (e.g. Module 53/58/71/92)")
                }
            }
            FlashOperationRequest::ServiceModePasswordRead => {
                if m.capabilities.cover_free_service {
                    Ok(m)
                } else {
                    Err("Cover-free GPT Service Mode not supported on this module")
                }
            }
            FlashOperationRequest::TcuReboot => {
                if m.capabilities.tcu_clone_reboot {
                    Ok(m)
                } else {
                    Err("TCU Reboot is only supported on Transmission TCU modules")
                }
            }
        }
    }
}

/// Supported Transmission Control Unit (TCU / Mechatronic) Families.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TcuFamily {
    VagDq200G2,
    VagDq250MqB,
    VagDq381,
    VagDq500,
    VagDl501,
    Getrag6Dct450,
    Zf8Hp,
    MercedesVgsNag3,
}

/// TCU / Gearbox Mechatronic Cloning & Reboot Controller.
pub struct TcuMechatronicController;

impl TcuMechatronicController {
    /// Return default `(flash_size_bytes, eeprom_size_bytes)` for a TCU Mechatronic family.
    pub fn memory_layout(family: TcuFamily) -> (usize, usize) {
        match family {
            TcuFamily::VagDq200G2 => (1536 * 1024, 64 * 1024),
            TcuFamily::VagDq250MqB => (2048 * 1024, 64 * 1024),
            TcuFamily::VagDq381 | TcuFamily::VagDq500 => (4096 * 1024, 128 * 1024),
            TcuFamily::VagDl501 => (2048 * 1024, 64 * 1024),
            TcuFamily::Getrag6Dct450 => (1024 * 1024, 32 * 1024),
            TcuFamily::Zf8Hp => (2048 * 1024, 64 * 1024),
            TcuFamily::MercedesVgsNag3 => (2560 * 1024, 64 * 1024),
        }
    }

    /// Build specialized TCU Mechatronic Clone Reboot & Adaptation Latch UDS command.
    pub fn build_tcu_clone_reboot_sequence(family: TcuFamily) -> Vec<Vec<u8>> {
        match family {
            TcuFamily::VagDq200G2
            | TcuFamily::VagDq250MqB
            | TcuFamily::VagDq381
            | TcuFamily::VagDq500
            | TcuFamily::VagDl501 => vec![
                vec![0x31, 0x01, 0xFF, 0x01], // RoutineControl: Latch cloned EEPROM & Mechatronic adaptation
                vec![0x11, 0x01],             // ECUReset: HardReset Mechatronic TCU
            ],
            TcuFamily::Getrag6Dct450 | TcuFamily::Zf8Hp | TcuFamily::MercedesVgsNag3 => vec![
                vec![0x10, 0x03], // ExtendedDiagnosticSession
                vec![0x11, 0x03], // ECUReset: SoftReset & Re-initialize clutch pressures
            ],
        }
    }
}
