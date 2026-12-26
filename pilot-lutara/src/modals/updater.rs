use lutara::{
    Align, Button, ButtonSize, ButtonStyle, ButtonVariant, Card, Column, Icon, Justify, Label, Row,
    Separator, Width,
};

use super::chrome::{modal_header_row, ModalWindowCtx};
use crate::app::PilotApp;
use crate::icons;
use crate::theme::{badge_chip, bordered_card, modal_surface, mono, sans, sans_bold, KiviTokens};

pub(super) fn updater_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let lead = Row::new("up_lead")
        .align(Align::Center)
        .spacing(0, 8)
        .icon(Icon::from_source("up_ic", "", icons::download(15)).color(k.accent))
        .width(Width::Fixed(18))
        .label(Label::themed("up_t", "Software Updates").text_style(sans_bold(13, k.ink)))
        .width(Width::Content)
        .card(badge_chip("up_v", "v0.1.16", k.elevated, k.secondary))
        .width(Width::Content);
    let hdr = modal_header_row(ctx, lead, None, k);

    let versions = bordered_card(
        "Versions",
        Column::nested("up_ver_in").row(
            Row::new("up_ver_r")
                .align(Align::Center)
                .spacing(0, 16)
                .column(
                    Column::nested("uv1")
                        .spacing(0, 2)
                        .label(Label::themed("l1", "INSTALLED").text_style(sans_bold(9, k.muted)))
                        .label(Label::themed("v1", "v0.1.16").text_style(mono(15, k.ink))),
                )
                .width(Width::flex(1))
                .column(
                    Column::nested("uv2")
                        .spacing(0, 2)
                        .label(
                            Label::themed("l2", "LATEST RELEASE").text_style(sans_bold(9, k.muted)),
                        )
                        .row(
                            Row::new("uv2r")
                                .align(Align::Center)
                                .spacing(0, 6)
                                .label(
                                    Label::themed("v2", "v0.1.16").text_style(mono(15, k.accent)),
                                )
                                .width(Width::Content)
                                .card(badge_chip("v2c", "Up to date", k.ok_tint, k.ok))
                                .width(Width::Content),
                        ),
                )
                .width(Width::flex(1)),
        ),
        k.bg,
        k.border,
        10,
        6,
    );

    let (status_txt, status_bg, status_fg) = match &app.updater_outcome {
        Some(outcome) => {
            let msg = crate::updater_model::format_outcome(outcome);
            match outcome {
                crate::updater_model::UpdateCheckOutcome::UpToDate {
                    signature_crypto_verified: true,
                    ..
                } => (msg, k.ok_tint, k.ok),
                crate::updater_model::UpdateCheckOutcome::UpToDate { .. } => {
                    (msg, k.warn_tint, k.warn)
                }
                crate::updater_model::UpdateCheckOutcome::UpdateAvailable { .. } => {
                    (msg, k.accent_tint, k.accent)
                }
                _ => (msg, k.danger_tint, k.danger),
            }
        }
        None => (
            "Offline Ed25519 Minisign + SHA-256 verifier ready (v0.1.16; synthetic test key; live updates disabled)."
                .to_owned(),
            k.accent_tint,
            k.accent,
        ),
    };
    let status_banner = bordered_card(
        "Status",
        Column::nested("up_st").row(
            Row::new("up_st_r")
                .align(Align::Center)
                .spacing(0, 8)
                .icon(Icon::from_source("us_i", "", icons::shield_check(14)).color(status_fg))
                .width(Width::Fixed(16))
                .label(Label::themed("us_t", status_txt).text_style(sans(11, status_fg)))
                .width(Width::flex(1)),
        ),
        status_bg,
        status_fg.opacity(95),
        8,
        6,
    );

    let preserve_note = bordered_card(
        "Preservation",
        Column::nested("up_pr").label(
            Label::themed(
                "up_pt",
                "Projects, ROM backups, theme/language settings, and custom Blind V3 rules stay preserved.",
            )
            .text_style(sans(10, k.muted)),
        ),
        k.bg,
        k.border_subtle,
        8,
        6,
    );

    let notes = bordered_card(
        "Release Notes",
        Column::nested("up_rn")
            .spacing(0, 5)
            .label(
                Label::themed("rn_h", "RELEASE NOTES · v0.1.16").text_style(sans_bold(10, k.muted)),
            )
            .label(
                Label::themed(
                    "rn_1",
                    "- Complete 12-window desktop & floating tool architecture",
                )
                .text_style(sans(11, k.secondary)),
            )
            .label(
                Label::themed(
                    "rn_2",
                    "- Multi-ROM tabs, split panes, Map Explorer Simple/Adv modes",
                )
                .text_style(sans(11, k.secondary)),
            )
            .label(
                Label::themed(
                    "rn_3",
                    "- Interactive EN/ID How To Use guide with 8 chapters & Glossary",
                )
                .text_style(sans(11, k.secondary)),
            )
            .label(
                Label::themed(
                    "rn_4",
                    "- SupercarCluster telemetry, 6-tab Workbench, 12-tab Toolkit",
                )
                .text_style(sans(11, k.secondary)),
            )
            .label(
                Label::themed(
                    "rn_5",
                    "- Bundled OFL-1.1 Google Sans and JetBrains Mono fonts",
                )
                .text_style(sans(11, k.secondary)),
            ),
        k.bg,
        k.border,
        10,
        6,
    );

    let footer = Row::new("up_footer_row")
        .align(Align::Center)
        .justify(Justify::Between)
        .spacing(12, 8)
        .label(
            Label::themed("up_gh", "GitHub Releases (live network disabled)")
                .text_style(sans(10, k.muted)),
        )
        .width(Width::Content)
        .row(
            Row::new("up_footer")
                .align(Align::Center)
                .spacing(0, 6)
                .button(
                    Button::themed("up_verify_local", "Verify Local Manifest")
                        .variant(ButtonVariant::Secondary)
                        .size(ButtonSize::Compact)
                        .text_style(sans_bold(11, k.accent))
                        .style(ButtonStyle {
                            fill: Some(k.accent_tint),
                            hover_fill: Some(k.accent_border),
                            border: Some(k.accent_border),
                            border_width: Some(1),
                            radius: Some(5),
                            padding: Some((10, 5)),
                            ..ButtonStyle::default()
                        }),
                )
                .width(Width::Content)
                .button(
                    Button::themed("up_check", "Check Online (Disabled)")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Compact)
                        .text_style(sans(11, k.muted))
                        .style(ButtonStyle {
                            fill: Some(k.elevated),
                            disabled_fill: Some(k.bg),
                            disabled_foreground: Some(k.muted),
                            border: Some(k.border),
                            border_width: Some(1),
                            radius: Some(5),
                            padding: Some((10, 5)),
                            ..ButtonStyle::default()
                        })
                        .disabled(true),
                )
                .width(Width::Content),
        )
        .width(Width::Content);

    modal_surface(
        "Software Updates",
        Column::nested("up_shell")
            .spacing(0, 0)
            .row(hdr)
            .separator(Separator::new("up_d1"))
            .column(
                Column::nested("up_body")
                    .spacing(12, 8)
                    .card(versions)
                    .card(status_banner)
                    .card(preserve_note)
                    .card(notes),
            )
            .separator(Separator::new("up_d2"))
            .row(footer),
        k,
    )
}
