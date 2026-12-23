//! Phase 6B-1 editing benchmark and 14-scene visual review package dumper.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

use kivi_core::types::{DType, Endian};
use lutara::{CpuSurface, Rect, TextEngine, Ui};

use crate::app::{
    DiffSourceMode, DisplayMode, Document, ModalKind, PendingDocumentAction, PilotApp, PilotTab,
    RightDock, WorkspaceMode,
};
use crate::build_text_engine;
use crate::qualify::{capture, read_proc_kib};
use crate::views::render_scene;

/// Runs deterministic Phase 6B-1 editing micro- and cross-view benchmarks inside
/// `--headless-bench`, asserting stock ROM immutability afterward.
pub(crate) fn run_editing_bench(
    bounds: Rect,
    text: &mut TextEngine,
    surface: &mut CpuSurface,
) -> io::Result<()> {
    let mut app = PilotApp::new();
    let mut ui = Ui::default();
    let orig_sha = app.fixture.original_sha256.clone();
    let orig_crc = app.fixture.original_crc32;

    // 1. Single edit latency
    let t_single = Instant::now();
    let _ = app
        .session
        .edit_map_cell_text(0, 2, 3, "18.50", DisplayMode::Eng)
        .map_err(|e| io::Error::other(e.to_string()))?;
    let single_edit_us = t_single.elapsed().as_micros();

    // 2. Cross-view sync latency (source CoW sync + layout/scene render on Hex + Maps)
    let t_sync = Instant::now();
    app.sync_sources();
    app.open_view(PilotTab::Hex);
    app.set_measured_view(&mut ui, text);
    let scene_hex = render_scene(&ui, text, app.active_theme(), bounds)?;
    surface.render(&scene_hex);
    app.open_view(PilotTab::Maps);
    app.set_measured_view(&mut ui, text);
    let scene_maps = render_scene(&ui, text, app.active_theme(), bounds)?;
    surface.render(&scene_maps);
    let cross_view_sync_us = t_sync.elapsed().as_micros();

    // 3. Single undo / redo latency
    let t_undo = Instant::now();
    let _ = app
        .session
        .undo()
        .map_err(|e| io::Error::other(e.to_string()))?;
    let undo_us = t_undo.elapsed().as_micros();

    let t_redo = Instant::now();
    let _ = app
        .session
        .redo()
        .map_err(|e| io::Error::other(e.to_string()))?;
    let redo_us = t_redo.elapsed().as_micros();

    // 4. Revert map / revert all latency
    let _ = app
        .session
        .edit_map_cell_text(1, 1, 1, "24.0", DisplayMode::Eng)
        .map_err(|e| io::Error::other(e.to_string()))?;
    let t_rev_map = Instant::now();
    let _ = app
        .session
        .revert_map(0)
        .map_err(|e| io::Error::other(e.to_string()))?;
    let revert_map_us = t_rev_map.elapsed().as_micros();

    let t_rev_all = Instant::now();
    let _ = app
        .session
        .revert_all()
        .map_err(|e| io::Error::other(e.to_string()))?;
    let revert_all_us = t_rev_all.elapsed().as_micros();

    // 5. Repeated 100 edits (median & p95)
    app.session.reset_clean();
    let mut samples_us = Vec::with_capacity(100);
    for i in 0..100usize {
        let r = i % 8;
        let c = (i / 8) % 12;
        let val = format!("{:.2}", 10.0 + (i % 40) as f64 * 0.25);
        let t0 = Instant::now();
        let _ = app
            .session
            .edit_map_cell_text(0, r, c, &val, DisplayMode::Eng)
            .map_err(|e| io::Error::other(e.to_string()))?;
        samples_us.push(t0.elapsed().as_micros());
    }
    samples_us.sort_unstable();
    let repeated_100_edits_median_us = samples_us[50];
    let repeated_100_edits_p95_us = samples_us[95];
    let cow_shadow_bytes = app.session.unique_shadow_bytes();

    // 6. RSS delta over 256 bounded undo entries
    app.session.reset_clean();
    let rss_before = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(0);
    for i in 0..256usize {
        let r = i % 8;
        let c = (i / 8) % 12;
        let val = format!("{:.2}", 11.0 + (i % 60) as f64 * 0.15);
        let _ = app
            .session
            .edit_map_cell_text(0, r, c, &val, DisplayMode::Eng)
            .map_err(|e| io::Error::other(e.to_string()))?;
    }
    let rss_after = read_proc_kib("/proc/self/status", "VmRSS").unwrap_or(rss_before);
    let undo_256_rss_delta_kib = rss_after.saturating_sub(rss_before);

    assert!(
        app.session.verify_original_integrity(&orig_sha, orig_crc),
        "stock ROM integrity violated during editing benchmark"
    );

    println!(
        "pilot_editing_bench single_edit_us={single_edit_us} repeated_100_edits_median_us={repeated_100_edits_median_us} repeated_100_edits_p95_us={repeated_100_edits_p95_us} undo_us={undo_us} redo_us={redo_us} revert_map_us={revert_map_us} revert_all_us={revert_all_us} cow_shadow_bytes={cow_shadow_bytes} cross_view_sync_us={cross_view_sync_us} undo_256_rss_delta_kib={undo_256_rss_delta_kib} undo_depth={} changed_bytes={} orig_integrity_ok=true",
        app.session.undo_status().undo_count,
        app.session.changed_byte_count(),
    );
    crate::qualify_files::run_file_and_scale_bench(bounds, text, surface)?;
    Ok(())
}

/// Dumps all 14 deterministic Phase 6B-1 editing visual review PPMs and
/// `interaction-trace.txt` into `dir`.
pub(crate) fn dump_editing_review_ppm(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut text = build_text_engine()?;
    let mut trace = Vec::<String>::new();

    let make_app = |dark: bool| -> PilotApp {
        let mut a = PilotApp::new();
        a.load_document(Document::Defined);
        a.dark_mode = dark;
        a.bounds = Rect::new(0, 0, 1280, 800);
        a.selected_map = 0;
        a.right_dock = RightDock::Inspector;
        a.explorer_open = true;
        a
    };

    // 01. Matrix before edit (dark)
    {
        let a = make_app(true);
        capture(dir, "01-matrix-before-edit-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(format!(
            "01 clean dark: dirty={} changed_bytes={} crc=0x{:08x}",
            a.session.is_dirty(),
            a.session.changed_byte_count(),
            a.session.shadow_crc32()
        ));
    }

    // 02. Matrix before edit (light)
    {
        let a = make_app(false);
        capture(dir, "02-matrix-before-edit-light.ppm", &a, &mut text, 1.0)?;
        trace.push(format!(
            "02 clean light: dirty={} changed_bytes={}",
            a.session.is_dirty(),
            a.session.changed_byte_count()
        ));
    }

    // 03. Active inline cell edit (dirty input buffer, before apply)
    {
        let mut a = make_app(true);
        a.matrix_focused_cell = (2, 4);
        a.matrix_edit_input = "21.75".to_owned();
        a.matrix_edit_dirty = true;
        a.matrix_feedback = Some(crate::app::EditFeedback::ok("Editing [2,4] (Enter/Apply)"));
        capture(dir, "03-matrix-active-edit-dark.ppm", &a, &mut text, 1.0)?;
        trace.push("03 active edit bar: cell=[2,4] draft=21.75".to_owned());
    }

    // 04. Committed edited cells + amber delta highlight
    {
        let mut a = make_app(true);
        let _ = a
            .session
            .edit_map_cell_text(0, 1, 2, "18.50", DisplayMode::Eng);
        let _ = a
            .session
            .edit_map_cell_text(0, 2, 4, "21.75", DisplayMode::Eng);
        let _ = a
            .session
            .edit_map_cell_text(0, 3, 6, "24.25", DisplayMode::Eng);
        a.matrix_focused_cell = (2, 4);
        a.refresh_edit_inputs();
        a.matrix_feedback = Some(crate::app::EditFeedback::ok("Edit [2,4] (2 B)"));
        a.sync_sources();
        capture(
            dir,
            "04-matrix-committed-delta-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(format!(
            "04 committed: dirty={} changed_bytes={} undo={}",
            a.session.is_dirty(),
            a.session.changed_byte_count(),
            a.session.undo_status().undo_count
        ));
    }

    // 05. Validation error feedback (invalid input rejected atomically)
    {
        let mut a = make_app(true);
        let _ = a
            .session
            .edit_map_cell_text(0, 1, 2, "18.50", DisplayMode::Eng);
        a.matrix_focused_cell = (2, 4);
        a.matrix_edit_input = "999999".to_owned();
        a.matrix_edit_dirty = true;
        let err = a
            .session
            .edit_map_cell_text(0, 2, 4, "999999", DisplayMode::Eng)
            .unwrap_err();
        a.matrix_feedback = Some(crate::app::EditFeedback::err(err.to_string()));
        a.sync_sources();
        capture(
            dir,
            "05-matrix-validation-error-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(format!(
            "05 validation error: err=\"{err}\" changed_bytes={}",
            a.session.changed_byte_count()
        ));
    }

    // 06. Undo / redo state (2 edits, 1 undo -> Undo=1, Redo=1)
    {
        let mut a = make_app(true);
        let _ = a
            .session
            .edit_map_cell_text(0, 1, 2, "18.50", DisplayMode::Eng);
        let _ = a
            .session
            .edit_map_cell_text(0, 2, 4, "21.75", DisplayMode::Eng);
        let _ = a.session.undo();
        a.refresh_edit_inputs();
        a.matrix_feedback = Some(crate::app::EditFeedback::ok("Undo: Edit [2,4]"));
        a.sync_sources();
        capture(dir, "06-matrix-undo-redo-dark.ppm", &a, &mut text, 1.0)?;
        let st = a.session.undo_status();
        trace.push(format!(
            "06 undo/redo: undo={} redo={} changed_bytes={}",
            st.undo_count,
            st.redo_count,
            a.session.changed_byte_count()
        ));
    }

    // 07. Hex view synced with matrix edit at 0x0400
    {
        let mut a = make_app(true);
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 0, "19.50", DisplayMode::Eng);
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 1, "20.25", DisplayMode::Eng);
        a.sync_sources();
        a.jump_hex(0x0400);
        a.refresh_edit_inputs();
        a.hex_feedback = Some(crate::app::EditFeedback::ok(
            "Synced from Main Fuel Injection",
        ));
        capture(
            dir,
            "07-hex-synced-matrix-edit-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(format!(
            "07 hex synced: addr=0x{:04X} changed_bytes={}",
            a.hex_tools.address,
            a.session.changed_byte_count()
        ));
    }

    // 08. Hex word edit reflected back in Matrix
    {
        let mut a = make_app(true);
        let _ = a
            .session
            .edit_hex_word_text(0x0404, "0280", DType::U16, Endian::Big, false);
        a.sync_sources();
        a.open_view(PilotTab::Maps);
        a.matrix_focused_cell = (0, 2);
        a.refresh_edit_inputs();
        a.matrix_feedback = Some(crate::app::EditFeedback::ok("Updated via Hex 0x0404"));
        capture(dir, "08-matrix-from-hex-edit-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(format!(
            "08 matrix from hex: cell=[0,2] changed_bytes={}",
            a.session.changed_byte_count()
        ));
    }

    // 09. Waveform view synced with shadow edits
    {
        let mut a = make_app(true);
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 0, "25.00", DisplayMode::Eng);
        let _ = a
            .session
            .edit_map_cell_text(1, 2, 2, "32.00", DisplayMode::Eng);
        a.sync_sources();
        a.jump_wave(0x0400);
        capture(dir, "09-waveform-synced-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(format!(
            "09 waveform synced: clusters={}",
            a.session.diff_clusters().len()
        ));
    }

    // 10. Split 3D surface synced with edited matrix
    {
        let mut a = make_app(true);
        let _ = a
            .session
            .edit_map_cell_text(0, 2, 4, "28.00", DisplayMode::Eng);
        let _ = a
            .session
            .edit_map_cell_text(0, 3, 5, "29.50", DisplayMode::Eng);
        let _ = a
            .session
            .edit_map_cell_text(0, 4, 6, "30.00", DisplayMode::Eng);
        a.sync_sources();
        a.workspace_mode = WorkspaceMode::Split3D;
        a.surface_3d.orbit(42.0, 26.0);
        a.surface_3d.selected_cell = Some((3, 5));
        capture(dir, "10-split-3d-synced-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(format!(
            "10 split 3d: selected={:?} changed_bytes={}",
            a.surface_3d.selected_cell,
            a.session.changed_byte_count()
        ));
    }

    // 11. Inspector + change ledger + DIRTY checksum (light theme)
    {
        let mut a = make_app(false);
        let _ = a
            .session
            .edit_map_cell_text(0, 1, 1, "17.50", DisplayMode::Eng);
        let _ = a
            .session
            .edit_map_cell_text(1, 0, 3, "22.50", DisplayMode::Eng);
        a.sync_sources();
        a.right_dock = RightDock::Inspector;
        capture(
            dir,
            "11-inspector-dirty-ledger-light.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(format!(
            "11 inspector dirty light: cow_bytes={} ranges={}",
            a.session.unique_shadow_bytes(),
            a.session.changed_ranges().len()
        ));
    }

    // 12. BIN Diff modal (Session Edits mode vs Donor Fixture)
    {
        let mut a = make_app(true);
        let _ = a
            .session
            .edit_map_cell_text(0, 1, 2, "19.00", DisplayMode::Eng);
        let _ = a
            .session
            .edit_map_cell_text(1, 2, 3, "27.00", DisplayMode::Eng);
        a.sync_sources();
        a.diff_source = DiffSourceMode::SessionShadow;
        a.active_modal = Some(ModalKind::BinDiff);
        capture(
            dir,
            "12-bindiff-session-vs-donor-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(format!(
            "12 bindiff session: clusters={} donor_clusters={}",
            a.session.diff_clusters().len(),
            a.fixture.diff_clusters.len()
        ));
    }

    // 13. Unsaved Changes dialog on close_rom
    {
        let mut a = make_app(true);
        let _ = a
            .session
            .edit_map_cell_text(0, 0, 0, "18.00", DisplayMode::Eng);
        a.sync_sources();
        a.pending_discard = Some(PendingDocumentAction::LoadDocument(Document::Empty));
        a.active_modal = Some(ModalKind::UnsavedChanges);
        capture(
            dir,
            "13-unsaved-changes-dialog-dark.ppm",
            &a,
            &mut text,
            1.0,
        )?;
        trace.push(format!(
            "13 unsaved changes modal: dirty={} changed_bytes={}",
            a.session.is_dirty(),
            a.session.changed_byte_count()
        ));
    }

    // 14. Scalar / 16-bit flag bitmask edit (dark)
    {
        let mut a = make_app(true);
        a.selected_map = 6; // Launch Control Bitmask (16-bit Flag)
        let _ = a.session.toggle_flag_bit(6, 2);
        let _ = a.session.toggle_flag_bit(6, 5);
        a.sync_sources();
        a.refresh_edit_inputs();
        a.scalar_feedback = Some(crate::app::EditFeedback::ok("Toggled bit 5 (2 B)"));
        capture(dir, "14-scalar-bitmask-edit-dark.ppm", &a, &mut text, 1.0)?;
        trace.push(format!(
            "14 bitmask edit: map=6 changed_bytes={} orig_sha={}",
            a.session.changed_byte_count(),
            &a.session.original_sha256()[..12]
        ));
    }

    let mut f = fs::File::create(dir.join("interaction-trace.txt"))?;
    for line in &trace {
        writeln!(f, "{line}")?;
    }
    f.flush()?;
    Ok(())
}
