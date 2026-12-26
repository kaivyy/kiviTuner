use kivi_core::{
    memory_map::MemoryMap,
    types::{DType, Endian},
};
use lutara::prelude::*;
use lutara::{Custom, HexPane, HexSelection, HexStyle, HexView, Rect};

use crate::app::PilotApp;
use crate::theme::{
    action_btn, badge_chip, bordered_card, input_surface, mono, sans, segmented_btn,
};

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
                    let len = rom.len();
                    let nlen = needle.len();
                    let found = if nlen == 0 || nlen > len {
                        None
                    } else {
                        let start = self.address.saturating_add(1).min(len);
                        search_rom_chunked(rom, &needle, start, len).or_else(|| {
                            search_rom_chunked(rom, &needle, 0, start.saturating_add(nlen).min(len))
                        })
                    };
                    if let Some(address) = found {
                        self.address = address;
                        self.input = format!("{address:04X}");
                        self.message = "Match";
                    } else {
                        self.message = "No matching bytes";
                    }
                } else {
                    self.message = "Use 1-16 hex bytes";
                }
            }
            "k_u8" => self.kind = DType::U8,
            "k_u16" => self.kind = DType::U16,
            "k_u32" => self.kind = DType::U32,
            "k_f32" => self.kind = DType::F32,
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
            "base_hex" => self.decimal = false,
            "base_dec" => self.decimal = true,
            "pitch" => self.pitch = if self.pitch == 16 { 8 } else { 16 },
            "diff" => self.diff = !self.diff,
            _ => return false,
        }
        true
    }

    #[cfg(test)]
    pub fn inspector_line(&self, rom: &MemoryMap, addr: usize) -> String {
        self.inspector_line_for_width(rom, addr, 1000)
    }

    pub fn inspector_line_for_width(&self, rom: &MemoryMap, addr: usize, width: u16) -> String {
        let b0 = if addr < rom.len() {
            rom.read_window_vec(addr, 1).first().copied().unwrap_or(0)
        } else {
            0
        };
        let i8v = b0 as i8;
        let u16v = rom.read_value(addr, DType::U16, self.endian).unwrap_or(0.0) as u16;
        let u32v = rom.read_value(addr, DType::U32, self.endian).unwrap_or(0.0) as u32;
        let f32v = rom
            .read_value(addr, DType::F32, self.endian)
            .unwrap_or(f64::NAN);
        let ch = if (0x20..=0x7E).contains(&b0) {
            b0 as char
        } else {
            '.'
        };
        let end_lbl = if self.endian == Endian::Big {
            "BE"
        } else {
            "LE"
        };
        let f_str = if f32v.is_finite() && f32v.abs() < 1e9 {
            format!("{f32v:.3}")
        } else {
            "NaN".to_owned()
        };
        if width < 780 {
            format!(
                "@ 0x{addr:06X} [{end_lbl}] u8:{b0} i8:{i8v} u16:{u16v} u32:{u32v} f32:{f_str} chr:'{ch}'"
            )
        } else {
            format!(
                "@ 0x{addr:06X}  [{end_lbl}]  u8:{b0}  i8:{i8v}  u16:{u16v}  u32:{u32v}  f32:{f_str}  bin:{b0:08b}  chr:'{ch}'"
            )
        }
    }
}

fn search_rom_chunked(rom: &MemoryMap, needle: &[u8], start: usize, end: usize) -> Option<usize> {
    const CHUNK: usize = 256 * 1024;
    let nlen = needle.len();
    let end = end.min(rom.len());
    if start >= end || end - start < nlen {
        return None;
    }
    let overlap = nlen - 1;
    let mut off = start;
    while off < end {
        let take = (end - off).min(CHUNK);
        let win = rom.read_window_vec(off, take);
        if let Some(pos) = win.windows(nlen).position(|v| v == needle) {
            return Some(off + pos);
        }
        if off + take >= end {
            break;
        }
        off = off + take - overlap;
    }
    None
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
    let k = app.tokens();
    let settings = &app.hex_tools;
    let ascii = width >= if settings.pitch == 16 { 600 } else { 360 };
    let source = if settings.diff {
        app.hex_source.clone()
    } else {
        app.plain_hex_source.clone()
    };
    let hex_style = HexStyle {
        surface: input_surface(k).radius(6),
        header_fill: Some(k.elevated),
        offset_ink: Some(k.muted),
        hex_ink: Some(k.ink),
        zero_ink: Some(k.muted),
        ascii_ink: Some(k.secondary),
        selection_fill: Some(k.accent_tint),
        caret_color: Some(k.accent),
        divider: Some(k.border_subtle),
        compact: true,
    };
    let table_h = height.saturating_sub(248).max(110);
    let mut table = HexView::new("rom_hex", "ROM Hex Inspector", source)
        .height(table_h)
        .row_height(20)
        .bytes_per_row(settings.pitch)
        .scroll_row(settings.address as u64 / u64::from(settings.pitch))
        .caret(settings.address as u64)
        .editable(true)
        .style(hex_style)
        .font_family("JetBrains Mono")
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

    let mut top_row = Row::toolbar("hex_display", "Hex interpretation")
        .align(Align::Center)
        .spacing(0, 4)
        .button(segmented_btn(
            "k_u8",
            "8b",
            settings.kind == DType::U8,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "k_u16",
            "16b",
            settings.kind == DType::U16,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "k_u32",
            "32b",
            settings.kind == DType::U32,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "k_f32",
            "F32",
            settings.kind == DType::F32,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn(
            "base_hex",
            "Hex",
            !settings.decimal,
            false,
            k,
        ))
        .width(Width::Content)
        .button(segmented_btn("base_dec", "Dec", settings.decimal, false, k))
        .width(Width::Content)
        .button(action_btn(
            "endian",
            if settings.endian == Endian::Big {
                "BE"
            } else {
                "LE"
            },
            false,
            false,
            k,
        ))
        .width(Width::Content)
        .button(action_btn(
            "pitch",
            &format!("{} B", settings.pitch),
            false,
            false,
            k,
        ))
        .width(Width::Content)
        .button(action_btn(
            "diff",
            if settings.diff { "Diff" } else { "No Diff" },
            settings.diff,
            false,
            k,
        ))
        .width(Width::Content);

    if width >= 880 {
        top_row = top_row
            .label(Label::themed("hd_sp", ""))
            .width(Width::flex(1))
            .button(action_btn(
                "create_map_ro",
                "Create Map (K)",
                false,
                true,
                k,
            ))
            .width(Width::Content);
    }

    let nav_row = Row::toolbar("hex_nav", "Hex navigation")
        .align(Align::Center)
        .spacing(0, 5)
        .label(Label::themed("off_lbl", "Offset").text_style(sans(11, k.muted)))
        .width(Width::Content)
        .text_input(
            TextInput::new("offset", "Offset", &settings.input)
                .hide_label(true)
                .placeholder("0400")
                .text_style(mono(11, k.ink))
                .surface(input_surface(k)),
        )
        .width(Width::Fixed(96))
        .button(action_btn("goto", "Go", false, false, k))
        .width(Width::Fixed(40))
        .text_input(
            TextInput::new("pattern", "Find bytes", &settings.needle)
                .hide_label(true)
                .placeholder("Search hex bytes (e.g. 04 B0)")
                .text_style(mono(11, k.ink))
                .surface(input_surface(k)),
        )
        .width(Width::flex(1))
        .button(action_btn("search", "Find", true, false, k))
        .width(Width::Fixed(52));

    let undo = app.session.undo_status();
    let word_sz = settings.kind.byte_size();
    let caret_addr = app
        .hex_state
        .map_or(settings.address, |s| s.caret_offset as usize);
    let word_dirty = app.session.is_range_modified(caret_addr, word_sz);
    let mut edit_row = Row::toolbar("hex_edit", "Hex byte and word editor")
        .align(Align::Center)
        .spacing(0, 5)
        .label(
            Label::themed(
                "he_lbl",
                format!(
                    "@0x{caret_addr:04X} {:?} {} {}",
                    settings.kind,
                    if settings.endian == Endian::Big {
                        "BE"
                    } else {
                        "LE"
                    },
                    if settings.decimal { "DEC" } else { "HEX" }
                ),
            )
            .text_style(mono(10, k.accent)),
        )
        .width(Width::Content)
        .text_input(
            TextInput::new("word_value", "Edit hex value", &app.hex_edit_input)
                .hide_label(true)
                .placeholder("FF / dec")
                .text_style(mono(11, k.ink))
                .surface(input_surface(k)),
        )
        .width(Width::Fixed(118))
        .button(action_btn("apply_word", "Apply", true, false, k))
        .width(Width::Content)
        .button(action_btn("cancel_word", "Cancel", false, false, k))
        .width(Width::Content)
        .button(action_btn("revert_byte", "Orig", false, !word_dirty, k))
        .width(Width::Content)
        .button(action_btn(
            "undo",
            &format!("Undo ({})", undo.undo_count),
            false,
            !undo.can_undo,
            k,
        ))
        .width(Width::Content)
        .button(action_btn(
            "redo",
            &format!("Redo ({})", undo.redo_count),
            false,
            !undo.can_redo,
            k,
        ))
        .width(Width::Content);
    if let Some(fb) = &app.hex_feedback {
        let (bg, fg) = if fb.is_error {
            (k.danger_tint, k.danger)
        } else {
            (k.ok_tint, k.ok)
        };
        let short_msg: String = fb.message.chars().take(36).collect();
        edit_row = edit_row
            .card(badge_chip("he_fb", &short_msg, bg, fg))
            .width(Width::Content);
    }
    edit_row = edit_row
        .label(Label::themed("he_sp", ""))
        .width(Width::flex(1));

    let range = app.hex_state.map_or(
        (settings.address as u64, (settings.address + 256) as u64),
        |state| state.visible_range,
    );
    let msg = settings.message;
    let rom_len = app.session.shadow().len();
    let edited_bytes = app.session.changed_byte_count();
    let mut inspector_txt =
        settings.inspector_line_for_width(app.session.shadow(), caret_addr, width);
    if app.session.is_offset_modified(caret_addr) {
        let orig_b = app
            .session
            .original()
            .read_window_vec(caret_addr, 1)
            .first()
            .copied()
            .unwrap_or(0);
        let sep = if width < 780 { " " } else { "  " };
        inspector_txt.push_str(&format!("{sep}[Orig: 0x{orig_b:02X}]"));
    }
    let sel_summary = app.hex_state.and_then(|s| s.selection).map_or_else(
        || "No range selected".into(),
        |(lo, hi)| format!("Sel 0x{lo:04X}-0x{hi:04X} ({} B)", hi - lo + 1),
    );

    let footer = Custom::graphic("hex_inspector_footer", "Hex data inspector", width, 38).paint(
        move |ctx| {
            let [l, t, r, _] = ctx.bounds.edges();
            ctx.scene.rounded_rect(ctx.bounds, ctx.clip, 5, k.surface);
            ctx.scene
                .rounded_border(ctx.bounds, ctx.clip, 5, 1, k.border_subtle);
            ctx.text.append_text(
                ctx.scene,
                &inspector_txt,
                mono(10, k.accent),
                Rect::new(l + 8, t + 4, (r - l - 16).max(1), 14),
                ctx.clip,
            )?;
            let status_line = if msg.is_empty() {
                format!(
                    "Cursor 0x{caret_addr:04X}  |  {sel_summary}  |  {rom_len} B · Offline Editing ({edited_bytes} edited B)"
                )
            } else {
                format!(
                    "{msg}  |  Cursor 0x{caret_addr:04X}  |  {sel_summary}  |  {rom_len} B · Offline Editing ({edited_bytes} edited B)"
                )
            };
            ctx.text.append_text(
                ctx.scene,
                &status_line,
                sans(10, k.muted),
                Rect::new(l + 8, t + 20, (r - l - 16).max(1), 14),
                ctx.clip,
            )?;
            Ok(())
        },
    );

    Column::nested("hex_table")
        .spacing(0, 5)
        .card(bordered_card(
            "Hex toolbar",
            Column::nested("hex_tb_col")
                .spacing(2, 5)
                .row(nav_row)
                .row(top_row)
                .row(edit_row),
            k.surface,
            k.border_subtle,
            6,
            6,
        ))
        .custom(crate::waveform::rom_layout_card(
            app.fixture.clone(),
            range.0 as usize,
            range.1 as usize,
            app.document.has_defs(),
            false,
            width,
            app.dark_mode,
        ))
        .hex_view(table)
        .custom(footer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offset_and_search_are_bounded_and_interpret_backend_values() {
        let rom = crate::fixture::PilotFixture::load_deterministic().original;
        let mut tools = HexTools::default();
        assert!(tools.inspector_line(&rom, 0x0400).contains("u16:1200"));
        tools.navigate("endian", &rom);
        assert!(tools.inspector_line(&rom, 0x0400).contains("[LE]"));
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
