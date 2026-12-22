use std::io;
use std::sync::Arc;

use lutara::prelude::*;
use lutara::{DataGrid, HexView, Scene, TabStyle, TextEngine, Theme};

use crate::fixture::{short_sha, PilotFixture, PilotMapGridSource, PilotRomHexSource, ROM_LEN};

pub const WINDOW_WIDTH: u32 = 1200;
pub const WINDOW_HEIGHT: u32 = 760;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PilotTab {
    Overview,
    Config,
    Maps,
    Hex,
    Telemetry,
    Safety,
}

impl PilotTab {
    pub const ALL: [Self; 6] = [
        Self::Overview,
        Self::Config,
        Self::Maps,
        Self::Hex,
        Self::Telemetry,
        Self::Safety,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Config => "config",
            Self::Maps => "maps",
            Self::Hex => "hex",
            Self::Telemetry => "telemetry",
            Self::Safety => "safety",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Config => "Config & Defs",
            Self::Maps => "Calibration Maps",
            Self::Hex => "Hex Inspector",
            Self::Telemetry => "Telemetry Replay",
            Self::Safety => "Safety Scope",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }
}

pub fn carbon_dark_theme() -> Theme {
    Theme {
        colors: Palette {
            background: Color::rgb(14, 17, 22),
            surface: Color::rgb(22, 26, 34),
            surface_elevated: Color::rgb(31, 36, 46),
            foreground: Color::rgb(239, 243, 249),
            primary: Color::rgb(64, 196, 255),
            on_primary: Color::rgb(10, 15, 22),
            secondary: Color::rgb(36, 42, 54),
            accent: Color::rgb(56, 189, 248),
            on_accent: Color::rgb(10, 15, 22),
            muted: Color::rgb(148, 163, 184),
            border: Color::rgb(74, 85, 104),
            border_subtle: Color::rgb(42, 48, 60),
            focus: Color::rgb(96, 212, 255),
            success: Color::rgb(52, 211, 153),
            warning: Color::rgb(251, 191, 36),
            danger: Color::rgb(248, 113, 113),
            on_danger: Color::rgb(255, 255, 255),
        },
        ..Theme::dark().compact()
    }
}

pub fn lab_light_theme() -> Theme {
    Theme {
        colors: Palette {
            background: Color::rgb(244, 246, 250),
            surface: Color::rgb(255, 255, 255),
            surface_elevated: Color::rgb(248, 250, 253),
            foreground: Color::rgb(15, 23, 42),
            primary: Color::rgb(14, 116, 144),
            on_primary: Color::rgb(255, 255, 255),
            secondary: Color::rgb(226, 232, 240),
            accent: Color::rgb(2, 132, 199),
            on_accent: Color::rgb(255, 255, 255),
            muted: Color::rgb(82, 96, 115),
            border: Color::rgb(148, 163, 184),
            border_subtle: Color::rgb(218, 224, 234),
            focus: Color::rgb(14, 116, 144),
            success: Color::rgb(17, 114, 53),
            warning: Color::rgb(161, 72, 8),
            danger: Color::rgb(185, 28, 28),
            on_danger: Color::rgb(255, 255, 255),
        },
        ..Theme::light().compact()
    }
}

pub struct PilotApp {
    pub active_tab: PilotTab,
    pub dark_mode: bool,
    pub fixture: Arc<PilotFixture>,
    pub grid_source: Arc<PilotMapGridSource>,
    pub hex_source: Arc<PilotRomHexSource>,
}

impl PilotApp {
    pub fn new() -> Self {
        let fixture = Arc::new(PilotFixture::load_deterministic());
        let grid_source = Arc::new(PilotMapGridSource {
            original: fixture.original.clone(),
            modified: fixture.modified.clone(),
            entries: fixture.entries.clone(),
        });
        let hex_source = Arc::new(PilotRomHexSource::from_fixture(&fixture));
        Self {
            active_tab: PilotTab::Overview,
            dark_mode: true,
            fixture,
            grid_source,
            hex_source,
        }
    }

    pub fn active_theme(&self) -> Theme {
        if self.dark_mode {
            carbon_dark_theme()
        } else {
            lab_light_theme()
        }
    }

    pub fn set_view(&self, ui: &mut Ui) {
        let bounds = Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32);
        let theme = self.active_theme();
        let next_theme_label = if self.dark_mode {
            "Lab Light"
        } else {
            "Carbon Dark"
        };

        let header = Row::new("toolbar")
            .align(Align::Center)
            .spacing(0, 12)
            .label(
                Label::themed("app_title", "kiviTuner · Lutara Read-Only Pilot")
                    .tone(LabelTone::Subheading),
            )
            .badge(
                Badge::new("safety_badge", "READ-ONLY · NO ECU WRITE")
                    .variant(BadgeVariant::Success),
            )
            .badge(Badge::new("pilot_ver", "Phase 6A/6B").variant(BadgeVariant::Neutral))
            .button(
                Button::themed("theme_toggle", next_theme_label).variant(ButtonVariant::Secondary),
            );

        let nav = PilotTab::ALL
            .into_iter()
            .fold(
                Tabs::new("nav", self.active_tab.key())
                    .label("Pilot views")
                    .tab_style(TabStyle::Segmented),
                |tabs, tab| tabs.tab(tab.key(), tab.title()),
            )
            .view();

        let content = match self.active_tab {
            PilotTab::Overview => self.view_overview(),
            PilotTab::Config => self.view_config(),
            PilotTab::Maps => self.view_maps(),
            PilotTab::Hex => self.view_hex(),
            PilotTab::Telemetry => self.view_telemetry(),
            PilotTab::Safety => self.view_safety(),
        };

        ui.set_view(
            Column::new("root", bounds)
                .theme(theme)
                .spacing(16, 12)
                .row(header)
                .row(nav)
                .column(content),
        );
    }

    pub fn activate(&mut self, id: ElementId, ui: &mut Ui) -> bool {
        if id.scope() == "nav" {
            if let Some(tab) = PilotTab::from_key(id.key()) {
                if self.active_tab != tab {
                    self.active_tab = tab;
                    self.set_view(ui);
                    return true;
                }
            }
        } else if id.scope() == "toolbar" && id.key() == "theme_toggle" {
            self.dark_mode = !self.dark_mode;
            self.set_view(ui);
            return true;
        }
        false
    }

    fn view_overview(&self) -> Column {
        let f = &self.fixture;
        let kpi_top = Row::new("kpi_top")
            .spacing(0, 12)
            .card(
                StatCard::new("rom_size", "ROM Buffer", format!("{} KiB", ROM_LEN / 1024))
                    .trend("Immutable", BadgeVariant::Success)
                    .view(),
            )
            .card(
                StatCard::new(
                    "orig_sha",
                    "Original SHA-256",
                    short_sha(&f.original_sha256),
                )
                .trend("Verified", BadgeVariant::Neutral)
                .view(),
            )
            .card(
                StatCard::new(
                    "orig_crc",
                    "Original CRC32",
                    format!("0x{:08X}", f.original_crc32),
                )
                .trend(
                    format!("Mod256 0x{:02X}", f.original_mod256),
                    BadgeVariant::Neutral,
                )
                .view(),
            );

        let kpi_bottom = Row::new("kpi_bottom")
            .spacing(0, 12)
            .card(
                StatCard::new(
                    "mod_diff",
                    "Shadow Diff Bytes",
                    format!("{} B", f.modified_byte_count),
                )
                .trend(
                    format!(
                        "CRC 0x{:08X} · Mod256 0x{:02X}",
                        f.modified_crc32, f.modified_mod256
                    ),
                    BadgeVariant::Warning,
                )
                .view(),
            )
            .card(
                StatCard::new(
                    "calib_defs",
                    "Calibration Tables",
                    format!("{} defs / {} cells", f.defs.len(), f.entries.len()),
                )
                .trend("Big-Endian U16", BadgeVariant::Accent)
                .view(),
            )
            .card(
                StatCard::new(
                    "replay_hits",
                    "Emulator Replay Hits",
                    format!("{} addrs", f.telemetry.replay_hits),
                )
                .trend(f.telemetry.active_bank_label, BadgeVariant::Success)
                .view(),
            );

        let notes = Column::nested("overview_notes")
            .spacing(12, 8)
            .row(
                KeyValue::new(
                    "domain_crates",
                    "Reused Domain Crates",
                    "kivi-core, kivi-defs, kivi-checksum, kivi-telemetry (untouched)",
                )
                .view(),
            )
            .row(
                KeyValue::new(
                    "mod_sha",
                    "Shadow Mod SHA-256",
                    short_sha(&f.modified_sha256),
                )
                .view(),
            )
            .row(
                KeyValue::new(
                    "render_mode",
                    "Pilot Renderer",
                    "lutara CpuSurface (softbuffer/Win32/X11-compatible path)",
                )
                .view(),
            );

        Column::nested("overview_col")
            .spacing(0, 12)
            .row(kpi_top)
            .row(kpi_bottom)
            .card(Card::new("Pipeline Summary", notes))
    }

    fn view_config(&self) -> Column {
        let env_group = SettingsGroup::new(
            "cfg_runtime",
            "Read-Only Emulation & Calibration Session",
            "Bound strictly to deterministic synthetic fixture buffers; hardware serial/CAN/flash IO disabled.",
        )
        .into_column()
        .row(KeyValue::new("kv_mode", "Execution Boundary", "Read-only offline fixture + LiveEmulator replay").view())
        .row(KeyValue::new("kv_crc", "Checksum Verifier", "kivi_checksum::compute_crc32 + sum_modulo_256").view())
        .row(KeyValue::new("kv_scale", "Scaling Evaluator", "kivi_defs::evaluate_scaling (x * 0.01 / 0.125 / 0.15 / deg)").view())
        .row(KeyValue::new("kv_bank", "Startup Bank", self.fixture.telemetry.active_bank_label).view());

        let mut defs_group = SettingsGroup::new(
            "cfg_defs",
            "Registered Calibration Map Definitions",
            "Loaded directly from kivi_defs::MapDef structs.",
        )
        .into_column();

        for (idx, def) in self.fixture.defs.iter().enumerate() {
            defs_group = defs_group.row(
                KeyValue::new(
                    "kv_def_item",
                    format!("{} ({})", def.name, def.category),
                    format!(
                        "0x{:04X} · {}x{} {:?} · read_only={}",
                        def.address, def.rows, def.cols, def.dtype, def.read_only
                    ),
                )
                .view()
                .keyed(idx as u64),
            );
        }

        Column::nested("config_col")
            .spacing(0, 12)
            .card(Card::new("Runtime & Safety", env_group))
            .card(Card::new("Map Definitions", defs_group))
    }

    fn view_maps(&self) -> Column {
        let grid = DataGrid::new(
            "maps",
            "Calibration Maps (Read-Only)",
            self.grid_source.clone(),
        )
        .height(500)
        .row_height(28)
        .frozen(0, 1);

        Column::nested("maps_col")
            .spacing(0, 10)
            .row(
                Row::new("maps_bar")
                    .spacing(0, 10)
                    .label(Label::themed(
                        "maps_hint",
                        "Pull-based DataGridSource over kivi_core::MemoryMap + kivi_defs::evaluate_scaling (zero per-cell allocations).",
                    ).tone(LabelTone::Muted)),
            )
            .data_grid(grid)
    }

    fn view_hex(&self) -> Column {
        let hex = HexView::new(
            "rom_hex",
            "ROM Hex Inspector (Read-Only 64 KiB Window)",
            self.hex_source.clone(),
        )
        .height(500)
        .row_height(22)
        .bytes_per_row(16)
        .scroll_row(0x40)
        .caret(0x0400)
        .editable(false);

        Column::nested("hex_col")
            .spacing(0, 10)
            .row(
                Row::new("hex_bar")
                    .spacing(0, 10)
                    .badge(Badge::new("hex_ro", "editable=false").variant(BadgeVariant::Success))
                    .label(Label::themed(
                        "hex_hint",
                        "Focused at 0x0400 (Fuel table). Amber/accent marks bytes modified in shadow variant.",
                    ).tone(LabelTone::Muted)),
            )
            .hex_view(hex)
    }

    fn view_telemetry(&self) -> Column {
        let t = &self.fixture.telemetry;
        let line = LineChart::new("emul_trace", "LiveEmulator Deterministic Replay Trace")
            .categories(&t.timestamps)
            .series(ChartSeries::new(
                "Fuel (ms)",
                t.fuel_series.clone(),
                Color::rgb(56, 189, 248),
            ))
            .series(ChartSeries::new(
                "Boost (scaled)",
                t.boost_series.clone(),
                Color::rgb(52, 211, 153),
            ))
            .series(ChartSeries::new(
                "Ignition (deg)",
                t.ign_series.clone(),
                Color::rgb(251, 191, 36),
            ))
            .smooth(true)
            .stroke_width(2.2)
            .unit("u")
            .size(1140, 230)
            .view();

        let heat = HeatmapChart::new(
            "afterglow_map",
            "Cell Afterglow Intensity (Boost Target 6x8 @ 3.3s)",
        )
        .rows(&t.afterglow_rows)
        .cols(&t.afterglow_cols)
        .values(t.afterglow_matrix.clone())
        .color_scale(&[
            Color::rgb(24, 30, 44),
            Color::rgb(14, 116, 144),
            Color::rgb(52, 211, 153),
            Color::rgb(251, 191, 36),
        ])
        .cell_radius(4)
        .cell_gap(3)
        .size(1140, 240)
        .view();

        Column::nested("telemetry_col")
            .spacing(0, 12)
            .custom(line)
            .custom(heat)
    }

    fn view_safety(&self) -> Column {
        let guard_col = SettingsGroup::new(
            "safety_boundaries",
            "Pilot Isolation & Non-Regression Guarantees",
            "Independent validation of Lutara as UI host while kiviTuner's React/Tauri frontend and domain crates stay intact.",
        )
        .into_column()
        .row(KeyValue::new("s1", "Lutara Pin", "git rev ecacdc301494144d58cdb831f71420621d9677ca (dedicated workspace + Cargo.lock)").view())
        .row(KeyValue::new("s2", "Root Lockfile Impact", "kiviTuner root Cargo.toml adds exclude = [\"pilot-lutara\"]; root Cargo.lock untouched").view())
        .row(KeyValue::new("s3", "ECU Hardware I/O", "Strictly blocked — deterministic read-only 64 KiB fixture only").view())
        .row(KeyValue::new("s4", "Tauri / React UI", "Preserved intact on main and migration/lutara branches for incremental parity evaluation").view());

        Column::nested("safety_col")
            .spacing(0, 12)
            .card(Card::new("Migration Boundary Contract", guard_col))
    }
}

pub fn render_scene(
    ui: &Ui,
    text: &mut TextEngine,
    theme: Theme,
    bounds: Rect,
) -> io::Result<Scene> {
    let mut scene = Scene::default();
    scene.rect(bounds, bounds, theme.colors.background);
    let [_, _, right, _] = bounds.edges();
    scene.rect(
        Rect::new(0, 0, right, 56),
        bounds,
        theme.colors.surface_chrome(),
    );
    text.append_ui(&mut scene, ui)?;
    Ok(scene)
}
