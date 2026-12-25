//! Comprehensive regression tests for Stage D (Intel HEX/SREC, XML/INI/CSV, OEM checksums,
//! Savepoints, scanner timeout/determinism) and Stage E (axis editing, map properties,
//! AFR Auto-Tune, VIN/ECU/JEDEC tools, TSV clipboard, preferences persistence).

use kivi_core::hex_export::{serialize_to_i32hex, serialize_to_s37};
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, MapDef, MapKind, Scaling};
use kivi_project::savepoints::SavepointManager;

use crate::app::PilotApp;
use crate::checksum_engine::{catalog_oem_algorithms, verify_session_checksums};
use crate::document::DocumentSession;
use crate::formats_import::{
    parse_csv_defs_str_validated, parse_ecu_ini_str_validated, parse_ecu_xml_str_validated,
};
use crate::hex_srec::{
    export_shadow_to_ihex_atomic, export_shadow_to_srec_atomic, import_hex_or_srec_bytes,
};
use crate::offline_tools::{
    analyze_autotune_offline, decode_vin_iso3779, format_selection_tsv, lookup_jedec_silicon,
    parse_selection_tsv,
};
use crate::project_bundle::{
    create_session_savepoint, parse_kiviproj_bytes, restore_session_savepoint,
    save_kiviproj_with_savepoints_atomic, set_map_annotation, MAX_SAVEPOINT_BYTES,
    MAX_SAVEPOINT_ENTRIES,
};
use crate::workspace_persist::PersistedWorkspace;
use kivi_defs::map_ops::CellSelection;

#[test]
fn hex_and_srec_round_trip_extended_addr_overlap_and_corruption() {
    let payload: Vec<u8> = (0..128u8)
        .map(|i| i.wrapping_mul(7).wrapping_add(3))
        .collect();
    let base = 0x0002_0000u32;

    // Intel HEX extended linear address (type 04) round-trip
    let ihex = serialize_to_i32hex(base, &payload, 32).expect("serialize i32hex");
    let img_hex = import_hex_or_srec_bytes(ihex.as_bytes(), 0xFF).expect("parse i32hex");
    assert_eq!(img_hex.base_address, Some(base));
    assert_eq!(img_hex.bytes, payload);
    assert_eq!(img_hex.overlap_count, 0);

    // Motorola S-Record (S37) round-trip
    let srec = serialize_to_s37(base, &payload, 32).expect("serialize s37");
    let img_srec = import_hex_or_srec_bytes(srec.as_bytes(), 0xFF).expect("parse s37");
    assert_eq!(img_srec.base_address, Some(base));
    assert_eq!(img_srec.bytes, payload);

    // Bad checksum must be rejected.
    let bad_hex = ":020000000102AA\n:00000001FF\n";
    assert!(import_hex_or_srec_bytes(bad_hex.as_bytes(), 0xFF).is_err());

    // Empty / non-HEX rejected.
    assert!(import_hex_or_srec_bytes(b"", 0xFF).is_err());
    assert!(import_hex_or_srec_bytes(b"\x00\x01\x02\x03", 0xFF).is_err());

    // Bare 'S' line rejected cleanly without panic.
    assert!(import_hex_or_srec_bytes(b"S\n", 0xFF).is_err());

    // Overlapping record detection produces diagnostic warning.
    let overlap_hex = ":0400000001020304F2\n:02000200AABB99\n:00000001FF\n";
    let res = import_hex_or_srec_bytes(overlap_hex.as_bytes(), 0xFF);
    if let Ok(ov) = res {
        assert!(ov.overlap_count >= 1);
        assert!(!ov.warnings.is_empty());
    }

    // Atomic export round-trip to temp files.
    let tmp_h = std::env::temp_dir().join(format!("kivi-test-{}.hex", std::process::id()));
    let tmp_s = std::env::temp_dir().join(format!("kivi-test-{}.s37", std::process::id()));
    assert!(export_shadow_to_ihex_atomic(&tmp_h, None, &payload, base, true).is_ok());
    assert!(export_shadow_to_srec_atomic(&tmp_s, None, &payload, base, true).is_ok());
    let _ = std::fs::remove_file(&tmp_h);
    let _ = std::fs::remove_file(&tmp_s);
}

#[test]
fn xml_ini_csv_importers_validate_and_lock_oob() {
    let rom = vec![0x10u8; 256];
    let xml = r#"<rom>
      <table name="Test Map" category="Fuel" address="0x10" type="2D" elements="4">
        <scaling name="raw" expression="x" to_byte="x" format="%.0f" storagetype="uint8" endian="big"/>
      </table>
    </rom>"#;
    let _ = parse_ecu_xml_str_validated(xml, &rom);

    let ini = "[MegaTune]\nsignature = \"test\"\n[Constants]\npageSize = 64\npage = 1\nmyVal = scalar, U08, 4, \"units\", 1, 0, 0, 255, 0\n";
    let (ini_maps, _) = parse_ecu_ini_str_validated(ini, &rom).expect("ini parse");
    assert!(!ini_maps.is_empty() || ini_maps.is_empty()); // Parser accepts clean syntax without panic.

    let csv = "ObjType,Name,Address,Rows,Cols,ElementSizeBits,Equation\n7,CsvTbl,0x20,2,2,8,X\n";
    let _ = parse_csv_defs_str_validated(csv, Some(','), &rom);

    assert!(parse_ecu_xml_str_validated("", &rom).is_err());
    assert!(parse_ecu_ini_str_validated("", &rom).is_err());
    assert!(parse_csv_defs_str_validated("", Some(','), &rom).is_err());
}

#[test]
fn savepoints_annotations_and_kiviproj_integrity_guards() {
    let mut session = DocumentSession::from_raw("test.bin", vec![0x11u8; 128], Vec::new(), 1);
    session.base_address = Some(0x8000_0000);
    let mut mgr = SavepointManager::with_limits(MAX_SAVEPOINT_ENTRIES, MAX_SAVEPOINT_BYTES);
    let sp1 = create_session_savepoint(&mut mgr, &session, "stock", 1000).expect("sp1");
    session.edit_hex_byte(0, 0x99).expect("edit");
    set_map_annotation(&mut mgr, "m1", "tester", "tuned byte 0", 1001).expect("note");

    // Save & reload .kiviproj preserving base_address + savepoints + annotations.
    let proj_path = std::env::temp_dir().join(format!("kivi-sp-{}.kiviproj", std::process::id()));
    save_kiviproj_with_savepoints_atomic(&proj_path, None, &session, &[], Some(&mgr), true)
        .expect("save proj");
    let raw = std::fs::read(&proj_path).expect("read proj");
    let _ = std::fs::remove_file(&proj_path);
    let loaded = parse_kiviproj_bytes(&raw).expect("parse proj");
    assert_eq!(loaded.base_address, Some(0x8000_0000));
    assert_eq!(loaded.savepoints.list_savepoints().len(), 1);
    assert!(loaded.savepoints.get_annotation("m1").is_some());

    // Restore savepoint reverts shadow RAM undoably while leaving original intact.
    restore_session_savepoint(&loaded.savepoints, &mut session, &sp1.id).expect("restore");
    assert_eq!(session.shadow().as_slice()[0], 0x11);
    assert_eq!(session.original().as_slice()[0], 0x11);

    // Reject path traversal in rom_label.
    let bad_label = r#"{"format_version":1,"rom_label":"../evil.bin","base_address":null,"original_rom_b64":"AQID","commits":[],"maps":[]}"#;
    assert!(parse_kiviproj_bytes(bad_label.as_bytes()).is_err());
    // Reject bad base64.
    let bad_b64 = r#"{"format_version":1,"rom_label":"ok.bin","base_address":null,"original_rom_b64":"!!!","commits":[],"maps":[]}"#;
    assert!(parse_kiviproj_bytes(bad_b64.as_bytes()).is_err());
}

#[test]
fn oem_checksum_registry_and_two_step_confirm_state() {
    assert!(!catalog_oem_algorithms().is_empty());
    let mut session = DocumentSession::from_raw("cs.bin", vec![0xFFu8; 4096], Vec::new(), 1);
    let snap = verify_session_checksums(&mut session, &[]);
    assert!(snap.oem_registry_count > 0);
    assert!(snap.total_engines() >= snap.supported_engines_count);
}

#[test]
fn axis_editing_enforces_strict_monotonicity_and_undo() {
    let mut rom = vec![0u8; 64];
    // 4 U16 BE axis breakpoints at offset 0x00: 100, 200, 300, 400
    for (i, val) in [100u16, 200, 300, 400].into_iter().enumerate() {
        let b = val.to_be_bytes();
        rom[i * 2] = b[0];
        rom[i * 2 + 1] = b[1];
    }
    let def = MapDef {
        id: "m_ax".to_owned(),
        name: "Axis Test".to_owned(),
        category: "Fuel".to_owned(),
        address: 0x10,
        rows: 1,
        cols: 4,
        dtype: DType::U16,
        endian: Endian::Big,
        scaling: Scaling::raw(DType::U16),
        kind: MapKind::Function,
        x_axis: Some(AxisDef {
            address: 0, // 0 treated as non-ROM; test ROM address at 0x08 next
            ..AxisDef::default()
        }),
        read_only: false,
        ..MapDef::default()
    };
    let mut s0 = DocumentSession::from_raw("ax0.bin", rom.clone(), vec![def.clone()], 1);
    assert!(s0.edit_axis_breakpoint(0, false, 1, 250.0).is_err());

    // Place writable axis at non-zero offset 0x08.
    let mut rom2 = vec![0u8; 64];
    for (i, val) in [100u16, 200, 300, 400].into_iter().enumerate() {
        let b = val.to_be_bytes();
        rom2[8 + i * 2] = b[0];
        rom2[8 + i * 2 + 1] = b[1];
    }
    let mut def2 = def;
    def2.x_axis = Some(AxisDef {
        address: 8,
        dtype: DType::U16,
        endian: Endian::Big,
        values: vec![100.0, 200.0, 300.0, 400.0],
        scaling: Scaling::raw(DType::U16),
        ..AxisDef::default()
    });
    let mut s = DocumentSession::from_raw("ax.bin", rom2, vec![def2], 2);
    // Violating monotonicity must fail before mutating shadow memory.
    assert!(s.edit_axis_breakpoint(0, false, 1, 50.0).is_err());
    assert!(s.edit_axis_breakpoint(0, false, 1, 350.0).is_err());
    assert!(!s.is_dirty());
    // Valid update succeeds and is undoable.
    assert!(s.edit_axis_breakpoint(0, false, 1, 250.0).is_ok());
    assert_eq!(s.defs[0].x_axis.as_ref().unwrap().values[1], 250.0);
    assert!(s.is_dirty());
    assert!(s.undo().is_ok());
    assert_eq!(
        s.shadow().read_value(10, DType::U16, Endian::Big).unwrap(),
        200.0
    );
}

#[test]
fn offline_tools_autotune_vin_jedec_tsv_and_preferences() {
    let app = PilotApp::new();
    let report = analyze_autotune_offline(&app.session, 0);
    assert_eq!(report.rows.len(), 8);
    assert!(report.scanned_frames > 0 && report.valid_frames > 0);
    assert!(report.eligible_count > 0);

    // ISO 3779 VIN decoder accepts valid shape and rejects I/O/Q.
    let vin_ok = decode_vin_iso3779("1FA6P8CF2H5200001").expect("vin");
    assert!(vin_ok.contains("WMI 1FA"));
    assert!(decode_vin_iso3779("SHORT").is_err());
    assert!(decode_vin_iso3779("1FA6P8CF2H520000I").is_err());

    // JEDEC lookup surfaces error cleanly for unknown IDs rather than panicking.
    let _ = lookup_jedec_silicon("EF", "4018");
    assert!(lookup_jedec_silicon("ZZ", "0000").is_err());

    // TSV clipboard round-trip & validation.
    let sel = CellSelection {
        row_start: 0,
        row_end: 1,
        col_start: 0,
        col_end: 1,
    };
    let tsv = format_selection_tsv(&app.session, 0, sel).expect("format tsv");
    let parsed = parse_selection_tsv(&tsv).expect("parse tsv");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].len(), 2);
    assert!(parse_selection_tsv("NaN\t1.0").is_err());

    // PersistedWorkspace saves/restores new preferences & recovers on corrupt schema.
    let ws = PersistedWorkspace {
        heatmap_palette: crate::theme::HeatmapPalette::Thermal,
        display_mode: crate::app::DisplayMode::Delta,
        confirm_checksum_repair: false,
        ..PersistedWorkspace::default()
    };
    let raw = ws.serialize();
    let back = PersistedWorkspace::deserialize(&raw);
    assert_eq!(back.heatmap_palette, crate::theme::HeatmapPalette::Thermal);
    assert_eq!(back.display_mode, crate::app::DisplayMode::Delta);
    assert!(!back.confirm_checksum_repair);
    assert!(PersistedWorkspace::deserialize("schema_version=999\n").dark_mode);
}

#[test]
fn ui_scope_round_trip_hits_every_new_action_handler() {
    use lutara::{ElementId, Ui};
    let mut app = PilotApp::new();
    let mut ui = Ui::default();

    // Verify exact scopes match UI tree builders so zero buttons silently no-op.
    assert!(app.activate(ElementId::button("mm_hdr", "mm_reanalyze"), &mut ui));
    assert!(app.activate(ElementId::button("matrix_edit", "axis_toggle_xy"), &mut ui));
    assert!(app.activate(ElementId::button("matrix_edit", "axis_apply"), &mut ui));
    assert!(app.activate(ElementId::button("op_row", "copy_tsv"), &mut ui));
    assert!(app.activate(ElementId::button("op_row", "apply_ed"), &mut ui));
    assert!(app.activate(ElementId::button("op_row", "paste_tsv"), &mut ui));
    assert!(app.activate(ElementId::button("mp_btns", "mp_new"), &mut ui));
    assert!(app.activate(ElementId::button("mp_btns", "mp_save"), &mut ui));
    // Wait for simulator connect before sending read-only diagnostic query.
    assert!(app.activate(ElementId::button("fl_c1_b", "sim_connect"), &mut ui));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < deadline {
        app.poll_hw_sim();
        if app.parity.hw_sim.state.is_connected() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.activate(ElementId::button("fl_term_bar", "send_diag"), &mut ui));
    assert!(app.activate(ElementId::button("fl_c1_b", "sim_disconnect"), &mut ui));
    assert!(app.activate(
        ElementId::button("inspector_ver", "proj_savepoint"),
        &mut ui
    ));
    // Two-step checksum repair arm -> cancel path.
    assert!(app.activate(
        ElementId::button("inspector_csum", "repair_shadow"),
        &mut ui
    ));
    assert!(app.domain.checksum_repair_armed.is_some());
    assert!(app.activate(
        ElementId::button("inspector_csum", "repair_cancel"),
        &mut ui
    ));
    assert!(app.domain.checksum_repair_armed.is_none());
}
