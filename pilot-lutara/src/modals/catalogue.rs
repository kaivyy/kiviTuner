use lutara::{Align, Card, Column, Label, Row, Separator, TextInput, Width};

use super::chrome::{compact_header, tint_btn, ModalWindowCtx};
use crate::app::{CatalogueTab, PilotApp};
use crate::theme::{
    badge_chip, bordered_card, input_surface, modal_surface, mono_bold, sans, segmented_btn,
    KiviTokens,
};

pub(super) fn catalogue_modal(app: &PilotApp, ctx: ModalWindowCtx, k: KiviTokens) -> Card {
    let mut tabs = Row::new("cat_tabs").spacing(0, 4);
    for t in CatalogueTab::ALL {
        tabs = tabs
            .button(segmented_btn(
                t.key(),
                t.label(),
                app.catalogue_tab == t,
                false,
                k,
            ))
            .width(Width::Content);
    }

    let sample_rows: Vec<(&'static str, &'static str, &'static str)> = match app.catalogue_tab {
        CatalogueTab::EcuFamilies => vec![
            ("Bosch ME17 / MED17", "TriCore TC17xx", "CAN / UDS / BSL"),
            ("Bosch BMS46 / BMSK", "MPC5xx / C167", "K-Line / CAN"),
            ("Keihin SH705x / RH850", "Honda Moto", "K-Line / ISO 14230"),
            ("Denso SH7058 / SH725xx", "Subaru / Suzuki", "CAN / SSM2"),
        ],
        CatalogueTab::Vehicles => vec![
            (
                "Honda CBR600RR / CBR1000RR",
                "Keihin ECU",
                "K-Line read-only ref",
            ),
            (
                "BMW S1000RR / R1250",
                "BMS-K / BMS-X",
                "CAN / UDS reference",
            ),
            ("Subaru WRX / STI", "Denso 32-bit", "SSM2 / CAN reference"),
            ("VW Golf GTI (EA888)", "Bosch MED17.5", "UDS reference"),
        ],
        CatalogueTab::MemoryChips => vec![
            ("EF / 4018", "Winbond W25Q128JV", "16 MiB SPI NOR"),
            ("C2 / 2016", "Macronix MX25L3206E", "4 MiB SPI NOR"),
            ("01 / 0219", "Spansion S25FL256S", "32 MiB SPI NOR"),
            ("20 / BA18", "Micron N25Q128A", "16 MiB SPI NOR"),
        ],
        CatalogueTab::FlasherCaps => vec![
            (
                "J2534 PassThru",
                "Desktop only",
                "Disabled in offline pilot",
            ),
            ("ELM327 / OBDLink", "USB / BT / Wi-Fi", "Diagnostics only"),
            (
                "K-Line ISO 9141/14230",
                "Serial FTDI",
                "Disabled in offline pilot",
            ),
        ],
        CatalogueTab::RefModules => vec![
            (
                "kivi-defs",
                "XDF / A2L / DAMOS / JSON",
                "Wired in Phase 6B-0C",
            ),
            ("kivi-checksum", "CRC32 / Mod-256 / OEM", "Read-only verify"),
            ("kivi-scan", "Blind V3 / Entropy", "Wired in Phase 6B-0C"),
        ],
    };

    let q = app.catalogue_query.trim().to_ascii_lowercase();
    let mut list = Column::nested("cat_list").spacing(0, 5);
    for (idx, (a, b, c)) in sample_rows.into_iter().enumerate() {
        if !q.is_empty()
            && !a.to_ascii_lowercase().contains(&q)
            && !b.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        list = list.card(bordered_card(
            a,
            Column::nested("cat_row_col").keyed(idx as u64 + 1).row(
                Row::new("cat_row")
                    .keyed(idx as u64 + 1)
                    .align(Align::Center)
                    .spacing(0, 10)
                    .label(Label::themed("a", a).text_style(mono_bold(11, k.accent)))
                    .width(Width::Fixed(220))
                    .label(Label::themed("b", b).text_style(sans(11, k.ink)))
                    .width(Width::flex(1))
                    .card(badge_chip("c", c, k.elevated, k.secondary))
                    .width(Width::Content),
            ),
            k.bg,
            k.border_subtle,
            6,
            6,
        ));
    }

    let search_row = if app.catalogue_tab == CatalogueTab::MemoryChips {
        Row::new("cat_jedec")
            .align(Align::Center)
            .spacing(0, 8)
            .label(Label::themed("jm", "JEDEC Mfr:").text_style(sans(10, k.secondary)))
            .width(Width::Content)
            .text_input(
                TextInput::new("mfr", "JEDEC Mfr", &app.jedec_mfr)
                    .placeholder("EF")
                    .hide_label(true)
                    .surface(input_surface(k)),
            )
            .width(Width::Fixed(72))
            .label(Label::themed("jd", "Device:").text_style(sans(10, k.secondary)))
            .width(Width::Content)
            .text_input(
                TextInput::new("dev", "JEDEC Device", &app.jedec_dev)
                    .placeholder("4018")
                    .hide_label(true)
                    .surface(input_surface(k)),
            )
            .width(Width::Fixed(90))
            .button(tint_btn("jedec_lk", "Lookup (Offline)", false, false, k))
            .width(Width::Content)
            .label(
                Label::themed("jsp", &app.parity.jedec_result)
                    .text_style(mono_bold(10, k.accent)),
            )
            .width(Width::flex(1))
    } else {
        Row::new("cat_search")
            .align(Align::Center)
            .spacing(0, 8)
            .text_input(
                TextInput::new("query", "Search catalogue", &app.catalogue_query)
                    .placeholder("At least 2 characters, e.g. BMS46, ME17, Keihin")
                    .hide_label(true)
                    .surface(input_surface(k)),
            )
            .width(Width::flex(1))
            .button(tint_btn("cat_go", "Search", true, false, k))
            .width(Width::Content)
    };

    modal_surface(
        "Reference Super-Catalogue",
        Column::nested("cat_shell")
            .spacing(0, 0)
            .row(compact_header(
                ctx,
                "Reference Super-Catalogue",
                Some(("OFFLINE SAMPLE", k.warn_tint, k.warn)),
                k,
            ))
            .separator(Separator::new("cat_div"))
            .column(
                Column::nested("cat_body")
                    .spacing(12, 8)
                    .label(
                        Label::themed(
                            "cat_note",
                            "Live SQLite/backend catalogue lookup requires the desktop Phase 6B-1 engine; representative offline reference entries shown below.",
                        )
                        .text_style(sans(10, k.warn)),
                    )
                    .row(tabs)
                    .row(search_row)
                    .column(list),
            ),
        k,
    )
}
