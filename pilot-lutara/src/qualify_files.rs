//! Phase 6B-2 large-dataset benchmarks, broken-down cross-view sync profiling,
//! and 14-scene `--dump-file-review` visual review generator.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::Instant;

use kivi_core::memory_map::MemoryMap;
use lutara::{CpuSurface, Rect, TextEngine, Ui};

use crate::app::{DimFilter, DisplayMode, EditFeedback, ModalKind, PilotApp, PilotTab, RightDock};
use crate::build_text_engine;
use crate::document::DocumentSession;
use crate::file_workflow::{
    build_synthetic_xdf_with_categories, load_bin_from_path, save_shadow_as,
};
use crate::qualify::{capture, read_proc_kib};
use crate::search_index::DefinitionIndex;
use crate::views::render_scene;
use crate::xdf_import::{parse_xdf_bytes_validated, parse_xdf_bytes_validated_for_map};

/// Prints broken-down cross-view sync timings plus 64 KiB / 1 MiB / 4 MiB / 16 MiB
/// large-dataset loading, XDF parsing, search, edit, undo, and Save As metrics.
pub(crate) fn run_file_and_scale_bench(
    bounds: Rect,
    text: &mut TextEngine,
    surface: &mut CpuSurface,
) -> io::Result<()> {
    // 1. Broken-down cross-view sync on 64 KiB baseline
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    app.open_view(PilotTab::Maps);
    app.set_measured_view(&mut ui, text);
    let base_scene = render_scene(&ui, text, app.active_theme(), bounds)?;
    let _ = surface.render_incremental(&base_scene, 1.0);
    let _ = surface.render_incremental(&base_scene, 1.0);

    let t_dom = Instant::now();
    let _ = app
        .session
        .edit_map_cell_text(0, 2, 3, "18.50", DisplayMode::Eng)
        .map_err(|e| io::Error::other(e.to_string()))?;
    let domain_edit_us = t_dom.elapsed().as_micros();

    let t_src = Instant::now();
    app.sync_sources();
    let source_sync_us = t_src.elapsed().as_micros();

    let t_lay = Instant::now();
    app.set_measured_view(&mut ui, text);
    let layout_us = t_lay.elapsed().as_micros();

    let t_sc = Instant::now();
    let scene = render_scene(&ui, text, app.active_theme(), bounds)?;
    let scene_us = t_sc.elapsed().as_micros();

    let t_inc = Instant::now();
    let inc_stats = surface.render_incremental(&scene, 1.0);
    let inc_render_us = t_inc.elapsed().as_micros();

    let t_full = Instant::now();
    surface.render(&scene);
    let full_render_us = t_full.elapsed().as_micros();

    println!(
        "pilot_sync_breakdown domain_edit_us={domain_edit_us} source_sync_us={source_sync_us} layout_us={layout_us} scene_us={scene_us} inc_render_us={inc_render_us} inc_mode={:?} full_render_us={full_render_us}",
        inc_stats.mode
    );

    // 2. Large-dataset matrix (64 KiB .. 64 MiB)
    let tmp_dir = std::env::temp_dir().join(format!("kivituner-6b3-bench-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir)?;

    for (label, rom_bytes, map_count) in [
        ("64k", 64 * 1024, 64),
        ("1m", 1024 * 1024, 512),
        ("4m", 4 * 1024 * 1024, 1024),
        ("16m", 16 * 1024 * 1024, 2000),
        ("32m", 32 * 1024 * 1024, 2000),
        ("64m", 64 * 1024 * 1024, 2000),
    ] {
        let (rom_vec, xdf_xml) = build_synthetic_xdf_with_categories(rom_bytes, map_count);
        let bin_path = tmp_dir.join(format!("synth-{label}.bin"));
        fs::write(&bin_path, &rom_vec)?;
        drop(rom_vec);

        let t_load = Instant::now();
        let (loaded_rom, canon) = load_bin_from_path(
            &bin_path,
            &AtomicBool::new(false),
            &AtomicU64::new(0),
            &AtomicU64::new(0),
        )
        .map_err(|e| io::Error::other(e.to_string()))?;
        let bin_load_us = t_load.elapsed().as_micros();

        let t_xdf = Instant::now();
        let (defs, report) = parse_xdf_bytes_validated_for_map(xdf_xml.as_bytes(), &loaded_rom)
            .map_err(io::Error::other)?;
        let xdf_parse_us = t_xdf.elapsed().as_micros();
        let flat_cache_b = loaded_rom.flat_cache_bytes();

        let t_idx = Instant::now();
        let mut idx = DefinitionIndex::build(&defs, 1);
        let idx_build_us = t_idx.elapsed().as_micros();

        let t_q = Instant::now();
        let hits = idx.query("Fuel", None, DimFilter::D2).len();
        let query_us = t_q.elapsed().as_micros();

        let mut sess = DocumentSession::from_loaded_bin(
            format!("SYNTH-{label}.bin"),
            Some(canon.clone()),
            loaded_rom,
            defs,
            Some(report),
            1,
        );
        let t_ed = Instant::now();
        let _ = sess
            .edit_map_cell_text(0, 0, 0, "42.0", DisplayMode::Eng)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let edit_us = t_ed.elapsed().as_micros();
        let cow_bytes = sess.unique_shadow_bytes();

        let t_u = Instant::now();
        let _ = sess.undo().map_err(|e| io::Error::other(e.to_string()))?;
        let undo_us = t_u.elapsed().as_micros();

        let t_r = Instant::now();
        let _ = sess.redo().map_err(|e| io::Error::other(e.to_string()))?;
        let redo_us = t_r.elapsed().as_micros();

        let t_h = Instant::now();
        sess.ensure_checksums();
        let deferred_hash_us = t_h.elapsed().as_micros();

        let out_path = tmp_dir.join(format!("synth-{label}-out.bin"));
        let t_save = Instant::now();
        let saved_b = save_shadow_as(sess.shadow(), Some(&canon), &out_path, true)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let save_as_us = t_save.elapsed().as_micros();

        let rss_kib = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0);
        println!(
            "pilot_scale_bench size={label} maps={map_count} bin_load_us={bin_load_us} xdf_parse_us={xdf_parse_us} idx_build_us={idx_build_us} query_us={query_us} hits={hits} edit_us={edit_us} undo_us={undo_us} redo_us={redo_us} deferred_hash_us={deferred_hash_us} cow_bytes={cow_bytes} flat_cache_b={flat_cache_b} save_as_us={save_as_us} saved_b={saved_b} rss_kib={rss_kib}"
        );
        let _ = fs::remove_file(&bin_path);
        let _ = fs::remove_file(&out_path);
        drop(sess);
    }

    // 3. Continuous List Map Explorer benchmark (2k, 5k, 10k maps)
    for map_count in [2000usize, 5000, 10_000] {
        let (rom_e, xml_e) = build_synthetic_xdf_with_categories(1024 * 1024, map_count);
        let (defs_e, rep_e) =
            parse_xdf_bytes_validated(xml_e.as_bytes(), &rom_e).map_err(io::Error::other)?;
        let mut big_app = PilotApp::new();
        big_app.bounds = Rect::new(0, 0, 1280, 800);
        big_app.open_new_document(DocumentSession::from_loaded_bin(
            format!("SYNTH-{map_count}.bin"),
            None,
            MemoryMap::new(rom_e),
            defs_e,
            Some(rep_e),
            10,
        ));
        let t_exp = Instant::now();
        big_app.set_measured_view(&mut ui, text);
        let layout_us = t_exp.elapsed().as_micros();
        let sem_nodes = ui.semantics().count();
        let mounted_rows = ui
            .semantics()
            .find(|n| n.role == lutara::Role::List && n.id.scope() == "exp_list")
            .and_then(|n| n.scroll.map(|s| s.mounted))
            .unwrap_or(0);
        let mut step_us = Vec::with_capacity(20);
        for step in 0..20 {
            big_app.explorer_scroll_px = step * 400;
            let ts = Instant::now();
            big_app.set_measured_view(&mut ui, text);
            step_us.push(ts.elapsed().as_micros());
        }
        step_us.sort_unstable();
        let scroll_p95_us = step_us[18];
        println!(
            "pilot_explorer_list maps={map_count} layout_us={layout_us} mounted_rows={mounted_rows} sem_nodes={sem_nodes} scroll_p95_us={scroll_p95_us}"
        );
    }

    // 4. Workspace benchmark (doc switch, split 3D/Wave, detached pop-out, 10x open/close RSS)
    let mut ws_app = PilotApp::new();
    ws_app.bounds = Rect::new(0, 0, 1280, 800);
    let doc1_id = ws_app.session.doc_id;
    ws_app.load_synthetic_dataset(1024 * 1024, 256, "WS-A.bin");
    let doc2_id = ws_app.session.doc_id;
    let t_sw = Instant::now();
    let _ = ws_app.switch_to_doc(doc1_id);
    let _ = ws_app.switch_to_doc(doc2_id);
    let doc_switch_us = t_sw.elapsed().as_micros() / 2;

    ws_app.set_mode(crate::app::WorkspaceMode::Split3D);
    let t_s3d = Instant::now();
    ws_app.set_measured_view(&mut ui, text);
    let _ = render_scene(&ui, text, ws_app.active_theme(), bounds)?;
    let split_3d_us = t_s3d.elapsed().as_micros();

    ws_app.set_mode(crate::app::WorkspaceMode::SplitWave);
    let t_swv = Instant::now();
    ws_app.set_measured_view(&mut ui, text);
    let _ = render_scene(&ui, text, ws_app.active_theme(), bounds)?;
    let split_wave_us = t_swv.elapsed().as_micros();

    let t_pop = Instant::now();
    let mut det_ui = Ui::default();
    let dv = crate::app::DetachedView::Surface3D;
    let [dw, dh] = dv.default_size();
    det_ui.set_measured_view(
        ws_app.standalone_detached_view(
            dv,
            Rect::new(0, 0, dw as i32, dh as i32),
            crate::app::WindowChromeState::default(),
        ),
        text,
    );
    let _ = render_scene(
        &det_ui,
        text,
        ws_app.active_theme(),
        Rect::new(0, 0, dw as i32, dh as i32),
    )?;
    let detached_popout_us = t_pop.elapsed().as_micros();

    let rss_before = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0) as i64;
    for _ in 0..10 {
        ws_app.load_synthetic_dataset(1024 * 1024, 128, "CHURN.bin");
        let cid = ws_app.session.doc_id;
        ws_app.close_doc_by_id_immediate(cid);
    }
    let rss_after = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0) as i64;
    let open_close_10x_rss_delta_kib = rss_after - rss_before;
    let _ = HashSet::<String>::new();
    println!(
        "pilot_workspace_bench doc_switch_us={doc_switch_us} split_3d_us={split_3d_us} split_wave_us={split_wave_us} detached_popout_us={detached_popout_us} open_close_10x_rss_delta_kib={open_close_10x_rss_delta_kib}"
    );

    // 5. Async hash worker concurrency bench (64 MiB coalescing & UI responsiveness)
    {
        let mut h_app = PilotApp::new();
        h_app.bounds = Rect::new(0, 0, 1280, 800);
        let (rom_64, xdf_64) = build_synthetic_xdf_with_categories(64 * 1024 * 1024, 64);
        let (defs_64, rep_64) =
            parse_xdf_bytes_validated(xdf_64.as_bytes(), &rom_64).map_err(io::Error::other)?;
        let map_64 = MemoryMap::new(rom_64);
        h_app.open_new_document(DocumentSession::from_loaded_bin(
            "SYNTH-64M-HASH.bin",
            None,
            map_64,
            defs_64,
            Some(rep_64),
            50,
        ));
        let rss_base = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0) as i64;
        let t_ed = Instant::now();
        let _ = h_app
            .session
            .edit_map_cell_text(0, 0, 0, "51.0", DisplayMode::Eng)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let edit_us = t_ed.elapsed().as_micros();
        h_app.sync_sources();
        let t_ui = Instant::now();
        h_app.set_measured_view(&mut ui, text);
        let ui_event_during_hash_us = t_ui.elapsed().as_micros();
        let res = h_app
            .hash_worker
            .wait_current(std::time::Duration::from_secs(30));
        let rss_after_h = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0) as i64;
        let stats = h_app.hash_worker.stats();
        let (q_us, c_us, e2e_us) = res
            .map(|r| (r.queue_delay_us, r.compute_us, r.e2e_us))
            .unwrap_or((0, 0, 0));
        let flat_cache_b = h_app.session.shadow().flat_cache_bytes();
        println!(
            "pilot_hash_concurrency_bench size=64m edit_us={edit_us} queue_delay_us={q_us} full_hash_ms={:.2} e2e_avail_ms={:.2} ui_event_during_hash_us={ui_event_during_hash_us} flat_cache_b={flat_cache_b} rss_delta_kib={} submitted={} coalesced={} completed={}",
            c_us as f64 / 1000.0,
            e2e_us as f64 / 1000.0,
            rss_after_h - rss_base,
            stats.submitted,
            stats.coalesced,
            stats.completed
        );
    }

    // 6. Multi-document 2x 16 MiB + 5x 16 MiB & 3x 64 MiB churn (live bytes vs glibc arena)
    {
        let mut md = PilotApp::new();
        md.bounds = Rect::new(0, 0, 1280, 800);
        let rss0 = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0) as i64;
        md.load_synthetic_dataset(16 * 1024 * 1024, 256, "MD-A.bin");
        let id_a = md.session.doc_id;
        md.load_synthetic_dataset(16 * 1024 * 1024, 256, "MD-B.bin");
        let id_b = md.session.doc_id;
        let _ = md
            .hex_tools
            .inspector_line_for_width(md.session.shadow(), 0x400, 1280);
        md.hex_tools.needle = "DE AD BE EF".to_owned();
        let _ = md.hex_tools.navigate("search", md.session.shadow());
        let _ = md.session.edit_hex_byte(0x400, 0x5A);
        let _ = md.session.undo();
        let out_md = tmp_dir.join("md-b-save.bin");
        let _ = save_shadow_as(md.session.shadow(), None, &out_md, true);
        let _ = fs::remove_file(&out_md);
        let flat_a = md
            .other_docs
            .iter()
            .find(|d| d.doc_id == id_a)
            .map(|d| d.shadow().flat_cache_bytes())
            .unwrap_or(0);
        let flat_b = md.session.shadow().flat_cache_bytes();
        let rss_peak = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0) as i64;
        let pss_peak = read_proc_kib("/proc/self/smaps_rollup", "Pss").unwrap_or(0) as i64;
        let anon_peak = read_proc_kib("/proc/self/status", "RssAnon").unwrap_or(0) as i64;
        md.close_doc_by_id_immediate(id_b);
        md.close_doc_by_id_immediate(id_a);
        let live_after = md.session.shadow().len()
            + md.other_docs
                .iter()
                .map(|d| d.shadow().len())
                .sum::<usize>();
        let rss_post = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0) as i64;
        let pss_post = read_proc_kib("/proc/self/smaps_rollup", "Pss").unwrap_or(0) as i64;
        let anon_post = read_proc_kib("/proc/self/status", "RssAnon").unwrap_or(0) as i64;
        let pdirty_post =
            read_proc_kib("/proc/self/smaps_rollup", "Private_Dirty").unwrap_or(0) as i64;
        println!(
            "pilot_multidoc_16m rss_base_kib={rss0} rss_peak_kib={rss_peak} pss_peak_kib={pss_peak} anon_peak_kib={anon_peak} rss_post_close_kib={rss_post} pss_post_close_kib={pss_post} anon_post_close_kib={anon_post} private_dirty_post_kib={pdirty_post} delta_peak_kib={} delta_post_kib={} live_doc_bytes_after={live_after} hex_source_bytes_after={} other_docs_after={} view_states_after={} hash_busy_after={} flat_cache_a={flat_a} flat_cache_b={flat_b}",
            rss_peak - rss0,
            rss_post - rss0,
            md.hex_source.rom.len(),
            md.other_docs.len(),
            md.doc_view_states.len(),
            md.hash_worker.is_busy()
        );

        let mut peak_16m = Vec::with_capacity(5);
        for cycle in 0..5usize {
            md.load_synthetic_dataset(16 * 1024 * 1024, 64, "CHURN-16M.bin");
            let cid = md.session.doc_id;
            let _ = md.session.edit_hex_byte(0x100 + cycle, 0x33);
            peak_16m.push(read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0));
            md.close_doc_by_id_immediate(cid);
        }
        let post_16m = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0);
        let live_16m = md.session.shadow().len();
        println!(
            "pilot_churn_16m_5x peaks_kib={peak_16m:?} post_rss_kib={post_16m} live_doc_bytes_after={live_16m} other_docs={} view_states={}",
            md.other_docs.len(),
            md.doc_view_states.len()
        );

        let mut peak_64m = Vec::with_capacity(3);
        for cycle in 0..3usize {
            md.load_synthetic_dataset(64 * 1024 * 1024, 64, "CHURN-64M.bin");
            let cid = md.session.doc_id;
            let _ = md.session.edit_hex_byte(0x200 + cycle, 0x44);
            peak_64m.push(read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0));
            md.close_doc_by_id_immediate(cid);
        }
        let post_64m = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0);
        let live_64m = md.session.shadow().len();
        println!(
            "pilot_churn_64m_3x peaks_kib={peak_64m:?} post_rss_kib={post_64m} live_doc_bytes_after={live_64m} other_docs={} view_states={}",
            md.other_docs.len(),
            md.doc_view_states.len()
        );
    }

    // 7. Sustained interaction benchmarks (n=50, P50/P95/P99)
    {
        let mut s_app = PilotApp::new();
        s_app.bounds = Rect::new(0, 0, 1280, 800);
        fn run_pct(
            name: &str,
            app: &mut PilotApp,
            ui: &mut Ui,
            text: &mut TextEngine,
            mut step_fn: impl FnMut(usize, &mut PilotApp, &mut Ui, &mut TextEngine),
        ) {
            const N: usize = 50;
            let mut samples = Vec::with_capacity(N);
            for i in 0..N {
                let t = Instant::now();
                step_fn(i, app, ui, text);
                samples.push(t.elapsed().as_micros());
            }
            samples.sort_unstable();
            println!(
                "pilot_sustained_bench op={name} n={N} p50_us={} p95_us={} p99_us={} max_us={}",
                samples[25], samples[47], samples[49], samples[49]
            );
        }
        s_app.set_mode(crate::app::WorkspaceMode::SplitWave);
        run_pct(
            "split_wave_pan_zoom",
            &mut s_app,
            &mut ui,
            text,
            |i, a, u, t| {
                a.waveform.offset = (i * 64) % 4096;
                a.set_measured_view(u, t);
                let _ = render_scene(u, t, a.active_theme(), a.bounds);
            },
        );
        s_app.set_mode(crate::app::WorkspaceMode::Split3D);
        run_pct(
            "split_3d_orbit_pan",
            &mut s_app,
            &mut ui,
            text,
            |i, a, u, t| {
                a.surface_3d.yaw = (i as f64) * 5.0;
                a.surface_3d.pitch = 25.0 + (i as f64) * 0.8;
                a.set_measured_view(u, t);
                let _ = render_scene(u, t, a.active_theme(), a.bounds);
            },
        );
        s_app.set_mode(crate::app::WorkspaceMode::Table2D);
        run_pct("heatmap_scroll", &mut s_app, &mut ui, text, |i, a, u, t| {
            a.explorer_scroll_px = (i as i32) * 24;
            a.set_measured_view(u, t);
            let _ = render_scene(u, t, a.active_theme(), a.bounds);
        });
        run_pct(
            "window_resize_sweep",
            &mut s_app,
            &mut ui,
            text,
            |i, a, u, t| {
                let w = 960 + ((i % 5) as i32) * 96;
                let h = 640 + ((i % 4) as i32) * 50;
                a.bounds = Rect::new(0, 0, w, h);
                a.set_measured_view(u, t);
                let _ = render_scene(u, t, a.active_theme(), a.bounds);
            },
        );
        s_app.bounds = Rect::new(0, 0, 1280, 800);
        s_app.active_modal = Some(ModalKind::Telemetry);
        run_pct(
            "telemetry_sim_poll_only",
            &mut s_app,
            &mut ui,
            text,
            |_i, a, _u, _t| {
                a.parity.hw_sim.poll();
            },
        );
        run_pct(
            "telemetry_sim_render_20hz",
            &mut s_app,
            &mut ui,
            text,
            |_i, a, u, t| {
                a.parity.hw_sim.poll();
                a.set_measured_view(u, t);
                let _ = render_scene(u, t, a.active_theme(), a.bounds);
            },
        );
    }

    let _ = fs::remove_dir_all(&tmp_dir);
    Ok(())
}

/// Dumps 14 deterministic Phase 6B-2 file-workflow visual review PPMs + `interaction-trace.txt`.
pub(crate) fn dump_file_review_ppm(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut text = build_text_engine()?;
    let mut trace = Vec::<String>::new();

    let stage_dir =
        std::env::temp_dir().join(format!("kivituner-6b2-review-files-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir)?;
    let (rom_1m, xdf_512) = build_synthetic_xdf_with_categories(1024 * 1024, 512);
    let bin_file = stage_dir.join("sample-ecu-1mib.bin");
    let xdf_file = stage_dir.join("sample-defs-512.xdf");
    fs::write(&bin_file, &rom_1m)?;
    fs::write(&xdf_file, xdf_512.as_bytes())?;

    let base = |dark: bool| -> PilotApp {
        let mut a = PilotApp::new();
        a.dark_mode = dark;
        a.bounds = Rect::new(0, 0, 1280, 800);
        a.explorer_open = true;
        a.right_dock = RightDock::Inspector;
        a.file_browser_dir = stage_dir.clone();
        a.refresh_browser_dir();
        a
    };

    // 01 & 02: Smart Open modal (dark & light)
    {
        let mut a = base(true);
        a.record_recent_file(bin_file.clone());
        a.record_recent_file(xdf_file.clone());
        a.file_path_input = bin_file.display().to_string();
        a.active_modal = Some(ModalKind::SmartOpen);
        capture(dir, "01-smart-open-dark.ppm", &a, &mut text, 1.0)?;
        a.dark_mode = false;
        capture(dir, "02-smart-open-light.ppm", &a, &mut text, 1.0)?;
        trace.push("01/02 smart open dark & light with native dropzone, browser, recents, synthetic presets".to_owned());
    }

    // 03: Smart Open with invalid file error banner
    {
        let mut a = base(true);
        a.file_path_input = "missing-fixture/nonexistent-rom.bin".to_owned();
        a.file_feedback = Some(EditFeedback::err(
            "File not found: missing-fixture/nonexistent-rom.bin",
        ));
        a.active_modal = Some(ModalKind::SmartOpen);
        capture(dir, "03-smart-open-error-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("03 smart open error banner".to_owned());
    }

    // 04: Smart Open cancelled loading state
    {
        let mut a = base(true);
        a.file_feedback = Some(EditFeedback::ok(
            "Loading cancelled (active document preserved)",
        ));
        a.active_modal = Some(ModalKind::SmartOpen);
        capture(dir, "04-smart-open-cancelled-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("04 smart open cancelled banner".to_owned());
    }

    // 05: Loaded 4 MiB / 1024-map synthetic dataset (virtualized Explorer)
    {
        let mut a = base(true);
        a.load_synthetic_dataset(4 * 1024 * 1024, 1024, "SYNTH-4MiB.bin");
        a.open_view(PilotTab::Maps);
        capture(dir, "05-large-4mib-explorer-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(format!(
            "05 4MiB loaded: defs={} rom_bytes={}",
            a.session.defs.len(),
            a.session.shadow().len()
        ));
    }

    // 06: Virtualized Explorer scrolled to later page
    {
        let mut a = base(true);
        a.load_synthetic_dataset(4 * 1024 * 1024, 1024, "SYNTH-4MiB.bin");
        a.explorer_scroll_px = 140 * i32::from(crate::app::EXPLORER_ROW_HEIGHT);
        a.open_view(PilotTab::Maps);
        capture(dir, "06-explorer-paged-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("06 explorer paged scroll=140".to_owned());
    }

    // 07: Indexed search query results across 1,024 maps
    {
        let mut a = base(true);
        a.load_synthetic_dataset(4 * 1024 * 1024, 1024, "SYNTH-4MiB.bin");
        a.find_map = "Fuel Map 0".to_owned();
        a.open_view(PilotTab::Maps);
        capture(dir, "07-indexed-search-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("07 indexed search query='Fuel Map 0'".to_owned());
    }

    // 08: Large ROM Hex View at offset 0x100000
    {
        let mut a = base(true);
        a.load_synthetic_dataset(4 * 1024 * 1024, 1024, "SYNTH-4MiB.bin");
        a.jump_hex(0x10_0000);
        capture(dir, "08-large-hex-1m-offset-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("08 4MiB hex view at 0x100000".to_owned());
    }

    // 09: Large ROM Waveform View
    {
        let mut a = base(true);
        a.load_synthetic_dataset(4 * 1024 * 1024, 1024, "SYNTH-4MiB.bin");
        a.jump_wave(0x00_0400);
        capture(dir, "09-large-waveform-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("09 4MiB waveform view".to_owned());
    }

    // 10: Multi-ROM tab strip (two open documents, active edited)
    {
        let mut a = base(true);
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 0, "18.50", DisplayMode::Eng);
        a.load_synthetic_dataset(1024 * 1024, 512, "SYNTH-1MiB.bin");
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 0, "45.00", DisplayMode::Eng);
        a.sync_sources();
        a.refresh_edit_inputs();
        a.open_view(PilotTab::Maps);
        capture(dir, "10-multi-rom-tabs-dirty-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(format!(
            "10 multi-rom tabs: open={} active_cow={}B",
            a.open_doc_summaries().len(),
            a.session.unique_shadow_bytes()
        ));
    }

    // 11 & 12: Offline Save As dialog (dark & light)
    {
        let mut a = base(true);
        a.load_synthetic_dataset(1024 * 1024, 512, "SYNTH-1MiB.bin");
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 0, "45.00", DisplayMode::Eng);
        a.save_path_input = stage_dir.join("sample-out.bin").display().to_string();
        a.active_modal = Some(ModalKind::ExportChecksum);
        capture(dir, "11-save-as-pending-dark.ppm", &a, &mut text, 1.0)?;
        a.session.ensure_checksums();
        a.dark_mode = false;
        capture(dir, "12-save-as-verified-light.ppm", &a, &mut text, 1.0)?;
        trace.push("11/12 save as pending CRC (dark) & verified CRC (light)".to_owned());
    }

    // 13: Save As source overwrite blocked banner
    {
        let mut a = base(true);
        let id = a.next_doc_id();
        let (loaded, canon) = load_bin_from_path(
            &bin_file,
            &AtomicBool::new(false),
            &AtomicU64::new(0),
            &AtomicU64::new(0),
        )
        .map_err(|e| io::Error::other(e.to_string()))?;
        let (defs, rep) =
            parse_xdf_bytes_validated(xdf_512.as_bytes(), &rom_1m).map_err(io::Error::other)?;
        a.open_new_document(DocumentSession::from_loaded_bin(
            "sample-ecu-1mib.bin",
            Some(canon.clone()),
            loaded,
            defs,
            Some(rep),
            id,
        ));
        a.save_path_input = canon.display().to_string();
        a.save_overwrite = true;
        a.execute_save_as();
        a.active_modal = Some(ModalKind::ExportChecksum);
        capture(
            dir,
            "13-save-as-source-blocked-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push("13 save as refused overwriting immutable source ROM".to_owned());
    }

    // 14: Save As success banner (light workspace)
    {
        let mut a = base(false);
        let id = a.next_doc_id();
        let (loaded, canon) = load_bin_from_path(
            &bin_file,
            &AtomicBool::new(false),
            &AtomicU64::new(0),
            &AtomicU64::new(0),
        )
        .map_err(|e| io::Error::other(e.to_string()))?;
        let (defs, rep) =
            parse_xdf_bytes_validated(xdf_512.as_bytes(), &rom_1m).map_err(io::Error::other)?;
        a.open_new_document(DocumentSession::from_loaded_bin(
            "sample-ecu-1mib.bin",
            Some(canon),
            loaded,
            defs,
            Some(rep),
            id,
        ));
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 0, "45.00", DisplayMode::Eng);
        a.save_path_input = stage_dir.join("sample-mod-copy.bin").display().to_string();
        a.save_overwrite = false;
        a.execute_save_as();
        a.active_modal = Some(ModalKind::ExportChecksum);
        capture(dir, "14-save-as-success-light.ppm", &a, &mut text, 1.0)?;
        trace.push("14 save as success offline copy".to_owned());
    }

    let mut f = fs::File::create(dir.join("interaction-trace.txt"))?;
    for line in &trace {
        writeln!(f, "{line}")?;
    }
    f.flush()?;
    let _ = fs::remove_dir_all(&stage_dir);
    Ok(())
}
