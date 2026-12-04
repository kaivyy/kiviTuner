use super::super::lock_or_err;
use super::super::AppState;
use kivi_core::verify::{check_blank, verify_buffer};
use serde::{Deserialize, Serialize};

/// Outcome of comparing the active ROM buffer against a reference buffer.
///
/// This is a pure in-memory comparison; it never talks to hardware. The
/// `blank_check` field reports whether the *reference* buffer looks like erased
/// flash (`0xFF` fill), which is useful when validating a backup artifact.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RomVerificationReport {
    /// Whether the two buffers matched over the compared range with equal length.
    pub matches: bool,
    /// Number of recorded differences (capped by `max_differences`).
    pub difference_count: usize,
    /// Recorded differences, truncated per the cap.
    pub differences: Vec<VerifyDifferencePayload>,
    /// Blank-check verdict for the reference buffer.
    pub reference_is_blank: bool,
    /// Length of the active ROM buffer.
    pub active_len: usize,
    /// Length of the reference buffer.
    pub reference_len: usize,
}

/// Serializable mirror of [`kivi_core::verify::VerifyDifference`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VerifyDifferencePayload {
    pub offset: usize,
    pub expected_local_byte: u8,
    pub actual_chip_byte: u8,
}

/// Compares the active ROM buffer against `reference_data`.
///
/// `reference_data` is typically a previously saved backup. `max_differences`
/// caps how many differences are reported back to the caller.
pub fn verify_rom_against_reference_inner(
    reference_data: &[u8],
    max_differences: usize,
    state: &AppState,
) -> Result<RomVerificationReport, String> {
    let guard = lock_or_err(&state.memory, "memory")?;
    let mem = guard
        .as_ref()
        .ok_or_else(|| "No binary loaded".to_string())?;

    let active = mem.as_slice();
    let comparison = verify_buffer(active, reference_data, max_differences);

    let (matches, differences) = match comparison {
        Ok(()) => (true, Vec::new()),
        Err(diffs) => (
            false,
            diffs
                .into_iter()
                .map(|d| VerifyDifferencePayload {
                    offset: d.offset,
                    expected_local_byte: d.expected_local_byte,
                    actual_chip_byte: d.actual_chip_byte,
                })
                .collect::<Vec<_>>(),
        ),
    };

    let reference_is_blank = matches!(
        check_blank(reference_data),
        kivi_core::verify::BlankCheckResult::Blank
    );

    Ok(RomVerificationReport {
        matches,
        difference_count: differences.len(),
        differences,
        reference_is_blank,
        active_len: active.len(),
        reference_len: reference_data.len(),
    })
}

// Tauri commands exposed over IPC:
