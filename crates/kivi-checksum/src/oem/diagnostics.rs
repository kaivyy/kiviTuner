//! Honest offline checksum support and partial-dump diagnostics.
//!
//! Ensures unsupported or partial-read ECUs (e.g. `PPD1.3`/`PPD1.5` CMD-MCD cal-only dumps,
//! `PCR2.1`, `DQ400E`, `MSV70`/`MSS70`, `Toyota 2GD` Gen3 RH850, `Isuzu SH7058`, `DCM3.7`)
//! report explicit non-verified reasons rather than silent acceptance or false "OK".

use serde::{Deserialize, Serialize};

use super::registry::auto_detect_oem_checksums;
use super::OemChecksumReport;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OemChecksumSupportStatus {
    SupportedVerified,
    SupportedFailedOrStale,
    PartialReadMissingDescriptors,
    UnsupportedFamily,
}

/// Five-way decomposition of an OEM checksum diagnostic so recognition,
/// descriptor structural validity, calculation, match, and repair permission
/// remain distinguishable across partial, RSA/TPROT-guarded, and unsupported ECUs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OemChecksumOutcomeBreakdown {
    pub algorithm_recognized: bool,
    pub structural_prerequisites_valid: bool,
    pub checksum_calculated: bool,
    pub checksum_matched: bool,
    pub repair_permitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OemChecksumDiagnostic {
    pub status: OemChecksumSupportStatus,
    pub matched_family_hint: Option<String>,
    pub reason: String,
    pub detected_reports: Vec<OemChecksumReport>,
}

impl OemChecksumDiagnostic {
    pub fn outcome_breakdown(&self) -> OemChecksumOutcomeBreakdown {
        let algorithm_recognized = self.status != OemChecksumSupportStatus::UnsupportedFamily;
        let structural_prerequisites_valid = matches!(
            self.status,
            OemChecksumSupportStatus::SupportedVerified
                | OemChecksumSupportStatus::SupportedFailedOrStale
        ) && !self.detected_reports.is_empty();
        let checksum_calculated = structural_prerequisites_valid
            && self
                .detected_reports
                .iter()
                .any(|r| !r.blocks.is_empty() && r.blocks.iter().any(|b| b.computed.is_some()));
        let checksum_matched = self.status == OemChecksumSupportStatus::SupportedVerified
            && checksum_calculated
            && self
                .detected_reports
                .iter()
                .all(|r| !r.blocks.is_empty() && r.all_ok);
        let algos = super::registry::list_oem_algorithms();
        let repair_permitted = structural_prerequisites_valid
            && self.detected_reports.iter().any(|r| {
                r.blocks.iter().any(|b| b.correctable)
                    && algos
                        .iter()
                        .find(|a| a.id == r.algorithm_id)
                        .is_some_and(|a| a.supports_repair)
            });
        OemChecksumOutcomeBreakdown {
            algorithm_recognized,
            structural_prerequisites_valid,
            checksum_calculated,
            checksum_matched,
            repair_permitted,
        }
    }
}

pub const CMD_MDC_WATERMARK_MARKER: &[u8] = b"CMD-MDC";
pub const NOREAD_WATERMARK_MARKER: &[u8] = b"NOREAD";

fn contains_bytes(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// Rejects binaries poisoned with foreign flash-tool lock watermarks (such as `CMD-MDC`).
pub fn check_foreign_watermark(rom_bytes: &[u8]) -> Result<(), &'static str> {
    if contains_bytes(rom_bytes, CMD_MDC_WATERMARK_MARKER) {
        return Err("POISON_TAG_DETECTED: Cannot calculate checksum or write a binary containing a foreign lock tag (CMD-MDC)");
    }
    Ok(())
}

/// Returns `true` when `rom_bytes` contains an anti-read `"NOREAD"` watermark tag.
pub fn has_noread_watermark(rom_bytes: &[u8]) -> bool {
    contains_bytes(rom_bytes, NOREAD_WATERMARK_MARKER)
}

fn is_erased_region(slice: &[u8]) -> bool {
    !slice.is_empty() && slice.iter().all(|&b| b == 0xFF || b == 0x00)
}

/// Evaluates OEM checksums via [`auto_detect_oem_checksums`] and, when no checksum engine
/// verifies the binary, explains honestly why validation is incomplete or unsupported offline.
pub fn diagnose_oem_checksum_support(rom: &[u8]) -> OemChecksumDiagnostic {
    let reports = auto_detect_oem_checksums(rom);
    if !reports.is_empty() {
        let all_ok = reports.iter().all(|r| r.all_ok);
        let hint = reports.first().map(|r| r.family.clone());
        let reason = if all_ok {
            format!(
                "Verified {} OEM checksum engine(s) offline.",
                reports.len()
            )
        } else {
            let bad: Vec<String> = reports
                .iter()
                .filter(|r| !r.all_ok)
                .map(|r| {
                    let ok_cnt = r.blocks.iter().filter(|b| b.ok).count();
                    format!("{} ({ok_cnt}/{})", r.algorithm_id, r.blocks.len())
                })
                .collect();
            format!(
                "OEM checksum mismatch or protected/HSM signature block(s): {}.",
                bad.join(", ")
            )
        };
        return OemChecksumDiagnostic {
            status: if all_ok {
                OemChecksumSupportStatus::SupportedVerified
            } else {
                OemChecksumSupportStatus::SupportedFailedOrStale
            },
            matched_family_hint: hint,
            reason,
            detected_reports: reports,
        };
    }

    // No verified OEM engine matched — classify known modern/partial families honestly.
    if contains_bytes(rom, b"PPD1.") {
        let cmd_header = rom.starts_with(b"C M D - M C D");
        let missing_mpc_boot = rom.len() >= 0x4_0000
            && (is_erased_region(&rom[0..0x3_0000])
                || (cmd_header && is_erased_region(&rom[0x100..0x3_0000])));
        if missing_mpc_boot || (rom.len() < 0x8_0000) {
            return OemChecksumDiagnostic {
                status: OemChecksumSupportStatus::PartialReadMissingDescriptors,
                matched_family_hint: Some("VAG Siemens PPD1.x".to_string()),
                reason: "Siemens PPD1.x partial/CMD calibration read: MPC55x bootloader CRC descriptor tables (@0x00000..0x3FFFF) are absent from this dump; offline checksum cannot be verified.".to_string(),
                detected_reports: reports,
            };
        }
    }

    if contains_bytes(rom, b"SM2G")
        || contains_bytes(rom, b"SM2E")
        || contains_bytes(rom, b"03L906023")
        || contains_bytes(rom, b"PCR2.1")
    {
        return OemChecksumDiagnostic {
            status: OemChecksumSupportStatus::UnsupportedFamily,
            matched_family_hint: Some("VAG Siemens PCR2.1".to_string()),
            reason: "Siemens/Continental PCR2.1 checksum & OTP/TPROT protection are unsupported offline; use a PCR2.1-capable flasher for signing/unlock.".to_string(),
            detected_reports: reports,
        };
    }

    if contains_bytes(rom, b"0DD300") || contains_bytes(rom, b"DQ400") {
        return OemChecksumDiagnostic {
            status: OemChecksumSupportStatus::UnsupportedFamily,
            matched_family_hint: Some("VAG Temic DQ400E TCU".to_string()),
            reason: "VAG Temic DQ400E TCU checksum/signature algorithm is not supported offline; flasher checksum correction is required.".to_string(),
            detected_reports: reports,
        };
    }

    if contains_bytes(rom, b"0049PP")
        || contains_bytes(rom, b"MSV70")
        || contains_bytes(rom, b"MSS70")
        || contains_bytes(rom, b"9R2084")
    {
        return OemChecksumDiagnostic {
            status: OemChecksumSupportStatus::UnsupportedFamily,
            matched_family_hint: Some("BMW Siemens MSV70/MSS70".to_string()),
            reason: "BMW Siemens MSV70/MSS70 MPC563 multi-zone/RSA checksum verification is unsupported offline.".to_string(),
            detected_reports: reports,
        };
    }

    if contains_bytes(rom, b"89663-") && rom.len() >= 0x8_0000 {
        return OemChecksumDiagnostic {
            status: OemChecksumSupportStatus::UnsupportedFamily,
            matched_family_hint: Some("Toyota/Denso Gen3 RH850".to_string()),
            reason: "Toyota Denso Gen3 RH850 (89663-*) Virtual Read / internal checksum is unsupported offline; flasher module correction required.".to_string(),
            detected_reports: reports,
        };
    }

    if contains_bytes(rom, b"898149") || contains_bytes(rom, b"275800-80") {
        return OemChecksumDiagnostic {
            status: OemChecksumSupportStatus::UnsupportedFamily,
            matched_family_hint: Some("Isuzu Denso SH7058".to_string()),
            reason: "Isuzu Denso SH7058 (non-Transtron) checksum descriptor layout is unsupported offline.".to_string(),
            detected_reports: reports,
        };
    }

    if contains_bytes(rom, b"DCM37") || contains_bytes(rom, b"DCM3.7") || contains_bytes(rom, b"SH72544") {
        return OemChecksumDiagnostic {
            status: OemChecksumSupportStatus::UnsupportedFamily,
            matched_family_hint: Some("Delphi DCM3.7".to_string()),
            reason: "Delphi DCM3.7 SuperH checksum & signature validation is unsupported offline.".to_string(),
            detected_reports: reports,
        };
    }

    OemChecksumDiagnostic {
        status: OemChecksumSupportStatus::UnsupportedFamily,
        matched_family_hint: None,
        reason: "No supported OEM checksum descriptor matched this binary; treat checksum status as unverified/unsupported (never OK).".to_string(),
        detected_reports: reports,
    }
}
