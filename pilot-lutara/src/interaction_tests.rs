//! End-to-end real UI interaction tests exercising `PilotApp` + `Ui::dispatch` flows.

use std::fs;
use std::time::{Duration, Instant};

use lutara::{Input, Rect, Ui};

use crate::app::{
    DisplayMode, Document, ModalKind, PendingDocumentAction, PilotApp, RightDock, WorkspaceMode,
};
use crate::build_text_engine;
use crate::document::DocumentSession;
use crate::surface3d::nonplanar::nonplanar_rom_and_def;

fn click_control(
    app: &mut PilotApp,
    ui: &mut Ui,
    text: &mut lutara::TextEngine,
    scope: &str,
    key: &str,
) {
    let bounds = ui
        .semantics()
        .find(|n| n.id.scope() == scope && n.id.key() == key)
        .map(|n| n.bounds)
        .unwrap_or_else(|| panic!("control {scope}/{key} not found in semantics"));
    let [l, t, r, b] = bounds.edges();
    let (x, y) = ((l + r) / 2, (t + b) / 2);
    let _ = app.handle_pointer(Input::PointerDown { x, y }, ui);
    let _ = ui.dispatch(Input::PointerDown { x, y });
    let _ = app.handle_pointer(Input::PointerUp { x, y }, ui);
    if let Some(id) = ui.dispatch(Input::PointerUp { x, y }) {
        let _ = app.activate(id, ui);
    }
    let _ = app.drain_widget_events(ui);
    app.set_measured_view(ui, text);
}

#[test]
fn real_ui_flows_edit_crc_theme_density_updater_and_telemetry() {
    let mut text = build_text_engine().expect("text engine");
    let mut app = PilotApp::new();
    app.bounds = Rect::new(0, 0, 1280, 800);
    app.right_dock = RightDock::Inspector;
    let mut ui = Ui::default();
    app.set_measured_view(&mut ui, &mut text);

    // 1. Menu open and dismiss via scrim.
    click_control(&mut app, &mut ui, &mut text, "menu_triggers", "file");
    assert!(app.open_menu.is_some());
    click_control(&mut app, &mut ui, &mut text, "scrim", "scrim");
    assert!(app.open_menu.is_none());

    // 2. Dark <-> Light theme toggle.
    assert!(app.dark_mode);
    click_control(&mut app, &mut ui, &mut text, "status_bar", "theme_btn");
    assert!(!app.dark_mode);
    click_control(&mut app, &mut ui, &mut text, "status_bar", "theme_btn");
    assert!(app.dark_mode);

    // 3. Matrix compact & fit toggles.
    click_control(
        &mut app,
        &mut ui,
        &mut text,
        "matrix_tools",
        "compact_toggle",
    );
    assert!(app.matrix_compact);
    click_control(&mut app, &mut ui, &mut text, "matrix_tools", "fit_toggle");
    assert!(app.matrix_fit);

    // 4. Edit -> dirty CRC label -> undo -> redo -> revert -> clean.
    click_control(&mut app, &mut ui, &mut text, "matrix_tools", "inc_cell");
    assert!(app.session.is_dirty());
    assert!(ui.semantics().any(|n| n.id.scope() == "menu_pills"
        && n.id.key() == "checksum"
        && n.label.contains("(edited)")));
    click_control(&mut app, &mut ui, &mut text, "matrix_tools", "undo");
    assert!(!app.session.is_dirty());
    click_control(&mut app, &mut ui, &mut text, "matrix_tools", "redo");
    assert!(app.session.is_dirty());
    // Scroll Inspector down to reach Change Ledger `Rev Map` inside `ScrollArea`
    app.inspector_scroll_px = 420;
    app.set_measured_view(&mut ui, &mut text);
    click_control(&mut app, &mut ui, &mut text, "inspector_edit", "revert_map");
    assert!(!app.session.is_dirty());
    app.inspector_scroll_px = 0;

    // 5. Updater synthetic local manifest verification while live network stays disabled.
    app.active_modal = Some(ModalKind::Updater);
    app.set_measured_view(&mut ui, &mut text);
    let online_btn = ui
        .semantics()
        .find(|n| n.id.key() == "up_check")
        .expect("up_check present");
    assert!(online_btn.disabled);
    click_control(&mut app, &mut ui, &mut text, "up_footer", "up_verify_local");
    assert!(matches!(
        app.updater_outcome,
        Some(crate::updater_model::UpdateCheckOutcome::UpToDate { .. })
    ));

    // 6. Telemetry Connect Sim / Disconnect controls show full labels & stay consistent.
    app.active_modal = Some(ModalKind::Telemetry);
    app.set_measured_view(&mut ui, &mut text);
    let disc_lbl = ui
        .semantics()
        .find(|n| n.id.key() == "sim_disconnect")
        .map(|n| n.label.to_owned())
        .expect("sim_disconnect present");
    assert_eq!(disc_lbl, "Disconnect");
    click_control(&mut app, &mut ui, &mut text, "tel_sim_btns", "sim_connect");
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        app.parity.hw_sim.poll();
        if !app.parity.hw_sim.state.is_busy() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.parity.hw_sim.state.is_connected());
    app.set_measured_view(&mut ui, &mut text);
    click_control(
        &mut app,
        &mut ui,
        &mut text,
        "tel_sim_btns",
        "sim_disconnect",
    );
    assert!(!app.parity.hw_sim.state.is_connected());
}

#[test]
fn unsaved_changes_supports_save_as_continue_revert_and_discard() {
    let mut text = build_text_engine().expect("text engine");
    let mut ui = Ui::default();
    let mut app = PilotApp::new();
    app.bounds = Rect::new(0, 0, 1280, 800);
    let _ = app
        .session
        .edit_map_cell_text(0, 0, 0, "14.8", DisplayMode::Eng);
    app.sync_sources();
    app.request_document_transition(PendingDocumentAction::LoadDocument(Document::Empty));
    assert_eq!(app.active_modal, Some(ModalKind::UnsavedChanges));
    app.set_measured_view(&mut ui, &mut text);

    // Save As & Continue transitions to ExportChecksum, saves copy, then executes deferred LoadDocument(Empty).
    let out_path = std::env::temp_dir().join(format!("kivi-save-cont-{}.bin", std::process::id()));
    let _ = fs::remove_file(&out_path);
    app.save_path_input = out_path.display().to_string();
    app.save_overwrite = true;
    click_control(
        &mut app,
        &mut ui,
        &mut text,
        "unsaved_actions",
        "save_as_continue",
    );
    assert_eq!(app.active_modal, Some(ModalKind::ExportChecksum));
    assert!(app.pending_after_save.is_some());
    app.execute_save_as();
    assert!(out_path.exists());
    assert_eq!(app.document, Document::Empty);
    assert!(app.pending_after_save.is_none());
    let _ = fs::remove_file(&out_path);

    // Revert & Continue restores original bytes and continues.
    app.load_document_immediate(Document::Defined);
    let orig_0 = app.session.original().read_window_vec(0x0400, 2);
    let _ = app
        .session
        .edit_map_cell_text(0, 0, 0, "19.5", DisplayMode::Eng);
    assert!(app.session.is_dirty());
    app.request_document_transition(PendingDocumentAction::ResetSession);
    app.set_measured_view(&mut ui, &mut text);
    click_control(
        &mut app,
        &mut ui,
        &mut text,
        "unsaved_actions",
        "revert_continue",
    );
    assert_eq!(app.session.shadow().read_window_vec(0x0400, 2), orig_0);
    assert!(!app.session.is_dirty());

    // Discard & Continue drops pending edits and loads target doc.
    let _ = app
        .session
        .edit_map_cell_text(0, 0, 0, "20.0", DisplayMode::Eng);
    assert!(app.session.is_dirty());
    app.request_document_transition(PendingDocumentAction::LoadDocument(Document::Empty));
    app.set_measured_view(&mut ui, &mut text);
    click_control(
        &mut app,
        &mut ui,
        &mut text,
        "unsaved_actions",
        "discard_continue",
    );
    assert_eq!(app.document, Document::Empty);
}

#[test]
fn nonplanar_3d_camera_controls_and_dock_scroll_areas_are_wired() {
    let mut text = build_text_engine().expect("text engine");
    let (ve_rom, ve_def) = nonplanar_rom_and_def();
    let mut app = PilotApp::new();
    app.bounds = Rect::new(0, 0, 1280, 800);
    app.open_new_document(DocumentSession::from_raw(
        "ve-nonplanar.bin",
        ve_rom,
        vec![ve_def],
        77,
    ));
    app.set_mode(WorkspaceMode::Full3D);
    let mut ui = Ui::default();
    app.set_measured_view(&mut ui, &mut text);

    let z0 = app.surface_3d.zoom;
    click_control(&mut app, &mut ui, &mut text, "surface_zoom", "zoom_in");
    assert!(app.surface_3d.zoom > z0);
    app.surface_3d.orbit(60.0, 20.0);
    app.surface_3d.pan(12.0, -8.0);
    click_control(&mut app, &mut ui, &mut text, "surface_zoom", "reset");
    assert!((app.surface_3d.zoom - 1.0).abs() < 1e-6);
    assert!((app.surface_3d.pan_x).abs() < 1e-6);

    // Inspector & Scanner expose scrollable areas (`insp_scroll` / `scn_scroll`).
    app.right_dock = RightDock::Inspector;
    app.set_measured_view(&mut ui, &mut text);
    assert!(ui.semantics().any(|n| n.id.scope() == "insp_scroll"));
    app.right_dock = RightDock::Scanner;
    app.set_measured_view(&mut ui, &mut text);
    assert!(ui.semantics().any(|n| n.id.scope() == "scn_scroll"));
}
