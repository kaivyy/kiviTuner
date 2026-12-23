use std::sync::Arc;

use kivi_core::types::{DType, Endian};
use lutara::prelude::*;
use lutara::{Custom, Rect, TextStyle};

use crate::app::PilotApp;
use crate::fixture::PilotFixture;
use crate::theme::tool;

const MAX_BINS: usize = 384;

pub struct Waveform {
    pub offset: usize,
    pub zoom: u8,
    pub wide: bool,
}

impl Default for Waveform {
    fn default() -> Self {
        Self {
            offset: 0,
            zoom: 4,
            wide: false,
        }
    }
}

impl Waveform {
    pub fn range(&self, length: usize) -> std::ops::Range<usize> {
        let span = (16_384 >> self.zoom.min(5)).min(length);
        let start = self.offset.min(length.saturating_sub(span)) & !1;
        start..start + span
    }

    pub fn change(&mut self, key: &str, length: usize) -> bool {
        let range = self.range(length);
        let step = range.len() / 2;
        match key {
            "back" => self.offset = range.start.saturating_sub(step),
            "next" => self.offset = range.start.saturating_add(step),
            "zoom_in" if self.zoom < 5 => self.zoom += 1,
            "zoom_out" if self.zoom > 0 => self.zoom -= 1,
            "depth" => self.wide = !self.wide,
            _ => return false,
        }
        self.offset = self.range(length).start;
        true
    }
}

fn envelope(slice: &[u8], wide: bool, bins: usize, mut emit: impl FnMut(usize, f64, f64)) {
    let stride = if wide { 2 } else { 1 };
    let dtype = if wide { DType::U16 } else { DType::U8 };
    let max: f64 = if wide { 65535.0 } else { 255.0 };
    let count = slice.len() / stride;
    let bins = bins.min(count);
    for col in 0..bins {
        let start = col * count / bins * stride;
        let end = (col + 1) * count / bins * stride;
        let (min, peak) = slice[start..end]
            .chunks_exact(stride)
            .filter_map(|v| dtype.read_f64(v, Endian::Big).ok())
            .fold((max, 0.0_f64), |(min, peak), sample| {
                (min.min(sample), peak.max(sample))
            });
        emit(col, min / max, peak / max);
    }
}

pub fn rom_strip(fixture: Arc<PilotFixture>, start: usize, end: usize, show_defs: bool) -> Custom {
    Custom::graphic("rom_layout", "ROM address ranges", 200, 20)
        .value(format!("0x{start:04X} – 0x{end:04X}"))
        .paint(move |ctx| {
            let [l, t, r, _] = ctx.bounds.edges();
            let width = (r - l).max(1);
            let length = fixture.original.len().max(1);
            let x = |n: usize| l + ((n.min(length) as u64 * width as u64) / length as u64) as i32;
            let c = ctx.theme.colors;
            ctx.scene
                .rect(Rect::new(l, t + 7, width, 7), ctx.clip, c.surface_elevated);
            ctx.scene.rect(
                Rect::new(x(start), t + 7, (x(end) - x(start)).max(1), 7),
                ctx.clip,
                c.accent,
            );
            for def in fixture.defs.iter().filter(|_| show_defs) {
                let map_end = def.address + def.rows * def.cols * def.dtype.byte_size();
                ctx.scene.rect(
                    Rect::new(
                        x(def.address),
                        t + 7,
                        (x(map_end) - x(def.address)).max(1),
                        7,
                    ),
                    ctx.clip,
                    c.warning,
                );
            }
            Ok(())
        })
}

pub fn view(app: &PilotApp, width: u16, height: u16) -> Column {
    let range = app.waveform.range(app.fixture.original.len());
    let mut tools = Row::toolbar("wave_tools", "Waveform navigation").spacing(2, 4);
    for (key, label, disabled) in [
        (
            "depth",
            if app.waveform.wide {
                "16-bit BE"
            } else {
                "8-bit"
            },
            false,
        ),
        ("back", "Prev", range.start == 0),
        ("next", "Next", range.end == app.fixture.original.len()),
        ("zoom_in", "Zoom +", app.waveform.zoom == 5),
        ("zoom_out", "Zoom −", app.waveform.zoom == 0),
    ] {
        tools = tools
            .button(tool(key, label).disabled(disabled))
            .width(Width::Content);
    }

    let source = app.fixture.clone();
    let samples = range.clone();
    let wide = app.waveform.wide;
    let plot = Custom::graphic(
        "binary_trace",
        "ROM waveform · minimum and maximum by visible bin",
        width,
        height.saturating_sub(88).max(80),
    )
    .value(format!("{} bytes", range.len()))
    .paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        let top = t + 14;
        let plot_height = (b - top - 21).max(1);
        let plot_width = (r - l - 42).max(1);
        let left = l + 38;
        let c = ctx.theme.colors;
        ctx.scene.rect(ctx.bounds, ctx.clip, c.surface);
        for row in 0..=4 {
            let y = top + plot_height * row / 4;
            ctx.scene
                .rect(Rect::new(left, y, plot_width, 1), ctx.clip, c.border_subtle);
            let max = if wide { 65535 } else { 255 };
            ctx.text.append_text_right(
                ctx.scene,
                &(max * (4 - row) / 4).to_string(),
                TextStyle::new(9, c.muted),
                Rect::new(l, y - 5, 34, 13),
                ctx.clip,
            )?;
        }
        for col in 0..=4 {
            let x = left + (plot_width - 1) * col / 4;
            ctx.scene
                .rect(Rect::new(x, top, 1, plot_height), ctx.clip, c.border_subtle);
        }
        let pixels = (plot_width as usize).min(MAX_BINS);
        let bytes = &source.original.as_slice()[samples.clone()];
        let count = pixels.min(bytes.len() / if wide { 2 } else { 1 });
        envelope(bytes, wide, pixels, |col, min, max| {
            let x = left + (col as i32 * plot_width) / count as i32;
            let y = top + ((1.0 - max) * f64::from(plot_height)).round() as i32;
            let height = (((max - min) * f64::from(plot_height)).round() as i32).max(1);
            ctx.scene
                .rect(Rect::new(x, y, 1, height), ctx.clip, c.accent);
        });
        ctx.text.append_text(
            ctx.scene,
            &format!("0x{:04X}", samples.start),
            TextStyle::new(10, c.muted),
            Rect::new(left, b - 18, 80, 17),
            ctx.clip,
        )?;
        ctx.text.append_text_right(
            ctx.scene,
            &format!("0x{:04X}", samples.end),
            TextStyle::new(10, c.muted),
            Rect::new(r - 86, b - 18, 81, 17),
            ctx.clip,
        )?;
        Ok(())
    });

    Column::nested("waveform")
        .spacing(2, 3)
        .row(tools)
        .custom(rom_strip(
            app.fixture.clone(),
            range.start,
            range.end,
            app.document.has_defs(),
        ))
        .custom(plot)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimation_preserves_spikes_and_navigation_stays_in_rom() {
        let mut peaks = Vec::new();
        envelope(&[0, 0, 255, 0, 0, 0, 0, 0], false, 2, |_, low, high| {
            peaks.push((low, high))
        });
        assert_eq!(peaks, [(0.0, 1.0), (0.0, 0.0)]);
        let mut wave = Waveform {
            zoom: 0,
            ..Waveform::default()
        };
        for _ in 0..40 {
            wave.change("next", 65536);
        }
        assert_eq!(wave.range(65536).end, 65536);
        assert!(wave.change("zoom_in", 65536));
        assert_eq!(wave.range(65536).len(), 8192);
    }
}
