use lutara::{Align, Card, Column, Justify, Label, Row, Separator, TextInput, Width};

use super::chrome::{compact_header, kbd_pill, ModalWindowCtx};
use crate::app::PilotApp;
use crate::theme::{
    bordered_card, input_surface, modal_surface, sans, sans_bold, segmented_btn, KiviTokens,
};

pub(super) fn shortcuts_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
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

    const fn sc(mac: &'static str, other: &'static str) -> &'static str {
        if cfg!(target_os = "macos") {
            mac
        } else {
            other
        }
    }
    let all_items: Vec<(usize, &'static str, &'static str, &'static str)> = vec![
        (
            1,
            "Smart Open / Import",
            "Auto-detect and load BIN, HEX, S19, VBF, XDF, A2L, OLS, or CSV",
            sc("Cmd+Shift+O", "Ctrl+Shift+O"),
        ),
        (
            1,
            "Command Palette",
            "Search workspace commands and jump directly to calibrated maps",
            sc("Cmd+K", "Ctrl+K"),
        ),
        (
            1,
            "Close Active Tab",
            "Close the active editor or tool workspace tab",
            sc("Cmd+W", "Ctrl+W"),
        ),
        (
            1,
            "Calibration Workbench",
            "Open 6-tab Workbench (Auto-Scan, Defs, Checksums, Tools)",
            sc("Cmd+Shift+W", "Ctrl+Shift+W"),
        ),
        (
            1,
            "Undo Calibration Edit",
            "Revert the most recent calibration byte or table change",
            sc("Cmd+Z", "Ctrl+Z"),
        ),
        (
            1,
            "Open Binary ROM",
            "Browse and load binary calibration file (.bin, .rom)",
            sc("Cmd+O", "Ctrl+O"),
        ),
        (
            1,
            "Save Modified ROM",
            "Export and download modified binary calibration image",
            sc("Cmd+S", "Ctrl+S"),
        ),
        (
            1,
            "Binary Diff Engine",
            "Open diff modal to compare against base or reference ROM",
            sc("Cmd+B", "Ctrl+B"),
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
            sc("Cmd+Shift+V", "Ctrl+Shift+V"),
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
                ctx,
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
