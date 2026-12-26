use std::io;

use lutara::{Canvas, Color, CustomPaint, Ink, Path, Rect, Stroke};

use super::math::{
    compute_axis_tick_indices, compute_quad_shade, format_compact_tick, project_point, shade_color,
    Surface3DState, SurfaceGrid, SurfaceRenderMode,
};
use crate::theme::{mono, sans, sans_bold, HeatmapPalette, KiviTokens};

fn poly(pts: &[[f64; 2]]) -> Path {
    let mut path = Path::new();
    if let Some(&first) = pts.first() {
        path.move_to(first);
        for &p in &pts[1..] {
            path.line_to(p);
        }
        path.close();
    }
    path
}

fn dist2d(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[allow(clippy::too_many_arguments)]
pub fn paint_surface(
    ctx: &mut CustomPaint<'_>,
    grid: &SurfaceGrid,
    cam: &Surface3DState,
    palette: HeatmapPalette,
    k: KiviTokens,
) -> io::Result<()> {
    let [l, t, r, b] = ctx.bounds.edges();
    let w = (r - l).max(1) as f64;
    let h = (b - t).max(1) as f64;
    let fl = f64::from(l);
    let ft = f64::from(t);

    // Studio canvas backdrop matching Tauri surface3dCanvasRenderer.ts
    let canvas_bg = if k.dark {
        Color::rgb(10, 13, 18)
    } else {
        Color::rgb(244, 246, 249)
    };
    ctx.scene.rect(ctx.bounds, ctx.clip, canvas_bg);

    if grid.rows < 2 || grid.cols < 2 {
        ctx.text.append_text_centered(
            ctx.scene,
            "1x1 scalar parameter cannot render as a 3D surface. Switch to 2D view.",
            sans(11, k.muted),
            ctx.bounds,
            ctx.clip,
        )?;
        return Ok(());
    }

    let plate_fill = if k.dark {
        Color(17, 22, 31, 184)
    } else {
        Color(226, 232, 240, 140)
    };
    let wall_fill = if k.dark {
        Color(15, 20, 29, 184)
    } else {
        Color(241, 245, 249, 184)
    };
    let cage_border = if k.dark {
        Color(71, 85, 105, 166)
    } else {
        Color(100, 116, 139, 140)
    };
    let grid_major = if k.dark {
        Color(51, 65, 85, 140)
    } else {
        Color(148, 163, 184, 115)
    };
    let label_col = if k.dark {
        Color::rgb(148, 163, 184)
    } else {
        Color::rgb(51, 65, 85)
    };
    let accent_col = k.accent;

    let max_c = (grid.cols - 1) as f64;
    let max_r = (grid.rows - 1) as f64;
    let mid_x = max_c * 0.5;
    let mid_z = max_r * 0.5;
    let min_v = grid.min_val;
    let max_v = grid.max_val;
    let span_y = (max_v - min_v).max(1e-6);
    let top_box_val = min_v + span_y * 1.05;
    let scale = grid.base_screen_scale(w, h, cam);
    let y_scale = grid.effective_y_scale(cam.elevation_mult);

    let proj = |x: f64, y: f64, z: f64| -> ([f64; 2], f64) {
        project_point(x, y, z, grid.center, cam, fl, ft, w, h, scale, y_scale)
    };

    let mut pending_labels: Vec<(String, lutara::TextStyle, Rect, bool)> = Vec::new();
    let mut canvas = Canvas::new(ctx.scene, ctx.clip, ctx.text.scale())
        .map_err(|e| io::Error::other(format!("{e:?}")))?;

    let max_ticks = if w < 440.0 {
        4
    } else if w < 560.0 {
        5
    } else {
        7
    };
    let x_ticks = compute_axis_tick_indices(grid.cols, max_ticks.min(grid.cols));
    let z_ticks = compute_axis_tick_indices(grid.rows, max_ticks.min(grid.rows));

    // Camera-aware back vs front walls so walls never occlude the mesh during 360 orbit.
    let x0_d = proj(0.0, min_v, mid_z).1;
    let x1_d = proj(max_c, min_v, mid_z).1;
    let back_x = if x0_d <= x1_d { 0.0 } else { max_c };
    let front_x = if back_x == 0.0 { max_c } else { 0.0 };

    let z0_d = proj(mid_x, min_v, 0.0).1;
    let z1_d = proj(mid_x, min_v, max_r).1;
    let back_z = if z0_d <= z1_d { 0.0 } else { max_r };
    let front_z = if back_z == 0.0 { max_r } else { 0.0 };

    // 1. Calibration cage (floor plate, back walls, gridlines, tick labels)
    let mut z_min_pos: Option<[f64; 2]> = None;
    if cam.show_cage {
        let f00 = proj(0.0, min_v, 0.0).0;
        let f10 = proj(max_c, min_v, 0.0).0;
        let f11 = proj(max_c, min_v, max_r).0;
        let f01 = proj(0.0, min_v, max_r).0;
        let _ = canvas.draw(&poly(&[f00, f10, f11, f01]), Ink::Fill, plate_fill);

        if cam.pitch.abs() < std::f64::consts::FRAC_PI_2 - 0.14 {
            let wa = proj(back_x, min_v, 0.0).0;
            let wb = proj(back_x, min_v, max_r).0;
            let wc = proj(back_x, top_box_val, max_r).0;
            let wd = proj(back_x, top_box_val, 0.0).0;
            let wall_x = poly(&[wa, wb, wc, wd]);
            let _ = canvas.draw(&wall_x, Ink::Fill, wall_fill);
            let _ = canvas.draw(&wall_x, Ink::Stroke(Stroke::new(1.0)), cage_border);

            let za = proj(0.0, min_v, back_z).0;
            let zb = proj(max_c, min_v, back_z).0;
            let zc = proj(max_c, top_box_val, back_z).0;
            let zd = proj(0.0, top_box_val, back_z).0;
            let wall_z = poly(&[za, zb, zc, zd]);
            let _ = canvas.draw(&wall_z, Ink::Fill, wall_fill);
            let _ = canvas.draw(&wall_z, Ink::Stroke(Stroke::new(1.0)), cage_border);

            let edge_a = proj(front_x, min_v, back_z).0;
            let edge_b = proj(back_x, min_v, front_z).0;
            let (z_rail_x, z_rail_z) = if edge_a[0] <= edge_b[0] {
                (front_x, back_z)
            } else {
                (back_x, front_z)
            };

            let steps = 4usize;
            for s in 0..=steps {
                let v = min_v + (span_y * s as f64) / steps as f64;
                let a = proj(back_x, v, 0.0).0;
                let b_pt = proj(back_x, v, max_r).0;
                let c_pt = proj(0.0, v, back_z).0;
                let d_pt = proj(max_c, v, back_z).0;
                let lw = if s == 0 { 1.0 } else { 0.75 };
                let _ = canvas.draw(
                    &Path::polyline(&[a, b_pt]),
                    Ink::Stroke(Stroke::new(lw)),
                    grid_major,
                );
                let _ = canvas.draw(
                    &Path::polyline(&[c_pt, d_pt]),
                    Ink::Stroke(Stroke::new(lw)),
                    grid_major,
                );

                if w >= 280.0 {
                    let lp = proj(z_rail_x, v, z_rail_z).0;
                    if lp[0] >= fl + 30.0 {
                        let lx = lp[0] - 6.0;
                        let ly = lp[1];
                        let txt = format_compact_tick(v);
                        let rect = Rect::new((lx - 48.0).round() as i32, (ly - 7.0) as i32, 46, 14);
                        pending_labels.push((txt, mono(9, label_col), rect, true));
                        if s == 0 {
                            z_min_pos = Some([lx, ly]);
                        }
                    }
                }
            }
        }

        // Floor grid lines aligned with axis ticks
        for &c_idx in &x_ticks {
            let a = proj(c_idx as f64, min_v, 0.0).0;
            let b_pt = proj(c_idx as f64, min_v, max_r).0;
            let _ = canvas.draw(
                &Path::polyline(&[a, b_pt]),
                Ink::Stroke(Stroke::new(0.75)),
                grid_major,
            );
        }
        for &r_idx in &z_ticks {
            let a = proj(0.0, min_v, r_idx as f64).0;
            let b_pt = proj(max_c, min_v, r_idx as f64).0;
            let _ = canvas.draw(
                &Path::polyline(&[a, b_pt]),
                Ink::Stroke(Stroke::new(0.75)),
                grid_major,
            );
        }
        let _ = canvas.draw(
            &poly(&[f00, f10, f11, f01]),
            Ink::Stroke(Stroke::new(1.1)),
            cage_border,
        );

        // X-axis tick labels along front_z
        let x_slope_down = proj(max_c, min_v, front_z).0[1] >= proj(0.0, min_v, front_z).0[1];
        let x_dx = if x_slope_down { -16.0 } else { 16.0 };
        let front_corner = proj(front_x, min_v, front_z).0;
        let mut x_label_positions: Vec<[f64; 2]> = Vec::new();
        let mut last_x_pos: Option<[f64; 2]> = None;
        for &c_idx in &x_ticks {
            let pt = proj(c_idx as f64, min_v, front_z).0;
            let at_corner = dist2d(pt, front_corner) < 12.0;
            let extra = if at_corner {
                if x_slope_down {
                    -6.0
                } else {
                    6.0
                }
            } else {
                0.0
            };
            let lx = (pt[0] + x_dx + extra).clamp(fl + 22.0, f64::from(r) - 22.0);
            let ly = (pt[1] + 5.0).clamp(ft + 12.0, f64::from(b) - 34.0);
            if z_min_pos.is_some_and(|zm| dist2d([lx, ly], zm) < 30.0) {
                continue;
            }
            if w < 560.0 && at_corner {
                continue;
            }
            if last_x_pos.is_some_and(|lp| dist2d([lx, ly], lp) < 34.0) {
                continue;
            }
            if let Some(lbl) = grid.x_labels.get(c_idx) {
                let rect = Rect::new(lx.round() as i32 - 22, ly.round() as i32, 44, 14);
                pending_labels.push((lbl.clone(), mono(9, label_col), rect, false));
                last_x_pos = Some([lx, ly]);
                x_label_positions.push([lx, ly]);
            }
        }
        if !grid.x_name.is_empty() {
            let mid = proj(mid_x, min_v, front_z).0;
            let lx = (mid[0] + if x_slope_down { -26.0 } else { 26.0 })
                .clamp(fl + 40.0, f64::from(r) - 40.0);
            let ly = (mid[1] + 22.0).clamp(ft + 16.0, f64::from(b) - 24.0);
            pending_labels.push((
                grid.x_name.clone(),
                sans_bold(10, accent_col),
                Rect::new(lx.round() as i32 - 36, ly.round() as i32, 72, 14),
                false,
            ));
        }

        // Y-axis tick labels along front_x
        if !grid.is_1d_ribbon {
            let on_left = proj(front_x, min_v, mid_z).0[0] < fl + w * 0.5;
            let mut last_y_pos: Option<[f64; 2]> = None;
            for &r_idx in &z_ticks {
                let pt = proj(front_x, min_v, r_idx as f64).0;
                let at_corner = dist2d(pt, front_corner) < 12.0;
                let dx = if at_corner {
                    if on_left {
                        -22.0
                    } else {
                        22.0
                    }
                } else if on_left {
                    -10.0
                } else {
                    10.0
                };
                let lx = (pt[0] + dx).clamp(fl + 20.0, f64::from(r) - 20.0);
                let ly = (pt[1] + 5.0).clamp(ft + 12.0, f64::from(b) - 34.0);
                if z_min_pos.is_some_and(|zm| dist2d([lx, ly], zm) < 28.0) {
                    continue;
                }
                if x_label_positions
                    .iter()
                    .any(|xp| (lx - xp[0]).abs() < 36.0 && (ly - xp[1]).abs() < 12.0)
                {
                    continue;
                }
                if last_y_pos.is_some_and(|lp| dist2d([lx, ly], lp) < 24.0) {
                    continue;
                }
                if let Some(lbl) = grid.y_labels.get(r_idx) {
                    let rect = Rect::new(lx.round() as i32 - 18, ly.round() as i32, 36, 14);
                    pending_labels.push((lbl.clone(), mono(9, label_col), rect, false));
                    last_y_pos = Some([lx, ly]);
                }
            }
            if !grid.y_name.is_empty() {
                let mid = proj(front_x, min_v, mid_z).0;
                let lx = (mid[0] + if on_left { -38.0 } else { 42.0 })
                    .clamp(fl + 42.0, f64::from(r) - 42.0);
                let ly = (mid[1] + 22.0).clamp(ft + 16.0, f64::from(b) - 24.0);
                pending_labels.push((
                    grid.y_name.clone(),
                    sans_bold(10, accent_col),
                    Rect::new(lx.round() as i32 - 36, ly.round() as i32, 72, 14),
                    false,
                ));
            }
        }
    }

    // 2. Optional Base ROM Ghost Wireframe
    if cam.show_ghost {
        let ghost_col = if k.dark {
            Color(148, 163, 184, 110)
        } else {
            Color(71, 85, 105, 105)
        };
        for ri in 0..grid.rows {
            let pts: Vec<[f64; 2]> = (0..grid.cols)
                .map(|ci| proj(ci as f64, grid.base_val(ri, ci), ri as f64).0)
                .collect();
            let _ = canvas.draw(
                &Path::polyline(&pts),
                Ink::Stroke(Stroke::new(0.9)),
                ghost_col,
            );
        }
        for ci in 0..grid.cols {
            let pts: Vec<[f64; 2]> = (0..grid.rows)
                .map(|ri| proj(ci as f64, grid.base_val(ri, ci), ri as f64).0)
                .collect();
            let _ = canvas.draw(
                &Path::polyline(&pts),
                Ink::Stroke(Stroke::new(0.9)),
                ghost_col,
            );
        }
    }

    // 3. Subtle front-perimeter CAD base skirt walls
    if cam.show_cage && cam.render_mode != SurfaceRenderMode::Wireframe {
        let skirt_fill = if k.dark {
            Color(56, 189, 248, 26)
        } else {
            Color(100, 116, 139, 36)
        };
        let skirt_edge = if k.dark {
            Color(56, 189, 248, 56)
        } else {
            Color(71, 85, 105, 72)
        };
        let fz = front_z.round() as usize;
        for ci in 0..(grid.cols - 1) {
            let b0 = proj(ci as f64, min_v, front_z).0;
            let b1 = proj((ci + 1) as f64, min_v, front_z).0;
            let t1 = proj((ci + 1) as f64, grid.val(fz, ci + 1), front_z).0;
            let t0 = proj(ci as f64, grid.val(fz, ci), front_z).0;
            let p = poly(&[b0, b1, t1, t0]);
            let _ = canvas.draw(&p, Ink::Fill, skirt_fill);
            let _ = canvas.draw(&p, Ink::Stroke(Stroke::new(0.8)), skirt_edge);
        }
        let fx = front_x.round() as usize;
        for ri in 0..(grid.rows - 1) {
            let b0 = proj(front_x, min_v, ri as f64).0;
            let b1 = proj(front_x, min_v, (ri + 1) as f64).0;
            let t1 = proj(front_x, grid.val(ri + 1, fx), (ri + 1) as f64).0;
            let t0 = proj(front_x, grid.val(ri, fx), ri as f64).0;
            let p = poly(&[b0, b1, t1, t0]);
            let _ = canvas.draw(&p, Ink::Fill, skirt_fill);
            let _ = canvas.draw(&p, Ink::Stroke(Stroke::new(0.8)), skirt_edge);
        }
    }

    // 4. Painter's depth-sorted sculpted surface quads with Lambertian relief shading
    struct Quad {
        pts: [[f64; 2]; 4],
        depth: f64,
        ratio: f64,
        shade: f64,
        selected: bool,
    }
    let mut quads = Vec::with_capacity((grid.rows - 1) * (grid.cols - 1));
    for ri in 0..(grid.rows - 1) {
        for ci in 0..(grid.cols - 1) {
            let v00 = grid.val(ri, ci);
            let v01 = grid.val(ri, ci + 1);
            let v11 = grid.val(ri + 1, ci + 1);
            let v10 = grid.val(ri + 1, ci);
            let (p0, d0) = proj(ci as f64, v00, ri as f64);
            let (p1, d1) = proj((ci + 1) as f64, v01, ri as f64);
            let (p2, d2) = proj((ci + 1) as f64, v11, (ri + 1) as f64);
            let (p3, d3) = proj(ci as f64, v10, (ri + 1) as f64);
            let avg_v = (v00 + v01 + v11 + v10) * 0.25;
            let ratio = ((avg_v - min_v) / span_y).clamp(0.0, 1.0);
            let shade = compute_quad_shade(
                [ci as f64, v00, ri as f64],
                [(ci + 1) as f64, v01, ri as f64],
                [ci as f64, v10, (ri + 1) as f64],
                y_scale,
            );
            let selected = cam.selected_cell == Some((ri, ci));
            quads.push(Quad {
                pts: [p0, p1, p2, p3],
                depth: (d0 + d1 + d2 + d3) * 0.25,
                ratio,
                shade,
                selected,
            });
        }
    }
    quads.sort_by(|a, b| a.depth.total_cmp(&b.depth));

    for q in quads {
        let p = poly(&q.pts);
        match cam.render_mode {
            SurfaceRenderMode::Wireframe => {
                let col = if q.selected {
                    accent_col
                } else {
                    palette.sample(q.ratio).opacity(230)
                };
                let _ = canvas.draw(
                    &p,
                    Ink::Stroke(Stroke::new(if q.selected { 1.8 } else { 1.15 })),
                    col,
                );
            }
            SurfaceRenderMode::Shaded => {
                let fill = shade_color(
                    palette.sample(q.ratio),
                    q.shade,
                    if q.selected { 250 } else { 236 },
                );
                let _ = canvas.draw(&p, Ink::Fill, fill);
                let edge = if q.selected {
                    accent_col
                } else if k.dark {
                    Color(10, 13, 18, 140)
                } else {
                    Color(15, 23, 42, 82)
                };
                let _ = canvas.draw(
                    &p,
                    Ink::Stroke(Stroke::new(if q.selected { 1.6 } else { 0.8 })),
                    edge,
                );
            }
            SurfaceRenderMode::Smooth => {
                let fill = shade_color(
                    palette.sample(q.ratio),
                    q.shade,
                    if q.selected { 250 } else { 242 },
                );
                let _ = canvas.draw(&p, Ink::Fill, fill);
                let edge = if q.selected {
                    accent_col
                } else if k.dark {
                    Color(255, 255, 255, 22)
                } else {
                    Color(15, 23, 42, 30)
                };
                let _ = canvas.draw(
                    &p,
                    Ink::Stroke(Stroke::new(if q.selected { 1.6 } else { 0.45 })),
                    edge,
                );
            }
        }
    }

    // 5. Selected vertex needle & top-left readout pill
    let selected_pin = cam.selected_cell.map(|(sr, sc)| {
        let rr = sr.min(grid.rows - 1);
        let rc = sc.min(grid.cols - 1);
        let v = grid.val(rr, rc);
        let top_pt = proj(rc as f64, v, rr as f64).0;
        let base_pt = proj(rc as f64, min_v, rr as f64).0;
        let _ = canvas.draw(
            &Path::polyline(&[base_pt, top_pt]),
            Ink::Stroke(Stroke::new(1.2)),
            accent_col,
        );
        (sr, sc, rr, rc, v, top_pt)
    });

    for (txt, style, rect, right) in pending_labels {
        if right {
            ctx.text
                .append_text_right(ctx.scene, &txt, style, rect, ctx.clip)?;
        } else {
            ctx.text
                .append_text_centered(ctx.scene, &txt, style, rect, ctx.clip)?;
        }
    }

    if let Some((sr, sc, rr, rc, v, top_pt)) = selected_pin {
        let outer = Rect::new(
            top_pt[0].round() as i32 - 5,
            top_pt[1].round() as i32 - 5,
            10,
            10,
        );
        let inner = Rect::new(
            top_pt[0].round() as i32 - 3,
            top_pt[1].round() as i32 - 3,
            6,
            6,
        );
        ctx.scene.rounded_rect(outer, ctx.clip, 5, accent_col);
        ctx.scene.rounded_rect(inner, ctx.clip, 3, canvas_bg);

        let x_lbl = grid.x_labels.get(rc).map_or("0", String::as_str);
        let y_lbl = grid.y_labels.get(rr).map_or("0", String::as_str);
        let pill_txt = format!("[{sr},{sc}]  {v:.2} {}   {x_lbl} · {y_lbl}", grid.unit);
        let pill_w = (pill_txt.len() as i32 * 6 + 22).clamp(150, 260);
        let pill_r = Rect::new(l + 10, t + 10, pill_w, 24);
        ctx.scene
            .rounded_rect(pill_r, ctx.clip, 6, k.surface.opacity(242));
        ctx.scene.rounded_border(pill_r, ctx.clip, 6, 1, k.border);
        ctx.text.append_text(
            ctx.scene,
            &pill_txt,
            mono(10, accent_col),
            Rect::new(l + 18, t + 15, pill_w - 16, 14),
            ctx.clip,
        )?;
    }

    // 6. Sleek bottom-left color scale pill matching Tauri Surface3DOverlayHud
    if cam.show_color_scale {
        let min_txt = format_compact_tick(min_v);
        let max_txt = if grid.unit.is_empty() {
            format_compact_tick(max_v)
        } else {
            format!("{} {}", format_compact_tick(max_v), grid.unit)
        };
        let min_w = (min_txt.len() as i32 * 6 + 8).max(24);
        let max_w = (max_txt.len() as i32 * 6 + 10).max(40);
        let bar_w = 82i32;
        let pill_w = 10 + min_w + 6 + bar_w + 6 + max_w + 8;
        let pill_r = Rect::new(l + 10, b - 34, pill_w, 24);
        ctx.scene
            .rounded_rect(pill_r, ctx.clip, 6, k.surface.opacity(242));
        ctx.scene.rounded_border(pill_r, ctx.clip, 6, 1, k.border);
        ctx.text.append_text(
            ctx.scene,
            &min_txt,
            mono(9, k.secondary),
            Rect::new(l + 18, b - 28, min_w, 13),
            ctx.clip,
        )?;
        let bx = l + 18 + min_w + 6;
        let step_w = (bar_w / 20).max(2);
        for s in 0..20 {
            let ratio = s as f64 / 19.0;
            ctx.scene.rect(
                Rect::new(bx + s * step_w, b - 25, step_w + 1, 6),
                ctx.clip,
                palette.sample(ratio),
            );
        }
        ctx.scene.rounded_border(
            Rect::new(bx, b - 25, step_w * 20, 6),
            ctx.clip,
            2,
            1,
            k.border.opacity(140),
        );
        ctx.text.append_text(
            ctx.scene,
            &max_txt,
            mono(9, k.secondary),
            Rect::new(bx + step_w * 20 + 6, b - 28, max_w, 13),
            ctx.clip,
        )?;
    }

    Ok(())
}
