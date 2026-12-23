//! Comprehensive Phase 6B-1 tests covering all 14 editing, sync, safety, and revert requirements.

use std::path::PathBuf;

use kivi_core::types::{DType, Endian};
use kivi_defs::map_ops::CellSelection;
use kivi_defs::model::MapKind;
use lutara::{HexSource, Input, Key, KeyState, Rect, Role, Ui};

use crate::app::{
    DiffSourceMode, DisplayMode, Document, ModalKind, PilotApp, PilotTab, RightDock, WorkspaceMode,
    WINDOW_HEIGHT, WINDOW_WIDTH,
};
use crate::build_text_engine;
use crate::document::{DocumentSession, EditError, EditOutcome, DOC_MAX_UNDO_DEPTH};
use crate::fixture::{self, PilotFixture};
use crate::surface3d::extract_3d_grid;
use crate::views::render_scene;

fn click_btn(app: &mut PilotApp, ui: &mut Ui, scope: &str, key: &str) {
    let node = ui
        .semantics()
        .find(|n| n.id.scope() == scope && n.id.key() == key)
        .unwrap_or_else(|| panic!("missing control ({scope}, {key})"));
    assert!(!node.disabled, "control ({scope}, {key}) is disabled");
    let [l, t, r, b] = node.bounds.edges();
    let (x, y) = (l + (r - l) / 2, t + (b - t) / 2);
    ui.dispatch(Input::PointerDown { x, y });
    if let Some(id) = ui.dispatch(Input::PointerUp { x, y }) {
        app.activate(id, ui);
    }
    app.drain_widget_events(ui);
    app.set_view(ui);
}

#[test]
fn malformed_and_non_finite_inputs_are_rejected_without_mutation() {
    let fixture = PilotFixture::load_deterministic();
    let mut s = DocumentSession::from_fixture(&fixture, 1);
    let before_sha = s.shadow_sha256().to_owned();
    let bad_inputs = ["", "   ", "abc", "NaN", "inf", "-inf", "12.5abc", "9999999"];
    for bad in bad_inputs {
        let res = s.edit_map_cell_text(0, 0, 0, bad, DisplayMode::Eng);
        assert!(res.is_err(), "expected error for eng input {bad:?}");
        assert!(!s.is_dirty());
        assert_eq!(s.undo_status().undo_count, 0);
        assert_eq!(s.revision(), 0);
    }
    for bad in ["", "xyz", "0xZZ", "1.5"] {
        let res = s.edit_map_cell_text(0, 0, 0, bad, DisplayMode::RawDec);
        assert!(res.is_err(), "expected error for raw_dec input {bad:?}");
    }
    for bad in ["", "0xGGGG", "0x1FFFF"] {
        let res = s.edit_map_cell_text(0, 0, 0, bad, DisplayMode::RawHex);
        assert!(res.is_err(), "expected error for raw_hex input {bad:?}");
    }
    for bad in ["", "GG", "12345"] {
        let res = s.edit_hex_word_text(0x0400, bad, DType::U16, Endian::Big, false);
        assert!(res.is_err(), "expected error for hex word {bad:?}");
    }
    assert_eq!(s.shadow_sha256(), before_sha);
    assert!(s.verify_original_integrity(&fixture.original_sha256, fixture.original_crc32));
}

#[test]
fn out_of_bounds_and_multibyte_straddles_fail_atomically() {
    let fixture = PilotFixture::load_deterministic();
    let mut s = DocumentSession::from_fixture(&fixture, 1);
    assert!(matches!(
        s.edit_map_cell_text(99, 0, 0, "10", DisplayMode::Eng),
        Err(EditError::InvalidMapIndex(99))
    ));
    assert!(matches!(
        s.edit_map_cell_text(0, 99, 0, "10", DisplayMode::Eng),
        Err(EditError::CellOutOfBounds { row: 99, col: 0 })
    ));
    assert!(matches!(
        s.edit_hex_byte(fixture::ROM_LEN, 0xFF),
        Err(EditError::OffsetOutOfBounds { .. })
    ));
    // Straddling EOF with U16 and U32 must fail without changing the final byte.
    let last = fixture::ROM_LEN - 1;
    let orig_last = s.original().read_window_vec(last, 1)[0];
    assert!(matches!(
        s.edit_hex_word_text(last, "ABCD", DType::U16, Endian::Big, false),
        Err(EditError::OffsetOutOfBounds { .. })
    ));
    assert!(matches!(
        s.edit_hex_word_text(
            fixture::ROM_LEN - 2,
            "12345678",
            DType::U32,
            Endian::Little,
            false
        ),
        Err(EditError::OffsetOutOfBounds { .. })
    ));
    assert_eq!(s.shadow().read_window_vec(last, 1)[0], orig_last);
    assert!(!s.is_dirty());
}

#[test]
fn readonly_map_def_rejects_all_edits() {
    let fixture = PilotFixture::load_deterministic();
    let mut ro_def = fixture.defs[0].clone();
    ro_def.name = "Protected Table".to_owned();
    ro_def.address = 0;
    ro_def.rows = 2;
    ro_def.cols = 2;
    ro_def.read_only = true;
    let mut s = DocumentSession::from_raw(
        "ro.bin",
        vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08],
        vec![ro_def],
        2,
    );
    assert!(matches!(
        s.edit_map_cell_text(0, 0, 0, "42", DisplayMode::RawDec),
        Err(EditError::ReadOnlyMap(_))
    ));
    assert!(matches!(s.revert_map(0), Err(EditError::ReadOnlyMap(_))));
    assert!(!s.is_dirty());
    assert_eq!(s.undo_status().undo_count, 0);
}

#[test]
fn multibyte_endian_and_signed_raw_hex_round_trip() {
    let fixture = PilotFixture::load_deterministic();
    let mut i16_be = fixture.defs[0].clone();
    i16_be.name = "Signed BE".to_owned();
    i16_be.address = 0;
    i16_be.rows = 1;
    i16_be.cols = 1;
    i16_be.dtype = DType::I16;
    i16_be.endian = Endian::Big;
    i16_be.kind = MapKind::Constant;
    i16_be.read_only = false;
    i16_be.scaling.equation = "X".to_owned();
    let mut s = DocumentSession::from_raw("endian.bin", vec![0x00; 16], vec![i16_be], 3);

    // Big-Endian U16 word round-trip
    assert!(matches!(
        s.edit_hex_word_text(4, "1234", DType::U16, Endian::Big, false),
        Ok(EditOutcome::Applied {
            changed_bytes: 2,
            ..
        })
    ));
    assert_eq!(s.shadow().read_window_vec(4, 2), vec![0x12, 0x34]);
    assert_eq!(
        s.format_hex_word_for_edit(4, DType::U16, Endian::Big, false)
            .as_deref(),
        Some("1234")
    );

    // Little-Endian U16 word round-trip (must NOT byte-swap)
    assert!(matches!(
        s.edit_hex_word_text(8, "ABCD", DType::U16, Endian::Little, false),
        Ok(EditOutcome::Applied {
            changed_bytes: 2,
            ..
        })
    ));
    assert_eq!(s.shadow().read_window_vec(8, 2), vec![0xCD, 0xAB]);
    let fmt_le = s
        .format_hex_word_for_edit(8, DType::U16, Endian::Little, false)
        .unwrap();
    assert_eq!(fmt_le, "ABCD");
    assert!(matches!(
        s.edit_hex_word_text(8, &fmt_le, DType::U16, Endian::Little, false),
        Ok(EditOutcome::NoOp)
    ));

    // Little-Endian U32 word round-trip
    assert!(matches!(
        s.edit_hex_word_text(12, "01020304", DType::U32, Endian::Little, false),
        Ok(EditOutcome::Applied {
            changed_bytes: 4,
            ..
        })
    ));
    assert_eq!(
        s.shadow().read_window_vec(12, 4),
        vec![0x04, 0x03, 0x02, 0x01]
    );
    assert_eq!(
        s.format_hex_word_for_edit(12, DType::U32, Endian::Little, false)
            .as_deref(),
        Some("01020304")
    );

    // Negative I16 RawHex two's-complement round-trip (-10 -> 0xFFF6)
    assert!(matches!(
        s.edit_map_cell_text(0, 0, 0, "-10", DisplayMode::RawDec),
        Ok(EditOutcome::Applied { .. })
    ));
    let hex = s
        .format_cell_for_edit(0, 0, 0, DisplayMode::RawHex)
        .unwrap();
    assert_eq!(hex, "0xFFF6");
    assert!(matches!(
        s.edit_map_cell_text(0, 0, 0, &hex, DisplayMode::RawHex),
        Ok(EditOutcome::NoOp)
    ));
}

#[test]
fn noop_edits_do_not_push_undo_or_advance_revision() {
    let fixture = PilotFixture::load_deterministic();
    let mut s = DocumentSession::from_fixture(&fixture, 1);
    let current = s.format_cell_for_edit(0, 0, 0, DisplayMode::Eng).unwrap();
    let rev = s.revision();
    let res = s.edit_map_cell_text(0, 0, 0, &current, DisplayMode::Eng);
    assert!(matches!(res, Ok(EditOutcome::NoOp)));
    assert_eq!(s.revision(), rev);
    assert_eq!(s.undo_status().undo_count, 0);
    assert!(!s.is_dirty());
}

#[test]
fn undo_redo_branch_invalidation_limits_and_view_survival() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    assert!(matches!(app.session.undo(), Err(EditError::NothingToUndo)));
    assert!(matches!(app.session.redo(), Err(EditError::NothingToRedo)));

    let _ = app
        .session
        .edit_map_cell_text(0, 0, 0, "18.50", DisplayMode::Eng)
        .unwrap();
    let _ = app
        .session
        .edit_map_cell_text(0, 0, 1, "19.50", DisplayMode::Eng)
        .unwrap();
    assert_eq!(app.session.undo_status().undo_count, 2);

    // Undo once, then branch with a new edit -> redo cleared.
    let _ = app.session.undo().unwrap();
    assert_eq!(app.session.undo_status().redo_count, 1);
    let _ = app
        .session
        .edit_map_cell_text(0, 0, 2, "20.50", DisplayMode::Eng)
        .unwrap();
    assert_eq!(app.session.undo_status().redo_count, 0);
    assert_eq!(app.session.undo_status().undo_count, 2);

    // Undo history survives view switch, theme toggle, dock collapse, and resize.
    app.open_view(PilotTab::Hex);
    app.dark_mode = false;
    app.right_dock = RightDock::None;
    app.bounds = Rect::new(0, 0, 1440, 900);
    app.set_view(&mut ui);
    app.open_view(PilotTab::Maps);
    app.dark_mode = true;
    app.bounds = Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32);
    app.set_view(&mut ui);
    assert_eq!(app.session.undo_status().undo_count, 2);

    // Bounded depth enforcement (256 max)
    for i in 0..(DOC_MAX_UNDO_DEPTH + 20) {
        let r = i % 8;
        let c = (i / 8) % 12;
        let val = format!("{:.2}", 10.0 + (i % 50) as f64 * 0.25);
        let _ = app
            .session
            .edit_map_cell_text(0, r, c, &val, DisplayMode::Eng)
            .unwrap();
    }
    assert_eq!(app.session.undo_status().undo_count, DOC_MAX_UNDO_DEPTH);
}

#[test]
fn overlapping_and_aliased_map_edits_never_double_count_and_restore_clean() {
    let fixture = PilotFixture::load_deterministic();
    let mut s = DocumentSession::from_fixture(&fixture, 1);
    // Main Fuel Injection (map 0) and Cranking Fuel Curve (map 4) both alias 0x0400.
    let orig_bytes = s.original().read_window_vec(0x0400, 2);
    let _ = s
        .edit_hex_byte(0x0400, orig_bytes[0].wrapping_add(1))
        .unwrap();
    let _ = s
        .edit_hex_byte(0x0400, orig_bytes[0].wrapping_add(2))
        .unwrap();
    assert_eq!(
        s.changed_byte_count(),
        1,
        "overlapping edit must not double-count"
    );
    let (_, _, _, map0_changed) = s.read_cell(0, 0, 0).unwrap();
    let (_, _, _, map4_changed) = s.read_cell(4, 0, 0).unwrap();
    assert!(
        map0_changed && map4_changed,
        "alias at 0x0400 must reflect in both maps"
    );

    // Restoring original byte returns document to clean state.
    let _ = s.edit_hex_byte(0x0400, orig_bytes[0]).unwrap();
    assert!(!s.is_dirty());
    assert_eq!(s.changed_byte_count(), 0);
    assert_eq!(s.shadow_crc32(), s.original_crc32());
}

#[test]
fn cross_view_sync_matrix_hex_waveform_3d_inspector_and_bindiff_separation() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    let mut text = build_text_engine().expect("load font");

    // Clean session starts separate from 119-byte donor fixture diff.
    assert!(!app.session.is_dirty());
    assert_eq!(app.session.diff_clusters().len(), 0);
    assert!(!app.fixture.diff_clusters.is_empty());

    let _ = app
        .session
        .edit_map_cell_text(0, 0, 0, "24.50", DisplayMode::Eng)
        .unwrap();
    app.sync_sources();
    let (raw_0, _, _, chg_0) = app.session.read_cell(0, 0, 0).unwrap();
    assert!(chg_0);

    // 3D grid sees edited cell.
    let grid_3d = extract_3d_grid(&app.session, 0, false);
    assert!((grid_3d.vals[0] - app.session.read_cell(0, 0, 0).unwrap().1).abs() < 1e-6);

    // Hex source sees updated shadow bytes at 0x0400.
    let mut buf = [0u8; 2];
    assert_eq!(app.hex_source.read_range(0x0400, &mut buf), 2);
    assert_eq!(u16::from_be_bytes(buf) as f64, raw_0);

    // BIN Diff distinguishes SessionShadow from DonorFixture.
    app.diff_source = DiffSourceMode::SessionShadow;
    assert_eq!(app.session.diff_clusters().len(), 1);
    app.diff_source = DiffSourceMode::DonorFixture;
    assert!(!app.fixture.diff_clusters.is_empty());

    // Status/tab/inspector/waveform all render cleanly after edit.
    for tab in [PilotTab::Maps, PilotTab::Hex, PilotTab::Waveform] {
        app.open_view(tab);
        app.workspace_mode = WorkspaceMode::Split3D;
        app.set_measured_view(&mut ui, &mut text);
        let _ = render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("sync scene");
    }
    assert!(ui
        .semantics()
        .any(|n| n.label.contains("Offline") || n.label.contains("Dirty")));
}

#[test]
fn native_datagrid_and_hexview_inline_edit_and_cancel_via_dispatch_and_sync() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.open_view(PilotTab::Maps);
    app.set_view(&mut ui);

    let grid_id = ui
        .semantics()
        .find(|n| n.role == Role::DataGrid && n.id.key() == "matrix")
        .expect("matrix DataGrid")
        .id;
    let target = ui.semantics().find(|n| n.id == grid_id).unwrap().target;
    assert!(ui
        .perform(target, lutara::Action::SelectCell { row: 1, col: 2 })
        .is_some());
    assert!(ui.perform(target, lutara::Action::StartEdit).is_some());
    app.dispatch_and_sync(&mut ui, Input::Text("21.5"));
    app.dispatch_and_sync(&mut ui, Input::Key(Key::Escape, KeyState::Down));
    assert!(
        !app.session.is_dirty(),
        "Escape must cancel inline edit cleanly"
    );

    let target = ui.semantics().find(|n| n.id == grid_id).unwrap().target;
    assert!(ui.perform(target, lutara::Action::StartEdit).is_some());
    app.dispatch_and_sync(&mut ui, Input::Text("21.5"));
    app.dispatch_and_sync(&mut ui, Input::Key(Key::Enter, KeyState::Down));
    assert!(app.session.is_dirty(), "Enter must commit inline grid edit");

    // HexView inline nibble edit via dispatch_and_sync
    let orig_byte = app.session.original().read_window_vec(0x0500, 1)[0];
    let target_byte = if orig_byte == 0xA5 { 0x5A } else { 0xA5 };
    let target_hex = format!("{target_byte:02X}");
    app.open_view(PilotTab::Hex);
    app.jump_hex(0x0500);
    app.set_view(&mut ui);
    let hex_target = ui
        .semantics()
        .find(|n| n.role == Role::HexView && n.id.key() == "rom_hex")
        .expect("rom_hex HexView")
        .target;
    let _ = ui.perform(hex_target, lutara::Action::Focus);
    let _ = app.drain_widget_events(&mut ui);
    app.dispatch_and_sync(&mut ui, Input::Text(&target_hex[..1]));
    app.dispatch_and_sync(&mut ui, Input::Text(&target_hex[1..2]));
    assert_eq!(
        app.session.shadow().read_window_vec(0x0500, 1)[0],
        target_byte,
        "HexView nibble commit must update shadow byte at 0x0500"
    );
}

#[test]
fn atomic_revert_map_and_all_plus_undo_of_revert_preserve_stock() {
    let fixture = PilotFixture::load_deterministic();
    let mut s = DocumentSession::from_fixture(&fixture, 1);
    let _ = s
        .edit_map_cell_text(0, 0, 0, "18.50", DisplayMode::Eng)
        .unwrap();
    let _ = s
        .edit_map_cell_text(1, 0, 0, "26.00", DisplayMode::Eng)
        .unwrap();
    assert!(s.changed_byte_count() >= 2);

    let _ = s.revert_map(0).unwrap();
    assert_eq!(s.map_changed_cell_count(0), 0);
    assert_eq!(s.map_changed_cell_count(1), 1);

    // Undo of revert restores map 0 edit.
    let _ = s.undo().unwrap();
    assert_eq!(s.map_changed_cell_count(0), 1);

    let _ = s.revert_all().unwrap();
    assert!(!s.is_dirty());
    assert_eq!(s.shadow_crc32(), fixture.original_crc32);
    assert_eq!(s.shadow().as_slice(), s.original().as_slice());
    assert!(s.verify_original_integrity(&fixture.original_sha256, fixture.original_crc32));
}

#[test]
fn unsaved_changes_guard_protects_close_rom_load_defined_and_window_close() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    let _ = app
        .session
        .edit_map_cell_text(0, 0, 0, "18.50", DisplayMode::Eng)
        .unwrap();
    app.sync_sources();
    app.set_view(&mut ui);

    // Guard on close_rom -> Keep Editing preserves edits.
    app.request_document_transition(crate::app::PendingDocumentAction::LoadDocument(
        Document::Empty,
    ));
    assert_eq!(app.active_modal, Some(ModalKind::UnsavedChanges));
    app.set_view(&mut ui);
    click_btn(&mut app, &mut ui, "unsaved_actions", "stay_editing");
    assert_eq!(app.active_modal, None);
    assert!(app.session.is_dirty());

    // Guard on load_defined -> Revert & Continue clears edits and loads clean doc.
    app.request_document_transition(crate::app::PendingDocumentAction::LoadDocument(
        Document::Defined,
    ));
    assert_eq!(app.active_modal, Some(ModalKind::UnsavedChanges));
    app.set_view(&mut ui);
    click_btn(&mut app, &mut ui, "unsaved_actions", "revert_continue");
    assert_eq!(app.active_modal, None);
    assert!(!app.session.is_dirty());

    // Guard on main window close -> Discard & Continue requests WindowAction::Close.
    let _ = app
        .session
        .edit_map_cell_text(0, 0, 1, "19.50", DisplayMode::Eng)
        .unwrap();
    app.request_document_transition(crate::app::PendingDocumentAction::CloseMainWindow);
    assert_eq!(app.active_modal, Some(ModalKind::UnsavedChanges));
    app.set_view(&mut ui);
    click_btn(&mut app, &mut ui, "unsaved_actions", "discard_continue");
    assert!(matches!(
        ui.take_window_action(),
        Some(lutara::WindowAction::Close)
    ));
}

#[test]
fn deterministic_edit_sequence_and_safety_boundary_and_two_doc_isolation() {
    let fixture = PilotFixture::load_deterministic();
    let run_seq = |id: u64| {
        let mut s = DocumentSession::from_fixture(&fixture, id);
        let sel = CellSelection {
            row_start: 0,
            row_end: 1,
            col_start: 0,
            col_end: 1,
        };
        let _ = s
            .edit_map_cell_text(0, 0, 0, "18.50", DisplayMode::Eng)
            .unwrap();
        let _ = s
            .apply_map_selection_step(0, sel, 0.5, DisplayMode::Eng)
            .unwrap();
        let _ = s.apply_map_smooth_3x3(0).unwrap();
        let _ = s.toggle_flag_bit(6, 3).unwrap();
        s
    };
    let a = run_seq(1);
    let b = run_seq(2);
    assert_eq!(a.shadow_sha256(), b.shadow_sha256());
    assert_eq!(a.shadow_crc32(), b.shadow_crc32());
    assert_eq!(a.changed_ranges(), b.changed_ranges());

    // Hardware write guard + runtime action block
    assert_eq!(
        DocumentSession::reject_hardware_write(),
        Err(EditError::HardwareWriteForbidden)
    );
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    assert!(app.handle_edit_action("flash", "flash_write", None, &mut ui));
    assert!(app.matrix_feedback.as_ref().is_some_and(|f| f.is_error));

    // Export restricted to temp_dir
    assert!(a
        .export_synthetic_copy(&PathBuf::from("/root/forbidden-export.bin"))
        .is_err());
    let temp_out = std::env::temp_dir().join("kivituner-phase6b1-synthetic-test.bin");
    let written = a.export_synthetic_copy(&temp_out).expect("temp export");
    assert_eq!(written, fixture::ROM_LEN);
    let _ = std::fs::remove_file(&temp_out);

    // Two-document isolation
    let mut d1 = DocumentSession::from_fixture(&fixture, 10);
    let d2 = DocumentSession::from_fixture(&fixture, 20);
    let _ = d1
        .edit_map_cell_text(0, 2, 2, "30.00", DisplayMode::Eng)
        .unwrap();
    assert!(d1.is_dirty());
    assert!(!d2.is_dirty());
    assert_eq!(d2.undo_status().undo_count, 0);
}
