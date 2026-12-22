use lutara::prelude::*;
use lutara::{Image, MenuItem, Overlay};

use crate::app::{Action, PilotApp, PilotTab};
use crate::theme::{
    panel, tool, DOCUMENT_HEIGHT, EXPLORER_WIDTH, INSPECTOR_WIDTH, MENU_HEIGHT, RAIL_WIDTH,
    STATUS_HEIGHT, TAB_HEIGHT,
};
use crate::views::{content, details};

pub fn view(app: &PilotApp) -> Column {
    let [left, top, right, bottom] = app.bounds.edges();
    let width = right.saturating_sub(left).clamp(0, i32::from(u16::MAX)) as u16;
    let height = bottom.saturating_sub(top).clamp(0, i32::from(u16::MAX)) as u16;
    let show_explorer = app.explorer_open && width >= 900;
    let show_inspector = app.inspector_open && width >= 1180;
    let theme = app.active_theme();
    let workspace_height =
        height.saturating_sub(MENU_HEIGHT + DOCUMENT_HEIGHT + TAB_HEIGHT + STATUS_HEIGHT);
    let workspace_width = width.saturating_sub(
        RAIL_WIDTH
            + u16::from(show_explorer) * EXPLORER_WIDTH
            + u16::from(show_inspector) * INSPECTOR_WIDTH
            + 24,
    );
    let mut workspace = Row::new("workbench")
        .spacing(0, 1)
        .align(Align::Stretch)
        .height(workspace_height)
        .card(panel(
            "Activity rail",
            Column::nested("activity_rail")
                .spacing(2, 4)
                .button(tool("explorer", "Map").disabled(width < 900))
                .button(tool("hex", "Hex"))
                .button(tool("telemetry", "Live"))
                .button(tool("inspector", "Info").disabled(width < 1180)),
            theme.colors.surface,
            0,
        ))
        .width(Width::Fixed(RAIL_WIDTH));
    if show_explorer {
        workspace = workspace
            .card(panel(
                "Map Explorer",
                explorer(app),
                theme.colors.surface,
                10,
            ))
            .width(Width::Fixed(EXPLORER_WIDTH));
    }
    workspace = workspace
        .column(content(
            app,
            workspace_width,
            workspace_height.saturating_sub(46),
        ))
        .width(Width::flex(1));
    if show_inspector {
        workspace = workspace
            .card(panel("Inspector", inspector(app), theme.colors.surface, 10))
            .width(Width::Fixed(INSPECTOR_WIDTH));
    }

    Column::shell("kivi", "kiviTuner", app.bounds)
        .theme(theme)
        .spacing(0, 0)
        .card(panel(
            "Application menu",
            Column::nested("top_chrome")
                .height(MENU_HEIGHT)
                .row(menubar(app, width)),
            theme.colors.surface,
            0,
        ))
        .card(panel(
            "Open ROM",
            Column::nested("rom_strip")
                .height(DOCUMENT_HEIGHT)
                .row(document(app)),
            theme.colors.surface,
            0,
        ))
        .card(panel(
            "ROM workspace tabs",
            Column::nested("tab_strip").height(TAB_HEIGHT).row(
                Row::new("tab_lane")
                    .spacing(0, 0)
                    .row(tabs(app))
                    .width(Width::Fixed(width.min(610))),
            ),
            theme.colors.surface,
            0,
        ))
        .row(workspace)
        .card(panel(
            "Session status",
            Column::nested("bottom_chrome")
                .height(STATUS_HEIGHT)
                .row(status(app)),
            theme.colors.surface,
            0,
        ))
}

fn command(action: Action, label: &str) -> MenuItem {
    MenuItem::new(action.key(), label)
}

fn menu(key: &'static str, label: &str, entries: Vec<MenuItem>) -> Overlay {
    entries
        .into_iter()
        .fold(Overlay::dropdown(key, label), Overlay::option)
}

fn menubar(app: &PilotApp, width: u16) -> Row {
    let colors = app.active_theme().colors;
    let unavailable = |label| MenuItem::new(100, label).disabled(true);
    let groups = [
        (
            "file",
            "File",
            vec![
                command(Action::View(PilotTab::Overview), "ROM project"),
                unavailable("Smart Open / Import… (Tauri only)"),
            ],
        ),
        (
            "edit",
            "Edit",
            vec![unavailable("Calibration editing unavailable")],
        ),
        (
            "xdf",
            "XDF",
            vec![command(Action::View(PilotTab::Config), "Definitions")],
        ),
        (
            "view",
            "View",
            vec![
                command(Action::View(PilotTab::Maps), "Calibration Maps"),
                command(Action::View(PilotTab::Hex), "Hex Inspector"),
                command(Action::View(PilotTab::Telemetry), "Telemetry Replay"),
                command(Action::Explorer, "Toggle Map Explorer").disabled(width < 900),
                command(Action::Inspector, "Toggle Inspector").disabled(width < 1180),
                command(
                    Action::Theme,
                    if app.dark_mode {
                        "Light theme"
                    } else {
                        "Dark theme"
                    },
                ),
            ],
        ),
        (
            "reverse",
            "Reverse",
            vec![unavailable("Discovery tools (Tauri only)")],
        ),
        (
            "ecu",
            "ECU",
            vec![unavailable("Device operations unavailable")],
        ),
        (
            "help",
            "Help",
            vec![command(
                Action::View(PilotTab::Safety),
                "Read-only session scope",
            )],
        ),
    ];
    let menus = if width >= 860 {
        groups
            .into_iter()
            .map(|(key, label, items)| menu(key, label, items))
            .collect()
    } else {
        let branches = groups
            .into_iter()
            .enumerate()
            .map(|(idx, (_, label, items))| MenuItem::submenu(200 + idx as u64, label, items))
            .collect();
        vec![menu("compact", "Menu", branches)]
    };
    let menus = Row::menu_bar("menus", "Application menus", menus)
        .spacing(0, 0)
        .align(Align::Center);
    Row::new("menu_chrome")
        .height(MENU_HEIGHT)
        .align(Align::Center)
        .spacing(0, 7)
        .image(Image::new("kivi_mark", "kiviTuner mark", app.logo.clone()))
        .width(Width::Fixed(32))
        .label(Label::themed("wordmark", "kiviTuner").tone(LabelTone::Subheading))
        .width(Width::Content)
        .row(menus)
        .width(Width::flex(1))
        .overlay(
            Overlay::dialog("session", "Read-only", "Read-only session")
                .content(|| {
                    Column::nested("read_only_details")
                        .spacing(6, 4)
                        .label(Label::themed(
                            "sample_scope",
                            "Synthetic ROM and offline replay.",
                        ))
                        .label(
                            Label::themed(
                                "device_scope",
                                "ECU connection, calibration writes and flashing",
                            )
                            .wrap(),
                        )
                        .label(Label::themed("device_policy", "are unavailable."))
                })
                .fill(colors.surface)
                .border(colors.border)
                .option(MenuItem::new(101, "Close")),
        )
        .width(Width::Fixed(94))
}

fn document(app: &PilotApp) -> Row {
    Row::new("rom_document")
        .height(DOCUMENT_HEIGHT)
        .align(Align::Center)
        .spacing(4, 8)
        .label(Label::themed("rom_label", "ROM").tone(LabelTone::Caption))
        .width(Width::Fixed(28))
        .badge(Badge::new("rom_name", "Synthetic ROM").variant(BadgeVariant::Accent))
        .width(Width::Content)
        .label(
            Label::themed(
                "rom_bytes",
                format!("{} KiB", app.fixture.original.len() / 1024),
            )
            .tone(LabelTone::Caption),
        )
        .width(Width::Content)
}

fn tabs(app: &PilotApp) -> Row {
    Row::tabs(
        "workspace_tabs",
        "Open workspace views",
        app.active_tab.key(),
        [
            PilotTab::Overview,
            PilotTab::Maps,
            PilotTab::Hex,
            PilotTab::Telemetry,
        ]
        .into_iter()
        .map(|tab| tool(tab.key(), tab.title())),
    )
    .spacing(3, 3)
}

fn explorer(app: &PilotApp) -> Column {
    let definitions = app.fixture.defs.iter().enumerate().fold(
        Column::nested("definition_list").spacing(0, 2),
        |column, (idx, def)| {
            column.row(
                Row::new("definition_entry")
                    .keyed(idx as u64 + 1)
                    .spacing(0, 4)
                    .label(Label::themed("name", &def.name))
                    .width(Width::flex(1))
                    .label(
                        Label::themed("offset", format!("0x{:04X}", def.address))
                            .tone(LabelTone::Caption),
                    )
                    .width(Width::Fixed(52)),
            )
        },
    );
    Column::nested("map_explorer")
        .spacing(10, 8)
        .label(Label::themed("explorer_title", "Map Explorer").tone(LabelTone::Subheading))
        .label(
            Label::themed(
                "definition_count",
                format!("Definitions · {}", app.fixture.defs.len()),
            )
            .tone(LabelTone::Caption),
        )
        .separator(Separator::new("explorer_rule"))
        .column(definitions)
        .column(Column::sidebar(
            "explorer_links",
            "Definition tools",
            app.active_tab.key(),
            [
                tool("config", "Config & Definitions"),
                tool("maps", "Calibration Maps"),
            ],
        ))
}

fn inspector(app: &PilotApp) -> Column {
    let rom_size = format!("{} KiB", app.fixture.original.len() / 1024);
    let deltas = app.fixture.modified_byte_count.to_string();
    let crc = format!("0x{:08X}", app.fixture.original_crc32);
    Column::nested("inspector")
        .spacing(10, 8)
        .label(Label::themed("inspector_title", "Inspector").tone(LabelTone::Subheading))
        .card(Card::titled(
            "inspector_rom",
            "ROM Project",
            details(
                "inspector_rom_values",
                [
                    ("summary_source", "Source", "Synthetic ROM"),
                    ("summary_size", "Size", &rom_size),
                ],
            ),
        ))
        .card(Card::titled(
            "inspector_checksum",
            "Checksum Health",
            details(
                "inspector_checksum_values",
                [
                    ("summary_crc", "Original CRC32", &crc),
                    ("summary_access", "Access", "Read-only"),
                ],
            ),
        ))
        .card(Card::titled(
            "inspector_diff",
            "Change Ledger",
            details(
                "inspector_diff_values",
                [("summary_deltas", "Fixture deltas", &deltas)],
            ),
        ))
}

fn status(app: &PilotApp) -> Row {
    let colors = app.active_theme().colors;
    Row::status_bar("session_status", "Session status")
        .height(STATUS_HEIGHT)
        .spacing(4, 14)
        .label(
            Label::themed("offline", "●  ECU disconnected")
                .color(colors.muted)
                .font_size(11),
        )
        .width(Width::Content)
        .label(Label::themed("document", "Synthetic ROM").tone(LabelTone::Caption))
        .width(Width::Content)
        .label(Label::themed("view", app.active_tab.title()).tone(LabelTone::Caption))
        .width(Width::flex(1))
        .label(
            Label::themed("mode", "Read-only · offline")
                .color(colors.success)
                .font_size(11),
        )
        .width(Width::Content)
}
