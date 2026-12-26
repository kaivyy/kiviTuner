use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Column, Justify, Label,
    Row, Width,
};

use crate::app::{PilotApp, TelemetryScenario, TelemetryViewMode};
use crate::theme::{
    badge_chip, bordered_card, mono, mono_bold, sans, sans_bold, segmented_btn, KiviTokens,
};

use super::chrome::{modal_header_row, ModalWindowCtx};
use super::telemetry_canvas::{
    afr_lambda_bar, arc_tachometer, format_commas, progress_bar, scenario_frame, shift_led_bar,
    track_tachometer, trend_oscilloscope, REDLINE_RPM,
};

fn disabled_logger_btn(key: &'static str, label: &'static str, k: KiviTokens) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(10, k.muted))
        .style(ButtonStyle {
            fill: Some(k.bg),
            foreground: Some(k.muted),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            border: Some(k.border),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((8, 4)),
            ..ButtonStyle::default()
        })
        .disabled(true)
}

pub fn telemetry_modal(
    app: &PilotApp,
    ctx: ModalWindowCtx,
    width: u16,
    height: u16,
    k: KiviTokens,
) -> Card {
    let mut f = scenario_frame(app.telemetry_scenario);
    let live_sim_tick = app
        .parity
        .hw_sim
        .state
        .is_connected()
        .then_some(app.parity.last_sim_tick)
        .flatten();
    if let Some(tick) = live_sim_tick {
        f.label = "SIM BUS · LIVE";
        f.stream_label = "Stream: Offline Simulator Tick (No Physical ECU)";
        f.rpm = tick.rpm;
        f.peak_rpm = f.peak_rpm.max(tick.rpm);
        f.tps = tick.tps_pct;
        f.map_kpa = tick.map_kpa;
        f.afr = tick.afr;
        f.ect_c = tick.ect_c;
        f.batt_v = tick.batt_v;
        f.seq = tick.seq as u32;
        f.low_volt = tick.batt_v < 12.2;
        f.overheat = tick.ect_c > 105.0;
        f.cel = false;
        f.limp = false;
        f.stale = false;
        f.comm_fault = false;
    }
    let is_boost = f.map_kpa > 105.0;
    let is_shift = f.rpm >= REDLINE_RPM;
    let (afr_tag, afr_bg, afr_fg) = if f.afr <= 14.3 {
        ("RICH", k.accent_tint, k.accent)
    } else if f.afr >= 15.1 {
        ("LEAN", k.danger_tint, k.danger)
    } else {
        ("STOICH", k.ok_tint, k.ok)
    };

    let lead = Row::new("tel_lead")
        .align(Align::Center)
        .spacing(0, 8)
        .label(
            Label::themed("tel_title", "ECU Telemetry Replay (Offline)")
                .text_style(sans_bold(13, k.ink)),
        )
        .width(Width::Content)
        .card(badge_chip(
            "tel_src_badge",
            f.label,
            k.accent_tint,
            k.accent,
        ))
        .width(Width::Content);
    let header = modal_header_row(ctx, lead, None, k);

    // Scenario bar (compact top pill strip matching INACTIVE/Playback slot)
    let mut scenario_pills = Row::new("telemetry_controls")
        .align(Align::Center)
        .spacing(0, 4);
    for sc in TelemetryScenario::ALL {
        let active = app.telemetry_scenario == sc;
        scenario_pills = scenario_pills
            .button(segmented_btn(sc.key(), sc.label(), active, false, k))
            .width(Width::Content);
    }

    let status_strip = Row::new("tel_status_strip")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(8, 8)
        .row(
            Row::new("tel_left_status")
                .align(Align::Center)
                .spacing(0, 6)
                .card(badge_chip(
                    "tel_mode_pill",
                    if f.low_volt || f.overheat {
                        "FAULT REPLAY"
                    } else if app.parity.hw_sim.state.is_connected() {
                        "SIM BUS · 20Hz"
                    } else {
                        "REPLAY · 20Hz"
                    },
                    if f.low_volt || f.overheat {
                        k.danger_tint
                    } else if app.parity.hw_sim.state.is_connected() {
                        k.accent_tint
                    } else {
                        k.ok_tint
                    },
                    if f.low_volt || f.overheat {
                        k.danger
                    } else if app.parity.hw_sim.state.is_connected() {
                        k.accent
                    } else {
                        k.ok
                    },
                ))
                .width(Width::Content)
                .label(
                    Label::themed(
                        "tel_driver",
                        if app.parity.hw_sim.state.is_connected() {
                            "Simulated Bus (No Physical ECU)"
                        } else {
                            "Offline Replay (No Serial I/O)"
                        },
                    )
                    .text_style(sans(10, k.muted)),
                )
                .width(Width::Content),
        )
        .width(Width::flex(1))
        .row(
            Row::new("tel_sim_btns")
                .align(Align::Center)
                .spacing(0, 4)
                .button(segmented_btn(
                    "sim_connect",
                    if app.parity.hw_sim.state.is_connected() {
                        "Connected"
                    } else {
                        "Connect Sim"
                    },
                    app.parity.hw_sim.state.is_connected(),
                    app.parity.hw_sim.state.is_connected(),
                    k,
                ))
                .width(Width::Content)
                .button(segmented_btn(
                    "sim_step",
                    "Step Sim",
                    false,
                    !app.parity.hw_sim.state.is_connected(),
                    k,
                ))
                .width(Width::Content)
                .button(segmented_btn(
                    "sim_disconnect",
                    "Disconnect",
                    false,
                    !app.parity.hw_sim.state.is_connected(),
                    k,
                ))
                .width(Width::Content),
        )
        .width(Width::Content)
        .row(scenario_pills)
        .width(Width::Content);

    // Left Wing Pods (3 recessed cards, balanced height with center Hero Gauge)
    let left_wing = Column::nested("tel_left_wing")
        .spacing(0, 8)
        .card(bordered_card(
            "Throttle (TPS)",
            Column::nested("lw_tps")
                .spacing(6, 10)
                .row(
                    Row::new("tps_hdr")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(Label::themed("l", "Throttle (TPS)").text_style(sans(10, k.muted)))
                        .label(
                            Label::themed("v", format!("{:.1}%", f.tps))
                                .text_style(mono_bold(12, k.ink)),
                        ),
                )
                .custom(progress_bar("tps_bar", f.tps / 100.0, k.accent, k)),
            k.surface,
            k.border,
            10,
            6,
        ))
        .card(bordered_card(
            "MAP Pressure",
            Column::nested("lw_map")
                .spacing(6, 10)
                .row(
                    Row::new("map_hdr")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(Label::themed("l", "MAP Pressure").text_style(sans(10, k.muted)))
                        .card(badge_chip(
                            "map_boost",
                            if is_boost { "BOOST" } else { "VAC" },
                            if is_boost { k.warn_tint } else { k.elevated },
                            if is_boost { k.warn } else { k.muted },
                        ))
                        .width(Width::Content),
                )
                .row(
                    Row::new("map_val")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(
                            Label::themed("v", format!("{:.1}", f.map_kpa))
                                .text_style(mono_bold(18, k.ink)),
                        )
                        .label(Label::themed("u", "kPa").text_style(sans(10, k.muted))),
                ),
            k.surface,
            k.border,
            10,
            6,
        ))
        .card(bordered_card(
            "Injector PW",
            Column::nested("lw_pw")
                .spacing(6, 10)
                .label(Label::themed("l", "Injector PW").text_style(sans(10, k.muted)))
                .row(
                    Row::new("pw_val")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(
                            Label::themed("v", format!("{:.2}", f.pw_ms))
                                .text_style(mono_bold(18, k.ink)),
                        )
                        .label(Label::themed("u", "ms").text_style(sans(10, k.muted))),
                ),
            k.surface,
            k.border,
            10,
            6,
        ));

    // Hero Mode Row (separate scope "telemetry_mode" from scenario pills "telemetry_controls")
    let hero_header = Row::new("telemetry_mode")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(0, 6)
        .label(
            Label::themed("hero_lbl", "ENGINE SPEED (RPM)").text_style(sans_bold(10, k.secondary)),
        )
        .width(Width::flex(1))
        .row(
            Row::new("hero_right")
                .align(Align::Center)
                .spacing(0, 6)
                .card(badge_chip(
                    "shift_pill",
                    "SHIFT",
                    if is_shift { k.danger_tint } else { k.bg },
                    if is_shift { k.danger } else { k.muted },
                ))
                .width(Width::Content)
                .button(segmented_btn(
                    "mode_arc",
                    "ARC",
                    app.telemetry_mode == TelemetryViewMode::Arc,
                    false,
                    k,
                ))
                .width(Width::Content)
                .button(segmented_btn(
                    "mode_track",
                    "TRACK",
                    app.telemetry_mode == TelemetryViewMode::Track,
                    false,
                    k,
                ))
                .width(Width::Content),
        )
        .width(Width::Content);

    let mut hero_inner = Column::nested("hero_inner")
        .spacing(10, 6)
        .row(hero_header)
        .custom(shift_led_bar(f.rpm, k));

    hero_inner = match app.telemetry_mode {
        TelemetryViewMode::Arc => hero_inner.custom(arc_tachometer(f, k)),
        TelemetryViewMode::Track => hero_inner.column(track_tachometer(f, k)),
    };

    let hero_card = bordered_card("Hero Gauge", hero_inner, k.surface, k.border, 10, 6);

    // Right Wing Pods (AFR + Ignition + side-by-side BATT / ECT)
    let right_wing =
        Column::nested("tel_right_wing")
            .spacing(0, 8)
            .card(bordered_card(
                "Air/Fuel",
                Column::nested("rw_afr")
                    .spacing(6, 7)
                    .row(
                        Row::new("afr_hdr")
                            .align(Align::Center)
                            .justify(Justify::Between)
                            .label(Label::themed("l", "Air/Fuel").text_style(sans(10, k.muted)))
                            .card(badge_chip("afr_badge", afr_tag, afr_bg, afr_fg))
                            .width(Width::Content)
                            .label(
                                Label::themed("v", format!("{:.2}", f.afr))
                                    .text_style(mono_bold(12, k.ink)),
                            ),
                    )
                    .custom(afr_lambda_bar(f.afr, k))
                    .row(
                        Row::new("afr_scale")
                            .justify(Justify::Between)
                            .label(Label::themed("a10", "10.0").text_style(mono(9, k.muted)))
                            .label(Label::themed("a14", "14.7").text_style(mono(9, k.muted)))
                            .label(Label::themed("a20", "20.0").text_style(mono(9, k.muted))),
                    ),
                k.surface,
                k.border,
                10,
                6,
            ))
            .card(bordered_card(
                "Ignition Adv",
                Column::nested("rw_ign")
                    .spacing(6, 10)
                    .label(Label::themed("l", "Ignition Adv").text_style(sans(10, k.muted)))
                    .row(
                        Row::new("ign_val")
                            .align(Align::Center)
                            .justify(Justify::Between)
                            .label(
                                Label::themed("v", format!("{:.1}", f.ign_deg))
                                    .text_style(mono_bold(18, k.ink)),
                            )
                            .label(Label::themed("u", "deg BTDC").text_style(sans(9, k.muted))),
                    ),
                k.surface,
                k.border,
                10,
                6,
            ))
            .row(
                Row::new("rw_batt_ect")
                    .spacing(0, 6)
                    .card(bordered_card(
                        "BATT",
                        Column::nested("rw_batt")
                            .spacing(6, 8)
                            .label(
                                Label::themed("l", "BATT").text_style(sans_bold(
                                    9,
                                    if f.low_volt { k.danger } else { k.ok },
                                )),
                            )
                            .label(Label::themed("v", format!("{:.2}V", f.batt_v)).text_style(
                                mono_bold(13, if f.low_volt { k.danger } else { k.ink }),
                            )),
                        if f.low_volt { k.danger_tint } else { k.surface },
                        if f.low_volt { k.danger } else { k.border },
                        10,
                        6,
                    ))
                    .width(Width::flex(1))
                    .card(bordered_card(
                        "ECT",
                        Column::nested("rw_ect")
                            .spacing(6, 8)
                            .label(Label::themed("l", "ECT").text_style(sans_bold(
                                9,
                                if f.overheat { k.danger } else { k.warn },
                            )))
                            .label(Label::themed("v", format!("{:.1}C", f.ect_c)).text_style(
                                mono_bold(13, if f.overheat { k.danger } else { k.ink }),
                            )),
                        if f.overheat { k.danger_tint } else { k.surface },
                        if f.overheat { k.danger } else { k.border },
                        10,
                        6,
                    ))
                    .width(Width::flex(1)),
            );

    let cockpit_row = Row::new("tel_cockpit")
        .align(Align::Stretch)
        .spacing(0, 8)
        .column(left_wing)
        .width(Width::Fixed(198))
        .card(hero_card)
        .width(Width::flex(1))
        .column(right_wing)
        .width(Width::Fixed(198));

    // Secondary Strip: IAT & Peak RPM
    let secondary_row = Row::new("tel_secondary")
        .spacing(0, 8)
        .card(bordered_card(
            "IAT",
            Column::nested("iat_c").row(
                Row::new("iat_r")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(Label::themed("l", "Intake (IAT)").text_style(sans(10, k.secondary)))
                    .label(
                        Label::themed("v", format!("{:.1} C", f.iat_c))
                            .text_style(mono_bold(11, k.ink)),
                    ),
            ),
            k.surface,
            k.border,
            6,
            4,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "Peak RPM",
            Column::nested("peak_c").row(
                Row::new("peak_r")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(Label::themed("l", "Peak RPM").text_style(sans(10, k.secondary)))
                    .label(
                        Label::themed("v", format_commas(f.peak_rpm.round() as i64))
                            .text_style(mono_bold(11, k.ink)),
                    ),
            ),
            k.surface,
            k.border,
            6,
            4,
        ))
        .width(Width::flex(1));

    // Diagnostic Status Annunciator (6 pills)
    let ann_items = [
        ("CEL (MIL)", f.cel, false),
        ("LIMP MODE", f.limp, false),
        ("LOW VOLT", f.low_volt, true),
        ("OVERHEAT", f.overheat, true),
        ("STALE", f.stale, false),
        ("COMM FAULT", f.comm_fault, true),
    ];
    let mut ann_row = Row::new("tel_ann_pills").spacing(0, 6);
    for (idx, (lbl, active, is_danger)) in ann_items.into_iter().enumerate() {
        let (bg, fg, brd) = if active {
            if is_danger {
                (k.danger_tint, k.danger, k.danger)
            } else {
                (k.warn_tint, k.warn, k.warn)
            }
        } else {
            (k.bg, k.muted, k.border_subtle)
        };
        ann_row = ann_row
            .card(
                Card::new(
                    lbl,
                    Column::nested("ann_c")
                        .keyed(idx as u64 + 1)
                        .align(Align::Center)
                        .label(
                            Label::themed("a_lbl", lbl)
                                .text_style(sans_bold(9, fg))
                                .align(lutara::TextAlign::Center),
                        ),
                )
                .style(CardStyle {
                    fill: Some(bg),
                    border: Some(brd),
                    border_width: Some(1),
                    radius: Some(4),
                    padding: Some(5),
                    elevation: Some(0),
                    ..CardStyle::default()
                }),
            )
            .width(Width::flex(1));
    }
    let ann_card = bordered_card(
        "Annunciators",
        Column::nested("ann_wrap")
            .spacing(0, 5)
            .label(
                Label::themed("ann_hdr", "DIAGNOSTIC STATUS ANNUNCIATOR")
                    .text_style(sans_bold(9, k.muted)),
            )
            .row(ann_row),
        k.surface,
        k.border,
        10,
        6,
    );

    // Oscilloscope Live Trend Buffer
    let osc_card = bordered_card(
        "Trend",
        Column::nested("osc_wrap")
            .spacing(0, 5)
            .row(
                Row::new("osc_hdr")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed("osc_t", "Offline Replay Buffer (Last 100 Frames)")
                            .text_style(sans_bold(10, k.secondary)),
                    )
                    .row(
                        Row::new("osc_leg")
                            .spacing(0, 10)
                            .label(Label::themed("lr", "RPM").text_style(sans_bold(9, k.accent)))
                            .label(Label::themed("la", "AFR").text_style(sans_bold(9, k.ok)))
                            .label(
                                Label::themed("ld", "Depth: 100/100").text_style(mono(9, k.muted)),
                            ),
                    ),
            )
            .custom(trend_oscilloscope(app.telemetry_scenario, k)),
        k.surface,
        k.border,
        10,
        6,
    );

    // Datalogger Recording & Export toolbar (offline CSV recording from simulator buffer)
    let log_count = app.parity.datalog_frames.len();
    let rec_active = app.parity.datalog_recording;
    let logger_card = bordered_card(
        "Datalogger",
        Column::nested("log_wrap")
            .spacing(0, 5)
            .row(
                Row::new("log_hdr")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed("lh_t", "Datalogger Recording & Export")
                            .text_style(sans_bold(10, k.secondary)),
                    )
                    .label(
                        Label::themed("lh_pts", app.parity.datalog_status.clone())
                            .text_style(mono(9, k.muted)),
                    ),
            )
            .row(
                Row::new("log_btns")
                    .spacing(0, 6)
                    .button(segmented_btn("rec", "Record (F9)", rec_active, false, k))
                    .width(Width::Content)
                    .button(segmented_btn("stop", "Stop Log", false, !rec_active, k))
                    .width(Width::Content)
                    .button(segmented_btn(
                        "exp_csv",
                        "Export CSV",
                        false,
                        log_count == 0,
                        k,
                    ))
                    .width(Width::Content)
                    .button(disabled_logger_btn("exp_xdl", "Export XDL", k))
                    .width(Width::Content)
                    .button(disabled_logger_btn("imp_csv", "Import CSV/XDL", k))
                    .width(Width::Content)
                    .label(Label::themed("log_sp", ""))
                    .width(Width::flex(1))
                    .card(badge_chip(
                        "ro_log",
                        if rec_active {
                            "RECORDING"
                        } else {
                            "OFFLINE CSV"
                        },
                        if rec_active {
                            k.danger_tint
                        } else {
                            k.elevated
                        },
                        if rec_active { k.danger } else { k.muted },
                    ))
                    .width(Width::Content),
            ),
        k.surface,
        k.border,
        10,
        6,
    );

    // Footer matching React TelemetryDevPanel
    let footer = Row::new("tel_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 5)
        .label(
            Label::themed("tf_seq", format!("Frame Sequence: #{}", f.seq))
                .text_style(mono(10, k.muted)),
        )
        .label(Label::themed("tf_stream", f.stream_label).text_style(sans(10, k.muted)));

    let _ = (width, height);
    let body = Column::nested("tel_body")
        .spacing(10, 7)
        .row(status_strip)
        .row(cockpit_row)
        .row(secondary_row)
        .card(ann_card)
        .card(osc_card)
        .card(logger_card);

    Card::new(
        "ECU Telemetry Replay (Offline)",
        Column::nested("tel_shell")
            .spacing(0, 0)
            .row(header)
            .separator(lutara::Separator::new("tel_div_top"))
            .column(body)
            .separator(lutara::Separator::new("tel_div_bot"))
            .row(footer),
    )
    .style(CardStyle {
        fill: Some(k.bg),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(8),
        padding: Some(0),
        elevation: Some(16),
        ..CardStyle::default()
    })
}
