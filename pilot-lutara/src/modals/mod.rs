use lutara::Card;

use crate::app::{ModalKind, PilotApp, WindowChromeState};

mod about;
mod autotune;
mod bindiff;
mod catalogue;
mod chrome;
mod file_dialog;
mod flash;
mod guide;
mod map_props;
mod multi_rom;
mod palette;
mod preferences;
mod shortcuts;
mod telemetry;
mod telemetry_canvas;
mod toolkit;
mod updater;
mod workbench;

use chrome::ModalWindowCtx;

pub fn modal_dimensions(kind: ModalKind, vw: u16, vh: u16) -> (u16, u16) {
    let [tw, th] = kind.default_window_size();
    (
        (tw as u16).min(vw.saturating_sub(28)).max(320),
        (th as u16).min(vh.saturating_sub(28)).max(240),
    )
}

pub fn render_modal(app: &PilotApp, kind: ModalKind, width: u16, height: u16) -> Card {
    render_modal_with_ctx(app, kind, width, height, ModalWindowCtx::in_app(app, kind))
}

pub fn render_standalone_modal(
    app: &PilotApp,
    kind: ModalKind,
    width: u16,
    height: u16,
    window_state: WindowChromeState,
) -> Card {
    render_modal_with_ctx(
        app,
        kind,
        width,
        height,
        ModalWindowCtx {
            controls_style: app.controls_style,
            window_state,
            standalone: true,
            can_popout: false,
        },
    )
}

fn render_modal_with_ctx(
    app: &PilotApp,
    kind: ModalKind,
    width: u16,
    height: u16,
    ctx: ModalWindowCtx,
) -> Card {
    let k = app.tokens();
    match kind {
        ModalKind::CommandPalette => palette::command_palette(app, ctx, k),
        ModalKind::Toolkit => toolkit::toolkit_modal(app, ctx, k),
        ModalKind::BinDiff => bindiff::bin_diff(app, ctx, k),
        ModalKind::Workbench => workbench::workbench_modal(app, ctx, k),
        ModalKind::Telemetry => telemetry::telemetry_modal(app, ctx, width, height, k),
        ModalKind::Autotune => autotune::autotune_modal(app, ctx, k),
        ModalKind::Flash => flash::flash_modal(app, ctx, k),
        ModalKind::Catalogue => catalogue::catalogue_modal(app, ctx, k),
        ModalKind::MapProperties => map_props::map_properties(app, ctx, k),
        ModalKind::MultiRomCompare => multi_rom::multi_rom_compare(app, ctx, k),
        ModalKind::Shortcuts => shortcuts::shortcuts_modal(app, ctx, k),
        ModalKind::HowToUse => guide::how_to_use(app, ctx, k),
        ModalKind::About => about::about_modal(app, ctx, k),
        ModalKind::Updater => updater::updater_modal(app, ctx, k),
        ModalKind::SmartOpen => file_dialog::smart_open_modal(app, ctx, k),
        ModalKind::ExportChecksum => file_dialog::save_as_modal(app, ctx, k),
        ModalKind::SessionScope => about::session_scope(app, ctx, k),
        ModalKind::UnsavedChanges => about::unsaved_changes(app, ctx, k),
        ModalKind::Preferences => preferences::preferences_modal(app, ctx, k),
    }
}
