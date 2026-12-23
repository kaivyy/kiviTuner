use lutara::{Align, Card, Column, Justify, Label, Row, Separator, Width};

use super::chrome::{compact_header, tint_btn, ModalWindowCtx};
use crate::app::PilotApp;
use crate::theme::{bordered_card, modal_surface, mono, sans, KiviTokens};

pub(super) fn map_properties(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let def = app
        .session
        .defs
        .get(app.selected_map)
        .unwrap_or(&app.fixture.defs[0]);
    let field = |id: u64, lbl: &'static str, val: String, is_mono: bool| {
        Column::nested("mp_f")
            .keyed(id)
            .spacing(0, 3)
            .label(Label::themed("l", lbl).text_style(sans(10, k.secondary)))
            .card(bordered_card(
                lbl,
                Column::nested("fv")
                    .keyed(id)
                    .label(Label::themed("v", val).text_style(if is_mono {
                        mono(11, k.ink)
                    } else {
                        sans(11, k.ink)
                    })),
                k.bg,
                k.border,
                6,
                6,
            ))
    };

    let body = Column::nested("mp_body")
        .spacing(12, 8)
        .row(
            Row::new("mp_r1")
                .spacing(0, 10)
                .column(field(1, "Name", def.name.clone(), false))
                .width(Width::flex(1))
                .column(field(2, "Category", def.category.clone(), false))
                .width(Width::flex(1)),
        )
        .row(
            Row::new("mp_r2")
                .spacing(0, 10)
                .column(field(
                    3,
                    "Start Address (Hex)",
                    format!("0x{:04X}", def.address),
                    true,
                ))
                .width(Width::flex(2))
                .column(field(4, "Rows", def.rows.to_string(), true))
                .width(Width::flex(1))
                .column(field(5, "Cols", def.cols.to_string(), true))
                .width(Width::flex(1)),
        )
        .row(
            Row::new("mp_r3")
                .spacing(0, 10)
                .column(field(
                    6,
                    "Data Type",
                    format!("{:?} (16-bit)", def.dtype),
                    true,
                ))
                .width(Width::flex(1))
                .column(field(
                    7,
                    "Endianness",
                    format!("{:?}  |  Row-Major", def.endian),
                    false,
                ))
                .width(Width::flex(1)),
        )
        .row(
            Row::new("mp_r4")
                .spacing(0, 10)
                .column(field(8, "Major Stride (bits)", "0".into(), true))
                .width(Width::flex(1))
                .column(field(9, "Minor Stride (bits)", "0".into(), true))
                .width(Width::flex(1))
                .column(field(
                    10,
                    "Scaling Equation",
                    def.scaling.equation.clone(),
                    true,
                ))
                .width(Width::flex(2))
                .column(field(
                    11,
                    "Decimals",
                    def.scaling.decimals.to_string(),
                    true,
                ))
                .width(Width::flex(1)),
        )
        .row(
            Row::new("mp_r5")
                .spacing(0, 10)
                .column(field(
                    12,
                    "Engineering Unit",
                    def.scaling.unit.clone(),
                    false,
                ))
                .width(Width::flex(1))
                .column(field(13, "Unique ID (optional)", "auto".into(), true))
                .width(Width::flex(1))
                .column(field(14, "Visibility Level (0-10)", "0".into(), true))
                .width(Width::flex(1)),
        )
        .row(
            Row::new("mp_r6")
                .spacing(0, 10)
                .column(field(15, "Fine Step", "Auto".into(), false))
                .width(Width::flex(1))
                .column(field(16, "Coarse Step", "Auto (10x)".into(), false))
                .width(Width::flex(1))
                .column(field(
                    17,
                    "Flags",
                    if def.read_only {
                        "Read-Only (locked by validator)".into()
                    } else {
                        "Editable (offline shadow RAM)".into()
                    },
                    false,
                ))
                .width(Width::flex(2)),
        );

    let body = if let Some(ref rep) = app.session.xdf_report {
        let diag = rep
            .diagnostics
            .first()
            .cloned()
            .unwrap_or_else(|| "All structural validation checks passed.".to_owned());
        let diag_short: String = diag.chars().take(78).collect();
        body.row(
            Row::new("mp_diag")
                .spacing(0, 10)
                .column(field(
                    18,
                    "Import Validation",
                    format!("{}  |  {diag_short}", rep.summary_line()),
                    true,
                ))
                .width(Width::flex(1)),
        )
    } else {
        body
    };

    let footer = Row::new("mp_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 6)
        .label(
            Label::themed(
                "mp_note",
                "Definition metadata is read-only; cell values edit offline shadow RAM.",
            )
            .text_style(sans(10, k.muted)),
        )
        .row(
            Row::new("mp_btns")
                .spacing(0, 6)
                .button(tint_btn(
                    "mp_save",
                    "Save Parameter (Locked)",
                    true,
                    true,
                    k,
                ))
                .width(Width::Content),
        )
        .width(Width::Content);

    modal_surface(
        "Map Properties",
        Column::nested("mp_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "Map Properties",
                Some(("READ-ONLY", k.elevated, k.muted)),
                k,
            ))
            .separator(Separator::new("mp_div"))
            .column(body)
            .separator(Separator::new("mp_div_b"))
            .row(footer),
        k,
    )
}
