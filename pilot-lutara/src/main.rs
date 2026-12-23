#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::PathBuf;

use lutara::{run_cpu_windows, CpuWindow, TextEngine, Ui};

mod app;
mod fixture;
mod hex_tools;
mod icons;
mod matrix;
mod memory_map;
mod modals;
mod panels;
mod qualify;
mod scalar;
mod shell;
mod surface3d;
mod theme;
mod views;
mod waveform;

use app::{PilotApp, WINDOW_HEIGHT, WINDOW_WIDTH};
use views::render_scene;

const GOOGLE_SANS_REGULAR: &[u8] = include_bytes!("../assets/fonts/GoogleSans-Regular.ttf");
const GOOGLE_SANS_BOLD: &[u8] = include_bytes!("../assets/fonts/GoogleSans-Bold.ttf");
const JETBRAINS_MONO_REGULAR: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
const JETBRAINS_MONO_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf");

pub(crate) fn build_text_engine() -> io::Result<TextEngine> {
    if let Some(custom) = std::env::var_os("KIVITUNER_PILOT_FONT") {
        let font_bytes = fs::read(PathBuf::from(custom))?;
        return TextEngine::new(&font_bytes, theme::FONT_SANS);
    }
    let mut engine = TextEngine::new(GOOGLE_SANS_REGULAR, theme::FONT_SANS)?;
    engine.load_font(GOOGLE_SANS_BOLD)?;
    engine.load_font(JETBRAINS_MONO_REGULAR)?;
    engine.load_font(JETBRAINS_MONO_BOLD)?;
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

    let mut resize_cb = |bounds: lutara::Rect, ui: &mut Ui| {
        let mut a = app.borrow_mut();
        a.sync_window_state(ui.window_state());
        a.resize(bounds, ui);
        a.set_measured_view(ui, &mut text.borrow_mut());
    };
    let mut pointer_cb = |input: lutara::Input<'_>, ui: &mut Ui| {
        if app.borrow_mut().handle_pointer(input, ui) {
            app.borrow().set_measured_view(ui, &mut text.borrow_mut());
        }
    };
    let trace = args.iter().any(|arg| arg == "--trace");
    let controls_side = match app::WindowControlsStyle::for_target_os() {
        app::WindowControlsStyle::LeftTrafficLights => lutara::ControlsSide::Left,
        app::WindowControlsStyle::RightWindowsIcons => lutara::ControlsSide::Right,
    };
    let chrome = lutara::WindowChrome::new(theme::MENU_HEIGHT)
        .resize_border(6)
        .controls_side(controls_side);
    run_cpu_windows(
        vec![CpuWindow {
            id: 1,
            title: "kiviTuner",
            size: [WINDOW_WIDTH, WINDOW_HEIGHT],
            decorations: lutara::WindowDecorations::Custom(chrome),
            ui,
            open: true,
            resize: &mut resize_cb,
            activate: Box::new(|id, ui| {
                let mut a = app.borrow_mut();
                if a.activate(id, ui) {
                    a.set_measured_view(ui, &mut text.borrow_mut());
                }
                None
            }),
            pointer: Some(&mut pointer_cb),
            paint: Box::new(|ui| {
                let a = app.borrow();
                render_scene(ui, &mut text.borrow_mut(), a.active_theme(), a.bounds)
            }),
        }],
        trace,
    )
}

#[cfg(test)]
mod tests;
