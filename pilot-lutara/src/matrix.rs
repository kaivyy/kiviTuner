use lutara::prelude::*;
use lutara::{
    CardStyle, CellAlign, CellContent, CellTone, Custom, DataGrid, DataGridSource, GridColumn,
    GridStyle, Rect, Stroke,
};

use kivi_defs::{evaluate_scaling, MapKind};
use std::sync::Arc;

use crate::app::{DisplayMode, PilotApp};
use crate::fixture::{CalibEntry, PilotFixture};
use crate::icons;
use crate::theme::{
    action_btn, bordered_card, mono, mono_bold, sans, sans_bold, HeatmapPalette, KiviTokens,
};

pub struct Matrix {
    fixture: Arc<PilotFixture>,
    map: usize,
    first: usize,
    palette: HeatmapPalette,
    display_mode: DisplayMode,
    compare: bool,
    low: f64,
    high: f64,
    cell_width: u16,
    axis_width: u16,
    colors: KiviTokens,
}

impl Matrix {
    pub fn new(
        fixture: Arc<PilotFixture>,
        map: usize,
        colors: KiviTokens,
        palette: HeatmapPalette,
        display_mode: DisplayMode,
        compare: bool,
    ) -> Self {
        let _def = &fixture.defs[map];
        let first = fixture.entry_start_for_map(map);
        let mut matrix = Self {
            fixture,
            map,
            first,
            palette,
            display_mode,
            compare,
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
            cell_width: 58,
            axis_width: 78,
            colors,
        };
        for row in 0..matrix.row_count() {
            for col in 1..matrix.col_count() {
                if let Some((_, value, _, _)) = matrix.value(row, col) {
                    matrix.low = matrix.low.min(value);
                    matrix.high = matrix.high.max(value);
                }
            }
        }
        matrix
    }

    pub fn entry(&self, row: usize, col: usize) -> Option<&CalibEntry> {
        let def = &self.fixture.defs[self.map];
        if row >= def.rows || col == 0 || col > def.cols {
            return None;
        }
        self.fixture
            .entries
            .get(
                self.first
                    .checked_add(row.checked_mul(def.cols)?)?
                    .checked_add(col - 1)?,
            )
            .filter(|entry| usize::from(entry.row) == row && usize::from(entry.col) == col - 1)
    }

    /// Returns `(raw, displayed_value, stock_scaled, changed)` for a matrix cell.
    pub fn value(&self, row: usize, col: usize) -> Option<(f64, f64, f64, bool)> {
        let entry = self.entry(row, col)?;
        let def = &self.fixture.defs[self.map];
        let address = entry.address as usize;
        let stock_raw = self
            .fixture
            .original
            .read_value(address, def.dtype, def.endian)
            .ok()?;
        let comp_raw = self
            .fixture
            .modified
            .read_value(address, def.dtype, def.endian)
            .ok()?;
        let raw = if self.compare { comp_raw } else { stock_raw };
        let stock_eng = evaluate_scaling(entry.equation, stock_raw).ok()?;
        let active_eng = evaluate_scaling(entry.equation, raw).ok()?;
        let val = match self.display_mode {
            DisplayMode::RawDec | DisplayMode::RawHex => raw,
            DisplayMode::Delta => active_eng - stock_eng,
            DisplayMode::PctDelta => {
                if stock_eng.abs() > 1e-6 {
                    ((active_eng - stock_eng) / stock_eng) * 100.0
                } else {
                    0.0
                }
            }
            DisplayMode::Eng => active_eng,
        };
        val.is_finite()
            .then_some((raw, val, stock_eng, self.compare && stock_raw != comp_raw))
    }

    pub fn stats(&self) -> (f64, f64, f64) {
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut sum = 0.0;
        let mut count = 0usize;
        for r in 0..self.row_count() {
            for c in 1..self.col_count() {
                if let Some((_, v, _, _)) = self.value(r, c) {
                    min = min.min(v);
                    max = max.max(v);
                    sum += v;
                    count += 1;
                }
            }
        }
        if count == 0 {
            (0.0, 0.0, 0.0)
        } else {
            (min, sum / count as f64, max)
        }
    }
}

impl DataGridSource for Matrix {
    fn row_count(&self) -> usize {
        self.fixture.defs[self.map].rows
    }
    fn col_count(&self) -> usize {
        self.fixture.defs[self.map].cols + 1
    }
    fn revision(&self) -> u64 {
        (self.map as u64 + 1)
            | ((self.palette as u64) << 8)
            | ((self.display_mode as u64) << 12)
            | (u64::from(self.compare) << 16)
    }

    fn column(&self, col: usize) -> GridColumn {
        let def = &self.fixture.defs[self.map];
        if col == 0 {
            let corner = match (&def.y_axis, &def.x_axis) {
                (Some(y), Some(x)) => format!("{}/{}", y.scaling.unit, x.scaling.unit),
                (None, Some(x)) => x.scaling.unit.clone(),
                _ => "Row".to_owned(),
            };
            GridColumn::new(corner, self.axis_width).align(CellAlign::Right)
        } else {
            let header = def
                .x_axis
                .as_ref()
                .and_then(|ax| ax.values.get(col - 1))
                .map_or_else(|| (col - 1).to_string(), |v| format!("{v:.0}"));
            GridColumn::new(header, self.cell_width).align(CellAlign::Right)
        }
    }

    fn cell(&self, row: usize, col: usize, out: &mut CellContent<'_>) {
        let def = &self.fixture.defs[self.map];
        if col == 0 {
            let y_label = def
                .y_axis
                .as_ref()
                .and_then(|ax| ax.values.get(row))
                .map_or_else(|| format!("{row}"), |v| format!("{v:.0}"));
            out.set_text(&y_label).tone(CellTone::Custom {
                fg: self.colors.secondary,
                bg: Some(self.colors.surface),
            });
            return;
        }
        if let Some((raw, value, _, changed)) = self.value(row, col) {
            let ratio = if self.high > self.low {
                ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (fill, ink) = if changed {
                let bg = self.colors.surface.mix(self.colors.warn, 118);
                let dark_ink = Color::rgb(9, 13, 22);
                let light_ink = Color::rgb(248, 250, 252);
                let fg = if light_ink.contrast_ratio(bg) >= dark_ink.contrast_ratio(bg) {
                    light_ink
                } else {
                    dark_ink
                };
                (bg, fg)
            } else {
                self.palette.cell_pair(ratio)
            };
            match self.display_mode {
                DisplayMode::RawDec => out.set_fmt(format_args!("{raw:.0}")),
                DisplayMode::RawHex => out.set_fmt(format_args!("{:04X}", raw as u32)),
                DisplayMode::Delta => out.set_fmt(format_args!("{value:+.2}")),
                DisplayMode::PctDelta => out.set_fmt(format_args!("{value:+.1}%")),
                DisplayMode::Eng => out.set_fmt(format_args!("{value:.2}")),
            };
            out.tone(CellTone::Custom {
                fg: ink,
                bg: Some(fill),
            });
        }
    }
}

pub fn view(app: &PilotApp, width: u16, height: u16) -> Column {
    let k = app.tokens();
    if !app.document.has_defs() {
        return Column::nested("map_empty").spacing(12, 4).label(
            Label::themed("no_maps", "No definitions loaded for this ROM")
                .text_style(sans(12, k.muted)),
        );
    }
    let def = &app.fixture.defs[app.selected_map];
    if matches!(def.kind, MapKind::Constant | MapKind::Flag) && !app.force_scalar_grid {
        return scalar_flag_view(app, width, height);
    }
    let is_1d = def.rows == 1 && def.cols > 1;
    let mut source = Matrix::new(
        app.fixture.clone(),
        app.selected_map,
        k,
        app.palette,
        app.display_mode,
        app.matrix_compare,
    );
    let compact_cols = width < 680;
    source.axis_width = if compact_cols { 66 } else { 78 };
    source.cell_width =
        ((width.saturating_sub(source.axis_width + 16)) / def.cols.max(1) as u16).clamp(48, 78);
    let (min_v, avg_v, max_v) = source.stats();
    let unit = if matches!(app.display_mode, DisplayMode::RawDec | DisplayMode::RawHex) {
        "raw"
    } else if app.display_mode == DisplayMode::PctDelta {
        "%"
    } else {
        def.scaling.unit.as_str()
    };

    let show_curve = is_1d || app.show_slice_chart;
    let curve_h = if show_curve { 154u16 } else { 0 };
    let chrome_reserve = 148u16 + curve_h;
    let natural_grid_h = (def.rows * 26 + 30) as u16;
    let grid_h = if app.matrix_detail {
        height.saturating_sub(chrome_reserve).max(160)
    } else {
        height
            .saturating_sub(chrome_reserve)
            .max(100)
            .min(natural_grid_h)
    };

    let grid_style = GridStyle {
        surface: SurfaceStyle::new()
            .fill(k.surface)
            .border(k.border)
            .radius(6),
        header_fill: Some(k.surface),
        header_text: Some(k.secondary),
        row_header_fill: Some(k.surface),
        gridline: Some(k.border),
        frozen_divider: Some(k.border_strong),
        selection_border: Some(k.accent),
        compact: true,
        ..GridStyle::new()
    };

    let label = if app.matrix_detail {
        "Cell details"
    } else {
        &def.name
    };
    let grid = if app.matrix_detail {
        DataGrid::new("maps", label, app.grid_source.clone())
            .height(grid_h)
            .row_height(24)
            .header_height(26)
            .frozen(0, 1)
            .style(grid_style)
    } else {
        DataGrid::new("matrix", label, Arc::new(source))
            .height(grid_h)
            .row_height(26)
            .header_height(28)
            .frozen(0, 1)
            .style(grid_style)
    };
    let mut grid = grid;
    if let Some(state) = &app.grid_state {
        grid = grid
            .scroll(state.scroll.0, state.scroll.1)
            .selection(state.focused_cell, state.selection.clone());
    }

    // Row 1: compact TOOLS strip matching React HeatmapAnalysisBar
    let tools_bar = bordered_card(
        "Table tools",
        Column::nested("matrix_analysis_inner").row(
            Row::new("matrix_analysis_row")
                .align(Align::Center)
                .spacing(0, 6)
                .label(Label::themed("tools_lbl", "TOOLS").text_style(sans_bold(10, k.muted)))
                .width(Width::Content)
                .button(
                    action_btn("checksum_tool", "Checksum", false, false, k)
                        .icon_source(icons::shield_check(12)),
                )
                .width(Width::Content)
                .button(action_btn("smooth_ro", "Smoothing", false, true, k))
                .width(Width::Content)
                .button(action_btn("interp_ro", "Interpolate", false, true, k))
                .width(Width::Content)
                .label(Label::themed("tools_spacer", ""))
                .width(Width::flex(1))
                .label(
                    Label::themed(
                        "ro_hint",
                        if app.matrix_compare {
                            "Amber: modified vs stock"
                        } else {
                            "Read-only · Phase 6B-1 unlocks editing"
                        },
                    )
                    .text_style(sans(10, k.muted)),
                )
                .width(Width::Content),
        ),
        k.surface,
        k.border_subtle,
        6,
        6,
    );

    // Row 2: Map Title, badges, unit, dims, Properties button
    let mut header_row = Row::new("map_header_row")
        .align(Align::Center)
        .spacing(0, 6)
        .icon(
            Icon::from_source("map_hdr_icon", "Calibration table", icons::table_2d(15))
                .color(k.accent),
        )
        .width(Width::Fixed(18))
        .label(Label::themed("map_name", &def.name).text_style(sans_bold(14, k.ink)))
        .width(Width::Content)
        .card(badge_chip("ro_badge", "Read-Only", k.warn_tint, k.warn))
        .width(Width::Content);
    if width >= 760 {
        header_row = header_row
            .card(badge_chip("ver_badge", "Verified", k.ok_tint, k.ok))
            .width(Width::Content);
    }
    header_row = header_row
        .label(Label::themed("hdr_space", ""))
        .width(Width::flex(1))
        .card(badge_chip(
            "unit_chip",
            &def.scaling.unit,
            k.bg,
            k.secondary,
        ))
        .width(Width::Content)
        .label(
            Label::themed(
                "map_dims",
                format!("0x{:04X} · {} × {}", def.address, def.rows, def.cols),
            )
            .text_style(mono(11, k.muted)),
        )
        .width(Width::Content)
        .button(action_btn("properties", "Properties", false, false, k))
        .width(Width::Content);

    // Row 3: Compact edit-locked + live display toolbar
    let mut toolbar = Row::toolbar("matrix_tools", "Calibration display")
        .align(Align::Center)
        .spacing(0, 4);
    if width >= 880 {
        toolbar = toolbar
            .button(action_btn("inc_ro", "+0.25", false, true, k))
            .width(Width::Content)
            .button(action_btn("dec_ro", "-0.25", false, true, k))
            .width(Width::Content)
            .button(action_btn("bilinear_ro", "Bilinear", false, true, k))
            .width(Width::Content)
            .button(action_btn("smooth3_ro", "Smooth 3x3", false, true, k))
            .width(Width::Content);
    }
    toolbar = toolbar
        .label(Label::themed("tb_space", ""))
        .width(Width::flex(1))
        .button(action_btn(
            "display_mode",
            app.display_mode.label(),
            false,
            false,
            k,
        ))
        .width(Width::Content)
        .button(action_btn("palette", app.palette.label(), false, false, k))
        .width(Width::Content)
        .button(action_btn(
            "compare",
            if app.matrix_compare {
                "Compare"
            } else {
                "Stock"
            },
            app.matrix_compare,
            false,
            k,
        ))
        .width(Width::Content)
        .button(action_btn(
            "slice",
            if show_curve { "Curve On" } else { "Curve" },
            show_curve,
            false,
            k,
        ))
        .width(Width::Content)
        .button(action_btn(
            "detail",
            if app.matrix_detail { "Matrix" } else { "Cells" },
            app.matrix_detail,
            false,
            k,
        ))
        .width(Width::Content);

    // Footer bar: selection stats + shortcut keycaps
    let mut footer_row = Row::new("matrix_footer_row")
        .align(Align::Center)
        .spacing(0, 8)
        .label(
            Label::themed(
                "matrix_stats",
                format!("Min: {min_v:.2} {unit}   Avg: {avg_v:.2} {unit}   Max: {max_v:.2} {unit}"),
            )
            .text_style(mono(10, k.secondary)),
        )
        .width(Width::Content)
        .label(Label::themed("ft_space", ""))
        .width(Width::flex(1));
    if width >= 720 {
        for (ck, lk, kkey, desc) in [
            ("kbd_s", "hint_s", "S", "Smooth"),
            ("kbd_i", "hint_i", "I", "Bilinear"),
            ("kbd_p", "hint_p", "P", "%"),
            ("kbd_c", "hint_c", "Ctrl+C", "Copy"),
        ] {
            footer_row = footer_row
                .custom(kbd_chip(ck, kkey, k))
                .width(Width::Content)
                .label(Label::themed(lk, desc).text_style(sans(10, k.muted)))
                .width(Width::Content);
        }
    }

    let mut out = Column::nested("map_table")
        .spacing(0, 6)
        .card(tools_bar)
        .row(header_row)
        .row(toolbar);

    if show_curve {
        out = out.custom(curve_profile_chart(app, width, curve_h.saturating_sub(6)));
    }

    out.data_grid(grid).card(bordered_card(
        "Table statistics",
        Column::nested("matrix_footer_col").row(footer_row),
        k.surface,
        k.border_subtle,
        6,
        5,
    ))
}

fn kbd_chip(key: &'static str, label: &'static str, k: KiviTokens) -> lutara::Custom {
    let w = (label.len() as u16 * 7 + 10).max(20);
    lutara::Custom::graphic(key, label, w, 18).paint(move |ctx| {
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 3, k.elevated);
        ctx.scene
            .rounded_border(ctx.bounds, ctx.clip, 3, 1, k.border);
        ctx.text.append_text_centered(
            ctx.scene,
            label,
            mono(9, k.secondary),
            ctx.bounds,
            ctx.clip,
        )?;
        Ok(())
    })
}

pub fn badge_chip(key: &'static str, text: &str, fill: Color, fg: Color) -> Card {
    Card::new(
        key,
        Column::nested(key).label(Label::themed(key, text).text_style(sans_bold(10, fg))),
    )
    .style(CardStyle {
        fill: Some(fill),
        border: Some(fg.opacity(80)),
        border_width: Some(1),
        radius: Some(4),
        padding: Some(3),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

fn curve_profile_chart(app: &PilotApp, width: u16, height: u16) -> lutara::Custom {
    let k = app.tokens();
    let def = &app.fixture.defs[app.selected_map];
    let fixture = app.fixture.clone();
    let map_idx = app.selected_map;
    let compare = app.matrix_compare;
    let mut stock_pts = Vec::with_capacity(def.cols);
    let mut comp_pts = Vec::with_capacity(def.cols);
    let mut x_labels = Vec::with_capacity(def.cols);
    for c in 0..def.cols {
        let addr = def.address + c * def.dtype.byte_size();
        let s_raw = fixture
            .original
            .read_value(addr, def.dtype, def.endian)
            .unwrap_or(0.0);
        let c_raw = fixture
            .modified
            .read_value(addr, def.dtype, def.endian)
            .unwrap_or(0.0);
        stock_pts.push(evaluate_scaling(&def.scaling.equation, s_raw).unwrap_or(s_raw));
        comp_pts.push(evaluate_scaling(&def.scaling.equation, c_raw).unwrap_or(c_raw));
        let xl = def
            .x_axis
            .as_ref()
            .and_then(|a| a.values.get(c))
            .map_or_else(|| format!("{c}"), |v| format!("{v:.0}"));
        x_labels.push(xl);
    }
    let unit = def.scaling.unit.clone();
    let title = format!(
        "Profile Curve · {} (Row 0, {} pts)",
        fixture.defs[map_idx].name, def.cols
    );

    Custom::graphic("curve_profile", &title, width, height).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 6, k.surface);
        ctx.scene
            .rounded_border(ctx.bounds, ctx.clip, 6, 1, k.border);
        ctx.text.append_text(
            ctx.scene,
            &title,
            sans_bold(11, k.ink),
            Rect::new(l + 10, t + 6, (r - l - 20).max(1), 16),
            ctx.clip,
        )?;
        let plot_l = l + 48;
        let plot_r = r - 18;
        let plot_t = t + 28;
        let plot_b = b - 24;
        let pw = (plot_r - plot_l).max(1) as f64;
        let ph = (plot_b - plot_t).max(1) as f64;
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for &v in stock_pts
            .iter()
            .chain(if compare { comp_pts.as_slice() } else { &[] })
        {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        if !lo.is_finite() || (hi - lo).abs() < 1e-6 {
            lo = 0.0;
            hi = 1.0;
        }
        let pad = (hi - lo) * 0.1;
        lo -= pad;
        hi += pad;
        for step in 0..=3 {
            let y = plot_t + ((plot_b - plot_t) * step / 3);
            ctx.scene.rect(
                Rect::new(plot_l, y, (plot_r - plot_l).max(1), 1),
                ctx.clip,
                k.border_subtle,
            );
            let val = hi - (hi - lo) * (step as f64 / 3.0);
            ctx.text.append_text_right(
                ctx.scene,
                &format!("{val:.1}"),
                mono(9, k.muted),
                Rect::new(l + 4, y - 5, 40, 12),
                ctx.clip,
            )?;
        }
        let n = stock_pts.len().max(1);
        let to_xy = |i: usize, v: f64| -> [f64; 2] {
            let x = if n > 1 {
                f64::from(plot_l) + pw * (i as f64 / (n - 1) as f64)
            } else {
                f64::from(plot_l) + pw * 0.5
            };
            let y = f64::from(plot_b) - ph * ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
            [x, y]
        };
        let mut canvas = lutara::Canvas::new(ctx.scene, ctx.clip, ctx.text.scale())
            .map_err(|e| std::io::Error::other(format!("{e:?}")))?;
        let line_pts: Vec<[f64; 2]> = stock_pts
            .iter()
            .enumerate()
            .map(|(i, &v)| to_xy(i, v))
            .collect();
        let _ = canvas.draw(
            &lutara::Path::polyline(&line_pts),
            lutara::Ink::Stroke(Stroke::new(2.0)),
            k.accent,
        );
        if compare {
            let c_pts: Vec<[f64; 2]> = comp_pts
                .iter()
                .enumerate()
                .map(|(i, &v)| to_xy(i, v))
                .collect();
            let _ = canvas.draw(
                &lutara::Path::polyline(&c_pts),
                lutara::Ink::Stroke(Stroke::new(1.8)),
                k.warn,
            );
        }
        for (i, &[px, py]) in line_pts.iter().enumerate() {
            let dot = Rect::new(px.round() as i32 - 3, py.round() as i32 - 3, 6, 6);
            ctx.scene.rounded_rect(dot, ctx.clip, 3, k.accent);
            if i == 0 || i == n - 1 || i % 2 == 0 {
                ctx.text.append_text_centered(
                    ctx.scene,
                    &x_labels[i],
                    mono(9, k.muted),
                    Rect::new(px.round() as i32 - 18, plot_b + 4, 36, 14),
                    ctx.clip,
                )?;
            }
        }
        ctx.text.append_text_right(
            ctx.scene,
            &unit,
            sans(9, k.muted),
            Rect::new(r - 48, t + 6, 38, 14),
            ctx.clip,
        )?;
        Ok(())
    })
}

fn scalar_flag_view(app: &PilotApp, width: u16, _height: u16) -> Column {
    let k = app.tokens();
    let def = &app.fixture.defs[app.selected_map];
    let raw = app
        .fixture
        .original
        .read_value(def.address, def.dtype, def.endian)
        .unwrap_or(0.0);
    let raw_u16 = raw as u16;
    let eng = evaluate_scaling(&def.scaling.equation, raw).unwrap_or(raw);
    let is_flag = def.kind == MapKind::Flag;

    let hdr = Row::new("scalar_hdr")
        .align(Align::Center)
        .spacing(0, 6)
        .icon(Icon::from_source("sc_icon", "Scalar parameter", icons::sliders(16)).color(k.accent))
        .width(Width::Fixed(20))
        .label(Label::themed("sc_name", &def.name).text_style(sans_bold(14, k.ink)))
        .width(Width::Content)
        .card(badge_chip(
            "sc_kind",
            if is_flag {
                "16-Bit Flag"
            } else {
                "1x1 Scalar Constant"
            },
            k.bg,
            k.secondary,
        ))
        .width(Width::Content)
        .card(badge_chip(
            "sc_unit",
            &def.scaling.unit,
            k.accent_tint,
            k.accent,
        ))
        .width(Width::Content)
        .label(Label::themed("sc_space", ""))
        .width(Width::flex(1))
        .button(action_btn("sc_revert", "Revert Stock", false, true, k))
        .width(Width::Content)
        .button(action_btn("properties", "Properties", false, false, k))
        .width(Width::Content)
        .button(action_btn("grid_view", "Grid View", false, false, k))
        .width(Width::Content);

    let meta = Label::themed(
        "sc_meta",
        format!(
            "Offset: 0x{:04X}   ·   Type: {:?} ({:?})   ·   Eq: {}   ·   Read-only fixture",
            def.address, def.dtype, def.endian, def.scaling.equation
        ),
    )
    .text_style(mono(11, k.muted));

    let value_card = bordered_card(
        "Calibrated value",
        Column::nested("sc_val_col")
            .spacing(12, 10)
            .label(
                Label::themed("sc_val_title", "CALIBRATED PARAMETER VALUE")
                    .text_style(sans_bold(10, k.muted)),
            )
            .row(
                Row::new("sc_stepper")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .button(action_btn("sc_minus", "-", false, true, k))
                    .width(Width::Fixed(34))
                    .card(bordered_card(
                        "Scalar readout",
                        Column::nested("sc_big_num").label(
                            Label::themed("sc_readout", format!("{eng:.2}"))
                                .text_style(mono_bold(20, k.ink)),
                        ),
                        k.bg,
                        k.border,
                        8,
                        6,
                    ))
                    .width(Width::flex(1))
                    .button(action_btn("sc_plus", "+", false, true, k))
                    .width(Width::Fixed(34))
                    .button(action_btn("sc_apply", "Apply", true, true, k))
                    .width(Width::Fixed(72)),
            )
            .row(
                Row::new("sc_raw_boxes")
                    .spacing(0, 8)
                    .card(raw_box("rb_hex", "RAW HEX", format!("0x{raw_u16:04X}"), k))
                    .width(Width::flex(1))
                    .card(raw_box("rb_dec", "RAW DEC", format!("{raw_u16}"), k))
                    .width(Width::flex(1))
                    .card(raw_box("rb_bin", "BINARY", format!("{raw_u16:016b}"), k))
                    .width(Width::flex(2)),
            )
            .row(
                Row::new("sc_stock_line")
                    .label(
                        Label::themed(
                            "sc_stock",
                            format!("Stock Baseline: {eng:.2} {}", def.scaling.unit),
                        )
                        .text_style(sans(11, k.secondary)),
                    )
                    .width(Width::flex(1))
                    .label(
                        Label::themed("sc_delta", "Delta: +0.00 (+0.0%)")
                            .text_style(mono(11, k.muted)),
                    )
                    .width(Width::Content),
            ),
        k.surface,
        k.border,
        4,
        8,
    );

    let mut bit_rows = Column::nested("bitmask_grid").spacing(0, 6);
    let mut on_count = 0u8;
    for row_idx in 0..4u8 {
        let mut r = Row::new("bit_row")
            .keyed(u64::from(row_idx) + 1)
            .spacing(0, 6);
        for col_idx in 0..4u8 {
            let bit = 15 - (row_idx * 4 + col_idx);
            let is_on = (raw_u16 & (1u16 << bit)) != 0;
            if is_on {
                on_count += 1;
            }
            let mask_hex = format!("0x{:04X}", 1u16 << bit);
            r = r
                .card(bordered_card(
                    "bit",
                    Column::nested("bit_cell").keyed(u64::from(bit) + 1).row(
                        Row::new("bit_inner")
                            .align(Align::Center)
                            .column(
                                Column::nested("bit_lbls")
                                    .label(
                                        Label::themed("bit_n", format!("Bit {bit}"))
                                            .text_style(sans_bold(11, k.ink)),
                                    )
                                    .label(
                                        Label::themed("bit_m", mask_hex)
                                            .text_style(mono(9, k.muted)),
                                    ),
                            )
                            .width(Width::flex(1))
                            .card(badge_chip(
                                "bit_state",
                                if is_on { "ON" } else { "OFF" },
                                if is_on { k.ok } else { k.elevated },
                                if is_on {
                                    if k.dark {
                                        k.bg
                                    } else {
                                        Color::rgb(255, 255, 255)
                                    }
                                } else {
                                    k.muted
                                },
                            ))
                            .width(Width::Content),
                    ),
                    if is_on { k.ok_tint } else { k.bg },
                    if is_on { k.ok.opacity(110) } else { k.border },
                    6,
                    5,
                ))
                .width(Width::flex(1));
        }
        bit_rows = bit_rows.row(r);
    }

    let bitmask_card = bordered_card(
        "Bitmask switches",
        Column::nested("bm_col")
            .spacing(12, 8)
            .row(
                Row::new("bm_hdr")
                    .align(Align::Center)
                    .label(
                        Label::themed("bm_title", "BITMASK SWITCHES (16-BIT)")
                            .text_style(sans_bold(10, k.muted)),
                    )
                    .width(Width::flex(1))
                    .card(badge_chip(
                        "bm_cnt",
                        &format!("{on_count}/16 ON"),
                        k.bg,
                        k.secondary,
                    ))
                    .width(Width::Content),
            )
            .column(bit_rows),
        k.surface,
        k.border,
        4,
        8,
    );

    let mut body = Column::nested("scalar_view")
        .spacing(0, 8)
        .row(hdr)
        .label(meta);
    if width >= 920 {
        body = body.row(
            Row::new("scalar_split")
                .spacing(0, 10)
                .align(Align::Stretch)
                .card(value_card)
                .width(Width::flex(1))
                .card(bitmask_card)
                .width(Width::flex(1)),
        );
    } else {
        body = body.card(value_card).card(bitmask_card);
    }
    body
}

fn raw_box(key: &'static str, title: &'static str, value: String, k: KiviTokens) -> Card {
    bordered_card(
        title,
        Column::nested(key)
            .spacing(2, 2)
            .label(Label::themed("rb_t", title).text_style(sans_bold(9, k.muted)))
            .label(Label::themed("rb_v", value).text_style(mono(11, k.ink))),
        k.bg,
        k.border,
        6,
        5,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_preserves_row_major_addresses_and_real_axis_labels() {
        let app = PilotApp::new();
        let matrix = Matrix::new(
            app.fixture.clone(),
            0,
            app.tokens(),
            HeatmapPalette::Classic,
            DisplayMode::Eng,
            true,
        );
        assert_eq!((matrix.row_count(), matrix.col_count()), (8, 13));
        assert_eq!(matrix.column(0).title, "kPa/RPM");
        assert_eq!(matrix.column(1).title, "800");
        assert_eq!(matrix.column(12).title, "6800");
        assert_eq!(matrix.value(0, 1), Some((1200.0, 12.0, 12.0, false)));
        assert_eq!(matrix.entry(2, 1).unwrap().address, 0x0430);
        assert_eq!(matrix.value(2, 1), Some((1967.0, 19.67, 18.72, true)));
    }
}
