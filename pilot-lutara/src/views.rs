use std::io;

use lutara::prelude::*;
use lutara::{Scene, TextEngine, TextStyle, Theme};

use crate::app::{PilotApp, PilotTab};
use crate::fixture::{short_sha, ROM_LEN};

pub fn content(app: &PilotApp, width: u16, height: u16) -> Column {
    let theme = app.active_theme();
    let body = match app.active_tab {
        PilotTab::Overview if !app.document.has_rom() => Column::nested("empty_workspace")
            .height(height)
            .align(Align::Center)
            .justify(Justify::Center)
            .spacing(12, 7)
            .label(
                Label::themed("empty_title", "No ROM opened")
                    .tone(LabelTone::Subheading)
                    .align(lutara::TextAlign::Center),
            )
            .label(
                Label::themed(
                    "empty_note",
                    "Inspect calibration and ROM bytes using the sample.",
                )
                .tone(LabelTone::Muted)
                .align(lutara::TextAlign::Center),
            )
            .row(
                Row::toolbar("empty_actions", "Synthetic document")
                    .justify(Justify::Center)
                    .button(Button::themed(
                        "load_sample",
                        "Open sample ROM + definitions",
                    ))
                    .width(Width::Content)
                    .button(crate::theme::tool("load_rom", "ROM only"))
                    .width(Width::Fixed(90)),
            ),
        PilotTab::Overview => overview(app),
        PilotTab::Config if !app.document.has_defs() => Column::nested("no_definitions")
            .spacing(12, 4)
            .label(Label::themed(
                "no_definition_data",
                "No definitions loaded for this ROM",
            )),
        PilotTab::Config => definitions(app),
        PilotTab::Maps => crate::matrix::view(app, width, height),
        PilotTab::Hex => crate::hex_tools::view(app, width, height),
        PilotTab::Waveform => crate::waveform::view(app, width, height),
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
        .spacing(i32::from(crate::theme::WORKSPACE_INSET), 6)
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
    let cells = if app.document.has_defs() {
        format!("{} definitions / {} cells", f.defs.len(), f.entries.len())
    } else {
        "No definitions loaded".to_owned()
    };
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
        theme.colors.surface_elevated,
        theme.colors.accent,
        theme.colors.success,
        theme.colors.warning,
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
    if let Some(frame) = ui.semantics().find(|node| node.id.key() == "cursor_info") {
        if let Some(hex) = ui.semantics().find_map(|node| node.hex) {
            let selection = hex.selection.map_or_else(
                || "No range selected".into(),
                |(lo, hi)| format!("Selection 0x{lo:04X}–0x{hi:04X}  ·  {} bytes", hi - lo + 1),
            );
            text.append_text(
                &mut scene,
                &format!("Cursor 0x{:04X}  ·  {selection}", hex.caret_offset),
                TextStyle::new(11, theme.colors.muted),
                frame.layout_bounds,
                frame.bounds,
            )?;
        }
    }
    Ok(scene)
}
