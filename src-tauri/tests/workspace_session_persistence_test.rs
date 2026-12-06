use kivituner::commands::{
    close_rom_document_inner, create_savepoint_inner, get_rom_session_summary_inner,
    list_map_annotations_inner, list_savepoints_inner, open_rom_document_bytes_inner,
    parse_xdf_content_inner, patch_rom_bytes_inner, project_commit_snapshot_inner,
    project_list_snapshots_inner, restore_savepoint_inner, set_map_annotation_inner,
    set_rom_base_address_inner, switch_rom_document_inner, ByteWriteInput,
};
use kivituner::workspace_session::{
    clear_workspace_recent_roms_in_dir, restore_workspace_session_in_dir,
    save_workspace_session_if_hydrated_in_dir, save_workspace_session_in_dir,
    PersistedDocumentTabsSnapshot, PersistedWorkspaceTab, RecentRomRecord,
    WorkspaceUiSessionSnapshot,
};
use kivituner::AppState;
use std::collections::BTreeMap;
use std::path::PathBuf;

const MINIMAL_XDF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<XDFFORMAT version="1.60">
  <XDFHEADER>
    <deftitle>Test Persistence XDF</deftitle>
  </XDFHEADER>
  <XDFTABLE uniqueid="0x101">
    <title>Fuel Main</title>
    <XDFAXIS id="x">
      <EMBEDDEDDATA mmedelementsizebits="8" mmedmajorstridebits="0" />
      <indexcount>4</indexcount>
      <units>RPM</units>
      <LABEL index="0" value="1000" />
      <LABEL index="1" value="2000" />
      <LABEL index="2" value="3000" />
      <LABEL index="3" value="4000" />
      <MATH equation="X"><VAR id="X"/></MATH>
    </XDFAXIS>
    <XDFAXIS id="y">
      <EMBEDDEDDATA mmedelementsizebits="8" mmedmajorstridebits="0" />
      <indexcount>2</indexcount>
      <units>Load</units>
      <LABEL index="0" value="20" />
      <LABEL index="1" value="80" />
      <MATH equation="X"><VAR id="X"/></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="4" />
      <indexcount>2</indexcount>
      <MATH equation="X"><VAR id="X"/></MATH>
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>"#;

fn temp_dir(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "kivi_ws_session_{prefix}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn multi_rom_workspace_session_roundtrips_with_edits_xdf_savepoints_and_recent_roms() {
    let session_dir = temp_dir("roundtrip");
    let src_state = AppState::default();

    let mut rom_a_stock = vec![0xAAu8; 4096];
    for i in 0..8 {
        rom_a_stock[0x100 + i] = (i as u8) + 10;
    }
    let sum_a = open_rom_document_bytes_inner(
        None,
        Some("civic_stage1.bin"),
        Some(r"C:\Tunes\civic_stage1.bin"),
        &rom_a_stock,
        &src_state,
    )
    .expect("open rom A");
    let doc_a = sum_a.active_doc_id.expect("doc A id");

    set_rom_base_address_inner(Some(0x80000), &src_state).expect("set base A");
    let maps_a = parse_xdf_content_inner(MINIMAL_XDF, &src_state).expect("parse XDF");
    assert_eq!(maps_a.len(), 1);
    let sp_a = create_savepoint_inner(Some("Before WOT fuel trim"), &src_state)
        .expect("create savepoint");
    patch_rom_bytes_inner(
        &[ByteWriteInput {
            offset: 0x100,
            bytes: vec![0xFE, 0xFD],
        }],
        Some("Trim idle cells"),
        &src_state,
    )
    .expect("patch rom A");
    let commit_a = project_commit_snapshot_inner("Stage 1 trim", &src_state).expect("commit A");
    set_map_annotation_inner(&maps_a[0].id, Some("Tuner"), "Richer idle", &src_state)
        .expect("annotate A");

    let rom_b_stock = vec![0x55u8; 4096];
    let sum_b = open_rom_document_bytes_inner(
        None,
        Some("integra_backup.bin"),
        Some(r"C:\Tunes\integra_backup.bin"),
        &rom_b_stock,
        &src_state,
    )
    .expect("open rom B");
    let doc_b = sum_b.active_doc_id.expect("doc B id");
    set_rom_base_address_inner(Some(0x10000), &src_state).expect("set base B");
    patch_rom_bytes_inner(
        &[ByteWriteInput {
            offset: 0x40,
            bytes: vec![0x99],
        }],
        Some("Fan threshold bump"),
        &src_state,
    )
    .expect("patch rom B");
    set_map_annotation_inner("fan_ctrl", Some("Tuner"), "Lower fan on", &src_state)
        .expect("annotate B");

    let mut tabs_by_doc_id = BTreeMap::new();
    tabs_by_doc_id.insert(
        doc_a.clone(),
        PersistedDocumentTabsSnapshot {
            tabs: vec![PersistedWorkspaceTab {
                id: format!("map:{}", maps_a[0].id),
                kind: "map-table".to_string(),
                title: "Fuel Main".to_string(),
                doc_id: Some(doc_a.clone()),
                map_id: Some(maps_a[0].id.clone()),
                pinned: Some(false),
                closable: Some(true),
            }],
            active_tab_id: Some(format!("map:{}", maps_a[0].id)),
            split_tab_id: None,
            split_ratio: 0.55,
        },
    );
    tabs_by_doc_id.insert(
        doc_b.clone(),
        PersistedDocumentTabsSnapshot {
            tabs: vec![PersistedWorkspaceTab {
                id: "tool:waveform".to_string(),
                kind: "waveform".to_string(),
                title: "2D Waveform".to_string(),
                doc_id: Some(doc_b.clone()),
                map_id: None,
                pinned: Some(false),
                closable: Some(true),
            }],
            active_tab_id: Some("tool:waveform".to_string()),
            split_tab_id: None,
            split_ratio: 0.52,
        },
    );

    let mut doc_meta = BTreeMap::new();
    doc_meta.insert(
        doc_a.clone(),
        serde_json::json!({ "selectedMapId": maps_a[0].id, "checksumStatus": "valid" }),
    );
    doc_meta.insert(
        doc_b.clone(),
        serde_json::json!({ "selectedMapId": null, "checksumStatus": null }),
    );

    let ui_snapshot = WorkspaceUiSessionSnapshot {
        recent_roms: vec![
            RecentRomRecord {
                id: "path:C:\\Tunes\\integra_backup.bin".to_string(),
                label: "integra_backup.bin".to_string(),
                file_path: Some(r"C:\Tunes\integra_backup.bin".to_string()),
                size: rom_b_stock.len(),
                sha256: "b".repeat(64),
                loaded_at: 200,
            },
            RecentRomRecord {
                id: "path:C:\\Tunes\\civic_stage1.bin".to_string(),
                label: "civic_stage1.bin".to_string(),
                file_path: Some(r"C:\Tunes\civic_stage1.bin".to_string()),
                size: rom_a_stock.len(),
                sha256: "a".repeat(64),
                loaded_at: 100,
            },
        ],
        tabs_by_doc_id,
        doc_meta,
    };

    save_workspace_session_in_dir(&src_state, Some(ui_snapshot.clone()), &session_dir)
        .expect("save session");

    let history_raw =
        std::fs::read_to_string(session_dir.join("history.json")).expect("read history.json");
    assert!(!history_raw.is_empty());

    // Restore into a fresh backend AppState (simulating app restart / relaunch after update)
    let dst_state = AppState::default();
    let restored = restore_workspace_session_in_dir(&dst_state, &session_dir)
        .expect("restore ok")
        .expect("restored Some");

    assert_eq!(restored.session.active_doc_id.as_deref(), Some(doc_b.as_str()));
    assert_eq!(restored.session.documents.len(), 2);
    assert_eq!(restored.session.base_address, Some(0x10000));
    assert!(restored.session.undo.can_undo);
    assert_eq!(restored.recent_roms.len(), 2);
    assert_eq!(restored.tabs_by_doc_id[&doc_a].split_ratio, 0.55);
    assert_eq!(restored.tabs_by_doc_id[&doc_b].tabs[0].id, "tool:waveform");
    assert_eq!(
        restored.doc_meta[&doc_a]["checksumStatus"],
        serde_json::json!("valid")
    );
    assert_eq!(restored.annotations.len(), 1);

    // Switching back to parked doc A must recover its ROM bytes, original stock, base addr, XDF defs, commits, savepoint, and annotations
    let switched_a = switch_rom_document_inner(&doc_a, &dst_state).expect("switch to doc A");
    assert_eq!(switched_a.active_doc_id.as_deref(), Some(doc_a.as_str()));
    assert_eq!(switched_a.base_address, Some(0x80000));
    assert_eq!(switched_a.map_count, 1);
    assert!(switched_a.undo.can_undo);
    let commits = project_list_snapshots_inner(&dst_state).expect("list commits");
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].id, commit_a.commit.id);
    let savepoints = list_savepoints_inner(&dst_state).expect("list savepoints");
    assert_eq!(savepoints.len(), 1);
    assert_eq!(savepoints[0].id, sp_a.id);
    let anns = list_map_annotations_inner(&dst_state).expect("list annotations");
    assert_eq!(anns.len(), 1);
    assert_eq!(anns[0].note, "Richer idle");

    // Restoring savepoint on restored doc A succeeds and restores exact pre-patch stock bytes
    let sp_outcome = restore_savepoint_inner(&sp_a.id, &dst_state).expect("restore savepoint");
    assert_eq!(sp_outcome.byte_len, rom_a_stock.len());

    // Opening another document allocates rom-3 cleanly (never collides with restored rom-1 / rom-2)
    let sum_c = open_rom_document_bytes_inner(
        None,
        Some("new_doc.bin"),
        None,
        &vec![0x77u8; 2048],
        &dst_state,
    )
    .expect("open third doc");
    assert_eq!(sum_c.active_doc_id.as_deref(), Some("rom-3"));

    // Closing doc A and saving removes orphaned doc A blobs from blobs/
    close_rom_document_inner(&doc_a, &dst_state).expect("close doc A");
    save_workspace_session_in_dir(&dst_state, None, &session_dir).expect("re-save session");
    let live_blobs: usize = std::fs::read_dir(session_dir.join("blobs"))
        .expect("read blobs dir")
        .filter_map(|e| e.ok())
        .count();
    assert!((2..=4).contains(&live_blobs));

    // Restoring when live docs already exist in AppState must NOT overwrite live state
    let before_summary = get_rom_session_summary_inner(&dst_state).expect("summary");
    let no_overwrite = restore_workspace_session_in_dir(&dst_state, &session_dir)
        .expect("restore when live ok")
        .expect("returns live summary");
    assert_eq!(no_overwrite.session.active_doc_id, before_summary.active_doc_id);
    assert_eq!(no_overwrite.session.documents.len(), before_summary.documents.len());

    // Clear recent ROMs persists empty recent_roms across subsequent restore
    clear_workspace_recent_roms_in_dir(&dst_state, &session_dir).expect("clear recent");
    let fresh_after_clear = AppState::default();
    let after_clear = restore_workspace_session_in_dir(&fresh_after_clear, &session_dir)
        .expect("restore after clear")
        .expect("docs still present");
    assert!(after_clear.recent_roms.is_empty());

    let _ = std::fs::remove_dir_all(&session_dir);
}

#[test]
fn corrupt_blob_skips_broken_document_without_losing_healthy_history() {
    let session_dir = temp_dir("corrupt_blob");
    let src_state = AppState::default();

    open_rom_document_bytes_inner(None, Some("healthy.bin"), None, &vec![0x11u8; 1024], &src_state)
        .expect("open healthy");
    open_rom_document_bytes_inner(None, Some("broken.bin"), None, &vec![0x22u8; 1024], &src_state)
        .expect("open broken");

    let ui = WorkspaceUiSessionSnapshot {
        recent_roms: vec![RecentRomRecord {
            id: "sha:test".to_string(),
            label: "healthy.bin".to_string(),
            file_path: None,
            size: 1024,
            sha256: "c".repeat(64),
            loaded_at: 10,
        }],
        ..Default::default()
    };
    save_workspace_session_in_dir(&src_state, Some(ui), &session_dir).expect("save session");

    // Corrupt every blob belonging to broken.bin (bytes 0x22)
    for entry in std::fs::read_dir(session_dir.join("blobs")).unwrap().flatten() {
        let data = std::fs::read(entry.path()).unwrap();
        if data.first() == Some(&0x22u8) {
            std::fs::write(entry.path(), vec![0x99u8; 1024]).unwrap();
        }
    }

    let dst_state = AppState::default();
    let restored = restore_workspace_session_in_dir(&dst_state, &session_dir)
        .expect("restore tolerates corrupt doc blob")
        .expect("healthy doc + recent_roms remain");

    assert_eq!(restored.session.documents.len(), 1);
    assert_eq!(restored.session.documents[0].label, "healthy.bin");
    assert_eq!(restored.recent_roms.len(), 1);

    let _ = std::fs::remove_dir_all(&session_dir);
}

#[test]
fn pre_hydration_shutdown_guard_and_restore_doc_and_savepoint_caps_hold() {
    let session_dir = temp_dir("caps_and_guard");
    let src_state = AppState::default();
    let rom = vec![0x33u8; 2048];
    open_rom_document_bytes_inner(None, Some("cap_test.bin"), None, &rom, &src_state)
        .expect("open cap_test");
    for i in 0..65 {
        create_savepoint_inner(Some(&format!("SP {i}")), &src_state).expect("create savepoint");
    }
    assert_eq!(list_savepoints_inner(&src_state).unwrap().len(), 64);

    save_workspace_session_in_dir(&src_state, None, &session_dir).expect("save baseline");

    // Empty pre-hydrated AppState must NOT overwrite existing history.json on early close
    let unhydrated = AppState::default();
    let saved = save_workspace_session_if_hydrated_in_dir(&unhydrated, &session_dir)
        .expect("guard returns Ok(false)");
    assert!(!saved, "unhydrated AppState must skip shutdown overwrite");

    // Inject >MAX_PERSISTED_DOCS (35) and >MAX_SAVEPOINTS_PER_DOC (66) into history.json
    let raw_json = std::fs::read_to_string(session_dir.join("history.json")).expect("read json");
    let mut parsed: serde_json::Value = serde_json::from_str(&raw_json).expect("parse history");
    let docs_arr = parsed["documents"].as_array().expect("documents array").clone();
    let base_doc = docs_arr[0].clone();
    let sp_arr = base_doc["savepoints"].as_array().expect("savepoints array").clone();
    assert_eq!(sp_arr.len(), 64);
    let mut inflated_sps = sp_arr.clone();
    for extra in 64..66 {
        let mut s = sp_arr[0].clone();
        s["id"] = serde_json::Value::String(format!("sp-extra-{extra}"));
        inflated_sps.push(s);
    }
    let mut inflated_docs = Vec::new();
    for i in 1..=35 {
        let mut d = base_doc.clone();
        d["id"] = serde_json::Value::String(format!("rom-{i}"));
        d["label"] = serde_json::Value::String(format!("cap_{i}.bin"));
        if i == 1 {
            d["savepoints"] = serde_json::Value::Array(inflated_sps.clone());
        } else {
            d["savepoints"] = serde_json::Value::Array(Vec::new());
        }
        inflated_docs.push(d);
    }
    parsed["documents"] = serde_json::Value::Array(inflated_docs);
    parsed["active_doc_id"] = serde_json::Value::String("rom-1".to_string());
    std::fs::write(
        session_dir.join("history.json"),
        serde_json::to_string(&parsed).expect("serialize inflated"),
    )
    .expect("write inflated");

    let dst_state = AppState::default();
    let restored = restore_workspace_session_in_dir(&dst_state, &session_dir)
        .expect("restore capped")
        .expect("Some restored");
    assert_eq!(restored.session.documents.len(), 32);
    assert_eq!(list_savepoints_inner(&dst_state).unwrap().len(), 64);

    let _ = std::fs::remove_dir_all(&session_dir);
}

#[test]
fn granular_undo_redo_and_blind_reviews_persist_across_restart_and_kiviproj_with_corrupt_fallback() {
    use kivi_scanner::blind_v3::BlindCandidateReviewDecision;
    use kivi_scanner::confidence_provenance::EvidenceOrigin;
    use kivituner::commands::{
        export_kiviproj_bundle_inner, get_blind_candidate_reviews_inner,
        import_kiviproj_bundle_inner, patch_rom_bytes_inner, redo_rom_edit_inner,
        set_blind_candidate_review_status_inner, undo_rom_edit_inner, ByteWriteInput,
        SetBlindCandidateReviewInput,
    };

    let session_dir = temp_dir("undo_and_reviews");
    let src_state = AppState::default();
    let rom_stock = vec![0x10u8; 4096];
    let rom_sum = open_rom_document_bytes_inner(None, Some("stage1.bin"), None, &rom_stock, &src_state)
        .expect("open rom");
    let baseline_sha = rom_sum.hashes.as_ref().unwrap().sha256.clone();

    // Execute 3 distinct edits, then Undo 1 so both undo_stack (2) and redo_stack (1) are populated
    patch_rom_bytes_inner(
        &[ByteWriteInput { offset: 0x100, bytes: vec![0x21, 0x22] }],
        Some("Step 1 Fuel"),
        &src_state,
    )
    .expect("patch 1");
    patch_rom_bytes_inner(
        &[ByteWriteInput { offset: 0x200, bytes: vec![0x31, 0x32] }],
        Some("Step 2 Spark"),
        &src_state,
    )
    .expect("patch 2");
    patch_rom_bytes_inner(
        &[ByteWriteInput { offset: 0x300, bytes: vec![0x41] }],
        Some("Step 3 Limit"),
        &src_state,
    )
    .expect("patch 3");
    let pre_save_undo = undo_rom_edit_inner(&src_state).expect("undo 3");
    assert_eq!(pre_save_undo.undo.undo_count, 2);
    assert_eq!(pre_save_undo.undo.redo_count, 1);

    let sha_before_review = src_state.memory.lock().unwrap().as_ref().unwrap().hashes().sha256.clone();

    // Persist two manual Blind V3 candidate reviews (must NOT mutate ROM bytes)
    let after_confirm = set_blind_candidate_review_status_inner(
        &SetBlindCandidateReviewInput {
            address: 0x400,
            rows: 8,
            cols: 8,
            cell_bits: 16,
            little_endian: true,
            is_signed: false,
            is_float: false,
            decision: Some(BlindCandidateReviewDecision::Confirmed),
            note: Some("Confirmed main spark table".to_string()),
            expected_rom_sha256: Some(baseline_sha.clone()),
        },
        &src_state,
    )
    .expect("confirm candidate");
    assert_eq!(after_confirm.len(), 1);
    assert_eq!(after_confirm[0].origin, EvidenceOrigin::ManualReviewed);
    assert_eq!(
        src_state.memory.lock().unwrap().as_ref().unwrap().hashes().sha256,
        sha_before_review,
        "confirming a candidate must never mutate ROM bytes"
    );
    // Stale expected_rom_sha256 from a different ROM scan must fail closed
    let stale_err = set_blind_candidate_review_status_inner(
        &SetBlindCandidateReviewInput {
            address: 0x400,
            rows: 8,
            cols: 8,
            cell_bits: 16,
            little_endian: true,
            is_signed: false,
            is_float: false,
            decision: Some(BlindCandidateReviewDecision::Rejected),
            note: None,
            expected_rom_sha256: Some("0".repeat(64)),
        },
        &src_state,
    )
    .expect_err("stale expected_rom_sha256 must fail closed");
    assert!(stale_err.contains("Active ROM changed"));

    set_blind_candidate_review_status_inner(
        &SetBlindCandidateReviewInput {
            address: 0x800,
            rows: 4,
            cols: 4,
            cell_bits: 8,
            little_endian: false,
            is_signed: false,
            is_float: false,
            decision: Some(BlindCandidateReviewDecision::Rejected),
            note: Some("Code constants false positive".to_string()),
            expected_rom_sha256: None,
        },
        &src_state,
    )
    .expect("reject candidate");

    save_workspace_session_in_dir(&src_state, None, &session_dir).expect("save session");

    // 1. Restart restore preserves step-by-step Undo/Redo AND Blind V3 reviews
    let dst_state = AppState::default();
    let restored = restore_workspace_session_in_dir(&dst_state, &session_dir)
        .expect("restore ok")
        .expect("restored session");
    assert_eq!(restored.session.undo.undo_count, 2);
    assert_eq!(restored.session.undo.redo_count, 1);
    assert_eq!(restored.blind_reviews.len(), 2);
    assert_eq!(restored.blind_reviews[0].origin, EvidenceOrigin::ManualReviewed);

    let r3 = redo_rom_edit_inner(&dst_state).expect("redo 3");
    assert_eq!(r3.description.as_deref(), Some("Step 3 Limit"));
    assert_eq!(dst_state.memory.lock().unwrap().as_ref().unwrap().as_slice()[0x300], 0x41);

    let u3 = undo_rom_edit_inner(&dst_state).expect("undo 3");
    assert_eq!(u3.description.as_deref(), Some("Step 3 Limit"));
    let u2 = undo_rom_edit_inner(&dst_state).expect("undo 2");
    assert_eq!(u2.description.as_deref(), Some("Step 2 Spark"));
    let u1 = undo_rom_edit_inner(&dst_state).expect("undo 1");
    assert_eq!(u1.description.as_deref(), Some("Step 1 Fuel"));
    assert_eq!(dst_state.memory.lock().unwrap().as_ref().unwrap().hashes().sha256, baseline_sha);

    // 2. .kiviproj export & import round-trip preserves ManualReviewed candidate states and step undo
    let kiviproj_json = export_kiviproj_bundle_inner(Some("Stage1"), Vec::new(), &src_state)
        .expect("export kiviproj");
    let proj_state = AppState::default();
    let imported = import_kiviproj_bundle_inner(&kiviproj_json, &proj_state).expect("import kiviproj");
    assert_eq!(imported.blind_reviews.len(), 2);
    assert_eq!(imported.session.undo.undo_count, 2);
    assert_eq!(imported.session.undo.redo_count, 1);
    assert_eq!(get_blind_candidate_reviews_inner(&proj_state).unwrap().len(), 2);
    // Unrelated ROM edit on imported project still preserves baseline-keyed reviews across re-scan
    patch_rom_bytes_inner(
        &[ByteWriteInput { offset: 0x350, bytes: vec![0x77] }],
        Some("Step 3b Auxiliary"),
        &proj_state,
    )
    .expect("patch aux");
    assert_eq!(get_blind_candidate_reviews_inner(&proj_state).unwrap().len(), 2);

    // 3. Corrupted undo_history & foreign review record in history.json degrade gracefully to baseline diff
    let raw_hist = std::fs::read_to_string(session_dir.join("history.json")).expect("read history");
    let mut parsed: serde_json::Value = serde_json::from_str(&raw_hist).expect("parse history");
    parsed["documents"][0]["undo_history"]["undo_stack"][0]["patches"][0]["new_bytes"] =
        serde_json::json!([0x99, 0x99]);
    let mut foreign_rev = parsed["documents"][0]["blind_reviews"][0].clone();
    foreign_rev["rom_sha256"] = serde_json::json!("f".repeat(64));
    parsed["documents"][0]["blind_reviews"]
        .as_array_mut()
        .unwrap()
        .push(foreign_rev);
    std::fs::write(
        session_dir.join("history.json"),
        serde_json::to_string(&parsed).unwrap(),
    )
    .unwrap();

    let corrupt_state = AppState::default();
    let fallback_restored = restore_workspace_session_in_dir(&corrupt_state, &session_dir)
        .expect("corrupt undo degrades safely")
        .expect("session restored");
    assert_eq!(fallback_restored.session.undo.undo_count, 1);
    assert_eq!(
        fallback_restored.session.undo.last_label.as_deref(),
        Some("Restored session edits")
    );
    assert_eq!(
        fallback_restored.blind_reviews.len(),
        2,
        "foreign baseline review must be filtered out"
    );

    let _ = std::fs::remove_dir_all(&session_dir);
}

#[test]
fn multi_tab_blind_reviews_switch_and_persist_independently() {
    use kivi_scanner::blind_v3::BlindCandidateReviewDecision;
    use kivi_scanner::confidence_provenance::EvidenceOrigin;
    use kivituner::commands::{
        get_blind_candidate_reviews_inner, set_blind_candidate_review_status_inner,
        switch_rom_document_inner, SetBlindCandidateReviewInput,
    };

    let session_dir = temp_dir("multi_tab_blind_reviews");
    let src_state = AppState::default();

    let sum_a = open_rom_document_bytes_inner(
        None,
        Some("ecu_a.bin"),
        None,
        &vec![0x12u8; 4096],
        &src_state,
    )
    .expect("open doc A");
    let doc_a = sum_a.active_doc_id.expect("doc A id");
    set_blind_candidate_review_status_inner(
        &SetBlindCandidateReviewInput {
            address: 0x200,
            rows: 4,
            cols: 4,
            cell_bits: 16,
            little_endian: true,
            is_signed: false,
            is_float: false,
            decision: Some(BlindCandidateReviewDecision::Confirmed),
            note: Some("Doc A fuel map".to_string()),
            expected_rom_sha256: None,
        },
        &src_state,
    )
    .expect("review doc A");

    let sum_b = open_rom_document_bytes_inner(
        None,
        Some("ecu_b.bin"),
        None,
        &vec![0x34u8; 4096],
        &src_state,
    )
    .expect("open doc B");
    let doc_b = sum_b.active_doc_id.expect("doc B id");
    assert!(
        get_blind_candidate_reviews_inner(&src_state).unwrap().is_empty(),
        "opening new tab must not inherit previous document reviews"
    );
    set_blind_candidate_review_status_inner(
        &SetBlindCandidateReviewInput {
            address: 0x600,
            rows: 6,
            cols: 6,
            cell_bits: 8,
            little_endian: false,
            is_signed: false,
            is_float: false,
            decision: Some(BlindCandidateReviewDecision::Rejected),
            note: Some("Doc B rejected table".to_string()),
            expected_rom_sha256: None,
        },
        &src_state,
    )
    .expect("review doc B");

    switch_rom_document_inner(&doc_a, &src_state).expect("switch to A");
    let revs_a = get_blind_candidate_reviews_inner(&src_state).unwrap();
    assert_eq!(revs_a.len(), 1);
    assert_eq!(revs_a[0].address, 0x200);
    assert_eq!(revs_a[0].origin, EvidenceOrigin::ManualReviewed);

    save_workspace_session_in_dir(&src_state, None, &session_dir).expect("save session");

    let dst_state = AppState::default();
    restore_workspace_session_in_dir(&dst_state, &session_dir)
        .expect("restore ok")
        .expect("some");
    let restored_a = get_blind_candidate_reviews_inner(&dst_state).unwrap();
    assert_eq!(restored_a.len(), 1);
    assert_eq!(restored_a[0].address, 0x200);

    switch_rom_document_inner(&doc_b, &dst_state).expect("switch to B after restart");
    let restored_b = get_blind_candidate_reviews_inner(&dst_state).unwrap();
    assert_eq!(restored_b.len(), 1);
    assert_eq!(restored_b[0].address, 0x600);
    assert_eq!(
        restored_b[0].decision,
        BlindCandidateReviewDecision::Rejected
    );

    let _ = std::fs::remove_dir_all(&session_dir);
}

#[test]
fn legacy_kiviproj_v1_without_blind_reviews_or_extended_fields_imports_cleanly() {
    use kivituner::commands::{
        export_kiviproj_bundle_inner, get_blind_candidate_reviews_inner,
        import_kiviproj_bundle_inner, save_bin_data_inner,
    };

    let rom_bytes = vec![0x42u8; 512];
    let src = AppState::default();
    open_rom_document_bytes_inner(None, Some("LegacyV1_Project.bin"), None, &rom_bytes, &src)
        .expect("open rom");
    let raw_bundle = export_kiviproj_bundle_inner(Some("LegacyV1_Project"), Vec::new(), &src)
        .expect("export kiviproj");

    let mut json_val: serde_json::Value = serde_json::from_str(&raw_bundle).expect("parse kiviproj");
    if let Some(obj) = json_val.as_object_mut() {
        obj.remove("blind_reviews");
        obj.remove("xdf_details");
        obj.remove("coupled_links");
        obj.remove("undo_history");
    }
    let legacy_json = serde_json::to_string(&json_val).expect("serialize legacy v1 json");

    let state = AppState::default();
    let outcome = import_kiviproj_bundle_inner(&legacy_json, &state)
        .expect("legacy v1 kiviproj without blind_reviews must import cleanly");
    assert!(outcome.blind_reviews.is_empty());
    assert!(get_blind_candidate_reviews_inner(&state).unwrap().is_empty());
    assert_eq!(save_bin_data_inner(&state).unwrap(), rom_bytes);
}
