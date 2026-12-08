//! Cross-platform OS WebView memory tuning using Tauri's `with_webview` handles
//! without adding extra crates to `Cargo.toml`.

use tauri::WebviewWindow;

/// Shared WebView2/Chromium flags preserving wry's disabled UI/SmartScreen features
/// alongside process/cache/JS memory limits so all windows reuse one environment.
pub const WEBVIEW_LOW_MEM_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,BackForwardCache,MediaRouter,CalculateNativeWinOcclusion,InterestFeedContentSuggestions,OptimizationHints --disable-extensions --disable-component-update --disable-background-networking --disable-sync --disk-cache-size=16777216 --renderer-process-limit=2 --js-flags=--optimize-for-size";

#[cfg(target_os = "linux")]
mod linux_webkit {
    use std::ffi::{c_double, c_int, c_uint, c_void};
    use tauri::WebviewWindow;

    const WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER: c_int = 0;

    unsafe extern "C" {
        fn webkit_memory_pressure_settings_new() -> *mut c_void;
        fn webkit_memory_pressure_settings_set_memory_limit(
            settings: *mut c_void,
            memory_limit: c_uint,
        );
        fn webkit_memory_pressure_settings_set_conservative_threshold(
            settings: *mut c_void,
            value: c_double,
        );
        fn webkit_memory_pressure_settings_set_strict_threshold(
            settings: *mut c_void,
            value: c_double,
        );
        fn webkit_memory_pressure_settings_set_kill_threshold(
            settings: *mut c_void,
            value: c_double,
        );
        fn webkit_memory_pressure_settings_set_poll_interval(
            settings: *mut c_void,
            value: c_double,
        );
        fn webkit_website_data_manager_set_memory_pressure_settings(settings: *mut c_void);
        fn webkit_memory_pressure_settings_free(settings: *mut c_void);
        fn webkit_web_view_get_settings(web_view: *mut c_void) -> *mut c_void;
        fn webkit_settings_set_enable_page_cache(settings: *mut c_void, enabled: c_int);
        fn webkit_web_view_get_context(web_view: *mut c_void) -> *mut c_void;
        fn webkit_web_context_set_cache_model(context: *mut c_void, cache_model: c_int);
    }

    pub fn configure_process_memory_pressure() {
        // Must run before Tauri builds the first WebContext; kill_threshold = 0.0 never
        // terminates the WebProcess so unsaved ECU calibration edits remain safe.
        unsafe {
            let mps = webkit_memory_pressure_settings_new();
            if mps.is_null() {
                return;
            }
            webkit_memory_pressure_settings_set_memory_limit(mps, 384);
            webkit_memory_pressure_settings_set_conservative_threshold(mps, 0.55);
            webkit_memory_pressure_settings_set_strict_threshold(mps, 0.80);
            webkit_memory_pressure_settings_set_kill_threshold(mps, 0.0);
            webkit_memory_pressure_settings_set_poll_interval(mps, 15.0);
            webkit_website_data_manager_set_memory_pressure_settings(mps);
            webkit_memory_pressure_settings_free(mps);
        }
    }

    pub fn tune_webview_instance(window: &WebviewWindow) {
        let _ = window.with_webview(|wv| {
            let view = wv.inner();
            if std::mem::size_of_val(&view) != std::mem::size_of::<*mut c_void>() {
                return;
            }
            // SAFETY: `webkit2gtk::WebView` is a `glib::wrapper!` newtype around a `NonNull<WebKitWebView>`.
            let raw_view = unsafe { *(&view as *const _ as *const *mut c_void) };
            if raw_view.is_null() {
                return;
            }
            unsafe {
                let settings = webkit_web_view_get_settings(raw_view);
                if !settings.is_null() {
                    webkit_settings_set_enable_page_cache(settings, 0);
                }
                let context = webkit_web_view_get_context(raw_view);
                if !context.is_null() {
                    webkit_web_context_set_cache_model(context, WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER);
                }
            }
        });
    }
}

#[cfg(target_os = "windows")]
mod windows_wv2 {
    use std::ffi::c_void;
    use tauri::WebviewWindow;

    #[repr(C)]
    struct ComGuid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }

    // IID_ICoreWebView2_19 from WebView2 SDK (Runtime >= 114.0.1823.32).
    const IID_ICOREWEBVIEW2_19: ComGuid = ComGuid {
        d1: 0x6921_f954,
        d2: 0x79b0,
        d3: 0x437f,
        d4: [0xa9, 0x97, 0xc8, 0x58, 0x11, 0x89, 0x7c, 0x68],
    };

    const SET_MEMORY_USAGE_TARGET_LEVEL_SLOT: usize = 120;

    pub fn set_memory_usage_low(window: &WebviewWindow, low: bool) {
        let _ = window.with_webview(move |wv| {
            let Ok(core) = (unsafe { wv.controller().CoreWebView2() }) else {
                return;
            };
            if std::mem::size_of_val(&core) != std::mem::size_of::<*mut c_void>() {
                return;
            }
            // SAFETY: `ICoreWebView2` is `#[repr(transparent)]` over `IUnknown(NonNull<c_void>)`.
            let core_ptr = unsafe { *(&core as *const _ as *const *mut c_void) };
            if core_ptr.is_null() {
                return;
            }
            unsafe {
                let vtable = *(core_ptr as *const *const *const c_void);
                type QueryInterfaceFn =
                    unsafe extern "system" fn(*mut c_void, *const ComGuid, *mut *mut c_void) -> i32;
                type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
                type SetMemoryUsageFn = unsafe extern "system" fn(*mut c_void, i32) -> i32;

                let qi: QueryInterfaceFn = std::mem::transmute(*vtable);
                let mut wv19: *mut c_void = std::ptr::null_mut();
                let hr = qi(core_ptr, &IID_ICOREWEBVIEW2_19, &mut wv19);
                if hr >= 0 && !wv19.is_null() {
                    let vtable19 = *(wv19 as *const *const *const c_void);
                    let set_level: SetMemoryUsageFn =
                        std::mem::transmute(*vtable19.add(SET_MEMORY_USAGE_TARGET_LEVEL_SLOT));
                    let _ = set_level(wv19, if low { 1 } else { 0 });
                    let release: ReleaseFn = std::mem::transmute(*vtable19.add(2));
                    let _ = release(wv19);
                }
            }
        });
    }
}

/// Applies process-wide WebKitGTK memory pressure thresholds before creating windows.
pub fn configure_process_webview_memory_pressure() {
    #[cfg(target_os = "linux")]
    linux_webkit::configure_process_memory_pressure();
}

/// Applies one-time per-webview memory tuning (e.g. DocumentViewer cache model on Linux).
pub fn apply_webview_low_mem_tuning(_window: &WebviewWindow) {
    #[cfg(target_os = "linux")]
    linux_webkit::tune_webview_instance(_window);
}

/// Hints the OS WebView renderer to enter/leave low-memory target mode cleanly.
pub fn set_webview_memory_usage_low(_window: &WebviewWindow, _low: bool) {
    #[cfg(target_os = "windows")]
    windows_wv2::set_memory_usage_low(_window, _low);
}

#[cfg(test)]
mod tests {
    use super::WEBVIEW_LOW_MEM_ARGS;

    #[test]
    fn webview_low_mem_args_match_tauri_conf_and_preserve_wry_defaults() {
        for flag in [
            "msWebOOUI",
            "msPdfOOUI",
            "msSmartScreenProtection",
            "--renderer-process-limit=2",
            "--disk-cache-size=16777216",
            "--js-flags=--optimize-for-size",
        ] {
            assert!(
                WEBVIEW_LOW_MEM_ARGS.contains(flag),
                "missing expected flag {flag} in WEBVIEW_LOW_MEM_ARGS"
            );
        }

        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("parse tauri.conf.json");
        let conf_args = conf["app"]["windows"][0]["additionalBrowserArgs"]
            .as_str()
            .expect("main window additionalBrowserArgs");
        assert_eq!(
            conf_args, WEBVIEW_LOW_MEM_ARGS,
            "tauri.conf.json and window_manager must share identical browser args for single WebView2 environment reuse"
        );
    }
}
