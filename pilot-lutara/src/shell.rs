use lutara::prelude::*;
use lutara::{
    ButtonStyle, CardStyle, DockTool, IconKind, IconMotion, IconSource, IconStyle, Image, MenuItem,
    Overlay, SurfaceStyle, TextStyle, ToolDock,
};

use crate::app::{Action, Document, PilotApp, PilotTab};
use crate::theme::{
    panel, tool, CHROME_INSET, DOCUMENT_HEIGHT, EXPLORER_WIDTH, INSPECTOR_WIDTH, MENU_HEIGHT,
    RAIL_WIDTH, STATUS_HEIGHT, TAB_HEIGHT, TAB_INSET, WORKBENCH_GAP, WORKSPACE_INSET,
};
use crate::views::{content, details};

const MODE_PADDING: u16 = 4;

pub fn view(app: &PilotApp) -> Column {
    let [left, top, right, bottom] = app.bounds.edges();
    let width = right.saturating_sub(left).clamp(0, i32::from(u16::MAX)) as u16;
    let height = bottom.saturating_sub(top).clamp(0, i32::from(u16::MAX)) as u16;
    let show_explorer = app.explorer_open && width >= 900;
    let show_inspector = app.document.has_rom() && app.inspector_open && width >= 1180;
    let theme = app.active_theme();
    let workspace_height =
        height.saturating_sub(MENU_HEIGHT + DOCUMENT_HEIGHT + TAB_HEIGHT + STATUS_HEIGHT);
    let editor_width = width.saturating_sub(
        RAIL_WIDTH
            + u16::from(show_explorer) * EXPLORER_WIDTH
            + u16::from(show_inspector) * INSPECTOR_WIDTH
            + (1 + u16::from(show_explorer) + u16::from(show_inspector)) * WORKBENCH_GAP,
    );
    let workspace_width = editor_width.saturating_sub(2 * u16::from(WORKSPACE_INSET));
    let mut workspace = Row::new("workbench")
        .spacing(0, i32::from(WORKBENCH_GAP))
        .align(Align::Stretch)
        .height(workspace_height)
        .card(panel(
            "Activity rail",
            rail(app, width),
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
                WORKSPACE_INSET,
            ))
            .width(Width::Fixed(EXPLORER_WIDTH));
    }
    workspace = workspace
        .column(
            Column::nested("editor_lane")
                .spacing(0, 0)
                .align(Align::Center)
                .row(modes(app, width))
                .width(Width::Fixed(
                    workspace_width.saturating_add(2 * MODE_PADDING),
                ))
                .column(content(
                    app,
                    workspace_width,
                    workspace_height.saturating_sub(84),
                ))
                .width(Width::Fixed(editor_width)),
        )
        .width(Width::flex(1));
    if show_inspector {
        workspace = workspace
            .card(panel(
                "Inspector",
                inspector(app),
                theme.colors.surface,
                WORKSPACE_INSET,
            ))
            .width(Width::Fixed(INSPECTOR_WIDTH));
    }

    Column::shell("kivi", "kiviTuner", app.bounds)
        .theme(theme)
        .spacing(0, 0)
        .card(panel(
            "Application menu",
            chrome_row(
                "top_chrome",
                MENU_HEIGHT,
                width,
                CHROME_INSET,
                menubar(app, width),
            ),
            theme.colors.surface,
            0,
        ))
        .card(panel(
            "Open ROM",
            chrome_row(
                "rom_strip",
                DOCUMENT_HEIGHT,
                width,
                TAB_INSET,
                document(app),
            ),
            theme.colors.surface,
            0,
        ))
        .card(panel(
            "ROM workspace tabs",
            chrome_row(
                "tab_strip",
                TAB_HEIGHT,
                width,
                TAB_INSET,
                tab_strip(app, width),
            ),
            theme.colors.surface,
            0,
        ))
        .row(workspace)
        .card(panel(
            "Session status",
            chrome_row(
                "bottom_chrome",
                STATUS_HEIGHT,
                width,
                CHROME_INSET,
                status(app),
            ),
            theme.colors.surface,
            0,
        ))
}

fn chrome_row(scope: &'static str, height: u16, width: u16, inset: u16, row: Row) -> Column {
    Column::nested(scope)
        .height(height)
        .align(Align::Center)
        .row(row)
        .width(Width::Fixed(width.saturating_sub(2 * inset)))
}

fn icon(key: &'static str, title: &str, glyph: IconKind, on: bool, disabled: bool) -> Button {
    tool(key, "")
        .accessible_name(title)
        .icon(glyph)
        .icon_style(IconStyle::new().size(16))
        .variant(if on {
            ButtonVariant::Secondary
        } else {
            ButtonVariant::Ghost
        })
        .disabled(disabled)
}

fn rail(app: &PilotApp, width: u16) -> Column {
    Column::nested("rail")
        .spacing(0, 0)
        .column(
            Column::nested("activity_rail")
                .spacing(3, 4)
                .button(icon(
                    "explorer",
                    "Map Explorer",
                    IconKind::Folder,
                    app.explorer_open && width >= 900,
                    width < 900,
                ))
                .button(icon(
                    "scanner",
                    "Scanner · desktop production only",
                    IconKind::Search,
                    false,
                    true,
                ))
                .button(icon(
                    "hex",
                    "Hex Viewer",
                    IconKind::Grid,
                    app.active_tab == PilotTab::Hex,
                    !app.document.has_rom(),
                ))
                .button(icon(
                    "waveform",
                    "2D Binary Waveform",
                    IconKind::Sliders,
                    app.active_tab == PilotTab::Waveform,
                    !app.document.has_rom(),
                ))
                .button(icon(
                    "inspector",
                    "Inspector",
                    IconKind::Layers,
                    app.inspector_open,
                    width < 1180 || !app.document.has_rom(),
                ))
                .separator(Separator::new("rail_rule"))
                .button(icon(
                    "flash",
                    "Hardware tools unavailable",
                    IconKind::Lock,
                    false,
                    true,
                )),
        )
        .column(Column::nested("rail_space").flex_height(0, u16::MAX))
        .column(Column::nested("rail_utilities").spacing(3, 3).button(icon(
            "theme",
            "Switch light or dark theme",
            if app.dark_mode {
                IconKind::Sun
            } else {
                IconKind::Moon
            },
            false,
            false,
        )))
}

fn modes(app: &PilotApp, width: u16) -> Row {
    let available = app.document.has_rom();
    let show_all = width >= 1020;
    let mut row = Row::toolbar("workspace_modes", "Workspace mode")
        .height(34)
        .spacing(i32::from(MODE_PADDING), 3);
    for (tab, label, icon) in [
        (PilotTab::Maps, "2D Table", IconKind::Grid),
        (PilotTab::Hex, "Hex", IconKind::Grid),
        (PilotTab::Waveform, "Waveform", IconKind::Sliders),
        (PilotTab::Telemetry, "Replay", IconKind::Play),
    ] {
        row = row
            .button(
                tool(tab.key(), label)
                    .icon(icon)
                    .variant(if tab == app.active_tab && available {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .disabled(!available || (tab == PilotTab::Maps && !app.document.has_defs())),
            )
            .width(Width::Content);
    }
    if show_all {
        row = row
            .button(tool("split", "Split").icon(IconKind::Layers).disabled(true))
            .width(Width::Content)
            .button(tool("full3d", "3D").icon(IconKind::Cube).disabled(true))
            .width(Width::Content);
    }
    row
}

fn command(action: Action, label: &str) -> MenuItem {
    MenuItem::new(action.key(), label)
}

fn menu(key: &'static str, label: &str, entries: Vec<MenuItem>) -> Overlay {
    entries
        .into_iter()
        .fold(Overlay::context_menu(key, label), Overlay::option)
}

fn menubar(app: &PilotApp, width: u16) -> Row {
    let colors = app.active_theme().colors;
    let unavailable = |label| MenuItem::new(100, label).disabled(true);
    let groups = [
        (
            "file",
            "File",
            vec![
                unavailable("Smart Open / Import…"),
                command(Action::Load(Document::Defined), "Sample + definitions"),
                command(Action::Load(Document::Rom), "Sample ROM only"),
                command(Action::Load(Document::Empty), "Close ROM")
                    .disabled(!app.document.has_rom()),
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
                command(Action::View(PilotTab::Maps), "Calibration Maps")
                    .disabled(!app.document.has_defs()),
                command(Action::View(PilotTab::Hex), "Hex Inspector")
                    .disabled(!app.document.has_rom()),
                command(Action::View(PilotTab::Waveform), "2D Binary Waveform")
                    .disabled(!app.document.has_rom()),
                command(Action::View(PilotTab::Telemetry), "Telemetry Replay")
                    .disabled(!app.document.has_rom()),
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
            .map(|(key, label, items)| (menu(key, label, items), 28 + label.len() as u16 * 6))
            .collect()
    } else {
        let branches = groups
            .into_iter()
            .enumerate()
            .map(|(idx, (_, label, items))| MenuItem::submenu(200 + idx as u64, label, items))
            .collect();
        vec![(menu("compact", "Menu", branches), 48)]
    };
    let mut chrome = app.active_theme();
    chrome.colors.background = colors.surface;
    chrome.colors.border = colors.surface;
    chrome.button_radius = 4;
    let mut triggers = Row::toolbar("menus", "Application menus")
        .theme(chrome)
        .spacing(0, 1)
        .align(Align::Center);
    for (menu, width) in menus {
        triggers = triggers
            .overlay(menu.text_style(TextStyle::new(11, colors.foreground)))
            .width(Width::Fixed(width));
    }
    let mut bar = Row::new("menu_chrome")
        .height(MENU_HEIGHT)
        .align(Align::Center)
        .spacing(0, 7)
        .image(Image::new("kivi_mark", "kiviTuner mark", app.logo.clone()))
        .width(Width::Fixed(32))
        .label(Label::themed("wordmark", "kiviTuner").tone(LabelTone::Subheading))
        .width(Width::Content)
        .label(Label::themed("version", "v0.1.16").tone(LabelTone::Caption))
        .width(Width::Fixed(51))
        .row(triggers)
        .width(Width::flex(1));
    if width >= 1080 {
        let (checksum, deltas, rom) = if app.document.has_rom() {
            (
                format!("CRC {:08X}", app.fixture.original_crc32),
                format!("{} deltas", app.fixture.modified_byte_count),
                "64 KiB ROM",
            )
        } else {
            ("CRC —".to_owned(), "0 deltas".to_owned(), "No ROM")
        };
        bar = bar
            .label(Label::themed("checksum", checksum).tone(LabelTone::Caption))
            .width(Width::Fixed(89))
            .label(Label::themed("deltas", deltas).tone(LabelTone::Caption))
            .width(Width::Fixed(65))
            .label(Label::themed("rom_status", rom).tone(LabelTone::Caption))
            .width(Width::Fixed(69));
    }
    bar.overlay(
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
    let colors = app.active_theme().colors;
    let mut strip = Row::new("rom_document")
        .height(DOCUMENT_HEIGHT)
        .align(Align::Center)
        .spacing(0, 4)
        .label(Label::themed("rom_label", "ROMS").tone(LabelTone::Caption))
        .width(Width::Fixed(32));
    if app.document.has_rom() {
        strip = strip
            .card(
                Card::new(
                    "Active ROM",
                    Column::nested("active_rom").row(
                        Row::new("rom_metadata")
                            .spacing(0, 5)
                            .align(Align::Center)
                            .label(Label::themed("rom_name", "synthetic-pilot.bin"))
                            .width(Width::Content)
                            .label(Label::themed("rom_size", "64 KiB").tone(LabelTone::Caption))
                            .width(Width::Content),
                    ),
                )
                .style(CardStyle {
                    fill: Some(colors.surface.mix(colors.accent, 16)),
                    border: Some(colors.border.mix(colors.accent, 110)),
                    border_width: Some(1),
                    padding: Some(4),
                    radius: Some(5),
                    elevation: Some(0),
                    ..CardStyle::default()
                }),
            )
            .width(Width::Content);
    } else {
        strip = strip
            .label(Label::themed("rom_name", "No ROM loaded").tone(LabelTone::Caption))
            .width(Width::Content);
    }
    strip
        .overlay(
            Overlay::context_menu("open_rom", "+ Open ROM")
                .text_style(TextStyle::new(11, colors.foreground))
                .option(command(
                    Action::Load(Document::Defined),
                    "Sample + definitions",
                ))
                .option(command(Action::Load(Document::Rom), "Sample ROM only"))
                .option(
                    command(Action::Load(Document::Empty), "Close ROM")
                        .disabled(!app.document.has_rom()),
                ),
        )
        .width(Width::Content)
}

fn tab_strip(app: &PilotApp, width: u16) -> Row {
    if !app.document.has_rom() {
        return Row::new("empty_tabs")
            .height(TAB_HEIGHT)
            .align(Align::Center)
            .spacing(0, 0)
            .label(Label::themed("empty_tabs_note", "No open tabs").tone(LabelTone::Caption));
    }
    let colors = app.active_theme().colors;
    let tab_style = ButtonStyle {
        radius: Some(5),
        padding: Some((7, 3)),
        border_width: Some(1),
        hover_fill: Some(colors.surface_elevated),
        ..ButtonStyle::default()
    };
    let tabs = ToolDock::new("workspace_tabs", app.active_tab.key())
        .label("Open document views")
        .show_labels(true)
        .icon_motion(IconMotion::None)
        .stretch_indicator(false)
        .gap(4)
        .card_style(CardStyle {
            fill: Some(colors.surface),
            padding: Some(0),
            border_width: Some(0),
            elevation: Some(0),
            ..CardStyle::default()
        })
        .active_style(ButtonStyle {
            fill: Some(colors.surface.mix(colors.accent, 32)),
            border: Some(colors.border.mix(colors.accent, 123)),
            foreground: Some(colors.accent),
            ..tab_style
        })
        .inactive_style(ButtonStyle {
            fill: Some(colors.background),
            border: Some(colors.border_subtle),
            foreground: Some(colors.muted),
            ..tab_style
        });
    let tabs = app.open_views.iter().copied().fold(tabs, |tabs, tab| {
        let (label, glyph) = match tab {
            PilotTab::Maps if width >= 1000 => (
                app.fixture.defs[app.selected_map].name.as_str(),
                IconKind::Grid,
            ),
            PilotTab::Maps => ("Map", IconKind::Grid),
            PilotTab::Overview => ("ROM Project", IconKind::File),
            PilotTab::Config => ("Definitions", IconKind::Folder),
            PilotTab::Hex => ("Hex Viewer", IconKind::Grid),
            PilotTab::Telemetry => ("Replay", IconKind::Play),
            PilotTab::Safety => ("Safety", IconKind::Lock),
            PilotTab::Waveform => ("Waveform", IconKind::Sliders),
        };
        tabs.tool(
            DockTool::new(tab.key(), label, glyph)
                .icon_source(IconSource::BuiltinStyled(glyph, IconStyle::new().size(13))),
        )
    });
    Row::new("workspace_close")
        .height(TAB_HEIGHT)
        .align(Align::Center)
        .spacing(0, 4)
        .card(tabs.view())
        .width(Width::Content)
        .button(icon(
            "close",
            "Close active view",
            IconKind::Close,
            false,
            false,
        ))
        .width(Width::Fixed(28))
}

fn explorer(app: &PilotApp) -> Column {
    let colors = app.active_theme().colors;
    let definitions = if app.document.has_defs() {
        app.fixture.defs.as_slice()
    } else {
        &[]
    };
    let mut groups: Vec<_> = definitions.iter().enumerate().collect();
    groups.sort_unstable_by(|(_, a), (_, b)| a.category.cmp(&b.category));
    let visible = groups
        .iter()
        .filter(|(idx, _)| app.definition_matches(*idx))
        .count();
    let total = groups.len();
    let count = if visible == total {
        total.to_string()
    } else {
        format!("{visible}/{total}")
    };
    let mut search = Row::new("explorer_query")
        .spacing(0, 3)
        .align(Align::Center)
        .text_input(
            TextInput::new("query", "Search maps", &app.find_map)
                .hide_label(true)
                .text_style(TextStyle::new(11, colors.foreground))
                .placeholder("Search maps by name, folder, 0x…")
                .surface(SurfaceStyle::new().fill(colors.background).radius(4))
                .disabled(total == 0),
        )
        .width(Width::flex(1));
    if !app.find_map.is_empty() {
        search = search
            .button(icon(
                "clear",
                "Clear map search",
                IconKind::Close,
                false,
                false,
            ))
            .width(Width::Fixed(26));
    }
    let mut panel = Column::nested("map_explorer")
        .spacing(0, 4)
        .row(
            Row::new("explorer_header")
                .align(Align::Center)
                .spacing(0, 4)
                .label(
                    Label::themed("explorer_title", "MAP EXPLORER")
                        .text_style(TextStyle::new(11, colors.foreground)),
                )
                .width(Width::Fixed(91))
                .label(Label::themed("map_count", count).tone(LabelTone::Caption))
                .width(Width::Content),
        )
        .row(search);
    if total == 0 {
        let note = if app.document.has_rom() {
            "No definitions loaded for this ROM."
        } else {
            "Open a ROM to inspect its definitions."
        };
        return panel.separator(Separator::new("map_divider")).label(
            Label::themed("empty_explorer", note)
                .tone(LabelTone::Muted)
                .wrap(),
        );
    }
    let mut filter = Overlay::context_menu("filters", "Filters")
        .text_style(TextStyle::new(11, colors.foreground))
        .option(command(Action::Category(None), "All definitions"));
    for (idx, def) in &groups {
        filter = filter.option(command(Action::Category(Some(*idx)), &def.category));
    }
    let mut controls = Row::new("definition_filter")
        .spacing(0, 6)
        .align(Align::Center)
        .overlay(filter)
        .width(Width::Fixed(65));
    if let Some(index) = app.category_filter {
        controls = controls.label(
            Label::themed("active_category", &definitions[index].category).tone(LabelTone::Caption),
        );
    }
    panel = panel.row(controls).separator(Separator::new("map_divider"));
    for (idx, def) in groups {
        if !app.definition_matches(idx) {
            continue;
        }
        let expanded = app.collapsed_maps & (1 << idx) == 0;
        let selected = app.selected_map == idx;
        let map_style = ButtonStyle {
            fill: selected.then(|| colors.surface.mix(colors.accent, 35)),
            foreground: selected.then_some(colors.accent),
            hover_fill: Some(colors.surface_elevated),
            radius: Some(4),
            padding: Some((6, 3)),
            ..ButtonStyle::default()
        };
        panel = panel.column(
            Column::nested("explorer_group")
                .keyed(idx as u64 + 1)
                .spacing(0, 1)
                .collapsible(
                    tool("group", &format!("{}  ·  1", def.category))
                        .style(ButtonStyle {
                            padding: Some((4, 3)),
                            ..ButtonStyle::default()
                        })
                        .icon(IconKind::Folder)
                        .icon_style(IconStyle::new().size(13))
                        .align(lutara::TextAlign::Start),
                    expanded,
                    || {
                        Column::nested("map_row").row(
                            Row::new("map_meta")
                                .spacing(0, 4)
                                .align(Align::Center)
                                .column(
                                    Column::sidebar(
                                        "map_entries",
                                        "Maps",
                                        if selected { "map" } else { "" },
                                        [tool("map", &def.name)
                                            .icon(IconKind::Lock)
                                            .icon_style(IconStyle::new().size(11))
                                            .style(map_style)
                                            .align(lutara::TextAlign::Start)],
                                    )
                                    .spacing(2, 0),
                                )
                                .width(Width::flex(1))
                                .label(
                                    Label::themed(
                                        "map_dimensions",
                                        format!("{}×{}", def.rows, def.cols),
                                    )
                                    .tone(LabelTone::Caption),
                                )
                                .width(Width::Content),
                        )
                    },
                ),
        );
    }
    if visible == 0 {
        panel = panel
            .label(Label::themed("no_results", "No matching definitions").tone(LabelTone::Muted));
    }
    panel
}

fn inspector(app: &PilotApp) -> Column {
    let rom_size = format!("{} KiB", app.fixture.original.len() / 1024);
    let deltas = app.fixture.modified_byte_count.to_string();
    let crc = format!("0x{:08X}", app.fixture.original_crc32);
    Column::nested("inspector")
        .spacing(0, 8)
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
        .spacing(0, 8)
        .label(
            Label::themed("offline", "●  ECU disconnected")
                .color(colors.muted)
                .font_size(11),
        )
        .width(Width::Content)
        .label(
            Label::themed(
                "document",
                if app.document.has_rom() {
                    "Synthetic ROM"
                } else {
                    "No ROM"
                },
            )
            .tone(LabelTone::Caption),
        )
        .width(Width::Fixed(94))
        .label(Label::themed("view", app.active_tab.title()).tone(LabelTone::Caption))
        .width(Width::flex(1))
        .label(
            Label::themed("mode", "Read-only · offline")
                .color(colors.success)
                .font_size(11),
        )
        .width(Width::Content)
}
