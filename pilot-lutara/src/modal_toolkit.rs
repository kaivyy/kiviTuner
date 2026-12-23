use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Column, Justify, Label,
    Row, Separator, TextInput, Width,
};

use crate::app::{PilotApp, ToolkitTab};
use crate::matrix::badge_chip;
use crate::theme::{
    bordered_card, input_surface, modal_surface, mono, sans, sans_bold, KiviTokens,
};

fn sidebar_tab(key: &'static str, label: &'static str, active: bool, k: KiviTokens) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(if active {
            sans_bold(11, k.accent)
        } else {
            sans(11, k.secondary)
        })
        .style(ButtonStyle {
            fill: Some(if active { k.accent_tint } else { k.bg }),
            foreground: Some(if active { k.accent } else { k.secondary }),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            border: Some(if active { k.accent_border } else { k.bg }),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((10, 6)),
            ..ButtonStyle::default()
        })
}

fn boxed_field(
    idx: u64,
    key: &'static str,
    label: &'static str,
    value: &str,
    placeholder: &'static str,
    k: KiviTokens,
) -> Card {
    Card::new(
        label,
        Column::nested("tk_f_col").keyed(idx).row(
            Row::new("tk_inputs")
                .keyed(idx)
                .align(Align::Center)
                .spacing(0, 8)
                .label(Label::themed("lbl", label).text_style(sans(10, k.secondary)))
                .width(Width::Fixed(92))
                .text_input(
                    TextInput::new(key, label, value)
                        .placeholder(placeholder)
                        .hide_label(true)
                        .surface(input_surface(k)),
                )
                .width(Width::flex(1)),
        ),
    )
    .style(CardStyle {
        fill: Some(k.bg),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(5),
        padding: Some(6),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

pub fn toolkit_modal(app: &PilotApp, k: KiviTokens) -> Card {
    let tab = app.toolkit_tab;
    let tk = &app.toolkit;

    let close_btn = Button::themed("close", "Close")
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(11, k.secondary))
        .style(ButtonStyle {
            fill: Some(k.elevated),
            hover_fill: Some(k.border),
            border: Some(k.border),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((8, 3)),
            ..ButtonStyle::default()
        });

    let header = Row::new("modal_chrome")
        .align(Align::Center)
        .spacing(12, 8)
        .label(Label::themed("tk_title", "Engineering Toolkit").text_style(sans_bold(13, k.ink)))
        .width(Width::Content)
        .card(badge_chip(
            "tk_badge",
            "calculation only",
            k.elevated,
            k.muted,
        ))
        .width(Width::Content)
        .label(Label::themed("tk_sp", ""))
        .width(Width::flex(1))
        .button(close_btn)
        .width(Width::Content);

    let mut side = Column::nested("toolkit_tabs").spacing(10, 3);
    for t in ToolkitTab::ALL {
        side = side.button(sidebar_tab(t.key(), t.label(), t == tab, k));
    }

    let heading_text = tab.label().to_ascii_uppercase();
    let compute_label = match tab {
        ToolkitTab::FuelPulse => "Compute pulse width",
        ToolkitTab::AirMass => "Compute air mass",
        ToolkitTab::ThrottleFlow => "Compute throttle flow",
        ToolkitTab::Rescale => "Compute rescale factor",
        ToolkitTab::SparkTiming => "Compute MBT estimate",
        ToolkitTab::Torque => "Compute torque",
        ToolkitTab::Transients => "Compute transient enrich",
        ToolkitTab::Chemistry => "Compute AFR / lambda",
        ToolkitTab::Sensor => "Compute sensor curve",
        ToolkitTab::FlashChip => "Inspect ROM geometry",
        ToolkitTab::HitMap => "Summarize hit map",
        ToolkitTab::Dtc => "Scan fixture DTCs",
    };

    let grid_r1 = Row::new("tk_grid_1")
        .spacing(0, 8)
        .card(boxed_field(
            1,
            "air_mass",
            "Air mass (g)",
            &tk.air_mass_g,
            "0.15",
            k,
        ))
        .width(Width::flex(1))
        .card(boxed_field(
            2,
            "lambda",
            "Target lambda",
            &tk.target_lambda,
            "0.88",
            k,
        ))
        .width(Width::flex(1))
        .card(boxed_field(
            3,
            "battery",
            "Battery (V)",
            &tk.battery_v,
            "13.8",
            k,
        ))
        .width(Width::flex(1));

    let grid_r2 = Row::new("tk_grid_2")
        .spacing(0, 8)
        .card(boxed_field(
            4,
            "rail_dp",
            "Rail dP (kPa)",
            &tk.rail_dp_kpa,
            "300",
            k,
        ))
        .width(Width::flex(1))
        .card(boxed_field(
            5,
            "cycle_dt",
            "Cycle dt (s)",
            &tk.cycle_dt_s,
            "0.017",
            k,
        ))
        .width(Width::flex(1))
        .card(boxed_field(
            6,
            "fuel_type",
            "Fuel type",
            &tk.fuel_type,
            "E10",
            k,
        ))
        .width(Width::flex(1));

    let compute_btn = Button::themed("compute", compute_label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans_bold(11, k.accent_fg))
        .style(ButtonStyle {
            fill: Some(k.accent),
            foreground: Some(k.accent_fg),
            hover_fill: Some(k.accent.opacity(220)),
            hover_foreground: Some(k.accent_fg),
            border: Some(k.accent),
            border_width: Some(1),
            radius: Some(5),
            padding: Some((12, 6)),
            ..ButtonStyle::default()
        });

    let mut out_col = Column::nested("tk_out_col").spacing(10, 4).label(
        Label::themed("o1", &tk.output_line_1).text_style(if tk.computed {
            mono(11, k.ink)
        } else {
            sans(11, k.muted)
        }),
    );
    if !tk.output_line_2.is_empty() {
        out_col =
            out_col.label(Label::themed("o2", &tk.output_line_2).text_style(sans(10, k.secondary)));
    }

    let rhs = Column::nested("tk_rhs")
        .spacing(12, 10)
        .row(
            Row::new("tk_rhs_hdr")
                .align(Align::Center)
                .justify(Justify::Between)
                .label(Label::themed("tk_h", heading_text).text_style(sans_bold(12, k.ink)))
                .card(badge_chip(
                    "tk_cat",
                    tab.category(),
                    k.elevated,
                    k.secondary,
                ))
                .width(Width::Content),
        )
        .row(grid_r1)
        .row(grid_r2)
        .row(
            Row::new("tk_actions")
                .button(compute_btn)
                .width(Width::Content)
                .label(Label::themed("tk_sp2", ""))
                .width(Width::flex(1)),
        )
        .card(bordered_card(
            "Output",
            out_col,
            k.bg,
            if tk.computed {
                k.accent_border
            } else {
                k.border
            },
            10,
            6,
        ));

    let footer = Row::new("tk_footer")
        .align(Align::Center)
        .spacing(12, 5)
        .label(
            Label::themed(
                "tk_foot_l",
                "All calculations are read-only. Nothing here writes to a ROM, an ECU, or a file.",
            )
            .text_style(sans(10, k.muted)),
        );

    modal_surface(
        "Engineering Toolkit",
        Column::nested("tk_shell")
            .spacing(0, 0)
            .row(header)
            .separator(Separator::new("tk_div_top"))
            .row(
                Row::new("tk_split")
                    .align(Align::Stretch)
                    .spacing(0, 0)
                    .column(side)
                    .width(Width::Fixed(148))
                    .column(rhs)
                    .width(Width::flex(1)),
            )
            .separator(Separator::new("tk_div_bot"))
            .row(footer),
        k,
    )
}
