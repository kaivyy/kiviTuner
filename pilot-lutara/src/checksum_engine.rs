//! Offline checksum verification and opt-in shadow-RAM-only repair reusing `kivi-checksum`.
//!
//! Covers XDF `<XDFCHECKSUM>` specs, multi-ECU motorcycle/powersports engines, and the full
//! OEM automotive checksum registry (`kivi_checksum::oem::registry`).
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
use kivi_checksum::oem::registry::{
    auto_detect_oem_checksums, list_oem_algorithms, repair_oem_by_id, verify_oem_by_id,
};
use kivi_checksum::oem::{OemAlgorithmInfo, OemChecksumReport};
use kivi_checksum::xdf_checksum::{
    parse_xdf_checksums, repair_xdf_checksums, verify_xdf_checksum, XdfChecksumResult,
    XdfChecksumSpec,
};

use crate::document::{DocumentSession, EditOutcome};

/// Snapshot of offline checksum inspection across XDF specs, multi-ECU, and OEM engines.
#[derive(Clone, Debug, Default)]
pub struct ChecksumAuditSnapshot {
    pub xdf_results: Vec<XdfChecksumResult>,
    pub ecu_matches: Vec<DetectedChecksumMatch>,
    pub oem_matches: Vec<OemChecksumReport>,
    pub supported_engines_count: usize,
    pub oem_registry_count: usize,
    #[allow(dead_code)]
    pub overlap_warnings: Vec<String>,
    #[allow(dead_code)]
    pub invalid_region_count: usize,
    pub summary: String,
}

impl ChecksumAuditSnapshot {
    pub fn has_mismatch(&self) -> bool {
        self.xdf_results.iter().any(|r| !r.ok)
            || self.ecu_matches.iter().any(|m| !m.all_ok)
            || self.oem_matches.iter().any(|o| !o.all_ok)
    }

    pub fn has_repairable(&self) -> bool {
        !self.xdf_results.is_empty() || !self.ecu_matches.is_empty() || !self.oem_matches.is_empty()
    }

    pub fn total_engines(&self) -> usize {
        self.supported_engines_count
            .saturating_add(self.oem_registry_count)
    }
}

/// Lists all registered OEM checksum algorithms for Workbench catalog display and filtering.
pub fn catalog_oem_algorithms() -> Vec<OemAlgorithmInfo> {
    list_oem_algorithms()
}

/// Verifies one specific OEM algorithm ID against `shadow` without mutating any bytes.
#[allow(dead_code)]
pub fn verify_single_oem(shadow: &[u8], algorithm_id: &str) -> Result<OemChecksumReport, String> {
    verify_oem_by_id(shadow, algorithm_id)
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

/// Detects overlapping XDF or OEM checksum store/data intervals and invalid bounds.
fn analyze_ranges(
    rom_len: usize,
    xdf_specs: &[XdfChecksumSpec],
    oem_matches: &[OemChecksumReport],
) -> (usize, Vec<String>) {
    let mut invalid = 0usize;
    let mut intervals: Vec<(usize, usize, String)> = Vec::new();
    for spec in xdf_specs {
        if spec.start_address >= spec.end_address
            || spec.end_address > rom_len
            || spec.store_address >= rom_len
        {
            invalid = invalid.saturating_add(1);
        } else {
            intervals.push((spec.start_address, spec.end_address, spec.name.clone()));
        }
    }
    for rep in oem_matches {
        for blk in &rep.blocks {
            if blk.start > blk.end || blk.end > rom_len {
                invalid = invalid.saturating_add(1);
            } else if blk.start < blk.end {
                intervals.push((
                    blk.start,
                    blk.end,
                    format!("{}:{}", rep.algorithm_id, blk.label),
                ));
            }
        }
    }
    intervals.sort_unstable_by_key(|(s, e, _)| (*s, *e));
    let mut warnings = Vec::new();
    for pair in intervals.windows(2) {
        if pair[1].0 < pair[0].1 && warnings.len() < 8 {
            warnings.push(format!(
                "Overlap: '{}' [0x{:X}..0x{:X}] vs '{}' [0x{:X}..0x{:X}]",
                pair[0].2, pair[0].0, pair[0].1, pair[1].2, pair[1].0, pair[1].1
            ));
        }
    }
    (invalid, warnings)
}

/// Runs non-mutating verification for document CRC32, XDF checksum specs, multi-ECU, and OEM registry.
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
    let oem_matches = auto_detect_oem_checksums(shadow);
    let supported_engines_count = list_supported_checksum_engines().len();
    let oem_registry_count = list_oem_algorithms().len();
    let (invalid_region_count, overlap_warnings) =
        analyze_ranges(shadow.len(), xdf_specs, &oem_matches);
    errors = errors.saturating_add(invalid_region_count);

    let xdf_ok = xdf_results.iter().filter(|r| r.ok).count();
    let xdf_bad = xdf_results.len().saturating_sub(xdf_ok);
    let ecu_ok = ecu_matches.iter().filter(|m| m.all_ok).count();
    let ecu_bad = ecu_matches.len().saturating_sub(ecu_ok);
    let oem_ok = oem_matches.iter().filter(|o| o.all_ok).count();
    let oem_bad = oem_matches.len().saturating_sub(oem_ok);

    let total = supported_engines_count.saturating_add(oem_registry_count);
    let summary = if xdf_results.is_empty()
        && ecu_matches.is_empty()
        && oem_matches.is_empty()
        && errors == 0
    {
        format!("No XDF/ECU/OEM checksum blocks matched ({total} engines ready)")
    } else {
        format!(
            "XDF {xdf_ok}/{xdf_bad} | ECU {ecu_ok}/{ecu_bad} | OEM {oem_ok}/{oem_bad} | ovlp {} | err {errors}",
            overlap_warnings.len()
        )
    };
    ChecksumAuditSnapshot {
        xdf_results,
        ecu_matches,
        oem_matches,
        supported_engines_count,
        oem_registry_count,
        overlap_warnings,
        invalid_region_count,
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
        if let Ok((buf, _)) = repair_oem_by_id(&before, id) {
            (buf, format!("Repair OEM checksum ({id}) [shadow]"))
        } else {
            let (buf, _) = repair_checksum_by_id(&before, id, ChecksumRepairMode::UpdateChecksum)?;
            (buf, format!("Repair ECU checksum ({id}) [shadow]"))
        }
    } else if !xdf_specs.is_empty() {
        let (buf, _) = repair_xdf_checksums(&before, xdf_specs)?;
        (buf, "Repair XDF checksums [shadow]".to_owned())
    } else {
        let ecu = auto_detect_checksums(&before);
        if let Some(target) = ecu.iter().find(|m| !m.all_ok).or_else(|| ecu.first()) {
            let (buf, _) = repair_checksum_by_id(
                &before,
                &target.algorithm_id,
                ChecksumRepairMode::UpdateChecksum,
            )?;
            (
                buf,
                format!("Repair ECU checksum ({}) [shadow]", target.algorithm_id),
            )
        } else {
            let oem = auto_detect_oem_checksums(&before);
            let target = oem
                .iter()
                .find(|o| !o.all_ok)
                .or_else(|| oem.first())
                .ok_or_else(|| {
                    "No repairable XDF, multi-ECU, or OEM checksum block detected".to_owned()
                })?;
            let (buf, _) = repair_oem_by_id(&before, &target.algorithm_id)?;
            (
                buf,
                format!("Repair OEM checksum ({}) [shadow]", target.algorithm_id),
            )
        }
    };
    let outcome = session
        .apply_shadow_snapshot(&repaired, label)
        .map_err(|e| e.to_string())?;
    let snap = verify_session_checksums(session, xdf_specs);
    Ok((outcome, snap))
}
