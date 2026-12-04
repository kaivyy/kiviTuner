//! Delegates to [`kivi_core::verify`] to keep a single authoritative implementation.
//!
//! Pure byte-level protocol logic: no I/O, no device access, no `unsafe`.
//! Verified by unit tests with hand-derived expectations. **Not** validated
//! against a physical ECU; no such claim is made.

pub use kivi_core::verify::{BlankCheckResult, VerifyDifference};

/// Chip Blank Check & Verification Engine.
pub struct ChipVerifier;

impl ChipVerifier {
    /// Perform a blank check across a memory slice (`0xFF` = erased).
    pub fn check_blank(data: &[u8]) -> BlankCheckResult {
        kivi_core::verify::check_blank(data)
    }

    /// Compare local edit buffer against data read back from physical chip.
    pub fn verify_buffer(
        local_buffer: &[u8],
        chip_buffer: &[u8],
        max_differences_to_record: usize,
    ) -> Result<(), Vec<VerifyDifference>> {
        kivi_core::verify::verify_buffer(local_buffer, chip_buffer, max_differences_to_record)
    }
}
