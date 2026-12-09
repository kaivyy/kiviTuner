//! Stage 9: Real-Corpus Performance, Sub-Stage Hotspot & Repeated Open/Close Memory Benchmarks.
//!
//! Run in `--release` via Profile B:
//! `cargo test --release -j 1 -p kivituner --test stage9_real_corpus_performance_test -- --ignored --nocapture --test-threads=1`

use kivi_checksum::oem::registry::auto_detect_oem_checksums;
use kivi_core::bin_export::{split_odd_even_eprom, swap_16bit_words};
use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_strict, CorpusResolution, CorpusRunSummary,
    CorpusTestState,
};
use kivi_core::ingest::ingest_binary;
use kivi_defs::xdf::{hydrate_definitions_axes_from_rom, parse_xdf_full_bytes};
use kivi_diff::engine::compare_binaries;
use kivi_formats::bmw_spdaten::{export_intel_hex, HexSegment};
use kivi_scanner::blind_automap::blind_v2_candidates_to_enriched_tables_with_context;
use kivi_scanner::blind_v2::{blind_discover_v2, select_top_blind_v2_candidates, BlindV2Options};
use kivi_scanner::blind_v3::{
    build_guided_blind_v2_options, discover_blind_v3, BlindV3ScanOptions,
};
use kivi_scanner::confidence_provenance::{sha256_hex, ArtifactKind, OriginArtifact};
use kivi_scanner::definition_compatibility::evaluate_xdf_compatibility;
use kivi_scanner::dtc_table_scan::scan_dtc_tables;
use kivi_scanner::ecu_fingerprint::identify_ecu_rom;
use kivi_scanner::limiter_scan::scan_limiters;
use kivi_scanner::map_classifier::ClassifierIdentityContext;
use kivi_scanner::map_confirmation::{
    evaluate_blind_table_confirmation_with_diagnostics, BlindTableConfirmationContext,
};
use kivi_scanner::mcu_arch::detect_mcu_arch;
use kivi_scanner::mcu_verification::{assess_mcu_architecture, McuVerificationInput};
use kivi_scanner::rom_memory_map::{
    analyze_code_xrefs_for_rom, analyze_rom_memory_map_with_xref,
};
use kivi_scanner::rule_distiller::load_merged_v3_db_with_diagnostics;
use kivi_scanner::structural_diagnostics::surface_bounding_end_offset;
use kivi_scanner::zero_xdf_scan::scan_16bit_tables_auto_endian;
use kivituner::commands::{
    close_rom_document_inner, open_rom_document_bytes_inner,
};
use kivituner::AppState;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn corpus_root() -> Option<PathBuf> {
    match resolve_ecu_master_db_strict() {
        CorpusResolution::Available(p) => Some(p),
        CorpusResolution::NotConfigured => None,
    }
}

/// Reads `/proc/self/status` `(VmRSS_KiB, VmHWM_KiB)` on Linux; returns `None` elsewhere.
fn read_proc_mem_kib() -> Option<(u64, u64)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let mut rss = None;
    let mut hwm = None;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok());
        } else if let Some(rest) = line.strip_prefix("VmHWM:") {
            hwm = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok());
        }
    }
    Some((rss?, hwm.unwrap_or(rss?)))
}

fn mib_per_sec(bytes: usize, secs: f64) -> f64 {
    if secs <= 0.0 {
        return 0.0;
    }
    (bytes as f64 / (1024.0 * 1024.0)) / secs
}

#[test]
fn offline_synthetic_512k_ingest_diff_search_perf_smoke() {
    let rom = vec![0x5Au8; 524_288];
    let mem = ingest_binary(&rom).expect("ingest 512KB");
    let mut mod_rom = rom.clone();
    mod_rom[0x1000] = 0x99;
    let diff = compare_binaries(mem.as_slice(), &mod_rom, 16);
    assert_eq!(diff.len(), 1);
    let hits = mem.search_pattern(&[0x5A, 0x5A, 0x5A, 0x5A], 0, 16);
    assert_eq!(hits.len(), 16);
}

#[test]
#[ignore = "Requires external ECU_MASTER_DB corpus (run via Profile B)"]
fn external_corpus_stage9_performance_and_memory_benchmark() {
    let Some(root) = corpus_root() else {
        eprintln!("NOT_RUN_EXTERNAL_CORPUS: ECU_MASTER_DB not mounted");
        return;
    };

    // Representative real ROMs across all 6 size tiers (20 B .. 8 MiB) + optional paired XDF
    let targets: &[(&str, &str, Option<&str>)] = &[
        (
            "Tiny_256B_VAG_93C56",
            "02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/93C56.BIN",
            None,
        ),
        (
            "Small_48KB_Scoopy_K16",
            "01_MOTORCYCLES/HONDA/MATIC_BEAT_SCOOPY_GENIO/HONDA_SCOOPY_I_K16_H01_48KB_ORI.bin",
            Some("01_MOTORCYCLES/HONDA/MATIC_BEAT_SCOOPY_GENIO/Honda_38770-K16-901_Scoopy_64KB.xdf"),
        ),
        (
            "Medium_256KB_Suzuki_41G00",
            "01_MOTORCYCLES/SUZUKI/GSXR_1000_K5_K6_DENSO_32920_41G00/32920-41G00.bin",
            Some("01_MOTORCYCLES/SUZUKI/GSXR_1000_K5_K6_DENSO_32920_41G00/32920-41G00.xdf"),
        ),
        (
            "Large_512KB_GM_P01",
            "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/2002_Chevrolet_Silverado_Truck_Manual_LM7_5.bin",
            Some("02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/OS12212156 - 2002 512kB PCM - v6 - no password.xdf"),
        ),
        (
            "Large_1MB_VAG_ME7_8N0",
            "02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_MK4_1_8T_MOTRONIC_M383/8N0906018CB.bin",
            None,
        ),
        (
            "VeryLarge_2MB_Suzuki_48L20",
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin",
            Some("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf"),
        ),
        (
            "VeryLarge_4MB_Ford_SID209",
            "02_CARS/FORD/FORD_RANGER_EVEREST_FOCUS_COMMUNITY_DUMPS/Ford_everest_3_2_HW-EB3A-12B684-FC.MPC",
            None,
        ),
        (
            "Extended_7.5MB_BMW_B58",
            "02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/00003076501103_MapSwitchBase.bin",
            None,
        ),
        (
            "Extended_8MB_BMW_S63",
            "02_CARS/BMW/N63_S63_TWIN_TURBO_V8_A2L_XDF/00004ACF1EB405_original.bin",
            None,
        ),
    ];

    println!("\n=== STAGE 9 REAL-CORPUS PERFORMANCE BENCHMARK ===");
    println!(
        "{:<26} | {:>9} | {:>7} | {:>7} | {:>7} | {:>7} | {:>7} | {:>8} | {:>8} | {:>7}",
        "Sample", "Bytes", "Ingest", "Diff", "Search", "Csum", "ID", "Z3Scan", "BlindV3", "HexExp"
    );

    let mut blind_breakdown: Vec<String> = Vec::new();
    let mut xdf_rows: Vec<String> = Vec::new();
    let mut largest_rom: Vec<u8> = Vec::new();

    for (label, bin_rel, xdf_opt) in targets {
        let bytes = std::fs::read(Path::new(&root).join(bin_rel))
            .unwrap_or_else(|e| panic!("read {bin_rel}: {e}"));
        if bytes.len() > largest_rom.len() {
            largest_rom = bytes.clone();
        }

        // 1. Ingest + hashes
        let t = Instant::now();
        let mem = ingest_binary(&bytes).expect("ingest");
        let dt_ingest = t.elapsed().as_secs_f64();

        // 2. Diff (single byte edit in memory)
        let mut modified = bytes.clone();
        if !modified.is_empty() {
            let mid = modified.len() / 2;
            modified[mid] ^= 0x01;
        }
        let t = Instant::now();
        let _diff = compare_binaries(mem.as_slice(), &modified, 16);
        let dt_diff = t.elapsed().as_secs_f64();

        // 3. Pattern Search (4-byte unlikely needle -> scans entire ROM)
        let t = Instant::now();
        let _hits = mem.search_pattern(&[0xDE, 0xAD, 0xCA, 0xFE], 0, 128);
        let dt_search = t.elapsed().as_secs_f64();

        // 4. OEM Checksums
        let t = Instant::now();
        let _csums = auto_detect_oem_checksums(&bytes);
        let dt_csum = t.elapsed().as_secs_f64();

        // 5. ECU Identity Fingerprint
        let t = Instant::now();
        let fp = identify_ecu_rom(&bytes);
        let dt_id = t.elapsed().as_secs_f64();

        // 6. Zero-XDF Z3 16-bit table scan
        let t = Instant::now();
        let z3 = if bytes.len() >= 128 {
            scan_16bit_tables_auto_endian(&bytes, &[(16, 16), (12, 12), (8, 8)], 0, bytes.len())
        } else {
            Vec::new()
        };
        let dt_z3 = t.elapsed().as_secs_f64();

        // 7. Full Blind V3 + Sub-step Attribution
        let tx = Instant::now();
        let _xref = analyze_code_xrefs_for_rom(&bytes);
        let dt_xref = tx.elapsed().as_secs_f64();

        let tv2 = Instant::now();
        let _v2 = blind_discover_v2(&bytes, &BlindV2Options::default());
        let dt_v2 = tv2.elapsed().as_secs_f64();

        let tl = Instant::now();
        let _lim = scan_limiters(&bytes, false);
        let dt_lim = tl.elapsed().as_secs_f64();

        let td = Instant::now();
        let _dtc = scan_dtc_tables(&bytes, 10);
        let dt_dtc = td.elapsed().as_secs_f64();

        let tv3 = Instant::now();
        let rep = discover_blind_v3(&bytes, &BlindV3ScanOptions::default());
        let dt_v3 = tv3.elapsed().as_secs_f64();

        blind_breakdown.push(format!(
            "{label} ({} B): total={:.3}s [xref={:.3}s, v2={:.3}s, lim={:.3}s, dtc={:.3}s, z3={} tables, v3={}] (fp={})",
            bytes.len(),
            dt_v3,
            dt_xref,
            dt_v2,
            dt_lim,
            dt_dtc,
            z3.len(),
            rep.tables.len(),
            fp.family,
        ));

        // 8. Export (Intel HEX + swap/split when even)
        let t = Instant::now();
        let seg = [HexSegment {
            address: 0,
            data: bytes.clone(),
        }];
        let hex_out = export_intel_hex(&seg, None, 16).expect("ihex export");
        assert!(!hex_out.is_empty());
        if bytes.len() >= 2 && bytes.len().is_multiple_of(2) {
            let _ = swap_16bit_words(&bytes);
            let _ = split_odd_even_eprom(&bytes);
        }
        let dt_exp = t.elapsed().as_secs_f64();

        println!(
            "{:<26} | {:>9} | {:>6.1}ms | {:>6.1}ms | {:>6.1}ms | {:>6.1}ms | {:>6.1}ms | {:>7.1}ms | {:>7.2}s | {:>6.1}ms",
            label,
            bytes.len(),
            dt_ingest * 1000.0,
            dt_diff * 1000.0,
            dt_search * 1000.0,
            dt_csum * 1000.0,
            dt_id * 1000.0,
            dt_z3 * 1000.0,
            dt_v3,
            dt_exp * 1000.0,
        );

        // 9. XDF parse + hydrate + compat
        if let Some(xdf_rel) = xdf_opt {
            let xdf_bytes = std::fs::read(Path::new(&root).join(xdf_rel)).expect("read xdf");
            let txdf = Instant::now();
            let mut defs = parse_xdf_full_bytes(&xdf_bytes).expect("parse xdf");
            let dt_parse = txdf.elapsed().as_secs_f64();
            let thyd = Instant::now();
            hydrate_definitions_axes_from_rom(&mut defs, &bytes);
            let compat = evaluate_xdf_compatibility(&bytes, &defs, bin_rel, false, false);
            let dt_compat = thyd.elapsed().as_secs_f64();
            xdf_rows.push(format!(
                "{label}: xdf={}B maps={} parse={:.1}ms hydrate+compat={:.1}ms grade={:?}",
                xdf_bytes.len(),
                defs.maps.len(),
                dt_parse * 1000.0,
                dt_compat * 1000.0,
                compat.grade
            ));
        }

        let _ = mib_per_sec(bytes.len(), dt_ingest);
    }

    // 10. Repeated Open/Close Memory Stability Test (20 cycles on 8 MiB BMW S63 ROM)
    let mem_before = read_proc_mem_kib();
    let state = AppState::default();
    let t_cycles = Instant::now();
    for cycle in 0..20 {
        let doc_id = format!("stress_doc_{cycle}");
        open_rom_document_bytes_inner(
            Some(&doc_id),
            Some(&doc_id),
            None,
            &largest_rom,
            &state,
        )
        .expect("open 8MB doc");
        close_rom_document_inner(&doc_id, &state).expect("close 8MB doc");
    }
    let dt_cycles = t_cycles.elapsed().as_secs_f64();
    let mem_after = read_proc_mem_kib();

    println!("\n=== BLIND V3 SUB-STAGE BREAKDOWN ===");
    for line in &blind_breakdown {
        println!("  {line}");
    }
    println!("\n=== XDF PARSE + HYDRATE + COMPAT BENCHMARKS ===");
    for line in &xdf_rows {
        println!("  {line}");
    }
    println!(
        "\n=== REPEATED 8 MiB OPEN/CLOSE x20 MEMORY REPORT ===\n  elapsed={:.3}s ({:.1}ms/cycle)\n  proc_mem_kib_before={:?}\n  proc_mem_kib_after={:?}",
        dt_cycles,
        (dt_cycles / 20.0) * 1000.0,
        mem_before,
        mem_after
    );
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: targets.len(),
            discovered: targets.len(),
            valid: targets.len(),
            executed: blind_breakdown.len(),
            skipped: 0,
            failed: 0,
            missing: 0,
            duplicate_rows_skipped: 0,
        }
        .format_line("stage9_perf_and_memory")
    );
}

#[test]
#[ignore = "Requires external ECU_MASTER_DB corpus (run via Profile B)"]
fn external_corpus_stage9_blind_v3_8mb_profile() {
    let Some(root) = corpus_root() else {
        println!(
            "{}",
            CorpusRunSummary {
                state: CorpusTestState::NotRunExternalCorpus,
                expected: 1,
                discovered: 0,
                valid: 0,
                executed: 0,
                skipped: 0,
                failed: 0,
                missing: 0,
                duplicate_rows_skipped: 0,
            }
            .format_line("stage9_blind_v3_8mb_profile")
        );
        return;
    };
    let rom = std::fs::read(require_corpus_file(
        &root,
        "02_CARS/BMW/N63_S63_TWIN_TURBO_V8_A2L_XDF/00004ACF1EB405_original.bin",
    ))
    .expect("read 8 MiB BMW S63 ROM");

    let t = Instant::now();
    let (priors, v2_opts) = build_guided_blind_v2_options(&rom, true, None, None);
    let dt_priors = t.elapsed().as_secs_f64();

    let t = Instant::now();
    let discovered = blind_discover_v2(&rom, &v2_opts);
    let dt_v2_guided = t.elapsed().as_secs_f64();

    let t = Instant::now();
    let selected = select_top_blind_v2_candidates(discovered, None, false);
    let dt_select = t.elapsed().as_secs_f64();

    let t = Instant::now();
    let mcu_report = detect_mcu_arch(&rom);
    let xref_report = analyze_code_xrefs_for_rom(&rom);
    let identity_context = ClassifierIdentityContext::from_parts_with_xref(
        Some(priors.fingerprint.clone()),
        mcu_report.arch,
        Some(rom.len()),
        None,
        Some(&xref_report),
    );
    let rom_sha = sha256_hex(&rom);
    let rom_memory_map = analyze_rom_memory_map_with_xref(&rom, &[], Some(&xref_report));
    let mcu_assessment = assess_mcu_architecture(McuVerificationInput {
        artifact: OriginArtifact {
            artifact_id: format!("rom:{rom_sha}"),
            artifact_kind: ArtifactKind::RomBinary,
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
    let dt_context = t.elapsed().as_secs_f64();

    let t = Instant::now();
    let (db, _) = load_merged_v3_db_with_diagnostics(None);
    let classified_tables = blind_v2_candidates_to_enriched_tables_with_context(
        &rom,
        &selected,
        Some(&db),
        Some(identity_context.clone()),
    );
    let dt_classify = t.elapsed().as_secs_f64();

    let candidate_spans: Vec<(usize, usize)> = classified_tables
        .iter()
        .map(|(tbl, _, diag)| {
            let eb = usize::from(tbl.cell_bits.max(8) / 8).max(1);
            let end = surface_bounding_end_offset(
                tbl.address,
                tbl.rows,
                tbl.cols,
                eb,
                diag.is_column_major,
                tbl.major_stride_bits,
                tbl.minor_stride_bits,
            );
            (tbl.address, end.saturating_sub(tbl.address))
        })
        .collect();
    let confirm_ctx = BlindTableConfirmationContext {
        rom_len: rom.len(),
        rom_sha256: &rom_sha,
        identity_context: &identity_context,
        mcu_assessment: &mcu_assessment,
        rom_memory_map: &rom_memory_map,
        xref_report: Some(&xref_report),
        classifier_db: Some(&db),
        independent_candidate_spans: &candidate_spans,
        external_corroborators: &[],
        include_evidence_records: classified_tables.len() <= 256,
    };

    let t = Instant::now();
    let mut confirm_count = 0usize;
    for (tbl, cls, diag) in &classified_tables {
        let _ = evaluate_blind_table_confirmation_with_diagnostics(
            tbl,
            cls.as_ref(),
            &confirm_ctx,
            Some(diag),
        );
        confirm_count += 1;
    }
    let dt_confirm = t.elapsed().as_secs_f64();

    println!(
        "\n=== STAGE 9 BLIND V3 8 MiB BMW_S63 INTERNAL PROFILE ===\n  priors={:.3}s extra_shapes={}\n  v2_guided(curves={}, 8b={}, 32b={})={:.3}s select={:.3}s selected={}\n  context_and_memmap(regions={})={:.3}s\n  classify({} tables)={:.3}s\n  confirm({} tables)={:.3}s",
        dt_priors,
        priors.preferred_shapes.len(),
        v2_opts.include_curves,
        v2_opts.include_8bit,
        v2_opts.include_32bit,
        dt_v2_guided,
        dt_select,
        selected.len(),
        rom_memory_map.regions.len(),
        dt_context,
        classified_tables.len(),
        dt_classify,
        confirm_count,
        dt_confirm,
    );
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: 1,
            discovered: 1,
            valid: 1,
            executed: 1,
            skipped: 0,
            failed: 0,
            missing: 0,
            duplicate_rows_skipped: 0,
        }
        .format_line("stage9_blind_v3_8mb_profile")
    );
}
