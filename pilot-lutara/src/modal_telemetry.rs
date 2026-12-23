use std::f64::consts::PI;

use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Canvas, Card, CardStyle, Color, Column,
    Custom, Ink, Justify, Label, Path, Rect, Row, Stroke, Width,
};

use crate::app::{PilotApp, TelemetryScenario, TelemetryViewMode};
use crate::matrix::badge_chip;
use crate::theme::{bordered_card, mono, mono_bold, sans, sans_bold, segmented_btn, KiviTokens};

const MAX_RPM: f64 = 12_000.0;
const REDLINE_RPM: f64 = 10_000.0;
const SHIFT_START_RPM: f64 = 4_500.0;
const SHIFT_END_RPM: f64 = 11_800.0;
const SHIFT_LED_COUNT: usize = 16;
const TACH_SEGMENTS: usize = 36;
const TACH_START_DEG: f64 = -215.0;
const TACH_SWEEP_DEG: f64 = 250.0;

#[derive(Clone, Copy)]
struct TelemetryFrame {
    label: &'static str,
    stream_label: &'static str,
    rpm: f64,
    peak_rpm: f64,
    speed_kph: f64,
    gear: u8,
    tps: f64,
    map_kpa: f64,
    pw_ms: f64,
    afr: f64,
    ign_deg: f64,
    batt_v: f64,
    ect_c: f64,
    iat_c: f64,
    seq: u32,
    cel: bool,
    limp: bool,
    low_volt: bool,
    overheat: bool,
    stale: bool,
    comm_fault: bool,
}

fn scenario_frame(s: TelemetryScenario) -> TelemetryFrame {
    match s {
        TelemetryScenario::Dyno => TelemetryFrame {
            label: "PLAYBACK · DYNO",
            stream_label: "Stream: Playback (Dyno Pull)",
            rpm: 9_240.0,
            peak_rpm: 10_180.0,
            speed_kph: 164.0,
            gear: 3,
            tps: 92.4,
            map_kpa: 184.6,
            pw_ms: 12.48,
            afr: 12.35,
            ign_deg: 16.8,
            batt_v: 13.84,
            ect_c: 91.2,
            iat_c: 38.4,
            seq: 1842,
            cel: false,
            limp: false,
            low_volt: false,
            overheat: false,
            stale: false,
            comm_fault: false,
        },
        TelemetryScenario::Street => TelemetryFrame {
            label: "PLAYBACK · STREET",
            stream_label: "Stream: Playback (Street Cruise)",
            rpm: 4_180.0,
            peak_rpm: 6_420.0,
            speed_kph: 78.0,
            gear: 4,
            tps: 28.5,
            map_kpa: 64.2,
            pw_ms: 4.12,
            afr: 14.72,
            ign_deg: 27.5,
            batt_v: 14.12,
            ect_c: 86.5,
            iat_c: 31.0,
            seq: 912,
            cel: false,
            limp: false,
            low_volt: false,
            overheat: false,
            stale: false,
            comm_fault: false,
        },
        TelemetryScenario::Idle => TelemetryFrame {
            label: "PLAYBACK · IDLE",
            stream_label: "Stream: Playback (Warm Idle)",
            rpm: 1_120.0,
            peak_rpm: 1_450.0,
            speed_kph: 0.0,
            gear: 0,
            tps: 1.8,
            map_kpa: 36.5,
            pw_ms: 2.34,
            afr: 14.68,
            ign_deg: 12.0,
            batt_v: 13.95,
            ect_c: 88.0,
            iat_c: 34.2,
            seq: 204,
            cel: false,
            limp: false,
            low_volt: false,
            overheat: false,
            stale: false,
            comm_fault: false,
        },
        TelemetryScenario::LowBattery => TelemetryFrame {
            label: "PLAYBACK · FAULT",
            stream_label: "Stream: Playback (Fault Check)",
            rpm: 10_420.0,
            peak_rpm: 10_860.0,
            speed_kph: 182.0,
            gear: 4,
            tps: 96.0,
            map_kpa: 202.4,
            pw_ms: 13.92,
            afr: 15.65,
            ign_deg: 14.2,
            batt_v: 11.28,
            ect_c: 108.6,
            iat_c: 54.1,
            seq: 2491,
            cel: true,
            limp: true,
            low_volt: true,
            overheat: true,
            stale: false,
            comm_fault: false,
        },
    }
}

fn format_commas(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::with_capacity(s.len() + 4);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 {
        out.push('-');
    }
    out.chars().rev().collect()
}

fn polar(cx: f64, cy: f64, r: f64, deg: f64) -> [f64; 2] {
    let rad = deg * PI / 180.0;
    [cx + r * rad.cos(), cy + r * rad.sin()]
}

fn annular_sector(cx: f64, cy: f64, r_in: f64, r_out: f64, start_deg: f64, end_deg: f64) -> Path {
    let steps = ((end_deg - start_deg).abs() / 3.0).ceil().max(4.0) as usize;
    let mut p = Path::new();
    for i in 0..=steps {
        let deg = start_deg + (end_deg - start_deg) * (i as f64 / steps as f64);
        let pt = polar(cx, cy, r_out, deg);
        if i == 0 {
            p.move_to(pt);
        } else {
            p.line_to(pt);
        }
    }
    for i in (0..=steps).rev() {
        let deg = start_deg + (end_deg - start_deg) * (i as f64 / steps as f64);
        p.line_to(polar(cx, cy, r_in, deg));
    }
    p.close();
    p
}

fn build_trend_history(s: TelemetryScenario) -> (Vec<f64>, Vec<f64>) {
    let n = 100usize;
    let mut rpm = Vec::with_capacity(n);
    let mut afr = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        let (r, a) = match s {
            TelemetryScenario::Dyno => {
                let wave = (t * PI * 3.8).sin() * 260.0;
                let base_r = if t < 0.18 {
                    3200.0 + t / 0.18 * 2400.0
                } else if t < 0.72 {
                    5600.0 + (t - 0.18) / 0.54 * 4300.0
                } else {
                    9900.0 - (t - 0.72) / 0.28 * 660.0
                };
                let base_a = 14.3 - (base_r / 10_000.0) * 2.1 + (t * 14.0).sin() * 0.18;
                (base_r + wave, base_a)
            }
            TelemetryScenario::Street => {
                let base_r = 2800.0 + (t * PI * 2.6).sin().abs() * 2400.0 + t * 400.0;
                let base_a = 14.7 + (t * 16.0).sin() * 0.28;
                (base_r, base_a)
            }
            TelemetryScenario::Idle => {
                let base_r = 1120.0 + (t * 28.0).sin() * 45.0;
                let base_a = 14.68 + (t * 22.0).cos() * 0.12;
                (base_r, base_a)
            }
            TelemetryScenario::LowBattery => {
                let base_r = 6400.0 + t * 4200.0 + (t * 18.0).sin() * 220.0;
                let base_a = 13.4 + t * 2.3 + (t * 20.0).sin() * 0.15;
                (base_r, base_a)
            }
        };
        rpm.push(r.clamp(0.0, MAX_RPM));
        afr.push(a.clamp(10.0, 20.0));
    }
    (rpm, afr)
}

fn shift_led_bar(rpm: f64, k: KiviTokens) -> Custom {
    let span = SHIFT_END_RPM - SHIFT_START_RPM;
    Custom::graphic("shift_leds", "Sequential shift lights", 360, 12).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        let w = f64::from((r - l).max(1));
        let h = f64::from((b - t).max(1));
        let gap = 4.0;
        let skew = 3.0;
        let led_w =
            ((w - gap * (SHIFT_LED_COUNT as f64 - 1.0) - skew) / SHIFT_LED_COUNT as f64).max(6.0);
        let mut canvas = Canvas::new(ctx.scene, ctx.clip, ctx.text.scale())
            .map_err(|e| std::io::Error::other(format!("{e:?}")))?;
        for i in 0..SHIFT_LED_COUNT {
            let threshold = SHIFT_START_RPM + (i as f64 / (SHIFT_LED_COUNT as f64 - 1.0)) * span;
            let active = rpm >= threshold && rpm > 0.0;
            let color = if active {
                if i < 6 {
                    k.ok
                } else if i < 11 {
                    k.warn
                } else {
                    k.danger
                }
            } else {
                k.elevated.opacity(190)
            };
            let border = if active { color } else { k.border };
            let x0 = f64::from(l) + i as f64 * (led_w + gap);
            let y0 = f64::from(t) + 1.0;
            let y1 = f64::from(t) + h - 1.0;
            let mut p = Path::new();
            p.move_to([x0 + skew, y0]);
            p.line_to([x0 + skew + led_w, y0]);
            p.line_to([x0 + led_w, y1]);
            p.line_to([x0, y1]);
            p.close();
            let _ = canvas.draw(&p, Ink::Fill, color);
            let _ = canvas.draw(&p, Ink::Stroke(Stroke::new(0.8)), border);
        }
        Ok(())
    })
}

fn arc_tachometer(f: TelemetryFrame, k: KiviTokens) -> Custom {
    let is_boost = f.map_kpa > 105.0;
    let is_shift = f.rpm >= REDLINE_RPM;
    let tps_pct = f.tps.clamp(0.0, 100.0);
    let map_pct = (f.map_kpa / 250.0 * 100.0).clamp(0.0, 100.0);
    let rpm_text = format_commas(f.rpm.round() as i64);
    let speed_text = format!("{}", f.speed_kph.round() as i64);
    let tps_text = format!("{}%", f.tps.round() as i64);
    let gear_text = if f.gear == 0 {
        "N".to_owned()
    } else {
        f.gear.to_string()
    };

    Custom::graphic("arc_tach", "Digital tachometer arc gauge", 360, 210).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        let avail_w = f64::from((r - l).max(1));
        let avail_h = f64::from((b - t).max(1));
        let s = (avail_w / 360.0).min(avail_h / 226.0).max(0.5);
        let ox = f64::from(l) + (avail_w - 360.0 * s) * 0.5;
        let oy = f64::from(t) + (avail_h - 226.0 * s) * 0.5;
        let cx = ox + 180.0 * s;
        let cy = oy + 128.0 * s;

        let mut canvas = Canvas::new(ctx.scene, ctx.clip, ctx.text.scale())
            .map_err(|e| std::io::Error::other(format!("{e:?}")))?;

        // Open structural horseshoe bezel (-215..+35 deg)
        let bezel = annular_sector(
            cx,
            cy,
            108.5 * s,
            109.7 * s,
            TACH_START_DEG,
            TACH_START_DEG + TACH_SWEEP_DEG,
        );
        let _ = canvas.draw(&bezel, Ink::Fill, k.border.opacity(190));

        // Left flank wing track + active TPS fill
        let left_track = annular_sector(cx, cy, 114.0 * s, 121.0 * s, -204.0, -158.0);
        let _ = canvas.draw(&left_track, Ink::Fill, k.elevated.opacity(235));
        if tps_pct > 0.5 {
            let end = -204.0 + (tps_pct / 100.0) * 46.0;
            let left_fill = annular_sector(cx, cy, 114.0 * s, 121.0 * s, -204.0, end);
            let _ = canvas.draw(&left_fill, Ink::Fill, k.accent);
        }

        // Right flank wing track + active MAP fill
        let right_track = annular_sector(cx, cy, 114.0 * s, 121.0 * s, 24.0, -22.0);
        let _ = canvas.draw(&right_track, Ink::Fill, k.elevated.opacity(235));
        if map_pct > 0.5 {
            let end = 24.0 - (map_pct / 100.0) * 46.0;
            let right_fill = annular_sector(cx, cy, 114.0 * s, 121.0 * s, 24.0, end);
            let _ = canvas.draw(&right_fill, Ink::Fill, if is_boost { k.warn } else { k.ok });
        }

        // 36 angular tachometer segments
        let step_deg = TACH_SWEEP_DEG / TACH_SEGMENTS as f64;
        let gap_deg = 1.65;
        for i in 0..TACH_SEGMENTS {
            let sd = TACH_START_DEG + i as f64 * step_deg;
            let ed = sd + step_deg - gap_deg;
            let mid = (i as f64 + 0.5) / TACH_SEGMENTS as f64;
            let is_red = mid >= REDLINE_RPM / MAX_RPM;
            let is_warn = !is_red && mid >= 0.68;
            let is_accent = !is_red && !is_warn && mid >= 0.34;
            let r_in = if is_red { 84.0 * s } else { 86.0 * s };
            let r_out = if is_red { 105.0 * s } else { 103.0 * s };
            let active = f.rpm > (i as f64 / TACH_SEGMENTS as f64) * MAX_RPM && f.rpm > 0.0;
            let col = if active {
                if is_red {
                    k.danger
                } else if is_warn {
                    k.warn
                } else if is_accent {
                    k.accent
                } else {
                    k.ok
                }
            } else if is_red {
                k.elevated.opacity(145)
            } else {
                k.elevated.opacity(200)
            };
            let seg = annular_sector(cx, cy, r_in, r_out, sd, ed);
            let _ = canvas.draw(&seg, Ink::Fill, col);
        }

        // Hexagonal Gear core box
        let hex_pts = [
            [ox + 154.0 * s, oy + 146.0 * s],
            [ox + 206.0 * s, oy + 146.0 * s],
            [ox + 213.0 * s, oy + 159.0 * s],
            [ox + 206.0 * s, oy + 186.0 * s],
            [ox + 154.0 * s, oy + 186.0 * s],
            [ox + 147.0 * s, oy + 159.0 * s],
        ];
        let mut hp = Path::new();
        for (i, pt) in hex_pts.iter().enumerate() {
            if i == 0 {
                hp.move_to(*pt);
            } else {
                hp.line_to(*pt);
            }
        }
        hp.close();
        let _ = canvas.draw(&hp, Ink::Fill, k.bg);
        let _ = canvas.draw(
            &hp,
            Ink::Stroke(Stroke::new(1.25)),
            k.accent.opacity(if is_shift { 255 } else { 175 }),
        );

        // Twin lower cockpit pods (KM/H & THROTTLE)
        let speed_rect = Rect::new(
            (ox + 86.0 * s).round() as i32,
            (oy + 193.0 * s).round() as i32,
            (68.0 * s).round() as i32,
            (28.0 * s).round() as i32,
        );
        let tps_rect = Rect::new(
            (ox + 206.0 * s).round() as i32,
            (oy + 193.0 * s).round() as i32,
            (68.0 * s).round() as i32,
            (28.0 * s).round() as i32,
        );
        ctx.scene.rounded_rect(speed_rect, ctx.clip, 5, k.bg);
        ctx.scene
            .rounded_border(speed_rect, ctx.clip, 5, 1, k.border);
        ctx.scene.rounded_rect(tps_rect, ctx.clip, 5, k.bg);
        ctx.scene.rounded_border(tps_rect, ctx.clip, 5, 1, k.border);

        // Text labels (RPM scale 0..12, TPS/MAP flanks, hub, gear, pods)
        let box_at = |x: f64, y: f64, w: f64, h: f64| {
            Rect::new(
                (ox + (x - w * 0.5) * s).round() as i32,
                (oy + (y - h * 0.5) * s).round() as i32,
                (w * s).round().max(12.0) as i32,
                (h * s).round().max(10.0) as i32,
            )
        };

        for mark in [0, 2, 4, 6, 8, 10, 12] {
            let deg = TACH_START_DEG + (mark as f64 * 1000.0 / MAX_RPM) * TACH_SWEEP_DEG;
            let [px, py] = polar(180.0, 128.0, 70.0, deg);
            let col = if mark >= 10 { k.danger } else { k.muted };
            let txt = mark.to_string();
            ctx.text.append_text_centered(
                ctx.scene,
                &txt,
                if mark >= 10 {
                    sans_bold(10, col)
                } else {
                    sans(10, col)
                },
                box_at(px, py, 24.0, 14.0),
                ctx.clip,
            )?;
        }

        ctx.text.append_text_centered(
            ctx.scene,
            "TPS",
            sans_bold(9, k.accent),
            box_at(46.0, 196.0, 34.0, 12.0),
            ctx.clip,
        )?;
        ctx.text.append_text_centered(
            ctx.scene,
            "MAP",
            sans_bold(9, if is_boost { k.warn } else { k.ok }),
            box_at(314.0, 196.0, 34.0, 12.0),
            ctx.clip,
        )?;
        ctx.text.append_text_centered(
            ctx.scene,
            "x1000 RPM",
            sans(9, k.muted),
            box_at(180.0, 99.0, 90.0, 12.0),
            ctx.clip,
        )?;
        ctx.text.append_text_centered(
            ctx.scene,
            &rpm_text,
            mono_bold(26, if is_shift { k.danger } else { k.ink }),
            box_at(180.0, 124.0, 130.0, 34.0),
            ctx.clip,
        )?;
        ctx.text.append_text_centered(
            ctx.scene,
            "GEAR",
            sans(8, k.muted),
            box_at(180.0, 154.0, 48.0, 10.0),
            ctx.clip,
        )?;
        ctx.text.append_text_centered(
            ctx.scene,
            &gear_text,
            mono_bold(18, k.accent),
            box_at(180.0, 172.0, 44.0, 22.0),
            ctx.clip,
        )?;

        let [sl, st, sr, sb] = speed_rect.edges();
        let sh = sb - st;
        ctx.text.append_text_centered(
            ctx.scene,
            "KM/H",
            sans(8, k.muted),
            Rect::new(sl, st + 1, sr - sl, (sh / 2).max(9)),
            ctx.clip,
        )?;
        ctx.text.append_text_centered(
            ctx.scene,
            &speed_text,
            mono_bold(12, k.ink),
            Rect::new(sl, st + sh / 2 - 2, sr - sl, (sh / 2 + 2).max(12)),
            ctx.clip,
        )?;

        let [tl, tt, tr, tb] = tps_rect.edges();
        let th = tb - tt;
        ctx.text.append_text_centered(
            ctx.scene,
            "THROTTLE",
            sans(8, k.muted),
            Rect::new(tl, tt + 1, tr - tl, (th / 2).max(9)),
            ctx.clip,
        )?;
        ctx.text.append_text_centered(
            ctx.scene,
            &tps_text,
            mono_bold(12, k.ink),
            Rect::new(tl, tt + th / 2 - 2, tr - tl, (th / 2 + 2).max(12)),
            ctx.clip,
        )?;
        Ok(())
    })
}

fn track_tachometer(f: TelemetryFrame, k: KiviTokens) -> Column {
    let is_shift = f.rpm >= REDLINE_RPM;
    let rpm_pct = (f.rpm / MAX_RPM * 100.0).clamp(0.0, 100.0);
    let rpm_str = format_commas(f.rpm.round() as i64);
    let speed_str = format!("{}", f.speed_kph.round() as i64);
    let gear_str = if f.gear == 0 {
        "N".to_owned()
    } else {
        f.gear.to_string()
    };

    let bars = Custom::graphic("track_bars", "Track 24-segment linear tachometer", 360, 32).paint(
        move |ctx| {
            let [l, t, r, b] = ctx.bounds.edges();
            ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 4, k.bg);
            ctx.scene
                .rounded_border(ctx.bounds, ctx.clip, 4, 1, k.border);
            let pad = 4;
            let inner_w = (r - l - pad * 2).max(24);
            let inner_h = (b - t - pad * 2).max(12);
            let gap = 2;
            let seg_w = ((inner_w - gap * 23) / 24).max(3);
            for i in 0..24 {
                let frac = (i + 1) as f64 / 24.0;
                let active = rpm_pct >= (i as f64 / 24.0) * 100.0 && f.rpm > 0.0;
                let col = if active {
                    if frac >= REDLINE_RPM / MAX_RPM {
                        k.danger
                    } else if frac >= 0.70 {
                        k.warn
                    } else {
                        k.accent
                    }
                } else {
                    k.elevated
                };
                let sx = l + pad + i * (seg_w + gap);
                ctx.scene
                    .rounded_rect(Rect::new(sx, t + pad, seg_w, inner_h), ctx.clip, 1, col);
            }
            Ok(())
        },
    );

    let scale_row = Row::new("track_scale")
        .justify(Justify::Between)
        .spacing(4, 0)
        .label(Label::themed("s0", "0").text_style(mono(9, k.muted)))
        .label(Label::themed("s3", "3,000").text_style(mono(9, k.muted)))
        .label(Label::themed("s6", "6,000").text_style(mono(9, k.muted)))
        .label(Label::themed("s9", "9,000").text_style(mono(9, k.muted)))
        .label(Label::themed("s10", "10,000+").text_style(mono_bold(9, k.danger)))
        .label(Label::themed("s12", "12,000").text_style(mono(9, k.muted)));

    Column::nested("track_mode_col")
        .spacing(0, 12)
        .row(
            Row::new("track_hdr")
                .align(Align::Center)
                .justify(Justify::Between)
                .column(
                    Column::nested("tr_rpm")
                        .spacing(0, 2)
                        .label(
                            Label::themed("tr_lbl", "TRACK TACHOMETER")
                                .text_style(sans_bold(9, k.muted)),
                        )
                        .row(
                            Row::new("tr_val_row")
                                .align(Align::Center)
                                .spacing(0, 6)
                                .label(Label::themed("tr_num", rpm_str).text_style(mono_bold(
                                    26,
                                    if is_shift { k.danger } else { k.ink },
                                )))
                                .label(Label::themed("tr_u", "RPM").text_style(sans(11, k.muted))),
                        ),
                )
                .width(Width::flex(1))
                .row(
                    Row::new("tr_boxes")
                        .spacing(0, 6)
                        .card(bordered_card(
                            "KMH",
                            Column::nested("kmh")
                                .align(Align::Center)
                                .label(Label::themed("k", "KM/H").text_style(sans(8, k.muted)))
                                .label(
                                    Label::themed("v", speed_str).text_style(mono_bold(15, k.ink)),
                                ),
                            k.bg,
                            k.border,
                            4,
                            8,
                        ))
                        .width(Width::Fixed(62))
                        .card(bordered_card(
                            "GEAR",
                            Column::nested("gr")
                                .align(Align::Center)
                                .label(Label::themed("k", "GEAR").text_style(sans(8, k.accent)))
                                .label(
                                    Label::themed("v", gear_str)
                                        .text_style(mono_bold(15, k.accent)),
                                ),
                            k.accent_tint,
                            k.accent_border,
                            4,
                            8,
                        ))
                        .width(Width::Fixed(52)),
                )
                .width(Width::Content),
        )
        .custom(bars)
        .row(scale_row)
}

fn progress_bar(key: &'static str, frac: f64, fill: Color, k: KiviTokens) -> Custom {
    let f = frac.clamp(0.0, 1.0);
    Custom::graphic(key, key, 140, 8).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 4, k.bg);
        ctx.scene
            .rounded_border(ctx.bounds, ctx.clip, 4, 1, k.border);
        let w = ((f64::from(r - l - 2)) * f).round().max(0.0) as i32;
        if w > 0 {
            ctx.scene.rounded_rect(
                Rect::new(l + 1, t + 1, w, (b - t - 2).max(2)),
                ctx.clip,
                3,
                fill,
            );
        }
        Ok(())
    })
}

fn afr_lambda_bar(afr: f64, k: KiviTokens) -> Custom {
    let pct = ((afr - 10.0) / 10.0).clamp(0.0, 1.0);
    Custom::graphic("afr_bar", "AFR lambda bar", 140, 14).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        let w = (r - l).max(1);
        let cy = t + (b - t) / 2;
        let track = Rect::new(l, cy - 2, w, 4);
        ctx.scene.rounded_rect(track, ctx.clip, 2, k.bg);
        // Subtle zones: rich (accent) / stoich (ok) / lean (danger)
        let rich_w = (f64::from(w) * 0.43).round() as i32;
        let stoich_w = (f64::from(w) * 0.08).round() as i32;
        let lean_x = l + rich_w + stoich_w;
        ctx.scene.rounded_rect(
            Rect::new(l, cy - 2, rich_w, 4),
            ctx.clip,
            2,
            k.accent.opacity(95),
        );
        ctx.scene.rounded_rect(
            Rect::new(l + rich_w, cy - 2, stoich_w, 4),
            ctx.clip,
            1,
            k.ok.opacity(155),
        );
        ctx.scene.rounded_rect(
            Rect::new(lean_x, cy - 2, (r - lean_x).max(0), 4),
            ctx.clip,
            2,
            k.danger.opacity(110),
        );
        let mx = l + (f64::from(w - 4) * pct).round() as i32;
        let marker_col = if afr <= 14.3 {
            k.accent
        } else if afr >= 15.1 {
            k.danger
        } else {
            k.ok
        };
        ctx.scene.rounded_rect(
            Rect::new(mx, t + 1, 4, (b - t - 2).max(8)),
            ctx.clip,
            2,
            marker_col,
        );
        Ok(())
    })
}

fn trend_oscilloscope(s: TelemetryScenario, k: KiviTokens) -> Custom {
    let (rpm_hist, afr_hist) = build_trend_history(s);
    Custom::graphic("osc_trend", "Live trend buffer oscilloscope", 640, 74).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        let w = f64::from((r - l).max(1));
        let h = f64::from((b - t).max(1));
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 5, k.bg);
        ctx.scene
            .rounded_border(ctx.bounds, ctx.clip, 5, 1, k.border_subtle);

        let mut canvas = Canvas::new(ctx.scene, ctx.clip, ctx.text.scale())
            .map_err(|e| std::io::Error::other(format!("{e:?}")))?;

        // Dashed midline
        let mid_y = f64::from(t) + h * 0.5;
        let mut x = f64::from(l) + 6.0;
        while x < f64::from(r) - 8.0 {
            let mut dash = Path::new();
            dash.move_to([x, mid_y]);
            dash.line_to([(x + 8.0).min(f64::from(r) - 6.0), mid_y]);
            let _ = canvas.draw(&dash, Ink::Stroke(Stroke::new(0.8)), k.border.opacity(145));
            x += 14.0;
        }

        // Filled RPM area
        let pad_x = 4.0;
        let pad_y = 6.0;
        let uw = (w - pad_x * 2.0).max(1.0);
        let uh = (h - pad_y * 2.0).max(1.0);
        let mut area = Path::new();
        let mut rpm_line = Path::new();
        let mut afr_line = Path::new();
        let n = rpm_hist.len().max(2);
        for i in 0..n {
            let px = f64::from(l) + pad_x + (i as f64 / (n - 1) as f64) * uw;
            let py_rpm = f64::from(b) - pad_y - (rpm_hist[i] / MAX_RPM) * uh;
            let py_afr = f64::from(b) - pad_y - ((afr_hist[i] - 10.0) / 10.0) * uh;
            if i == 0 {
                area.move_to([px, f64::from(b) - pad_y]);
                area.line_to([px, py_rpm]);
                rpm_line.move_to([px, py_rpm]);
                afr_line.move_to([px, py_afr]);
            } else {
                area.line_to([px, py_rpm]);
                rpm_line.line_to([px, py_rpm]);
                afr_line.line_to([px, py_afr]);
            }
        }
        area.line_to([f64::from(l) + pad_x + uw, f64::from(b) - pad_y]);
        area.close();
        let _ = canvas.draw(&area, Ink::Fill, k.accent.opacity(42));
        let _ = canvas.draw(&rpm_line, Ink::Stroke(Stroke::new(1.8)), k.accent);
        let _ = canvas.draw(&afr_line, Ink::Stroke(Stroke::new(1.4)), k.ok);
        Ok(())
    })
}

fn disabled_logger_btn(key: &'static str, label: &'static str, k: KiviTokens) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(10, k.muted))
        .style(ButtonStyle {
            fill: Some(k.bg),
            foreground: Some(k.muted),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            border: Some(k.border),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((8, 4)),
            ..ButtonStyle::default()
        })
        .disabled(true)
}

pub fn telemetry_modal(app: &PilotApp, width: u16, height: u16, k: KiviTokens) -> Card {
    let f = scenario_frame(app.telemetry_scenario);
    let is_boost = f.map_kpa > 105.0;
    let is_shift = f.rpm >= REDLINE_RPM;
    let (afr_tag, afr_bg, afr_fg) = if f.afr <= 14.3 {
        ("RICH", k.accent_tint, k.accent)
    } else if f.afr >= 15.1 {
        ("LEAN", k.danger_tint, k.danger)
    } else {
        ("STOICH", k.ok_tint, k.ok)
    };

    // Header chrome matching React FloatingWindow for Telemetry
    let close_btn = Button::themed("close", "Close")
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(11, k.secondary))
        .style(ButtonStyle {
            fill: Some(k.elevated),
            hover_fill: Some(k.border),
            border: Some(k.border),
            border_width: Some(1),
            radius: Some(4),
            padding: Some((8, 3)),
            ..ButtonStyle::default()
        });

    let header = Row::new("modal_chrome")
        .align(Align::Center)
        .spacing(12, 8)
        .label(
            Label::themed("tel_title", "ECU Live Telemetry & Diagnostics")
                .text_style(sans_bold(13, k.ink)),
        )
        .width(Width::flex(1))
        .card(badge_chip(
            "tel_src_badge",
            f.label,
            k.accent_tint,
            k.accent,
        ))
        .width(Width::Content)
        .button(close_btn)
        .width(Width::Content);

    // Scenario bar (compact top pill strip matching INACTIVE/Playback slot)
    let mut scenario_pills = Row::new("telemetry_controls")
        .align(Align::Center)
        .spacing(0, 4);
    for sc in TelemetryScenario::ALL {
        let active = app.telemetry_scenario == sc;
        scenario_pills = scenario_pills
            .button(segmented_btn(sc.key(), sc.label(), active, false, k))
            .width(Width::Content);
    }

    let status_strip = Row::new("tel_status_strip")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(8, 8)
        .row(
            Row::new("tel_left_status")
                .align(Align::Center)
                .spacing(0, 6)
                .card(badge_chip(
                    "tel_mode_pill",
                    if f.low_volt || f.overheat {
                        "PLAYBACK · ALERT"
                    } else {
                        "PLAYBACK · 20Hz"
                    },
                    if f.low_volt || f.overheat {
                        k.danger_tint
                    } else {
                        k.ok_tint
                    },
                    if f.low_volt || f.overheat {
                        k.danger
                    } else {
                        k.ok
                    },
                ))
                .width(Width::Content)
                .label(
                    Label::themed("tel_driver", "Driver: Offline Emulator (No Serial I/O)")
                        .text_style(sans(10, k.muted)),
                )
                .width(Width::Content),
        )
        .width(Width::flex(1))
        .row(scenario_pills)
        .width(Width::Content);

    // Left Wing Pods (3 recessed cards, balanced height with center Hero Gauge)
    let left_wing = Column::nested("tel_left_wing")
        .spacing(0, 8)
        .card(bordered_card(
            "Throttle (TPS)",
            Column::nested("lw_tps")
                .spacing(6, 10)
                .row(
                    Row::new("tps_hdr")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(Label::themed("l", "Throttle (TPS)").text_style(sans(10, k.muted)))
                        .label(
                            Label::themed("v", format!("{:.1}%", f.tps))
                                .text_style(mono_bold(12, k.ink)),
                        ),
                )
                .custom(progress_bar("tps_bar", f.tps / 100.0, k.accent, k)),
            k.surface,
            k.border,
            10,
            6,
        ))
        .card(bordered_card(
            "MAP Pressure",
            Column::nested("lw_map")
                .spacing(6, 10)
                .row(
                    Row::new("map_hdr")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(Label::themed("l", "MAP Pressure").text_style(sans(10, k.muted)))
                        .card(badge_chip(
                            "map_boost",
                            if is_boost { "BOOST" } else { "VAC" },
                            if is_boost { k.warn_tint } else { k.elevated },
                            if is_boost { k.warn } else { k.muted },
                        ))
                        .width(Width::Content),
                )
                .row(
                    Row::new("map_val")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(
                            Label::themed("v", format!("{:.1}", f.map_kpa))
                                .text_style(mono_bold(18, k.ink)),
                        )
                        .label(Label::themed("u", "kPa").text_style(sans(10, k.muted))),
                ),
            k.surface,
            k.border,
            10,
            6,
        ))
        .card(bordered_card(
            "Injector PW",
            Column::nested("lw_pw")
                .spacing(6, 10)
                .label(Label::themed("l", "Injector PW").text_style(sans(10, k.muted)))
                .row(
                    Row::new("pw_val")
                        .align(Align::Center)
                        .justify(Justify::Between)
                        .label(
                            Label::themed("v", format!("{:.2}", f.pw_ms))
                                .text_style(mono_bold(18, k.ink)),
                        )
                        .label(Label::themed("u", "ms").text_style(sans(10, k.muted))),
                ),
            k.surface,
            k.border,
            10,
            6,
        ));

    // Hero Mode Row (separate scope "telemetry_mode" from scenario pills "telemetry_controls")
    let hero_header = Row::new("telemetry_mode")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(0, 6)
        .label(
            Label::themed("hero_lbl", "ENGINE SPEED (RPM)").text_style(sans_bold(10, k.secondary)),
        )
        .width(Width::flex(1))
        .row(
            Row::new("hero_right")
                .align(Align::Center)
                .spacing(0, 6)
                .card(badge_chip(
                    "shift_pill",
                    "SHIFT",
                    if is_shift { k.danger_tint } else { k.bg },
                    if is_shift { k.danger } else { k.muted },
                ))
                .width(Width::Content)
                .button(segmented_btn(
                    "mode_arc",
                    "ARC",
                    app.telemetry_mode == TelemetryViewMode::Arc,
                    false,
                    k,
                ))
                .width(Width::Content)
                .button(segmented_btn(
                    "mode_track",
                    "TRACK",
                    app.telemetry_mode == TelemetryViewMode::Track,
                    false,
                    k,
                ))
                .width(Width::Content),
        )
        .width(Width::Content);

    let mut hero_inner = Column::nested("hero_inner")
        .spacing(10, 6)
        .row(hero_header)
        .custom(shift_led_bar(f.rpm, k));

    hero_inner = match app.telemetry_mode {
        TelemetryViewMode::Arc => hero_inner.custom(arc_tachometer(f, k)),
        TelemetryViewMode::Track => hero_inner.column(track_tachometer(f, k)),
    };

    let hero_card = bordered_card("Hero Gauge", hero_inner, k.surface, k.border, 10, 6);

    // Right Wing Pods (AFR + Ignition + side-by-side BATT / ECT)
    let right_wing =
        Column::nested("tel_right_wing")
            .spacing(0, 8)
            .card(bordered_card(
                "Air/Fuel",
                Column::nested("rw_afr")
                    .spacing(6, 7)
                    .row(
                        Row::new("afr_hdr")
                            .align(Align::Center)
                            .justify(Justify::Between)
                            .label(Label::themed("l", "Air/Fuel").text_style(sans(10, k.muted)))
                            .card(badge_chip("afr_badge", afr_tag, afr_bg, afr_fg))
                            .width(Width::Content)
                            .label(
                                Label::themed("v", format!("{:.2}", f.afr))
                                    .text_style(mono_bold(12, k.ink)),
                            ),
                    )
                    .custom(afr_lambda_bar(f.afr, k))
                    .row(
                        Row::new("afr_scale")
                            .justify(Justify::Between)
                            .label(Label::themed("a10", "10.0").text_style(mono(9, k.muted)))
                            .label(Label::themed("a14", "14.7").text_style(mono(9, k.muted)))
                            .label(Label::themed("a20", "20.0").text_style(mono(9, k.muted))),
                    ),
                k.surface,
                k.border,
                10,
                6,
            ))
            .card(bordered_card(
                "Ignition Adv",
                Column::nested("rw_ign")
                    .spacing(6, 10)
                    .label(Label::themed("l", "Ignition Adv").text_style(sans(10, k.muted)))
                    .row(
                        Row::new("ign_val")
                            .align(Align::Center)
                            .justify(Justify::Between)
                            .label(
                                Label::themed("v", format!("{:.1}", f.ign_deg))
                                    .text_style(mono_bold(18, k.ink)),
                            )
                            .label(Label::themed("u", "deg BTDC").text_style(sans(9, k.muted))),
                    ),
                k.surface,
                k.border,
                10,
                6,
            ))
            .row(
                Row::new("rw_batt_ect")
                    .spacing(0, 6)
                    .card(bordered_card(
                        "BATT",
                        Column::nested("rw_batt")
                            .spacing(6, 8)
                            .label(
                                Label::themed("l", "BATT").text_style(sans_bold(
                                    9,
                                    if f.low_volt { k.danger } else { k.ok },
                                )),
                            )
                            .label(Label::themed("v", format!("{:.2}V", f.batt_v)).text_style(
                                mono_bold(13, if f.low_volt { k.danger } else { k.ink }),
                            )),
                        if f.low_volt { k.danger_tint } else { k.surface },
                        if f.low_volt { k.danger } else { k.border },
                        10,
                        6,
                    ))
                    .width(Width::flex(1))
                    .card(bordered_card(
                        "ECT",
                        Column::nested("rw_ect")
                            .spacing(6, 8)
                            .label(Label::themed("l", "ECT").text_style(sans_bold(
                                9,
                                if f.overheat { k.danger } else { k.warn },
                            )))
                            .label(Label::themed("v", format!("{:.1}C", f.ect_c)).text_style(
                                mono_bold(13, if f.overheat { k.danger } else { k.ink }),
                            )),
                        if f.overheat { k.danger_tint } else { k.surface },
                        if f.overheat { k.danger } else { k.border },
                        10,
                        6,
                    ))
                    .width(Width::flex(1)),
            );

    let cockpit_row = Row::new("tel_cockpit")
        .align(Align::Stretch)
        .spacing(0, 8)
        .column(left_wing)
        .width(Width::Fixed(198))
        .card(hero_card)
        .width(Width::flex(1))
        .column(right_wing)
        .width(Width::Fixed(198));

    // Secondary Strip: IAT & Peak RPM
    let secondary_row = Row::new("tel_secondary")
        .spacing(0, 8)
        .card(bordered_card(
            "IAT",
            Column::nested("iat_c").row(
                Row::new("iat_r")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(Label::themed("l", "Intake (IAT)").text_style(sans(10, k.secondary)))
                    .label(
                        Label::themed("v", format!("{:.1} C", f.iat_c))
                            .text_style(mono_bold(11, k.ink)),
                    ),
            ),
            k.surface,
            k.border,
            6,
            4,
        ))
        .width(Width::flex(1))
        .card(bordered_card(
            "Peak RPM",
            Column::nested("peak_c").row(
                Row::new("peak_r")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(Label::themed("l", "Peak RPM").text_style(sans(10, k.secondary)))
                    .label(
                        Label::themed("v", format_commas(f.peak_rpm.round() as i64))
                            .text_style(mono_bold(11, k.ink)),
                    ),
            ),
            k.surface,
            k.border,
            6,
            4,
        ))
        .width(Width::flex(1));

    // Diagnostic Status Annunciator (6 pills)
    let ann_items = [
        ("CEL (MIL)", f.cel, false),
        ("LIMP MODE", f.limp, false),
        ("LOW VOLT", f.low_volt, true),
        ("OVERHEAT", f.overheat, true),
        ("STALE", f.stale, false),
        ("COMM FAULT", f.comm_fault, true),
    ];
    let mut ann_row = Row::new("tel_ann_pills").spacing(0, 6);
    for (idx, (lbl, active, is_danger)) in ann_items.into_iter().enumerate() {
        let (bg, fg, brd) = if active {
            if is_danger {
                (k.danger_tint, k.danger, k.danger)
            } else {
                (k.warn_tint, k.warn, k.warn)
            }
        } else {
            (k.bg, k.muted, k.border_subtle)
        };
        ann_row = ann_row
            .card(
                Card::new(
                    lbl,
                    Column::nested("ann_c")
                        .keyed(idx as u64 + 1)
                        .align(Align::Center)
                        .label(
                            Label::themed("a_lbl", lbl)
                                .text_style(sans_bold(9, fg))
                                .align(lutara::TextAlign::Center),
                        ),
                )
                .style(CardStyle {
                    fill: Some(bg),
                    border: Some(brd),
                    border_width: Some(1),
                    radius: Some(4),
                    padding: Some(5),
                    elevation: Some(0),
                    ..CardStyle::default()
                }),
            )
            .width(Width::flex(1));
    }
    let ann_card = bordered_card(
        "Annunciators",
        Column::nested("ann_wrap")
            .spacing(0, 5)
            .label(
                Label::themed("ann_hdr", "DIAGNOSTIC STATUS ANNUNCIATOR")
                    .text_style(sans_bold(9, k.muted)),
            )
            .row(ann_row),
        k.surface,
        k.border,
        10,
        6,
    );

    // Oscilloscope Live Trend Buffer
    let osc_card = bordered_card(
        "Trend",
        Column::nested("osc_wrap")
            .spacing(0, 5)
            .row(
                Row::new("osc_hdr")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed("osc_t", "Live Trend Buffer (Last 100 Frames)")
                            .text_style(sans_bold(10, k.secondary)),
                    )
                    .row(
                        Row::new("osc_leg")
                            .spacing(0, 10)
                            .label(Label::themed("lr", "RPM").text_style(sans_bold(9, k.accent)))
                            .label(Label::themed("la", "AFR").text_style(sans_bold(9, k.ok)))
                            .label(
                                Label::themed("ld", "Depth: 100/100").text_style(mono(9, k.muted)),
                            ),
                    ),
            )
            .custom(trend_oscilloscope(app.telemetry_scenario, k)),
        k.surface,
        k.border,
        10,
        6,
    );

    // Datalogger Recording & Export toolbar (read-only disabled controls)
    let logger_card = bordered_card(
        "Datalogger",
        Column::nested("log_wrap")
            .spacing(0, 5)
            .row(
                Row::new("log_hdr")
                    .align(Align::Center)
                    .justify(Justify::Between)
                    .label(
                        Label::themed("lh_t", "Datalogger Recording & Export")
                            .text_style(sans_bold(10, k.secondary)),
                    )
                    .label(
                        Label::themed("lh_pts", "100 pts (demo buffer)")
                            .text_style(mono(9, k.muted)),
                    ),
            )
            .row(
                Row::new("log_btns")
                    .spacing(0, 6)
                    .button(disabled_logger_btn("rec", "Record (F9)", k))
                    .width(Width::Content)
                    .button(disabled_logger_btn("stop", "Stop Log", k))
                    .width(Width::Content)
                    .button(disabled_logger_btn("exp_csv", "Export CSV", k))
                    .width(Width::Content)
                    .button(disabled_logger_btn("exp_xdl", "Export XDL", k))
                    .width(Width::Content)
                    .button(disabled_logger_btn("imp_csv", "Import CSV/XDL", k))
                    .width(Width::Content)
                    .label(Label::themed("log_sp", ""))
                    .width(Width::flex(1))
                    .card(badge_chip("ro_log", "READ-ONLY", k.elevated, k.muted))
                    .width(Width::Content),
            ),
        k.surface,
        k.border,
        10,
        6,
    );

    // Footer matching React TelemetryDevPanel
    let footer = Row::new("tel_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 5)
        .label(
            Label::themed("tf_seq", format!("Frame Sequence: #{}", f.seq))
                .text_style(mono(10, k.muted)),
        )
        .label(Label::themed("tf_stream", f.stream_label).text_style(sans(10, k.muted)));

    let _ = (width, height);
    let body = Column::nested("tel_body")
        .spacing(10, 7)
        .row(status_strip)
        .row(cockpit_row)
        .row(secondary_row)
        .card(ann_card)
        .card(osc_card)
        .card(logger_card);

    Card::new(
        "ECU Live Telemetry & Diagnostics",
        Column::nested("tel_shell")
            .spacing(0, 0)
            .row(header)
            .separator(lutara::Separator::new("tel_div_top"))
            .column(body)
            .separator(lutara::Separator::new("tel_div_bot"))
            .row(footer),
    )
    .style(CardStyle {
        fill: Some(k.bg),
        border: Some(k.border),
        border_width: Some(1),
        radius: Some(8),
        padding: Some(0),
        elevation: Some(16),
        ..CardStyle::default()
    })
}
