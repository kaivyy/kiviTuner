use lutara::{Align, Card, Column, Image, Justify, Label, Row, Separator, Width};

use super::chrome::{compact_header, floating_modal_frame, modal_kv, tint_btn, ModalWindowCtx};
use crate::app::PilotApp;
use crate::fixture::{short_sha, ROM_LEN};
use crate::theme::{action_btn, bordered_card, modal_surface, mono, sans, sans_bold, KiviTokens};

pub(super) fn about_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let f = &app.fixture;
    let footer = Row::new("ab_footer")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 6)
        .button(tint_btn("ab_upd", "Check for Updates", false, true, k))
        .width(Width::Content);

    modal_surface(
        "About kiviTuner",
        Column::nested("ab_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "About kiviTuner",
                Some(("v0.1.16", k.accent_tint, k.accent)),
                k,
            ))
            .separator(Separator::new("ab_div_t"))
            .column(
                Column::nested("ab_body")
                    .spacing(12, 8)
                    .row(
                        Row::new("ab_brand")
                            .align(Align::Center)
                            .spacing(0, 10)
                            .image(Image::new("ab_logo", "kiviTuner logo", app.logo_32.clone()))
                            .width(Width::Fixed(36))
                            .column(
                                Column::nested("ab_bt")
                                    .spacing(0, 1)
                                    .label(
                                        Label::themed(
                                            "ab_n",
                                            "ECU Binary Calibration & Reverse Engineering Workbench",
                                        )
                                        .text_style(sans_bold(11, k.ink)),
                                    )
                                    .label(
                                        Label::themed(
                                            "ab_s",
                                            "Native Rust edition powered by Lutara 0.1.0-dev.6 (CPU profile)",
                                        )
                                        .text_style(sans(10, k.muted)),
                                    ),
                            )
                            .width(Width::flex(1)),
                    )
                    .card(bordered_card(
                        "Info",
                        Column::nested("ab_i")
                            .spacing(10, 4)
                            .row(modal_kv("ab1", "Version", "v0.1.16".into(), k))
                            .row(modal_kv(
                                "ab2",
                                "Runtime Mode",
                                "Lutara 0.1.0-dev.6 (CPU Read-Only)".into(),
                                k,
                            ))
                            .row(modal_kv(
                                "ab3",
                                "Active ROM",
                                "synthetic-pilot.bin".into(),
                                k,
                            ))
                            .row(modal_kv(
                                "ab4",
                                "ROM Size",
                                format!("{ROM_LEN} bytes"),
                                k,
                            ))
                            .row(modal_kv(
                                "ab5",
                                "Loaded Maps",
                                f.defs.len().to_string(),
                                k,
                            ))
                            .row(modal_kv(
                                "ab6",
                                "Checksum Family",
                                "CRC32 / Mod-256 (Verified)".into(),
                                k,
                            ))
                            .row(modal_kv(
                                "ab7",
                                "SHA-256",
                                short_sha(&f.original_sha256),
                                k,
                            )),
                        k.bg,
                        k.border,
                        10,
                        6,
                    ))
                    .row(
                        Row::new("ab_caps")
                            .spacing(0, 8)
                            .card(bordered_card(
                                "Types",
                                Column::nested("c1")
                                    .align(Align::Center)
                                    .label(
                                        Label::themed("t", "u8/i8/u16/i16/u32/i32/f32")
                                            .text_style(mono(10, k.secondary)),
                                    ),
                                k.bg,
                                k.border,
                                8,
                                6,
                            ))
                            .width(Width::flex(1))
                            .card(bordered_card(
                                "Checksums",
                                Column::nested("c2")
                                    .align(Align::Center)
                                    .label(
                                        Label::themed("t", "Affine & Keihin / OEM Checksums")
                                            .text_style(sans(10, k.secondary)),
                                    ),
                                k.bg,
                                k.border,
                                8,
                                6,
                            ))
                            .width(Width::flex(1)),
                    )
                    .card(bordered_card(
                        "Diagnostics",
                        Column::nested("ab_diag")
                            .spacing(0, 4)
                            .label(
                                Label::themed("dt", "Diagnostics & Crash Logs")
                                    .text_style(sans_bold(10, k.ink)),
                            )
                            .label(
                                Label::themed(
                                    "ds",
                                    "Read-only pilot enforces #![forbid(unsafe_code)] with zero hardware writes.",
                                )
                                .text_style(sans(10, k.muted)),
                            )
                            .button(tint_btn(
                                "exp_diag",
                                "Export Diagnostic Bundle (Disabled)",
                                false,
                                true,
                                k,
                            )),
                        k.bg,
                        k.border,
                        10,
                        6,
                    )),
            )
            .separator(Separator::new("ab_div_b"))
            .row(footer),
        k,
    )
}

pub(super) fn smart_open(_app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    floating_modal_frame(
        ctx,
        "Smart Open (Preview)",
        "Load deterministic offline sample fixtures for qualification",
        Column::nested("so_body")
            .label(
                Label::themed(
                    "so_note",
                    "Real disk file dialogs remain deferred to Phase 6B-1. Choose a deterministic sample fixture below:",
                )
                .text_style(sans(11, k.secondary)),
            )
            .row(
                Row::new("empty_actions")
                    .spacing(0, 8)
                    .button(action_btn(
                        "load_sample",
                        "Sample ROM + Definitions (64 KiB)",
                        true,
                        false,
                        k,
                    ))
                    .width(Width::flex(1))
                    .button(action_btn("load_rom", "ROM Only (No Defs)", false, false, k))
                    .width(Width::Content),
            ),
        Some(("SAMPLE", k.accent_tint, k.accent)),
        k,
    )
}

pub(super) fn export_guard(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let s = &app.session;
    floating_modal_frame(
        ctx,
        "Export Checksum Guard",
        "Pre-export verification summary (writing to disk is disabled in Phase 6B-1)",
        Column::nested("ex_body")
            .card(bordered_card(
                "Verification",
                Column::nested("ex_c")
                    .spacing(8, 5)
                    .row(modal_kv(
                        "ex1",
                        "Stock CRC32",
                        format!("0x{:08X}", s.original_crc32()),
                        k,
                    ))
                    .row(modal_kv(
                        "ex2",
                        "Shadow CRC32",
                        format!("0x{:08X}", s.shadow_crc32()),
                        k,
                    ))
                    .row(modal_kv(
                        "ex3",
                        "Edited Bytes",
                        format!("{} bytes", s.changed_byte_count()),
                        k,
                    ))
                    .row(modal_kv(
                        "ex4",
                        "Disk Write",
                        "BLOCKED (offline Phase 6B-1)".into(),
                        k,
                    )),
                k.bg,
                k.border,
                8,
                6,
            ))
            .row(
                Row::new("ex_btns")
                    .button(action_btn(
                        "ex_confirm",
                        "Export Modified BIN",
                        false,
                        true,
                        k,
                    ))
                    .width(Width::Content),
            ),
        Some(("DISABLED", k.warn_tint, k.warn)),
        k,
    )
}

pub(super) fn session_scope(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let s = &app.session;
    floating_modal_frame(
        ctx,
        "Session Safety Scope",
        "Offline synthetic editing boundaries and immutable stock hashes",
        Column::nested("ss_body").card(bordered_card(
            "Boundaries",
            Column::nested("ss_c")
                .spacing(8, 5)
                .row(modal_kv(
                    "ss1",
                    "Fixture",
                    "Deterministic 64 KiB synthetic ROM".into(),
                    k,
                ))
                .row(modal_kv(
                    "ss2",
                    "Original SHA-256",
                    short_sha(s.original_sha256()),
                    k,
                ))
                .row(modal_kv(
                    "ss3",
                    "Hardware / ECU",
                    "Disconnected (no serial / J2534 / CAN)".into(),
                    k,
                ))
                .row(modal_kv(
                    "ss4",
                    "Access Mode",
                    "Offline editing (Shadow RAM only)".into(),
                    k,
                ))
                .row(modal_kv(
                    "ss5",
                    "Edited Bytes",
                    format!("{} bytes (original immutable)", s.changed_byte_count()),
                    k,
                ))
                .row(modal_kv(
                    "ss6",
                    "Lutara Pin",
                    "lutara =0.1.0-dev.6 (crates.io)".into(),
                    k,
                )),
            k.bg,
            k.border,
            8,
            6,
        )),
        Some(("OFFLINE EDIT", k.accent_tint, k.accent)),
        k,
    )
}

pub(super) fn unsaved_changes(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let changed = app.session.changed_byte_count();
    let undo = app.session.undo_status().undo_count;
    floating_modal_frame(
        ctx,
        "Unsaved Calibration Changes",
        "Confirm before leaving the active offline editing session",
        Column::nested("uc_body")
            .spacing(0, 10)
            .card(bordered_card(
                "Pending edits",
                Column::nested("uc_c")
                    .spacing(8, 5)
                    .label(
                        Label::themed(
                            "uc_msg",
                            format!(
                                "Shadow memory contains {changed} modified byte(s) across {undo} undo step(s). Original stock ROM remains immutable."
                            ),
                        )
                        .text_style(sans(11, k.ink)),
                    )
                    .label(
                        Label::themed(
                            "uc_note",
                            "Production disk save and ECU writes remain disabled in Phase 6B-1.",
                        )
                        .text_style(sans(10, k.muted)),
                    ),
                k.bg,
                k.border,
                8,
                6,
            ))
            .row(
                Row::new("unsaved_actions")
                    .align(Align::Center)
                    .spacing(0, 8)
                    .button(action_btn("stay_editing", "Keep Editing", true, false, k))
                    .width(Width::Content)
                    .button(tint_btn(
                        "revert_continue",
                        "Revert & Continue",
                        false,
                        false,
                        k,
                    ))
                    .width(Width::Content)
                    .button(tint_btn(
                        "discard_continue",
                        "Discard & Continue",
                        false,
                        false,
                        k,
                    ))
                    .width(Width::Content),
            ),
        Some(("UNSAVED", k.warn_tint, k.warn)),
        k,
    )
}
