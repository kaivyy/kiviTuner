use kivi_defs::MapKind;
use lutara::prelude::*;
use lutara::{
    ButtonStyle, Card, CardStyle, Column, Icon, Image, Label, Row, Separator, Stack, TextInput,
    Width,
};

use crate::app::{DimFilter, MenuGroup, PilotApp, PilotTab, RightDock, WorkspaceMode};
use crate::icons;
use crate::matrix::badge_chip;
use crate::modals;
use crate::panels;
use crate::theme::{
    action_btn, bordered_card, input_surface, menu_trigger_btn, mono, panel, pill_btn, sans,
    sans_bold, segmented_btn, KiviTokens, CHROME_INSET, EXPLORER_WIDTH, INSPECTOR_WIDTH,
    MENU_HEIGHT, MOBILE_NAV_HEIGHT, PANEL_TITLE_HEIGHT, RAIL_WIDTH, ROM_STRIP_HEIGHT,
    STATUS_HEIGHT, TAB_BAR_HEIGHT, TAB_INSET, VIEWBAR_HEIGHT, WORKBENCH_GAP,
};
use crate::views;

fn chrome_row(scope: &'static str, height: u16, width: u16, inset: u16, row: Row) -> Column {
    Column::nested(scope)
        .height(height)
        .align(Align::Center)
        .justify(Justify::Center)
        .row(row)
        .width(Width::Fixed(width.saturating_sub(2 * inset)))
}

pub fn view(app: &PilotApp) -> Column {
    let k = app.tokens();
    let (vw, vh) = app.viewport_size();
    let compact = vw < 768;

    let mut content_h = vh
        .saturating_sub(MENU_HEIGHT)
        .saturating_sub(ROM_STRIP_HEIGHT)
        .saturating_sub(TAB_BAR_HEIGHT)
        .saturating_sub(STATUS_HEIGHT);
    if compact {
        content_h = content_h.saturating_sub(MOBILE_NAV_HEIGHT);
    }

    let explorer_w = if !compact && app.explorer_open {
        EXPLORER_WIDTH
    } else {
        0
    };
    let right_w = if !compact && app.right_dock != RightDock::None {
        INSPECTOR_WIDTH
    } else {
        0
    };
    let rail_w = if compact { 0 } else { RAIL_WIDTH };

    let gaps = u16::from(explorer_w > 0) * WORKBENCH_GAP
        + u16::from(right_w > 0) * WORKBENCH_GAP
        + u16::from(rail_w > 0) * WORKBENCH_GAP;
    let center_w = vw
        .saturating_sub(rail_w)
        .saturating_sub(explorer_w)
        .saturating_sub(right_w)
        .saturating_sub(gaps)
        .max(240);

    let mut workbench_row = Row::new("workbench_body")
        .height(content_h)
        .align(Align::Stretch)
        .spacing(0, i32::from(WORKBENCH_GAP));

    if !compact {
        workbench_row = workbench_row
            .card(activity_rail(app, content_h, k))
            .width(Width::Fixed(rail_w));
    }
    if explorer_w > 0 {
        workbench_row = workbench_row
            .card(explorer(app, content_h, k))
            .width(Width::Fixed(explorer_w));
    }
    workbench_row = workbench_row
        .column(center_workspace(app, center_w, content_h, k))
        .width(Width::flex(1));

    if right_w > 0 {
        let dock = match app.right_dock {
            RightDock::Inspector => panels::inspector(app, content_h),
            RightDock::Scanner => panels::scanner(app, content_h),
            RightDock::None => panels::empty_dock_note("Dock", "", k),
        };
        workbench_row = workbench_row.card(dock).width(Width::Fixed(right_w));
    }

    let mut base = Column::nested("kivituner_shell")
        .height(vh)
        .spacing(0, 0)
        .card(menu_bar(app, vw, k))
        .card(rom_strip(app, vw, k))
        .card(tab_bar(app, vw, k))
        .row(workbench_row);

    if compact {
        base = base.card(mobile_bottom_nav(app, vw, k));
    }
    base = base.card(status_bar(app, vw, k));

    let mut root = Stack::new("app_stack").column(base);

    if app.open_menu.is_some() || app.active_modal.is_some() {
        let scrim = Button::themed("scrim", "")
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Compact)
            .style(ButtonStyle {
                fill: Some(k.scrim),
                hover_fill: Some(k.scrim),
                border_width: Some(0),
                radius: Some(0),
                padding: Some((0, 0)),
                ..ButtonStyle::default()
            });
        root = root.column(Column::nested("scrim").height(vh).button(scrim));
    }

    if let Some(group) = app.open_menu {
        let (mx, my, mw) = menu_anchor(group, vw, explorer_w, rail_w);
        let flyout = build_flyout(app, group, k);
        let positioned = Column::nested("flyout_layer")
            .height(vh)
            .spacing(0, 0)
            .column(Column::nested("f_sp_v").height(my))
            .row(
                Row::new("flyout_pos")
                    .label(Label::themed("f_sp_h", ""))
                    .width(Width::Fixed(mx))
                    .card(flyout)
                    .width(Width::Fixed(mw))
                    .label(Label::themed("f_sp_r", ""))
                    .width(Width::flex(1)),
            );
        root = root.column(positioned);
    } else if let Some(kind) = app.active_modal {
        let (mw, mh) = modals::modal_dimensions(kind, vw, vh);
        let top_pad = vh.saturating_sub(mh) / 2;
        let side_pad = vw.saturating_sub(mw) / 2;
        let card = modals::render_modal(app, kind, mw, mh);
        let centered = Column::nested("modal_layer")
            .height(vh)
            .spacing(0, 0)
            .column(Column::nested("m_sp_t").height(top_pad))
            .row(
                Row::new("modal_row")
                    .height(mh)
                    .label(Label::themed("m_sp_l", ""))
                    .width(Width::Fixed(side_pad))
                    .card(card)
                    .width(Width::Fixed(mw))
                    .label(Label::themed("m_sp_r", ""))
                    .width(Width::flex(1)),
            );
        root = root.column(centered);
    }

    Column::shell("kivi", "kiviTuner", app.bounds)
        .theme(app.active_theme())
        .spacing(0, 0)
        .stack(root)
}

fn menu_bar(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let mut row = Row::new("menu_triggers")
        .align(Align::Center)
        .spacing(0, 6)
        .image(Image::new("brand_mark", "kiviTuner", app.logo_16.clone()))
        .width(Width::Fixed(18))
        .label(Label::themed("brand_name", "kiviTuner").text_style(sans_bold(12, k.ink)))
        .width(Width::Content);

    if vw >= 900 {
        row = row
            .card(badge_chip("brand_ver", "v0.1.16", k.elevated, k.muted))
            .width(Width::Content);
    }

    row = row
        .separator(Separator::new("mb_sep"))
        .width(Width::Fixed(1));

    if vw >= 768 {
        for (key, lbl, grp) in [
            ("file", "File", MenuGroup::File),
            ("edit", "Edit", MenuGroup::Edit),
            ("xdf", "XDF", MenuGroup::Xdf),
            ("view", "View", MenuGroup::View),
            ("reverse", "Reverse", MenuGroup::Reverse),
            ("ecu", "ECU", MenuGroup::Ecu),
            ("help", "Help", MenuGroup::Help),
        ] {
            row = row
                .button(menu_trigger_btn(key, lbl, app.open_menu == Some(grp), k))
                .width(Width::Content);
        }
    } else {
        row = row
            .button(menu_trigger_btn(
                "compact",
                "Menu",
                app.open_menu == Some(MenuGroup::Compact),
                k,
            ))
            .width(Width::Content);
    }

    row = row
        .label(Label::themed("mb_fill", ""))
        .width(Width::flex(1));

    let pills = if vw >= 1040 && app.document.has_rom() {
        Row::new("menu_pills")
            .align(Align::Center)
            .spacing(0, 5)
            .button(pill_btn(
                "checksum",
                &format!("CRC 0x{:08X}", app.fixture.original_crc32),
                k.ok_tint,
                k.ok,
                Some(k.ok.opacity(95)),
                k,
            ))
            .width(Width::Content)
            .button(pill_btn(
                "deltas",
                &format!("{} deltas", app.fixture.modified_byte_count),
                k.warn_tint,
                k.warn,
                Some(k.warn.opacity(95)),
                k,
            ))
            .width(Width::Content)
            .button(pill_btn(
                "session",
                "Read-only",
                k.accent_tint,
                k.accent,
                Some(k.accent_border),
                k,
            ))
            .width(Width::Content)
    } else {
        Row::new("menu_pills")
            .align(Align::Center)
            .button(pill_btn(
                "session",
                "Read-only",
                k.accent_tint,
                k.accent,
                Some(k.accent_border),
                k,
            ))
            .width(Width::Content)
    };

    Card::new(
        "Menu bar",
        chrome_row(
            "mb_col",
            MENU_HEIGHT,
            vw,
            CHROME_INSET,
            row.row(pills).width(Width::Content),
        ),
    )
    .style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border_subtle),
        border_width: Some(1),
        radius: Some(0),
        padding: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

fn rom_strip(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let rom_label = if app.document.has_rom() {
        format!(
            "Sample ROM  64 KiB  |  {} defs",
            if app.document.has_defs() {
                app.fixture.defs.len()
            } else {
                0
            }
        )
    } else {
        "No ROM opened".into()
    };

    let mut row = Row::new("rom_strip")
        .align(Align::Center)
        .spacing(0, 6)
        .card(badge_chip(
            "rs_dot",
            if app.document.has_rom() {
                "ACTIVE"
            } else {
                "IDLE"
            },
            if app.document.has_rom() {
                k.ok_tint
            } else {
                k.elevated
            },
            if app.document.has_rom() {
                k.ok
            } else {
                k.muted
            },
        ))
        .width(Width::Content)
        .label(Label::themed("rs_name", rom_label).text_style(mono(11, k.ink)))
        .width(Width::flex(1));

    if vw >= 880 && app.document.has_defs() {
        let def = &app.fixture.defs[app.selected_map];
        row = row
            .label(
                Label::themed("rs_map", format!("0x{:04X}  {}", def.address, def.name))
                    .text_style(sans(10, k.secondary)),
            )
            .width(Width::Content);
    }

    row = row
        .button(action_btn("open_rom", "Open ROM", false, false, k))
        .width(Width::Content);

    Card::new(
        "ROM strip",
        chrome_row("rs_col", ROM_STRIP_HEIGHT, vw, TAB_INSET, row),
    )
    .style(CardStyle {
        fill: Some(k.bg),
        border: Some(k.border_subtle),
        border_width: Some(1),
        radius: Some(0),
        padding: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

fn tab_bar(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let mut tabs = Row::new("tab_strip").align(Align::Center).spacing(0, 4);
    for (idx, &tab) in app.open_views.iter().enumerate() {
        let active = app.active_tab == tab;
        let pinned = app.pinned_views.contains(&tab);
        let tab_label = if tab == PilotTab::Maps && app.document.has_defs() {
            let short = &app.fixture.defs[app.selected_map].name;
            let trimmed: String = short.chars().take(24).collect();
            if pinned {
                format!("* {trimmed}")
            } else {
                trimmed
            }
        } else if pinned {
            format!("* {}", tab.tab_label())
        } else {
            tab.tab_label().into()
        };

        let mut pill = Row::new("tab_item")
            .keyed(idx as u64 + 1)
            .align(Align::Center)
            .spacing(0, 2)
            .button(
                Button::themed(tab.key(), tab_label)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Compact)
                    .text_style(if active {
                        sans_bold(11, k.ink)
                    } else {
                        sans(11, k.muted)
                    })
                    .style(ButtonStyle {
                        fill: Some(if active { k.elevated } else { k.surface }),
                        foreground: Some(if active { k.ink } else { k.muted }),
                        hover_fill: Some(k.elevated),
                        hover_foreground: Some(k.ink),
                        border: Some(if active {
                            k.accent_border
                        } else {
                            k.border_subtle
                        }),
                        border_width: Some(1),
                        radius: Some(5),
                        padding: Some((8, 4)),
                        ..ButtonStyle::default()
                    }),
            )
            .width(Width::Content);

        if active && vw >= 640 {
            pill = pill
                .button(
                    Button::themed("close_tab_idx", "x")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Compact)
                        .text_style(sans(10, k.muted))
                        .style(ButtonStyle {
                            fill: Some(k.elevated),
                            hover_fill: Some(k.border),
                            border_width: Some(0),
                            radius: Some(4),
                            padding: Some((4, 3)),
                            ..ButtonStyle::default()
                        }),
                )
                .width(Width::Fixed(18));
        }

        tabs = tabs.row(pill).width(Width::Content);
    }

    tabs = tabs
        .label(Label::themed("tab_fill", ""))
        .width(Width::flex(1));

    let mut right = Row::new("tab_actions").align(Align::Center).spacing(0, 5);
    if app.document.has_rom() && vw >= 720 {
        right = right
            .button(segmented_btn(
                "split_toggle",
                if app.split_tab.is_some() {
                    "Unsplit"
                } else {
                    "Split"
                },
                app.split_tab.is_some(),
                false,
                k,
            ))
            .width(Width::Content);
    }
    right = right
        .button(action_btn("cmd_palette", "Ctrl+K", false, false, k))
        .width(Width::Content);

    Card::new(
        "Tab bar",
        chrome_row(
            "tb_col",
            TAB_BAR_HEIGHT,
            vw,
            TAB_INSET,
            tabs.row(right).width(Width::Content),
        ),
    )
    .style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border_subtle),
        border_width: Some(1),
        radius: Some(0),
        padding: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

fn rail_btn(
    key: &'static str,
    title: &'static str,
    icon_src: lutara::IconSource,
    active: bool,
    k: KiviTokens,
) -> Button {
    Button::themed(key, "")
        .accessible_name(title)
        .icon_source(icon_src)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .style(ButtonStyle {
            fill: Some(if active { k.accent_tint } else { k.surface }),
            foreground: Some(if active { k.accent } else { k.muted }),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            border: Some(if active { k.accent_border } else { k.surface }),
            border_width: Some(1),
            radius: Some(6),
            padding: Some((6, 6)),
            ..ButtonStyle::default()
        })
}

fn activity_rail(app: &PilotApp, height: u16, k: KiviTokens) -> Card {
    let top = Column::nested("activity_rail")
        .align(Align::Center)
        .spacing(4, 5)
        .button(rail_btn(
            "explorer",
            "Map Explorer",
            icons::folder_tree(16),
            app.explorer_open,
            k,
        ))
        .button(rail_btn(
            "scanner",
            "Map Scanner",
            icons::search(16),
            app.scanner_open(),
            k,
        ))
        .button(rail_btn(
            "hex",
            "Hex Inspector",
            icons::binary_hex(16),
            app.active_tab == PilotTab::Hex,
            k,
        ))
        .button(rail_btn(
            "waveform",
            "2D Waveform",
            icons::activity_wave(16),
            app.active_tab == PilotTab::Waveform,
            k,
        ))
        .button(rail_btn(
            "memory_map",
            "ROM Memory Map",
            icons::hard_drive(16),
            app.active_tab == PilotTab::MemoryMap,
            k,
        ))
        .button(rail_btn(
            "inspector",
            "Inspector",
            icons::panel_right(16),
            app.inspector_open(),
            k,
        ));

    let bottom = Column::nested("rail_utilities")
        .align(Align::Center)
        .spacing(4, 5)
        .button(rail_btn(
            "workbench",
            "Reverse Engineering Workbench",
            icons::sliders(16),
            false,
            k,
        ))
        .button(rail_btn(
            "flash",
            "ECU Flash & Diagnostics (Locked)",
            icons::zap_flash(16),
            false,
            k,
        ))
        .button(rail_btn(
            "diff",
            "BIN Diff Ledger",
            icons::git_compare(16),
            false,
            k,
        ))
        .button(rail_btn(
            "palette",
            "Command Palette",
            icons::command_key(16),
            false,
            k,
        ))
        .button(rail_btn(
            "theme",
            "Switch Theme",
            if app.dark_mode {
                icons::sun(16)
            } else {
                icons::moon(16)
            },
            false,
            k,
        ));

    Card::new(
        "Activity rail",
        Column::nested("rail_root")
            .height(height)
            .spacing(0, 6)
            .justify(Justify::Between)
            .column(top)
            .column(bottom),
    )
    .style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border_subtle),
        border_width: Some(1),
        radius: Some(0),
        padding: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

fn mobile_bottom_nav(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let row = Row::new("mobile_nav")
        .align(Align::Center)
        .spacing(0, 2)
        .button(segmented_btn(
            "explorer",
            "Maps",
            app.explorer_open,
            false,
            k,
        ))
        .width(Width::flex(1))
        .button(segmented_btn(
            "hex",
            "Hex",
            app.active_tab == PilotTab::Hex,
            !app.document.has_rom(),
            k,
        ))
        .width(Width::flex(1))
        .button(segmented_btn(
            "waveform",
            "Wave",
            app.active_tab == PilotTab::Waveform,
            !app.document.has_rom(),
            k,
        ))
        .width(Width::flex(1))
        .button(segmented_btn(
            "inspector",
            "Info",
            app.inspector_open(),
            false,
            k,
        ))
        .width(Width::flex(1))
        .button(segmented_btn("palette", "Cmd", false, false, k))
        .width(Width::flex(1));
    panel(
        "Mobile nav",
        chrome_row("mn", MOBILE_NAV_HEIGHT, vw, 4, row),
        k.surface,
        0,
    )
}

fn explorer(app: &PilotApp, _height: u16, k: KiviTokens) -> Card {
    let title_bar = Row::new("explorer_controls")
        .height(PANEL_TITLE_HEIGHT)
        .align(Align::Center)
        .spacing(6, 4)
        .label(Label::themed("exp_title", "MAP EXPLORER").text_style(sans_bold(11, k.ink)))
        .width(Width::flex(1))
        .button(segmented_btn(
            "mode_toggle",
            if app.explorer_advanced {
                "Adv"
            } else {
                "Simple"
            },
            app.explorer_advanced,
            false,
            k,
        ))
        .width(Width::Content)
        .button(action_btn(
            "filters",
            "Filter",
            app.category_filter.is_some(),
            false,
            k,
        ))
        .width(Width::Content);

    let search_row = Row::new("explorer_query")
        .align(Align::Center)
        .spacing(0, 4)
        .text_input(
            TextInput::new("query", "Filter maps", &app.find_map)
                .placeholder("Search name, addr:, cat:, unit:")
                .hide_label(true)
                .surface(input_surface(k)),
        )
        .width(Width::flex(1))
        .button(action_btn("clear", "x", false, app.find_map.is_empty(), k))
        .width(Width::Fixed(24));

    let dims = Row::new("explorer_dims")
        .spacing(0, 3)
        .button(segmented_btn(
            "dim_all",
            "All",
            app.dim_filter == DimFilter::All,
            false,
            k,
        ))
        .width(Width::flex(1))
        .button(segmented_btn(
            "dim_2d",
            "2D",
            app.dim_filter == DimFilter::D2,
            false,
            k,
        ))
        .width(Width::flex(1))
        .button(segmented_btn(
            "dim_1d",
            "1D",
            app.dim_filter == DimFilter::D1,
            false,
            k,
        ))
        .width(Width::flex(1))
        .button(segmented_btn(
            "dim_1x1",
            "1x1",
            app.dim_filter == DimFilter::Scalar,
            false,
            k,
        ))
        .width(Width::flex(1));

    let mut body = Column::nested("exp_body")
        .spacing(8, 4)
        .row(search_row)
        .row(dims);

    if !app.document.has_defs() {
        body = body.card(bordered_card(
            "No definitions",
            Column::nested("exp_empty")
                .spacing(4, 4)
                .label(
                    Label::themed("ee_t", "No definitions loaded").text_style(sans_bold(11, k.ink)),
                )
                .label(
                    Label::themed("ee_n", "Open sample ROM + defs to browse.")
                        .text_style(sans(10, k.muted)),
                ),
            k.bg,
            k.border,
            8,
            6,
        ));
    } else {
        body = body.card(bordered_card(
            "Verified",
            Column::nested("exp_vw").row(
                Row::new("exp_ver")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .icon(
                        Icon::from_source("ev_i", "Verified", icons::shield_check(14)).color(k.ok),
                    )
                    .width(Width::Fixed(16))
                    .label(
                        Label::themed(
                            "ev_t",
                            format!("{} defs verified  |  read-only", app.fixture.defs.len()),
                        )
                        .text_style(sans(10, k.ok)),
                    )
                    .width(Width::flex(1)),
            ),
            k.ok_tint,
            k.ok.opacity(95),
            6,
            5,
        ));

        let cats = app.unique_categories();
        let mut total_shown = 0usize;
        for (cat_idx, (first_def_idx, cat_label, _count)) in cats.iter().enumerate() {
            let matching: Vec<usize> = app
                .fixture
                .defs
                .iter()
                .enumerate()
                .filter(|(i, d)| d.category == *cat_label && app.definition_matches(*i))
                .map(|(i, _)| i)
                .collect();
            if matching.is_empty() {
                continue;
            }
            total_shown += matching.len();
            let collapsed = (app.collapsed_categories & (1 << cat_idx)) != 0;
            let _ = first_def_idx;

            body = body.row(
                Row::new("explorer_group")
                    .keyed(cat_idx as u64 + 1)
                    .align(Align::Center)
                    .spacing(0, 4)
                    .button(
                        Button::themed(
                            "cat_toggle",
                            format!(
                                "{}  {} ({})",
                                if collapsed { ">" } else { "v" },
                                cat_label,
                                matching.len()
                            ),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Compact)
                        .text_style(sans_bold(10, k.secondary))
                        .style(ButtonStyle {
                            fill: Some(k.surface),
                            foreground: Some(k.secondary),
                            hover_fill: Some(k.elevated),
                            hover_foreground: Some(k.ink),
                            border_width: Some(0),
                            radius: Some(4),
                            padding: Some((4, 2)),
                            ..ButtonStyle::default()
                        }),
                    )
                    .width(Width::flex(1)),
            );

            if !collapsed {
                for def_idx in matching {
                    let def = &app.fixture.defs[def_idx];
                    let selected = app.selected_map == def_idx;
                    let kind_tag = if def.kind == MapKind::Flag {
                        "BIT"
                    } else if def.rows == 1 && def.cols == 1 {
                        "1x1"
                    } else if def.rows == 1 || def.cols == 1 {
                        "1D"
                    } else {
                        "2D"
                    };
                    let lbl = if app.explorer_advanced {
                        format!(
                            "{}  [{} {}x{} 0x{:04X}]",
                            def.name, kind_tag, def.rows, def.cols, def.address
                        )
                    } else {
                        def.name.clone()
                    };
                    body = body.row(
                        Row::new("map_entries")
                            .keyed(def_idx as u64 + 1)
                            .align(Align::Center)
                            .spacing(0, 4)
                            .button(
                                Button::themed("map", lbl)
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Compact)
                                    .text_style(if selected {
                                        sans_bold(11, k.accent)
                                    } else {
                                        sans(11, k.ink)
                                    })
                                    .style(ButtonStyle {
                                        fill: Some(if selected {
                                            k.accent_tint
                                        } else {
                                            k.surface
                                        }),
                                        foreground: Some(if selected { k.accent } else { k.ink }),
                                        hover_fill: Some(k.elevated),
                                        hover_foreground: Some(k.ink),
                                        border: Some(if selected {
                                            k.accent_border
                                        } else {
                                            k.surface
                                        }),
                                        border_width: Some(1),
                                        radius: Some(4),
                                        padding: Some((6, 3)),
                                        ..ButtonStyle::default()
                                    }),
                            )
                            .width(Width::flex(1))
                            .card(badge_chip("mk", kind_tag, k.bg, k.muted))
                            .width(Width::Content),
                    );
                }
            }
        }
        if total_shown == 0 {
            body = body.label(
                Label::themed("exp_none", "No maps match current search or filter.")
                    .text_style(sans(10, k.muted)),
            );
        }
    }

    Card::new(
        "Map Explorer",
        Column::nested("exp_root")
            .spacing(0, 0)
            .row(title_bar)
            .separator(Separator::new("exp_div"))
            .column(body),
    )
    .style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border_subtle),
        border_width: Some(1),
        radius: Some(0),
        padding: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

fn viewbar(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let modes = [
        (WorkspaceMode::Table2D, "standard", "2D Table"),
        (WorkspaceMode::Split3D, "split_3d", "Split 3D"),
        (WorkspaceMode::SplitWave, "split_wave", "Split Wave"),
        (WorkspaceMode::FullWaveform, "full_waveform", "Waveform"),
        (WorkspaceMode::Full3D, "full_3d", "Full 3D"),
        (WorkspaceMode::MemoryMap, "memory_map", "Memory Map"),
    ];
    let mut row = Row::new("workspace_modes")
        .align(Align::Center)
        .spacing(0, 3);
    for (m, key, label) in modes {
        let short = if vw < 760 && m == WorkspaceMode::FullWaveform {
            "Wave"
        } else if vw < 760 && m == WorkspaceMode::MemoryMap {
            "Mem"
        } else {
            label
        };
        let needs_defs = matches!(
            m,
            WorkspaceMode::Table2D
                | WorkspaceMode::Split3D
                | WorkspaceMode::SplitWave
                | WorkspaceMode::Full3D
        );
        let disabled = !app.document.has_rom() || (needs_defs && !app.document.has_defs());
        row = row
            .button(segmented_btn(
                key,
                short,
                app.workspace_mode == m
                    && matches!(
                        app.active_tab,
                        PilotTab::Maps | PilotTab::Waveform | PilotTab::MemoryMap
                    ),
                disabled,
                k,
            ))
            .width(Width::Content);
    }

    row = row
        .label(Label::themed("vb_fill", ""))
        .width(Width::flex(1));

    if vw >= 820 {
        row = row
            .button(action_btn("popout", "Pop Out", false, true, k))
            .width(Width::Content);
    }
    row = row
        .button(action_btn("toolkit", "Toolkit", false, false, k))
        .width(Width::Content);

    Card::new(
        "Viewbar",
        chrome_row("vb_col", VIEWBAR_HEIGHT, vw, CHROME_INSET, row),
    )
    .style(CardStyle {
        fill: Some(k.bg),
        border: Some(k.border_subtle),
        border_width: Some(1),
        radius: Some(0),
        padding: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

fn center_workspace(app: &PilotApp, width: u16, height: u16, k: KiviTokens) -> Column {
    let show_vb = app.document.has_rom();
    let body_h = if show_vb {
        height.saturating_sub(VIEWBAR_HEIGHT)
    } else {
        height
    };
    let mut col = Column::nested("center_col").height(height).spacing(0, 0);
    if show_vb {
        col = col.card(viewbar(app, width, k));
    }

    if let Some(split) = app.split_tab {
        let half_w = width.saturating_sub(4) / 2;
        let left_body = views::content(app, half_w, body_h);
        let right_body = views::split_pane(app, split, half_w, body_h);
        let split_col = Column::nested("split_right")
            .spacing(0, 0)
            .row(
                Row::new("split_header")
                    .align(Align::Center)
                    .spacing(6, 4)
                    .label(
                        Label::themed("sp_t", split.title()).text_style(sans_bold(11, k.secondary)),
                    )
                    .width(Width::flex(1))
                    .button(action_btn("close_split", "x", false, false, k))
                    .width(Width::Fixed(24)),
            )
            .column(right_body);
        col = col.row(
            Row::new("editor_split")
                .align(Align::Stretch)
                .spacing(0, 4)
                .card(panel("Primary pane", left_body, k.bg, 0))
                .width(Width::flex(1))
                .card(panel("Secondary pane", split_col, k.bg, 0))
                .width(Width::flex(1)),
        );
    } else {
        col = col.column(views::content(app, width, body_h));
    }
    col
}

fn status_bar(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let mode_text = if !app.document.has_rom() {
        "Offline  |  No ROM"
    } else if app.document.has_defs() {
        "Read-Only  |  64 KiB ROM + Defs"
    } else {
        "Read-Only  |  64 KiB ROM Only"
    };

    let mut row = Row::new("status_bar")
        .align(Align::Center)
        .spacing(0, 8)
        .button(pill_btn(
            "mode_btn",
            mode_text,
            k.accent_tint,
            k.accent,
            Some(k.accent_border),
            k,
        ))
        .width(Width::Content);

    if vw >= 780 {
        let info = if app.document.has_rom() {
            format!(
                "CRC32 0x{:08X}  |  {} modified bytes",
                app.fixture.original_crc32, app.fixture.modified_byte_count
            )
        } else {
            "No ROM loaded".to_owned()
        };
        row = row
            .label(Label::themed("sb_crc", info).text_style(mono(10, k.muted)))
            .width(Width::Content);
    }

    row = row
        .label(Label::themed("sb_fill", ""))
        .width(Width::flex(1));

    if vw >= 920 {
        row = row
            .label(
                Label::themed("sb_dim", format!("{}x{}", vw, app.viewport_size().1))
                    .text_style(mono(10, k.muted)),
            )
            .width(Width::Content);
    }

    row = row
        .button(pill_btn(
            "theme_btn",
            if app.dark_mode { "Dark" } else { "Light" },
            k.elevated,
            k.secondary,
            Some(k.border),
            k,
        ))
        .width(Width::Content);

    Card::new(
        "Status bar",
        chrome_row("sb_col", STATUS_HEIGHT, vw, CHROME_INSET, row),
    )
    .style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border_subtle),
        border_width: Some(1),
        radius: Some(0),
        padding: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

fn menu_anchor(group: MenuGroup, vw: u16, explorer_w: u16, rail_w: u16) -> (u16, u16, u16) {
    let mw = 236u16.min(vw.saturating_sub(16));
    let x = match group {
        MenuGroup::File | MenuGroup::Compact => 12,
        MenuGroup::Edit => 136,
        MenuGroup::Xdf => 176,
        MenuGroup::View => 216,
        MenuGroup::Reverse => 260,
        MenuGroup::Ecu => 320,
        MenuGroup::Help => 360,
        MenuGroup::OpenRom => vw.saturating_sub(mw + 10),
        MenuGroup::ExplorerFilters => rail_w + explorer_w.saturating_sub(mw.min(explorer_w)),
    };
    let y = match group {
        MenuGroup::OpenRom => MENU_HEIGHT + ROM_STRIP_HEIGHT,
        MenuGroup::ExplorerFilters => {
            MENU_HEIGHT + ROM_STRIP_HEIGHT + TAB_BAR_HEIGHT + PANEL_TITLE_HEIGHT
        }
        _ => MENU_HEIGHT,
    };
    (x.min(vw.saturating_sub(mw + 8)), y, mw)
}

fn flyout_item(key: &'static str, label: &'static str, disabled: bool, k: KiviTokens) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(11, if disabled { k.muted } else { k.ink }))
        .style(ButtonStyle {
            fill: Some(k.surface),
            foreground: Some(if disabled { k.muted } else { k.ink }),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            disabled_fill: Some(k.surface),
            disabled_foreground: Some(k.muted),
            border_width: Some(0),
            radius: Some(4),
            padding: Some((10, 5)),
            ..ButtonStyle::default()
        })
        .disabled(disabled)
}

fn build_flyout(app: &PilotApp, group: MenuGroup, k: KiviTokens) -> Card {
    let scope = if group == MenuGroup::ExplorerFilters {
        "filter_pop"
    } else {
        "flyout"
    };
    let mut col = Column::nested(scope).spacing(4, 2);

    let items: Vec<(&'static str, &'static str, bool)> = match group {
        MenuGroup::File | MenuGroup::OpenRom => vec![
            ("load_defined", "Open sample ROM + definitions", false),
            ("load_rom", "Open sample ROM only", false),
            ("smart_open", "Smart Open preview...", false),
            (
                "export_guard",
                "Export Checksum Guard...",
                !app.document.has_rom(),
            ),
            ("close_rom", "Close ROM workspace", !app.document.has_rom()),
        ],
        MenuGroup::Edit => vec![
            ("open_palette", "Command Palette (Ctrl+K)", false),
            (
                "open_map_props",
                "Map Properties...",
                !app.document.has_defs(),
            ),
            (
                "open_diff",
                "BIN Diff & Change Ledger...",
                !app.document.has_rom(),
            ),
            (
                "open_multi_rom",
                "Multi-ROM Compare...",
                !app.document.has_rom(),
            ),
        ],
        MenuGroup::Xdf => vec![
            ("view_defs", "View Loaded Definitions", false),
            (
                "open_map_props",
                "Selected Map Scaling...",
                !app.document.has_defs(),
            ),
            ("toggle_explorer", "Toggle Map Explorer", false),
        ],
        MenuGroup::View => vec![
            ("view_overview", "ROM Project Overview", false),
            (
                "view_maps",
                "2D Calibration Matrix",
                !app.document.has_defs(),
            ),
            (
                "view_split3d",
                "Split 2D + 3D Surface",
                !app.document.has_defs(),
            ),
            (
                "view_splitwave",
                "Split 2D + Waveform",
                !app.document.has_defs(),
            ),
            ("view_wave", "Full 2D Waveform", !app.document.has_rom()),
            ("view_memmap", "ROM Memory Map", !app.document.has_rom()),
            ("view_hex", "Hex Inspector", !app.document.has_rom()),
            ("toggle_inspector", "Toggle Inspector Panel", false),
            ("toggle_scanner", "Toggle Map Scanner", false),
            ("toggle_theme", "Switch Dark / Light Theme", false),
        ],
        MenuGroup::Reverse => vec![
            ("toggle_scanner", "Open Map Scanner Dock", false),
            ("open_workbench", "Reverse Engineering Workbench...", false),
            ("open_toolkit", "Engineering Toolkit (12 tabs)...", false),
            ("view_memmap", "Entropy Memory Map", !app.document.has_rom()),
        ],
        MenuGroup::Ecu => vec![
            ("open_telemetry", "Live Telemetry & Diagnostics...", false),
            ("open_catalogue", "Reference Super-Catalogue...", false),
            ("open_flash", "ECU Flash & Diagnostics (Locked)...", false),
            (
                "view_replay",
                "Replay Channels Tab",
                !app.document.has_rom(),
            ),
        ],
        MenuGroup::Help => vec![
            ("open_shortcuts", "Keyboard Shortcuts...", false),
            ("open_guide", "How To Use Guide (EN / ID)...", false),
            ("open_scope", "Session Safety Scope...", false),
            ("open_about", "About kiviTuner...", false),
        ],
        MenuGroup::Compact => vec![
            ("load_defined", "Open sample ROM + defs", false),
            (
                "view_maps",
                "2D Calibration Matrix",
                !app.document.has_defs(),
            ),
            ("view_hex", "Hex Inspector", !app.document.has_rom()),
            ("view_wave", "2D Waveform", !app.document.has_rom()),
            ("view_memmap", "Memory Map", !app.document.has_rom()),
            ("open_toolkit", "Engineering Toolkit...", false),
            ("open_diff", "BIN Diff Ledger...", !app.document.has_rom()),
            ("open_flash", "ECU Flash (Locked)...", false),
            ("toggle_theme", "Switch Dark / Light", false),
            ("open_scope", "Safety Scope...", false),
        ],
        MenuGroup::ExplorerFilters => vec![
            ("cat_all", "Category: All", false),
            ("dim_all", "Shape: All dimensions", false),
            ("dim_2d", "Shape: 2D Tables only", false),
            ("dim_1d", "Shape: 1D Curves only", false),
            ("dim_1x1", "Shape: Scalars & Flags", false),
        ],
    };

    for (key, label, disabled) in items {
        col = col.button(flyout_item(key, label, disabled, k));
    }

    Card::new("Menu", col).style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(7),
        padding: Some(4),
        elevation: Some(8),
        ..CardStyle::default()
    })
}
