//! Multi-window management for Tauri desktop pop-out tool windows.
//!
//! Spawns frameless, OS-resizable secondary windows (`decorations(false)`) with
//! enforced minimum dimensions and macOS-style traffic-light controls rendered
//! inside [`crate::components::layout::WindowTrafficLights`].

use serde::{Deserialize, Serialize};
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const HARD_MIN_WIDTH: f64 = 320.0;
const HARD_MIN_HEIGHT: f64 = 240.0;

/// Applies borderless native window chrome with OS drop shadows across macOS, Windows, and Linux.
///
/// Keeps native OS shadows enabled (`set_shadow(true)`) without any outer window border,
/// and configures Windows 11 DWM 8px rounded clipping (`DWMWCP_ROUND`, matching `rounded-lg`)
/// with `DWMWA_COLOR_NONE` to suppress the 1px DWM border line.
pub fn apply_native_window_chrome(window: &WebviewWindow) {
    let _ = window.set_shadow(true);

    #[cfg(target_os = "windows")]
    apply_windows_dwm_chrome(window);
}

#[cfg(target_os = "windows")]
fn apply_windows_dwm_chrome(window: &WebviewWindow) {
    use std::ffi::c_void;
    use std::mem::size_of;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_COLOR_NONE: u32 = 0xFFFFFFFE;

    if let Ok(hwnd) = window.hwnd() {
        let raw_hwnd = hwnd.0 as isize;
        unsafe {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                raw_hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner as *const u32).cast::<c_void>(),
                size_of::<u32>() as u32,
            );
            let no_border = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(
                raw_hwnd,
                DWMWA_BORDER_COLOR,
                (&no_border as *const u32).cast::<c_void>(),
                size_of::<u32>() as u32,
            );
        }
    }
}

/// Supported popup/tool window identifiers synced with the TypeScript bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolWindowKind {
    Telemetry,
    Flash,
    Toolkit,
    Catalogue,
    Diff,
    Workbench,
    Autotune,
    Guide,
    Shortcuts,
    About,
    Updater,
    MapProps,
}

impl ToolWindowKind {
    /// Canonical query/URL identifier for this tool window.
    pub fn as_str(self) -> &'static str {
        match self {
            ToolWindowKind::Telemetry => "telemetry",
            ToolWindowKind::Flash => "flash",
            ToolWindowKind::Toolkit => "toolkit",
            ToolWindowKind::Catalogue => "catalogue",
            ToolWindowKind::Diff => "diff",
            ToolWindowKind::Workbench => "workbench",
            ToolWindowKind::Autotune => "autotune",
            ToolWindowKind::Guide => "guide",
            ToolWindowKind::Shortcuts => "shortcuts",
            ToolWindowKind::About => "about",
            ToolWindowKind::Updater => "updater",
            ToolWindowKind::MapProps => "map-props",
        }
    }

    /// Tauri window label matching capability pattern `kivi-*`.
    pub fn label(self) -> String {
        format!("kivi-{}", self.as_str())
    }

    /// Default minimum inner dimensions `(width, height)` preventing UI overlap.
    pub fn default_min_size(self) -> (f64, f64) {
        match self {
            ToolWindowKind::Telemetry => (380.0, 440.0),
            ToolWindowKind::Flash => (420.0, 460.0),
            ToolWindowKind::Toolkit => (460.0, 420.0),
            ToolWindowKind::Catalogue => (460.0, 420.0),
            ToolWindowKind::Diff | ToolWindowKind::Workbench | ToolWindowKind::Autotune => {
                (520.0, 440.0)
            }
            ToolWindowKind::MapProps => (400.0, 380.0),
            ToolWindowKind::Guide => (460.0, 420.0),
            ToolWindowKind::Shortcuts => (440.0, 400.0),
            ToolWindowKind::About => (360.0, 340.0),
            ToolWindowKind::Updater => (460.0, 420.0),
        }
    }

    pub fn background_throttling_policy(self) -> BackgroundThrottlingPolicy {
        match self {
            ToolWindowKind::Guide
            | ToolWindowKind::Shortcuts
            | ToolWindowKind::About
            | ToolWindowKind::Updater
            | ToolWindowKind::Catalogue
            | ToolWindowKind::Toolkit => BackgroundThrottlingPolicy::Suspend,
            ToolWindowKind::Telemetry
            | ToolWindowKind::Flash
            | ToolWindowKind::Diff
            | ToolWindowKind::Workbench
            | ToolWindowKind::Autotune
            | ToolWindowKind::MapProps => BackgroundThrottlingPolicy::Throttle,
        }
    }
}

/// Request payload sent by the frontend to spawn or focus a tool window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolWindowSpec {
    pub tool_id: ToolWindowKind,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub min_width: f64,
    pub min_height: f64,
    pub always_on_top: Option<bool>,
}

/// Sanitizes and clamps `(width, height, min_width, min_height)` so callers can
/// never open degenerate, zero-sized, or NaN OS windows.
pub fn normalize_window_dimensions(spec: &ToolWindowSpec) -> (f64, f64, f64, f64) {
    let (default_min_w, default_min_h) = spec.tool_id.default_min_size();

    let min_w = if spec.min_width.is_finite() {
        spec.min_width.max(default_min_w).max(HARD_MIN_WIDTH)
    } else {
        default_min_w
    };
    let min_h = if spec.min_height.is_finite() {
        spec.min_height.max(default_min_h).max(HARD_MIN_HEIGHT)
    } else {
        default_min_h
    };

    let width = if spec.width.is_finite() {
        spec.width.max(min_w)
    } else {
        min_w
    };
    let height = if spec.height.is_finite() {
        spec.height.max(min_h)
    } else {
        min_h
    };

    (width, height, min_w, min_h)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogicalWorkArea {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Clamps `(width, height)` inside `workarea` (respecting `min_w`/`min_h`) and centers `(x, y)` within it.
pub fn clamp_window_geometry_to_workarea(
    workarea: LogicalWorkArea,
    width: f64,
    height: f64,
    min_w: f64,
    min_h: f64,
) -> (f64, f64, f64, f64) {
    let margin = 16.0;
    let avail_w = (workarea.width - margin).max(HARD_MIN_WIDTH);
    let avail_h = (workarea.height - margin).max(HARD_MIN_HEIGHT);
    let clamped_w = width.clamp(min_w.min(avail_w), avail_w);
    let clamped_h = height.clamp(min_h.min(avail_h), avail_h);
    let x = workarea.x + ((workarea.width - clamped_w) * 0.5).max(0.0);
    let y = workarea.y + ((workarea.height - clamped_h) * 0.5).max(0.0);
    (x.round(), y.round(), clamped_w.round(), clamped_h.round())
}

pub fn workarea_to_logical(pos_x: i32, pos_y: i32, w: u32, h: u32, scale: f64) -> LogicalWorkArea {
    let s = if scale.is_finite() { scale.max(1.0) } else { 1.0 };
    LogicalWorkArea {
        x: (pos_x as f64) / s,
        y: (pos_y as f64) / s,
        width: (w as f64) / s,
        height: (h as f64) / s,
    }
}

fn resolve_centered_workarea_geometry(
    app: &AppHandle,
    width: f64,
    height: f64,
    min_w: f64,
    min_h: f64,
) -> Option<(f64, f64, f64, f64)> {
    let monitor = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| {
            app.cursor_position()
                .ok()
                .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        })
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let scale = monitor.scale_factor();
    let wa = monitor.work_area();
    let logical = workarea_to_logical(
        wa.position.x,
        wa.position.y,
        wa.size.width,
        wa.size.height,
        scale,
    );
    Some(clamp_window_geometry_to_workarea(
        logical, width, height, min_w, min_h,
    ))
}

/// Opens a separate frameless OS window for `spec.tool_id`, or focuses the
/// existing window if already open. Async dispatch keeps Windows WebView2 COM STA free.
#[tauri::command]
pub async fn open_tool_window(spec: ToolWindowSpec, app: AppHandle) -> Result<String, String> {
    let label = spec.tool_id.label();
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.unminimize();
        let _ = existing.show();
        existing
            .set_focus()
            .map_err(|e| format!("failed to focus window '{label}': {e}"))?;
        return Ok(label);
    }

    let (width, height, min_w, min_h) = normalize_window_dimensions(&spec);
    let route = format!("index.html?window={}", spec.tool_id.as_str());
    let title = if spec.title.trim().is_empty() {
        "kiviTuner".to_string()
    } else {
        spec.title.trim().to_string()
    };

    let mut builder = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(route.into()))
        .title(&title)
        .decorations(false)
        .transparent(true)
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .shadow(true)
        .resizable(true)
        .background_throttling(spec.tool_id.background_throttling_policy())
        .additional_browser_args(crate::webview_memory::WEBVIEW_LOW_MEM_ARGS)
        .min_inner_size(min_w, min_h)
        .always_on_top(spec.always_on_top.unwrap_or(false));

    builder = if let Some((x, y, clamped_w, clamped_h)) =
        resolve_centered_workarea_geometry(&app, width, height, min_w, min_h)
    {
        builder.inner_size(clamped_w, clamped_h).position(x, y)
    } else {
        builder.inner_size(width, height).center()
    };

    let created = builder
        .build()
        .map_err(|e| format!("failed to create window '{label}': {e}"))?;

    apply_native_window_chrome(&created);
    crate::webview_memory::apply_webview_low_mem_tuning(&created);

    Ok(label)
}

/// Builds a deterministic window label (`kivi-tab-<sanitized>`) matching capability pattern `kivi-*`.
pub fn sanitize_tab_window_label(tab_id: &str) -> String {
    let mut slug = String::new();
    for ch in tab_id.chars() {
        if slug.len() >= 36 {
            break;
        }
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_' || ch == ':') && !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        slug.push_str("view");
    }
    format!("kivi-tab-{slug}")
}

/// Percent-encodes UTF-8 bytes for URL query parameter values without external crates.
pub fn encode_query_component(raw: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(raw.len());
    for &b in raw.as_bytes() {
        let is_unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

/// Request payload to pop a workspace tab out into a frameless secondary desktop window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabWindowSpec {
    pub tab_id: String,
    pub kind: String,
    pub title: String,
    pub map_id: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
}

/// Opens or focuses a separate frameless OS window hosting a detached workspace tab.
#[tauri::command]
pub async fn open_workspace_tab_window(
    spec: TabWindowSpec,
    app: AppHandle,
) -> Result<String, String> {
    let label = sanitize_tab_window_label(&spec.tab_id);
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.unminimize();
        let _ = existing.show();
        existing
            .set_focus()
            .map_err(|e| format!("failed to focus tab window '{label}': {e}"))?;
        return Ok(label);
    }

    let min_w = 420.0;
    let min_h = 340.0;
    let width = spec
        .width
        .filter(|w| w.is_finite())
        .map_or(860.0, |w| w.max(min_w));
    let height = spec
        .height
        .filter(|h| h.is_finite())
        .map_or(620.0, |h| h.max(min_h));

    let clean_title = if spec.title.trim().is_empty() {
        "kiviTuner Workspace".to_string()
    } else {
        spec.title.trim().to_string()
    };

    let mut route = format!(
        "index.html?window=tab&tabId={}&kind={}&title={}",
        encode_query_component(&spec.tab_id),
        encode_query_component(&spec.kind),
        encode_query_component(&clean_title),
    );
    if let Some(ref map_id) = spec.map_id {
        if !map_id.trim().is_empty() {
            route.push_str("&mapId=");
            route.push_str(&encode_query_component(map_id));
        }
    }

    let mut builder = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(route.into()))
        .title(&clean_title)
        .decorations(false)
        .transparent(true)
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .shadow(true)
        .resizable(true)
        .background_throttling(BackgroundThrottlingPolicy::Throttle)
        .additional_browser_args(crate::webview_memory::WEBVIEW_LOW_MEM_ARGS)
        .min_inner_size(min_w, min_h);

    builder = if let Some((x, y, clamped_w, clamped_h)) =
        resolve_centered_workarea_geometry(&app, width, height, min_w, min_h)
    {
        builder.inner_size(clamped_w, clamped_h).position(x, y)
    } else {
        builder.inner_size(width, height).center()
    };

    let created = builder
        .build()
        .map_err(|e| format!("failed to create tab window '{label}': {e}"))?;

    apply_native_window_chrome(&created);
    crate::webview_memory::apply_webview_low_mem_tuning(&created);

    Ok(label)
}

/// Updates whether the calling native window stays pinned on top.
#[tauri::command]
pub async fn set_current_window_always_on_top(
    always_on_top: bool,
    window: WebviewWindow,
) -> Result<bool, String> {
    window
        .set_always_on_top(always_on_top)
        .map_err(|e| format!("failed to update always-on-top: {e}"))?;
    Ok(always_on_top)
}

/// Broadcasts a lightweight workspace synchronization payload across all open windows.
#[tauri::command]
pub async fn broadcast_workspace_event(
    event: serde_json::Value,
    app: AppHandle,
) -> Result<(), String> {
    app.emit("kivituner:workspace-sync", event)
        .map_err(|e| format!("failed to broadcast workspace event: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_match_kivi_capability_prefix() {
        assert_eq!(ToolWindowKind::Telemetry.label(), "kivi-telemetry");
        assert_eq!(ToolWindowKind::Guide.label(), "kivi-guide");
        assert_eq!(ToolWindowKind::MapProps.label(), "kivi-map-props");
        assert_eq!(ToolWindowKind::Flash.label(), "kivi-flash");
        assert_eq!(ToolWindowKind::Toolkit.label(), "kivi-toolkit");
        assert_eq!(ToolWindowKind::Updater.label(), "kivi-updater");
    }

    #[test]
    fn normalize_window_dimensions_clamps_small_and_non_finite_values() {
        let tiny = ToolWindowSpec {
            tool_id: ToolWindowKind::Telemetry,
            title: "Telemetry".into(),
            width: 100.0,
            height: 80.0,
            min_width: 50.0,
            min_height: 40.0,
            always_on_top: None,
        };
        assert_eq!(
            normalize_window_dimensions(&tiny),
            (380.0, 440.0, 380.0, 440.0)
        );

        let nan_spec = ToolWindowSpec {
            tool_id: ToolWindowKind::About,
            title: "About".into(),
            width: f64::NAN,
            height: f64::INFINITY,
            min_width: f64::NEG_INFINITY,
            min_height: 200.0,
            always_on_top: Some(true),
        };
        assert_eq!(
            normalize_window_dimensions(&nan_spec),
            (360.0, 340.0, 360.0, 340.0)
        );
    }

    #[test]
    fn normalize_window_dimensions_respects_larger_caller_bounds() {
        let large = ToolWindowSpec {
            tool_id: ToolWindowKind::Diff,
            title: "ROM Diff".into(),
            width: 980.0,
            height: 760.0,
            min_width: 600.0,
            min_height: 480.0,
            always_on_top: None,
        };
        assert_eq!(
            normalize_window_dimensions(&large),
            (980.0, 760.0, 600.0, 480.0)
        );
    }

    #[test]
    fn sanitize_tab_window_label_matches_capability_prefix() {
        assert_eq!(sanitize_tab_window_label("map:fuel_ve_16x16"), "kivi-tab-map-fuel-ve-16x16");
        assert_eq!(sanitize_tab_window_label(":::"), "kivi-tab-view");
        let long = "a".repeat(80);
        let label = sanitize_tab_window_label(&long);
        assert!(label.starts_with("kivi-tab-"));
        assert!(label.len() <= 45);
    }

    #[test]
    fn encode_query_component_escapes_reserved_bytes() {
        assert_eq!(encode_query_component("Main Fuel VE (3D)"), "Main%20Fuel%20VE%20%283D%29");
        assert_eq!(encode_query_component("map:fuel_1"), "map%3Afuel_1");
    }

    #[test]
    fn clamp_window_geometry_respects_compact_and_negative_origin_monitors() {
        let hd_laptop = LogicalWorkArea {
            x: 0.0,
            y: 0.0,
            width: 1366.0,
            height: 728.0,
        };
        let (x, y, w, h) = clamp_window_geometry_to_workarea(hd_laptop, 1600.0, 900.0, 520.0, 440.0);
        assert_eq!((w, h), (1350.0, 712.0));
        assert_eq!((x, y), (8.0, 8.0));

        let left_monitor = LogicalWorkArea {
            x: -1920.0,
            y: 40.0,
            width: 1920.0,
            height: 1040.0,
        };
        let (lx, ly, lw, lh) = clamp_window_geometry_to_workarea(left_monitor, 860.0, 620.0, 420.0, 340.0);
        assert_eq!((lw, lh), (860.0, 620.0));
        assert_eq!((lx, ly), (-1390.0, 250.0));
    }

    #[test]
    fn workarea_to_logical_scales_hidpi_and_multi_monitor_coords() {
        let hidpi = workarea_to_logical(3840, 0, 3840, 2080, 2.0);
        assert_eq!(
            hidpi,
            LogicalWorkArea {
                x: 1920.0,
                y: 0.0,
                width: 1920.0,
                height: 1040.0,
            }
        );
        let invalid_scale = workarea_to_logical(0, 0, 1280, 800, f64::NAN);
        assert_eq!(invalid_scale.width, 1280.0);
    }

    #[test]
    fn main_window_config_is_borderless_transparent_with_shadow() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("parse tauri.conf.json");
        let main = &conf["app"]["windows"][0];
        assert_eq!(main["decorations"].as_bool(), Some(false));
        assert_eq!(main["transparent"].as_bool(), Some(true));
        assert_eq!(main["shadow"].as_bool(), Some(true));
    }
}
