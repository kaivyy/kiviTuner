//! Tauri backend integration for Blind Auto V3:
//! ECU-guided auto-scan stream, TriCore RSA/TPROT + checksum correlation,
//! XDF 1.60/1.70 + `.ols` export, workspace hydration, and AppData custom rule training.

use super::{lock_or_err, read_bounded_file_bytes, write_file_atomic, AppState, MAX_FILE_READ_BYTES};
use kivi_checksum::oem::bosch_edc17::{analyze_tricore_blocks_and_signatures, blind_checksum_sweep};
use kivi_checksum::oem::registry::auto_detect_oem_checksums;
use kivi_checksum::oem::{ChecksumCoverage, OemChecksumReport, SweepMatch};
use kivi_defs::ecu_ini::parse_ecu_ini;
use kivi_defs::model::Definitions;
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom,
    parse_xdf_full_bytes,
};
use kivi_formats::ols_export::export_ols_project;
use kivi_formats::ols_project::{parse_ols, OlsHeader, OlsMetadata, OlsProject, OlsVersionImage};
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::a2l_export::{
    build_ols_snapshot_loss_report, export_draft_to_xdf, export_limited_a2l_draft,
};
use kivi_scanner::blind_v3::{
    blind_candidate_identity_key, discover_blind_v3, validate_blind_review_record,
    BlindAutoCoreReport, BlindCandidateReviewDecision, BlindCandidateReviewRecord,
    BlindV3ScanOptions,
};
use kivi_scanner::confidence_provenance::EvidenceOrigin;
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::definition_generator::{
    generate_definition_draft_from_blind_v3, sync_document_workspace_maps,
    validate_maturity_transition, DefinitionMaturityState, ExportLossReport,
    KiviNativeDefinitionDocument, MaturityTransitionBasis,
};
use kivi_scanner::definition_verifier::{
    apply_offline_verification, verify_definition_document_offline, DefinitionVerificationReport,
};
use kivi_scanner::map_confirmation::MapConfirmationOutcome;
use kivi_scanner::telemetry_corroboration::{
    corroborate_definition_with_recorded_telemetry, TelemetryCorroborationInput,
    TelemetryCorroborationReport,
};
use kivi_scanner::rule_distiller::{
    a2l_to_definitions, damos_to_definitions, default_v3_db_ref, distill_rules_from_definitions,
    kp_to_definitions, load_merged_v3_db_with_diagnostics, merge_classifier_dbs,
    summarize_classifier_db, DistillOptions, DistillReport, RulepackSummary,
};
use kivi_scanner::xdf_export::{blind_v3_to_definitions, BlindXdfExportChecksum};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

static CUSTOM_RULES_IO_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BlindV3ScanWorkspaceRequest {
    pub include_curves: Option<bool>,
    pub include_8bit: Option<bool>,
    pub include_32bit: Option<bool>,
    pub include_flat: Option<bool>,
    pub max_tables: Option<usize>,
    pub dtc_min_entries: Option<usize>,
    pub run_checksum_sweep: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecksumAdvisorySummary {
    pub oem_reports: Vec<OemChecksumReport>,
    pub sweep_matches: Vec<SweepMatch>,
    pub rsa_tprot_warning: bool,
    pub tprot_zones: Vec<String>,
    pub status_label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindAutoWorkspaceReport {
    pub rom_revision: u64,
    pub core: BlindAutoCoreReport,
    pub checksum_summary: ChecksumAdvisorySummary,
    pub is_stale: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlindExportFormat {
    Xdf,
    Ols,
    KiviJson,
    A2lDraft,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlindExportOutput {
    pub format: BlindExportFormat,
    pub filename_hint: String,
    pub text_payload: Option<String>,
    pub bytes: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loss_report: Option<ExportLossReport>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulepackSummaryDto {
    pub summary: RulepackSummary,
    pub custom_rules_path: Option<String>,
    pub custom_file_exists: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrainRulesPairInput {
    pub def_name: String,
    #[serde(default)]
    pub def_path: Option<String>,
    #[serde(default)]
    pub rom_path: Option<String>,
    #[serde(default)]
    pub def_text: Option<String>,
    #[serde(default)]
    pub def_bytes: Option<Vec<u8>>,
    #[serde(default)]
    pub rom_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrainRulesOutcome {
    pub distill_report: DistillReport,
    pub summary: RulepackSummaryDto,
}

pub(crate) fn app_custom_rules_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to locate app data directory: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "Failed to prepare app data directory '{}': {e}",
            dir.display()
        )
    })?;
    Ok(dir.join("kivi_custom_rules.json"))
}

pub(crate) fn load_custom_rules_json_at(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .filter(|s| !s.trim().is_empty())
}

pub fn build_checksum_advisory(rom: &[u8], run_sweep: bool) -> ChecksumAdvisorySummary {
    let oem_reports = auto_detect_oem_checksums(rom);
    let mut rsa_tprot_warning = oem_reports.iter().any(|r| {
        r.flasher_may_be_required
            || matches!(r.coverage, ChecksumCoverage::Partial)
            || r.notes
                .iter()
                .any(|n| n.contains("RSA") || n.contains("TPROT"))
    });
    let mut tprot_zones = Vec::new();
    if let Some(tricore) = analyze_tricore_blocks_and_signatures(rom) {
        if tricore.tprot_detected || !tricore.rsa_signature_zones.is_empty() {
            rsa_tprot_warning = true;
            if tricore.tprot_detected {
                tprot_zones.push("TPROT Tuning Protection Detected".to_string());
            }
            for (s, e, desc) in tricore.rsa_signature_zones.iter().take(6) {
                tprot_zones.push(format!("0x{s:X}..0x{e:X}: {desc}"));
            }
        }
    }

    let mut sweep_matches = if oem_reports.is_empty()
        && run_sweep
        && rom.len() >= 1024
        && rom.len() <= 2 * 1024 * 1024
    {
        blind_checksum_sweep(rom)
    } else {
        Vec::new()
    };
    sweep_matches.truncate(16);

    let status_label = if rsa_tprot_warning && oem_reports.is_empty() {
        "RSA / TPROT Guard Detected (Read-Only Block Zone Warning)".to_string()
    } else if !oem_reports.is_empty() {
        let names: Vec<&str> = oem_reports
            .iter()
            .map(|r| r.algorithm_name.as_str())
            .take(2)
            .collect();
        if rsa_tprot_warning {
            format!("{} (Partial / RSA-TPROT Guard)", names.join(" + "))
        } else {
            names.join(" + ")
        }
    } else if !sweep_matches.is_empty() {
        format!("Blind Sweep: {} candidate(s)", sweep_matches.len())
    } else {
        "No Verified OEM Checksum Match".to_string()
    };

    ChecksumAdvisorySummary {
        oem_reports,
        sweep_matches,
        rsa_tprot_warning,
        tprot_zones,
        status_label,
    }
}

fn build_v3_scan_options(
    req: &BlindV3ScanWorkspaceRequest,
    _rom_len: usize,
    custom_rules_json: Option<String>,
) -> BlindV3ScanOptions {
    BlindV3ScanOptions {
        include_curves: req.include_curves.unwrap_or(true),
        include_8bit: req.include_8bit,
        include_32bit: req.include_32bit,
        include_flat: req.include_flat.unwrap_or(false),
        max_tables: req.max_tables,
        dtc_min_entries: req.dtc_min_entries.unwrap_or(10),
        custom_rules_json,
    }
}

pub fn blind_v3_scan_rom_inner(
    rom: &[u8],
    req: &BlindV3ScanWorkspaceRequest,
    custom_rules_json: Option<String>,
    rom_revision: u64,
    is_stale: bool,
) -> Result<BlindAutoWorkspaceReport, String> {
    if rom.is_empty() {
        return Err("No ROM data to scan".to_string());
    }
    if rom.len() < 256 {
        return Err("ROM is too small to contain calibration tables".to_string());
    }
    if req.max_tables == Some(0) {
        return Err("max_tables must be at least 1 when provided".to_string());
    }

    let opts = build_v3_scan_options(req, rom.len(), custom_rules_json);
    let core = discover_blind_v3(rom, &opts);
    let checksum_summary = build_checksum_advisory(rom, req.run_checksum_sweep.unwrap_or(true));

    Ok(BlindAutoWorkspaceReport {
        rom_revision,
        core,
        checksum_summary,
        is_stale,
    })
}

fn oem_reports_to_xdf_checksums(reports: &[OemChecksumReport]) -> Vec<BlindXdfExportChecksum> {
    let mut out = Vec::new();
    for rep in reports {
        for blk in &rep.blocks {
            if !blk.correctable {
                continue;
            }
            let Some(store_address) = blk.store_offset else {
                continue;
            };
            if blk.end <= blk.start {
                continue;
            }
            let method = if rep.algorithm_id.contains("crc32") {
                "CRC32"
            } else if rep.algorithm_id.contains("ccitt") {
                "CRC16_CCITT"
            } else if rep.algorithm_id.contains("crc16") || rep.algorithm_id.contains("ms4") || rep.algorithm_id.contains("smg") || rep.algorithm_id.contains("ems2k") || rep.algorithm_id.contains("gs20") {
                "CRC16_ARC"
            } else {
                "SUM"
            };
            let id = rep.algorithm_id.as_str();
            let little_endian = !(id.contains("edc16")
                || id.contains("gm_")
                || id.contains("subaru_")
                || id.contains("mitsu_")
                || id.contains("transtron")
                || id.contains("rh850")
                || id.contains("dq381")
                || id.contains("motronic")
                || id == "saab_trionic5"
                || id == "bosch_me3x");
            out.push(BlindXdfExportChecksum {
                name: format!("{} - {}", rep.algorithm_name, blk.label),
                start_address: blk.start,
                end_address: blk.end,
                store_address,
                data_bits: blk.width_bits.clamp(8, 32),
                sum_bits: blk.width_bits.clamp(8, 32),
                little_endian,
                calculation_method: method.to_string(),
            });
        }
    }
    out
}

pub fn export_blind_v3_definition_with_reviews_inner(
    report: &BlindAutoWorkspaceReport,
    format: BlindExportFormat,
    title: Option<&str>,
    rom: &[u8],
    reviews: &[BlindCandidateReviewRecord],
) -> Result<BlindExportOutput, String> {
    let label = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("kiviTuner Blind V3 ({})", report.core.priors.fingerprint.family));

    let safe_stem: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();

    match format {
        BlindExportFormat::Xdf => {
            let checksums = oem_reports_to_xdf_checksums(&report.checksum_summary.oem_reports);
            let draft_doc = generate_definition_draft_from_blind_v3(
                &report.core,
                rom,
                reviews,
                Some(&label),
            );
            let (xml, loss_report) = export_draft_to_xdf(&draft_doc, &checksums);
            Ok(BlindExportOutput {
                format,
                filename_hint: format!("{safe_stem}.xdf"),
                text_payload: Some(xml),
                bytes: None,
                loss_report: Some(loss_report),
            })
        }
        BlindExportFormat::KiviJson => {
            let draft_doc = generate_definition_draft_from_blind_v3(
                &report.core,
                rom,
                reviews,
                Some(&label),
            );
            let json = serde_json::to_string_pretty(&draft_doc)
                .map_err(|e| format!("Failed to serialize .kivi.json draft: {e}"))?;
            let loss_report = ExportLossReport {
                target_format: "kivi_json".to_string(),
                exported_map_count: draft_doc.maps.len(),
                dropped_or_downgraded_count: 0,
                is_lossless: true,
                items: Vec::new(),
            };
            Ok(BlindExportOutput {
                format,
                filename_hint: format!("{safe_stem}.kivi.json"),
                text_payload: Some(json),
                bytes: None,
                loss_report: Some(loss_report),
            })
        }
        BlindExportFormat::A2lDraft => {
            let draft_doc = generate_definition_draft_from_blind_v3(
                &report.core,
                rom,
                reviews,
                Some(&label),
            );
            let (a2l, loss_report) = export_limited_a2l_draft(&draft_doc);
            Ok(BlindExportOutput {
                format,
                filename_hint: format!("{safe_stem}.a2l"),
                text_payload: Some(a2l),
                bytes: None,
                loss_report: Some(loss_report),
            })
        }
        BlindExportFormat::Ols => {
            if rom.is_empty() {
                return Err("No binary loaded for .ols snapshot export".to_string());
            }
            let draft_doc = generate_definition_draft_from_blind_v3(
                &report.core,
                rom,
                reviews,
                Some(&label),
            );
            let proj = OlsProject {
                header: OlsHeader {
                    magic: 0x0B,
                    format_version: 200,
                    declared_size: 0,
                },
                metadata: OlsMetadata {
                    make: report.core.priors.fingerprint.manufacturer.clone(),
                    model: label.clone(),
                    ecu_name: report.core.priors.fingerprint.family.clone(),
                    notes: format!(
                        "Blind Auto V3: {} maps, {} limiters, {} DTC tables",
                        report.core.tables.len(),
                        report.core.limiters.len(),
                        report.core.dtc_tables.len()
                    ),
                    ..Default::default()
                },
                versions: vec![OlsVersionImage {
                    index: 0,
                    name: "Blind V3 Snapshot".to_string(),
                    segments: Vec::new(),
                    base_address: report.core.priors.inferred_flash_base,
                    rom_data: rom.to_vec(),
                }],
                maps: Vec::new(),
                warnings: Vec::new(),
            };
            let bytes = export_ols_project(&proj)?;
            let loss_report = build_ols_snapshot_loss_report(&draft_doc);
            Ok(BlindExportOutput {
                format,
                filename_hint: format!("{safe_stem}.ols"),
                text_payload: None,
                bytes: Some(bytes),
                loss_report: Some(loss_report),
            })
        }
    }
}

pub fn export_blind_v3_definition_inner(
    report: &BlindAutoWorkspaceReport,
    format: BlindExportFormat,
    title: Option<&str>,
    rom: &[u8],
) -> Result<BlindExportOutput, String> {
    export_blind_v3_definition_with_reviews_inner(report, format, title, rom, &[])
}

pub fn load_blind_v3_into_workspace_inner(
    report: &BlindAutoWorkspaceReport,
    replace_existing: bool,
    state: &AppState,
) -> Result<usize, String> {
    if report.is_stale {
        return Err("Blind V3 report is marked stale; re-run scan before loading workspace".to_string());
    }
    let checksums = oem_reports_to_xdf_checksums(&report.checksum_summary.oem_reports);
    let mut defs = blind_v3_to_definitions(
        "Blind Auto V3 Project",
        &report.core.tables,
        &report.core.limiters,
        &report.core.dtc_tables,
        &checksums,
    );

    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let cur_rev = state.revisions().rom_revision;
    if cur_rev != report.rom_revision {
        return Err(format!(
            "ROM changed since Blind V3 scan (scan rev {}, current rev {}); re-run scan before loading workspace",
            report.rom_revision, cur_rev
        ));
    }
    let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    let mut maps_guard = lock_or_err(&state.maps, "maps")?;
    let mut xdf_defs_guard = lock_or_err(&state.xdf_definitions, "xdf_definitions")?;

    hydrate_definitions_axes_from_rom(&mut defs, mem.as_slice());
    let mut ws_maps = definitions_to_workspace_maps(&defs);
    hydrate_maps_axes_from_rom(&mut ws_maps, mem.as_slice());
    let rom_sha = mem.hashes().sha256.clone();
    let maps_sha = kivi_scanner::workspace_reconcile::compute_maps_content_sha256(&ws_maps);
    let meta = kivi_scanner::workspace_reconcile::ImportSourceMeta::new(
        format!("blind_v3:{}", &rom_sha[..12.min(rom_sha.len())]),
        "Blind Auto V3",
        "blind_v3",
        Some(maps_sha),
        false,
    );

    let added = if replace_existing {
        let reconciled = super::rom::reconcile_maps_with_source(
            Vec::new(),
            ws_maps,
            meta,
            Some(mem),
            kivi_scanner::workspace_reconcile::ReconcileMode::ReplaceAll,
        );
        let count = reconciled.maps.len();
        *maps_guard = reconciled.maps;
        *xdf_defs_guard = Some(defs);
        count
    } else {
        let reconciled = super::rom::reconcile_maps_with_source(
            maps_guard.clone(),
            ws_maps,
            meta,
            Some(mem),
            kivi_scanner::workspace_reconcile::ReconcileMode::Merge,
        );
        *maps_guard = reconciled.maps;
        if xdf_defs_guard.is_none() {
            *xdf_defs_guard = Some(defs);
        }
        reconciled.added_count
    };
    state.bump_maps();
    Ok(added)
}

fn validate_user_path(raw: &str, allowed_roots: Option<&[PathBuf]>) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Empty or invalid file path".to_string());
    }
    let candidate = Path::new(trimmed);
    for comp in candidate.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!("Blocked path traversal segment in '{trimmed}'"));
        }
    }
    let canon = std::fs::canonicalize(candidate)
        .map_err(|e| format!("Failed to resolve path '{trimmed}': {e}"))?;
    if !canon.is_file() {
        return Err(format!("Path '{trimmed}' is not a regular file"));
    }
    if let Some(roots) = allowed_roots {
        let ok = roots.iter().any(|r| {
            std::fs::canonicalize(r)
                .map(|cr| canon.starts_with(cr))
                .unwrap_or(false)
        });
        if !ok {
            return Err(format!("Blocked path traversal outside allowed directories: '{trimmed}'"));
        }
    }
    Ok(canon)
}

fn parse_training_pair(
    pair: &TrainRulesPairInput,
    allowed_roots: Option<&[PathBuf]>,
    fallback_rom: Option<&[u8]>,
) -> Result<(Definitions, Option<Vec<u8>>), String> {
    let rom = if let Some(ref b) = pair.rom_bytes {
        Some(b.clone())
    } else if let Some(ref rp) = pair.rom_path {
        let p = validate_user_path(rp, allowed_roots)?;
        Some(read_bounded_file_bytes(&p.to_string_lossy(), MAX_FILE_READ_BYTES)?)
    } else {
        fallback_rom.map(|b| b.to_vec())
    };

    let def_bytes = if let Some(ref b) = pair.def_bytes {
        b.clone()
    } else if let Some(ref txt) = pair.def_text {
        txt.as_bytes().to_vec()
    } else if let Some(ref dp) = pair.def_path {
        let p = validate_user_path(dp, allowed_roots)?;
        read_bounded_file_bytes(&p.to_string_lossy(), MAX_FILE_READ_BYTES)?
    } else {
        return Err(format!("Definition input '{}' has no bytes, text, or path", pair.def_name));
    };

    let ext = Path::new(&pair.def_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    let defs = match ext.as_str() {
        "xdf" => parse_xdf_full_bytes(&def_bytes).map_err(|e| format!("{}: {e}", pair.def_name))?,
        "a2l" => {
            let doc = parse_a2l(&String::from_utf8_lossy(&def_bytes))
                .map_err(|e| format!("{}: {e}", pair.def_name))?;
            a2l_to_definitions(&doc, rom.as_ref().map(|v| v.len()))
        }
        "dam" | "damos" => {
            let doc = parse_damos(&String::from_utf8_lossy(&def_bytes))
                .map_err(|e| format!("{}: {e}", pair.def_name))?;
            damos_to_definitions(&doc, None)
        }
        "kp" => kp_to_definitions(&def_bytes).map_err(|e| format!("{}: {e}", pair.def_name))?,
        "ini" => parse_ecu_ini(&String::from_utf8_lossy(&def_bytes), &[]).to_definitions(),
        "ols" => {
            let proj = parse_ols(&def_bytes).map_err(|e| format!("{}: {e}", pair.def_name))?;
            super::formats::ols_project_to_definitions(&proj)
        }
        _ => parse_xdf_full_bytes(&def_bytes).map_err(|e| format!("{}: {e}", pair.def_name))?,
    };

    Ok((defs, rom))
}

pub fn summarize_rulepack_at(custom_path: Option<&Path>) -> RulepackSummaryDto {
    let (mut summary, custom_err) = match custom_path.filter(|p| p.is_file()) {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(raw) if raw.trim().is_empty() => (
                summarize_classifier_db(default_v3_db_ref()),
                Some(format!(
                    "Ignored empty custom rulepack file '{}'",
                    path.display()
                )),
            ),
            Ok(raw) => {
                let (db, err) = load_merged_v3_db_with_diagnostics(Some(&raw));
                (summarize_classifier_db(&db), err)
            }
            Err(e) => (
                summarize_classifier_db(default_v3_db_ref()),
                Some(format!(
                    "Failed to read custom rulepack file '{}': {e}",
                    path.display()
                )),
            ),
        },
        None => (summarize_classifier_db(default_v3_db_ref()), None),
    };
    summary.custom_rules_error = custom_err;
    RulepackSummaryDto {
        summary,
        custom_rules_path: custom_path.map(|p| p.to_string_lossy().into_owned()),
        custom_file_exists: custom_path.is_some_and(|p| p.is_file()),
    }
}

pub fn train_blind_rules_from_defs_with_fallback_inner(
    pairs: &[TrainRulesPairInput],
    custom_path: &Path,
    allowed_roots: Option<&[PathBuf]>,
    merge_existing: bool,
    fallback_rom: Option<&[u8]>,
) -> Result<TrainRulesOutcome, String> {
    if pairs.is_empty() {
        return Err("Provide at least one definition file to distill custom rules".to_string());
    }

    let mut parsed_pairs = Vec::with_capacity(pairs.len());
    for pair in pairs {
        parsed_pairs.push(parse_training_pair(pair, allowed_roots, fallback_rom)?);
    }
    let borrowed: Vec<(&Definitions, Option<&[u8]>)> = parsed_pairs
        .iter()
        .map(|(d, r)| (d, r.as_deref()))
        .collect();

    let opts = DistillOptions {
        group_name: "Custom Distilled Rules".to_string(),
        min_support: 1,
        base_priority: 230,
        include_curves: true,
        include_generic_cross_family: false,
        max_rules_per_group: Some(64),
    };
    let (new_db, distill_report) = distill_rules_from_definitions(&borrowed, &opts);

    let _rules_guard = lock_or_err(&CUSTOM_RULES_IO_LOCK, "custom_rules")?;
    let combined_custom = if merge_existing {
        if let Some(prev_json) = load_custom_rules_json_at(custom_path) {
            let prev_db = kivi_scanner::map_classifier::MapClassifierDb::from_json_str(&prev_json)
                .map_err(|e| format!("Existing custom rulepack is corrupted; clear or fix before merging: {e}"))?;
            let prev_val = kivi_scanner::map_classifier::validate_classifier_db(&prev_db);
            if !prev_val.is_valid {
                return Err(format!(
                    "Existing custom rulepack is invalid (duplicates: {:?}); clear or fix before merging",
                    prev_val.duplicate_rule_ids
                ));
            }
            merge_classifier_dbs(&prev_db, None, Some(&new_db))
        } else {
            new_db
        }
    } else {
        new_db
    };

    let validation = kivi_scanner::map_classifier::validate_classifier_db(&combined_custom);
    if !validation.is_valid {
        let details: Vec<String> = validation
            .issues
            .iter()
            .take(5)
            .map(|issue| {
                let scope = match issue.rule_id.as_deref() {
                    Some(id) => format!("{}/{}", issue.group_name, id),
                    None => issue.group_name.clone(),
                };
                format!("{scope}: {}", issue.message)
            })
            .collect();
        return Err(format!(
            "Custom distilled rulepack failed validation (duplicates: {:?}): {}",
            validation.duplicate_rule_ids,
            details.join("; ")
        ));
    }

    let json = serde_json::to_string_pretty(&combined_custom)
        .map_err(|e| format!("Failed to serialize custom rules: {e}"))?;
    write_file_atomic(&custom_path.to_string_lossy(), json.as_bytes())?;

    Ok(TrainRulesOutcome {
        distill_report,
        summary: summarize_rulepack_at(Some(custom_path)),
    })
}

pub fn train_blind_rules_from_defs_inner(
    pairs: &[TrainRulesPairInput],
    custom_path: &Path,
    allowed_roots: Option<&[PathBuf]>,
    merge_existing: bool,
) -> Result<TrainRulesOutcome, String> {
    train_blind_rules_from_defs_with_fallback_inner(
        pairs,
        custom_path,
        allowed_roots,
        merge_existing,
        None,
    )
}

#[tauri::command]
pub fn cancel_blind_v3_scan_cmd(state: State<'_, AppState>) -> u64 {
    state.cancel_active_scans()
}

#[tauri::command]
pub async fn blind_v3_scan_workspace_stream(
    req: BlindV3ScanWorkspaceRequest,
    on_progress: tauri::ipc::Channel<super::ScanProgressEvent>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<BlindAutoWorkspaceReport, String> {
    let (snapshot, start_rev) = state.shared_rom_snapshot()?;
    let scan_gen = state.begin_scan_generation();
    if snapshot.len() < 256 {
        return Err("ROM is too small to contain calibration tables".to_string());
    }
    if req.max_tables == Some(0) {
        return Err("max_tables must be at least 1 when provided".to_string());
    }

    let custom_json = {
        let _rules_guard = lock_or_err(&CUSTOM_RULES_IO_LOCK, "custom_rules")?;
        app_custom_rules_path(&app)
            .ok()
            .as_deref()
            .and_then(load_custom_rules_json_at)
    };
    let _ = on_progress.send(super::ScanProgressEvent {
        stage: "priors".to_string(),
        percent: 15,
        message: format!("Identifying ECU architecture & discovering tables ({} bytes)", snapshot.len()),
    });
    let progress = on_progress.clone();
    let app_for_worker = app.clone();
    let pool = std::sync::Arc::clone(&state.analysis_pool);
    let scan_seq_ref = std::sync::Arc::clone(&state.scan_generation);

    let worker_res = pool
        .run_latest(&scan_seq_ref, scan_gen, None, move || {
            let opts = build_v3_scan_options(&req, snapshot.len(), custom_json);
            let mut core = discover_blind_v3(&snapshot, &opts);
            for entry in &mut core.tables {
                entry.table.matrix.clear();
                entry.table.matrix.shrink_to_fit();
            }
            let live_state = app_for_worker.state::<AppState>();
            let still_current = live_state.current_scan_generation() == scan_gen
                && live_state.revisions().rom_revision == start_rev;
            if still_current {
                let _ = progress.send(super::ScanProgressEvent {
                    stage: "checksums".to_string(),
                    percent: 82,
                    message: format!(
                        "Correlating checksums & TPROT guards ({} tables found)",
                        core.tables.len()
                    ),
                });
            }
            let checksum_summary =
                build_checksum_advisory(&snapshot, req.run_checksum_sweep.unwrap_or(true));
            drop(snapshot);
            BlindAutoWorkspaceReport {
                rom_revision: start_rev,
                core,
                checksum_summary,
                is_stale: !still_current,
            }
        })
        .await?;
    crate::procwatch::maybe_trim_allocator_heap(2_000);

    let mut report = match worker_res {
        Some(r) => r,
        None => {
            let _ = on_progress.send(super::ScanProgressEvent {
                stage: "stale".to_string(),
                percent: 100,
                message: format!("Blind V3 scan superseded before starting (rev {start_rev})"),
            });
            return Err("Blind V3 scan superseded before starting".to_string());
        }
    };

    let is_stale = report.is_stale
        || state.revisions().rom_revision != start_rev
        || state.current_scan_generation() != scan_gen;
    report.is_stale = is_stale;
    let _ = on_progress.send(super::ScanProgressEvent {
        stage: if is_stale { "stale" } else { "complete" }.to_string(),
        percent: 100,
        message: if is_stale {
            format!("Scan superseded or ROM changed during V3 scan (revision {start_rev})")
        } else {
            format!(
                "Blind V3 complete: {} maps ({} classified), {} limiters, {} DTC",
                report.core.tables.len(),
                report.core.classified_count,
                report.core.limiters.len(),
                report.core.dtc_tables.len()
            )
        },
    });
    Ok(report)
}

#[tauri::command]
pub fn export_blind_v3_definition_cmd(
    report: BlindAutoWorkspaceReport,
    format: BlindExportFormat,
    title: Option<String>,
    state: State<'_, AppState>,
) -> Result<BlindExportOutput, String> {
    if report.is_stale {
        return Err("Blind V3 report is marked stale; re-run scan before exporting".to_string());
    }
    match format {
        BlindExportFormat::Xdf | BlindExportFormat::KiviJson | BlindExportFormat::A2lDraft => {
            let g = lock_or_err(&state.memory, "memory")?;
            let reviews_guard = lock_or_err(&state.blind_reviews, "blind_reviews")?;
            if state.revisions().rom_revision != report.rom_revision {
                return Err(format!(
                    "ROM changed since Blind V3 scan (scan rev {}, current rev {}); re-run scan before exporting",
                    report.rom_revision,
                    state.revisions().rom_revision
                ));
            }
            let rom_slice = g.as_ref().map(|m| m.as_slice()).unwrap_or(&[]);
            export_blind_v3_definition_with_reviews_inner(
                &report,
                format,
                title.as_deref(),
                rom_slice,
                &reviews_guard,
            )
        }
        BlindExportFormat::Ols => {
            let g = lock_or_err(&state.memory, "memory")?;
            let reviews_guard = lock_or_err(&state.blind_reviews, "blind_reviews")?;
            let cur_rev = state.revisions().rom_revision;
            if cur_rev != report.rom_revision {
                return Err(format!(
                    "ROM changed since Blind V3 scan (scan rev {}, current rev {}); re-run scan before exporting .ols",
                    report.rom_revision, cur_rev
                ));
            }
            let mem = g.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
            export_blind_v3_definition_with_reviews_inner(
                &report,
                format,
                title.as_deref(),
                mem.as_slice(),
                &reviews_guard,
            )
        }
    }
}

#[tauri::command]
pub fn load_blind_v3_into_workspace_cmd(
    report: BlindAutoWorkspaceReport,
    replace_existing: Option<bool>,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    load_blind_v3_into_workspace_inner(&report, replace_existing.unwrap_or(true), &state)
}

#[tauri::command]
pub fn train_blind_rules_from_defs_cmd(
    pairs: Vec<TrainRulesPairInput>,
    merge_existing: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TrainRulesOutcome, String> {
    let path = app_custom_rules_path(&app)?;
    let needs_fallback = pairs
        .iter()
        .any(|p| p.rom_bytes.is_none() && p.rom_path.is_none());
    let fallback_snap = if needs_fallback {
        state.shared_rom_snapshot().ok().map(|(bytes, _)| bytes)
    } else {
        None
    };
    train_blind_rules_from_defs_with_fallback_inner(
        &pairs,
        &path,
        None,
        merge_existing.unwrap_or(true),
        fallback_snap.as_deref(),
    )
}

#[tauri::command]
pub fn get_blind_rulepack_summary_cmd(app: AppHandle) -> Result<RulepackSummaryDto, String> {
    let _rules_guard = lock_or_err(&CUSTOM_RULES_IO_LOCK, "custom_rules")?;
    let path = app_custom_rules_path(&app)?;
    Ok(summarize_rulepack_at(Some(&path)))
}

#[tauri::command]
pub fn clear_custom_blind_rules_cmd(app: AppHandle) -> Result<RulepackSummaryDto, String> {
    let _rules_guard = lock_or_err(&CUSTOM_RULES_IO_LOCK, "custom_rules")?;
    let path = app_custom_rules_path(&app)?;
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Failed to remove custom rulepack: {e}")),
    }
    Ok(summarize_rulepack_at(Some(&path)))
}

#[derive(Debug, Clone, Deserialize)]
pub struct SetBlindCandidateReviewInput {
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub cell_bits: u8,
    pub little_endian: bool,
    pub is_signed: bool,
    pub is_float: bool,
    pub decision: Option<BlindCandidateReviewDecision>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub expected_rom_sha256: Option<String>,
}

/// Persists or clears a manual Blind V3 candidate confirmation/rejection against the active ROM baseline.
///
/// Never mutates active ROM bytes. Returns the full updated review list for the active document.
pub fn set_blind_candidate_review_status_inner(
    input: &SetBlindCandidateReviewInput,
    state: &AppState,
) -> Result<Vec<BlindCandidateReviewRecord>, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    let mut reviews_guard = lock_or_err(&state.blind_reviews, "blind_reviews")?;

    let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    let baseline_sha = orig_guard
        .as_ref()
        .unwrap_or(mem)
        .hashes()
        .sha256
        .clone();
    let current_sha = mem.hashes().sha256.clone();

    if let Some(ref expected) = input.expected_rom_sha256 {
        let norm = expected.trim().to_ascii_lowercase();
        if !norm.is_empty() && norm != baseline_sha && norm != current_sha {
            return Err(
                "Active ROM changed since scan; re-run Blind V3 scan before recording review"
                    .to_string(),
            );
        }
    }

    let key = blind_candidate_identity_key(
        input.address,
        input.rows,
        input.cols,
        input.cell_bits,
        input.little_endian,
        input.is_signed,
        input.is_float,
        &baseline_sha,
    );

    match input.decision {
        Some(decision) => {
            let trimmed_note = input
                .note
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(512).collect::<String>());
            let rec = BlindCandidateReviewRecord {
                key: key.clone(),
                address: input.address,
                rows: input.rows,
                cols: input.cols,
                cell_bits: input.cell_bits,
                little_endian: input.little_endian,
                is_signed: input.is_signed,
                is_float: input.is_float,
                rom_sha256: baseline_sha.clone(),
                decision,
                origin: EvidenceOrigin::ManualReviewed,
                reviewed_at_ms: super::window_io::now_epoch_ms(),
                note: trimmed_note,
            };
            validate_blind_review_record(&rec, mem.len(), Some(&baseline_sha))?;
            if let Some(existing) = reviews_guard.iter_mut().find(|r| r.key == key) {
                *existing = rec;
            } else {
                if reviews_guard.len() >= 4096 {
                    reviews_guard.remove(0);
                }
                reviews_guard.push(rec);
            }
        }
        None => {
            reviews_guard.retain(|r| r.key != key);
        }
    }

    if let Ok(mut draft_guard) = lock_or_err(
        &state.generated_definition_draft,
        "generated_definition_draft",
    ) {
        if let Some(ref mut doc) = *draft_guard {
            if let Some(rev) = reviews_guard.iter().find(|r| r.key == key) {
                for draft in doc.maps.iter_mut() {
                    if draft.map_def.address == input.address
                        && draft.map_def.rows == input.rows
                        && draft.map_def.cols == input.cols
                    {
                        draft.user_notes = rev.note.clone();
                        match rev.decision {
                            BlindCandidateReviewDecision::Confirmed => {
                                draft.user_edited = true;
                                draft.maturity = validate_maturity_transition(
                                    draft.maturity,
                                    DefinitionMaturityState::UserReviewedDraft,
                                    MaturityTransitionBasis::ManualUserReview,
                                )
                                .unwrap_or(DefinitionMaturityState::UserReviewedDraft);
                            }
                            BlindCandidateReviewDecision::Rejected => {
                                draft.maturity = DefinitionMaturityState::RejectedOrConflicting;
                            }
                        }
                    }
                }
            } else {
                for draft in doc.maps.iter_mut() {
                    if draft.map_def.address == input.address
                        && draft.map_def.rows == input.rows
                        && draft.map_def.cols == input.cols
                    {
                        draft.user_notes = None;
                    }
                }
            }
            sync_document_workspace_maps(doc);
        }
    }

    state.bump_maps();
    Ok(reviews_guard.clone())
}

pub fn get_blind_candidate_reviews_inner(
    state: &AppState,
) -> Result<Vec<BlindCandidateReviewRecord>, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    let reviews_guard = lock_or_err(&state.blind_reviews, "blind_reviews")?;
    let Some(ref mem) = *mem_guard else {
        return Ok(Vec::new());
    };
    let baseline_sha = orig_guard.as_ref().unwrap_or(mem).hashes().sha256.clone();
    Ok(reviews_guard
        .iter()
        .filter(|r| validate_blind_review_record(r, mem.len(), Some(&baseline_sha)).is_ok())
        .cloned()
        .collect())
}

#[tauri::command]
pub fn set_blind_candidate_review_status(
    input: SetBlindCandidateReviewInput,
    state: State<'_, AppState>,
) -> Result<Vec<BlindCandidateReviewRecord>, String> {
    set_blind_candidate_review_status_inner(&input, &state)
}

#[tauri::command]
pub fn get_blind_candidate_reviews_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<BlindCandidateReviewRecord>, String> {
    get_blind_candidate_reviews_inner(&state)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefinitionDraftVerificationOutcome {
    pub draft: KiviNativeDefinitionDocument,
    pub report: DefinitionVerificationReport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryCorroborationOutcome {
    pub draft: KiviNativeDefinitionDocument,
    pub report: TelemetryCorroborationReport,
}

/// Generates an editable schema v2 definition draft from a Blind V3 report and persists it on `AppState`.
pub fn generate_blind_definition_draft_inner(
    report: &BlindAutoWorkspaceReport,
    title: Option<&str>,
    state: &AppState,
) -> Result<KiviNativeDefinitionDocument, String> {
    if report.is_stale {
        return Err("Blind V3 report is marked stale; re-run scan before generating draft".to_string());
    }
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let orig_guard = lock_or_err(&state.original_memory, "original_memory")?;
    let reviews_guard = lock_or_err(&state.blind_reviews, "blind_reviews")?;
    let mut draft_guard =
        lock_or_err(&state.generated_definition_draft, "generated_definition_draft")?;

    let cur_rev = state.revisions().rom_revision;
    if cur_rev != report.rom_revision {
        return Err(format!(
            "ROM changed since Blind V3 scan (scan rev {}, current rev {}); re-run scan before generating draft",
            report.rom_revision, cur_rev
        ));
    }
    let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    let baseline_sha = orig_guard.as_ref().unwrap_or(mem).hashes().sha256.clone();

    let mut doc = generate_definition_draft_from_blind_v3(
        &report.core,
        mem.as_slice(),
        &reviews_guard,
        title,
    );

    // Reconcile baseline-keyed manual reviews even after in-session ROM byte edits.
    if baseline_sha != doc.rom_sha256 {
        for (draft, entry) in doc.maps.iter_mut().zip(report.core.tables.iter()) {
            let t = &entry.table;
            let key = blind_candidate_identity_key(
                t.address,
                t.rows,
                t.cols,
                (t.cell_bits.min(32)) as u8,
                t.little_endian,
                t.is_signed,
                t.is_float,
                &baseline_sha,
            );
            if let Some(rev) = reviews_guard.iter().find(|r| r.key == key) {
                draft.user_notes = rev.note.clone();
                let structural_contradiction = entry.confirmation.as_ref().is_some_and(|c| {
                    !c.layer2_structural_gate_ok || c.outcome == MapConfirmationOutcome::Contradicted
                });
                if !structural_contradiction && !draft.semantic_hypothesis.has_conflict {
                    match rev.decision {
                        BlindCandidateReviewDecision::Confirmed => {
                            draft.user_edited = true;
                            draft.maturity = validate_maturity_transition(
                                draft.maturity,
                                DefinitionMaturityState::UserReviewedDraft,
                                MaturityTransitionBasis::ManualUserReview,
                            )
                            .unwrap_or(DefinitionMaturityState::UserReviewedDraft);
                        }
                        BlindCandidateReviewDecision::Rejected => {
                            draft.maturity = DefinitionMaturityState::RejectedOrConflicting;
                        }
                    }
                }
            }
        }
    }
    sync_document_workspace_maps(&mut doc);
    *draft_guard = Some(doc.clone());
    Ok(doc)
}

/// Runs D1/D3/D4 offline verification on the provided or active generated definition draft.
pub fn verify_definition_draft_inner(
    draft: Option<KiviNativeDefinitionDocument>,
    apply_updates: bool,
    state: &AppState,
) -> Result<DefinitionDraftVerificationOutcome, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut draft_guard =
        lock_or_err(&state.generated_definition_draft, "generated_definition_draft")?;
    let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;

    let mut doc = match draft {
        Some(mut d) => {
            sync_document_workspace_maps(&mut d);
            d
        }
        None => draft_guard
            .clone()
            .ok_or_else(|| "No generated definition draft in workspace".to_string())?,
    };

    let report = if apply_updates {
        let rep = apply_offline_verification(&mut doc, mem.as_slice());
        *draft_guard = Some(doc.clone());
        rep
    } else {
        verify_definition_document_offline(&doc, mem.as_slice())
    };
    Ok(DefinitionDraftVerificationOutcome { draft: doc, report })
}

/// Corroborates a generated definition draft strictly read-only from recorded telemetry logs.
pub fn corroborate_definition_telemetry_inner(
    inputs: &[TelemetryCorroborationInput],
    draft: Option<KiviNativeDefinitionDocument>,
    state: &AppState,
) -> Result<TelemetryCorroborationOutcome, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let mut draft_guard =
        lock_or_err(&state.generated_definition_draft, "generated_definition_draft")?;
    let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;

    let mut doc = match draft {
        Some(mut d) => {
            sync_document_workspace_maps(&mut d);
            d
        }
        None => draft_guard
            .clone()
            .ok_or_else(|| "No generated definition draft in workspace".to_string())?,
    };

    let report = corroborate_definition_with_recorded_telemetry(&mut doc, mem.as_slice(), inputs);
    *draft_guard = Some(doc.clone());
    Ok(TelemetryCorroborationOutcome { draft: doc, report })
}

/// Exports the active or supplied [`KiviNativeDefinitionDocument`] with explicit [`ExportLossReport`].
pub fn export_definition_draft_inner(
    format: BlindExportFormat,
    title: Option<&str>,
    draft: Option<KiviNativeDefinitionDocument>,
    state: &AppState,
) -> Result<BlindExportOutput, String> {
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let draft_guard =
        lock_or_err(&state.generated_definition_draft, "generated_definition_draft")?;

    let mut doc = match draft {
        Some(d) => d,
        None => draft_guard
            .clone()
            .ok_or_else(|| "No generated definition draft available to export".to_string())?,
    };
    if let Some(t) = title.map(str::trim).filter(|s| !s.is_empty()) {
        doc.title = t.to_string();
    }
    sync_document_workspace_maps(&mut doc);

    let safe_stem: String = doc
        .title
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();

    match format {
        BlindExportFormat::KiviJson => {
            let json = serde_json::to_string_pretty(&doc)
                .map_err(|e| format!("Failed to serialize .kivi.json draft: {e}"))?;
            let loss_report = ExportLossReport {
                target_format: "kivi_json".to_string(),
                exported_map_count: doc.maps.len(),
                dropped_or_downgraded_count: 0,
                is_lossless: true,
                items: Vec::new(),
            };
            Ok(BlindExportOutput {
                format,
                filename_hint: format!("{safe_stem}.kivi.json"),
                text_payload: Some(json),
                bytes: None,
                loss_report: Some(loss_report),
            })
        }
        BlindExportFormat::A2lDraft => {
            let (a2l, loss_report) = export_limited_a2l_draft(&doc);
            Ok(BlindExportOutput {
                format,
                filename_hint: format!("{safe_stem}.a2l"),
                text_payload: Some(a2l),
                bytes: None,
                loss_report: Some(loss_report),
            })
        }
        BlindExportFormat::Xdf => {
            let checksums = mem_guard
                .as_ref()
                .map(|mem| {
                    let adv = build_checksum_advisory(mem.as_slice(), false);
                    oem_reports_to_xdf_checksums(&adv.oem_reports)
                })
                .unwrap_or_default();
            let (xml, loss_report) = export_draft_to_xdf(&doc, &checksums);
            Ok(BlindExportOutput {
                format,
                filename_hint: format!("{safe_stem}.xdf"),
                text_payload: Some(xml),
                bytes: None,
                loss_report: Some(loss_report),
            })
        }
        BlindExportFormat::Ols => {
            let mem = mem_guard
                .as_ref()
                .ok_or_else(|| "No binary loaded for .ols snapshot export".to_string())?;
            let proj = OlsProject {
                header: OlsHeader {
                    magic: 0x0B,
                    format_version: 200,
                    declared_size: 0,
                },
                metadata: OlsMetadata {
                    model: doc.title.clone(),
                    ecu_name: doc.ecu_family.clone(),
                    notes: format!("Generated draft snapshot ({} maps omitted)", doc.maps.len()),
                    ..Default::default()
                },
                versions: vec![OlsVersionImage {
                    index: 0,
                    name: "Draft Snapshot".to_string(),
                    segments: Vec::new(),
                    base_address: doc.base_address.unwrap_or(0),
                    rom_data: mem.as_slice().to_vec(),
                }],
                maps: Vec::new(),
                warnings: Vec::new(),
            };
            let bytes = export_ols_project(&proj)?;
            Ok(BlindExportOutput {
                format,
                filename_hint: format!("{safe_stem}.ols"),
                text_payload: None,
                bytes: Some(bytes),
                loss_report: Some(build_ols_snapshot_loss_report(&doc)),
            })
        }
    }
}

#[tauri::command]
pub fn generate_blind_definition_draft_cmd(
    report: BlindAutoWorkspaceReport,
    title: Option<String>,
    state: State<'_, AppState>,
) -> Result<KiviNativeDefinitionDocument, String> {
    generate_blind_definition_draft_inner(&report, title.as_deref(), &state)
}

#[tauri::command]
pub fn verify_definition_draft_cmd(
    draft: Option<KiviNativeDefinitionDocument>,
    apply_updates: Option<bool>,
    state: State<'_, AppState>,
) -> Result<DefinitionDraftVerificationOutcome, String> {
    verify_definition_draft_inner(draft, apply_updates.unwrap_or(true), &state)
}

#[tauri::command]
pub fn export_definition_draft_cmd(
    format: BlindExportFormat,
    title: Option<String>,
    draft: Option<KiviNativeDefinitionDocument>,
    state: State<'_, AppState>,
) -> Result<BlindExportOutput, String> {
    export_definition_draft_inner(format, title.as_deref(), draft, &state)
}

#[tauri::command]
pub fn corroborate_definition_telemetry_cmd(
    inputs: Vec<TelemetryCorroborationInput>,
    draft: Option<KiviNativeDefinitionDocument>,
    state: State<'_, AppState>,
) -> Result<TelemetryCorroborationOutcome, String> {
    corroborate_definition_telemetry_inner(&inputs, draft, &state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::load_bin_data_inner;

    fn synthetic_v3_rom() -> Vec<u8> {
        let mut rom = vec![0xFFu8; 0x1_0000];
        rom[0x90..0x98].copy_from_slice(b"TPROT_V8");
        rom[0x200..0x210].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes().repeat(4)[..16]);
        rom[0xF000..0xF00C].copy_from_slice(b"RSA_SIG_2048");
        for r in 0..8 {
            for c in 0..8 {
                let v = 100u16 + (r * 15 + c * 8) as u16;
                let off = 0x1000 + (r * 8 + c) * 2;
                rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
        rom
    }

    #[test]
    fn build_checksum_advisory_flags_tricore_tprot_rsa_zones() {
        let rom = synthetic_v3_rom();
        let adv = build_checksum_advisory(&rom, false);
        assert!(adv.rsa_tprot_warning);
        assert!(!adv.tprot_zones.is_empty());
    }

    #[test]
    fn scan_export_and_workspace_load_honor_revision_guard() {
        let rom = synthetic_v3_rom();
        let state = AppState::default();
        load_bin_data_inner(&rom, &state).expect("load bin");
        let rev = state.revisions().rom_revision;

        let report = blind_v3_scan_rom_inner(
            &rom,
            &BlindV3ScanWorkspaceRequest::default(),
            None,
            rev,
            false,
        )
        .expect("v3 scan");
        assert!(report.checksum_summary.rsa_tprot_warning);

        let xdf = export_blind_v3_definition_inner(&report, BlindExportFormat::Xdf, Some("Test"), &rom)
            .expect("xdf export");
        assert!(parse_xdf_full_bytes(xdf.text_payload.as_ref().unwrap().as_bytes()).is_ok());

        let ols = export_blind_v3_definition_inner(&report, BlindExportFormat::Ols, Some("Test"), &rom)
            .expect("ols export");
        assert!(parse_ols(ols.bytes.as_ref().unwrap()).is_ok());

        let loaded = load_blind_v3_into_workspace_inner(&report, true, &state).expect("load workspace");
        assert_eq!(loaded, state.maps.lock().unwrap().len());

        // Bumping ROM invalidates stale report load
        state.bump_rom();
        let stale_err = load_blind_v3_into_workspace_inner(&report, true, &state)
            .expect_err("stale report must be rejected");
        assert!(stale_err.contains("re-run scan"));
    }

    #[test]
    fn trainer_rejects_path_traversal_and_persists_custom_rules() {
        let dir = std::env::temp_dir().join(format!("kivi_v3_train_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let custom_file = dir.join("kivi_custom_rules.json");

        let bad = TrainRulesPairInput {
            def_name: "bad.xdf".to_string(),
            def_path: Some("../etc/passwd".to_string()),
            ..Default::default()
        };
        let err = train_blind_rules_from_defs_inner(
            &[bad],
            &custom_file,
            Some(std::slice::from_ref(&dir)),
            false,
        )
        .expect_err("traversal should be blocked");
        assert!(err.contains("traversal") || err.contains("Blocked"));

        let rom = synthetic_v3_rom();
        let mut xdf = String::from("<XDFFORMAT version=\"1.70\"><XDFHEADER><deftitle>T</deftitle></XDFHEADER>");
        xdf.push_str("<XDFTABLE uniqueid=\"0x1\"><title>Main Spark Ignition</title><XDFAXIS id=\"x\"><indexcount>8</indexcount></XDFAXIS><XDFAXIS id=\"y\"><indexcount>8</indexcount></XDFAXIS><XDFAXIS id=\"z\"><EMBEDDEDDATA mmedaddress=\"0x1000\" mmedelementsizebits=\"16\" mmedtypeflags=\"0x2\" mmedrowcount=\"8\" mmedcolcount=\"8\" /><MATH equation=\"X * 0.5\" /><units>deg</units><decimalpl>1</decimalpl></XDFAXIS></XDFTABLE></XDFFORMAT>");

        let good = TrainRulesPairInput {
            def_name: "spark_test.xdf".to_string(),
            def_text: Some(xdf),
            rom_bytes: Some(rom),
            ..Default::default()
        };
        let outcome = train_blind_rules_from_defs_inner(
            &[good],
            &custom_file,
            Some(std::slice::from_ref(&dir)),
            false,
        )
        .expect("train custom rule");
        assert!(outcome.distill_report.rules_generated >= 1);
        assert!(outcome.summary.custom_file_exists);
        assert!(outcome.summary.summary.custom_rules >= 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_v3_db_ref_caches_singleton_instance() {
        let a = default_v3_db_ref() as *const _;
        let b = default_v3_db_ref() as *const _;
        assert_eq!(a, b);
    }

    #[test]
    fn stripped_blind_table_matrix_omits_json_and_preserves_exports_and_workspace_load() {
        let rom = synthetic_v3_rom();
        let state = AppState::default();
        load_bin_data_inner(&rom, &state).expect("load bin");
        let rev = state.revisions().rom_revision;
        let mut report = blind_v3_scan_rom_inner(
            &rom,
            &BlindV3ScanWorkspaceRequest::default(),
            None,
            rev,
            false,
        )
        .expect("v3 scan");
        assert!(!report.core.tables.is_empty());

        for entry in &mut report.core.tables {
            entry.table.matrix.clear();
            entry.table.matrix.shrink_to_fit();
        }
        let encoded = serde_json::to_string(&report).expect("serialize stripped report");
        assert!(
            !encoded.contains("\"matrix\""),
            "stripped matrix vectors should be omitted from IPC payload"
        );
        let decoded: BlindAutoWorkspaceReport =
            serde_json::from_str(&encoded).expect("round-trip stripped report");

        let xdf = export_blind_v3_definition_inner(&decoded, BlindExportFormat::Xdf, Some("Test"), &rom)
            .expect("xdf export with stripped matrix");
        assert!(parse_xdf_full_bytes(xdf.text_payload.as_ref().unwrap().as_bytes()).is_ok());

        let ols = export_blind_v3_definition_inner(&decoded, BlindExportFormat::Ols, Some("Test"), &rom)
            .expect("ols export with stripped matrix");
        assert!(parse_ols(ols.bytes.as_ref().unwrap()).is_ok());

        let loaded =
            load_blind_v3_into_workspace_inner(&decoded, true, &state).expect("load stripped report");
        assert_eq!(loaded, state.maps.lock().unwrap().len());
    }
}
