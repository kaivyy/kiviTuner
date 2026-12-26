//! Settings & Preferences modal backed by versioned `workspace_persist.rs`.

use lutara::{Align, Card, Column, Justify, Label, Row, Separator, Width};

use super::chrome::{compact_header, tint_btn, ModalWindowCtx};
use crate::app::{DisplayMode, PilotApp};
use crate::theme::{
    badge_chip, bordered_card, modal_surface, mono, sans, sans_bold, segmented_btn, HeatmapPalette,
    KiviTokens,
};

pub(super) fn preferences_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let theme_row = Row::new("pref_theme")
        .align(Align::Center)
        .justify(Justify::Between)
        .label(Label::themed("l", "Color Theme").text_style(sans(11, k.ink)))
        .row(
            Row::new("pref_theme_btns")
                .spacing(0, 4)
                .button(segmented_btn(
                    "pref_dark",
                    "Carbon Dark",
                    app.dark_mode,
                    false,
                    k,
                ))
                .width(Width::Content)
                .button(segmented_btn(
                    "pref_light",
                    "Lab Light",
                    !app.dark_mode,
                    false,
                    k,
                ))
                .width(Width::Content),
        );

    let mut pal_btns = Row::new("pref_pal_btns").spacing(0, 4);
    for (key, lbl, pal) in [
        ("pal_classic", "Classic", HeatmapPalette::Classic),
        ("pal_thermal", "Thermal", HeatmapPalette::Thermal),
        ("pal_spectrum", "Spectrum", HeatmapPalette::Spectrum),
        ("pal_mono", "Mono", HeatmapPalette::Monochrome),
    ] {
        pal_btns = pal_btns
            .button(segmented_btn(key, lbl, app.palette == pal, false, k))
            .width(Width::Content);
    }
    let palette_row = Row::new("pref_palette")
        .align(Align::Center)
        .justify(Justify::Between)
        .label(Label::themed("l", "Heatmap Palette").text_style(sans(11, k.ink)))
        .row(pal_btns);

    let mut mode_btns = Row::new("pref_mode_btns").spacing(0, 4);
    for (key, lbl, dm) in [
        ("dm_eng", "Eng", DisplayMode::Eng),
        ("dm_raw", "Raw", DisplayMode::RawDec),
        ("dm_hex", "Hex", DisplayMode::RawHex),
        ("dm_delta", "Delta", DisplayMode::Delta),
    ] {
        mode_btns = mode_btns
            .button(segmented_btn(key, lbl, app.display_mode == dm, false, k))
            .width(Width::Content);
    }
    let mode_row = Row::new("pref_mode")
        .align(Align::Center)
        .justify(Justify::Between)
        .label(Label::themed("l", "Default Cell Display").text_style(sans(11, k.ink)))
        .row(mode_btns);

    let state_label = app
        .state_path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "in-memory (no persistence path)".to_owned());

    let storage_card = bordered_card(
        "Persistence & Safety",
        Column::nested("pref_store")
            .spacing(8, 6)
            .row(
                Row::new("pref_rec")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed(
                            "r_lbl",
                            format!("Recent Files: {} tracked", app.recent_files.len()),
                        )
                        .text_style(sans(11, k.secondary)),
                    )
                    .row(
                        Row::new("pref_actions")
                            .spacing(0, 6)
                            .button(tint_btn("pref_prune", "Prune Missing", false, false, k))
                            .width(Width::Content)
                            .button(tint_btn(
                                "pref_reset_layout",
                                "Reset Layout",
                                false,
                                false,
                                k,
                            ))
                            .width(Width::Content),
                    ),
            )
            .row(
                Row::new("pref_path_r")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed("p_lbl", format!("Config File: {state_label}"))
                            .text_style(mono(10, k.muted)),
                    )
                    .card(badge_chip("p_ver", "schema v1", k.elevated, k.secondary))
                    .width(Width::Content),
            )
            .row(
                Row::new("pref_cs_confirm")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed("p_safe_lbl", "Require 2-step Checksum Repair Confirm")
                            .text_style(sans_bold(10, k.ink)),
                    )
                    .button(segmented_btn(
                        "pref_toggle_cs_confirm",
                        if app.parity.confirm_checksum_repair {
                            "Enabled"
                        } else {
                            "Single-click"
                        },
                        app.parity.confirm_checksum_repair,
                        false,
                        k,
                    ))
                    .width(Width::Content),
            )
            .label(
                Label::themed(
                    "p_safe",
                    "Physical ECU writes remain unconditionally locked.",
                )
                .text_style(sans(10, k.ok)),
            ),
        k.bg,
        k.border_subtle,
        10,
        6,
    );

    modal_surface(
        "Settings & Preferences",
        Column::nested("pref_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "Settings & Preferences",
                Some(("PERSISTED", k.accent_tint, k.accent)),
                k,
            ))
            .separator(Separator::new("pref_div"))
            .column(
                Column::nested("pref_body")
                    .spacing(12, 10)
                    .card(bordered_card(
                        "Appearance & Display",
                        Column::nested("pref_app")
                            .spacing(8, 8)
                            .row(theme_row)
                            .separator(Separator::new("pref_s1"))
                            .row(palette_row)
                            .separator(Separator::new("pref_s2"))
                            .row(mode_row),
                        k.surface,
                        k.border,
                        10,
                        8,
                    ))
                    .card(storage_card),
            ),
        k,
    )
}
