use kivi_defs::evaluate_scaling;
use lutara::{Color, Rect};

use crate::document::DocumentSession;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraPreset {
    #[default]
    Iso,
    Top,
    Front,
    Side,
}

impl CameraPreset {
    pub fn angles(self) -> (f64, f64) {
        match self {
            Self::Iso => (-std::f64::consts::FRAC_PI_4, std::f64::consts::FRAC_PI_6),
            Self::Top => (0.0, std::f64::consts::FRAC_PI_2 - 0.02),
            Self::Front => (0.0, 0.0),
            Self::Side => (std::f64::consts::FRAC_PI_2, 0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurfaceRenderMode {
    #[default]
    Shaded,
    Smooth,
    Wireframe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface3DPopover {
    Camera,
    Layers,
}

#[derive(Clone, Debug)]
pub struct Surface3DState {
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub preset: Option<CameraPreset>,
    pub pan_mode: bool,
    pub render_mode: SurfaceRenderMode,
    pub show_cage: bool,
    pub show_ghost: bool,
    pub show_color_scale: bool,
    pub elevation_mult: f64,
    pub popover: Option<Surface3DPopover>,
    pub selected_cell: Option<(usize, usize)>,
}

impl Default for Surface3DState {
    fn default() -> Self {
        let (yaw, pitch) = CameraPreset::Iso.angles();
        Self {
            yaw,
            pitch,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            preset: Some(CameraPreset::Iso),
            pan_mode: false,
            render_mode: SurfaceRenderMode::Shaded,
            show_cage: true,
            show_ghost: false,
            show_color_scale: true,
            elevation_mult: 1.0,
            popover: None,
            selected_cell: None,
        }
    }
}

impl Surface3DState {
    pub fn apply_preset(&mut self, preset: CameraPreset) {
        let (yaw, pitch) = preset.angles();
        self.yaw = yaw;
        self.pitch = pitch;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.preset = Some(preset);
    }

    pub fn reset_camera(&mut self) {
        let (yaw, pitch) = CameraPreset::Iso.angles();
        self.yaw = yaw;
        self.pitch = pitch;
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.preset = Some(CameraPreset::Iso);
    }

    pub fn orbit(&mut self, dx: f64, dy: f64) {
        self.yaw += dx * 0.007;
        self.pitch = (self.pitch + dy * 0.007).clamp(-1.55, 1.55);
        self.preset = None;
    }

    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.pan_x += dx;
        self.pan_y += dy;
        self.preset = None;
    }

    pub fn zoom_by(&mut self, factor: f64) {
        self.zoom = (self.zoom * factor).clamp(0.45, 3.2);
    }

    pub fn adjust_elevation(&mut self, delta: f64) {
        self.elevation_mult = (self.elevation_mult + delta).clamp(0.4, 2.2);
    }
}

#[derive(Clone, Debug)]
pub struct SurfaceGrid {
    pub orig_rows: usize,
    pub orig_cols: usize,
    pub rows: usize,
    pub cols: usize,
    pub is_1d_ribbon: bool,
    pub vals: Vec<f64>,
    pub base_vals: Vec<f64>,
    pub x_labels: Vec<String>,
    pub y_labels: Vec<String>,
    pub x_name: String,
    pub y_name: String,
    pub unit: String,
    pub min_val: f64,
    pub max_val: f64,
    pub auto_y_scale: f64,
    pub center: [f64; 3],
}

impl SurfaceGrid {
    pub fn val(&self, r: usize, c: usize) -> f64 {
        self.vals[r * self.cols + c]
    }

    pub fn base_val(&self, r: usize, c: usize) -> f64 {
        self.base_vals[r * self.cols + c]
    }

    pub fn effective_y_scale(&self, mult: f64) -> f64 {
        self.auto_y_scale * mult
    }

    pub fn base_screen_scale(&self, width: f64, height: f64, cam: &Surface3DState) -> f64 {
        let grid_span = self.rows.max(self.cols).max(2) as f64;
        let fit = (width.min(height) * 0.62) / grid_span;
        fit * cam.zoom
    }
}

pub fn extract_3d_grid(session: &DocumentSession, map_idx: usize, compare: bool) -> SurfaceGrid {
    let def = &session.defs[map_idx];
    let orig_rows = def.rows.max(1);
    let orig_cols = def.cols.max(1);
    let mut raw_active = Vec::with_capacity(orig_rows * orig_cols);
    let mut raw_base = Vec::with_capacity(orig_rows * orig_cols);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);

    for r in 0..orig_rows {
        for c in 0..orig_cols {
            let addr = def.address + (r * orig_cols + c) * def.dtype.byte_size();
            let base_raw = session
                .original()
                .read_value(addr, def.dtype, def.endian)
                .unwrap_or(0.0);
            let active_raw = if compare {
                session
                    .donor_compare()
                    .read_value(addr, def.dtype, def.endian)
                    .unwrap_or(base_raw)
            } else {
                session
                    .shadow()
                    .read_value(addr, def.dtype, def.endian)
                    .unwrap_or(base_raw)
            };
            let base_eng = evaluate_scaling(&def.scaling.equation, base_raw).unwrap_or(base_raw);
            let active_eng =
                evaluate_scaling(&def.scaling.equation, active_raw).unwrap_or(active_raw);
            lo = lo.min(active_eng).min(base_eng);
            hi = hi.max(active_eng).max(base_eng);
            raw_active.push(active_eng);
            raw_base.push(base_eng);
        }
    }

    if !lo.is_finite() || !hi.is_finite() || (hi - lo).abs() < 1e-6 {
        lo = 0.0;
        hi = 1.0;
    }

    let (rows, cols, is_1d_ribbon, vals, base_vals, x_labels, y_labels, x_name, y_name) =
        if orig_rows == 1 && orig_cols >= 2 {
            // Normalize 1xN curve into a clean 2xN ribbon.
            let mut v = Vec::with_capacity(2 * orig_cols);
            let mut bv = Vec::with_capacity(2 * orig_cols);
            for _ in 0..2 {
                v.extend_from_slice(&raw_active);
                bv.extend_from_slice(&raw_base);
            }
            let xl = (0..orig_cols)
                .map(|c| {
                    def.x_axis
                        .as_ref()
                        .and_then(|a| a.values.get(c))
                        .map_or_else(|| format!("{c}"), |x| format!("{x:.0}"))
                })
                .collect();
            let xn = def
                .x_axis
                .as_ref()
                .map_or_else(|| "X".to_owned(), |a| format!("X ({})", a.scaling.unit));
            (
                2,
                orig_cols,
                true,
                v,
                bv,
                xl,
                vec!["0".into(), "1".into()],
                xn,
                String::new(),
            )
        } else if orig_cols == 1 && orig_rows >= 2 {
            // Transpose Nx1 curve into a clean 2xN ribbon.
            let mut v = Vec::with_capacity(2 * orig_rows);
            let mut bv = Vec::with_capacity(2 * orig_rows);
            for _ in 0..2 {
                v.extend_from_slice(&raw_active);
                bv.extend_from_slice(&raw_base);
            }
            let xl = (0..orig_rows)
                .map(|r| {
                    def.y_axis
                        .as_ref()
                        .and_then(|a| a.values.get(r))
                        .map_or_else(|| format!("{r}"), |y| format!("{y:.0}"))
                })
                .collect();
            let xn = def
                .y_axis
                .as_ref()
                .map_or_else(|| "Y".to_owned(), |a| format!("Y ({})", a.scaling.unit));
            (
                2,
                orig_rows,
                true,
                v,
                bv,
                xl,
                vec!["0".into(), "1".into()],
                xn,
                String::new(),
            )
        } else {
            let xl = (0..orig_cols)
                .map(|c| {
                    def.x_axis
                        .as_ref()
                        .and_then(|a| a.values.get(c))
                        .map_or_else(|| format!("{c}"), |x| format!("{x:.0}"))
                })
                .collect();
            let yl = (0..orig_rows)
                .map(|r| {
                    def.y_axis
                        .as_ref()
                        .and_then(|a| a.values.get(r))
                        .map_or_else(|| format!("{r}"), |y| format!("{y:.0}"))
                })
                .collect();
            let xn = def
                .x_axis
                .as_ref()
                .map_or_else(|| "X".to_owned(), |a| format!("X ({})", a.scaling.unit));
            let yn = def
                .y_axis
                .as_ref()
                .map_or_else(|| "Y".to_owned(), |a| format!("Y ({})", a.scaling.unit));
            (
                orig_rows, orig_cols, false, raw_active, raw_base, xl, yl, xn, yn,
            )
        };

    let grid_span = rows.max(cols).max(2) as f64;
    let value_span = (hi - lo).max(1e-6);
    let target_elev = (grid_span * 0.42).max(2.0);
    let auto_y_scale = target_elev / value_span;
    let center = [
        (cols.saturating_sub(1)) as f64 * 0.5,
        (lo + hi) * 0.5,
        (rows.saturating_sub(1)) as f64 * 0.5,
    ];

    SurfaceGrid {
        orig_rows,
        orig_cols,
        rows,
        cols,
        is_1d_ribbon,
        vals,
        base_vals,
        x_labels,
        y_labels,
        x_name,
        y_name,
        unit: def.scaling.unit.clone(),
        min_val: lo,
        max_val: hi,
        auto_y_scale,
        center,
    }
}

/// Euler Yaw-then-Pitch projection matching Tauri `src/lib/surface3d.ts`.
#[allow(clippy::too_many_arguments)]
pub fn project_point(
    x: f64,
    y: f64,
    z: f64,
    center: [f64; 3],
    cam: &Surface3DState,
    origin_x: f64,
    origin_y: f64,
    width: f64,
    height: f64,
    scale: f64,
    y_scale: f64,
) -> ([f64; 2], f64) {
    let dx = x - center[0];
    let dy = (y - center[1]) * y_scale;
    let dz = z - center[2];

    let (sin_y, cos_y) = cam.yaw.sin_cos();
    let x1 = dx * cos_y + dz * sin_y;
    let z1 = -dx * sin_y + dz * cos_y;

    let (sin_p, cos_p) = cam.pitch.sin_cos();
    let y2 = dy * cos_p - z1 * sin_p;
    let z2 = dy * sin_p + z1 * cos_p;

    let sx = origin_x + width * 0.5 + cam.pan_x + x1 * scale;
    let sy = origin_y + height * 0.5 + cam.pan_y - y2 * scale;
    ([sx, sy], z2)
}

/// Directional Lambertian illumination factor in `[0.72, 1.18]` matching Tauri `computeQuadShade`.
pub fn compute_quad_shade(p0: [f64; 3], p1: [f64; 3], p3: [f64; 3], y_scale: f64) -> f64 {
    let ux = p1[0] - p0[0];
    let uy = (p1[1] - p0[1]) * y_scale;
    let uz = p1[2] - p0[2];

    let vx = p3[0] - p0[0];
    let vy = (p3[1] - p0[1]) * y_scale;
    let vz = p3[2] - p0[2];

    let nx = vy * uz - vz * uy;
    let ny = vz * ux - vx * uz;
    let nz = vx * uy - vy * ux;
    let n_len = (nx * nx + ny * ny + nz * nz).sqrt();
    if n_len <= 1e-9 || !n_len.is_finite() {
        return 1.0;
    }

    let (lx, ly, lz) = (0.42_f64, 0.84_f64, 0.34_f64);
    let l_len = (lx * lx + ly * ly + lz * lz).sqrt();
    let dot = (nx * lx + ny * ly + nz * lz) / (n_len * l_len);
    0.72 + dot.clamp(0.0, 1.0) * 0.46
}

pub fn shade_color(c: Color, shade: f64, alpha: u8) -> Color {
    let scale = |v: u8| ((f64::from(v) * shade).round()).clamp(0.0, 255.0) as u8;
    Color(scale(c.0), scale(c.1), scale(c.2), alpha)
}

pub fn compute_axis_tick_indices(count: usize, max_ticks: usize) -> Vec<usize> {
    if count == 0 || max_ticks == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![0];
    }
    if count <= max_ticks {
        return (0..count).collect();
    }
    let mut ticks = Vec::with_capacity(max_ticks);
    ticks.push(0);
    let steps = (max_ticks - 1).max(1);
    for i in 1..steps {
        let idx = ((i * (count - 1)) as f64 / steps as f64).round() as usize;
        if ticks.last().copied() != Some(idx) {
            ticks.push(idx);
        }
    }
    let last = count - 1;
    if ticks.last().copied() != Some(last) {
        ticks.push(last);
    }
    ticks
}

pub fn pick_closest_cell(
    grid: &SurfaceGrid,
    cam: &Surface3DState,
    bounds: Rect,
    px: i32,
    py: i32,
) -> Option<(usize, usize)> {
    if grid.rows < 2 || grid.cols < 2 {
        return None;
    }
    let [l, t, r, b] = bounds.edges();
    let w = (r - l).max(1) as f64;
    let h = (b - t).max(1) as f64;
    let scale = grid.base_screen_scale(w, h, cam);
    let y_scale = grid.effective_y_scale(cam.elevation_mult);
    let fx = f64::from(px);
    let fy = f64::from(py);

    let mut best: Option<((usize, usize), f64)> = None;
    for ri in 0..grid.rows {
        for ci in 0..grid.cols {
            let v = grid.val(ri, ci);
            let ([sx, sy], _) = project_point(
                ci as f64,
                v,
                ri as f64,
                grid.center,
                cam,
                f64::from(l),
                f64::from(t),
                w,
                h,
                scale,
                y_scale,
            );
            let dist = (sx - fx).hypot(sy - fy);
            if dist <= 32.0 && best.is_none_or(|(_, bd)| dist < bd) {
                let mapped = if grid.is_1d_ribbon {
                    if grid.orig_rows == 1 {
                        (0, ci.min(grid.orig_cols - 1))
                    } else {
                        (ci.min(grid.orig_rows - 1), 0)
                    }
                } else {
                    (ri, ci)
                };
                best = Some((mapped, dist));
            }
        }
    }
    best.map(|(coord, _)| coord)
}

pub fn format_compact_tick(val: f64) -> String {
    if !val.is_finite() {
        return "0".to_owned();
    }
    let delta = (val - val.round()).abs();
    if (val.abs() >= 100.0 && delta < 0.05) || delta < 0.005 {
        format!("{:.0}", val)
    } else {
        format!("{:.2}", val)
    }
}
