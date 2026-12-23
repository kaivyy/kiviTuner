use kivi_defs::MapKind;
use lutara::prelude::*;
use lutara::{ButtonStyle, Card, Column, Label, Row, Width};

use crate::app::{PilotApp, ScannerTab};
use crate::fixture::short_sha;
use crate::icons;
use crate::theme::{
    action_btn, badge_chip, bordered_card, mono, mono_bold, panel, sans, sans_bold, segmented_btn,
    KiviTokens,
};

fn section_header(text: &'static str, k: KiviTokens) -> Label {
    Label::themed(text, text).text_style(sans_bold(10, k.muted))
}

fn kv_row(
    key: &'static str,
    label: &'static str,
    value: String,
    is_mono: bool,
    k: KiviTokens,
) -> Row {
    Row::new(key)
        .align(Align::Center)
        .spacing(0, 4)
        .label(Label::themed("k", label).text_style(sans(10, k.muted)))
        .width(Width::Content)
        .label(
            Label::themed("v", value)
                .text_style(if is_mono {
                    mono(10, k.ink)
                } else {
                    sans_bold(10, k.ink)
                })
                .align(lutara::TextAlign::End),
        )
        .width(Width::flex(1))
}

pub fn inspector(app: &PilotApp, _height: u16) -> Card {
    let k = app.tokens();
    let s = &app.session;
    let def = &s.defs[app.selected_map];
    let undo = s.undo_status();
    let dirty = s.is_dirty();
    let map_dirty = s.map_changed_cell_count(app.selected_map) > 0;
    let crc_match = s.original_crc32() == s.shadow_crc32();

    let title_bar = Row::new("inspector_hdr")
        .align(Align::Center)
        .spacing(4, 6)
        .icon(Icon::from_source("insp_ico", "Inspector", icons::panel_right(14)).color(k.accent))
        .width(Width::Fixed(18))
        .label(Label::themed("insp_title", "INSPECTOR").text_style(sans_bold(11, k.ink)))
        .width(Width::flex(1))
        .button(
            Button::themed("close", "x")
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Compact)
                .text_style(sans(11, k.muted))
                .style(ButtonStyle {
                    fill: Some(k.surface),
                    hover_fill: Some(k.elevated),
                    border_width: Some(0),
                    radius: Some(4),
                    padding: Some((6, 2)),
                    ..ButtonStyle::default()
                }),
        )
        .width(Width::Fixed(24));

    let proj_card = bordered_card(
        "ROM PROJECT",
        Column::nested("ip_col")
            .spacing(4, 4)
            .label(section_header("ROM PROJECT", k))
            .row(kv_row("ip_doc", "Source", s.name.clone(), false, k))
            .row(kv_row(
                "ip_sz",
                "Size",
                format!(
                    "{} KiB ({} B)",
                    s.shadow().len().div_ceil(1024),
                    s.shadow().len()
                ),
                true,
                k,
            ))
            .row(kv_row(
                "ip_sha",
                "Stock SHA",
                short_sha(s.original_sha256()),
                true,
                k,
            ))
            .row(kv_row(
                "ip_cmp",
                "Shadow SHA",
                match s.shadow_sha256_verified() {
                    Some(sha) => short_sha(sha),
                    None => "PENDING (Verify)".to_owned(),
                },
                true,
                k,
            ))
            .row(kv_row(
                "ip_cow",
                "CoW Shadow",
                format!(
                    "{} B ({} rng)",
                    s.unique_shadow_bytes(),
                    s.changed_ranges().len()
                ),
                true,
                k,
            ))
            .row(kv_row(
                "ip_hist",
                "History",
                format!("Undo {} / Redo {}", undo.undo_count, undo.redo_count),
                true,
                k,
            )),
        k.bg,
        k.border,
        8,
        6,
    );

    let kind_label = match def.kind {
        MapKind::Table => "Table 2D",
        MapKind::Function => "Curve 1D",
        MapKind::Constant => "Scalar 1x1",
        MapKind::Flag => "Bitmask 16b",
    };
    let map_card = bordered_card(
        "SELECTED MAP",
        Column::nested("im_col")
            .spacing(4, 4)
            .label(section_header("SELECTED MAP", k))
            .label(Label::themed("im_name", &def.name).text_style(sans_bold(11, k.ink)))
            .row(kv_row("im_cat", "Category", def.category.clone(), false, k))
            .row(kv_row(
                "im_addr",
                "Address",
                format!("0x{:04X}", def.address),
                true,
                k,
            ))
            .row(kv_row(
                "im_dim",
                "Shape",
                format!("{} x {} ({kind_label})", def.rows, def.cols),
                true,
                k,
            ))
            .row(kv_row(
                "im_unit",
                "Unit",
                def.scaling.unit.clone(),
                false,
                k,
            ))
            .row(
                Row::new("inspector_map")
                    .spacing(0, 6)
                    .button(action_btn("view_hex", "View Hex", false, false, k))
                    .width(Width::flex(1))
                    .button(action_btn("map_props", "Props", false, false, k))
                    .width(Width::flex(1)),
            ),
        k.bg,
        k.border,
        8,
        6,
    );

    let versions_card = bordered_card(
        "PROJECT VERSIONS",
        Column::nested("iv_col")
            .spacing(4, 4)
            .label(section_header("PROJECT VERSIONS", k))
            .row(
                Row::new("iv_v1")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .card(badge_chip("iv_b1", "STOCK", k.surface, k.secondary))
                    .width(Width::Content)
                    .label(
                        Label::themed("iv_t1", format!("0x{:08X}", s.original_crc32()))
                            .text_style(mono(10, k.muted)),
                    )
                    .width(Width::flex(1)),
            )
            .row(
                Row::new("iv_v2")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .card(badge_chip("iv_b2", "SHDW", k.accent_tint, k.accent))
                    .width(Width::Content)
                    .label(
                        Label::themed(
                            "iv_t2",
                            match s.shadow_crc32_verified() {
                                Some(c) => format!("0x{c:08X}"),
                                None => "PENDING (Verify)".to_owned(),
                            },
                        )
                        .text_style(mono(10, k.ink)),
                    )
                    .width(Width::flex(1)),
            )
            .row(
                Row::new("inspector_ver")
                    .button(action_btn(
                        "multi_rom",
                        "Multi-ROM Compare",
                        false,
                        false,
                        k,
                    ))
                    .width(Width::flex(1)),
            ),
        k.bg,
        k.border,
        8,
        6,
    );

    let csum_card = bordered_card(
        "CHECKSUM HEALTH",
        Column::nested("ic_col")
            .spacing(4, 4)
            .label(section_header("CHECKSUM HEALTH", k))
            .row(
                Row::new("ic_row")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .card(badge_chip(
                        "ic_badge",
                        if s.checksums_dirty() {
                            "PENDING"
                        } else if crc_match {
                            "CLEAN"
                        } else {
                            "DIRTY"
                        },
                        if s.checksums_dirty() {
                            k.accent_tint
                        } else if crc_match {
                            k.ok_tint
                        } else {
                            k.warn_tint
                        },
                        if s.checksums_dirty() {
                            k.accent
                        } else if crc_match {
                            k.ok
                        } else {
                            k.warn
                        },
                    ))
                    .width(Width::Content)
                    .label(
                        Label::themed(
                            "ic_lbl",
                            format!(
                                "mod256 0x{:02X} / 0x{:02X}",
                                s.original_mod256(),
                                s.shadow_mod256()
                            ),
                        )
                        .text_style(mono(10, k.secondary)),
                    )
                    .width(Width::flex(1)),
            )
            .row(
                Row::new("inspector_csum")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .label(
                        Label::themed("ic_note", "Offline check; ECU writes blocked.")
                            .text_style(sans(10, k.muted)),
                    )
                    .width(Width::flex(1))
                    .button(action_btn(
                        "verify_crc",
                        "Verify",
                        false,
                        !s.checksums_dirty(),
                        k,
                    ))
                    .width(Width::Content),
            ),
        k.bg,
        k.border,
        8,
        6,
    );

    let mut ledger_col = Column::nested("il_col")
        .spacing(4, 4)
        .row(
            Row::new("inspector_ledger_hdr")
                .align(Align::Center)
                .label(section_header("CHANGE LEDGER", k))
                .width(Width::flex(1))
                .button(action_btn("diff_modal", "All", false, false, k))
                .width(Width::Content),
        )
        .row(
            Row::new("inspector_edit")
                .spacing(0, 4)
                .button(action_btn("undo", "Undo", false, !undo.can_undo, k))
                .width(Width::flex(1))
                .button(action_btn("redo", "Redo", false, !undo.can_redo, k))
                .width(Width::flex(1))
                .button(action_btn("revert_map", "Rev Map", false, !map_dirty, k))
                .width(Width::flex(1))
                .button(action_btn("revert_all", "Rev All", false, !dirty, k))
                .width(Width::flex(1)),
        );
    let clusters = s.diff_clusters();
    if clusters.is_empty() {
        ledger_col = ledger_col.label(
            Label::themed("il_empty", "No offline edits in current session.")
                .text_style(sans(10, k.muted)),
        );
    } else {
        for (idx, cl) in clusters.iter().take(4).enumerate() {
            ledger_col = ledger_col.row(
                Row::new("inspector_cluster")
                    .keyed(idx as u64 + 1)
                    .button(
                        Button::themed(
                            "cluster",
                            format!("0x{:04X}  {}  ({}B)", cl.start, cl.label, cl.changed_bytes),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Compact)
                        .text_style(mono(10, k.secondary))
                        .style(ButtonStyle {
                            fill: Some(k.surface),
                            hover_fill: Some(k.elevated),
                            border: None,
                            border_width: Some(0),
                            radius: Some(4),
                            padding: Some((6, 4)),
                            ..ButtonStyle::default()
                        }),
                    )
                    .width(Width::flex(1)),
            );
        }
    }
    let ledger_card = bordered_card("CHANGE LEDGER", ledger_col, k.bg, k.border, 8, 6);

    let body = Column::nested("inspector_scroll")
        .spacing(8, 8)
        .card(proj_card)
        .card(map_card)
        .card(versions_card)
        .card(csum_card)
        .card(ledger_card);

    panel(
        "Inspector",
        Column::nested("inspector_root")
            .spacing(0, 0)
            .row(title_bar)
            .separator(Separator::new("insp_div"))
            .column(body),
        k.surface,
        0,
    )
}

pub fn scanner(app: &PilotApp, _height: u16) -> Card {
    let k = app.tokens();
    let sens_label = match app.scanner_sensitivity {
        0 => "Low",
        1 => "Balanced",
        _ => "High",
    };

    let title_bar = Row::new("scanner_hdr")
        .align(Align::Center)
        .spacing(4, 6)
        .icon(Icon::from_source("scn_ico", "Scanner", icons::search(14)).color(k.accent))
        .width(Width::Fixed(18))
        .label(Label::themed("scn_title", "MAP SCANNER").text_style(sans_bold(11, k.ink)))
        .width(Width::flex(1))
        .button(
            Button::themed("close", "x")
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Compact)
                .text_style(sans(11, k.muted))
                .style(ButtonStyle {
                    fill: Some(k.surface),
                    hover_fill: Some(k.elevated),
                    border_width: Some(0),
                    radius: Some(4),
                    padding: Some((6, 2)),
                    ..ButtonStyle::default()
                }),
        )
        .width(Width::Fixed(24));

    let tabs = Row::new("scanner_tabs")
        .spacing(0, 2)
        .button(segmented_btn(
            "tab_blind",
            "Blind V3",
            app.scanner_tab == ScannerTab::BlindV3,
            false,
            k,
        ))
        .width(Width::flex(1))
        .button(segmented_btn(
            "tab_heur",
            "Heuristics",
            app.scanner_tab == ScannerTab::Heuristics,
            false,
            k,
        ))
        .width(Width::flex(1))
        .button(segmented_btn(
            "tab_win",
            "16-bit Win",
            app.scanner_tab == ScannerTab::Window16,
            false,
            k,
        ))
        .width(Width::flex(1));

    let sens_row = Row::new("scanner_sens")
        .align(Align::Center)
        .spacing(0, 6)
        .label(Label::themed("scn_sl", "Sensitivity").text_style(sans(10, k.muted)))
        .width(Width::Content)
        .button(action_btn("sens", sens_label, false, false, k))
        .width(Width::Content)
        .label(
            Label::themed(
                "scn_cnt",
                format!("{} candidates", app.fixture.scan_candidates.len()),
            )
            .text_style(mono(10, k.secondary))
            .align(lutara::TextAlign::End),
        )
        .width(Width::flex(1));

    let mode_note = match app.scanner_tab {
        ScannerTab::BlindV3 => "Blind structural entropy pass over unmapped ROM windows.",
        ScannerTab::Heuristics => "Monotonic axis + smooth gradient table heuristic detection.",
        ScannerTab::Window16 => "Sliding 16-bit big-endian value ramp inspection.",
    };

    let mut list = Column::nested("scn_list")
        .spacing(0, 6)
        .label(Label::themed("scn_note", mode_note).text_style(sans(10, k.muted)));

    let min_conf = match app.scanner_sensitivity {
        0 => 82,
        1 => 70,
        _ => 0,
    };

    for (idx, c) in app.fixture.scan_candidates.iter().enumerate() {
        if c.confidence < min_conf {
            continue;
        }
        let conf_fg = if c.confidence >= 85 {
            k.ok
        } else if c.confidence >= 70 {
            k.accent
        } else {
            k.warn
        };
        let conf_bg = if c.confidence >= 85 {
            k.ok_tint
        } else if c.confidence >= 70 {
            k.accent_tint
        } else {
            k.warn_tint
        };
        let card = bordered_card(
            "Candidate",
            Column::nested("scn_c")
                .keyed(idx as u64 + 1)
                .spacing(2, 4)
                .row(
                    Row::new("scn_ch")
                        .align(Align::Center)
                        .spacing(0, 6)
                        .label(
                            Label::themed("addr", format!("0x{:04X}", c.address))
                                .text_style(mono_bold(11, k.ink)),
                        )
                        .width(Width::flex(1))
                        .card(badge_chip(
                            "conf",
                            &format!("{}%", c.confidence),
                            conf_bg,
                            conf_fg,
                        ))
                        .width(Width::Content),
                )
                .label(Label::themed("lbl", &c.label).text_style(sans(11, k.secondary)))
                .label(
                    Label::themed(
                        "meta",
                        format!("{} x {}  {}  read-only", c.rows, c.cols, c.dtype),
                    )
                    .text_style(mono(10, k.muted)),
                )
                .row(
                    Row::new("scanner_items")
                        .keyed(idx as u64 + 1)
                        .spacing(0, 6)
                        .button(action_btn("cand_hex", "Hex", false, false, k))
                        .width(Width::flex(1))
                        .button(action_btn("cand_wave", "Wave", false, false, k))
                        .width(Width::flex(1)),
                ),
            k.bg,
            k.border,
            7,
            6,
        );
        list = list.card(card);
    }

    panel(
        "Scanner",
        Column::nested("scanner_root")
            .spacing(0, 0)
            .row(title_bar)
            .separator(Separator::new("scn_div"))
            .column(
                Column::nested("scn_body")
                    .spacing(8, 8)
                    .row(tabs)
                    .row(sens_row)
                    .column(list),
            ),
        k.surface,
        0,
    )
}

pub fn empty_dock_note(title: &'static str, note: &'static str, k: KiviTokens) -> Card {
    panel(
        title,
        Column::nested("empty_dock")
            .spacing(12, 6)
            .label(Label::themed("ed_t", title).text_style(sans_bold(12, k.ink)))
            .label(Label::themed("ed_n", note).text_style(sans(11, k.muted))),
        k.surface,
        8,
    )
}
