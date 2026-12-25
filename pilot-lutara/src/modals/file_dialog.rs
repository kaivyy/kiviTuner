//! Native Smart Open / File Browser (with `FileUpload::native_drop`) and safe Offline Save As modals.

use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, Column, FileUpload, Label,
    ProgressBar, Row, TextAlign, TextInput, Width,
};

use super::chrome::{floating_modal_frame, modal_kv, tint_btn, ModalWindowCtx};
use crate::app::{Document, PilotApp};
use crate::theme::{
    action_btn, badge_chip, bordered_card, input_surface, mono, sans, sans_bold, KiviTokens,
};

const MAX_BROWSER_VISIBLE: usize = 4;

fn truncate_left(s: &str, max_chars: usize) -> String {
    let total = s.chars().count();
    if total <= max_chars {
        return s.to_owned();
    }
    let keep = max_chars.saturating_sub(3);
    let tail: String = s.chars().skip(total.saturating_sub(keep)).collect();
    format!("...{tail}")
}

/// Renders the interactive offline file open / XDF import modal.
pub(super) fn smart_open_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let mut body = Column::nested("so_body").spacing(0, 7);

    // 1. Native dropzone (uses published Lutara 0.1.0-dev.7 FileUpload::native_drop with hover highlight)
    body = body.column(
        FileUpload::new(
            "drop_file",
            "Drop .bin, .hex, .s37, .xdf, .xml, .ini, .csv, .a2l, .kp, .ols, .kiviproj, or .vbf",
        )
        .hint("Accepted: BIN, HEX/SREC, XDF/XML/INI/CSV/JSON, A2L/KP/DAMOS/OLS, KIVIPROJ, VBF/FRF/SGO/ODX (RO)")
        .browse_label("Drop or Select")
        .native_drop(true)
        .view(),
    );

    // 2. Path input + Open + Parent Dir button
    let mut path_row = Row::new("file_open_bar")
        .align(Align::Center)
        .spacing(0, 5)
        .text_input(
            TextInput::new("file_path", "File path", &app.file_path_input)
                .hide_label(true)
                .placeholder("/path/to/rom.bin or definition.xdf")
                .text_style(mono(10, k.ink))
                .surface(input_surface(k)),
        )
        .width(Width::flex(1))
        .button(action_btn("open_path", "Open", true, false, k))
        .width(Width::Content)
        .button(action_btn("dir_up", "Up", false, false, k))
        .width(Width::Content);
    if app.file_loader.is_loading() {
        path_row = path_row
            .button(tint_btn("cancel_load", "Cancel", false, false, k))
            .width(Width::Content);
    }
    body = body.row(path_row);

    // 3. Active loading progress bar (shown only during background load)
    if app.file_loader.is_loading() {
        let (done, total, label) = app.file_loader.progress();
        let pct = done
            .saturating_mul(100)
            .checked_div(total)
            .map_or(0, |v| v.min(100) as u8);
        let status = format!(
            "Loading {} ({} / {} KiB)",
            label.unwrap_or("file"),
            done / 1024,
            total.max(1024) / 1024
        );
        body = body.card(bordered_card(
            "Progress",
            Column::nested("so_prog_col")
                .spacing(4, 3)
                .progress_bar(ProgressBar::new("so_prog", status, i32::from(pct))),
            k.bg,
            k.border,
            6,
            4,
        ));
    }

    // 4. Full-width status / error feedback banner
    if let Some(fb) = &app.file_feedback {
        let (bg, fg) = if fb.is_error {
            (k.danger_tint, k.danger)
        } else {
            (k.ok_tint, k.ok)
        };
        let msg: String = fb.message.chars().take(110).collect();
        body = body.card(badge_chip("so_fb", &msg, bg, fg));
    }

    // 5. Built-in directory browser (bounded visible rows)
    let dir_label = format!("DIR: {}", app.file_browser_dir.display());
    let mut list_col = Column::nested("file_browser_list").spacing(2, 2).label(
        Label::themed("so_dir", dir_label.chars().take(72).collect::<String>())
            .text_style(mono(10, k.muted)),
    );
    if app.file_browser_entries.is_empty() {
        list_col = list_col.label(
            Label::themed("so_empty_dir", "No matching entries in this directory.")
                .text_style(sans(10, k.muted)),
        );
    } else {
        for (idx, ent) in app
            .file_browser_entries
            .iter()
            .take(MAX_BROWSER_VISIBLE)
            .enumerate()
        {
            let tag = if ent.is_dir {
                "DIR".to_owned()
            } else {
                format!("{} {}K", ent.kind.label(), ent.size_bytes.div_ceil(1024))
            };
            let fg = if ent.is_dir {
                k.accent
            } else if ent.kind.is_supported() {
                k.ink
            } else {
                k.muted
            };
            list_col = list_col.row(
                Row::new("file_browser_row")
                    .keyed(idx as u64 + 1)
                    .align(Align::Center)
                    .spacing(0, 6)
                    .button(
                        Button::themed("pick_entry", ent.name.clone())
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Compact)
                            .align(TextAlign::Start)
                            .text_style(sans(10, fg))
                            .style(ButtonStyle {
                                fill: Some(k.bg),
                                foreground: Some(fg),
                                hover_fill: Some(k.elevated),
                                hover_foreground: Some(k.ink),
                                border_width: Some(0),
                                radius: Some(4),
                                padding: Some((4, 2)),
                                ..ButtonStyle::default()
                            }),
                    )
                    .width(Width::flex(1))
                    .label(Label::themed("ent_tag", tag).text_style(mono(9, k.muted)))
                    .width(Width::Content),
            );
        }
    }
    body = body.card(bordered_card("Browse", list_col, k.bg, k.border, 6, 5));

    // 6. Recent files row (if any)
    if !app.recent_files.is_empty() {
        let mut rec_row = Row::new("recent_files_row")
            .align(Align::Center)
            .spacing(0, 4)
            .label(Label::themed("rec_lbl", "Recent:").text_style(sans_bold(10, k.muted)))
            .width(Width::Content);
        for (idx, p) in app.recent_files.iter().take(3).enumerate() {
            let exists = p.is_file();
            let base = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.display().to_string());
            let short = if exists {
                base
            } else {
                format!("{base} (missing)")
            };
            rec_row = rec_row
                .row(
                    Row::new("recent_item")
                        .keyed(idx as u64 + 1)
                        .button(action_btn("open_recent", &short, false, !exists, k))
                        .width(Width::Content),
                )
                .width(Width::Content);
        }
        if app.recent_files.iter().any(|p| !p.is_file()) {
            rec_row = rec_row
                .row(
                    Row::new("recent_row_ctrl")
                        .button(action_btn("prune_recents", "Prune", false, false, k))
                        .width(Width::Content),
                )
                .width(Width::Content);
        }
        rec_row = rec_row
            .label(Label::themed("rec_sp", ""))
            .width(Width::flex(1));
        body = body.row(rec_row);
    }

    // 7. Clearly labeled synthetic fixture / large-dataset benchmark presets
    body = body.row(
        Row::new("empty_actions")
            .align(Align::Center)
            .spacing(0, 5)
            .label(Label::themed("syn_lbl", "SYNTHETIC:").text_style(sans_bold(9, k.muted)))
            .width(Width::Content)
            .button(action_btn("load_sample", "64 KiB + Defs", true, false, k))
            .width(Width::Content)
            .button(action_btn("load_rom", "ROM Only", false, false, k))
            .width(Width::Content)
            .button(action_btn("synth_1m", "1 MiB (512)", false, false, k))
            .width(Width::Content)
            .button(action_btn("synth_4m", "4 MiB (1k)", false, false, k))
            .width(Width::Content)
            .button(action_btn("synth_16m", "16 MiB (2k)", false, false, k))
            .width(Width::Content)
            .label(Label::themed("syn_sp", ""))
            .width(Width::flex(1)),
    );

    let active_badge = if app.document == Document::Empty {
        Some(("OPEN", k.accent_tint, k.accent))
    } else {
        Some(("OFFLINE", k.ok_tint, k.ok))
    };
    floating_modal_frame(
        ctx,
        "Smart Open & Import (Offline)",
        "Open ROMs, XDF/A2L/KP/DAMOS/OLS defs, .kiviproj bundles, or inspect containers",
        body,
        active_badge,
        k,
    )
}

/// Renders the safe Offline Save As dialog with source-overwrite protection and CRC comparison.
pub(super) fn save_as_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let s = &app.session;
    let src_display = s
        .source_path
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| format!("{} (in-memory synthetic)", s.name));
    let crc_text = if s.checksums_dirty() {
        "Pending verification (click Verify)".to_owned()
    } else {
        format!("0x{:08X}", s.shadow_crc32())
    };
    let mut body = Column::nested("sa_body").spacing(0, 8);

    body = body.card(bordered_card(
        "Verification",
        Column::nested("sa_kv")
            .spacing(8, 4)
            .row(modal_kv(
                "sa_src",
                "Immutable Source",
                truncate_left(&src_display, 46),
                k,
            ))
            .row(modal_kv(
                "sa_sz",
                "Image Size",
                format!("{} KiB ({} B)", s.shadow().len() / 1024, s.shadow().len()),
                k,
            ))
            .row(modal_kv(
                "sa_c1",
                "Stock CRC32",
                format!("0x{:08X}", s.original_crc32()),
                k,
            ))
            .row(modal_kv("sa_c2", "Shadow CRC32", crc_text, k))
            .row(modal_kv(
                "sa_chg",
                "Edited Bytes",
                format!("{} B (ECU writes disabled)", s.changed_byte_count()),
                k,
            )),
        k.bg,
        k.border,
        8,
        6,
    ));

    body = body.row(
        Row::new("save_as_bar")
            .align(Align::Center)
            .spacing(0, 6)
            .label(Label::themed("sa_dl", "Destination:").text_style(sans_bold(10, k.secondary)))
            .width(Width::Content)
            .text_input(
                TextInput::new("save_path", "Destination path", &app.save_path_input)
                    .hide_label(true)
                    .placeholder("modified-offline.bin / .hex / .s37")
                    .text_style(mono(10, k.ink))
                    .surface(input_surface(k)),
            )
            .width(Width::flex(1)),
    );

    let ow_label = if app.save_overwrite {
        "[x] Overwrite existing target (never source)"
    } else {
        "[ ] Overwrite existing target (never source)"
    };
    body = body.row(
        Row::new("save_as_actions")
            .align(Align::Center)
            .spacing(0, 6)
            .button(action_btn(
                "toggle_overwrite",
                ow_label,
                app.save_overwrite,
                false,
                k,
            ))
            .width(Width::Content)
            .button(action_btn("verify_crc", "Verify", false, false, k))
            .width(Width::Content)
            .button(action_btn(
                "repair_shadow",
                if app.domain.checksum_repair_armed.is_some() {
                    "Confirm Repair"
                } else {
                    "Repair Shadow"
                },
                app.domain.checksum_repair_armed.is_some(),
                false,
                k,
            ))
            .width(Width::Content)
            .button(action_btn(
                "save_kiviproj",
                "Save .kiviproj",
                false,
                false,
                k,
            ))
            .width(Width::Content)
            .label(Label::themed("sa_sp", ""))
            .width(Width::flex(1))
            .button(action_btn(
                "save_offline",
                "Save Offline Copy",
                true,
                false,
                k,
            ))
            .width(Width::Content),
    );

    if let Some(fb) = &app.file_feedback {
        let (bg, fg) = if fb.is_error {
            (k.danger_tint, k.danger)
        } else {
            (k.ok_tint, k.ok)
        };
        let msg: String = fb.message.chars().take(110).collect();
        body = body.card(badge_chip("sa_fb", &msg, bg, fg));
    }

    floating_modal_frame(
        ctx,
        "Offline Save As",
        "Isolated offline copy (source ROM is never overwritten)",
        body,
        Some(("OFFLINE", k.accent_tint, k.accent)),
        k,
    )
}
