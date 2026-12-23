use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, Column, Justify, Label, Row,
    Separator, Width,
};

use super::chrome::{compact_header, tint_btn, ModalWindowCtx};
use crate::app::{FlashSection, FlashTab, PilotApp};
use crate::theme::{
    badge_chip, bordered_card, modal_surface, mono_bold, sans, sans_bold, segmented_btn, KiviTokens,
};

pub(super) fn flash_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let diag_active = app.flash_section == FlashSection::Diagnostics;

    let cable_card = bordered_card(
        "Cable",
        Column::nested("fl_c1")
            .spacing(0, 6)
            .row(
                Row::new("fl_c1_h")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed("t", "HARDWARE CABLE, BLUETOOTH/WI-FI & J2534")
                            .text_style(sans_bold(10, k.secondary)),
                    )
                    .row(
                        Row::new("fl_c1_b")
                            .spacing(0, 6)
                            .button(tint_btn(
                                "auto_det",
                                "Auto-Detect & Connect Cable",
                                true,
                                true,
                                k,
                            ))
                            .width(Width::Content)
                            .button(tint_btn("ref_dev", "Refresh", false, true, k))
                            .width(Width::Content),
                    ),
            )
            .card(bordered_card(
                "NoTransport",
                Column::nested("fl_nt")
                    .spacing(8, 3)
                    .label(
                        Label::themed("nt1", "No transport attached.")
                            .text_style(sans(11, k.ink)),
                    )
                    .label(
                        Label::themed(
                            "nt2",
                            "Offline read-only qualification build: J2534, serial, Bluetooth, and CAN engines are disabled.",
                        )
                        .text_style(sans(10, k.warn)),
                    ),
                k.bg,
                k.border_subtle,
                10,
                6,
            )),
        k.surface,
        k.border,
        10,
        6,
    );

    let safety_card = bordered_card(
        "Safety",
        Column::nested("fl_c2")
            .spacing(0, 6)
            .row(
                Row::new("fl_c2_h")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .row(
                        Row::new("fl_c2_hl")
                            .align(Align::Center)
                            .spacing(0, 5)
                            .button(
                                Button::themed("fl_lock_ico", "")
                                    .accessible_name("Safety lock")
                                    .icon_source(crate::icons::lock(12))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Compact)
                                    .style(ButtonStyle {
                                        fill: Some(k.surface),
                                        foreground: Some(k.ok),
                                        disabled_fill: Some(k.surface),
                                        disabled_foreground: Some(k.ok),
                                        border_width: Some(0),
                                        padding: Some((1, 1)),
                                        ..ButtonStyle::default()
                                    })
                                    .disabled(true),
                            )
                            .width(Width::Fixed(16))
                            .label(
                                Label::themed("t", "HARDWARE SAFETY MATRIX & BUS FLIGHT RECORDER")
                                    .text_style(sans_bold(10, k.secondary)),
                            ),
                    )
                    .row(
                        Row::new("fl_c2_p")
                            .spacing(0, 6)
                            .card(badge_chip("fl_lock", "Live Write Locked", k.ok_tint, k.ok))
                            .width(Width::Content)
                            .card(badge_chip("fl_fr", "0 frames", k.elevated, k.muted))
                            .width(Width::Content),
                    ),
            )
            .row(
                Row::new("fl_c2_b")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .label(
                        Label::themed("u_chk", "[ ] Bench / Expert Write Unlock (locked in pilot)")
                            .text_style(sans(10, k.muted)),
                    )
                    .width(Width::flex(1))
                    .button(tint_btn("exp_asc", "Export .ASC", false, true, k))
                    .width(Width::Content)
                    .button(tint_btn("exp_jsonl", "JSONL", false, true, k))
                    .width(Width::Content)
                    .button(tint_btn("clr_log", "Clear", false, true, k))
                    .width(Width::Content),
            ),
        k.surface,
        k.border,
        10,
        6,
    );

    let mode_switch = Row::new("flash_sections")
        .spacing(0, 6)
        .button(
            Button::themed("sec_rw", "Read & Flash ROM")
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Compact)
                .text_style(if !diag_active {
                    sans_bold(11, k.accent)
                } else {
                    sans(11, k.secondary)
                })
                .style(ButtonStyle {
                    fill: Some(if !diag_active {
                        k.accent_tint
                    } else {
                        k.surface
                    }),
                    foreground: Some(if !diag_active { k.accent } else { k.secondary }),
                    hover_fill: Some(k.elevated),
                    hover_foreground: Some(k.ink),
                    border: Some(if !diag_active {
                        k.accent_border
                    } else {
                        k.border
                    }),
                    border_width: Some(1),
                    radius: Some(5),
                    padding: Some((10, 6)),
                    ..ButtonStyle::default()
                }),
        )
        .width(Width::flex(1))
        .button(
            Button::themed("sec_diag", "Diagnostics (ELM327 / OBD)")
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Compact)
                .text_style(if diag_active {
                    sans_bold(11, k.accent)
                } else {
                    sans(11, k.secondary)
                })
                .style(ButtonStyle {
                    fill: Some(if diag_active {
                        k.accent_tint
                    } else {
                        k.surface
                    }),
                    foreground: Some(if diag_active { k.accent } else { k.secondary }),
                    hover_fill: Some(k.elevated),
                    hover_foreground: Some(k.ink),
                    border: Some(if diag_active {
                        k.accent_border
                    } else {
                        k.border
                    }),
                    border_width: Some(1),
                    radius: Some(5),
                    padding: Some((10, 6)),
                    ..ButtonStyle::default()
                }),
        )
        .width(Width::flex(1));

    let lower_card = if !diag_active {
        let range_grid = Row::new("fl_range")
            .spacing(0, 8)
            .column(
                Column::nested("r1")
                    .label(Label::themed("l", "Start").text_style(sans(9, k.muted)))
                    .label(Label::themed("v", "0x00000").text_style(mono_bold(11, k.ink))),
            )
            .width(Width::flex(1))
            .column(
                Column::nested("r2")
                    .label(Label::themed("l", "Length").text_style(sans(9, k.muted)))
                    .label(Label::themed("v", "64 KiB (0x10000)").text_style(mono_bold(11, k.ink))),
            )
            .width(Width::flex(1))
            .column(
                Column::nested("r3")
                    .label(Label::themed("l", "End").text_style(sans(9, k.muted)))
                    .label(Label::themed("v", "0x0FFFF").text_style(mono_bold(11, k.ink))),
            )
            .width(Width::flex(1))
            .column(
                Column::nested("r4")
                    .label(Label::themed("l", "Block").text_style(sans(9, k.muted)))
                    .label(Label::themed("v", "256 B (0x100)").text_style(mono_bold(11, k.ink))),
            )
            .width(Width::flex(1));

        bordered_card(
            "Target",
            Column::nested("fl_tgt")
                .spacing(10, 8)
                .row(
                    Row::new("fl_t_h")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(
                            Label::themed("t", "ECU / ROM TARGET & RANGE")
                                .text_style(sans_bold(10, k.secondary)),
                        )
                        .card(badge_chip(
                            "fl_pre",
                            "Generic 64 KiB Full Read (0x10000)",
                            k.elevated,
                            k.ink,
                        ))
                        .width(Width::Content),
                )
                .card(bordered_card(
                    "Bounds",
                    Column::nested("fl_range_col").row(range_grid),
                    k.bg,
                    k.border_subtle,
                    8,
                    4,
                ))
                .row(
                    Row::new("fl_kern")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(
                            Label::themed(
                                "kl",
                                "KERNEL & SESSION PROTOCOL: ISO 14229 UDS Standard",
                            )
                            .text_style(sans(10, k.secondary)),
                        )
                        .button(tint_btn("cfg_ses", "Configure Session", false, true, k))
                        .width(Width::Content),
                )
                .row(
                    Row::new("fl_rw_btns")
                        .spacing(0, 8)
                        .button(tint_btn(
                            "read_ecu",
                            "READ FROM ECU (Disabled)",
                            false,
                            true,
                            k,
                        ))
                        .width(Width::flex(1))
                        .button(tint_btn(
                            "write_ecu",
                            "WRITE TO ECU (Locked)",
                            false,
                            true,
                            k,
                        ))
                        .width(Width::flex(1)),
                ),
            k.surface,
            k.border,
            10,
            6,
        )
    } else {
        let diag_tabs = Row::new("flash_tabs")
            .spacing(0, 4)
            .button(segmented_btn(
                "fl_obd",
                "OBD2",
                app.flash_tab == FlashTab::Obd2,
                false,
                k,
            ))
            .width(Width::Content)
            .button(segmented_btn(
                "fl_uds",
                "UDS",
                app.flash_tab == FlashTab::Uds,
                false,
                k,
            ))
            .width(Width::Content)
            .button(segmented_btn(
                "fl_moto",
                "Moto",
                app.flash_tab == FlashTab::Moto,
                false,
                k,
            ))
            .width(Width::Content)
            .button(segmented_btn(
                "fl_term",
                "Terminal",
                app.flash_tab == FlashTab::Terminal,
                false,
                k,
            ))
            .width(Width::Content);

        let desc = match app.flash_tab {
            FlashTab::Uds => {
                "ISO 14229 UDS service requests (0x10/0x22/0x27/0x34) stay blocked offline."
            }
            FlashTab::Moto => {
                "Honda/Yamaha/Kawasaki/Suzuki motorcycle K-Line / CAN diagnostics disabled."
            }
            FlashTab::Terminal => {
                "Raw ELM327 AT command terminal disabled (no serial transport attached)."
            }
            _ => {
                "OBD2 Mode 01/03/04/09 PID polling and DTC clearing remain disabled in Phase 6B-0C."
            }
        };
        bordered_card(
            "Diagnostics",
            Column::nested("fl_diag")
                .spacing(10, 8)
                .row(diag_tabs)
                .label(Label::themed("fd_t", desc).text_style(sans(11, k.secondary)))
                .button(tint_btn(
                    "send_diag",
                    "Send Request (Disabled)",
                    false,
                    true,
                    k,
                )),
            k.surface,
            k.border,
            10,
            6,
        )
    };

    modal_surface(
        "ECU Read & Flash",
        Column::nested("fl_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "ECU Read & Flash",
                Some(("hardware path", k.elevated, k.muted)),
                k,
            ))
            .separator(Separator::new("fl_div"))
            .column(
                Column::nested("fl_body")
                    .spacing(12, 8)
                    .card(cable_card)
                    .card(safety_card)
                    .row(mode_switch)
                    .card(lower_card),
            ),
        k,
    )
}
