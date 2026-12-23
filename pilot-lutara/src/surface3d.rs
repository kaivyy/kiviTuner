use kivi_defs::evaluate_scaling;
use lutara::prelude::*;
use lutara::{Canvas, Custom, Ink, Path, Rect, Stroke};

use crate::app::PilotApp;
use crate::theme::{action_btn, mono, sans, sans_bold, segmented_btn};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraPreset {
    #[default]
    Iso,
    Top,
    Front,
    Side,
}

impl CameraPreset {
    fn angles(self) -> (f64, f64) {
        match self {
            Self::Iso => (0.68, 0.56),
            Self::Top => (0.0, 1.48),
            Self::Front => (0.0, 0.18),
            Self::Side => (1.57, 0.22),
        }
    }
}

pub fn view(app: &PilotApp, width: u16, height: u16) -> Column {
    let k = app.tokens();
    let def = &app.fixture.defs[app.selected_map];
    let fixture = app.fixture.clone();
    let map_idx = app.selected_map;
    let palette = app.palette;
    let preset = app.camera_preset;
    let wireframe = app.surface_wireframe;
    let zoom = 1.0 + f64::from(app.surface_zoom) * 0.14;

    let rows = def.rows.max(1);
    let cols = def.cols.max(1);
    let mut vals = Vec::with_capacity(rows * cols);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for r in 0..rows {
        for c in 0..cols {
            let addr = def.address + (r * cols + c) * def.dtype.byte_size();
            let raw = fixture
                .original
                .read_value(addr, def.dtype, def.endian)
                .unwrap_or(0.0);
            let eng = evaluate_scaling(&def.scaling.equation, raw).unwrap_or(raw);
            lo = lo.min(eng);
            hi = hi.max(eng);
            vals.push(eng);
        }
    }
    if !lo.is_finite() || (hi - lo).abs() < 1e-6 {
        lo = 0.0;
        hi = 1.0;
    }
    let unit = def.scaling.unit.clone();
    let x_label = def
        .x_axis
        .as_ref()
        .map_or_else(|| "X".to_owned(), |a| format!("X ({})", a.scaling.unit));
    let y_label = def
        .y_axis
        .as_ref()
        .map_or_else(|| "Y".to_owned(), |a| format!("Y ({})", a.scaling.unit));

    let hud = Row::toolbar("surface_hud", "3D camera controls")
        .align(Align::Center)
        .spacing(0, 4)
        .label(
            Label::themed("s3d_title", format!("{} (3D)", def.name))
                .text_style(sans_bold(11, k.ink)),
        )
        .width(Width::Content)
        .label(Label::themed("s3d_sp", ""))
        .width(Width::flex(1))
        .button(segmented_btn(
            "iso",
            "Iso",
            preset == CameraPreset::Iso,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "top",
            "Top",
            preset == CameraPreset::Top,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "front",
            "Front",
            preset == CameraPreset::Front,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "side",
            "Side",
            preset == CameraPreset::Side,
            false,
            k,
        ))
        .width(Width::Content)
        .button(action_btn(
            "wire",
            if wireframe { "Wire On" } else { "Wire" },
            wireframe,
            false,
            k,
        ))
        .width(Width::Content)
        .button(action_btn("zoom_in", "+", false, false, k))
        .width(Width::Fixed(28))
        .button(action_btn("zoom_out", "-", false, false, k))
        .width(Width::Fixed(28));

    let plot_h = height.saturating_sub(42).max(120);
    let title = format!("3D Surface Mesh for map {map_idx}");
    let canvas_widget = Custom::graphic("surface_3d", &title, width, plot_h).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        let w = (r - l).max(1) as f64;
        let h = (b - t).max(1) as f64;
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 6, k.surface);
        ctx.scene
            .rounded_border(ctx.bounds, ctx.clip, 6, 1, k.border);

        let (yaw, pitch) = preset.angles();
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let scale = w.min(h) * 0.58 * zoom;
        let cx = f64::from(l) + w * 0.50;
        let cy_off = f64::from(t) + h * 0.60;

        let project = |nx: f64, ny: f64, nz: f64| -> ([f64; 2], f64) {
            let x1 = nx * cy - ny * sy;
            let y1 = nx * sy + ny * cy;
            let z2 = nz * cp - y1 * sp;
            let depth = y1 * cp + nz * sp;
            ([cx + x1 * scale, cy_off - z2 * scale], depth)
        };

        let mut canvas = Canvas::new(ctx.scene, ctx.clip, ctx.text.scale())
            .map_err(|e| std::io::Error::other(format!("{e:?}")))?;

        // Base floor grid outline
        let g00 = project(-0.65, -0.65, -0.32).0;
        let g10 = project(0.65, -0.65, -0.32).0;
        let g11 = project(0.65, 0.65, -0.32).0;
        let g01 = project(-0.65, 0.65, -0.32).0;
        let _ = canvas.draw(
            &Path::polyline(&[g00, g10, g11, g01, g00]),
            Ink::Stroke(Stroke::new(1.0)),
            k.border,
        );

        // Z-axis vertical line
        let z_top = project(-0.65, -0.65, 0.42).0;
        let _ = canvas.draw(
            &Path::polyline(&[g00, z_top]),
            Ink::Stroke(Stroke::new(1.0)),
            k.border_strong,
        );

        // Build projected quads and sort back-to-front (Painter's algorithm)
        if rows >= 2 && cols >= 2 {
            struct Quad {
                pts: [[f64; 2]; 4],
                depth: f64,
                ratio: f64,
            }
            let mut quads = Vec::with_capacity((rows - 1) * (cols - 1));
            for ri in 0..(rows - 1) {
                for ci in 0..(cols - 1) {
                    let v00 = (vals[ri * cols + ci] - lo) / (hi - lo);
                    let v10 = (vals[ri * cols + ci + 1] - lo) / (hi - lo);
                    let v11 = (vals[(ri + 1) * cols + ci + 1] - lo) / (hi - lo);
                    let v01 = (vals[(ri + 1) * cols + ci] - lo) / (hi - lo);
                    let x0 = -0.6 + 1.2 * (ci as f64 / (cols - 1) as f64);
                    let x1 = -0.6 + 1.2 * ((ci + 1) as f64 / (cols - 1) as f64);
                    let y0 = -0.6 + 1.2 * (ri as f64 / (rows - 1) as f64);
                    let y1 = -0.6 + 1.2 * ((ri + 1) as f64 / (rows - 1) as f64);
                    let p00 = project(x0, y0, -0.28 + v00 * 0.68);
                    let p10 = project(x1, y0, -0.28 + v10 * 0.68);
                    let p11 = project(x1, y1, -0.28 + v11 * 0.68);
                    let p01 = project(x0, y1, -0.28 + v01 * 0.68);
                    let avg_v = (v00 + v10 + v11 + v01) * 0.25;
                    let depth = (p00.1 + p10.1 + p11.1 + p01.1) * 0.25;
                    quads.push(Quad {
                        pts: [p00.0, p10.0, p11.0, p01.0],
                        depth,
                        ratio: avg_v,
                    });
                }
            }
            quads.sort_by(|a, b| b.depth.total_cmp(&a.depth));
            for q in quads {
                let mut path = Path::new();
                path.move_to(q.pts[0]);
                path.line_to(q.pts[1]);
                path.line_to(q.pts[2]);
                path.line_to(q.pts[3]);
                path.close();
                let color = palette.sample(q.ratio).opacity(218);
                let _ = canvas.draw(&path, Ink::Fill, color);
                if wireframe {
                    let _ = canvas.draw(
                        &path,
                        Ink::Stroke(Stroke::new(0.8)),
                        Color(10, 13, 18, if k.dark { 170 } else { 90 }),
                    );
                }
            }
        } else {
            // 1D/scalar fallback ribbon
            let n = cols.max(1);
            let pts: Vec<[f64; 2]> = (0..n)
                .map(|ci| {
                    let v = (vals[ci] - lo) / (hi - lo);
                    let x = if n > 1 {
                        -0.6 + 1.2 * (ci as f64 / (n - 1) as f64)
                    } else {
                        0.0
                    };
                    project(x, 0.0, -0.28 + v * 0.68).0
                })
                .collect();
            let _ = canvas.draw(
                &Path::polyline(&pts),
                Ink::Stroke(Stroke::new(2.5)),
                k.accent,
            );
        }

        // Axis labels & range legend
        ctx.text.append_text(
            ctx.scene,
            &format!("{hi:.2} {unit}"),
            mono(9, k.muted),
            Rect::new(l + 10, t + 10, 90, 14),
            ctx.clip,
        )?;
        ctx.text.append_text(
            ctx.scene,
            &x_label,
            sans_bold(10, k.accent),
            Rect::new(
                g10[0].round() as i32 - 30,
                g10[1].round() as i32 + 4,
                80,
                14,
            ),
            ctx.clip,
        )?;
        ctx.text.append_text(
            ctx.scene,
            &y_label,
            sans_bold(10, k.accent),
            Rect::new(
                g01[0].round() as i32 - 30,
                g01[1].round() as i32 + 4,
                80,
                14,
            ),
            ctx.clip,
        )?;

        // Bottom color scale legend
        let leg_w = 136i32;
        let leg_x = l + 12;
        let leg_y = b - 18;
        ctx.text.append_text(
            ctx.scene,
            &format!("{lo:.1}"),
            mono(9, k.muted),
            Rect::new(leg_x, leg_y - 2, 34, 14),
            ctx.clip,
        )?;
        let bar_x = leg_x + 36;
        for step in 0..24 {
            let ratio = step as f64 / 23.0;
            ctx.scene.rect(
                Rect::new(bar_x + step * (leg_w / 24), leg_y + 2, (leg_w / 24) + 1, 6),
                ctx.clip,
                palette.sample(ratio),
            );
        }
        ctx.text.append_text(
            ctx.scene,
            &format!("{hi:.1} {unit}"),
            mono(9, k.muted),
            Rect::new(bar_x + leg_w + 6, leg_y - 2, 80, 14),
            ctx.clip,
        )?;
        ctx.text.append_text_right(
            ctx.scene,
            "CPU isometric projection · Read-only",
            sans(9, k.muted),
            Rect::new(r - 210, b - 20, 198, 14),
            ctx.clip,
        )?;
        Ok(())
    });

    Column::nested("surface_3d_view")
        .spacing(0, 6)
        .row(hud)
        .custom(canvas_widget)
}
