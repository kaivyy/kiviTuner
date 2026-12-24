//! Offline checksum verification and opt-in shadow-RAM-only repair reusing `kivi-checksum`.
//!
//! Safety invariants:
//! - Verification never mutates bytes.
//! - Repair is strictly opt-in, executes ONLY against in-memory `DocumentSession` shadow RAM
//!   via `apply_shadow_snapshot` (single undoable transaction), and NEVER touches source files
//!   or ECU hardware (`DocumentSession::reject_hardware_write()` remains unconditional).

use kivi_checksum::multi_ecu::{
    auto_detect_checksums, list_supported_checksum_engines, repair_checksum_by_id,
    ChecksumRepairMode, DetectedChecksumMatch,
};
use kivi_checksum::xdf_checksum::{
    parse_xdf_checksums, repair_xdf_checksums, verify_xdf_checksum, XdfChecksumResult,
    XdfChecksumSpec,
};

use crate::document::{DocumentSession, EditOutcome};

/// Snapshot of offline checksum inspection across XDF specs and multi-ECU engines.
#[derive(Clone, Debug, Default)]
pub struct ChecksumAuditSnapshot {
    pub xdf_results: Vec<XdfChecksumResult>,
    pub ecu_matches: Vec<DetectedChecksumMatch>,
    pub supported_engines_count: usize,
    pub summary: String,
}

impl ChecksumAuditSnapshot {
    pub fn has_mismatch(&self) -> bool {
        self.xdf_results.iter().any(|r| !r.ok) || self.ecu_matches.iter().any(|m| !m.all_ok)
    }

    pub fn has_repairable(&self) -> bool {
        !self.xdf_results.is_empty() || !self.ecu_matches.is_empty()
    }
}

/// Extracts `<XDFCHECKSUM>` specifications from UTF-8 XML XDF bytes.
/// Binary `.xdf` files (`0x05 0x22 0x97`) return an empty list.
pub fn extract_xdf_checksums_from_bytes(bytes: &[u8]) -> Vec<XdfChecksumSpec> {
    if bytes.starts_with(&[0x05, 0x22, 0x97]) {
        return Vec::new();
    }
    let Ok(xml) = std::str::from_utf8(bytes) else {
        return Vec::new();
    };
    parse_xdf_checksums(xml).unwrap_or_default()
}

/// Runs non-mutating verification for document CRC32, XDF checksum specs, and multi-ECU signatures.
pub fn verify_session_checksums(
    session: &mut DocumentSession,
    xdf_specs: &[XdfChecksumSpec],
) -> ChecksumAuditSnapshot {
    session.ensure_checksums();
    let shadow = session.shadow().as_slice();
    let mut xdf_results = Vec::with_capacity(xdf_specs.len());
    let mut errors = 0usize;
    for spec in xdf_specs {
        match verify_xdf_checksum(shadow, spec) {
            Ok(res) => xdf_results.push(res),
            Err(_) => errors += 1,
        }
    }
    let ecu_matches = auto_detect_checksums(shadow);
    let supported_engines_count = list_supported_checksum_engines().len();

    let xdf_ok = xdf_results.iter().filter(|r| r.ok).count();
    let xdf_bad = xdf_results.len().saturating_sub(xdf_ok);
    let ecu_ok = ecu_matches.iter().filter(|m| m.all_ok).count();
    let ecu_bad = ecu_matches.len().saturating_sub(ecu_ok);

    let summary = if xdf_results.is_empty() && ecu_matches.is_empty() && errors == 0 {
        format!("No XDF/ECU checksum blocks matched ({supported_engines_count} engines ready)")
    } else {
        format!("XDF {xdf_ok} OK/{xdf_bad} bad | ECU {ecu_ok} OK/{ecu_bad} bad | err {errors}")
    };
    ChecksumAuditSnapshot {
        xdf_results,
        ecu_matches,
        supported_engines_count,
        summary,
    }
}

/// Opt-in shadow-RAM-only checksum repair. Mutates ONLY `session.shadow` via one undoable
/// `apply_shadow_snapshot` transaction and leaves `session.original` strictly untouched.
pub fn repair_session_checksums_shadow_only(
    session: &mut DocumentSession,
    xdf_specs: &[XdfChecksumSpec],
    algo_id: Option<&str>,
) -> Result<(EditOutcome, ChecksumAuditSnapshot), String> {
    let before = session.shadow().as_slice().to_vec();
    let (repaired, label) = if let Some(id) = algo_id {
        let (buf, _) = repair_checksum_by_id(&before, id, ChecksumRepairMode::UpdateChecksum)?;
        (buf, format!("Repair checksum ({id}) [shadow]"))
    } else if !xdf_specs.is_empty() {
        let (buf, _) = repair_xdf_checksums(&before, xdf_specs)?;
        (buf, "Repair XDF checksums [shadow]".to_owned())
    } else {
        let matches = auto_detect_checksums(&before);
        let target = matches
            .iter()
            .find(|m| !m.all_ok)
            .or_else(|| matches.first())
            .ok_or_else(|| "No repairable XDF or multi-ECU checksum block detected".to_owned())?;
        let (buf, _) = repair_checksum_by_id(
            &before,
            &target.algorithm_id,
            ChecksumRepairMode::UpdateChecksum,
        )?;
        (
            buf,
            format!("Repair checksum ({}) [shadow]", target.algorithm_id),
        )
    };
    let outcome = session
        .apply_shadow_snapshot(&repaired, label)
        .map_err(|e| e.to_string())?;
    let snap = verify_session_checksums(session, xdf_specs);
    Ok((outcome, snap))
}
