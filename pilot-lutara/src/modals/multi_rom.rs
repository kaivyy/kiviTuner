use lutara::{Align, Card, CardStyle, Column, Label, Row, Separator, Width};

use super::chrome::{compact_header, tint_btn, ModalWindowCtx};
use crate::app::PilotApp;
use crate::theme::{
    badge_chip, bordered_card, modal_surface, mono, mono_bold, sans_bold, KiviTokens,
};

pub(super) fn multi_rom_compare(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let f = &app.fixture;
    let slot_bar = Row::new("mr_slots")
        .align(Align::Center)
        .spacing(0, 6)
        .card(badge_chip(
            "mr_s1",
            "#1 Stock Baseline (Active)",
            k.accent_tint,
            k.accent,
        ))
        .width(Width::Content)
        .card(badge_chip(
            "mr_s2",
            "#2 Comparison ROM (Donor)",
            k.elevated,
            k.secondary,
        ))
        .width(Width::Content)
        .label(Label::themed("mr_sp", ""))
        .width(Width::flex(1))
        .button(tint_btn("mr_sel", "Select Differences", false, true, k))
        .width(Width::Content)
        .button(tint_btn("mr_cpy", "Copy Selected (0)", true, true, k))
        .width(Width::Content);

    // Side-by-side miniature delta matrix (6 rows x 8 cols) from Main Fuel Injection
    let mut table = Column::nested("mr_tbl").spacing(0, 2);
    let mut hdr = Row::new("mr_th").spacing(0, 2);
    hdr = hdr
        .label(Label::themed("rh", "RPM").text_style(mono_bold(9, k.muted)))
        .width(Width::Fixed(54));
    let col_keys = ["ch0", "ch1", "ch2", "ch3", "ch4", "ch5", "ch6", "ch7"];
    for (c, ckey) in col_keys.into_iter().enumerate() {
        hdr = hdr
            .label(
                Label::themed(ckey, format!("{}", 20 + c * 20)).text_style(mono_bold(9, k.muted)),
            )
            .width(Width::flex(1));
    }
    table = table.row(hdr);

    for r in 0..6 {
        let mut row = Row::new("mr_tr").keyed(r as u64 + 1).spacing(0, 2);
        row = row
            .label(
                Label::themed("rl", format!("{}", 1200 + r * 800))
                    .text_style(mono_bold(9, k.secondary)),
            )
            .width(Width::Fixed(54));
        for c in 0..8 {
            let idx = 0x0400 + (r * 12 + c) * 2;
            let orig_s = f.original.as_slice();
            let mod_s = f.modified.as_slice();
            let base = u16::from_be_bytes([orig_s[idx], orig_s[idx + 1]]) as f64 * 0.01;
            let donor = u16::from_be_bytes([mod_s[idx], mod_s[idx + 1]]) as f64 * 0.01;
            let delta = donor - base;
            let changed = delta.abs() > 0.001;
            let bg = if changed { k.warn_tint } else { k.surface };
            let fg = if changed { k.warn } else { k.muted };
            let txt = if changed {
                format!("{donor:.2} ({delta:+.2})")
            } else {
                format!("{donor:.2}")
            };
            row = row
                .card(
                    Card::new(
                        "cell",
                        Column::nested("mc")
                            .keyed(c as u64 + 1)
                            .align(Align::Center)
                            .label(Label::themed("v", txt).text_style(mono(9, fg))),
                    )
                    .style(CardStyle {
                        fill: Some(bg),
                        border: Some(if changed { k.warn } else { k.border_subtle }),
                        border_width: Some(1),
                        radius: Some(3),
                        padding: Some(3),
                        elevation: Some(0),
                        ..CardStyle::default()
                    }),
                )
                .width(Width::flex(1));
        }
        table = table.row(row);
    }

    let summary = Row::new("mr_sum")
        .spacing(0, 8)
        .card(bordered_card(
            "Stock",
            Column::nested("ms1")
                .spacing(8, 3)
                .label(Label::themed("t", "#1 Stock Baseline").text_style(sans_bold(11, k.ink)))
                .label(
                    Label::themed("v", format!("CRC32 0x{:08X}", f.original_crc32))
                        .text_style(mono(10, k.secondary)),
                ),
            k.bg,
            k.border,
            10,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "Donor",
            Column::nested("ms2")
                .spacing(0, 3)
                .label(Label::themed("t", "#2 Comparison ROM").text_style(sans_bold(11, k.ink)))
                .label(
                    Label::themed(
                        "v",
                        format!(
                            "CRC32 0x{:08X}  |  {} modified bytes",
                            f.modified_crc32, f.modified_byte_count
                        ),
                    )
                    .text_style(mono(10, k.warn)),
                ),
            k.bg,
            k.border,
            10,
            6,
        ))
        .width(Width::flex(1));

    modal_surface(
        "Multi-ROM Compare",
        Column::nested("mr_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "Multi-ROM Compare",
                Some(("Loaded Slots (2/4)", k.elevated, k.muted)),
                k,
            ))
            .separator(Separator::new("mr_div"))
            .column(
                Column::nested("mr_body")
                    .spacing(12, 8)
                    .row(slot_bar)
                    .card(bordered_card("Delta", table, k.bg, k.border, 6, 4))
                    .row(summary),
            ),
        k,
    )
}
