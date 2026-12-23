use kivi_core::{
    memory_map::MemoryMap,
    types::{DType, Endian},
};
use lutara::prelude::*;
use lutara::{Custom, HexPane, HexSelection, HexStyle, HexView};

use crate::app::PilotApp;
use crate::theme::tool;

#[derive(Debug)]
pub struct HexTools {
    pub input: String,
    pub needle: String,
    pub address: usize,
    pub pitch: u8,
    pub kind: DType,
    pub endian: Endian,
    pub decimal: bool,
    pub diff: bool,
    pub message: &'static str,
}

impl Default for HexTools {
    fn default() -> Self {
        Self {
            input: "0400".into(),
            needle: String::new(),
            address: 0x400,
            pitch: 16,
            kind: DType::U8,
            endian: Endian::Big,
            decimal: false,
            diff: true,
            message: "",
        }
    }
}

impl HexTools {
    pub fn navigate(&mut self, key: &str, rom: &MemoryMap) -> bool {
        match key {
            "goto" => {
                let input = self.input.trim();
                if let Some(address) = parse_offset(input).filter(|n| *n < rom.len()) {
                    self.address = address;
                    self.message = "";
                } else {
                    self.message = "Offset outside ROM";
                }
            }
            "search" => {
                if let Some(needle) = parse_pattern(&self.needle) {
                    let bytes = rom.as_slice();
                    let after = self.address.saturating_add(1).min(bytes.len());
                    let found = bytes[after..]
                        .windows(needle.len())
                        .position(|v| v == needle)
                        .map(|n| n + after)
                        .or_else(|| bytes.windows(needle.len()).position(|v| v == needle));
                    if let Some(address) = found {
                        self.address = address;
                        self.input = format!("{address:04X}");
                        self.message = "Match";
                    } else {
                        self.message = "No matching bytes";
                    }
                } else {
                    self.message = "Use 1–16 two-digit hex bytes";
                }
            }
            "kind" => {
                self.kind = match self.kind {
                    DType::U8 => DType::U16,
                    DType::U16 => DType::U32,
                    DType::U32 => DType::F32,
                    _ => DType::U8,
                }
            }
            "endian" => {
                self.endian = if self.endian == Endian::Big {
                    Endian::Little
                } else {
                    Endian::Big
                }
            }
            "base" => self.decimal = !self.decimal,
            "pitch" => self.pitch = if self.pitch == 16 { 8 } else { 16 },
            "diff" => self.diff = !self.diff,
            _ => return false,
        }
        true
    }

    pub fn interpreted(&self, rom: &MemoryMap) -> String {
        let value = rom.read_value(self.address, self.kind, self.endian);
        match value {
            Ok(value) if self.kind == DType::F32 => format!("{value:.6}"),
            Ok(value) if self.decimal => format!("{value:.0}"),
            Ok(value) => format!(
                "0x{:0width$X}",
                value as u32,
                width = self.kind.byte_size() * 2
            ),
            Err(_) => "Outside ROM".to_owned(),
        }
    }
}

fn parse_offset(value: &str) -> Option<usize> {
    usize::from_str_radix(value.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

fn parse_pattern(value: &str) -> Option<Vec<u8>> {
    let compact: Vec<_> = value
        .bytes()
        .filter(|v| !v.is_ascii_whitespace())
        .take(33)
        .collect();
    if compact.is_empty() || compact.len() > 32 || !compact.len().is_multiple_of(2) {
        return None;
    }
    compact
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

pub fn view(app: &PilotApp, width: u16, height: u16) -> Column {
    let settings = &app.hex_tools;
    let ascii = width >= if settings.pitch == 16 { 620 } else { 360 };
    let source = if settings.diff {
        app.hex_source.clone()
    } else {
        app.plain_hex_source.clone()
    };
    let mut table = HexView::new("rom_hex", "ROM Hex Inspector", source)
        .height(height.saturating_sub(171))
        .row_height(20)
        .bytes_per_row(settings.pitch)
        .scroll_row(settings.address as u64 / u64::from(settings.pitch))
        .caret(settings.address as u64)
        .editable(false)
        .style(HexStyle::new().compact())
        .show_ascii(ascii);
    if let Some(state) = app.hex_state {
        table = table
            .scroll_row(state.visible_range.0 / u64::from(settings.pitch))
            .caret(state.caret_offset)
            .pane(if ascii { state.pane } else { HexPane::Hex });
        if let Some((lo, hi)) = state.selection {
            table = table.selection(if state.caret_offset == lo {
                HexSelection::range(hi, lo)
            } else {
                HexSelection::range(lo, hi)
            });
        }
    }
    let mut display = Row::toolbar("hex_display", "Hex interpretation").spacing(0, 3);
    for (key, label) in [
        ("kind", format!("{:?}", settings.kind)),
        (
            "endian",
            if settings.endian == Endian::Big {
                "BE".into()
            } else {
                "LE".into()
            },
        ),
        (
            "base",
            if settings.decimal {
                "Dec".into()
            } else {
                "Hex".into()
            },
        ),
        ("pitch", format!("{} B/row", settings.pitch)),
        (
            "diff",
            if settings.diff {
                "Diff on".into()
            } else {
                "Diff off".into()
            },
        ),
    ] {
        display = display.button(tool(key, &label)).width(Width::Content);
    }
    let navigation = Row::toolbar("hex_nav", "Hex navigation")
        .spacing(1, 4)
        .text_input(TextInput::new("offset", "Offset", &settings.input).placeholder("0400"))
        .width(Width::Fixed(108))
        .button(tool("goto", "Go"))
        .width(Width::Fixed(40))
        .text_input(TextInput::new("pattern", "Find bytes", &settings.needle).placeholder("04 B0"))
        .width(Width::flex(1))
        .button(tool("search", "Find"))
        .width(Width::Fixed(50));
    let range = app.hex_state.map_or(
        (settings.address as u64, (settings.address + 256) as u64),
        |state| state.visible_range,
    );
    Column::nested("hex_table")
        .spacing(2, 4)
        .row(navigation)
        .row(display)
        .custom(crate::waveform::rom_strip(
            app.fixture.clone(),
            range.0 as usize,
            range.1 as usize,
            app.document.has_defs(),
        ))
        .label(
            Label::themed(
                "inspection",
                format!(
                    "@ {:04X}   ·   {}   ·   {} bytes   {}",
                    settings.address,
                    settings.interpreted(&app.fixture.original),
                    app.fixture.original.len(),
                    settings.message
                ),
            )
            .tone(LabelTone::Caption),
        )
        .hex_view(table)
        .custom(Custom::graphic(
            "cursor_info",
            "Live hex cursor and selection",
            160,
            17,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offset_and_search_are_bounded_and_interpret_backend_values() {
        let rom = crate::fixture::PilotFixture::load_deterministic().original;
        let mut tools = HexTools::default();
        assert_eq!(tools.interpreted(&rom), "0x04");
        tools.navigate("kind", &rom);
        assert_eq!(tools.interpreted(&rom), "0x04B0");
        tools.navigate("endian", &rom);
        assert_eq!(tools.interpreted(&rom), "0xB004");
        tools.input = "FFFFF".into();
        assert!(tools.navigate("goto", &rom));
        assert_eq!(tools.address, 0x400);
        assert!(parse_pattern("0x").is_none());
        assert!(parse_pattern(&"AA".repeat(17)).is_none());
        tools.needle = "04 B0 04 CC".into();
        tools.navigate("search", &rom);
        assert_eq!(tools.address, 0x400);
    }
}
