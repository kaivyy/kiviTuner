use std::sync::Arc;

use lutara::{ElementId, GridSemantic, HexSemantic, Rect, RgbaImage, SemanticTreeNode, Theme, Ui};

use crate::fixture::{PilotFixture, PilotMapGridSource, PilotRomHexSource};
use crate::hex_tools::HexTools;
use crate::theme::{self, HeatmapPalette, KiviTokens};
use crate::waveform::Waveform;
use crate::{shell, surface3d::CameraPreset};

pub const WINDOW_WIDTH: u32 = 1280;
pub const WINDOW_HEIGHT: u32 = 800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PilotTab {
    Overview,
    Config,
    Maps,
    Hex,
    Telemetry,
    Safety,
    Waveform,
    MemoryMap,
}

impl PilotTab {
    pub const ALL: [Self; 8] = [
        Self::Overview,
        Self::Config,
        Self::Maps,
        Self::Hex,
        Self::Telemetry,
        Self::Safety,
        Self::Waveform,
        Self::MemoryMap,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Config => "config",
            Self::Maps => "maps",
            Self::Hex => "hex",
            Self::Telemetry => "telemetry",
            Self::Safety => "safety",
            Self::Waveform => "waveform",
            Self::MemoryMap => "memory_map",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Config => "Config & Definitions",
            Self::Maps => "Calibration Maps",
            Self::Hex => "Hex Inspector",
            Self::Telemetry => "Telemetry Replay",
            Self::Safety => "Safety Scope",
            Self::Waveform => "2D Waveform",
            Self::MemoryMap => "ROM Memory Map",
        }
    }

    pub const fn tab_label(self) -> &'static str {
        match self {
            Self::Overview => "ROM Project",
            Self::Config => "Definitions",
            Self::Maps => "Map",
            Self::Hex => "Hex Viewer",
            Self::Telemetry => "Replay",
            Self::Safety => "Safety",
            Self::Waveform => "2D Waveform",
            Self::MemoryMap => "ROM Memory Map",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkspaceMode {
    #[default]
    Table2D,
    Split3D,
    SplitWave,
    FullWaveform,
    Full3D,
    MemoryMap,
}

impl WorkspaceMode {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "standard" => Some(Self::Table2D),
            "split_3d" => Some(Self::Split3D),
            "split_wave" => Some(Self::SplitWave),
            "full_waveform" => Some(Self::FullWaveform),
            "full_3d" => Some(Self::Full3D),
            "memory_map" => Some(Self::MemoryMap),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayMode {
    #[default]
    Eng,
    RawHex,
    RawDec,
    Delta,
    PctDelta,
}

impl DisplayMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Eng => "Eng",
            Self::RawHex => "Hex",
            Self::RawDec => "Dec",
            Self::Delta => "Delta",
            Self::PctDelta => "% Delta",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Eng => Self::RawDec,
            Self::RawDec => Self::RawHex,
            Self::RawHex => Self::Delta,
            Self::Delta => Self::PctDelta,
            Self::PctDelta => Self::Eng,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Document {
    Empty,
    Rom,
    Defined,
}

impl Document {
    pub fn has_rom(self) -> bool {
        self != Self::Empty
    }
    pub fn has_defs(self) -> bool {
        self == Self::Defined
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RightDock {
    #[default]
    None,
    Inspector,
    Scanner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuGroup {
    File,
    Edit,
    Xdf,
    View,
    Reverse,
    Ecu,
    Help,
    Compact,
    OpenRom,
    ExplorerFilters,
}

impl MenuGroup {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "file" => Some(Self::File),
            "edit" => Some(Self::Edit),
            "xdf" => Some(Self::Xdf),
            "view" => Some(Self::View),
            "reverse" => Some(Self::Reverse),
            "ecu" => Some(Self::Ecu),
            "help" => Some(Self::Help),
            "compact" => Some(Self::Compact),
            "open_rom" => Some(Self::OpenRom),
            "filters" => Some(Self::ExplorerFilters),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalKind {
    CommandPalette,
    Toolkit,
    BinDiff,
    Workbench,
    Telemetry,
    Flash,
    Catalogue,
    MapProperties,
    MultiRomCompare,
    Shortcuts,
    HowToUse,
    About,
    SmartOpen,
    ExportChecksum,
    SessionScope,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TelemetryViewMode {
    #[default]
    Arc,
    Track,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TelemetryScenario {
    #[default]
    Dyno,
    Street,
    Idle,
    LowBattery,
}

impl TelemetryScenario {
    pub const ALL: [Self; 4] = [Self::Dyno, Self::Street, Self::Idle, Self::LowBattery];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Dyno => "tel_sc_dyno",
            Self::Street => "tel_sc_street",
            Self::Idle => "tel_sc_idle",
            Self::LowBattery => "tel_sc_lowbatt",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Dyno => "Dyno",
            Self::Street => "Street",
            Self::Idle => "Idle",
            Self::LowBattery => "Fault",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlashSection {
    #[default]
    ReadWrite,
    Diagnostics,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CatalogueTab {
    #[default]
    EcuFamilies,
    Vehicles,
    MemoryChips,
    FlasherCaps,
    RefModules,
}

impl CatalogueTab {
    pub const ALL: [Self; 5] = [
        Self::EcuFamilies,
        Self::Vehicles,
        Self::MemoryChips,
        Self::FlasherCaps,
        Self::RefModules,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::EcuFamilies => "cat_ecu",
            Self::Vehicles => "cat_veh",
            Self::MemoryChips => "cat_chip",
            Self::FlasherCaps => "cat_flash",
            Self::RefModules => "cat_mod",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::EcuFamilies => "ECU Families",
            Self::Vehicles => "Vehicles",
            Self::MemoryChips => "Memory Chips",
            Self::FlasherCaps => "Flasher Capabilities",
            Self::RefModules => "Reference Modules",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GuideMode {
    #[default]
    Guide,
    Glossary,
}

#[derive(Clone, Debug)]
pub struct WorkbenchState {
    pub scan_1d: bool,
    pub scan_8bit: bool,
    pub scan_32bit: bool,
    pub scan_flat: bool,
    pub scan_dynamic: bool,
    pub scan_ran: bool,
    pub def_format: usize,
    pub def_base_offset: String,
    pub sim_cross_rom: bool,
    pub sim_addr: String,
    pub sim_rows: String,
    pub sim_cols: String,
    pub sim_pearson: String,
    pub sim_nrmse: String,
    pub checksum_search: String,
    pub checksum_cov: usize,
    pub edit_op: usize,
    pub edit_delta: String,
    pub solver_raw_lo: String,
    pub solver_eng_lo: String,
    pub solver_raw_hi: String,
    pub solver_eng_hi: String,
    pub solver_result: String,
    pub vin_input: String,
    pub seed_input: String,
}

impl Default for WorkbenchState {
    fn default() -> Self {
        Self {
            scan_1d: true,
            scan_8bit: true,
            scan_32bit: true,
            scan_flat: false,
            scan_dynamic: true,
            scan_ran: true,
            def_format: 0,
            def_base_offset: "0x0".into(),
            sim_cross_rom: false,
            sim_addr: "0x0400".into(),
            sim_rows: "8".into(),
            sim_cols: "12".into(),
            sim_pearson: "0.9".into(),
            sim_nrmse: "0.2".into(),
            checksum_search: String::new(),
            checksum_cov: 0,
            edit_op: 0,
            edit_delta: "1.0".into(),
            solver_raw_lo: "0".into(),
            solver_eng_lo: "0".into(),
            solver_raw_hi: "100".into(),
            solver_eng_hi: "10".into(),
            solver_result: "y = X * 0.1000 + 0.0000".into(),
            vin_input: "1FA6P8CF2H5200001".into(),
            seed_input: "1234".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToolkitState {
    pub air_mass_g: String,
    pub target_lambda: String,
    pub battery_v: String,
    pub rail_dp_kpa: String,
    pub cycle_dt_s: String,
    pub fuel_type: String,
    pub output_line_1: String,
    pub output_line_2: String,
    pub computed: bool,
}

impl Default for ToolkitState {
    fn default() -> Self {
        Self {
            air_mass_g: "0.15".into(),
            target_lambda: "0.88".into(),
            battery_v: "13.8".into(),
            rail_dp_kpa: "300".into(),
            cycle_dt_s: "0.017".into(),
            fuel_type: "E10".into(),
            output_line_1: "Enter values and run the calculation.".into(),
            output_line_2: String::new(),
            computed: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DimFilter {
    #[default]
    All,
    D2,
    D1,
    Scalar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScannerTab {
    #[default]
    BlindV3,
    Heuristics,
    Window16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkbenchTab {
    #[default]
    BlindScan,
    Definitions,
    Similarity,
    Checksums,
    MatrixSolver,
    EcuTools,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlashTab {
    #[default]
    ReadWrite,
    Obd2,
    Uds,
    Moto,
    Terminal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolkitTab {
    #[default]
    FuelPulse,
    AirMass,
    ThrottleFlow,
    Rescale,
    SparkTiming,
    Torque,
    Transients,
    Chemistry,
    Sensor,
    FlashChip,
    HitMap,
    Dtc,
}

impl ToolkitTab {
    pub const ALL: [Self; 12] = [
        Self::FuelPulse,
        Self::AirMass,
        Self::ThrottleFlow,
        Self::Rescale,
        Self::SparkTiming,
        Self::Torque,
        Self::Transients,
        Self::Chemistry,
        Self::Sensor,
        Self::FlashChip,
        Self::HitMap,
        Self::Dtc,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::FuelPulse => "tk_fuel",
            Self::AirMass => "tk_air",
            Self::ThrottleFlow => "tk_flow",
            Self::Rescale => "tk_rescale",
            Self::SparkTiming => "tk_timing",
            Self::Torque => "tk_torque",
            Self::Transients => "tk_transient",
            Self::Chemistry => "tk_chem",
            Self::Sensor => "tk_sensor",
            Self::FlashChip => "tk_chip",
            Self::HitMap => "tk_hitmap",
            Self::Dtc => "tk_dtc",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FuelPulse => "Fuel pulse",
            Self::AirMass => "Air mass",
            Self::ThrottleFlow => "Throttle flow",
            Self::Rescale => "Rescale",
            Self::SparkTiming => "Spark timing",
            Self::Torque => "Torque",
            Self::Transients => "Transients",
            Self::Chemistry => "Chemistry",
            Self::Sensor => "Sensor",
            Self::FlashChip => "Flash chip",
            Self::HitMap => "Hit map",
            Self::Dtc => "DTC",
        }
    }

    pub const fn category(self) -> &'static str {
        match self {
            Self::FuelPulse | Self::AirMass | Self::ThrottleFlow | Self::Rescale => {
                "Fueling & Airflow"
            }
            Self::SparkTiming | Self::Torque | Self::Transients => "Ignition & Torque",
            Self::Chemistry => "Boost & Fuel",
            Self::Sensor | Self::FlashChip => "Diagnostics & Flash",
            Self::HitMap | Self::Dtc => "Calibration & DTC",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }
}

pub struct PilotApp {
    pub active_tab: PilotTab,
    pub workspace_mode: WorkspaceMode,
    pub open_views: Vec<PilotTab>,
    pub pinned_views: Vec<PilotTab>,
    pub split_tab: Option<PilotTab>,
    pub document: Document,
    pub selected_map: usize,
    pub collapsed_categories: u32,
    pub find_map: String,
    pub explorer_advanced: bool,
    pub dim_filter: DimFilter,
    pub category_filter: Option<usize>,
    pub display_mode: DisplayMode,
    pub palette: HeatmapPalette,
    pub matrix_compare: bool,
    pub matrix_detail: bool,
    pub show_slice_chart: bool,
    pub force_scalar_grid: bool,
    pub camera_preset: CameraPreset,
    pub surface_wireframe: bool,
    pub surface_zoom: i8,
    pub memory_filter: Option<&'static str>,
    pub diff_filter: &'static str,
    pub hex_tools: HexTools,
    pub waveform: Waveform,
    pub dark_mode: bool,
    pub bounds: Rect,
    pub explorer_open: bool,
    pub right_dock: RightDock,
    pub open_menu: Option<MenuGroup>,
    pub active_modal: Option<ModalKind>,
    pub palette_query: String,
    pub scanner_tab: ScannerTab,
    pub scanner_sensitivity: u8,
    pub workbench_tab: WorkbenchTab,
    pub workbench: WorkbenchState,
    pub flash_section: FlashSection,
    pub flash_tab: FlashTab,
    pub toolkit_tab: ToolkitTab,
    pub toolkit: ToolkitState,
    pub telemetry_mode: TelemetryViewMode,
    pub telemetry_scenario: TelemetryScenario,
    pub catalogue_tab: CatalogueTab,
    pub catalogue_query: String,
    pub jedec_mfr: String,
    pub jedec_dev: String,
    pub diff_query: String,
    pub shortcuts_query: String,
    pub shortcuts_category: usize,
    pub guide_mode: GuideMode,
    pub guide_query: String,
    pub guide_lang_id: bool,
    pub guide_chapter: u8,
    pub logo_16: RgbaImage,
    pub logo_32: RgbaImage,
    pub grid_state: Option<GridSemantic>,
    pub hex_state: Option<HexSemantic>,
    pub fixture: Arc<PilotFixture>,
    pub grid_source: Arc<PilotMapGridSource>,
    pub hex_source: Arc<PilotRomHexSource>,
    pub plain_hex_source: Arc<PilotRomHexSource>,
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
            active_tab: PilotTab::Maps,
            workspace_mode: WorkspaceMode::Table2D,
            open_views: vec![PilotTab::Waveform, PilotTab::Hex, PilotTab::Maps],
            pinned_views: Vec::new(),
            split_tab: None,
            document: Document::Defined,
            selected_map: 0,
            collapsed_categories: 0,
            find_map: String::new(),
            explorer_advanced: false,
            dim_filter: DimFilter::All,
            category_filter: None,
            display_mode: DisplayMode::Eng,
            palette: HeatmapPalette::Classic,
            matrix_compare: false,
            matrix_detail: false,
            show_slice_chart: false,
            force_scalar_grid: false,
            camera_preset: CameraPreset::Iso,
            surface_wireframe: true,
            surface_zoom: 0,
            memory_filter: None,
            diff_filter: "all",
            hex_tools: HexTools::default(),
            waveform: Waveform::default(),
            dark_mode: true,
            bounds: Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32),
            explorer_open: true,
            right_dock: RightDock::None,
            open_menu: None,
            active_modal: None,
            palette_query: String::new(),
            scanner_tab: ScannerTab::Heuristics,
            scanner_sensitivity: 1,
            workbench_tab: WorkbenchTab::BlindScan,
            workbench: WorkbenchState::default(),
            flash_section: FlashSection::ReadWrite,
            flash_tab: FlashTab::Obd2,
            toolkit_tab: ToolkitTab::FuelPulse,
            toolkit: ToolkitState::default(),
            telemetry_mode: TelemetryViewMode::Arc,
            telemetry_scenario: TelemetryScenario::Dyno,
            catalogue_tab: CatalogueTab::EcuFamilies,
            catalogue_query: String::new(),
            jedec_mfr: "EF".into(),
            jedec_dev: "4018".into(),
            diff_query: String::new(),
            shortcuts_query: String::new(),
            shortcuts_category: 0,
            guide_mode: GuideMode::Guide,
            guide_query: String::new(),
            guide_lang_id: false,
            guide_chapter: 0,
            logo_16: RgbaImage::new(16, 16, include_bytes!("../assets/kivi-mark-16.rgba"))
                .expect("checked-in 16x16 RGBA icon"),
            logo_32: RgbaImage::new(32, 32, include_bytes!("../assets/kivi-mark.rgba"))
                .expect("checked-in 32x32 RGBA icon"),
            grid_state: None,
            hex_state: None,
            plain_hex_source: Arc::new(PilotRomHexSource {
                original: fixture.original.clone(),
                modified_offsets: Default::default(),
            }),
            fixture,
            grid_source,
            hex_source,
        }
    }

    pub fn active_theme(&self) -> Theme {
        theme::theme(self.dark_mode)
    }

    pub fn tokens(&self) -> KiviTokens {
        theme::tokens(self.dark_mode)
    }

    pub fn inspector_open(&self) -> bool {
        self.right_dock == RightDock::Inspector
    }

    pub fn scanner_open(&self) -> bool {
        self.right_dock == RightDock::Scanner
    }

    pub fn set_view(&self, ui: &mut Ui) {
        ui.set_view(shell::view(self));
    }

    pub fn set_measured_view(&self, ui: &mut Ui, text: &mut lutara::TextEngine) {
        ui.set_measured_view(shell::view(self), text);
    }

    pub fn resize(&mut self, bounds: Rect, ui: &mut Ui) {
        if bounds == self.bounds {
            return;
        }
        self.remember_view(ui);
        self.bounds = bounds;
        self.open_menu = None;
        self.set_view(ui);
    }

    pub fn viewport_size(&self) -> (u16, u16) {
        let [l, t, r, b] = self.bounds.edges();
        (
            r.saturating_sub(l).clamp(0, i32::from(u16::MAX)) as u16,
            b.saturating_sub(t).clamp(0, i32::from(u16::MAX)) as u16,
        )
    }

    pub fn definition_matches(&self, index: usize) -> bool {
        let def = &self.fixture.defs[index];
        let cat_ok = self
            .category_filter
            .is_none_or(|c| self.fixture.defs[c].category == def.category);
        let dim_ok = match self.dim_filter {
            DimFilter::All => true,
            DimFilter::D2 => def.rows > 1 && def.cols > 1,
            DimFilter::D1 => (def.rows == 1) ^ (def.cols == 1),
            DimFilter::Scalar => def.rows == 1 && def.cols == 1,
        };
        let q_ok = self.find_map.split_whitespace().all(|term| {
            let t = term.to_ascii_lowercase();
            if let Some(rest) = t.strip_prefix("cat:") {
                def.category.to_ascii_lowercase().contains(rest)
            } else if let Some(rest) = t.strip_prefix("addr:") {
                format!("0x{:04x}", def.address).contains(rest)
            } else if let Some(rest) = t.strip_prefix("kind:") {
                match rest {
                    "2d" => def.rows > 1 && def.cols > 1,
                    "1d" => (def.rows == 1) ^ (def.cols == 1),
                    "1x1" | "scalar" => def.rows == 1 && def.cols == 1,
                    "flag" => def.kind == kivi_defs::MapKind::Flag,
                    _ => true,
                }
            } else if let Some(rest) = t.strip_prefix("unit:") {
                def.scaling.unit.to_ascii_lowercase().contains(rest)
            } else {
                def.name.to_ascii_lowercase().contains(&t)
                    || def.category.to_ascii_lowercase().contains(&t)
                    || def.scaling.unit.to_ascii_lowercase().contains(&t)
                    || format!("0x{:04x}", def.address).contains(&t)
            }
        });
        cat_ok && dim_ok && q_ok
    }

    pub fn unique_categories(&self) -> Vec<(usize, &'static str, usize)> {
        let mut out: Vec<(usize, &'static str, usize)> = Vec::new();
        for (idx, def) in self.fixture.defs.iter().enumerate() {
            let label = match def.category.as_str() {
                "Boost" => "Boost",
                "Fuel" => "Fuel",
                "Ignition" => "Ignition",
                "Torque" => "Torque",
                "Limiters & Flags" => "Limiters & Flags",
                _ => "Other",
            };
            if let Some(entry) = out.iter_mut().find(|e| e.1 == label) {
                entry.2 += 1;
            } else {
                out.push((idx, label, 1));
            }
        }
        out.sort_by_key(|e| e.1);
        out
    }

    pub fn open_view(&mut self, view: PilotTab) {
        self.active_tab = view;
        if !self.open_views.contains(&view) {
            self.open_views.push(view);
        }
        self.workspace_mode = match view {
            PilotTab::Waveform => WorkspaceMode::FullWaveform,
            PilotTab::MemoryMap => WorkspaceMode::MemoryMap,
            PilotTab::Maps => {
                if matches!(
                    self.workspace_mode,
                    WorkspaceMode::FullWaveform | WorkspaceMode::MemoryMap
                ) {
                    WorkspaceMode::Table2D
                } else {
                    self.workspace_mode
                }
            }
            _ => self.workspace_mode,
        };
    }

    pub fn set_mode(&mut self, mode: WorkspaceMode) {
        self.workspace_mode = mode;
        match mode {
            WorkspaceMode::FullWaveform => self.open_view(PilotTab::Waveform),
            WorkspaceMode::MemoryMap => self.open_view(PilotTab::MemoryMap),
            WorkspaceMode::Table2D
            | WorkspaceMode::Split3D
            | WorkspaceMode::SplitWave
            | WorkspaceMode::Full3D => {
                if self.document.has_defs() {
                    self.active_tab = PilotTab::Maps;
                    if !self.open_views.contains(&PilotTab::Maps) {
                        self.open_views.push(PilotTab::Maps);
                    }
                }
            }
        }
    }

    pub fn load_document(&mut self, state: Document) {
        self.document = state;
        self.open_views.clear();
        self.pinned_views.clear();
        self.split_tab = None;
        self.workspace_mode = WorkspaceMode::Table2D;
        match state {
            Document::Defined => {
                self.open_views = vec![PilotTab::Waveform, PilotTab::Hex, PilotTab::Maps];
                self.active_tab = PilotTab::Maps;
            }
            Document::Rom => {
                self.open_views = vec![PilotTab::Waveform, PilotTab::Hex];
                self.active_tab = PilotTab::Waveform;
                self.workspace_mode = WorkspaceMode::FullWaveform;
            }
            Document::Empty => {
                self.active_tab = PilotTab::Overview;
                self.right_dock = RightDock::None;
            }
        }
        self.selected_map = 0;
        self.collapsed_categories = 0;
        self.find_map.clear();
        self.category_filter = None;
        self.dim_filter = DimFilter::All;
        self.force_scalar_grid = false;
        self.grid_state = None;
        self.hex_state = None;
        self.hex_tools = HexTools::default();
        self.waveform = Waveform::default();
    }

    pub fn jump_hex(&mut self, address: usize) {
        self.hex_tools.address = address.min(self.fixture.original.len().saturating_sub(1));
        self.hex_tools.input = format!("{:04X}", self.hex_tools.address);
        self.hex_tools.message = "";
        self.hex_state = None;
        self.open_view(PilotTab::Hex);
    }

    pub fn jump_wave(&mut self, address: usize) {
        let len = self.fixture.original.len();
        let span = self.waveform.range(len).len();
        self.waveform.offset = address.min(len.saturating_sub(span)) & !1;
        self.open_view(PilotTab::Waveform);
    }

    pub fn activate(&mut self, id: ElementId, ui: &mut Ui) -> bool {
        if let Some(change) = ui.take_text_change(id) {
            let field = match (id.scope(), id.key()) {
                ("explorer_query", "query") => &mut self.find_map,
                ("hex_nav", "offset") => &mut self.hex_tools.input,
                ("hex_nav", "pattern") => &mut self.hex_tools.needle,
                ("palette_search", "query") => &mut self.palette_query,
                ("shortcuts_search", "query") => &mut self.shortcuts_query,
                ("diff_search", "query") => &mut self.diff_query,
                ("cat_search", "query") => &mut self.catalogue_query,
                ("cat_jedec", "mfr") => &mut self.jedec_mfr,
                ("cat_jedec", "dev") => &mut self.jedec_dev,
                ("guide_search", "query") => &mut self.guide_query,
                ("tk_inputs", "air_mass") => &mut self.toolkit.air_mass_g,
                ("tk_inputs", "lambda") => &mut self.toolkit.target_lambda,
                ("tk_inputs", "battery") => &mut self.toolkit.battery_v,
                ("tk_inputs", "rail_dp") => &mut self.toolkit.rail_dp_kpa,
                ("tk_inputs", "cycle_dt") => &mut self.toolkit.cycle_dt_s,
                ("tk_inputs", "fuel_type") => &mut self.toolkit.fuel_type,
                ("wb_defs", "base_offset") => &mut self.workbench.def_base_offset,
                ("wb_sim", "addr") => &mut self.workbench.sim_addr,
                ("wb_sim", "rows") => &mut self.workbench.sim_rows,
                ("wb_sim", "cols") => &mut self.workbench.sim_cols,
                ("wb_sim", "pearson") => &mut self.workbench.sim_pearson,
                ("wb_sim", "nrmse") => &mut self.workbench.sim_nrmse,
                ("wb_cs", "search") => &mut self.workbench.checksum_search,
                ("wb_solver", "raw_lo") => &mut self.workbench.solver_raw_lo,
                ("wb_solver", "eng_lo") => &mut self.workbench.solver_eng_lo,
                ("wb_solver", "raw_hi") => &mut self.workbench.solver_raw_hi,
                ("wb_solver", "eng_hi") => &mut self.workbench.solver_eng_hi,
                ("wb_tools", "vin") => &mut self.workbench.vin_input,
                ("wb_tools", "seed") => &mut self.workbench.seed_input,
                _ => return false,
            };
            *field = change.value.chars().take(96).collect();
            self.remember_view(ui);
            self.set_view(ui);
            return true;
        }

        let scope = id.scope();
        let key = id.key();
        self.remember_view(ui);

        let handled = match scope {
            "scrim" => {
                self.open_menu = None;
                self.active_modal = None;
                true
            }
            "menu_triggers" => {
                if let Some(group) = MenuGroup::from_key(key) {
                    self.open_menu = if self.open_menu == Some(group) {
                        None
                    } else {
                        Some(group)
                    };
                    true
                } else {
                    false
                }
            }
            "menu_pills" => {
                self.open_menu = None;
                match key {
                    "checksum" => {
                        self.workbench_tab = WorkbenchTab::Checksums;
                        self.active_modal = Some(ModalKind::Workbench);
                        true
                    }
                    "deltas" => {
                        self.active_modal = Some(ModalKind::BinDiff);
                        true
                    }
                    "session" => {
                        self.active_modal = Some(ModalKind::SessionScope);
                        true
                    }
                    _ => false,
                }
            }
            "rom_strip" => {
                if key == "open_rom" {
                    self.open_menu = if self.open_menu == Some(MenuGroup::OpenRom) {
                        None
                    } else {
                        Some(MenuGroup::OpenRom)
                    };
                    true
                } else {
                    false
                }
            }
            "flyout" | "filter_pop" | "cmd_palette_list" => self.handle_menu_command(key),
            "tab_strip" | "tab_item" => self.handle_tab_action(key, id.item()),
            "tab_actions" => match key {
                "split_toggle" => {
                    if self.split_tab.is_some() {
                        self.split_tab = None;
                    } else if self.document.has_rom() {
                        self.split_tab = Some(if self.active_tab == PilotTab::Hex {
                            PilotTab::Waveform
                        } else {
                            PilotTab::Hex
                        });
                    }
                    true
                }
                "cmd_palette" => {
                    self.palette_query.clear();
                    self.active_modal = Some(ModalKind::CommandPalette);
                    true
                }
                _ => false,
            },
            "activity_rail" | "rail_utilities" | "mobile_nav" => match key {
                "explorer" => {
                    self.explorer_open = !self.explorer_open;
                    true
                }
                "scanner" => {
                    self.right_dock = if self.right_dock == RightDock::Scanner {
                        RightDock::None
                    } else {
                        RightDock::Scanner
                    };
                    true
                }
                "hex" if self.document.has_rom() => {
                    self.open_view(PilotTab::Hex);
                    true
                }
                "waveform" if self.document.has_rom() => {
                    self.open_view(PilotTab::Waveform);
                    true
                }
                "memory_map" if self.document.has_rom() => {
                    self.set_mode(WorkspaceMode::MemoryMap);
                    true
                }
                "inspector" => {
                    self.right_dock = if self.right_dock == RightDock::Inspector {
                        RightDock::None
                    } else {
                        RightDock::Inspector
                    };
                    true
                }
                "workbench" => {
                    self.active_modal = Some(ModalKind::Workbench);
                    true
                }
                "flash" => {
                    self.active_modal = Some(ModalKind::Flash);
                    true
                }
                "diff" => {
                    self.active_modal = Some(ModalKind::BinDiff);
                    true
                }
                "palette" => {
                    self.palette_query.clear();
                    self.active_modal = Some(ModalKind::CommandPalette);
                    true
                }
                "theme" => {
                    self.dark_mode = !self.dark_mode;
                    true
                }
                _ => false,
            },
            "workspace_modes" => {
                if key == "toolkit" {
                    self.active_modal = Some(ModalKind::Toolkit);
                    true
                } else if let Some(mode) = WorkspaceMode::from_key(key) {
                    if self.document.has_rom() {
                        self.set_mode(mode);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            "split_header" if key == "close_split" => {
                self.split_tab = None;
                true
            }
            "empty_actions" => match key {
                "load_sample" => {
                    self.load_document(Document::Defined);
                    true
                }
                "load_rom" => {
                    self.load_document(Document::Rom);
                    true
                }
                "open_wave" if self.document.has_rom() => {
                    self.set_mode(WorkspaceMode::FullWaveform);
                    true
                }
                "smart_open" => {
                    self.active_modal = Some(ModalKind::SmartOpen);
                    true
                }
                _ => false,
            },
            "explorer_controls" | "explorer_dims" | "explorer_query" => match key {
                "clear" => {
                    self.find_map.clear();
                    true
                }
                "filters" => {
                    self.open_menu = if self.open_menu == Some(MenuGroup::ExplorerFilters) {
                        None
                    } else {
                        Some(MenuGroup::ExplorerFilters)
                    };
                    true
                }
                "mode_toggle" => {
                    self.explorer_advanced = !self.explorer_advanced;
                    true
                }
                "toggle_all" => {
                    if self.collapsed_categories == 0 {
                        self.collapsed_categories = u32::MAX;
                    } else {
                        self.collapsed_categories = 0;
                    }
                    true
                }
                "dim_all" => {
                    self.dim_filter = DimFilter::All;
                    true
                }
                "dim_2d" => {
                    self.dim_filter = DimFilter::D2;
                    true
                }
                "dim_1d" => {
                    self.dim_filter = DimFilter::D1;
                    true
                }
                "dim_1x1" => {
                    self.dim_filter = DimFilter::Scalar;
                    true
                }
                _ => false,
            },
            "explorer_group" | "map_entries" => {
                if let Some(idx) = id
                    .item()
                    .and_then(|item| usize::try_from(item.checked_sub(1)?).ok())
                {
                    if key == "cat_toggle" && idx < 32 {
                        self.collapsed_categories ^= 1 << idx;
                        true
                    } else if key == "map" && idx < self.fixture.defs.len() {
                        if self.selected_map != idx {
                            self.selected_map = idx;
                            self.force_scalar_grid = false;
                            self.grid_state = None;
                        }
                        self.set_mode(WorkspaceMode::Table2D);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            "matrix_tools" => match key {
                "display_mode" => {
                    self.display_mode = self.display_mode.next();
                    true
                }
                "palette" => {
                    self.palette = self.palette.next();
                    true
                }
                "compare" => {
                    self.matrix_compare = !self.matrix_compare;
                    true
                }
                "slice" => {
                    self.show_slice_chart = !self.show_slice_chart;
                    true
                }
                "detail" => {
                    self.matrix_detail = !self.matrix_detail;
                    self.grid_state = None;
                    true
                }
                "grid_view" => {
                    self.force_scalar_grid = !self.force_scalar_grid;
                    true
                }
                "properties" => {
                    self.active_modal = Some(ModalKind::MapProperties);
                    true
                }
                "checksum_tool" => {
                    self.workbench_tab = WorkbenchTab::Checksums;
                    self.active_modal = Some(ModalKind::Workbench);
                    true
                }
                _ => false,
            },
            "surface_hud" => match key {
                "iso" => {
                    self.camera_preset = CameraPreset::Iso;
                    true
                }
                "top" => {
                    self.camera_preset = CameraPreset::Top;
                    true
                }
                "front" => {
                    self.camera_preset = CameraPreset::Front;
                    true
                }
                "side" => {
                    self.camera_preset = CameraPreset::Side;
                    true
                }
                "wire" => {
                    self.surface_wireframe = !self.surface_wireframe;
                    true
                }
                "zoom_in" => {
                    self.surface_zoom = (self.surface_zoom + 1).min(4);
                    true
                }
                "zoom_out" => {
                    self.surface_zoom = (self.surface_zoom - 1).max(-2);
                    true
                }
                "reset" => {
                    self.camera_preset = CameraPreset::Iso;
                    self.surface_zoom = 0;
                    true
                }
                _ => false,
            },
            "hex_display" | "hex_nav" => {
                let old_offset = self.hex_tools.address;
                if self.hex_tools.navigate(key, &self.fixture.original) {
                    if matches!(key, "goto" | "search")
                        && (self.hex_tools.address != old_offset
                            || matches!(self.hex_tools.message, "" | "Match"))
                    {
                        self.hex_state = None;
                    }
                    true
                } else {
                    false
                }
            }
            "wave_tools" => self.waveform.change(key, self.fixture.original.len()),
            "memory_filters" | "memory_rows" => {
                if let Some(idx) = id
                    .item()
                    .and_then(|i| usize::try_from(i.checked_sub(1)?).ok())
                {
                    if let Some(seg) = self.fixture.segments.get(idx) {
                        let start = seg.start;
                        if key == "jump_hex" {
                            self.jump_hex(start);
                            return true;
                        } else if key == "jump_wave" {
                            self.jump_wave(start);
                            return true;
                        }
                    }
                }
                match key {
                    "seg_all" => {
                        self.memory_filter = None;
                        true
                    }
                    "seg_cal" => {
                        self.memory_filter = Some("calibration");
                        true
                    }
                    "seg_code" => {
                        self.memory_filter = Some("code");
                        true
                    }
                    "seg_boot" => {
                        self.memory_filter = Some("boot");
                        true
                    }
                    "seg_ent" => {
                        self.memory_filter = Some("entropy");
                        true
                    }
                    "seg_blank" => {
                        self.memory_filter = Some("blank");
                        true
                    }
                    "scan_unmapped" => {
                        self.right_dock = RightDock::Scanner;
                        true
                    }
                    _ => false,
                }
            }
            "inspector_hdr"
            | "inspector_map"
            | "inspector_ver"
            | "inspector_ledger_hdr"
            | "inspector_cluster" => match key {
                "close" => {
                    self.right_dock = RightDock::None;
                    true
                }
                "multi_rom" => {
                    self.active_modal = Some(ModalKind::MultiRomCompare);
                    true
                }
                "map_props" => {
                    self.active_modal = Some(ModalKind::MapProperties);
                    true
                }
                "view_hex" => {
                    let addr = self.fixture.defs[self.selected_map].address;
                    self.jump_hex(addr);
                    true
                }
                "diff_modal" => {
                    self.active_modal = Some(ModalKind::BinDiff);
                    true
                }
                _ => {
                    if let Some(idx) = id
                        .item()
                        .and_then(|i| usize::try_from(i.checked_sub(1)?).ok())
                    {
                        if let Some(cl) = self.fixture.diff_clusters.get(idx) {
                            let s = cl.start;
                            self.jump_hex(s);
                            return true;
                        }
                    }
                    false
                }
            },
            "scanner_hdr" | "scanner_tabs" | "scanner_sens" | "scanner_items" => match key {
                "close" => {
                    self.right_dock = RightDock::None;
                    true
                }
                "tab_blind" => {
                    self.scanner_tab = ScannerTab::BlindV3;
                    true
                }
                "tab_heur" => {
                    self.scanner_tab = ScannerTab::Heuristics;
                    true
                }
                "tab_win" => {
                    self.scanner_tab = ScannerTab::Window16;
                    true
                }
                "sens" => {
                    self.scanner_sensitivity = (self.scanner_sensitivity + 1) % 3;
                    true
                }
                "cand_hex" | "cand_wave" => {
                    if let Some(idx) = id
                        .item()
                        .and_then(|i| usize::try_from(i.checked_sub(1)?).ok())
                    {
                        if let Some(c) = self.fixture.scan_candidates.get(idx) {
                            let addr = c.address;
                            if key == "cand_hex" {
                                self.jump_hex(addr);
                            } else {
                                self.jump_wave(addr);
                            }
                            return true;
                        }
                    }
                    false
                }
                _ => false,
            },
            "modal_chrome" | "modal_footer_close" => {
                if key == "close" {
                    self.active_modal = None;
                    true
                } else {
                    false
                }
            }
            "toolkit_tabs" => {
                if let Some(tab) = ToolkitTab::from_key(key) {
                    self.toolkit_tab = tab;
                    self.toolkit.computed = false;
                    self.toolkit.output_line_1 = "Enter values and run the calculation.".into();
                    self.toolkit.output_line_2.clear();
                    true
                } else {
                    false
                }
            }
            "tk_actions" => {
                if key == "compute" {
                    self.compute_toolkit();
                    true
                } else {
                    false
                }
            }
            "telemetry_controls" | "telemetry_mode" | "hero_right" => match key {
                "mode_arc" => {
                    self.telemetry_mode = TelemetryViewMode::Arc;
                    true
                }
                "mode_track" => {
                    self.telemetry_mode = TelemetryViewMode::Track;
                    true
                }
                "tel_sc_dyno" => {
                    self.telemetry_scenario = TelemetryScenario::Dyno;
                    true
                }
                "tel_sc_street" => {
                    self.telemetry_scenario = TelemetryScenario::Street;
                    true
                }
                "tel_sc_idle" => {
                    self.telemetry_scenario = TelemetryScenario::Idle;
                    true
                }
                "tel_sc_lowbatt" => {
                    self.telemetry_scenario = TelemetryScenario::LowBattery;
                    true
                }
                _ => false,
            },
            "wb_scan_opts" | "wb_scan_run" => match key {
                "chk_1d" => {
                    self.workbench.scan_1d = !self.workbench.scan_1d;
                    true
                }
                "chk_8bit" => {
                    self.workbench.scan_8bit = !self.workbench.scan_8bit;
                    true
                }
                "chk_32bit" => {
                    self.workbench.scan_32bit = !self.workbench.scan_32bit;
                    true
                }
                "chk_flat" => {
                    self.workbench.scan_flat = !self.workbench.scan_flat;
                    true
                }
                "chk_dyn" => {
                    self.workbench.scan_dynamic = !self.workbench.scan_dynamic;
                    true
                }
                "run_scan" => {
                    self.workbench.scan_ran = true;
                    true
                }
                _ => false,
            },
            "wb_defs_fmt" => {
                if let Some(rest) = key.strip_prefix("fmt_") {
                    if let Ok(idx) = rest.parse::<usize>() {
                        self.workbench.def_format = idx.min(8);
                        return true;
                    }
                }
                false
            }
            "wb_sim_mode" => match key {
                "sim_in_rom" => {
                    self.workbench.sim_cross_rom = false;
                    true
                }
                "sim_cross" => {
                    self.workbench.sim_cross_rom = true;
                    true
                }
                _ => false,
            },
            "wb_cs_cov" => match key {
                "cov_0" => {
                    self.workbench.checksum_cov = 0;
                    true
                }
                "cov_1" => {
                    self.workbench.checksum_cov = 1;
                    true
                }
                "cov_2" => {
                    self.workbench.checksum_cov = 2;
                    true
                }
                "cov_3" => {
                    self.workbench.checksum_cov = 3;
                    true
                }
                _ => false,
            },
            "wb_solver" | "wb_solver_act" => {
                if key == "solve" {
                    let r0 = self.workbench.solver_raw_lo.parse::<f64>().unwrap_or(0.0);
                    let e0 = self.workbench.solver_eng_lo.parse::<f64>().unwrap_or(0.0);
                    let r1 = self.workbench.solver_raw_hi.parse::<f64>().unwrap_or(100.0);
                    let e1 = self.workbench.solver_eng_hi.parse::<f64>().unwrap_or(10.0);
                    let dr = if (r1 - r0).abs() < 1e-9 { 1.0 } else { r1 - r0 };
                    let factor = (e1 - e0) / dr;
                    let offset = e0 - factor * r0;
                    self.workbench.solver_result = format!("y = X * {factor:.4} {:+.4}", offset);
                    true
                } else {
                    false
                }
            }
            "cat_tabs" => match key {
                "cat_ecu" => {
                    self.catalogue_tab = CatalogueTab::EcuFamilies;
                    true
                }
                "cat_veh" => {
                    self.catalogue_tab = CatalogueTab::Vehicles;
                    true
                }
                "cat_chip" => {
                    self.catalogue_tab = CatalogueTab::MemoryChips;
                    true
                }
                "cat_flash" => {
                    self.catalogue_tab = CatalogueTab::FlasherCaps;
                    true
                }
                "cat_mod" => {
                    self.catalogue_tab = CatalogueTab::RefModules;
                    true
                }
                _ => false,
            },
            "flash_sections" => match key {
                "sec_rw" => {
                    self.flash_section = FlashSection::ReadWrite;
                    true
                }
                "sec_diag" => {
                    self.flash_section = FlashSection::Diagnostics;
                    true
                }
                _ => false,
            },
            "workbench_tabs" => match key {
                "wb_checksums" => {
                    self.workbench_tab = WorkbenchTab::Checksums;
                    true
                }
                "wb_defs" => {
                    self.workbench_tab = WorkbenchTab::Definitions;
                    true
                }
                "wb_blind" => {
                    self.workbench_tab = WorkbenchTab::BlindScan;
                    true
                }
                "wb_solver" | "wb_solver_act" => {
                    self.workbench_tab = WorkbenchTab::MatrixSolver;
                    true
                }
                "wb_sim" => {
                    self.workbench_tab = WorkbenchTab::Similarity;
                    true
                }
                "wb_ecu" => {
                    self.workbench_tab = WorkbenchTab::EcuTools;
                    true
                }
                _ => false,
            },
            "flash_tabs" => match key {
                "fl_rw" => {
                    self.flash_tab = FlashTab::ReadWrite;
                    true
                }
                "fl_obd" => {
                    self.flash_tab = FlashTab::Obd2;
                    true
                }
                "fl_uds" => {
                    self.flash_tab = FlashTab::Uds;
                    true
                }
                "fl_moto" => {
                    self.flash_tab = FlashTab::Moto;
                    true
                }
                "fl_term" => {
                    self.flash_tab = FlashTab::Terminal;
                    true
                }
                _ => false,
            },
            "diff_filters" | "diff_rows" => {
                if let Some(idx) = id
                    .item()
                    .and_then(|i| usize::try_from(i.checked_sub(1)?).ok())
                {
                    if let Some(cl) = self.fixture.diff_clusters.get(idx) {
                        let start = cl.start;
                        self.active_modal = None;
                        if key == "diff_hex" {
                            self.jump_hex(start);
                        } else {
                            self.jump_wave(start);
                        }
                        return true;
                    }
                }
                match key {
                    "df_all" => {
                        self.diff_filter = "all";
                        true
                    }
                    "df_2d" => {
                        self.diff_filter = "Table 2D";
                        true
                    }
                    "df_1d" => {
                        self.diff_filter = "Axis 1D";
                        true
                    }
                    "df_scalar" => {
                        self.diff_filter = "Scalar";
                        true
                    }
                    _ => false,
                }
            }
            "shortcuts_filters" | "shortcuts_filters_2" => {
                if let Some(rest) = key.strip_prefix("sc_") {
                    if let Ok(idx) = rest.parse::<usize>() {
                        if idx <= 6 {
                            self.shortcuts_category = idx;
                            return true;
                        }
                    }
                }
                false
            }
            "guide_controls" | "guide_side" | "guide_lang" | "guide_nav" => match key {
                "mode_guide" => {
                    self.guide_mode = GuideMode::Guide;
                    true
                }
                "mode_glossary" => {
                    self.guide_mode = GuideMode::Glossary;
                    true
                }
                "lang_en" => {
                    self.guide_lang_id = false;
                    true
                }
                "lang_id" => {
                    self.guide_lang_id = true;
                    true
                }
                "prev_ch" => {
                    self.guide_chapter = self.guide_chapter.saturating_sub(1);
                    true
                }
                "next_ch" => {
                    self.guide_chapter = (self.guide_chapter + 1).min(7);
                    true
                }
                _ => {
                    if let Some(rest) = key.strip_prefix("ch_") {
                        if let Ok(idx) = rest.parse::<u8>() {
                            if idx < 8 {
                                self.guide_chapter = idx;
                                return true;
                            }
                        }
                    }
                    false
                }
            },
            "status_bar" => match key {
                "mode_btn" => {
                    self.active_modal = Some(ModalKind::SessionScope);
                    true
                }
                "theme_btn" => {
                    self.dark_mode = !self.dark_mode;
                    true
                }
                _ => false,
            },
            _ => false,
        };

        if handled {
            self.set_view(ui);
        }
        handled
    }

    fn handle_tab_action(&mut self, key: &str, item: Option<u64>) -> bool {
        if let Some(tab) = PilotTab::from_key(key) {
            if self.document.has_rom()
                || matches!(
                    tab,
                    PilotTab::Overview | PilotTab::Config | PilotTab::Safety
                )
            {
                self.open_view(tab);
                return true;
            }
        }
        match key {
            "close_active" => {
                if !self.pinned_views.contains(&self.active_tab) {
                    self.open_views.retain(|v| *v != self.active_tab);
                    self.active_tab = self
                        .open_views
                        .last()
                        .copied()
                        .unwrap_or(PilotTab::Overview);
                    if self.open_views.is_empty() {
                        self.open_views.push(PilotTab::Overview);
                    }
                    return true;
                }
                false
            }
            "pin_active" => {
                let t = self.active_tab;
                if let Some(pos) = self.pinned_views.iter().position(|v| *v == t) {
                    self.pinned_views.remove(pos);
                } else {
                    self.pinned_views.push(t);
                }
                true
            }
            "close_tab_idx" => {
                if let Some(idx) = item.and_then(|i| usize::try_from(i.checked_sub(1)?).ok()) {
                    if let Some(&tab) = self.open_views.get(idx) {
                        if !self.pinned_views.contains(&tab) {
                            self.open_views.remove(idx);
                            if self.active_tab == tab {
                                self.active_tab = self
                                    .open_views
                                    .last()
                                    .copied()
                                    .unwrap_or(PilotTab::Overview);
                            }
                            if self.open_views.is_empty() {
                                self.open_views.push(PilotTab::Overview);
                            }
                            return true;
                        }
                    }
                }
                false
            }
            _ => false,
        }
    }

    fn handle_menu_command(&mut self, key: &str) -> bool {
        self.open_menu = None;
        if let Some(rest) = key.strip_prefix("cmd_map_") {
            if let Ok(idx) = rest.parse::<usize>() {
                if idx < self.fixture.defs.len() && self.document.has_defs() {
                    self.selected_map = idx;
                    self.force_scalar_grid = false;
                    self.active_modal = None;
                    self.set_mode(WorkspaceMode::Table2D);
                    return true;
                }
            }
        }
        match key {
            "load_defined" => {
                self.active_modal = None;
                self.load_document(Document::Defined);
                true
            }
            "load_rom" => {
                self.active_modal = None;
                self.load_document(Document::Rom);
                true
            }
            "close_rom" => {
                self.active_modal = None;
                self.load_document(Document::Empty);
                true
            }
            "smart_open" => {
                self.active_modal = Some(ModalKind::SmartOpen);
                true
            }
            "export_guard" => {
                self.active_modal = Some(ModalKind::ExportChecksum);
                true
            }
            "view_defs" => {
                self.active_modal = None;
                self.open_view(PilotTab::Config);
                true
            }
            "view_overview" => {
                self.active_modal = None;
                self.open_view(PilotTab::Overview);
                true
            }
            "view_maps" if self.document.has_defs() => {
                self.active_modal = None;
                self.set_mode(WorkspaceMode::Table2D);
                true
            }
            "view_hex" if self.document.has_rom() => {
                self.active_modal = None;
                self.open_view(PilotTab::Hex);
                true
            }
            "view_wave" if self.document.has_rom() => {
                self.active_modal = None;
                self.set_mode(WorkspaceMode::FullWaveform);
                true
            }
            "view_memmap" if self.document.has_rom() => {
                self.active_modal = None;
                self.set_mode(WorkspaceMode::MemoryMap);
                true
            }
            "view_split3d" if self.document.has_defs() => {
                self.active_modal = None;
                self.set_mode(WorkspaceMode::Split3D);
                true
            }
            "view_splitwave" if self.document.has_defs() => {
                self.active_modal = None;
                self.set_mode(WorkspaceMode::SplitWave);
                true
            }
            "view_full3d" if self.document.has_defs() => {
                self.active_modal = None;
                self.set_mode(WorkspaceMode::Full3D);
                true
            }
            "view_replay" if self.document.has_rom() => {
                self.active_modal = None;
                self.open_view(PilotTab::Telemetry);
                true
            }
            "view_safety" => {
                self.active_modal = None;
                self.open_view(PilotTab::Safety);
                true
            }
            "toggle_explorer" => {
                self.explorer_open = !self.explorer_open;
                true
            }
            "toggle_inspector" => {
                self.right_dock = if self.right_dock == RightDock::Inspector {
                    RightDock::None
                } else {
                    RightDock::Inspector
                };
                true
            }
            "toggle_scanner" => {
                self.right_dock = if self.right_dock == RightDock::Scanner {
                    RightDock::None
                } else {
                    RightDock::Scanner
                };
                true
            }
            "toggle_theme" => {
                self.dark_mode = !self.dark_mode;
                self.active_modal = None;
                true
            }
            "pal_classic" => {
                self.palette = HeatmapPalette::Classic;
                true
            }
            "pal_thermal" => {
                self.palette = HeatmapPalette::Thermal;
                true
            }
            "pal_spectrum" => {
                self.palette = HeatmapPalette::Spectrum;
                true
            }
            "pal_mono" => {
                self.palette = HeatmapPalette::Monochrome;
                true
            }
            "open_palette" => {
                self.palette_query.clear();
                self.active_modal = Some(ModalKind::CommandPalette);
                true
            }
            "open_toolkit" => {
                self.active_modal = Some(ModalKind::Toolkit);
                true
            }
            "open_diff" => {
                self.active_modal = Some(ModalKind::BinDiff);
                true
            }
            "open_multi_rom" => {
                self.active_modal = Some(ModalKind::MultiRomCompare);
                true
            }
            "open_workbench" => {
                self.active_modal = Some(ModalKind::Workbench);
                true
            }
            "open_telemetry" => {
                self.active_modal = Some(ModalKind::Telemetry);
                true
            }
            "open_catalogue" => {
                self.active_modal = Some(ModalKind::Catalogue);
                true
            }
            "open_flash" => {
                self.active_modal = Some(ModalKind::Flash);
                true
            }
            "open_map_props" => {
                self.active_modal = Some(ModalKind::MapProperties);
                true
            }
            "open_shortcuts" => {
                self.active_modal = Some(ModalKind::Shortcuts);
                true
            }
            "open_guide" => {
                self.active_modal = Some(ModalKind::HowToUse);
                true
            }
            "open_about" => {
                self.active_modal = Some(ModalKind::About);
                true
            }
            "open_scope" => {
                self.active_modal = Some(ModalKind::SessionScope);
                true
            }
            "cat_all" => {
                self.category_filter = None;
                true
            }
            "dim_all" => {
                self.dim_filter = DimFilter::All;
                true
            }
            "dim_2d" => {
                self.dim_filter = DimFilter::D2;
                true
            }
            "dim_1d" => {
                self.dim_filter = DimFilter::D1;
                true
            }
            "dim_1x1" => {
                self.dim_filter = DimFilter::Scalar;
                true
            }
            _ => {
                if let Some(rest) = key.strip_prefix("cat_") {
                    if let Ok(idx) = rest.parse::<usize>() {
                        if idx < self.fixture.defs.len() {
                            self.category_filter = Some(idx);
                            return true;
                        }
                    }
                }
                false
            }
        }
    }

    pub fn compute_toolkit(&mut self) {
        let air = self.toolkit.air_mass_g.parse::<f64>().unwrap_or(0.15);
        let lam = self
            .toolkit
            .target_lambda
            .parse::<f64>()
            .unwrap_or(0.88)
            .max(0.5);
        let batt = self.toolkit.battery_v.parse::<f64>().unwrap_or(13.8);
        let dp = self
            .toolkit
            .rail_dp_kpa
            .parse::<f64>()
            .unwrap_or(300.0)
            .max(50.0);
        let dt = self
            .toolkit
            .cycle_dt_s
            .parse::<f64>()
            .unwrap_or(0.017)
            .max(0.001);
        let stoich = if self.toolkit.fuel_type.eq_ignore_ascii_case("E85") {
            9.76
        } else {
            14.08
        };
        let afr = stoich * lam;
        let flow_gps = (250.0_f64 / 60.0) * (dp / 300.0).sqrt() * 0.72;
        let fuel_g = air / afr;
        let dead_ms = (1.65 - (batt - 12.0) * 0.14).clamp(0.45, 2.4);
        let pw_ms = (fuel_g / flow_gps) * 1000.0 + dead_ms;
        let duty_pct = (pw_ms / (dt * 1000.0)) * 100.0;
        self.toolkit.computed = true;
        match self.toolkit_tab {
            ToolkitTab::FuelPulse => {
                self.toolkit.output_line_1 = format!(
                    "Pulse width: {pw_ms:.3} ms  |  Fuel mass: {:.4} g  |  Dead time: {dead_ms:.3} ms",
                    fuel_g
                );
                self.toolkit.output_line_2 = format!(
                    "Target AFR: {afr:.2}:1 ({})  |  Injector duty: {duty_pct:.1}%",
                    self.toolkit.fuel_type
                );
            }
            ToolkitTab::AirMass => {
                let rho = (dp / (0.287 * 305.0)).max(0.1);
                let g_cyl = 0.0005 * rho * 0.88 * 1000.0;
                self.toolkit.output_line_1 = format!(
                    "Speed-density air mass: {g_cyl:.4} g/cyl  |  Air density: {rho:.3} kg/m^3"
                );
                self.toolkit.output_line_2 =
                    format!("Assumed 500 cc/cyl, VE 88%, IAT 32 C, MAP {dp:.0} kPa.");
            }
            ToolkitTab::ThrottleFlow => {
                let cfm = (air * 600.0 * 1.4).max(1.0);
                self.toolkit.output_line_1 =
                    format!("Estimated throttle flow: {cfm:.1} CFM  |  Discharge coeff: 0.72");
                self.toolkit.output_line_2 =
                    "Read-only compressible orifice estimate at standard sea-level pressure."
                        .into();
            }
            ToolkitTab::Rescale => {
                let new_req = pw_ms * 0.75;
                self.toolkit.output_line_1 = format!(
                    "Scaled pulse width (440 -> 586 cc/min): {new_req:.3} ms  |  Scale factor: 0.750x"
                );
                self.toolkit.output_line_2 =
                    "Preserve dead-time table separately when swapping injector sizes.".into();
            }
            ToolkitTab::SparkTiming => {
                let mbt = (26.0 - (dp - 100.0).max(0.0) * 0.06).clamp(8.0, 38.0);
                self.toolkit.output_line_1 =
                    format!("Estimated MBT target: {mbt:.1} deg BTDC  |  Knock margin: -2.0 deg");
                self.toolkit.output_line_2 =
                    "Reference calculation only. Always verify on knock-monitored dyno.".into();
            }
            ToolkitTab::Torque => {
                let trq = (air * 1120.0 * (1.0 / lam).min(1.08)).max(10.0);
                let kw = trq * 5800.0 / 9549.0;
                self.toolkit.output_line_1 =
                    format!("Indicated torque: {trq:.1} Nm  |  Power @ 5800 RPM: {kw:.1} kW");
                self.toolkit.output_line_2 =
                    "Assumes 34% brake thermal efficiency and balanced cylinder filling.".into();
            }
            ToolkitTab::Transients => {
                self.toolkit.output_line_1 = format!(
                    "Wall-wetting tau: 0.045 s  |  Tip-in enrichment: +14.2% ({:.3} ms)",
                    fuel_g * 0.142 * 100.0
                );
                self.toolkit.output_line_2 =
                    "X-tau model preview at 88 C coolant temperature.".into();
            }
            ToolkitTab::Chemistry => {
                self.toolkit.output_line_1 = format!(
                    "Stoich AFR ({}): {stoich:.2}:1  |  Lambda {lam:.2} => {afr:.2}:1",
                    self.toolkit.fuel_type
                );
                self.toolkit.output_line_2 = "Equivalent gasoline AFR (lambda * 14.70): "
                    .to_owned()
                    + &format!("{:.2}:1", lam * 14.7);
            }
            ToolkitTab::Sensor => {
                let v = (dp / 250.0 * 4.5 + 0.25).clamp(0.1, 4.9);
                self.toolkit.output_line_1 =
                    format!("2.5-bar MAP voltage @ {dp:.0} kPa: {v:.2} V  |  Slope: 55.6 kPa/V");
                self.toolkit.output_line_2 =
                    "Linear 0.25 V to 4.75 V ratiometric transfer curve.".into();
            }
            ToolkitTab::FlashChip => {
                let size_kib = self.fixture.original.len() / 1024;
                self.toolkit.output_line_1 = format!(
                    "Active ROM size: {size_kib} KiB ({} bytes)  |  256 B blocks: {}",
                    self.fixture.original.len(),
                    self.fixture.original.len() / 256
                );
                self.toolkit.output_line_2 =
                    "CRC32 checked offline. Erase/write sector commands stay locked.".into();
            }
            ToolkitTab::HitMap => {
                self.toolkit.output_line_1 = format!(
                    "Sampled replay hits: {} frames  |  Covered bins: 38 / 96 (39.6%)",
                    self.fixture.telemetry.replay_hits
                );
                self.toolkit.output_line_2 =
                    "Deterministic fixture replay trace across 8x12 fuel breakpoints.".into();
            }
            ToolkitTab::Dtc => {
                self.toolkit.output_line_1 =
                    "Active fixture DTC table scan: 0 latched faults  |  3 masked slots".into();
                self.toolkit.output_line_2 =
                    "Example decode: P0171 (System Too Lean Bank 1) | P0300 (Random Misfire)"
                        .into();
            }
        }
    }

    fn remember_view(&mut self, ui: &Ui) {
        fn grid_in(nodes: Vec<SemanticTreeNode>) -> Option<GridSemantic> {
            nodes
                .into_iter()
                .find_map(|node| node.grid.or_else(|| grid_in(node.children)))
        }

        match self.active_tab {
            PilotTab::Maps => self.grid_state = grid_in(ui.export_hierarchy().roots),
            PilotTab::Hex => self.hex_state = ui.semantics().find_map(|node| node.hex),
            _ => {}
        }
    }
}
