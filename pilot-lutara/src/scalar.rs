use kivi_defs::{evaluate_scaling, MapKind};
use lutara::prelude::*;
use lutara::{ButtonStyle, Card, CardStyle, Column, Icon, Label, Row, TextInput, Width};

use crate::app::PilotApp;
use crate::icons;
use crate::theme::{
    action_btn, badge_chip, bordered_card, input_surface, mono, mono_bold, sans, sans_bold,
    KiviTokens,
};

pub fn view(app: &PilotApp, width: u16, _height: u16) -> Column {
    let k = app.tokens();
    let def = &app.session.defs[app.selected_map];
    let orig_raw = app
        .session
        .original()
        .read_value(def.address, def.dtype, def.endian)
        .unwrap_or(0.0);
    let raw = app
        .session
        .shadow()
        .read_value(def.address, def.dtype, def.endian)
        .unwrap_or(0.0);
    let raw_u16 = raw as u16;
    let orig_eng = evaluate_scaling(&def.scaling.equation, orig_raw).unwrap_or(orig_raw);
    let eng = evaluate_scaling(&def.scaling.equation, raw).unwrap_or(raw);
    let delta = eng - orig_eng;
    let pct = if orig_eng.abs() > 1e-6 {
        (delta / orig_eng) * 100.0
    } else {
        0.0
    };
    let is_modified = orig_raw != raw;
    let is_flag = def.kind == MapKind::Flag;

    let hdr = Row::new("scalar_hdr")
        .align(Align::Center)
        .spacing(0, 6)
        .icon(Icon::from_source("sc_icon", "Scalar parameter", icons::sliders(16)).color(k.accent))
        .width(Width::Fixed(20))
        .label(Label::themed("sc_name", &def.name).text_style(sans_bold(14, k.ink)))
        .width(Width::Content)
        .card(badge_chip(
            "sc_kind",
            if is_flag {
                "16-Bit Flag"
            } else {
                "1x1 Scalar Constant"
            },
            k.elevated,
            k.secondary,
        ))
        .width(Width::Content)
        .card(badge_chip(
            "sc_unit",
            &def.scaling.unit,
            k.accent_tint,
            k.accent,
        ))
        .width(Width::Content)
        .card(badge_chip(
            "sc_state",
            if is_modified { "Modified" } else { "Editable" },
            if is_modified {
                k.warn_tint
            } else {
                k.accent_tint
            },
            if is_modified { k.warn } else { k.accent },
        ))
        .width(Width::Content)
        .label(Label::themed("sc_space", ""))
        .width(Width::flex(1))
        .button(
            action_btn("sc_revert", "Revert Stock", false, !is_modified, k)
                .icon_source(icons::rotate_ccw(12)),
        )
        .width(Width::Content)
        .button(action_btn("properties", "Properties", false, false, k))
        .width(Width::Content)
        .button(action_btn("grid_view", "Grid View", false, false, k))
        .width(Width::Content);

    let meta = Label::themed(
        "sc_meta",
        format!(
            "Offset: 0x{:04X}   ·   Type: {:?} ({:?})   ·   Eq: {}   ·   Offline Shadow RAM",
            def.address, def.dtype, def.endian, def.scaling.equation
        ),
    )
    .text_style(mono(11, k.muted));

    let mut value_col = Column::nested("sc_val_col")
        .spacing(12, 10)
        .label(
            Label::themed("sc_val_title", "CALIBRATED PARAMETER VALUE")
                .text_style(sans_bold(10, k.muted)),
        )
        .row(
            Row::new("sc_stepper")
                .align(Align::Center)
                .spacing(0, 6)
                .button(action_btn("sc_minus", "-", false, false, k))
                .width(Width::Fixed(34))
                .row(
                    Row::new("scalar_edit").text_input(
                        TextInput::new("scalar_value", "Scalar value", &app.scalar_edit_input)
                            .hide_label(true)
                            .text_style(mono_bold(16, k.ink))
                            .surface(input_surface(k)),
                    ),
                )
                .width(Width::flex(1))
                .button(action_btn("sc_plus", "+", false, false, k))
                .width(Width::Fixed(34))
                .button(action_btn("sc_apply", "Apply", true, false, k))
                .width(Width::Fixed(72)),
        );
    if let Some(fb) = &app.scalar_feedback {
        let (bg, fg) = if fb.is_error {
            (k.danger_tint, k.danger)
        } else {
            (k.ok_tint, k.ok)
        };
        value_col = value_col.card(badge_chip("sc_fb", &fb.message, bg, fg));
    }
    value_col = value_col
        .row(
            Row::new("sc_raw_boxes")
                .spacing(0, 8)
                .card(raw_box(
                    "rb_hex",
                    "RAW HEX",
                    format!("0x{raw_u16:04X}"),
                    k.accent,
                    k,
                ))
                .width(Width::flex(1))
                .card(raw_box("rb_dec", "RAW DEC", format!("{raw_u16}"), k.ink, k))
                .width(Width::flex(1))
                .card(raw_box(
                    "rb_bin",
                    "BINARY",
                    format!("{raw_u16:016b}"),
                    k.ink,
                    k,
                ))
                .width(Width::flex(2)),
        )
        .row(
            Row::new("sc_stock_line")
                .label(
                    Label::themed(
                        "sc_stock",
                        format!("Stock Baseline: {orig_eng:.2} {}", def.scaling.unit),
                    )
                    .text_style(sans(11, k.secondary)),
                )
                .width(Width::flex(1))
                .label(
                    Label::themed("sc_delta", format!("Delta: {delta:+.2} ({pct:+.1}%)"))
                        .text_style(mono(11, if is_modified { k.warn } else { k.muted })),
                )
                .width(Width::Content),
        );

    let value_card = bordered_card("Calibrated value", value_col, k.surface, k.border, 4, 8);

    let mut bit_rows = Column::nested("bitmask_grid").spacing(0, 6);
    let mut on_count = 0u8;
    for row_idx in 0..4u8 {
        let mut r = Row::new("bit_row")
            .keyed(u64::from(row_idx) + 1)
            .spacing(0, 6);
        for col_idx in 0..4u8 {
            let bit = 15 - (row_idx * 4 + col_idx);
            let is_on = (raw_u16 & (1u16 << bit)) != 0;
            if is_on {
                on_count += 1;
            }
            let mask_hex = format!("0x{:04X}", 1u16 << bit);
            r = r
                .card(bordered_card(
                    "bit",
                    Column::nested("bit_cell").keyed(u64::from(bit) + 1).row(
                        Row::new("bit_inner")
                            .keyed(u64::from(bit) + 1)
                            .align(Align::Center)
                            .column(
                                Column::nested("bit_lbls")
                                    .label(
                                        Label::themed("bit_n", format!("Bit {bit}"))
                                            .text_style(sans_bold(11, k.ink)),
                                    )
                                    .label(
                                        Label::themed("bit_m", mask_hex)
                                            .text_style(mono(9, k.muted)),
                                    ),
                            )
                            .width(Width::flex(1))
                            .button(
                                Button::themed("bit_toggle", if is_on { "ON" } else { "OFF" })
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Compact)
                                    .text_style(sans_bold(
                                        10,
                                        if is_on {
                                            if k.dark {
                                                k.bg
                                            } else {
                                                Color::rgb(255, 255, 255)
                                            }
                                        } else {
                                            k.muted
                                        },
                                    ))
                                    .style(ButtonStyle {
                                        fill: Some(if is_on { k.ok } else { k.elevated }),
                                        hover_fill: Some(if is_on { k.ok } else { k.border }),
                                        border_width: Some(0),
                                        radius: Some(4),
                                        padding: Some((6, 3)),
                                        ..ButtonStyle::default()
                                    }),
                            )
                            .width(Width::Content),
                    ),
                    if is_on { k.ok_tint } else { k.bg },
                    if is_on { k.ok.opacity(110) } else { k.border },
                    6,
                    5,
                ))
                .width(Width::flex(1));
        }
        bit_rows = bit_rows.row(r);
    }

    let bitmask_card = bordered_card(
        "Bitmask switches",
        Column::nested("bm_col")
            .spacing(12, 8)
            .row(
                Row::new("bm_hdr")
                    .align(Align::Center)
                    .label(
                        Label::themed("bm_title", "BITMASK SWITCHES (16-BIT)")
                            .text_style(sans_bold(10, k.muted)),
                    )
                    .width(Width::flex(1))
                    .card(badge_chip(
                        "bm_cnt",
                        &format!("{on_count}/16 ON"),
                        k.elevated,
                        k.secondary,
                    ))
                    .width(Width::Content),
            )
            .column(bit_rows),
        k.surface,
        k.border,
        4,
        8,
    );

    let mut body = Column::nested("scalar_view")
        .spacing(0, 8)
        .row(hdr)
        .label(meta);
    if width >= 920 {
        body = body.row(
            Row::new("scalar_split")
                .spacing(0, 10)
                .align(Align::Stretch)
                .card(value_card)
                .width(Width::flex(1))
                .card(bitmask_card)
                .width(Width::flex(1)),
        );
    } else {
        body = body.card(value_card).card(bitmask_card);
    }
    let _ = CardStyle::default();
    body
}

fn raw_box(
    key: &'static str,
    title: &'static str,
    value: String,
    value_color: Color,
    k: KiviTokens,
) -> Card {
    bordered_card(
        title,
        Column::nested(key)
            .spacing(2, 2)
            .label(Label::themed("rb_t", title).text_style(sans_bold(9, k.muted)))
            .label(Label::themed("rb_v", value).text_style(mono(11, value_color))),
        k.bg,
        k.border,
        6,
        5,
    )
}
