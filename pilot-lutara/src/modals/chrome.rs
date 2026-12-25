use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Color, Column, Label,
    Row, Separator, Width,
};

use crate::app::{ModalKind, PilotApp, WindowChromeState, WindowControlsStyle};
use crate::icons;
use crate::shell::window_controls::{
    window_controls_row, LEFT_CONTROLS_WIDTH, RIGHT_CONTROLS_WIDTH,
};
use crate::theme::{badge_chip, modal_surface, mono, mono_bold, sans, sans_bold, KiviTokens};

#[derive(Clone, Copy, Debug)]
pub(super) struct ModalWindowCtx {
    pub controls_style: WindowControlsStyle,
    pub window_state: WindowChromeState,
    pub standalone: bool,
    pub can_popout: bool,
}

impl ModalWindowCtx {
    pub fn in_app(app: &PilotApp, kind: ModalKind) -> Self {
        Self {
            controls_style: app.controls_style,
            window_state: WindowChromeState {
                focused: true,
                maximized: app.modal_maximized,
                fullscreen: false,
            },
            standalone: false,
            can_popout: kind.tool_window_id().is_some(),
        }
    }
}

fn popout_button(k: KiviTokens) -> Button {
    Button::themed("popout", "")
        .accessible_name("Open in separate window")
        .icon_source(icons::external_link(12))
        .style(ButtonStyle {
            fill: Some(k.surface),
            hover_fill: Some(k.elevated),
            pressed_fill: Some(k.border),
            foreground: Some(k.secondary),
            hover_foreground: Some(k.ink),
            border_width: Some(0),
            radius: Some(4),
            padding: Some((6, 4)),
            shadow: Some(0),
            ..ButtonStyle::default()
        })
}

pub(super) fn modal_header_row(
    ctx: ModalWindowCtx,
    leading: Row,
    trailing: Option<Row>,
    k: KiviTokens,
) -> Row {
    let mut header = Row::new("modal_chrome").align(Align::Center).spacing(10, 8);
    if ctx.controls_style == WindowControlsStyle::LeftTrafficLights {
        header = header
            .row(window_controls_row(
                "modal_controls",
                ctx.controls_style,
                ctx.window_state,
                k,
            ))
            .width(Width::Fixed(LEFT_CONTROLS_WIDTH));
    }
    header = header
        .row(leading)
        .width(Width::Content)
        .label(Label::themed("mc_sp", ""))
        .width(Width::flex(1));
    if let Some(tr) = trailing {
        header = header.row(tr).width(Width::Content);
    }
    if !ctx.standalone && ctx.can_popout {
        header = header.button(popout_button(k)).width(Width::Fixed(26));
    }
    if ctx.controls_style == WindowControlsStyle::RightWindowsIcons {
        header = header
            .separator(Separator::new("mc_sep"))
            .width(Width::Fixed(1))
            .row(window_controls_row(
                "modal_controls",
                ctx.controls_style,
                ctx.window_state,
                k,
            ))
            .width(Width::Fixed(RIGHT_CONTROLS_WIDTH));
    }
    header
}

pub(super) fn floating_modal_frame(
    ctx: ModalWindowCtx,
    title: &'static str,
    subtitle: &'static str,
    body: Column,
    badge: Option<(&'static str, Color, Color)>,
    k: KiviTokens,
) -> Card {
    let mut leading = Row::new("mh_lead")
        .align(Align::Center)
        .spacing(0, 8)
        .column(
            Column::nested("mh_titles")
                .spacing(0, 1)
                .label(Label::themed("mh_title", title).text_style(sans_bold(13, k.ink)))
                .label(Label::themed("mh_sub", subtitle).text_style(sans(10, k.muted))),
        )
        .width(Width::Content);

    if let Some((txt, bg, fg)) = badge {
        leading = leading
            .card(badge_chip("mh_badge", txt, bg, fg))
            .width(Width::Content);
    }

    let header = modal_header_row(ctx, leading, None, k);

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
    ctx: ModalWindowCtx,
    title: &'static str,
    badge: Option<(&'static str, Color, Color)>,
    k: KiviTokens,
) -> Row {
    let mut leading = Row::new("ch_lead")
        .align(Align::Center)
        .spacing(0, 8)
        .label(Label::themed("ch_title", title).text_style(sans_bold(13, k.ink)))
        .width(Width::Content);
    if let Some((txt, bg, fg)) = badge {
        leading = leading
            .card(badge_chip("ch_badge", txt, bg, fg))
            .width(Width::Content);
    }
    modal_header_row(ctx, leading, None, k)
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
    label: impl Into<String>,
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
