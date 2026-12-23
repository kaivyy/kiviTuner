use std::sync::Arc;

use kivi_defs::evaluate_scaling;
use lutara::prelude::*;
use lutara::{CellAlign, CellContent, CellTone, DataGrid, DataGridSource, GridColumn, Palette};

use crate::app::PilotApp;
use crate::fixture::{CalibEntry, PilotFixture};

pub struct Matrix {
    fixture: Arc<PilotFixture>,
    map: usize,
    first: usize,
    colors: Palette,
    raw: bool,
    compare: bool,
    low: f64,
    high: f64,
    cell_width: u16,
}

impl Matrix {
    pub fn new(
        fixture: Arc<PilotFixture>,
        map: usize,
        colors: Palette,
        raw: bool,
        compare: bool,
    ) -> Self {
        let def = &fixture.defs[map];
        let first = fixture
            .entries
            .partition_point(|cell| (cell.address as usize) < def.address);
        let mut matrix = Self {
            fixture,
            map,
            first,
            colors,
            raw,
            compare,
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
            cell_width: 58,
        };
        for row in 0..matrix.row_count() {
            for col in 1..matrix.col_count() {
                if let Some((_, value, _)) = matrix.value(row, col) {
                    matrix.low = matrix.low.min(value);
                    matrix.high = matrix.high.max(value);
                }
            }
        }
        matrix
    }

    fn entry(&self, row: usize, col: usize) -> Option<&CalibEntry> {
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

    pub fn value(&self, row: usize, col: usize) -> Option<(f64, f64, bool)> {
        let entry = self.entry(row, col)?;
        let def = &self.fixture.defs[self.map];
        let address = entry.address as usize;
        let stock = self
            .fixture
            .original
            .read_value(address, def.dtype, def.endian)
            .ok()?;
        let comparison = self
            .fixture
            .modified
            .read_value(address, def.dtype, def.endian)
            .ok()?;
        let raw = if self.compare { comparison } else { stock };
        let value = if self.raw {
            raw
        } else {
            evaluate_scaling(entry.equation, raw).ok()?
        };
        value
            .is_finite()
            .then_some((raw, value, self.compare && stock != comparison))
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
        self.map as u64 + 1
    }

    fn column(&self, col: usize) -> GridColumn {
        if col == 0 {
            GridColumn::new("Row", 49).align(CellAlign::Right)
        } else {
            GridColumn::new((col - 1).to_string(), self.cell_width).align(CellAlign::Right)
        }
    }

    fn cell(&self, row: usize, col: usize, out: &mut CellContent<'_>) {
        if col == 0 {
            out.set_fmt(format_args!("{row}")).tone(CellTone::Muted);
        } else if let Some((raw, value, changed)) = self.value(row, col) {
            let mix = if self.high > self.low {
                ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let blue = Color::rgb(30, 64, 175);
            let green = Color::rgb(22, 163, 74);
            let red = Color::rgb(220, 38, 38);
            let ramp = if mix <= 0.5 {
                blue.mix(green, (mix * 510.0) as u8)
            } else {
                green.mix(red, ((mix - 0.5) * 510.0) as u8)
            };
            let fill = if changed {
                self.colors.surface.mix(self.colors.warning, 93)
            } else {
                self.colors
                    .surface
                    .mix(ramp, if self.colors.is_light() { 218 } else { 182 })
            };
            let light = Color::rgb(248, 250, 252);
            let dark = Color::rgb(9, 13, 22);
            let ink = if light.contrast_ratio(fill) >= dark.contrast_ratio(fill) {
                light
            } else {
                dark
            };
            if self.raw {
                out.set_fmt(format_args!("{raw:.0}"));
            } else {
                out.set_fmt(format_args!("{value:.2}"));
            }
            out.tone(CellTone::Custom {
                fg: ink,
                bg: Some(fill),
            });
        }
    }
}

pub fn view(app: &PilotApp, width: u16, height: u16) -> Column {
    if !app.document.has_defs() {
        return Column::nested("map_empty")
            .spacing(12, 4)
            .label(Label::themed(
                "no_maps",
                "No definitions loaded for this ROM",
            ));
    }
    let def = &app.fixture.defs[app.selected_map];
    let mut source = Matrix::new(
        app.fixture.clone(),
        app.selected_map,
        app.active_theme().colors,
        app.matrix_raw,
        app.matrix_compare,
    );
    source.cell_width = (width.saturating_sub(62) / def.cols.max(1) as u16).clamp(48, 116);
    let source = Arc::new(source);
    let unit = source.entry(0, 1).map_or("", |cell| cell.unit);
    let label = if app.matrix_detail {
        "Cell details"
    } else {
        &def.name
    };
    let grid = if app.matrix_detail {
        DataGrid::new("maps", label, app.grid_source.clone()).height(height.saturating_sub(66))
    } else {
        DataGrid::new("matrix", label, source).height(height.min((def.rows * 25 + 34) as u16))
    };
    let mut grid = grid.row_height(25).header_height(26).frozen(0, 1);
    if let Some(state) = &app.grid_state {
        grid = grid
            .scroll(state.scroll.0, state.scroll.1)
            .selection(state.focused_cell, state.selection.clone());
    }
    Column::nested("map_table")
        .spacing(0, 5)
        .row(
            Row::toolbar("matrix_tools", "Calibration display")
                .spacing(2, 5)
                .label(Label::themed("map_name", &def.name).tone(LabelTone::Subheading))
                .width(Width::flex(1))
                .button(crate::theme::tool(
                    "raw",
                    if app.matrix_raw { "Raw" } else { "Eng" },
                ))
                .width(Width::Fixed(58))
                .button(crate::theme::tool(
                    "compare",
                    if app.matrix_compare {
                        "Compare"
                    } else {
                        "Stock"
                    },
                ))
                .width(Width::Fixed(76))
                .button(crate::theme::tool(
                    "detail",
                    if app.matrix_detail { "Matrix" } else { "Cells" },
                ))
                .width(Width::Fixed(64)),
        )
        .label(
            Label::themed(
                "map_meta",
                format!(
                    "0x{:04X}   ·   {} × {}   ·   {}   ·   Blue → green → red   ·   Amber: changed",
                    def.address,
                    def.rows,
                    def.cols,
                    if app.matrix_raw { "Raw" } else { unit }
                ),
            )
            .tone(LabelTone::Caption),
        )
        .data_grid(grid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_preserves_row_major_addresses_and_engineering_values() {
        let app = PilotApp::new();
        let colors = app.active_theme().colors;
        let matrix = Matrix::new(app.fixture.clone(), 0, colors, false, true);
        assert_eq!((matrix.row_count(), matrix.col_count()), (8, 13));
        assert_eq!(matrix.value(0, 1), Some((1200.0, 12.0, false)));
        assert_eq!(matrix.entry(2, 1).unwrap().address, 0x0430);
        assert_eq!(matrix.value(2, 1), Some((1967.0, 19.67, true)));
        assert!(matrix.value(8, 1).is_none());
        assert!(matrix.value(0, 13).is_none());
        let raw = Matrix::new(app.fixture.clone(), 2, colors, true, true);
        assert_eq!((raw.row_count(), raw.col_count()), (6, 9));
        assert_eq!(raw.value(0, 1), Some((1050.0, 1050.0, false)));
    }
}
