use lutara::{
    Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Color, Column, Palette,
    SurfaceStyle, TextStyle, Theme,
};

pub const MENU_HEIGHT: u16 = 32;
pub const ROM_STRIP_HEIGHT: u16 = 38;
pub const TAB_BAR_HEIGHT: u16 = 42;
pub const VIEWBAR_HEIGHT: u16 = 40;
pub const STATUS_HEIGHT: u16 = 26;
pub const PANEL_TITLE_HEIGHT: u16 = 34;
pub const RAIL_WIDTH: u16 = 44;
pub const MOBILE_NAV_HEIGHT: u16 = 46;
pub const CHROME_INSET: u16 = 12;
pub const TAB_INSET: u16 = 8;
pub const WORKSPACE_INSET: u8 = 10;
pub const WORKBENCH_GAP: u16 = 1;

pub const FONT_SANS: &str = "Google Sans";
pub const FONT_MONO: &str = "JetBrains Mono";

pub const fn rgb(hex: u32) -> Color {
    Color::rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

#[derive(Clone, Copy, Debug)]
pub struct KiviTokens {
    pub dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub elevated: Color,
    pub border_subtle: Color,
    pub border: Color,
    pub border_strong: Color,
    pub ink: Color,
    pub secondary: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_fg: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
    pub scrim: Color,
    pub accent_tint: Color,
    pub accent_border: Color,
    pub ok_tint: Color,
    pub warn_tint: Color,
    pub danger_tint: Color,
}

impl KiviTokens {
    pub const DARK: Self = Self {
        dark: true,
        bg: rgb(0x0A0D12),
        surface: rgb(0x11161F),
        elevated: rgb(0x181F2B),
        border_subtle: rgb(0x1B2433),
        border: rgb(0x243044),
        border_strong: rgb(0x64748B),
        ink: rgb(0xF1F5F9),
        secondary: rgb(0xB6C2D4),
        muted: rgb(0x94A3B8),
        accent: rgb(0x38BDF8),
        accent_fg: rgb(0x06131F),
        ok: rgb(0x4ADE80),
        warn: rgb(0xFBBF24),
        danger: rgb(0xF87171),
        scrim: Color(6, 9, 14, 158),
        accent_tint: Color(20, 44, 62, 255),
        accent_border: Color(34, 92, 128, 255),
        ok_tint: Color(19, 44, 34, 255),
        warn_tint: Color(52, 41, 18, 255),
        danger_tint: Color(56, 24, 28, 255),
    };

    pub const LIGHT: Self = Self {
        dark: false,
        bg: rgb(0xF4F6F9),
        surface: rgb(0xFFFFFF),
        elevated: rgb(0xE9EEF5),
        border_subtle: rgb(0xE2E8F0),
        border: rgb(0xCBD5E1),
        border_strong: rgb(0x64748B),
        ink: rgb(0x0F172A),
        secondary: rgb(0x334155),
        muted: rgb(0x475569),
        accent: rgb(0x0369A1),
        accent_fg: rgb(0xFFFFFF),
        ok: rgb(0x166534),
        warn: rgb(0x92400E),
        danger: rgb(0xB91C1C),
        scrim: Color(15, 23, 42, 140),
        accent_tint: Color(224, 242, 254, 255),
        accent_border: Color(125, 211, 252, 255),
        ok_tint: Color(220, 252, 231, 255),
        warn_tint: Color(254, 243, 199, 255),
        danger_tint: Color(254, 226, 226, 255),
    };

    pub const fn for_mode(dark: bool) -> Self {
        if dark {
            Self::DARK
        } else {
            Self::LIGHT
        }
    }

    pub fn lutara_theme(self) -> Theme {
        let mut t = if self.dark {
            Theme::dark().compact()
        } else {
            Theme::light().compact()
        };
        t.colors = Palette {
            background: self.bg,
            surface: self.surface,
            surface_elevated: self.elevated,
            foreground: self.ink,
            primary: self.accent,
            on_primary: self.accent_fg,
            secondary: self.elevated,
            accent: self.accent,
            on_accent: self.accent_fg,
            muted: self.muted,
            border: self.border,
            border_subtle: self.border_subtle,
            focus: self.accent,
            success: self.ok,
            warning: self.warn,
            danger: self.danger,
            on_danger: if self.dark { self.bg } else { rgb(0xFFFFFF) },
        };
        t.typography.heading = 18;
        t.typography.subheading = 13;
        t.typography.body = 12;
        t.typography.small = 11;
        t.spacing.gap = 6;
        t.spacing.section = 10;
        t.spacing.card_padding = Some(8);
        t.button_radius = 5;
        t.card_radius = 6;
        t.overlay_radius = 8;
        t
    }
}

pub fn tokens(dark: bool) -> KiviTokens {
    KiviTokens::for_mode(dark)
}

pub fn theme(dark: bool) -> Theme {
    tokens(dark).lutara_theme()
}

pub fn sans(size: u8, color: Color) -> TextStyle {
    TextStyle::new(size, color).family(FONT_SANS)
}

pub fn sans_bold(size: u8, color: Color) -> TextStyle {
    TextStyle::new(size, color).family(FONT_SANS).bold()
}

pub fn mono(size: u8, color: Color) -> TextStyle {
    TextStyle::new(size, color).family(FONT_MONO)
}

pub fn mono_bold(size: u8, color: Color) -> TextStyle {
    TextStyle::new(size, color).family(FONT_MONO).bold()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeatmapPalette {
    #[default]
    Classic,
    Thermal,
    Spectrum,
    Monochrome,
}

impl HeatmapPalette {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Thermal => "Thermal",
            Self::Spectrum => "Spectrum",
            Self::Monochrome => "Mono",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Classic => Self::Thermal,
            Self::Thermal => Self::Spectrum,
            Self::Spectrum => Self::Monochrome,
            Self::Monochrome => Self::Classic,
        }
    }

    /// Exact stop interpolation matching `src/lib/colorRamp.ts`.
    pub fn sample(self, ratio: f64) -> Color {
        let t = ratio.clamp(0.0, 1.0);
        let stops: &[(f64, u8, u8, u8)] = match self {
            Self::Classic => &[(0.0, 30, 64, 175), (0.5, 22, 163, 74), (1.0, 220, 38, 38)],
            Self::Thermal => &[
                (0.0, 2, 6, 23),
                (0.33, 6, 182, 212),
                (0.67, 234, 179, 8),
                (1.0, 239, 68, 68),
            ],
            Self::Spectrum => &[
                (0.0, 124, 58, 237),
                (0.33, 37, 99, 235),
                (0.67, 16, 185, 129),
                (1.0, 245, 158, 11),
            ],
            Self::Monochrome => &[(0.0, 15, 23, 42), (1.0, 248, 250, 252)],
        };
        for pair in stops.windows(2) {
            let (p0, r0, g0, b0) = pair[0];
            let (p1, r1, g1, b1) = pair[1];
            if t >= p0 && t <= p1 {
                let s = if p1 > p0 { (t - p0) / (p1 - p0) } else { 0.0 };
                let lerp = |a: u8, b: u8| -> u8 {
                    (f64::from(a) + (f64::from(b) - f64::from(a)) * s)
                        .round()
                        .clamp(0.0, 255.0) as u8
                };
                return Color::rgb(lerp(r0, r1), lerp(g0, g1), lerp(b0, b1));
            }
        }
        let &(_, r, g, b) = stops.last().unwrap();
        Color::rgb(r, g, b)
    }

    /// Exact foreground ink selection matching `src/lib/colorRamp.ts`.
    pub fn cell_pair(self, ratio: f64) -> (Color, Color) {
        let bg = self.sample(ratio);
        let lum = 0.299 * f64::from(bg.0) + 0.587 * f64::from(bg.1) + 0.114 * f64::from(bg.2);
        let fg = if lum > 135.0 {
            rgb(0x090D16)
        } else {
            rgb(0xF8FAFC)
        };
        (bg, fg)
    }
}

pub fn menu_trigger_btn(key: &'static str, label: &str, active: bool, k: KiviTokens) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(11, if active { k.ink } else { k.secondary }))
        .style(ButtonStyle {
            fill: Some(if active { k.elevated } else { k.surface }),
            foreground: Some(if active { k.ink } else { k.secondary }),
            hover_fill: Some(k.elevated),
            hover_foreground: Some(k.ink),
            border_width: Some(0),
            radius: Some(4),
            padding: Some((6, 2)),
            ..ButtonStyle::default()
        })
}

pub fn pill_btn(
    key: &'static str,
    label: &str,
    bg: Color,
    fg: Color,
    border: Option<Color>,
    k: KiviTokens,
) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .text_style(sans(10, fg))
        .style(ButtonStyle {
            fill: Some(bg),
            foreground: Some(fg),
            hover_fill: Some(bg.mix(k.ink, if k.dark { 22 } else { 14 })),
            border,
            border_width: Some(if border.is_some() { 1 } else { 0 }),
            radius: Some(4),
            padding: Some((7, 3)),
            ..ButtonStyle::default()
        })
}

pub fn segmented_btn(
    key: &'static str,
    label: &str,
    active: bool,
    disabled: bool,
    k: KiviTokens,
) -> Button {
    Button::themed(key, label)
        .variant(if active {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Ghost
        })
        .size(ButtonSize::Compact)
        .text_style(if active {
            sans_bold(11, k.accent_fg)
        } else {
            sans(11, if disabled { k.muted } else { k.secondary })
        })
        .style(ButtonStyle {
            fill: Some(if active { k.accent } else { k.bg }),
            foreground: Some(if active { k.accent_fg } else { k.secondary }),
            hover_fill: Some(if active { k.accent } else { k.elevated }),
            hover_foreground: Some(if active { k.accent_fg } else { k.ink }),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            border_width: Some(0),
            radius: Some(4),
            padding: Some((9, 4)),
            ..ButtonStyle::default()
        })
        .disabled(disabled)
}

pub fn action_btn(
    key: &'static str,
    label: &str,
    primary: bool,
    disabled: bool,
    k: KiviTokens,
) -> Button {
    Button::themed(key, label)
        .variant(if primary {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        })
        .size(ButtonSize::Compact)
        .text_style(if primary {
            sans_bold(11, k.accent_fg)
        } else {
            sans(11, if disabled { k.muted } else { k.ink })
        })
        .style(ButtonStyle {
            fill: Some(if primary { k.accent } else { k.bg }),
            foreground: Some(if primary { k.accent_fg } else { k.ink }),
            border: Some(if primary { k.accent } else { k.border }),
            border_width: Some(1),
            hover_fill: Some(if primary {
                k.accent.mix(rgb(0xFFFFFF), 24)
            } else {
                k.elevated
            }),
            disabled_fill: Some(k.bg),
            disabled_foreground: Some(k.muted),
            disabled_border: Some(k.border_subtle),
            radius: Some(5),
            padding: Some((9, 4)),
            ..ButtonStyle::default()
        })
        .disabled(disabled)
}

pub fn panel(label: &str, content: Column, fill: Color, padding: u8) -> Card {
    Card::new(label, content).style(CardStyle {
        fill: Some(fill),
        border: Some(fill),
        radius: Some(0),
        padding: Some(padding),
        border_width: Some(1),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

pub fn bordered_card(
    label: &str,
    content: Column,
    fill: Color,
    border: Color,
    padding: u8,
    radius: u8,
) -> Card {
    Card::new(label, content).style(CardStyle {
        fill: Some(fill),
        border: Some(border),
        border_width: Some(1),
        radius: Some(radius),
        padding: Some(padding),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

pub fn badge_chip(key: &'static str, text: &str, fill: Color, fg: Color) -> Card {
    Card::new(
        key,
        Column::nested(key).label(lutara::Label::themed(key, text).text_style(sans_bold(10, fg))),
    )
    .style(CardStyle {
        fill: Some(fill),
        border: Some(fill),
        border_width: Some(1),
        radius: Some(4),
        padding: Some(3),
        elevation: Some(0),
        ..CardStyle::default()
    })
}

pub fn modal_surface(label: &str, content: Column, k: KiviTokens) -> Card {
    Card::new(label, content).style(CardStyle {
        fill: Some(k.surface),
        border: Some(k.surface),
        border_width: Some(1),
        radius: Some(10),
        padding: Some(0),
        elevation: Some(16),
        ..CardStyle::default()
    })
}

pub fn input_surface(k: KiviTokens) -> SurfaceStyle {
    SurfaceStyle::new()
        .fill(k.bg)
        .border(k.border)
        .focus(k.accent)
        .radius(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_tokens_meet_wcag_aa_and_nontext_contrast() {
        for (name, t) in [("dark", KiviTokens::DARK), ("light", KiviTokens::LIGHT)] {
            for (bg_name, bg) in [
                ("bg", t.bg),
                ("surface", t.surface),
                ("elevated", t.elevated),
            ] {
                for (fg_name, fg) in [
                    ("ink", t.ink),
                    ("secondary", t.secondary),
                    ("muted", t.muted),
                ] {
                    let r = fg.contrast_ratio(bg);
                    assert!(
                        r >= 4.5,
                        "{name} {fg_name} on {bg_name} contrast {r:.2} < 4.5"
                    );
                }
            }
            for (pair, fg, bg) in [
                ("accent", t.accent, t.accent_tint),
                ("ok", t.ok, t.ok_tint),
                ("warn", t.warn, t.warn_tint),
                ("danger", t.danger, t.danger_tint),
                ("accent_fg", t.accent_fg, t.accent),
            ] {
                let r = fg.contrast_ratio(bg);
                assert!(r >= 4.5, "{name} {pair} contrast {r:.2} < 4.5");
            }
            let border_r = t.border_strong.contrast_ratio(t.surface);
            assert!(
                border_r >= 3.0,
                "{name} border_strong on surface non-text contrast {border_r:.2} < 3.0"
            );
        }
    }
}
