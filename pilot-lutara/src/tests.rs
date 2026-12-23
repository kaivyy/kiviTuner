use super::{build_text_engine, fixture};
use crate::app::{PilotApp, PilotTab, WINDOW_HEIGHT, WINDOW_WIDTH};
use crate::qualify::{activate_at, fnv1a_64};
use crate::views::render_scene;
use lutara::{CpuSurface, Input, Rect, Ui};
use lutara::{Key, KeyState, RedrawMode, Role};

fn click(app: &mut PilotApp, ui: &mut Ui, scope: &str, key: &str) {
    let bounds = ui
        .semantics()
        .find(|node| node.id.scope() == scope && node.id.key() == key)
        .expect("visible control")
        .bounds;
    if let Some(id) = activate_at(ui, bounds) {
        app.activate(id, ui);
    }
}

fn select_menu_item(app: &mut PilotApp, ui: &mut Ui, label: &str) {
    let bounds = ui
        .semantics()
        .find(|node| node.label == label)
        .expect("visible menu item")
        .bounds;
    if let Some(id) = activate_at(ui, bounds) {
        app.activate(id, ui);
    }
}

#[test]
fn readonly_fixture_sha256_and_crc_remain_invariant_across_all_views() {
    let mut app = PilotApp::new();
    let initial_sha = app.fixture.original_sha256.clone();
    let initial_crc = app.fixture.original_crc32;
    let mut ui = Ui::default();
    let mut text = build_text_engine().expect("load font");
    let bounds = Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32);

    for tab in PilotTab::ALL {
        app.active_tab = tab;
        app.set_view(&mut ui);
        let _ = render_scene(&ui, &mut text, app.active_theme(), bounds).expect("scene");
        assert!(app.fixture.verify_original_integrity());
    }
    app.dark_mode = false;
    app.set_view(&mut ui);
    let _ = render_scene(&ui, &mut text, app.active_theme(), bounds).expect("light scene");

    assert_eq!(app.fixture.original_sha256, initial_sha);
    assert_eq!(app.fixture.original_crc32, initial_crc);
}

#[test]
fn semantic_tree_exposes_roles_and_readonly_hex_rejects_edits() {
    let mut app = PilotApp::new();
    let initial_sha = app.fixture.original_sha256.clone();
    let initial_crc = app.fixture.original_crc32;
    let mut ui = Ui::default();
    app.set_view(&mut ui);

    let tabs: Vec<_> = ui.semantics().filter(|n| n.role == Role::Tab).collect();
    assert_eq!(tabs.len(), 1, "only the open document view gets a tab");

    app.active_tab = PilotTab::Maps;
    app.set_view(&mut ui);
    assert!(
        ui.semantics().any(|n| n.role == Role::DataGrid),
        "Maps slice must expose Role::DataGrid"
    );

    app.active_tab = PilotTab::Hex;
    app.set_view(&mut ui);
    let hex_node = ui
        .semantics()
        .find(|n| n.role == Role::HexView)
        .expect("Hex slice must expose Role::HexView");
    let [hx0, hy0, hx1, hy1] = hex_node.bounds.edges();
    let hex_sem = hex_node.hex.expect("HexSemantic payload");
    assert!(hex_sem.read_only, "ROM HexView pilot must remain read-only");
    assert_eq!(hex_sem.total_bytes, fixture::ROM_LEN as u64);

    // Focus HexView and send synthetic edit/paste inputs: read-only guard keeps ROM invariant.
    let _ = ui.dispatch(Input::PointerDown {
        x: (hx0 + hx1) / 2,
        y: (hy0 + hy1) / 2,
    });
    let _ = ui.dispatch(Input::PointerUp {
        x: (hx0 + hx1) / 2,
        y: (hy0 + hy1) / 2,
    });
    let _ = ui.dispatch(Input::Text("deadbeef"));
    let _ = ui.dispatch(Input::Paste("ff00"));
    assert!(app.fixture.verify_original_integrity());
    assert_eq!(app.fixture.original_sha256, initial_sha);
    assert_eq!(app.fixture.original_crc32, initial_crc);

    app.active_tab = PilotTab::Telemetry;
    app.set_view(&mut ui);
    assert!(
        ui.semantics().filter(|n| n.role == Role::Custom).count() >= 2,
        "Telemetry slice must mount chart widgets"
    );
}

#[test]
fn workspace_navigation_preserves_theme_across_switches() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.set_view(&mut ui);

    click(&mut app, &mut ui, "menus", "view");
    select_menu_item(&mut app, &mut ui, "Light theme");
    assert!(!app.dark_mode);

    for expected in [
        PilotTab::Maps,
        PilotTab::Hex,
        PilotTab::Telemetry,
        PilotTab::Overview,
    ] {
        if expected == PilotTab::Overview {
            click(&mut app, &mut ui, "workspace_tabs", "overview");
        } else {
            click(&mut app, &mut ui, "workspace_modes", expected.key());
        }
        assert_eq!(app.active_tab, expected);
        assert!(!app.dark_mode);
    }
    click(&mut app, &mut ui, "menus", "xdf");
    select_menu_item(&mut app, &mut ui, "Definitions");
    assert_eq!(app.active_tab, PilotTab::Config);
}

#[test]
fn light_dark_theme_toggle_renders_distinct_deterministic_frames() {
    let bounds = Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32);
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    let mut text = build_text_engine().expect("load font");
    let mut surf = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("cpu surface");

    app.dark_mode = true;
    app.set_view(&mut ui);
    let dark_scene = render_scene(&ui, &mut text, app.active_theme(), bounds).expect("dark");
    surf.render(&dark_scene);
    let dark_px = surf.rgba().to_vec();

    app.dark_mode = false;
    app.set_view(&mut ui);
    let light_scene = render_scene(&ui, &mut text, app.active_theme(), bounds).expect("light");
    surf.render(&light_scene);
    let light_px = surf.rgba().to_vec();

    assert_ne!(dark_px, light_px);
}

#[test]
fn keyboard_focus_tab_traversal_and_clean_shutdown_dispatch() {
    let app = PilotApp::new();
    let mut ui = Ui::default();
    app.set_view(&mut ui);
    for _ in 0..8 {
        assert_eq!(ui.dispatch(Input::Key(Key::Tab, KeyState::Down)), None);
    }
    assert_eq!(ui.dispatch(Input::Key(Key::Escape, KeyState::Down)), None);
    assert_eq!(ui.next_frame(), None);
}

#[test]
fn responsive_shell_keeps_supported_content_inside_the_viewport() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    for (width, height) in [(640, 480), (1200, 760), (1440, 900)] {
        for tab in PilotTab::ALL {
            app.active_tab = tab;
            app.bounds = Rect::new(0, 0, width, height);
            app.set_view(&mut ui);
            let nodes: Vec<_> = ui.semantics().collect();
            assert!(nodes
                .iter()
                .any(|n| n.id.key() == "mode" && n.bounds.edges()[3] > height - 26));
            assert!(!nodes.iter().any(|n| n.id.key() == "inspector_title"));
            assert_eq!(
                nodes.iter().any(|n| n.id.key() == "explorer_title"),
                width >= 900
            );
            for node in nodes {
                let [l, t, r, b] = node.bounds.edges();
                assert!(l >= 0 && t >= 0 && r <= width && b <= height, "{node:?}");
            }
        }
    }
}

#[test]
fn chrome_and_editor_keep_their_horizontal_insets_when_resized() {
    use crate::theme::{
        CHROME_INSET, EXPLORER_WIDTH, INSPECTOR_WIDTH, RAIL_WIDTH, TAB_INSET, WORKBENCH_GAP,
        WORKSPACE_INSET,
    };

    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.open_view(PilotTab::Maps);
    for (width, inspector) in [(640, false), (960, false), (1280, false), (1440, true)] {
        app.inspector_open = inspector;
        app.resize(Rect::new(0, 0, width, 760), &mut ui);
        let bounds = |scope, key| {
            ui.semantics()
                .find(|node| node.id.scope() == scope && node.id.key() == key)
                .unwrap_or_else(|| panic!("missing {scope}/{key} at {width}"))
                .bounds
                .edges()
        };
        assert_eq!(
            bounds("menu_chrome", "kivi_mark")[0],
            i32::from(CHROME_INSET)
        );
        assert_eq!(
            bounds("menu_chrome", "session")[2],
            width - i32::from(CHROME_INSET)
        );
        assert_eq!(bounds("rom_document", "rom_label")[0], i32::from(TAB_INSET));
        assert_eq!(
            bounds("session_status", "offline")[0],
            i32::from(CHROME_INSET)
        );
        assert_eq!(
            bounds("session_status", "mode")[2],
            width - i32::from(CHROME_INSET)
        );

        let editor_left = i32::from(RAIL_WIDTH + WORKBENCH_GAP)
            + if width >= 900 {
                i32::from(EXPLORER_WIDTH + WORKBENCH_GAP)
            } else {
                0
            };
        let editor_right = width
            - if inspector {
                i32::from(INSPECTOR_WIDTH + WORKBENCH_GAP)
            } else {
                0
            };
        let inset = i32::from(WORKSPACE_INSET);
        let grid = ui
            .semantics()
            .find(|node| node.role == Role::DataGrid)
            .unwrap()
            .bounds
            .edges();
        assert_eq!(
            (grid[0], grid[2]),
            (editor_left + inset, editor_right - inset)
        );
        assert_eq!(bounds("workspace_modes", "maps")[0], grid[0]);
        assert_eq!(bounds("workspace_content", "page_title")[0], grid[0]);
    }
}

#[test]
fn hex_caret_survives_navigation_and_resize() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.active_tab = PilotTab::Hex;
    app.set_view(&mut ui);
    let bounds = ui
        .semantics()
        .find(|n| n.role == Role::HexView)
        .unwrap()
        .bounds;
    activate_at(&mut ui, bounds);
    ui.dispatch(Input::Key(Key::ArrowRight, KeyState::Down));
    let before = ui.semantics().find_map(|n| n.hex).unwrap();
    click(&mut app, &mut ui, "workspace_modes", "maps");
    click(&mut app, &mut ui, "workspace_modes", "hex");
    app.resize(Rect::new(0, 0, 640, 480), &mut ui);
    let after = ui.semantics().find_map(|n| n.hex).unwrap();
    assert_eq!(before.caret_offset, after.caret_offset);
    assert!(after.read_only);
}

#[test]
fn session_dialog_dismisses_and_returns_focus_without_a_deadline() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.set_view(&mut ui);
    click(&mut app, &mut ui, "menu_chrome", "session");
    assert!(ui.semantics().any(|n| n.label == "Close"));
    assert!(ui.semantics().any(|n| n.label == "Close" && n.focused));
    ui.dispatch(Input::Key(Key::Escape, KeyState::Down));
    assert!(ui.semantics().any(|n| n.id.key() == "session" && n.focused));
    assert!(ui.next_frame().is_none());
}

#[test]
fn grid_dispatch_cannot_open_or_commit_a_calibration_edit() {
    let mut app = PilotApp::new();
    app.active_tab = PilotTab::Maps;
    let mut ui = Ui::default();
    app.set_view(&mut ui);
    let grid = ui.semantics().find(|n| n.role == Role::DataGrid).unwrap();
    let id = grid.id;
    let [left, top, _, _] = grid.bounds.edges();
    let (x, y) = (left + 64, top + 36);
    ui.dispatch(Input::PointerDown { x, y });
    ui.dispatch(Input::PointerUp { x, y });
    for input in [
        Input::Key(Key::Enter, KeyState::Down),
        Input::Text("1200"),
        Input::Paste("9999"),
        Input::Key(Key::Enter, KeyState::Down),
    ] {
        ui.dispatch(input);
        assert!(!ui.grid_events(id).iter().any(|event| matches!(
            event,
            lutara::GridEvent::EditStarted { .. } | lutara::GridEvent::EditCommitted { .. }
        )));
    }
    assert!(app.fixture.verify_original_integrity());
}

#[test]
fn fractional_scale_capture_is_deterministic_and_uses_bounded_masks() {
    let mut app = PilotApp::new();
    app.bounds = Rect::new(0, 0, 640, 480);
    let mut ui = Ui::default();
    let mut text = build_text_engine().unwrap();
    text.set_scale(1.25);
    app.set_view(&mut ui);
    let scene = render_scene(&ui, &mut text, app.active_theme(), app.bounds).unwrap();
    let mut surface = CpuSurface::new(800, 600).unwrap();
    surface.render_incremental(&scene, 1.25);
    let first = fnv1a_64(surface.rgba());
    surface.render_incremental(&scene, 1.25);
    assert_eq!(first, fnv1a_64(surface.rgba()));
    let (entries, bytes, _, _) = text.mask_stats();
    assert!(entries > 0 && entries <= 512 && bytes <= 256 * 1024);
}

#[test]
fn cpu_surface_primed_incremental_zero_delta_and_oracle_parity() {
    let bounds = Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32);
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    let mut text = build_text_engine().expect("load font");
    let mut surf = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("cpu surface");
    let mut oracle = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("oracle surface");

    for tab in PilotTab::ALL {
        app.active_tab = tab;
        app.set_view(&mut ui);
        let scene = render_scene(&ui, &mut text, app.active_theme(), bounds).expect("scene");
        // Two priming passes followed by identical repeat -> zero dirty pixels!
        let _ = surf.render_incremental(&scene, 1.0);
        let _ = surf.render_incremental(&scene, 1.0);
        let third = surf.render_incremental(&scene, 1.0);
        assert_eq!(
            third.mode,
            RedrawMode::Unchanged,
            "primed unchanged frame on {:?} must skip work",
            tab
        );
        assert_eq!(third.dirty_pixels, 0);

        oracle.render(&scene);
        assert_eq!(
            surf.rgba(),
            oracle.rgba(),
            "incremental redraw diverged from oracle on {:?}",
            tab
        );
    }
}

#[test]
fn sample_document_search_filter_and_close_use_real_dispatch() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.document = crate::app::Document::Empty;
    app.set_view(&mut ui);
    assert!(ui.semantics().any(|n| n.id.key() == "empty_title"));
    click(&mut app, &mut ui, "empty_actions", "load_sample");
    assert!(app.document.has_defs());
    assert_eq!(app.active_tab, PilotTab::Maps);
    let folders: Vec<_> = ui
        .semantics()
        .filter(|node| node.id.key() == "group")
        .map(|node| node.label.to_owned())
        .collect();
    assert_eq!(
        folders,
        [
            "Boost  ·  1",
            "Fuel  ·  1",
            "Ignition  ·  1",
            "Torque  ·  1"
        ]
    );
    let target = ui
        .semantics()
        .find(|n| n.id.key() == "query")
        .unwrap()
        .target;
    ui.dispatch(Input::Focus(target));
    let id = ui.dispatch(Input::Text("ignition")).unwrap();
    assert!(app.activate(id, &mut ui));
    assert!(ui.semantics().any(|n| n.label == "Base Ignition Advance"));
    assert!(!ui.semantics().any(|n| n.label == "Torque Envelope Cap"));
    assert!(ui
        .semantics()
        .any(|n| n.id.key() == "map_count" && n.label == "1/4"));
    let bounds = ui.semantics().find(|n| n.id.key() == "map").unwrap().bounds;
    let id = activate_at(&mut ui, bounds).unwrap();
    assert!(app.activate(id, &mut ui));
    assert_eq!(app.selected_map, 1);
    click(&mut app, &mut ui, "definition_filter", "filters");
    select_menu_item(&mut app, &mut ui, "Boost");
    assert!(ui.semantics().any(|n| n.id.key() == "no_results"));
    click(&mut app, &mut ui, "explorer_query", "clear");
    assert!(app.find_map.is_empty());
    assert!(ui
        .semantics()
        .any(|n| n.id.key() == "map" && n.label == "Target Boost Pressure"));
    click(&mut app, &mut ui, "workspace_modes", "waveform");
    assert_eq!(app.active_tab, PilotTab::Waveform);
    click(&mut app, &mut ui, "workspace_close", "close");
    assert_eq!(app.active_tab, PilotTab::Maps);
    assert!(app.fixture.verify_original_integrity());
}

#[test]
fn compact_menu_submenu_and_document_tabs_remain_keyboard_accessible() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.resize(Rect::new(0, 0, 640, 480), &mut ui);
    let trigger = ui
        .semantics()
        .find(|n| n.id.scope() == "menus" && n.id.key() == "compact")
        .unwrap()
        .target;
    ui.dispatch(Input::Focus(trigger));
    ui.dispatch(Input::Key(Key::Enter, KeyState::Down));
    ui.dispatch(Input::Key(Key::Enter, KeyState::Up));
    select_menu_item(&mut app, &mut ui, "File");
    select_menu_item(&mut app, &mut ui, "Sample ROM only");
    assert!(app.document.has_rom());
    assert!(!app.document.has_defs());

    for tab in PilotTab::ALL {
        app.open_view(tab);
    }
    app.open_view(PilotTab::Overview);
    app.set_view(&mut ui);
    let overview = ui
        .semantics()
        .find(|n| n.role == Role::Tab && n.id.key() == "overview")
        .unwrap()
        .target;
    ui.dispatch(Input::Focus(overview));
    ui.dispatch(Input::Key(Key::ArrowRight, KeyState::Down));
    assert!(ui
        .semantics()
        .any(|n| n.role == Role::Tab && n.id.key() == "config" && n.focused));
    let id = ui.dispatch(Input::Key(Key::Enter, KeyState::Down));
    assert!(id.is_none());
    let id = ui.dispatch(Input::Key(Key::Enter, KeyState::Up)).unwrap();
    assert!(app.activate(id, &mut ui));
    assert_eq!(app.active_tab, PilotTab::Config);
}
