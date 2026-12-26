use lutara::prelude::*;
use lutara::{
    CardStyle, CellAlign, CellContent, CellTone, Custom, DataGrid, DataGridSource, GridColumn,
    GridStyle, Rect, Stroke,
};

use kivi_core::memory_map::MemoryMap;
use kivi_defs::model::{checked_cell_byte_offset, MapDef};
use kivi_defs::{evaluate_scaling, MapKind};
use std::collections::HashSet;
use std::sync::Arc;

use crate::app::{DisplayMode, PilotApp};
use crate::document::DocumentSession;
use crate::icons;
use crate::theme::{
    action_btn, badge_chip, input_surface, mono, sans, sans_bold, HeatmapPalette, KiviTokens,
};

pub struct Matrix {
    def: MapDef,
    original: MemoryMap,
    shadow: MemoryMap,
    donor: MemoryMap,
    modified_offsets: Arc<HashSet<usize>>,
    session_rev: u64,
    map: usize,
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
    pub fn from_session(
        session: &DocumentSession,
        map: usize,
        colors: KiviTokens,
        palette: HeatmapPalette,
        display_mode: DisplayMode,
        compare: bool,
    ) -> Self {
        let def = session.defs[map].clone();
        let mut matrix = Self {
            def,
            original: session.original().clone(),
            shadow: session.shadow().clone(),
            donor: session.donor_compare().clone(),
            modified_offsets: Arc::clone(session.changed_offsets()),
            session_rev: session.revision(),
            map,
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

    pub fn cell_address(&self, row: usize, col: usize) -> Option<usize> {
        if row >= self.def.rows || col == 0 || col > self.def.cols {
            return None;
        }
        checked_cell_byte_offset(&self.def, row, col - 1, self.shadow.len()).ok()
    }

    /// Returns `(raw, displayed_value, stock_scaled, changed)` for a matrix cell.
    pub fn value(&self, row: usize, col: usize) -> Option<(f64, f64, f64, bool)> {
        let address = self.cell_address(row, col)?;
        let def = &self.def;
        let sz = def.dtype.byte_size();
        let stock_raw = self
            .original
            .read_value(address, def.dtype, def.endian)
            .ok()?;
        let shadow_raw = self
            .shadow
            .read_value(address, def.dtype, def.endian)
            .ok()?;
        let raw = if self.compare {
            self.donor
                .read_value(address, def.dtype, def.endian)
                .unwrap_or(shadow_raw)
        } else {
            shadow_raw
        };
        let stock_eng = evaluate_scaling(&def.scaling.equation, stock_raw).ok()?;
        let active_eng = evaluate_scaling(&def.scaling.equation, raw).ok()?;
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
        let changed = if self.compare {
            stock_raw != raw
        } else {
            (address..address.saturating_add(sz)).any(|off| self.modified_offsets.contains(&off))
        };
        val.is_finite().then_some((raw, val, stock_eng, changed))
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
        self.def.rows
    }
    fn col_count(&self) -> usize {
        self.def.cols + 1
    }
    fn revision(&self) -> u64 {
        (self.map as u64 + 1)
            | ((self.palette as u64) << 8)
            | ((self.display_mode as u64) << 12)
            | (u64::from(self.compare) << 16)
            | (self.session_rev.wrapping_shl(18))
    }

    fn column(&self, col: usize) -> GridColumn {
        let def = &self.def;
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
            GridColumn::new(header, self.cell_width)
                .align(CellAlign::Right)
                .editable()
        }
    }

    fn cell(&self, row: usize, col: usize, out: &mut CellContent<'_>) {
        let def = &self.def;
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
    let def = &app.session.defs[app.selected_map];
    if matches!(def.kind, MapKind::Constant | MapKind::Flag) && !app.force_scalar_grid {
        return crate::scalar::view(app, width, height);
    }
    let is_1d = def.rows == 1 && def.cols > 1;
    let map_dirty_count = app.session.map_changed_cell_count(app.selected_map);
    let undo = app.session.undo_status();
    let mut source = Matrix::from_session(
        &app.session,
        app.selected_map,
        k,
        app.palette,
        app.display_mode,
        app.matrix_compare,
    );
    let compact_cols = width < 640 || app.matrix_compact;
    source.axis_width = if compact_cols { 72 } else { 78 };
    let inner_w = width.saturating_sub(2).max(200);
    let raw_cw = (inner_w.saturating_sub(source.axis_width + 18)) / def.cols.max(1) as u16;
    source.cell_width = if app.matrix_fit {
        raw_cw.clamp(40, 80)
    } else if app.matrix_compact {
        raw_cw.clamp(48, 66)
    } else {
        raw_cw.clamp(56, 80)
    };
    let (min_v, avg_v, max_v) = source.stats();
    let unit = if matches!(app.display_mode, DisplayMode::RawDec | DisplayMode::RawHex) {
        "raw"
    } else if app.display_mode == DisplayMode::PctDelta {
        "%"
    } else {
        def.scaling.unit.as_str()
    };

    let row_h = if app.matrix_compact || height < 460 {
        22u16
    } else {
        26u16
    };
    let hdr_h = if app.matrix_compact { 24u16 } else { 28u16 };
    let show_curve = is_1d || app.show_slice_chart;
    let curve_h = if show_curve { 154u16 } else { 0 };
    let chrome_reserve = 222u16 + curve_h;
    // Reserve 18px horizontal scrollbar clearance so the final heatmap row never clips.
    let natural_grid_h = (def.rows as u16 * row_h) + hdr_h + 18;
    let grid_h = if app.matrix_detail {
        height.saturating_sub(chrome_reserve).max(150)
    } else {
        height
            .saturating_sub(chrome_reserve)
            .max(110)
            .min(natural_grid_h)
    };

    let grid_style = GridStyle {
        surface: SurfaceStyle::new()
            .fill(k.surface)
            .border(k.surface)
            .radius(0),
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
            .font_family("JetBrains Mono")
    } else {
        DataGrid::new("matrix", label, Arc::new(source))
            .height(grid_h)
            .row_height(row_h)
            .header_height(hdr_h)
            .frozen(0, 1)
            .style(grid_style)
            .font_family("JetBrains Mono")
    };
    let mut grid = grid;
    if let Some(state) = &app.grid_state {
        grid = grid
            .scroll(state.scroll.0, state.scroll.1)
            .selection(state.focused_cell, state.selection.clone());
    }

    // Row 1: compact TOOLS strip matching React HeatmapAnalysisBar
    let mut analysis_row = Row::new("matrix_analysis_row")
        .align(Align::Center)
        .spacing(0, 5)
        .label(Label::themed("tools_lbl", "TOOLS").text_style(sans_bold(10, k.muted)))
        .width(Width::Content)
        .button(
            action_btn("checksum_tool", "Checksum", false, false, k)
                .icon_source(icons::shield_check(12)),
        )
        .width(Width::Content)
        .label(Label::themed("tools_spacer", ""))
        .width(Width::flex(1));
    if width >= 660 {
        analysis_row = analysis_row
            .label(
                Label::themed(
                    "ro_hint",
                    if app.matrix_compare {
                        "Amber: donor vs stock"
                    } else if map_dirty_count > 0 {
                        "Amber: edited vs stock · Shadow RAM"
                    } else {
                        "Offline editing · Shadow RAM"
                    },
                )
                .text_style(sans(10, k.muted)),
            )
            .width(Width::Content);
    }

    let tools_bar = Row::new("tools_wrap")
        .align(Align::Center)
        .spacing(8, 0)
        .row(analysis_row)
        .width(Width::flex(1));

    // Row 2: Map Title, badges, unit, dims, Properties button
    let mut header_row = Row::new("map_header_row")
        .align(Align::Center)
        .spacing(0, 6)
        .icon(
            Icon::from_source("map_hdr_icon", "Calibration table", icons::table_2d(15))
                .color(k.accent),
        )
        .width(Width::Fixed(18))
        .label(Label::themed("map_name", &def.name).text_style(sans_bold(13, k.ink)))
        .width(Width::Content);
    if def.read_only {
        header_row = header_row
            .card(badge_chip("ro_badge", "Read-Only", k.warn_tint, k.warn))
            .width(Width::Content);
    } else if map_dirty_count > 0 {
        header_row = header_row
            .card(badge_chip(
                "mod_badge",
                &format!("Modified ({map_dirty_count})"),
                k.warn_tint,
                k.warn,
            ))
            .width(Width::Content);
    } else {
        header_row = header_row
            .card(badge_chip("ed_badge", "Editable", k.accent_tint, k.accent))
            .width(Width::Content);
    }
    if width >= 720 {
        header_row = header_row
            .card(badge_chip("ver_badge", "Offline", k.ok_tint, k.ok))
            .width(Width::Content);
    }
    header_row = header_row
        .label(Label::themed("hdr_space", ""))
        .width(Width::flex(1));
    if width >= 560 {
        header_row = header_row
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
                    format!("0x{:04X} · {}x{}", def.address, def.rows, def.cols),
                )
                .text_style(mono(10, k.muted)),
            )
            .width(Width::Content);
    }
    header_row = header_row
        .button(action_btn("properties", "Properties", false, false, k))
        .width(Width::Content);

    // Row 3: Live offline editing + display toolbar
    let mut toolbar = Row::toolbar("matrix_tools", "Calibration editing and display")
        .align(Align::Center)
        .spacing(0, 4);
    if width >= 820 {
        toolbar = toolbar
            .button(action_btn("inc_cell", "+0.25", false, def.read_only, k))
            .width(Width::Content)
            .button(action_btn("dec_cell", "-0.25", false, def.read_only, k))
            .width(Width::Content)
            .button(action_btn(
                "bilinear_sel",
                "Bilinear",
                false,
                def.read_only || app.matrix_selection.is_none(),
                k,
            ))
            .width(Width::Content)
            .button(action_btn(
                "smooth3_sel",
                "Smooth 3x3",
                false,
                def.read_only || def.rows < 3 || def.cols < 3,
                k,
            ))
            .width(Width::Content)
            .button(action_btn(
                "undo",
                &format!("Undo ({})", undo.undo_count),
                false,
                !undo.can_undo,
                k,
            ))
            .width(Width::Content)
            .button(action_btn(
                "redo",
                &format!("Redo ({})", undo.redo_count),
                false,
                !undo.can_redo,
                k,
            ))
            .width(Width::Content)
            .button(action_btn(
                "revert_map",
                "Revert",
                false,
                map_dirty_count == 0,
                k,
            ))
            .width(Width::Content);
    } else if width >= 520 {
        toolbar = toolbar
            .button(action_btn("inc_cell", "+0.25", false, def.read_only, k))
            .width(Width::Content)
            .button(action_btn("dec_cell", "-0.25", false, def.read_only, k))
            .width(Width::Content)
            .button(action_btn("undo", "Undo", false, !undo.can_undo, k))
            .width(Width::Content)
            .button(action_btn("redo", "Redo", false, !undo.can_redo, k))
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
                "Donor"
            } else {
                "Shadow"
            },
            app.matrix_compare,
            false,
            k,
        ))
        .width(Width::Content);
    if width >= 580 {
        toolbar = toolbar
            .button(action_btn(
                "compact_toggle",
                if app.matrix_compact { "Dense" } else { "Std" },
                app.matrix_compact,
                false,
                k,
            ))
            .width(Width::Content)
            .button(action_btn(
                "fit_toggle",
                if app.matrix_fit { "Fit" } else { "Auto" },
                app.matrix_fit,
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
    }

    // Row 4: Focused-cell inline offline editor bar (hides Axis BP inputs when narrow < 640px)
    let (fr, fc) = app.matrix_focused_cell;
    let cell_addr = def.address + (fr * def.cols + fc) * def.dtype.byte_size();
    let (_, _, stock_eng, cell_changed) = app
        .session
        .read_cell(app.selected_map, fr, fc)
        .unwrap_or((0.0, 0.0, 0.0, false));
    let mut edit_row = Row::new("matrix_edit")
        .align(Align::Center)
        .spacing(0, 5)
        .label(
            Label::themed("me_coord", format!("[{fr},{fc}] 0x{cell_addr:04X}"))
                .text_style(mono(10, k.accent)),
        )
        .width(Width::Content)
        .label(
            Label::themed("me_orig", format!("Stock {stock_eng:.2}")).text_style(mono(10, k.muted)),
        )
        .width(Width::Content)
        .text_input(
            TextInput::new("cell_value", "Cell value", &app.matrix_edit_input)
                .hide_label(true)
                .placeholder("value")
                .text_style(mono(11, k.ink))
                .surface(input_surface(k)),
        )
        .width(Width::Fixed(if width < 640 { 76 } else { 96 }))
        .button(action_btn("apply_cell", "Apply", true, def.read_only, k))
        .width(Width::Content)
        .button(action_btn("cancel_cell", "Cancel", false, false, k))
        .width(Width::Content)
        .button(action_btn("revert_cell", "Orig", false, !cell_changed, k))
        .width(Width::Content);
    if width >= 640 {
        edit_row = edit_row
            .button(action_btn(
                "axis_toggle_xy",
                if app.parity.axis_is_y {
                    "Axis Y"
                } else {
                    "Axis X"
                },
                false,
                false,
                k,
            ))
            .width(Width::Content)
            .text_input(
                TextInput::new("axis_idx", "Axis index", &app.parity.axis_index_input)
                    .hide_label(true)
                    .placeholder("idx")
                    .text_style(mono(10, k.ink))
                    .surface(input_surface(k)),
            )
            .width(Width::Fixed(36))
            .text_input(
                TextInput::new("axis_val", "Axis value", &app.parity.axis_value_input)
                    .hide_label(true)
                    .placeholder("bp")
                    .text_style(mono(10, k.ink))
                    .surface(input_surface(k)),
            )
            .width(Width::Fixed(58))
            .button(action_btn("axis_apply", "Set BP", false, def.read_only, k))
            .width(Width::Content);
    }
    let edit_row = edit_row
        .label(Label::themed("me_sp", ""))
        .width(Width::flex(1));

    // Footer bar: selection stats + compact heatmap legend + shortcut keycaps
    let chg_cnt = app.session.map_changed_cell_count(app.selected_map);
    let stats_txt = if chg_cnt > 0 {
        format!(
            "Min: {min_v:.2} {unit}  Avg: {avg_v:.2} {unit}  Max: {max_v:.2} {unit}  |  *{chg_cnt} chg"
        )
    } else {
        format!("Min: {min_v:.2} {unit}  Avg: {avg_v:.2} {unit}  Max: {max_v:.2} {unit}")
    };
    let mut footer_row = Row::new("matrix_footer_row")
        .align(Align::Center)
        .spacing(0, 6)
        .custom(heatmap_legend(app.palette, k))
        .width(Width::Fixed(58))
        .label(Label::themed("mx_pal", app.palette.label()).text_style(sans(9, k.muted)))
        .width(Width::Content)
        .label(Label::themed("matrix_stats", stats_txt).text_style(mono(10, k.secondary)))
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

    let padded_hdr = Row::new("hdr_pad")
        .align(Align::Center)
        .spacing(10, 0)
        .row(header_row)
        .width(Width::flex(1));
    let padded_tb = Row::new("tb_pad")
        .align(Align::Center)
        .spacing(10, 0)
        .row(toolbar)
        .width(Width::flex(1));
    let padded_ft = Row::new("ft_pad")
        .align(Align::Center)
        .spacing(10, 0)
        .row(footer_row)
        .width(Width::flex(1));

    let padded_ed = Row::new("ed_pad")
        .align(Align::Center)
        .spacing(10, 4)
        .row(edit_row)
        .width(Width::flex(1));

    let mut inner = Column::nested("map_card_inner")
        .spacing(0, 0)
        .row(tools_bar)
        .separator(Separator::new("mx_sep_tools"))
        .row(padded_hdr)
        .row(padded_tb)
        .separator(Separator::new("mx_sep_ed"))
        .row(padded_ed);

    if let Some(fb) = &app.matrix_feedback {
        let (bg, fg) = if fb.is_error {
            (k.danger_tint, k.danger)
        } else {
            (k.ok_tint, k.ok)
        };
        let fb_msg: String = fb.message.chars().take(104).collect();
        inner = inner.row(
            Row::new("me_fb_row")
                .align(Align::Center)
                .spacing(10, 2)
                .card(badge_chip("me_fb", &fb_msg, bg, fg))
                .width(Width::flex(1)),
        );
    }

    if show_curve {
        inner = inner.row(
            Row::new("curve_pad")
                .spacing(8, 0)
                .custom(curve_profile_chart(
                    app,
                    inner_w.saturating_sub(16),
                    curve_h.saturating_sub(6),
                ))
                .width(Width::flex(1)),
        );
    }

    inner = inner
        .data_grid(grid)
        .separator(Separator::new("mx_sep_foot"))
        .row(padded_ft);

    let framed = Card::new("Calibration table", inner).style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(6),
        padding: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    });

    Column::nested("map_table").spacing(0, 0).card(framed)
}

fn heatmap_legend(palette: HeatmapPalette, k: KiviTokens) -> lutara::Custom {
    lutara::Custom::graphic("hm_legend", "Heatmap color scale", 58, 12).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        let w = (r - l).max(8);
        let h = (b - t).clamp(6, 10);
        let y = t + (b - t - h) / 2;
        let segs = 8i32;
        for i in 0..segs {
            let x0 = l + (w * i) / segs;
            let x1 = l + (w * (i + 1)) / segs;
            let ratio = i as f64 / (segs - 1) as f64;
            ctx.scene.rect(
                Rect::new(x0, y, (x1 - x0).max(1), h),
                ctx.clip,
                palette.sample(ratio),
            );
        }
        ctx.scene
            .rounded_border(Rect::new(l, y, w, h), ctx.clip, 2, 1, k.border);
        Ok(())
    })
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

fn curve_profile_chart(app: &PilotApp, width: u16, height: u16) -> lutara::Custom {
    let k = app.tokens();
    let def = &app.session.defs[app.selected_map];
    let orig = app.session.original();
    let shadow = app.session.shadow();
    let map_idx = app.selected_map;
    let compare = app.matrix_compare || app.session.map_changed_cell_count(map_idx) > 0;
    let mut stock_pts = Vec::with_capacity(def.cols);
    let mut comp_pts = Vec::with_capacity(def.cols);
    let mut x_labels = Vec::with_capacity(def.cols);
    for c in 0..def.cols {
        let addr = def.address + c * def.dtype.byte_size();
        let s_raw = orig.read_value(addr, def.dtype, def.endian).unwrap_or(0.0);
        let c_raw = if app.matrix_compare {
            app.session
                .donor_compare()
                .read_value(addr, def.dtype, def.endian)
                .unwrap_or(s_raw)
        } else {
            shadow
                .read_value(addr, def.dtype, def.endian)
                .unwrap_or(s_raw)
        };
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
        app.session.defs[map_idx].name, def.cols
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_preserves_row_major_addresses_and_real_axis_labels() {
        let app = PilotApp::new();
        let matrix = Matrix::from_session(
            &app.session,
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
        assert_eq!(matrix.cell_address(2, 1), Some(0x0430));
        assert_eq!(matrix.value(2, 1), Some((1967.0, 19.67, 18.72, true)));
    }
}
