use lutara::prelude::*;
use lutara::{
    ButtonStyle, Card, CardStyle, Column, Custom, Icon, Justify, Label, Row, Separator, Stack,
    TextAlign, Width,
};

use crate::app::{PilotApp, WorkspaceMode};
use crate::icons;
use crate::theme::{badge_chip, sans, sans_bold, KiviTokens};

mod math;
pub mod nonplanar;
mod render;

pub use math::{
    extract_3d_grid, pick_closest_cell, CameraPreset, Surface3DPopover, Surface3DState,
    SurfaceRenderMode,
};

fn hud_icon_btn(
    key: &'static str,
    label: &'static str,
    icon_src: lutara::IconSource,
    active: bool,
    disabled: bool,
    k: KiviTokens,
) -> Button {
    Button::themed(key, "")
        .accessible_name(label)
        .icon_source(icon_src)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .disabled(disabled)
        .style(ButtonStyle {
            fill: Some(if active { k.accent } else { k.surface }),
            foreground: Some(if active {
                k.accent_fg
            } else if disabled {
                k.muted
            } else {
                k.secondary
            }),
            hover_fill: Some(if active { k.accent } else { k.elevated }),
            hover_foreground: Some(if active { k.accent_fg } else { k.ink }),
            disabled_fill: Some(k.surface),
            disabled_foreground: Some(k.muted),
            border: Some(if active {
                k.accent
            } else {
                k.border.opacity(185)
            }),
            border_width: Some(1),
            radius: Some(6),
            padding: Some((6, 6)),
            ..ButtonStyle::default()
        })
}

fn capsule_icon_btn(
    key: &'static str,
    label: &'static str,
    icon_src: lutara::IconSource,
    k: KiviTokens,
) -> Button {
    Button::themed(key, "")
        .accessible_name(label)
        .icon_source(icon_src)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .style(ButtonStyle {
            fill: Some(k.surface),
            foreground: Some(k.secondary),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            border: Some(k.surface),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((6, 6)),
            ..ButtonStyle::default()
        })
}

fn pop_item(
    key: &'static str,
    label: &'static str,
    badge: &'static str,
    active: bool,
    k: KiviTokens,
) -> Button {
    let text = if badge.is_empty() {
        label.to_owned()
    } else {
        format!("{label}   [{badge}]")
    };
    Button::themed(key, text)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .align(TextAlign::Start)
        .text_style(if active {
            sans_bold(11, k.accent)
        } else {
            sans(11, k.secondary)
        })
        .style(ButtonStyle {
            fill: Some(if active { k.accent_tint } else { k.surface }),
            foreground: Some(if active { k.accent } else { k.secondary }),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            border: Some(if active { k.accent_tint } else { k.surface }),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((8, 5)),
            ..ButtonStyle::default()
        })
}

fn pop_chip(key: &'static str, label: &'static str, active: bool, k: KiviTokens) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(if active {
            sans_bold(10, k.accent)
        } else {
            sans(10, k.secondary)
        })
        .style(ButtonStyle {
            fill: Some(if active { k.accent_tint } else { k.bg }),
            foreground: Some(if active { k.accent } else { k.secondary }),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            border: Some(if active { k.accent_tint } else { k.bg }),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((6, 4)),
            ..ButtonStyle::default()
        })
}

fn camera_popover(cam: &Surface3DState, k: KiviTokens) -> Card {
    let body = Column::nested("surface_cam_pop")
        .spacing(0, 2)
        .label(Label::themed("cp_h", "CAMERA ANGLE").text_style(sans_bold(9, k.muted)))
        .separator(Separator::new("cp_s1"))
        .button(pop_item(
            "iso",
            "Isometric",
            "Iso",
            cam.preset == Some(CameraPreset::Iso),
            k,
        ))
        .button(pop_item(
            "top",
            "Top Plan",
            "Top",
            cam.preset == Some(CameraPreset::Top),
            k,
        ))
        .button(pop_item(
            "front",
            "Front Profile",
            "X",
            cam.preset == Some(CameraPreset::Front),
            k,
        ))
        .button(pop_item(
            "side",
            "Side Profile",
            "Y",
            cam.preset == Some(CameraPreset::Side),
            k,
        ))
        .separator(Separator::new("cp_s2"))
        .button(pop_item("reset", "Reset View", "", false, k));

    Card::new("Camera Angle", body).style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(8),
        padding: Some(6),
        elevation: Some(10),
        ..CardStyle::default()
    })
}

fn options_popover(cam: &Surface3DState, app: &PilotApp, k: KiviTokens) -> Card {
    let mode_row = Row::new("op_modes")
        .spacing(0, 3)
        .button(pop_chip(
            "mode_shaded",
            "Mesh",
            cam.render_mode == SurfaceRenderMode::Shaded,
            k,
        ))
        .width(Width::flex(1))
        .button(pop_chip(
            "mode_smooth",
            "Solid",
            cam.render_mode == SurfaceRenderMode::Smooth,
            k,
        ))
        .width(Width::flex(1))
        .button(pop_chip(
            "mode_wire",
            "Wire",
            cam.render_mode == SurfaceRenderMode::Wireframe,
            k,
        ))
        .width(Width::flex(1));

    let ov_row = Row::new("op_ov")
        .spacing(0, 3)
        .button(pop_chip("toggle_cage", "Cage", cam.show_cage, k))
        .width(Width::flex(1))
        .button(pop_chip("toggle_ghost", "Ghost", cam.show_ghost, k))
        .width(Width::flex(1))
        .button(pop_chip("toggle_scale", "Scale", cam.show_color_scale, k))
        .width(Width::flex(1));

    let pal_r1 = Row::new("op_pal1")
        .spacing(0, 3)
        .button(pop_chip(
            "pal_classic",
            "Classic",
            app.palette == crate::theme::HeatmapPalette::Classic,
            k,
        ))
        .width(Width::flex(1))
        .button(pop_chip(
            "pal_thermal",
            "Thermal",
            app.palette == crate::theme::HeatmapPalette::Thermal,
            k,
        ))
        .width(Width::flex(1));

    let pal_r2 = Row::new("op_pal2")
        .spacing(0, 3)
        .button(pop_chip(
            "pal_spectrum",
            "Spectrum",
            app.palette == crate::theme::HeatmapPalette::Spectrum,
            k,
        ))
        .width(Width::flex(1))
        .button(pop_chip(
            "pal_mono",
            "Mono",
            app.palette == crate::theme::HeatmapPalette::Monochrome,
            k,
        ))
        .width(Width::flex(1));

    let z_row = Row::new("op_z")
        .align(Align::Center)
        .spacing(0, 4)
        .label(Label::themed("op_zl", "Z-SCALE").text_style(sans_bold(9, k.muted)))
        .width(Width::Content)
        .label(Label::themed("op_zsp", ""))
        .width(Width::flex(1))
        .button(pop_chip("z_dec", "-", false, k))
        .width(Width::Fixed(24))
        .label(
            Label::themed("op_zv", format!("{:.1}x", cam.elevation_mult))
                .text_style(sans_bold(10, k.accent)),
        )
        .width(Width::Fixed(34))
        .button(pop_chip("z_inc", "+", false, k))
        .width(Width::Fixed(24));

    let body = Column::nested("surface_opt_pop")
        .spacing(0, 5)
        .label(Label::themed("op_h", "3D SURFACE OPTIONS").text_style(sans_bold(9, k.muted)))
        .separator(Separator::new("op_s1"))
        .label(Label::themed("op_m_l", "SURFACE MODE").text_style(sans_bold(9, k.muted)))
        .row(mode_row)
        .label(Label::themed("op_o_l", "OVERLAYS").text_style(sans_bold(9, k.muted)))
        .row(ov_row)
        .label(Label::themed("op_p_l", "COLOR PALETTE").text_style(sans_bold(9, k.muted)))
        .row(pal_r1)
        .row(pal_r2)
        .separator(Separator::new("op_s2"))
        .row(z_row);

    Card::new("3D Surface Options", body).style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(8),
        padding: Some(8),
        elevation: Some(10),
        ..CardStyle::default()
    })
}

pub fn view(app: &PilotApp, width: u16, height: u16) -> Column {
    let k = app.tokens();
    let def = &app.session.defs[app.selected_map];
    let cam = app.surface_3d.clone();
    let palette = app.palette;
    let grid = extract_3d_grid(&app.session, app.selected_map, app.matrix_compare);

    let title_suffix = if app.workspace_mode == WorkspaceMode::Full3D {
        " (3D Full)"
    } else {
        " (3D)"
    };
    let mut header_row = Row::new("s3d_hdr")
        .height(36)
        .align(Align::Center)
        .spacing(0, 6)
        .label(Label::themed("s3d_hl", ""))
        .width(Width::Fixed(8))
        .icon(Icon::from_source("s3d_ico", "", icons::box_3d(14)).color(k.accent))
        .width(Width::Fixed(16))
        .label(
            Label::themed("s3d_title", format!("{}{title_suffix}", def.name))
                .text_style(sans_bold(12, k.ink)),
        )
        .width(Width::Content)
        .card(badge_chip(
            "s3d_dims",
            &format!("{}x{}", grid.orig_rows, grid.orig_cols),
            k.elevated,
            k.muted,
        ))
        .width(Width::Content);
    if grid.is_1d_ribbon {
        header_row = header_row
            .card(badge_chip("s3d_rib", "1D Ribbon", k.accent_tint, k.accent))
            .width(Width::Content);
    }
    header_row = header_row
        .label(Label::themed("s3d_hsp", ""))
        .width(Width::flex(1))
        .label(Label::themed("s3d_hr", ""))
        .width(Width::Fixed(8));

    let inner_w = width.saturating_sub(2).max(160);
    let plot_h = height.saturating_sub(39).max(160);

    let canvas_widget = Custom::graphic(
        "surface_3d",
        format!("3D Surface Mesh for {}", def.name),
        inner_w,
        plot_h,
    )
    .paint(move |ctx| render::paint_surface(ctx, &grid, &cam, palette, k));

    let top_hud = Row::new("surface_hud")
        .align(Align::Center)
        .spacing(0, 4)
        .label(Label::themed("s3d_tsp", ""))
        .width(Width::flex(1))
        .button(hud_icon_btn(
            "pan_mode",
            "Pan view mode",
            icons::hand(14),
            app.surface_3d.pan_mode,
            false,
            k,
        ))
        .width(Width::Fixed(28))
        .button(hud_icon_btn(
            "z_drag",
            "Drag Z vertex (disabled in read-only pilot)",
            icons::move_vertical(14),
            false,
            true,
            k,
        ))
        .width(Width::Fixed(28))
        .button(hud_icon_btn(
            "cam_menu",
            "3D camera view",
            icons::compass(14),
            app.surface_3d.popover == Some(Surface3DPopover::Camera),
            false,
            k,
        ))
        .width(Width::Fixed(28))
        .button(hud_icon_btn(
            "opt_menu",
            "3D display options",
            icons::layers(14),
            app.surface_3d.popover == Some(Surface3DPopover::Layers),
            false,
            k,
        ))
        .width(Width::Fixed(28));

    let zoom_capsule = Card::new(
        "Zoom controls",
        Column::nested("surface_zoom")
            .spacing(0, 0)
            .button(capsule_icon_btn(
                "zoom_in",
                "Zoom in",
                icons::zoom_in(14),
                k,
            ))
            .separator(Separator::new("sz_s1"))
            .button(capsule_icon_btn(
                "zoom_out",
                "Zoom out",
                icons::zoom_out(14),
                k,
            ))
            .separator(Separator::new("sz_s2"))
            .button(capsule_icon_btn(
                "reset",
                "Reset camera and zoom",
                icons::rotate_ccw(14),
                k,
            )),
    )
    .style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(8),
        padding: Some(1),
        elevation: Some(6),
        ..CardStyle::default()
    });

    let bottom_hud = Row::new("s3d_bot_hud")
        .align(Align::End)
        .label(Label::themed("s3d_bsp", ""))
        .width(Width::flex(1))
        .card(zoom_capsule)
        .width(Width::Fixed(30));

    let mut hud_col = Column::nested("s3d_hud_layer")
        .height(plot_h)
        .justify(Justify::Between)
        .spacing(8, 0)
        .row(top_hud);

    if let Some(pop) = app.surface_3d.popover {
        let (pop_card, pop_w) = match pop {
            Surface3DPopover::Camera => (camera_popover(&app.surface_3d, k), 188u16),
            Surface3DPopover::Layers => (options_popover(&app.surface_3d, app, k), 226u16),
        };
        let pop_row = Row::new("s3d_pop_row")
            .label(Label::themed("s3d_psp", ""))
            .width(Width::flex(1))
            .card(pop_card)
            .width(Width::Fixed(pop_w.min(inner_w.saturating_sub(16))));
        hud_col = hud_col.row(pop_row);
    }

    hud_col = hud_col.row(bottom_hud);

    let stack = Stack::new("s3d_stack")
        .column(
            Column::nested("s3d_canvas_wrap")
                .height(plot_h)
                .spacing(0, 0)
                .custom(canvas_widget),
        )
        .column(hud_col);

    let framed = Card::new(
        "3D Surface Mesh",
        Column::nested("s3d_card_col")
            .spacing(0, 0)
            .row(header_row)
            .separator(Separator::new("s3d_sep_hdr"))
            .stack(stack),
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

    Column::nested("surface_3d_view").spacing(0, 0).card(framed)
}
