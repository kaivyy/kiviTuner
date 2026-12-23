use lutara::{Align, Column, Custom, Justify, Label, Role, Row, Separator, Stack, Width};

use crate::app::{PilotApp, RightDock};
use crate::modals;
use crate::panels;
use crate::theme::{
    MENU_HEIGHT, MOBILE_NAV_HEIGHT, RAIL_WIDTH, ROM_STRIP_HEIGHT, STATUS_HEIGHT, TAB_BAR_HEIGHT,
    WORKBENCH_GAP,
};

mod chrome;
mod explorer;
mod menus;
mod rom_strip;
pub(crate) mod window_controls;

#[cfg(test)]
pub(crate) fn menu_anchor_for_test(
    group: crate::app::MenuGroup,
    vw: u16,
    explorer_w: u16,
    rail_w: u16,
    controls_style: crate::app::WindowControlsStyle,
) -> (u16, u16, u16) {
    menus::menu_anchor(group, vw, explorer_w, rail_w, controls_style)
}

pub(super) fn chrome_row(
    scope: &'static str,
    height: u16,
    width: u16,
    inset: u16,
    row: Row,
) -> Column {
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

    // Unified Tauri top chrome (menu_bar + rom_strip + tab_bar share k.surface with zero inner dividers).
    // 2 hairline 1px separators on desktop (below tab_bar, above status_bar), 3 on compact.
    let sep_count = if compact { 3u16 } else { 2u16 };
    let mut content_h = vh
        .saturating_sub(MENU_HEIGHT)
        .saturating_sub(ROM_STRIP_HEIGHT)
        .saturating_sub(TAB_BAR_HEIGHT)
        .saturating_sub(STATUS_HEIGHT)
        .saturating_sub(sep_count);
    if compact {
        content_h = content_h.saturating_sub(MOBILE_NAV_HEIGHT);
    }

    let explorer_w = if !compact && app.explorer_open {
        app.explorer_width.clamp(200, 420)
    } else {
        0
    };
    let right_w = if !compact && app.right_dock != RightDock::None {
        app.inspector_width.clamp(240, 420)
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
        .spacing(0, 0);

    if !compact {
        workbench_row = workbench_row
            .card(chrome::activity_rail(app, content_h, k))
            .width(Width::Fixed(rail_w))
            .separator(Separator::new("sep_rail"))
            .width(Width::Fixed(1));
    }
    if explorer_w > 0 {
        workbench_row = workbench_row
            .card(explorer::explorer(app, content_h, k))
            .width(Width::Fixed(explorer_w))
            .separator(Separator::new("sep_exp"))
            .width(Width::Fixed(1));
    }
    workbench_row = workbench_row
        .column(chrome::center_workspace(app, center_w, content_h, k))
        .width(Width::flex(1));

    if right_w > 0 {
        let dock = match app.right_dock {
            RightDock::Inspector => panels::inspector(app, content_h),
            RightDock::Scanner => panels::scanner(app, content_h),
            RightDock::None => panels::empty_dock_note("Dock", "", k),
        };
        workbench_row = workbench_row
            .separator(Separator::new("sep_dock"))
            .width(Width::Fixed(1))
            .card(dock)
            .width(Width::Fixed(right_w));
    }

    let mut base = Column::nested("kivituner_shell")
        .height(vh)
        .spacing(0, 0)
        .card(chrome::menu_bar(app, vw, k))
        .card(rom_strip::rom_strip(app, vw, k))
        .card(chrome::tab_bar(app, vw, k))
        .separator(Separator::new("sep_tab"))
        .row(workbench_row);

    if compact {
        base = base
            .separator(Separator::new("sep_mobile"))
            .card(chrome::mobile_bottom_nav(app, vw, k));
    }
    base = base
        .separator(Separator::new("sep_status"))
        .card(chrome::status_bar(app, vw, k));

    let mut root = Stack::new("app_stack").column(base);

    if app.open_menu.is_some() || app.active_modal.is_some() {
        // Dim ONLY for floating modals; menu flyouts use a transparent click-catcher
        // so the menubar stays sharp with zero dark stripe.
        let show_dim = app.active_modal.is_some();
        let scrim_col = k.scrim;
        let scrim = Custom::new("scrim", "Dismiss overlay")
            .role(Role::Button)
            .size(vw, vh)
            .focusable(false)
            .actionable(true)
            .paint(move |ctx| {
                if show_dim {
                    ctx.scene.rect(ctx.bounds, ctx.clip, scrim_col);
                }
                Ok(())
            });
        root = root.column(
            Column::nested("scrim")
                .height(vh)
                .spacing(0, 0)
                .custom(scrim),
        );
    }

    if let Some(group) = app.open_menu {
        let (mx, my, mw) = menus::menu_anchor(group, vw, explorer_w, rail_w, app.controls_style);
        let flyout = menus::build_flyout(app, group, k);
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
        let (mw, mh) = if app.modal_maximized {
            (
                vw.saturating_sub(16).max(320),
                vh.saturating_sub(16).max(240),
            )
        } else {
            modals::modal_dimensions(kind, vw, vh)
        };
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
