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
use crate::xdf_import::parse_xdf_bytes_validated;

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

    // 2. Large-dataset matrix (64 KiB, 1 MiB, 4 MiB, 16 MiB)
    let tmp_dir = std::env::temp_dir().join(format!("kivituner-6b2-bench-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir)?;

    for (label, rom_bytes, map_count) in [
        ("64k", 64 * 1024, 64),
        ("1m", 1024 * 1024, 512),
        ("4m", 4 * 1024 * 1024, 1024),
        ("16m", 16 * 1024 * 1024, 2000),
    ] {
        let (rom_vec, xdf_xml) = build_synthetic_xdf_with_categories(rom_bytes, map_count);
        let bin_path = tmp_dir.join(format!("synth-{label}.bin"));
        fs::write(&bin_path, &rom_vec)?;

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
        let (defs, report) =
            parse_xdf_bytes_validated(xdf_xml.as_bytes(), &rom_vec).map_err(io::Error::other)?;
        let xdf_parse_us = t_xdf.elapsed().as_micros();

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

        let out_path = tmp_dir.join(format!("synth-{label}-out.bin"));
        let t_save = Instant::now();
        let saved_b = save_shadow_as(sess.shadow(), Some(&canon), &out_path, true)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let save_as_us = t_save.elapsed().as_micros();

        let rss_kib = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0);
        println!(
            "pilot_scale_bench size={label} maps={map_count} bin_load_us={bin_load_us} xdf_parse_us={xdf_parse_us} idx_build_us={idx_build_us} query_us={query_us} hits={hits} edit_us={edit_us} undo_us={undo_us} cow_bytes={cow_bytes} save_as_us={save_as_us} saved_b={saved_b} rss_kib={rss_kib}"
        );
        let _ = fs::remove_file(&bin_path);
        let _ = fs::remove_file(&out_path);
    }

    // 3. Virtualized Explorer frame cost on 2,000 maps (4 MiB)
    let (rom4, xml2k) = build_synthetic_xdf_with_categories(4 * 1024 * 1024, 2000);
    let (defs2k, rep2k) =
        parse_xdf_bytes_validated(xml2k.as_bytes(), &rom4).map_err(io::Error::other)?;
    let mut big_app = PilotApp::new();
    big_app.open_new_document(DocumentSession::from_loaded_bin(
        "SYNTH-4MiB-2k.bin",
        None,
        MemoryMap::new(rom4),
        defs2k,
        Some(rep2k),
        10,
    ));
    let t_exp = Instant::now();
    big_app.set_measured_view(&mut ui, text);
    let explorer_2k_layout_us = t_exp.elapsed().as_micros();
    let sem_2k = ui.semantics().count();
    let _ = HashSet::<String>::new();
    println!("pilot_explorer_2k layout_us={explorer_2k_layout_us} sem_nodes={sem_2k}");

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
        a.file_path_input = "/tmp/nonexistent-rom.bin".to_owned();
        a.file_feedback = Some(EditFeedback::err(
            "File not found: /tmp/nonexistent-rom.bin",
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
