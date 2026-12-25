//! Phase 6B-3 18-scene multi-resolution visual review capture harness (`--dump-workspace-review`).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use lutara::{CpuSurface, Rect, TextEngine, Ui};

use crate::app::{
    DetachedView, DisplayMode, Document, ModalKind, PendingDocumentAction, PilotApp, RightDock,
    WindowChromeState, WorkspaceMode,
};
use crate::build_text_engine;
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
    println!(
        "{name} logical={w}x{h} scale=1 dark={} detached={dv:?}",
        app.dark_mode
    );
    Ok(())
}

/// Dumps all 18 Phase 6B-3 professional workspace review PPMs + `interaction-trace.txt`.
pub(crate) fn dump_workspace_review_ppm(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut text = build_text_engine()?;
    let mut trace = Vec::<String>::new();

    // 01: Empty workspace
    {
        let mut a = PilotApp::new();
        a.bounds = Rect::new(0, 0, 1280, 800);
        a.load_document_immediate(Document::Empty);
        a.right_dock = RightDock::None;
        capture(dir, "01-empty-workspace-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("01 empty workspace (dark, 1280x800)".to_owned());
    }

    // 02 & 03: Multi-ROM tabs with per-ROM close (x) buttons, dirty badges & close confirm modal
    {
        let mut a = PilotApp::new();
        a.bounds = Rect::new(0, 0, 1280, 800);
        a.right_dock = RightDock::Inspector;
        a.session
            .edit_map_cell_text(0, 0, 0, "14.5", DisplayMode::Eng)
            .ok();
        a.load_synthetic_dataset(1024 * 1024, 512, "SYNTH-1MiB.bin");
        a.session
            .edit_map_cell_text(0, 0, 0, "48.0", DisplayMode::Eng)
            .ok();
        a.sync_sources();
        capture(dir, "02-multi-rom-tabs-dirty-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(format!(
            "02 multi-rom tabs: open={} dirty_docs={}",
            a.open_doc_summaries().len(),
            a.any_dirty_doc_count()
        ));

        let id = a.session.doc_id;
        a.request_document_transition(PendingDocumentAction::CloseDoc(id));
        capture(dir, "03-dirty-close-confirm-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("03 dirty ROM close confirmation modal (UnsavedChanges)".to_owned());
    }

    // 04 & 05: 10,000-map continuous lutara::List Map Explorer (deep scroll + search)
    {
        let mut a = PilotApp::new();
        a.bounds = Rect::new(0, 0, 1280, 800);
        a.explorer_open = true;
        a.right_dock = RightDock::None;
        a.load_synthetic_dataset(1024 * 1024, 10_000, "SYNTH-10k.bin");
        a.explorer_scroll_px = 5000 * i32::from(crate::app::EXPLORER_ROW_HEIGHT);
        capture(dir, "04-explorer-10k-scroll-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("04 continuous List explorer 10,000 maps scrolled to row 5000".to_owned());

        a.find_map = "Fuel Map 09".to_owned();
        a.explorer_scroll_px = 0;
        capture(dir, "05-explorer-10k-search-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("05 10,000 maps indexed search query='Fuel Map 09'".to_owned());
    }

    // 06, 07, 08: Heatmap + Legend, Split Waveform (with live changed-range overlay), Split 3D
    {
        let mut a = PilotApp::new();
        a.bounds = Rect::new(0, 0, 1280, 800);
        a.right_dock = RightDock::None;
        a.session
            .edit_map_cell_text(0, 2, 3, "21.50", DisplayMode::Eng)
            .ok();
        a.session
            .edit_map_cell_text(0, 3, 4, "24.20", DisplayMode::Eng)
            .ok();
        a.sync_sources();
        a.set_mode(WorkspaceMode::Table2D);
        capture(dir, "06-matrix-heatmap-legend-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("06 2D matrix with heatmap color legend and *2 chg delta".to_owned());

        a.set_mode(WorkspaceMode::SplitWave);
        a.jump_wave(0x0400);
        a.set_mode(WorkspaceMode::SplitWave);
        capture(dir, "07-split-waveform-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("07 split 2D + waveform with live changed-range amber overlay".to_owned());

        a.set_mode(WorkspaceMode::Split3D);
        capture(dir, "08-split-3d-surface-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("08 split 2D + 3D calibration surface".to_owned());
    }

    // 09: Dynamic 4 MiB Memory Map
    {
        let mut a = PilotApp::new();
        a.bounds = Rect::new(0, 0, 1280, 800);
        a.right_dock = RightDock::None;
        a.load_synthetic_dataset(4 * 1024 * 1024, 1024, "SYNTH-4MiB.bin");
        a.session
            .edit_map_cell_text(0, 0, 0, "33.0", DisplayMode::Eng)
            .ok();
        a.set_mode(WorkspaceMode::MemoryMap);
        capture(dir, "09-memory-map-4mib-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("09 dynamic bounded-sampled 4 MiB Memory Map".to_owned());
    }

    // 10, 11, 12: Hex + Inspector, BIN Diff, Toolkit
    {
        let mut a = PilotApp::new();
        a.bounds = Rect::new(0, 0, 1280, 800);
        a.right_dock = RightDock::Inspector;
        a.session
            .edit_map_cell_text(0, 0, 0, "15.5", DisplayMode::Eng)
            .ok();
        a.sync_sources();
        a.jump_hex(0x0400);
        capture(dir, "10-hex-inspector-dark.ppm", &a, &mut text, 1.0)?;
        a.active_modal = Some(ModalKind::BinDiff);
        capture(dir, "11-bin-diff-dark.ppm", &a, &mut text, 1.0)?;
        a.active_modal = Some(ModalKind::Toolkit);
        capture(dir, "12-toolkit-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("10/11/12 hex+inspector, BIN diff, engineering toolkit".to_owned());
    }

    // 13: Resized docks restored (1440x900 Light theme)
    {
        let mut a = PilotApp::new();
        a.dark_mode = false;
        a.bounds = Rect::new(0, 0, 1440, 900);
        a.explorer_width = 320;
        a.inspector_width = 330;
        a.right_dock = RightDock::Inspector;
        capture(
            dir,
            "13-resized-docks-restored-light.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push("13 1440x900 light theme with custom resized docks (320/330px)".to_owned());
    }

    // 14 & 15: Detached native pop-out views (3D Surface dark, Waveform light)
    {
        let mut a = PilotApp::new();
        a.session
            .edit_map_cell_text(0, 1, 2, "19.8", DisplayMode::Eng)
            .ok();
        a.sync_sources();
        capture_detached(
            dir,
            "14-detached-popout-3d-dark.ppm",
            &a,
            DetachedView::Surface3D,
            &mut text,
        )?;
        a.dark_mode = false;
        capture_detached(
            dir,
            "15-detached-popout-wave-light.ppm",
            &a,
            DetachedView::Waveform,
            &mut text,
        )?;
        trace.push("14/15 detached pop-out 3D Surface (dark) & Waveform (light)".to_owned());
    }

    // 16: Smart Open error + missing recent Prune button
    {
        let mut a = PilotApp::new();
        a.bounds = Rect::new(0, 0, 1280, 800);
        a.recent_files = vec![PathBuf::from(
            "missing-fixture/definitely-missing-rom-6b3.bin",
        )];
        a.file_path_input = "missing-fixture/nonexistent-rom-6b3.bin".to_owned();
        a.file_feedback = Some(crate::app::EditFeedback::err(
            "File not found: missing-fixture/nonexistent-rom-6b3.bin",
        ));
        a.active_modal = Some(ModalKind::SmartOpen);
        capture(dir, "16-file-error-smart-open-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("16 smart open error banner with missing recent + Prune button".to_owned());
    }

    // 17 & 18: 1920x1080 desktop & 800x600 constrained @ 1.25x HiDPI light
    {
        let mut a = PilotApp::new();
        a.bounds = Rect::new(0, 0, 1920, 1080);
        a.right_dock = RightDock::Inspector;
        a.set_mode(WorkspaceMode::Split3D);
        capture(dir, "17-desktop-1920x1080-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("17 1920x1080 high-res split 3D + inspector".to_owned());

        a.dark_mode = false;
        a.bounds = Rect::new(0, 0, 800, 600);
        a.right_dock = RightDock::None;
        a.set_mode(WorkspaceMode::Table2D);
        capture(
            dir,
            "18-constrained-800x600-hidpi-light.ppm",
            &a,
            &mut text,
            1.25,
        )?;
        trace.push("18 constrained 800x600 @ 1.25x HiDPI light".to_owned());
    }

    let mut f = fs::File::create(dir.join("interaction-trace.txt"))?;
    for line in trace {
        writeln!(f, "{line}")?;
    }
    Ok(())
}
