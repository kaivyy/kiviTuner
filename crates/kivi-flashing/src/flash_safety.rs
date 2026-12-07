//! Pre-flash safety gate.
//!
//! ## Where these rules come from
//!
//! Safety checks enforced before flashing a ROM image:
//!
//! | Message in the tool | Rule it implies |
//! |---|---|
//! | `Error: Checksum error, maybe selected ROM size is incorrect` | image size must equal the target ROM size |
//! | `Preliminary reading ROM` | read the ECU before writing it |
//! | `Error: Unsupported ECU` | refuse an ECU that is not known |
//! | `Before write tuning, you need write this file use tab Stock…` | stock must be written first |
//! | `Warning: you try to disable checksum correction…` | disabling checksum needs consent |
//!
//! None of these need hardware, so none of them are left as advice.
//!
//! ## Ordering
//!
//! Checks run cheapest-and-most-obvious first. A wrong-size image is usually a
//! typo, so reporting "no backup" before "wrong size" would send the user
//! chasing the wrong problem.
//!
//! ## What this does NOT do
//!
//! It does not read the ECU, does not verify a checksum, and does not know
//! whether a stock image is *correct* — only whether the caller says one exists.
//! Those are caller responsibilities, stated here so the gate is not mistaken for
//! a complete safety system.

/// What the caller knows about the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashTarget {
    /// Size of the target ROM in bytes.
    pub rom_size: usize,
    /// Physical base address the image is expressed against.
    pub base_address: u32,
    /// Whether this ECU appears in a known catalogue.
    pub is_known_ecu: bool,
    /// Whether a stock image has been captured at some point.
    pub has_stock_backup: bool,
    /// Whether a stock image has actually been written to this ECU.
    pub stock_written_first: bool,
    /// Whether checksum correction will run after the write.
    pub checksum_correction_enabled: bool,
}

/// How strict the gate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashSafetyPolicy {
    pub require_known_ecu: bool,
    pub require_stock_backup: bool,
    pub require_stock_written_first: bool,
    /// When `false`, a write with checksum correction disabled is refused.
    pub allow_checksum_disabled: bool,
}

impl FlashSafetyPolicy {
    /// Every rule on. The default for anything that touches real hardware.
    pub fn strict() -> Self {
        Self {
            require_known_ecu: true,
            require_stock_backup: true,
            require_stock_written_first: true,
            allow_checksum_disabled: false,
        }
    }

    /// Only the size rule. For a bench test where the other inputs are unknown.
    ///
    /// Size is deliberately **not** optional here: a wrong-size write is a brick
    /// risk regardless of how permissive the caller wants to be.
    pub fn permissive() -> Self {
        Self {
            require_known_ecu: false,
            require_stock_backup: false,
            require_stock_written_first: false,
            allow_checksum_disabled: true,
        }
    }
}

impl Default for FlashSafetyPolicy {
    fn default() -> Self {
        Self::strict()
    }
}

/// Why a flash was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlashSafetyError {
    /// The image is not the size of the target ROM.
    SizeMismatch { rom_size: usize, image_size: usize },
    /// The ECU is not in a known catalogue and the policy requires it.
    UnknownEcu,
    /// No stock image has been captured.
    NoStockBackup,
    /// A stock image exists but was never written to this ECU.
    StockNotWrittenFirst,
    /// Checksum correction is off and the policy does not consent.
    ChecksumDisabledWithoutConsent,
}

impl std::fmt::Display for FlashSafetyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FlashSafetyError::SizeMismatch {
                rom_size,
                image_size,
            } => write!(
                f,
                "image is {image_size} bytes but the target ROM is {rom_size} bytes; \
                 a wrong-size write bricks the ECU"
            ),
            FlashSafetyError::UnknownEcu => f.write_str(
                "this ECU is not in the known catalogue; flash it at your own risk \
                 or add it explicitly",
            ),
            FlashSafetyError::NoStockBackup => f.write_str(
                "no stock image has been captured; read the ECU before writing so a \
                 failed flash can be undone",
            ),
            FlashSafetyError::StockNotWrittenFirst => f.write_str(
                "a stock image exists but was never written to this ECU; write stock \
                 first so the tuning write has a recovery path",
            ),
            FlashSafetyError::ChecksumDisabledWithoutConsent => f.write_str(
                "checksum correction is disabled; this leaves an invalid checksum in \
                 the ROM and needs explicit consent",
            ),
        }
    }
}

impl std::error::Error for FlashSafetyError {}

/// Run every applicable check.
///
/// Returns `Ok(())` only when the write may proceed.
pub fn check_flash_safety(
    target: &FlashTarget,
    image: &[u8],
    policy: &FlashSafetyPolicy,
) -> Result<(), FlashSafetyError> {
    // 1. Size — always checked, never optional.
    if image.len() != target.rom_size {
        return Err(FlashSafetyError::SizeMismatch {
            rom_size: target.rom_size,
            image_size: image.len(),
        });
    }

    // 2. Known ECU.
    if policy.require_known_ecu && !target.is_known_ecu {
        return Err(FlashSafetyError::UnknownEcu);
    }

    // 3. Stock backup exists.
    if policy.require_stock_backup && !target.has_stock_backup {
        return Err(FlashSafetyError::NoStockBackup);
    }

    // 4. Stock was written before this tuning write.
    if policy.require_stock_written_first && !target.stock_written_first {
        return Err(FlashSafetyError::StockNotWrittenFirst);
    }

    // 5. Checksum correction consent.
    if !target.checksum_correction_enabled && !policy.allow_checksum_disabled {
        return Err(FlashSafetyError::ChecksumDisabledWithoutConsent);
    }

    Ok(())
}

pub const DEFAULT_MIN_FLASH_VOLTAGE_MV: u32 = 11_800;
pub const DEFAULT_MAX_FLASH_VOLTAGE_MV: u32 = 15_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoltagePolicy {
    pub min_mv: u32,
    pub max_mv: u32,
    pub allow_unreadable_voltage: bool,
}

impl Default for VoltagePolicy {
    fn default() -> Self {
        Self {
            min_mv: DEFAULT_MIN_FLASH_VOLTAGE_MV,
            max_mv: DEFAULT_MAX_FLASH_VOLTAGE_MV,
            allow_unreadable_voltage: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecksumAttestation {
    pub image_fnv1a64: u64,
    pub recognized_families: usize,
    pub coverage_complete: bool,
    pub all_blocks_verified: bool,
    pub allow_partial_or_unrecognized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtendedFlashSafetyError {
    VoltageOutOfRange {
        measured_mv: u32,
        min_mv: u32,
        max_mv: u32,
    },
    VoltageUnreadable,
    UnrecognizedChecksumWithoutOverride,
    ChecksumAttestationMismatch {
        expected_hash: u64,
        actual_hash: u64,
    },
    IncompleteChecksumVerification,
    VinMismatch {
        expected: String,
        observed: String,
    },
    BootloaderBoundaryViolation {
        range_start: u32,
        range_end: u32,
        reason: String,
    },
}

impl std::fmt::Display for ExtendedFlashSafetyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VoltageOutOfRange {
                measured_mv,
                min_mv,
                max_mv,
            } => write!(
                f,
                "Battery voltage {measured_mv} mV is outside safe flash window {min_mv}..={max_mv} mV"
            ),
            Self::VoltageUnreadable => write!(
                f,
                "Adapter could not read battery voltage; live flash blocked unless explicitly overridden"
            ),
            Self::UnrecognizedChecksumWithoutOverride => write!(
                f,
                "No recognized OEM checksum covered this ROM; flash blocked without explicit override"
            ),
            Self::ChecksumAttestationMismatch {
                expected_hash,
                actual_hash,
            } => write!(
                f,
                "Payload checksum attestation mismatch (expected 0x{expected_hash:016X}, got 0x{actual_hash:016X})"
            ),
            Self::IncompleteChecksumVerification => write!(
                f,
                "Checksum attestation failed: not all checksum blocks passed or coverage is partial without override"
            ),
            Self::VinMismatch { expected, observed } => write!(
                f,
                "Target ECU VIN ({observed}) does not match expected vehicle VIN ({expected})"
            ),
            Self::BootloaderBoundaryViolation {
                range_start,
                range_end,
                reason,
            } => write!(
                f,
                "Write range 0x{range_start:X}..0x{range_end:X} violates bootloader boundary: {reason}"
            ),
        }
    }
}

impl std::error::Error for ExtendedFlashSafetyError {}

/// Computes a deterministic 64-bit FNV-1a digest used to bind a checksum attestation to an image.
pub fn compute_image_fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

pub fn check_voltage_policy(
    measured_mv: Option<u32>,
    policy: VoltagePolicy,
) -> Result<(), ExtendedFlashSafetyError> {
    match measured_mv {
        None => {
            if policy.allow_unreadable_voltage {
                Ok(())
            } else {
                Err(ExtendedFlashSafetyError::VoltageUnreadable)
            }
        }
        Some(mv) if mv < policy.min_mv || mv > policy.max_mv => {
            Err(ExtendedFlashSafetyError::VoltageOutOfRange {
                measured_mv: mv,
                min_mv: policy.min_mv,
                max_mv: policy.max_mv,
            })
        }
        Some(_) => Ok(()),
    }
}

pub fn check_checksum_attestation(
    image: &[u8],
    attestation: Option<&ChecksumAttestation>,
) -> Result<(), ExtendedFlashSafetyError> {
    let Some(att) = attestation else {
        return Err(ExtendedFlashSafetyError::UnrecognizedChecksumWithoutOverride);
    };
    let actual_hash = compute_image_fnv1a64(image);
    if att.image_fnv1a64 != actual_hash {
        return Err(ExtendedFlashSafetyError::ChecksumAttestationMismatch {
            expected_hash: att.image_fnv1a64,
            actual_hash,
        });
    }
    if att.recognized_families == 0 {
        if att.allow_partial_or_unrecognized {
            return Ok(());
        }
        return Err(ExtendedFlashSafetyError::UnrecognizedChecksumWithoutOverride);
    }
    if !att.all_blocks_verified || (!att.coverage_complete && !att.allow_partial_or_unrecognized) {
        return Err(ExtendedFlashSafetyError::IncompleteChecksumVerification);
    }
    Ok(())
}

pub fn check_vin_match(
    expected_vin: Option<&str>,
    observed_vin: Option<&str>,
) -> Result<(), ExtendedFlashSafetyError> {
    let Some(exp_raw) = expected_vin else {
        return Ok(());
    };
    let exp = exp_raw.trim().to_ascii_uppercase();
    if exp.is_empty() {
        return Ok(());
    }
    let Some(obs_raw) = observed_vin else {
        return Err(ExtendedFlashSafetyError::VinMismatch {
            expected: exp,
            observed: "<unreadable>".to_string(),
        });
    };
    let obs = obs_raw.trim().to_ascii_uppercase();
    if obs.is_empty() || obs != exp {
        return Err(ExtendedFlashSafetyError::VinMismatch {
            expected: exp,
            observed: if obs.is_empty() {
                "<empty>".to_string()
            } else {
                obs
            },
        });
    }
    Ok(())
}

pub fn check_bootloader_write_boundaries(
    image_size: usize,
    regions: &[(u32, u32)],
    protected_boot_ranges: &[(u32, u32)],
) -> Result<(), ExtendedFlashSafetyError> {
    for &(start, end) in regions {
        if start >= end {
            return Err(ExtendedFlashSafetyError::BootloaderBoundaryViolation {
                range_start: start,
                range_end: end,
                reason: "empty or inverted range".to_string(),
            });
        }
        if (end as usize) > image_size {
            return Err(ExtendedFlashSafetyError::BootloaderBoundaryViolation {
                range_start: start,
                range_end: end,
                reason: format!("exceeds ROM image size 0x{image_size:X}"),
            });
        }
        for &(prot_start, prot_end) in protected_boot_ranges {
            if prot_start < prot_end && start < prot_end && end > prot_start {
                return Err(ExtendedFlashSafetyError::BootloaderBoundaryViolation {
                    range_start: start,
                    range_end: end,
                    reason: format!("overlaps protected bootloader region 0x{prot_start:X}..0x{prot_end:X}"),
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod extended_safety_tests {
    use super::*;

    #[test]
    fn voltage_policy_blocks_unreadable_unless_overridden() {
        let strict = VoltagePolicy::default();
        assert_eq!(
            check_voltage_policy(None, strict),
            Err(ExtendedFlashSafetyError::VoltageUnreadable)
        );
        assert!(check_voltage_policy(Some(12_400), strict).is_ok());
        assert!(matches!(
            check_voltage_policy(Some(11_200), strict),
            Err(ExtendedFlashSafetyError::VoltageOutOfRange { .. })
        ));
        let override_policy = VoltagePolicy {
            allow_unreadable_voltage: true,
            ..strict
        };
        assert!(check_voltage_policy(None, override_policy).is_ok());
    }

    #[test]
    fn checksum_attestation_binds_payload_and_checks_override() {
        let rom = b"KIVI_TEST_ROM";
        let hash = compute_image_fnv1a64(rom);
        let ok_att = ChecksumAttestation {
            image_fnv1a64: hash,
            recognized_families: 1,
            coverage_complete: true,
            all_blocks_verified: true,
            allow_partial_or_unrecognized: false,
        };
        assert!(check_checksum_attestation(rom, Some(&ok_att)).is_ok());
        assert!(matches!(
            check_checksum_attestation(b"MUTATED_ROM__", Some(&ok_att)),
            Err(ExtendedFlashSafetyError::ChecksumAttestationMismatch { .. })
        ));
        let unrec_att = ChecksumAttestation {
            image_fnv1a64: hash,
            recognized_families: 0,
            coverage_complete: false,
            all_blocks_verified: false,
            allow_partial_or_unrecognized: false,
        };
        assert_eq!(
            check_checksum_attestation(rom, Some(&unrec_att)),
            Err(ExtendedFlashSafetyError::UnrecognizedChecksumWithoutOverride)
        );
    }

    #[test]
    fn vin_and_bootloader_boundaries_reject_mismatches() {
        assert!(check_vin_match(Some("wbaab31000"), Some(" WBAAB31000 ")).is_ok());
        assert!(matches!(
            check_vin_match(Some("WBA111"), Some("WBA222")),
            Err(ExtendedFlashSafetyError::VinMismatch { .. })
        ));
        assert!(matches!(
            check_bootloader_write_boundaries(0x40000, &[(0x0, 0x8000)], &[(0x0, 0x4000)]),
            Err(ExtendedFlashSafetyError::BootloaderBoundaryViolation { .. })
        ));
        assert!(check_bootloader_write_boundaries(0x40000, &[(0x14000, 0x1A000)], &[(0x0, 0x4000)]).is_ok());
    }
}
