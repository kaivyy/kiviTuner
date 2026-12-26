use kivi_defs::MapKind;
use lutara::prelude::*;
use lutara::{ButtonStyle, Card, Column, Label, Row, ScrollArea, Width};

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

pub fn inspector(app: &PilotApp, height: u16) -> Card {
    let k = app.tokens();
    let s = &app.session;
    let def_opt = s.defs.get(app.selected_map);
    let undo = s.undo_status();
    let dirty = s.is_dirty();
    let map_dirty = def_opt.is_some() && s.map_changed_cell_count(app.selected_map) > 0;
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

    let map_card = if let Some(def) = def_opt {
        let kind_label = match def.kind {
            MapKind::Table => "Table 2D",
            MapKind::Function => "Curve 1D",
            MapKind::Constant => "Scalar 1x1",
            MapKind::Flag => "Bitmask 16b",
        };
        bordered_card(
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
        )
    } else {
        bordered_card(
            "SELECTED MAP",
            Column::nested("im_col")
                .spacing(4, 4)
                .label(section_header("SELECTED MAP", k))
                .label(
                    Label::themed("im_empty", "No map definitions loaded.")
                        .text_style(sans(10, k.muted)),
                ),
            k.bg,
            k.border,
            8,
            6,
        )
    };

    let commits = app.active_commits();
    let mut ver_col = Column::nested("iv_col")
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
                .spacing(0, 4)
                .button(action_btn("proj_checkpoint", "Checkpoint", false, false, k))
                .width(Width::flex(1))
                .button(action_btn("proj_savepoint", "Savepoint", false, false, k))
                .width(Width::flex(1))
                .button(action_btn("proj_save", "Save .proj", false, false, k))
                .width(Width::flex(1)),
        )
        .row(
            Row::new("inspector_ver_2")
                .spacing(0, 4)
                .button(action_btn(
                    "proj_checkout_stock",
                    "Load #0",
                    false,
                    !dirty,
                    k,
                ))
                .width(Width::flex(1))
                .button(action_btn("multi_rom", "Multi-ROM", false, false, k))
                .width(Width::flex(1)),
        );
    for c in commits.iter().rev().take(3) {
        ver_col = ver_col.row(
            Row::new("inspector_commit")
                .keyed(c.id as u64)
                .align(Align::Center)
                .spacing(0, 4)
                .label(
                    Label::themed(
                        "cm_lbl",
                        format!("#{} {} ({}B)", c.id, c.message, c.deltas.len()),
                    )
                    .text_style(mono(9, k.secondary)),
                )
                .width(Width::flex(1))
                .button(action_btn("checkout_commit", "Load", false, false, k))
                .width(Width::Content),
        );
    }
    if let Some(mgr) = app.domain.savepoints_by_doc.get(&s.doc_id) {
        for (idx, sp) in mgr.list_savepoints().iter().rev().take(3).enumerate() {
            ver_col = ver_col.row(
                Row::new("inspector_sp")
                    .keyed(idx as u64 + 1)
                    .align(Align::Center)
                    .spacing(0, 4)
                    .label(
                        Label::themed("sp_lbl", format!("SP: {}", sp.label))
                            .text_style(mono(9, k.accent)),
                    )
                    .width(Width::flex(1))
                    .button(action_btn("restore_sp", "Load", false, false, k))
                    .width(Width::Content),
            );
        }
    }
    let versions_card = bordered_card("PROJECT VERSIONS", ver_col, k.bg, k.border, 8, 6);

    let audit_note = app
        .domain
        .checksum_audit
        .as_ref()
        .map(|a| a.summary.clone())
        .unwrap_or_else(|| "Offline check; ECU writes blocked.".to_owned());
    let can_repair_shadow = app
        .domain
        .checksum_audit
        .as_ref()
        .is_some_and(|a| a.has_repairable() && a.has_mismatch())
        || !app.active_xdf_checksums().is_empty();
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
            .label(Label::themed("ic_note", audit_note).text_style(sans(10, k.muted)))
            .row({
                let mut r = Row::new("inspector_csum")
                    .align(Align::Center)
                    .spacing(0, 4)
                    .button(action_btn("verify_crc", "Verify", false, false, k))
                    .width(Width::flex(1))
                    .button(action_btn(
                        "repair_shadow",
                        if app.domain.checksum_repair_armed.is_some() {
                            "Confirm Repair"
                        } else {
                            "Repair Shadow"
                        },
                        app.domain.checksum_repair_armed.is_some(),
                        !can_repair_shadow,
                        k,
                    ))
                    .width(Width::flex(1));
                if app.domain.checksum_repair_armed.is_some() {
                    r = r
                        .button(action_btn("repair_cancel", "Cancel", false, false, k))
                        .width(Width::Content);
                }
                r
            }),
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

    let scroll_h = height.saturating_sub(35).max(120);
    let est_extent = 740 + (commits.len().min(3) as i32 * 24) + (clusters.len().min(4) as i32 * 26);
    let scroll = ScrollArea::new(
        "insp_scroll",
        "Inspector content",
        scroll_h,
        est_extent,
        app.inspector_scroll_px,
        body,
    );

    panel(
        "Inspector",
        Column::nested("inspector_root")
            .spacing(0, 0)
            .row(title_bar)
            .separator(Separator::new("insp_div"))
            .scroll_area(scroll),
        k.surface,
        0,
    )
}

pub fn scanner(app: &PilotApp, height: u16) -> Card {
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

    let scanning = app.domain.scanner_worker.is_scanning();
    let scan_ctrl = Row::new("scanner_ctrl")
        .align(Align::Center)
        .spacing(0, 6)
        .button(action_btn(
            "run_scan",
            if scanning { "Scanning..." } else { "Run Scan" },
            !scanning,
            scanning,
            k,
        ))
        .width(Width::flex(1))
        .button(action_btn("cancel_scan", "Cancel", false, !scanning, k))
        .width(Width::Content);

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
                format!("{} candidates", app.domain.scanner_results.len()),
            )
            .text_style(mono(10, k.secondary))
            .align(lutara::TextAlign::End),
        )
        .width(Width::flex(1));

    let mut list = Column::nested("scn_list")
        .spacing(0, 6)
        .label(Label::themed("scn_note", &app.domain.scanner_status).text_style(sans(10, k.muted)));

    if app.domain.scanner_results.is_empty() && !scanning {
        list = list.label(
            Label::themed("scn_empty", "No results yet. Run Scan (max 2 threads).")
                .text_style(sans(10, k.secondary)),
        );
    }

    for (idx, c) in app.domain.scanner_results.iter().take(24).enumerate() {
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
                        format!("{} x {}  {:?}  {}", c.rows, c.cols, c.dtype, c.source),
                    )
                    .text_style(mono(10, k.muted)),
                )
                .row(
                    Row::new("scanner_items")
                        .keyed(idx as u64 + 1)
                        .spacing(0, 4)
                        .button(action_btn("cand_hex", "Hex", false, false, k))
                        .width(Width::flex(1))
                        .button(action_btn("cand_wave", "Wave", false, false, k))
                        .width(Width::flex(1))
                        .button(action_btn("cand_add", "Add Map", true, false, k))
                        .width(Width::flex(1)),
                ),
            k.bg,
            k.border,
            7,
            6,
        );
        list = list.card(card);
    }

    let shown_cards = app.domain.scanner_results.len().min(24) as i32;
    let scroll_h = height.saturating_sub(35).max(120);
    let est_extent = (220 + shown_cards * 108).max(i32::from(scroll_h));
    let scroll = ScrollArea::new(
        "scn_scroll",
        "Scanner content",
        scroll_h,
        est_extent,
        app.scanner_scroll_px,
        Column::nested("scn_body")
            .spacing(8, 8)
            .row(tabs)
            .row(scan_ctrl)
            .row(sens_row)
            .column(list),
    );

    panel(
        "Scanner",
        Column::nested("scanner_root")
            .spacing(0, 0)
            .row(title_bar)
            .separator(Separator::new("scn_div"))
            .scroll_area(scroll),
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
