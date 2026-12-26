use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, Column, Justify, Label, Row,
    Separator, TextInput, Width,
};

use super::chrome::{compact_header, tint_btn, ModalWindowCtx};
use crate::app::{FlashSection, FlashTab, PilotApp};
use crate::hw_sim::{ConnectionState, SimFault};
use crate::hw_workflow::{matrix_summary_rows, validation_checklist, JournalUiStatus};
use crate::theme::{
    badge_chip, bordered_card, input_surface, modal_surface, mono, mono_bold, sans, sans_bold,
    segmented_btn, KiviTokens,
};

pub(super) fn flash_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let diag_active = app.flash_section == FlashSection::Diagnostics;
    let sim = &app.parity.hw_sim;
    let wf = &app.parity.hw_workflow;
    let connected = sim.state.is_connected();
    let busy = sim.state.is_busy();
    let faulted = matches!(sim.state, ConnectionState::Faulted(_));
    let progress_pct = match &sim.state {
        ConnectionState::Reading { progress_pct, .. } => *progress_pct,
        _ => wf.last_verified_progress,
    };
    let state_lbl = sim.state.short_label();
    let (st_bg, st_fg) = if connected {
        (k.ok_tint, k.ok)
    } else if faulted {
        (k.danger_tint, k.danger)
    } else {
        (k.elevated, k.muted)
    };

    let mut fault_pills = Row::new("fl_sim_faults").align(Align::Center).spacing(0, 4);
    for flt in SimFault::ALL {
        fault_pills = fault_pills
            .button(segmented_btn(
                flt.key(),
                flt.label(),
                sim.fault == flt,
                false,
                k,
            ))
            .width(Width::Content);
    }

    let cable_card = bordered_card(
        "Transport",
        Column::nested("fl_c1")
            .spacing(0, 6)
            .row(
                Row::new("fl_c1_h")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed("t", "SIMULATOR BENCH & BLOCKED PHYSICAL TRANSPORTS")
                            .text_style(sans_bold(10, k.secondary)),
                    )
                    .row(
                        Row::new("fl_c1_b")
                            .spacing(0, 5)
                            .button(tint_btn(
                                "sim_connect",
                                "Connect Simulator",
                                !connected,
                                busy,
                                k,
                            ))
                            .width(Width::Content)
                            .button(tint_btn("sim_cancel", "Cancel", false, !busy, k))
                            .width(Width::Content)
                            .button(tint_btn(
                                "sim_disconnect",
                                "Disconnect",
                                false,
                                !connected && !busy,
                                k,
                            ))
                            .width(Width::Content)
                            .button(tint_btn("auto_det", "J2534 (Locked)", false, true, k))
                            .width(Width::Content),
                    ),
            )
            .row(
                Row::new("fl_sim_fault_row")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .label(Label::themed("fl_fl", "Inject Fault:").text_style(sans(10, k.muted)))
                    .width(Width::Content)
                    .row(fault_pills)
                    .width(Width::flex(1)),
            )
            .card(bordered_card(
                "SimState",
                Column::nested("fl_nt")
                    .spacing(8, 3)
                    .row(
                        Row::new("fl_nt_h")
                            .align(Align::Center)
                            .justify(Justify::Between)
                            .card(badge_chip("fl_conn_st", &state_lbl, st_bg, st_fg))
                            .width(Width::Content)
                            .card(badge_chip(
                                "fl_gate",
                                "SIMULATOR ONLY · PHYSICAL HW BLOCKED",
                                k.warn_tint,
                                k.warn,
                            ))
                            .width(Width::Content),
                    )
                    .label(Label::themed("nt1", &sim.last_message).text_style(sans(10, k.ink))),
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
                                Label::themed(
                                    "t",
                                    "FLASH SAFETY MATRIX & REDACTED FLIGHT RECORDER",
                                )
                                .text_style(sans_bold(10, k.secondary)),
                            ),
                    )
                    .row(
                        Row::new("fl_c2_p")
                            .spacing(0, 6)
                            .card(badge_chip("fl_lock", "Live Write Locked", k.ok_tint, k.ok))
                            .width(Width::Content)
                            .card(badge_chip(
                                "fl_fr",
                                &format!("{} frames", sim.recorder.len()),
                                k.elevated,
                                k.secondary,
                            ))
                            .width(Width::Content),
                    ),
            )
            .row(
                Row::new("fl_c2_b")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .label(
                        Label::themed(
                            "u_chk",
                            "Physical write/flash/0x27 blocked (offline hardware lock active)",
                        )
                        .text_style(sans(10, k.muted)),
                    )
                    .width(Width::flex(1))
                    .button(tint_btn(
                        "exp_asc",
                        "Export .ASC",
                        false,
                        sim.recorder.is_empty(),
                        k,
                    ))
                    .width(Width::Content)
                    .button(tint_btn(
                        "exp_jsonl",
                        "JSONL",
                        false,
                        sim.recorder.is_empty(),
                        k,
                    ))
                    .width(Width::Content)
                    .button(tint_btn(
                        "clr_log",
                        "Clear",
                        false,
                        sim.recorder.is_empty(),
                        k,
                    ))
                    .width(Width::Content),
            )
            .row({
                let (j_bg, j_fg) = match wf.journal_status {
                    JournalUiStatus::VaultSaved => (k.ok_tint, k.ok),
                    JournalUiStatus::CheckpointReady => (k.warn_tint, k.warn),
                    _ => (k.elevated, k.secondary),
                };
                Row::new("fl_jrn_btns")
                    .align(Align::Center)
                    .spacing(0, 5)
                    .card(badge_chip(
                        "fl_jrn_st",
                        wf.journal_status.label(),
                        j_bg,
                        j_fg,
                    ))
                    .width(Width::Content)
                    .card(badge_chip(
                        "fl_cleanup",
                        if wf.cleanup_verified {
                            "Cleanup OK"
                        } else {
                            "Cleanup Pending"
                        },
                        k.ok_tint,
                        k.ok,
                    ))
                    .width(Width::Content)
                    .label(Label::themed("fl_jrn_n", &wf.journal_note).text_style(sans(9, k.muted)))
                    .width(Width::flex(1))
                    .button(tint_btn("jrn_checkpoint", "Checkpoint", false, false, k))
                    .width(Width::Content)
                    .button(tint_btn("jrn_vault", "Vault", false, false, k))
                    .width(Width::Content)
                    .button(tint_btn("jrn_clear", "Clear JRN", false, false, k))
                    .width(Width::Content)
            })
            .column({
                let lines = sim.recorder.recent_lines(3);
                let mut log_col = Column::nested("fl_recent_log").spacing(0, 2);
                if lines.is_empty() {
                    log_col = log_col.label(
                        Label::themed("fl_log_empty", "Activity log: idle (no frames recorded)")
                            .text_style(mono(9, k.muted)),
                    );
                } else {
                    for (idx, line) in lines.into_iter().enumerate() {
                        let key = match idx {
                            0 => "fl_l0",
                            1 => "fl_l1",
                            _ => "fl_l2",
                        };
                        log_col = log_col
                            .label(Label::themed(key, line).text_style(mono(9, k.secondary)));
                    }
                }
                log_col
            }),
        k.surface,
        k.border,
        10,
        6,
    );

    let mode_switch = Row::new("flash_sections")
        .spacing(0, 6)
        .button(
            Button::themed("sec_rw", "Read, Dry-Run & Flash Gate")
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
            Button::themed("sec_diag", "Diagnostics Simulator (Firewall)")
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
        let len = app.session.shadow().len();
        let end = len.saturating_sub(1);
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
                    .label(
                        Label::themed("v", format!("{} KiB", len.div_ceil(1024)))
                            .text_style(mono_bold(11, k.ink)),
                    ),
            )
            .width(Width::flex(1))
            .column(
                Column::nested("r3")
                    .label(Label::themed("l", "End").text_style(sans(9, k.muted)))
                    .label(
                        Label::themed("v", format!("0x{end:05X}")).text_style(mono_bold(11, k.ink)),
                    ),
            )
            .width(Width::flex(1))
            .column(
                Column::nested("r4")
                    .label(Label::themed("l", "Batt").text_style(sans(9, k.muted)))
                    .label(
                        Label::themed("v", format!("{:.1} V", f64::from(sim.battery_mv) / 1000.0))
                            .text_style(mono_bold(11, k.ok)),
                    ),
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
                            Label::themed("t", "ECU / ROM TARGET & DRY-RUN PLAN")
                                .text_style(sans_bold(10, k.secondary)),
                        )
                        .card(badge_chip("fl_pre", "UDS-ISO15765-SIM", k.elevated, k.ink))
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
                .row({
                    let checks = validation_checklist(app);
                    let mut row = Row::new("fl_checklist").spacing(0, 4);
                    for (idx, (lbl, ok)) in checks.into_iter().enumerate() {
                        let key = match idx {
                            0 => "chk0",
                            1 => "chk1",
                            2 => "chk2",
                            3 => "chk3",
                            4 => "chk4",
                            _ => "chk5",
                        };
                        row = row
                            .card(badge_chip(
                                key,
                                lbl,
                                if ok { k.ok_tint } else { k.bg },
                                if ok { k.ok } else { k.muted },
                            ))
                            .width(Width::flex(1));
                    }
                    row
                })
                .row({
                    let (total_m, locked_m, sample) = matrix_summary_rows();
                    let names: Vec<String> = sample
                        .iter()
                        .map(|r| {
                            let lock = if r.write_locked { "Locked" } else { "Open" };
                            format!("{} ({}/{lock})", r.name, r.tier)
                        })
                        .collect();
                    Row::new("fl_matrix_sum")
                        .align(Align::Center)
                        .spacing(0, 6)
                        .card(badge_chip(
                            "fl_mx_cnt",
                            &format!("{locked_m}/{total_m} Write-Locked"),
                            k.warn_tint,
                            k.warn,
                        ))
                        .width(Width::Content)
                        .label(
                            Label::themed("fl_mx_list", names.join(" | "))
                                .text_style(sans(9, k.muted)),
                        )
                        .width(Width::flex(1))
                        .label(
                            Label::themed("fl_prog_lbl", format!("Sim Progress: {progress_pct}%"))
                                .text_style(mono_bold(9, k.accent)),
                        )
                        .width(Width::Content)
                })
                .row({
                    let rw = Row::new("fl_rw_btns")
                        .spacing(0, 6)
                        .button(tint_btn(
                            "sim_read",
                            "Simulated Read-Only Dump",
                            true,
                            !connected || busy,
                            k,
                        ))
                        .width(Width::flex(1))
                        .button(tint_btn(
                            "sim_dryrun",
                            if wf.dry_run_armed {
                                "Confirm Dry-Run"
                            } else {
                                "Pre-Flash Safety Dry-Run"
                            },
                            wf.dry_run_armed,
                            !connected,
                            k,
                        ))
                        .width(Width::flex(1))
                        .button(tint_btn(
                            "sim_dryrun_cancel",
                            "Cancel Dry-Run",
                            false,
                            !wf.dry_run_armed,
                            k,
                        ))
                        .width(Width::Content);
                    #[cfg(feature = "hardware-sim-backend")]
                    let rw = rw
                        .button(tint_btn(
                            "sim_mock_cycle",
                            "Virtual ECU Cycle (Mock)",
                            false,
                            busy,
                            k,
                        ))
                        .width(Width::Content);
                    rw.button(tint_btn("write_ecu", "FLASH ECU (Blocked)", false, true, k))
                        .width(Width::flex(1))
                })
                .column({
                    let mut out = Column::nested("fl_dryrun_res").spacing(0, 2);
                    if let Some(ref res) = wf.dry_run_result {
                        out = out.label(
                            Label::themed("fl_dr_lbl", res.chars().take(128).collect::<String>())
                                .text_style(mono(9, k.secondary)),
                        );
                    }
                    out
                }),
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
                "UDS 0x22",
                app.flash_tab == FlashTab::Uds,
                false,
                k,
            ))
            .width(Width::Content)
            .button(segmented_btn(
                "fl_moto",
                "Moto DTC",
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
                "Simulator allows read-only 0x22. Write/security SIDs (0x27/0x2E/0x34/0x36) are blocked."
            }
            FlashTab::Moto => "Simulated motorcycle DTC read-only probe (0x03). Physical K-Line blocked.",
            FlashTab::Terminal => {
                "Enter hex SID (e.g. '01 0C' allowed, '27 01' blocked by DiagFirewallPolicy)."
            }
            _ => "Simulated OBD2 Mode 01 PID read-only query. Physical ELM327 remains blocked.",
        };
        bordered_card(
            "Diagnostics",
            Column::nested("fl_diag")
                .spacing(10, 8)
                .row(diag_tabs)
                .label(Label::themed("fd_t", desc).text_style(sans(10, k.secondary)))
                .row(
                    Row::new("fl_term_bar")
                        .align(Align::Center)
                        .spacing(0, 6)
                        .text_input(
                            TextInput::new("term_cmd", "Diag command", &sim.terminal_input)
                                .hide_label(true)
                                .placeholder("01 0C")
                                .surface(input_surface(k)),
                        )
                        .width(Width::flex(1))
                        .button(tint_btn(
                            "send_diag",
                            "Send Sim Query",
                            true,
                            !connected || busy,
                            k,
                        ))
                        .width(Width::Content),
                ),
            k.surface,
            k.border,
            10,
            6,
        )
    };

    modal_surface(
        "ECU Simulator & Flash Gate",
        Column::nested("fl_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "ECU Simulator & Flash Gate",
                Some(("SIMULATOR ONLY", k.warn_tint, k.warn)),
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
