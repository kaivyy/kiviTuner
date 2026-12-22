use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::Instant;

use lutara::{run_cpu_window, CpuSurface, Rect, TextEngine, Ui};

mod fixture;
mod views;

use views::{render_scene, PilotApp, PilotTab, WINDOW_HEIGHT, WINDOW_WIDTH};

const DEFAULT_FONT_PATH: &str = "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf";

fn load_font() -> io::Result<Vec<u8>> {
    if let Some(custom) = std::env::var_os("KIVITUNER_PILOT_FONT") {
        return fs::read(PathBuf::from(custom));
    }
    fs::read(DEFAULT_FONT_PATH)
}

fn build_text_engine() -> io::Result<TextEngine> {
    let font_bytes = load_font()?;
    TextEngine::new(&font_bytes, "Liberation Sans")
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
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

fn run_headless_bench() -> io::Result<()> {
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
        app.active_tab = tab;
        app.set_view(&mut ui);
        let sem_nodes = ui.semantics().count();

        let t_scene = Instant::now();
        let scene = render_scene(&ui, &mut text, app.active_theme(), bounds)?;
        let scene_us = t_scene.elapsed().as_micros();

        let t_cold = Instant::now();
        surface.render(&scene);
        let cold_us = t_cold.elapsed().as_micros();
        let cold_hash = fnv1a_64(surface.rgba());

        let t_warm = Instant::now();
        surface.render(&scene);
        let warm_us = t_warm.elapsed().as_micros();
        let warm_hash = fnv1a_64(surface.rgba());
        assert_eq!(cold_hash, warm_hash, "non-deterministic repeat frame");

        // Incremental repeat (zero diff) vs small status/theme flip
        let t_inc_noop = Instant::now();
        let stats_noop = surface.render_incremental(&scene, 1.0);
        let inc_noop_us = t_inc_noop.elapsed().as_micros();

        println!(
            "pilot_view tab={} sem_nodes={} scene_us={} cold_us={} warm_us={} inc_noop_us={} mode={:?} hash=0x{:016x}",
            tab.key(),
            sem_nodes,
            scene_us,
            cold_us,
            warm_us,
            inc_noop_us,
            stats_noop.mode,
            warm_hash
        );
    }

    // Small status switch incremental test: Overview Carbon Dark -> Lab Light vs small toggle
    app.active_tab = PilotTab::Maps;
    app.set_view(&mut ui);
    let base_scene = render_scene(&ui, &mut text, app.active_theme(), bounds)?;
    surface.render(&base_scene);

    let t_full = Instant::now();
    app.active_tab = PilotTab::Safety;
    app.set_view(&mut ui);
    let next_scene = render_scene(&ui, &mut text, app.active_theme(), bounds)?;
    let inc = surface.render_incremental(&next_scene, 1.0);
    let inc_tab_us = t_full.elapsed().as_micros();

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

fn main() -> io::Result<()> {
    if std::env::args().any(|a| a == "--headless-bench") {
        return run_headless_bench();
    }

    let bounds = Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32);
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.set_view(&mut ui);
    let mut text = build_text_engine()?;

    let trace = std::env::args().any(|a| a == "--trace");
    run_cpu_window(
        "kiviTuner · Lutara Read-Only Pilot",
        [WINDOW_WIDTH, WINDOW_HEIGHT],
        ui,
        move |id, ui| {
            let _ = app.activate(id, ui);
        },
        move |ui| {
            let theme = views::carbon_dark_theme();
            render_scene(ui, &mut text, theme, bounds)
        },
        trace,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lutara::{Input, Role};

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
    fn semantic_tree_exposes_roles_and_readonly_guards_per_slice() {
        let mut app = PilotApp::new();
        let mut ui = Ui::default();
        app.set_view(&mut ui);

        let tabs: Vec<_> = ui.semantics().filter(|n| n.role == Role::Tab).collect();
        assert_eq!(tabs.len(), 6, "expected 6 navigation tabs");

        // Switch through Maps, Hex, Telemetry, Config, Safety via UI or state and verify roles.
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
        let hex_sem = hex_node.hex.expect("HexSemantic payload");
        assert!(hex_sem.read_only, "ROM HexView pilot must remain read-only");
        assert_eq!(hex_sem.total_bytes, fixture::ROM_LEN as u64);

        app.active_tab = PilotTab::Telemetry;
        app.set_view(&mut ui);
        assert!(
            ui.semantics().filter(|n| n.role == Role::Custom).count() >= 2,
            "Telemetry slice must mount chart widgets"
        );

        // Verify clicking toolbar theme button toggles dark_mode cleanly via dispatch + activate
        let toggle = ui
            .semantics()
            .find(|n| n.id.scope() == "toolbar" && n.id.key() == "theme_toggle")
            .expect("theme toggle button");
        let [l, t, r, b] = toggle.bounds.edges();
        let cx = (l + r) / 2;
        let cy = (t + b) / 2;
        let _ = ui.dispatch(Input::PointerDown { x: cx, y: cy });
        if let Some(id) = ui.dispatch(Input::PointerUp { x: cx, y: cy }) {
            assert!(app.activate(id, &mut ui));
            assert!(!app.dark_mode);
        }
    }

    #[test]
    fn cpu_surface_deterministic_and_partial_redraw_parity() {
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
            surf.render(&scene);
            let first = surf.rgba().to_vec();
            let _ = surf.render_incremental(&scene, 1.0);
            oracle.render(&scene);
            assert_eq!(
                first,
                oracle.rgba(),
                "deterministic full render mismatch on {:?}",
                tab
            );
            assert_eq!(
                surf.rgba(),
                oracle.rgba(),
                "incremental redraw diverged from oracle on {:?}",
                tab
            );
        }
    }
}
