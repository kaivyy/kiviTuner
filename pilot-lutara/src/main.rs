#![forbid(unsafe_code)]
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::fs;
use std::io;
use std::path::PathBuf;

use lutara::TextEngine;

mod app;
mod checksum_engine;
mod document;
mod document_ops;
mod document_parse;
mod document_undo;
mod domain_diff;
mod file_save;
mod file_workflow;
mod fixture;
mod formats_import;
mod hash_worker;
mod hex_srec;
mod hex_tools;
#[cfg(feature = "hardware-backend")]
mod hw_backend;
mod hw_sim;
mod hw_workflow;
mod icons;
mod matrix;
mod memory_map;
mod modals;
mod offline_tools;
mod panels;
mod project_bundle;
mod qualify;
mod qualify_edit;
mod qualify_files;
mod qualify_migration;
mod qualify_workspace;
#[cfg(test)]
mod reliability_tests;
mod scalar;
mod scanner_engine;
mod search_index;
mod shell;
mod surface3d;
mod theme;
mod updater_model;
mod views;
mod waveform;
mod windows;
mod workspace_persist;
#[cfg(test)]
mod workspace_tests;
mod xdf_import;

use app::PilotApp;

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
    if let Some(pos) = args.iter().position(|a| a == "--dump-editing-review") {
        let dir = args.get(pos + 1).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "--dump-editing-review requires a directory",
            )
        })?;
        return qualify_edit::dump_editing_review_ppm(std::path::Path::new(dir));
    }
    if let Some(pos) = args.iter().position(|a| a == "--dump-file-review") {
        let dir = args.get(pos + 1).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "--dump-file-review requires a directory",
            )
        })?;
        return qualify_files::dump_file_review_ppm(std::path::Path::new(dir));
    }

    if let Some(pos) = args.iter().position(|a| a == "--dump-workspace-review") {
        let dir = args.get(pos + 1).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "--dump-workspace-review requires a directory",
            )
        })?;
        return qualify_workspace::dump_workspace_review_ppm(std::path::Path::new(dir));
    }
    if let Some(pos) = args
        .iter()
        .position(|a| a == "--dump-full-migration-review")
    {
        let dir = args.get(pos + 1).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "--dump-full-migration-review requires a directory",
            )
        })?;
        return qualify_migration::dump_full_migration_review_ppm(std::path::Path::new(dir));
    }

    let mut pilot = PilotApp::new();
    pilot.document = app::Document::Empty;
    let trace = args.iter().any(|arg| arg == "--trace");
    if let Some(cli_path) = args
        .iter()
        .skip(1)
        .find(|a| !a.starts_with('-') && std::path::Path::new(a.as_str()).exists())
    {
        let p = PathBuf::from(cli_path);
        pilot.file_path_input = p.display().to_string();
        pilot.start_open_path(p);
    }
    windows::run_desktop_app(pilot, build_text_engine()?, trace)
}

#[cfg(test)]
mod domain_parity_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod file_workflow_tests;
#[cfg(test)]
mod hw_sim_tests;
#[cfg(test)]
mod interaction_tests;
#[cfg(test)]
mod parity_workflows_tests;
#[cfg(test)]
mod tests;
