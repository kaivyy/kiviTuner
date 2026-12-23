use lutara::prelude::*;
use lutara::{ButtonStyle, Card, CardStyle, Column, Custom, Icon, Image, Label, Row, Width};

use crate::app::{MenuGroup, PilotApp, PilotTab, WindowControlsStyle, WorkspaceMode};
use crate::icons;
use crate::theme::{
    badge_chip, menu_trigger_btn, mono, panel, pill_btn, sans, sans_bold, segmented_btn,
    KiviTokens, CHROME_INSET, MENU_HEIGHT, MOBILE_NAV_HEIGHT, ROM_STRIP_HEIGHT, STATUS_HEIGHT,
    TAB_BAR_HEIGHT, TAB_INSET, VIEWBAR_HEIGHT,
};
use crate::views;

use super::chrome_row;
use super::window_controls::window_controls;

pub(super) fn menu_bar(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let mut row = Row::new("menu_triggers").align(Align::Center).spacing(0, 6);
    if app.controls_style == WindowControlsStyle::LeftTrafficLights {
        row = row.row(window_controls(app, k)).width(Width::Fixed(62));
    }
    row = row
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

    let dirty = app.session.is_dirty();
    let edited_bytes = app.session.changed_byte_count();
    let pills = if vw >= 1040 && app.document.has_rom() {
        Row::new("menu_pills")
            .align(Align::Center)
            .spacing(0, 5)
            .button(pill_btn(
                "checksum",
                &format!("CRC 0x{:08X}", app.session.shadow_crc32()),
                k.ok_tint,
                k.ok,
                None,
                k,
            ))
            .width(Width::Content)
            .button(pill_btn(
                "deltas",
                &format!("{edited_bytes} edits"),
                if dirty { k.warn_tint } else { k.elevated },
                if dirty { k.warn } else { k.secondary },
                None,
                k,
            ))
            .width(Width::Content)
            .button(pill_btn(
                "session",
                if dirty {
                    "Offline · Dirty"
                } else {
                    "Offline Edit"
                },
                if dirty { k.warn_tint } else { k.accent_tint },
                if dirty { k.warn } else { k.accent },
                None,
                k,
            ))
            .width(Width::Content)
    } else {
        Row::new("menu_pills")
            .align(Align::Center)
            .button(pill_btn(
                "session",
                if dirty {
                    "Offline · Dirty"
                } else {
                    "Offline Edit"
                },
                if dirty { k.warn_tint } else { k.accent_tint },
                if dirty { k.warn } else { k.accent },
                None,
                k,
            ))
            .width(Width::Content)
    };

    let mut final_row = row.row(pills).width(Width::Content);
    if app.controls_style == WindowControlsStyle::RightWindowsIcons {
        final_row = final_row
            .separator(Separator::new("wc_sep"))
            .width(Width::Fixed(1))
            .row(window_controls(app, k))
            .width(Width::Fixed(88));
    }

    panel(
        "Menu bar",
        chrome_row("mb_col", MENU_HEIGHT, vw, CHROME_INSET, final_row),
        k.surface,
        0,
    )
}

fn tab_icon(tab: PilotTab) -> lutara::IconSource {
    match tab {
        PilotTab::Maps => icons::table_2d(13),
        PilotTab::Hex => icons::binary_hex(13),
        PilotTab::Waveform => icons::activity_wave(13),
        PilotTab::MemoryMap => icons::hard_drive(13),
        _ => icons::file_code(13),
    }
}

fn bottom_accent_bar(key: &'static str, color: Color) -> Row {
    Row::new(key)
        .height(2)
        .custom(Custom::graphic(key, "", 8, 2).paint(move |ctx| {
            ctx.scene.rect(ctx.bounds, ctx.clip, color);
            Ok(())
        }))
        .width(Width::flex(1))
}

pub(super) fn rom_strip(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let mut row = Row::new("rom_strip")
        .align(Align::Center)
        .spacing(0, 6)
        .label(Label::themed("rs_lbl", "ROMS").text_style(sans_bold(10, k.muted)))
        .width(Width::Content);

    if app.document.has_rom() {
        let mut inner = Row::new("rom_pill_in")
            .height(26)
            .align(Align::Center)
            .spacing(0, 5)
            .label(Label::themed("rs_pl", ""))
            .width(Width::Fixed(4))
            .icon(Icon::from_source("rs_ic", "ROM", icons::file_code(12)).color(k.accent))
            .width(Width::Fixed(13))
            .label(Label::themed("rs_name", "synthetic-pilot.bin").text_style(sans_bold(11, k.ink)))
            .width(Width::Content)
            .label(Label::themed("rs_sz", "64 KiB").text_style(mono(10, k.muted)))
            .width(Width::Content);
        let edited_bytes = app.session.changed_byte_count();
        if edited_bytes > 0 {
            inner = inner
                .card(badge_chip(
                    "rs_mod",
                    &format!("*{edited_bytes}"),
                    k.warn_tint,
                    k.warn,
                ))
                .width(Width::Content);
        }
        inner = inner
            .label(Label::themed("rs_pr", ""))
            .width(Width::Fixed(4));
        let rom_tab = Card::new(
            "Active ROM",
            Column::nested("rs_tab_col")
                .spacing(0, 0)
                .row(inner)
                .row(bottom_accent_bar("rs_bar", k.accent)),
        )
        .style(CardStyle {
            fill: Some(k.surface),
            border: Some(k.border),
            border_width: Some(1),
            radius: Some(6),
            padding: Some(0),
            elevation: Some(0),
            ..CardStyle::default()
        });
        row = row.card(rom_tab).width(Width::Content);
    } else {
        row = row
            .label(Label::themed("rs_empty", "No ROM loaded").text_style(sans(11, k.muted)))
            .width(Width::Content);
    }

    row = row
        .button(
            Button::themed("open_rom", "Open ROM")
                .icon_source(icons::plus(11))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Compact)
                .text_style(sans(11, k.secondary))
                .style(ButtonStyle {
                    fill: Some(k.surface),
                    foreground: Some(k.secondary),
                    hover_fill: Some(k.elevated),
                    hover_foreground: Some(k.ink),
                    border: Some(k.border.opacity(185)),
                    border_width: Some(1),
                    radius: Some(6),
                    padding: Some((7, 4)),
                    ..ButtonStyle::default()
                }),
        )
        .width(Width::Content)
        .label(Label::themed("rs_sp", ""))
        .width(Width::flex(1));

    panel(
        "ROM strip",
        chrome_row("rs_col", ROM_STRIP_HEIGHT, vw, TAB_INSET, row),
        k.surface,
        0,
    )
}

pub(super) fn tab_bar(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let mut tabs = Row::new("tab_strip").align(Align::Center).spacing(0, 4);
    for (idx, &tab) in app.open_views.iter().enumerate() {
        let active = app.active_tab == tab;
        let is_split = app.split_tab == Some(tab);
        let pinned = app.pinned_views.contains(&tab);
        let tab_label = if tab == PilotTab::Maps && app.document.has_defs() {
            let short = &app.session.defs[app.selected_map].name;
            let base: String = short.chars().take(23).collect();
            if app.session.map_changed_cell_count(app.selected_map) > 0 {
                format!("{base}*")
            } else {
                base
            }
        } else if tab == PilotTab::Hex && app.session.is_dirty() {
            format!("{}*", tab.tab_label())
        } else {
            tab.tab_label().into()
        };

        let bg = if active {
            k.bg
        } else if is_split {
            k.elevated
        } else {
            k.surface
        };
        let fg = if active || is_split {
            k.ink
        } else {
            k.secondary
        };
        let icon_col = if active {
            k.accent
        } else if is_split {
            k.warn
        } else {
            k.muted
        };

        let mut inner = Row::new("tab_item")
            .keyed(idx as u64 + 1)
            .height(28)
            .align(Align::Center)
            .spacing(0, 4)
            .label(Label::themed("ti_pl", ""))
            .width(Width::Fixed(4))
            .icon(Icon::from_source("ti_ic", "", tab_icon(tab)).color(icon_col))
            .width(Width::Fixed(14))
            .button(
                Button::themed(tab.key(), tab_label)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Compact)
                    .text_style(if active {
                        sans_bold(11, fg)
                    } else {
                        sans(11, fg)
                    })
                    .style(ButtonStyle {
                        fill: Some(bg),
                        foreground: Some(fg),
                        hover_fill: Some(if active { k.bg } else { k.elevated }),
                        hover_foreground: Some(k.ink),
                        border_width: Some(0),
                        radius: Some(4),
                        padding: Some((2, 3)),
                        ..ButtonStyle::default()
                    }),
            )
            .width(Width::Content);

        if vw >= 640 {
            inner = inner
                .button(
                    Button::themed("pin_tab", "")
                        .accessible_name(if pinned { "Unpin tab" } else { "Pin tab" })
                        .icon_source(icons::pin(11))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle {
                            fill: Some(bg),
                            foreground: Some(if pinned { k.accent } else { k.muted }),
                            hover_fill: Some(k.elevated),
                            hover_foreground: Some(k.accent),
                            border_width: Some(0),
                            radius: Some(4),
                            padding: Some((3, 3)),
                            ..ButtonStyle::default()
                        }),
                )
                .width(Width::Fixed(18));

            if !pinned {
                inner = inner
                    .button(
                        Button::themed("close_tab_idx", "")
                            .accessible_name("Close tab")
                            .icon_source(icons::x_mark(11))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle {
                                fill: Some(bg),
                                foreground: Some(k.muted),
                                hover_fill: Some(k.elevated),
                                hover_foreground: Some(k.ink),
                                border_width: Some(0),
                                radius: Some(4),
                                padding: Some((3, 3)),
                                ..ButtonStyle::default()
                            }),
                    )
                    .width(Width::Fixed(18));
            }
        }

        inner = inner
            .label(Label::themed("ti_pr", ""))
            .width(Width::Fixed(4));

        let bar_color = if active {
            k.accent
        } else if is_split {
            k.warn
        } else {
            bg
        };
        let pill_col = Column::nested("tab_pill_col")
            .keyed(idx as u64 + 1)
            .spacing(0, 0)
            .row(inner)
            .row(bottom_accent_bar("t_bar", bar_color));

        let tab_card = Card::new(tab.tab_label(), pill_col).style(CardStyle {
            fill: Some(bg),
            border: Some(if active || is_split { k.border } else { bg }),
            border_width: Some(1),
            radius: Some(6),
            padding: Some(0),
            elevation: Some(0),
            ..CardStyle::default()
        });

        tabs = tabs.card(tab_card).width(Width::Content);
    }

    tabs = tabs
        .label(Label::themed("tab_fill", ""))
        .width(Width::flex(1));

    let mut right = Row::new("tab_actions").align(Align::Center).spacing(0, 5);
    if app.document.has_rom() && vw >= 720 {
        let split_on = app.split_tab.is_some();
        right = right
            .button(
                Button::themed("split_toggle", if split_on { "Unsplit" } else { "Split" })
                    .icon_source(icons::columns(12))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Compact)
                    .text_style(sans(11, if split_on { k.accent } else { k.secondary }))
                    .style(ButtonStyle {
                        fill: Some(if split_on { k.accent_tint } else { k.surface }),
                        foreground: Some(if split_on { k.accent } else { k.secondary }),
                        hover_fill: Some(k.elevated),
                        hover_foreground: Some(k.ink),
                        border: Some(if split_on {
                            k.accent_border
                        } else {
                            k.border.opacity(185)
                        }),
                        border_width: Some(1),
                        radius: Some(6),
                        padding: Some((8, 4)),
                        ..ButtonStyle::default()
                    }),
            )
            .width(Width::Content);
    }
    right = right
        .button(
            Button::themed("cmd_palette", "Ctrl+K")
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Compact)
                .text_style(sans(10, k.muted))
                .style(ButtonStyle {
                    fill: Some(k.elevated),
                    foreground: Some(k.muted),
                    hover_fill: Some(k.border),
                    hover_foreground: Some(k.ink),
                    border: Some(k.border.opacity(185)),
                    border_width: Some(1),
                    radius: Some(6),
                    padding: Some((8, 4)),
                    ..ButtonStyle::default()
                }),
        )
        .width(Width::Content);

    panel(
        "Tab bar",
        chrome_row(
            "tb_col",
            TAB_BAR_HEIGHT,
            vw,
            TAB_INSET,
            tabs.row(right).width(Width::Content),
        ),
        k.surface,
        0,
    )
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
            border: None,
            border_width: Some(0),
            radius: Some(6),
            padding: Some((6, 6)),
            ..ButtonStyle::default()
        })
}

pub(super) fn activity_rail(app: &PilotApp, height: u16, k: KiviTokens) -> Card {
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

    panel(
        "Activity rail",
        Column::nested("rail_root")
            .height(height)
            .spacing(0, 6)
            .justify(Justify::Between)
            .column(top)
            .column(bottom),
        k.surface,
        0,
    )
}

pub(super) fn mobile_bottom_nav(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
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

fn viewbar_mode_btn(
    key: &'static str,
    label: &'static str,
    icon_src: lutara::IconSource,
    active: bool,
    disabled: bool,
    k: KiviTokens,
) -> Button {
    let fg = if active {
        k.accent_fg
    } else if disabled {
        k.muted
    } else {
        k.secondary
    };
    Button::themed(key, label)
        .icon_source(icon_src)
        .variant(if active {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Ghost
        })
        .size(ButtonSize::Compact)
        .disabled(disabled)
        .text_style(if active {
            sans_bold(11, fg)
        } else {
            sans(11, fg)
        })
        .style(ButtonStyle {
            fill: Some(if active { k.accent } else { k.bg }),
            foreground: Some(fg),
            hover_fill: Some(if active { k.accent } else { k.elevated }),
            hover_foreground: Some(if active { k.accent_fg } else { k.ink }),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            border: Some(if active { k.accent } else { k.bg }),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((7, 4)),
            ..ButtonStyle::default()
        })
}

fn viewbar(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let modes: [(
        WorkspaceMode,
        &'static str,
        &'static str,
        lutara::IconSource,
    ); 6] = [
        (
            WorkspaceMode::Table2D,
            "standard",
            "2D Table",
            icons::table_2d(12),
        ),
        (
            WorkspaceMode::Split3D,
            "split_3d",
            "Split 3D",
            icons::columns(12),
        ),
        (
            WorkspaceMode::SplitWave,
            "split_wave",
            "Split Wave",
            icons::activity_wave(12),
        ),
        (
            WorkspaceMode::FullWaveform,
            "full_waveform",
            "Full Waveform",
            icons::activity_wave(12),
        ),
        (
            WorkspaceMode::Full3D,
            "full_3d",
            "Full 3D",
            icons::box_3d(12),
        ),
        (
            WorkspaceMode::MemoryMap,
            "memory_map",
            "Memory Map",
            icons::hard_drive(12),
        ),
    ];
    let mut tray_row = Row::new("workspace_modes")
        .align(Align::Center)
        .spacing(0, 2);
    for (m, key, label, icon_src) in modes {
        let short = if vw < 860 && m == WorkspaceMode::FullWaveform {
            "Wave"
        } else if vw < 860 && m == WorkspaceMode::MemoryMap {
            "MemMap"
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
        let active = app.workspace_mode == m
            && matches!(
                app.active_tab,
                PilotTab::Maps | PilotTab::Waveform | PilotTab::MemoryMap
            );
        tray_row = tray_row
            .button(viewbar_mode_btn(key, short, icon_src, active, disabled, k))
            .width(Width::Content);
    }

    let tray =
        Card::new("View modes", Column::nested("vb_tray_col").row(tray_row)).style(CardStyle {
            fill: Some(k.bg),
            border: Some(k.bg),
            border_width: Some(1),
            radius: Some(5),
            padding: Some(2),
            elevation: Some(0),
            ..CardStyle::default()
        });

    let mut row = Row::new("vb_outer")
        .align(Align::Center)
        .spacing(0, 6)
        .card(tray)
        .width(Width::Content)
        .label(Label::themed("vb_fill", ""))
        .width(Width::flex(1));

    if vw >= 820 {
        row = row
            .button(
                Button::themed("popout", "Pop Out")
                    .icon_source(icons::external_link(12))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Compact)
                    .disabled(true)
                    .text_style(sans(11, k.muted))
                    .style(ButtonStyle {
                        fill: Some(k.elevated),
                        foreground: Some(k.muted),
                        disabled_fill: Some(k.elevated),
                        disabled_foreground: Some(k.muted),
                        border: Some(k.border.opacity(150)),
                        border_width: Some(1),
                        radius: Some(5),
                        padding: Some((8, 4)),
                        ..ButtonStyle::default()
                    }),
            )
            .width(Width::Content);
    }
    row = row
        .button(
            Button::themed("toolkit", "Toolkit")
                .icon_source(icons::calculator(12))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Compact)
                .text_style(sans(11, k.secondary))
                .style(ButtonStyle {
                    fill: Some(k.elevated),
                    foreground: Some(k.accent),
                    hover_fill: Some(k.border),
                    hover_foreground: Some(k.ink),
                    border: Some(k.border.opacity(170)),
                    border_width: Some(1),
                    radius: Some(5),
                    padding: Some((8, 4)),
                    ..ButtonStyle::default()
                }),
        )
        .width(Width::Content);

    panel(
        "Viewbar",
        chrome_row("vb_col", VIEWBAR_HEIGHT, vw, CHROME_INSET, row),
        k.surface,
        0,
    )
}

pub(super) fn center_workspace(app: &PilotApp, width: u16, height: u16, k: KiviTokens) -> Column {
    let show_vb = app.document.has_rom();
    let body_h = if show_vb {
        height.saturating_sub(VIEWBAR_HEIGHT + 1)
    } else {
        height
    };
    let mut col = Column::nested("center_col").height(height).spacing(0, 0);
    if show_vb {
        col = col
            .card(viewbar(app, width, k))
            .separator(Separator::new("sep_viewbar"));
    }

    if let Some(split) = app.split_tab {
        let half_w = width.saturating_sub(1) / 2;
        let left_body = views::content(app, half_w, body_h);
        let right_body = views::split_pane(app, split, half_w, body_h);
        let split_col = Column::nested("split_right")
            .height(body_h)
            .spacing(0, 0)
            .card(panel(
                "Split header",
                chrome_row(
                    "sph_col",
                    36,
                    half_w,
                    10,
                    Row::new("split_header")
                        .align(Align::Center)
                        .spacing(0, 6)
                        .label(
                            Label::themed("sp_t", format!("Split: {}", split.title()))
                                .text_style(sans_bold(11, k.ink)),
                        )
                        .width(Width::flex(1))
                        .button(
                            Button::themed("close_split", "")
                                .accessible_name("Close split pane")
                                .icon_source(icons::x_mark(12))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle {
                                    fill: Some(k.surface),
                                    foreground: Some(k.muted),
                                    hover_fill: Some(k.elevated),
                                    hover_foreground: Some(k.ink),
                                    border: Some(k.surface),
                                    border_width: Some(1),
                                    radius: Some(4),
                                    padding: Some((4, 4)),
                                    ..ButtonStyle::default()
                                }),
                        )
                        .width(Width::Fixed(24)),
                ),
                k.surface,
                0,
            ))
            .separator(Separator::new("sep_split_hdr"))
            .column(right_body);
        col = col.row(
            Row::new("editor_split")
                .height(body_h)
                .align(Align::Stretch)
                .spacing(0, 0)
                .card(panel("Primary pane", left_body, k.bg, 0))
                .width(Width::flex(1))
                .separator(Separator::new("sep_split_pane"))
                .width(Width::Fixed(1))
                .card(panel("Secondary pane", split_col, k.bg, 0))
                .width(Width::flex(1)),
        );
    } else {
        col = col.column(views::content(app, width, body_h));
    }
    col
}

pub(super) fn status_bar(app: &PilotApp, vw: u16, k: KiviTokens) -> Card {
    let dirty = app.session.is_dirty();
    let undo = app.session.undo_status();
    let mode_text = if !app.document.has_rom() {
        "Offline  |  ECU Disconnected"
    } else if dirty {
        "Offline Editing*  |  ECU Disconnected"
    } else if app.document.has_defs() {
        "Offline Editing  |  ECU Disconnected"
    } else {
        "Offline Editing (ROM Only)  |  ECU Disconnected"
    };

    let mut row = Row::new("status_bar")
        .align(Align::Center)
        .spacing(0, 8)
        .button(pill_btn(
            "mode_btn",
            mode_text,
            if dirty { k.warn_tint } else { k.accent_tint },
            if dirty { k.warn } else { k.accent },
            None,
            k,
        ))
        .width(Width::Content);

    if vw >= 780 {
        let info = if app.document.has_rom() {
            format!(
                "CRC32 0x{:08X}  |  {} edited B  |  U:{}/R:{}",
                app.session.shadow_crc32(),
                app.session.changed_byte_count(),
                undo.undo_count,
                undo.redo_count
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
            None,
            k,
        ))
        .width(Width::Content);

    panel(
        "Status bar",
        chrome_row("sb_col", STATUS_HEIGHT, vw, CHROME_INSET, row),
        k.surface,
        0,
    )
}
