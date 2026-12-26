//! Stage C reliability, scale (up to 64 MiB), checksum freshness, bounded worker,
//! XML depth guard, and hardened atomic Save As regression tests.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::{Duration, Instant};

use kivi_checksum::compute_crc32;
use kivi_core::hash::compute_hashes;
use kivi_core::ingest::MAX_BINARY_SIZE;
use kivi_core::memory_map::MemoryMap;

use crate::app::DisplayMode;
use crate::document::{ChecksumFreshness, DocumentSession};
use crate::file_workflow::{
    build_synthetic_xdf_with_categories, load_bin_from_path, save_shadow_as, AsyncFileLoader,
    FileError, LoadPayload, SaveError,
};
use crate::xdf_import::{parse_xdf_bytes_validated, MAX_XML_NESTING_DEPTH};

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kivituner-6b3-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn large_rom_undo_redo_defers_hashing_and_matches_reference_hashes() {
    let (rom_vec, xdf_xml) = build_synthetic_xdf_with_categories(16 * 1024 * 1024, 256);
    let (defs, report) = parse_xdf_bytes_validated(xdf_xml.as_bytes(), &rom_vec).expect("xdf");
    let mut s = DocumentSession::from_loaded_bin(
        "SYNTH-16M.bin",
        None,
        MemoryMap::new(rom_vec),
        defs,
        Some(report),
        10,
    );
    assert_eq!(s.checksum_freshness(), ChecksumFreshness::Verified);
    let orig_crc = s.original_crc32();
    let orig_sha = s.original_sha256().to_owned();

    // Edit 1 cell -> Deferred freshness, verified accessors return None (no stale digest!).
    s.edit_map_cell_text(0, 0, 0, "12.5", DisplayMode::Eng)
        .expect("edit");
    assert_eq!(s.checksum_freshness(), ChecksumFreshness::Deferred);
    assert_eq!(s.shadow_crc32_verified(), None);
    assert_eq!(s.shadow_sha256_verified(), None);
    assert_eq!(s.unique_shadow_bytes(), 4096);

    // Undo and redo stay completely free of full-ROM hashing.
    let t0 = Instant::now();
    s.undo().expect("undo");
    let undo_dt = t0.elapsed();
    assert!(
        undo_dt < Duration::from_millis(50),
        "16 MiB undo regressed to eager full-ROM hash: {undo_dt:?}"
    );
    assert!(!s.is_dirty());
    assert_eq!(s.checksum_freshness(), ChecksumFreshness::Verified);
    assert_eq!(s.shadow_crc32_verified(), Some(orig_crc));
    assert_eq!(s.shadow_sha256_verified(), Some(orig_sha.as_str()));

    let t1 = Instant::now();
    s.redo().expect("redo");
    let redo_dt = t1.elapsed();
    assert!(
        redo_dt < Duration::from_millis(50),
        "16 MiB redo regressed to eager full-ROM hash: {redo_dt:?}"
    );
    assert_eq!(s.checksum_freshness(), ChecksumFreshness::Deferred);

    // Randomized deterministic edit/undo/redo/revert sequence matches independent full hash.
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_u64 = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..32 {
        match next_u64() % 5 {
            0 | 1 => {
                let off = (next_u64() as usize) % (16 * 1024 * 1024);
                let val = (next_u64() & 0xFF) as u8;
                let _ = s.edit_hex_byte(off, val);
            }
            2 => {
                let _ = s.undo();
            }
            3 => {
                let _ = s.redo();
            }
            _ => {
                let _ = s.revert_all();
            }
        }
        if !s.is_dirty() {
            assert_eq!(s.checksum_freshness(), ChecksumFreshness::Verified);
            assert_eq!(s.shadow_crc32_verified(), Some(orig_crc));
        }
    }
    s.ensure_checksums();
    assert_eq!(s.checksum_freshness(), ChecksumFreshness::Verified);
    let full_slice = s.shadow().as_slice();
    let ref_crc = compute_crc32(full_slice);
    let ref_sha = compute_hashes(full_slice).sha256;
    assert_eq!(s.shadow_crc32_verified(), Some(ref_crc));
    assert_eq!(s.shadow_sha256_verified(), Some(ref_sha.as_str()));
}

#[test]
fn dataset_boundaries_through_64mib_and_oversized_rejection() {
    let dir = tmp_dir("64m");
    let exact_32m = dir.join("exact-32m.bin");
    let exact_64m = dir.join("exact-64m.bin");
    let over_64m = dir.join("over-64m.bin");

    // Use sparse file creation where supported to test exact boundary metadata & reads quickly.
    let f32 = fs::File::create(&exact_32m).unwrap();
    f32.set_len(32 * 1024 * 1024).unwrap();
    drop(f32);
    let f64 = fs::File::create(&exact_64m).unwrap();
    f64.set_len(MAX_BINARY_SIZE as u64).unwrap();
    drop(f64);
    let fov = fs::File::create(&over_64m).unwrap();
    fov.set_len(MAX_BINARY_SIZE as u64 + 1).unwrap();
    drop(fov);

    let cancel = AtomicBool::new(false);
    let prog = AtomicU64::new(0);
    let tot = AtomicU64::new(0);

    let (rom32, _) = load_bin_from_path(&exact_32m, &cancel, &prog, &tot).expect("32 MiB ok");
    assert_eq!(rom32.len(), 32 * 1024 * 1024);
    drop(rom32);

    let (rom64, _) = load_bin_from_path(&exact_64m, &cancel, &prog, &tot).expect("64 MiB ok");
    assert_eq!(rom64.len(), MAX_BINARY_SIZE);
    drop(rom64);

    assert!(matches!(
        load_bin_from_path(&over_64m, &cancel, &prog, &tot),
        Err(FileError::TooLarge { .. })
    ));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn xml_nesting_depth_guard_and_bounded_single_worker_loader() {
    let rom = vec![0u8; 512];
    let depth = MAX_XML_NESTING_DEPTH + 12;
    let mut xml = String::new();
    for _ in 0..depth {
        xml.push_str("<a>");
    }
    for _ in 0..depth {
        xml.push_str("</a>");
    }
    let err = parse_xdf_bytes_validated(xml.as_bytes(), &rom).expect_err("deep XML rejected");
    assert!(err.contains("nesting depth"), "unexpected err: {err}");

    // Unclosed comment rejected cleanly before DOM parsing.
    assert!(parse_xdf_bytes_validated(b"<XDFFORMAT><!-- unclosed", &rom).is_err());

    // Bounded single worker handles 10 rapid requests with spawn_count == 1.
    let dir = tmp_dir("worker");
    let mut paths = Vec::new();
    for i in 0..10 {
        let p = dir.join(format!("r{i}.bin"));
        fs::write(&p, vec![i as u8; 4096]).unwrap();
        paths.push(p);
    }
    let mut loader = AsyncFileLoader::default();
    for p in &paths {
        let _ = loader.start_load_bin(p.clone());
    }
    assert_eq!(loader.worker_spawn_count(), 1);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut final_name = None;
    while Instant::now() < deadline {
        if let Some(Ok(LoadPayload::Bin { name, .. })) = loader.poll() {
            final_name = Some(name);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(final_name.as_deref(), Some("r9.bin"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_as_rejects_hardlink_aliases_symlinked_ancestors_and_cleans_up_temp_files() {
    let dir = tmp_dir("save-harden");
    let real_dir = dir.join("real");
    fs::create_dir_all(&real_dir).unwrap();
    let src = real_dir.join("stock.bin");
    let orig = vec![0x5Au8; 4096];
    fs::write(&src, &orig).unwrap();
    let shadow = MemoryMap::new(vec![0x77u8; 4096]);

    #[cfg(unix)]
    {
        // 1. Hard-link alias of immutable source must be rejected even with overwrite=true.
        let hard = real_dir.join("stock-alias.bin");
        fs::hard_link(&src, &hard).unwrap();
        assert_eq!(
            save_shadow_as(&shadow, Some(&src), &hard, true),
            Err(SaveError::SourceOverwriteForbidden)
        );
        // 2. Symlinked ancestor directory rejected at any depth.
        let sym_parent = dir.join("sym_parent");
        std::os::unix::fs::symlink(&real_dir, &sym_parent).unwrap();
        let nested = sym_parent.join("sub");
        fs::create_dir_all(real_dir.join("sub")).unwrap();
        assert_eq!(
            save_shadow_as(&shadow, Some(&src), &nested.join("out.bin"), false),
            Err(SaveError::SymlinkForbidden)
        );
    }

    // 3. No-clobber write succeeds once and rejects second call cleanly with zero leftover .part files.
    let out = real_dir.join("out.bin");
    assert_eq!(
        save_shadow_as(&shadow, Some(&src), &out, false).unwrap(),
        4096
    );
    assert!(matches!(
        save_shadow_as(&shadow, Some(&src), &out, false),
        Err(SaveError::TargetExists(_))
    ));
    let leftover_parts = fs::read_dir(&real_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .count();
    assert_eq!(leftover_parts, 0, "no temp .part files may remain");
    assert_eq!(fs::read(&src).unwrap(), orig);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cross_platform_root_exemptions_and_streaming_crc_parity_hold() {
    use crate::file_save::is_exempt_root_ancestor_for_os;
    use crate::hash_worker::streaming_crc32_and_mod256;

    assert!(is_exempt_root_ancestor_for_os(
        "macos",
        std::path::Path::new("/var")
    ));
    assert!(is_exempt_root_ancestor_for_os(
        "macos",
        std::path::Path::new("/tmp")
    ));
    assert!(is_exempt_root_ancestor_for_os(
        "macos",
        std::path::Path::new("/etc")
    ));
    assert!(!is_exempt_root_ancestor_for_os(
        "macos",
        std::path::Path::new("/var/folders/user")
    ));
    assert!(!is_exempt_root_ancestor_for_os(
        "linux",
        std::path::Path::new("/var")
    ));
    assert!(is_exempt_root_ancestor_for_os(
        "linux",
        std::path::Path::new("/")
    ));
    assert!(is_exempt_root_ancestor_for_os(
        "windows",
        std::path::Path::new("C:\\")
    ));

    let mut data = vec![0x33u8; 600 * 1024];
    for (i, b) in data.iter_mut().enumerate().step_by(97) {
        *b = (i as u8).wrapping_mul(31);
    }
    let expected_crc = kivi_checksum::compute_crc32(&data);
    let expected_mod = kivi_checksum::sum_modulo_256(&data);
    let mem = MemoryMap::new(data);
    assert_eq!(
        streaming_crc32_and_mod256(&mem),
        (expected_crc, expected_mod)
    );
    assert_eq!(mem.flat_cache_bytes(), 0);
}

#[test]
fn formats_import_reuses_definitions_to_workspace_maps_including_constants() {
    let rom = vec![0x11u8; 1024];
    let ini = "[Constants]\nreqFuel = scalar, U16, 16, \"ms\", 0.1, 0, 0, 100, 1\n";
    let (defs, _rep) = crate::formats_import::parse_ecu_ini_str_validated(ini, &rom).expect("ini");
    assert!(
        defs.iter().any(|d| d.name == "reqFuel"),
        "expected constant reqFuel to be preserved by definitions_to_workspace_maps"
    );
}

#[test]
fn phase1_fixed_ui_actions_and_draft_refresh_work() {
    use lutara::{ElementId, Ui};

    let mut app = crate::app::PilotApp::new();
    let mut ui = Ui::default();

    // 1. matrix_tools/properties opens draft populated with the selected map.
    app.selected_map = 0;
    let target_name = app.session.defs[0].name.clone();
    assert!(app.activate_no_rebuild(ElementId::button("matrix_tools", "properties"), &mut ui));
    assert_eq!(app.active_modal, Some(crate::app::ModalKind::MapProperties));
    assert_eq!(app.parity.map_draft.name, target_name);
    app.active_modal = None;

    // 2. scalar_hdr/sc_revert reverts edited scalar back to stock.
    let scalar_idx = app
        .session
        .defs
        .iter()
        .position(|d| d.rows == 1 && d.cols == 1 && !d.read_only)
        .expect("editable scalar map");
    app.selected_map = scalar_idx;
    let addr = app.session.defs[scalar_idx].address;
    let orig_byte = app.session.shadow().read_window_vec(addr, 1)[0];
    let _ = app.session.edit_hex_byte(addr, orig_byte ^ 0x0F);
    assert!(app.session.map_changed_cell_count(scalar_idx) > 0);
    assert!(app.activate_no_rebuild(ElementId::button("scalar_hdr", "sc_revert"), &mut ui));
    assert_eq!(app.session.map_changed_cell_count(scalar_idx), 0);

    // 3. cat_search/cat_go reports match count toast cleanly.
    app.catalogue_tab = crate::app::CatalogueTab::EcuFamilies;
    app.catalogue_query = "Bosch".to_owned();
    assert!(app.activate_no_rebuild(ElementId::button("cat_search", "cat_go"), &mut ui));
    let toast = app.parity.toast.as_ref().expect("search toast");
    assert!(
        toast.text.contains("2 matching"),
        "unexpected toast: {}",
        toast.text
    );

    // 4. scanner_items/cand_add promotes discovered candidate into session defs.
    app.domain
        .scanner_results
        .push(crate::scanner_engine::DomainScanCandidate {
            id: "scan_test_1".to_owned(),
            address: 0x0200,
            rows: 2,
            cols: 2,
            dtype: kivi_core::types::DType::U8,
            endian: kivi_core::types::Endian::Big,
            confidence: 90,
            label: "ScannedTestMap".to_owned(),
            category: "Discovered".to_owned(),
            is_curve: false,
            source: "blind",
        });
    let before_defs = app.session.defs.len();
    assert!(app.activate_no_rebuild(
        ElementId::button("scanner_items", "cand_add").keyed(1),
        &mut ui
    ));
    assert_eq!(app.session.defs.len(), before_defs + 1);
    assert_eq!(app.session.defs[app.selected_map].name, "ScannedTestMap");

    // 5. empty_actions/synth_1m loads 1 MiB synthetic ROM + 512 definitions cleanly.
    assert!(app.activate_no_rebuild(ElementId::button("empty_actions", "synth_1m"), &mut ui));
    assert_eq!(app.session.original().len(), 1024 * 1024);
    assert_eq!(app.session.defs.len(), 512);
}
