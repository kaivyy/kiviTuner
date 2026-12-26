use lutara::{Align, Card, CardStyle, Column, Label, Row, Separator, Width};

use super::chrome::{compact_header, tint_btn, ModalWindowCtx};
use crate::app::PilotApp;
use crate::theme::{
    badge_chip, bordered_card, modal_surface, mono, mono_bold, sans_bold, KiviTokens,
};

pub(super) fn multi_rom_compare(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let target_doc = app
        .domain
        .diff_target_doc_id
        .and_then(|id| app.other_docs.iter().find(|d| d.doc_id == id));
    let (target_bytes, target_name, target_id, target_rev) = match target_doc {
        Some(doc) => (
            doc.shadow().as_slice(),
            doc.name.as_str(),
            Some(doc.doc_id),
            doc.revision,
        ),
        None => (app.fixture.modified.as_slice(), "Donor Fixture", None, 0),
    };
    let cmp = app.compute_multi_rom_view(target_bytes, target_name, target_id, target_rev);

    let slot_bar = Row::new("mr_slots")
        .align(Align::Center)
        .spacing(0, 6)
        .card(badge_chip(
            "mr_s1",
            &format!("#1 {}", app.session.name),
            k.accent_tint,
            k.accent,
        ))
        .width(Width::Content)
        .card(badge_chip(
            "mr_s2",
            &format!("#2 {}", cmp.target_name),
            k.elevated,
            k.secondary,
        ))
        .width(Width::Content)
        .label(Label::themed("mr_sp", ""))
        .width(Width::flex(1))
        .button(tint_btn(
            "mr_toggle_target",
            if target_doc.is_some() {
                "Use Donor"
            } else {
                "Use Open ROM"
            },
            false,
            app.other_docs.is_empty(),
            k,
        ))
        .width(Width::Content);

    let mut table = Column::nested("mr_tbl").spacing(0, 2);
    if cmp.rows.is_empty() {
        table = table.label(
            Label::themed("mr_empty", "No mapped table selected for matrix slice.")
                .text_style(mono(10, k.muted)),
        );
    } else {
        let mut hdr = Row::new("mr_th").spacing(0, 2);
        hdr = hdr
            .label(Label::themed("rh", "AXIS").text_style(mono_bold(9, k.muted)))
            .width(Width::Fixed(54));
        for (c, label) in cmp.col_headers.iter().enumerate() {
            let ckey = match c {
                0 => "ch0",
                1 => "ch1",
                2 => "ch2",
                3 => "ch3",
                4 => "ch4",
                5 => "ch5",
                6 => "ch6",
                _ => "ch7",
            };
            hdr = hdr
                .label(Label::themed(ckey, label.clone()).text_style(mono_bold(9, k.muted)))
                .width(Width::flex(1));
        }
        table = table.row(hdr);

        for (r, cells) in cmp.rows.iter().enumerate() {
            let mut row = Row::new("mr_tr").keyed(r as u64 + 1).spacing(0, 2);
            row = row
                .label(
                    Label::themed("rl", cmp.row_headers.get(r).cloned().unwrap_or_default())
                        .text_style(mono_bold(9, k.secondary)),
                )
                .width(Width::Fixed(54));
            for (c, &(val, delta, changed)) in cells.iter().enumerate() {
                let bg = if changed { k.warn_tint } else { k.surface };
                let fg = if changed { k.warn } else { k.muted };
                let txt = if changed {
                    format!("{val:.2} ({delta:+.2})")
                } else {
                    format!("{val:.2}")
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
    }

    let summary = Row::new("mr_sum")
        .spacing(0, 8)
        .card(bordered_card(
            "Active",
            Column::nested("ms1")
                .spacing(8, 3)
                .label(
                    Label::themed("t", format!("#1 {}", app.session.name))
                        .text_style(sans_bold(11, k.ink)),
                )
                .label(
                    Label::themed(
                        "v",
                        format!(
                            "CRC32 0x{:08X}  |  {}",
                            app.session.original_crc32(),
                            cmp.map_name
                        ),
                    )
                    .text_style(mono(10, k.secondary)),
                ),
            k.bg,
            k.border,
            10,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "Comparison",
            Column::nested("ms2")
                .spacing(0, 3)
                .label(
                    Label::themed("t", format!("#2 {}", cmp.target_name))
                        .text_style(sans_bold(11, k.ink)),
                )
                .label(
                    Label::themed(
                        "v",
                        format!(
                            "CRC32 0x{:08X}  |  {} B / {} regions",
                            cmp.target_crc32, cmp.total_changed_bytes, cmp.total_regions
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

    let slots_loaded = app.other_docs.len() + 1;
    modal_surface(
        "Multi-ROM Compare",
        Column::nested("mr_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "Multi-ROM Compare",
                Some((
                    if slots_loaded > 1 {
                        "kivi-diff Live"
                    } else {
                        "kivi-diff Donor"
                    },
                    k.elevated,
                    k.muted,
                )),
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
