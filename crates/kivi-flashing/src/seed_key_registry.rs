//! Unified OEM Seed/Key registry combining GM VPW/GMLAN/Other, VAG SA2 bytecode,
//! Subaru Denso/Hitachi, Bosch ME7/EDC16, and Honda Keihin/Shindengen.

use crate::gm_seed_key_tables::{try_gm_can_key, try_gm_vpw_key, GM_OTHER_ALGO_BASE};
use crate::honda_kline::ShindengenSeedKeyEngine;
use crate::oem_checksum_crypto::{
    DensoSh705xBootAndEepromEngine, SaabTrionicSecurityAndChecksum,
};
use crate::sa2_seed_key::{Sa2Error, Sa2SeedKey};
use crate::specialized_flasher::FeistelCanKernelSecurity;
use crate::uds::SeedKeyAlgorithm;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeedKeyEngineInfo {
    pub id: String,
    pub name: String,
    pub family: String,
    pub key_bits: u8,
    pub verified_for_live_hardware: bool,
    #[serde(default)]
    pub requires_rom: bool,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeedKeyResult {
    pub algorithm_id: String,
    pub key_hex: String,
    pub key_bytes: Vec<u8>,
}

/// Returns `true` only when `algorithm_id` has documented physical ECU hardware
/// validation on real target silicon (never inferred from offline code or simulation).
pub fn is_seed_key_verified_for_live(algorithm_id: &str) -> bool {
    list_seed_key_algorithms()
        .into_iter()
        .find(|info| info.id == algorithm_id)
        .is_some_and(|info| info.verified_for_live_hardware)
}

/// Returns `true` when `algorithm_id` derives key material dynamically from a loaded ROM binary.
pub fn algorithm_requires_rom(algorithm_id: &str) -> bool {
    matches!(
        algorithm_id,
        "honda_shindengen_rom" | "honda_shindengen_recovery"
    )
}

/// Lists all supported offline Seed/Key algorithms across OEM families.
///
/// Implementation completeness does not imply live hardware sign-off: every entry
/// keeps `verified_for_live_hardware = false` until physical bench capture exists.
pub fn list_seed_key_algorithms() -> Vec<SeedKeyEngineInfo> {
    vec![
        SeedKeyEngineInfo {
            id: "gm_vpw".into(),
            name: "GM Delco Class-2 VPW (256 bytecode algos)".into(),
            family: "GM Delco".into(),
            key_bits: 16,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Offline/bench only (unverified on live hardware). Pass 16-bit seed hex + algo_index (0..255)".into(),
        },
        SeedKeyEngineInfo {
            id: "gm_gmlan".into(),
            name: "GM CAN / GMLAN (256 bytecode algos)".into(),
            family: "GM Delco".into(),
            key_bits: 16,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Offline/bench only (unverified on live hardware). Pass 16-bit seed hex + algo_index (0..255, E38/E67/P12/E92)".into(),
        },
        SeedKeyEngineInfo {
            id: "gm_other".into(),
            name: "GM Other CAN / E92 Legacy (256 bytecode algos)".into(),
            family: "GM Delco".into(),
            key_bits: 16,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Offline/bench only (unverified on live hardware). Pass 16-bit seed hex + algo_index (0..255, E92 OSID 12672612 = algo 1)".into(),
        },
        SeedKeyEngineInfo {
            id: "vag_sa2".into(),
            name: "VAG SA2 Seed/Key Bytecode VM (ODX/FRF/SGO)".into(),
            family: "VAG / Bosch / Simos".into(),
            key_bits: 32,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Offline/bench only (unverified on live hardware). Pass 32-bit seed hex + hex SA2 bytecode tape in extra_hex".into(),
        },
        SeedKeyEngineInfo {
            id: "bosch_me7".into(),
            name: "Bosch ME7 / Delphi Standard Seed/Key".into(),
            family: "Bosch".into(),
            key_bits: 32,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Offline/bench only (unverified on live hardware). Bit rotation + mask (default 0x48A35912 rotl 5)".into(),
        },
        SeedKeyEngineInfo {
            id: "bosch_edc16".into(),
            name: "Bosch EDC16 Simulated Benchmark Transform (Single Mode)".into(),
            family: "Bosch (Simulated)".into(),
            key_bits: 32,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Simulated/bench placeholder transform only (Level 1/3 OEM hardware variants NOT implemented; blocked on live hardware). Pass 32-bit seed hex + algo_index = 0".into(),
        },
        SeedKeyEngineInfo {
            id: "subaru_denso_sh705x".into(),
            name: "Subaru Denso SH705x / SSM CAN Security".into(),
            family: "Subaru Denso".into(),
            key_bits: 32,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Offline/bench only (unverified on live hardware). 16-round Feistel key solver (CAN kernel / SSM)".into(),
        },
        SeedKeyEngineInfo {
            id: "honda_shindengen_rom".into(),
            name: "Honda Shindengen Write Key (from ROM signature)".into(),
            family: "Honda Moto".into(),
            key_bits: 16,
            verified_for_live_hardware: false,
            requires_rom: true,
            notes: "Offline/bench only (unverified on live hardware). Uses active loaded workspace ROM on backend (or extra_bytes in crate API) + 16-bit seed hex".into(),
        },
        SeedKeyEngineInfo {
            id: "honda_shindengen_recovery".into(),
            name: "Honda Shindengen Recovery Key (from ROM signature)".into(),
            family: "Honda Moto".into(),
            key_bits: 16,
            verified_for_live_hardware: false,
            requires_rom: true,
            notes: "Offline/bench only (unverified on live hardware). Uses active loaded workspace ROM on backend (or extra_bytes in crate API) containing SH_R_KEYSIG + 16-bit seed hex".into(),
        },
        SeedKeyEngineInfo {
            id: "denso_ram_kernel".into(),
            name: "Denso SH705x RAM Kernel Seed/Key".into(),
            family: "Denso SuperH".into(),
            key_bits: 32,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Offline/bench only (unverified on live hardware). Pass 32-bit seed hex + required chip_xor_key in extra_hex (4 or 8 hex digits, e.g. 6703, 6705, or A5A55A5A)".into(),
        },
        SeedKeyEngineInfo {
            id: "saab_trionic7".into(),
            name: "Saab Trionic 7 SecurityAccess (Methods 0..4)".into(),
            family: "Saab Trionic".into(),
            key_bits: 16,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Offline/bench only (unverified on live hardware). Pass 16-bit seed hex + KnockKnock method (0..4) in algo_index".into(),
        },
        SeedKeyEngineInfo {
            id: "saab_trionic8".into(),
            name: "Saab Trionic 8 SecurityAccess (0x01 / 0xFB / 0xFD)".into(),
            family: "Saab Trionic".into(),
            key_bits: 16,
            verified_for_live_hardware: false,
            requires_rom: false,
            notes: "Offline/bench only (unverified on live hardware). Pass 16-bit seed hex + level (1, 251=0xFB, 253=0xFD) in algo_index".into(),
        },
    ]
}

fn parse_hex_bytes(s: &str) -> Result<Vec<u8>, String> {
    let trimmed = s.trim();
    let without_prefix = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    let clean: String = without_prefix
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if clean.is_empty()
        || !clean.len().is_multiple_of(2)
        || !clean.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Hex input must contain a non-empty even number of ASCII hex digits".to_string());
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for chunk in clean.as_bytes().chunks_exact(2) {
        let pair = std::str::from_utf8(chunk).map_err(|_| "Invalid UTF8".to_string())?;
        out.push(u8::from_str_radix(pair, 16).map_err(|_| format!("Invalid hex '{pair}'"))?);
    }
    Ok(out)
}

fn parse_u16_be_from_hex(s: &str) -> Result<u16, String> {
    let bytes = parse_hex_bytes(s)?;
    match bytes.len() {
        2 => Ok(u16::from_be_bytes([bytes[0], bytes[1]])),
        other => Err(format!("Expected 2 seed bytes (4 hex chars), got {other}")),
    }
}

fn parse_u32_be_from_hex(s: &str) -> Result<u32, String> {
    let bytes = parse_hex_bytes(s)?;
    match bytes.len() {
        4 => Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        other => Err(format!("Expected 4 seed bytes (8 hex chars), got {other}")),
    }
}

fn require_zero_algo_param(algorithm_id: &str, algo_param: u16) -> Result<(), String> {
    if algo_param != 0 {
        return Err(format!(
            "{algorithm_id} does not support algo_index / security level parameters; expected 0, got {algo_param}"
        ));
    }
    Ok(())
}

/// Solves a SecurityAccess seed challenge with the chosen OEM engine.
pub fn compute_oem_seed_key(
    algorithm_id: &str,
    seed_hex: &str,
    algo_param: u16,
    extra_hex: Option<&str>,
    extra_bytes: Option<&[u8]>,
) -> Result<SeedKeyResult, String> {
    match algorithm_id {
        "gm_vpw" => {
            let idx = u8::try_from(algo_param)
                .map_err(|_| format!("gm_vpw algo_index must be in 0..=255, got {algo_param}"))?;
            let seed = parse_u16_be_from_hex(seed_hex)?;
            let key = try_gm_vpw_key(idx, seed)?;
            let kb = key.to_be_bytes().to_vec();
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{key:04X}"),
                key_bytes: kb,
            })
        }
        "gm_gmlan" => {
            let idx = u8::try_from(algo_param).map_err(|_| {
                format!("gm_gmlan algo_index must be in 0..=255, got {algo_param}")
            })?;
            let seed = parse_u16_be_from_hex(seed_hex)?;
            let key = try_gm_can_key(idx as u16, seed)?;
            let kb = key.to_be_bytes().to_vec();
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{key:04X}"),
                key_bytes: kb,
            })
        }
        "gm_other" => {
            let idx = u8::try_from(algo_param).map_err(|_| {
                format!("gm_other algo_index must be in 0..=255, got {algo_param}")
            })?;
            let seed = parse_u16_be_from_hex(seed_hex)?;
            let key = try_gm_can_key(GM_OTHER_ALGO_BASE + (idx as u16), seed)?;
            let kb = key.to_be_bytes().to_vec();
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{key:04X}"),
                key_bytes: kb,
            })
        }
        "vag_sa2" => {
            require_zero_algo_param(algorithm_id, algo_param)?;
            let seed = parse_u32_be_from_hex(seed_hex)?;
            let owned_tape;
            let tape = if let Some(h) = extra_hex.filter(|s| !s.trim().is_empty()) {
                owned_tape = parse_hex_bytes(h)?;
                owned_tape.as_slice()
            } else if let Some(b) = extra_bytes.filter(|b| !b.is_empty()) {
                b
            } else {
                return Err("vag_sa2 requires SA2 instruction tape bytes in extra_hex".to_string());
            };
            let key = Sa2SeedKey::new(tape, seed)
                .execute()
                .map_err(|e: Sa2Error| e.to_string())?;
            let kb = key.to_be_bytes().to_vec();
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{key:08X}"),
                key_bytes: kb,
            })
        }
        "bosch_me7" => {
            require_zero_algo_param(algorithm_id, algo_param)?;
            let seed = parse_u32_be_from_hex(seed_hex)?;
            let key = SeedKeyAlgorithm::default().compute_key(seed);
            let kb = key.to_be_bytes().to_vec();
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{key:08X}"),
                key_bytes: kb,
            })
        }
        "bosch_edc16" => {
            if algo_param != 0 {
                return Err(format!(
                    "bosch_edc16 is a simulated single-mode transform (Level 1/3 variants are not implemented); pass algo_index = 0, got {algo_param}"
                ));
            }
            let seed = parse_u32_be_from_hex(seed_hex)?;
            let key = if seed == 0 {
                0
            } else {
                seed.rotate_left(7).wrapping_add(0x3D14_7A59) ^ 0x5A5A_A5A5
            };
            let kb = key.to_be_bytes().to_vec();
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{key:08X}"),
                key_bytes: kb,
            })
        }
        "subaru_denso_sh705x" => {
            require_zero_algo_param(algorithm_id, algo_param)?;
            let seed = parse_u32_be_from_hex(seed_hex)?;
            let kb = FeistelCanKernelSecurity::solve_stock_security_key(seed.to_be_bytes());
            let key = u32::from_be_bytes(kb);
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{key:08X}"),
                key_bytes: kb.to_vec(),
            })
        }
        "honda_shindengen_rom" => {
            require_zero_algo_param(algorithm_id, algo_param)?;
            let seed_val = parse_u16_be_from_hex(seed_hex)?;
            let rom = extra_bytes
                .ok_or_else(|| "honda_shindengen_rom requires loaded ROM bytes".to_string())?;
            if rom.is_empty() {
                return Err("honda_shindengen_rom requires non-empty loaded ROM bytes".to_string());
            }
            if rom.len() < 17 {
                return Err(format!(
                    "Loaded ROM is too small for Honda Shindengen write key signature (expected >= 17 bytes, got {})",
                    rom.len()
                ));
            }
            let kb = ShindengenSeedKeyEngine::compute_write_key(rom, seed_val.to_be_bytes())
                .map_err(|e| e.to_string())?;
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{:02X}{:02X}", kb[0], kb[1]),
                key_bytes: kb.to_vec(),
            })
        }
        "honda_shindengen_recovery" => {
            require_zero_algo_param(algorithm_id, algo_param)?;
            let seed_val = parse_u16_be_from_hex(seed_hex)?;
            let rom = extra_bytes.ok_or_else(|| {
                "honda_shindengen_recovery requires loaded ROM bytes".to_string()
            })?;
            if rom.is_empty() {
                return Err(
                    "honda_shindengen_recovery requires non-empty loaded ROM bytes".to_string(),
                );
            }
            if rom.len() < 12 {
                return Err(format!(
                    "Loaded ROM is too small for Honda Shindengen recovery key signature (expected >= 12 bytes, got {})",
                    rom.len()
                ));
            }
            let kb = ShindengenSeedKeyEngine::compute_recovery_key(rom, seed_val.to_be_bytes())
                .map_err(|e| e.to_string())?;
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{:02X}{:02X}", kb[0], kb[1]),
                key_bytes: kb.to_vec(),
            })
        }
        "denso_ram_kernel" => {
            require_zero_algo_param(algorithm_id, algo_param)?;
            let seed = parse_u32_be_from_hex(seed_hex)?;
            let xor_raw = extra_hex
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    "denso_ram_kernel requires chip_xor_key hex in extra_hex (4 or 8 hex digits, e.g. 6703, 6705, or A5A55A5A)".to_string()
                })?;
            let clean = xor_raw
                .strip_prefix("0x")
                .or_else(|| xor_raw.strip_prefix("0X"))
                .unwrap_or(xor_raw);
            if !(clean.len() == 4 || clean.len() == 8)
                || !clean.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(format!(
                    "Invalid chip_xor_key hex '{xor_raw}': expected exactly 4 or 8 ASCII hex digits (2 or 4 bytes BE)"
                ));
            }
            let xor_key = u32::from_str_radix(clean, 16)
                .map_err(|_| format!("Invalid chip_xor_key hex '{xor_raw}'"))?;
            let key = DensoSh705xBootAndEepromEngine::calculate_denso_ram_kernel_seed_key(seed, xor_key);
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{key:08X}"),
                key_bytes: key.to_be_bytes().to_vec(),
            })
        }
        "saab_trionic7" => {
            let method = u8::try_from(algo_param).map_err(|_| {
                format!("saab_trionic7 method must be in 0..=4, got {algo_param}")
            })?;
            let seed = parse_u16_be_from_hex(seed_hex)?;
            let key = SaabTrionicSecurityAndChecksum::try_calculate_trionic7_access_key(
                seed, method,
            )?;
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{key:04X}"),
                key_bytes: key.to_be_bytes().to_vec(),
            })
        }
        "saab_trionic8" => {
            let level = u8::try_from(algo_param).map_err(|_| {
                format!("saab_trionic8 security level must be 1 (0x01), 251 (0xFB), or 253 (0xFD), got {algo_param}")
            })?;
            let seed = parse_u16_be_from_hex(seed_hex)?;
            let kb = SaabTrionicSecurityAndChecksum::try_calculate_trionic8_access_key(
                seed.to_be_bytes(),
                level,
            )?;
            Ok(SeedKeyResult {
                algorithm_id: algorithm_id.into(),
                key_hex: format!("{:02X}{:02X}", kb[0], kb[1]),
                key_bytes: kb.to_vec(),
            })
        }
        other => Err(format!("Unknown Seed/Key algorithm '{other}'")),
    }
}
