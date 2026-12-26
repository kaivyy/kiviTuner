use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Column, Justify, Label,
    Row, Separator, TextInput, Width,
};

use super::chrome::{compact_header, kbd_pill, ModalWindowCtx};
use crate::app::PilotApp;
use crate::theme::{input_surface, modal_surface, mono, sans, sans_bold, KiviTokens};

pub(super) fn command_palette(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let q = app.palette_query.trim().to_ascii_lowercase();
    const fn sc(mac: &'static str, other: &'static str) -> &'static str {
        if cfg!(target_os = "macos") {
            mac
        } else {
            other
        }
    }
    let entries: Vec<(&'static str, &'static str, &'static str, &'static str)> = vec![
        (
            "smart_open",
            "Smart Open / Import File (ROM, XDF, A2L, DAMOS, OLS)...",
            "File",
            sc("Cmd+Shift+O", "Ctrl+Shift+O"),
        ),
        (
            "load_defined",
            "Open Primary BIN/ROM...",
            "File",
            sc("Cmd+O", "Ctrl+O"),
        ),
        (
            "export_guard",
            "Save Modified ROM Binary",
            "File",
            sc("Cmd+S", "Ctrl+S"),
        ),
        (
            "open_map_props",
            "Create New Map / Parameter Definition...",
            "Definitions",
            sc("Cmd+N", "Ctrl+N"),
        ),
        ("view_hex", "Open Virtualized Hex Dump Tab", "View", "Hex"),
        (
            "open_workbench",
            "Calibration Workbench (6 Tabs)",
            "Reverse",
            sc("Cmd+Shift+W", "Ctrl+Shift+W"),
        ),
        (
            "open_toolkit",
            "Engineering Toolkit (12 Calculators)",
            "Reverse",
            "Tool",
        ),
        (
            "open_diff",
            "Binary ROM Difference Analyzer",
            "Tools",
            sc("Cmd+B", "Ctrl+B"),
        ),
        (
            "open_telemetry",
            "ECU Live Telemetry & Diagnostics",
            "ECU",
            "20Hz",
        ),
        (
            "open_autotune",
            "AFR Auto-Tune Assistant (Read-Only)",
            "ECU",
            "AFR",
        ),
        ("open_catalogue", "Reference Super-Catalogue", "ECU", "Ref"),
        ("open_flash", "ECU Read & Flash (Read-Only)", "ECU", "Lock"),
        (
            "open_updater",
            "Software Updates & Release Notes",
            "Help",
            "Upd",
        ),
        (
            "open_shortcuts",
            "Keyboard Shortcuts Cheatsheet",
            "Help",
            "F1",
        ),
    ];

    let mut list = Column::nested("cmd_palette_col").spacing(0, 3);
    let mut shown = 0usize;
    for (key, title, cat, sc) in entries {
        if !q.is_empty()
            && !title.to_ascii_lowercase().contains(&q)
            && !cat.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        if shown >= 7 {
            break;
        }
        let selected = shown == 0;
        shown += 1;
        list = list.card(
            Card::new(
                title,
                Column::nested("cp_card_col").keyed(shown as u64).row(
                    Row::new("cp_row")
                        .keyed(shown as u64)
                        .align(Align::Center)
                        .spacing(0, 8)
                        .column(
                            Column::nested("cmd_palette_list")
                                .keyed(shown as u64)
                                .spacing(0, 1)
                                .button(
                                    Button::themed(key, title)
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Compact)
                                        .text_style(sans_bold(11, k.ink))
                                        .style(ButtonStyle {
                                            fill: Some(if selected {
                                                k.accent_tint
                                            } else {
                                                k.surface
                                            }),
                                            foreground: Some(k.ink),
                                            hover_fill: Some(k.elevated),
                                            hover_foreground: Some(k.ink),
                                            border_width: Some(0),
                                            radius: Some(4),
                                            padding: Some((4, 2)),
                                            ..ButtonStyle::default()
                                        }),
                                )
                                .label(Label::themed("cp_cat", cat).text_style(sans(10, k.muted))),
                        )
                        .width(Width::flex(1))
                        .card(kbd_pill("cp_sc", sc, k))
                        .width(Width::Content),
                ),
            )
            .style(CardStyle {
                fill: Some(if selected { k.accent_tint } else { k.surface }),
                border: Some(if selected {
                    k.accent_border
                } else {
                    k.border_subtle
                }),
                border_width: Some(1),
                radius: Some(6),
                padding: Some(6),
                elevation: Some(0),
                ..CardStyle::default()
            }),
        );
    }
    if shown < 7 && !q.is_empty() && app.document.has_defs() {
        for (idx, def) in app.session.defs.iter().enumerate() {
            if shown >= 7 {
                break;
            }
            let addr_hex = format!("0x{:04x}", def.address);
            if !def.name.to_ascii_lowercase().contains(&q)
                && !def.category.to_ascii_lowercase().contains(&q)
                && !addr_hex.contains(&q)
            {
                continue;
            }
            let selected = shown == 0;
            shown += 1;
            let row_key = (idx + 1) as u64;
            list = list.card(
                Card::new(
                    &def.name,
                    Column::nested("cp_card_col").keyed(row_key + 1000).row(
                        Row::new("cp_row")
                            .keyed(row_key + 1000)
                            .align(Align::Center)
                            .spacing(0, 8)
                            .column(
                                Column::nested("cmd_palette_list")
                                    .keyed(row_key)
                                    .spacing(0, 1)
                                    .button(
                                        Button::themed("cmd_map_idx", &def.name)
                                            .variant(ButtonVariant::Ghost)
                                            .size(ButtonSize::Compact)
                                            .text_style(sans_bold(11, k.ink))
                                            .style(ButtonStyle {
                                                fill: Some(if selected {
                                                    k.accent_tint
                                                } else {
                                                    k.surface
                                                }),
                                                foreground: Some(k.ink),
                                                hover_fill: Some(k.elevated),
                                                hover_foreground: Some(k.ink),
                                                border_width: Some(0),
                                                radius: Some(4),
                                                padding: Some((4, 2)),
                                                ..ButtonStyle::default()
                                            }),
                                    )
                                    .label(
                                        Label::themed("cp_cat", format!("Map · {}", def.category))
                                            .text_style(sans(10, k.muted)),
                                    ),
                            )
                            .width(Width::flex(1))
                            .card(crate::theme::badge_chip(
                                "cp_sc",
                                &format!("0x{:04X}", def.address),
                                k.elevated,
                                k.accent,
                            ))
                            .width(Width::Content),
                    ),
                )
                .style(CardStyle {
                    fill: Some(if selected { k.accent_tint } else { k.surface }),
                    border: Some(if selected {
                        k.accent_border
                    } else {
                        k.border_subtle
                    }),
                    border_width: Some(1),
                    radius: Some(6),
                    padding: Some(6),
                    elevation: Some(0),
                    ..CardStyle::default()
                }),
            );
        }
    }
    if shown == 0 {
        list = list.label(
            Label::themed("cmd_empty", "No matching commands or calibration maps.")
                .text_style(sans(11, k.muted)),
        );
    }

    let search_bar = Row::new("palette_search")
        .align(Align::Center)
        .spacing(10, 8)
        .text_input(
            TextInput::new("query", "Command search", &app.palette_query)
                .placeholder("Search calibration maps (name, hex offset) or workspace commands...")
                .hide_label(true)
                .surface(input_surface(k)),
        )
        .width(Width::flex(1));

    let footer = Row::new("cp_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(10, 6)
        .label(
            Label::themed("cp_hint", "Up/Down to navigate, Enter to run, Esc to close")
                .text_style(sans(10, k.muted)),
        )
        .label(Label::themed("cp_cnt", format!("{shown} results")).text_style(mono(10, k.muted)));

    modal_surface(
        "Command Palette",
        Column::nested("cp_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "Command Palette",
                Some((sc("Cmd+K", "Ctrl+K"), k.elevated, k.muted)),
                k,
            ))
            .separator(Separator::new("cp_div_hdr"))
            .row(search_bar)
            .separator(Separator::new("cp_div_top"))
            .column(list.spacing(8, 6))
            .separator(Separator::new("cp_div_bot"))
            .row(footer),
        k,
    )
}
