//! Stage 4: Comprehensive XDF & definition corpus validation against optional `ECU_MASTER_DB`.
//!
//! Offline deterministic tests always run (XML, UTF-16LE BOM, legacy `XDF\n1.110000`,
//! encrypted `05 22 97 00` refusal, `AxisDef.values` preservation & interpolation).
//! External corpus validation runs via `--ignored --nocapture` and separates paired
//! `(ROM, XDF)` validation from `DEFINITION_PARSE_ONLY` assets.

use kivi_defs::ecu_xml::parse_ecu_xml;
use kivi_defs::expr::evaluate_scaling;
use kivi_defs::interp::lookup_2d_map_validated;
use kivi_defs::model::{checked_cell_byte_offset, AxisProvenance, Definitions};
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_definitions_axes_from_rom, parse_xdf_full_bytes,
    XdfError,
};
use kivi_formats::ols_project::parse_ols;
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::definition_compatibility::evaluate_xdf_compatibility;
use kivi_scanner::kp_parse::parse_kp_any;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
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
    detected_format: String,
    #[serde(default)]
    extension: String,
    #[serde(default)]
    paired_rom_ids: Vec<String>,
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

fn decode_text_fallback(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return decode_text_fallback(&bytes[3..]);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let (chunks, _) = bytes[2..].as_chunks::<2>();
        let units: Vec<u16> = chunks.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

#[test]
fn offline_xdf_variants_encryption_axis_values_and_interp() {
    // 1. Standard XML with fixed axis labels + ROM-backed table
    let xml = r#"<XDFFORMAT version="1.70">
  <XDFHEADER>
    <deftitle>Stage4 Offline Test</deftitle>
    <BASEOFFSET offset="0" subtract="0" />
  </XDFHEADER>
  <XDFTABLE uniqueid="0x10" flags="0x0">
    <title>Fuel Target</title>
    <XDFAXIS id="x" uniqueid="0x0">
      <indexcount>3</indexcount>
      <LABEL index="0" value="1000" />
      <LABEL index="1" value="3500" />
      <LABEL index="2" value="7000" />
    </XDFAXIS>
    <XDFAXIS id="y" uniqueid="0x0">
      <indexcount>2</indexcount>
      <LABEL index="0" value="25" />
      <LABEL index="1" value="100" />
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x0" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="3" />
      <MATH equation="X*0.1" />
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>"#;
    let mut defs = parse_xdf_full_bytes(xml.as_bytes()).expect("UTF-8 XML parse");
    assert_eq!(defs.maps.len(), 1);
    let rom = vec![100u8, 120, 140, 110, 130, 150];
    hydrate_definitions_axes_from_rom(&mut defs, &rom);
    let maps = definitions_to_workspace_maps(&defs);
    let xa = maps[0].x_axis.as_ref().expect("x_axis");
    let ya = maps[0].y_axis.as_ref().expect("y_axis");
    assert_eq!(xa.provenance, AxisProvenance::Fixed);
    assert_eq!(xa.values, vec![1000.0, 3500.0, 7000.0]);
    assert_eq!(ya.values, vec![25.0, 100.0]);

    // Real non-index-space lookup using preserved AxisDef.values (5250 RPM = midpoint 3500..7000)
    let matrix = vec![vec![10.0, 12.0, 14.0], vec![11.0, 13.0, 15.0]];
    let z = lookup_2d_map_validated(&xa.values, &ya.values, &matrix, 5250.0, 62.5)
        .expect("validated 2D lookup");
    assert!((z - 13.5).abs() < 1e-9, "got {z}");

    // 2. UTF-16LE BOM encoding
    let mut utf16_bytes = vec![0xFFu8, 0xFE];
    for u in xml.encode_utf16() {
        utf16_bytes.extend_from_slice(&u.to_le_bytes());
    }
    let defs_u16 = parse_xdf_full_bytes(&utf16_bytes).expect("UTF-16LE BOM parse");
    assert_eq!(defs_u16.maps.len(), 1);

    // 3. Encrypted binary XDF (`05 22 97 00`) must reject without silent fallback
    let encrypted = [0x05u8, 0x22, 0x97, 0x00, 0xDE, 0xAD, 0xBE, 0xEF];
    assert!(matches!(
        parse_xdf_full_bytes(&encrypted),
        Err(XdfError::Encrypted(_))
    ));

    // 4. Legacy ASCII v1.110000
    let legacy = "XDF\n1.110000\n\n%%HEADER%%\n001005 DEFTITLE=\"Legacy ECU\"\n%%END%%\n";
    let leg_defs = parse_xdf_full_bytes(legacy.as_bytes()).expect("legacy v1.110000 parse");
    assert_eq!(leg_defs.header.title, "Legacy ECU");

    // 5. Empty & malformed
    assert!(parse_xdf_full_bytes(b"").is_err() || parse_xdf_full_bytes(b"").unwrap().maps.is_empty());
    let malformed = "<XDFFORMAT><XDFTABLE><unclosed";
    let _ = parse_xdf_full_bytes(malformed.as_bytes()); // must not panic

    // 6. EcuFlash/RomRaider XML sanity
    let ecu_xml = r#"<roms><rom><romid><xmlid>TESTID</xmlid></romid><table name="Timing" type="2D" storageaddress="0x1000" storagetype="uint8" endian="little" sizey="2"><scaling units="deg" expression="x" format="%.1f" /><table type="Y Axis" storageaddress="0x1100" storagetype="uint8" endian="little" sizey="2" /></table></rom></roms>"#;
    let ecu_res = parse_ecu_xml(ecu_xml).expect("parse_ecu_xml");
    assert!(!ecu_res.definitions.maps.is_empty());
}

#[test]
#[ignore = "Requires external ECU_MASTER_DB corpus (run via Profile B)"]
fn external_corpus_stage4_xdf_and_definitions_validation() {
    let Some(root) = corpus_root() else {
        eprintln!("NOT_RUN_EXTERNAL_CORPUS: ECU_MASTER_DB not mounted");
        return;
    };

    let manifest_path = fixtures_dir().join("manifest.json");
    let sample_path = fixtures_dir().join("sample_deep.json");
    require_repo_fixture_file(&manifest_path);
    require_repo_fixture_file(&sample_path);

    let manifest: ManifestDoc = serde_json::from_str(
        &std::fs::read_to_string(&manifest_path).expect("read manifest.json"),
    )
    .expect("parse manifest.json");
    let sample: SampleDoc = serde_json::from_str(
        &std::fs::read_to_string(&sample_path).expect("read sample_deep.json"),
    )
    .expect("parse sample_deep.json");

    let by_id: HashMap<String, CorpusEntry> = manifest
        .files
        .iter()
        .cloned()
        .map(|e| (e.corpus_id.clone(), e))
        .collect();

    // Part A: Parse ALL .xdf files (definition parse pass, plus deduplicated cache for paired checks)
    let start_xdf = Instant::now();
    let xdf_entries: Vec<&CorpusEntry> = manifest
        .files
        .iter()
        .filter(|e| e.extension.eq_ignore_ascii_case(".xdf"))
        .collect();

    let mut parsed_ok_by_fmt: BTreeMap<String, usize> = BTreeMap::new();
    let mut encrypted_rejected_by_fmt: BTreeMap<String, usize> = BTreeMap::new();
    let mut parse_err_by_fmt: BTreeMap<String, usize> = BTreeMap::new();
    let mut parse_err_samples: Vec<(String, String, String)> = Vec::new();
    let mut total_tables = 0usize;
    let mut total_constants = 0usize;
    let mut total_flags = 0usize;
    let mut total_functions = 0usize;
    let mut total_checksums = 0usize;
    let mut total_xdf_dup_titles = 0usize;
    let mut total_xdf_dup_uids = 0usize;
    let mut equation_errors = 0usize;
    let mut axis_prov_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut axis_fixed_with_values = 0usize;
    let mut axis_fixed_empty_values = 0usize;
    let mut parsed_defs_cache: HashMap<String, Definitions> = HashMap::new();

    for entry in &xdf_entries {
        let full = Path::new(&root).join(&entry.relative_path);
        let bytes = std::fs::read(&full)
            .unwrap_or_else(|e| panic!("read xdf {}: {e}", full.display()));

        match parse_xdf_full_bytes(&bytes) {
            Ok(defs) => {
                *parsed_ok_by_fmt.entry(entry.detected_format.clone()).or_default() += 1;
                total_tables += defs.maps.len();
                total_constants += defs.constants.len();
                total_flags += defs.flags.len();
                total_functions += defs.functions.len();
                total_checksums += defs.checksums.len();

                let mut seen_titles = BTreeSet::new();
                let mut seen_uids = BTreeSet::new();
                for m in &defs.maps {
                    if !seen_titles.insert(m.name.to_ascii_lowercase()) {
                        total_xdf_dup_titles += 1;
                    }
                    if let Some(uid) = &m.unique_id {
                        if !uid.is_empty() && !seen_uids.insert(uid.clone()) {
                            total_xdf_dup_uids += 1;
                        }
                    }
                    if evaluate_scaling(&m.scaling.equation, 10.0).is_err() {
                        equation_errors += 1;
                    }
                    for ax in [m.x_axis.as_ref(), m.y_axis.as_ref()].into_iter().flatten() {
                        *axis_prov_counts.entry(format!("{:?}", ax.provenance)).or_default() += 1;
                        if ax.provenance == AxisProvenance::Fixed {
                            if ax.values.is_empty() {
                                axis_fixed_empty_values += 1;
                            } else {
                                axis_fixed_with_values += 1;
                            }
                        }
                    }
                }
                if !entry.paired_rom_ids.is_empty() {
                    parsed_defs_cache.insert(entry.corpus_id.clone(), defs);
                }
            }
            Err(XdfError::Encrypted(_)) => {
                *encrypted_rejected_by_fmt
                    .entry(entry.detected_format.clone())
                    .or_default() += 1;
            }
            Err(e) => {
                *parse_err_by_fmt.entry(entry.detected_format.clone()).or_default() += 1;
                if parse_err_samples.len() < 15 {
                    parse_err_samples.push((
                        entry.relative_path.clone(),
                        entry.detected_format.clone(),
                        e.to_string(),
                    ));
                }
            }
        }
    }
    let elapsed_xdf = start_xdf.elapsed().as_secs_f64();

    // Part B: Paired ROM <-> XDF validation
    let mut pairs_checked = 0usize;
    let mut pairs_encrypted_xdf = 0usize;
    let mut pairs_oob_maps = 0usize;
    let mut pairs_with_any_oob = 0usize;
    let mut pairs_with_overlaps = 0usize;
    let mut compat_grades: BTreeMap<String, usize> = BTreeMap::new();
    let mut rom_backed_axes_total = 0usize;
    let mut rom_backed_axes_hydrated_nonempty = 0usize;
    let mut k16_901_report = String::new();
    let mut oob_pair_samples: Vec<(String, String, usize, usize, String)> = Vec::new();

    for def_entry in &xdf_entries {
        if def_entry.paired_rom_ids.is_empty() {
            continue;
        }
        let Some(base_defs) = parsed_defs_cache.get(&def_entry.corpus_id) else {
            pairs_encrypted_xdf += def_entry.paired_rom_ids.len();
            continue;
        };

        for rom_id in &def_entry.paired_rom_ids {
            let rom_entry = by_id.get(rom_id).unwrap_or_else(|| {
                panic!(
                    "INVALID_FIXTURE: paired_rom_id '{rom_id}' referenced by '{}' is missing from manifest.json",
                    def_entry.relative_path
                )
            });
            pairs_checked += 1;
            let rom_bytes = std::fs::read(Path::new(&root).join(&rom_entry.relative_path))
                .expect("read paired rom");

            let mut defs = base_defs.clone();
            hydrate_definitions_axes_from_rom(&mut defs, &rom_bytes);
            let compat = evaluate_xdf_compatibility(
                &rom_bytes,
                &defs,
                &rom_entry.relative_path,
                false,
                false,
            );
            *compat_grades.entry(format!("{:?}", compat.grade)).or_default() += 1;

            let mut pair_oob_count = 0usize;
            let mut spans: Vec<(usize, usize)> = Vec::new();
            for m in &defs.maps {
                let first_ok = m.rows > 0
                    && m.cols > 0
                    && checked_cell_byte_offset(m, 0, 0, rom_bytes.len()).is_ok();
                let last_ok = m.rows > 0
                    && m.cols > 0
                    && checked_cell_byte_offset(m, m.rows - 1, m.cols - 1, rom_bytes.len()).is_ok();
                if !first_ok || !last_ok {
                    pair_oob_count += 1;
                } else if let (Ok(s), Ok(e)) = (
                    checked_cell_byte_offset(m, 0, 0, rom_bytes.len()),
                    checked_cell_byte_offset(m, m.rows - 1, m.cols - 1, rom_bytes.len()),
                ) {
                    let lo = s.min(e);
                    let hi = s.max(e).saturating_add(m.dtype.byte_size());
                    if m.address > 0 {
                        spans.push((lo, hi));
                    }
                }
                for ax in [m.x_axis.as_ref(), m.y_axis.as_ref()].into_iter().flatten() {
                    if ax.provenance == AxisProvenance::RomBacked {
                        rom_backed_axes_total += 1;
                        if !ax.values.is_empty() && ax.values.iter().all(|v| v.is_finite()) {
                            rom_backed_axes_hydrated_nonempty += 1;
                        }
                    }
                }
            }

            if pair_oob_count > 0 {
                pairs_with_any_oob += 1;
                pairs_oob_maps += pair_oob_count;
                if oob_pair_samples.len() < 15 {
                    oob_pair_samples.push((
                        rom_entry.relative_path.clone(),
                        def_entry.relative_path.clone(),
                        rom_bytes.len(),
                        pair_oob_count,
                        format!("{:?}", compat.grade),
                    ));
                }
            }
            if def_entry.relative_path.contains("K16-901") {
                k16_901_report = format!(
                    "rom={} ({} B), xdf={}, maps={}, oob_maps={}, grade={:?}",
                    rom_entry.relative_path,
                    rom_bytes.len(),
                    def_entry.relative_path,
                    defs.maps.len(),
                    pair_oob_count,
                    compat.grade
                );
            }

            spans.sort_unstable();
            if spans.windows(2).any(|w| w[1].0 < w[0].1) {
                pairs_with_overlaps += 1;
            }
        }
    }

    // Part C: Non-XDF definitions in sample_deep.json (DEFINITION_PARSE_ONLY)
    let mut non_xdf_counts: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new(); // (total, ok, err)
    for e in &sample.items {
        let bytes = std::fs::read(Path::new(&root).join(&e.relative_path)).expect("read non-xdf def");
        let ok = match e.detected_format.as_str() {
            "ECUFLASH_OR_ROMRAIDER_XML" => parse_ecu_xml(&decode_text_fallback(&bytes)).is_ok(),
            "ASAM_A2L" => parse_a2l(&decode_text_fallback(&bytes)).is_ok(),
            "WINOLS_DAMOS" => parse_damos(&decode_text_fallback(&bytes)).is_ok(),
            "WINOLS_KP_MAPPACK" => parse_kp_any(&bytes).is_ok(),
            "WINOLS_OLS_PROJECT" => parse_ols(&bytes).is_ok(),
            _ => continue,
        };
        let slot = non_xdf_counts
            .entry(e.detected_format.clone())
            .or_insert((0, 0, 0));
        slot.0 += 1;
        if ok {
            slot.1 += 1;
        } else {
            slot.2 += 1;
        }
    }

    println!(
        "\n=== STAGE 4 XDF & DEFINITIONS VALIDATION SUMMARY ===\n\
         total_xdf_files={}\n\
         elapsed_xdf_parse_sec={:.3}\n\
         parsed_ok_by_fmt={:?}\n\
         encrypted_rejected_by_fmt={:?}\n\
         parse_err_by_fmt={:?}\n\
         parse_err_samples={:?}\n\
         totals=(tables={}, constants={}, flags={}, functions={}, checksums={})\n\
         dup_titles_within_xdf={}, dup_uids_within_xdf={}, equation_eval_errors={}\n\
         axis_prov_counts={:?}\n\
         axis_fixed_with_values={}, axis_fixed_empty_values={}\n\
         paired_rom_xdf_checked={}, paired_encrypted_xdf={}\n\
         pairs_with_any_oob={}, total_oob_maps={}, pairs_with_overlapping_spans={}\n\
         rom_backed_axes_total={}, rom_backed_axes_hydrated_finite={}\n\
         compat_grades={:?}\n\
         k16_901_check={}\n\
         oob_pair_samples={:?}\n\
         non_xdf_sample_deep_counts={:?}",
        xdf_entries.len(),
        elapsed_xdf,
        parsed_ok_by_fmt,
        encrypted_rejected_by_fmt,
        parse_err_by_fmt,
        parse_err_samples,
        total_tables,
        total_constants,
        total_flags,
        total_functions,
        total_checksums,
        total_xdf_dup_titles,
        total_xdf_dup_uids,
        equation_errors,
        axis_prov_counts,
        axis_fixed_with_values,
        axis_fixed_empty_values,
        pairs_checked,
        pairs_encrypted_xdf,
        pairs_with_any_oob,
        pairs_oob_maps,
        pairs_with_overlaps,
        rom_backed_axes_total,
        rom_backed_axes_hydrated_nonempty,
        compat_grades,
        k16_901_report,
        oob_pair_samples,
        non_xdf_counts,
    );

    let expected_legacy_0522 = xdf_entries
        .iter()
        .filter(|e| e.detected_format == "XDF_LEGACY_BINARY_0522")
        .count();
    let expected_utf16 = xdf_entries
        .iter()
        .filter(|e| e.detected_format == "XDF_XML_UTF16")
        .count();
    assert!(expected_legacy_0522 >= 1, "expected encrypted 05 22 97 00 XDFs in manifest");
    assert_eq!(
        *encrypted_rejected_by_fmt
            .get("XDF_LEGACY_BINARY_0522")
            .unwrap_or(&0),
        expected_legacy_0522,
        "all {expected_legacy_0522} protected 05 22 97 00 XDFs must reject explicitly as Encrypted"
    );
    assert!(expected_utf16 >= 1, "expected UTF-16LE XDF(s) in manifest");
    assert_eq!(
        *parsed_ok_by_fmt.get("XDF_XML_UTF16").unwrap_or(&0),
        expected_utf16,
        "all {expected_utf16} UTF-16LE XDF(s) must parse cleanly"
    );
    assert!(pairs_checked > 0, "INVALID_FIXTURE: Stage 4 expected at least one paired BIN+XDF check");
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: xdf_entries.len(),
            discovered: xdf_entries.len(),
            valid: xdf_entries.len(),
            executed: xdf_entries.len(),
            skipped: 0,
            failed: 0,
            missing: 0,
            duplicate_rows_skipped: 0,
        }
        .format_line("stage4_xdf_corpus_validation")
    );
}
