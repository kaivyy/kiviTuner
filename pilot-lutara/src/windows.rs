use std::cell::RefCell;
use std::io;
use std::rc::Rc;

use lutara::{
    run_cpu_windows_with_placement, ControlsSide, CpuWindow, Rect, ShortcutBinding, ShortcutChord,
    ShortcutMap, ShortcutScope, TextEngine, Ui, WindowAction, WindowChrome, WindowDecorations,
    WindowPlacement, WindowRequest,
};

use crate::app::{
    PilotApp, WindowChromeState, WindowControlsStyle, DETACHED_VIEWS, TOOL_WINDOW_KINDS,
    WINDOW_HEIGHT, WINDOW_WIDTH,
};
use crate::theme::MENU_HEIGHT;
use crate::views::render_scene;

/// Selects native vs frameless custom window decorations so windows that render
/// their own corner controls never display a duplicate OS titlebar.
pub(crate) fn window_decorations_for_id(
    win_id: u64,
    controls_style: WindowControlsStyle,
) -> WindowDecorations {
    let side = match controls_style {
        WindowControlsStyle::LeftTrafficLights => ControlsSide::Left,
        WindowControlsStyle::RightWindowsIcons => ControlsSide::Right,
    };
    match win_id {
        1 => WindowDecorations::Custom(
            WindowChrome::new(u16::from(MENU_HEIGHT))
                .resize_border(6)
                .controls_side(side),
        ),
        2..=13 => {
            WindowDecorations::Custom(WindowChrome::new(40).resize_border(6).controls_side(side))
        }
        _ => WindowDecorations::Native,
    }
}

type ResizeCb = Box<dyn FnMut(Rect, &mut Ui)>;
type PointerCb = Box<dyn FnMut(lutara::Input<'_>, &mut Ui)>;

/// Builds kiviTuner's unified global command shortcut table (Lutara 0.1.0-dev.8 `FB-3`).
pub(crate) fn build_app_shortcuts() -> ShortcutMap {
    ShortcutMap::new()
        .bind(ShortcutBinding::new(
            "open",
            "Open ROM",
            ShortcutChord::primary('o').expect("valid chord"),
        ))
        .bind(ShortcutBinding::new(
            "import",
            "Import Definitions",
            ShortcutChord::primary_shift('o').expect("valid chord"),
        ))
        .bind(ShortcutBinding::new(
            "save",
            "Save Offline Copy",
            ShortcutChord::primary('s').expect("valid chord"),
        ))
        .bind(ShortcutBinding::new(
            "save_as",
            "Save Offline Copy As",
            ShortcutChord::primary_shift('s').expect("valid chord"),
        ))
        .bind(ShortcutBinding::new(
            "search",
            "Search Maps",
            ShortcutChord::primary('f').expect("valid chord"),
        ))
        .bind(ShortcutBinding::new(
            "toggle_explorer",
            "Toggle Map Explorer",
            ShortcutChord::primary('b').expect("valid chord"),
        ))
        .bind(ShortcutBinding::new(
            "preferences",
            "Preferences",
            ShortcutChord::primary(',').expect("valid chord"),
        ))
        .bind(
            ShortcutBinding::new(
                "palette",
                "Command Palette",
                ShortcutChord::primary('k').expect("valid chord"),
            )
            .allow_while_editing(true),
        )
        .bind(ShortcutBinding::new(
            "help",
            "Keyboard Shortcuts",
            ShortcutChord::fn_key(1).expect("F1"),
        ))
        .bind(
            ShortcutBinding::new(
                "undo",
                "Undo",
                ShortcutChord::primary('z').expect("valid chord"),
            )
            .allow_repeat(true),
        )
        .bind(
            ShortcutBinding::new(
                "redo",
                "Redo",
                ShortcutChord::primary_shift('z').expect("valid chord"),
            )
            .alt(ShortcutChord::primary('y').expect("valid chord"))
            .allow_repeat(true),
        )
        .bind(
            ShortcutBinding::new("escape", "Close / Cancel", ShortcutChord::escape())
                .scope(ShortcutScope::Modal)
                .allow_while_editing(true),
        )
}

fn chrome_state_from_ui(ui: &Ui) -> WindowChromeState {
    let ws = ui.window_state();
    WindowChromeState {
        focused: ws.focused,
        maximized: ws.maximized,
        fullscreen: ws.fullscreen,
    }
}

pub(crate) fn dispatch_shortcuts_first(a: &mut PilotApp, ui: &mut Ui) -> (bool, bool) {
    let mut consumed_cmd = false;
    let mut changed = false;
    while let Some(cmd) = ui.take_command_shortcut() {
        consumed_cmd = true;
        changed |= a.handle_command_shortcut(cmd);
    }
    while let Some(sc) = ui.take_shortcut() {
        consumed_cmd = true;
        changed |= a.handle_global_shortcut(sc);
    }
    while let Some(g) = ui.take_gesture() {
        changed |= a.handle_gesture(g);
    }
    (consumed_cmd, changed)
}

pub(crate) fn run_desktop_app(pilot: PilotApp, text: TextEngine, trace: bool) -> io::Result<()> {
    let app = Rc::new(RefCell::new(pilot));
    let text = Rc::new(RefCell::new(text));

    // Main application window (id = 1).
    let mut main_ui = Ui::default();
    main_ui.set_shortcuts(build_app_shortcuts());
    app.borrow()
        .set_measured_view(&mut main_ui, &mut text.borrow_mut());

    let app_m_res = Rc::clone(&app);
    let text_m_res = Rc::clone(&text);
    let mut main_resize = move |bounds: Rect, ui: &mut Ui| {
        let mut a = app_m_res.borrow_mut();
        a.window_state = chrome_state_from_ui(ui);
        if let Some(pos) = ui.window_position() {
            a.record_window_position(1, pos);
        }
        a.resize_no_rebuild(bounds, ui);
        a.set_measured_view(ui, &mut text_m_res.borrow_mut());
    };

    let app_m_ptr = Rc::clone(&app);
    let text_m_ptr = Rc::clone(&text);
    let mut main_pointer = move |input: lutara::Input<'_>, ui: &mut Ui| {
        let mut a = app_m_ptr.borrow_mut();
        if a.handle_pointer(input, ui) {
            a.set_measured_view(ui, &mut text_m_ptr.borrow_mut());
        }
    };

    let app_m_act = Rc::clone(&app);
    let text_m_act = Rc::clone(&text);
    let main_activate = Box::new(move |id, ui: &mut Ui| -> Option<WindowRequest> {
        let mut a = app_m_act.borrow_mut();
        a.window_state = chrome_state_from_ui(ui);
        if let Some(pos) = ui.window_position() {
            a.record_window_position(1, pos);
        }
        let drop_changed = a.handle_dropped_file(ui);
        let (consumed_cmd, sc_changed) = dispatch_shortcuts_first(&mut a, ui);
        let act_changed = if consumed_cmd {
            false
        } else {
            a.activate_no_rebuild(id, ui)
        };
        let wid_changed = a.drain_grid_and_hex_events(ui);
        let poll_changed = a.poll_file_loader();
        let scan_changed = a.poll_scanner_worker();
        let sim_changed = a.poll_hw_sim();
        let hash_changed = a.poll_hash_worker();
        if drop_changed
            || sc_changed
            || act_changed
            || wid_changed
            || poll_changed
            || scan_changed
            || sim_changed
            || hash_changed
        {
            a.set_measured_view(ui, &mut text_m_act.borrow_mut());
        }
        a.take_window_request()
    });

    let app_m_paint = Rc::clone(&app);
    let text_m_paint = Rc::clone(&text);
    let main_paint = Box::new(move |ui: &Ui| {
        let mut a = app_m_paint.borrow_mut();
        let _ = a.poll_file_loader();
        let _ = a.poll_scanner_worker();
        let _ = a.poll_hw_sim();
        let _ = a.poll_hash_worker();
        render_scene(
            ui,
            &mut text_m_paint.borrow_mut(),
            a.active_theme(),
            a.bounds,
        )
    });

    // 12 secondary tool windows (ids 2..=13, opened lazily via Pop Out).
    let mut tool_states = Vec::with_capacity(TOOL_WINDOW_KINDS.len());
    let mut tool_resizes: Vec<ResizeCb> = Vec::with_capacity(TOOL_WINDOW_KINDS.len());
    for &kind in &TOOL_WINDOW_KINDS {
        let [w, h] = kind.default_window_size();
        let slot = Rc::new(RefCell::new((
            Rect::new(0, 0, w as i32, h as i32),
            WindowChromeState::default(),
        )));
        let slot_r = Rc::clone(&slot);
        let app_r = Rc::clone(&app);
        let text_r = Rc::clone(&text);
        tool_resizes.push(Box::new(move |bounds: Rect, ui: &mut Ui| {
            let ws = chrome_state_from_ui(ui);
            *slot_r.borrow_mut() = (bounds, ws);
            let mut a = app_r.borrow_mut();
            if let Some(pos) = ui.window_position() {
                if let Some(win_id) = kind.tool_window_id() {
                    a.record_window_position(win_id, pos);
                }
            }
            ui.set_measured_view(
                a.standalone_modal_view(kind, bounds, ws),
                &mut text_r.borrow_mut(),
            );
        }));
        tool_states.push(slot);
    }

    // 3 detached workspace pop-out views (ids 14..=16) sharing the single PilotApp
    // and authoritative DocumentSession (zero duplicated ROM buffers).
    let mut det_states = Vec::with_capacity(DETACHED_VIEWS.len());
    let mut det_resizes: Vec<ResizeCb> = Vec::with_capacity(DETACHED_VIEWS.len());
    let mut det_pointers: Vec<PointerCb> = Vec::with_capacity(DETACHED_VIEWS.len());
    for &dv in &DETACHED_VIEWS {
        let [w, h] = dv.default_size();
        let slot = Rc::new(RefCell::new((
            Rect::new(0, 0, w as i32, h as i32),
            WindowChromeState::default(),
        )));
        let slot_r = Rc::clone(&slot);
        let app_r = Rc::clone(&app);
        let text_r = Rc::clone(&text);
        det_resizes.push(Box::new(move |bounds: Rect, ui: &mut Ui| {
            let ws = chrome_state_from_ui(ui);
            *slot_r.borrow_mut() = (bounds, ws);
            let mut a = app_r.borrow_mut();
            if let Some(pos) = ui.window_position() {
                a.record_window_position(dv.window_id(), pos);
            }
            ui.set_measured_view(
                a.standalone_detached_view(dv, bounds, ws),
                &mut text_r.borrow_mut(),
            );
        }));
        let slot_ptr = Rc::clone(&slot);
        let app_ptr = Rc::clone(&app);
        let text_ptr = Rc::clone(&text);
        det_pointers.push(Box::new(move |input: lutara::Input<'_>, ui: &mut Ui| {
            let mut a = app_ptr.borrow_mut();
            if a.handle_pointer(input, ui) {
                let (bounds, _) = *slot_ptr.borrow();
                let ws = chrome_state_from_ui(ui);
                ui.set_measured_view(
                    a.standalone_detached_view(dv, bounds, ws),
                    &mut text_ptr.borrow_mut(),
                );
            }
        }));
        det_states.push(slot);
    }

    let mut windows = Vec::with_capacity(1 + TOOL_WINDOW_KINDS.len() + DETACHED_VIEWS.len());
    windows.push(CpuWindow {
        id: 1,
        title: "kiviTuner",
        size: [WINDOW_WIDTH, WINDOW_HEIGHT],
        ui: main_ui,
        open: true,
        resize: &mut main_resize,
        activate: main_activate,
        pointer: Some(&mut main_pointer),
        paint: main_paint,
    });

    for ((&kind, slot), resize_cb) in TOOL_WINDOW_KINDS
        .iter()
        .zip(tool_states.iter())
        .zip(tool_resizes.iter_mut())
    {
        let win_id = kind.tool_window_id().expect("tool window id");
        let size = kind.default_window_size();
        let init_bounds = Rect::new(0, 0, size[0] as i32, size[1] as i32);
        let mut ui = Ui::default();
        ui.set_shortcuts(build_app_shortcuts());
        ui.set_measured_view(
            app.borrow()
                .standalone_modal_view(kind, init_bounds, WindowChromeState::default()),
            &mut text.borrow_mut(),
        );

        let slot_a = Rc::clone(slot);
        let app_a = Rc::clone(&app);
        let text_a = Rc::clone(&text);
        let activate = Box::new(move |id: lutara::ElementId, ui: &mut Ui| {
            let mut a = app_a.borrow_mut();
            if let Some(pos) = ui.window_position() {
                a.record_window_position(win_id, pos);
            }
            let (consumed_cmd, sc_changed) = dispatch_shortcuts_first(&mut a, ui);
            if !consumed_cmd && id.scope() == "modal_controls" {
                match id.key() {
                    "close" => return Some(WindowRequest::Close(win_id)),
                    "minimize" => ui.request_window_action(WindowAction::Minimize),
                    "maximize" => ui.request_window_action(WindowAction::ToggleMaximize),
                    _ => {}
                }
                return None;
            }
            let changed = if consumed_cmd {
                false
            } else {
                a.activate_no_rebuild(id, ui)
            };
            let wid_changed = a.drain_grid_and_hex_events(ui);
            let (bounds, _) = *slot_a.borrow();
            let ws = chrome_state_from_ui(ui);
            *slot_a.borrow_mut() = (bounds, ws);
            ui.set_measured_view(
                a.standalone_modal_view(kind, bounds, ws),
                &mut text_a.borrow_mut(),
            );
            (sc_changed || changed || wid_changed).then_some(WindowRequest::Refresh(1))
        });

        let slot_p = Rc::clone(slot);
        let app_p = Rc::clone(&app);
        let text_p = Rc::clone(&text);
        let paint = Box::new(move |ui: &Ui| {
            let a = app_p.borrow();
            render_scene(
                ui,
                &mut text_p.borrow_mut(),
                a.active_theme(),
                slot_p.borrow().0,
            )
        });

        windows.push(CpuWindow {
            id: win_id,
            title: kind.window_title(),
            size,
            ui,
            open: false,
            resize: &mut **resize_cb,
            activate,
            pointer: None,
            paint,
        });
    }

    for (((&dv, slot), resize_cb), ptr_cb) in DETACHED_VIEWS
        .iter()
        .zip(det_states.iter())
        .zip(det_resizes.iter_mut())
        .zip(det_pointers.iter_mut())
    {
        let win_id = dv.window_id();
        let size = dv.default_size();
        let init_bounds = Rect::new(0, 0, size[0] as i32, size[1] as i32);
        let mut ui = Ui::default();
        ui.set_shortcuts(build_app_shortcuts());
        ui.set_measured_view(
            app.borrow()
                .standalone_detached_view(dv, init_bounds, WindowChromeState::default()),
            &mut text.borrow_mut(),
        );

        let slot_a = Rc::clone(slot);
        let app_a = Rc::clone(&app);
        let text_a = Rc::clone(&text);
        let activate = Box::new(move |id: lutara::ElementId, ui: &mut Ui| {
            let mut a = app_a.borrow_mut();
            if let Some(pos) = ui.window_position() {
                a.record_window_position(win_id, pos);
            }
            let (consumed_cmd, sc_changed) = dispatch_shortcuts_first(&mut a, ui);
            let changed = if consumed_cmd {
                false
            } else {
                a.activate_no_rebuild(id, ui)
            };
            let wid_changed = a.drain_grid_and_hex_events(ui);
            let (bounds, _) = *slot_a.borrow();
            let ws = chrome_state_from_ui(ui);
            *slot_a.borrow_mut() = (bounds, ws);
            ui.set_measured_view(
                a.standalone_detached_view(dv, bounds, ws),
                &mut text_a.borrow_mut(),
            );
            (sc_changed || changed || wid_changed).then_some(WindowRequest::Refresh(1))
        });

        let slot_p = Rc::clone(slot);
        let app_p = Rc::clone(&app);
        let text_p = Rc::clone(&text);
        let paint = Box::new(move |ui: &Ui| {
            let a = app_p.borrow();
            render_scene(
                ui,
                &mut text_p.borrow_mut(),
                a.active_theme(),
                slot_p.borrow().0,
            )
        });

        windows.push(CpuWindow {
            id: win_id,
            title: dv.title(),
            size,
            ui,
            open: false,
            resize: &mut **resize_cb,
            activate,
            pointer: Some(&mut **ptr_cb),
            paint,
        });
    }

    let placed_windows: Vec<(CpuWindow<'_>, WindowPlacement)> = {
        let a = app.borrow();
        let controls_style = a.controls_style;
        windows
            .into_iter()
            .map(|w| {
                let decorations = window_decorations_for_id(w.id, controls_style);
                let placement = match a.saved_window_position(w.id) {
                    Some(pos) => WindowPlacement::new()
                        .decorations(decorations)
                        .position(pos),
                    None => WindowPlacement::new().decorations(decorations),
                };
                (w, placement)
            })
            .collect()
    };
    run_cpu_windows_with_placement(placed_windows, trace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_decorations_prevent_duplicate_os_titlebars() {
        match window_decorations_for_id(1, WindowControlsStyle::RightWindowsIcons) {
            WindowDecorations::Custom(c) => {
                assert_eq!(c.titlebar_height, u16::from(MENU_HEIGHT));
                assert_eq!(c.controls_side, ControlsSide::Right);
                assert_eq!(c.resize_border, 6);
            }
            other => panic!("expected Custom main chrome, got {other:?}"),
        }
        match window_decorations_for_id(2, WindowControlsStyle::LeftTrafficLights) {
            WindowDecorations::Custom(c) => {
                assert_eq!(c.controls_side, ControlsSide::Left);
            }
            other => panic!("expected Custom tool chrome, got {other:?}"),
        }
        assert!(matches!(
            window_decorations_for_id(14, WindowControlsStyle::RightWindowsIcons),
            WindowDecorations::Native
        ));
    }
}
