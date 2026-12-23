#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::PathBuf;

use lutara::{run_responsive_cpu_window, TextEngine, Ui};

mod app;
mod fixture;
mod hex_tools;
mod icons;
mod matrix;
mod memory_map;
mod modal_telemetry;
mod modal_toolkit;
mod modal_workbench;
mod modals;
mod panels;
mod qualify;
mod shell;
mod surface3d;
mod theme;
mod views;
mod waveform;

use app::{PilotApp, WINDOW_HEIGHT, WINDOW_WIDTH};
use views::render_scene;

const DEFAULT_SANS_REGULAR: &str =
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf";
const DEFAULT_SANS_BOLD: &str = "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf";
const DEFAULT_MONO_REGULAR: &str =
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf";
const DEFAULT_MONO_BOLD: &str = "/usr/share/fonts/truetype/liberation/LiberationMono-Bold.ttf";

fn load_font() -> io::Result<Vec<u8>> {
    if let Some(custom) = std::env::var_os("KIVITUNER_PILOT_FONT") {
        return fs::read(PathBuf::from(custom));
    }
    fs::read(DEFAULT_SANS_REGULAR)
}

pub(crate) fn build_text_engine() -> io::Result<TextEngine> {
    let font_bytes = load_font()?;
    let mut engine = TextEngine::new(&font_bytes, theme::FONT_SANS)?;
    if std::env::var_os("KIVITUNER_PILOT_FONT").is_none() {
        for extra in [DEFAULT_SANS_BOLD, DEFAULT_MONO_REGULAR, DEFAULT_MONO_BOLD] {
            if let Ok(bytes) = fs::read(extra) {
                let _ = engine.load_font(&bytes);
            }
        }
    }
    Ok(engine)
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--headless-bench") {
        return qualify::run_headless_bench();
    }
    if let Some(pos) = args.iter().position(|a| a == "--dump-ppm") {
        let dir = args.get(pos + 1).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "--dump-ppm requires a directory",
            )
        })?;
        return qualify::dump_all_views_ppm(std::path::Path::new(dir), &args);
    }
    if let Some(pos) = args.iter().position(|a| a == "--dump-review") {
        let dir = args.get(pos + 1).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "--dump-review requires a directory",
            )
        })?;
        return qualify::dump_review_suite_ppm(std::path::Path::new(dir));
    }

    let mut pilot = PilotApp::new();
    pilot.document = app::Document::Empty;
    let app = RefCell::new(pilot);
    let mut ui = Ui::default();
    let text = RefCell::new(build_text_engine()?);
    app.borrow()
        .set_measured_view(&mut ui, &mut text.borrow_mut());

    run_responsive_cpu_window(
        "kiviTuner",
        [WINDOW_WIDTH, WINDOW_HEIGHT],
        ui,
        |id, ui| {
            let mut a = app.borrow_mut();
            let handled = a.activate(id, ui);
            if handled {
                a.set_measured_view(ui, &mut text.borrow_mut());
            }
        },
        |bounds, ui| {
            let mut a = app.borrow_mut();
            a.resize(bounds, ui);
            a.set_measured_view(ui, &mut text.borrow_mut());
        },
        |ui| {
            let app = app.borrow();
            render_scene(ui, &mut text.borrow_mut(), app.active_theme(), app.bounds)
        },
        args.iter().any(|arg| arg == "--trace"),
    )
}

#[cfg(test)]
mod tests;
