use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Column, Custom, Icon,
    Justify, Label, Rect, Row, Separator, TextAlign, TextInput, Width,
};

use super::chrome::{close_button, kbd_pill, tint_btn};
use crate::app::{GlossaryCategory, GuideMode, PilotApp};
use crate::icons;
use crate::theme::{
    badge_chip, bordered_card, input_surface, modal_surface, mono, sans, sans_bold, segmented_btn,
    KiviTokens,
};

fn num_circle(
    key: &'static str,
    num: &'static str,
    bg: lutara::Color,
    fg: lutara::Color,
) -> Custom {
    Custom::graphic(key, num, 18, 18).paint(move |ctx| {
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 9, bg);
        ctx.text
            .append_text_centered(ctx.scene, num, sans_bold(10, fg), ctx.bounds, ctx.clip)?;
        Ok(())
    })
}

fn pin_dot(
    scene: &mut lutara::Scene,
    text: &mut lutara::TextEngine,
    clip: Rect,
    cx: i32,
    cy: i32,
    n: &str,
    k: KiviTokens,
) -> std::io::Result<()> {
    let r = Rect::new(cx - 10, cy - 10, 20, 20);
    scene.rounded_rect(r, clip, 10, k.accent);
    text.append_text_centered(scene, n, sans_bold(10, k.accent_fg), r, clip)
}

fn guide_hero_diagram(chapter: u8, k: KiviTokens) -> Custom {
    let ch = chapter.min(7);
    Custom::graphic("guide_fig", "Interactive workflow diagram", 580, 168).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 8, k.bg);
        ctx.scene
            .rounded_border(ctx.bounds, ctx.clip, 8, 1, k.border);

        let top_bar = Rect::new(l + 18, t + 16, r - l - 36, 26);
        ctx.scene.rounded_rect(top_bar, ctx.clip, 5, k.surface);
        ctx.scene.rounded_border(top_bar, ctx.clip, 5, 1, k.border);
        let [_, tt, tr, _] = top_bar.edges();
        ctx.text.append_text(
            ctx.scene,
            "kiviTuner   File  Edit  XDF  View  Reverse  ECU  Help",
            sans(10, k.secondary),
            Rect::new(l + 28, tt + 5, 320, 16),
            ctx.clip,
        )?;
        let cs_pill = Rect::new(tr - 118, tt + 5, 52, 16);
        ctx.scene.rounded_rect(cs_pill, ctx.clip, 3, k.ok_tint);
        ctx.text.append_text_centered(
            ctx.scene,
            "CHK OK",
            sans_bold(9, k.ok),
            cs_pill,
            ctx.clip,
        )?;
        let dl_pill = Rect::new(tr - 60, tt + 5, 52, 16);
        ctx.scene.rounded_rect(dl_pill, ctx.clip, 3, k.warn_tint);
        ctx.text.append_text_centered(
            ctx.scene,
            "1B Diff",
            sans_bold(9, k.warn),
            dl_pill,
            ctx.clip,
        )?;

        let rail = Rect::new(l + 18, t + 50, 46, b - t - 66);
        ctx.scene.rounded_rect(rail, ctx.clip, 5, k.surface);
        ctx.scene
            .rounded_border(rail, ctx.clip, 5, 1, k.accent_border);
        for (idx, lbl) in ["Maps", "Insp", "Hex", "Theme"].iter().enumerate() {
            let y0 = t + 58 + idx as i32 * 24;
            let item = Rect::new(l + 23, y0, 36, 18);
            ctx.scene.rounded_rect(
                item,
                ctx.clip,
                3,
                if idx == 0 { k.accent_tint } else { k.bg },
            );
            ctx.text.append_text_centered(
                ctx.scene,
                lbl,
                sans(9, if idx == 0 { k.accent } else { k.muted }),
                item,
                ctx.clip,
            )?;
        }

        let mid_x = l + 74;
        let tab_w = (r - mid_x - 18) / 3 - 4;
        for (idx, lbl) in ["Main Fuel 8x12", "Hex Inspector", "Ctrl+K Menu"]
            .iter()
            .enumerate()
        {
            let tb = Rect::new(mid_x + idx as i32 * (tab_w + 6), t + 50, tab_w, 22);
            ctx.scene.rounded_rect(tb, ctx.clip, 4, k.surface);
            ctx.scene.rounded_border(
                tb,
                ctx.clip,
                4,
                1,
                if idx == 0 { k.accent_border } else { k.border },
            );
            ctx.text.append_text_centered(
                ctx.scene,
                lbl,
                sans(9, if idx == 0 { k.ink } else { k.muted }),
                tb,
                ctx.clip,
            )?;
        }

        let half = (r - mid_x - 26) / 2;
        let pane_a = Rect::new(mid_x, t + 80, half, b - t - 96);
        ctx.scene.rounded_rect(pane_a, ctx.clip, 5, k.surface);
        ctx.scene.rounded_border(pane_a, ctx.clip, 5, 1, k.border);
        let [pal, pat, par, pab] = pane_a.edges();
        ctx.text.append_text(
            ctx.scene,
            if ch == 6 {
                "PANE A: TELEMETRY CLUSTER"
            } else {
                "PANE A: 2D TABLE MATRIX"
            },
            sans_bold(9, k.secondary),
            Rect::new(pal + 10, pat + 5, par - pal - 20, 14),
            ctx.clip,
        )?;
        let gx0 = pal + 10;
        let gy0 = pat + 24;
        let cw = ((par - pal - 20 - 9) / 4).max(16);
        let ch_h = ((pab - gy0 - 10 - 6) / 3).max(10);
        for rr in 0..3 {
            for cc in 0..4 {
                let active = rr >= 1 && cc >= 2;
                let cr = Rect::new(gx0 + cc * (cw + 3), gy0 + rr * (ch_h + 3), cw, ch_h);
                ctx.scene.rounded_rect(
                    cr,
                    ctx.clip,
                    2,
                    if active { k.accent_tint } else { k.elevated },
                );
                ctx.scene.rounded_border(
                    cr,
                    ctx.clip,
                    2,
                    1,
                    if active {
                        k.accent_border
                    } else {
                        k.border_subtle
                    },
                );
            }
        }

        let pane_b_x = mid_x + half + 8;
        let pane_b = Rect::new(pane_b_x, t + 80, r - pane_b_x - 18, b - t - 96);
        ctx.scene.rounded_rect(pane_b, ctx.clip, 5, k.surface);
        ctx.scene.rounded_border(pane_b, ctx.clip, 5, 1, k.border);
        let [pbl, pbt, pbr, pbb] = pane_b.edges();
        ctx.text.append_text(
            ctx.scene,
            "PANE B: SPLIT PREVIEW",
            sans_bold(9, k.accent),
            Rect::new(pbl + 10, pbt + 5, pbr - pbl - 20, 14),
            ctx.clip,
        )?;
        if let Ok(mut canvas) = lutara::Canvas::new(ctx.scene, ctx.clip, ctx.text.scale()) {
            let mut curve = lutara::Path::new();
            let cw_f = f64::from((pbr - pbl - 28).max(20));
            let ch_f = f64::from((pbb - pbt - 38).max(20));
            let base_y = f64::from(pbb - 12);
            for i in 0..=24 {
                let u = i as f64 / 24.0;
                let x = f64::from(pbl + 14) + u * cw_f;
                let y = base_y
                    - (u * 0.72 + (u * std::f64::consts::PI * 2.0).sin() * 0.16).clamp(0.06, 0.94)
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

        // Numbered callout pins matching Tauri TutorialCutoutArt
        pin_dot(ctx.scene, ctx.text, ctx.clip, r - 22, t + 18, "1", k)?;
        pin_dot(ctx.scene, ctx.text, ctx.clip, l + 40, t + 48, "2", k)?;
        pin_dot(ctx.scene, ctx.text, ctx.clip, pane_b_x - 2, t + 48, "3", k)?;
        Ok(())
    })
}

fn callout_card(
    key: &'static str,
    num: &'static str,
    title: &'static str,
    body: &'static str,
    k: KiviTokens,
) -> Card {
    let idx = num.bytes().next().unwrap_or(0) as u64;
    bordered_card(
        key,
        Column::nested("callout_col")
            .keyed(idx)
            .spacing(0, 4)
            .row(
                Row::new("callout_hdr")
                    .align(Align::Center)
                    .spacing(0, 6)
                    .custom(num_circle("callout_num", num, k.accent, k.accent_fg))
                    .width(Width::Fixed(18))
                    .label(Label::themed("t", title).text_style(sans_bold(10, k.ink)))
                    .width(Width::flex(1)),
            )
            .label(Label::themed("d", body).text_style(sans(9, k.secondary))),
        k.bg,
        k.border,
        8,
        6,
    )
}

fn glossary_entries(
    id_lang: bool,
) -> &'static [(GlossaryCategory, &'static str, &'static str, &'static str)] {
    if id_lang {
        &[
            (GlossaryCategory::Formats, "ROM / BIN", "File -> Open ROM", "Berkas biner mentah dari ECU (mis. 64 KiB atau 512 KiB) yang menyimpan kode program dan peta kalibrasi."),
            (GlossaryCategory::Formats, "XDF / A2L / DAMOS", "XDF -> Load", "Berkas definisi yang memetakan alamat hex, tipe data, sumbu, dan rumus penskalaan tabel."),
            (GlossaryCategory::Formats, "SREC / HEX / VBF", "File -> Smart Open", "Format kontainer firmware beralamat yang otomatis dinormalisasi saat dibuka."),
            (GlossaryCategory::Reverse, "Blind Auto V3", "Reverse -> Scanner", "Pemindai pola otomatis yang mendeteksi kandidat tabel 2D/1D tanpa berkas definisi."),
            (GlossaryCategory::Reverse, "Memory Map", "View -> Memory Map", "Peta entropi biner untuk membedakan kode, kalibrasi, blok kosong, dan data terkompresi."),
            (GlossaryCategory::Reverse, "Endianness LE/BE", "Hex -> BE/LE", "Urutan byte pada nilai 16/32-bit; penting agar pembacaan nilai tabel akurat."),
            (GlossaryCategory::Editing, "Checksum & CRC", "Menu Bar -> CRC", "Validasi integritas biner yang wajib cocok sebelum berkas hasil edit diekspor."),
            (GlossaryCategory::Ecu, "AFR / TPS / MAP", "ECU -> Telemetry", "Parameter kunci pembakaran: rasio udara-bahan bakar, bukaan gas, dan tekanan intake."),
            (GlossaryCategory::Ecu, "AFR Auto-Tune", "ECU -> Auto-Tune", "Rekomendasi koreksi sel tertutup berbasis sampel telemetri yang selalu ditinjau manual."),
            (GlossaryCategory::Ecu, "UDS 0x10..0x31", "ECU -> Flash", "Layanan diagnostik ISO 14229; dinonaktifkan sepenuhnya pada pilot read-only ini."),
        ]
    } else {
        &[
            (GlossaryCategory::Formats, "ROM / BIN", "File -> Open ROM", "Raw ECU binary dump (e.g. 64 KiB or 512 KiB) containing code and calibration maps."),
            (GlossaryCategory::Formats, "XDF / A2L / DAMOS", "XDF -> Load", "Definition packs mapping hex offsets, widths, axes, and scaling formulas."),
            (GlossaryCategory::Formats, "SREC / HEX / VBF", "File -> Smart Open", "Addressed firmware container formats normalized automatically on import."),
            (GlossaryCategory::Reverse, "Blind Auto V3", "Reverse -> Scanner", "Pattern scanner detecting candidate 2D/1D tables without definitions."),
            (GlossaryCategory::Reverse, "Memory Map", "View -> Memory Map", "Entropy map distinguishing code, calibration, blank fill, and compressed blocks."),
            (GlossaryCategory::Reverse, "Endianness LE/BE", "Hex -> BE/LE", "Byte ordering for 16/32-bit values; essential for accurate scaling decode."),
            (GlossaryCategory::Editing, "Checksum & CRC", "Menu Bar -> CRC", "Integrity verification that must match before exporting any modified ROM."),
            (GlossaryCategory::Ecu, "AFR / TPS / MAP", "ECU -> Telemetry", "Core engine parameters: air-fuel ratio, throttle position, and manifold pressure."),
            (GlossaryCategory::Ecu, "AFR Auto-Tune", "ECU -> Auto-Tune", "Closed-loop cell correction proposals from logged telemetry, reviewed before apply."),
            (GlossaryCategory::Ecu, "UDS 0x10..0x31", "ECU -> Flash", "ISO 14229 diagnostic services; locked out completely in this read-only pilot."),
        ]
    }
}

pub(super) fn how_to_use(app: &PilotApp, k: KiviTokens) -> Card {
    let id_lang = app.guide_lang_id;
    let ch = app.guide_chapter.min(7);
    let q = app.guide_query.trim().to_ascii_lowercase();
    let chapters: [(&'static str, &'static str, &'static str); 8] = [
        ("ch_0", "1", "Quick Start"),
        ("ch_1", "2", "Map Explorer"),
        ("ch_2", "3", "Tables & 3D"),
        ("ch_3", "4", "Scalar & Flag"),
        ("ch_4", "5", "Hex, Wave & MemMap"),
        ("ch_5", "6", "Diff, Workbench & CS"),
        ("ch_6", "7", "Telemetry & Flash"),
        ("ch_7", "8", "Diagnostics & Moto"),
    ];

    let visible_chapters: Vec<(usize, &'static str, &'static str, &'static str)> = chapters
        .into_iter()
        .enumerate()
        .filter(|(_, (_, _, name))| q.is_empty() || name.to_ascii_lowercase().contains(&q))
        .map(|(i, (key, num, name))| (i, key, num, name))
        .collect();

    let mut side = Column::nested("guide_side").spacing(0, 4);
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
    side = side.label(
        Label::themed(
            "g_cnt",
            if app.guide_mode == GuideMode::Guide {
                format!("{} of 8 topics", visible_chapters.len())
            } else {
                "Glossary terms".into()
            },
        )
        .text_style(sans(10, k.muted)),
    );

    for (i, key, num, lbl) in visible_chapters {
        let active = app.guide_mode == GuideMode::Guide && ch == i as u8;
        let row_bg = if active { k.accent_tint } else { k.surface };
        let item = Card::new(
            lbl,
            Column::nested("g_ch_col").keyed(i as u64 + 1).row(
                Row::new("g_ch_row")
                    .keyed(i as u64 + 1)
                    .align(Align::Center)
                    .spacing(4, 6)
                    .custom(num_circle(
                        "g_num",
                        num,
                        if active { k.accent } else { k.elevated },
                        if active { k.accent_fg } else { k.secondary },
                    ))
                    .width(Width::Fixed(18))
                    .button(
                        Button::themed(key, lbl)
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Compact)
                            .align(TextAlign::Start)
                            .text_style(if active {
                                sans_bold(11, k.ink)
                            } else {
                                sans(11, k.secondary)
                            })
                            .style(ButtonStyle {
                                fill: Some(row_bg),
                                foreground: Some(if active { k.ink } else { k.secondary }),
                                hover_fill: Some(k.elevated),
                                hover_foreground: Some(k.ink),
                                border_width: Some(0),
                                radius: Some(4),
                                padding: Some((4, 3)),
                                ..ButtonStyle::default()
                            }),
                    )
                    .width(Width::flex(1)),
            ),
        )
        .style(CardStyle {
            fill: Some(row_bg),
            border: Some(if active { k.accent_border } else { row_bg }),
            border_width: Some(1),
            radius: Some(6),
            padding: Some(2),
            elevation: Some(0),
            ..CardStyle::default()
        });
        side = side.card(item);
    }

    let hdr = Row::new("modal_chrome")
        .align(Align::Center)
        .spacing(12, 8)
        .icon(Icon::from_source("g_hdr_ic", "", icons::book_open(15)).color(k.accent))
        .width(Width::Fixed(18))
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

    let main_pane = if app.guide_mode == GuideMode::Glossary {
        let mut cats = Row::new("glossary_cats").spacing(0, 4);
        for (key, lbl, cat) in [
            ("gl_all", "All", GlossaryCategory::All),
            ("gl_fmt", "Formats", GlossaryCategory::Formats),
            ("gl_rev", "Reverse", GlossaryCategory::Reverse),
            ("gl_edt", "Editing", GlossaryCategory::Editing),
            ("gl_ecu", "ECU", GlossaryCategory::Ecu),
        ] {
            cats = cats
                .button(segmented_btn(
                    key,
                    lbl,
                    app.glossary_category == cat,
                    false,
                    k,
                ))
                .width(Width::Content);
        }
        let entries: Vec<_> = glossary_entries(id_lang)
            .iter()
            .filter(|(cat, term, _, desc)| {
                let c_ok =
                    app.glossary_category == GlossaryCategory::All || *cat == app.glossary_category;
                let q_ok = q.is_empty()
                    || term.to_ascii_lowercase().contains(&q)
                    || desc.to_ascii_lowercase().contains(&q);
                c_ok && q_ok
            })
            .collect();
        let mut grid = Column::nested("gl_grid").spacing(0, 6);
        for (r_idx, chunk) in entries.chunks(2).enumerate() {
            let mut row = Row::new("gl_row").keyed(r_idx as u64 + 1).spacing(0, 8);
            for (c_idx, (_, term, loc, desc)) in chunk.iter().enumerate() {
                row = row
                    .card(bordered_card(
                        "term",
                        Column::nested("gl_c")
                            .keyed(c_idx as u64 + 1)
                            .spacing(0, 3)
                            .row(
                                Row::new("gl_t")
                                    .align(Align::Center)
                                    .label(
                                        Label::themed("tm", *term).text_style(sans_bold(11, k.ink)),
                                    )
                                    .width(Width::flex(1))
                                    .label(Label::themed("lc", *loc).text_style(mono(9, k.accent)))
                                    .width(Width::Content),
                            )
                            .label(Label::themed("ds", *desc).text_style(sans(10, k.secondary))),
                        k.bg,
                        k.border,
                        8,
                        6,
                    ))
                    .width(Width::flex(1));
            }
            if chunk.len() == 1 {
                row = row.label(Label::themed("gl_pad", "")).width(Width::flex(1));
            }
            grid = grid.row(row);
        }
        Column::nested("g_rhs_gl")
            .spacing(0, 8)
            .label(
                Label::themed(
                    "gl_h",
                    if id_lang {
                        "GLOSARIUM KALIBRASI ECU"
                    } else {
                        "ECU CALIBRATION GLOSSARY"
                    },
                )
                .text_style(sans_bold(10, k.accent)),
            )
            .row(cats)
            .column(grid)
    } else {
        let (title, subtitle, crumb) = match (id_lang, ch) {
            (false, 0) => (
                "Quick Start, Multi-ROM Tabs, Smart Import & App Modes",
                "Open ROM binaries, load XDF/A2L definitions, tell Desktop vs Preview apart, and arrange docked or floating views.",
                "File -> Open ROM... / Smart Open / Import...",
            ),
            (true, 0) => (
                "Mulai Cepat, Tab Multi-ROM, Smart Import & Mode Aplikasi",
                "Buka biner ROM, muat definisi XDF/A2L, kenali batasan Desktop vs Preview, dan atur panel terpasang atau mengambang.",
                "File -> Open ROM... / Smart Open / Import...",
            ),
            (false, 6) => (
                "Live Telemetry SupercarCluster & Read-Only Flash Safety",
                "Inspect ECU playback telemetry, shift lights, AFR lambda bar, and hardware safety interlocks.",
                "ECU -> Live Telemetry / Read & Flash...",
            ),
            (true, 6) => (
                "Telemetri SupercarCluster & Keamanan Flash Read-Only",
                "Tinjau pemutaran telemetri ECU, shift light, bilah AFR lambda, dan pengunci keamanan perangkat keras.",
                "ECU -> Live Telemetry / Read & Flash...",
            ),
            (false, _) => (
                "Workspace Calibration & Reverse Engineering Flow",
                "Use Map Explorer, 2D Matrix, 3D Surface, Waveform, Hex Inspector, BIN Diff, and 6-tab Workbench together.",
                "View -> Calibration Matrix / Reverse -> Workbench...",
            ),
            (true, _) => (
                "Alur Kalibrasi & Rekayasa Balik Workspace",
                "Gunakan Map Explorer, Matriks 2D, Permukaan 3D, Waveform, Hex Inspector, BIN Diff, dan Workbench 6 tab secara terpadu.",
                "View -> Calibration Matrix / Reverse -> Workbench...",
            ),
        };
        let caption = if id_lang {
            "Menu bar utama, pil checksum, Activity Rail kiri, panel Split-View, dan tab Workspace."
        } else {
            "Main Menu Bar, Checksum pill, Left Activity Rail, Split-View panes, and Workspace Tab Bar."
        };
        let callouts = Row::new("g_callouts")
            .spacing(0, 6)
            .card(callout_card(
                "C1",
                "1",
                "Menu Bar & Checksum",
                "7 top menus, CRC badge, deltas, theme toggle.",
                k,
            ))
            .width(Width::flex(1))
            .card(callout_card(
                "C2",
                "2",
                "Activity Rail & Docks",
                "Toggle Explorer, Scanner, Hex, Wave, MemMap.",
                k,
            ))
            .width(Width::flex(1))
            .card(callout_card(
                "C3",
                "3",
                "Multi-ROM & Split Tabs",
                "Switch ROMs, pin/close tabs, Stock vs Compare.",
                k,
            ))
            .width(Width::flex(1));

        Column::nested("g_rhs")
            .spacing(0, 8)
            .row(
                Row::new("g_meta")
                    .align(Align::Center)
                    .label(
                        Label::themed("g_ch", format!("CHAPTER {} OF 8", ch + 1))
                            .text_style(sans_bold(10, k.accent)),
                    )
                    .width(Width::Content)
                    .label(Label::themed("g_msp", ""))
                    .width(Width::flex(1))
                    .label(Label::themed("g_cr", crumb).text_style(mono(9, k.muted)))
                    .width(Width::Content),
            )
            .label(Label::themed("g_title", title).text_style(sans_bold(15, k.ink)))
            .label(Label::themed("g_sub", subtitle).text_style(sans(10, k.secondary)))
            .custom(guide_hero_diagram(ch, k))
            .label(Label::themed("g_cap", caption).text_style(sans(9, k.muted)))
            .row(callouts)
    };

    let footer = Row::new("g_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 5)
        .row(
            Row::new("g_fl")
                .align(Align::Center)
                .spacing(0, 8)
                .label(
                    Label::themed(
                        "gfc",
                        if app.guide_mode == GuideMode::Glossary {
                            "Glossary reference".into()
                        } else {
                            format!("Chapter {} / 8", ch + 1)
                        },
                    )
                    .text_style(mono(10, k.muted)),
                )
                .width(Width::Content)
                .card(kbd_pill("g_esc", "Esc", k))
                .width(Width::Content)
                .label(Label::themed("g_esc_l", "Close").text_style(sans(10, k.muted)))
                .width(Width::Content),
        )
        .width(Width::Content)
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
                    .spacing(12, 14)
                    .column(side)
                    .width(Width::Fixed(210))
                    .column(main_pane)
                    .width(Width::flex(1)),
            )
            .separator(Separator::new("g_div_b"))
            .row(footer),
        k,
    )
}
