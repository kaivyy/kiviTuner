use std::io;

use lutara::prelude::*;
use lutara::{Image, Scene, TextEngine, Theme};

use crate::app::{PilotApp, PilotTab, WorkspaceMode};
use crate::fixture::short_sha;
use crate::icons;
use crate::theme::{
    action_btn, badge_chip, bordered_card, mono, sans, sans_bold, KiviTokens, WORKSPACE_INSET,
};

pub fn content(app: &PilotApp, width: u16, height: u16) -> Column {
    let k = app.tokens();
    let inner_w = width.saturating_sub(u16::from(WORKSPACE_INSET) * 2);
    let inner_h = height.saturating_sub(u16::from(WORKSPACE_INSET) * 2);

    let body = match app.active_tab {
        PilotTab::Overview if !app.document.has_rom() => empty_workspace(app, inner_h, k),
        PilotTab::Overview => overview(app, k),
        PilotTab::Config if !app.document.has_defs() => bordered_card(
            "No definitions",
            Column::nested("no_definitions")
                .spacing(12, 6)
                .label(
                    Label::themed("no_definition_data", "No definitions loaded for this ROM")
                        .text_style(sans_bold(12, k.ink)),
                )
                .label(
                    Label::themed(
                        "no_def_hint",
                        "Open the sample ROM with definitions to inspect scaling, axes, and calibration tables.",
                    )
                    .text_style(sans(11, k.muted)),
                ),
            k.surface,
            k.border,
            12,
            8,
        )
        .into_body(),
        PilotTab::Config => definitions(app, k),
        PilotTab::Maps if !app.document.has_defs() => empty_workspace(app, inner_h, k),
        PilotTab::Maps => match app.workspace_mode {
            WorkspaceMode::Full3D => crate::surface3d::view(app, inner_w, inner_h),
            WorkspaceMode::Split3D => {
                if inner_w >= 760 {
                    let avail = inner_w.saturating_sub(6);
                    let left_w = ((f32::from(avail) * app.split_3d_ratio).round() as u16)
                        .clamp(280, avail.saturating_sub(260));
                    let right_w = avail.saturating_sub(left_w);
                    let handle = Custom::new("split_3d_handle", "Resize 2D and 3D split")
                        .size(6, inner_h)
                        .focusable(false)
                        .cursor(lutara::CursorIcon::EwResize)
                        .paint(move |ctx| {
                            let [l, t, r, b] = ctx.bounds.edges();
                            let cx = l + (r - l) / 2;
                            ctx.scene.rect(Rect::new(cx, t + 12, 1, (b - t - 24).max(1)), ctx.clip, k.border);
                            let grip = Rect::new(cx - 1, t + (b - t) / 2 - 14, 3, 28);
                            ctx.scene.rounded_rect(grip, ctx.clip, 1, k.border_strong);
                            Ok(())
                        });
                    Column::nested("split_3d_wrap").spacing(0, 0).row(
                        Row::new("split_3d_row")
                            .height(inner_h)
                            .align(Align::Stretch)
                            .spacing(0, 0)
                            .column(crate::matrix::view(app, left_w, inner_h))
                            .width(Width::Fixed(left_w))
                            .custom(handle)
                            .width(Width::Fixed(6))
                            .column(crate::surface3d::view(app, right_w, inner_h))
                            .width(Width::Fixed(right_w)),
                    )
                } else {
                    let half_h = inner_h.saturating_sub(8) / 2;
                    Column::nested("split_3d_col")
                        .spacing(0, 8)
                        .column(crate::matrix::view(app, inner_w, half_h))
                        .column(crate::surface3d::view(app, inner_w, half_h))
                }
            }
            WorkspaceMode::SplitWave => {
                let avail = inner_h.saturating_sub(6);
                let top_h = ((f32::from(avail) * app.split_wave_ratio).round() as u16)
                    .clamp(160, avail.saturating_sub(140));
                let bot_h = avail.saturating_sub(top_h);
                let handle = Custom::new("split_wave_handle", "Resize 2D and waveform split")
                    .size(inner_w, 6)
                    .focusable(false)
                    .cursor(lutara::CursorIcon::NsResize)
                    .paint(move |ctx| {
                        let [l, t, r, b] = ctx.bounds.edges();
                        let cy = t + (b - t) / 2;
                        ctx.scene.rect(Rect::new(l + 12, cy, (r - l - 24).max(1), 1), ctx.clip, k.border);
                        let grip = Rect::new(l + (r - l) / 2 - 14, cy - 1, 28, 3);
                        ctx.scene.rounded_rect(grip, ctx.clip, 1, k.border_strong);
                        Ok(())
                    });
                Column::nested("split_wave_col")
                    .height(inner_h)
                    .spacing(0, 0)
                    .column(crate::matrix::view(app, inner_w, top_h))
                    .custom(handle)
                    .column(crate::waveform::view(app, inner_w, bot_h))
            }
            _ => crate::matrix::view(app, inner_w, inner_h),
        },
        PilotTab::Hex => crate::hex_tools::view(app, inner_w, inner_h),
        PilotTab::Waveform => crate::waveform::view(app, inner_w, inner_h),
        PilotTab::MemoryMap => crate::memory_map::view(app, inner_w, inner_h),
        PilotTab::Telemetry => telemetry(app, inner_w, inner_h, k),
        PilotTab::Safety => safety_scope(k),
    };

    Column::nested("workspace_content")
        .spacing(i32::from(WORKSPACE_INSET), 6)
        .column(body)
}

pub fn split_pane(app: &PilotApp, tab: PilotTab, width: u16, height: u16) -> Column {
    let k = app.tokens();
    let iw = width.saturating_sub(12);
    let ih = height.saturating_sub(36);
    match tab {
        PilotTab::Hex => crate::hex_tools::view(app, iw, ih),
        PilotTab::Waveform => crate::waveform::view(app, iw, ih),
        PilotTab::MemoryMap => crate::memory_map::view(app, iw, ih),
        PilotTab::Maps if app.document.has_defs() => crate::matrix::view(app, iw, ih),
        PilotTab::Telemetry => telemetry(app, iw, ih, k),
        PilotTab::Safety => safety_scope(k),
        _ => overview(app, k),
    }
}

trait IntoColumn {
    fn into_body(self) -> Column;
}

impl IntoColumn for lutara::Card {
    fn into_body(self) -> Column {
        Column::nested("card_wrap").card(self)
    }
}

fn empty_workspace(app: &PilotApp, height: u16, k: KiviTokens) -> Column {
    let dropzone = bordered_card(
        "Empty workspace",
        Column::nested("empty_workspace")
            .align(Align::Center)
            .justify(Justify::Center)
            .spacing(24, 10)
            .row(
                Row::new("ew_logo_row")
                    .justify(Justify::Center)
                    .image(Image::new("ew_logo", "kiviTuner", app.logo_32.clone()))
                    .width(Width::Fixed(32)),
            )
            .label(
                Label::themed("empty_title", "kiviTuner Calibration Studio")
                    .text_style(sans_bold(18, k.ink))
                    .align(lutara::TextAlign::Center),
            )
            .label(
                Label::themed(
                    "empty_note",
                    "Inspect deterministic 64 KiB ROM bytes, entropy segments, calibration tables, 3D surfaces, and replay telemetry offline.",
                )
                .text_style(sans(12, k.muted))
                .align(lutara::TextAlign::Center),
            )
            .row(
                Row::new("empty_actions")
                    .justify(Justify::Center)
                    .spacing(0, 8)
                    .button(action_btn(
                        "load_sample",
                        "Open sample ROM + definitions",
                        true,
                        false,
                        k,
                    ))
                    .width(Width::Content)
                    .button(action_btn("load_rom", "ROM only", false, false, k))
                    .width(Width::Content)
                    .button(action_btn("smart_open", "Smart Open", false, false, k))
                    .width(Width::Content),
            )
            .row(
                Row::new("empty_badges")
                    .justify(Justify::Center)
                    .spacing(0, 6)
                    .card(badge_chip("eb1", "Offline pilot", k.ok_tint, k.ok))
                    .width(Width::Content)
                    .card(badge_chip("eb2", "Offline fixture", k.accent_tint, k.accent))
                    .width(Width::Content)
                    .card(badge_chip("eb3", "Lutara 0.1.0-dev.8", k.elevated, k.muted))
                    .width(Width::Content),
            ),
        k.surface,
        k.border,
        24,
        10,
    );

    Column::nested("empty_center")
        .height(height)
        .align(Align::Center)
        .justify(Justify::Center)
        .spacing(20, 0)
        .card(dropzone)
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

fn overview(app: &PilotApp, k: KiviTokens) -> Column {
    let f = &app.fixture;
    let s = &app.session;
    let rom_len = s.original().len();
    let size = if app.document.has_rom() {
        format!("{} KiB ({rom_len} bytes)", rom_len / 1024)
    } else {
        "No ROM loaded".to_owned()
    };
    let cells = if app.document.has_defs() {
        format!(
            "{} definitions / {} indexed maps",
            s.defs.len(),
            s.def_index.len()
        )
    } else {
        "No definitions loaded".to_owned()
    };
    let changes = format!(
        "{} session edited bytes ({} clusters)",
        s.changed_byte_count(),
        s.diff_clusters().len()
    );
    let replay = format!("{} addresses sampled", f.telemetry.replay_hits);
    let shdw_crc_disp = match s.shadow_crc32_verified() {
        Some(c) => format!("0x{c:08X}"),
        None => "PENDING".to_owned(),
    };
    let shdw_sha_disp = match s.shadow_sha256_verified() {
        Some(sha) => short_sha(sha),
        None => "PENDING (Verify)".to_owned(),
    };
    let crc = format!("0x{:08X} / {shdw_crc_disp}", s.original_crc32());
    let sum = format!(
        "0x{:02X} / 0x{:02X}",
        s.original_mod256(),
        s.shadow_mod256()
    );

    Column::nested("overview_wrap")
        .spacing(0, 8)
        .row(
            Row::new("ov_hdr")
                .align(Align::Center)
                .spacing(0, 6)
                .icon(Icon::from_source("ov_i", "Project", icons::hard_drive(15)).color(k.accent))
                .width(Width::Fixed(18))
                .label(
                    Label::themed("page_title", app.active_tab.title())
                        .text_style(sans_bold(14, k.ink)),
                )
                .width(Width::flex(1))
                .card(badge_chip(
                    "ov_ro",
                    if s.is_dirty() {
                        "OFFLINE · DIRTY"
                    } else {
                        "OFFLINE EDIT"
                    },
                    if s.is_dirty() {
                        k.warn_tint
                    } else {
                        k.accent_tint
                    },
                    if s.is_dirty() { k.warn } else { k.accent },
                ))
                .width(Width::Content),
        )
        .card(bordered_card(
            "ROM Project Summary",
            details(
                "rom_project",
                [
                    ("project_document", "Document", "Synthetic sample ROM"),
                    ("project_size", "Image size", &size),
                    ("project_coverage", "Definition coverage", &cells),
                    (
                        "project_sha",
                        "Original SHA-256",
                        &short_sha(s.original_sha256()),
                    ),
                    ("project_crc", "CRC32 (stock / shadow)", &crc),
                    ("project_sum", "Byte sum (stock / shadow)", &sum),
                    ("project_cmp_sha", "Shadow SHA-256", &shdw_sha_disp),
                    ("project_changes", "Session edits", &changes),
                    ("project_replay", "Telemetry replay", &replay),
                ],
            ),
            k.surface,
            k.border,
            10,
            8,
        ))
}

fn definitions(app: &PilotApp, k: KiviTokens) -> Column {
    let mut rows = Column::nested("definitions").spacing(6, 5);
    for (index, def) in app.session.defs.iter().take(64).enumerate() {
        rows = rows.row(
            Row::new("def_row")
                .align(Align::Center)
                .spacing(0, 8)
                .label(
                    Label::themed("d_addr", format!("0x{:04X}", def.address))
                        .text_style(mono(11, k.accent)),
                )
                .width(Width::Fixed(64))
                .label(Label::themed("d_name", &def.name).text_style(sans_bold(11, k.ink)))
                .width(Width::flex(1))
                .card(badge_chip("d_cat", &def.category, k.elevated, k.secondary))
                .width(Width::Content)
                .label(
                    Label::themed(
                        "d_shape",
                        format!(
                            "{} x {}  {:?}  {}",
                            def.rows, def.cols, def.dtype, def.scaling.unit
                        ),
                    )
                    .text_style(mono(10, k.muted)),
                )
                .width(Width::Content)
                .keyed(index as u64 + 1),
        );
    }

    Column::nested("defs_wrap")
        .spacing(0, 8)
        .label(Label::themed("page_title", app.active_tab.title()).text_style(sans_bold(14, k.ink)))
        .card(bordered_card(
            "Definitions",
            rows,
            k.surface,
            k.border,
            10,
            8,
        ))
}

fn safety_scope(k: KiviTokens) -> Column {
    Column::nested("safety_wrap")
        .spacing(0, 8)
        .label(Label::themed("page_title", "Safety Scope").text_style(sans_bold(14, k.ink)))
        .card(bordered_card(
            "Session Safety Boundaries",
            details(
                "session_safety",
                [
                    (
                        "safe_source",
                        "Source",
                        "Deterministic synthetic ROM (original bytes immutable)",
                    ),
                    (
                        "safe_connection",
                        "Connection",
                        "ECU disconnected (no J2534, CAN, or serial transport)",
                    ),
                    (
                        "safe_access",
                        "Access",
                        "Offline editing (in-memory CoW shadow RAM only)",
                    ),
                    (
                        "safe_programming",
                        "Programming",
                        "Live ECU writes, flashing, and source ROM overwrite blocked",
                    ),
                ],
            ),
            k.surface,
            k.border,
            10,
            8,
        ))
}

fn telemetry(app: &PilotApp, width: u16, height: u16, k: KiviTokens) -> Column {
    let t = &app.fixture.telemetry;
    let chart_height = height.saturating_sub(40).max(160) / 2;
    let line = LineChart::new(
        "emul_trace",
        format!("Replay channels  |  {}", t.active_bank_label),
    )
    .categories(&t.timestamps)
    .series(ChartSeries::new(
        "Fuel (ms)",
        t.fuel_series.clone(),
        k.accent,
    ))
    .series(ChartSeries::new(
        "Boost (scaled)",
        t.boost_series.clone(),
        k.ok,
    ))
    .series(ChartSeries::new(
        "Ignition (deg)",
        t.ign_series.clone(),
        k.warn,
    ))
    .smooth(true)
    .stroke_width(2.2)
    .unit("u")
    .size(width, chart_height)
    .view();

    let heat = HeatmapChart::new(
        "afterglow_map",
        "Boost target  |  replay cell activity @ 3.3 s",
    )
    .rows(&t.afterglow_rows)
    .cols(&t.afterglow_cols)
    .values(t.afterglow_matrix.clone())
    .color_scale(&[k.elevated, k.accent, k.ok, k.warn])
    .cell_radius(4)
    .cell_gap(3)
    .size(width, chart_height)
    .view();

    Column::nested("telemetry_col")
        .spacing(0, 8)
        .label(Label::themed("page_title", "Telemetry Replay").text_style(sans_bold(14, k.ink)))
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
