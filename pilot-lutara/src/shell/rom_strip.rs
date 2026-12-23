//! Multi-document ROM strip rendered inside the unified top chrome.

use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Column, Icon, Label,
    Row, Width,
};

use super::chrome::bottom_accent_bar;
use super::chrome_row;
use crate::app::PilotApp;
use crate::icons;
use crate::theme::{
    badge_chip, mono, panel, sans, sans_bold, KiviTokens, ROM_STRIP_HEIGHT, TAB_INSET,
};

pub(super) fn rom_strip(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let mut row = Row::new("rom_strip")
        .align(Align::Center)
        .spacing(0, 6)
        .label(Label::themed("rs_lbl", "ROMS").text_style(sans_bold(10, k.muted)))
        .width(Width::Content);

    if app.document.has_rom() {
        for doc in app.open_doc_summaries() {
            let mut inner = Row::new("rom_pill_in")
                .height(26)
                .align(Align::Center)
                .spacing(0, 5)
                .label(Label::themed("rs_pl", ""))
                .width(Width::Fixed(4))
                .icon(
                    Icon::from_source("rs_ic", "ROM", icons::file_code(12)).color(if doc.active {
                        k.accent
                    } else {
                        k.muted
                    }),
                )
                .width(Width::Fixed(13))
                .row(
                    Row::new("rom_tab_item")
                        .keyed(doc.doc_id)
                        .align(Align::Center)
                        .spacing(0, 4)
                        .button(
                            Button::themed("switch_rom", doc.name)
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Compact)
                                .text_style(if doc.active {
                                    sans_bold(11, k.ink)
                                } else {
                                    sans(11, k.secondary)
                                })
                                .style(ButtonStyle {
                                    fill: Some(if doc.active { k.surface } else { k.bg }),
                                    foreground: Some(if doc.active { k.ink } else { k.secondary }),
                                    hover_fill: Some(k.elevated),
                                    border_width: Some(0),
                                    radius: Some(4),
                                    padding: Some((3, 2)),
                                    ..ButtonStyle::default()
                                }),
                        )
                        .width(Width::Content)
                        .button(
                            Button::themed("close_rom_id", "")
                                .accessible_name("Close ROM tab")
                                .icon_source(icons::x_mark(10))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle {
                                    fill: Some(if doc.active { k.surface } else { k.bg }),
                                    foreground: Some(k.muted),
                                    hover_fill: Some(k.elevated),
                                    hover_foreground: Some(k.ink),
                                    border_width: Some(0),
                                    radius: Some(3),
                                    padding: Some((2, 2)),
                                    ..ButtonStyle::default()
                                }),
                        )
                        .width(Width::Fixed(16)),
                )
                .width(Width::Content)
                .label(
                    Label::themed("rs_sz", format!("{} KiB", doc.size_kib))
                        .text_style(mono(10, k.muted)),
                )
                .width(Width::Content);
            if doc.changed_bytes > 0 {
                inner = inner
                    .card(badge_chip(
                        "rs_mod",
                        &format!("*{}", doc.changed_bytes),
                        k.warn_tint,
                        k.warn,
                    ))
                    .width(Width::Content);
            }
            inner = inner
                .label(Label::themed("rs_pr", ""))
                .width(Width::Fixed(4));
            let mut tab_col = Column::nested("rs_tab_col")
                .keyed(doc.doc_id)
                .spacing(0, 0)
                .row(inner);
            if doc.active {
                tab_col = tab_col.row(bottom_accent_bar("rs_bar", k.accent));
            }
            let rom_tab = Card::new("ROM tab", tab_col).style(CardStyle {
                fill: Some(if doc.active { k.surface } else { k.bg }),
                border: Some(if doc.active {
                    k.border
                } else {
                    k.border_subtle
                }),
                border_width: Some(1),
                radius: Some(6),
                padding: Some(0),
                elevation: Some(0),
                ..CardStyle::default()
            });
            row = row.card(rom_tab).width(Width::Content);
        }
    } else {
        row = row
            .label(Label::themed("rs_empty", "No ROM loaded").text_style(sans(11, k.muted)))
            .width(Width::Content);
    }

    if app.document.has_rom() {
        row = row
            .button(
                Button::themed("save_as_open", "Save As")
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Compact)
                    .text_style(sans(10, k.secondary))
                    .style(ButtonStyle {
                        fill: Some(k.surface),
                        foreground: Some(k.secondary),
                        hover_fill: Some(k.elevated),
                        hover_foreground: Some(k.ink),
                        border: Some(k.border.opacity(185)),
                        border_width: Some(1),
                        radius: Some(6),
                        padding: Some((7, 4)),
                        ..ButtonStyle::default()
                    }),
            )
            .width(Width::Content);
    }

    row = row
        .button(
            Button::themed("open_rom", "Open ROM")
                .icon_source(icons::plus(11))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Compact)
                .text_style(sans(11, k.secondary))
                .style(ButtonStyle {
                    fill: Some(k.surface),
                    foreground: Some(k.secondary),
                    hover_fill: Some(k.elevated),
                    hover_foreground: Some(k.ink),
                    border: Some(k.border.opacity(185)),
                    border_width: Some(1),
                    radius: Some(6),
                    padding: Some((7, 4)),
                    ..ButtonStyle::default()
                }),
        )
        .width(Width::Content)
        .label(Label::themed("rs_sp", ""))
        .width(Width::flex(1));

    panel(
        "ROM strip",
        chrome_row("rs_col", ROM_STRIP_HEIGHT, vw, TAB_INSET, row),
        k.surface,
        0,
    )
}
