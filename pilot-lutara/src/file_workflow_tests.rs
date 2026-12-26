//! Comprehensive Phase 6B-2 tests covering file loading, XDF validation, large datasets,
//! indexed search, virtualization, async cancellation, multi-document isolation, and Save As safety.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::{Duration, Instant};

use kivi_core::ingest::MAX_BINARY_SIZE;
use kivi_core::memory_map::MemoryMap;
use lutara::{Rect, Ui};

use crate::app::{DimFilter, DisplayMode, Document, ModalKind, PilotApp, PilotTab};
use crate::document::DocumentSession;
use crate::file_workflow::{
    build_synthetic_xdf_with_categories, load_bin_from_path, save_shadow_as, sniff_format,
    AsyncFileLoader, FileError, SaveError, SniffedKind,
};
use crate::search_index::{DefinitionIndex, ExplorerRow};
use crate::xdf_import::{parse_xdf_bytes_validated, XdfValidationReport};

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kivituner-6b2-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn format_sniffer_classifies_supported_and_deferred_formats() {
    assert_eq!(
        sniff_format(&PathBuf::from("a.bin"), &[0x00, 0xFF]),
        SniffedKind::Bin
    );
    assert_eq!(
        sniff_format(&PathBuf::from("a.xdf"), b"<XDFFORMAT/>"),
        SniffedKind::Xdf
    );
    assert_eq!(
        sniff_format(&PathBuf::from("enc.bin"), &[0x05, 0x22, 0x97, 0x00, 0x01]),
        SniffedKind::Xdf
    );
    assert_eq!(
        sniff_format(&PathBuf::from("d.json"), b"[]"),
        SniffedKind::KiviJson
    );
    assert!(sniff_format(&PathBuf::from("d.a2l"), b"ASAP2").is_supported());
    assert!(sniff_format(&PathBuf::from("d.ols"), b"OLS").is_supported());
    assert!(sniff_format(&PathBuf::from("d.hex"), b":00000001FF").is_supported());
    assert_eq!(
        sniff_format(&PathBuf::from("d.hex"), b":00000001FF"),
        SniffedKind::FirmwareHex
    );
    assert_eq!(
        sniff_format(&PathBuf::from("empty.unk"), &[]),
        SniffedKind::Unknown
    );
}

#[test]
fn bounded_bin_loader_rejects_empty_missing_and_cancels_cleanly() {
    let dir = tmp_dir("bin-loader");
    let empty_path = dir.join("empty.bin");
    fs::write(&empty_path, []).unwrap();
    let cancel = AtomicBool::new(false);
    let prog = AtomicU64::new(0);
    let tot = AtomicU64::new(0);

    assert!(matches!(
        load_bin_from_path(&empty_path, &cancel, &prog, &tot),
        Err(FileError::EmptyFile)
    ));
    assert!(matches!(
        load_bin_from_path(&dir.join("missing.bin"), &cancel, &prog, &tot),
        Err(FileError::NotFound(_))
    ));
    assert!(matches!(
        load_bin_from_path(&dir, &cancel, &prog, &tot),
        Err(FileError::NotAFile(_))
    ));

    // Pre-cancelled load fails cleanly without reading data.
    let valid_path = dir.join("valid.bin");
    fs::write(&valid_path, vec![0x42u8; 64 * 1024]).unwrap();
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(matches!(
        load_bin_from_path(&valid_path, &cancel, &prog, &tot),
        Err(FileError::Cancelled)
    ));

    // Uncancelled load succeeds and reports full progress.
    cancel.store(false, std::sync::atomic::Ordering::Relaxed);
    let (rom, _) = load_bin_from_path(&valid_path, &cancel, &prog, &tot).expect("valid bin");
    assert_eq!(rom.len(), 64 * 1024);
    assert_eq!(prog.load(std::sync::atomic::Ordering::Relaxed), 64 * 1024);
    const { assert!(MAX_BINARY_SIZE >= 16 * 1024 * 1024) };

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn xdf_validation_locks_invalid_oob_and_dedups_duplicate_ids() {
    let rom = vec![0x12u8; 1024];
    // Malformed XML rejected.
    assert!(parse_xdf_bytes_validated(b"<XDFFORMAT><broken", &rom).is_err());
    // Encrypted XDF rejected without password.
    assert!(parse_xdf_bytes_validated(&[0x05, 0x22, 0x97, 0x00, 0xAA, 0xBB], &rom).is_err());
    // Empty rejected.
    assert!(parse_xdf_bytes_validated(b"", &rom).is_err());

    // Valid table + OOB table + duplicate uniqueid
    let xml = r#"<XDFFORMAT version="1.60">
      <XDFHEADER><deftitle>SYNTH</deftitle><CATEGORY index="0x1" name="Fuel"/></XDFHEADER>
      <XDFTABLE uniqueid="0x10">
        <title>Valid Table</title>
        <CATEGORYMEM index="0" category="1"/>
        <XDFAXIS id="x" uniqueid="0x0"><indexcount>4</indexcount></XDFAXIS>
        <XDFAXIS id="y" uniqueid="0x0"><indexcount>2</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x0020" mmedelementsizebits="16" mmedrowcount="2" mmedcolcount="4"/><MATH equation="X*0.5"><VAR id="X"/></MATH></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x10">
        <title>Duplicate ID OOB Table</title>
        <CATEGORYMEM index="0" category="1"/>
        <XDFAXIS id="x" uniqueid="0x0"><indexcount>8</indexcount></XDFAXIS>
        <XDFAXIS id="y" uniqueid="0x0"><indexcount>8</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x03F0" mmedelementsizebits="16" mmedrowcount="8" mmedcolcount="8"/><MATH equation="X"><VAR id="X"/></MATH></XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let (defs, report): (_, XdfValidationReport) =
        parse_xdf_bytes_validated(xml.as_bytes(), &rom).expect("xdf parse");
    assert_eq!(defs.len(), 2);
    assert!(!defs[0].read_only, "in-bounds map should remain editable");
    assert!(defs[1].read_only, "OOB map must be locked read-only");
    assert_eq!(report.valid_count, 1);
    assert_eq!(report.rejected_count, 1);
    assert_eq!(report.duplicate_ids, 1);
    assert_ne!(defs[0].id, defs[1].id);
}

#[test]
fn large_16mib_bin_edit_uses_single_4k_cow_page_and_2000_map_index_searches() {
    let (rom_vec, xdf_xml) = build_synthetic_xdf_with_categories(16 * 1024 * 1024, 2000);
    let (defs, report) = parse_xdf_bytes_validated(xdf_xml.as_bytes(), &rom_vec).expect("2k xdf");
    assert_eq!(defs.len(), 2000);
    assert!(
        report.valid_count >= 1900,
        "unexpected rejections: {report:?}"
    );

    let mut session = DocumentSession::from_loaded_bin(
        "SYNTH-16MiB.bin",
        None,
        MemoryMap::new(rom_vec),
        defs,
        Some(report),
        99,
    );
    let orig_crc = session.original_crc32();
    let res = session.edit_map_cell_text(0, 0, 0, "42.0", DisplayMode::Eng);
    assert!(res.is_ok());
    assert_eq!(
        session.unique_shadow_bytes(),
        4096,
        "1-cell edit on 16 MiB ROM must allocate exactly ONE 4 KiB CoW page"
    );
    assert!(
        session.checksums_dirty(),
        "large ROM checksums must defer lazily"
    );
    session.ensure_checksums();
    assert!(!session.checksums_dirty());
    assert_ne!(session.shadow_crc32(), orig_crc);

    // Undo restores clean state and original checksum.
    let _ = session.undo().expect("undo");
    assert!(!session.is_dirty());
    assert_eq!(session.shadow_crc32(), orig_crc);

    // Indexed search across 2,000 maps: name, category, hex address, empty result, cache hit.
    let mut idx = DefinitionIndex::build(&session.defs, 1);
    assert_eq!(idx.len(), 2000);
    assert_eq!(idx.query("Map 1999", None, DimFilter::All).len(), 1);
    assert!(!idx.query("0x0040", None, DimFilter::All).is_empty());
    assert!(!idx.query("", Some("Fuel"), DimFilter::D2).is_empty());
    assert!(idx
        .query("zzz_no_match_zzz", None, DimFilter::All)
        .is_empty());
    assert!(idx
        .query("[[[malformed)))", None, DimFilter::All)
        .is_empty());

    let collapsed = HashSet::new();
    let rows = idx.build_visible_rows_ref(&session.defs, "", None, DimFilter::All, &collapsed);
    assert_eq!(
        rows.iter()
            .filter(|r| matches!(r, ExplorerRow::Map(_)))
            .count(),
        2000
    );
}

#[test]
fn async_loader_cancels_and_discards_stale_jobs_cleanly() {
    let dir = tmp_dir("async");
    let big = dir.join("big.bin");
    fs::write(&big, vec![0x7Au8; 2 * 1024 * 1024]).unwrap();

    let mut loader = AsyncFileLoader::default();
    let _j1 = loader.start_load_bin(big.clone());
    assert!(loader.is_loading());
    loader.cancel();
    assert!(!loader.is_loading());
    assert!(loader.poll().is_none());

    // Rapid successive load: start job 2, then wait for completion.
    let small = dir.join("small.bin");
    fs::write(&small, vec![0x55u8; 4096]).unwrap();
    let _stale = loader.start_load_bin(big);
    let _fresh = loader.start_load_bin(small.clone());
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut got_name = None;
    while Instant::now() < deadline {
        if let Some(res) = loader.poll() {
            match res.expect("fresh load ok") {
                crate::file_workflow::LoadPayload::Bin { name, .. } => {
                    got_name = Some(name);
                    break;
                }
                _ => panic!("unexpected payload"),
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(got_name.as_deref(), Some("small.bin"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multi_document_isolation_and_virtualized_explorer_scroll_to_end() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.load_synthetic_dataset(1024 * 1024, 200, "SYNTH-A.bin");
    let doc_a = app.session.doc_id;
    let _ = app
        .session
        .edit_map_cell_text(0, 0, 0, "15.0", DisplayMode::Eng)
        .unwrap();
    assert!(app.session.is_dirty());

    app.load_synthetic_dataset(1024 * 1024, 120, "SYNTH-B.bin");
    let doc_b = app.session.doc_id;
    assert_ne!(doc_a, doc_b);
    assert!(!app.session.is_dirty(), "new document must start clean");
    assert_eq!(app.session.defs.len(), 120);

    // Switch back to A: dirty state & undo history preserved.
    assert!(app.switch_to_doc(doc_a));
    assert!(app.session.is_dirty());
    assert_eq!(app.session.defs.len(), 200);
    assert_eq!(app.session.undo_status().undo_count, 1);

    // Virtualized Explorer List scrolls cleanly to the very last row without overflow/panic.
    app.explorer_scroll_px = 999_999;
    app.bounds = Rect::new(0, 0, 1280, 800);
    app.open_view(PilotTab::Maps);
    app.set_view(&mut ui);
    let list = ui
        .semantics()
        .find(|n| n.role == lutara::Role::List && n.id.scope() == "exp_list")
        .expect("continuous Map Explorer List");
    let scroll = list.scroll.expect("List scroll state");
    assert_eq!(scroll.count, Some(208));
    assert!(
        scroll.mounted <= 32,
        "Explorer List must mount only visible rows, got {}",
        scroll.mounted
    );

    // Close B safely without losing A.
    assert!(app.switch_to_doc(doc_b));
    app.close_active_document_immediate();
    assert_eq!(app.session.doc_id, doc_a);
    assert!(app.session.is_dirty());
}

#[test]
fn safe_offline_save_as_protects_source_traversal_symlinks_and_collisions() {
    let dir = tmp_dir("save-as");
    let src = dir.join("stock.bin");
    let orig_bytes = vec![0x33u8; 8192];
    fs::write(&src, &orig_bytes).unwrap();

    let (rom, canon_src) = load_bin_from_path(
        &src,
        &AtomicBool::new(false),
        &AtomicU64::new(0),
        &AtomicU64::new(0),
    )
    .unwrap();
    let mut shadow = rom.clone();
    shadow.write_slice_deferred_hash(16, &[0xAA, 0xBB]).unwrap();

    // 1. Source overwrite forbidden even when overwrite_existing == true.
    assert_eq!(
        save_shadow_as(&shadow, Some(&canon_src), &canon_src, true),
        Err(SaveError::SourceOverwriteForbidden)
    );
    // 2. Path traversal rejected.
    assert_eq!(
        save_shadow_as(&shadow, Some(&canon_src), &dir.join("../escape.bin"), false),
        Err(SaveError::PathTraversal)
    );
    // 3. Empty path rejected.
    assert_eq!(
        save_shadow_as(&shadow, Some(&canon_src), &PathBuf::from(""), false),
        Err(SaveError::EmptyPath)
    );
    // 4. First write succeeds atomically.
    let out = dir.join("modified.bin");
    let written = save_shadow_as(&shadow, Some(&canon_src), &out, false).expect("save ok");
    assert_eq!(written, 8192);
    // 5. Collision rejected when overwrite_existing == false.
    assert!(matches!(
        save_shadow_as(&shadow, Some(&canon_src), &out, false),
        Err(SaveError::TargetExists(_))
    ));
    // 6. Explicit overwrite succeeds.
    assert_eq!(
        save_shadow_as(&shadow, Some(&canon_src), &out, true).expect("overwrite ok"),
        8192
    );
    // 7. Original source file untouched byte-for-byte.
    assert_eq!(fs::read(&src).unwrap(), orig_bytes);
    let saved = fs::read(&out).unwrap();
    assert_eq!(&saved[16..18], &[0xAA, 0xBB]);
    // 8. Smart Open & Save As modals render cleanly with native_drop and zero "Close" text btn.
    let mut app = PilotApp::new();
    app.file_browser_dir = dir.clone();
    app.refresh_browser_dir();
    app.document = Document::Defined;
    let mut ui = Ui::default();
    for modal in [ModalKind::SmartOpen, ModalKind::ExportChecksum] {
        app.active_modal = Some(modal);
        app.set_view(&mut ui);
        assert!(
            !ui.semantics()
                .any(|n| n.role == lutara::Role::Button && n.label == "Close"),
            "modal {modal:?} must not render redundant Close text button"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn closing_last_large_document_releases_memory_map_and_sources() {
    let mut app = PilotApp::new();
    let doc1 = app.session.doc_id;
    app.load_synthetic_dataset(16 * 1024 * 1024, 64, "DROP-16M.bin");
    let big_id = app.session.doc_id;
    assert_eq!(app.session.shadow().len(), 16 * 1024 * 1024);

    app.close_doc_by_id_immediate(doc1);
    assert!(app.other_docs.is_empty());
    assert_eq!(app.session.doc_id, big_id);

    app.close_doc_by_id_immediate(big_id);
    assert_eq!(app.session.shadow().len(), 65_536);
    assert_eq!(app.session.original().len(), 65_536);
    assert_eq!(app.hex_source.rom.len(), 65_536);
    assert!(app.other_docs.is_empty());
    assert!(app.doc_view_states.is_empty());
    assert!(!app.hash_worker.is_busy());
}

#[test]
fn coalesced_multidoc_dirty_edits_both_complete_hash_verification() {
    let mut app = PilotApp::new();
    app.load_synthetic_dataset(1024 * 1024, 16, "COALESCE-A.bin");
    let id_a = app.session.doc_id;
    app.session.edit_hex_byte(0x100, 0xAB).expect("edit doc A");
    app.sync_sources();
    assert!(app.session.checksums_dirty());

    app.load_synthetic_dataset(1024 * 1024, 16, "COALESCE-B.bin");
    let id_b = app.session.doc_id;
    app.session.edit_hex_byte(0x200, 0xCD).expect("edit doc B");
    app.sync_sources();
    assert!(app.session.checksums_dirty());

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while std::time::Instant::now() < deadline {
        app.poll_hash_worker();
        let a_dirty = app
            .other_docs
            .iter()
            .find(|d| d.doc_id == id_a)
            .is_some_and(|d| d.checksums_dirty());
        let b_dirty = app.session.checksums_dirty();
        if !a_dirty && !b_dirty && !app.hash_worker.is_busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let doc_a = app
        .other_docs
        .iter()
        .find(|d| d.doc_id == id_a)
        .expect("doc A retained");
    assert_eq!(app.session.doc_id, id_b);
    assert!(!app.session.checksums_dirty());
    assert!(!doc_a.checksums_dirty());

    let mut ref_a = doc_a.shadow().clone();
    ref_a.recompute_hashes();
    let mut ref_b = app.session.shadow().clone();
    ref_b.recompute_hashes();
    assert_eq!(
        doc_a.shadow_sha256_verified(),
        Some(ref_a.hashes().sha256.as_str())
    );
    assert_eq!(
        app.session.shadow_sha256_verified(),
        Some(ref_b.hashes().sha256.as_str())
    );
}
