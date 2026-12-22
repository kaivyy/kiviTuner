use std::io;

use lutara::prelude::*;
use lutara::{DataGrid, HexPane, HexSelection, HexStyle, HexView, Scene, TextEngine, Theme};

use crate::app::{PilotApp, PilotTab};
use crate::fixture::{short_sha, ROM_LEN};

pub fn content(app: &PilotApp, width: u16, height: u16) -> Column {
    let theme = app.active_theme();
    let body = match app.active_tab {
        PilotTab::Overview => overview(app),
        PilotTab::Config => definitions(app),
        PilotTab::Maps => {
            let mut grid = DataGrid::new("maps", "Calibration map cells", app.grid_source.clone())
                .height(height)
                .row_height(22)
                .header_height(26)
                .frozen(0, 1);
            if let Some(state) = &app.grid_state {
                grid = grid
                    .scroll(state.scroll.0, state.scroll.1)
                    .selection(state.focused_cell, state.selection.clone());
            }
            Column::nested("map_table").data_grid(grid)
        }
        PilotTab::Hex => {
            let show_ascii = width >= 620;
            let mut hex = HexView::new("rom_hex", "ROM Hex Inspector", app.hex_source.clone())
                .height(height)
                .row_height(20)
                .bytes_per_row(16)
                .scroll_row(0x40)
                .caret(0x0400)
                .editable(false)
                .style(HexStyle::new().compact())
                .show_ascii(show_ascii);
            if let Some(state) = app.hex_state {
                hex = hex
                    .scroll_row(state.visible_range.0 / 16)
                    .caret(state.caret_offset)
                    .pane(if show_ascii { state.pane } else { HexPane::Hex });
                if let Some((lo, hi)) = state.selection {
                    let selection = if state.caret_offset == lo {
                        HexSelection::range(hi, lo)
                    } else {
                        HexSelection::range(lo, hi)
                    };
                    hex = hex.selection(selection);
                }
            }
            Column::nested("hex_table").hex_view(hex)
        }
        PilotTab::Telemetry => telemetry(app, width, height),
        PilotTab::Safety => details(
            "session_safety",
            [
                (
                    "safe_source",
                    "Source",
                    "Deterministic sample ROM and emulator replay",
                ),
                (
                    "safe_connection",
                    "Connection",
                    "Offline · no device transport",
                ),
                ("safe_access", "Access", "Read-only"),
                (
                    "safe_programming",
                    "Programming",
                    "Calibration writes and flashing unavailable",
                ),
            ],
        ),
    };
    Column::nested("workspace_content")
        .spacing(8, 6)
        .label(Label::themed("page_title", app.active_tab.title()).tone(LabelTone::Subheading))
        .separator(Separator::new("content_divider"))
        .card(crate::theme::panel(
            "Workspace",
            body,
            theme.colors.surface,
            0,
        ))
}

pub fn details<const N: usize>(
    scope: &'static str,
    fields: [(&'static str, &str, &str); N],
) -> Column {
    fields.into_iter().fold(
        Column::nested(scope).spacing(8, 4),
        |column, (key, label, value)| column.row(KeyValue::new(key, label, value).view()),
    )
}

fn overview(app: &PilotApp) -> Column {
    let f = &app.fixture;
    let size = format!("{} KiB", ROM_LEN / 1024);
    let cells = format!("{} definitions / {} cells", f.defs.len(), f.entries.len());
    let changes = format!("{} fixture bytes differ", f.modified_byte_count);
    let replay = format!("{} addresses sampled", f.telemetry.replay_hits);
    let crc = format!("0x{:08X} / 0x{:08X}", f.original_crc32, f.modified_crc32);
    let sum = format!("0x{:02X} / 0x{:02X}", f.original_mod256, f.modified_mod256);
    details(
        "rom_project",
        [
            ("project_document", "Document", "Synthetic sample ROM"),
            ("project_size", "Image size", &size),
            ("project_coverage", "Definition coverage", &cells),
            (
                "project_sha",
                "Original SHA-256",
                &short_sha(&f.original_sha256),
            ),
            ("project_crc", "CRC32 · stock / comparison", &crc),
            ("project_sum", "Byte sum · stock / comparison", &sum),
            (
                "project_cmp_sha",
                "Comparison SHA-256",
                &short_sha(&f.modified_sha256),
            ),
            ("project_changes", "Change ledger", &changes),
            ("project_replay", "Telemetry replay", &replay),
        ],
    )
}

fn definitions(app: &PilotApp) -> Column {
    app.fixture.defs.iter().enumerate().fold(
        Column::nested("definitions").spacing(8, 4),
        |column, (index, def)| {
            column.row(
                KeyValue::new(
                    "definition",
                    format!("{} ({})", def.name, def.category),
                    format!(
                        "0x{:04X} · {} × {} · {:?}",
                        def.address, def.rows, def.cols, def.dtype
                    ),
                )
                .view()
                .keyed(index as u64 + 1),
            )
        },
    )
}

fn telemetry(app: &PilotApp, width: u16, height: u16) -> Column {
    let t = &app.fixture.telemetry;
    let chart_height = height.saturating_sub(8) / 2;
    let theme = app.active_theme();
    let line = LineChart::new(
        "emul_trace",
        format!("Replay channels · {}", t.active_bank_label),
    )
    .categories(&t.timestamps)
    .series(ChartSeries::new(
        "Fuel (ms)",
        t.fuel_series.clone(),
        theme.colors.accent,
    ))
    .series(ChartSeries::new(
        "Boost (scaled)",
        t.boost_series.clone(),
        theme.colors.success,
    ))
    .series(ChartSeries::new(
        "Ignition (deg)",
        t.ign_series.clone(),
        theme.colors.warning,
    ))
    .smooth(true)
    .stroke_width(2.2)
    .unit("u")
    .size(width, chart_height)
    .view();

    let heat = HeatmapChart::new(
        "afterglow_map",
        "Boost target · replay cell activity @ 3.3 s",
    )
    .rows(&t.afterglow_rows)
    .cols(&t.afterglow_cols)
    .values(t.afterglow_matrix.clone())
    .color_scale(&[
        Color::rgb(24, 30, 44),
        Color::rgb(14, 116, 144),
        Color::rgb(52, 211, 153),
        Color::rgb(251, 191, 36),
    ])
    .cell_radius(4)
    .cell_gap(3)
    .size(width, chart_height)
    .view();

    Column::nested("telemetry_col")
        .spacing(0, 8)
        .custom(line)
        .custom(heat)
}

pub fn render_scene(
    ui: &Ui,
    text: &mut TextEngine,
    theme: Theme,
    bounds: Rect,
) -> io::Result<Scene> {
    let mut scene = Scene::default();
    scene.rect(bounds, bounds, theme.colors.background);
    text.append_ui(&mut scene, ui)?;
    Ok(scene)
}
