use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, Column, Justify, Label, Row,
    Separator, TextInput, Width,
};

use super::chrome::{modal_header_row, ModalWindowCtx};
use crate::app::{PilotApp, WorkbenchTab};
use crate::fixture::short_sha;
use crate::theme::badge_chip;
use crate::theme::{
    bordered_card, input_surface, modal_surface, mono, mono_bold, sans, sans_bold, segmented_btn,
    KiviTokens,
};

fn checkbox_pill(key: &'static str, label: &'static str, checked: bool, k: KiviTokens) -> Button {
    let mark = if checked { "[x]" } else { "[ ]" };
    Button::themed(key, format!("{mark} {label}"))
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(11, if checked { k.ink } else { k.muted }))
        .style(ButtonStyle {
            fill: Some(if checked { k.accent_tint } else { k.bg }),
            foreground: Some(if checked { k.accent } else { k.muted }),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            border: Some(if checked { k.accent_border } else { k.border }),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((8, 4)),
            ..ButtonStyle::default()
        })
}

fn primary_tint_btn(
    key: &'static str,
    label: &'static str,
    disabled: bool,
    k: KiviTokens,
) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans_bold(11, if disabled { k.muted } else { k.accent }))
        .style(ButtonStyle {
            fill: Some(if disabled { k.bg } else { k.accent_tint }),
            foreground: Some(if disabled { k.muted } else { k.accent }),
            hover_fill: Some(k.accent_border),
            hover_foreground: Some(k.ink),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            border: Some(if disabled { k.border } else { k.accent_border }),
            border_width: Some(1),
            radius: Some(5),
            padding: Some((10, 5)),
            ..ButtonStyle::default()
        })
        .disabled(disabled)
}

fn ok_tint_btn(key: &'static str, label: &'static str, disabled: bool, k: KiviTokens) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans_bold(11, if disabled { k.muted } else { k.ok }))
        .style(ButtonStyle {
            fill: Some(if disabled { k.bg } else { k.ok_tint }),
            foreground: Some(if disabled { k.muted } else { k.ok }),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            border: Some(if disabled {
                k.border
            } else {
                k.ok.opacity(120)
            }),
            border_width: Some(1),
            radius: Some(5),
            padding: Some((10, 5)),
            ..ButtonStyle::default()
        })
        .disabled(disabled)
}

fn labeled_input(
    idx: u64,
    scope: &'static str,
    key: &'static str,
    label: &'static str,
    val: &str,
    placeholder: &'static str,
    k: KiviTokens,
) -> Column {
    Column::nested(scope)
        .keyed(idx)
        .spacing(0, 3)
        .label(Label::themed("lbl", label).text_style(sans(10, k.secondary)))
        .text_input(
            TextInput::new(key, label, val)
                .placeholder(placeholder)
                .hide_label(true)
                .surface(input_surface(k)),
        )
}

pub fn workbench_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let f = &app.fixture;
    let wb = &app.workbench;

    let lead = Row::new("wb_lead")
        .align(Align::Center)
        .spacing(0, 8)
        .label(Label::themed("wb_title", "Calibration Workbench").text_style(sans_bold(13, k.ink)))
        .width(Width::Content)
        .card(badge_chip(
            "wb_rom",
            &format!("ROM {:.1} KiB", app.session.shadow().len() as f64 / 1024.0),
            k.elevated,
            k.muted,
        ))
        .width(Width::Content);
    let header = modal_header_row(ctx, lead, None, k);

    let tabs = Row::new("workbench_tabs")
        .spacing(0, 4)
        .button(segmented_btn(
            "wb_blind",
            "Auto-Scan",
            app.workbench_tab == WorkbenchTab::BlindScan,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "wb_defs",
            "A2L / DAMOS / XDF",
            app.workbench_tab == WorkbenchTab::Definitions,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "wb_sim",
            "Similar & Migration",
            app.workbench_tab == WorkbenchTab::Similarity,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "wb_checksums",
            "Auto Checksums",
            app.workbench_tab == WorkbenchTab::Checksums,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "wb_solver",
            "Edit & Scaling",
            app.workbench_tab == WorkbenchTab::MatrixSolver,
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

    let content = match app.workbench_tab {
        WorkbenchTab::BlindScan => {
            let live_cands = &app.domain.scanner_results;
            let mut results = Column::nested("wb_scan_rows").spacing(0, 4);
            if !live_cands.is_empty() {
                for (i, c) in live_cands.iter().take(6).enumerate() {
                    let row = Row::new("wb_cand_row")
                        .keyed(i as u64 + 1)
                        .align(Align::Center)
                        .spacing(0, 8)
                        .label(
                            Label::themed("addr", format!("0x{:04X}", c.address))
                                .text_style(mono_bold(11, k.accent)),
                        )
                        .width(Width::Fixed(72))
                        .label(
                            Label::themed("dims", format!("{}x{}", c.rows, c.cols))
                                .text_style(mono(11, k.ink)),
                        )
                        .width(Width::Fixed(58))
                        .label(
                            Label::themed("lbl", c.label.clone()).text_style(sans(11, k.secondary)),
                        )
                        .width(Width::flex(1))
                        .card(badge_chip(
                            "sc",
                            &format!("score {}%", c.confidence),
                            k.ok_tint,
                            k.ok,
                        ))
                        .width(Width::Content);
                    results = results.row(row);
                }
            } else {
                results = results.label(
                    Label::themed("wb_scan_empty", &app.domain.scanner_status)
                        .text_style(sans(10, k.muted)),
                );
            }
            Column::nested("wb_blind_col")
                .spacing(0, 10)
                .row(
                    Row::new("wb_scan_opts")
                        .spacing(0, 6)
                        .button(checkbox_pill("chk_1d", "1D Curves", wb.scan_1d, k))
                        .width(Width::Content)
                        .button(checkbox_pill("chk_8bit", "8-Bit Tables", wb.scan_8bit, k))
                        .width(Width::Content)
                        .button(checkbox_pill("chk_32bit", "32-Bit Tables", wb.scan_32bit, k))
                        .width(Width::Content)
                        .button(checkbox_pill("chk_flat", "Include Flat", wb.scan_flat, k))
                        .width(Width::Content)
                        .button(checkbox_pill(
                            "chk_dyn",
                            "Dynamic (No Cap)",
                            wb.scan_dynamic,
                            k,
                        ))
                        .width(Width::Content),
                )
                .row(
                    Row::new("wb_scan_run")
                        .align(Align::Center)
                        .spacing(0, 10)
                        .button(primary_tint_btn(
                            "run_scan",
                            "Run Blind V3 Auto-Scan",
                            false,
                            k,
                        ))
                        .width(Width::Content)
                        .label(
                            Label::themed(
                                "wb_scan_hint",
                                "Run Auto-Scan + Classifier on the loaded ROM to detect non-overlapping 2D/1D tables.",
                            )
                            .text_style(sans(11, k.muted)),
                        )
                        .width(Width::flex(1)),
                )
                .card(bordered_card(
                    "Scan Candidates",
                    Column::nested("wb_sc_card")
                        .spacing(8, 6)
                        .row(
                            Row::new("wb_sc_hdr")
                                .justify(Justify::Between)
                                .label(
                                    Label::themed(
                                        "t",
                                        format!(
                                            "Detected Candidates ({} live offline)",
                                            live_cands.len()
                                        ),
                                    )
                                    .text_style(sans_bold(11, k.ink)),
                                )
                                .card(badge_chip("ro", "READ-ONLY", k.elevated, k.muted))
                                .width(Width::Content),
                        )
                        .separator(Separator::new("wb_sc_sep"))
                        .column(results),
                    k.bg,
                    k.border,
                    10,
                    6,
                ))
        }
        WorkbenchTab::Definitions => {
            let fmts = ["A2L", "DAMOS", "XDF", "CSV", "ADX", "XML", "INI", "KP", "OLS"];
            let mut fmt_row = Row::new("wb_defs_fmt").spacing(0, 4);
            for (idx, fmt) in fmts.into_iter().enumerate() {
                let key = match idx {
                    0 => "fmt_0",
                    1 => "fmt_1",
                    2 => "fmt_2",
                    3 => "fmt_3",
                    4 => "fmt_4",
                    5 => "fmt_5",
                    6 => "fmt_6",
                    7 => "fmt_7",
                    _ => "fmt_8",
                };
                fmt_row = fmt_row
                    .button(segmented_btn(key, fmt, wb.def_format == idx, false, k))
                    .width(Width::Content);
            }
            Column::nested("wb_defs_col")
                .spacing(0, 10)
                .card(bordered_card(
                    "Export Active Definitions",
                    Column::nested("wb_exp_defs_col").row(
                        Row::new("wb_exp_defs")
                            .align(Align::Center)
                            .justify(Justify::Between)
                            .label(
                                Label::themed(
                                    "ed_lbl",
                                    format!(
                                        "Export Active Definitions ({} maps)",
                                        app.session.defs.len()
                                    ),
                                )
                                .text_style(sans(11, k.secondary)),
                            )
                            .row(
                                Row::new("wb_exp_btns")
                                    .spacing(0, 4)
                                    .button(primary_tint_btn("ex_xdf", "Export .xdf", false, k))
                                    .width(Width::Content)
                                    .button(primary_tint_btn("ex_json", "Export .json", false, k))
                                    .width(Width::Content)
                            ),
                    ),
                    k.bg,
                    k.border,
                    6,
                    6,
                ))
                .card(bordered_card(
                    "Definition Format",
                    Column::nested("wb_def_box")
                        .spacing(8, 8)
                        .row(fmt_row)
                        .row(
                            Row::new("wb_def_controls")
                                .align(Align::Center)
                                .spacing(0, 8)
                                .column(labeled_input(
                                    1,
                                    "wb_defs",
                                    "base_offset",
                                    "Base Offset",
                                    &wb.def_base_offset,
                                    "0x0",
                                    k,
                                ))
                                .width(Width::Fixed(160))
                                .button(primary_tint_btn("load_def", "Load File", true, k))
                                .width(Width::Content)
                                .button(primary_tint_btn("parse_def", "Parse Definition", true, k))
                                .width(Width::Content)
                                .label(
                                    Label::themed(
                                        "def_ro",
                                        "Use Smart Open to import XDF/XML/INI/CSV/A2L/KP/DAMOS/OLS.",
                                    )
                                    .text_style(sans(10, k.muted)),
                                )
                                .width(Width::flex(1)),
                        ),
                    k.bg,
                    k.border,
                    10,
                    6,
                ))
                .card(bordered_card(
                    "Fixture Preview",
                    Column::nested("wb_def_prev")
                        .spacing(0, 4)
                        .label(
                            Label::themed(
                                "pv_h",
                                format!(
                                    "Active format: {}  |  {} loaded definitions  |  {} indexed cells",
                                    fmts[wb.def_format.min(8)],
                                    app.session.defs.len(),
                                    f.entries.len()
                                ),
                            )
                            .text_style(mono(11, k.ink)),
                        )
                        .label(
                            Label::themed(
                                "pv_s",
                                "Select a format above and use Smart Open to import XDF, A2L, KP, DAMOS, OLS, XML, INI, or CSV definitions offline.",
                            )
                            .text_style(sans(11, k.muted)),
                        ),
                    k.bg,
                    k.border,
                    10,
                    6,
                ))
        }
        WorkbenchTab::Similarity => Column::nested("wb_sim_col")
            .spacing(0, 10)
            .row(
                Row::new("wb_sim_mode")
                    .spacing(0, 6)
                    .button(segmented_btn(
                        "sim_in_rom",
                        "Find Similar in ROM",
                        !wb.sim_cross_rom,
                        false,
                        k,
                    ))
                    .width(Width::Content)
                    .button(segmented_btn(
                        "sim_cross",
                        "Cross-ROM Migration",
                        wb.sim_cross_rom,
                        false,
                        k,
                    ))
                    .width(Width::Content),
            )
            .row(
                Row::new("wb_sim_inputs")
                    .spacing(0, 8)
                    .column(labeled_input(
                        1,
                        "wb_sim",
                        "addr",
                        "Source Address",
                        &wb.sim_addr,
                        "0x0400",
                        k,
                    ))
                    .width(Width::flex(1))
                    .column(labeled_input(
                        2, "wb_sim", "rows", "Rows", &wb.sim_rows, "8", k,
                    ))
                    .width(Width::Fixed(80))
                    .column(labeled_input(
                        3, "wb_sim", "cols", "Cols", &wb.sim_cols, "12", k,
                    ))
                    .width(Width::Fixed(80))
                    .column(labeled_input(
                        4,
                        "wb_sim",
                        "pearson",
                        "Min Pearson r",
                        &wb.sim_pearson,
                        "0.9",
                        k,
                    ))
                    .width(Width::Fixed(110))
                    .column(labeled_input(
                        5,
                        "wb_sim",
                        "nrmse",
                        "Max NRMSE",
                        &wb.sim_nrmse,
                        "0.2",
                        k,
                    ))
                    .width(Width::Fixed(110)),
            )
            .card(bordered_card(
                "Auto-Port",
                Column::nested("wb_port")
                    .spacing(10, 6)
                    .row(
                        Row::new("port_h")
                            .justify(Justify::Between)
                            .label(
                                Label::themed("pt", "1-Click Auto-Port Definitions Across ROMs")
                                    .text_style(sans_bold(11, k.ink)),
                            )
                            .label(
                                Label::themed(
                                    "ps",
                                    format!("Source definitions: {}", app.session.defs.len()),
                                )
                                .text_style(mono(10, k.muted)),
                            ),
                    )
                    .label(
                        Label::themed(
                            "pd",
                            "Migrates loaded XDF/A2L tables, scalars, and axes to a related software revision using weighted Pearson r + NRMSE scoring.",
                        )
                        .text_style(sans(10, k.muted)),
                    )
                    .row(
                        Row::new("port_f")
                            .align(Align::Center)
                            .justify(Justify::Between)
                                .label(
                                    Label::themed("pf_m", &app.parity.sim_result_summary)
                                        .text_style(mono(10, k.secondary)),
                                )
                                .button(primary_tint_btn(
                                    "run_port",
                                    if wb.sim_cross_rom {
                                        "Run Auto-Port (Offline)"
                                    } else {
                                        "Search Similar (Offline)"
                                    },
                                    false,
                                    k,
                                ))
                            .width(Width::Content),
                    ),
                k.bg,
                k.border,
                10,
                6,
            )),
        WorkbenchTab::Checksums => {
            let mut cov = Row::new("wb_cs_cov").spacing(0, 4);
            for (i, lbl) in ["All", "Full", "Partial", "Exp"].into_iter().enumerate() {
                let key = match i {
                    0 => "cov_0",
                    1 => "cov_1",
                    2 => "cov_2",
                    _ => "cov_3",
                };
                cov = cov
                    .button(segmented_btn(key, lbl, wb.checksum_cov == i, false, k))
                    .width(Width::Content);
            }
            let cs_summary_text = app.domain.checksum_audit.as_ref().map(|a| a.summary.clone());
            let mut cs_col = Column::nested("wb_cs_col").spacing(0, 8).row(
                Row::new("wb_cs_top")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .spacing(0, 8)
                    .label(
                        Label::themed(
                            "cs_reg",
                            app.domain
                                .checksum_audit
                                .as_ref()
                                .map(|a| {
                                    format!(
                                        "{} engines (ECU {} + OEM {})",
                                        a.total_engines(),
                                        a.supported_engines_count,
                                        a.oem_registry_count,
                                    )
                                })
                                .unwrap_or_else(|| {
                                    let ecu =
                                        kivi_checksum::multi_ecu::list_supported_checksum_engines()
                                            .len();
                                    let oem = crate::checksum_engine::catalog_oem_algorithms().len();
                                    format!(
                                        "Registered Engines: {} offline checks (ECU {ecu} + OEM {oem})",
                                        ecu + oem
                                    )
                                }),
                        )
                        .text_style(sans(11, k.secondary)),
                    )
                    .width(Width::flex(1))
                    .row(
                        Row::new("cs_btns")
                            .spacing(0, 6)
                            .button(primary_tint_btn("cs_moto", "Auto-Detect Moto", false, k))
                            .width(Width::Content)
                            .button(ok_tint_btn("cs_all", "Verify All", false, k))
                            .width(Width::Content),
                    )
                    .width(Width::Content),
            );
            if let Some(summary) = cs_summary_text {
                cs_col = cs_col.label(
                    Label::themed("cs_sum", summary).text_style(sans(10, k.muted)),
                );
            }
            cs_col
                .row(
                    Row::new("wb_cs_filter")
                        .align(Align::Center)
                        .spacing(0, 8)
                        .column(labeled_input(
                            1,
                            "wb_cs",
                            "search",
                            "Filter OEM Checksum Catalog",
                            &wb.checksum_search,
                            "e.g. Bosch, Keihin, Denso...",
                            k,
                        ))
                        .width(Width::flex(1))
                        .row(cov)
                        .width(Width::Content),
                )
                .card(bordered_card(
                    "Fixture CRC32",
                    Column::nested("wb_cs_card")
                        .spacing(10, 5)
                        .row(
                            Row::new("cs_c_h")
                                .align(Align::Center)
                                .justify(Justify::Between)
                                .label(
                                    Label::themed("t", "Active Fixture Checksum Verification")
                                        .text_style(sans_bold(11, k.ink)),
                                )
                                .row(
                                    Row::new("cs_c_b")
                                        .spacing(0, 6)
                                        .card(badge_chip(
                                            "cs_ro",
                                            "SHADOW ONLY",
                                            k.ok_tint,
                                            k.ok,
                                        ))
                                        .width(Width::Content)
                                        .button(ok_tint_btn(
                                            "repair",
                                            if app.domain.checksum_repair_armed.is_some() {
                                                "Confirm Repair"
                                            } else {
                                                "Repair Shadow"
                                            },
                                            !(app
                                                .domain
                                                .checksum_audit
                                                .as_ref()
                                                .is_some_and(|a| a.has_repairable()
                                                    && a.has_mismatch())
                                                || !app.active_xdf_checksums().is_empty()),
                                            k,
                                        ))
                                        .width(Width::Content)
                                        .button(primary_tint_btn(
                                            "repair_cancel",
                                            "Cancel",
                                            app.domain.checksum_repair_armed.is_none(),
                                            k,
                                        ))
                                        .width(Width::Content),
                                ),
                        )
                        .separator(Separator::new("cs_sep"))
                        .row(
                            Row::new("cs_kv1")
                                .spacing(0, 12)
                                .label(
                                    Label::themed(
                                        "a",
                                        format!("Stock CRC32: 0x{:08X}", f.original_crc32),
                                    )
                                    .text_style(mono(11, k.ink)),
                                )
                                .label(
                                    Label::themed(
                                        "b",
                                        format!("Fixture Compare CRC32: 0x{:08X}", f.modified_crc32),
                                    )
                                    .text_style(mono(11, k.warn)),
                                ),
                        )
                        .row(
                            Row::new("cs_kv2")
                                .spacing(0, 12)
                                .label(
                                    Label::themed(
                                        "a",
                                        format!("Stock mod-256: 0x{:02X}", f.original_mod256),
                                    )
                                    .text_style(mono(11, k.secondary)),
                                )
                                .label(
                                    Label::themed(
                                        "b",
                                        format!("Fixture Compare mod-256: 0x{:02X}", f.modified_mod256),
                                    )
                                    .text_style(mono(11, k.secondary)),
                                )
                                .label(
                                    Label::themed(
                                        "c",
                                        format!("SHA-256: {}", short_sha(&f.original_sha256)),
                                    )
                                    .text_style(mono(11, k.muted)),
                                ),
                        ),
                    k.bg,
                    k.border,
                    10,
                    6,
                ))
        }
        WorkbenchTab::MatrixSolver => Column::nested("wb_edit_col")
            .spacing(0, 10)
            .row(
                Row::new("wb_edit_split")
                    .align(Align::Stretch)
                    .spacing(0, 10)
                    .card(bordered_card(
                        "Selection Operations",
                        Column::nested("wb_ops")
                            .spacing(10, 8)
                            .label(
                                Label::themed("op_t", "Selection Operations (Offline Shadow RAM)")
                                    .text_style(sans_bold(11, k.ink)),
                            )
                            .label(
                                Label::themed("op_s", "Selection: Entire active matrix")
                                    .text_style(sans(10, k.muted)),
                            )
                            .row(
                                Row::new("op_row")
                                    .spacing(0, 6)
                                    .label(
                                        Label::themed(
                                            "op_m",
                                            format!(
                                                "Op: {}  |  Delta: {}",
                                                match wb.edit_op {
                                                    1 => "Multiply",
                                                    2 => "Set Value",
                                                    _ => "Add Delta",
                                                },
                                                wb.edit_delta
                                            ),
                                        )
                                        .text_style(mono(11, k.secondary)),
                                    )
                                    .width(Width::Content)
                                    .button(primary_tint_btn("apply_ed", "Apply Edit", false, k))
                                    .width(Width::Content)
                                    .button(primary_tint_btn("copy_tsv", "Copy TSV", false, k))
                                    .width(Width::Content)
                                    .button(primary_tint_btn("paste_tsv", "Paste TSV", app.parity.clipboard_tsv.is_empty(), k))
                                    .width(Width::Content),
                            )
                            .separator(Separator::new("op_sep"))
                            .label(
                                Label::themed("ip_t", "Region Interpolation")
                                    .text_style(sans_bold(11, k.ink)),
                            )
                            .label(
                                Label::themed("ip_s", "Linear  |  All Four Sides")
                                    .text_style(sans(10, k.muted)),
                            )
                            .button(primary_tint_btn("interp", "Interpolate Region", false, k)),
                        k.bg,
                        k.border,
                        10,
                        6,
                    ))
                    .width(Width::flex(1))
                    .card(bordered_card(
                        "Factor & Offset Conversion Solver",
                        Column::nested("wb_solver")
                            .spacing(0, 8)
                            .label(
                                Label::themed("sv_t", "Factor & Offset Conversion Solver")
                                    .text_style(sans_bold(11, k.ink)),
                            )
                            .row(
                                Row::new("sv_r1")
                                    .spacing(0, 6)
                                    .column(labeled_input(
                                        1,
                                        "wb_solver",
                                        "raw_lo",
                                        "Raw Low",
                                        &wb.solver_raw_lo,
                                        "0",
                                        k,
                                    ))
                                    .width(Width::flex(1))
                                    .column(labeled_input(
                                        2,
                                        "wb_solver",
                                        "eng_lo",
                                        "Eng Low",
                                        &wb.solver_eng_lo,
                                        "0",
                                        k,
                                    ))
                                    .width(Width::flex(1)),
                            )
                            .row(
                                Row::new("sv_r2")
                                    .spacing(0, 6)
                                    .column(labeled_input(
                                        3,
                                        "wb_solver",
                                        "raw_hi",
                                        "Raw High",
                                        &wb.solver_raw_hi,
                                        "100",
                                        k,
                                    ))
                                    .width(Width::flex(1))
                                    .column(labeled_input(
                                        4,
                                        "wb_solver",
                                        "eng_hi",
                                        "Eng High",
                                        &wb.solver_eng_hi,
                                        "10",
                                        k,
                                    ))
                                    .width(Width::flex(1)),
                            )
                            .row(
                                Row::new("wb_solver_act")
                                    .align(Align::Center)
                                    .spacing(0, 8)
                                    .button(primary_tint_btn("solve", "Solve Equation", false, k))
                                    .width(Width::Content)
                                    .label(
                                        Label::themed("sv_out", &wb.solver_result)
                                            .text_style(mono_bold(11, k.accent)),
                                    )
                                    .width(Width::flex(1)),
                            ),
                        k.bg,
                        k.border,
                        10,
                        6,
                    ))
                    .width(Width::flex(1)),
            ),
        WorkbenchTab::EcuTools => Column::nested("wb_ecu_col")
            .spacing(0, 8)
            .card(bordered_card(
                "Fingerprint",
                Column::nested("wb_fp")
                    .spacing(10, 6)
                    .row(
                        Row::new("fp_h")
                            .justify(Justify::Between)
                            .label(
                                Label::themed(
                                    "t",
                                    "ECU Fingerprint, Denso SH Descriptors & DTC Tables",
                                )
                                .text_style(sans_bold(11, k.ink)),
                            )
                            .row(
                                Row::new("fp_b")
                                    .spacing(0, 6)
                                    .button(primary_tint_btn("id_rom", "Identify ROM", false, k))
                                    .width(Width::Content)
                                    .button(primary_tint_btn("scan_dtc", "Scan DTCs", false, k))
                                    .width(Width::Content),
                            ),
                    )
                    .label(
                        Label::themed("fp_res", &app.parity.ecu_tools_summary)
                            .text_style(mono(10, k.accent)),
                    )
                    .row(
                        Row::new("fp_vin")
                            .align(Align::Center)
                            .spacing(0, 8)
                            .column(labeled_input(
                                1,
                                "wb_tools",
                                "vin",
                                "17-char VIN",
                                &wb.vin_input,
                                "1FA6P8CF2H5200001",
                                k,
                            ))
                            .width(Width::flex(1))
                            .button(primary_tint_btn("dec_vin", "Decode VIN", false, k))
                            .width(Width::Content),
                    ),
                k.bg,
                k.border,
                10,
                6,
            ))
            .card(bordered_card(
                "SeedKey",
                Column::nested("wb_sk")
                    .spacing(0, 6)
                    .label(
                        Label::themed("t", "OEM SecurityAccess Seed/Key Calculator")
                            .text_style(sans_bold(11, k.ink)),
                    )
                    .row(
                        Row::new("sk_r")
                            .align(Align::Center)
                            .spacing(0, 8)
                            .column(labeled_input(
                                2,
                                "wb_tools",
                                "seed",
                                "Seed (hex)",
                                &wb.seed_input,
                                "1234",
                                k,
                            ))
                            .width(Width::Fixed(160))
                            .button(primary_tint_btn("comp_key", "Compute Key", true, k))
                            .width(Width::Content)
                            .label(
                                Label::themed(
                                    "sk_note",
                                    "Write-boundary checks & BSL stacking remain disabled offline.",
                                )
                                .text_style(sans(10, k.muted)),
                            )
                            .width(Width::flex(1)),
                    ),
                k.bg,
                k.border,
                10,
                6,
            ))
            .card(bordered_card(
                "WriteBoundary",
                Column::nested("wb_wb_col").row(
                    Row::new("wb_wb")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(
                            Label::themed(
                                "t",
                                "Motorcycle ECU Flash Write-Boundary Guard  |  Intel HEX / SREC / EOF CRC32",
                            )
                            .text_style(sans(11, k.secondary)),
                        )
                        .card(badge_chip("wb_lock", "LOCKED", k.warn_tint, k.warn))
                        .width(Width::Content),
                ),
                k.bg,
                k.border,
                6,
                6,
            )),
    };

    modal_surface(
        "Calibration Workbench",
        Column::nested("wb_shell")
            .spacing(0, 0)
            .row(header)
            .separator(Separator::new("wb_div_top"))
            .column(
                Column::nested("wb_body")
                    .spacing(12, 10)
                    .row(tabs)
                    .column(content),
            ),
        k,
    )
}
