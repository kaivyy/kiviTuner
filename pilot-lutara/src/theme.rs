use lutara::{
    Button, ButtonSize, ButtonStyle, ButtonVariant, Card, CardStyle, Color, Column, Palette, Theme,
};

pub const MENU_HEIGHT: u16 = 32;
pub const DOCUMENT_HEIGHT: u16 = 38;
pub const TAB_HEIGHT: u16 = 36;
pub const STATUS_HEIGHT: u16 = 26;
pub const EXPLORER_WIDTH: u16 = 264;
pub const INSPECTOR_WIDTH: u16 = 280;
pub const RAIL_WIDTH: u16 = 44;
pub const CHROME_INSET: u16 = 12;
pub const TAB_INSET: u16 = 8;
pub const WORKSPACE_INSET: u8 = 10;
pub const WORKBENCH_GAP: u16 = 1;

const fn rgb(hex: u32) -> Color {
    Color::rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn theme(dark: bool) -> Theme {
    let (mut theme, colors) = if dark {
        (
            Theme::dark().compact(),
            Palette {
                background: rgb(0x0A0D12),
                surface: rgb(0x11161F),
                surface_elevated: rgb(0x181F2B),
                foreground: rgb(0xF1F5F9),
                primary: rgb(0x38BDF8),
                on_primary: rgb(0x06131F),
                secondary: rgb(0x181F2B),
                accent: rgb(0x38BDF8),
                on_accent: rgb(0x06131F),
                muted: rgb(0x94A3B8),
                border: rgb(0x243044),
                border_subtle: rgb(0x1B2433),
                focus: rgb(0x38BDF8),
                success: rgb(0x4ADE80),
                warning: rgb(0xFBBF24),
                danger: rgb(0xF87171),
                on_danger: rgb(0x0A0D12),
            },
        )
    } else {
        (
            Theme::light().compact(),
            Palette {
                background: rgb(0xF4F6F9),
                surface: rgb(0xFFFFFF),
                surface_elevated: rgb(0xE9EEF5),
                foreground: rgb(0x0F172A),
                primary: rgb(0x0369A1),
                on_primary: rgb(0xFFFFFF),
                secondary: rgb(0xE9EEF5),
                accent: rgb(0x0369A1),
                on_accent: rgb(0xFFFFFF),
                muted: rgb(0x475569),
                border: rgb(0xCBD5E1),
                border_subtle: rgb(0xE2E8F0),
                focus: rgb(0x0369A1),
                success: rgb(0x166534),
                warning: rgb(0x92400E),
                danger: rgb(0xB91C1C),
                on_danger: rgb(0xFFFFFF),
            },
        )
    };
    theme.colors = colors;
    theme.typography.heading = 21;
    theme.typography.subheading = 14;
    theme.typography.body = 12;
    theme.typography.small = 11;
    theme.spacing.gap = 6;
    theme.spacing.section = 12;
    theme.spacing.card_padding = Some(10);
    theme.button_radius = 6;
    theme.card_radius = 6;
    theme.overlay_radius = 8;
    theme
}

pub fn tool(key: &'static str, label: &str) -> Button {
    Button::themed(key, label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Compact)
        .style(ButtonStyle {
            padding: Some((8, 4)),
            ..ButtonStyle::default()
        })
}

pub fn panel(label: &str, content: Column, fill: Color, padding: u8) -> Card {
    Card::new(label, content).style(CardStyle {
        fill: Some(fill),
        radius: Some(0),
        padding: Some(padding),
        border_width: Some(0),
        elevation: Some(0),
        ..CardStyle::default()
    })
}
