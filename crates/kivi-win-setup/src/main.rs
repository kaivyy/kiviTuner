#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

use std::path::PathBuf;

use kivi_win_setup::cli::CliArgs;
use kivi_win_setup::plan::{detect_environment_with, resolve_initial_install_target};
use kivi_win_setup::ui_html::render_installer_html;

fn main() {
    let raw_args: Vec<String> = std::env::args().collect();
    let args = match CliArgs::parse(&raw_args) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(2);
        }
    };

    if args.show_help {
        println!("{}", CliArgs::usage_text());
        return;
    }

    if let Some(preview_path) = args.preview_html.as_deref() {
        if let Err(err) = write_preview_html(preview_path, &args) {
            eprintln!("Failed writing preview HTML: {err}");
            std::process::exit(1);
        }
        return;
    }

    #[cfg(windows)]
    {
        let code = run_windows_entry(args);
        std::process::exit(code);
    }

    #[cfg(not(windows))]
    {
        let _ = args;
        eprintln!(
            "kivi-win-setup GUI/installer runtime targets Windows. Use --preview-html <file> on Unix for UI rendering verification."
        );
        std::process::exit(1);
    }
}

fn write_preview_html(out_path: &std::path::Path, args: &CliArgs) -> std::io::Result<()> {
    let env = detect_environment_with(
        None,
        PathBuf::from(r"C:\Users\Engineer\AppData\Roaming\com.kivituner.app"),
        PathBuf::from(r"C:\Users\Engineer\AppData\Local\com.kivituner.app"),
        true,
        env!("CARGO_PKG_VERSION"),
        "x64",
        true,
        29_360_128,
    );
    let (initial_mode, initial_dir) = resolve_initial_install_target(
        &env,
        args.mode,
        args.install_dir.as_deref(),
        args.update_mode,
        args.uninstall,
    );
    let bootstrap = serde_json::json!({
        "initial_mode": initial_mode,
        "initial_dir": initial_dir.display().to_string(),
        "desktop_default": !args.no_shortcut,
        "mime_default": !args.no_mime,
        "verify_default": !args.skip_sha256,
        "uninstall_mode": args.uninstall,
        "update_mode": args.update_mode,
        "env": env,
        "preview_state": serde_json::Value::Null,
    });
    let html = render_installer_html(&bootstrap.to_string());
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(out_path, html)
}

#[cfg(windows)]
fn run_windows_entry(args: CliArgs) -> i32 {
    use kivi_win_setup::plan::InstallPlan;
    use kivi_win_setup::win_sys::{
        detect_windows_env, execute_install, execute_uninstall, launch_installed_app,
        run_elevated_worker, show_error_box,
    };

    if let Some(worker_plan) = args.worker_plan.as_deref() {
        return run_elevated_worker(
            worker_plan,
            args.progress_file.as_deref(),
            args.payload_file.as_deref(),
        );
    }

    if args.silent {
        let env = detect_windows_env(args.payload_file.as_deref());
        let (mode, install_dir) = resolve_initial_install_target(
            &env,
            args.mode,
            args.install_dir.as_deref(),
            args.update_mode,
            args.uninstall,
        );

        let fin = if args.uninstall {
            execute_uninstall(&install_dir, &env, args.wait_pid, args.dry_run, |_| {})
        } else {
            let plan = InstallPlan {
                mode,
                install_dir,
                create_desktop_shortcut: !args.no_shortcut,
                register_file_associations: !args.no_mime,
                verify_integrity: !args.skip_sha256,
            };
            execute_install(
                &plan,
                &env,
                args.payload_file.as_deref(),
                args.wait_pid,
                args.dry_run,
                |_| {},
            )
        };
        if !fin.ok {
            if !args.update_mode {
                show_error_box(&fin.message);
            }
            return 1;
        }
        if args.update_mode && !args.uninstall && !args.dry_run {
            if let Some(ref exe) = fin.installed_exe {
                if let Err(err) = launch_installed_app(std::path::Path::new(exe)) {
                    show_error_box(&err);
                    return 1;
                }
            }
        }
        return 0;
    }

    kivi_win_setup::gui::run_gui_installer(args)
}
