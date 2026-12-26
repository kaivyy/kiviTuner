use std::f64::consts::PI;

use lutara::{
    Align, Canvas, Color, Column, Custom, Ink, Justify, Label, Path, Rect, Row, Stroke, Width,
};

use crate::app::TelemetryScenario;
use crate::theme::{bordered_card, mono, mono_bold, sans, sans_bold, KiviTokens};

const MAX_RPM: f64 = 12_000.0;
pub(super) const REDLINE_RPM: f64 = 10_000.0;
const SHIFT_START_RPM: f64 = 4_500.0;
const SHIFT_END_RPM: f64 = 11_800.0;
const SHIFT_LED_COUNT: usize = 16;
const TACH_SEGMENTS: usize = 36;
const TACH_START_DEG: f64 = -215.0;
const TACH_SWEEP_DEG: f64 = 250.0;

#[derive(Clone, Copy)]
pub(super) struct TelemetryFrame {
    pub(super) label: &'static str,
    pub(super) stream_label: &'static str,
    pub(super) rpm: f64,
    pub(super) peak_rpm: f64,
    pub(super) speed_kph: f64,
    pub(super) gear: u8,
    pub(super) tps: f64,
    pub(super) map_kpa: f64,
    pub(super) pw_ms: f64,
    pub(super) afr: f64,
    pub(super) ign_deg: f64,
    pub(super) batt_v: f64,
    pub(super) ect_c: f64,
    pub(super) iat_c: f64,
    pub(super) seq: u32,
    pub(super) cel: bool,
    pub(super) limp: bool,
    pub(super) low_volt: bool,
    pub(super) overheat: bool,
    pub(super) stale: bool,
    pub(super) comm_fault: bool,
}

pub(super) fn scenario_frame(s: TelemetryScenario) -> TelemetryFrame {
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

pub(super) fn format_commas(n: i64) -> String {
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

pub(super) fn shift_led_bar(rpm: f64, k: KiviTokens) -> Custom {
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

pub(super) fn arc_tachometer(f: TelemetryFrame, k: KiviTokens) -> Custom {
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

pub(super) fn track_tachometer(f: TelemetryFrame, k: KiviTokens) -> Column {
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

pub(super) fn progress_bar(key: &'static str, frac: f64, fill: Color, k: KiviTokens) -> Custom {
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

pub(super) fn afr_lambda_bar(afr: f64, k: KiviTokens) -> Custom {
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

fn cached_trend_history(s: TelemetryScenario) -> &'static (Vec<f64>, Vec<f64>) {
    static CACHE: std::sync::OnceLock<[(Vec<f64>, Vec<f64>); 4]> = std::sync::OnceLock::new();
    let arr = CACHE.get_or_init(|| {
        [
            build_trend_history(TelemetryScenario::Dyno),
            build_trend_history(TelemetryScenario::Street),
            build_trend_history(TelemetryScenario::Idle),
            build_trend_history(TelemetryScenario::LowBattery),
        ]
    });
    let idx = match s {
        TelemetryScenario::Dyno => 0,
        TelemetryScenario::Street => 1,
        TelemetryScenario::Idle => 2,
        TelemetryScenario::LowBattery => 3,
    };
    &arr[idx]
}

pub(super) fn trend_oscilloscope(s: TelemetryScenario, k: KiviTokens) -> Custom {
    let (rpm_hist, afr_hist) = cached_trend_history(s);
    Custom::graphic("osc_trend", "Live trend buffer oscilloscope", 640, 88).paint(move |ctx| {
        let [l, t, r, b] = ctx.bounds.edges();
        ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 5, k.bg);
        ctx.scene
            .rounded_border(ctx.bounds, ctx.clip, 5, 1, k.border_subtle);

        let plot_l = l + 36;
        let plot_r = r - 30;
        let plot_t = t + 6;
        let plot_b = b - 18;
        let uw = f64::from((plot_r - plot_l).max(1));
        let uh = f64::from((plot_b - plot_t).max(1));

        // Left RPM axis ticks (12k / 6k / 0) & right AFR ticks (20 / 15 / 10)
        for (frac, rpm_lbl, afr_lbl) in
            [(0.0_f64, "12k", "20"), (0.5, "6k", "15"), (1.0, "0", "10")]
        {
            let ty = (f64::from(plot_t) + uh * frac).round() as i32 - 5;
            ctx.text.append_text_right(
                ctx.scene,
                rpm_lbl,
                mono(8, k.accent),
                Rect::new(l + 2, ty, 30, 11),
                ctx.clip,
            )?;
            ctx.text.append_text(
                ctx.scene,
                afr_lbl,
                mono(8, k.ok),
                Rect::new(plot_r + 4, ty, 24, 11),
                ctx.clip,
            )?;
        }

        // Bottom time axis ticks (100 frames @ 20 Hz = 5.0 s)
        ctx.text.append_text(
            ctx.scene,
            "-5.0s",
            mono(8, k.muted),
            Rect::new(plot_l, plot_b + 3, 40, 12),
            ctx.clip,
        )?;
        ctx.text.append_text_centered(
            ctx.scene,
            "-2.5s",
            mono(8, k.muted),
            Rect::new((plot_l + plot_r) / 2 - 22, plot_b + 3, 44, 12),
            ctx.clip,
        )?;
        ctx.text.append_text_right(
            ctx.scene,
            "Now",
            mono(8, k.muted),
            Rect::new(plot_r - 36, plot_b + 3, 36, 12),
            ctx.clip,
        )?;

        let mut canvas = Canvas::new(ctx.scene, ctx.clip, ctx.text.scale())
            .map_err(|e| std::io::Error::other(format!("{e:?}")))?;

        // Dashed midline
        let mid_y = f64::from(plot_t) + uh * 0.5;
        let mut x = f64::from(plot_l) + 4.0;
        while x < f64::from(plot_r) - 6.0 {
            let mut dash = Path::new();
            dash.move_to([x, mid_y]);
            dash.line_to([(x + 8.0).min(f64::from(plot_r) - 4.0), mid_y]);
            let _ = canvas.draw(&dash, Ink::Stroke(Stroke::new(0.8)), k.border.opacity(145));
            x += 14.0;
        }

        // Filled RPM area
        let mut area = Path::new();
        let mut rpm_line = Path::new();
        let mut afr_line = Path::new();
        let n = rpm_hist.len().max(2);
        for i in 0..n {
            let px = f64::from(plot_l) + (i as f64 / (n - 1) as f64) * uw;
            let py_rpm = f64::from(plot_b) - (rpm_hist[i] / MAX_RPM) * uh;
            let py_afr = f64::from(plot_b) - ((afr_hist[i] - 10.0) / 10.0) * uh;
            if i == 0 {
                area.move_to([px, f64::from(plot_b)]);
                area.line_to([px, py_rpm]);
                rpm_line.move_to([px, py_rpm]);
                afr_line.move_to([px, py_afr]);
            } else {
                area.line_to([px, py_rpm]);
                rpm_line.line_to([px, py_rpm]);
                afr_line.line_to([px, py_afr]);
            }
        }
        area.line_to([f64::from(plot_r), f64::from(plot_b)]);
        area.close();
        let _ = canvas.draw(&area, Ink::Fill, k.accent.opacity(42));
        let _ = canvas.draw(&rpm_line, Ink::Stroke(Stroke::new(1.8)), k.accent);
        let _ = canvas.draw(&afr_line, Ink::Stroke(Stroke::new(1.4)), k.ok);
        Ok(())
    })
}
