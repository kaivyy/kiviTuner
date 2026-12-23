use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Color, Column, Label,
    Row, Separator, Width,
};

use crate::theme::{badge_chip, modal_surface, mono, mono_bold, sans, sans_bold, KiviTokens};

pub(super) fn close_button(k: KiviTokens) -> Button {
    Button::themed("close", "Close")
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(11, k.secondary))
        .style(ButtonStyle {
            fill: Some(k.elevated),
            hover_fill: Some(k.border),
            border: None,
            border_width: Some(0),
            radius: Some(4),
            padding: Some((8, 3)),
            ..ButtonStyle::default()
        })
}

pub(super) fn floating_modal_frame(
    title: &'static str,
    subtitle: &'static str,
    body: Column,
    badge: Option<(&'static str, Color, Color)>,
    k: KiviTokens,
) -> Card {
    let mut header = Row::new("modal_chrome")
        .align(Align::Center)
        .spacing(12, 8)
        .column(
            Column::nested("mh_titles")
                .spacing(0, 1)
                .label(Label::themed("mh_title", title).text_style(sans_bold(13, k.ink)))
                .label(Label::themed("mh_sub", subtitle).text_style(sans(10, k.muted))),
        )
        .width(Width::flex(1));

    if let Some((txt, bg, fg)) = badge {
        header = header
            .card(badge_chip("mh_badge", txt, bg, fg))
            .width(Width::Content);
    }

    header = header.button(close_button(k)).width(Width::Content);

    modal_surface(
        title,
        Column::nested("modal_shell")
            .spacing(0, 0)
            .row(header)
            .separator(Separator::new("modal_div"))
            .column(body.spacing(12, 8)),
        k,
    )
}

pub(super) fn compact_header(
    title: &'static str,
    badge: Option<(&'static str, Color, Color)>,
    k: KiviTokens,
) -> Row {
    let mut row = Row::new("modal_chrome")
        .align(Align::Center)
        .spacing(12, 8)
        .label(Label::themed("ch_title", title).text_style(sans_bold(13, k.ink)))
        .width(Width::Content);
    if let Some((txt, bg, fg)) = badge {
        row = row
            .card(badge_chip("ch_badge", txt, bg, fg))
            .width(Width::Content);
    }
    row.label(Label::themed("ch_sp", ""))
        .width(Width::flex(1))
        .button(close_button(k))
        .width(Width::Content)
}

pub(super) fn kbd_pill(key: &'static str, text: &'static str, k: KiviTokens) -> Card {
    Card::new(
        key,
        Column::nested(key).label(Label::themed(key, text).text_style(mono_bold(10, k.accent))),
    )
    .style(CardStyle {
        fill: Some(k.elevated),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(4),
        padding: Some(3),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

pub(super) fn tint_btn(
    key: &'static str,
    label: &'static str,
    active: bool,
    disabled: bool,
    k: KiviTokens,
) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(if active {
            sans_bold(11, k.accent_fg)
        } else {
            sans(11, if disabled { k.muted } else { k.ink })
        })
        .style(ButtonStyle {
            fill: Some(if active {
                k.accent
            } else if disabled {
                k.bg
            } else {
                k.elevated
            }),
            foreground: Some(if active {
                k.accent_fg
            } else if disabled {
                k.muted
            } else {
                k.ink
            }),
            hover_fill: Some(if active { k.accent } else { k.border }),
            hover_foreground: Some(if active { k.accent_fg } else { k.ink }),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            border: None,
            border_width: Some(0),
            radius: Some(5),
            padding: Some((10, 5)),
            ..ButtonStyle::default()
        })
        .disabled(disabled)
}

pub(super) fn modal_kv(
    key: &'static str,
    label: &'static str,
    value: String,
    k: KiviTokens,
) -> Row {
    Row::new(key)
        .align(Align::Center)
        .spacing(0, 6)
        .label(Label::themed("k", label).text_style(sans(11, k.muted)))
        .width(Width::Fixed(155))
        .label(Label::themed("v", value).text_style(mono(11, k.ink)))
        .width(Width::flex(1))
}
