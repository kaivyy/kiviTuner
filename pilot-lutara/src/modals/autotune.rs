use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, Column, Icon, Justify, Label, Row,
    Separator, Width,
};

use super::chrome::{modal_header_row, ModalWindowCtx};
use crate::app::{AutotuneFilter, PilotApp};
use crate::icons;
use crate::theme::{
    badge_chip, bordered_card, modal_surface, mono, mono_bold, sans, sans_bold, segmented_btn,
    KiviTokens,
};

#[derive(Clone, Copy)]
struct RecRow {
    coord: &'static str,
    current: &'static str,
    target_afr: &'static str,
    mean_afr: &'static str,
    std_dev: &'static str,
    proposed: &'static str,
    delta_pct: &'static str,
    samples: &'static str,
    status: &'static str,
    kind: AutotuneFilter,
    eligible_idx: Option<u8>,
}

const ROWS: [RecRow; 8] = [
    RecRow {
        coord: "2400 RPM · 60 kPa",
        current: "19.84",
        target_afr: "14.20",
        mean_afr: "14.68",
        std_dev: "0.14",
        proposed: "20.51",
        delta_pct: "+3.4%",
        samples: "18",
        status: "Eligible",
        kind: AutotuneFilter::Eligible,
        eligible_idx: Some(0),
    },
    RecRow {
        coord: "2800 RPM · 80 kPa",
        current: "23.20",
        target_afr: "13.60",
        mean_afr: "14.12",
        std_dev: "0.19",
        proposed: "24.09",
        delta_pct: "+3.8%",
        samples: "15",
        status: "Eligible",
        kind: AutotuneFilter::Eligible,
        eligible_idx: Some(1),
    },
    RecRow {
        coord: "3400 RPM · 100 kPa",
        current: "26.56",
        target_afr: "12.80",
        mean_afr: "12.49",
        std_dev: "0.16",
        proposed: "25.92",
        delta_pct: "-2.4%",
        samples: "14",
        status: "Eligible",
        kind: AutotuneFilter::Eligible,
        eligible_idx: Some(2),
    },
    RecRow {
        coord: "4000 RPM · 120 kPa",
        current: "29.92",
        target_afr: "12.50",
        mean_afr: "12.81",
        std_dev: "0.12",
        proposed: "30.66",
        delta_pct: "+2.5%",
        samples: "12",
        status: "Eligible",
        kind: AutotuneFilter::Eligible,
        eligible_idx: Some(3),
    },
    RecRow {
        coord: "4800 RPM · 140 kPa",
        current: "33.28",
        target_afr: "12.20",
        mean_afr: "12.39",
        std_dev: "0.21",
        proposed: "33.80",
        delta_pct: "+1.6%",
        samples: "11",
        status: "Eligible",
        kind: AutotuneFilter::Eligible,
        eligible_idx: Some(4),
    },
    RecRow {
        coord: "5600 RPM · 160 kPa",
        current: "36.92",
        target_afr: "11.80",
        mean_afr: "13.05",
        std_dev: "0.29",
        proposed: "38.77",
        delta_pct: "+5.0%",
        samples: "9",
        status: "Clamped",
        kind: AutotuneFilter::Clamped,
        eligible_idx: None,
    },
    RecRow {
        coord: "6800 RPM · 160 kPa",
        current: "38.60",
        target_afr: "11.60",
        mean_afr: "11.90",
        std_dev: "0.64",
        proposed: "38.60",
        delta_pct: "0.0%",
        samples: "2",
        status: "Insufficient",
        kind: AutotuneFilter::Insufficient,
        eligible_idx: None,
    },
    RecRow {
        coord: "1600 RPM · 40 kPa",
        current: "16.48",
        target_afr: "14.70",
        mean_afr: "14.69",
        std_dev: "0.08",
        proposed: "16.48",
        delta_pct: "0.0%",
        samples: "16",
        status: "On Target",
        kind: AutotuneFilter::OnTarget,
        eligible_idx: None,
    },
];

pub(super) fn autotune_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let selected_count = (app.autotune_selected_mask & 0b0001_1111).count_ones();

    let lead = Row::new("at_lead")
        .align(Align::Center)
        .spacing(0, 8)
        .icon(Icon::from_source("at_ic", "", icons::sliders(15)).color(k.accent))
        .width(Width::Fixed(18))
        .label(Label::themed("at_t", "AFR Auto-Tune Assistant").text_style(sans_bold(13, k.ink)))
        .width(Width::Content)
        .card(badge_chip(
            "at_b",
            if app.parity.autotune_report.is_some() {
                "VeAutoTuneEngine (live offline)"
            } else {
                "Main Fuel Injection"
            },
            k.elevated,
            k.secondary,
        ))
        .width(Width::Content);
    let trail = Row::new("at_trail").button(
        Button::themed("at_reanalyze", "Re-analyze")
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Compact)
            .text_style(sans_bold(10, k.accent))
            .style(ButtonStyle {
                fill: Some(k.accent_tint),
                foreground: Some(k.accent),
                hover_fill: Some(k.accent_border),
                hover_foreground: Some(k.ink),
                border: Some(k.accent_border),
                border_width: Some(1),
                radius: Some(4),
                padding: Some((8, 4)),
                ..ButtonStyle::default()
            }),
    );
    let hdr = modal_header_row(ctx, lead, Some(trail), k);

    let sub_text = if let Some(ref rep) = app.parity.autotune_report {
        format!(
            "VeAutoTuneEngine offline · Scanned: {} frames ({} valid, {} eligible · cold {} / dTPS {} / DFCO {})",
            rep.scanned_frames,
            rep.valid_frames,
            rep.eligible_count,
            rep.cold_rejected,
            rep.transient_rejected,
            rep.fuel_cut_rejected
        )
    } else {
        "Statistical closed-loop AFR analysis · Click Re-analyze to run kivi_physics::autotune offline".to_owned()
    };
    let sub = Label::themed("at_sub", sub_text).text_style(sans(10, k.muted));

    let policy_banner = bordered_card(
        "Safety policy",
        Column::nested("at_pol")
            .spacing(0, 2)
            .row(
                Row::new("at_pol_r")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .icon(Icon::from_source("at_si", "", icons::shield_check(14)).color(k.warn))
                    .width(Width::Fixed(16))
                    .label(
                        Label::themed(
                            "at_pt",
                            "Auto-Tune Apply Hard-Blocked (Read-Only Pilot · Phase 1D.3 Safety Policy)",
                        )
                        .text_style(sans_bold(11, k.warn)),
                    )
                    .width(Width::flex(1)),
            )
            .label(
                Label::themed(
                    "at_pd",
                    "Grade: Preview  |  Edit: Blocked in 6B-0C  |  Hardware Flash: Locked (no live ECU/serial I/O).",
                )
                .text_style(sans(10, k.secondary)),
            ),
        k.warn_tint,
        k.warn.opacity(110),
        8,
        6,
    );

    let rejections = Row::new("at_rej")
        .align(Align::Center)
        .spacing(0, 6)
        .label(Label::themed("rl", "Filter Rejections:").text_style(sans_bold(10, k.secondary)))
        .width(Width::Content)
        .card(badge_chip("r1", "Cold Engine: 6", k.elevated, k.ink))
        .width(Width::Content)
        .card(badge_chip("r2", "Transient dTPS: 9", k.elevated, k.ink))
        .width(Width::Content)
        .card(badge_chip("r3", "Fuel Cut: 4", k.elevated, k.ink))
        .width(Width::Content)
        .card(badge_chip("r4", "Out of Bounds: 3", k.elevated, k.ink))
        .width(Width::Content)
        .card(badge_chip("r5", "Stale/Fault: 2", k.elevated, k.ink))
        .width(Width::Content)
        .label(Label::themed("rsp", ""))
        .width(Width::flex(1));

    let filters = Row::new("autotune_filters")
        .align(Align::Center)
        .spacing(0, 4)
        .label(Label::themed("fl", "Filter:").text_style(sans(10, k.muted)))
        .width(Width::Content)
        .button(segmented_btn(
            "at_all",
            "All (8)",
            app.autotune_filter == AutotuneFilter::All,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "at_elig",
            "Eligible (5)",
            app.autotune_filter == AutotuneFilter::Eligible,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "at_clamp",
            "Clamped (1)",
            app.autotune_filter == AutotuneFilter::Clamped,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "at_insuf",
            "Insufficient (1)",
            app.autotune_filter == AutotuneFilter::Insufficient,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "at_ontgt",
            "On Target (1)",
            app.autotune_filter == AutotuneFilter::OnTarget,
            false,
            k,
        ))
        .width(Width::Content)
        .label(Label::themed("fsp", ""))
        .width(Width::flex(1))
        .button(segmented_btn(
            "at_sel_all",
            "Select All Eligible",
            false,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "at_desel_all",
            "Deselect All",
            false,
            selected_count == 0,
            k,
        ))
        .width(Width::Content);

    let th = Row::new("at_th")
        .align(Align::Center)
        .spacing(4, 6)
        .label(Label::themed("h0", "Sel").text_style(sans_bold(10, k.muted)))
        .width(Width::Fixed(42))
        .label(Label::themed("h1", "Coordinate").text_style(sans_bold(10, k.muted)))
        .width(Width::flex(2))
        .label(Label::themed("h2", "Current").text_style(sans_bold(10, k.muted)))
        .width(Width::Fixed(62))
        .label(Label::themed("h3", "Target").text_style(sans_bold(10, k.muted)))
        .width(Width::Fixed(58))
        .label(Label::themed("h4", "Mean AFR").text_style(sans_bold(10, k.muted)))
        .width(Width::Fixed(64))
        .label(Label::themed("h5", "Std").text_style(sans_bold(10, k.muted)))
        .width(Width::Fixed(46))
        .label(Label::themed("h6", "Proposed").text_style(sans_bold(10, k.muted)))
        .width(Width::Fixed(66))
        .label(Label::themed("h7", "Delta %").text_style(sans_bold(10, k.muted)))
        .width(Width::Fixed(58))
        .label(Label::themed("h8", "Samples").text_style(sans_bold(10, k.muted)))
        .width(Width::Fixed(54))
        .label(Label::themed("h9", "Status").text_style(sans_bold(10, k.muted)))
        .width(Width::Fixed(86));

    let mut table = Column::nested("at_table")
        .spacing(0, 2)
        .row(th)
        .separator(Separator::new("at_td"));
    let live_rows = app.parity.autotune_report.as_ref().map(|r| &r.rows);
    let display_count = live_rows.map_or(ROWS.len(), |r| r.len());
    for idx in 0..display_count {
        let (
            coord,
            current,
            target_afr,
            mean_afr,
            std_dev,
            proposed,
            delta_pct,
            samples,
            status,
            kind,
            eligible_idx,
        ) = if let Some(rows) = live_rows {
            let r = &rows[idx];
            (
                r.coord.clone(),
                format!("{:.2}", r.current),
                format!("{:.2}", r.target_afr),
                format!("{:.2}", r.mean_afr),
                format!("{:.2}", r.std_dev),
                format!("{:.2}", r.proposed),
                format!("{:+.1}%", r.delta_pct),
                r.samples.to_string(),
                r.status,
                r.kind,
                (r.kind == AutotuneFilter::Eligible).then_some(idx as u8),
            )
        } else {
            let r = ROWS[idx];
            (
                r.coord.to_owned(),
                r.current.to_owned(),
                r.target_afr.to_owned(),
                r.mean_afr.to_owned(),
                r.std_dev.to_owned(),
                r.proposed.to_owned(),
                r.delta_pct.to_owned(),
                r.samples.to_owned(),
                r.status,
                r.kind,
                r.eligible_idx,
            )
        };
        if app.autotune_filter != AutotuneFilter::All && kind != app.autotune_filter {
            continue;
        }
        let checked =
            eligible_idx.is_some_and(|b| (app.autotune_selected_mask & (1u8 << b.min(7))) != 0);
        let (st_bg, st_fg) = match kind {
            AutotuneFilter::Eligible => (k.ok_tint, k.ok),
            AutotuneFilter::Clamped => (k.warn_tint, k.warn),
            AutotuneFilter::Insufficient => (k.danger_tint, k.danger),
            _ => (k.elevated, k.secondary),
        };
        let d_col = if delta_pct.starts_with('+') {
            k.ok
        } else if delta_pct.starts_with('-') {
            k.danger
        } else {
            k.muted
        };
        let check_btn = Button::themed("at_chk", if checked { "[x]" } else { "[ ]" })
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Compact)
            .text_style(mono_bold(10, if checked { k.accent } else { k.muted }))
            .style(ButtonStyle {
                fill: Some(if checked { k.accent_tint } else { k.bg }),
                foreground: Some(if checked { k.accent } else { k.muted }),
                disabled_fill: Some(k.bg),
                disabled_foreground: Some(k.border_strong),
                border_width: Some(0),
                radius: Some(4),
                padding: Some((4, 2)),
                ..ButtonStyle::default()
            })
            .disabled(eligible_idx.is_none());

        table = table.row(
            Row::new("autotune_rows")
                .keyed(eligible_idx.map_or(100 + idx as u64, |b| b as u64 + 1))
                .align(Align::Center)
                .spacing(3, 6)
                .button(check_btn)
                .width(Width::Fixed(42))
                .label(Label::themed("c1", coord).text_style(sans(11, k.ink)))
                .width(Width::flex(2))
                .label(Label::themed("c2", current).text_style(mono(10, k.muted)))
                .width(Width::Fixed(62))
                .label(Label::themed("c3", target_afr).text_style(mono(10, k.secondary)))
                .width(Width::Fixed(58))
                .label(Label::themed("c4", mean_afr).text_style(mono_bold(10, k.ink)))
                .width(Width::Fixed(64))
                .label(Label::themed("c5", std_dev).text_style(mono(10, k.muted)))
                .width(Width::Fixed(46))
                .label(Label::themed("c6", proposed).text_style(mono_bold(10, k.warn)))
                .width(Width::Fixed(66))
                .label(Label::themed("c7", delta_pct).text_style(mono_bold(10, d_col)))
                .width(Width::Fixed(58))
                .label(Label::themed("c8", samples).text_style(mono(10, k.secondary)))
                .width(Width::Fixed(54))
                .card(badge_chip("c9", status, st_bg, st_fg))
                .width(Width::Fixed(86)),
        );
    }

    let table_card = bordered_card("Recommendations", table, k.bg, k.border, 8, 6);

    let footer = Row::new("at_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 8)
        .column(
            Column::nested("at_fs")
                .spacing(0, 1)
                .label(
                    Label::themed(
                        "at_fc",
                        format!("Selected for Review: {selected_count} of 5 eligible cells  ·  Change Range: -2.4% .. +3.8%"),
                    )
                    .text_style(sans_bold(11, k.ink)),
                )
                .label(
                    Label::themed(
                        "at_fn",
                        "Live ECU auto-apply hard-blocked (Phase 1D.3 safety policy); offline Re-analyze active.",
                    )
                    .text_style(sans(10, k.muted)),
                ),
        )
        .width(Width::flex(1))
        .row(
            Row::new("at_fb")
                .spacing(0, 6)
                .button(
                    Button::themed("at_apply", "Review & Apply (Locked)")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Compact)
                        .text_style(sans_bold(11, k.warn))
                        .style(ButtonStyle {
                            fill: Some(k.warn_tint),
                            disabled_fill: Some(k.warn_tint),
                            disabled_foreground: Some(k.warn),
                            border: Some(k.warn.opacity(110)),
                            border_width: Some(1),
                            radius: Some(6),
                            padding: Some((12, 6)),
                            ..ButtonStyle::default()
                        })
                        .disabled(true),
                )
                .width(Width::Content),
        )
        .width(Width::Content);

    modal_surface(
        "AFR Auto-Tune Assistant",
        Column::nested("at_shell")
            .spacing(0, 0)
            .row(hdr)
            .separator(Separator::new("at_d1"))
            .column(
                Column::nested("at_body")
                    .spacing(12, 8)
                    .label(sub)
                    .card(policy_banner)
                    .row(rejections)
                    .row(filters)
                    .card(table_card),
            )
            .separator(Separator::new("at_d2"))
            .row(footer),
        k,
    )
}
