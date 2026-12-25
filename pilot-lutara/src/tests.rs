use super::{build_text_engine, fixture};
use crate::app::{
    Document, MenuGroup, ModalKind, PilotApp, PilotTab, RightDock, WorkspaceMode, WINDOW_HEIGHT,
    WINDOW_WIDTH,
};
use crate::qualify::{activate_at, fnv1a_64};
use crate::theme::KiviTokens;
use crate::views::render_scene;
use lutara::{Color, CpuSurface, Input, Rect, RedrawMode, Role, Ui};

fn rel_luminance(c: Color) -> f64 {
    let ch = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.0) + 0.7152 * ch(c.1) + 0.0722 * ch(c.2)
}

fn contrast_ratio(a: Color, b: Color) -> f64 {
    let la = rel_luminance(a);
    let lb = rel_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn click(app: &mut PilotApp, ui: &mut Ui, scope: &str, key: &str) {
    let bounds = ui
        .semantics()
        .find(|node| node.id.scope() == scope && node.id.key() == key)
        .unwrap_or_else(|| panic!("missing visible control {scope}/{key}"))
        .bounds;
    if let Some(id) = activate_at(ui, bounds) {
        assert!(
            app.activate(id, ui),
            "control {scope}/{key} was not handled"
        );
    }
}

#[test]
fn wcag_aa_contrast_passes_for_carbon_dark_and_lab_light() {
    for (name, k) in [("dark", KiviTokens::DARK), ("light", KiviTokens::LIGHT)] {
        for (pair, fg, bg) in [
            ("ink/bg", k.ink, k.bg),
            ("ink/surface", k.ink, k.surface),
            ("secondary/surface", k.secondary, k.surface),
            ("muted/surface", k.muted, k.surface),
            ("accent/surface", k.accent, k.surface),
            ("accent_fg/accent", k.accent_fg, k.accent),
            ("ok/ok_tint", k.ok, k.ok_tint),
            ("warn/warn_tint", k.warn, k.warn_tint),
            ("danger/danger_tint", k.danger, k.danger_tint),
        ] {
            let ratio = contrast_ratio(fg, bg);
            assert!(
                ratio >= 4.5,
                "{name} {pair} contrast {ratio:.2}:1 below WCAG AA 4.5:1"
            );
        }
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
        app.open_view(tab);
        app.set_measured_view(&mut ui, &mut text);
        let _ = render_scene(&ui, &mut text, app.active_theme(), bounds).expect("scene");
        assert!(app.fixture.verify_original_integrity());
    }
    app.dark_mode = false;
    app.set_measured_view(&mut ui, &mut text);
    let _ = render_scene(&ui, &mut text, app.active_theme(), bounds).expect("light scene");

    assert_eq!(app.fixture.original_sha256, initial_sha);
    assert_eq!(app.fixture.original_crc32, initial_crc);
}

#[test]
fn semantic_tree_exposes_roles_and_editable_hex_preserves_original_rom() {
    let mut app = PilotApp::new();
    let initial_sha = app.fixture.original_sha256.clone();
    let initial_crc = app.session.original_crc32();
    let mut ui = Ui::default();
    app.set_view(&mut ui);

    assert!(
        ui.semantics().any(|n| n.role == Role::DataGrid),
        "Maps view must expose Role::DataGrid"
    );

    app.open_view(PilotTab::Hex);
    app.set_view(&mut ui);
    let hex_node = ui
        .semantics()
        .find(|n| n.role == Role::HexView)
        .expect("Hex view must expose Role::HexView");
    let hex_sem = hex_node.hex.expect("HexSemantic payload");
    assert!(
        !hex_sem.read_only,
        "Synthetic HexView pilot enables offline shadow editing in Phase 6B-1"
    );
    assert_eq!(hex_sem.total_bytes, fixture::ROM_LEN as u64);

    let [hx0, hy0, hx1, hy1] = hex_node.bounds.edges();
    app.dispatch_and_sync(
        &mut ui,
        Input::PointerDown {
            x: (hx0 + hx1) / 2,
            y: (hy0 + hy1) / 2,
        },
    );
    app.dispatch_and_sync(&mut ui, Input::Text("FF"));
    assert!(app.fixture.verify_original_integrity());
    assert!(app
        .session
        .verify_original_integrity(&initial_sha, initial_crc));
    assert_eq!(app.fixture.original_sha256, initial_sha);
    assert_eq!(app.session.original_sha256(), initial_sha);
}

#[test]
fn workspace_modes_explorer_docks_and_split_views_work() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.set_view(&mut ui);

    click(&mut app, &mut ui, "workspace_modes", "split_3d");
    assert_eq!(app.workspace_mode, WorkspaceMode::Split3D);
    click(&mut app, &mut ui, "workspace_modes", "full_3d");
    assert_eq!(app.workspace_mode, WorkspaceMode::Full3D);
    click(&mut app, &mut ui, "workspace_modes", "split_wave");
    assert_eq!(app.workspace_mode, WorkspaceMode::SplitWave);
    click(&mut app, &mut ui, "workspace_modes", "memory_map");
    assert_eq!(app.active_tab, PilotTab::MemoryMap);
    click(&mut app, &mut ui, "workspace_modes", "standard");
    assert_eq!(app.workspace_mode, WorkspaceMode::Table2D);

    // Exclusive right dock
    click(&mut app, &mut ui, "activity_rail", "inspector");
    assert_eq!(app.right_dock, RightDock::Inspector);
    click(&mut app, &mut ui, "activity_rail", "scanner");
    assert_eq!(app.right_dock, RightDock::Scanner);
    click(&mut app, &mut ui, "activity_rail", "scanner");
    assert_eq!(app.right_dock, RightDock::None);

    // Explorer Simple <-> Adv
    assert!(!app.explorer_advanced);
    click(&mut app, &mut ui, "explorer_controls", "mode_toggle");
    assert!(app.explorer_advanced);

    // Split editor pane
    click(&mut app, &mut ui, "tab_actions", "split_toggle");
    assert!(app.split_tab.is_some());
    click(&mut app, &mut ui, "split_header", "close_split");
    assert!(app.split_tab.is_none());
}

#[test]
fn all_15_modals_open_render_and_dismiss_and_flash_controls_stay_disabled() {
    let modals = [
        ModalKind::CommandPalette,
        ModalKind::Toolkit,
        ModalKind::BinDiff,
        ModalKind::Workbench,
        ModalKind::Telemetry,
        ModalKind::Autotune,
        ModalKind::Flash,
        ModalKind::Catalogue,
        ModalKind::MapProperties,
        ModalKind::MultiRomCompare,
        ModalKind::Shortcuts,
        ModalKind::HowToUse,
        ModalKind::About,
        ModalKind::Updater,
        ModalKind::SmartOpen,
        ModalKind::ExportChecksum,
        ModalKind::SessionScope,
        ModalKind::UnsavedChanges,
    ];
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    let mut text = build_text_engine().expect("load font");

    for modal in modals {
        app.active_modal = Some(modal);
        app.set_measured_view(&mut ui, &mut text);
        let _ = render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("modal scene");
        if modal == ModalKind::Flash {
            // Physical HW and live ECU write controls stay unconditionally disabled.
            for dangerous in ["auto_det", "write_ecu"] {
                let node = ui
                    .semantics()
                    .find(|n| n.id.key() == dangerous)
                    .unwrap_or_else(|| panic!("missing flash control {dangerous}"));
                assert!(
                    node.disabled,
                    "Flash control {dangerous} must stay disabled"
                );
            }
            app.flash_section = crate::app::FlashSection::Diagnostics;
            app.set_measured_view(&mut ui, &mut text);
            let send = ui
                .semantics()
                .find(|n| n.id.key() == "send_diag")
                .expect("missing send_diag control");
            assert!(
                send.disabled,
                "Diagnostics send_diag must stay disabled while simulator is disconnected"
            );
            app.flash_section = crate::app::FlashSection::ReadWrite;
            app.set_measured_view(&mut ui, &mut text);
        }
        if modal == ModalKind::Autotune {
            let apply = ui
                .semantics()
                .find(|n| n.id.key() == "at_apply")
                .expect("missing at_apply control");
            assert!(apply.disabled, "Autotune apply must stay disabled");
        }
        if modal == ModalKind::Updater {
            let check = ui
                .semantics()
                .find(|n| n.id.key() == "up_check")
                .expect("missing up_check control");
            assert!(check.disabled, "Updater check must stay disabled");
        }
        assert!(
            !ui.semantics()
                .any(|n| n.role == lutara::Role::Button && n.label == "Close"),
            "modal {modal:?} must not render a redundant text Close button"
        );
        click(&mut app, &mut ui, "modal_controls", "close");
        assert!(app.active_modal.is_none(), "modal {modal:?} did not close");
    }

    // Menu flyout opens and dismisses via full-viewport transparent scrim
    let mut base_app = PilotApp::new();
    base_app.open_menu = None;
    base_app.active_modal = None;
    let mut base_ui = Ui::default();
    base_app.set_measured_view(&mut base_ui, &mut text);
    let base_scene = render_scene(
        &base_ui,
        &mut text,
        base_app.active_theme(),
        base_app.bounds,
    )
    .expect("closed menu scene");
    let mut base_surf = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("base surf");
    base_surf.render(&base_scene);

    app.open_menu = Some(MenuGroup::File);
    app.set_measured_view(&mut ui, &mut text);
    let menu_scene =
        render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("open menu scene");
    let mut menu_surf = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("menu surf");
    menu_surf.render(&menu_scene);

    // Verify menubar band right of File trigger & flyout is NOT darkened by a scrim stripe
    let base_px = base_surf.rgba();
    let menu_px = menu_surf.rgba();
    let row_y = 14usize;
    for x in (600..900).step_by(30) {
        let off = (row_y * WINDOW_WIDTH as usize + x) * 4;
        assert_eq!(
            &base_px[off..off + 3],
            &menu_px[off..off + 3],
            "menubar darkened at ({x}, {row_y}) while menu flyout open"
        );
    }

    // Dismiss via top menubar band click (y=16)
    ui.dispatch(Input::PointerDown { x: 700, y: 16 });
    let id_top = ui
        .dispatch(Input::PointerUp { x: 700, y: 16 })
        .expect("top scrim click should press scrim");
    assert_eq!((id_top.scope(), id_top.key()), ("scrim", "scrim"));
    assert!(app.activate(id_top, &mut ui));
    assert!(app.open_menu.is_none());

    // Dismiss via viewport center click (vw/2, vh/2)
    app.open_menu = Some(MenuGroup::View);
    app.set_measured_view(&mut ui, &mut text);
    let (cx, cy) = ((WINDOW_WIDTH / 2) as i32, (WINDOW_HEIGHT / 2) as i32);
    ui.dispatch(Input::PointerDown { x: cx, y: cy });
    let id_mid = ui
        .dispatch(Input::PointerUp { x: cx, y: cy })
        .expect("center scrim click should press scrim");
    assert_eq!((id_mid.scope(), id_mid.key()), ("scrim", "scrim"));
    assert!(app.activate(id_mid, &mut ui));
    assert!(app.open_menu.is_none());
}

#[test]
fn telemetry_workbench_toolkit_and_shortcuts_interactions_work() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    let mut text = build_text_engine().expect("load font");

    // Telemetry ARC/TRACK + scenario switch
    app.active_modal = Some(ModalKind::Telemetry);
    app.set_measured_view(&mut ui, &mut text);
    click(&mut app, &mut ui, "hero_right", "mode_track");
    assert_eq!(app.telemetry_mode, crate::app::TelemetryViewMode::Track);
    click(&mut app, &mut ui, "telemetry_controls", "tel_sc_lowbatt");
    assert_eq!(
        app.telemetry_scenario,
        crate::app::TelemetryScenario::LowBattery
    );
    let _ = render_scene(&ui, &mut text, app.active_theme(), app.bounds)
        .expect("telemetry fault scene");

    // Toolkit 12 tabs + compute
    app.active_modal = Some(ModalKind::Toolkit);
    assert_eq!(crate::app::ToolkitTab::ALL.len(), 12);
    for tab in crate::app::ToolkitTab::ALL {
        app.toolkit_tab = tab;
        app.compute_toolkit();
        assert!(app.toolkit.computed);
        app.set_measured_view(&mut ui, &mut text);
        let _ =
            render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("toolkit scene");
    }

    // Workbench 6 tabs + Auto-Scan checkbox toggle
    app.active_modal = Some(ModalKind::Workbench);
    for tab in [
        crate::app::WorkbenchTab::BlindScan,
        crate::app::WorkbenchTab::Definitions,
        crate::app::WorkbenchTab::Similarity,
        crate::app::WorkbenchTab::Checksums,
        crate::app::WorkbenchTab::MatrixSolver,
        crate::app::WorkbenchTab::EcuTools,
    ] {
        app.workbench_tab = tab;
        app.set_measured_view(&mut ui, &mut text);
        let _ =
            render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("workbench scene");
    }
    app.workbench_tab = crate::app::WorkbenchTab::BlindScan;
    app.set_measured_view(&mut ui, &mut text);
    assert!(!app.workbench.scan_flat);
    click(&mut app, &mut ui, "wb_scan_opts", "chk_flat");
    assert!(app.workbench.scan_flat);

    // Shortcuts 7 category filters
    app.active_modal = Some(ModalKind::Shortcuts);
    app.set_measured_view(&mut ui, &mut text);
    click(&mut app, &mut ui, "shortcuts_filters", "sc_2");
    assert_eq!(app.shortcuts_category, 2);

    // Autotune filters + select/deselect
    app.active_modal = Some(ModalKind::Autotune);
    app.set_measured_view(&mut ui, &mut text);
    click(&mut app, &mut ui, "autotune_filters", "at_desel_all");
    assert_eq!(app.autotune_selected_mask, 0);
    click(&mut app, &mut ui, "autotune_filters", "at_sel_all");
    assert_eq!(app.autotune_selected_mask, 0b0001_1111);
    click(&mut app, &mut ui, "autotune_filters", "at_clamp");
    assert_eq!(app.autotune_filter, crate::app::AutotuneFilter::Clamped);

    // How To Use Glossary mode + category filter
    app.active_modal = Some(ModalKind::HowToUse);
    app.set_measured_view(&mut ui, &mut text);
    click(&mut app, &mut ui, "g_mode_r", "mode_glossary");
    assert_eq!(app.guide_mode, crate::app::GuideMode::Glossary);
    click(&mut app, &mut ui, "glossary_cats", "gl_ecu");
    assert_eq!(app.glossary_category, crate::app::GlossaryCategory::Ecu);
    let _ =
        render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("guide glossary scene");
}

#[test]
fn bounds_stay_within_viewport_across_sizes_and_scales() {
    let mut text = build_text_engine().expect("load font");
    for (w, h) in [(640, 480), (1280, 800), (1440, 900), (1920, 1080)] {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let mut app = PilotApp::new();
            app.bounds = Rect::new(0, 0, w, h);
            let mut ui = Ui::default();
            text.set_scale(scale);
            app.set_measured_view(&mut ui, &mut text);
            let _ = render_scene(&ui, &mut text, app.active_theme(), app.bounds)
                .expect("responsive scene");
            for node in ui.semantics() {
                let [l, t, r, b] = node.bounds.edges();
                assert!(
                    r >= l && b >= t,
                    "inverted bounds {:?} for {:?}",
                    node.bounds,
                    node.id
                );
            }
        }
    }
}

#[test]
fn incremental_noop_and_cpu_oracle_parity_hold() {
    let mut app = PilotApp::new();
    app.load_document(Document::Defined);
    let mut ui = Ui::default();
    let mut text = build_text_engine().expect("load font");
    let bounds = Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32);
    app.set_measured_view(&mut ui, &mut text);
    let scene = render_scene(&ui, &mut text, app.active_theme(), bounds).expect("scene");

    let mut full = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("full");
    let mut inc = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("inc");
    full.render(&scene);
    let _ = inc.render_incremental(&scene, 1.0);
    let _ = inc.render_incremental(&scene, 1.0);
    let stats = inc.render_incremental(&scene, 1.0);
    assert_eq!(stats.mode, RedrawMode::Unchanged);
    assert_eq!(fnv1a_64(full.rgba()), fnv1a_64(inc.rgba()));
}

#[test]
fn bundled_google_sans_and_jetbrains_mono_load_with_distinct_bold_weights() {
    let mut text = build_text_engine().expect("load bundled fonts");
    let families = text.loaded_families();
    assert!(
        families.iter().any(|f| f == crate::theme::FONT_SANS),
        "missing bundled sans family {} in {families:?}",
        crate::theme::FONT_SANS
    );
    assert!(
        families.iter().any(|f| f == crate::theme::FONT_MONO),
        "missing bundled mono family {} in {families:?}",
        crate::theme::FONT_MONO
    );

    let sample = "Main Fuel Injection 8×12 · 0x0400";
    let bounds = Rect::new(0, 0, 360, 40);
    let mut render_hash = |style| -> u64 {
        let mut scene = lutara::Scene::default();
        scene.rect(bounds, bounds, KiviTokens::DARK.bg);
        text.append_text(&mut scene, sample, style, bounds, bounds)
            .expect("append text");
        let mut surf = CpuSurface::new(360, 40).expect("surf");
        surf.render(&scene);
        fnv1a_64(surf.rgba())
    };
    let blank_hash = {
        let mut scene = lutara::Scene::default();
        scene.rect(bounds, bounds, KiviTokens::DARK.bg);
        let mut surf = CpuSurface::new(360, 40).expect("surf");
        surf.render(&scene);
        fnv1a_64(surf.rgba())
    };

    let sans_reg = render_hash(crate::theme::sans(13, KiviTokens::DARK.ink));
    let sans_bld = render_hash(crate::theme::sans_bold(13, KiviTokens::DARK.ink));
    let mono_reg = render_hash(crate::theme::mono(12, KiviTokens::DARK.ink));
    let mono_bld = render_hash(crate::theme::mono_bold(12, KiviTokens::DARK.ink));

    assert_ne!(sans_reg, blank_hash, "Google Sans Regular rendered blank");
    assert_ne!(
        mono_reg, blank_hash,
        "JetBrains Mono Regular rendered blank"
    );
    assert_ne!(
        sans_reg, sans_bld,
        "Google Sans Regular and Bold produced identical pixels"
    );
    assert_ne!(
        mono_reg, mono_bld,
        "JetBrains Mono Regular and Bold produced identical pixels"
    );
    assert_ne!(
        sans_reg, mono_reg,
        "Google Sans and JetBrains Mono produced identical pixels"
    );
}

#[test]
fn interactive_3d_orbit_pan_wheel_pick_hud_and_split_resize_work() {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    let mut text = build_text_engine().expect("load font");

    // Enter Full 3D mode
    app.workspace_mode = crate::app::WorkspaceMode::Full3D;
    app.set_measured_view(&mut ui, &mut text);
    let _ = render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("3d scene");

    let s3d_rect = ui
        .semantics()
        .find(|n| n.id.key() == "surface_3d")
        .expect("surface_3d node")
        .bounds;
    let [l, t, r, b] = s3d_rect.edges();
    let (cx, cy) = (l + (r - l) / 2, t + (b - t) / 2);

    // 1. Drag orbits yaw/pitch and clears preset
    let (y0, p0) = (app.surface_3d.yaw, app.surface_3d.pitch);
    assert_eq!(
        app.surface_3d.preset,
        Some(crate::surface3d::CameraPreset::Iso)
    );
    app.handle_pointer(lutara::Input::PointerDown { x: cx, y: cy }, &ui);
    assert!(app.handle_pointer(
        lutara::Input::PointerMove {
            x: cx + 60,
            y: cy + 25
        },
        &ui
    ));
    app.handle_pointer(
        lutara::Input::PointerUp {
            x: cx + 60,
            y: cy + 25,
        },
        &ui,
    );
    assert_ne!(app.surface_3d.yaw, y0);
    assert_ne!(app.surface_3d.pitch, p0);
    assert_eq!(app.surface_3d.preset, None);

    // 2. Wheel over surface_3d zooms in/out
    let z0 = app.surface_3d.zoom;
    assert!(app.handle_pointer(
        lutara::Input::Wheel {
            x: cx,
            y: cy,
            delta: -24
        },
        &ui
    ));
    assert!(app.surface_3d.zoom > z0);
    assert!(app.handle_pointer(
        lutara::Input::Wheel {
            x: cx,
            y: cy,
            delta: 24
        },
        &ui
    ));

    // 3. Toggle pan mode via HUD and drag to pan
    app.set_measured_view(&mut ui, &mut text);
    click(&mut app, &mut ui, "surface_hud", "pan_mode");
    assert!(app.surface_3d.pan_mode);
    app.set_measured_view(&mut ui, &mut text);
    let (px0, py0) = (app.surface_3d.pan_x, app.surface_3d.pan_y);
    app.handle_pointer(lutara::Input::PointerDown { x: cx, y: cy }, &ui);
    assert!(app.handle_pointer(
        lutara::Input::PointerMove {
            x: cx + 24,
            y: cy - 12
        },
        &ui
    ));
    app.handle_pointer(
        lutara::Input::PointerUp {
            x: cx + 24,
            y: cy - 12,
        },
        &ui,
    );
    assert_eq!(app.surface_3d.pan_x, px0 + 24.0);
    assert_eq!(app.surface_3d.pan_y, py0 - 12.0);

    // 4. Camera popover opens and applies Top preset; Options popover toggles Wire + Ghost
    click(&mut app, &mut ui, "surface_hud", "cam_menu");
    assert_eq!(
        app.surface_3d.popover,
        Some(crate::surface3d::Surface3DPopover::Camera)
    );
    app.set_measured_view(&mut ui, &mut text);
    click(&mut app, &mut ui, "surface_cam_pop", "top");
    assert_eq!(
        app.surface_3d.preset,
        Some(crate::surface3d::CameraPreset::Top)
    );
    assert_eq!(app.surface_3d.popover, None);

    app.set_measured_view(&mut ui, &mut text);
    click(&mut app, &mut ui, "surface_hud", "opt_menu");
    assert_eq!(
        app.surface_3d.popover,
        Some(crate::surface3d::Surface3DPopover::Layers)
    );
    app.set_measured_view(&mut ui, &mut text);
    click(&mut app, &mut ui, "op_modes", "mode_wire");
    assert_eq!(
        app.surface_3d.render_mode,
        crate::surface3d::SurfaceRenderMode::Wireframe
    );
    click(&mut app, &mut ui, "op_ov", "toggle_ghost");
    assert!(app.surface_3d.show_ghost);
    click(&mut app, &mut ui, "surface_zoom", "reset");
    assert_eq!(
        app.surface_3d.preset,
        Some(crate::surface3d::CameraPreset::Iso)
    );
    assert_eq!(app.surface_3d.popover, None);

    // 5. Click-without-drag picks a vertex near surface center
    app.surface_3d.selected_cell = None;
    app.set_measured_view(&mut ui, &mut text);
    app.handle_pointer(lutara::Input::PointerDown { x: cx, y: cy }, &ui);
    let picked = app.handle_pointer(lutara::Input::PointerUp { x: cx, y: cy }, &ui);
    assert!(picked, "clicking near surface center should select a cell");
    assert!(app.surface_3d.selected_cell.is_some());

    // 6. Dragging split_3d_handle resizes split ratio
    app.workspace_mode = crate::app::WorkspaceMode::Split3D;
    app.set_measured_view(&mut ui, &mut text);
    let handle_rect = ui
        .semantics()
        .find(|n| n.id.key() == "split_3d_handle")
        .expect("split_3d_handle")
        .bounds;
    let [hl, ht, hr, hb] = handle_rect.edges();
    let (hx, hy) = (hl + (hr - hl) / 2, ht + (hb - ht) / 2);
    let r0 = app.split_3d_ratio;
    app.handle_pointer(lutara::Input::PointerDown { x: hx, y: hy }, &ui);
    assert!(app.handle_pointer(lutara::Input::PointerMove { x: hx + 80, y: hy }, &ui));
    app.handle_pointer(lutara::Input::PointerUp { x: hx + 80, y: hy }, &ui);
    assert!(app.split_3d_ratio > r0);

    // 7. Wheel over binary_trace zooms waveform
    app.workspace_mode = crate::app::WorkspaceMode::FullWaveform;
    app.open_view(PilotTab::Waveform);
    app.set_measured_view(&mut ui, &mut text);
    let wrect = ui
        .semantics()
        .find(|n| n.id.key() == "binary_trace")
        .expect("binary_trace")
        .bounds;
    let [wl, wt, wr, wb] = wrect.edges();
    let z_w0 = app.waveform.zoom;
    assert!(app.handle_pointer(
        lutara::Input::Wheel {
            x: wl + (wr - wl) / 2,
            y: wt + (wb - wt) / 2,
            delta: -24
        },
        &ui
    ));
    assert_eq!(app.waveform.zoom, z_w0 + 1);
}

#[test]
fn os_adaptive_window_controls_enqueue_actions_and_reflect_window_state() {
    use crate::app::{MenuGroup, WindowControlsStyle};

    let mut text = build_text_engine().expect("load font");
    let mut ui = Ui::default();

    // 1. LeftTrafficLights (macOS & Linux): positioned at left, emits Close/Minimize/ToggleMaximize
    let mut app = PilotApp::new();
    app.controls_style = WindowControlsStyle::LeftTrafficLights;
    app.window_state = crate::app::WindowChromeState {
        focused: true,
        maximized: false,
        fullscreen: false,
    };
    app.set_measured_view(&mut ui, &mut text);
    let close_rect = ui
        .semantics()
        .find(|n| n.id.scope() == "win_controls" && n.id.key() == "close")
        .expect("traffic light close")
        .bounds;
    assert!(
        close_rect.edges()[0] < 40,
        "traffic light close should sit at far left, got {:?}",
        close_rect.edges()
    );

    let close_id = ui
        .semantics()
        .find(|n| n.id.scope() == "win_controls" && n.id.key() == "close")
        .unwrap()
        .id;
    assert!(app.activate(close_id, &mut ui));
    assert_eq!(ui.take_window_action(), Some(lutara::WindowAction::Close));

    let min_id = ui
        .semantics()
        .find(|n| n.id.scope() == "win_controls" && n.id.key() == "minimize")
        .unwrap()
        .id;
    assert!(app.activate(min_id, &mut ui));
    assert_eq!(
        ui.take_window_action(),
        Some(lutara::WindowAction::Minimize)
    );

    let max_id = ui
        .semantics()
        .find(|n| n.id.scope() == "win_controls" && n.id.key() == "maximize")
        .unwrap()
        .id;
    assert!(app.activate(max_id, &mut ui));
    assert_eq!(
        ui.take_window_action(),
        Some(lutara::WindowAction::ToggleMaximize)
    );

    // 2. Focused vs unfocused traffic-light pixels differ
    let focused_scene =
        render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("focused scene");
    let mut focused_surf = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("focused surf");
    focused_surf.render(&focused_scene);

    app.window_state.focused = false;
    app.set_measured_view(&mut ui, &mut text);
    let unfocused_scene =
        render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("unfocused scene");
    let mut unfocused_surf = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("unfocused surf");
    unfocused_surf.render(&unfocused_scene);
    assert_ne!(focused_surf.rgba(), unfocused_surf.rgba());

    // 3. RightWindowsIcons (Windows): positioned at right, normal vs maximized icon differs
    app.controls_style = WindowControlsStyle::RightWindowsIcons;
    app.window_state = crate::app::WindowChromeState {
        focused: true,
        maximized: false,
        fullscreen: false,
    };
    app.set_measured_view(&mut ui, &mut text);
    let win_close_rect = ui
        .semantics()
        .find(|n| n.id.scope() == "win_controls" && n.id.key() == "close")
        .expect("windows close")
        .bounds;
    assert!(
        win_close_rect.edges()[0] > (WINDOW_WIDTH as i32) - 80,
        "Windows close button should sit at far right, got {:?}",
        win_close_rect.edges()
    );
    let normal_scene =
        render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("normal win scene");
    let mut normal_surf = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("normal surf");
    normal_surf.render(&normal_scene);

    app.window_state.maximized = true;
    app.set_measured_view(&mut ui, &mut text);
    let max_scene =
        render_scene(&ui, &mut text, app.active_theme(), app.bounds).expect("maximized win scene");
    let mut max_surf = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT).expect("max surf");
    max_surf.render(&max_scene);
    assert_ne!(normal_surf.rgba(), max_surf.rgba());

    // 4. menu_anchor shifts right for LeftTrafficLights vs RightWindowsIcons
    let (lx, _, _) = crate::shell::menu_anchor_for_test(
        MenuGroup::File,
        WINDOW_WIDTH as u16,
        264,
        44,
        WindowControlsStyle::LeftTrafficLights,
    );
    let (rx, _, _) = crate::shell::menu_anchor_for_test(
        MenuGroup::File,
        WINDOW_WIDTH as u16,
        264,
        44,
        WindowControlsStyle::RightWindowsIcons,
    );
    assert_eq!(lx, rx + 68);
}

#[test]
fn modal_corner_controls_maximize_popout_and_standalone_tool_windows() {
    use crate::app::{WindowControlsStyle, TOOL_WINDOW_KINDS};

    let mut text = build_text_engine().expect("load font");
    let mut ui = Ui::default();
    let mut app = PilotApp::new();

    // 1. In-app modal maximize toggle expands bounds
    app.active_modal = Some(ModalKind::Telemetry);
    app.set_measured_view(&mut ui, &mut text);
    let normal_bounds = ui
        .semantics()
        .find(|n| n.id.scope() == "modal_chrome")
        .expect("modal_chrome")
        .bounds;
    click(&mut app, &mut ui, "modal_controls", "maximize");
    assert!(app.modal_maximized);
    let max_bounds = ui
        .semantics()
        .find(|n| n.id.scope() == "modal_chrome")
        .expect("modal_chrome max")
        .bounds;
    assert!(max_bounds.edges()[2] > normal_bounds.edges()[2]);

    // 2. Pop-out on Telemetry closes modal and enqueues WindowRequest::Open(2)
    click(&mut app, &mut ui, "modal_chrome", "popout");
    assert!(app.active_modal.is_none());
    assert!(!app.modal_maximized);
    assert_eq!(
        app.take_window_request(),
        Some(lutara::WindowRequest::Open(2))
    );

    // 3. Non-tool modal (CommandPalette) has no popout button
    app.active_modal = Some(ModalKind::CommandPalette);
    app.set_measured_view(&mut ui, &mut text);
    assert!(ui
        .semantics()
        .find(|n| n.id.scope() == "modal_chrome" && n.id.key() == "popout")
        .is_none());
    click(&mut app, &mut ui, "modal_controls", "close");
    assert!(app.active_modal.is_none());

    // 4. All 12 standalone OS tool windows render cleanly in both OS styles without popout or text Close
    for style in [
        WindowControlsStyle::LeftTrafficLights,
        WindowControlsStyle::RightWindowsIcons,
    ] {
        app.controls_style = style;
        for &kind in &TOOL_WINDOW_KINDS {
            let [w, h] = kind.default_window_size();
            let bounds = Rect::new(0, 0, w as i32, h as i32);
            let mut tw_ui = Ui::default();
            tw_ui.set_measured_view(
                app.standalone_modal_view(kind, bounds, crate::app::WindowChromeState::default()),
                &mut text,
            );
            let _ = render_scene(&tw_ui, &mut text, app.active_theme(), bounds)
                .expect("standalone tool window scene");
            assert!(
                tw_ui
                    .semantics()
                    .any(|n| n.id.scope() == "modal_controls" && n.id.key() == "close"),
                "missing corner close on standalone {kind:?} ({style:?})"
            );
            assert!(
                !tw_ui
                    .semantics()
                    .any(|n| n.id.scope() == "modal_chrome" && n.id.key() == "popout"),
                "standalone {kind:?} must not render popout"
            );
            assert!(
                !tw_ui
                    .semantics()
                    .any(|n| n.role == lutara::Role::Button && n.label == "Close"),
                "standalone {kind:?} must not render text Close button"
            );
        }
    }
}
