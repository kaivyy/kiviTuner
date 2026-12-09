//! Native macOS global menu bar builder and canonical menu-action registry.
//!
//! On macOS (`#[cfg(target_os = "macos")]`), attaches the application menu to the
//! OS top bar next to the Apple icon and dispatches leaf action IDs to the active
//! workspace via [`NATIVE_MENU_EVENT`]. Windows, Linux, and Web builds continue to
//! render menus inside [`KiviMenuBar`].

use serde::Serialize;
use tauri::{
    menu::{Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    AppHandle, Wry,
};

pub const NATIVE_MENU_EVENT: &str = "kivituner:native-menu";
pub const NATIVE_FILES_EVENT: &str = "kivituner:native-files-selected";

#[derive(Debug, Clone, Serialize)]
pub struct NativeFilesSelectedPayload {
    pub action: String,
    pub paths: Vec<String>,
    pub text_content: Option<String>,
}

pub const NATIVE_MENU_IDS: &[&str] = &[
    "app.about",
    "app.check-updates",
    "help.guide",
    "help.shortcuts",
    "help.reset-settings",
    "file.open-rom",
    "file.open-rom-tab",
    "file.smart-import",
    "file.compare-tabs",
    "file.save",
    "file.save-as",
    "file.export-csv",
    "file.export-report",
    "file.close-rom",
    "edit.undo",
    "edit.redo",
    "edit.cell-math",
    "edit.smooth-3x3",
    "edit.interp-2d",
    "edit.revert",
    "def.load-xdf",
    "def.unload-xdf",
    "def.verify-definitions",
    "def.port-definitions",
    "def.import-json",
    "def.save-json",
    "def.new-table",
    "def.new-scalar",
    "view.table",
    "view.split-3d",
    "view.split-wave",
    "view.waveform",
    "view.full-3d",
    "view.memory-map",
    "view.toggle-split",
    "view.command-palette",
    "view.toggle-theme",
    "view.reset-layout",
    "rev.scanner",
    "rev.diff",
    "rev.verify-checksum",
    "rev.fix-checksum",
    "rev.workbench",
    "ecu.connect",
    "ecu.disconnect",
    "ecu.flash",
    "ecu.telemetry",
    "ecu.autotune",
    "ecu.catalogue",
];

/// Returns `true` when `id` corresponds to a frontend-handled menu command.
pub fn is_known_menu_id(id: &str) -> bool {
    NATIVE_MENU_IDS.contains(&id)
}

/// Returns `(panel_title, allow_multiple)` for macOS native file-picker menu actions.
pub fn macos_file_dialog_spec(id: &str) -> Option<(&'static str, bool)> {
    match id {
        "file.open-rom" => Some(("Open ROM...", false)),
        "file.open-rom-tab" => Some(("Open ROM Tab...", false)),
        "file.smart-import" => Some(("Smart Open / Import ECU Files...", true)),
        "def.load-xdf" => Some(("Load XDF / XML Definition...", false)),
        "def.import-json" => Some(("Import .kivi.json Definitions...", false)),
        _ => None,
    }
}

/// Returns `true` when clicking the macOS global menu bar item should open an OS `NSOpenPanel`
/// directly so WKWebView does not block programmatic `<input type="file">.click()` without user activation.
pub fn is_native_file_dialog_action(id: &str) -> bool {
    macos_file_dialog_spec(id).is_some()
}

#[cfg(target_os = "macos")]
mod macos_open_panel {
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_void};

    #[cfg(target_arch = "aarch64")]
    type ObjcBool = bool;
    #[cfg(not(target_arch = "aarch64"))]
    type ObjcBool = i8;

    #[cfg(target_arch = "aarch64")]
    #[inline]
    fn to_objc_bool(v: bool) -> ObjcBool {
        v
    }

    #[cfg(not(target_arch = "aarch64"))]
    #[inline]
    fn to_objc_bool(v: bool) -> ObjcBool {
        if v {
            1
        } else {
            0
        }
    }

    #[link(name = "objc", kind = "dylib")]
    #[link(name = "AppKit", kind = "framework")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    struct AutoreleasePoolGuard(*mut c_void);
    impl Drop for AutoreleasePoolGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { objc_autoreleasePoolPop(self.0) };
            }
        }
    }

    #[inline]
    unsafe fn sel(name: &[u8]) -> *const c_void {
        sel_registerName(name.as_ptr().cast::<c_char>())
    }

    #[inline]
    unsafe fn msg0_ptr(obj: *mut c_void, selector: *const c_void) -> *mut c_void {
        type Fn = unsafe extern "C" fn(*mut c_void, *const c_void) -> *mut c_void;
        let f = std::mem::transmute::<*const (), Fn>(objc_msgSend as *const ());
        f(obj, selector)
    }

    #[inline]
    unsafe fn msg1_bool(obj: *mut c_void, selector: *const c_void, val: ObjcBool) {
        type Fn = unsafe extern "C" fn(*mut c_void, *const c_void, ObjcBool);
        let f = std::mem::transmute::<*const (), Fn>(objc_msgSend as *const ());
        f(obj, selector, val);
    }

    #[inline]
    unsafe fn msg1_ptr(obj: *mut c_void, selector: *const c_void, arg: *mut c_void) {
        type Fn = unsafe extern "C" fn(*mut c_void, *const c_void, *mut c_void);
        let f = std::mem::transmute::<*const (), Fn>(objc_msgSend as *const ());
        f(obj, selector, arg);
    }

    #[inline]
    unsafe fn msg1_cstr_ptr(
        obj: *mut c_void,
        selector: *const c_void,
        arg: *const c_char,
    ) -> *mut c_void {
        type Fn = unsafe extern "C" fn(*mut c_void, *const c_void, *const c_char) -> *mut c_void;
        let f = std::mem::transmute::<*const (), Fn>(objc_msgSend as *const ());
        f(obj, selector, arg)
    }

    #[inline]
    unsafe fn msg0_isize(obj: *mut c_void, selector: *const c_void) -> isize {
        type Fn = unsafe extern "C" fn(*mut c_void, *const c_void) -> isize;
        let f = std::mem::transmute::<*const (), Fn>(objc_msgSend as *const ());
        f(obj, selector)
    }

    #[inline]
    unsafe fn msg0_usize(obj: *mut c_void, selector: *const c_void) -> usize {
        type Fn = unsafe extern "C" fn(*mut c_void, *const c_void) -> usize;
        let f = std::mem::transmute::<*const (), Fn>(objc_msgSend as *const ());
        f(obj, selector)
    }

    #[inline]
    unsafe fn msg1_usize_ptr(
        obj: *mut c_void,
        selector: *const c_void,
        idx: usize,
    ) -> *mut c_void {
        type Fn = unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> *mut c_void;
        let f = std::mem::transmute::<*const (), Fn>(objc_msgSend as *const ());
        f(obj, selector, idx)
    }

    #[inline]
    unsafe fn msg0_cstr(obj: *mut c_void, selector: *const c_void) -> *const c_char {
        type Fn = unsafe extern "C" fn(*mut c_void, *const c_void) -> *const c_char;
        let f = std::mem::transmute::<*const (), Fn>(objc_msgSend as *const ());
        f(obj, selector)
    }

    /// Presents a synchronous Cocoa `NSOpenPanel` on the AppKit main thread.
    pub fn pick_files(title: &str, multiple: bool) -> Vec<String> {
        const NS_MODAL_RESPONSE_OK: isize = 1;
        unsafe {
            let _pool = AutoreleasePoolGuard(objc_autoreleasePoolPush());
            let panel_cls = objc_getClass(b"NSOpenPanel\0".as_ptr().cast::<c_char>());
            if panel_cls.is_null() {
                return Vec::new();
            }
            let panel = msg0_ptr(panel_cls, sel(b"openPanel\0"));
            if panel.is_null() {
                return Vec::new();
            }
            msg1_bool(panel, sel(b"setCanChooseFiles:\0"), to_objc_bool(true));
            msg1_bool(
                panel,
                sel(b"setCanChooseDirectories:\0"),
                to_objc_bool(false),
            );
            msg1_bool(
                panel,
                sel(b"setAllowsMultipleSelection:\0"),
                to_objc_bool(multiple),
            );
            if let Ok(title_cstr) = CString::new(title) {
                let ns_string_cls = objc_getClass(b"NSString\0".as_ptr().cast::<c_char>());
                if !ns_string_cls.is_null() {
                    let ns_title = msg1_cstr_ptr(
                        ns_string_cls,
                        sel(b"stringWithUTF8String:\0"),
                        title_cstr.as_ptr(),
                    );
                    if !ns_title.is_null() {
                        msg1_ptr(panel, sel(b"setTitle:\0"), ns_title);
                    }
                }
            }
            let response = msg0_isize(panel, sel(b"runModal\0"));
            if response != NS_MODAL_RESPONSE_OK {
                return Vec::new();
            }
            let urls = msg0_ptr(panel, sel(b"URLs\0"));
            if urls.is_null() {
                return Vec::new();
            }
            let count = msg0_usize(urls, sel(b"count\0"));
            let mut out = Vec::with_capacity(count);
            let sel_obj_at = sel(b"objectAtIndex:\0");
            let sel_path = sel(b"path\0");
            let sel_utf8 = sel(b"UTF8String\0");
            for idx in 0..count {
                let url = msg1_usize_ptr(urls, sel_obj_at, idx);
                if url.is_null() {
                    continue;
                }
                let ns_path = msg0_ptr(url, sel_path);
                if ns_path.is_null() {
                    continue;
                }
                let raw = msg0_cstr(ns_path, sel_utf8);
                if raw.is_null() {
                    continue;
                }
                out.push(CStr::from_ptr(raw).to_string_lossy().into_owned());
            }
            out
        }
    }
}

/// Schedules a native `NSOpenPanel` on macOS after `NSMenu` closes and emits selected paths.
#[cfg(target_os = "macos")]
pub fn dispatch_macos_file_dialog(app: &AppHandle, id: &str) {
    let Some((title, multiple)) = macos_file_dialog_spec(id) else {
        return;
    };
    let action_id = id.to_string();
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        use tauri::Emitter;
        let paths = macos_open_panel::pick_files(title, multiple);
        if paths.is_empty() {
            return;
        }
        let text_content = if action_id == "def.import-json" {
            crate::commands::read_bounded_file_bytes(
                &paths[0],
                crate::commands::MAX_FILE_READ_BYTES,
            )
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
        } else {
            None
        };
        let _ = app_handle.emit(
            NATIVE_FILES_EVENT,
            NativeFilesSelectedPayload {
                action: action_id,
                paths,
                text_content,
            },
        );
    });
}

fn action_item(
    app: &AppHandle,
    id: &str,
    label: &str,
    accel: Option<&str>,
) -> tauri::Result<tauri::menu::MenuItem<Wry>> {
    let mut b = MenuItemBuilder::with_id(id, label);
    if let Some(key) = accel {
        b = b.accelerator(key);
    }
    b.build(app)
}

/// Builds the full macOS native application menu hierarchy for the OS global top bar.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn build_macos_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let app_menu = SubmenuBuilder::new(app, "kiviTuner")
        .item(&action_item(app, "app.about", "About kiviTuner", None)?)
        .item(&action_item(app, "app.check-updates", "Check for Updates...", None)?)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;

    let file_menu = SubmenuBuilder::new(app, "File")
        .item(&action_item(app, "file.open-rom", "Open ROM...", Some("CmdOrCtrl+O"))?)
        .item(&action_item(app, "file.open-rom-tab", "Open ROM Tab...", Some("CmdOrCtrl+T"))?)
        .item(&action_item(app, "file.smart-import", "Smart Open / Import File...", Some("CmdOrCtrl+Shift+O"))?)
        .item(&action_item(app, "file.compare-tabs", "Compare Open ROM Tabs...", None)?)
        .separator()
        .item(&action_item(app, "file.save", "Save ROM", Some("CmdOrCtrl+S"))?)
        .item(&action_item(app, "file.save-as", "Save ROM As...", Some("CmdOrCtrl+Shift+S"))?)
        .separator()
        .item(&action_item(app, "file.export-csv", "Export CSV / Deltas...", None)?)
        .item(&action_item(app, "file.export-report", "Export Calibration Report...", None)?)
        .separator()
        .item(&action_item(app, "file.close-rom", "Close ROM", None)?)
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .item(&action_item(app, "edit.undo", "Undo Calibration Edit", None)?)
        .item(&action_item(app, "edit.redo", "Redo Calibration Edit", None)?)
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .separator()
        .item(&action_item(app, "edit.cell-math", "Cell Math / Percentage...", None)?)
        .item(&action_item(app, "edit.smooth-3x3", "Smooth 3x3 Selection", None)?)
        .item(&action_item(app, "edit.interp-2d", "Bilinear Interpolate Selection", None)?)
        .item(&action_item(app, "edit.revert", "Revert to Stock Baseline", None)?)
        .build()?;

    let def_menu = SubmenuBuilder::new(app, "Definition")
        .item(&action_item(app, "def.load-xdf", "Load XDF / XML...", Some("CmdOrCtrl+D"))?)
        .item(&action_item(app, "def.unload-xdf", "Unload Definitions (Keep ROM)", None)?)
        .item(&action_item(app, "def.verify-definitions", "Verify Active Definitions", None)?)
        .item(&action_item(app, "def.port-definitions", "Port Definitions Across ROMs...", None)?)
        .item(&action_item(app, "def.import-json", "Import .kivi.json...", None)?)
        .item(&action_item(app, "def.save-json", "Save .kivi.json...", None)?)
        .separator()
        .item(&action_item(app, "def.new-table", "Create New Table 2D/3D", None)?)
        .item(&action_item(app, "def.new-scalar", "Create 1x1 Scalar", None)?)
        .build()?;

    let view_menu = SubmenuBuilder::new(app, "View")
        .item(&action_item(app, "view.table", "Standard 2D", None)?)
        .item(&action_item(app, "view.split-3d", "Split 2D+3D", Some("CmdOrCtrl+\\"))?)
        .item(&action_item(app, "view.split-wave", "Split 2D+Waveform", None)?)
        .item(&action_item(app, "view.waveform", "Full Waveform", None)?)
        .item(&action_item(app, "view.full-3d", "Full 3D", None)?)
        .item(&action_item(app, "view.memory-map", "ROM Memory Map", None)?)
        .separator()
        .item(&action_item(app, "view.toggle-split", "Toggle Split Pane", None)?)
        .item(&action_item(app, "view.command-palette", "Command Palette...", Some("CmdOrCtrl+K"))?)
        .item(&action_item(app, "view.toggle-theme", "Toggle Carbon Dark / Lab Light", None)?)
        .item(&action_item(app, "view.reset-layout", "Reset Workspace Layout", None)?)
        .build()?;

    let reverse_menu = SubmenuBuilder::new(app, "Reverse")
        .item(&action_item(app, "rev.scanner", "Heuristic Auto-Scan", Some("CmdOrCtrl+F"))?)
        .item(&action_item(app, "rev.diff", "Binary Diff...", Some("CmdOrCtrl+B"))?)
        .separator()
        .item(&action_item(app, "rev.verify-checksum", "Verify Checksum", None)?)
        .item(&action_item(app, "rev.fix-checksum", "Auto-Fix Checksum", None)?)
        .separator()
        .item(&action_item(app, "rev.workbench", "Calibration Workbench", Some("CmdOrCtrl+Shift+W"))?)
        .build()?;

    let ecu_menu = SubmenuBuilder::new(app, "ECU")
        .item(&action_item(app, "ecu.connect", "Connect ECU", None)?)
        .item(&action_item(app, "ecu.disconnect", "Disconnect ECU", None)?)
        .separator()
        .item(&action_item(app, "ecu.flash", "Read / Write Flash...", None)?)
        .item(&action_item(app, "ecu.telemetry", "Telemetry Dashboard (20Hz)", None)?)
        .item(&action_item(app, "ecu.autotune", "AFR Auto-Tune Assistant", None)?)
        .item(&action_item(app, "ecu.catalogue", "Reference Catalogue...", None)?)
        .build()?;

    let window_menu = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .fullscreen()
        .build()?;

    let help_menu = SubmenuBuilder::new(app, "Help")
        .item(&action_item(app, "help.guide", "How to Use", None)?)
        .item(&action_item(app, "help.shortcuts", "Keyboard Shortcuts", Some("CmdOrCtrl+/"))?)
        .item(&action_item(app, "app.check-updates", "Check for Updates...", None)?)
        .separator()
        .item(&action_item(app, "help.reset-settings", "Reset UI Settings", None)?)
        .item(&action_item(app, "app.about", "About kiviTuner", None)?)
        .build()?;

    MenuBuilder::new(app)
        .items(&[
            &app_menu,
            &file_menu,
            &edit_menu,
            &def_menu,
            &view_menu,
            &reverse_menu,
            &ecu_menu,
            &window_menu,
            &help_menu,
        ])
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn native_menu_ids_are_unique_non_empty_and_recognized() {
        let mut seen = HashSet::new();
        for &id in NATIVE_MENU_IDS {
            assert!(!id.trim().is_empty(), "menu ID must not be empty");
            assert!(seen.insert(id), "duplicate menu ID: {id}");
            assert!(is_known_menu_id(id));
        }
        assert!(!is_known_menu_id("unknown.menu.action"));
    }

    #[test]
    fn native_file_dialog_specs_cover_all_open_actions() {
        assert_eq!(macos_file_dialog_spec("file.open-rom"), Some(("Open ROM...", false)));
        assert_eq!(
            macos_file_dialog_spec("file.open-rom-tab"),
            Some(("Open ROM Tab...", false))
        );
        assert_eq!(
            macos_file_dialog_spec("file.smart-import"),
            Some(("Smart Open / Import ECU Files...", true))
        );
        assert!(is_native_file_dialog_action("def.load-xdf"));
        assert!(is_native_file_dialog_action("def.import-json"));
        assert!(!is_native_file_dialog_action("file.compare-tabs"));
        assert!(!is_native_file_dialog_action("edit.undo"));
    }
}
