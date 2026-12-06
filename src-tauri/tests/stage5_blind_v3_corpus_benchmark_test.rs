//! Stage 5: Blind V3 Real-Corpus Evaluation across Stratified Stage 2 Samples.
//!
//! Strictly ROM-only blind discovery (`discover_blind_v3(rom, &opts)` and
//! `identify_ecu_rom(rom)` receive raw ROM bytes ONLY — zero filenames, folder
//! paths, or XDF hints). Separates SCORABLE ground-truth pairs from
//! UNSCORABLE / INCOMPATIBLE pairs cleanly.

use kivi_core::hex_ingest::ingest_firmware_sparse;
use kivi_defs::xdf::{parse_xdf_full_bytes, XdfError};
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::definition_compatibility::{
    evaluate_xdf_compatibility, DefinitionCompatibilityGrade,
};
use kivi_scanner::ecu_fingerprint::{identify_ecu_rom, EcuIdentityStatus};
use kivi_scanner::map_classifier::is_accepted_classification;
use kivi_scanner::mcu_arch::detect_mcu_arch;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Deserialize)]
struct SampleDoc {
    items: Vec<CorpusEntry>,
}

#[derive(Debug, Deserialize)]
struct ManifestDoc {
    files: Vec<CorpusEntry>,
}

#[derive(Debug, Clone, Deserialize)]
struct CorpusEntry {
    corpus_id: String,
    relative_path: String,
    size_bytes: usize,
    size_category: String,
    asset_role: String,
    detected_format: String,
    manufacturer: String,
    #[serde(default)]
    paired_definition_ids: Vec<String>,
}

use kivi_core::corpus_test_support::{
    require_repo_fixture_file, resolve_ecu_master_db_strict, CorpusResolution, CorpusRunSummary,
    CorpusTestState,
};

fn corpus_root() -> Option<PathBuf> {
    match resolve_ecu_master_db_strict() {
        CorpusResolution::Available(p) => Some(p),
        CorpusResolution::NotConfigured => None,
    }
}

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests/fixtures/ecu_master_database")
}

fn is_cross_oem_leak(dir_mfr: &str, fp_mfr: &str, fp_fam: &str) -> bool {
    let dm = dir_mfr.to_ascii_lowercase();
    let fm = fp_mfr.to_ascii_lowercase();
    let ff = fp_fam.to_ascii_lowercase();
    if dm.contains("multi-brand") || dm == "unknown" || fm.contains("unknown") {
        return false;
    }
    // OEM-exclusive ECU families whose manufacturer must match the ROM folder OEM
    let oem_checks: &[(&[&str], &[&str])] = &[
        (&["honda"], &["honda", "keihin", "shindengen"]),
        (&["suzuki"], &["suzuki"]),
        (&["subaru"], &["subaru"]),
        (
            &["general motors", "chevrolet", "gm"],
            &["gm ", "gm/", "delco", "general motors"],
        ),
        (&["bmw"], &["bmw", "ms4", "mss5", "msd8", "gs20"]),
        (&["nissan", "infiniti"], &["nissan"]),
        (&["yamaha"], &["yamaha"]),
        (&["mitsubishi"], &["mitsubishi", "melco"]),
        (&["ford"], &["ford"]),
        (&["vag", "audi", "volkswagen"], &["vag", "simos", "digifant"]),
    ];
    for (dir_keys, fp_keys) in oem_checks {
        if fp_keys.iter().any(|k| fm == *k || fm.contains(k) || ff == *k || ff.contains(k)) {
            let dir_matches = dir_keys.iter().any(|k| dm.contains(k));
            if !dir_matches {
                // Allow Bosch multi-OEM (ME7/MED17/EDC16/EDC17) unless explicitly OEM-locked
                let pure_oem = fp_keys
                    .iter()
                    .any(|k| (ff == *k || ff.contains(k)) && !ff.contains("bosch"));
                if pure_oem {
                    return true;
                }
            }
        }
    }
    false
}

#[test]
fn offline_blind_v3_sanity_zero_metadata_and_empty_control() {
    // Pure blank ROM (0xFF) must abstain without unsupported confirmed map matches
    let blank = vec![0xFFu8; 65_536];
    let report = discover_blind_v3(&blank, &BlindV3ScanOptions::default());
    assert_eq!(report.priors.fingerprint.identity_status, EcuIdentityStatus::Unknown);
    assert_eq!(report.tables.len(), 0);
    if let Some(cs) = report.confirmation_summary {
        assert_eq!(cs.confirmed_count, 0);
    }
}

#[test]
#[ignore = "Requires external ECU_MASTER_DB corpus (run via Profile B)"]
fn external_corpus_stage5_blind_v3_evaluation() {
    let Some(root) = corpus_root() else {
        eprintln!("NOT_RUN_EXTERNAL_CORPUS: ECU_MASTER_DB not mounted");
        return;
    };

    let fast_path = fixtures_dir().join("sample_fast.json");
    let deep_path = fixtures_dir().join("sample_deep.json");
    let manifest_path = fixtures_dir().join("manifest.json");
    require_repo_fixture_file(&fast_path);
    require_repo_fixture_file(&deep_path);
    require_repo_fixture_file(&manifest_path);

    let sample_fast: SampleDoc = serde_json::from_str(
        &std::fs::read_to_string(&fast_path).expect("read sample_fast.json"),
    )
    .expect("parse sample_fast.json");
    let sample_deep: SampleDoc = serde_json::from_str(
        &std::fs::read_to_string(&deep_path).expect("read sample_deep.json"),
    )
    .expect("parse sample_deep.json");
    let manifest: ManifestDoc = serde_json::from_str(
        &std::fs::read_to_string(&manifest_path).expect("read manifest.json"),
    )
    .expect("parse manifest.json");

    let by_id: HashMap<String, CorpusEntry> = manifest
        .files
        .iter()
        .cloned()
        .map(|e| (e.corpus_id.clone(), e))
        .collect();

    // Part A: Pure byte-only identity & MCU classification across all ROM_BINARY items in sample_deep.json
    let deep_roms: Vec<&CorpusEntry> = sample_deep
        .items
        .iter()
        .filter(|e| e.asset_role == "ROM_BINARY")
        .collect();

    let mut id_status_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut id_family_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut mcu_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut suspected_leaks: Vec<(String, String, String, String)> = Vec::new();
    let mut confirmed_details: Vec<(String, String, String)> = Vec::new();

    let start_id = Instant::now();
    for entry in &deep_roms {
        let raw_bytes = std::fs::read(Path::new(&root).join(&entry.relative_path))
            .expect("read sample_deep rom");
        let bytes = if matches!(entry.detected_format.as_str(), "INTEL_HEX" | "MOTOROLA_SREC") {
            ingest_firmware_sparse(&raw_bytes, 0xFF)
                .map(|r| r.bytes)
                .unwrap_or(raw_bytes)
        } else {
            raw_bytes
        };
        let fp = identify_ecu_rom(&bytes);
        let mcu = detect_mcu_arch(&bytes);

        let st = format!("{:?}", fp.identity_status);
        *id_status_counts.entry(st.clone()).or_default() += 1;
        *id_family_counts.entry(fp.family.clone()).or_default() += 1;
        *mcu_counts.entry(format!("{:?}", mcu.arch)).or_default() += 1;

        if fp.identity_status == EcuIdentityStatus::Conflict {
            eprintln!(
                "STAGE5_CONFLICT: {} -> mfr={}, fam={}, conflicts={:?}",
                entry.relative_path, fp.manufacturer, fp.family, fp.conflicts
            );
        }
        if fp.identity_status == EcuIdentityStatus::Confirmed {
            if confirmed_details.len() < 25 {
                confirmed_details.push((
                    entry.relative_path.clone(),
                    fp.manufacturer.clone(),
                    fp.family.clone(),
                ));
            }
            if is_cross_oem_leak(&entry.manufacturer, &fp.manufacturer, &fp.family) {
                suspected_leaks.push((
                    entry.relative_path.clone(),
                    entry.manufacturer.clone(),
                    fp.manufacturer.clone(),
                    fp.family.clone(),
                ));
            }
        }
    }
    let elapsed_id = start_id.elapsed().as_secs_f64();

    // Part B: Full Blind V3 pipeline (`discover_blind_v3`) across all 43 ROM_BINARY items in sample_fast.json
    let fast_roms: Vec<&CorpusEntry> = sample_fast
        .items
        .iter()
        .filter(|e| e.asset_role == "ROM_BINARY")
        .collect();

    let mut total_tables = 0usize;
    let mut total_classified = 0usize;
    let mut total_accepted = 0usize;
    let mut total_limiters = 0usize;
    let mut total_dtcs = 0usize;
    let mut total_conf_confirmed = 0usize;
    let mut total_conf_probable = 0usize;
    let mut total_conf_ambiguous = 0usize;
    let mut total_conf_unknown = 0usize;
    let mut total_conf_contradicted = 0usize;

    let mut scorable_pairs = 0usize;
    let mut unscorable_no_xdf = 0usize;
    let mut unscorable_incompatible = 0usize;
    let mut scorable_gt_tables = 0usize;
    let mut scorable_matched_gt = 0usize;
    let mut scorable_disc_tables = 0usize;
    let mut scorable_sem_hits = 0usize;
    let mut time_by_tier: BTreeMap<String, (usize, f64)> = BTreeMap::new();

    let start_v3 = Instant::now();
    for (idx, entry) in fast_roms.iter().enumerate() {
        let raw_bytes = std::fs::read(Path::new(&root).join(&entry.relative_path))
            .expect("read sample_fast rom");
        let bytes = if matches!(entry.detected_format.as_str(), "INTEL_HEX" | "MOTOROLA_SREC") {
            ingest_firmware_sparse(&raw_bytes, 0xFF)
                .map(|r| r.bytes)
                .unwrap_or(raw_bytes)
        } else {
            raw_bytes
        };
        let t0 = Instant::now();
        let rep = discover_blind_v3(&bytes, &BlindV3ScanOptions::default());
        let dt = t0.elapsed().as_secs_f64();
        eprintln!(
            "STAGE5_FAST [{}/{}] {} ({} B -> {} B): tables={} fam={} dt={:.2}s",
            idx + 1,
            fast_roms.len(),
            entry.relative_path,
            entry.size_bytes,
            bytes.len(),
            rep.tables.len(),
            rep.priors.fingerprint.family,
            dt
        );

        let slot = time_by_tier
            .entry(entry.size_category.clone())
            .or_insert((0, 0.0));
        slot.0 += 1;
        slot.1 += dt;

        total_tables += rep.tables.len();
        total_classified += rep.classified_count;
        total_limiters += rep.limiters.len();
        total_dtcs += rep.dtc_tables.len();
        for t in &rep.tables {
            if t.classification
                .as_ref()
                .is_some_and(|c| is_accepted_classification(c) && c.category != "Unused & Flat")
            {
                total_accepted += 1;
            }
        }
        if let Some(cs) = &rep.confirmation_summary {
            total_conf_confirmed += cs.confirmed_count;
            total_conf_probable += cs.probable_count;
            total_conf_ambiguous += cs.ambiguous_count;
            total_conf_unknown += cs.unknown_count;
            total_conf_contradicted += cs.contradicted_count;
        }

        // Compare blind findings against paired scorable unencrypted XDFs (if any)
        type CompatGroundTruth = (Vec<(usize, usize, String)>, String);
        let mut best_compat_gt: Option<CompatGroundTruth> = None;
        let mut had_any_xdf = false;
        for def_id in &entry.paired_definition_ids {
            let Some(def_e) = by_id.get(def_id) else {
                continue;
            };
            if !def_e.detected_format.starts_with("XDF_") {
                continue;
            }
            had_any_xdf = true;
            let def_bytes = std::fs::read(Path::new(&root).join(&def_e.relative_path))
                .expect("read paired def");
            let defs = match parse_xdf_full_bytes(&def_bytes) {
                Ok(d) => d,
                Err(XdfError::Encrypted(_)) | Err(_) => continue,
            };
            let multi: Vec<(usize, usize, String)> = defs
                .maps
                .iter()
                .filter(|m| m.rows * m.cols > 1 && m.address > 0 && m.address < bytes.len())
                .map(|m| {
                    let bsz = m.dtype.byte_size().max(1);
                    let end = m.address.saturating_add(m.rows * m.cols * bsz);
                    (m.address, end, m.name.clone())
                })
                .collect();
            if multi.is_empty() {
                continue;
            }
            let compat = evaluate_xdf_compatibility(
                &bytes,
                &defs,
                &entry.relative_path,
                false,
                false,
            );
            if !matches!(
                compat.grade,
                DefinitionCompatibilityGrade::IncompatibleDefinition
                    | DefinitionCompatibilityGrade::InsufficientEvidence
            ) {
                best_compat_gt = Some((multi, format!("{:?}", compat.grade)));
                break;
            }
        }

        if let Some((gt_spans, _grade)) = best_compat_gt {
            scorable_pairs += 1;
            scorable_gt_tables += gt_spans.len();
            scorable_disc_tables += rep.tables.len();
            for (gs, ge, _) in &gt_spans {
                let hit = rep.tables.iter().any(|t| {
                    let bsz = usize::from(t.table.cell_bits.max(8) / 8).max(1);
                    let te = t.table.address.saturating_add(t.table.rows * t.table.cols * bsz);
                    if t.table.address.abs_diff(*gs) <= 16 {
                        return true;
                    }
                    let ov = te.min(*ge).saturating_sub(t.table.address.max(*gs));
                    let minl = (te - t.table.address).min(ge - gs).max(1);
                    ov * 2 >= minl
                });
                if hit {
                    scorable_matched_gt += 1;
                }
            }
            for t in &rep.tables {
                if let Some(cls) = &t.classification {
                    if is_accepted_classification(cls) && cls.category != "Unused & Flat" {
                        let ts = t.table.address;
                        let bsz = usize::from(t.table.cell_bits.max(8) / 8).max(1);
                        let te = ts.saturating_add(t.table.rows * t.table.cols * bsz);
                        let matches_gt = gt_spans.iter().any(|(gs, ge, _)| {
                            ts.abs_diff(*gs) <= 16
                                || te.min(*ge).saturating_sub(ts.max(*gs)) * 2
                                    >= (te - ts).min(ge - gs).max(1)
                        });
                        if matches_gt {
                            scorable_sem_hits += 1;
                        }
                    }
                }
            }
        } else if had_any_xdf {
            unscorable_incompatible += 1;
        } else {
            unscorable_no_xdf += 1;
        }
    }
    let elapsed_v3 = start_v3.elapsed().as_secs_f64();

    println!(
        "\n=== STAGE 5 BLIND V3 STRATIFIED CORPUS BENCHMARK ===\n\
         Part A (sample_deep {} ROMs, pure bytes-only identify_ecu_rom + detect_mcu_arch):\n\
         deep_roms_checked={}, elapsed_sec={:.3}\n\
         id_status_counts={:?}\n\
         id_family_counts={:?}\n\
         mcu_counts={:?}\n\
         suspected_cross_oem_leaks={:?}\n\
         confirmed_sample={:?}\n\n\
         Part B (sample_fast {} ROMs, full discover_blind_v3 bytes-only):\n\
         fast_roms_checked={}, elapsed_sec={:.3}\n\
         time_by_tier={:?}\n\
         totals=(tables={}, classified={}, accepted={}, limiters={}, dtc_tables={})\n\
         confirmation_counts=(confirmed={}, probable={}, ambiguous={}, unknown={}, contradicted={})\n\
         scorable_pairs={}, unscorable_no_xdf={}, unscorable_incompatible={}\n\
         scorable_recall={}/{}, scorable_disc={}, scorable_sem_hits_on_gt={}",
        deep_roms.len(),
        deep_roms.len(),
        elapsed_id,
        id_status_counts,
        id_family_counts,
        mcu_counts,
        suspected_leaks,
        &confirmed_details[..confirmed_details.len().min(12)],
        fast_roms.len(),
        fast_roms.len(),
        elapsed_v3,
        time_by_tier,
        total_tables,
        total_classified,
        total_accepted,
        total_limiters,
        total_dtcs,
        total_conf_confirmed,
        total_conf_probable,
        total_conf_ambiguous,
        total_conf_unknown,
        total_conf_contradicted,
        scorable_pairs,
        unscorable_no_xdf,
        unscorable_incompatible,
        scorable_matched_gt,
        scorable_gt_tables,
        scorable_disc_tables,
        scorable_sem_hits,
    );

    assert!(
        suspected_leaks.is_empty(),
        "unexpected cross-OEM identity leaks: {suspected_leaks:?}"
    );
    assert!(
        !deep_roms.is_empty() && !fast_roms.is_empty(),
        "INVALID_FIXTURE: Stage 5 expected non-empty sample_deep and sample_fast ROMs"
    );
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: deep_roms.len() + fast_roms.len(),
            discovered: deep_roms.len() + fast_roms.len(),
            valid: deep_roms.len() + fast_roms.len(),
            executed: deep_roms.len() + fast_roms.len(),
            skipped: 0,
            failed: 0,
            missing: 0,
            duplicate_rows_skipped: 0,
        }
        .format_line("stage5_blind_v3_corpus_benchmark")
    );
}
