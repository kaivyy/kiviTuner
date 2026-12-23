use lutara::Card;

use crate::app::{ModalKind, PilotApp};

mod about;
mod autotune;
mod bindiff;
mod catalogue;
mod chrome;
mod flash;
mod guide;
mod map_props;
mod multi_rom;
mod palette;
mod shortcuts;
mod telemetry;
mod telemetry_canvas;
mod toolkit;
mod updater;
mod workbench;

pub fn modal_dimensions(kind: ModalKind, vw: u16, vh: u16) -> (u16, u16) {
    let (tw, th) = match kind {
        ModalKind::Telemetry => (1040, 720),
        ModalKind::Autotune => (960, 660),
        ModalKind::Workbench => (960, 660),
        ModalKind::BinDiff => (960, 660),
        ModalKind::Toolkit => (880, 620),
        ModalKind::Catalogue => (900, 600),
        ModalKind::HowToUse => (980, 620),
        ModalKind::Shortcuts => (920, 620),
        ModalKind::MultiRomCompare => (860, 580),
        ModalKind::Flash => (780, 680),
        ModalKind::MapProperties => (660, 590),
        ModalKind::CommandPalette => (660, 480),
        ModalKind::About => (520, 540),
        ModalKind::Updater => (620, 500),
        ModalKind::SmartOpen => (580, 340),
        ModalKind::ExportChecksum => (560, 350),
        ModalKind::SessionScope => (520, 350),
    };
    (
        tw.min(vw.saturating_sub(28)).max(320),
        th.min(vh.saturating_sub(28)).max(240),
    )
}

pub fn render_modal(app: &PilotApp, kind: ModalKind, width: u16, height: u16) -> Card {
    let k = app.tokens();
    match kind {
        ModalKind::CommandPalette => palette::command_palette(app, k),
        ModalKind::Toolkit => toolkit::toolkit_modal(app, k),
        ModalKind::BinDiff => bindiff::bin_diff(app, k),
        ModalKind::Workbench => workbench::workbench_modal(app, k),
        ModalKind::Telemetry => telemetry::telemetry_modal(app, width, height, k),
        ModalKind::Autotune => autotune::autotune_modal(app, k),
        ModalKind::Flash => flash::flash_modal(app, k),
        ModalKind::Catalogue => catalogue::catalogue_modal(app, k),
        ModalKind::MapProperties => map_props::map_properties(app, k),
        ModalKind::MultiRomCompare => multi_rom::multi_rom_compare(app, k),
        ModalKind::Shortcuts => shortcuts::shortcuts_modal(app, k),
        ModalKind::HowToUse => guide::how_to_use(app, k),
        ModalKind::About => about::about_modal(app, k),
        ModalKind::Updater => updater::updater_modal(app, k),
        ModalKind::SmartOpen => about::smart_open(app, k),
        ModalKind::ExportChecksum => about::export_guard(app, k),
        ModalKind::SessionScope => about::session_scope(app, k),
    }
}
