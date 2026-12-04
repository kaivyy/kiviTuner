use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
use tao::window::{Icon, ResizeDirection, WindowBuilder};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use wry::http::Request;
use wry::WebViewBuilder;

use crate::cli::CliArgs;
use crate::plan::{resolve_initial_install_target, ExistingEnvironment, InstallMode, InstallPlan};
use crate::ui_html::render_installer_html;
use crate::win_sys::{
    detect_windows_env, execute_install, execute_uninstall, launch_installed_app,
    pick_folder_dialog, show_error_box, show_missing_webview_prompt, validate_with_disk,
    FinishResult, ProgressEvent,
};

const EMBEDDED_ICON_PNG: &[u8] = include_bytes!("../../../src-tauri/icons/128x128.png");

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapState {
    pub initial_mode: InstallMode,
    pub initial_dir: String,
    pub desktop_default: bool,
    pub mime_default: bool,
    pub verify_default: bool,
    pub uninstall_mode: bool,
    pub update_mode: bool,
    pub env: ExistingEnvironment,
    pub preview_state: Option<serde_json::Value>,
}

#[derive(Debug, Clone)]
enum SetupUiEvent {
    Validation {
        valid: bool,
        dir_valid: bool,
        dir_message: String,
        payload_valid: bool,
        payload_message: String,
        free_display: Option<String>,
        requires_elevation: bool,
    },
    PickedDir(String),
    Progress(ProgressEvent),
    Finished(FinishResult),
    CloseRequested,
    Minimize,
    Maximize,
    DragWindow,
    Resize(ResizeDirection),
    BrowseDir(PathBuf),
    StartInstall(InstallPlan),
    StartUninstall(PathBuf),
    LaunchExe(PathBuf),
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum IpcMessage {
    Minimize,
    Maximize,
    Close,
    DragWindow,
    Resize { edge: String },
    Validate { plan: InstallPlan },
    BrowseDir { current_dir: String },
    StartInstall { plan: InstallPlan },
    StartUninstall { install_dir: String },
    Launch { exe: String },
}

fn load_window_icon() -> Option<Icon> {
    if let Ok(icon) = Icon::from_resource(32512, None) {
        return Some(icon);
    }
    let decoder = png::Decoder::new(Cursor::new(EMBEDDED_ICON_PNG));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let bytes = &buf[..info.buffer_size()];
    if info.color_type == png::ColorType::Rgba {
        Icon::from_rgba(bytes.to_vec(), info.width, info.height).ok()
    } else {
        None
    }
}

fn apply_windows_dwm_style(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let dark: i32 = 1;
    let round: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&round as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
    }
}

fn parse_resize_dir(edge: &str) -> Option<ResizeDirection> {
    match edge {
        "n" => Some(ResizeDirection::North),
        "s" => Some(ResizeDirection::South),
        "w" => Some(ResizeDirection::West),
        "e" => Some(ResizeDirection::East),
        "nw" => Some(ResizeDirection::NorthWest),
        "ne" => Some(ResizeDirection::NorthEast),
        "sw" => Some(ResizeDirection::SouthWest),
        "se" => Some(ResizeDirection::SouthEast),
        _ => None,
    }
}

pub fn run_gui_installer(args: CliArgs) -> i32 {
    let env = detect_windows_env(args.payload_file.as_deref());
    let (initial_mode, initial_dir) = resolve_initial_install_target(
        &env,
        args.mode,
        args.install_dir.as_deref(),
        args.update_mode,
        args.uninstall,
    );

    let bootstrap = BootstrapState {
        initial_mode,
        initial_dir: initial_dir.display().to_string(),
        desktop_default: !args.no_shortcut,
        mime_default: !args.no_mime,
        verify_default: !args.skip_sha256,
        uninstall_mode: args.uninstall,
        update_mode: args.update_mode,
        env: env.clone(),
        preview_state: None,
    };
    let bootstrap_json = serde_json::to_string(&bootstrap).unwrap_or_else(|_| "{}".to_string());
    let html = render_installer_html(&bootstrap_json);

    let event_loop = EventLoopBuilder::<SetupUiEvent>::with_user_event().build();
    let icon = load_window_icon();

    let mut wb = WindowBuilder::new()
        .with_title("kiviTuner Setup")
        .with_decorations(false)
        .with_resizable(true)
        .with_inner_size(LogicalSize::new(1100.0, 720.0))
        .with_min_inner_size(LogicalSize::new(760.0, 560.0))
        .with_undecorated_shadow(true);
    if let Some(ic) = icon.clone() {
        wb = wb.with_window_icon(Some(ic.clone())).with_taskbar_icon(Some(ic));
    }

    let window = match wb.build(&event_loop) {
        Ok(w) => w,
        Err(e) => {
            show_error_box(&format!("Failed creating installer window: {e}"));
            return 1;
        }
    };

    use tao::platform::windows::WindowExtWindows;
    let hwnd_raw = window.hwnd();
    apply_windows_dwm_style(hwnd_raw);

    let proxy = event_loop.create_proxy();
    let env_ipc = env.clone();
    let dry_run = args.dry_run;
    let wait_pid = args.wait_pid;
    let override_payload = args.payload_file.clone();

    let ipc_handler = move |req: Request<String>| {
        let Ok(msg) = serde_json::from_str::<IpcMessage>(req.body()) else {
            return;
        };
        match msg {
            IpcMessage::Minimize => {
                let _ = proxy.send_event(SetupUiEvent::Minimize);
            }
            IpcMessage::Maximize => {
                let _ = proxy.send_event(SetupUiEvent::Maximize);
            }
            IpcMessage::Close => {
                let _ = proxy.send_event(SetupUiEvent::CloseRequested);
            }
            IpcMessage::DragWindow => {
                let _ = proxy.send_event(SetupUiEvent::DragWindow);
            }
            IpcMessage::Resize { edge } => {
                if let Some(dir) = parse_resize_dir(&edge) {
                    let _ = proxy.send_event(SetupUiEvent::Resize(dir));
                }
            }
            IpcMessage::Validate { plan } => {
                let (val, free_display) = validate_with_disk(&plan, &env_ipc, dry_run);
                let _ = proxy.send_event(SetupUiEvent::Validation {
                    valid: val.valid,
                    dir_valid: val.dir_valid,
                    dir_message: val.dir_message,
                    payload_valid: val.payload_valid,
                    payload_message: val.payload_message,
                    free_display,
                    requires_elevation: val.requires_elevation,
                });
            }
            IpcMessage::BrowseDir { current_dir } => {
                let _ = proxy.send_event(SetupUiEvent::BrowseDir(PathBuf::from(current_dir)));
            }
            IpcMessage::StartInstall { plan } => {
                let _ = proxy.send_event(SetupUiEvent::StartInstall(plan));
            }
            IpcMessage::StartUninstall { install_dir } => {
                let _ = proxy.send_event(SetupUiEvent::StartUninstall(PathBuf::from(install_dir)));
            }
            IpcMessage::Launch { exe } => {
                let _ = proxy.send_event(SetupUiEvent::LaunchExe(PathBuf::from(exe)));
            }
        }
    };

    let webview_res = WebViewBuilder::new()
        .with_html(html)
        .with_background_color((7, 17, 29, 255))
        .with_accept_first_mouse(true)
        .with_ipc_handler(ipc_handler)
        .build(&window);

    let webview = match webview_res {
        Ok(wv) => wv,
        Err(_) => {
            drop(window);
            if show_missing_webview_prompt() {
                let fallback_plan = InstallPlan {
                    mode: initial_mode,
                    install_dir: initial_dir,
                    create_desktop_shortcut: !args.no_shortcut,
                    register_file_associations: !args.no_mime,
                    verify_integrity: !args.skip_sha256,
                };
                let res = execute_install(
                    &fallback_plan,
                    &env,
                    override_payload.as_deref(),
                    wait_pid,
                    dry_run,
                    |_| {},
                );
                if res.ok {
                    if args.update_mode && !dry_run {
                        if let Some(ref exe) = res.installed_exe {
                            let _ = launch_installed_app(std::path::Path::new(exe));
                        }
                    }
                    return 0;
                }
                show_error_box(&res.message);
                return 1;
            }
            return 1;
        }
    };

    let mut webview = Some(webview);
    let active_install = Arc::new(Mutex::new(false));
    let mut last_installed_exe: Option<PathBuf> = None;
    let loop_proxy = event_loop.create_proxy();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {}
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::UserEvent(SetupUiEvent::CloseRequested) => {
                if active_install.lock().map(|g| *g).unwrap_or(false) {
                    return;
                }
                let _ = webview.take();
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(ev) => match ev {
                SetupUiEvent::Minimize => window.set_minimized(true),
                SetupUiEvent::Maximize => window.set_maximized(!window.is_maximized()),
                SetupUiEvent::DragWindow => {
                    let _ = window.drag_window();
                }
                SetupUiEvent::Resize(dir) => {
                    let _ = window.drag_resize_window(dir);
                }
                SetupUiEvent::BrowseDir(cur) => {
                    if let Some(chosen) = pick_folder_dialog(hwnd_raw, &cur) {
                        let _ = loop_proxy.send_event(SetupUiEvent::PickedDir(chosen.display().to_string()));
                    }
                }
                SetupUiEvent::PickedDir(path) => {
                    if let (Some(wv), Ok(arg)) = (webview.as_ref(), serde_json::to_string(&path)) {
                        let _ = wv.evaluate_script(&format!("window.__kiviSetDir({arg});"));
                    }
                }
                SetupUiEvent::Validation {
                    valid,
                    dir_valid,
                    dir_message,
                    payload_valid,
                    payload_message,
                    free_display,
                    requires_elevation,
                } => {
                    let payload = serde_json::json!({
                        "valid": valid,
                        "dir_valid": dir_valid,
                        "dir_message": dir_message,
                        "payload_valid": payload_valid,
                        "payload_message": payload_message,
                        "free_display": free_display,
                        "requires_elevation": requires_elevation,
                    });
                    if let Some(wv) = webview.as_ref() {
                        let _ = wv.evaluate_script(&format!("window.__kiviApplyValidation({payload});"));
                    }
                }
                SetupUiEvent::StartInstall(plan) => {
                    if let Ok(mut g) = active_install.lock() {
                        if *g {
                            return;
                        }
                        *g = true;
                    }
                    let proxy_bg = loop_proxy.clone();
                    let env_bg = env.clone();
                    let override_bg = override_payload.clone();
                    let active_bg = Arc::clone(&active_install);
                    std::thread::spawn(move || {
                        let fin = execute_install(
                            &plan,
                            &env_bg,
                            override_bg.as_deref(),
                            wait_pid,
                            dry_run,
                            |prog| {
                                let _ = proxy_bg.send_event(SetupUiEvent::Progress(prog));
                            },
                        );
                        if let Ok(mut g) = active_bg.lock() {
                            *g = false;
                        }
                        let _ = proxy_bg.send_event(SetupUiEvent::Finished(fin));
                    });
                }
                SetupUiEvent::StartUninstall(dir) => {
                    if let Ok(mut g) = active_install.lock() {
                        if *g {
                            return;
                        }
                        *g = true;
                    }
                    let proxy_bg = loop_proxy.clone();
                    let env_bg = env.clone();
                    let active_bg = Arc::clone(&active_install);
                    std::thread::spawn(move || {
                        let fin = execute_uninstall(&dir, &env_bg, wait_pid, dry_run, |prog| {
                            let _ = proxy_bg.send_event(SetupUiEvent::Progress(prog));
                        });
                        if let Ok(mut g) = active_bg.lock() {
                            *g = false;
                        }
                        let _ = proxy_bg.send_event(SetupUiEvent::Finished(fin));
                    });
                }
                SetupUiEvent::Progress(prog) => {
                    if let (Some(wv), Ok(arg)) = (webview.as_ref(), serde_json::to_string(&prog)) {
                        let _ = wv.evaluate_script(&format!("window.__kiviUpdateProgress({arg});"));
                    }
                }
                SetupUiEvent::Finished(fin) => {
                    if fin.ok && !fin.location.is_empty() {
                        last_installed_exe = fin.installed_exe.as_ref().map(PathBuf::from);
                    } else {
                        last_installed_exe = None;
                    }
                    if let (Some(wv), Ok(arg)) = (webview.as_ref(), serde_json::to_string(&fin)) {
                        let _ = wv.evaluate_script(&format!("window.__kiviFinish({arg});"));
                    }
                }
                SetupUiEvent::LaunchExe(requested_exe) => {
                    let verified_exe = match last_installed_exe.as_ref() {
                        Some(verified) if *verified == requested_exe || requested_exe.as_os_str().is_empty() => {
                            Some(verified.as_path())
                        }
                        Some(verified) => Some(verified.as_path()),
                        None => None,
                    };
                    let Some(exe) = verified_exe else {
                        show_error_box("No verified installed executable is ready to launch.");
                        return;
                    };
                    if let Err(e) = launch_installed_app(exe) {
                        show_error_box(&e);
                    } else {
                        let _ = webview.take();
                        *control_flow = ControlFlow::Exit;
                    }
                }
                SetupUiEvent::CloseRequested => {}
            },
            _ => {}
        }
    });
}
