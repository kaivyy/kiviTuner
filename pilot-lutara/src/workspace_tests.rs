//! Stage D (Phase 6B-3) workspace tests covering versioned persistence, recents pruning,
//! duplicate-file dedup, per-document view-state preservation, per-ROM close & multi-dirty
//! shutdown guards, continuous `lutara::List` Explorer virtualization (2k/5k/10k), layout reset,
//! and detached native pop-out views.

use std::fs;
use std::path::PathBuf;

use lutara::{Input, Key, KeyState, Rect, Role, Ui};

use crate::app::{
    DetachedView, DisplayMode, PendingDocumentAction, PilotApp, PilotTab, RightDock,
    WindowChromeState, DETACHED_VIEWS,
};
use crate::document::DocumentSession;
use crate::file_workflow::{build_synthetic_xdf_with_categories, load_bin_from_path};
use crate::workspace_persist::{
    load_workspace_state, save_workspace_state, PersistedWorkspace, WORKSPACE_SCHEMA_VERSION,
};
use crate::xdf_import::parse_xdf_bytes_validated;

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kivituner-6b3-ws-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn persisted_workspace_round_trips_and_recovers_from_corrupt_or_bad_schema() {
    let dir = tmp_dir("persist");
    let cfg = dir.join("workspace-v1.cfg");
    let existing = dir.join("exists.bin");
    fs::write(&existing, [1u8, 2, 3, 4]).unwrap();

    let mut ws = PersistedWorkspace {
        explorer_open: false,
        explorer_width: 340,
        inspector_width: 380,
        right_dock: RightDock::Inspector,
        split_3d_ratio: 0.61,
        split_wave_ratio: 0.42,
        dark_mode: false,
        recent_files: vec![existing.clone(), dir.join("gone.bin")],
        ..PersistedWorkspace::default()
    };
    save_workspace_state(&cfg, &ws).expect("save ws");
    let loaded = load_workspace_state(&cfg);
    assert!(!loaded.explorer_open);
    assert_eq!(loaded.explorer_width, 340);
    assert_eq!(loaded.inspector_width, 380);
    assert_eq!(loaded.right_dock, RightDock::Inspector);
    assert!(!loaded.dark_mode);
    assert_eq!(loaded.recent_files.len(), 2);

    assert_eq!(ws.prune_missing_recents(), 1);
    assert_eq!(ws.recent_files, vec![existing]);

    // Unsupported schema version resets cleanly to defaults.
    fs::write(&cfg, "schema_version=999\nexplorer_width=9999\n").unwrap();
    let bad_ver = load_workspace_state(&cfg);
    assert_eq!(bad_ver, PersistedWorkspace::default());

    // Malformed garbage resets cleanly to defaults without panicking.
    fs::write(&cfg, b"\0\xffnot=valid\nsplit_3d_ratio=NaN\n").unwrap();
    let corrupt = load_workspace_state(&cfg);
    assert_eq!(corrupt, PersistedWorkspace::default());

    // Out-of-bounds values clamp safely.
    let clamped = PersistedWorkspace::deserialize(&format!(
        "schema_version={WORKSPACE_SCHEMA_VERSION}\nexplorer_width=50\ninspector_width=900\nsplit_3d_ratio=NaN\nsplit_wave_ratio=5.0\n"
    ));
    assert_eq!(clamped.explorer_width, 200);
    assert_eq!(clamped.inspector_width, 420);
    assert!((clamped.split_3d_ratio - 0.52).abs() < 0.001);
    assert!((clamped.split_wave_ratio - 0.75).abs() < 0.001);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multi_doc_view_state_dedup_per_rom_close_and_multi_dirty_shutdown() {
    let dir = tmp_dir("multidoc");
    let path_a = dir.join("rom-a.bin");
    fs::write(&path_a, vec![0x11u8; 64 * 1024]).unwrap();
    let (rom_a, canon_a) = load_bin_from_path(
        &path_a,
        &std::sync::atomic::AtomicBool::new(false),
        &std::sync::atomic::AtomicU64::new(0),
        &std::sync::atomic::AtomicU64::new(0),
    )
    .unwrap();

    let mut app = PilotApp::new();
    let (_, xdf) = build_synthetic_xdf_with_categories(64 * 1024, 32);
    let (defs, report) = parse_xdf_bytes_validated(xdf.as_bytes(), rom_a.as_slice()).unwrap();
    let id_a = app.next_doc_id();
    let doc_a = DocumentSession::from_loaded_bin(
        "rom-a.bin",
        Some(canon_a.clone()),
        rom_a,
        defs,
        Some(report),
        id_a,
    );
    app.open_new_document(doc_a);
    app.selected_map = 5;
    app.explorer_scroll_px = 130;
    app.matrix_focused_cell = (1, 2);
    app.hex_tools.address = 0x0200;
    app.session
        .edit_map_cell_text(5, 0, 0, "10.0", DisplayMode::Eng)
        .unwrap();

    // Open a second distinct ROM and dirty it too.
    app.load_synthetic_dataset(64 * 1024, 24, "SYNTH-B.bin");
    let id_b = app.session.doc_id;
    app.session
        .edit_map_cell_text(0, 0, 0, "20.0", DisplayMode::Eng)
        .unwrap();
    assert_eq!(app.any_dirty_doc_count(), 2);

    // Duplicate open of canonical rom-a switches to existing tab without duplicating.
    let open_before = app.open_doc_summaries().len();
    app.start_open_path(path_a.clone());
    assert_eq!(app.session.doc_id, id_a);
    assert_eq!(app.open_doc_summaries().len(), open_before);
    // Per-document view state survived round-trip!
    assert_eq!(app.selected_map, 5);
    assert_eq!(app.explorer_scroll_px, 130);
    assert_eq!(app.matrix_focused_cell, (1, 2));
    assert_eq!(app.hex_tools.address, 0x0200);

    // Close main window with multiple dirty ROMs is blocked by UnsavedChanges modal.
    assert!(app.request_document_transition(PendingDocumentAction::CloseMainWindow));
    assert_eq!(
        app.active_modal,
        Some(crate::app::ModalKind::UnsavedChanges)
    );
    app.active_modal = None;
    app.pending_discard = None;

    // Close other dirty ROMs is guarded.
    assert!(app.request_document_transition(PendingDocumentAction::CloseOtherDocs));
    assert_eq!(
        app.active_modal,
        Some(crate::app::ModalKind::UnsavedChanges)
    );

    // Close specific dirty ROM B is guarded.
    assert!(app.request_document_transition(PendingDocumentAction::CloseDoc(id_b)));
    assert_eq!(
        app.active_modal,
        Some(crate::app::ModalKind::UnsavedChanges)
    );
    app.close_doc_by_id_immediate(id_b);
    assert_eq!(app.any_dirty_doc_count(), 1);
    assert_eq!(app.session.doc_id, id_a);

    // Layout reset restores canonical defaults.
    app.explorer_width = 390;
    app.inspector_width = 400;
    app.right_dock = RightDock::Scanner;
    app.reset_workspace_layout();
    assert_eq!(app.explorer_width, 264);
    assert_eq!(app.inspector_width, 296);
    assert_eq!(app.right_dock, RightDock::None);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn continuous_explorer_list_bounds_mounted_rows_across_2k_5k_and_10k_maps() {
    for count in [2000usize, 5000, 10_000] {
        let mut app = PilotApp::new();
        app.bounds = Rect::new(0, 0, 1280, 800);
        app.explorer_open = true;
        app.load_synthetic_dataset(1024 * 1024, count, "SYNTH-SCALE.bin");
        app.open_view(PilotTab::Maps);
        let mut ui = Ui::default();
        app.set_view(&mut ui);

        let list = ui
            .semantics()
            .find(|n| n.role == Role::List && n.id.scope() == "exp_list")
            .expect("exp_list present");
        let target = list.target;
        let scroll = list.scroll.expect("scroll metadata");
        let expected_rows = count + 8; // 8 categories
        assert_eq!(scroll.count, Some(expected_rows));
        assert!(
            scroll.mounted <= 32,
            "count={count} mounted too many rows: {}",
            scroll.mounted
        );

        // Keyboard Tab + End scrolls continuous List cleanly to bottom.
        let _ = ui.dispatch(Input::Key(Key::Tab, KeyState::Down));
        ui.perform(target, lutara::Action::Focus);
        if let Some(owner) = ui.dispatch(Input::Key(Key::End, KeyState::Down)) {
            if let Some(next_off) = ui.scroll_change(owner) {
                app.explorer_scroll_px = next_off;
                app.set_view(&mut ui);
                assert!(app.explorer_scroll_px > 0);
            }
        }
    }
}

#[test]
fn detached_popout_views_render_without_duplicating_rom_state() {
    let mut app = PilotApp::new();
    app.load_synthetic_dataset(64 * 1024, 16, "SYNTH-POP.bin");
    app.session
        .edit_map_cell_text(0, 0, 0, "44.0", DisplayMode::Eng)
        .unwrap();
    app.sync_sources();

    for dv in DETACHED_VIEWS {
        let [w, h] = dv.default_size();
        let mut ui = Ui::default();
        ui.set_view(app.standalone_detached_view(
            dv,
            Rect::new(0, 0, w as i32, h as i32),
            WindowChromeState::default(),
        ));
        assert!(
            ui.semantics().next().is_some(),
            "detached view {dv:?} must emit semantics"
        );
    }
    assert_eq!(
        DetachedView::for_workspace_mode(crate::app::WorkspaceMode::Full3D),
        DetachedView::Surface3D
    );
    assert_eq!(
        DetachedView::for_workspace_mode(crate::app::WorkspaceMode::SplitWave),
        DetachedView::Waveform
    );
    assert_eq!(
        DetachedView::for_workspace_mode(crate::app::WorkspaceMode::Table2D),
        DetachedView::Map2D
    );
}

#[test]
fn fb1_fb2_fb3_published_dev8_adoption_in_pilot_app() {
    use lutara::{MonitorWorkArea, Scene, ShortcutChord, TextEngine, WindowPlacement};

    // FB-2: Persisted window positions round-trip safely and recover off-screen / NaN DPI.
    let dir = tmp_dir("fb2_pos");
    let cfg = dir.join("workspace-v1.cfg");
    let ws = PersistedWorkspace {
        window_positions: vec![(1, [120, 90]), (14, [6400, 200]), (15, [99_999, -50])],
        ..PersistedWorkspace::default()
    };
    save_workspace_state(&cfg, &ws).expect("save ws");
    let loaded = load_workspace_state(&cfg);
    assert_eq!(
        loaded.window_positions,
        vec![(1, [120, 90]), (14, [6400, 200])]
    );
    let primary = MonitorWorkArea::from_physical(0, 0, 1920, 1080, 1.0);
    let bad_dpi = MonitorWorkArea::from_physical(0, 0, 1280, 720, f64::NAN);
    assert_eq!(bad_dpi.scale_factor, 1.0);
    let recovered = WindowPlacement::new()
        .position([6400, 200])
        .sanitize_for_monitors([900, 600], &[primary], Some(primary))
        .expect("recovered coordinate");
    assert!(recovered[0] >= 0 && recovered[0] + 900 <= 1920);
    assert!(recovered[1] >= 0 && recovered[1] + 600 <= 1080);
    let _ = fs::remove_dir_all(&dir);

    // FB-1: DataGrid and HexView render cleanly with published .font_family("JetBrains Mono").
    const JB: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
    let mut engine = TextEngine::new(JB, "JetBrains Mono").expect("load font");
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    ui.set_shortcuts(crate::windows::build_app_shortcuts());
    app.set_measured_view(&mut ui, &mut engine);
    let mut scene = Scene::default();
    engine
        .append_ui_sync(&mut scene, &mut ui)
        .expect("render pilot with FB-1/FB-3");
    assert!(scene.command_count() > 0);

    // FB-3: Global shortcut table dispatches exact-once through PilotApp without duplicating Undo.
    let _ = ui.dispatch(Input::chord(
        ShortcutChord::primary('k').expect("chord"),
        KeyState::Down,
    ));
    assert!(app.drain_widget_events(&mut ui));
    assert_eq!(
        app.active_modal,
        Some(crate::app::ModalKind::CommandPalette)
    );
    assert!(!app.drain_widget_events(&mut ui));
    let _ = ui.dispatch(Input::chord(ShortcutChord::escape(), KeyState::Down));
    assert!(app.drain_widget_events(&mut ui));
    assert_eq!(app.active_modal, None);
    let _ = ui.dispatch(Input::chord(
        ShortcutChord::primary('o').expect("chord"),
        KeyState::Down,
    ));
    assert!(app.drain_widget_events(&mut ui));
    assert_eq!(app.active_modal, Some(crate::app::ModalKind::SmartOpen));
    let _ = ui.dispatch(Input::chord(ShortcutChord::escape(), KeyState::Down));
    let _ = app.drain_widget_events(&mut ui);
    assert_eq!(app.active_modal, None);
}

#[test]
fn shortcuts_modal_guard_empty_inspector_and_cached_bindiff() {
    use crate::app::{Document, ModalKind};
    use crate::panels::inspector;
    use lutara::{ShortcutChord, TextEngine, Ui};

    const JB: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
    let mut engine = TextEngine::new(JB, "JetBrains Mono").expect("load font");
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    ui.set_shortcuts(crate::windows::build_app_shortcuts());
    app.set_measured_view(&mut ui, &mut engine);

    // Unfocused Ctrl+K must consume the shortcut before activation so win_controls::close never fires.
    let _ = ui.dispatch(Input::chord(
        ShortcutChord::primary('k').expect("chord"),
        KeyState::Down,
    ));
    let (consumed, changed) = crate::windows::dispatch_shortcuts_first(&mut app, &mut ui);
    assert!(consumed && changed);
    assert_eq!(app.active_modal, Some(ModalKind::CommandPalette));
    assert!(app.pending_window_action.is_none());
    app.set_measured_view(&mut ui, &mut engine);

    // While a modal is active, Ctrl+O / Ctrl+S / Ctrl+F are blocked; Escape closes modal.
    for ch in ['o', 's', 'f'] {
        let _ = ui.dispatch(Input::chord(
            ShortcutChord::primary(ch).expect("chord"),
            KeyState::Down,
        ));
        let (c, chg) = crate::windows::dispatch_shortcuts_first(&mut app, &mut ui);
        assert!(c && !chg);
        assert_eq!(app.active_modal, Some(ModalKind::CommandPalette));
    }
    let _ = ui.dispatch(Input::chord(ShortcutChord::escape(), KeyState::Down));
    let (c, chg) = crate::windows::dispatch_shortcuts_first(&mut app, &mut ui);
    assert!(c && chg);
    assert_eq!(app.active_modal, None);
    app.set_measured_view(&mut ui, &mut engine);

    // Ctrl+B toggles explorer, Ctrl+, opens Preferences, F1 opens Keyboard Shortcuts.
    let explorer_before = app.explorer_open;
    let _ = ui.dispatch(Input::chord(
        ShortcutChord::primary('b').expect("chord"),
        KeyState::Down,
    ));
    let _ = crate::windows::dispatch_shortcuts_first(&mut app, &mut ui);
    assert_eq!(app.explorer_open, !explorer_before);
    app.set_measured_view(&mut ui, &mut engine);

    let _ = ui.dispatch(Input::chord(
        ShortcutChord::primary(',').expect("chord"),
        KeyState::Down,
    ));
    let _ = crate::windows::dispatch_shortcuts_first(&mut app, &mut ui);
    assert_eq!(app.active_modal, Some(ModalKind::Preferences));
    app.active_modal = None;
    app.set_measured_view(&mut ui, &mut engine);

    let _ = ui.dispatch(Input::chord(
        ShortcutChord::fn_key(1).expect("F1"),
        KeyState::Down,
    ));
    let _ = crate::windows::dispatch_shortcuts_first(&mut app, &mut ui);
    assert_eq!(app.active_modal, Some(ModalKind::Shortcuts));
    app.active_modal = None;

    // wb_scan_run/run_scan unshadowed routes to parity handler and starts scanner_worker cleanly.
    assert!(app.handle_parity_action("wb_scan_run", "run_scan", &mut ui));
    app.domain.scanner_worker.cancel();

    // Inspector must not panic when Document::Empty or Document::Rom has no definitions.
    app.document = Document::Empty;
    let _ = inspector(&app, 320);
    app.document = Document::Rom;
    let _ = inspector(&app, 320);

    // Cached BinDiff returns the same Rc allocation on repeated calls without mutation.
    app.document = Document::Defined;
    let d1 = app.compute_bindiff_view();
    let d2 = app.compute_bindiff_view();
    assert!(std::rc::Rc::ptr_eq(&d1, &d2));

    // SGO/ODX delegation produces honest read-only diagnostics on invalid payloads without panicking.
    let dir = tmp_dir("containers");
    let bad_sgo = dir.join("bad.sgo");
    fs::write(&bad_sgo, b"not-a-valid-sgo").unwrap();
    let sgo_sum = crate::formats_import::inspect_oem_container_from_path(&bad_sgo).unwrap();
    assert_eq!(sgo_sum.kind, "SGO");
    assert_eq!(sgo_sum.segments, 0);
    assert!(sgo_sum.extracted_rom.is_none());
    assert!(sgo_sum.detail.contains("non-standard/opaque"));
    let bad_odx = dir.join("bad.odx");
    fs::write(&bad_odx, b"<INVALID/>").unwrap();
    let odx_sum = crate::formats_import::inspect_oem_container_from_path(&bad_odx).unwrap();
    assert_eq!(odx_sum.kind, "ODX");
    assert_eq!(odx_sum.segments, 0);
    assert!(odx_sum.extracted_rom.is_none());
    let _ = fs::remove_dir_all(&dir);
}
