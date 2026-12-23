use kivi_defs::MapKind;
use lutara::prelude::*;
use lutara::{
    ButtonStyle, Card, CardStyle, Column, Custom, Icon, Label, Row, TextAlign, TextInput, Width,
};

use crate::app::{DimFilter, PilotApp};
use crate::icons;
use crate::theme::{
    bordered_card, input_surface, mono, panel, sans, sans_bold, segmented_btn, KiviTokens,
    PANEL_TITLE_HEIGHT,
};

fn explorer_icon_btn(
    key: &'static str,
    name: &'static str,
    icon_src: lutara::IconSource,
    disabled: bool,
    k: KiviTokens,
) -> Button {
    Button::themed(key, "")
        .accessible_name(name)
        .icon_source(icon_src)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .style(ButtonStyle {
            fill: Some(if disabled { k.surface } else { k.bg }),
            foreground: Some(k.muted),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            disabled_fill: Some(k.surface),
            disabled_foreground: Some(k.muted),
            border_width: Some(0),
            radius: Some(4),
            padding: Some((4, 4)),
            ..ButtonStyle::default()
        })
        .disabled(disabled)
}

fn banner_action_btn(key: &'static str, label: &'static str, k: KiviTokens) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(10, k.ok))
        .style(ButtonStyle {
            fill: Some(k.ok_tint),
            foreground: Some(k.ok),
            disabled_fill: Some(k.ok_tint),
            disabled_foreground: Some(k.ok),
            border: Some(k.ok.opacity(110)),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((5, 2)),
            ..ButtonStyle::default()
        })
        .disabled(true)
}

fn verified_dot(color: Color) -> Custom {
    Custom::graphic("v_dot", "Verified", 8, 8).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        let side = (r - l).min(b - t).clamp(4, 6);
        let x = l + (r - l - side) / 2;
        let y = t + (b - t - side) / 2;
        ctx.scene.rounded_rect(
            Rect::new(x, y, side, side),
            ctx.clip,
            (side / 2) as u8,
            color,
        );
        Ok(())
    })
}

pub(super) fn explorer(app: &PilotApp, height: u16, k: KiviTokens) -> Card {
    let total_defs = if app.document.has_defs() {
        app.session.defs.len()
    } else {
        0
    };

    let title_bar = Row::new("explorer_title")
        .height(PANEL_TITLE_HEIGHT)
        .align(Align::Center)
        .spacing(0, 6)
        .label(Label::themed("exp_title", "MAP EXPLORER").text_style(sans_bold(11, k.secondary)))
        .width(Width::Content)
        .card(
            Card::new(
                "Count",
                Column::nested("exp_cnt").label(
                    Label::themed("ec", format!("{total_defs}")).text_style(mono(10, k.muted)),
                ),
            )
            .style(CardStyle {
                fill: Some(k.bg),
                border_width: Some(0),
                radius: Some(4),
                padding: Some(3),
                elevation: Some(0),
                ..CardStyle::default()
            }),
        )
        .width(Width::Content)
        .label(Label::themed("exp_sp", ""))
        .width(Width::flex(1))
        .button(explorer_icon_btn(
            "create_map",
            "Create new map (disabled in read-only pilot)",
            icons::plus(13),
            true,
            k,
        ))
        .width(Width::Fixed(24));

    let mut search_row = Row::new("explorer_query")
        .align(Align::Center)
        .spacing(0, 4)
        .text_input(
            TextInput::new("query", "Filter maps", &app.find_map)
                .placeholder("Search maps by name, folder, 0x...")
                .hide_label(true)
                .surface(input_surface(k)),
        )
        .width(Width::flex(1));
    if !app.find_map.is_empty() {
        search_row = search_row
            .button(explorer_icon_btn(
                "clear",
                "Clear search",
                icons::x_mark(12),
                false,
                k,
            ))
            .width(Width::Fixed(22));
    }

    let filter_active = app.category_filter.is_some() || app.dim_filter != DimFilter::All;
    let controls_row = Row::new("explorer_controls")
        .align(Align::Center)
        .spacing(0, 4)
        .button(
            Button::themed("filters", "Filters")
                .icon_source(icons::sliders(12))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Compact)
                .text_style(sans(10, if filter_active { k.accent } else { k.secondary }))
                .style(ButtonStyle {
                    fill: Some(if filter_active { k.accent_tint } else { k.bg }),
                    foreground: Some(if filter_active { k.accent } else { k.secondary }),
                    hover_fill: Some(k.elevated),
                    hover_foreground: Some(k.ink),
                    border_width: Some(0),
                    radius: Some(4),
                    padding: Some((7, 4)),
                    ..ButtonStyle::default()
                }),
        )
        .width(Width::Content)
        .button(
            Button::themed(
                "mode_toggle",
                if app.explorer_advanced {
                    "Adv"
                } else {
                    "Simple"
                },
            )
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Compact)
            .text_style(sans(
                10,
                if app.explorer_advanced {
                    k.accent
                } else {
                    k.secondary
                },
            ))
            .style(ButtonStyle {
                fill: Some(if app.explorer_advanced {
                    k.accent_tint
                } else {
                    k.bg
                }),
                foreground: Some(if app.explorer_advanced {
                    k.accent
                } else {
                    k.secondary
                }),
                hover_fill: Some(k.elevated),
                hover_foreground: Some(k.ink),
                border_width: Some(0),
                radius: Some(4),
                padding: Some((7, 4)),
                ..ButtonStyle::default()
            }),
        )
        .width(Width::Content)
        .label(Label::themed("ec_sp", ""))
        .width(Width::flex(1))
        .button(explorer_icon_btn(
            "expand_all",
            "Expand all folders",
            icons::chevrons_up_down(12),
            false,
            k,
        ))
        .width(Width::Fixed(22))
        .button(explorer_icon_btn(
            "collapse_all",
            "Collapse all folders",
            icons::chevrons_down_up(12),
            false,
            k,
        ))
        .width(Width::Fixed(22));

    let mut body = Column::nested("exp_body")
        .spacing(6, 5)
        .row(search_row)
        .row(controls_row);

    // Match Tauri MapTreeSidebar: keep shape pills hidden in Simple mode.
    if app.explorer_advanced {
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
        body = body.row(dims);
    }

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
            k.border_subtle,
            8,
            6,
        ));
    } else {
        let ver_text = if let Some(ref rep) = app.session.xdf_report {
            format!(
                "Valid {}/{} ({} RO)",
                rep.valid_count, rep.total_parsed, rep.rejected_count
            )
        } else {
            format!("Verified ({total_defs}/{total_defs})")
        };
        body = body.card(bordered_card(
            "Verified",
            Column::nested("exp_vw")
                .spacing(0, 4)
                .row(
                    Row::new("exp_ver")
                        .align(Align::Center)
                        .spacing(0, 4)
                        .icon(
                            Icon::from_source("ev_i", "Verified", icons::shield_check(13))
                                .color(k.ok),
                        )
                        .width(Width::Fixed(14))
                        .label(Label::themed("ev_t", ver_text).text_style(sans_bold(10, k.ok)))
                        .width(Width::flex(1)),
                )
                .row(
                    Row::new("exp_ver_btns")
                        .align(Align::Center)
                        .spacing(0, 4)
                        .label(Label::themed("ev_sp", ""))
                        .width(Width::flex(1))
                        .button(banner_action_btn("reverify_ro", "Re-verify", k))
                        .width(Width::Content)
                        .button(banner_action_btn("unload_ro", "Unload", k))
                        .width(Width::Content),
                ),
            k.ok_tint,
            k.ok.opacity(72),
            6,
            6,
        ));

        let cats = app.unique_categories();
        let cat_filter = app
            .category_filter
            .and_then(|i| cats.get(i))
            .map(|(_, name, _)| name.as_str());
        let rows = app.session.def_index.build_visible_rows_ref(
            &app.session.defs,
            &app.find_map,
            cat_filter,
            app.dim_filter,
            &app.collapsed_categories,
        );
        let total_rows = rows.len();
        let header_h = if app.explorer_advanced {
            196u16
        } else {
            166u16
        };
        let list_h = height.saturating_sub(header_h).max(120);
        let selected_key = Some(app.selected_map as u64 + 1);
        let mut tree = Column::nested("exp_tree").spacing(2, 2);

        if total_rows == 0 {
            tree = tree.label(
                Label::themed("exp_none", "No maps match current search or filter.")
                    .text_style(sans(10, k.muted)),
            );
        } else {
            let list = lutara::List::new(
                "exp_list",
                "Map Explorer",
                list_h,
                total_rows,
                crate::app::EXPLORER_ROW_HEIGHT,
                app.explorer_scroll_px,
            )
            .selected(selected_key)
            .items(|i| {
                let row = &rows[i];
                match row {
                    crate::search_index::ExplorerRow::Group {
                        category,
                        count,
                        collapsed,
                    } => {
                        let cat_idx = cats.iter().position(|(_, n, _)| n == category).unwrap_or(0);
                        let gkey = 0x8000_0000_0000_0000u64 | (cat_idx as u64 + 1);
                        let folder_icon = if *collapsed {
                            icons::folder(14)
                        } else {
                            icons::folder_open(14)
                        };
                        let folder_color = if *collapsed { k.warn } else { k.accent };
                        let chev_icon = if *collapsed {
                            icons::chevron_right(12)
                        } else {
                            icons::chevron_down(12)
                        };
                        Column::nested("exp_item").keyed(gkey).spacing(0, 0).row(
                            Row::new("explorer_group")
                                .keyed(cat_idx as u64 + 1)
                                .align(Align::Center)
                                .spacing(0, 4)
                                .icon(Icon::from_source("cg_c", "", chev_icon).color(k.muted))
                                .width(Width::Fixed(12))
                                .icon(
                                    Icon::from_source("cg_f", "", folder_icon).color(folder_color),
                                )
                                .width(Width::Fixed(15))
                                .button(
                                    Button::themed("cat_toggle", category.clone())
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Compact)
                                        .align(TextAlign::Start)
                                        .text_style(sans_bold(11, k.ink))
                                        .style(ButtonStyle {
                                            fill: Some(k.surface),
                                            foreground: Some(k.ink),
                                            hover_fill: Some(k.elevated),
                                            hover_foreground: Some(k.ink),
                                            border_width: Some(0),
                                            radius: Some(4),
                                            padding: Some((2, 3)),
                                            ..ButtonStyle::default()
                                        }),
                                )
                                .width(Width::flex(1))
                                .label(
                                    Label::themed("cg_n", format!("{count}"))
                                        .text_style(mono(10, k.muted)),
                                )
                                .width(Width::Content)
                                .label(Label::themed("cg_pad_r", ""))
                                .width(Width::Fixed(8)),
                        )
                    }
                    crate::search_index::ExplorerRow::Map(def_idx) => {
                        let def_idx = *def_idx;
                        let def = &app.session.defs[def_idx];
                        let selected = app.selected_map == def_idx;
                        let dirty_cells = app.session.map_changed_cell_count(def_idx);
                        let is_scalar =
                            def.kind == MapKind::Flag || (def.rows == 1 && def.cols == 1);
                        let dims_label = if dirty_cells > 0 {
                            format!("*{dirty_cells} {}x{}", def.rows, def.cols)
                        } else {
                            format!("{}x{}", def.rows, def.cols)
                        };
                        let row_bg = if selected { k.accent_tint } else { k.surface };
                        let row_fg = if selected { k.accent } else { k.secondary };

                        let mut entry = Row::new("map_entries")
                            .keyed(def_idx as u64 + 1)
                            .align(Align::Center)
                            .spacing(0, 3)
                            .label(Label::themed("me_ind", ""))
                            .width(Width::Fixed(10));

                        if dirty_cells > 0 {
                            entry = entry.custom(verified_dot(k.warn)).width(Width::Fixed(8));
                        } else if !is_scalar {
                            entry = entry.custom(verified_dot(k.ok)).width(Width::Fixed(8));
                        } else {
                            entry = entry
                                .label(Label::themed("me_ds", ""))
                                .width(Width::Fixed(8));
                        }

                        if def.read_only {
                            entry = entry
                                .icon(
                                    Icon::from_source("me_lk", "Read-only", icons::lock(11))
                                        .color(k.warn),
                                )
                                .width(Width::Fixed(12));
                        } else {
                            entry = entry
                                .label(Label::themed("me_rw", ""))
                                .width(Width::Fixed(4));
                        }
                        entry =
                            entry
                                .button(
                                    Button::themed("map", def.name.clone())
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Compact)
                                        .align(TextAlign::Start)
                                        .text_style(if selected {
                                            sans_bold(11, k.accent)
                                        } else {
                                            sans(11, k.secondary)
                                        })
                                        .style(ButtonStyle {
                                            fill: Some(row_bg),
                                            foreground: Some(row_fg),
                                            hover_fill: Some(if selected {
                                                k.accent_tint
                                            } else {
                                                k.elevated
                                            }),
                                            hover_foreground: Some(if selected {
                                                k.accent
                                            } else {
                                                k.ink
                                            }),
                                            border_width: Some(0),
                                            radius: Some(4),
                                            padding: Some((4, 3)),
                                            ..ButtonStyle::default()
                                        }),
                                )
                                .width(Width::flex(1))
                                .label(Label::themed("me_dim", dims_label).text_style(mono(
                                    10,
                                    if selected { k.accent } else { k.muted },
                                )))
                                .width(Width::Content)
                                .label(Label::themed("me_pad_r", ""))
                                .width(Width::Fixed(8));

                        Column::nested("exp_item")
                            .keyed(def_idx as u64 + 1)
                            .spacing(0, 0)
                            .row(entry)
                    }
                }
            });
            tree = tree.scroll_area(list);
        }
        body = body.column(tree);
    }

    panel(
        "Map Explorer",
        Column::nested("exp_root")
            .spacing(0, 0)
            .row(title_bar)
            .column(body),
        k.surface,
        8,
    )
}
