//! Stage 8: Real-Corpus Desktop AppState Workflow End-to-End Test.
//!
//! Exercises the complete desktop analysis & offline edit lifecycle on optional
//! external read-only corpus pairs (`ECU_MASTER_DB`), exporting strictly to
//! `std::env::temp_dir()` and verifying byte-for-byte source immutability:
//! Open ROM -> ECU ID -> Blind V3 scan -> Open XDF -> Map extract & interp ->
//! Offline cell patch -> Undo/Redo & Diff -> OEM Checksum inspect -> EPROM
//! Split/Merge & Word Swap -> Export `.bin` to `/tmp` -> Reopen exported `.bin`.

use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_strict, CorpusResolution, CorpusRunSummary,
    CorpusTestState,
};
use kivi_core::hash::compute_hashes;
use kivi_diff::engine::compare_binaries;
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivituner::commands::{
    auto_detect_oem_checksums_inner, extract_map_matrix_inner, fingerprint_ecu_rom_inner,
    get_workspace_maps_inner, interpolate_map_at_inner, load_xdf_workspace_checked_inner,
    merge_odd_even_eprom_inner, open_rom_document_bytes_inner, patch_map_cells_inner,
    redo_rom_edit_inner, save_bin_data_inner, split_odd_even_eprom_inner, swap_16bit_words_inner,
    undo_rom_edit_inner, CellWriteInput,
};
use kivituner::AppState;
use std::path::PathBuf;

fn corpus_root() -> Option<PathBuf> {
    match resolve_ecu_master_db_strict() {
        CorpusResolution::Available(p) => Some(p),
        CorpusResolution::NotConfigured => None,
    }
}

#[test]
#[ignore = "Requires external ECU_MASTER_DB corpus (run via Profile B)"]
fn external_corpus_stage8_full_desktop_workflow_e2e() {
    let Some(root) = corpus_root() else {
        println!(
            "{}",
            CorpusRunSummary {
                state: CorpusTestState::NotRunExternalCorpus,
                expected: 2,
                discovered: 0,
                valid: 0,
                executed: 0,
                skipped: 0,
                failed: 0,
                missing: 0,
                duplicate_rows_skipped: 0,
            }
            .format_line("stage8_real_corpus_workflow_e2e")
        );
        return;
    };

    let fixtures = [
        (
            "Honda_CBR250RR_K64_N04",
            "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250R_CBR250RR/38770-K64-N04.bin",
            "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf",
        ),
        (
            "GM_P01_Silverado_12212156",
            "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/2002_Chevrolet_Silverado_Truck_Manual_LM7_5.bin",
            "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/OS12212156 - 2002 512kB PCM - v6 - no password.xdf",
        ),
    ];

    for (label, bin_rel, xdf_rel) in fixtures {
        let bin_path = require_corpus_file(&root, bin_rel);
        let xdf_path = require_corpus_file(&root, xdf_rel);
        let orig_bytes = std::fs::read(&bin_path).expect("read corpus bin");
        let orig_sha = compute_hashes(&orig_bytes).sha256;
        let xdf_text = std::fs::read_to_string(&xdf_path).expect("read corpus xdf");

        let state = AppState::default();

        // 1. Open ROM in Tauri document session
        let summary = open_rom_document_bytes_inner(
            Some(label),
            Some(label),
            None,
            &orig_bytes,
            &state,
        )
        .expect("open_rom_document_bytes_inner");
        assert_eq!(summary.active_doc_id.as_deref(), Some(label));

        // 2. ECU identification & OEM checksum inspect
        let fp = fingerprint_ecu_rom_inner(None, &state).expect("fingerprint_ecu_rom_inner");
        assert!(!fp.family.is_empty());
        let oem_csums = auto_detect_oem_checksums_inner(None, &state)
            .expect("auto_detect_oem_checksums_inner");

        // 3. Blind V3 discovery check (pure ROM-only)
        let blind_rep = discover_blind_v3(&orig_bytes, &BlindV3ScanOptions::default());
        assert!(!blind_rep.tables.is_empty(), "{label} blind V3 should detect tables");

        // 4. Open XDF (checked, falling back cleanly with force_apply if community mismatch exists)
        let xdf_payload = match load_xdf_workspace_checked_inner(&xdf_text, Some(xdf_rel), false, &state) {
            Ok(p) => p,
            Err(_) => load_xdf_workspace_checked_inner(&xdf_text, Some(xdf_rel), true, &state)
                .expect("force load_xdf_workspace_checked_inner"),
        };
        assert!(!xdf_payload.maps.is_empty(), "{label} should load XDF maps");

        // 5. Extract real 2D+ writable map & interpolate when >= 2x2 axes are monotonic
        let ws_maps = get_workspace_maps_inner(&state).expect("get_workspace_maps_inner");
        let target_map = ws_maps
            .iter()
            .find(|m| !m.read_only && m.rows >= 2 && m.cols >= 2 && m.address > 0 && m.address < orig_bytes.len())
            .expect("find writable >=2x2 map");
        let mat_before = extract_map_matrix_inner(target_map, &state).expect("extract_map_matrix");
        assert_eq!(mat_before.len(), target_map.rows);

        // Exercise backend interpolation (either succeeds on valid monotonic axes or returns typed error)
        let _interp_res = interpolate_map_at_inner(&target_map.id, 1500.0, 50.0, &state);

        // 6. Offline in-memory patch -> diff -> undo -> redo
        let new_val = mat_before[0][0] + 1.0;
        let patch_out = patch_map_cells_inner(
            target_map,
            &[CellWriteInput {
                row: 0,
                col: 0,
                value: new_val,
            }],
            Some("Stage8 offline test edit"),
            &state,
        )
        .expect("patch_map_cells");
        assert!(patch_out.undo.can_undo);

        let edited_bytes = save_bin_data_inner(&state).expect("save_bin_data");
        let diff_regions = compare_binaries(&orig_bytes, &edited_bytes, 16);
        assert!(!diff_regions.is_empty(), "{label} diff must show offline cell patch");

        undo_rom_edit_inner(&state).expect("undo_rom_edit");
        let undone_bytes = save_bin_data_inner(&state).expect("save after undo");
        assert_eq!(undone_bytes, orig_bytes, "undo must restore exact original ROM");

        redo_rom_edit_inner(&state).expect("redo_rom_edit");
        let redone_bytes = save_bin_data_inner(&state).expect("save after redo");
        assert_eq!(redone_bytes, edited_bytes, "redo must restore patched ROM");

        // 7. Stage 7 EPROM split/merge & 16-bit word-swap roundtrip on active workspace ROM
        let swapped = swap_16bit_words_inner(None, &state).expect("swap_16bit_words");
        let unswapped = swap_16bit_words_inner(Some(swapped), &state).expect("unswap");
        assert_eq!(unswapped, redone_bytes);

        let split = split_odd_even_eprom_inner(None, &state).expect("split_odd_even_eprom");
        let merged = merge_odd_even_eprom_inner(&split.even_lo, &split.odd_hi).expect("merge");
        assert_eq!(merged, redone_bytes);

        // 8. Export modified ROM strictly to /tmp and reload into a fresh AppState tab
        let tmp_out = std::env::temp_dir().join(format!("kivituner_stage8_{label}.bin"));
        std::fs::write(&tmp_out, &redone_bytes).expect("write /tmp export");
        let reloaded_bytes = std::fs::read(&tmp_out).expect("read /tmp export");
        let _ = std::fs::remove_file(&tmp_out);

        let state2 = AppState::default();
        open_rom_document_bytes_inner(Some("reopened"), Some("reopened"), None, &reloaded_bytes, &state2)
            .expect("reopen exported .bin");
        let reopened_bytes = save_bin_data_inner(&state2).expect("read reopened");
        assert_eq!(
            compute_hashes(&reopened_bytes).sha256,
            compute_hashes(&redone_bytes).sha256
        );

        // 9. Assert read-only corpus source file remained untouched
        let current_disk_sha = compute_hashes(&std::fs::read(&bin_path).expect("re-read disk bin")).sha256;
        assert_eq!(current_disk_sha, orig_sha, "source corpus file modified!");

        println!(
            "STAGE8_WORKFLOW_PASS {}: fp={} oem_csums={} blind_tables={} xdf_maps={} diff_regions={}",
            label,
            fp.family,
            oem_csums.len(),
            blind_rep.tables.len(),
            xdf_payload.maps.len(),
            diff_regions.len()
        );
    }
    println!(
        "{}",
        CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: fixtures.len(),
            discovered: fixtures.len(),
            valid: fixtures.len(),
            executed: fixtures.len(),
            skipped: 0,
            failed: 0,
            missing: 0,
            duplicate_rows_skipped: 0,
        }
        .format_line("stage8_real_corpus_workflow_e2e")
    );
}
