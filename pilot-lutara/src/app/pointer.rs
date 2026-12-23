use lutara::{Input, Rect, Ui};

use super::{DragTarget, PilotApp, RightDock};
use crate::surface3d;
use crate::theme::{
    MENU_HEIGHT, RAIL_WIDTH, ROM_STRIP_HEIGHT, STATUS_HEIGHT, TAB_BAR_HEIGHT, VIEWBAR_HEIGHT,
    WORKSPACE_INSET,
};

fn contains(r: Rect, x: i32, y: i32) -> bool {
    let [l, t, ri, b] = r.edges();
    x >= l && x < ri && y >= t && y < b
}

fn find_bounds_by_scope(ui: &Ui, scope: &str) -> Option<Rect> {
    let mut out: Option<Rect> = None;
    for node in ui.semantics() {
        if node.id.scope() == scope {
            let r = node.bounds;
            out = Some(match out {
                None => r,
                Some(prev) => {
                    let [l0, t0, r0, b0] = prev.edges();
                    let [l1, t1, r1, b1] = r.edges();
                    Rect::new(
                        l0.min(l1),
                        t0.min(t1),
                        r0.max(r1) - l0.min(l1),
                        b0.max(b1) - t0.min(t1),
                    )
                }
            });
        }
    }
    out
}

fn find_bounds_by_key(ui: &Ui, key: &str) -> Option<Rect> {
    ui.semantics().find(|n| n.id.key() == key).map(|n| n.bounds)
}

fn hits_3d_hud(ui: &Ui, x: i32, y: i32) -> bool {
    for scope in [
        "surface_hud",
        "surface_cam_pop",
        "surface_opt_pop",
        "op_modes",
        "op_ov",
        "op_pal1",
        "op_pal2",
        "op_z",
        "surface_zoom",
    ] {
        if find_bounds_by_scope(ui, scope).is_some_and(|r| contains(r, x, y)) {
            return true;
        }
    }
    false
}

impl PilotApp {
    /// Observe pointer & wheel events for direct 3D orbit/pan/zoom/pick, split-pane
    /// resize handles, and waveform drag-panning. Returns `true` only when visible
    /// state changed, guaranteeing zero idle redraws on ordinary cursor hover.
    pub fn handle_pointer(&mut self, input: Input<'_>, ui: &Ui) -> bool {
        if self.open_menu.is_some() || self.active_modal.is_some() {
            self.drag_target = DragTarget::None;
            return false;
        }

        match input {
            Input::PointerDown { x, y } => {
                if let Some(mr) = find_bounds_by_key(ui, "matrix") {
                    if contains(mr, x, y) {
                        let now = std::time::Instant::now();
                        let is_dbl = self.last_grid_click.is_some_and(|(lx, ly, lt)| {
                            (x - lx).abs() <= 4
                                && (y - ly).abs() <= 4
                                && now.duration_since(lt) <= std::time::Duration::from_millis(400)
                        });
                        if is_dbl {
                            self.last_grid_click = None;
                            if let Some(target) = ui
                                .semantics()
                                .find(|n| n.id.key() == "matrix")
                                .map(|n| n.target)
                            {
                                // Double-click activates native inline cell editing in DataGrid.
                                let _ = target;
                                return false;
                            }
                        } else {
                            self.last_grid_click = Some((x, y, now));
                        }
                    }
                }

                // Split-pane & dock edge resize handles take priority.
                let (vw, _) = self.viewport_size();
                let compact = vw < 768;
                if !compact && self.explorer_open {
                    let exp_edge = i32::from(RAIL_WIDTH + 1 + self.explorer_width.clamp(200, 420));
                    if (x - exp_edge).abs() <= 4 {
                        self.drag_target = DragTarget::ExplorerEdge;
                        return false;
                    }
                }
                if !compact && self.right_dock != RightDock::None {
                    let ins_edge =
                        i32::from(vw.saturating_sub(self.inspector_width.clamp(240, 420)));
                    if (x - ins_edge).abs() <= 4 {
                        self.drag_target = DragTarget::InspectorEdge;
                        return false;
                    }
                }
                if let Some(h) = find_bounds_by_key(ui, "split_3d_handle") {
                    if contains(h, x, y) {
                        let rail_w = if compact { 0 } else { i32::from(RAIL_WIDTH) };
                        let exp_w = if !compact && self.explorer_open {
                            i32::from(self.explorer_width.clamp(200, 420))
                        } else {
                            0
                        };
                        let right_w = if !compact && self.right_dock != RightDock::None {
                            i32::from(self.inspector_width.clamp(240, 420))
                        } else {
                            0
                        };
                        let dividers = i32::from(!compact)
                            + i32::from(!compact && self.explorer_open)
                            + i32::from(!compact && self.right_dock != RightDock::None);
                        let inset = i32::from(WORKSPACE_INSET);
                        let container_left = rail_w + exp_w + dividers + inset;
                        let container_w =
                            (i32::from(vw) - rail_w - exp_w - right_w - dividers - inset * 2)
                                .max(200);
                        self.drag_target = DragTarget::Split3D {
                            container_left,
                            container_w,
                        };
                        return false;
                    }
                }
                if let Some(h) = find_bounds_by_key(ui, "split_wave_handle") {
                    if contains(h, x, y) {
                        let (_, vh) = self.viewport_size();
                        let inset = i32::from(WORKSPACE_INSET);
                        let container_top = i32::from(
                            MENU_HEIGHT + ROM_STRIP_HEIGHT + TAB_BAR_HEIGHT + VIEWBAR_HEIGHT + 2,
                        ) + inset;
                        let container_h =
                            (i32::from(vh) - container_top - i32::from(STATUS_HEIGHT + 1) - inset)
                                .max(200);
                        self.drag_target = DragTarget::SplitWave {
                            container_top,
                            container_h,
                        };
                        return false;
                    }
                }

                // Never steal clicks meant for floating 3D HUD controls or popovers.
                if hits_3d_hud(ui, x, y) {
                    return false;
                }

                if let Some(sr) = find_bounds_by_key(ui, "surface_3d") {
                    if contains(sr, x, y) {
                        let closed_pop = self.surface_3d.popover.take().is_some();
                        self.drag_target = DragTarget::Surface3D {
                            start_x: x,
                            start_y: y,
                            last_x: x,
                            last_y: y,
                            moved: false,
                        };
                        return closed_pop;
                    }
                }

                if self.waveform.pan_mode {
                    if let Some(wr) = find_bounds_by_key(ui, "binary_trace") {
                        if contains(wr, x, y) {
                            let [l, _, r, _] = wr.edges();
                            self.drag_target = DragTarget::WaveformPan {
                                last_x: x,
                                start_offset: self.waveform.offset,
                                plot_w: (r - l - 64).max(80),
                            };
                            return false;
                        }
                    }
                }

                false
            }
            Input::PointerMove { x, y } => match self.drag_target {
                DragTarget::None => false,
                DragTarget::Surface3D {
                    start_x,
                    start_y,
                    last_x,
                    last_y,
                    moved,
                } => {
                    let dx = x - last_x;
                    let dy = y - last_y;
                    if dx == 0 && dy == 0 {
                        return false;
                    }
                    let dist = ((x - start_x) as f64).hypot((y - start_y) as f64);
                    let now_moved = moved || dist > 2.0;
                    self.drag_target = DragTarget::Surface3D {
                        start_x,
                        start_y,
                        last_x: x,
                        last_y: y,
                        moved: now_moved,
                    };
                    if now_moved {
                        if self.surface_3d.pan_mode {
                            self.surface_3d.pan(f64::from(dx), f64::from(dy));
                        } else {
                            self.surface_3d.orbit(f64::from(dx), f64::from(dy));
                        }
                        return true;
                    }
                    false
                }
                DragTarget::ExplorerEdge => {
                    let next = (x - i32::from(RAIL_WIDTH + 1)).clamp(200, 420) as u16;
                    if next != self.explorer_width {
                        self.explorer_width = next;
                        return true;
                    }
                    false
                }
                DragTarget::InspectorEdge => {
                    let (vw, _) = self.viewport_size();
                    let next = (i32::from(vw) - x).clamp(240, 420) as u16;
                    if next != self.inspector_width {
                        self.inspector_width = next;
                        return true;
                    }
                    false
                }
                DragTarget::Split3D {
                    container_left,
                    container_w,
                } => {
                    let ratio =
                        ((x - container_left) as f32 / container_w.max(1) as f32).clamp(0.28, 0.72);
                    if (ratio - self.split_3d_ratio).abs() > 0.002 {
                        self.split_3d_ratio = ratio;
                        return true;
                    }
                    false
                }
                DragTarget::SplitWave {
                    container_top,
                    container_h,
                } => {
                    let ratio =
                        ((y - container_top) as f32 / container_h.max(1) as f32).clamp(0.30, 0.72);
                    if (ratio - self.split_wave_ratio).abs() > 0.002 {
                        self.split_wave_ratio = ratio;
                        return true;
                    }
                    false
                }
                DragTarget::WaveformPan {
                    last_x,
                    start_offset,
                    plot_w,
                } => {
                    let dx = x - last_x;
                    if dx == 0 {
                        return false;
                    }
                    let len = self.session.shadow().len();
                    let span = self.waveform.range(len).len();
                    let delta_bytes =
                        (-(dx as f64) * span as f64 / plot_w.max(1) as f64).round() as isize;
                    let next = (start_offset as isize + delta_bytes)
                        .clamp(0, len.saturating_sub(span) as isize)
                        as usize;
                    self.drag_target = DragTarget::WaveformPan {
                        last_x: x,
                        start_offset: next,
                        plot_w,
                    };
                    let aligned = next & !1;
                    if aligned != self.waveform.offset {
                        self.waveform.offset = aligned;
                        return true;
                    }
                    false
                }
            },
            Input::PointerUp { x, y } => {
                let prev = self.drag_target;
                self.drag_target = DragTarget::None;
                if matches!(
                    prev,
                    DragTarget::ExplorerEdge
                        | DragTarget::InspectorEdge
                        | DragTarget::Split3D { .. }
                        | DragTarget::SplitWave { .. }
                ) {
                    self.persist_workspace();
                }
                if let DragTarget::Surface3D { moved: false, .. } = prev {
                    if let Some(sr) = find_bounds_by_key(ui, "surface_3d") {
                        if contains(sr, x, y) {
                            let grid = surface3d::extract_3d_grid(
                                &self.session,
                                self.selected_map,
                                self.matrix_compare,
                            );
                            let picked =
                                surface3d::pick_closest_cell(&grid, &self.surface_3d, sr, x, y);
                            if picked != self.surface_3d.selected_cell {
                                self.surface_3d.selected_cell = picked;
                                return true;
                            }
                        }
                    }
                }
                false
            }
            Input::PointerLeave | Input::Cancel => {
                self.drag_target = DragTarget::None;
                false
            }
            Input::Wheel { x, y, delta } => {
                if hits_3d_hud(ui, x, y) {
                    return false;
                }
                if let Some(sr) = find_bounds_by_key(ui, "surface_3d") {
                    if contains(sr, x, y) {
                        // In lutara-platform, wheel-up yields negative delta (zoom in).
                        let factor = if delta < 0 { 1.09 } else { 0.91 };
                        self.surface_3d.zoom_by(factor);
                        return true;
                    }
                }
                if let Some(wr) = find_bounds_by_key(ui, "binary_trace") {
                    if contains(wr, x, y) {
                        let cmd = if delta < 0 { "zoom_in" } else { "zoom_out" };
                        return self.waveform.change(cmd, self.session.shadow().len());
                    }
                }
                false
            }
            _ => false,
        }
    }
}
