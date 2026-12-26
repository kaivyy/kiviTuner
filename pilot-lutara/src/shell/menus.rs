use lutara::prelude::*;
use lutara::{ButtonStyle, Card, CardStyle, Column, TextAlign};

use crate::app::{MenuGroup, PilotApp, WindowControlsStyle};
use crate::theme::{
    sans, KiviTokens, MENU_HEIGHT, PANEL_TITLE_HEIGHT, ROM_STRIP_HEIGHT, TAB_BAR_HEIGHT,
};

pub(super) fn menu_anchor(
    group: MenuGroup,
    vw: u16,
    explorer_w: u16,
    rail_w: u16,
    controls_style: WindowControlsStyle,
) -> (u16, u16, u16) {
    let mw = 248u16.min(vw.saturating_sub(16));
    let left_shift = match controls_style {
        WindowControlsStyle::LeftTrafficLights => 68,
        WindowControlsStyle::RightWindowsIcons => 0,
    };
    let x = match group {
        MenuGroup::Compact => 12 + left_shift,
        MenuGroup::File => 147 + left_shift,
        MenuGroup::Edit => 182 + left_shift,
        MenuGroup::Xdf => 218 + left_shift,
        MenuGroup::View => 257 + left_shift,
        MenuGroup::Reverse => 300 + left_shift,
        MenuGroup::Ecu => 358 + left_shift,
        MenuGroup::Help => 397 + left_shift,
        MenuGroup::OpenRom => vw.saturating_sub(mw + 10),
        MenuGroup::ExplorerFilters => rail_w + explorer_w.saturating_sub(mw.min(explorer_w)),
    };
    let y = match group {
        MenuGroup::OpenRom => MENU_HEIGHT + ROM_STRIP_HEIGHT,
        MenuGroup::ExplorerFilters => {
            MENU_HEIGHT + ROM_STRIP_HEIGHT + TAB_BAR_HEIGHT + PANEL_TITLE_HEIGHT + 1
        }
        _ => MENU_HEIGHT,
    };
    (x.min(vw.saturating_sub(mw + 8)), y, mw)
}

fn flyout_item(
    key: &'static str,
    label: &'static str,
    shortcut: Option<&'static str>,
    disabled: bool,
    k: KiviTokens,
) -> Button {
    let mut btn = Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .align(TextAlign::Start)
        .text_style(sans(11, if disabled { k.muted } else { k.ink }))
        .style(ButtonStyle {
            fill: Some(k.surface),
            foreground: Some(if disabled { k.muted } else { k.ink }),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            disabled_fill: Some(k.surface),
            disabled_foreground: Some(k.muted),
            border_width: Some(0),
            radius: Some(5),
            padding: Some((10, 5)),
            ..ButtonStyle::default()
        })
        .disabled(disabled);
    if let Some(sc) = shortcut {
        btn = btn.shortcut(sc);
    }
    btn
}

pub(super) fn build_flyout(app: &PilotApp, group: MenuGroup, k: KiviTokens) -> Card {
    let scope = if group == MenuGroup::ExplorerFilters {
        "filter_pop"
    } else {
        "flyout"
    };
    let mut col = Column::nested(scope).spacing(2, 1);

    let undo = app.session.undo_status();
    let dirty = app.session.is_dirty();
    let map_dirty = app.session.map_changed_cell_count(app.selected_map) > 0;
    const fn sc(mac: &'static str, other: &'static str) -> &'static str {
        if cfg!(target_os = "macos") {
            mac
        } else {
            other
        }
    }
    let items: Vec<(&'static str, &'static str, Option<&'static str>, bool)> = match group {
        MenuGroup::File | MenuGroup::OpenRom => vec![
            ("load_defined", "Open sample ROM + definitions", None, false),
            ("load_rom", "Open sample ROM only", None, false),
            (
                "smart_open",
                "Smart Open...",
                Some(sc("Cmd+O", "Ctrl+O")),
                false,
            ),
            (
                "export_guard",
                "Export / Save As...",
                Some(sc("Cmd+Shift+S", "Ctrl+Shift+S")),
                !app.document.has_rom(),
            ),
            (
                "open_preferences",
                "Preferences...",
                Some(sc("Cmd+,", "Ctrl+,")),
                false,
            ),
            (
                "cmd_reset_session",
                "Reset Synthetic Session",
                None,
                !app.document.has_rom(),
            ),
            (
                "close_active_rom",
                "Close Active ROM",
                None,
                !app.document.has_rom(),
            ),
            (
                "close_other_roms",
                "Close Other ROMs",
                None,
                app.other_docs.is_empty(),
            ),
            (
                "close_rom",
                "Close ROM workspace",
                None,
                !app.document.has_rom(),
            ),
        ],
        MenuGroup::Edit => vec![
            (
                "cmd_undo",
                "Undo",
                Some(sc("Cmd+Z", "Ctrl+Z")),
                !undo.can_undo,
            ),
            (
                "cmd_redo",
                "Redo",
                Some(sc("Cmd+Y", "Ctrl+Y")),
                !undo.can_redo,
            ),
            (
                "cmd_revert_map",
                "Revert Selected Map to Stock",
                None,
                !map_dirty,
            ),
            ("cmd_revert_all", "Revert All Offline Edits", None, !dirty),
            (
                "open_palette",
                "Command Palette",
                Some(sc("Cmd+K", "Ctrl+K")),
                false,
            ),
            (
                "open_map_props",
                "Map Properties...",
                None,
                !app.document.has_defs(),
            ),
            (
                "open_diff",
                "BIN Diff & Change Ledger...",
                None,
                !app.document.has_rom(),
            ),
            (
                "open_multi_rom",
                "Multi-ROM Compare...",
                None,
                !app.document.has_rom(),
            ),
        ],
        MenuGroup::Xdf => vec![
            ("view_defs", "View Loaded Definitions", None, false),
            (
                "new_map",
                "New Map Definition...",
                None,
                !app.document.has_rom(),
            ),
            (
                "open_map_props",
                "Selected Map Scaling...",
                None,
                !app.document.has_defs(),
            ),
            (
                "toggle_explorer",
                "Toggle Map Explorer",
                Some(sc("Cmd+B", "Ctrl+B")),
                false,
            ),
        ],
        MenuGroup::View => vec![
            ("view_overview", "ROM Project Overview", None, false),
            (
                "view_maps",
                "2D Calibration Matrix",
                None,
                !app.document.has_defs(),
            ),
            (
                "view_split3d",
                "Split 2D + 3D Surface",
                None,
                !app.document.has_defs(),
            ),
            (
                "view_splitwave",
                "Split 2D + Waveform",
                None,
                !app.document.has_defs(),
            ),
            (
                "view_wave",
                "Full 2D Waveform",
                None,
                !app.document.has_rom(),
            ),
            (
                "view_memmap",
                "ROM Memory Map",
                None,
                !app.document.has_rom(),
            ),
            ("view_hex", "Hex Inspector", None, !app.document.has_rom()),
            ("toggle_inspector", "Toggle Inspector Panel", None, false),
            ("toggle_scanner", "Toggle Map Scanner", None, false),
            ("cmd_reset_layout", "Reset Workspace Layout", None, false),
            ("toggle_theme", "Switch Dark / Light Theme", None, false),
        ],
        MenuGroup::Reverse => vec![
            ("toggle_scanner", "Open Map Scanner Dock", None, false),
            (
                "open_workbench",
                "Reverse Engineering Workbench...",
                None,
                false,
            ),
            ("open_toolkit", "Engineering Toolkit...", None, false),
            (
                "view_memmap",
                "Entropy Memory Map",
                None,
                !app.document.has_rom(),
            ),
        ],
        MenuGroup::Ecu => vec![
            (
                "open_telemetry",
                "Live Telemetry & Diagnostics...",
                None,
                false,
            ),
            ("open_autotune", "AFR Auto-Tune Assistant...", None, false),
            (
                "open_catalogue",
                "Reference Super-Catalogue...",
                None,
                false,
            ),
            ("open_flash", "ECU Simulator & Flash Gate...", None, false),
            (
                "view_replay",
                "Replay Channels Tab",
                None,
                !app.document.has_rom(),
            ),
        ],
        MenuGroup::Help => vec![
            ("open_shortcuts", "Keyboard Shortcuts...", Some("F1"), false),
            ("open_guide", "How To Use Guide (EN / ID)...", None, false),
            ("open_updater", "Check for Updates...", None, false),
            ("open_scope", "Session Safety Scope...", None, false),
            ("open_about", "About kiviTuner...", None, false),
        ],
        MenuGroup::Compact => vec![
            ("load_defined", "Open sample ROM + defs", None, false),
            (
                "view_maps",
                "2D Calibration Matrix",
                None,
                !app.document.has_defs(),
            ),
            ("view_hex", "Hex Inspector", None, !app.document.has_rom()),
            ("view_wave", "2D Waveform", None, !app.document.has_rom()),
            ("view_memmap", "Memory Map", None, !app.document.has_rom()),
            ("open_toolkit", "Engineering Toolkit...", None, false),
            (
                "open_diff",
                "BIN Diff Ledger...",
                None,
                !app.document.has_rom(),
            ),
            ("open_flash", "ECU Flash (Locked)...", None, false),
            ("toggle_theme", "Switch Dark / Light", None, false),
            ("open_scope", "Safety Scope...", None, false),
        ],
        MenuGroup::ExplorerFilters => vec![
            ("cat_all", "Category: All", None, false),
            ("dim_all", "Shape: All dimensions", None, false),
            ("dim_2d", "Shape: 2D Tables only", None, false),
            ("dim_1d", "Shape: 1D Curves only", None, false),
            ("dim_1x1", "Shape: Scalars & Flags", None, false),
        ],
    };

    for (key, label, shortcut, disabled) in items {
        col = col.button(flyout_item(key, label, shortcut, disabled, k));
    }

    Card::new("Menu", col).style(CardStyle {
        fill: Some(k.surface),
        border: None,
        border_width: Some(0),
        radius: Some(8),
        padding: Some(5),
        elevation: Some(14),
        ..CardStyle::default()
    })
}
