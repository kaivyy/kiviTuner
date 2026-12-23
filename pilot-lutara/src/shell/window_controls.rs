use lutara::prelude::*;
use lutara::{ButtonStyle, Custom, Role, Row, Width};

use crate::app::{PilotApp, WindowControlsStyle};
use crate::icons;
use crate::theme::KiviTokens;

pub(crate) const LEFT_CONTROLS_WIDTH: u16 = 62;
pub(crate) const RIGHT_CONTROLS_WIDTH: u16 = 88;

fn draw_glyph_cross(scene: &mut Scene, clip: Rect, cx: i32, cy: i32, color: Color) {
    for d in -2..=2 {
        scene.rect(Rect::new(cx + d, cy + d, 2, 2), clip, color);
        scene.rect(Rect::new(cx + d, cy - d, 2, 2), clip, color);
    }
}

fn draw_traffic_light(
    key: &'static str,
    label: &'static str,
    active_fill: Color,
    glyph_color: Color,
    focused: bool,
    maximized: bool,
    unfocused_fill: Color,
) -> Custom {
    Custom::new(key, label)
        .role(Role::Button)
        .size(20, 22)
        .focusable(true)
        .actionable(true)
        .paint(move |ctx| {
            let [l, t, r, b] = ctx.bounds.edges();
            let cx = (l + r) / 2;
            let cy = (t + b) / 2;
            let hovered = ctx.state.hovered || ctx.state.pressed || ctx.state.focused;
            let fill = if focused || hovered {
                active_fill
            } else {
                unfocused_fill
            };
            let dot = Rect::new(cx - 6, cy - 6, 13, 13);
            ctx.scene.rounded_rect(dot, ctx.clip, 7, fill);
            if hovered {
                match key {
                    "close" => draw_glyph_cross(ctx.scene, ctx.clip, cx, cy, glyph_color),
                    "minimize" => {
                        ctx.scene
                            .rect(Rect::new(cx - 3, cy, 7, 2), ctx.clip, glyph_color);
                    }
                    _ if maximized => {
                        ctx.scene
                            .rect(Rect::new(cx - 3, cy - 3, 2, 2), ctx.clip, glyph_color);
                        ctx.scene
                            .rect(Rect::new(cx + 1, cy + 1, 2, 2), ctx.clip, glyph_color);
                    }
                    _ => {
                        ctx.scene
                            .rect(Rect::new(cx - 3, cy, 7, 2), ctx.clip, glyph_color);
                        ctx.scene
                            .rect(Rect::new(cx, cy - 3, 2, 7), ctx.clip, glyph_color);
                    }
                }
            }
            Ok(())
        })
}

fn win_icon_btn(
    key: &'static str,
    label: &'static str,
    icon: lutara::IconSource,
    fg: Color,
    hover_fg: Color,
    k: KiviTokens,
) -> Button {
    Button::themed(key, "")
        .accessible_name(label)
        .icon_source(icon)
        .style(ButtonStyle {
            fill: Some(k.surface),
            hover_fill: Some(k.surface),
            pressed_fill: Some(k.elevated),
            foreground: Some(fg),
            hover_foreground: Some(hover_fg),
            border_width: Some(0),
            radius: Some(4),
            padding: Some((6, 4)),
            shadow: Some(0),
            ..ButtonStyle::default()
        })
}

pub(crate) fn window_controls_row(
    scope: &'static str,
    style: WindowControlsStyle,
    state: crate::app::WindowChromeState,
    k: KiviTokens,
) -> Row {
    let focused = state.focused;
    let maximized = state.maximized;
    match style {
        WindowControlsStyle::LeftTrafficLights => {
            let dim = if k.dark {
                Color::rgb(78, 88, 104)
            } else {
                Color::rgb(176, 184, 196)
            };
            Row::new(scope)
                .align(Align::Center)
                .spacing(0, 1)
                .custom(draw_traffic_light(
                    "close",
                    "Close window",
                    Color::rgb(0xFF, 0x5F, 0x57),
                    Color::rgb(0x4C, 0x00, 0x02),
                    focused,
                    maximized,
                    dim,
                ))
                .width(Width::Fixed(20))
                .custom(draw_traffic_light(
                    "minimize",
                    "Minimize window",
                    Color::rgb(0xFE, 0xBC, 0x2E),
                    Color::rgb(0x5C, 0x3B, 0x00),
                    focused,
                    maximized,
                    dim,
                ))
                .width(Width::Fixed(20))
                .custom(draw_traffic_light(
                    "maximize",
                    if maximized {
                        "Restore window"
                    } else {
                        "Maximize window"
                    },
                    Color::rgb(0x28, 0xC8, 0x40),
                    Color::rgb(0x00, 0x4D, 0x0F),
                    focused,
                    maximized,
                    dim,
                ))
                .width(Width::Fixed(20))
        }
        WindowControlsStyle::RightWindowsIcons => {
            let fg = if focused { k.secondary } else { k.muted };
            let max_icon = if maximized {
                icons::win_restore(12)
            } else {
                icons::win_maximize(12)
            };
            Row::new(scope)
                .align(Align::Center)
                .spacing(0, 2)
                .button(win_icon_btn(
                    "minimize",
                    "Minimize window",
                    icons::win_minimize(12),
                    fg,
                    k.ink,
                    k,
                ))
                .width(Width::Fixed(28))
                .button(win_icon_btn(
                    "maximize",
                    if maximized {
                        "Restore window"
                    } else {
                        "Maximize window"
                    },
                    max_icon,
                    fg,
                    k.ink,
                    k,
                ))
                .width(Width::Fixed(28))
                .button(win_icon_btn(
                    "close",
                    "Close window",
                    icons::x_mark(12),
                    fg,
                    k.danger,
                    k,
                ))
                .width(Width::Fixed(28))
        }
    }
}

pub(super) fn window_controls(app: &PilotApp, k: KiviTokens) -> Row {
    window_controls_row("win_controls", app.controls_style, app.window_state, k)
}
