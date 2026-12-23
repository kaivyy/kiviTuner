use lutara::{Align, Card, Column, Custom, Justify, Label, Rect, Row, Separator, TextInput, Width};

use super::chrome::{close_button, tint_btn};
use crate::app::{GuideMode, PilotApp};
use crate::theme::{
    badge_chip, bordered_card, input_surface, modal_surface, mono, sans, sans_bold, segmented_btn,
    KiviTokens,
};

fn guide_hero_diagram(chapter: u8, k: KiviTokens) -> Custom {
    let ch = chapter.min(7);
    Custom::graphic("guide_fig", "Interactive workflow diagram", 560, 148).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 6, k.bg);
        ctx.scene
            .rounded_border(ctx.bounds, ctx.clip, 6, 1, k.border);
        let top_bar = Rect::new(l + 14, t + 12, r - l - 28, 22);
        ctx.scene.rounded_rect(top_bar, ctx.clip, 4, k.surface);
        ctx.scene.rounded_border(top_bar, ctx.clip, 4, 1, k.border);
        ctx.text.append_text_centered(
            ctx.scene,
            &format!("kiviTuner  |  Chapter {} Workspace Cutout", ch + 1),
            sans_bold(10, k.ink),
            top_bar,
            ctx.clip,
        )?;
        let rail = Rect::new(l + 14, t + 42, 42, b - t - 56);
        ctx.scene.rounded_rect(rail, ctx.clip, 4, k.surface);
        ctx.scene
            .rounded_border(rail, ctx.clip, 4, 1, k.accent_border);
        ctx.text
            .append_text_centered(ctx.scene, "Rail", sans_bold(9, k.accent), rail, ctx.clip)?;
        let pane_a = Rect::new(l + 64, t + 42, (r - l - 92) / 2, b - t - 56);
        ctx.scene.rounded_rect(pane_a, ctx.clip, 4, k.surface);
        ctx.scene.rounded_border(pane_a, ctx.clip, 4, 1, k.border);
        let [pal, pat, par, pab] = pane_a.edges();
        ctx.text.append_text_centered(
            ctx.scene,
            "PANE A: 2D TABLE MATRIX",
            sans_bold(9, k.secondary),
            Rect::new(pal, pat + 4, par - pal, 18),
            ctx.clip,
        )?;
        let gx0 = pal + 16;
        let gy0 = pat + 28;
        let cw = ((par - pal - 32 - 9) / 4).max(16);
        let ch_h = ((pab - gy0 - 16 - 6) / 3).max(12);
        for rr in 0..3 {
            for cc in 0..4 {
                let active = rr >= 1 && cc >= 2;
                let col = if active { k.accent_tint } else { k.elevated };
                let brd = if active {
                    k.accent_border
                } else {
                    k.border_subtle
                };
                let cr = Rect::new(gx0 + cc * (cw + 3), gy0 + rr * (ch_h + 3), cw, ch_h);
                ctx.scene.rounded_rect(cr, ctx.clip, 2, col);
                ctx.scene.rounded_border(cr, ctx.clip, 2, 1, brd);
            }
        }
        let pane_b_x = l + 72 + (r - l - 92) / 2;
        let pane_b = Rect::new(pane_b_x, t + 42, r - pane_b_x - 14, b - t - 56);
        ctx.scene.rounded_rect(pane_b, ctx.clip, 4, k.surface);
        ctx.scene.rounded_border(pane_b, ctx.clip, 4, 1, k.border);
        let [pbl, pbt, pbr, pbb] = pane_b.edges();
        ctx.text.append_text_centered(
            ctx.scene,
            "PANE B: SPLIT PREVIEW",
            sans_bold(9, k.accent),
            Rect::new(pbl, pbt + 4, pbr - pbl, 18),
            ctx.clip,
        )?;
        if let Ok(mut canvas) = lutara::Canvas::new(ctx.scene, ctx.clip, ctx.text.scale()) {
            let mut curve = lutara::Path::new();
            let cw_f = f64::from((pbr - pbl - 36).max(20));
            let ch_f = f64::from((pbb - pbt - 48).max(20));
            let base_y = f64::from(pbb - 18);
            for i in 0..=24 {
                let u = i as f64 / 24.0;
                let x = f64::from(pbl + 18) + u * cw_f;
                let y = base_y
                    - (u * 0.72 + (u * std::f64::consts::PI * 2.0).sin() * 0.18).clamp(0.05, 0.95)
                        * ch_f;
                if i == 0 {
                    curve.move_to([x, y]);
                } else {
                    curve.line_to([x, y]);
                }
            }
            let _ = canvas.draw(
                &curve,
                lutara::Ink::Stroke(lutara::Stroke::new(2.0)),
                k.accent,
            );
        }
        Ok(())
    })
}

pub(super) fn how_to_use(app: &PilotApp, k: KiviTokens) -> Card {
    let id_lang = app.guide_lang_id;
    let ch = app.guide_chapter.min(7);
    let chapters = [
        ("ch_0", "1  Quick Start"),
        ("ch_1", "2  Map Explorer"),
        ("ch_2", "3  Tables & 3D"),
        ("ch_3", "4  Scalar & Flag"),
        ("ch_4", "5  Hex, Wave & MemMap"),
        ("ch_5", "6  Diff, Workbench & CS"),
        ("ch_6", "7  Telemetry & Flash"),
        ("ch_7", "8  Diagnostics & Moto"),
    ];
    let mut side = Column::nested("guide_side").spacing(0, 3);
    side = side.row(
        Row::new("g_mode_r")
            .spacing(0, 4)
            .button(segmented_btn(
                "mode_guide",
                "Guide (8)",
                app.guide_mode == GuideMode::Guide,
                false,
                k,
            ))
            .width(Width::flex(1))
            .button(segmented_btn(
                "mode_glossary",
                "Glossary",
                app.guide_mode == GuideMode::Glossary,
                false,
                k,
            ))
            .width(Width::flex(1)),
    );
    side = side.row(
        Row::new("guide_search").text_input(
            TextInput::new("query", "Search guide", &app.guide_query)
                .placeholder("Search workflows or terms")
                .hide_label(true)
                .surface(input_surface(k)),
        ),
    );
    for (i, (key, lbl)) in chapters.into_iter().enumerate() {
        side = side.button(segmented_btn(key, lbl, ch == i as u8, false, k));
    }

    let (title, subtitle) = match (id_lang, ch) {
        (false, 0) => (
            "Quick Start, Multi-ROM Tabs, Smart Import & App Modes",
            "Open ROM binaries, load XDF/A2L definitions, tell Desktop vs Web Preview apart, and arrange docked or floating views.",
        ),
        (true, 0) => (
            "Mulai Cepat, Tab Multi-ROM, Smart Import & Mode Aplikasi",
            "Buka biner ROM, muat definisi XDF/A2L, kenali batasan Desktop vs Preview, dan atur panel terpasang atau mengambang.",
        ),
        (false, 6) => (
            "Live Telemetry SupercarCluster & Read-Only Flash Safety",
            "Inspect ECU playback telemetry, shift lights, AFR lambda bar, and hardware safety interlocks.",
        ),
        (true, 6) => (
            "Telemetri SupercarCluster & Keamanan Flash Read-Only",
            "Tinjau pemutaran telemetri ECU, shift light, bilah AFR lambda, dan pengunci keamanan perangkat keras.",
        ),
        (false, _) => (
            "Workspace Calibration & Reverse Engineering Flow",
            "Use Map Explorer, 2D Matrix, 3D Surface, Waveform, Hex Inspector, BIN Diff, and 6-tab Workbench together.",
        ),
        (true, _) => (
            "Alur Kalibrasi & Rekayasa Balik Workspace",
            "Gunakan Map Explorer, Matriks 2D, Permukaan 3D, Waveform, Hex Inspector, BIN Diff, dan Workbench 6 tab secara terpadu.",
        ),
    };

    let callouts = Row::new("g_callouts")
        .spacing(0, 6)
        .card(bordered_card(
            "C1",
            Column::nested("c1")
                .spacing(0, 3)
                .label(
                    Label::themed("t", "1  Menu Bar & Checksum").text_style(sans_bold(10, k.ink)),
                )
                .label(
                    Label::themed("d", "7 top menus, CS pill, deltas, theme toggle.")
                        .text_style(sans(9, k.muted)),
                ),
            k.bg,
            k.border,
            8,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "C2",
            Column::nested("c2")
                .spacing(0, 3)
                .label(
                    Label::themed("t", "2  Activity Rail & Dock").text_style(sans_bold(10, k.ink)),
                )
                .label(
                    Label::themed("d", "Toggle Explorer, Scanner, Hex, Wave, Tools.")
                        .text_style(sans(9, k.muted)),
                ),
            k.bg,
            k.border,
            8,
            6,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "C3",
            Column::nested("c3")
                .spacing(0, 3)
                .label(Label::themed("t", "3  Multi-ROM & Scope").text_style(sans_bold(10, k.ink)))
                .label(
                    Label::themed("d", "Inspect Stock vs Comparison in read-only.")
                        .text_style(sans(9, k.muted)),
                ),
            k.bg,
            k.border,
            8,
            6,
        ))
        .width(Width::flex(1));

    let hdr = Row::new("modal_chrome")
        .align(Align::Center)
        .spacing(12, 8)
        .label(Label::themed("gt", "How To Use kiviTuner").text_style(sans_bold(13, k.ink)))
        .width(Width::Content)
        .card(badge_chip("gb", "Interactive Guide", k.elevated, k.muted))
        .width(Width::Content)
        .label(Label::themed("gsp", ""))
        .width(Width::flex(1))
        .row(
            Row::new("guide_lang")
                .spacing(0, 4)
                .button(segmented_btn("lang_en", "English", !id_lang, false, k))
                .width(Width::Content)
                .button(segmented_btn("lang_id", "Indonesia", id_lang, false, k))
                .width(Width::Content),
        )
        .width(Width::Content)
        .button(close_button(k))
        .width(Width::Content);

    let footer = Row::new("g_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 5)
        .label(
            Label::themed("gfc", format!("Chapter {} / 8", ch + 1)).text_style(mono(10, k.muted)),
        )
        .row(
            Row::new("guide_nav")
                .spacing(0, 6)
                .button(tint_btn("prev_ch", "< Previous", false, ch == 0, k))
                .width(Width::Content)
                .button(tint_btn("next_ch", "Next >", true, ch >= 7, k))
                .width(Width::Content),
        )
        .width(Width::Content);

    modal_surface(
        "How To Use kiviTuner",
        Column::nested("g_shell")
            .spacing(0, 0)
            .row(hdr)
            .separator(Separator::new("g_div_t"))
            .row(
                Row::new("g_split")
                    .align(Align::Stretch)
                    .spacing(0, 12)
                    .column(side)
                    .width(Width::Fixed(204))
                    .column(
                        Column::nested("g_rhs")
                            .spacing(0, 8)
                            .label(
                                Label::themed("g_ch", format!("CHAPTER {} OF 8", ch + 1))
                                    .text_style(sans_bold(10, k.accent)),
                            )
                            .label(Label::themed("g_title", title).text_style(sans_bold(14, k.ink)))
                            .label(
                                Label::themed("g_sub", subtitle).text_style(sans(10, k.secondary)),
                            )
                            .custom(guide_hero_diagram(ch, k))
                            .row(callouts),
                    )
                    .width(Width::flex(1)),
            )
            .separator(Separator::new("g_div_b"))
            .row(footer),
        k,
    )
}
