use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Column, Custom, Image,
    Justify, Label, Rect, Row, Separator, TextInput, Width,
};

use crate::app::{CatalogueTab, FlashSection, FlashTab, GuideMode, ModalKind, PilotApp};
use crate::fixture::{short_sha, ROM_LEN};
use crate::matrix::badge_chip;
use crate::theme::{
    action_btn, bordered_card, input_surface, modal_surface, mono, mono_bold, sans, sans_bold,
    segmented_btn, KiviTokens,
};

pub fn modal_dimensions(kind: ModalKind, vw: u16, vh: u16) -> (u16, u16) {
    let (tw, th) = match kind {
        ModalKind::Telemetry => (1040, 720),
        ModalKind::Workbench => (960, 660),
        ModalKind::BinDiff => (960, 660),
        ModalKind::Toolkit => (880, 620),
        ModalKind::Catalogue => (900, 600),
        ModalKind::HowToUse => (980, 620),
        ModalKind::Shortcuts => (920, 620),
        ModalKind::MultiRomCompare => (860, 580),
        ModalKind::Flash => (780, 680),
        ModalKind::MapProperties => (660, 590),
        ModalKind::CommandPalette => (660, 480),
        ModalKind::About => (520, 540),
        ModalKind::SmartOpen => (580, 340),
        ModalKind::ExportChecksum => (560, 350),
        ModalKind::SessionScope => (520, 350),
    };
    (
        tw.min(vw.saturating_sub(28)).max(320),
        th.min(vh.saturating_sub(28)).max(240),
    )
}

fn close_button(k: KiviTokens) -> Button {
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
        })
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

    header = header.button(close_button(k)).width(Width::Content);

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

fn compact_header(
    title: &'static str,
    badge: Option<(&'static str, lutara::Color, lutara::Color)>,
    k: KiviTokens,
) -> Row {
    let mut row = Row::new("modal_chrome")
        .align(Align::Center)
        .spacing(12, 8)
        .label(Label::themed("ch_title", title).text_style(sans_bold(13, k.ink)))
        .width(Width::Content);
    if let Some((txt, bg, fg)) = badge {
        row = row
            .card(badge_chip("ch_badge", txt, bg, fg))
            .width(Width::Content);
    }
    row.label(Label::themed("ch_sp", ""))
        .width(Width::flex(1))
        .button(close_button(k))
        .width(Width::Content)
}

fn kbd_pill(key: &'static str, text: &'static str, k: KiviTokens) -> Card {
    Card::new(
        key,
        Column::nested(key).label(Label::themed(key, text).text_style(mono_bold(10, k.accent))),
    )
    .style(CardStyle {
        fill: Some(k.elevated),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(4),
        padding: Some(3),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

fn tint_btn(
    key: &'static str,
    label: &'static str,
    active: bool,
    disabled: bool,
    k: KiviTokens,
) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(if active {
            sans_bold(11, k.accent_fg)
        } else {
            sans(11, if disabled { k.muted } else { k.ink })
        })
        .style(ButtonStyle {
            fill: Some(if active {
                k.accent
            } else if disabled {
                k.bg
            } else {
                k.elevated
            }),
            foreground: Some(if active {
                k.accent_fg
            } else if disabled {
                k.muted
            } else {
                k.ink
            }),
            hover_fill: Some(if active { k.accent } else { k.border }),
            hover_foreground: Some(if active { k.accent_fg } else { k.ink }),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            border: Some(if active { k.accent } else { k.border }),
            border_width: Some(1),
            radius: Some(5),
            padding: Some((10, 5)),
            ..ButtonStyle::default()
        })
        .disabled(disabled)
}

pub fn render_modal(app: &PilotApp, kind: ModalKind, width: u16, height: u16) -> Card {
    let k = app.tokens();
    match kind {
        ModalKind::CommandPalette => command_palette(app, k),
        ModalKind::Toolkit => crate::modal_toolkit::toolkit_modal(app, k),
        ModalKind::BinDiff => bin_diff(app, k),
        ModalKind::Workbench => crate::modal_workbench::workbench_modal(app, k),
        ModalKind::Telemetry => crate::modal_telemetry::telemetry_modal(app, width, height, k),
        ModalKind::Flash => flash_modal(app, k),
        ModalKind::Catalogue => catalogue_modal(app, k),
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
    let entries: Vec<(&'static str, &'static str, &'static str, &'static str)> = vec![
        (
            "smart_open",
            "Smart Open / Import File (ROM, XDF, A2L, DAMOS, OLS)...",
            "File",
            "Ctrl+Shift+O",
        ),
        ("load_defined", "Open Primary BIN/ROM...", "File", "Ctrl+O"),
        ("export_guard", "Save Modified ROM Binary", "File", "Ctrl+S"),
        (
            "open_map_props",
            "Create New Map / Parameter Definition...",
            "Definitions",
            "Ctrl+N",
        ),
        ("view_hex", "Open Virtualized Hex Dump Tab", "View", "Hex"),
        (
            "open_workbench",
            "Calibration Workbench (6 Tabs)",
            "Reverse",
            "Ctrl+Shift+W",
        ),
        (
            "open_toolkit",
            "Engineering Toolkit (12 Calculators)",
            "Reverse",
            "Tool",
        ),
        (
            "open_diff",
            "Binary ROM Difference Analyzer",
            "Tools",
            "Ctrl+B",
        ),
        (
            "open_telemetry",
            "ECU Live Telemetry & Diagnostics",
            "ECU",
            "20Hz",
        ),
        ("open_catalogue", "Reference Super-Catalogue", "ECU", "Ref"),
        ("open_flash", "ECU Read & Flash (Read-Only)", "ECU", "Lock"),
        (
            "open_shortcuts",
            "Keyboard Shortcuts Cheatsheet",
            "Help",
            "F1",
        ),
    ];

    let mut list = Column::nested("cmd_palette_col").spacing(0, 3);
    let mut shown = 0usize;
    for (key, title, cat, sc) in entries {
        if !q.is_empty()
            && !title.to_ascii_lowercase().contains(&q)
            && !cat.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        if shown >= 7 {
            break;
        }
        let selected = shown == 0;
        shown += 1;
        list = list.card(
            Card::new(
                title,
                Column::nested("cp_card_col").keyed(shown as u64).row(
                    Row::new("cp_row")
                        .keyed(shown as u64)
                        .align(Align::Center)
                        .spacing(0, 8)
                        .column(
                            Column::nested("cmd_palette_list")
                                .keyed(shown as u64)
                                .spacing(0, 1)
                                .button(
                                    Button::themed(key, title)
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Compact)
                                        .text_style(sans_bold(11, k.ink))
                                        .style(ButtonStyle {
                                            fill: Some(if selected {
                                                k.accent_tint
                                            } else {
                                                k.surface
                                            }),
                                            foreground: Some(k.ink),
                                            hover_fill: Some(k.elevated),
                                            hover_foreground: Some(k.ink),
                                            border_width: Some(0),
                                            radius: Some(4),
                                            padding: Some((4, 2)),
                                            ..ButtonStyle::default()
                                        }),
                                )
                                .label(Label::themed("cp_cat", cat).text_style(sans(10, k.muted))),
                        )
                        .width(Width::flex(1))
                        .card(kbd_pill("cp_sc", sc, k))
                        .width(Width::Content),
                ),
            )
            .style(CardStyle {
                fill: Some(if selected { k.accent_tint } else { k.surface }),
                border: Some(if selected {
                    k.accent_border
                } else {
                    k.border_subtle
                }),
                border_width: Some(1),
                radius: Some(6),
                padding: Some(6),
                elevation: Some(0),
                ..CardStyle::default()
            }),
        );
    }
    if shown == 0 {
        list = list.label(
            Label::themed("cmd_empty", "No matching commands or calibration maps.")
                .text_style(sans(11, k.muted)),
        );
    }

    let search_bar = Row::new("palette_search")
        .align(Align::Center)
        .spacing(10, 8)
        .text_input(
            TextInput::new("query", "Command search", &app.palette_query)
                .placeholder("Search calibration maps (name, hex offset) or workspace commands...")
                .hide_label(true)
                .surface(input_surface(k)),
        )
        .width(Width::flex(1))
        .row(
            Row::new("modal_chrome")
                .button(close_button(k))
                .width(Width::Content),
        )
        .width(Width::Content);

    let footer = Row::new("cp_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(10, 6)
        .label(
            Label::themed("cp_hint", "Up/Down to navigate, Enter to run, Esc to close")
                .text_style(sans(10, k.muted)),
        )
        .label(Label::themed("cp_cnt", format!("{shown} results")).text_style(mono(10, k.muted)));

    modal_surface(
        "Command Palette",
        Column::nested("cp_shell")
            .spacing(0, 0)
            .row(search_bar)
            .separator(Separator::new("cp_div_top"))
            .column(list.spacing(8, 6))
            .separator(Separator::new("cp_div_bot"))
            .row(footer),
        k,
    )
}

fn bin_diff(app: &PilotApp, k: KiviTokens) -> Card {
    let f = &app.fixture;
    let total_clusters = f.diff_clusters.len();
    let count_2d = f
        .diff_clusters
        .iter()
        .filter(|c| c.kind.contains("2D"))
        .count();
    let count_1d = f
        .diff_clusters
        .iter()
        .filter(|c| c.kind.contains("1D"))
        .count();
    let count_sc = f
        .diff_clusters
        .iter()
        .filter(|c| c.kind.contains("Scalar"))
        .count();

    let mut max_delta = 0i32;
    let mut sum_delta = 0i64;
    for (&o, &m) in f
        .original
        .as_slice()
        .iter()
        .zip(f.modified.as_slice().iter())
    {
        if o != m {
            let d = (i32::from(m) - i32::from(o)).abs();
            max_delta = max_delta.max(d);
            sum_delta += i64::from(d);
        }
    }
    let mean_delta = if f.modified_byte_count > 0 {
        sum_delta as f64 / f.modified_byte_count as f64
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
                    Label::themed("v", format!("{} bytes", f.modified_byte_count))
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
                    Label::themed("v", format!("+-{max_delta}")).text_style(mono_bold(17, k.warn)),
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
    for (idx, cl) in f.diff_clusters.iter().enumerate() {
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
                                "{} | {}B | max +-{} mean {:.1} | 0x{:02X}->0x{:02X}",
                                cl.label,
                                cl.changed_bytes,
                                cl.max_delta,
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
                    "Base ROM: {ROM_LEN} bytes  |  Showing {shown} of {total_clusters} regions"
                ),
            )
            .text_style(mono(10, k.muted)),
        )
        .row(
            Row::new("modal_footer_close")
                .button(close_button(k))
                .width(Width::Content),
        )
        .width(Width::Content);

    modal_surface(
        "Binary ROM Difference Analyzer",
        Column::nested("bd_shell")
            .spacing(0, 0)
            .row(compact_header(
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
                            .button(tint_btn("vbf_open", "Open .vbf...", false, true, k))
                            .width(Width::Content)
                            .button(tint_btn("vbf_exp", "Export ROM as VBF", false, true, k))
                            .width(Width::Content)
                            .button(tint_btn("cmp_up", "Upload Compare ROM...", false, true, k))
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

fn flash_modal(app: &PilotApp, k: KiviTokens) -> Card {
    let diag_active = app.flash_section == FlashSection::Diagnostics;

    let cable_card = bordered_card(
        "Cable",
        Column::nested("fl_c1")
            .spacing(0, 6)
            .row(
                Row::new("fl_c1_h")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed("t", "HARDWARE CABLE, BLUETOOTH/WI-FI & J2534")
                            .text_style(sans_bold(10, k.secondary)),
                    )
                    .row(
                        Row::new("fl_c1_b")
                            .spacing(0, 6)
                            .button(tint_btn(
                                "auto_det",
                                "Auto-Detect & Connect Cable",
                                true,
                                true,
                                k,
                            ))
                            .width(Width::Content)
                            .button(tint_btn("ref_dev", "Refresh", false, true, k))
                            .width(Width::Content),
                    ),
            )
            .card(bordered_card(
                "NoTransport",
                Column::nested("fl_nt")
                    .spacing(8, 3)
                    .label(
                        Label::themed("nt1", "No transport attached.")
                            .text_style(sans(11, k.ink)),
                    )
                    .label(
                        Label::themed(
                            "nt2",
                            "Offline read-only qualification build: J2534, serial, Bluetooth, and CAN engines are disabled.",
                        )
                        .text_style(sans(10, k.warn)),
                    ),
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
                                Label::themed("t", "HARDWARE SAFETY MATRIX & BUS FLIGHT RECORDER")
                                    .text_style(sans_bold(10, k.secondary)),
                            ),
                    )
                    .row(
                        Row::new("fl_c2_p")
                            .spacing(0, 6)
                            .card(badge_chip("fl_lock", "Live Write Locked", k.ok_tint, k.ok))
                            .width(Width::Content)
                            .card(badge_chip("fl_fr", "0 frames", k.elevated, k.muted))
                            .width(Width::Content),
                    ),
            )
            .row(
                Row::new("fl_c2_b")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .label(
                        Label::themed("u_chk", "[ ] Bench / Expert Write Unlock (locked in pilot)")
                            .text_style(sans(10, k.muted)),
                    )
                    .width(Width::flex(1))
                    .button(tint_btn("exp_asc", "Export .ASC", false, true, k))
                    .width(Width::Content)
                    .button(tint_btn("exp_jsonl", "JSONL", false, true, k))
                    .width(Width::Content)
                    .button(tint_btn("clr_log", "Clear", false, true, k))
                    .width(Width::Content),
            ),
        k.surface,
        k.border,
        10,
        6,
    );

    let mode_switch = Row::new("flash_sections")
        .spacing(0, 6)
        .button(
            Button::themed("sec_rw", "Read & Flash ROM")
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
            Button::themed("sec_diag", "Diagnostics (ELM327 / OBD)")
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
                    .label(Label::themed("v", "64 KiB (0x10000)").text_style(mono_bold(11, k.ink))),
            )
            .width(Width::flex(1))
            .column(
                Column::nested("r3")
                    .label(Label::themed("l", "End").text_style(sans(9, k.muted)))
                    .label(Label::themed("v", "0x0FFFF").text_style(mono_bold(11, k.ink))),
            )
            .width(Width::flex(1))
            .column(
                Column::nested("r4")
                    .label(Label::themed("l", "Block").text_style(sans(9, k.muted)))
                    .label(Label::themed("v", "256 B (0x100)").text_style(mono_bold(11, k.ink))),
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
                            Label::themed("t", "ECU / ROM TARGET & RANGE")
                                .text_style(sans_bold(10, k.secondary)),
                        )
                        .card(badge_chip(
                            "fl_pre",
                            "Generic 64 KiB Full Read (0x10000)",
                            k.elevated,
                            k.ink,
                        ))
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
                .row(
                    Row::new("fl_kern")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(
                            Label::themed(
                                "kl",
                                "KERNEL & SESSION PROTOCOL: ISO 14229 UDS Standard",
                            )
                            .text_style(sans(10, k.secondary)),
                        )
                        .button(tint_btn("cfg_ses", "Configure Session", false, true, k))
                        .width(Width::Content),
                )
                .row(
                    Row::new("fl_rw_btns")
                        .spacing(0, 8)
                        .button(tint_btn(
                            "read_ecu",
                            "READ FROM ECU (Disabled)",
                            false,
                            true,
                            k,
                        ))
                        .width(Width::flex(1))
                        .button(tint_btn(
                            "write_ecu",
                            "WRITE TO ECU (Locked)",
                            false,
                            true,
                            k,
                        ))
                        .width(Width::flex(1)),
                ),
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

        let desc = match app.flash_tab {
            FlashTab::Uds => {
                "ISO 14229 UDS service requests (0x10/0x22/0x27/0x34) stay blocked offline."
            }
            FlashTab::Moto => {
                "Honda/Yamaha/Kawasaki/Suzuki motorcycle K-Line / CAN diagnostics disabled."
            }
            FlashTab::Terminal => {
                "Raw ELM327 AT command terminal disabled (no serial transport attached)."
            }
            _ => {
                "OBD2 Mode 01/03/04/09 PID polling and DTC clearing remain disabled in Phase 6B-0C."
            }
        };
        bordered_card(
            "Diagnostics",
            Column::nested("fl_diag")
                .spacing(10, 8)
                .row(diag_tabs)
                .label(Label::themed("fd_t", desc).text_style(sans(11, k.secondary)))
                .button(tint_btn(
                    "send_diag",
                    "Send Request (Disabled)",
                    false,
                    true,
                    k,
                )),
            k.surface,
            k.border,
            10,
            6,
        )
    };

    modal_surface(
        "ECU Read & Flash",
        Column::nested("fl_shell")
            .spacing(0, 0)
            .row(compact_header(
                "ECU Read & Flash",
                Some(("hardware path", k.elevated, k.muted)),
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

fn catalogue_modal(app: &PilotApp, k: KiviTokens) -> Card {
    let mut tabs = Row::new("cat_tabs").spacing(0, 4);
    for t in CatalogueTab::ALL {
        tabs = tabs
            .button(segmented_btn(
                t.key(),
                t.label(),
                app.catalogue_tab == t,
                false,
                k,
            ))
            .width(Width::Content);
    }

    let sample_rows: Vec<(&'static str, &'static str, &'static str)> = match app.catalogue_tab {
        CatalogueTab::EcuFamilies => vec![
            ("Bosch ME17 / MED17", "TriCore TC17xx", "CAN / UDS / BSL"),
            ("Bosch BMS46 / BMSK", "MPC5xx / C167", "K-Line / CAN"),
            ("Keihin SH705x / RH850", "Honda Moto", "K-Line / ISO 14230"),
            ("Denso SH7058 / SH725xx", "Subaru / Suzuki", "CAN / SSM2"),
        ],
        CatalogueTab::Vehicles => vec![
            (
                "Honda CBR600RR / CBR1000RR",
                "Keihin ECU",
                "K-Line read-only ref",
            ),
            (
                "BMW S1000RR / R1250",
                "BMS-K / BMS-X",
                "CAN / UDS reference",
            ),
            ("Subaru WRX / STI", "Denso 32-bit", "SSM2 / CAN reference"),
            ("VW Golf GTI (EA888)", "Bosch MED17.5", "UDS reference"),
        ],
        CatalogueTab::MemoryChips => vec![
            ("EF / 4018", "Winbond W25Q128JV", "16 MiB SPI NOR"),
            ("C2 / 2016", "Macronix MX25L3206E", "4 MiB SPI NOR"),
            ("01 / 0219", "Spansion S25FL256S", "32 MiB SPI NOR"),
            ("20 / BA18", "Micron N25Q128A", "16 MiB SPI NOR"),
        ],
        CatalogueTab::FlasherCaps => vec![
            (
                "J2534 PassThru",
                "Desktop only",
                "Disabled in offline pilot",
            ),
            ("ELM327 / OBDLink", "USB / BT / Wi-Fi", "Diagnostics only"),
            (
                "K-Line ISO 9141/14230",
                "Serial FTDI",
                "Disabled in offline pilot",
            ),
        ],
        CatalogueTab::RefModules => vec![
            (
                "kivi-defs",
                "XDF / A2L / DAMOS / JSON",
                "Wired in Phase 6B-0C",
            ),
            ("kivi-checksum", "CRC32 / Mod-256 / OEM", "Read-only verify"),
            ("kivi-scan", "Blind V3 / Entropy", "Wired in Phase 6B-0C"),
        ],
    };

    let q = app.catalogue_query.trim().to_ascii_lowercase();
    let mut list = Column::nested("cat_list").spacing(0, 5);
    for (idx, (a, b, c)) in sample_rows.into_iter().enumerate() {
        if !q.is_empty()
            && !a.to_ascii_lowercase().contains(&q)
            && !b.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        list = list.card(bordered_card(
            a,
            Column::nested("cat_row_col").keyed(idx as u64 + 1).row(
                Row::new("cat_row")
                    .keyed(idx as u64 + 1)
                    .align(Align::Center)
                    .spacing(0, 10)
                    .label(Label::themed("a", a).text_style(mono_bold(11, k.accent)))
                    .width(Width::Fixed(220))
                    .label(Label::themed("b", b).text_style(sans(11, k.ink)))
                    .width(Width::flex(1))
                    .card(badge_chip("c", c, k.elevated, k.secondary))
                    .width(Width::Content),
            ),
            k.bg,
            k.border_subtle,
            6,
            6,
        ));
    }

    let search_row = if app.catalogue_tab == CatalogueTab::MemoryChips {
        Row::new("cat_jedec")
            .align(Align::Center)
            .spacing(0, 8)
            .label(Label::themed("jm", "JEDEC Mfr:").text_style(sans(10, k.secondary)))
            .width(Width::Content)
            .text_input(
                TextInput::new("mfr", "JEDEC Mfr", &app.jedec_mfr)
                    .placeholder("EF")
                    .hide_label(true)
                    .surface(input_surface(k)),
            )
            .width(Width::Fixed(72))
            .label(Label::themed("jd", "Device:").text_style(sans(10, k.secondary)))
            .width(Width::Content)
            .text_input(
                TextInput::new("dev", "JEDEC Device", &app.jedec_dev)
                    .placeholder("4018")
                    .hide_label(true)
                    .surface(input_surface(k)),
            )
            .width(Width::Fixed(90))
            .button(tint_btn("jedec_lk", "Lookup (Offline)", false, true, k))
            .width(Width::Content)
            .label(Label::themed("jsp", ""))
            .width(Width::flex(1))
    } else {
        Row::new("cat_search")
            .align(Align::Center)
            .spacing(0, 8)
            .text_input(
                TextInput::new("query", "Search catalogue", &app.catalogue_query)
                    .placeholder("At least 2 characters, e.g. BMS46, ME17, Keihin")
                    .hide_label(true)
                    .surface(input_surface(k)),
            )
            .width(Width::flex(1))
            .button(tint_btn("cat_go", "Search", true, false, k))
            .width(Width::Content)
    };

    modal_surface(
        "Reference Super-Catalogue",
        Column::nested("cat_shell")
            .spacing(0, 0)
            .row(compact_header(
                "Reference Super-Catalogue",
                Some(("OFFLINE SAMPLE", k.warn_tint, k.warn)),
                k,
            ))
            .separator(Separator::new("cat_div"))
            .column(
                Column::nested("cat_body")
                    .spacing(12, 8)
                    .label(
                        Label::themed(
                            "cat_note",
                            "Live SQLite/backend catalogue lookup requires the desktop Phase 6B-1 engine; representative offline reference entries shown below.",
                        )
                        .text_style(sans(10, k.warn)),
                    )
                    .row(tabs)
                    .row(search_row)
                    .column(list),
            ),
        k,
    )
}

fn map_properties(app: &PilotApp, k: KiviTokens) -> Card {
    let def = &app.fixture.defs[app.selected_map];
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
                    "[x] Read-Only (baseflags 0x02)".into(),
                    false,
                ))
                .width(Width::flex(2)),
        );

    let footer = Row::new("mp_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 6)
        .label(
            Label::themed("mp_note", "Definition editing stays locked in Phase 6B-0C.")
                .text_style(sans(10, k.muted)),
        )
        .row(
            Row::new("mp_btns")
                .spacing(0, 6)
                .row(
                    Row::new("modal_footer_close")
                        .button(close_button(k))
                        .width(Width::Content),
                )
                .width(Width::Content)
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

fn multi_rom_compare(app: &PilotApp, k: KiviTokens) -> Card {
    let f = &app.fixture;
    let slot_bar = Row::new("mr_slots")
        .align(Align::Center)
        .spacing(0, 6)
        .card(badge_chip(
            "mr_s1",
            "#1 Stock Baseline (Active)",
            k.accent_tint,
            k.accent,
        ))
        .width(Width::Content)
        .card(badge_chip(
            "mr_s2",
            "#2 Comparison ROM (Donor)",
            k.elevated,
            k.secondary,
        ))
        .width(Width::Content)
        .label(Label::themed("mr_sp", ""))
        .width(Width::flex(1))
        .button(tint_btn("mr_sel", "Select Differences", false, true, k))
        .width(Width::Content)
        .button(tint_btn("mr_cpy", "Copy Selected (0)", true, true, k))
        .width(Width::Content);

    // Side-by-side miniature delta matrix (6 rows x 8 cols) from Main Fuel Injection
    let mut table = Column::nested("mr_tbl").spacing(0, 2);
    let mut hdr = Row::new("mr_th").spacing(0, 2);
    hdr = hdr
        .label(Label::themed("rh", "RPM").text_style(mono_bold(9, k.muted)))
        .width(Width::Fixed(54));
    let col_keys = ["ch0", "ch1", "ch2", "ch3", "ch4", "ch5", "ch6", "ch7"];
    for (c, ckey) in col_keys.into_iter().enumerate() {
        hdr = hdr
            .label(
                Label::themed(ckey, format!("{}", 20 + c * 20)).text_style(mono_bold(9, k.muted)),
            )
            .width(Width::flex(1));
    }
    table = table.row(hdr);

    for r in 0..6 {
        let mut row = Row::new("mr_tr").keyed(r as u64 + 1).spacing(0, 2);
        row = row
            .label(
                Label::themed("rl", format!("{}", 1200 + r * 800))
                    .text_style(mono_bold(9, k.secondary)),
            )
            .width(Width::Fixed(54));
        for c in 0..8 {
            let idx = 0x0400 + (r * 12 + c) * 2;
            let orig_s = f.original.as_slice();
            let mod_s = f.modified.as_slice();
            let base = u16::from_be_bytes([orig_s[idx], orig_s[idx + 1]]) as f64 * 0.01;
            let donor = u16::from_be_bytes([mod_s[idx], mod_s[idx + 1]]) as f64 * 0.01;
            let delta = donor - base;
            let changed = delta.abs() > 0.001;
            let bg = if changed { k.warn_tint } else { k.surface };
            let fg = if changed { k.warn } else { k.muted };
            let txt = if changed {
                format!("{donor:.2} ({delta:+.2})")
            } else {
                format!("{donor:.2}")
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

    let summary = Row::new("mr_sum")
        .spacing(0, 8)
        .card(bordered_card(
            "Stock",
            Column::nested("ms1")
                .spacing(8, 3)
                .label(Label::themed("t", "#1 Stock Baseline").text_style(sans_bold(11, k.ink)))
                .label(
                    Label::themed("v", format!("CRC32 0x{:08X}", f.original_crc32))
                        .text_style(mono(10, k.secondary)),
                ),
            k.bg,
            k.border,
            10,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "Donor",
            Column::nested("ms2")
                .spacing(0, 3)
                .label(Label::themed("t", "#2 Comparison ROM").text_style(sans_bold(11, k.ink)))
                .label(
                    Label::themed(
                        "v",
                        format!(
                            "CRC32 0x{:08X}  |  {} modified bytes",
                            f.modified_crc32, f.modified_byte_count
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

    modal_surface(
        "Multi-ROM Compare",
        Column::nested("mr_shell")
            .spacing(0, 0)
            .row(compact_header(
                "Multi-ROM Compare",
                Some(("Loaded Slots (2/4)", k.elevated, k.muted)),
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

fn shortcuts_modal(app: &PilotApp, k: KiviTokens) -> Card {
    // Exact 6 categories from src/components/shortcuts/shortcutsData.ts
    let categories: [(&'static str, &'static str, usize); 7] = [
        ("sc_0", "All (58)", 0),
        ("sc_1", "Navigation (17)", 1),
        ("sc_2", "2D Matrix (20)", 2),
        ("sc_3", "3D Surface (9)", 3),
        ("sc_4", "Waveform (7)", 4),
        ("sc_5", "Hex Viewer (4)", 5),
        ("sc_6", "Acquisition (1)", 6),
    ];

    let all_items: Vec<(usize, &'static str, &'static str, &'static str)> = vec![
        (
            1,
            "Smart Open / Import",
            "Auto-detect and load BIN, HEX, S19, VBF, XDF, A2L, OLS, or CSV",
            "Ctrl+Shift+O",
        ),
        (
            1,
            "Command Palette",
            "Search workspace commands and jump directly to calibrated maps",
            "Ctrl+K",
        ),
        (
            1,
            "Close Active Tab",
            "Close the active editor or tool workspace tab",
            "Ctrl+W",
        ),
        (
            1,
            "Calibration Workbench",
            "Open 6-tab Workbench (Auto-Scan, Defs, Checksums, Tools)",
            "Ctrl+Shift+W",
        ),
        (
            1,
            "Undo Calibration Edit",
            "Revert the most recent calibration byte or table change",
            "Ctrl+Z",
        ),
        (
            1,
            "Open Binary ROM",
            "Browse and load binary calibration file (.bin, .rom)",
            "Ctrl+O",
        ),
        (
            1,
            "Save Modified ROM",
            "Export and download modified binary calibration image",
            "Ctrl+S",
        ),
        (
            1,
            "Binary Diff Engine",
            "Open diff modal to compare against base or reference ROM",
            "Ctrl+B",
        ),
        (
            2,
            "Linear / Cubic Smooth",
            "Smoothly interpolate selected 2D table cells across rows and columns",
            "I / C",
        ),
        (
            2,
            "Paste Special",
            "Open Paste Special dialog (Add, Multiply, or Raw Hex)",
            "Ctrl+Shift+V",
        ),
        (
            2,
            "Edit Active Cell",
            "Start inline numeric editing at the active cursor cell",
            "Enter",
        ),
        (
            2,
            "Revert Selection to Stock",
            "Restore selected cells back to original baseline values",
            "Delete",
        ),
        (
            3,
            "Reset Camera Preset",
            "Restore default 3D isometric calibration perspective",
            "R",
        ),
        (
            3,
            "Top / Side / Front Preset",
            "Switch camera angle along contour, RPM, or load axis",
            "T / S / F",
        ),
        (
            4,
            "Decrease / Increase Pitch",
            "Adjust bytes per row scanline in waveform viewer",
            "[ / ]",
        ),
        (
            4,
            "Toggle Bit Width / Endian",
            "Switch 8-bit/16-bit and Little/Big Endian decoding",
            "B / E",
        ),
        (
            5,
            "Decrease / Increase Columns",
            "Narrow or widen bytes per row in Hexdump Pro",
            "W / M",
        ),
        (
            5,
            "Next Candidate Mark",
            "Jump to next Auto-Scan block in Hex viewer",
            "F",
        ),
        (
            6,
            "Toggle Datalog Recording",
            "Start or stop high-speed ECU datalog recording session",
            "F9",
        ),
    ];

    let mut cat_row_1 = Row::new("shortcuts_filters").spacing(0, 4);
    for (key, lbl, idx) in &categories[..5] {
        cat_row_1 = cat_row_1
            .button(segmented_btn(
                key,
                lbl,
                app.shortcuts_category == *idx,
                false,
                k,
            ))
            .width(Width::Content);
    }
    let mut cat_row_2 = Row::new("shortcuts_filters_2").spacing(0, 4);
    for (key, lbl, idx) in &categories[5..] {
        cat_row_2 = cat_row_2
            .button(segmented_btn(
                key,
                lbl,
                app.shortcuts_category == *idx,
                false,
                k,
            ))
            .width(Width::Content);
    }

    let q = app.shortcuts_query.trim().to_ascii_lowercase();
    let filtered: Vec<_> = all_items
        .into_iter()
        .filter(|(c, t, d, sc)| {
            let cat_ok = app.shortcuts_category == 0 || *c == app.shortcuts_category;
            let q_ok = q.is_empty()
                || t.to_ascii_lowercase().contains(&q)
                || d.to_ascii_lowercase().contains(&q)
                || sc.to_ascii_lowercase().contains(&q);
            cat_ok && q_ok
        })
        .collect();

    let section_title = match app.shortcuts_category {
        1 => "NAVIGATION & WORKSPACE",
        2 => "2D HEATMAP MATRIX",
        3 => "3D SURFACE VIEW",
        4 => "2D WAVEFORM",
        5 => "HEX VIEWER",
        6 => "ACQUISITION",
        _ => "NAVIGATION, MATRIX & SPECIALIZED VIEWS",
    };

    let mut grid = Column::nested("sc_grid").spacing(0, 6);
    for (pair_idx, pair) in filtered.chunks(2).take(5).enumerate() {
        let mut r = Row::new("sc_pair").keyed(pair_idx as u64 + 1).spacing(0, 8);
        for (ci, (_, title, desc, keys)) in pair.iter().enumerate() {
            r = r
                .card(bordered_card(
                    title,
                    Column::nested("sc_card_col").keyed(ci as u64 + 1).row(
                        Row::new("sc_card_r")
                            .keyed(ci as u64 + 1)
                            .align(Align::Center)
                            .spacing(0, 8)
                            .column(
                                Column::nested("sc_ct")
                                    .keyed(ci as u64 + 1)
                                    .spacing(0, 2)
                                    .label(
                                        Label::themed("t", *title).text_style(sans_bold(11, k.ink)),
                                    )
                                    .label(Label::themed("d", *desc).text_style(sans(10, k.muted))),
                            )
                            .width(Width::flex(1))
                            .card(kbd_pill("k", keys, k))
                            .width(Width::Content),
                    ),
                    k.bg,
                    k.border,
                    6,
                    6,
                ))
                .width(Width::flex(1));
        }
        if pair.len() == 1 {
            r = r.label(Label::themed("sc_pad", "")).width(Width::flex(1));
        }
        grid = grid.row(r);
    }

    let footer = Row::new("sc_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 5)
        .row(
            Row::new("sc_fl")
                .align(Align::Center)
                .spacing(0, 6)
                .card(kbd_pill("sc_esc", "Esc", k))
                .width(Width::Content)
                .label(
                    Label::themed("sc_el", "Closes active window").text_style(sans(10, k.muted)),
                ),
        )
        .label(
            Label::themed("sc_fr", "kiviTuner Calibration Suite · Keyboard Reference")
                .text_style(sans(10, k.muted)),
        );

    modal_surface(
        "Keyboard Shortcuts Cheatsheet",
        Column::nested("sc_shell")
            .spacing(0, 0)
            .row(compact_header(
                "Keyboard Shortcuts Cheatsheet",
                Some(("Keyboard Reference", k.elevated, k.muted)),
                k,
            ))
            .separator(Separator::new("sc_div_t"))
            .column(
                Column::nested("sc_body")
                    .spacing(12, 8)
                    .row(
                        Row::new("shortcuts_search").text_input(
                            TextInput::new("query", "Search shortcuts", &app.shortcuts_query)
                                .placeholder(
                                    "Search shortcuts by key or action (e.g. Ctrl, Smooth, Interpolate, Zoom)...",
                                )
                                .hide_label(true)
                                .surface(input_surface(k)),
                        ),
                    )
                    .row(cat_row_1)
                    .row(cat_row_2)
                    .label(Label::themed("sc_sec", section_title).text_style(sans_bold(10, k.secondary)))
                    .separator(Separator::new("sc_sec_sep"))
                    .column(grid),
            )
            .separator(Separator::new("sc_div_b"))
            .row(footer),
        k,
    )
}

fn guide_hero_diagram(chapter: u8, k: KiviTokens) -> Custom {
    let ch = chapter.min(7);
    Custom::graphic("guide_fig", "Interactive workflow diagram", 560, 148).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 6, k.bg);
        ctx.scene
            .rounded_border(ctx.bounds, ctx.clip, 6, 1, k.border);
        let top_bar = Rect::new(l + 14, t + 12, r - l - 28, 22);
        ctx.scene.rounded_rect(top_bar, ctx.clip, 4, k.surface);
        ctx.scene.rounded_border(top_bar, ctx.clip, 4, 1, k.border);
        ctx.text.append_text_centered(
            ctx.scene,
            &format!("kiviTuner  |  Chapter {} Workspace Cutout", ch + 1),
            sans_bold(10, k.ink),
            top_bar,
            ctx.clip,
        )?;
        let rail = Rect::new(l + 14, t + 42, 42, b - t - 56);
        ctx.scene.rounded_rect(rail, ctx.clip, 4, k.surface);
        ctx.scene
            .rounded_border(rail, ctx.clip, 4, 1, k.accent_border);
        ctx.text
            .append_text_centered(ctx.scene, "Rail", sans_bold(9, k.accent), rail, ctx.clip)?;
        let pane_a = Rect::new(l + 64, t + 42, (r - l - 92) / 2, b - t - 56);
        ctx.scene.rounded_rect(pane_a, ctx.clip, 4, k.surface);
        ctx.scene.rounded_border(pane_a, ctx.clip, 4, 1, k.border);
        let [pal, pat, par, pab] = pane_a.edges();
        ctx.text.append_text_centered(
            ctx.scene,
            "PANE A: 2D TABLE MATRIX",
            sans_bold(9, k.secondary),
            Rect::new(pal, pat + 4, par - pal, 18),
            ctx.clip,
        )?;
        let gx0 = pal + 16;
        let gy0 = pat + 28;
        let cw = ((par - pal - 32 - 9) / 4).max(16);
        let ch_h = ((pab - gy0 - 16 - 6) / 3).max(12);
        for rr in 0..3 {
            for cc in 0..4 {
                let active = rr >= 1 && cc >= 2;
                let col = if active { k.accent_tint } else { k.elevated };
                let brd = if active {
                    k.accent_border
                } else {
                    k.border_subtle
                };
                let cr = Rect::new(gx0 + cc * (cw + 3), gy0 + rr * (ch_h + 3), cw, ch_h);
                ctx.scene.rounded_rect(cr, ctx.clip, 2, col);
                ctx.scene.rounded_border(cr, ctx.clip, 2, 1, brd);
            }
        }
        let pane_b_x = l + 72 + (r - l - 92) / 2;
        let pane_b = Rect::new(pane_b_x, t + 42, r - pane_b_x - 14, b - t - 56);
        ctx.scene.rounded_rect(pane_b, ctx.clip, 4, k.surface);
        ctx.scene.rounded_border(pane_b, ctx.clip, 4, 1, k.border);
        let [pbl, pbt, pbr, pbb] = pane_b.edges();
        ctx.text.append_text_centered(
            ctx.scene,
            "PANE B: SPLIT PREVIEW",
            sans_bold(9, k.accent),
            Rect::new(pbl, pbt + 4, pbr - pbl, 18),
            ctx.clip,
        )?;
        if let Ok(mut canvas) = lutara::Canvas::new(ctx.scene, ctx.clip, ctx.text.scale()) {
            let mut curve = lutara::Path::new();
            let cw_f = f64::from((pbr - pbl - 36).max(20));
            let ch_f = f64::from((pbb - pbt - 48).max(20));
            let base_y = f64::from(pbb - 18);
            for i in 0..=24 {
                let u = i as f64 / 24.0;
                let x = f64::from(pbl + 18) + u * cw_f;
                let y = base_y
                    - (u * 0.72 + (u * std::f64::consts::PI * 2.0).sin() * 0.18).clamp(0.05, 0.95)
                        * ch_f;
                if i == 0 {
                    curve.move_to([x, y]);
                } else {
                    curve.line_to([x, y]);
                }
            }
            let _ = canvas.draw(
                &curve,
                lutara::Ink::Stroke(lutara::Stroke::new(2.0)),
                k.accent,
            );
        }
        Ok(())
    })
}

fn how_to_use(app: &PilotApp, k: KiviTokens) -> Card {
    let id_lang = app.guide_lang_id;
    let ch = app.guide_chapter.min(7);
    let chapters = [
        ("ch_0", "1  Quick Start"),
        ("ch_1", "2  Map Explorer"),
        ("ch_2", "3  Tables & 3D"),
        ("ch_3", "4  Scalar & Flag"),
        ("ch_4", "5  Hex, Wave & MemMap"),
        ("ch_5", "6  Diff, Workbench & CS"),
        ("ch_6", "7  Telemetry & Flash"),
        ("ch_7", "8  Diagnostics & Moto"),
    ];
    let mut side = Column::nested("guide_side").spacing(0, 3);
    side = side.row(
        Row::new("g_mode_r")
            .spacing(0, 4)
            .button(segmented_btn(
                "mode_guide",
                "Guide (8)",
                app.guide_mode == GuideMode::Guide,
                false,
                k,
            ))
            .width(Width::flex(1))
            .button(segmented_btn(
                "mode_glossary",
                "Glossary",
                app.guide_mode == GuideMode::Glossary,
                false,
                k,
            ))
            .width(Width::flex(1)),
    );
    side = side.row(
        Row::new("guide_search").text_input(
            TextInput::new("query", "Search guide", &app.guide_query)
                .placeholder("Search workflows or terms")
                .hide_label(true)
                .surface(input_surface(k)),
        ),
    );
    for (i, (key, lbl)) in chapters.into_iter().enumerate() {
        side = side.button(segmented_btn(key, lbl, ch == i as u8, false, k));
    }

    let (title, subtitle) = match (id_lang, ch) {
        (false, 0) => (
            "Quick Start, Multi-ROM Tabs, Smart Import & App Modes",
            "Open ROM binaries, load XDF/A2L definitions, tell Desktop vs Web Preview apart, and arrange docked or floating views.",
        ),
        (true, 0) => (
            "Mulai Cepat, Tab Multi-ROM, Smart Import & Mode Aplikasi",
            "Buka biner ROM, muat definisi XDF/A2L, kenali batasan Desktop vs Preview, dan atur panel terpasang atau mengambang.",
        ),
        (false, 6) => (
            "Live Telemetry SupercarCluster & Read-Only Flash Safety",
            "Inspect ECU playback telemetry, shift lights, AFR lambda bar, and hardware safety interlocks.",
        ),
        (true, 6) => (
            "Telemetri SupercarCluster & Keamanan Flash Read-Only",
            "Tinjau pemutaran telemetri ECU, shift light, bilah AFR lambda, dan pengunci keamanan perangkat keras.",
        ),
        (false, _) => (
            "Workspace Calibration & Reverse Engineering Flow",
            "Use Map Explorer, 2D Matrix, 3D Surface, Waveform, Hex Inspector, BIN Diff, and 6-tab Workbench together.",
        ),
        (true, _) => (
            "Alur Kalibrasi & Rekayasa Balik Workspace",
            "Gunakan Map Explorer, Matriks 2D, Permukaan 3D, Waveform, Hex Inspector, BIN Diff, dan Workbench 6 tab secara terpadu.",
        ),
    };

    let callouts = Row::new("g_callouts")
        .spacing(0, 6)
        .card(bordered_card(
            "C1",
            Column::nested("c1")
                .spacing(0, 3)
                .label(
                    Label::themed("t", "1  Menu Bar & Checksum").text_style(sans_bold(10, k.ink)),
                )
                .label(
                    Label::themed("d", "7 top menus, CS pill, deltas, theme toggle.")
                        .text_style(sans(9, k.muted)),
                ),
            k.bg,
            k.border,
            8,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "C2",
            Column::nested("c2")
                .spacing(0, 3)
                .label(
                    Label::themed("t", "2  Activity Rail & Dock").text_style(sans_bold(10, k.ink)),
                )
                .label(
                    Label::themed("d", "Toggle Explorer, Scanner, Hex, Wave, Tools.")
                        .text_style(sans(9, k.muted)),
                ),
            k.bg,
            k.border,
            8,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "C3",
            Column::nested("c3")
                .spacing(0, 3)
                .label(Label::themed("t", "3  Multi-ROM & Scope").text_style(sans_bold(10, k.ink)))
                .label(
                    Label::themed("d", "Inspect Stock vs Comparison in read-only.")
                        .text_style(sans(9, k.muted)),
                ),
            k.bg,
            k.border,
            8,
            6,
        ))
        .width(Width::flex(1));

    let hdr = Row::new("modal_chrome")
        .align(Align::Center)
        .spacing(12, 8)
        .label(Label::themed("gt", "How To Use kiviTuner").text_style(sans_bold(13, k.ink)))
        .width(Width::Content)
        .card(badge_chip("gb", "Interactive Guide", k.elevated, k.muted))
        .width(Width::Content)
        .label(Label::themed("gsp", ""))
        .width(Width::flex(1))
        .row(
            Row::new("guide_lang")
                .spacing(0, 4)
                .button(segmented_btn("lang_en", "English", !id_lang, false, k))
                .width(Width::Content)
                .button(segmented_btn("lang_id", "Indonesia", id_lang, false, k))
                .width(Width::Content),
        )
        .width(Width::Content)
        .button(close_button(k))
        .width(Width::Content);

    let footer = Row::new("g_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 5)
        .label(
            Label::themed("gfc", format!("Chapter {} / 8", ch + 1)).text_style(mono(10, k.muted)),
        )
        .row(
            Row::new("guide_nav")
                .spacing(0, 6)
                .button(tint_btn("prev_ch", "< Previous", false, ch == 0, k))
                .width(Width::Content)
                .button(tint_btn("next_ch", "Next >", true, ch >= 7, k))
                .width(Width::Content),
        )
        .width(Width::Content);

    modal_surface(
        "How To Use kiviTuner",
        Column::nested("g_shell")
            .spacing(0, 0)
            .row(hdr)
            .separator(Separator::new("g_div_t"))
            .row(
                Row::new("g_split")
                    .align(Align::Stretch)
                    .spacing(0, 12)
                    .column(side)
                    .width(Width::Fixed(204))
                    .column(
                        Column::nested("g_rhs")
                            .spacing(0, 8)
                            .label(
                                Label::themed("g_ch", format!("CHAPTER {} OF 8", ch + 1))
                                    .text_style(sans_bold(10, k.accent)),
                            )
                            .label(Label::themed("g_title", title).text_style(sans_bold(14, k.ink)))
                            .label(
                                Label::themed("g_sub", subtitle).text_style(sans(10, k.secondary)),
                            )
                            .custom(guide_hero_diagram(ch, k))
                            .row(callouts),
                    )
                    .width(Width::flex(1)),
            )
            .separator(Separator::new("g_div_b"))
            .row(footer),
        k,
    )
}

fn about_modal(app: &PilotApp, k: KiviTokens) -> Card {
    let f = &app.fixture;
    let footer = Row::new("ab_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 6)
        .button(tint_btn("ab_upd", "Check for Updates", false, true, k))
        .width(Width::Content)
        .row(
            Row::new("modal_footer_close")
                .button(close_button(k))
                .width(Width::Content),
        )
        .width(Width::Content);

    modal_surface(
        "About kiviTuner",
        Column::nested("ab_shell")
            .spacing(0, 0)
            .row(compact_header(
                "About kiviTuner",
                Some(("v0.1.16", k.accent_tint, k.accent)),
                k,
            ))
            .separator(Separator::new("ab_div_t"))
            .column(
                Column::nested("ab_body")
                    .spacing(12, 8)
                    .row(
                        Row::new("ab_brand")
                            .align(Align::Center)
                            .spacing(0, 10)
                            .image(Image::new("ab_logo", "kiviTuner logo", app.logo_32.clone()))
                            .width(Width::Fixed(36))
                            .column(
                                Column::nested("ab_bt")
                                    .spacing(0, 1)
                                    .label(
                                        Label::themed(
                                            "ab_n",
                                            "ECU Binary Calibration & Reverse Engineering Workbench",
                                        )
                                        .text_style(sans_bold(11, k.ink)),
                                    )
                                    .label(
                                        Label::themed(
                                            "ab_s",
                                            "Native Rust edition powered by Lutara 0.1.0-dev.6 (CPU profile)",
                                        )
                                        .text_style(sans(10, k.muted)),
                                    ),
                            )
                            .width(Width::flex(1)),
                    )
                    .card(bordered_card(
                        "Info",
                        Column::nested("ab_i")
                            .spacing(10, 4)
                            .row(modal_kv("ab1", "Version", "v0.1.16".into(), k))
                            .row(modal_kv(
                                "ab2",
                                "Runtime Mode",
                                "Lutara 0.1.0-dev.6 (CPU Read-Only)".into(),
                                k,
                            ))
                            .row(modal_kv(
                                "ab3",
                                "Active ROM",
                                "synthetic-pilot.bin".into(),
                                k,
                            ))
                            .row(modal_kv(
                                "ab4",
                                "ROM Size",
                                format!("{ROM_LEN} bytes"),
                                k,
                            ))
                            .row(modal_kv(
                                "ab5",
                                "Loaded Maps",
                                f.defs.len().to_string(),
                                k,
                            ))
                            .row(modal_kv(
                                "ab6",
                                "Checksum Family",
                                "CRC32 / Mod-256 (Verified)".into(),
                                k,
                            ))
                            .row(modal_kv(
                                "ab7",
                                "SHA-256",
                                short_sha(&f.original_sha256),
                                k,
                            )),
                        k.bg,
                        k.border,
                        10,
                        6,
                    ))
                    .row(
                        Row::new("ab_caps")
                            .spacing(0, 8)
                            .card(bordered_card(
                                "Types",
                                Column::nested("c1")
                                    .align(Align::Center)
                                    .label(
                                        Label::themed("t", "u8/i8/u16/i16/u32/i32/f32")
                                            .text_style(mono(10, k.secondary)),
                                    ),
                                k.bg,
                                k.border,
                                8,
                                6,
                            ))
                            .width(Width::flex(1))
                            .card(bordered_card(
                                "Checksums",
                                Column::nested("c2")
                                    .align(Align::Center)
                                    .label(
                                        Label::themed("t", "Affine & Keihin / OEM Checksums")
                                            .text_style(sans(10, k.secondary)),
                                    ),
                                k.bg,
                                k.border,
                                8,
                                6,
                            ))
                            .width(Width::flex(1)),
                    )
                    .card(bordered_card(
                        "Diagnostics",
                        Column::nested("ab_diag")
                            .spacing(0, 4)
                            .label(
                                Label::themed("dt", "Diagnostics & Crash Logs")
                                    .text_style(sans_bold(10, k.ink)),
                            )
                            .label(
                                Label::themed(
                                    "ds",
                                    "Read-only pilot enforces #![forbid(unsafe_code)] with zero hardware writes.",
                                )
                                .text_style(sans(10, k.muted)),
                            )
                            .button(tint_btn(
                                "exp_diag",
                                "Export Diagnostic Bundle (Disabled)",
                                false,
                                true,
                                k,
                            )),
                        k.bg,
                        k.border,
                        10,
                        6,
                    )),
            )
            .separator(Separator::new("ab_div_b"))
            .row(footer),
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
                    .button(action_btn(
                        "load_sample",
                        "Sample ROM + Definitions (64 KiB)",
                        true,
                        false,
                        k,
                    ))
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
