use lutara::{Align, Card, Column, Justify, Label, Row, Separator, TextInput, Width};

use super::chrome::{compact_header, tint_btn, ModalWindowCtx};
use crate::app::PilotApp;
use crate::theme::{
    badge_chip, bordered_card, input_surface, modal_surface, mono, sans, KiviTokens,
};

fn edit_field(
    id: u64,
    key: &'static str,
    lbl: &'static str,
    val: &str,
    is_mono: bool,
    k: KiviTokens,
) -> Column {
    Column::nested("mp_edit")
        .keyed(id)
        .spacing(0, 3)
        .label(Label::themed("l", lbl).text_style(sans(10, k.secondary)))
        .text_input(
            TextInput::new(key, lbl, val)
                .hide_label(true)
                .text_style(if is_mono {
                    mono(11, k.ink)
                } else {
                    sans(11, k.ink)
                })
                .surface(input_surface(k)),
        )
}

pub(super) fn map_properties(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let draft = &app.parity.map_draft;
    let is_ro = !draft.creating_new
        && app
            .session
            .defs
            .get(app.selected_map)
            .is_some_and(|d| d.read_only);

    let mut body = Column::nested("mp_body")
        .spacing(12, 8)
        .row(
            Row::new("mp_r1")
                .spacing(0, 10)
                .column(edit_field(1, "name", "Name", &draft.name, false, k))
                .width(Width::flex(1))
                .column(edit_field(
                    2,
                    "category",
                    "Category",
                    &draft.category,
                    false,
                    k,
                ))
                .width(Width::flex(1)),
        )
        .row(
            Row::new("mp_r2")
                .spacing(0, 10)
                .column(edit_field(
                    3,
                    "address",
                    "Start Address (Hex)",
                    &draft.address_hex,
                    true,
                    k,
                ))
                .width(Width::flex(2))
                .column(edit_field(4, "rows", "Rows", &draft.rows, true, k))
                .width(Width::flex(1))
                .column(edit_field(5, "cols", "Cols", &draft.cols, true, k))
                .width(Width::flex(1)),
        )
        .row(
            Row::new("mp_r3")
                .align(Align::Center)
                .spacing(0, 10)
                .column(
                    Column::nested("mp_edit")
                        .keyed(6)
                        .spacing(0, 3)
                        .label(Label::themed("l", "Data Type").text_style(sans(10, k.secondary)))
                        .button(tint_btn(
                            "mp_cycle_dtype",
                            &format!("{:?} ({}-bit)", draft.dtype, draft.dtype.byte_size() * 8),
                            false,
                            false,
                            k,
                        )),
                )
                .width(Width::flex(1))
                .column(
                    Column::nested("mp_edit")
                        .keyed(7)
                        .spacing(0, 3)
                        .label(Label::themed("l", "Endianness").text_style(sans(10, k.secondary)))
                        .button(tint_btn(
                            "mp_toggle_endian",
                            &format!("{:?}", draft.endian),
                            false,
                            false,
                            k,
                        )),
                )
                .width(Width::flex(1)),
        )
        .row(
            Row::new("mp_r4")
                .spacing(0, 10)
                .column(edit_field(
                    8,
                    "equation",
                    "Scaling Equation",
                    &draft.equation,
                    true,
                    k,
                ))
                .width(Width::flex(2))
                .column(edit_field(9, "unit", "Unit", &draft.unit, false, k))
                .width(Width::flex(1))
                .column(edit_field(
                    10,
                    "decimals",
                    "Decimals",
                    &draft.decimals,
                    true,
                    k,
                ))
                .width(Width::flex(1)),
        );

    if let Some(ref fb) = draft.feedback {
        let (bg, fg) = if fb.is_error {
            (k.danger_tint, k.danger)
        } else {
            (k.ok_tint, k.ok)
        };
        body = body.card(badge_chip("mp_fb", &fb.message, bg, fg));
    }

    if let Some(ref rep) = app.session.xdf_report {
        let diag = rep
            .diagnostics
            .first()
            .cloned()
            .unwrap_or_else(|| "All structural validation checks passed.".to_owned());
        let diag_short: String = diag.chars().take(78).collect();
        body = body.card(bordered_card(
            "Validation",
            Column::nested("mp_val_col").label(
                Label::themed("mp_val_t", format!("{} | {diag_short}", rep.summary_line()))
                    .text_style(mono(10, k.secondary)),
            ),
            k.bg,
            k.border_subtle,
            6,
            4,
        ));
    }

    let badge = if draft.creating_new {
        ("NEW MAP", k.accent_tint, k.accent)
    } else if is_ro {
        ("READ-ONLY", k.warn_tint, k.warn)
    } else {
        ("EDITABLE", k.ok_tint, k.ok)
    };

    let footer = Row::new("mp_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 6)
        .label(
            Label::themed(
                "mp_note",
                "Validated against active ROM bounds before updating definitions.",
            )
            .text_style(sans(10, k.muted)),
        )
        .row(
            Row::new("mp_btns")
                .spacing(0, 6)
                .button(tint_btn("mp_new", "+ New Map", false, false, k))
                .width(Width::Content)
                .button(tint_btn(
                    "mp_save",
                    if draft.creating_new {
                        "Create Map"
                    } else {
                        "Save Definition"
                    },
                    true,
                    false,
                    k,
                ))
                .width(Width::Content),
        )
        .width(Width::Content);

    modal_surface(
        "Map Properties",
        Column::nested("mp_shell")
            .spacing(0, 0)
            .row(compact_header(ctx, "Map Properties", Some(badge), k))
            .separator(Separator::new("mp_div"))
            .column(body)
            .separator(Separator::new("mp_div_b"))
            .row(footer),
        k,
    )
}
