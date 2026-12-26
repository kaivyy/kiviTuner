//! Full Native Migration visual review harness (`--dump-full-migration-review`).
//! Captures 29 lossless scenes covering every major workflow, dialog, simulator state,
//! light/dark theme, responsive resolution, and constrained HiDPI layout.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use lutara::{CpuSurface, Rect, TextEngine, Ui};

use crate::app::{
    DetachedView, DisplayMode, Document, ModalKind, PendingDocumentAction, PilotApp, PilotTab,
    RightDock, ToastSeverity, WindowChromeState, WorkbenchTab, WorkspaceMode,
};
use crate::build_text_engine;
use crate::hw_sim::{EcuIdentity, SimFault};
use crate::qualify::{capture, write_ppm};
use crate::views::render_scene;

fn capture_detached(
    dir: &Path,
    name: &str,
    app: &PilotApp,
    dv: DetachedView,
    text: &mut TextEngine,
) -> io::Result<()> {
    let [w, h] = dv.default_size();
    let bounds = Rect::new(0, 0, w as i32, h as i32);
    let mut ui = Ui::default();
    ui.set_measured_view(
        app.standalone_detached_view(dv, bounds, WindowChromeState::default()),
        text,
    );
    let scene = render_scene(&ui, text, app.active_theme(), bounds)?;
    let mut surface = CpuSurface::new(w, h)?;
    surface.render(&scene);
    write_ppm(dir, name, &surface)?;
    Ok(())
}

fn base_app(dark: bool, w: i32, h: i32) -> PilotApp {
    let mut a = PilotApp::new();
    a.dark_mode = dark;
    a.bounds = Rect::new(0, 0, w, h);
    a.right_dock = RightDock::Inspector;
    a
}

fn wait_sim_connect(app: &mut PilotApp) {
    let _ = app
        .parity
        .hw_sim
        .connect_simulator(app.session.shadow().len());
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        app.parity.hw_sim.poll();
        if !app.parity.hw_sim.state.is_busy() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Dumps all 29 full-native-migration review PPM scenes plus `interaction-trace.txt`.
pub(crate) fn dump_full_migration_review_ppm(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut text = build_text_engine()?;
    let mut trace = Vec::<String>::new();

    // 01-04: Main workspace (Dark/Light 1280x800, 1440x900, 1920x1080)
    {
        let mut a = base_app(true, 1280, 800);
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 1, "14.25", DisplayMode::Eng);
        a.sync_sources();
        a.push_toast(ToastSeverity::Success, "Offline edit applied to shadow RAM");
        capture(
            dir,
            "01-main-matrix-toast-dark-1280x800.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(
            "01 main workspace + edited matrix + axis bar + toast (dark 1280x800)".to_owned(),
        );

        a.dark_mode = false;
        capture(dir, "02-main-matrix-light-1280x800.ppm", &a, &mut text, 1.0)?;
        trace.push("02 main workspace + edited matrix (light 1280x800)".to_owned());

        a.dark_mode = true;
        a.bounds = Rect::new(0, 0, 1440, 900);
        capture(
            dir,
            "03-main-workspace-dark-1440x900.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        a.bounds = Rect::new(0, 0, 1920, 1080);
        capture(
            dir,
            "04-main-workspace-dark-1920x1080.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push("03/04 responsive desktop sizes 1440x900 & 1920x1080".to_owned());
    }

    // 05: Constrained 800x600 @ 1.25x HiDPI
    {
        let mut a = base_app(true, 800, 600);
        a.right_dock = RightDock::None;
        capture(
            dir,
            "05-constrained-hidpi-800x600-125x.ppm",
            &a,
            &mut text,
            1.25,
        )?;
        trace.push("05 constrained layout 800x600 @ 1.25x HiDPI".to_owned());
    }

    // 06: Multi-document workflow + project savepoint/checkpoint history
    {
        let mut a = base_app(true, 1280, 800);
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 0, "18.5", DisplayMode::Eng);
        a.create_project_checkpoint();
        a.create_named_savepoint("Stage 1 Draft");
        a.load_synthetic_dataset(1024 * 1024, 256, "SYNTH-1MiB.bin");
        capture(
            dir,
            "06-multidoc-project-savepoints-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(format!(
            "06 multi-doc tabs (open={}) + checkpoint & savepoint history",
            a.open_doc_summaries().len()
        ));
    }

    // 07: Smart Open / Format Import (HEX/SREC/XML/INI/CSV/XDF/A2L/KP/OLS/VBF)
    {
        let mut a = base_app(true, 1280, 800);
        a.file_browser_dir = std::path::PathBuf::from("samples");
        a.file_browser_entries.clear();
        a.active_modal = Some(ModalKind::SmartOpen);
        capture(dir, "07-smart-open-formats-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(
            "07 smart open modal showing BIN/HEX/SREC/XDF/XML/INI/CSV/A2L/KP/OLS/KIVIPROJ/VBF"
                .to_owned(),
        );
    }

    // 08: Hex Editor + edited bytes
    {
        let mut a = base_app(true, 1280, 800);
        let _ = a.session.edit_hex_byte(0x0400, 0xAB);
        let _ = a.session.edit_hex_byte(0x0401, 0xCD);
        a.sync_sources();
        a.open_view(PilotTab::Hex);
        a.jump_hex(0x0400);
        capture(dir, "08-hex-editor-edited-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("08 hex editor with edited bytes & Data Inspector".to_owned());
    }

    // 09: Waveform Viewer
    {
        let mut a = base_app(true, 1280, 800);
        let _ = a
            .session
            .edit_map_cell_text(0, 1, 2, "24.0", DisplayMode::Eng);
        a.sync_sources();
        a.set_mode(WorkspaceMode::FullWaveform);
        capture(dir, "09-waveform-viewer-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("09 full waveform viewer with changed-range overlay".to_owned());
    }

    // 10-11: Split 3D & Full 3D Surface using real nonplanar 12x16 VE dome session
    {
        let (ve_rom, ve_def) = crate::surface3d::nonplanar::nonplanar_rom_and_def();
        let mut a = base_app(true, 1280, 800);
        a.open_new_document(crate::document::DocumentSession::from_loaded_bin(
            "ve-nonplanar-synth.bin",
            None,
            kivi_core::memory_map::MemoryMap::new(ve_rom),
            vec![ve_def],
            None,
            901,
        ));
        a.right_dock = RightDock::None;
        a.set_mode(WorkspaceMode::Split3D);
        capture(dir, "10-split-3d-dark.ppm", &a, &mut text, 1.0)?;
        a.set_mode(WorkspaceMode::Full3D);
        capture(dir, "11-full-3d-surface-dark.ppm", &a, &mut text, 1.0)?;
        a.set_mode(WorkspaceMode::SplitWave);
        capture(dir, "30-split-wave-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(
            "10/11/30 Split 3D, Full 3D (nonplanar 12x16 VE dome), and Split Wave".to_owned(),
        );
    }

    // 12: Memory Map (4 MiB dynamic bounded swatches)
    {
        let mut a = base_app(true, 1280, 800);
        a.load_synthetic_dataset(4 * 1024 * 1024, 512, "SYNTH-4MiB.bin");
        a.set_mode(WorkspaceMode::MemoryMap);
        capture(dir, "12-memory-map-4mib-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("12 memory map 4 MiB with enabled Re-analyze button".to_owned());
    }

    // 13: Map Scanner Dock
    {
        let mut a = base_app(true, 1280, 800);
        a.right_dock = RightDock::Scanner;
        capture(dir, "13-map-scanner-dock-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("13 bounded Map Scanner dock".to_owned());
    }

    // 14-15: BIN Diff & Multi-ROM Compare
    {
        let mut a = base_app(true, 1280, 800);
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 2, "20.0", DisplayMode::Eng);
        a.sync_sources();
        a.active_modal = Some(ModalKind::BinDiff);
        capture(dir, "14-bin-diff-modal-dark.ppm", &a, &mut text, 1.0)?;
        a.active_modal = Some(ModalKind::MultiRomCompare);
        capture(dir, "15-multi-rom-compare-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("14/15 BIN diff and Multi-ROM compare modals".to_owned());
    }

    // 16-18: Workbench Checksums (armed 2-step confirm), Similarity, ECU Tools
    {
        let mut a = base_app(true, 1280, 800);
        a.verify_active_checksums();
        a.domain.checksum_repair_armed = Some("auto".to_owned());
        a.workbench_tab = WorkbenchTab::Checksums;
        a.active_modal = Some(ModalKind::Workbench);
        capture(
            dir,
            "16-workbench-checksums-armed-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        a.workbench_tab = WorkbenchTab::Similarity;
        capture(dir, "17-workbench-similarity-dark.ppm", &a, &mut text, 1.0)?;
        a.workbench_tab = WorkbenchTab::EcuTools;
        a.parity.ecu_tools_summary =
            "WMI 1FA | North America (US) | MY ~2017 | check MISMATCH".to_owned();
        capture(dir, "18-workbench-ecutools-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("16/17/18 Workbench Checksums (2-step armed), Similarity, ECU Tools".to_owned());
    }

    // 19-20: Save As (.bin/.hex/.s37/.kiviproj) & Map Properties Editable
    {
        let mut a = base_app(true, 1280, 800);
        a.save_path_input = "offline-export.s37".to_owned();
        a.active_modal = Some(ModalKind::ExportChecksum);
        capture(dir, "19-save-as-formats-dark.ppm", &a, &mut text, 1.0)?;
        a.open_map_properties_editor(false);
        capture(
            dir,
            "20-map-properties-editable-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(
            "19/20 Save As (.bin/.hex/.s37/.kiviproj) and editable Map Properties".to_owned(),
        );
    }

    // 21-22: Toolkit & AFR Auto-Tune (VeAutoTuneEngine live offline)
    {
        let mut a = base_app(true, 1280, 800);
        a.active_modal = Some(ModalKind::Toolkit);
        capture(dir, "21-toolkit-physics-dark.ppm", &a, &mut text, 1.0)?;
        a.run_autotune_reanalyze();
        a.active_modal = Some(ModalKind::Autotune);
        capture(
            dir,
            "22-autotune-engine-offline-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push("21/22 kivi-physics Toolkit and live offline VeAutoTuneEngine modal".to_owned());
    }

    // 23: Preferences / Settings Modal (Light + Dark check via Light capture!)
    {
        let mut a = base_app(false, 1280, 800);
        a.active_modal = Some(ModalKind::Preferences);
        capture(dir, "23-preferences-settings-light.ppm", &a, &mut text, 1.0)?;
        trace.push("23 Preferences & Settings modal (light theme)".to_owned());
    }

    // 24: Detached Pop-Out Window (Surface 3D with nonplanar 12x16 VE dome)
    {
        let (ve_rom, ve_def) = crate::surface3d::nonplanar::nonplanar_rom_and_def();
        let mut a = base_app(true, 1280, 800);
        a.open_new_document(crate::document::DocumentSession::from_loaded_bin(
            "ve-nonplanar-synth.bin",
            None,
            kivi_core::memory_map::MemoryMap::new(ve_rom),
            vec![ve_def],
            None,
            902,
        ));
        a.surface_3d.orbit(45.0, 12.0);
        capture_detached(
            dir,
            "24-detached-popout-3d-dark.ppm",
            &a,
            DetachedView::Surface3D,
            &mut text,
        )?;
        trace.push("24 detached Surface 3D pop-out window (nonplanar VE dome)".to_owned());
    }

    // 25-27: Phase 6B-6A Simulated Hardware States
    {
        let mut a = base_app(true, 1280, 800);
        wait_sim_connect(&mut a);
        let _ = a.parity.hw_sim.step_telemetry();
        a.active_modal = Some(ModalKind::Flash);
        a.flash_section = crate::app::FlashSection::ReadWrite;
        capture(
            dir,
            "25-hw-sim-connected-dryrun-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;

        a.flash_section = crate::app::FlashSection::Diagnostics;
        a.flash_tab = crate::app::FlashTab::Terminal;
        a.parity.hw_sim.terminal_input = "27 01".to_owned();
        a.parity.hw_sim.last_message =
            "Diagnostic write/security SID 0x27 blocked by firewall".to_owned();
        capture(dir, "26-hw-sim-diag-firewall-dark.ppm", &a, &mut text, 1.0)?;

        a.flash_section = crate::app::FlashSection::ReadWrite;
        a.parity.hw_sim.fault = SimFault::Timeout;
        a.parity.hw_sim.state = crate::hw_sim::ConnectionState::Faulted(SimFault::Timeout);
        a.parity.hw_sim.last_message = "Simulated connect timed out".to_owned();
        capture(dir, "27-hw-sim-fault-timeout-dark.ppm", &a, &mut text, 1.0)?;

        // Telemetry modal connected to simulator bus.
        a.parity.hw_sim.state =
            crate::hw_sim::ConnectionState::Connected(EcuIdentity::synthetic(65_536));
        a.active_modal = Some(ModalKind::Telemetry);
        capture(
            dir,
            "28-telemetry-sim-connected-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(
            "25-28 Phase 6B-6A simulator connected, diag firewall, timeout fault, telemetry sim"
                .to_owned(),
        );
    }

    // 29: Unsaved Changes Guard Dialog + 31: Updater synthetic verify + 32: real interaction trace
    {
        let mut a = base_app(true, 1280, 800);
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 0, "15.0", DisplayMode::Eng);
        a.request_document_transition(PendingDocumentAction::LoadDocument(Document::Empty));
        capture(
            dir,
            "29-unsaved-changes-dialog-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(
            "29 unsaved changes safety confirmation dialog (with Save As & Continue)".to_owned(),
        );
    }

    {
        let mut a = base_app(true, 1280, 800);
        let raw = crate::updater_model::synthetic_up_to_date_manifest();
        a.updater_outcome = Some(crate::updater_model::validate_local_manifest_and_payload(
            raw.as_bytes(),
            crate::updater_model::synthetic_payload_bytes(),
            crate::updater_model::CURRENT_APP_VERSION,
            crate::updater_model::DEFAULT_PREVIEW_CHANNEL,
            crate::updater_model::MAX_SUPPORTED_PROJECT_SCHEMA,
            crate::updater_model::TEST_ONLY_SYNTHETIC_PUBKEY_B64,
        ));
        a.active_modal = Some(ModalKind::Updater);
        capture(
            dir,
            "31-updater-manifest-verified-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push("31 updater modal after offline synthetic manifest verification".to_owned());
    }

    let mut f = fs::File::create(dir.join("interaction-trace.txt"))?;
    for line in &trace {
        writeln!(f, "{line}")?;
    }
    drop(f);

    // Emit real UI dispatch trace for review ZIP (`actual-interaction-trace.txt`).
    let real_trace = run_actual_interaction_trace(&mut text);
    let mut tf = fs::File::create(dir.join("actual-interaction-trace.txt"))?;
    for line in real_trace {
        writeln!(tf, "{line}")?;
    }
    Ok(())
}

pub(crate) fn run_actual_interaction_trace(text: &mut TextEngine) -> Vec<String> {
    let mut out = Vec::new();
    let mut app = base_app(true, 1280, 800);
    let mut ui = Ui::default();
    app.set_measured_view(&mut ui, text);

    let click =
        |app: &mut PilotApp, ui: &mut Ui, text: &mut TextEngine, scope: &str, key: &str| -> bool {
            let Some(bounds) = ui
                .semantics()
                .find(|n| n.id.scope() == scope && n.id.key() == key)
                .map(|n| n.bounds)
            else {
                return false;
            };
            let [l, t, r, b] = bounds.edges();
            let (x, y) = ((l + r) / 2, (t + b) / 2);
            let _ = app.handle_pointer(lutara::Input::PointerDown { x, y }, ui);
            let _ = ui.dispatch(lutara::Input::PointerDown { x, y });
            let _ = app.handle_pointer(lutara::Input::PointerUp { x, y }, ui);
            if let Some(id) = ui.dispatch(lutara::Input::PointerUp { x, y }) {
                let _ = app.activate(id, ui);
            }
            let _ = app.drain_widget_events(ui);
            app.set_measured_view(ui, text);
            true
        };

    out.push(format!(
        "01 menu_open_file={}",
        click(&mut app, &mut ui, text, "menu_triggers", "file")
    ));
    out.push(format!(
        "02 menu_dismiss_scrim={}",
        click(&mut app, &mut ui, text, "scrim", "scrim")
    ));
    out.push(format!(
        "03 theme_toggle_light={} dark={}",
        click(&mut app, &mut ui, text, "status_bar", "theme_btn"),
        app.dark_mode
    ));
    out.push(format!(
        "04 theme_toggle_dark={} dark={}",
        click(&mut app, &mut ui, text, "status_bar", "theme_btn"),
        app.dark_mode
    ));
    out.push(format!(
        "05 matrix_compact={} compact={}",
        click(&mut app, &mut ui, text, "matrix_tools", "compact_toggle"),
        app.matrix_compact
    ));
    out.push(format!(
        "06 matrix_fit={} fit={}",
        click(&mut app, &mut ui, text, "matrix_tools", "fit_toggle"),
        app.matrix_fit
    ));
    let before_bytes = app.session.changed_byte_count();
    let _ = click(&mut app, &mut ui, text, "matrix_tools", "inc_cell");
    out.push(format!(
        "07 edit_inc_cell before_bytes={before_bytes} after_bytes={} dirty={}",
        app.session.changed_byte_count(),
        app.session.is_dirty()
    ));
    let _ = click(&mut app, &mut ui, text, "matrix_tools", "undo");
    out.push(format!(
        "08 edit_undo after_bytes={} dirty={}",
        app.session.changed_byte_count(),
        app.session.is_dirty()
    ));
    let _ = click(&mut app, &mut ui, text, "matrix_tools", "redo");
    out.push(format!(
        "09 edit_redo after_bytes={} dirty={}",
        app.session.changed_byte_count(),
        app.session.is_dirty()
    ));
    app.inspector_scroll_px = 420;
    app.set_measured_view(&mut ui, text);
    let reverted = click(&mut app, &mut ui, text, "inspector_edit", "revert_map");
    out.push(format!(
        "10 revert_map clicked={reverted} after_bytes={} dirty={}",
        app.session.changed_byte_count(),
        app.session.is_dirty()
    ));
    app.active_modal = Some(ModalKind::Updater);
    app.set_measured_view(&mut ui, text);
    let verified = click(&mut app, &mut ui, text, "up_footer", "up_verify_local");
    out.push(format!(
        "11 updater_verify_local={verified} outcome={:?}",
        app.updater_outcome
            .as_ref()
            .map(crate::updater_model::format_outcome)
    ));
    app.active_modal = Some(ModalKind::Telemetry);
    app.set_measured_view(&mut ui, text);
    let conn = click(&mut app, &mut ui, text, "tel_sim_btns", "sim_connect");
    wait_sim_connect(&mut app);
    app.set_measured_view(&mut ui, text);
    let disc = click(&mut app, &mut ui, text, "tel_sim_btns", "sim_disconnect");
    out.push(format!(
        "12 telemetry_sim connect={conn} disconnect={disc} connected={}",
        app.parity.hw_sim.state.is_connected()
    ));
    out
}
