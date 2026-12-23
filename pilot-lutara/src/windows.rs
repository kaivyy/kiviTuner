use std::cell::RefCell;
use std::io;
use std::rc::Rc;

use lutara::{
    run_cpu_windows, ControlsSide, CpuWindow, Rect, TextEngine, Ui, WindowAction, WindowChrome,
    WindowDecorations, WindowRequest, WindowState,
};

use crate::app::{PilotApp, WindowControlsStyle, TOOL_WINDOW_KINDS, WINDOW_HEIGHT, WINDOW_WIDTH};
use crate::theme;
use crate::views::render_scene;

fn controls_side() -> ControlsSide {
    match WindowControlsStyle::for_target_os() {
        WindowControlsStyle::LeftTrafficLights => ControlsSide::Left,
        WindowControlsStyle::RightWindowsIcons => ControlsSide::Right,
    }
}

type ResizeCb = Box<dyn FnMut(Rect, &mut Ui)>;

pub(crate) fn run_desktop_app(pilot: PilotApp, text: TextEngine, trace: bool) -> io::Result<()> {
    let app = Rc::new(RefCell::new(pilot));
    let text = Rc::new(RefCell::new(text));
    let side = controls_side();

    // Main application window (id = 1).
    let mut main_ui = Ui::default();
    app.borrow()
        .set_measured_view(&mut main_ui, &mut text.borrow_mut());

    let app_m_res = Rc::clone(&app);
    let text_m_res = Rc::clone(&text);
    let mut main_resize = move |bounds: Rect, ui: &mut Ui| {
        let mut a = app_m_res.borrow_mut();
        a.sync_window_state(ui.window_state());
        a.resize(bounds, ui);
        a.set_measured_view(ui, &mut text_m_res.borrow_mut());
    };

    let app_m_ptr = Rc::clone(&app);
    let text_m_ptr = Rc::clone(&text);
    let mut main_pointer = move |input: lutara::Input<'_>, ui: &mut Ui| {
        if app_m_ptr.borrow_mut().handle_pointer(input, ui) {
            app_m_ptr
                .borrow()
                .set_measured_view(ui, &mut text_m_ptr.borrow_mut());
        }
    };

    let app_m_act = Rc::clone(&app);
    let text_m_act = Rc::clone(&text);
    let main_activate = Box::new(move |id, ui: &mut Ui| -> Option<WindowRequest> {
        let mut a = app_m_act.borrow_mut();
        if a.activate(id, ui) {
            a.set_measured_view(ui, &mut text_m_act.borrow_mut());
        }
        a.take_window_request()
    });

    let app_m_paint = Rc::clone(&app);
    let text_m_paint = Rc::clone(&text);
    let main_paint = Box::new(move |ui: &Ui| {
        let a = app_m_paint.borrow();
        render_scene(
            ui,
            &mut text_m_paint.borrow_mut(),
            a.active_theme(),
            a.bounds,
        )
    });

    // 12 secondary frameless OS tool windows (ids 2..=13, opened lazily via Pop Out).
    let mut tool_states = Vec::with_capacity(TOOL_WINDOW_KINDS.len());
    let mut tool_resizes: Vec<ResizeCb> = Vec::with_capacity(TOOL_WINDOW_KINDS.len());
    for &kind in &TOOL_WINDOW_KINDS {
        let [w, h] = kind.default_window_size();
        let slot = Rc::new(RefCell::new((
            Rect::new(0, 0, w as i32, h as i32),
            WindowState::default(),
        )));
        let slot_r = Rc::clone(&slot);
        let app_r = Rc::clone(&app);
        let text_r = Rc::clone(&text);
        tool_resizes.push(Box::new(move |bounds: Rect, ui: &mut Ui| {
            let ws = ui.window_state();
            *slot_r.borrow_mut() = (bounds, ws);
            let a = app_r.borrow();
            ui.set_measured_view(
                a.standalone_modal_view(kind, bounds, ws),
                &mut text_r.borrow_mut(),
            );
        }));
        tool_states.push(slot);
    }

    let mut windows = Vec::with_capacity(1 + TOOL_WINDOW_KINDS.len());
    windows.push(CpuWindow {
        id: 1,
        title: "kiviTuner",
        size: [WINDOW_WIDTH, WINDOW_HEIGHT],
        decorations: WindowDecorations::Custom(
            WindowChrome::new(theme::MENU_HEIGHT)
                .resize_border(6)
                .controls_side(side),
        ),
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
        ui.set_measured_view(
            app.borrow()
                .standalone_modal_view(kind, init_bounds, WindowState::default()),
            &mut text.borrow_mut(),
        );

        let slot_a = Rc::clone(slot);
        let app_a = Rc::clone(&app);
        let text_a = Rc::clone(&text);
        let activate = Box::new(move |id: lutara::ElementId, ui: &mut Ui| {
            if id.scope() == "modal_controls" {
                match id.key() {
                    "close" => ui.request_window_action(WindowAction::Close),
                    "minimize" => ui.request_window_action(WindowAction::Minimize),
                    "maximize" => ui.request_window_action(WindowAction::ToggleMaximize),
                    _ => {}
                }
                return None;
            }
            let mut a = app_a.borrow_mut();
            let changed = a.activate(id, ui);
            let (bounds, ws) = *slot_a.borrow();
            ui.set_measured_view(
                a.standalone_modal_view(kind, bounds, ws),
                &mut text_a.borrow_mut(),
            );
            changed.then_some(WindowRequest::Refresh(1))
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
            decorations: WindowDecorations::Custom(
                WindowChrome::new(36).resize_border(6).controls_side(side),
            ),
            ui,
            open: false,
            resize: &mut **resize_cb,
            activate,
            pointer: None,
            paint,
        });
    }

    run_cpu_windows(windows, trace)
}
