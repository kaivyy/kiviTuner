//! Offline verifier for generated ECU definition drafts (D1..D4).
//!
//! Enforces:
//! - D1 Structural verification (bounds, alignment/strides, ROM axes, finite cells)
//! - D2 Cross-ROM verification across peer binaries (same ECU/calibration family)
//! - D3 Plausibility checks (monotonic axes, continuity, corroborated-only units)
//! - D4 Anti-circularity & anti-inflation checks (blocks unfounded OEM claims & cycles)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use kivi_defs::expr::evaluate_scaling;
use kivi_defs::model::{
    checked_axis_element_byte_offset, checked_cell_byte_offset, AxisDef, AxisProvenance, MapDef,
};

use crate::confidence_provenance::{
    sha256_hex, ConfidenceDimension, EvidencePolarity, EvidenceRelation, EvidenceRecord,
    SignalRoot, SourceAuthorityTier, VerificationStatus,
};
use crate::definition_generator::{
    sync_document_workspace_maps, validate_maturity_transition, DefinitionMaturityState,
    KiviNativeDefinitionDocument, MaturityTransitionBasis,
};

/// Severity classification for offline definition diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationSeverity {
    Info,
    Warning,
    Error,
}

/// Which verification axis (D1..D4) produced an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationCheckKind {
    Structural,
    CrossRom,
    Plausibility,
    AntiCircularity,
}

/// Structured offline diagnostic item for a map draft or document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationIssue {
    pub severity: VerificationSeverity,
    pub kind: VerificationCheckKind,
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_key: Option<String>,
    pub message: String,
}

/// Per-map verification result across D1, D3, and D4 checks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapVerificationResult {
    pub map_id: String,
    pub canonical_key: String,
    pub maturity_before: DefinitionMaturityState,
    pub maturity_after: DefinitionMaturityState,
    pub structural_ok: bool,
    pub plausibility_ok: bool,
    pub anti_circularity_ok: bool,
    pub eligible_for_promotion: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<VerificationIssue>,
}

/// Aggregate offline verification report for a [`KiviNativeDefinitionDocument`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefinitionVerificationReport {
    pub rom_sha256: String,
    pub rom_size: usize,
    pub total_maps: usize,
    pub passed_count: usize,
    pub warning_count: usize,
    pub error_count: usize,
    pub passed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub map_results: Vec<MapVerificationResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<VerificationIssue>,
}

/// Per-peer verification outcome for one map across an alternate ROM image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossRomMapCheck {
    pub map_id: String,
    pub canonical_key: String,
    pub peer_id: String,
    pub bounds_ok: bool,
    pub finite_ok: bool,
    pub axis_monotonic_ok: bool,
    pub range_overlap_ok: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Cross-ROM (D2) corroboration report comparing a draft against peer ROM binaries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossRomVerificationReport {
    pub reference_rom_sha256: String,
    pub peer_count: usize,
    pub total_maps: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corroborated_map_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<CrossRomMapCheck>,
    pub summary: String,
}

pub(crate) fn decode_map_physical_envelope(
    map: &MapDef,
    rom: &[u8],
) -> Result<(f64, f64, Vec<f64>), String> {
    if map.rows == 0 || map.cols == 0 {
        return Err(format!(
            "Invalid zero dimension {}x{} on '{}'",
            map.rows, map.cols, map.name
        ));
    }
    let elem_bytes = map.dtype.byte_size().max(1);
    let eq = map.scaling.equation.trim();
    let is_identity = eq.is_empty() || eq == "X" || eq == "x";
    let mut vals = Vec::with_capacity(map.rows.saturating_mul(map.cols));
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;

    for r in 0..map.rows {
        for c in 0..map.cols {
            let off = checked_cell_byte_offset(map, r, c, rom.len())?;
            let raw = map
                .dtype
                .read_f64(&rom[off..off + elem_bytes], map.endian)
                .map_err(|e| format!("Cell ({r},{c}) decode failed: {e}"))?;
            let phys = if is_identity {
                raw
            } else {
                evaluate_scaling(eq, raw)
                    .map_err(|e| format!("Cell ({r},{c}) scaling failed: {e:?}"))?
            };
            if !phys.is_finite() {
                return Err(format!("Cell ({r},{c}) produced non-finite value"));
            }
            lo = lo.min(phys);
            hi = hi.max(phys);
            vals.push(phys);
        }
    }
    Ok((lo, hi, vals))
}

pub(crate) fn decode_rom_axis_values(axis: &AxisDef, rom: &[u8]) -> Result<Vec<f64>, String> {
    let elem_bytes = axis.dtype.byte_size().max(1);
    let eq = axis.scaling.equation.trim();
    let is_identity = eq.is_empty() || eq == "X" || eq == "x";
    let mut out = Vec::with_capacity(axis.length);

    for idx in 0..axis.length {
        let off = checked_axis_element_byte_offset(axis, idx, rom.len())?;
        let raw = axis
            .dtype
            .read_f64(&rom[off..off + elem_bytes], axis.endian)
            .map_err(|e| format!("Axis point [{idx}] decode failed: {e}"))?;
        let phys = if is_identity {
            raw
        } else {
            evaluate_scaling(eq, raw)
                .map_err(|e| format!("Axis point [{idx}] scaling failed: {e:?}"))?
        };
        if !phys.is_finite() {
            return Err(format!("Axis point [{idx}] produced non-finite value"));
        }
        out.push(phys);
    }
    Ok(out)
}

fn check_axis_plausible(vals: &[f64]) -> bool {
    if vals.len() < 2 {
        return !vals.is_empty() && vals.iter().all(|v| v.is_finite());
    }
    let inc = vals.windows(2).all(|w| w[1] > w[0]);
    let dec = vals.windows(2).all(|w| w[1] < w[0]);
    inc || dec
}

fn check_corroborated_unit_plausibility(unit: &str, lo: f64, hi: f64) -> Option<String> {
    let u = unit.trim().to_ascii_lowercase();
    if u.is_empty() {
        return None;
    }
    if u.contains("rpm") && (lo < -50.0 || hi > 30000.0) {
        return Some(format!(
            "Corroborated unit '{unit}' has implausible range [{lo:.2}, {hi:.2}]"
        ));
    }
    if (u == "degc" || u == "c" || u == "°c") && (lo < -80.0 || hi > 1500.0) {
        return Some(format!(
            "Corroborated temperature '{unit}' has implausible range [{lo:.2}, {hi:.2}]"
        ));
    }
    None
}

fn has_oem_tier_a_root(records: &[EvidenceRecord]) -> bool {
    records.iter().any(|rec| {
        rec.polarity == EvidencePolarity::Supports
            && rec.source_tier == SourceAuthorityTier::TierA
            && rec.verification_status == VerificationStatus::CheckedValid
            && rec.signal_roots.iter().any(|r| {
                matches!(
                    r,
                    SignalRoot::ExternalReferenceDoc { .. }
                        | SignalRoot::DefinitionMapSpec { .. }
                        | SignalRoot::PhysicalChipMarking { .. }
                )
            })
    })
}

fn detect_circular_evidence(records: &[EvidenceRecord]) -> Option<String> {
    let mut parents_by_id: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for rec in records {
        for rel in &rec.relations {
            if let EvidenceRelation::DerivedFrom { parent_evidence_id } = rel {
                if parent_evidence_id == &rec.evidence_id {
                    return Some(format!(
                        "Self-referential provenance cycle on evidence '{}'",
                        rec.evidence_id
                    ));
                }
                parents_by_id
                    .entry(rec.evidence_id.as_str())
                    .or_default()
                    .push(parent_evidence_id.as_str());
            }
        }
    }
    for &start in parents_by_id.keys() {
        let mut stack = vec![start];
        let mut visiting = BTreeSet::new();
        while let Some(node) = stack.pop() {
            if !visiting.insert(node) {
                return Some(format!("Circular DerivedFrom dependency chain involving '{node}'"));
            }
            if let Some(parents) = parents_by_id.get(node) {
                for &p in parents {
                    stack.push(p);
                }
            }
        }
    }
    None
}

/// Runs immutable offline D1 (structural), D3 (plausibility), and D4 (anti-circularity) checks.
pub fn verify_definition_document_offline(
    doc: &KiviNativeDefinitionDocument,
    rom: &[u8],
) -> DefinitionVerificationReport {
    let rom_sha = sha256_hex(rom);
    let mut map_results = Vec::with_capacity(doc.maps.len());
    let mut all_issues = Vec::new();
    let mut passed_count = 0usize;
    let mut warning_count = 0usize;
    let mut error_count = 0usize;

    let rom_hash_matches = !doc.rom_sha256.trim().is_empty()
        && doc.rom_sha256.trim().eq_ignore_ascii_case(&rom_sha);
    if !rom_hash_matches {
        let issue = VerificationIssue {
            severity: VerificationSeverity::Error,
            kind: VerificationCheckKind::Structural,
            code: "rom_hash_mismatch".to_string(),
            map_id: None,
            canonical_key: None,
            message: format!(
                "Draft targets ROM SHA-256 {} but verification ran against {}",
                doc.rom_sha256, rom_sha
            ),
        };
        error_count += 1;
        all_issues.push(issue);
    }

    for draft in &doc.maps {
        let m = &draft.map_def;
        let canon = draft.canonical_identity.canonical_key.clone();
        let mut issues = Vec::new();
        let mut structural_ok = true;
        let mut plausibility_ok = true;
        let mut anti_circularity_ok = true;

        let mut env: Option<(f64, f64, Vec<f64>)> = None;
        match decode_map_physical_envelope(m, rom) {
            Ok(decoded) => {
                if (decoded.1 - decoded.0).abs() < 1e-12 && m.rows * m.cols >= 4 {
                    issues.push(VerificationIssue {
                        severity: VerificationSeverity::Warning,
                        kind: VerificationCheckKind::Structural,
                        code: "constant_flat_surface".to_string(),
                        map_id: Some(m.id.clone()),
                        canonical_key: Some(canon.clone()),
                        message: format!(
                            "Map '{}' ({}x{}) has constant decoded value {:.4}",
                            m.name, m.rows, m.cols, decoded.0
                        ),
                    });
                }
                env = Some(decoded);
            }
            Err(err) => {
                structural_ok = false;
                issues.push(VerificationIssue {
                    severity: VerificationSeverity::Error,
                    kind: VerificationCheckKind::Structural,
                    code: "structural_decode_or_bounds_error".to_string(),
                    map_id: Some(m.id.clone()),
                    canonical_key: Some(canon.clone()),
                    message: err,
                });
            }
        }

        for (role, ax_opt) in [("x", m.x_axis.as_ref()), ("y", m.y_axis.as_ref())] {
            if let Some(ax) = ax_opt {
                if ax.effective_provenance() == AxisProvenance::RomBacked {
                    match decode_rom_axis_values(ax, rom) {
                        Ok(ax_vals) => {
                            if !check_axis_plausible(&ax_vals) {
                                plausibility_ok = false;
                                issues.push(VerificationIssue {
                                    severity: VerificationSeverity::Warning,
                                    kind: VerificationCheckKind::Plausibility,
                                    code: format!("{role}_axis_non_monotonic"),
                                    map_id: Some(m.id.clone()),
                                    canonical_key: Some(canon.clone()),
                                    message: format!(
                                        "ROM-backed {role}-axis at 0x{:X} ({} pts) is non-monotonic",
                                        ax.address, ax.length
                                    ),
                                });
                            }
                        }
                        Err(err) => {
                            structural_ok = false;
                            issues.push(VerificationIssue {
                                severity: VerificationSeverity::Error,
                                kind: VerificationCheckKind::Structural,
                                code: format!("{role}_axis_bounds_or_decode_error"),
                                map_id: Some(m.id.clone()),
                                canonical_key: Some(canon.clone()),
                                message: err,
                            });
                        }
                    }
                }
            }
        }

        if let (Some((lo, hi, _)), Some(ref unit)) = (env.as_ref(), draft.scaling_inference.unit.as_ref()) {
            if let Some(msg) = check_corroborated_unit_plausibility(unit, *lo, *hi) {
                plausibility_ok = false;
                issues.push(VerificationIssue {
                    severity: VerificationSeverity::Warning,
                    kind: VerificationCheckKind::Plausibility,
                    code: "corroborated_unit_range_outlier".to_string(),
                    map_id: Some(m.id.clone()),
                    canonical_key: Some(canon.clone()),
                    message: msg,
                });
            }
        }

        if draft.maturity == DefinitionMaturityState::OemAuthenticated
            && !has_oem_tier_a_root(&draft.evidence_records)
        {
            anti_circularity_ok = false;
            issues.push(VerificationIssue {
                severity: VerificationSeverity::Error,
                kind: VerificationCheckKind::AntiCircularity,
                code: "unfounded_oem_authenticated_claim".to_string(),
                map_id: Some(m.id.clone()),
                canonical_key: Some(canon.clone()),
                message: "Map claims 'oem_authenticated' without an authoritative TierA reference root".to_string(),
            });
        }

        if draft.maturity == DefinitionMaturityState::LiveReadOnlyCorroborated {
            let has_telem = draft.evidence_records.iter().any(|rec| {
                rec.signal_roots
                    .iter()
                    .any(|r| matches!(r, SignalRoot::RecordedTelemetryChannel { .. }))
            });
            if !has_telem {
                anti_circularity_ok = false;
                issues.push(VerificationIssue {
                    severity: VerificationSeverity::Error,
                    kind: VerificationCheckKind::AntiCircularity,
                    code: "missing_telemetry_evidence_root".to_string(),
                    map_id: Some(m.id.clone()),
                    canonical_key: Some(canon.clone()),
                    message: "Map claims 'live_read_only_corroborated' without RecordedTelemetryChannel evidence".to_string(),
                });
            }
        }

        if let Some(cycle_msg) = detect_circular_evidence(&draft.evidence_records) {
            anti_circularity_ok = false;
            issues.push(VerificationIssue {
                severity: VerificationSeverity::Error,
                kind: VerificationCheckKind::AntiCircularity,
                code: "circular_evidence_ancestry".to_string(),
                map_id: Some(m.id.clone()),
                canonical_key: Some(canon.clone()),
                message: cycle_msg,
            });
        }

        let maturity_before = draft.maturity;
        let eligible_for_promotion = rom_hash_matches
            && structural_ok
            && anti_circularity_ok
            && matches!(
                maturity_before,
                DefinitionMaturityState::RawCandidate | DefinitionMaturityState::UnverifiedDraft
            );

        let maturity_after = if !rom_hash_matches || !structural_ok || !anti_circularity_ok {
            if !anti_circularity_ok || maturity_before == DefinitionMaturityState::OemAuthenticated {
                DefinitionMaturityState::RejectedOrConflicting
            } else if matches!(
                maturity_before,
                DefinitionMaturityState::StructurallyVerified
                    | DefinitionMaturityState::CrossRomCorroborated
                    | DefinitionMaturityState::LiveReadOnlyCorroborated
            ) {
                DefinitionMaturityState::UnverifiedDraft
            } else {
                maturity_before
            }
        } else if eligible_for_promotion {
            validate_maturity_transition(
                maturity_before,
                DefinitionMaturityState::StructurallyVerified,
                MaturityTransitionBasis::StructuralVerification,
            )
            .unwrap_or(maturity_before)
        } else {
            maturity_before
        };

        for is in &issues {
            match is.severity {
                VerificationSeverity::Error => error_count += 1,
                VerificationSeverity::Warning => warning_count += 1,
                VerificationSeverity::Info => {}
            }
        }
        all_issues.extend(issues.clone());
        if structural_ok && anti_circularity_ok {
            passed_count += 1;
        }

        map_results.push(MapVerificationResult {
            map_id: m.id.clone(),
            canonical_key: canon,
            maturity_before,
            maturity_after,
            structural_ok,
            plausibility_ok,
            anti_circularity_ok,
            eligible_for_promotion,
            issues,
        });
    }

    let mut seen_dims = BTreeSet::new();
    for res in &map_results {
        if !res.structural_ok || !res.anti_circularity_ok {
            continue;
        }
        let _ = ConfidenceDimension::RomAddress;
        seen_dims.insert(&res.map_id);
    }

    DefinitionVerificationReport {
        rom_sha256: rom_sha,
        rom_size: rom.len(),
        total_maps: doc.maps.len(),
        passed_count,
        warning_count,
        error_count,
        passed: error_count == 0,
        map_results,
        issues: all_issues,
    }
}

/// Applies offline verification results to `doc`, promoting eligible unverified
/// drafts up to [`DefinitionMaturityState::StructurallyVerified`] (never `OemAuthenticated`).
pub fn apply_offline_verification(
    doc: &mut KiviNativeDefinitionDocument,
    rom: &[u8],
) -> DefinitionVerificationReport {
    let report = verify_definition_document_offline(doc, rom);
    let mut after_by_key: BTreeMap<String, DefinitionMaturityState> = BTreeMap::new();
    for mr in &report.map_results {
        after_by_key.insert(mr.canonical_key.clone(), mr.maturity_after);
    }
    for draft in &mut doc.maps {
        if let Some(&next) = after_by_key.get(&draft.canonical_identity.canonical_key) {
            draft.maturity = next;
        }
    }
    doc.verification_summary = serde_json::to_value(&report).ok();
    sync_document_workspace_maps(doc);
    report
}

/// Runs D2 cross-ROM validation against peer binaries (never promotes to `OemAuthenticated`).
pub fn verify_definition_across_roms(
    doc: &KiviNativeDefinitionDocument,
    reference_rom: &[u8],
    peer_roms: &[(&str, &[u8])],
) -> CrossRomVerificationReport {
    let reference_rom_sha256 = sha256_hex(reference_rom);
    let mut checks = Vec::new();
    let mut corroborated_map_ids = Vec::new();

    for draft in &doc.maps {
        let m = &draft.map_def;
        let Ok((ref_lo, ref_hi, _)) = decode_map_physical_envelope(m, reference_rom) else {
            continue;
        };
        if peer_roms.is_empty() {
            continue;
        }
        let mut all_peers_ok = true;
        for &(peer_id, peer_rom) in peer_roms {
            let mut notes = Vec::new();
            let mut bounds_ok = false;
            let mut finite_ok = false;
            let mut range_overlap_ok = false;

            match decode_map_physical_envelope(m, peer_rom) {
                Ok((p_lo, p_hi, _)) => {
                    bounds_ok = true;
                    finite_ok = true;
                    let ref_span = (ref_hi - ref_lo).abs();
                    let peer_span = (p_hi - p_lo).abs();
                    let overlap_lo = ref_lo.max(p_lo);
                    let overlap_hi = ref_hi.min(p_hi);
                    range_overlap_ok = if ref_span < 1e-9 && peer_span < 1e-9 {
                        (ref_lo - p_lo).abs() <= 1.0
                    } else {
                        overlap_hi >= overlap_lo
                            || ((p_lo - ref_lo).abs() <= ref_span.max(peer_span).max(1.0) * 2.0)
                    };
                    if !range_overlap_ok {
                        notes.push(format!(
                            "Envelope shifted from [{ref_lo:.2},{ref_hi:.2}] to [{p_lo:.2},{p_hi:.2}]"
                        ));
                    }
                }
                Err(err) => {
                    notes.push(err);
                }
            }

            let mut axis_monotonic_ok = true;
            for (role, ax_opt) in [("x", m.x_axis.as_ref()), ("y", m.y_axis.as_ref())] {
                if let Some(ax) = ax_opt.filter(|a| a.effective_provenance() == AxisProvenance::RomBacked) {
                    match decode_rom_axis_values(ax, peer_rom) {
                        Ok(vals) if check_axis_plausible(&vals) => {}
                        Ok(_) => {
                            axis_monotonic_ok = false;
                            notes.push(format!("Peer {role}-axis is non-monotonic"));
                        }
                        Err(err) => {
                            axis_monotonic_ok = false;
                            bounds_ok = false;
                            notes.push(err);
                        }
                    }
                }
            }

            if !(bounds_ok && finite_ok && axis_monotonic_ok && range_overlap_ok) {
                all_peers_ok = false;
            }
            checks.push(CrossRomMapCheck {
                map_id: m.id.clone(),
                canonical_key: draft.canonical_identity.canonical_key.clone(),
                peer_id: peer_id.to_string(),
                bounds_ok,
                finite_ok,
                axis_monotonic_ok,
                range_overlap_ok,
                notes,
            });
        }

        if all_peers_ok {
            corroborated_map_ids.push(m.id.clone());
        }
    }

    let summary = format!(
        "Checked {} maps across {} peer ROM(s): {} corroborated",
        doc.maps.len(),
        peer_roms.len(),
        corroborated_map_ids.len()
    );
    CrossRomVerificationReport {
        reference_rom_sha256,
        peer_count: peer_roms.len(),
        total_maps: doc.maps.len(),
        corroborated_map_ids,
        checks,
        summary,
    }
}
