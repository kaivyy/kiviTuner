use kivi_defs::{evaluate_scaling, MapKind};
use lutara::prelude::*;
use lutara::{Card, CardStyle, Column, Icon, Label, Row, Width};

use crate::app::PilotApp;
use crate::icons;
use crate::theme::{
    action_btn, badge_chip, bordered_card, mono, mono_bold, sans, sans_bold, KiviTokens,
};

pub fn view(app: &PilotApp, width: u16, _height: u16) -> Column {
    let k = app.tokens();
    let def = &app.fixture.defs[app.selected_map];
    let raw = app
        .fixture
        .original
        .read_value(def.address, def.dtype, def.endian)
        .unwrap_or(0.0);
    let raw_u16 = raw as u16;
    let eng = evaluate_scaling(&def.scaling.equation, raw).unwrap_or(raw);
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
        .card(badge_chip("sc_ro", "Read-Only", k.warn_tint, k.warn))
        .width(Width::Content)
        .label(Label::themed("sc_space", ""))
        .width(Width::flex(1))
        .button(
            action_btn("sc_revert", "Revert Stock", false, true, k)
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
            "Offset: 0x{:04X}   ·   Type: {:?} ({:?})   ·   Eq: {}   ·   Read-only fixture",
            def.address, def.dtype, def.endian, def.scaling.equation
        ),
    )
    .text_style(mono(11, k.muted));

    let value_card = bordered_card(
        "Calibrated value",
        Column::nested("sc_val_col")
            .spacing(12, 10)
            .label(
                Label::themed("sc_val_title", "CALIBRATED PARAMETER VALUE")
                    .text_style(sans_bold(10, k.muted)),
            )
            .row(
                Row::new("sc_stepper")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .button(action_btn("sc_minus", "-", false, true, k))
                    .width(Width::Fixed(34))
                    .card(bordered_card(
                        "Scalar readout",
                        Column::nested("sc_big_num").label(
                            Label::themed("sc_readout", format!("{eng:.2}"))
                                .text_style(mono_bold(20, k.ink)),
                        ),
                        k.bg,
                        k.border,
                        8,
                        6,
                    ))
                    .width(Width::flex(1))
                    .button(action_btn("sc_plus", "+", false, true, k))
                    .width(Width::Fixed(34))
                    .button(action_btn("sc_apply", "Apply", true, true, k))
                    .width(Width::Fixed(72)),
            )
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
                            format!("Stock Baseline: {eng:.2} {}", def.scaling.unit),
                        )
                        .text_style(sans(11, k.secondary)),
                    )
                    .width(Width::flex(1))
                    .label(
                        Label::themed("sc_delta", "Delta: +0.00 (+0.0%)")
                            .text_style(mono(11, k.muted)),
                    )
                    .width(Width::Content),
            ),
        k.surface,
        k.border,
        4,
        8,
    );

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
                            .card(badge_chip(
                                "bit_state",
                                if is_on { "ON" } else { "OFF" },
                                if is_on { k.ok } else { k.elevated },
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
