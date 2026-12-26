use lutara::{Align, Card, Column, Justify, Label, Row, Separator, TextInput, Width};

use super::chrome::{compact_header, tint_btn, ModalWindowCtx};
use crate::app::{DiffSourceMode, PilotApp};
use crate::theme::{
    action_btn, badge_chip, bordered_card, input_surface, modal_surface, mono, mono_bold, sans,
    sans_bold, segmented_btn, KiviTokens,
};

pub(super) fn bin_diff(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let f = &app.fixture;
    let is_other = app.domain.diff_target_doc_id.is_some();
    let is_session = !is_other && app.diff_source == DiffSourceMode::SessionShadow;
    let (clusters, changed_bytes, target_bytes, target_label) = app.compute_bindiff_view();
    let base_bytes = app.session.original().as_slice();
    let base_len = base_bytes.len();
    let total_clusters = clusters.len();
    let count_2d = clusters.iter().filter(|c| c.kind.contains("2D")).count();
    let count_1d = clusters.iter().filter(|c| c.kind.contains("1D")).count();
    let count_sc = clusters
        .iter()
        .filter(|c| c.kind.contains("Scalar"))
        .count();

    let mut max_delta = 0i32;
    let mut sum_delta = 0i64;
    for (&o, &m) in base_bytes.iter().zip(target_bytes.iter()) {
        if o != m {
            let d = (i32::from(m) - i32::from(o)).abs();
            max_delta = max_delta.max(d);
            sum_delta += i64::from(d);
        }
    }
    let mean_delta = if changed_bytes > 0 {
        sum_delta as f64 / changed_bytes as f64
    } else {
        0.0
    };

    let kpi = Row::new("bd_kpi")
        .spacing(0, 8)
        .card(bordered_card(
            "CHANGED BYTES",
            Column::nested("k1")
                .spacing(0, 4)
                .label(Label::themed("l", "CHANGED BYTES").text_style(sans_bold(9, k.muted)))
                .label(
                    Label::themed("v", format!("{changed_bytes} bytes"))
                        .text_style(mono_bold(17, k.ink)),
                ),
            k.bg,
            k.border,
            10,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "DIFF CLUSTERS",
            Column::nested("k2")
                .spacing(0, 4)
                .label(Label::themed("l", "DIFF CLUSTERS").text_style(sans_bold(9, k.muted)))
                .label(
                    Label::themed("v", format!("{total_clusters} regions"))
                        .text_style(mono_bold(17, k.accent)),
                ),
            k.bg,
            k.border,
            10,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "MAX DELTA",
            Column::nested("k3")
                .spacing(0, 4)
                .label(Label::themed("l", "MAX DELTA (ABS)").text_style(sans_bold(9, k.muted)))
                .label(
                    Label::themed("v", format!("{}", max_delta.abs()))
                        .text_style(mono_bold(17, k.warn)),
                ),
            k.bg,
            k.border,
            10,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "MEAN DELTA",
            Column::nested("k4")
                .spacing(0, 4)
                .label(Label::themed("l", "MEAN DELTA").text_style(sans_bold(9, k.muted)))
                .label(
                    Label::themed("v", format!("+{mean_delta:.1}")).text_style(mono_bold(17, k.ok)),
                ),
            k.bg,
            k.border,
            10,
            6,
        ))
        .width(Width::flex(1));

    let filters = Row::new("diff_filters")
        .align(Align::Center)
        .spacing(0, 6)
        .button(segmented_btn(
            "df_all",
            &format!("All Regions ({total_clusters})"),
            app.diff_filter == "all",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "df_2d",
            &format!("Tables 2D ({count_2d})"),
            app.diff_filter == "Table 2D",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "df_1d",
            &format!("Axes 1D ({count_1d})"),
            app.diff_filter == "Axis 1D",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "df_scalar",
            &format!("Scalars ({count_sc})"),
            app.diff_filter == "Scalar",
            false,
            k,
        ))
        .width(Width::Content)
        .row(
            Row::new("diff_search").text_input(
                TextInput::new("query", "Filter diffs", &app.diff_query)
                    .placeholder("Search addr:0x..., kind...")
                    .hide_label(true)
                    .surface(input_surface(k)),
            ),
        )
        .width(Width::flex(1));

    let q = app.diff_query.trim().to_ascii_lowercase();
    let mut rows = Column::nested("bd_rows").spacing(0, 5);
    let mut shown = 0usize;
    for (idx, cl) in clusters.iter().enumerate() {
        if app.diff_filter != "all" && cl.kind != app.diff_filter {
            continue;
        }
        let range = format!("0x{:04X}..0x{:04X}", cl.start, cl.end);
        if !q.is_empty()
            && !range.to_ascii_lowercase().contains(&q)
            && !cl.kind.to_ascii_lowercase().contains(&q)
            && !cl.label.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        shown += 1;
        rows = rows.card(bordered_card(
            "Cluster",
            Column::nested("diff_row_col").keyed(idx as u64 + 1).row(
                Row::new("diff_rows")
                    .keyed(idx as u64 + 1)
                    .align(Align::Center)
                    .spacing(0, 10)
                    .label(Label::themed("dr_r", range).text_style(mono_bold(11, k.accent)))
                    .width(Width::Fixed(130))
                    .label(Label::themed("dr_c", cl.kind).text_style(sans(11, k.secondary)))
                    .width(Width::Fixed(90))
                    .label(
                        Label::themed(
                            "dr_b",
                            format!(
                                "{} | {}B | max {} mean {:.1} | 0x{:02X}->0x{:02X}",
                                cl.label,
                                cl.changed_bytes,
                                cl.max_delta.abs(),
                                cl.mean_delta,
                                cl.first_old,
                                cl.first_new
                            ),
                        )
                        .text_style(mono(10, k.ink)),
                    )
                    .width(Width::flex(1))
                    .button(action_btn("diff_hex", "Hex", false, false, k))
                    .width(Width::Content)
                    .button(action_btn("diff_wave", "Wave", false, false, k))
                    .width(Width::Content),
            ),
            k.bg,
            k.border,
            6,
            6,
        ));
    }

    let sector_bar = bordered_card(
        "Sector",
        Column::nested("bd_sector_col").row(
            Row::new("bd_sector")
                .align(Align::Center)
                .justify(Justify::Between)
                .label(
                    Label::themed(
                        "bs_l",
                        "Differential Sector & Flash Silicon Preview (Read-Only)",
                    )
                    .text_style(sans_bold(11, k.ink)),
                )
                .card(badge_chip("bs_r", "No Hardware TX", k.elevated, k.muted))
                .width(Width::Content),
        ),
        k.surface,
        k.border,
        6,
        8,
    );

    let footer = Row::new("bd_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 5)
        .label(
            Label::themed(
                "bdf_l",
                format!(
                    "Base ROM: {base_len} bytes  |  Target: {target_label}  |  Showing {shown} of {total_clusters}"
                ),
            )
            .text_style(mono(10, k.muted)),
        );

    modal_surface(
        "Binary ROM Difference Analyzer",
        Column::nested("bd_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "Binary ROM Difference Analyzer",
                Some(("Gap Cluster: 4B", k.elevated, k.muted)),
                k,
            ))
            .separator(Separator::new("bd_div_top"))
            .column(
                Column::nested("bd_body")
                    .spacing(12, 8)
                    .label(
                        Label::themed(
                            "bd_sub",
                            "Identify modified calibration tables, axes, and scalar parameters between two ROMs.",
                        )
                        .text_style(sans(10, k.muted)),
                    )
                    .row(
                        Row::new("bd_vbf")
                            .align(Align::Center)
                            .spacing(0, 8)
                            .label(Label::themed("vl", "VBF").text_style(sans_bold(10, k.muted)))
                            .width(Width::Fixed(96))
                            .button(tint_btn("vbf_open", "Open .vbf (Locked)", false, true, k))
                            .width(Width::Content)
                            .button(tint_btn(
                                "vbf_exp",
                                "VBF Export (Read-Only)",
                                false,
                                true,
                                k,
                            ))
                            .width(Width::Content)
                            .button(tint_btn(
                                "cmp_up",
                                "Compare ROM (Locked)",
                                false,
                                true,
                                k,
                            ))
                            .width(Width::Content),
                    )
                    .row(
                        Row::new("bd_base")
                            .align(Align::Center)
                            .spacing(0, 8)
                            .label(
                                Label::themed("bl", "BASE ADDRESS")
                                    .text_style(sans_bold(10, k.muted)),
                            )
                            .width(Width::Fixed(96))
                            .label(
                                Label::themed("bv", "Workspace ROM 0x0000  |  Sample Stock vs Comparison")
                                    .text_style(mono(10, k.secondary)),
                            )
                            .width(Width::flex(1)),
                    )
                    .row(
                        Row::new("diff_source")
                            .align(Align::Center)
                            .spacing(0, 6)
                            .button(segmented_btn(
                                "ds_session",
                                &format!("Session Edits ({} B)", app.session.changed_byte_count()),
                                is_session,
                                false,
                                k,
                            ))
                            .width(Width::Content)
                            .button(segmented_btn(
                                "ds_donor",
                                &format!("Donor Fixture ({} B)", f.modified_byte_count),
                                !is_session && !is_other,
                                false,
                                k,
                            ))
                            .width(Width::Content)
                            .button(segmented_btn(
                                "ds_other",
                                &app.other_docs
                                    .first()
                                    .map(|d| format!("Open: {}", d.name))
                                    .unwrap_or_else(|| "Open ROM #2".to_owned()),
                                is_other,
                                app.other_docs.is_empty(),
                                k,
                            ))
                            .width(Width::Content),
                    )
                    .row(kpi)
                    .row(filters)
                    .column(rows)
                    .card(sector_bar),
            )
            .separator(Separator::new("bd_div_bot"))
            .row(footer),
        k,
    )
}
