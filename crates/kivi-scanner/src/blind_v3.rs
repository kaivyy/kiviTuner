//! ECU-guided Blind Auto V3 orchestrator.
//!
//! Combines `ecu_fingerprint`, `code_xref` CPU architecture/flash-base priors,
//! `blind_discover_v2`, distilled V3 classification rules (`user > bundled_v3 > starter`),
//! RPM/speed limiter heuristics, and SAE DTC table discovery.

use crate::blind_automap::{blind_v2_candidates_to_enriched_tables_with_context, BlindTable};
use crate::blind_v2::{
    blind_discover_v2_with_context,
    prefilter::{classify_rom_blocks_v2, coalesce_calibration_ranges},
    select_top_blind_v2_candidates, BlindV2Options,
};
use crate::code_xref::{analyze_code_xrefs, CodeXrefReport, CpuArch};
use crate::dtc_table_scan::{scan_dtc_tables, DtcTableCandidate};
use crate::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use crate::limiter_scan::{scan_limiters, DiscoveredLimiter};
use crate::map_classifier::{
    is_accepted_classification, reconciled_fingerprint_from_rom_with_reports,
    ClassifierIdentityContext, MapClassification, MapClassifierDb,
};
use crate::map_confirmation::{
    build_rule_mcu_index, evaluate_blind_table_confirmation_with_rule_index,
    record_confirmation_outcome, BlindTableConfirmationContext, MapConfirmationCounts,
    MapConfirmationReport,
};
use crate::mcu_arch::{detect_mcu_arch, McuArch};
use crate::mcu_verification::{
    assess_mcu_architecture, McuArchitectureAssessment, McuVerificationInput,
};
use crate::rom_memory_map::{analyze_code_xrefs_for_rom, analyze_rom_memory_map_from_stats_and_xref};
use crate::rule_distiller::{
    default_v3_db_ref, load_merged_v3_db_with_diagnostics, summarize_classifier_db,
    RulepackSummary,
};
use crate::confidence_provenance::EvidenceOrigin;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlindCandidateReviewDecision {
    Confirmed,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlindCandidateReviewRecord {
    pub key: String,
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub cell_bits: u8,
    pub little_endian: bool,
    pub is_signed: bool,
    pub is_float: bool,
    pub rom_sha256: String,
    pub decision: BlindCandidateReviewDecision,
    pub origin: EvidenceOrigin,
    pub reviewed_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Builds a canonical identity key for a Blind V3 candidate tied to its immutable baseline SHA-256.
#[allow(clippy::too_many_arguments)]
pub fn blind_candidate_identity_key(
    address: usize,
    rows: usize,
    cols: usize,
    cell_bits: u8,
    little_endian: bool,
    is_signed: bool,
    is_float: bool,
    rom_sha256: &str,
) -> String {
    let sign_tag = if is_float {
        "f"
    } else if is_signed {
        "i"
    } else {
        "u"
    };
    let endian_tag = if little_endian { "le" } else { "be" };
    format!(
        "0x{address:X}:{rows}x{cols}:{sign_tag}{cell_bits}:{endian_tag}:{}",
        rom_sha256.trim().to_ascii_lowercase()
    )
}

/// Validates a human candidate review record against ROM geometry and immutable baseline SHA-256.
pub fn validate_blind_review_record(
    rec: &BlindCandidateReviewRecord,
    rom_len: usize,
    expected_baseline_sha256: Option<&str>,
) -> Result<(), String> {
    if rec.rows == 0 || rec.cols == 0 {
        return Err("Review candidate dimensions must be positive".to_string());
    }
    if !matches!(rec.cell_bits, 8 | 16 | 32) {
        return Err(format!("Unsupported review candidate cell bit width: {}", rec.cell_bits));
    }
    let elem_bytes = usize::from(rec.cell_bits / 8);
    let span = rec
        .rows
        .checked_mul(rec.cols)
        .and_then(|cells| cells.checked_mul(elem_bytes))
        .ok_or_else(|| "Review candidate geometry byte span overflow".to_string())?;
    let end = rec
        .address
        .checked_add(span)
        .ok_or_else(|| "Review candidate address overflow".to_string())?;
    if rom_len > 0 && end > rom_len {
        return Err(format!(
            "Review candidate @ 0x{:X}..0x{:X} exceeds ROM size ({rom_len} bytes)",
            rec.address, end
        ));
    }
    let sha = rec.rom_sha256.trim().to_ascii_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Review candidate requires valid 64-char baseline ROM SHA-256".to_string());
    }
    if let Some(expected) = expected_baseline_sha256 {
        if sha != expected.trim().to_ascii_lowercase() {
            return Err("Review candidate baseline SHA-256 does not match active ROM baseline".to_string());
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindV3Priors {
    pub fingerprint: EcuFingerprint,
    pub arch: CpuArch,
    pub inferred_flash_base: u32,
    pub code_xref_count: usize,
    pub is_bike: bool,
    pub prefer_little_endian: bool,
    pub preferred_include_8bit: bool,
    pub preferred_include_32bit: bool,
    pub preferred_shapes: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlindV3ScanOptions {
    pub include_curves: bool,
    pub include_8bit: Option<bool>,
    pub include_32bit: Option<bool>,
    pub include_flat: bool,
    pub max_tables: Option<usize>,
    pub dtc_min_entries: usize,
    #[serde(default)]
    pub custom_rules_json: Option<String>,
}

/// Recommended default `max_tables` budget scaled to ROM binary size so 4-8 MiB
/// modern ECUs are not truncated at 250 tables while <=1.5 MiB ROMs stay compact.
pub fn recommended_blind_v3_max_tables(rom_len: usize) -> usize {
    if rom_len <= 1_572_864 {
        250
    } else if rom_len <= 3_145_728 {
        600
    } else if rom_len <= 6_291_456 {
        1200
    } else {
        2000
    }
}

impl BlindV3ScanOptions {
    /// Returns uncapped dynamic V3 scan options (`max_tables: None`) across all ROM sizes.
    pub fn default_for_rom_len(_rom_len: usize) -> Self {
        Self::default()
    }
}

impl Default for BlindV3ScanOptions {
    fn default() -> Self {
        Self {
            include_curves: true,
            include_8bit: None,
            include_32bit: None,
            include_flat: false,
            max_tables: None,
            dtc_min_entries: 10,
            custom_rules_json: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindV3Limiter {
    pub address: usize,
    pub raw_value: u32,
    pub converted_rpm: f64,
    pub limiter_type: String,
}

impl From<&DiscoveredLimiter> for BlindV3Limiter {
    fn from(lim: &DiscoveredLimiter) -> Self {
        Self {
            address: lim.address,
            raw_value: lim.raw_value,
            converted_rpm: lim.converted_rpm,
            limiter_type: lim.limiter_type.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindV3TableEntry {
    pub table: BlindTable,
    pub classification: Option<MapClassification>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmation: Option<MapConfirmationReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure_diagnostics: Option<crate::structural_diagnostics::BlindStructureDiagnostics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_identity: Option<crate::map_identity::CanonicalMapIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normalized_label: Option<crate::map_identity::NormalizedMapLabel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindAutoCoreReport {
    pub priors: BlindV3Priors,
    pub tables: Vec<BlindV3TableEntry>,
    pub classified_count: usize,
    pub limiters: Vec<BlindV3Limiter>,
    pub dtc_tables: Vec<DtcTableCandidate>,
    pub rulepack: RulepackSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcu_assessment: Option<McuArchitectureAssessment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmation_summary: Option<MapConfirmationCounts>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relationships: Vec<crate::map_identity::MapRelationshipRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate_summary: Option<crate::map_identity::DuplicateAnalysisSummary>,
}

fn family_contains_any(fp: &EcuFingerprint, needles: &[&str]) -> bool {
    if matches!(
        fp.identity_status,
        EcuIdentityStatus::Conflict | EcuIdentityStatus::Unknown
    ) {
        return false;
    }
    let mfg = fp.manufacturer.to_ascii_lowercase();
    let fam = fp.family.to_ascii_lowercase();
    needles.iter().any(|n| mfg.contains(n) || fam.contains(n))
}

fn preferred_shapes_for_family(
    fp: &EcuFingerprint,
    arch: CpuArch,
    is_bike: bool,
    rom_len: usize,
) -> Vec<(usize, usize)> {
    let mut shapes = Vec::new();
    let mut push_unique = |list: &[(usize, usize)]| {
        for &s in list {
            if !shapes.contains(&s) {
                shapes.push(s);
            }
        }
    };

    if is_bike && rom_len <= 131_072 && !family_contains_any(fp, &["bosch", "me7", "denso"]) {
        push_unique(&[(17, 12), (15, 12), (5, 8), (6, 10), (8, 10)]);
    }

    // Note: Do NOT inject large speculative square grids (e.g. 17x17 / 19x19) for M68k:
    // adjacent smaller calibration tables get swallowed in overlapping NMS deduplication.

    // Bosch/Siemens MPC5xx/C166/ME9 calibration blocks (not TriCore MED17/EDC17 where huge speculative grids hurt NMS).
    if !family_contains_any(fp, &["med17", "edc17", "mg1", "md1"])
        && (matches!(arch, CpuArch::PowerPcBookE | CpuArch::C166)
            || (rom_len <= 131_072
                && family_contains_any(fp, &["me9", "med9", "edc16", "motronic"])))
    {
        push_unique(&[
            (5, 8),
            (8, 5),
            (6, 10),
            (10, 6),
            (4, 10),
            (10, 4),
            (4, 12),
            (12, 4),
            (3, 8),
            (8, 3),
        ]);
    }

    // Classic small-EPROM automotive & KE-Jetronic calibration blocks.
    if rom_len <= 65_536 && !is_bike {
        push_unique(&[
            (5, 8),
            (8, 5),
            (6, 10),
            (10, 6),
            (4, 8),
            (8, 4),
            (8, 12),
            (12, 12),
            (16, 16),
        ]);
    }

    shapes
}

/// Derives hardware/endianness/shape priors from `ecu_fingerprint` and `code_xref`.
pub fn infer_blind_v3_priors(rom: &[u8]) -> BlindV3Priors {
    let xref = analyze_code_xrefs_for_rom(rom);
    infer_blind_v3_priors_with_xref(rom, &xref)
}

/// Variant reusing a precomputed [`CodeXrefReport`] to avoid redundant whole-ROM code scans.
pub fn infer_blind_v3_priors_with_xref(rom: &[u8], xref: &CodeXrefReport) -> BlindV3Priors {
    let mcu_arch = detect_mcu_arch(rom).arch;
    infer_blind_v3_priors_with_reports(rom, mcu_arch, xref)
}

fn infer_blind_v3_priors_with_reports(
    rom: &[u8],
    mcu_arch: McuArch,
    xref: &CodeXrefReport,
) -> BlindV3Priors {
    let fingerprint = reconciled_fingerprint_from_rom_with_reports(rom, mcu_arch, Some(xref));

    let is_bike = family_contains_any(
        &fingerprint,
        &["keihin", "honda", "suzuki", "yamaha", "kawasaki", "ducati"],
    ) || (rom.len() <= 131_072
        && !family_contains_any(&fingerprint, &["siemens", "bmw", "bosch", "delco"]));

    let prefer_little_endian = match xref.arch {
        CpuArch::Tricore | CpuArch::Rh850V850 | CpuArch::C166 | CpuArch::ArmCortex => true,
        CpuArch::PowerPcVle | CpuArch::PowerPcBookE | CpuArch::SuperH | CpuArch::M68k => false,
        CpuArch::None => !family_contains_any(&fingerprint, &["superh", "sh70", "keihin", "m68"]),
    };

    // 8-bit tables still appear in 512KB-2MB Honda, Bosch ME7/MED17, and GM ROMs,
    // so keep 8-bit enabled by default unless the caller explicitly disables it.
    let preferred_include_8bit = true;

    let preferred_include_32bit = rom.len() >= 262_144
        || matches!(
            xref.arch,
            CpuArch::Tricore
                | CpuArch::PowerPcVle
                | CpuArch::PowerPcBookE
                | CpuArch::Rh850V850
                | CpuArch::ArmCortex
        );

    let preferred_shapes = preferred_shapes_for_family(&fingerprint, xref.arch, is_bike, rom.len());

    BlindV3Priors {
        fingerprint,
        arch: xref.arch,
        inferred_flash_base: xref.inferred_flash_base,
        code_xref_count: xref.target_offsets.len(),
        is_bike,
        prefer_little_endian,
        preferred_include_8bit,
        preferred_include_32bit,
        preferred_shapes,
    }
}

/// Builds ECU-guided `BlindV2Options` for both full V3 orchestration and legacy V2 wrappers.
pub fn build_guided_blind_v2_options(
    rom: &[u8],
    include_curves: bool,
    include_8bit: Option<bool>,
    include_32bit: Option<bool>,
) -> (BlindV3Priors, BlindV2Options) {
    let priors = infer_blind_v3_priors(rom);
    let v2_opts = build_guided_v2_opts_from_priors(
        &priors,
        include_curves,
        include_8bit,
        include_32bit,
    );
    (priors, v2_opts)
}

fn build_guided_v2_opts_from_priors(
    priors: &BlindV3Priors,
    include_curves: bool,
    include_8bit: Option<bool>,
    include_32bit: Option<bool>,
) -> BlindV2Options {
    BlindV2Options {
        include_8bit: include_8bit.unwrap_or(priors.preferred_include_8bit),
        include_32bit: include_32bit.unwrap_or(priors.preferred_include_32bit),
        include_curves,
        include_prefiltered_2d: true,
        scan_both_16bit_endians: true,
        max_gap: 64,
        padding_offsets: vec![0, 2, 4],
        extra_shapes: priors.preferred_shapes.clone(),
    }
}

/// Runs Blind Auto V3 discovery with an explicit caller-supplied classifier database.
pub fn discover_blind_v3_with_db(
    rom: &[u8],
    opts: &BlindV3ScanOptions,
    db: &MapClassifierDb,
) -> BlindAutoCoreReport {
    let raw_stats = classify_rom_blocks_v2(rom, 512);
    let cal_ranges = coalesce_calibration_ranges(&raw_stats, rom.len());
    let xref_report = analyze_code_xrefs(rom, &cal_ranges);
    let mcu_report = detect_mcu_arch(rom);
    let priors = infer_blind_v3_priors_with_reports(rom, mcu_report.arch, &xref_report);
    let v2_opts = build_guided_v2_opts_from_priors(
        &priors,
        opts.include_curves,
        opts.include_8bit,
        opts.include_32bit,
    );
    let discovered =
        blind_discover_v2_with_context(rom, &v2_opts, Some(&cal_ranges), Some(&xref_report));
    let selected = select_top_blind_v2_candidates(discovered, opts.max_tables, opts.include_flat);
    let identity_context = ClassifierIdentityContext::from_parts_with_xref(
        Some(priors.fingerprint.clone()),
        mcu_report.arch,
        Some(rom.len()),
        None,
        Some(&xref_report),
    );
    let rom_sha = crate::confidence_provenance::sha256_hex(rom);
    let rom_memory_map =
        analyze_rom_memory_map_from_stats_and_xref(rom, &raw_stats, &[], &xref_report);
    let mcu_assessment = assess_mcu_architecture(McuVerificationInput {
        artifact: crate::confidence_provenance::OriginArtifact {
            artifact_id: format!("rom:{rom_sha}"),
            artifact_kind: crate::confidence_provenance::ArtifactKind::RomBinary,
            source_ref: "blind_v3_rom".to_string(),
            source_dataset_id: None,
            source_sha256: Some(rom_sha.clone()),
            normalized_content_sha256: Some(rom_sha.clone()),
            content_hash_available: true,
            observed_timestamp: None,
            timestamp_is_cryptographic_proof: false,
        },
        fingerprint: Some(&priors.fingerprint),
        mcu_report: &mcu_report,
        xref_report: Some(&xref_report),
        physical_inspection: None,
        extra_external_refs: &[],
    });
    let classified_tables = blind_v2_candidates_to_enriched_tables_with_context(
        rom,
        &selected,
        Some(db),
        Some(identity_context.clone()),
    );
    let mut candidate_spans: Vec<(usize, usize)> = classified_tables
        .iter()
        .map(|(t, _, diag)| {
            let eb = usize::from(t.cell_bits.max(8) / 8).max(1);
            let end = crate::structural_diagnostics::surface_bounding_end_offset(
                t.address,
                t.rows,
                t.cols,
                eb,
                diag.is_column_major,
                t.major_stride_bits,
                t.minor_stride_bits,
            );
            (t.address, end.saturating_sub(t.address))
        })
        .collect();
    candidate_spans.sort_unstable_by_key(|&(s, _)| s);
    let rule_mcu_index = build_rule_mcu_index(Some(db));
    let confirm_ctx = BlindTableConfirmationContext {
        rom_len: rom.len(),
        rom_sha256: &rom_sha,
        identity_context: &identity_context,
        mcu_assessment: &mcu_assessment,
        rom_memory_map: &rom_memory_map,
        xref_report: Some(&xref_report),
        classifier_db: Some(db),
        independent_candidate_spans: &candidate_spans,
        external_corroborators: &[],
        include_evidence_records: classified_tables.len() <= 256,
    };

    let mut classified_count = 0usize;
    let mut confirmation_summary = MapConfirmationCounts::default();
    let mut all_identities = Vec::with_capacity(classified_tables.len());
    let mut all_labels = Vec::with_capacity(classified_tables.len());
    let entries: Vec<BlindV3TableEntry> = classified_tables
        .into_iter()
        .map(|(table, classification, struct_diag)| {
            if classification
                .as_ref()
                .is_some_and(|c| is_accepted_classification(c) && c.category != "Unused & Flat")
            {
                classified_count += 1;
            }
            let (confirm_rep, _) = evaluate_blind_table_confirmation_with_rule_index(
                &table,
                classification.as_ref(),
                &confirm_ctx,
                Some(&struct_diag),
                Some(&rule_mcu_index),
            );
            record_confirmation_outcome(&mut confirmation_summary, confirm_rep.outcome);
            // Blind V3 `table.address` is already a raw ROM file offset (`0..rom.len()`),
            // not a CPU virtual address. Passing `inferred_flash_base` here would subtract
            // the base from file offsets >= base and collide unrelated tables.
            let canon_id = crate::map_identity::build_canonical_map_identity(
                rom,
                Some(&rom_sha),
                Some(&priors.fingerprint),
                None,
                None,
                &table,
                struct_diag.is_column_major,
                classification.as_ref(),
            );
            let norm_label = crate::map_identity::build_normalized_map_label(
                &canon_id,
                &table,
                classification.as_ref(),
                None,
            );
            all_identities.push(canon_id.clone());
            all_labels.push(norm_label.clone());
            BlindV3TableEntry {
                table,
                classification,
                confirmation: Some(confirm_rep),
                structure_diagnostics: Some(struct_diag),
                canonical_identity: Some(canon_id),
                normalized_label: Some(norm_label),
            }
        })
        .collect();
    let (relationships, duplicate_summary) =
        crate::map_identity::analyze_candidate_relationships(&all_identities, &all_labels);

    let limiters: Vec<BlindV3Limiter> = scan_limiters(rom, priors.is_bike)
        .iter()
        .map(BlindV3Limiter::from)
        .collect();
    let dtc_tables = scan_dtc_tables(rom, opts.dtc_min_entries.max(3));
    let rulepack = summarize_classifier_db(db);

    BlindAutoCoreReport {
        priors,
        tables: entries,
        classified_count,
        limiters,
        dtc_tables,
        rulepack,
        mcu_assessment: Some(mcu_assessment),
        confirmation_summary: Some(confirmation_summary),
        relationships,
        duplicate_summary: Some(duplicate_summary),
    }
}

/// Runs Blind Auto V3 discovery using the merged V3 rulepack (`custom > bundled_v3 > starter`).
pub fn discover_blind_v3(rom: &[u8], opts: &BlindV3ScanOptions) -> BlindAutoCoreReport {
    let custom_raw = opts
        .custom_rules_json
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if custom_raw.is_none() {
        return discover_blind_v3_with_db(rom, opts, default_v3_db_ref());
    }
    let (db, custom_err) = load_merged_v3_db_with_diagnostics(custom_raw);
    let mut rep = discover_blind_v3_with_db(rom, opts, &db);
    rep.rulepack.custom_rules_error = custom_err;
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_calibrated_rom() -> Vec<u8> {
        let mut rom = vec![0xFFu8; 0x8000];
        rom[0x40..0x4A].copy_from_slice(b"32990-TEST");
        for r in 0..12 {
            for c in 0..12 {
                let v = 900u16 + (r * 95 + c * 65) as u16;
                let off = 0x1000 + (r * 12 + c) * 2;
                rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
        for c in 0..12 {
            let rpm = 1000u16 + (c as u16) * 800;
            let off = 0x1000 - (12 - c) * 2;
            rom[off..off + 2].copy_from_slice(&rpm.to_le_bytes());
        }
        for (i, &code) in [0x0101u16, 0x0105, 0x0110, 0x0115, 0x0120, 0x0300]
            .iter()
            .enumerate()
        {
            rom[0x3000 + i * 2..0x3000 + i * 2 + 2].copy_from_slice(&code.to_be_bytes());
            rom[0x3040 + i] = if i % 2 == 0 { 1 } else { 0 };
        }
        rom
    }

    #[test]
    fn infers_motorcycle_priors_and_discovers_maps_with_dtc() {
        let rom = synthetic_calibrated_rom();
        let priors = infer_blind_v3_priors(&rom);
        assert!(priors.is_bike);
        assert!(priors.fingerprint.family.contains("Suzuki"));

        let report = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
        assert!(
            !report.tables.is_empty(),
            "expected discovered calibration tables"
        );
        assert!(
            !report.dtc_tables.is_empty(),
            "expected DTC table discovery"
        );
        assert!(report.rulepack.bundled_v3_rules >= 50);
    }

    #[test]
    fn infers_tricore_automotive_priors_from_markers() {
        let mut rom = vec![0xFFu8; 0x8_0000];
        rom[0x200..0x205].copy_from_slice(b"MED17");
        let priors = infer_blind_v3_priors(&rom);
        assert!(!priors.is_bike);
        assert!(priors.preferred_include_8bit);
        assert!(priors.preferred_include_32bit);
        assert!(priors.preferred_shapes.is_empty());
    }

    #[test]
    fn scales_recommended_max_tables_for_modern_roms() {
        assert_eq!(recommended_blind_v3_max_tables(512 * 1024), 250);
        assert_eq!(recommended_blind_v3_max_tables(2 * 1024 * 1024), 600);
        assert_eq!(recommended_blind_v3_max_tables(4 * 1024 * 1024), 1200);
        assert_eq!(recommended_blind_v3_max_tables(8 * 1024 * 1024), 2000);
    }

    #[test]
    fn default_v3_options_are_dynamically_uncapped_across_rom_sizes() {
        assert_eq!(BlindV3ScanOptions::default().max_tables, None);
        for &sz in &[128 * 1024, 512 * 1024, 2 * 1024 * 1024, 8 * 1024 * 1024] {
            assert_eq!(
                BlindV3ScanOptions::default_for_rom_len(sz).max_tables,
                None,
                "ROM size {sz} must default to uncapped dynamic discovery"
            );
        }
    }

    #[test]
    fn blind_review_identity_key_and_validation_enforce_bounds_and_baseline_hash() {
        let sha = "a".repeat(64);
        let key = blind_candidate_identity_key(0x1000, 12, 12, 16, true, false, false, &sha);
        assert_eq!(key, format!("0x1000:12x12:u16:le:{sha}"));

        let valid = BlindCandidateReviewRecord {
            key,
            address: 0x1000,
            rows: 12,
            cols: 12,
            cell_bits: 16,
            little_endian: true,
            is_signed: false,
            is_float: false,
            rom_sha256: sha.clone(),
            decision: BlindCandidateReviewDecision::Confirmed,
            origin: EvidenceOrigin::ManualReviewed,
            reviewed_at_ms: 12345,
            note: Some("Verified fueling map".to_string()),
        };
        assert!(validate_blind_review_record(&valid, 0x8000, Some(&sha)).is_ok());

        let foreign_sha = "b".repeat(64);
        assert!(validate_blind_review_record(&valid, 0x8000, Some(&foreign_sha)).is_err());
        assert!(validate_blind_review_record(&valid, 0x1000, Some(&sha)).is_err());
    }
}
