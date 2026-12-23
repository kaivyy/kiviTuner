use std::fs;
use std::io::{self, Write};
use std::time::Instant;

use lutara::{CpuSurface, Input, Rect, Ui};

use crate::app::{Document, PilotApp, PilotTab, WINDOW_HEIGHT, WINDOW_WIDTH};
use crate::{build_text_engine, views::render_scene};

pub(crate) fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn read_proc_kib(path: &str, key: &str) -> Option<u64> {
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
        app.set_view(&mut ui);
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

        let t_warm = Instant::now();
        surface.render(&scene);
        let warm_us = t_warm.elapsed().as_micros();
        let warm_hash = fnv1a_64(surface.rgba());
        assert_eq!(cold_hash, warm_hash, "non-deterministic repeat frame");

        // Prime incremental damage state (2 frames) so `inc_noop_us` measures a genuine
        // `RedrawMode::Unchanged` repeat frame (`surface.render()` intentionally resets damage).
        let _ = surface.render_incremental(&scene, 1.0);
        let _ = surface.render_incremental(&scene, 1.0);
        let t_inc_noop = Instant::now();
        let stats_noop = surface.render_incremental(&scene, 1.0);
        let inc_noop_us = t_inc_noop.elapsed().as_micros();
        assert_eq!(
            stats_noop.mode,
            lutara::RedrawMode::Unchanged,
            "primed repeat frame must take Unchanged fast path"
        );

        println!(
            "pilot_view tab={} sem_nodes={} layout_us={} scene_us={} cold_us={} warm_us={} inc_noop_us={} mode={:?} hash=0x{:016x}",
            tab.key(),
            sem_nodes,
            layout_us,
            scene_us,
            cold_us,
            warm_us,
            inc_noop_us,
            stats_noop.mode,
            warm_hash
        );
    }

    // Small status switch incremental test: primed Maps -> Safety switch
    app.active_tab = PilotTab::Maps;
    app.set_view(&mut ui);
    let base_scene = render_scene(&ui, &mut text, app.active_theme(), bounds)?;
    let _ = surface.render_incremental(&base_scene, 1.0);
    let _ = surface.render_incremental(&base_scene, 1.0);

    let t_full = Instant::now();
    app.active_tab = PilotTab::Safety;
    app.set_view(&mut ui);
    let next_scene = render_scene(&ui, &mut text, app.active_theme(), bounds)?;
    let inc = surface.render_incremental(&next_scene, 1.0);
    let inc_tab_us = t_full.elapsed().as_micros();

    let (glyph_entries, glyph_bytes, rasterizations, evictions) = text.mask_stats();
    println!("pilot_glyph_cache entries={glyph_entries} mask_bytes={glyph_bytes} rasterizations={rasterizations} evictions={evictions}");
    assert!(app.fixture.verify_original_integrity());

    let vm_rss_kib = read_proc_kib("/proc/self/status", "VmRSS");
    let vm_hwm_kib = read_proc_kib("/proc/self/status", "VmHWM");
    let pss_kib = read_proc_kib("/proc/self/smaps_rollup", "Pss");
    println!(
        "pilot_summary integrity_ok=true inc_tab_us={} inc_tab_mode={:?} vm_rss_kib={:?} vm_hwm_kib={:?} pss_kib={:?}",
        inc_tab_us, inc.mode, vm_rss_kib, vm_hwm_kib, pss_kib
    );
    Ok(())
}

fn write_ppm(dir: &std::path::Path, name: &str, surface: &CpuSurface) -> io::Result<()> {
    let file = fs::File::create_new(dir.join(name))?;
    let mut writer = io::BufWriter::new(file);
    surface.write_ppm(&mut writer)?;
    writer.flush()
}

pub(crate) fn activate_at(ui: &mut Ui, bounds: Rect) -> Option<lutara::ElementId> {
    let [l, t, r, b] = bounds.edges();
    let (x, y) = (l + (r - l) / 2, t + (b - t) / 2);
    ui.dispatch(Input::PointerDown { x, y });
    ui.dispatch(Input::PointerUp { x, y })
}

pub(crate) fn dump_all_views_ppm(dir: &std::path::Path, args: &[String]) -> io::Result<()> {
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
    let mut ui = Ui::default();
    let mut text = build_text_engine()?;
    text.set_scale(scale);
    let mut surface = CpuSurface::new(
        (width as f32 * scale) as u32,
        (height as f32 * scale) as u32,
    )
    .map_err(|error| io::Error::other(error.to_string()))?;

    for (idx, tab) in PilotTab::ALL.into_iter().enumerate() {
        app.open_views = match tab {
            PilotTab::Maps => vec![PilotTab::Waveform, PilotTab::Hex, PilotTab::Maps],
            PilotTab::Hex => vec![PilotTab::Waveform, PilotTab::Hex],
            _ => vec![tab],
        };
        app.open_view(tab);
        app.set_view(&mut ui);
        let scene = render_scene(&ui, &mut text, app.active_theme(), app.bounds)?;
        surface.render_incremental(&scene, scale);
        let index = if tab == PilotTab::Waveform {
            9
        } else {
            idx + 1
        };
        let name = format!("{index:02}-{}.ppm", tab.key());
        write_ppm(dir, &name, &surface)?;
        println!(
            "{name} logical={width}x{height} scale={scale} dark={} hash=0x{:016x}",
            app.dark_mode,
            fnv1a_64(surface.rgba())
        );
    }

    app.open_view(PilotTab::Overview);
    for (scope, key, name) in [
        (
            "menus",
            if width >= 860 { "file" } else { "compact" },
            "07-menu.ppm",
        ),
        ("menu_chrome", "session", "08-scope-dialog.ppm"),
    ] {
        app.set_view(&mut ui);
        let trigger = ui
            .semantics()
            .find(|n| n.id.scope() == scope && n.id.key() == key)
            .expect("capture target mounted")
            .bounds;
        activate_at(&mut ui, trigger);
        let scene = render_scene(&ui, &mut text, app.active_theme(), app.bounds)?;
        surface.render_incremental(&scene, scale);
        write_ppm(dir, name, &surface)?;
        ui.dispatch(Input::Key(lutara::Key::Escape, lutara::KeyState::Down));
    }
    for (state, file) in [
        (Document::Empty, "10-empty.ppm"),
        (Document::Rom, "11-rom-only.ppm"),
    ] {
        app.load_document(state);
        ui = Ui::default();
        app.set_view(&mut ui);
        let scene = render_scene(&ui, &mut text, app.active_theme(), app.bounds)?;
        surface.render_incremental(&scene, scale);
        write_ppm(dir, file, &surface)?;
    }
    app.open_view(PilotTab::Hex);
    app.hex_tools.diff = false;
    app.set_view(&mut ui);
    let scene = render_scene(&ui, &mut text, app.active_theme(), app.bounds)?;
    surface.render_incremental(&scene, scale);
    write_ppm(dir, "12-hex-rom-only.ppm", &surface)?;
    assert!(app.fixture.verify_original_integrity());
    Ok(())
}
