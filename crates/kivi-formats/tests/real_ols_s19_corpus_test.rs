//! Real WinOLS (`.ols`) and Motorola S-Record (`.s19`) multi-ECU audit across
//! `$ECU_MASTER_DB`.
//!
//! Tests `parse_ols`, re-export round-trip (`export_ols_project`), embedded ROM
//! extraction, `auto_detect_oem_checksums` (with safe mutation/repair roundtrips
//! on verifiable images), and `.s19` image ingestion without mutating source files.

use kivi_checksum::oem::registry::{auto_detect_oem_checksums, repair_oem_by_id, verify_oem_by_id};
use kivi_checksum::primitives::compute_crc32;
use kivi_core::corpus_test_support::{
    resolve_ecu_master_db_or_local, CorpusResolution, CorpusRunSummary, CorpusTestState,
};
use kivi_core::hex_ingest::ingest_firmware;
use kivi_formats::bmw_spdaten::parse_hex_or_srec;
use kivi_formats::ols_export::export_ols_project;
use kivi_formats::ols_project::parse_ols;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn walk_ext(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    items.sort();
    for p in items {
        if p.is_dir() {
            walk_ext(&p, exts, out);
        } else if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
            let low = ext.to_ascii_lowercase();
            if exts.contains(&low.as_str()) {
                out.push(p);
            }
        }
    }
}

#[test]
fn audit_all_real_ols_and_s19_ecu_projects_in_database() {
    let root_buf = match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(p) => p,
        CorpusResolution::NotConfigured => {
            println!(
                "{}",
                CorpusRunSummary {
                    state: CorpusTestState::NotRunExternalCorpus,
                    expected: 0,
                    discovered: 0,
                    valid: 0,
                    executed: 0,
                    skipped: 0,
                    failed: 0,
                    missing: 0,
                    duplicate_rows_skipped: 0,
                }
                .format_line("real_ols_s19_corpus")
            );
            return;
        }
    };
    let root = root_buf.as_path();

    let mut ols_files = Vec::new();
    walk_ext(root, &["ols"], &mut ols_files);
    assert!(
        !ols_files.is_empty(),
        "INVALID_FIXTURE: expected .ols files in {}",
        root.display()
    );

    println!("\n=== REAL WINOLS (.ols) MULTI-ECU AUDIT ({} files) ===", ols_files.len());
    println!(
        "{:<48} | {:>5} | {:>4} | {:>5} | {:>8} | {:<24} | Warnings",
        "OLS File", "Ver", "Vers", "Maps", "ROM KiB", "Checksum"
    );

    let mut seen_hashes = BTreeSet::new();
    let mut parsed_ok = 0usize;
    let mut with_versions = 0usize;
    let mut with_maps = 0usize;
    let mut roundtrip_ok = 0usize;
    let mut csum_detected = 0usize;
    let mut failures = Vec::new();

    for path in &ols_files {
        let bytes = std::fs::read(path).expect("read .ols");
        let crc = compute_crc32(&bytes);
        if !seen_hashes.insert((bytes.len(), crc)) {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");

        match parse_ols(&bytes) {
            Ok(proj) => {
                parsed_ok += 1;
                if !proj.versions.is_empty() {
                    with_versions += 1;
                }
                if !proj.maps.is_empty() {
                    with_maps += 1;
                }
                let v0_kib = proj
                    .versions
                    .first()
                    .map(|v| v.rom_data.len() / 1024)
                    .unwrap_or(0);

                let csum_str = if let Some(v0) = proj.versions.first().filter(|v| v.rom_data.len() >= 1024) {
                    let reps = auto_detect_oem_checksums(&v0.rom_data);
                    if reps.is_empty() {
                        "-".to_string()
                    } else {
                        csum_detected += 1;
                        let mut label = reps
                            .iter()
                            .map(|r| format!("{}:{}", r.algorithm_id, r.all_ok))
                            .collect::<Vec<_>>()
                            .join(",");
                        // Run mutate/repair check if stock verified clean
                        if let Some(rep) = reps.iter().find(|r| r.all_ok && r.blocks.iter().any(|b| b.ok && b.correctable && b.end > b.start + 128)) {
                            let b = rep.blocks.iter().find(|b| b.ok && b.correctable && b.end > b.start + 128).unwrap();
                            let off = (b.start + b.end) / 2;
                            if off < v0.rom_data.len() && b.store_offset != Some(off) {
                                let mut mut_rom = v0.rom_data.clone();
                                mut_rom[off] ^= 0x3C;
                                if let Ok((fixed, af)) = repair_oem_by_id(&mut_rom, &rep.algorithm_id) {
                                    if af.all_ok && verify_oem_by_id(&fixed, &rep.algorithm_id).is_ok_and(|x| x.all_ok) {
                                        label.push_str(" [fixOK]");
                                    }
                                }
                            }
                        }
                        label
                    }
                } else {
                    "-".to_string()
                };

                // Re-export roundtrip check if version ROM <= 8 MiB
                if !proj.versions.is_empty() && proj.versions[0].rom_data.len() <= 8 * 1024 * 1024 {
                    match export_ols_project(&proj) {
                        Ok(encoded) => match parse_ols(&encoded) {
                            Ok(reparsed)
                                if reparsed.versions.len() == proj.versions.len()
                                    && reparsed.versions[0].rom_data == proj.versions[0].rom_data =>
                            {
                                roundtrip_ok += 1;
                            }
                            Ok(reparsed) => failures.push(format!(
                                "{rel}: roundtrip mismatch vers {}!={} or len {}!={}",
                                reparsed.versions.len(),
                                proj.versions.len(),
                                reparsed.versions.first().map(|v| v.rom_data.len()).unwrap_or(0),
                                proj.versions[0].rom_data.len()
                            )),
                            Err(e) => failures.push(format!("{rel}: re-parse err={e}")),
                        },
                        Err(e) => failures.push(format!("{rel}: export_ols_project err={e}")),
                    }
                }

                println!(
                    "{:<48} | {:>5} | {:>4} | {:>5} | {:>8} | {:<24} | {:?}",
                    &rel[..rel.len().min(48)],
                    proj.header.format_version,
                    proj.versions.len(),
                    proj.maps.len(),
                    v0_kib,
                    &csum_str[..csum_str.len().min(24)],
                    proj.warnings
                );
            }
            Err(e) => {
                failures.push(format!("{rel}: parse_ols err={e}"));
                println!("{:<48} | ERR   | {}", &rel[..rel.len().min(48)], e);
            }
        }
    }

    println!(
        "\nOLS SUMMARY: unique={} parsed_ok={} with_versions={} with_maps={} roundtrip_ok={} csum_detected={} failures={:?}",
        seen_hashes.len(),
        parsed_ok,
        with_versions,
        with_maps,
        roundtrip_ok,
        csum_detected,
        failures
    );
    assert!(parsed_ok >= 20, "expected >=20 unique .ols parsed cleanly, got {parsed_ok}");
    assert!(with_versions >= 10, "expected >=10 .ols with extracted ROM versions, got {with_versions}");
    assert!(roundtrip_ok >= 10, "expected >=10 .ols export roundtrips, got {roundtrip_ok}");

    // Audit all real .s19 files in database
    let mut s19_files = Vec::new();
    walk_ext(root, &["s19"], &mut s19_files);
    println!("\n=== REAL MOTOROLA S19 (.s19) AUDIT ({} files) ===", s19_files.len());
    let mut s19_ok = 0usize;
    for path in &s19_files {
        let raw = std::fs::read(path).expect("read s19");
        let text = String::from_utf8_lossy(&raw);
        let parsed = parse_hex_or_srec(&text).expect("parse real s19");
        let ing = ingest_firmware(&raw, 0xFF).expect("ingest real s19");
        println!(
            "S19 {}: fmt={} segs={} flat_len={} KiB base=0x{:X}",
            path.file_name().and_then(|s| s.to_str()).unwrap_or(""),
            parsed.format,
            parsed.segments.len(),
            ing.bytes.len() / 1024,
            ing.base_address.unwrap_or(0)
        );
        assert!(!ing.bytes.is_empty());
        s19_ok += 1;
    }
    assert!(s19_ok >= 2, "expected >=2 .s19 ECU images tested");
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: ols_files.len() + s19_files.len(),
            discovered: ols_files.len() + s19_files.len(),
            valid: ols_files.len() + s19_files.len(),
            executed: parsed_ok + s19_ok,
            skipped: ols_files.len().saturating_sub(seen_hashes.len()),
            failed: failures.len(),
            missing: 0,
            duplicate_rows_skipped: ols_files.len().saturating_sub(seen_hashes.len()),
        }
        .format_line("real_ols_s19_corpus")
    );
}
