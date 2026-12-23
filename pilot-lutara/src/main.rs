#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::PathBuf;

use lutara::{run_responsive_cpu_window, TextEngine, Ui};

mod app;
mod fixture;
mod hex_tools;
mod matrix;
mod qualify;
mod shell;
mod theme;
mod views;
mod waveform;

use app::{PilotApp, WINDOW_HEIGHT, WINDOW_WIDTH};
use views::render_scene;

const DEFAULT_FONT_PATH: &str = "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf";

fn load_font() -> io::Result<Vec<u8>> {
    if let Some(custom) = std::env::var_os("KIVITUNER_PILOT_FONT") {
        return fs::read(PathBuf::from(custom));
    }
    fs::read(DEFAULT_FONT_PATH)
}

fn build_text_engine() -> io::Result<TextEngine> {
    let font_bytes = load_font()?;
    TextEngine::new(&font_bytes, "Liberation Sans")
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

    let mut pilot = PilotApp::new();
    pilot.document = app::Document::Empty;
    let app = RefCell::new(pilot);
    let mut ui = Ui::default();
    app.borrow().set_view(&mut ui);
    let mut text = build_text_engine()?;

    run_responsive_cpu_window(
        "kiviTuner",
        [WINDOW_WIDTH, WINDOW_HEIGHT],
        ui,
        |id, ui| {
            app.borrow_mut().activate(id, ui);
        },
        |bounds, ui| app.borrow_mut().resize(bounds, ui),
        |ui| {
            let app = app.borrow();
            render_scene(ui, &mut text, app.active_theme(), app.bounds)
        },
        args.iter().any(|arg| arg == "--trace"),
    )
}

#[cfg(test)]
mod tests;
