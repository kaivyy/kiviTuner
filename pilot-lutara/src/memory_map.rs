use lutara::prelude::*;
use lutara::{Card, Column, Label, Row, Width};

use crate::app::PilotApp;
use crate::document::DocumentSession;
use crate::fixture::{MemorySegment, SegmentClass};
use crate::icons;
use crate::theme::{
    action_btn, badge_chip, bordered_card, mono, mono_bold, sans, sans_bold, segmented_btn,
    KiviTokens,
};

/// Computes bounded-cost dynamic structural segments across any loaded ROM size (up to 64 MiB).
pub fn compute_segments(session: &DocumentSession) -> Vec<MemorySegment> {
    let rom = session.shadow();
    let total = rom.len();
    if total == 0 {
        return Vec::new();
    }
    let buckets = 8usize.min(total);
    let mut out = Vec::with_capacity(buckets);
    for i in 0..buckets {
        let start = (total as u64 * i as u64 / buckets as u64) as usize;
        let end = (total as u64 * (i + 1) as u64 / buckets as u64) as usize;
        let len = end.saturating_sub(start).max(1);
        let sample_len = len.min(4096);
        let sample = rom.read_window_vec(start, sample_len);
        let mut counts = [0u32; 256];
        for &b in &sample {
            counts[usize::from(b)] += 1;
        }
        let inv = 1.0 / sample.len().max(1) as f64;
        let mut entropy = 0.0f64;
        for &c in &counts {
            if c > 0 {
                let p = f64::from(c) * inv;
                entropy -= p * p.log2();
            }
        }
        let blank_ratio = f64::from(counts[0x00] + counts[0xFF]) * inv;
        let mapped_tables = session
            .defs
            .iter()
            .filter(|d| {
                let d_end = d
                    .address
                    .saturating_add(d.rows * d.cols * d.dtype.byte_size());
                d_end > start && d.address < end
            })
            .count();
        let class = if i == 0 && mapped_tables == 0 && blank_ratio < 0.90 {
            SegmentClass::BootVectors
        } else if mapped_tables > 0 {
            SegmentClass::Calibration
        } else if blank_ratio >= 0.92 {
            SegmentClass::Blank
        } else if entropy >= 7.1 {
            SegmentClass::HighEntropy
        } else {
            SegmentClass::Code
        };
        let name = format!("Region {i}: 0x{start:04X}..0x{end:04X}");
        out.push(MemorySegment {
            name,
            class,
            start,
            end,
            entropy,
            mapped_tables,
        });
    }
    out
}

pub fn view(app: &PilotApp, width: u16, _height: u16) -> Column {
    let k = app.tokens();
    let total = app.session.shadow().len().max(1);
    let segments = compute_segments(&app.session);
    let sum_class = |cls: SegmentClass| -> usize {
        segments
            .iter()
            .filter(|s| s.class == cls)
            .map(|s| s.len())
            .sum()
    };
    let code_b = sum_class(SegmentClass::Code);
    let cal_b = sum_class(SegmentClass::Calibration);
    let ent_b = sum_class(SegmentClass::HighEntropy);
    let blank_b = sum_class(SegmentClass::Blank);

    let pct = |b: usize| (b as f64 / total as f64) * 100.0;
    let kb = |b: usize| format!("{:.1} KiB", b as f64 / 1024.0);

    let hdr = Row::new("mm_hdr")
        .align(Align::Center)
        .spacing(0, 6)
        .icon(Icon::from_source("mm_ico", "Memory map", icons::hard_drive(16)).color(k.accent))
        .width(Width::Fixed(20))
        .label(
            Label::themed("mm_title", "ECU Firmware Memory Map").text_style(sans_bold(14, k.ink)),
        )
        .width(Width::Content)
        .card(badge_chip(
            "mm_arch",
            &format!("{} KiB", total.div_ceil(1024)),
            k.bg,
            k.secondary,
        ))
        .width(Width::Content)
        .card(badge_chip(
            "mm_chg",
            &format!("{} edited B", app.session.changed_byte_count()),
            if app.session.is_dirty() {
                k.warn_tint
            } else {
                k.bg
            },
            if app.session.is_dirty() {
                k.warn
            } else {
                k.muted
            },
        ))
        .width(Width::Content)
        .label(Label::themed("mm_sp", ""))
        .width(Width::flex(1))
        .button(
            action_btn("mm_reanalyze", "Re-analyze", false, false, k)
                .icon_source(icons::rotate_ccw(12)),
        )
        .width(Width::Content)
        .button(action_btn("scan_unmapped", "Scan Unmapped", true, false, k))
        .width(Width::Content);

    let cards_row = if width >= 720 {
        Row::new("mm_cards")
            .spacing(0, 8)
            .card(stat_box(
                "sb_code",
                "EXECUTABLE CODE",
                kb(code_b),
                format!("{:.1}% of ROM", pct(code_b)),
                k.ink,
                k,
            ))
            .width(Width::flex(1))
            .card(stat_box(
                "sb_cal",
                "CALIBRATION ZONES",
                kb(cal_b),
                format!("{} mapped defs", app.session.defs.len()),
                k.accent,
                k,
            ))
            .width(Width::flex(1))
            .card(stat_box(
                "sb_ent",
                "HIGH ENTROPY",
                kb(ent_b),
                format!("{:.1}% of ROM", pct(ent_b)),
                k.danger,
                k,
            ))
            .width(Width::flex(1))
            .card(stat_box(
                "sb_blank",
                "BLANK / PADDING",
                kb(blank_b),
                format!("{:.1}% of ROM", pct(blank_b)),
                k.secondary,
                k,
            ))
            .width(Width::flex(1))
    } else {
        Row::new("mm_cards")
            .spacing(0, 6)
            .card(stat_box(
                "sb_code",
                "CODE",
                kb(code_b),
                format!("{:.0}%", pct(code_b)),
                k.ink,
                k,
            ))
            .width(Width::flex(1))
            .card(stat_box(
                "sb_cal",
                "CAL",
                kb(cal_b),
                format!("{} defs", app.session.defs.len()),
                k.accent,
                k,
            ))
            .width(Width::flex(1))
    };

    let active_f = app.memory_filter;
    let filters = Row::toolbar("memory_filters", "Segment filters")
        .align(Align::Center)
        .spacing(0, 4)
        .label(
            Label::themed(
                "mm_seg_title",
                format!("Structural Segments ({})", segments.len()),
            )
            .text_style(sans_bold(11, k.ink)),
        )
        .width(Width::Content)
        .label(Label::themed("mf_sp", ""))
        .width(Width::flex(1))
        .button(segmented_btn(
            "seg_all",
            "All",
            active_f.is_none(),
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "seg_cal",
            "Cal",
            active_f == Some("calibration"),
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "seg_code",
            "Code",
            active_f == Some("code"),
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "seg_boot",
            "Boot",
            active_f == Some("boot"),
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "seg_ent",
            "Entropy",
            active_f == Some("entropy"),
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "seg_blank",
            "Blank",
            active_f == Some("blank"),
            false,
            k,
        ))
        .width(Width::Content);

    let mut rows = Column::nested("memory_rows").spacing(0, 0).row(
        Row::new("mm_tbl_hdr")
            .align(Align::Center)
            .spacing(0, 6)
            .label(Label::themed("h_reg", "REGION").text_style(sans_bold(10, k.muted)))
            .width(Width::flex(2))
            .label(Label::themed("h_cls", "CLASS").text_style(sans_bold(10, k.muted)))
            .width(Width::Fixed(128))
            .label(Label::themed("h_rng", "RANGE").text_style(sans_bold(10, k.muted)))
            .width(Width::Fixed(112))
            .label(Label::themed("h_ent", "ENTROPY").text_style(sans_bold(10, k.muted)))
            .width(Width::Fixed(64))
            .label(Label::themed("h_act", "INSPECT").text_style(sans_bold(10, k.muted)))
            .width(Width::Fixed(128)),
    );

    for (idx, seg) in segments.iter().enumerate() {
        if let Some(f) = active_f {
            if seg.class.filter_key() != f {
                continue;
            }
        }
        let dot_color = match seg.class {
            SegmentClass::Calibration => k.accent,
            SegmentClass::Code => k.border_strong,
            SegmentClass::BootVectors => k.warn,
            SegmentClass::HighEntropy => k.danger,
            SegmentClass::Blank => k.muted,
        };
        rows = rows.row(
            Row::new("memory_rows")
                .keyed(idx as u64 + 1)
                .height(30)
                .align(Align::Center)
                .spacing(0, 6)
                .custom(
                    lutara::Custom::graphic("seg_dot", "", 8, 8).paint(move |ctx| {
                        let [l, t, r, b] = ctx.bounds.edges();
                        let sq = lutara::Rect::new(l, t + (b - t - 8) / 2, 8.min(r - l), 8);
                        ctx.scene.rounded_rect(sq, ctx.clip, 2, dot_color);
                        Ok(())
                    }),
                )
                .width(Width::Fixed(10))
                .label(Label::themed("seg_name", &seg.name).text_style(sans(11, k.ink)))
                .width(Width::flex(2))
                .label(
                    Label::themed(
                        "seg_cls",
                        if seg.mapped_tables > 0 {
                            format!("{} ({})", seg.class.label(), seg.mapped_tables)
                        } else {
                            seg.class.label().to_owned()
                        },
                    )
                    .text_style(sans(10, k.secondary)),
                )
                .width(Width::Fixed(128))
                .label(
                    Label::themed("seg_rng", format!("0x{:04X}..0x{:04X}", seg.start, seg.end))
                        .text_style(mono(10, k.muted)),
                )
                .width(Width::Fixed(112))
                .label(
                    Label::themed("seg_ent", format!("{:.2} b/B", seg.entropy))
                        .text_style(mono(10, k.secondary)),
                )
                .width(Width::Fixed(64))
                .button(
                    action_btn("jump_hex", "Hex", false, false, k)
                        .icon_source(icons::binary_hex(11)),
                )
                .width(Width::Fixed(58))
                .button(
                    action_btn("jump_wave", "Wave", false, false, k)
                        .icon_source(icons::activity_wave(11)),
                )
                .width(Width::Fixed(64)),
        );
    }

    Column::nested("memory_map_view")
        .spacing(0, 8)
        .custom(crate::waveform::rom_layout_card(
            app.fixture.clone(),
            0,
            total,
            app.document.has_defs(),
            true,
            width,
            app.dark_mode,
        ))
        .row(hdr)
        .row(cards_row)
        .card(bordered_card(
            "Structural segments",
            Column::nested("mm_tbl_wrap")
                .spacing(6, 6)
                .row(filters)
                .column(rows),
            k.surface,
            k.border,
            4,
            6,
        ))
}

fn stat_box(
    key: &'static str,
    title: &'static str,
    value: String,
    sub: String,
    value_color: Color,
    k: KiviTokens,
) -> Card {
    bordered_card(
        title,
        Column::nested(key)
            .spacing(4, 3)
            .label(Label::themed("sb_t", title).text_style(sans_bold(9, k.muted)))
            .label(Label::themed("sb_v", value).text_style(mono_bold(15, value_color)))
            .label(Label::themed("sb_s", sub).text_style(sans(10, k.muted))),
        k.surface,
        k.border,
        6,
        6,
    )
}
