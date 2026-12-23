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
    Checksums,
    Definitions,
    BlindScan,
    MatrixSolver,
    Similarity,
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
}

impl ToolkitTab {
    pub const ALL: [Self; 10] = [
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
    pub flash_tab: FlashTab,
    pub toolkit_tab: ToolkitTab,
    pub shortcuts_filter: &'static str,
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
            workbench_tab: WorkbenchTab::Checksums,
            flash_tab: FlashTab::ReadWrite,
            toolkit_tab: ToolkitTab::FuelPulse,
            shortcuts_filter: "all",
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
            "modal_chrome" => {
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
                    true
                } else {
                    false
                }
            }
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
                "wb_solver" => {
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
            "shortcuts_filters" => {
                self.shortcuts_filter = match key {
                    "sc_all" => "all",
                    "sc_nav" => "Navigation",
                    "sc_grid" => "Matrix",
                    "sc_hex" => "Hex",
                    "sc_wave" => "Waveform",
                    _ => return false,
                };
                true
            }
            "guide_controls" => match key {
                "lang_en" => {
                    self.guide_lang_id = false;
                    true
                }
                "lang_id" => {
                    self.guide_lang_id = true;
                    true
                }
                "ch_0" => {
                    self.guide_chapter = 0;
                    true
                }
                "ch_1" => {
                    self.guide_chapter = 1;
                    true
                }
                "ch_2" => {
                    self.guide_chapter = 2;
                    true
                }
                "ch_3" => {
                    self.guide_chapter = 3;
                    true
                }
                _ => false,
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
