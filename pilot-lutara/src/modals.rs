use std::f64::consts::PI;

use lutara::prelude::*;
use lutara::{
    ButtonStyle, Card, Column, Custom, Image, Ink, Label, Path, Row, Separator, Stroke, TextInput,
    Width,
};

use crate::app::{FlashTab, ModalKind, PilotApp, ToolkitTab, WorkbenchTab};
use crate::fixture::{short_sha, ROM_LEN};
use crate::icons;
use crate::matrix::badge_chip;
use crate::theme::{
    action_btn, bordered_card, input_surface, modal_surface, mono, mono_bold, sans, sans_bold,
    segmented_btn, KiviTokens,
};

pub fn modal_dimensions(kind: ModalKind, vw: u16, vh: u16) -> (u16, u16) {
    let (tw, th) = match kind {
        ModalKind::CommandPalette => (620, 440),
        ModalKind::Toolkit => (820, 520),
        ModalKind::BinDiff => (780, 500),
        ModalKind::Workbench => (800, 510),
        ModalKind::Telemetry => (820, 520),
        ModalKind::Flash => (760, 490),
        ModalKind::MapProperties => (540, 400),
        ModalKind::MultiRomCompare => (720, 440),
        ModalKind::Shortcuts => (680, 470),
        ModalKind::HowToUse => (720, 490),
        ModalKind::About => (480, 350),
        ModalKind::SmartOpen => (580, 380),
        ModalKind::ExportChecksum => (560, 370),
        ModalKind::SessionScope => (520, 360),
    };
    (
        tw.min(vw.saturating_sub(28)).max(320),
        th.min(vh.saturating_sub(28)).max(240),
    )
}

fn floating_modal_frame(
    title: &'static str,
    subtitle: &'static str,
    body: Column,
    badge: Option<(&'static str, lutara::Color, lutara::Color)>,
    k: KiviTokens,
) -> Card {
    let mut header = Row::new("modal_chrome")
        .align(Align::Center)
        .spacing(12, 8)
        .column(
            Column::nested("mh_titles")
                .spacing(0, 1)
                .label(Label::themed("mh_title", title).text_style(sans_bold(13, k.ink)))
                .label(Label::themed("mh_sub", subtitle).text_style(sans(10, k.muted))),
        )
        .width(Width::flex(1));

    if let Some((txt, bg, fg)) = badge {
        header = header
            .card(badge_chip("mh_badge", txt, bg, fg))
            .width(Width::Content);
    }

    header = header
        .button(
            Button::themed("close", "Close")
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
                }),
        )
        .width(Width::Content);

    modal_surface(
        title,
        Column::nested("modal_shell")
            .spacing(0, 0)
            .row(header)
            .separator(Separator::new("modal_div"))
            .column(body.spacing(12, 8)),
        k,
    )
}

pub fn render_modal(app: &PilotApp, kind: ModalKind, width: u16, height: u16) -> Card {
    let k = app.tokens();
    match kind {
        ModalKind::CommandPalette => command_palette(app, k),
        ModalKind::Toolkit => toolkit(app, k),
        ModalKind::BinDiff => bin_diff(app, k),
        ModalKind::Workbench => workbench(app, k),
        ModalKind::Telemetry => telemetry_modal(app, width, height, k),
        ModalKind::Flash => flash_modal(app, k),
        ModalKind::MapProperties => map_properties(app, k),
        ModalKind::MultiRomCompare => multi_rom_compare(app, k),
        ModalKind::Shortcuts => shortcuts_modal(app, k),
        ModalKind::HowToUse => how_to_use(app, k),
        ModalKind::About => about_modal(app, k),
        ModalKind::SmartOpen => smart_open(app, k),
        ModalKind::ExportChecksum => export_guard(app, k),
        ModalKind::SessionScope => session_scope(app, k),
    }
}

fn modal_kv(key: &'static str, label: &'static str, value: String, k: KiviTokens) -> Row {
    Row::new(key)
        .align(Align::Center)
        .spacing(0, 6)
        .label(Label::themed("k", label).text_style(sans(11, k.muted)))
        .width(Width::Fixed(155))
        .label(Label::themed("v", value).text_style(mono(11, k.ink)))
        .width(Width::flex(1))
}

fn command_palette(app: &PilotApp, k: KiviTokens) -> Card {
    let q = app.palette_query.trim().to_ascii_lowercase();
    let mut cmds: Vec<(&'static str, String, &'static str)> = vec![
        (
            "view_maps",
            "View: Calibration Matrix (2D Table)".into(),
            "VIEW",
        ),
        ("view_split3d", "View: Split 2D + 3D Surface".into(), "VIEW"),
        ("view_splitwave", "View: Split 2D + Waveform".into(), "VIEW"),
        ("view_wave", "View: Full 2D Waveform".into(), "VIEW"),
        ("view_memmap", "View: ROM Memory Map".into(), "VIEW"),
        ("view_hex", "View: Hex Inspector".into(), "VIEW"),
        (
            "toggle_inspector",
            "Panel: Toggle Inspector".into(),
            "PANEL",
        ),
        (
            "toggle_scanner",
            "Panel: Toggle Map Scanner".into(),
            "PANEL",
        ),
        (
            "toggle_explorer",
            "Panel: Toggle Map Explorer".into(),
            "PANEL",
        ),
        (
            "open_toolkit",
            "Tool: Engineering Toolkit (10 tabs)".into(),
            "TOOL",
        ),
        ("open_diff", "Tool: BIN Diff & Change Ledger".into(), "TOOL"),
        (
            "open_workbench",
            "Tool: Reverse Engineering Workbench".into(),
            "TOOL",
        ),
        (
            "open_telemetry",
            "Tool: Live Telemetry Replay".into(),
            "TOOL",
        ),
        (
            "open_flash",
            "Tool: ECU Diagnostics & Flash (Read-Only)".into(),
            "ECU",
        ),
        ("open_shortcuts", "Help: Keyboard Shortcuts".into(), "HELP"),
        (
            "open_guide",
            "Help: How To Use Guide (EN/ID)".into(),
            "HELP",
        ),
        (
            "toggle_theme",
            "Theme: Toggle Carbon Dark / Lab Light".into(),
            "THEME",
        ),
    ];
    let owned_maps: Vec<(String, String)> = app
        .fixture
        .defs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            (
                format!("cmd_map_{i}"),
                format!("Map: {} (0x{:04X})", d.name, d.address),
            )
        })
        .collect();

    let mut list = Column::nested("cmd_palette_col").spacing(0, 2);
    let mut shown = 0usize;
    for (key, label, tag) in cmds.drain(..) {
        if !q.is_empty() && !label.to_ascii_lowercase().contains(&q) {
            continue;
        }
        if shown >= 6 {
            break;
        }
        shown += 1;
        list = list.row(
            Row::new("cmd_palette_list")
                .keyed(shown as u64)
                .align(Align::Center)
                .spacing(0, 6)
                .button(
                    Button::themed(key, label)
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Compact)
                        .text_style(sans(11, k.ink))
                        .style(ButtonStyle {
                            fill: Some(k.bg),
                            foreground: Some(k.ink),
                            hover_fill: Some(k.elevated),
                            hover_foreground: Some(k.ink),
                            border: Some(k.border_subtle),
                            border_width: Some(1),
                            radius: Some(4),
                            padding: Some((8, 4)),
                            ..ButtonStyle::default()
                        }),
                )
                .width(Width::flex(1))
                .card(badge_chip("tag", tag, k.elevated, k.muted))
                .width(Width::Fixed(52)),
        );
    }
    for (idx, (key, label)) in owned_maps.iter().enumerate() {
        if !q.is_empty() && !label.to_ascii_lowercase().contains(&q) {
            continue;
        }
        if shown >= 8 {
            break;
        }
        shown += 1;
        let static_key = match idx {
            0 => "cmd_map_0",
            1 => "cmd_map_1",
            2 => "cmd_map_2",
            3 => "cmd_map_3",
            4 => "cmd_map_4",
            5 => "cmd_map_5",
            _ => "cmd_map_6",
        };
        let _ = key;
        list = list.row(
            Row::new("cmd_palette_list")
                .keyed(shown as u64)
                .align(Align::Center)
                .spacing(0, 6)
                .button(
                    Button::themed(static_key, label)
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Compact)
                        .text_style(mono(11, k.accent))
                        .style(ButtonStyle {
                            fill: Some(k.bg),
                            foreground: Some(k.accent),
                            hover_fill: Some(k.elevated),
                            hover_foreground: Some(k.accent),
                            border: Some(k.border_subtle),
                            border_width: Some(1),
                            radius: Some(4),
                            padding: Some((8, 4)),
                            ..ButtonStyle::default()
                        }),
                )
                .width(Width::flex(1))
                .card(badge_chip("tag", "MAP", k.accent_tint, k.accent))
                .width(Width::Fixed(52)),
        );
    }
    if shown == 0 {
        list = list.label(
            Label::themed("cmd_empty", "No matching commands or calibration maps.")
                .text_style(sans(11, k.muted)),
        );
    }

    floating_modal_frame(
        "Command Palette",
        "Jump to maps, workspace modes, panels, and diagnostic modals (Ctrl+K)",
        Column::nested("cp_body")
            .text_input(
                TextInput::new("query", "Search commands or maps", &app.palette_query)
                    .placeholder("Type map name, hex, 3d, diff, theme...")
                    .hide_label(true)
                    .surface(input_surface(k)),
            )
            .column(list),
        Some(("CTRL+K", k.accent_tint, k.accent)),
        k,
    )
}

fn toolkit(app: &PilotApp, k: KiviTokens) -> Card {
    let mut rail = Column::nested("toolkit_tabs").spacing(0, 3);
    let mut last_cat = "";
    let mut cat_idx = 0usize;
    for tab in ToolkitTab::ALL {
        if tab.category() != last_cat {
            last_cat = tab.category();
            let cat_key = match cat_idx {
                0 => "tk_cat_0",
                1 => "tk_cat_1",
                2 => "tk_cat_2",
                _ => "tk_cat_3",
            };
            cat_idx += 1;
            rail = rail.label(Label::themed(cat_key, last_cat).text_style(sans_bold(9, k.muted)));
        }
        let active = app.toolkit_tab == tab;
        rail = rail.button(
            Button::themed(tab.key(), tab.label())
                .variant(if active {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Ghost
                })
                .size(ButtonSize::Compact)
                .text_style(if active {
                    sans_bold(11, k.accent_fg)
                } else {
                    sans(11, k.secondary)
                })
                .style(ButtonStyle {
                    fill: Some(if active { k.accent } else { k.bg }),
                    hover_fill: Some(if active { k.accent } else { k.elevated }),
                    border_width: Some(0),
                    radius: Some(4),
                    padding: Some((8, 4)),
                    ..ButtonStyle::default()
                }),
        );
    }

    let (formula, inputs, result) = match app.toolkit_tab {
        ToolkitTab::FuelPulse => (
            "PW = REQ_FUEL * VE * (MAP / BARO) * (1 + corr) + dead_time",
            [
                ("Engine displacement", "1998 cc (4 cyl)".to_owned()),
                ("Injector flow @ 3 bar", "550 cc/min".to_owned()),
                ("Target AFR / Lambda", "11.8 : 1 (0.802)".to_owned()),
                ("Dead time @ 14.0V", "0.78 ms".to_owned()),
            ],
            "REQ_FUEL = 6.14 ms  |  Duty @ 6800 RPM = 71.2%",
        ),
        ToolkitTab::AirMass => (
            "MAF_est = (RPM * Disp * VE * MAP) / (120 * R_air * IAT_K)",
            [
                ("RPM / Manifold pressure", "5600 RPM / 185 kPa".to_owned()),
                ("Charge temp (IAT)", "38 C (311.15 K)".to_owned()),
                ("Volumetric efficiency", "94.5%".to_owned()),
                ("Specific gas constant", "287.05 J/(kg*K)".to_owned()),
            ],
            "Estimated Airflow = 198.4 g/s (26.2 lb/min)",
        ),
        ToolkitTab::ThrottleFlow => (
            "m_dot = Cd * A * P0 / sqrt(R * T0) * f(P2/P0)",
            [
                ("Throttle bore", "64.0 mm (32.17 cm^2)".to_owned()),
                ("Discharge coeff Cd", "0.84".to_owned()),
                ("Upstream pressure", "190 kPa abs".to_owned()),
                ("Downstream pressure", "182 kPa abs".to_owned()),
            ],
            "Subsonic Mass Flow = 224.8 g/s  |  Drop = 8.0 kPa",
        ),
        ToolkitTab::Rescale => (
            "Q_new = Q_old * sqrt(P_new / P_base)  (Bernoulli fuel scaling)",
            [
                ("Base rated flow", "440 cc/min @ 3.0 bar".to_owned()),
                ("New rail pressure", "4.0 bar base".to_owned()),
                ("Scale factor", "1.1547x".to_owned()),
                ("Latency offset", "+0.09 ms".to_owned()),
            ],
            "Effective Injector Flow = 508.1 cc/min",
        ),
        ToolkitTab::SparkTiming => (
            "SA_final = SA_base + corr_ECT + corr_IAT - knock_retard",
            [
                ("Base ignition @ peak", "18.5 deg BTDC".to_owned()),
                ("Coolant temp trim", "0.0 deg (90 C)".to_owned()),
                ("Intake temp trim", "-1.2 deg (48 C)".to_owned()),
                ("Knock retard", "0.0 deg".to_owned()),
            ],
            "Final Advance = 17.3 deg BTDC  (Margin: +2.8 deg)",
        ),
        ToolkitTab::Torque => (
            "Power_kW = Torque_Nm * RPM / 9549.3",
            [
                ("Measured torque", "392.0 Nm @ 4200 RPM".to_owned()),
                ("Drivetrain loss", "14.0% (AWD)".to_owned()),
                ("Peak power RPM", "6400 RPM @ 345 Nm".to_owned()),
                ("Gear ratio (3rd)", "1.42 : 1".to_owned()),
            ],
            "Peak Output = 231.2 kW (310.1 hp)  |  Wheel: 198.8 kW",
        ),
        ToolkitTab::Transients => (
            "dFuel = k_AE * (dTPS/dt) + k_tau * (dMAP/dt)",
            [
                ("TPS rate", "+120 %/s".to_owned()),
                ("MAP rate", "+85 kPa/s".to_owned()),
                ("Wall-wetting tau", "0.24 s @ 88 C".to_owned()),
                ("Decay multiplier", "0.68 / cycle".to_owned()),
            ],
            "Async Accel Enrichment = +1.85 ms (Decay: 4 cycles)",
        ),
        ToolkitTab::Chemistry => (
            "AFR_stoich = sum(w_i * AFR_i)  (E85 / Gasoline blend)",
            [
                ("Ethanol fraction", "E30 (30% EtOH / 70% RON98)".to_owned()),
                ("Base gas stoich", "14.70 : 1".to_owned()),
                ("E100 stoich", "9.00 : 1".to_owned()),
                ("Latent heat factor", "1.19x charge cooling".to_owned()),
            ],
            "Blend Stoich = 12.99 : 1  |  Fuel Flow Req: +13.2%",
        ),
        ToolkitTab::Sensor => (
            "V_out = V_min + ((x - x_min) / (x_max - x_min)) * (V_max - V_min)",
            [
                ("Sensor class", "3-Bar Linear MAP (0.5-4.5V)".to_owned()),
                ("Measured voltage", "3.14 V".to_owned()),
                ("Range", "20 - 300 kPa abs".to_owned()),
                ("ADC count (10-bit)", "643 / 1023".to_owned()),
            ],
            "Decoded Pressure = 204.8 kPa abs (1.03 bar boost)",
        ),
        ToolkitTab::FlashChip => (
            "Banks = ROM_bytes / Sector_bytes  |  Read-only geometry check",
            [
                ("Sample ROM size", "65,536 B (64 KiB)".to_owned()),
                ("Sector size", "4,096 B (16 sectors)".to_owned()),
                (
                    "CRC32 (Stock)",
                    format!("0x{:08X}", app.fixture.original_crc32),
                ),
                ("Write access", "DISABLED (Phase 6B-0C)".to_owned()),
            ],
            "16 x 4 KiB Sectors  |  Boot region 0x0000-0x03FF protected",
        ),
    };

    let mut inp_col = Column::nested("tk_inps").spacing(8, 5);
    for (i, (k_lbl, v_txt)) in inputs.into_iter().enumerate() {
        let key = match i {
            0 => "tk_i0",
            1 => "tk_i1",
            2 => "tk_i2",
            _ => "tk_i3",
        };
        inp_col = inp_col.row(modal_kv(key, k_lbl, v_txt, k));
    }

    let content = Column::nested("tk_content")
        .spacing(8, 8)
        .label(Label::themed("tk_title", app.toolkit_tab.label()).text_style(sans_bold(14, k.ink)))
        .card(bordered_card(
            "Equation",
            Column::nested("tk_eq")
                .spacing(6, 4)
                .label(
                    Label::themed("tk_eq_l", "CANONICAL FORMULA").text_style(sans_bold(9, k.muted)),
                )
                .label(Label::themed("tk_eq_v", formula).text_style(mono(11, k.accent))),
            k.bg,
            k.border,
            8,
            6,
        ))
        .card(bordered_card("Parameters", inp_col, k.bg, k.border, 8, 6))
        .card(bordered_card(
            "Output",
            Column::nested("tk_out")
                .spacing(6, 4)
                .label(
                    Label::themed("tk_out_l", "COMPUTED RESULT (PURE RUST, READ-ONLY)")
                        .text_style(sans_bold(9, k.muted)),
                )
                .label(Label::themed("tk_out_v", result).text_style(mono_bold(12, k.ok))),
            k.ok_tint,
            k.ok.opacity(110),
            8,
            6,
        ));

    floating_modal_frame(
        "Engineering Toolkit",
        "10 deterministic pure-Rust calibration & diagnostics calculators (offline, read-only)",
        Column::nested("tk_wrap").row(
            Row::new("tk_split")
                .align(Align::Stretch)
                .spacing(0, 12)
                .card(bordered_card("Modules", rail, k.bg, k.border_subtle, 6, 6))
                .width(Width::Fixed(182))
                .column(content)
                .width(Width::flex(1)),
        ),
        Some(("10 MODULES", k.accent_tint, k.accent)),
        k,
    )
}

fn bin_diff(app: &PilotApp, k: KiviTokens) -> Card {
    let f = &app.fixture;
    let filters = Row::new("diff_filters")
        .spacing(0, 4)
        .button(segmented_btn(
            "df_all",
            "All",
            app.diff_filter == "all",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "df_2d",
            "Table 2D",
            app.diff_filter == "Table 2D",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "df_1d",
            "Axis 1D",
            app.diff_filter == "Axis 1D",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "df_scalar",
            "Scalar",
            app.diff_filter == "Scalar",
            false,
            k,
        ))
        .width(Width::Content);

    let mut rows = Column::nested("diff_list").spacing(0, 5);
    for (idx, cl) in f.diff_clusters.iter().enumerate() {
        if app.diff_filter != "all" && cl.kind != app.diff_filter {
            continue;
        }
        rows = rows.card(bordered_card(
            "Cluster",
            Column::nested("dc_wrap").keyed(idx as u64 + 1).row(
                Row::new("diff_rows")
                    .keyed(idx as u64 + 1)
                    .align(Align::Center)
                    .spacing(6, 8)
                    .column(
                        Column::nested("dc_l")
                            .spacing(0, 2)
                            .label(
                                Label::themed(
                                    "dc_addr",
                                    format!("0x{:04X}-0x{:04X}  {}", cl.start, cl.end, cl.label),
                                )
                                .text_style(mono_bold(11, k.ink)),
                            )
                            .label(
                                Label::themed(
                                    "dc_meta",
                                    format!(
                                        "{} bytes  |  0x{:02X} -> 0x{:02X}  |  max delta {:+}  |  mean {:+.1}",
                                        cl.changed_bytes, cl.first_old, cl.first_new, cl.max_delta, cl.mean_delta
                                    ),
                                )
                                .text_style(mono(10, k.muted)),
                            ),
                    )
                    .width(Width::flex(1))
                    .card(badge_chip("dc_k", cl.kind, k.accent_tint, k.accent))
                    .width(Width::Content)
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

    floating_modal_frame(
        "BIN Diff & Change Ledger",
        "Stock vs comparison ROM byte clusters with direct Hex/Waveform jumps",
        Column::nested("bd_body")
            .row(
                Row::new("bd_sum")
                    .spacing(0, 8)
                    .card(bordered_card(
                        "Changed Bytes",
                        Column::nested("s1")
                            .spacing(0, 2)
                            .label(
                                Label::themed("c1", "CHANGED BYTES")
                                    .text_style(sans_bold(9, k.muted)),
                            )
                            .label(
                                Label::themed("v", format!("{} B", f.modified_byte_count))
                                    .text_style(mono_bold(13, k.warn)),
                            ),
                        k.bg,
                        k.border,
                        7,
                        5,
                    ))
                    .width(Width::flex(1))
                    .card(bordered_card(
                        "Clusters",
                        Column::nested("s2")
                            .spacing(0, 2)
                            .label(
                                Label::themed("c2", "CLUSTERS").text_style(sans_bold(9, k.muted)),
                            )
                            .label(
                                Label::themed("v", format!("{}", f.diff_clusters.len()))
                                    .text_style(mono_bold(13, k.accent)),
                            ),
                        k.bg,
                        k.border,
                        7,
                        5,
                    ))
                    .width(Width::flex(1))
                    .card(bordered_card(
                        "Stock CRC32",
                        Column::nested("s3")
                            .spacing(0, 2)
                            .label(
                                Label::themed("c3", "STOCK CRC32")
                                    .text_style(sans_bold(9, k.muted)),
                            )
                            .label(
                                Label::themed("v", format!("0x{:08X}", f.original_crc32))
                                    .text_style(mono(12, k.ink)),
                            ),
                        k.bg,
                        k.border,
                        7,
                        5,
                    ))
                    .width(Width::flex(1))
                    .card(bordered_card(
                        "Mod CRC32",
                        Column::nested("s4")
                            .spacing(0, 2)
                            .label(
                                Label::themed("c4", "MOD CRC32").text_style(sans_bold(9, k.muted)),
                            )
                            .label(
                                Label::themed("v", format!("0x{:08X}", f.modified_crc32))
                                    .text_style(mono(12, k.ink)),
                            ),
                        k.bg,
                        k.border,
                        7,
                        5,
                    ))
                    .width(Width::flex(1)),
            )
            .row(filters)
            .column(rows),
        Some(("READ-ONLY", k.warn_tint, k.warn)),
        k,
    )
}

fn workbench(app: &PilotApp, k: KiviTokens) -> Card {
    let tabs = Row::new("workbench_tabs")
        .spacing(0, 3)
        .button(segmented_btn(
            "wb_checksums",
            "Checksums",
            app.workbench_tab == WorkbenchTab::Checksums,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "wb_defs",
            "Definitions",
            app.workbench_tab == WorkbenchTab::Definitions,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "wb_blind",
            "Blind Scan",
            app.workbench_tab == WorkbenchTab::BlindScan,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "wb_solver",
            "Matrix Solver",
            app.workbench_tab == WorkbenchTab::MatrixSolver,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "wb_sim",
            "Similarity",
            app.workbench_tab == WorkbenchTab::Similarity,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "wb_ecu",
            "ECU Tools",
            app.workbench_tab == WorkbenchTab::EcuTools,
            false,
            k,
        ))
        .width(Width::Content);

    let f = &app.fixture;
    let body = match app.workbench_tab {
        WorkbenchTab::Checksums => Column::nested("wb_c")
            .spacing(8, 5)
            .label(
                Label::themed("t", "Checksum Integrity Verification")
                    .text_style(sans_bold(12, k.ink)),
            )
            .row(modal_kv(
                "wbc1",
                "Stock CRC32",
                format!("0x{:08X}", f.original_crc32),
                k,
            ))
            .row(modal_kv(
                "wbc2",
                "Comparison CRC32",
                format!("0x{:08X}", f.modified_crc32),
                k,
            ))
            .row(modal_kv(
                "wbc3",
                "Stock mod-256 sum",
                format!("0x{:02X}", f.original_mod256),
                k,
            ))
            .row(modal_kv(
                "wbc4",
                "Comparison mod-256",
                format!("0x{:02X}", f.modified_mod256),
                k,
            ))
            .row(modal_kv(
                "wbc5",
                "Original SHA-256",
                short_sha(&f.original_sha256),
                k,
            ))
            .row(modal_kv(
                "wbc6",
                "Repair / Commit",
                "DISABLED in Phase 6B-0C".into(),
                k,
            )),
        WorkbenchTab::Definitions => Column::nested("wb_d")
            .spacing(8, 5)
            .label(
                Label::themed("t", "Loaded Definition Coverage").text_style(sans_bold(12, k.ink)),
            )
            .row(modal_kv(
                "wbd1",
                "Total Definitions",
                format!("{} tables/curves/scalars", f.defs.len()),
                k,
            ))
            .row(modal_kv(
                "wbd2",
                "Indexed Cells",
                format!("{} cells", f.entries.len()),
                k,
            ))
            .row(modal_kv(
                "wbd3",
                "XDF / JSON Import",
                "Read-only fixture in Phase 6B-0C".into(),
                k,
            )),
        WorkbenchTab::BlindScan => Column::nested("wb_b")
            .spacing(8, 5)
            .label(
                Label::themed("t", "Blind Structure Scanner Summary")
                    .text_style(sans_bold(12, k.ink)),
            )
            .row(modal_kv(
                "wbb1",
                "Candidates Found",
                format!("{} unmapped regions", f.scan_candidates.len()),
                k,
            ))
            .row(modal_kv(
                "wbb2",
                "Segments Analyzed",
                format!("{} entropy windows", f.segments.len()),
                k,
            ))
            .row(modal_kv(
                "wbb3",
                "Action",
                "Use right-dock Scanner to jump Hex / Wave".into(),
                k,
            )),
        WorkbenchTab::MatrixSolver => Column::nested("wb_s")
            .spacing(8, 5)
            .label(
                Label::themed("t", "Monotonic Surface & Axis Solver")
                    .text_style(sans_bold(12, k.ink)),
            )
            .row(modal_kv(
                "wbs1",
                "Endian Guess",
                "Big-Endian (u16) 94% match".into(),
                k,
            ))
            .row(modal_kv(
                "wbs2",
                "Gradient Smoothness",
                "0.91 (likely fueling surface)".into(),
                k,
            ))
            .row(modal_kv(
                "wbs3",
                "ROM Patching",
                "DISABLED (read-only)".into(),
                k,
            )),
        WorkbenchTab::Similarity => Column::nested("wb_m")
            .spacing(8, 5)
            .label(
                Label::themed("t", "Stock vs Comparison Similarity")
                    .text_style(sans_bold(12, k.ink)),
            )
            .row(modal_kv(
                "wbm1",
                "Unchanged Bytes",
                format!(
                    "{} / {ROM_LEN} ({:.2}%)",
                    ROM_LEN - f.modified_byte_count,
                    ((ROM_LEN - f.modified_byte_count) as f64 / ROM_LEN as f64) * 100.0
                ),
                k,
            ))
            .row(modal_kv(
                "wbm2",
                "Modified Bytes",
                format!(
                    "{} bytes across {} clusters",
                    f.modified_byte_count,
                    f.diff_clusters.len()
                ),
                k,
            )),
        WorkbenchTab::EcuTools => Column::nested("wb_e")
            .spacing(8, 5)
            .label(
                Label::themed("t", "ECU Hardware Profile (Offline)")
                    .text_style(sans_bold(12, k.ink)),
            )
            .row(modal_kv(
                "wbe1",
                "Detected Arch",
                "Synthetic 16-bit Big-Endian MCU".into(),
                k,
            ))
            .row(modal_kv(
                "wbe2",
                "Transport Probe",
                "Disabled (offline pilot)".into(),
                k,
            ))
            .row(modal_kv(
                "wbe3",
                "Flash Unlock",
                "Blocked by Phase 6B-0C safety scope".into(),
                k,
            )),
    };

    floating_modal_frame(
        "Reverse Engineering Workbench",
        "Checksums, definitions, blind scan, matrix solver, similarity, and offline ECU tools",
        Column::nested("wb_body")
            .row(tabs)
            .card(bordered_card("Panel", body, k.bg, k.border, 10, 6)),
        Some(("OFFLINE", k.accent_tint, k.accent)),
        k,
    )
}

fn telemetry_modal(app: &PilotApp, width: u16, _height: u16, k: KiviTokens) -> Card {
    let t = &app.fixture.telemetry;
    let gauge = Custom::graphic("rpm_gauge", "RPM arc gauge", 170, 136).paint(move |ctx| {
        let [l, top, r, b] = ctx.bounds.edges();
        let cx = f64::from(l + r) * 0.5;
        let cy = f64::from(top + b) * 0.60;
        let rad = (f64::from(r - l).min(f64::from(b - top)) * 0.46).max(24.0);
        let arc_path = |start: f64, end: f64| {
            let mut p = Path::new();
            let steps = 36;
            for i in 0..=steps {
                let a = start + (end - start) * (i as f64 / steps as f64);
                let x = cx + a.cos() * rad;
                let y = cy + a.sin() * rad;
                if i == 0 {
                    p.move_to([x, y]);
                } else {
                    p.line_to([x, y]);
                }
            }
            p
        };
        let mut canvas = lutara::Canvas::new(ctx.scene, ctx.clip, ctx.text.scale())
            .map_err(|e| std::io::Error::other(format!("{e:?}")))?;
        let _ = canvas.draw(
            &arc_path(PI * 0.85, PI * 2.15),
            Ink::Stroke(Stroke::new(10.0)),
            k.elevated,
        );
        let _ = canvas.draw(
            &arc_path(PI * 0.85, PI * 1.72),
            Ink::Stroke(Stroke::new(10.0)),
            k.accent,
        );
        let _ = canvas.draw(
            &arc_path(PI * 1.92, PI * 2.15),
            Ink::Stroke(Stroke::new(10.0)),
            k.danger,
        );
        Ok(())
    });

    let metrics = [
        ("RPM", "5,420", k.accent),
        ("MAP", "184 kPa", k.ok),
        ("AFR", "11.8 : 1", k.ink),
        ("IGN", "17.3 deg", k.warn),
        ("ECT", "89 C", k.ink),
        ("IAT", "38 C", k.secondary),
    ];
    let mut cards = Row::new("tm_metrics").spacing(0, 6);
    for (idx, (lbl, val, col)) in metrics.into_iter().enumerate() {
        cards = cards
            .card(bordered_card(
                lbl,
                Column::nested("m")
                    .keyed(idx as u64 + 1)
                    .spacing(4, 2)
                    .label(Label::themed("l", lbl).text_style(sans_bold(9, k.muted)))
                    .label(Label::themed("v", val).text_style(mono_bold(13, col))),
                k.bg,
                k.border,
                6,
                5,
            ))
            .width(Width::flex(1));
    }

    let chart_w = width.saturating_sub(240).max(320);
    let line = LineChart::new(
        "tm_line",
        format!("Replay Trace  |  {}", t.active_bank_label),
    )
    .categories(&t.timestamps)
    .series(ChartSeries::new("Fuel", t.fuel_series.clone(), k.accent))
    .series(ChartSeries::new("Boost", t.boost_series.clone(), k.ok))
    .series(ChartSeries::new("Ign", t.ign_series.clone(), k.warn))
    .smooth(true)
    .stroke_width(2.0)
    .size(chart_w, 210)
    .view();

    floating_modal_frame(
        "Live Telemetry Replay",
        "Deterministic emulator replay; live ECU serial/CAN stream disabled offline",
        Column::nested("tm_body").row(
            Row::new("tm_top")
                .align(Align::Center)
                .spacing(0, 10)
                .card(bordered_card(
                    "Gauge",
                    Column::nested("g")
                        .align(Align::Center)
                        .custom(gauge)
                        .label(
                            Label::themed("g_lbl", "5,420 RPM")
                                .text_style(mono_bold(13, k.ink))
                                .align(lutara::TextAlign::Center),
                        ),
                    k.bg,
                    k.border,
                    4,
                    6,
                ))
                .width(Width::Fixed(186))
                .column(
                    Column::nested("tm_rhs")
                        .spacing(0, 8)
                        .row(cards)
                        .custom(line),
                )
                .width(Width::flex(1)),
        ),
        Some(("EMULATOR", k.ok_tint, k.ok)),
        k,
    )
}

fn flash_modal(app: &PilotApp, k: KiviTokens) -> Card {
    let tabs = Row::new("flash_tabs")
        .spacing(0, 3)
        .button(segmented_btn(
            "fl_rw",
            "Read/Write",
            app.flash_tab == FlashTab::ReadWrite,
            false,
            k,
        ))
        .width(Width::Content)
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

    let warn_banner = bordered_card(
        "Safety lock",
        Column::nested("fl_ww").row(
            Row::new("fl_warn")
                .align(Align::Center)
                .spacing(8, 8)
                .icon(Icon::from_source("fl_wi", "Warning", icons::lock(15)).color(k.warn))
                .width(Width::Fixed(18))
                .label(
                    Label::themed(
                        "fl_wt",
                        "Read-only pilot scope: serial, J2534, CAN, OBD2, UDS, and ECU flashing controls are disabled.",
                    )
                    .text_style(sans_bold(11, k.warn)),
                )
                .width(Width::flex(1)),
        ),
        k.warn_tint,
        k.warn.opacity(120),
        8,
        6,
    );

    let tab_detail = match app.flash_tab {
        FlashTab::ReadWrite => "ECU Read/Write session (J2534 PassThru / K-Line / CAN-TP). No hardware transport linked.",
        FlashTab::Obd2 => "OBD2 Mode 01/03/04/09 diagnostics layout preview. Polling disabled.",
        FlashTab::Uds => "ISO 14229 UDS Session/SecurityAccess/TransferData console layout preview.",
        FlashTab::Moto => "Motorcycle K-Line / Kline-FastInit adapter diagnostics preview.",
        FlashTab::Terminal => "Raw hex transport console preview. All TX actions disabled.",
    };

    let controls = Row::new("fl_ctrls")
        .spacing(0, 8)
        .button(action_btn("fl_connect", "Connect ECU", false, true, k))
        .width(Width::Content)
        .button(action_btn("fl_read", "Read ROM", false, true, k))
        .width(Width::Content)
        .button(action_btn("fl_write", "Write / Flash ROM", false, true, k))
        .width(Width::Content)
        .button(action_btn("fl_send", "Send Frame", false, true, k))
        .width(Width::Content);

    floating_modal_frame(
        "ECU Flash & Diagnostics",
        "Hardware I/O surface structure (all write, flash, and connect actions strictly disabled)",
        Column::nested("fl_body")
            .card(warn_banner)
            .row(tabs)
            .card(bordered_card(
                "Console",
                Column::nested("fl_c")
                    .spacing(10, 8)
                    .label(Label::themed("fl_desc", tab_detail).text_style(sans(11, k.secondary)))
                    .row(modal_kv(
                        "fl_k1",
                        "Detected Adapters",
                        "None (offline qualification)".into(),
                        k,
                    ))
                    .row(modal_kv(
                        "fl_k2",
                        "Protocol",
                        "ISO 15765-4 CAN / J2534 (unlinked)".into(),
                        k,
                    ))
                    .row(modal_kv(
                        "fl_k3",
                        "Safety Gate",
                        "Phase 6B-0C Read-Only Lock".into(),
                        k,
                    ))
                    .row(controls),
                k.bg,
                k.border,
                10,
                6,
            )),
        Some(("LOCKED", k.danger_tint, k.danger)),
        k,
    )
}

fn map_properties(app: &PilotApp, k: KiviTokens) -> Card {
    let def = &app.fixture.defs[app.selected_map];
    floating_modal_frame(
        "Map Properties",
        "Calibration definition metadata and scaling specification (read-only)",
        Column::nested("mp_body").card(bordered_card(
            "Definition",
            Column::nested("mp_c")
                .spacing(8, 5)
                .row(modal_kv("mp1", "Name", def.name.clone(), k))
                .row(modal_kv("mp2", "Category", def.category.clone(), k))
                .row(modal_kv(
                    "mp3",
                    "Start Address",
                    format!("0x{:04X}", def.address),
                    k,
                ))
                .row(modal_kv(
                    "mp4",
                    "Dimensions",
                    format!("{} rows x {} cols", def.rows, def.cols),
                    k,
                ))
                .row(modal_kv(
                    "mp5",
                    "Storage Type",
                    format!("{:?} ({:?})", def.dtype, def.endian),
                    k,
                ))
                .row(modal_kv(
                    "mp6",
                    "Scaling Equation",
                    def.scaling.equation.clone(),
                    k,
                ))
                .row(modal_kv(
                    "mp7",
                    "Engineering Unit",
                    def.scaling.unit.clone(),
                    k,
                ))
                .row(modal_kv(
                    "mp8",
                    "Write Access",
                    "Read-only fixture".into(),
                    k,
                )),
            k.bg,
            k.border,
            8,
            6,
        )),
        Some(("META", k.accent_tint, k.accent)),
        k,
    )
}

fn multi_rom_compare(app: &PilotApp, k: KiviTokens) -> Card {
    let f = &app.fixture;
    floating_modal_frame(
        "Multi-ROM Compare",
        "Side-by-side comparison of loaded fixture snapshots",
        Column::nested("mr_body")
            .card(bordered_card(
                "Stock Snapshot",
                Column::nested("mr1")
                    .spacing(6, 4)
                    .row(modal_kv("mrs1", "Label", "Synthetic Stock Base".into(), k))
                    .row(modal_kv(
                        "mrs2",
                        "SHA-256",
                        short_sha(&f.original_sha256),
                        k,
                    ))
                    .row(modal_kv(
                        "mrs3",
                        "CRC32 / mod256",
                        format!("0x{:08X} / 0x{:02X}", f.original_crc32, f.original_mod256),
                        k,
                    )),
                k.bg,
                k.border,
                8,
                6,
            ))
            .card(bordered_card(
                "Comparison Snapshot",
                Column::nested("mr2")
                    .spacing(6, 4)
                    .row(modal_kv("mrc1", "Label", "Synthetic Tuned Delta".into(), k))
                    .row(modal_kv(
                        "mrc2",
                        "SHA-256",
                        short_sha(&f.modified_sha256),
                        k,
                    ))
                    .row(modal_kv(
                        "mrc3",
                        "CRC32 / mod256",
                        format!("0x{:08X} / 0x{:02X}", f.modified_crc32, f.modified_mod256),
                        k,
                    ))
                    .row(modal_kv(
                        "mrc4",
                        "Differing Bytes",
                        format!(
                            "{} bytes ({} clusters)",
                            f.modified_byte_count,
                            f.diff_clusters.len()
                        ),
                        k,
                    )),
                k.bg,
                k.border,
                8,
                6,
            )),
        Some(("2 ROMS", k.accent_tint, k.accent)),
        k,
    )
}

fn shortcuts_modal(app: &PilotApp, k: KiviTokens) -> Card {
    let filters = Row::new("shortcuts_filters")
        .spacing(0, 4)
        .button(segmented_btn(
            "sc_all",
            "All",
            app.shortcuts_filter == "all",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "sc_nav",
            "Navigation",
            app.shortcuts_filter == "Navigation",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "sc_grid",
            "Matrix",
            app.shortcuts_filter == "Matrix",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "sc_hex",
            "Hex",
            app.shortcuts_filter == "Hex",
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "sc_wave",
            "Waveform",
            app.shortcuts_filter == "Waveform",
            false,
            k,
        ))
        .width(Width::Content);

    let items = [
        ("Navigation", "Ctrl+K", "Open Command Palette"),
        ("Navigation", "Esc", "Dismiss active menu or modal"),
        (
            "Matrix",
            "Arrows / Tab",
            "Move active calibration cell focus",
        ),
        (
            "Matrix",
            "Compare toggle",
            "Switch between Stock and Delta view",
        ),
        (
            "Hex",
            "0xOffset + Go",
            "Jump read-only hex cursor to address",
        ),
        ("Hex", "Find hex", "Search byte sequence across 64 KiB ROM"),
        ("Waveform", "Prev / Next", "Step min/max envelope window"),
        (
            "Waveform",
            "Zoom +/- / Fit",
            "Adjust binary envelope resolution",
        ),
    ];
    let mut rows = Column::nested("sc_rows").spacing(0, 4);
    for (idx, (cat, chord, desc)) in items.into_iter().enumerate() {
        if app.shortcuts_filter != "all" && app.shortcuts_filter != cat {
            continue;
        }
        rows = rows.row(
            Row::new("sc_r")
                .keyed(idx as u64 + 1)
                .align(Align::Center)
                .spacing(0, 8)
                .card(badge_chip("sc_k", chord, k.elevated, k.ink))
                .width(Width::Fixed(118))
                .label(Label::themed("sc_d", desc).text_style(sans(11, k.secondary)))
                .width(Width::flex(1))
                .card(badge_chip("sc_c", cat, k.bg, k.muted))
                .width(Width::Content),
        );
    }

    floating_modal_frame(
        "Keyboard Shortcuts",
        "Reference bindings for desktop navigation and inspection",
        Column::nested("sc_body")
            .row(filters)
            .card(bordered_card("Keys", rows, k.bg, k.border, 8, 6)),
        None,
        k,
    )
}

fn how_to_use(app: &PilotApp, k: KiviTokens) -> Card {
    let controls = Row::new("guide_controls")
        .align(Align::Center)
        .spacing(0, 4)
        .button(segmented_btn("lang_en", "EN", !app.guide_lang_id, false, k))
        .width(Width::Content)
        .button(segmented_btn("lang_id", "ID", app.guide_lang_id, false, k))
        .width(Width::Content)
        .separator(Separator::new("g_sep"))
        .button(segmented_btn(
            "ch_0",
            "Start",
            app.guide_chapter == 0,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "ch_1",
            "Maps",
            app.guide_chapter == 1,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "ch_2",
            "Binary",
            app.guide_chapter == 2,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "ch_3",
            "Safety",
            app.guide_chapter == 3,
            false,
            k,
        ))
        .width(Width::Content);

    let (heading, body) = match (app.guide_lang_id, app.guide_chapter) {
        (false, 0) => ("Getting Started", "Open the deterministic 64 KiB sample ROM with definitions, then navigate categories in the Map Explorer or press Ctrl+K to jump directly to any surface."),
        (false, 1) => ("2D Matrix, 3D Surface & Scalar Views", "Use the viewbar to switch between 2D Table, Split 3D, Split Wave, Full Waveform, Full 3D, and Memory Map. Compare mode highlights byte deltas against the stock baseline."),
        (false, 2) => ("Hex Inspector, Waveform & Memory Map", "Inspect raw ROM bytes with 8/16/32/F32 decoding, endianness toggles, search, entropy segments, and direct Hex/Wave jumps from the Scanner or Change Ledger."),
        (false, _) => ("Read-Only Qualification Scope", "Phase 6B-0C validates complete visual fidelity and layout geometry offline. Flashing, ECU serial I/O, and ROM modification remain strictly disabled."),
        (true, 0) => ("Mulai Cepat", "Buka sampel ROM 64 KiB beserta definisi, lalu navigasi kategori di Map Explorer atau tekan Ctrl+K untuk melompat langsung ke panel atau peta kalibrasi."),
        (true, 1) => ("Tabel 2D, Permukaan 3D & Skalar", "Gunakan viewbar untuk berpindah antara 2D Table, Split 3D, Split Wave, Full Waveform, Full 3D, dan Memory Map. Mode Compare menampilkan selisih terhadap stok."),
        (true, 2) => ("Inspektor Hex, Waveform & Peta Memori", "Tinjau byte ROM mentah dengan dekode 8/16/32/F32, pilihan endian, pencarian pola, segmen entropi, dan lompatan langsung ke Hex atau Wave dari Scanner."),
        (true, _) => ("Batasan Kualifikasi Read-Only", "Phase 6B-0C memvalidasi fidelitas visual dan geometri tata letak secara luring. Penulisan ROM, komunikasi ECU, dan flashing tetap dinonaktifkan."),
    };

    floating_modal_frame(
        "How To Use kiviTuner",
        "Bilingual EN / ID quick-reference guide",
        Column::nested("ht_body").row(controls).card(bordered_card(
            "Chapter",
            Column::nested("ht_c")
                .spacing(10, 6)
                .label(Label::themed("ht_h", heading).text_style(sans_bold(13, k.ink)))
                .label(Label::themed("ht_p", body).text_style(sans(12, k.secondary))),
            k.bg,
            k.border,
            12,
            6,
        )),
        Some((
            if app.guide_lang_id { "ID" } else { "EN" },
            k.accent_tint,
            k.accent,
        )),
        k,
    )
}

fn about_modal(app: &PilotApp, k: KiviTokens) -> Card {
    floating_modal_frame(
        "About kiviTuner",
        "KaivyLabs Native Rust Edition (Phase 6B-0C UI Audit)",
        Column::nested("ab_body")
            .row(
                Row::new("ab_brand")
                    .align(Align::Center)
                    .spacing(0, 12)
                    .image(Image::new("ab_logo", "kiviTuner logo", app.logo_32.clone()))
                    .width(Width::Fixed(36))
                    .column(
                        Column::nested("ab_bt")
                            .spacing(0, 2)
                            .label(
                                Label::themed("ab_n", "kiviTuner v0.1.16")
                                    .text_style(sans_bold(16, k.ink)),
                            )
                            .label(
                                Label::themed(
                                    "ab_s",
                                    "Built with Lutara 0.1.0-dev.6 (CPU profile)",
                                )
                                .text_style(sans(11, k.muted)),
                            ),
                    )
                    .width(Width::flex(1)),
            )
            .card(bordered_card(
                "Info",
                Column::nested("ab_i")
                    .spacing(8, 4)
                    .row(modal_kv(
                        "ab1",
                        "Engine",
                        "lutara =0.1.0-dev.6 (desktop-cpu, visualization)".into(),
                        k,
                    ))
                    .row(modal_kv(
                        "ab2",
                        "Unsafe Policy",
                        "#![forbid(unsafe_code)]".into(),
                        k,
                    ))
                    .row(modal_kv(
                        "ab3",
                        "Mode",
                        "Read-only offline qualification".into(),
                        k,
                    )),
                k.bg,
                k.border,
                8,
                6,
            )),
        Some(("v0.1.16", k.accent_tint, k.accent)),
        k,
    )
}

fn smart_open(_app: &PilotApp, k: KiviTokens) -> Card {
    floating_modal_frame(
        "Smart Open (Preview)",
        "Load deterministic offline sample fixtures for qualification",
        Column::nested("so_body")
            .label(
                Label::themed(
                    "so_note",
                    "Real disk file dialogs remain deferred to Phase 6B-1. Choose a deterministic sample fixture below:",
                )
                .text_style(sans(11, k.secondary)),
            )
            .row(
                Row::new("empty_actions")
                    .spacing(0, 8)
                    .button(action_btn("load_sample", "Sample ROM + Definitions (64 KiB)", true, false, k))
                    .width(Width::flex(1))
                    .button(action_btn("load_rom", "ROM Only (No Defs)", false, false, k))
                    .width(Width::Content),
            ),
        Some(("SAMPLE", k.accent_tint, k.accent)),
        k,
    )
}

fn export_guard(app: &PilotApp, k: KiviTokens) -> Card {
    let f = &app.fixture;
    floating_modal_frame(
        "Export Checksum Guard",
        "Pre-export verification summary (writing to disk is disabled in Phase 6B-0C)",
        Column::nested("ex_body")
            .card(bordered_card(
                "Verification",
                Column::nested("ex_c")
                    .spacing(8, 5)
                    .row(modal_kv(
                        "ex1",
                        "Stock CRC32",
                        format!("0x{:08X}", f.original_crc32),
                        k,
                    ))
                    .row(modal_kv(
                        "ex2",
                        "Comparison CRC32",
                        format!("0x{:08X}", f.modified_crc32),
                        k,
                    ))
                    .row(modal_kv(
                        "ex3",
                        "Modified Bytes",
                        format!("{} bytes", f.modified_byte_count),
                        k,
                    ))
                    .row(modal_kv(
                        "ex4",
                        "Disk Write",
                        "BLOCKED (read-only pilot)".into(),
                        k,
                    )),
                k.bg,
                k.border,
                8,
                6,
            ))
            .row(
                Row::new("ex_btns")
                    .button(action_btn(
                        "ex_confirm",
                        "Export Modified BIN",
                        false,
                        true,
                        k,
                    ))
                    .width(Width::Content),
            ),
        Some(("DISABLED", k.warn_tint, k.warn)),
        k,
    )
}

fn session_scope(app: &PilotApp, k: KiviTokens) -> Card {
    let f = &app.fixture;
    floating_modal_frame(
        "Session Safety Scope",
        "Offline qualification boundaries and invariant hashes",
        Column::nested("ss_body").card(bordered_card(
            "Boundaries",
            Column::nested("ss_c")
                .spacing(8, 5)
                .row(modal_kv(
                    "ss1",
                    "Fixture",
                    "Deterministic 64 KiB synthetic ROM".into(),
                    k,
                ))
                .row(modal_kv(
                    "ss2",
                    "Original SHA-256",
                    short_sha(&f.original_sha256),
                    k,
                ))
                .row(modal_kv(
                    "ss3",
                    "Hardware I/O",
                    "Disabled (no serial / J2534 / CAN)".into(),
                    k,
                ))
                .row(modal_kv(
                    "ss4",
                    "ROM Writes",
                    "Disabled (HexView read-only)".into(),
                    k,
                ))
                .row(modal_kv(
                    "ss5",
                    "Lutara Pin",
                    "lutara =0.1.0-dev.6 (crates.io)".into(),
                    k,
                )),
            k.bg,
            k.border,
            8,
            6,
        )),
        Some(("READ-ONLY", k.ok_tint, k.ok)),
        k,
    )
}
