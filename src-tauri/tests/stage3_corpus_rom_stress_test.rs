//! Stage 3: BIN/ROM parsing, checked-arithmetic bounds, endian/datatype,
//! format-sniffing, and real ECU Master Database size stress tests.
//!
//! Offline deterministic boundary tests always run. Real-corpus tests read
//! strictly read-only from optional `ECU_MASTER_DB` env var
//! using `tests/fixtures/ecu_master_database/{sample_deep,manifest}.json`
//! and return `NOT_RUN_EXTERNAL_CORPUS` (when skipped or marked `#[ignore]`)
//! when the external database is absent.

use kivi_core::hex_ingest::{
    ingest_firmware, ingest_firmware_sparse, sniff_valid_hex_or_srec, FirmwareFormat,
};
use kivi_core::ingest::{ingest_binary, IngestError, MAX_BINARY_SIZE};
use kivi_core::memory_map::MemoryError;
use kivi_core::types::{DType, Endian, TypeError};
use kivituner::commands::{
    ingest_firmware_inner, open_rom_document_bytes_inner, sniff_file_kind, SmartFileKind,
};
use kivituner::AppState;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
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
    sha256: String,
    size_bytes: usize,
    size_category: String,
    detected_format: String,
    asset_role: String,
    extension: String,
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

fn hex_sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn exercise_memory_map_bounds(bytes: &[u8]) -> Result<(), String> {
    let mut mem = ingest_binary(bytes).map_err(|e| format!("ingest_binary failed: {e}"))?;
    if mem.len() != bytes.len() {
        return Err(format!("len mismatch {} != {}", mem.len(), bytes.len()));
    }

    let dtypes = [
        DType::U8,
        DType::I8,
        DType::U16,
        DType::I16,
        DType::U32,
        DType::I32,
        DType::F32,
    ];
    let probe_offsets = [0usize, bytes.len() / 2, bytes.len().saturating_sub(1)];

    for &dt in &dtypes {
        let need = dt.byte_size();
        for &end in &[Endian::Little, Endian::Big] {
            for &off in &probe_offsets {
                let res = mem.read_value(off, dt, end);
                if off + need <= bytes.len() {
                    if let Err(err) = res {
                        return Err(format!(
                            "unexpected read err at off={off} size={} ({dt:?}/{end:?}): {err}",
                            bytes.len()
                        ));
                    }
                } else if !matches!(res, Err(MemoryError::OutOfBounds { .. })) {
                    return Err(format!(
                        "expected OutOfBounds at off={off} size={} ({dt:?}/{end:?}), got {res:?}",
                        bytes.len()
                    ));
                }
            }
            // Overflow guard: usize::MAX - 1
            if !matches!(
                mem.read_value(usize::MAX - 1, dt, end),
                Err(MemoryError::OutOfBounds { .. })
            ) {
                return Err("usize::MAX - 1 did not return OutOfBounds".to_string());
            }
        }
    }

    // Window & in-memory write bounds checks (non-destructive)
    let _ = mem.get_window(bytes.len() + 100, 32);
    if !matches!(
        mem.write_value(bytes.len(), 1.0, DType::U8, Endian::Little),
        Err(MemoryError::OutOfBounds { .. })
    ) {
        return Err("write_value past EOF should return OutOfBounds".to_string());
    }
    if !bytes.is_empty()
        && !matches!(
            mem.write_value(0, f64::NAN, DType::U8, Endian::Little),
            Err(MemoryError::Type(TypeError::NonFiniteValue(_)))
        )
    {
        return Err("NaN write_value should fail with NonFiniteValue".to_string());
    }
    Ok(())
}

#[test]
fn offline_ingest_and_memory_bounds_edge_cases() {
    // 1. Empty and >64 MiB limits
    assert_eq!(ingest_binary(&[]).unwrap_err(), IngestError::EmptyFile);
    let oversized = vec![0xFFu8; MAX_BINARY_SIZE + 1];
    assert_eq!(ingest_binary(&oversized).unwrap_err(), IngestError::FileTooLarge);

    // 2. Tiny / odd-byte non-1KB images (1, 17, 20, 87 bytes)
    for size in [1usize, 17, 20, 87, 700, 168_189] {
        let mut buf = vec![0xAAu8; size];
        buf[0] = 0x53; // ASCII 'S' at byte 0 followed by non-ASCII 0xAA must NOT confuse raw binary sniff
        exercise_memory_map_bounds(&buf).expect("bounds failed on odd size");
        assert_eq!(sniff_valid_hex_or_srec(&buf), FirmwareFormat::RawBinary);
        if size == 1 {
            // Single-byte 'S' is all-ASCII and intentionally rejected as malformed S-Record text
            assert_eq!(
                ingest_firmware(&buf, 0xFF).unwrap_err(),
                kivi_core::hex_ingest::HexIngestError::MalformedLine { line: 1 }
            );
        } else {
            let ing = ingest_firmware(&buf, 0xFF).expect("raw binary ingest");
            assert_eq!(ing.format, FirmwareFormat::RawBinary);
            assert_eq!(ing.base_address, None);
        }
    }

    // 3. Raw binary named .hex with binary payload starting with ':' + binary bytes
    let raw_hex_ext = b":\x00\xFF\x80\x12\x34\x56\x78\x9A\xBC\xDE\xF0\x01\x02\x03\x04";
    assert_eq!(sniff_valid_hex_or_srec(raw_hex_ext), FirmwareFormat::RawBinary);
    let (kind_raw_hex, _, _) = sniff_file_kind("evo_dump.hex", raw_hex_ext);
    assert_eq!(kind_raw_hex, SmartFileKind::RawBinary);
    let state = AppState::default();
    let res = open_rom_document_bytes_inner(None, Some("evo_dump.hex"), None, raw_hex_ext, &state);
    assert!(res.is_ok(), "raw bytes with .hex extension should load cleanly");

    // 3b. ZIP archive misnamed as .ori must not be misclassified as ECU ROM
    let zip_ori = b"PK\x03\x04\x14\x00\x00\x00\x08\x00compressed_zip";
    let (kind_zip, _, _) = sniff_file_kind("crafter.ori", zip_ori);
    assert_eq!(kind_zip, SmartFileKind::Unknown);

    // 4. Truncated Intel HEX & bare S-Record must return Err, never panic
    assert!(ingest_firmware_inner(b":020000040000\n").is_err());
    assert!(ingest_firmware_inner(b"S\n").is_err());
    assert!(ingest_firmware_inner(b":ZZZZZZ\n").is_err());

    // 5. Empty ROM via Tauri wrapper must error cleanly
    assert!(open_rom_document_bytes_inner(None, Some("empty.bin"), None, b"", &state).is_err());
}

#[test]
#[ignore = "Requires external ECU_MASTER_DB corpus (run via Profile B)"]
fn external_corpus_stage3_rom_parse_and_size_stress() {
    let Some(root) = corpus_root() else {
        eprintln!("NOT_RUN_EXTERNAL_CORPUS: ECU_MASTER_DB not mounted");
        return;
    };

    let sample_path = fixtures_dir().join("sample_deep.json");
    let manifest_path = fixtures_dir().join("manifest.json");
    require_repo_fixture_file(&sample_path);
    require_repo_fixture_file(&manifest_path);
    let sample: SampleDoc = serde_json::from_str(
        &std::fs::read_to_string(&sample_path).expect("read sample_deep.json"),
    )
    .expect("parse sample_deep.json");
    let manifest: ManifestDoc = serde_json::from_str(
        &std::fs::read_to_string(&manifest_path).expect("read manifest.json"),
    )
    .expect("parse manifest.json");

    // Collect union: all sample_deep entries relevant to Stage 3 + ALL Tiny, ALL Extended unique SHA,
    // ALL non-1KB RAW_ECU_BINARY, ALL INTEL_HEX, ALL MOTOROLA_SREC, plus 25 raw .hex dumps.
    let mut selected: Vec<CorpusEntry> = Vec::new();
    let mut seen_paths: BTreeSet<String> = BTreeSet::new();

    for e in &sample.items {
        if (e.asset_role == "ROM_BINARY"
            || e.detected_format == "TEXT_MISNAMED_AS_ROM"
            || e.detected_format == "ZIP_ARCHIVE"
            || e.detected_format == "EMPTY_FILE")
            && seen_paths.insert(e.relative_path.clone())
        {
            selected.push(e.clone());
        }
    }

    let mut seen_ext_sha: BTreeSet<String> = BTreeSet::new();
    let mut raw_hex_added = 0usize;
    for e in &manifest.files {
        let want = (e.asset_role == "ROM_BINARY" && e.size_category == "Tiny")
            || (e.asset_role == "ROM_BINARY" && e.size_bytes % 1024 != 0)
            || e.detected_format == "INTEL_HEX"
            || e.detected_format == "MOTOROLA_SREC"
            || (e.asset_role == "ROM_BINARY"
                && e.size_category == "Extended"
                && seen_ext_sha.insert(e.sha256.clone()))
            || (e.detected_format == "RAW_ECU_BINARY"
                && e.extension == ".hex"
                && raw_hex_added < 25);
        if want && seen_paths.insert(e.relative_path.clone()) {
            if e.detected_format == "RAW_ECU_BINARY" && e.extension == ".hex" {
                raw_hex_added += 1;
            }
            selected.push(e.clone());
        }
    }

    let mut stats_by_format: BTreeMap<String, usize> = BTreeMap::new();
    let mut stats_by_tier: BTreeMap<String, usize> = BTreeMap::new();
    let mut sniff_mismatches: Vec<(String, String, String)> = Vec::new();
    let mut parse_failures: Vec<String> = Vec::new();
    let mut tauri_open_failures: Vec<String> = Vec::new();
    let mut sha_mismatches = 0usize;
    let mut total_bytes_loaded: u64 = 0;

    let start_all = Instant::now();
    for entry in &selected {
        let full: PathBuf = Path::new(&root).join(&entry.relative_path);
        let bytes = std::fs::read(&full)
            .unwrap_or_else(|e| panic!("failed reading {}: {e}", full.display()));
        total_bytes_loaded += bytes.len() as u64;
        assert_eq!(bytes.len(), entry.size_bytes, "size mismatch for {}", entry.relative_path);

        let actual_sha = hex_sha256(&bytes);
        if actual_sha != entry.sha256 {
            sha_mismatches += 1;
        }

        *stats_by_format.entry(entry.detected_format.clone()).or_default() += 1;
        *stats_by_tier.entry(entry.size_category.clone()).or_default() += 1;

        let (sniffed, _conf, _reason) = sniff_file_kind(&entry.relative_path, &bytes);

        match entry.detected_format.as_str() {
            "EMPTY_FILE" => {
                assert!(matches!(ingest_binary(&bytes), Err(IngestError::EmptyFile)));
                assert_eq!(sniffed, SmartFileKind::Unknown);
            }
            "ZIP_ARCHIVE" => {
                assert_eq!(sniffed, SmartFileKind::Unknown, "ZIP archive .ori must not be classified as ECU ROM");
            }
            "TEXT_MISNAMED_AS_ROM" => {
                // Non-ROM bad-read text file: bounds stay safe; record as known corpus anomaly
                if let Err(err) = exercise_memory_map_bounds(&bytes) {
                    parse_failures.push(format!("{} bounds: {err}", entry.relative_path));
                }
                sniff_mismatches.push((
                    entry.relative_path.clone(),
                    entry.detected_format.clone(),
                    format!("{sniffed:?}"),
                ));
            }
            "INTEL_HEX" | "MOTOROLA_SREC" => {
                let fmt = sniff_valid_hex_or_srec(&bytes);
                let expected = if entry.detected_format == "INTEL_HEX" {
                    FirmwareFormat::IntelHex
                } else {
                    FirmwareFormat::SRecord
                };
                if fmt != expected {
                    sniff_mismatches.push((
                        entry.relative_path.clone(),
                        format!("{expected:?}"),
                        format!("{fmt:?}/{sniffed:?}"),
                    ));
                }
                match ingest_firmware_sparse(&bytes, 0xFF) {
                    Ok(ing) => {
                        assert!(
                            !ing.segments.is_empty(),
                            "expected non-empty segments for {}",
                            entry.relative_path
                        );
                        if let Err(err) = exercise_memory_map_bounds(&ing.bytes) {
                            parse_failures.push(format!("{} reconstructed bounds: {err}", entry.relative_path));
                        }
                    }
                    Err(e) => parse_failures.push(format!("{} ingest_firmware_sparse: {e}", entry.relative_path)),
                }
                let state = AppState::default();
                if let Err(e) = open_rom_document_bytes_inner(
                    Some(&entry.corpus_id),
                    Some(&entry.relative_path),
                    None,
                    &bytes,
                    &state,
                ) {
                    tauri_open_failures.push(format!("{}: {e}", entry.relative_path));
                }
            }
            _ => {
                // RAW_ECU_BINARY / RAW_ECU_BINARY_NO_EXT
                if entry.extension == ".hex" && sniffed != SmartFileKind::RawBinary {
                    sniff_mismatches.push((
                        entry.relative_path.clone(),
                        "RawBinary".to_string(),
                        format!("{sniffed:?}"),
                    ));
                }
                if let Err(err) = exercise_memory_map_bounds(&bytes) {
                    parse_failures.push(format!("{} ({} B): {err}", entry.relative_path, bytes.len()));
                }
                let state = AppState::default();
                if let Err(e) = open_rom_document_bytes_inner(
                    Some(&entry.corpus_id),
                    Some(&entry.relative_path),
                    None,
                    &bytes,
                    &state,
                ) {
                    tauri_open_failures.push(format!("{}: {e}", entry.relative_path));
                }
            }
        }
    }

    let elapsed = start_all.elapsed().as_secs_f64();
    println!(
        "\n=== STAGE 3 REAL CORPUS STRESS SUMMARY ===\n\
         tested_files={}\n\
         total_bytes_loaded={}\n\
         elapsed_sec={:.3}\n\
         sha_mismatches={}\n\
         by_format={:?}\n\
         by_tier={:?}\n\
         parse_failures={:?}\n\
         tauri_open_failures={:?}\n\
         sniff_anomalies_count={}\n\
         sniff_anomalies_sample={:?}",
        selected.len(),
        total_bytes_loaded,
        elapsed,
        sha_mismatches,
        stats_by_format,
        stats_by_tier,
        parse_failures,
        tauri_open_failures,
        sniff_mismatches.len(),
        &sniff_mismatches[..sniff_mismatches.len().min(15)]
    );

    assert_eq!(sha_mismatches, 0, "corpus SHA-256 mismatch detected");
    assert!(parse_failures.is_empty(), "parse failures: {parse_failures:?}");
    assert!(tauri_open_failures.is_empty(), "tauri open failures: {tauri_open_failures:?}");
    assert!(!selected.is_empty(), "INVALID_FIXTURE: Stage 3 selected zero corpus targets");
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: selected.len(),
            discovered: selected.len(),
            valid: selected.len(),
            executed: selected.len(),
            skipped: 0,
            failed: parse_failures.len() + tauri_open_failures.len(),
            missing: 0,
            duplicate_rows_skipped: 0,
        }
        .format_line("stage3_corpus_rom_stress")
    );
}
