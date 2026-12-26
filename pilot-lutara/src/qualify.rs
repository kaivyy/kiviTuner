use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

use lutara::{CpuSurface, Rect, TextEngine, Ui};

use crate::app::{
    DisplayMode, Document, MenuGroup, ModalKind, PilotApp, PilotTab, RightDock, WorkspaceMode,
    WINDOW_HEIGHT, WINDOW_WIDTH,
};
use crate::theme::HeatmapPalette;
use crate::{build_text_engine, views::render_scene};

pub(crate) fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub(super) fn read_proc_kib(path: &str, key: &str) -> Option<u64> {
    let content = fs::read_to_string(path).ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix(key) {
            let num = rest
                .trim_start_matches(':')
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok());
            if num.is_some() {
                return num;
            }
        }
    }
    None
}

pub(crate) fn run_headless_bench() -> io::Result<()> {
    let started = Instant::now();
    let bounds = Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32);
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    let mut text = build_text_engine()?;
    let mut surface = CpuSurface::new(WINDOW_WIDTH, WINDOW_HEIGHT)
        .map_err(|e| io::Error::other(e.to_string()))?;

    println!(
        "pilot_fixture rom_bytes={} modified_bytes={} orig_sha={} orig_crc32=0x{:08x} replay_hits={}",
        app.fixture.original.len(),
        app.fixture.modified_byte_count,
        app.fixture.original_sha256,
        app.fixture.original_crc32,
        app.fixture.telemetry.replay_hits
    );

    for tab in PilotTab::ALL {
        app.open_view(tab);
        let layout_start = Instant::now();
        app.set_measured_view(&mut ui, &mut text);
        let layout_us = layout_start.elapsed().as_micros();
        let sem_nodes = ui.semantics().count();

        let t_scene = Instant::now();
        let scene = render_scene(&ui, &mut text, app.active_theme(), bounds)?;
        let scene_us = t_scene.elapsed().as_micros();

        let t_cold = Instant::now();
        surface.render(&scene);
        let cold_us = t_cold.elapsed().as_micros();
        if tab == PilotTab::Overview {
            println!("pilot_first_frame_us={}", started.elapsed().as_micros());
        }
        let cold_hash = fnv1a_64(surface.rgba());

        let mut warm_samples = Vec::with_capacity(9);
        for _ in 0..9 {
            let t_w = Instant::now();
            surface.render(&scene);
            warm_samples.push(t_w.elapsed().as_micros());
        }
        warm_samples.sort_unstable();
        let warm_us = warm_samples[warm_samples.len() / 2];
        let warm_p95_us = warm_samples[(warm_samples.len() - 1).min(8)];
        let warm_hash = fnv1a_64(surface.rgba());
        assert_eq!(cold_hash, warm_hash, "non-deterministic repeat frame");

        // Prime incremental damage state (2 frames) so `inc_noop_us` measures a genuine
        // `RedrawMode::Unchanged` repeat frame.
        let _ = surface.render_incremental(&scene, 1.0);
        let _ = surface.render_incremental(&scene, 1.0);
        let mut inc_samples = Vec::with_capacity(9);
        let mut stats_noop = surface.render_incremental(&scene, 1.0);
        for _ in 0..9 {
            let t_inc_noop = Instant::now();
            stats_noop = surface.render_incremental(&scene, 1.0);
            inc_samples.push(t_inc_noop.elapsed().as_micros());
        }
        inc_samples.sort_unstable();
        let inc_noop_us = inc_samples[inc_samples.len() / 2];
        let inc_noop_p95_us = inc_samples[(inc_samples.len() - 1).min(8)];
        assert_eq!(
            stats_noop.mode,
            lutara::RedrawMode::Unchanged,
            "primed repeat frame must take Unchanged fast path"
        );

        println!(
            "pilot_view tab={} sem_nodes={} layout_us={} scene_us={} cold_us={} warm_us={} warm_p95_us={} inc_noop_us={} inc_noop_p95_us={} mode={:?} hash=0x{:016x}",
            tab.key(),
            sem_nodes,
            layout_us,
            scene_us,
            cold_us,
            warm_us,
            warm_p95_us,
            inc_noop_us,
            inc_noop_p95_us,
            stats_noop.mode,
            warm_hash
        );
    }

    // Small status switch incremental test: primed Maps -> Safety switch
    app.active_tab = PilotTab::Maps;
    app.set_measured_view(&mut ui, &mut text);
    let base_scene = render_scene(&ui, &mut text, app.active_theme(), bounds)?;
    let _ = surface.render_incremental(&base_scene, 1.0);
    let _ = surface.render_incremental(&base_scene, 1.0);

    let t_full = Instant::now();
    app.active_tab = PilotTab::Safety;
    app.set_measured_view(&mut ui, &mut text);
    let next_scene = render_scene(&ui, &mut text, app.active_theme(), bounds)?;
    let inc = surface.render_incremental(&next_scene, 1.0);
    let inc_tab_us = t_full.elapsed().as_micros();

    let (glyph_entries, glyph_bytes, rasterizations, evictions) = text.mask_stats();
    println!(
        "pilot_glyph_cache entries={glyph_entries} mask_bytes={glyph_bytes} rasterizations={rasterizations} evictions={evictions}"
    );
    assert!(app.fixture.verify_original_integrity());

    let vm_rss_kib = read_proc_kib("/proc/self/status", "VmRSS");
    let vm_hwm_kib = read_proc_kib("/proc/self/status", "VmHWM");
    let pss_kib = read_proc_kib("/proc/self/smaps_rollup", "Pss");
    println!(
        "pilot_summary integrity_ok=true inc_tab_us={} inc_tab_mode={:?} vm_rss_kib={:?} vm_hwm_kib={:?} pss_kib={:?}",
        inc_tab_us, inc.mode, vm_rss_kib, vm_hwm_kib, pss_kib
    );
    crate::qualify_edit::run_editing_bench(bounds, &mut text, &mut surface)?;
    Ok(())
}

pub(crate) fn write_ppm(dir: &Path, name: &str, surface: &CpuSurface) -> io::Result<()> {
    let file = fs::File::create(dir.join(name))?;
    let mut writer = io::BufWriter::new(file);
    surface.write_ppm(&mut writer)?;
    writer.flush()
}

#[cfg(test)]
pub(crate) fn activate_at(ui: &mut Ui, bounds: Rect) -> Option<lutara::ElementId> {
    let [l, t, r, b] = bounds.edges();
    let (x, y) = (l + (r - l) / 2, t + (b - t) / 2);
    ui.dispatch(lutara::Input::PointerDown { x, y });
    ui.dispatch(lutara::Input::PointerUp { x, y })
}

pub(super) fn capture(
    dir: &Path,
    name: &str,
    app: &PilotApp,
    text: &mut TextEngine,
    scale: f32,
) -> io::Result<()> {
    let (w, h) = app.viewport_size();
    let mut ui = Ui::default();
    text.set_scale(scale);
    app.set_measured_view(&mut ui, text);
    let scene = render_scene(&ui, text, app.active_theme(), app.bounds)?;
    let mut surface = CpuSurface::new(
        (f32::from(w) * scale).round() as u32,
        (f32::from(h) * scale).round() as u32,
    )
    .map_err(|e| io::Error::other(e.to_string()))?;
    let _ = surface.render_incremental(&scene, scale);
    write_ppm(dir, name, &surface)?;
    println!(
        "{name} logical={w}x{h} scale={scale} dark={} hash=0x{:016x}",
        app.dark_mode,
        fnv1a_64(surface.rgba())
    );
    Ok(())
}

pub(crate) fn dump_all_views_ppm(dir: &Path, args: &[String]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let has_arg = |option| args.iter().any(|arg| arg == option);
    let (width, height) = if has_arg("--compact") {
        (640, 480)
    } else if has_arg("--expanded") {
        (1440, 900)
    } else {
        (1280, 800)
    };
    let scale = if has_arg("--scale-125") { 1.25 } else { 1.0 };
    let mut app = PilotApp::new();
    app.dark_mode = !has_arg("--light");
    app.bounds = Rect::new(0, 0, width, height);
    let mut text = build_text_engine()?;

    for (idx, tab) in PilotTab::ALL.into_iter().enumerate() {
        app.open_views = match tab {
            PilotTab::Maps => vec![PilotTab::Waveform, PilotTab::Hex, PilotTab::Maps],
            PilotTab::Hex => vec![PilotTab::Waveform, PilotTab::Hex],
            _ => vec![tab],
        };
        app.open_view(tab);
        capture(
            dir,
            &format!("{:02}-{}.ppm", idx + 1, tab.key()),
            &app,
            &mut text,
            scale,
        )?;
    }

    app.open_view(PilotTab::Maps);
    app.open_menu = Some(if width >= 768 {
        MenuGroup::File
    } else {
        MenuGroup::Compact
    });
    capture(dir, "09-menu.ppm", &app, &mut text, scale)?;
    app.open_menu = None;
    app.active_modal = Some(ModalKind::SessionScope);
    capture(dir, "10-scope-dialog.ppm", &app, &mut text, scale)?;
    app.active_modal = None;

    for (state, file) in [
        (Document::Empty, "11-empty.ppm"),
        (Document::Rom, "12-rom-only.ppm"),
    ] {
        app.load_document(state);
        capture(dir, file, &app, &mut text, scale)?;
    }
    assert!(app.fixture.verify_original_integrity());
    Ok(())
}

pub(crate) fn dump_review_suite_ppm(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut text = build_text_engine()?;

    let base = |dark: bool, w: u16, h: u16| {
        let mut a = PilotApp::new();
        a.dark_mode = dark;
        a.bounds = Rect::new(0, 0, i32::from(w), i32::from(h));
        a
    };

    // 1. Core matched workspace states (Dark & Light, 1280x800)
    capture(
        dir,
        "01-matrix-dark.ppm",
        &base(true, 1280, 800),
        &mut text,
        1.0,
    )?;
    capture(
        dir,
        "02-matrix-light.ppm",
        &base(false, 1280, 800),
        &mut text,
        1.0,
    )?;

    // 2. Compare + Thermal heatmap
    {
        let mut a = base(true, 1280, 800);
        a.matrix_compare = true;
        a.palette = HeatmapPalette::Thermal;
        a.display_mode = DisplayMode::Delta;
        capture(dir, "03-matrix-compare-thermal.ppm", &a, &mut text, 1.0)?;
    }

    // 3. 1D Curve profile
    {
        let mut a = base(true, 1280, 800);
        if let Some(pos) = a
            .fixture
            .defs
            .iter()
            .position(|d| d.rows == 1 && d.cols > 1)
        {
            a.selected_map = pos;
        }
        a.show_slice_chart = true;
        capture(dir, "04-curve-1d-dark.ppm", &a, &mut text, 1.0)?;
    }

    // 4. Scalar + 16-bit Flag bitmask
    {
        let mut a = base(true, 1280, 800);
        if let Some(pos) = a
            .fixture
            .defs
            .iter()
            .position(|d| d.kind == kivi_defs::MapKind::Flag)
        {
            a.selected_map = pos;
        }
        capture(dir, "05-scalar-flag-dark.ppm", &a, &mut text, 1.0)?;
    }

    // 5. Split 3D, Full 3D, Split Wave, Full Waveform, Memory Map, Hex
    {
        let mut a = base(true, 1280, 800);
        a.set_mode(WorkspaceMode::Split3D);
        capture(dir, "06-split-3d-dark.ppm", &a, &mut text, 1.0)?;

        a.set_mode(WorkspaceMode::Full3D);
        capture(dir, "07-full-3d-dark.ppm", &a, &mut text, 1.0)?;

        a.set_mode(WorkspaceMode::SplitWave);
        capture(dir, "08-split-wave-dark.ppm", &a, &mut text, 1.0)?;

        a.set_mode(WorkspaceMode::FullWaveform);
        capture(dir, "09-full-waveform-dark.ppm", &a, &mut text, 1.0)?;

        a.set_mode(WorkspaceMode::MemoryMap);
        capture(dir, "10-memory-map-dark.ppm", &a, &mut text, 1.0)?;

        a.open_view(PilotTab::Hex);
        capture(dir, "11-hex-dark.ppm", &a, &mut text, 1.0)?;
    }

    // 6. Right docks (Inspector & Scanner) + Expanded 1440x900
    {
        let mut a = base(true, 1440, 900);
        a.right_dock = RightDock::Inspector;
        capture(
            dir,
            "12-expanded-1440-inspector-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;

        a.right_dock = RightDock::Scanner;
        capture(dir, "13-expanded-1440-scanner-dark.ppm", &a, &mut text, 1.0)?;
    }

    // 7. Flat flyout menu + key modals
    for (name, modal) in [
        ("15-modal-command-palette.ppm", ModalKind::CommandPalette),
        ("16-modal-toolkit.ppm", ModalKind::Toolkit),
        ("17-modal-bin-diff.ppm", ModalKind::BinDiff),
        ("18-modal-workbench.ppm", ModalKind::Workbench),
        ("19-modal-telemetry.ppm", ModalKind::Telemetry),
        ("20-modal-flash-locked.ppm", ModalKind::Flash),
        ("21-modal-map-props.ppm", ModalKind::MapProperties),
        ("22-modal-shortcuts.ppm", ModalKind::Shortcuts),
        ("23-modal-guide.ppm", ModalKind::HowToUse),
        ("24-modal-about.ppm", ModalKind::About),
        ("25-modal-scope.ppm", ModalKind::SessionScope),
        ("33-modal-catalogue.ppm", ModalKind::Catalogue),
        ("34-modal-multi-rom.ppm", ModalKind::MultiRomCompare),
        ("41-modal-autotune.ppm", ModalKind::Autotune),
        ("42-modal-updater.ppm", ModalKind::Updater),
    ] {
        let mut a = base(true, 1280, 800);
        a.active_modal = Some(modal);
        capture(dir, name, &a, &mut text, 1.0)?;
    }
    // Additional modal state captures (Telemetry Track/Fault, Workbench subtabs, Toolkit computed, Flash Diagnostics)
    {
        let mut a = base(true, 1280, 800);
        a.active_modal = Some(ModalKind::Telemetry);
        a.telemetry_mode = crate::app::TelemetryViewMode::Track;
        capture(dir, "35-modal-telemetry-track.ppm", &a, &mut text, 1.0)?;

        a.telemetry_mode = crate::app::TelemetryViewMode::Arc;
        a.telemetry_scenario = crate::app::TelemetryScenario::LowBattery;
        capture(dir, "36-modal-telemetry-fault.ppm", &a, &mut text, 1.0)?;
    }
    {
        let mut a = base(true, 1280, 800);
        a.active_modal = Some(ModalKind::Workbench);
        a.workbench_tab = crate::app::WorkbenchTab::Checksums;
        capture(dir, "37-modal-workbench-checksums.ppm", &a, &mut text, 1.0)?;

        a.workbench_tab = crate::app::WorkbenchTab::MatrixSolver;
        capture(
            dir,
            "38-modal-workbench-edit-solver.ppm",
            &a,
            &mut text,
            1.0,
        )?;
    }
    {
        let mut a = base(true, 1280, 800);
        a.active_modal = Some(ModalKind::Toolkit);
        a.compute_toolkit();
        capture(dir, "39-modal-toolkit-computed.ppm", &a, &mut text, 1.0)?;

        a.active_modal = Some(ModalKind::Flash);
        a.flash_section = crate::app::FlashSection::Diagnostics;
        capture(dir, "40-modal-flash-diagnostics.ppm", &a, &mut text, 1.0)?;
    }
    {
        let mut a = base(true, 1280, 800);
        a.open_menu = Some(MenuGroup::View);
        capture(dir, "14-menu-view-dark.ppm", &a, &mut text, 1.0)?;
    }

    // 8. Empty, ROM-only, Compact 640x480, 1920x1080, HiDPI 1.25x & 1.5x & 2.0x
    {
        let mut a = base(true, 1280, 800);
        a.load_document(Document::Empty);
        capture(dir, "26-empty-dark.ppm", &a, &mut text, 1.0)?;
        a.load_document(Document::Rom);
        capture(dir, "27-rom-only-dark.ppm", &a, &mut text, 1.0)?;
    }
    capture(
        dir,
        "28-compact-640x480-dark.ppm",
        &base(true, 640, 480),
        &mut text,
        1.0,
    )?;
    {
        let mut a = base(true, 1920, 1080);
        a.right_dock = RightDock::Inspector;
        capture(dir, "29-desktop-1920x1080-dark.ppm", &a, &mut text, 1.0)?;
    }
    capture(
        dir,
        "30-scale-125-dark.ppm",
        &base(true, 1280, 800),
        &mut text,
        1.25,
    )?;
    capture(
        dir,
        "31-scale-150-light.ppm",
        &base(false, 1280, 800),
        &mut text,
        1.5,
    )?;
    capture(
        dir,
        "32-scale-200-dark.ppm",
        &base(true, 1280, 800),
        &mut text,
        2.0,
    )?;

    // 9. Interactive 3D orbit + selected vertex readout pill & options popover
    {
        let mut a = base(true, 1280, 800);
        a.workspace_mode = WorkspaceMode::Full3D;
        a.surface_3d.orbit(110.0, 28.0);
        a.surface_3d.zoom_by(1.12);
        a.surface_3d.selected_cell = Some((4, 6));
        capture(dir, "43-full-3d-orbit-selected.ppm", &a, &mut text, 1.0)?;

        a.surface_3d.reset_camera();
        a.surface_3d.popover = Some(crate::surface3d::Surface3DPopover::Layers);
        a.surface_3d.show_ghost = true;
        capture(dir, "44-full-3d-options-popover.ppm", &a, &mut text, 1.0)?;
    }

    Ok(())
}
