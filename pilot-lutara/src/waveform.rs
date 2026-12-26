use kivi_core::types::{DType, Endian};
use lutara::prelude::*;
use lutara::{Custom, Rect};

use crate::app::PilotApp;
use crate::fixture::{MemorySegment, SegmentClass};
use crate::icons;
use crate::theme::{action_btn, mono, sans, sans_bold, segmented_btn};

const MAX_BINS: usize = 360;

pub struct Waveform {
    pub offset: usize,
    pub zoom: u8,
    pub wide: bool,
    pub big_endian: bool,
    pub pitch: u8,
    pub pan_mode: bool,
}

impl Default for Waveform {
    fn default() -> Self {
        Self {
            offset: 0,
            zoom: 4,
            wide: false,
            big_endian: true,
            pitch: 16,
            pan_mode: false,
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
            "fit" => {
                self.offset = 0;
                self.zoom = 0;
            }
            "depth" => self.wide = !self.wide,
            "bit_8" => self.wide = false,
            "bit_16" => self.wide = true,
            "endian" => self.big_endian = !self.big_endian,
            "end_le" => self.big_endian = false,
            "end_be" => self.big_endian = true,
            "pitch_dec" => self.pitch = self.pitch.saturating_sub(4).max(4),
            "pitch_inc" => self.pitch = (self.pitch + 4).min(64),
            "mode_select" => self.pan_mode = false,
            "mode_pan" => self.pan_mode = true,
            _ => return false,
        }
        self.offset = self.range(length).start;
        true
    }
}

fn envelope(
    slice: &[u8],
    wide: bool,
    big_endian: bool,
    bins: usize,
    mut emit: impl FnMut(usize, f64, f64),
) {
    let stride = if wide { 2 } else { 1 };
    let dtype = if wide { DType::U16 } else { DType::U8 };
    let endian = if big_endian {
        Endian::Big
    } else {
        Endian::Little
    };
    let max: f64 = if wide { 65535.0 } else { 255.0 };
    let count = slice.len() / stride;
    if count == 0 {
        return;
    }
    let bins = bins.min(count).max(1);
    for col in 0..bins {
        let start = col * count / bins * stride;
        let end = ((col + 1) * count / bins * stride)
            .max(start + stride)
            .min(slice.len());
        let (min, peak) = slice[start..end]
            .chunks_exact(stride)
            .filter_map(|v| dtype.read_f64(v, endian).ok())
            .fold((max, 0.0_f64), |(min, peak), sample| {
                (min.min(sample), peak.max(sample))
            });
        emit(col, min / max, peak / max);
    }
}

/// Shared titled ROM Layout card reading live `session` length, definitions, and segments.
pub fn rom_layout_card(
    app: &PilotApp,
    start: usize,
    end: usize,
    show_defs: bool,
    show_legend: bool,
    width: u16,
    dark: bool,
) -> Custom {
    let k = crate::theme::tokens(dark);
    let height = if show_legend { 70u16 } else { 48u16 };
    let total = app.session.shadow().len().max(1);
    let use_fixture_segs = app.session.source_path.is_none()
        && app.session.name == "synthetic-pilot.bin"
        && app.session.shadow().len() == app.fixture.original.len();
    let segments: Vec<MemorySegment> = if use_fixture_segs {
        app.fixture.segments.clone()
    } else if app.document.has_rom() {
        let raw = app.session.shadow().as_slice();
        let buckets = 16usize.min(raw.len()).max(1);
        let step = raw.len().div_ceil(buckets).max(1);
        (0..buckets)
            .filter_map(|i| {
                let s = i * step;
                if s >= raw.len() {
                    return None;
                }
                let e = (s + step).min(raw.len());
                let sample_len = (e - s).min(256);
                let sample = &raw[s..s + sample_len];
                let class = if sample.iter().all(|&b| b == 0xFF || b == 0x00) {
                    SegmentClass::Blank
                } else {
                    SegmentClass::Calibration
                };
                Some(MemorySegment {
                    name: String::new(),
                    class,
                    start: s,
                    end: e,
                    entropy: 0.0,
                    mapped_tables: 0,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut mapped_bytes = 0usize;
    let mut def_spans = Vec::new();
    if show_defs {
        let stride = (app.session.defs.len() / 256).max(1);
        for (idx, d) in app.session.defs.iter().enumerate() {
            let span = d
                .rows
                .saturating_mul(d.cols)
                .saturating_mul(d.dtype.byte_size());
            mapped_bytes = mapped_bytes.saturating_add(span);
            if idx % stride == 0 && def_spans.len() < 256 {
                def_spans.push((d.address, d.address.saturating_add(span)));
            }
        }
    }
    let cal_bytes: usize = segments
        .iter()
        .filter(|s| s.class == SegmentClass::Calibration)
        .map(|s| s.len())
        .sum();
    let mapped_pct = if cal_bytes > 0 && show_defs {
        ((mapped_bytes as f64 / cal_bytes as f64) * 100.0).min(100.0)
    } else {
        0.0
    };
    let cursor_str = format!("Cursor 0x{start:04X}");
    let value_str = format!("0x{start:04X} - 0x{end:04X}");

    Custom::graphic("rom_layout", "ROM address ranges", width, height)
        .value(value_str)
        .paint(move |ctx| {
            let [l, t, r, _] = ctx.bounds.edges();
            ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 6, k.surface);
            ctx.scene
                .rounded_border(ctx.bounds, ctx.clip, 6, 1, k.border);

            ctx.text.append_text(
                ctx.scene,
                "ROM Layout",
                sans_bold(11, k.ink),
                Rect::new(l + 10, t + 6, 86, 16),
                ctx.clip,
            )?;
            ctx.text.append_text(
                ctx.scene,
                &format!("Mapped {mapped_pct:.1}% of Cal"),
                sans(10, k.muted),
                Rect::new(l + 96, t + 7, 160, 14),
                ctx.clip,
            )?;
            ctx.text.append_text_right(
                ctx.scene,
                &cursor_str,
                mono(10, k.secondary),
                Rect::new(r - 128, t + 7, 118, 14),
                ctx.clip,
            )?;

            let bar_l = l + 10;
            let bar_w = (r - l - 20).max(1);
            let bar_t = t + 26;
            let bar_h = 10;
            let x_of =
                |n: usize| bar_l + ((n.min(total) as u64 * bar_w as u64) / total as u64) as i32;

            ctx.scene
                .rounded_rect(Rect::new(bar_l, bar_t, bar_w, bar_h), ctx.clip, 3, k.bg);
            for seg in &segments {
                let sx0 = x_of(seg.start);
                let sx1 = x_of(seg.end);
                let c = match seg.class {
                    SegmentClass::Calibration => k.accent.opacity(210),
                    SegmentClass::Code => k.border_strong,
                    SegmentClass::BootVectors => k.warn.opacity(210),
                    SegmentClass::HighEntropy => k.danger.opacity(190),
                    SegmentClass::Blank => k.border_subtle,
                };
                ctx.scene.rect(
                    Rect::new(sx0, bar_t, (sx1 - sx0).max(1), bar_h),
                    ctx.clip,
                    c,
                );
            }
            for &(addr, map_end) in &def_spans {
                let sx0 = x_of(addr);
                let sx1 = x_of(map_end);
                ctx.scene.rect(
                    Rect::new(sx0, bar_t, (sx1 - sx0).max(2), bar_h),
                    ctx.clip,
                    k.ok,
                );
            }
            // Active viewport marker overlay
            let vx0 = x_of(start);
            let vx1 = x_of(end);
            ctx.scene.rounded_border(
                Rect::new(vx0, bar_t - 2, (vx1 - vx0).max(3), bar_h + 4),
                ctx.clip,
                2,
                1,
                k.ink,
            );

            if show_legend {
                let items: [(&str, Color); 5] = [
                    ("Mapped Tables", k.ok),
                    ("Calibration", k.accent),
                    ("Code", k.border_strong),
                    ("Boot / Checksum", k.warn),
                    ("High Entropy", k.danger),
                ];
                let mut lx = l + 10;
                let ly = t + 46;
                for (name, color) in items {
                    if lx + 92 > r - 6 {
                        break;
                    }
                    ctx.scene
                        .rounded_rect(Rect::new(lx, ly + 2, 8, 8), ctx.clip, 2, color);
                    ctx.text.append_text(
                        ctx.scene,
                        name,
                        sans(10, k.secondary),
                        Rect::new(lx + 12, ly, 92, 14),
                        ctx.clip,
                    )?;
                    lx += (name.len() as i32 * 6) + 28;
                }
            }
            Ok(())
        })
}

fn wave_icon_btn(
    key: &'static str,
    label: &'static str,
    icon_src: lutara::IconSource,
    active: bool,
    disabled: bool,
    k: crate::theme::KiviTokens,
) -> Button {
    Button::themed(key, "")
        .accessible_name(label)
        .icon_source(icon_src)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .disabled(disabled)
        .style(lutara::ButtonStyle {
            fill: Some(if active { k.accent } else { k.bg }),
            foreground: Some(if active {
                k.accent_fg
            } else if disabled {
                k.muted
            } else {
                k.secondary
            }),
            hover_fill: Some(if active { k.accent } else { k.elevated }),
            hover_foreground: Some(if active { k.accent_fg } else { k.ink }),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            border: Some(if active { k.accent } else { k.border }),
            border_width: Some(1),
            radius: Some(5),
            padding: Some((5, 5)),
            ..lutara::ButtonStyle::default()
        })
}

pub fn view(app: &PilotApp, width: u16, height: u16) -> Column {
    let k = app.tokens();
    let range = app.waveform.range(app.session.shadow().len());
    let wide = app.waveform.wide;
    let be = app.waveform.big_endian;
    let compact = height < 420;
    let inner_w = width.saturating_sub(2).max(200);

    let title = if compact {
        format!("ROM Waveform Profile (Pitch: {})", app.waveform.pitch)
    } else {
        "2D Binary ROM Waveform Explorer".to_owned()
    };

    let hdr = Row::new("wave_hdr")
        .height(34)
        .align(Align::Center)
        .spacing(0, 6)
        .label(Label::themed("w_hl", ""))
        .width(Width::Fixed(8))
        .icon(Icon::from_source("wave_ico", "Waveform", icons::activity_wave(14)).color(k.accent))
        .width(Width::Fixed(16))
        .label(Label::themed("wave_title", title).text_style(sans_bold(12, k.ink)))
        .width(Width::Content)
        .label(Label::themed("wave_hsp", ""))
        .width(Width::flex(1))
        .label(
            Label::themed(
                "wave_meta",
                format!("Green mapped · Red diffs · {} B", range.len()),
            )
            .text_style(sans(10, k.muted)),
        )
        .width(Width::Content)
        .label(Label::themed("w_hr", ""))
        .width(Width::Fixed(8));

    let mut tools = Row::toolbar("wave_tools", "Waveform navigation")
        .align(Align::Center)
        .spacing(0, 3)
        .label(Label::themed("wt_pl", ""))
        .width(Width::Fixed(8))
        .button(segmented_btn("bit_8", "8-Bit", !wide, false, k))
        .width(Width::Content)
        .button(segmented_btn("bit_16", "16-Bit", wide, false, k))
        .width(Width::Content)
        .button(segmented_btn("end_le", "LE", !be, false, k))
        .width(Width::Content)
        .button(segmented_btn("end_be", "BE", be, false, k))
        .width(Width::Content);
    if inner_w >= 620 {
        tools = tools
            .label(Label::themed("wt_p_lbl", "Pitch").text_style(sans(10, k.muted)))
            .width(Width::Content)
            .button(action_btn(
                "pitch_dec",
                "-",
                false,
                app.waveform.pitch <= 4,
                k,
            ))
            .width(Width::Fixed(24))
            .label(
                Label::themed("wt_p_val", format!("{}", app.waveform.pitch))
                    .text_style(mono(10, k.accent)),
            )
            .width(Width::Fixed(22))
            .button(action_btn(
                "pitch_inc",
                "+",
                false,
                app.waveform.pitch >= 64,
                k,
            ))
            .width(Width::Fixed(24));
    }
    tools = tools
        .label(Label::themed("wt_sp", ""))
        .width(Width::flex(1))
        .button(wave_icon_btn(
            "mode_select",
            "Select mode",
            icons::mouse_pointer(12),
            !app.waveform.pan_mode,
            false,
            k,
        ))
        .width(Width::Fixed(26))
        .button(wave_icon_btn(
            "mode_pan",
            "Pan mode",
            icons::hand(12),
            app.waveform.pan_mode,
            false,
            k,
        ))
        .width(Width::Fixed(26))
        .button(action_btn("back", "Prev", false, range.start == 0, k))
        .width(Width::Content)
        .button(action_btn(
            "next",
            "Next",
            false,
            range.end == app.session.shadow().len(),
            k,
        ))
        .width(Width::Content)
        .button(wave_icon_btn(
            "zoom_in",
            "Zoom in",
            icons::zoom_in(12),
            false,
            app.waveform.zoom == 5,
            k,
        ))
        .width(Width::Fixed(26))
        .button(wave_icon_btn(
            "zoom_out",
            "Zoom out",
            icons::zoom_out(12),
            false,
            app.waveform.zoom == 0,
            k,
        ))
        .width(Width::Fixed(26))
        .button(wave_icon_btn(
            "fit",
            "Fit full ROM",
            icons::maximize_2(12),
            false,
            false,
            k,
        ))
        .width(Width::Fixed(26))
        .label(Label::themed("wt_pr", ""))
        .width(Width::Fixed(8));

    let shadow_rom = app.session.shadow().clone();
    let live_clusters = app.session.diff_clusters().to_vec();
    let live_defs: Vec<(usize, usize)> = if app.document.has_defs() {
        app.session
            .defs
            .iter()
            .take(512)
            .map(|d| {
                (
                    d.address,
                    d.address
                        .saturating_add(d.rows * d.cols * d.dtype.byte_size()),
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let live_changed: Vec<(usize, usize)> = app
        .session
        .changed_ranges()
        .iter()
        .copied()
        .take(256)
        .collect();
    let samples = range.clone();
    let show_defs = app.document.has_defs();
    let layout_h = 48u16;
    let plot_h = height.saturating_sub(35 + 34 + layout_h + 26).max(76);
    let plot = Custom::graphic(
        "binary_trace",
        "ROM waveform polyline and min/max envelope",
        inner_w,
        plot_h,
    )
    .value(format!("{} bytes", range.len()))
    .paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        let trace_bg = if k.dark {
            Color::rgb(10, 13, 18)
        } else {
            Color::rgb(248, 250, 252)
        };
        ctx.scene.rect(ctx.bounds, ctx.clip, trace_bg);

        let left = l + 52;
        let right = r - 12;
        let top = t + 12;
        let bottom = b - 24;
        let plot_w = (right - left).max(1);
        let plot_h = (bottom - top).max(1);
        let max_val = if wide { 65535u32 } else { 255u32 };

        for row in 0..=4 {
            let y = top + plot_h * row / 4;
            ctx.scene
                .rect(Rect::new(left, y, plot_w, 1), ctx.clip, k.border_subtle);
            let v = max_val * (4 - row as u32) / 4;
            let lbl = if wide {
                format!("0x{v:04X}")
            } else {
                format!("0x{v:02X}")
            };
            ctx.text.append_text_right(
                ctx.scene,
                &lbl,
                mono(9, k.muted),
                Rect::new(l + 4, y - 5, 44, 12),
                ctx.clip,
            )?;
        }
        for col in 0..=4 {
            let x = left + plot_w * col / 4;
            ctx.scene
                .rect(Rect::new(x, top, 1, plot_h), ctx.clip, k.border_subtle);
            let addr = samples.start + samples.len() * col as usize / 4;
            if col < 4 {
                ctx.text.append_text(
                    ctx.scene,
                    &format!("0x{addr:06X}"),
                    mono(9, k.muted),
                    Rect::new(x - 2, bottom + 4, 68, 13),
                    ctx.clip,
                )?;
            } else {
                ctx.text.append_text_right(
                    ctx.scene,
                    &format!("0x{addr:06X}"),
                    mono(9, k.muted),
                    Rect::new(x - 68, bottom + 4, 70, 13),
                    ctx.clip,
                )?;
            }
        }

        // Overlay highlights for mapped definitions & diff clusters inside visible window
        let span = samples.len().max(1);
        if show_defs {
            for &(d_start, d_end) in &live_defs {
                if d_end > samples.start && d_start < samples.end {
                    let s0 = d_start.max(samples.start) - samples.start;
                    let s1 = d_end.min(samples.end) - samples.start;
                    let x0 = left + (s0 as i32 * plot_w) / span as i32;
                    let x1 = left + (s1 as i32 * plot_w) / span as i32;
                    ctx.scene.rect(
                        Rect::new(x0, top, (x1 - x0).max(2), plot_h),
                        ctx.clip,
                        k.ok.opacity(30),
                    );
                }
            }
        }
        for &(c_start, c_end) in &live_changed {
            if c_end > samples.start && c_start < samples.end {
                let s0 = c_start.max(samples.start) - samples.start;
                let s1 = c_end.min(samples.end) - samples.start;
                let x0 = left + (s0 as i32 * plot_w) / span as i32;
                let x1 = left + (s1 as i32 * plot_w) / span as i32;
                ctx.scene.rect(
                    Rect::new(x0, top, (x1 - x0).max(2), plot_h),
                    ctx.clip,
                    k.warn.opacity(95),
                );
            }
        }
        for cl in &live_clusters {
            if cl.end > samples.start && cl.start < samples.end {
                let s0 = cl.start.max(samples.start) - samples.start;
                let s1 = cl.end.min(samples.end) - samples.start;
                let x0 = left + (s0 as i32 * plot_w) / span as i32;
                let x1 = left + (s1 as i32 * plot_w) / span as i32;
                ctx.scene.rect(
                    Rect::new(x0, top, (x1 - x0).max(2), plot_h),
                    ctx.clip,
                    k.danger.opacity(40),
                );
            }
        }

        // Fast crisp min/max envelope bars + mid-connection bars (zero per-frame Canvas rasterizer)
        let bytes = shadow_rom.read_window_vec(samples.start, samples.len());
        let bytes = bytes.as_slice();
        let bins = (plot_w as usize).clamp(2, MAX_BINS);
        let stride = if wide { 2 } else { 1 };
        let count = bins.min(bytes.len() / stride).max(1);
        let bar_w = ((plot_w as f64) / count as f64).ceil().max(1.0) as i32;
        let fill_col = k.accent.opacity(96);
        let mut prev_mid: Option<i32> = None;
        envelope(bytes, wide, be, bins, |col, min, max| {
            let x = left + ((col * plot_w as usize) / count) as i32;
            let y_top = top + ((1.0 - max) * f64::from(plot_h)).round() as i32;
            let y_bot = top + ((1.0 - min) * f64::from(plot_h)).round() as i32;
            let h = (y_bot - y_top).max(1);
            ctx.scene
                .rect(Rect::new(x, y_top, bar_w, h), ctx.clip, fill_col);
            // Crisp upper crest pixel + vertical connector to previous sample mid
            ctx.scene
                .rect(Rect::new(x, y_top, bar_w.max(1), 2), ctx.clip, k.accent);
            let mid = (y_top + y_bot) / 2;
            if let Some(pm) = prev_mid {
                let cy0 = pm.min(mid);
                let ch = (pm - mid).abs().max(1);
                ctx.scene
                    .rect(Rect::new(x, cy0, 1, ch), ctx.clip, k.accent.opacity(165));
            }
            prev_mid = Some(mid);
        });
        Ok(())
    });

    let framed = Card::new(
        "ROM Waveform",
        Column::nested("wave_card_in")
            .spacing(0, 0)
            .row(hdr)
            .separator(Separator::new("wv_sep_1"))
            .row(tools)
            .row(
                Row::new("wv_lay_pad")
                    .spacing(0, 0)
                    .label(Label::themed("wv_ll", ""))
                    .width(Width::Fixed(8))
                    .custom(rom_layout_card(
                        app,
                        range.start,
                        range.end,
                        show_defs,
                        false,
                        inner_w.saturating_sub(16),
                        app.dark_mode,
                    ))
                    .width(Width::flex(1))
                    .label(Label::themed("wv_lr", ""))
                    .width(Width::Fixed(8)),
            )
            .separator(Separator::new("wv_sep_2"))
            .custom(plot),
    )
    .style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(6),
        padding: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    });

    Column::nested("waveform").spacing(0, 0).card(framed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimation_preserves_spikes_and_navigation_stays_in_rom() {
        let mut peaks = Vec::new();
        envelope(
            &[0, 0, 255, 0, 0, 0, 0, 0],
            false,
            true,
            2,
            |_, low, high| peaks.push((low, high)),
        );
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
