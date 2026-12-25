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
    Autotune,
    Flash,
    Catalogue,
    MapProperties,
    MultiRomCompare,
    Shortcuts,
    HowToUse,
    About,
    Updater,
    SmartOpen,
    ExportChecksum,
    SessionScope,
    UnsavedChanges,
    Preferences,
}

/// The 12 tool windows matching Tauri's `ToolWindowKind`, mapped to OS `CpuWindow` IDs `2..=13`.
pub const TOOL_WINDOW_KINDS: [ModalKind; 12] = [
    ModalKind::Telemetry,
    ModalKind::Flash,
    ModalKind::Toolkit,
    ModalKind::Catalogue,
    ModalKind::BinDiff,
    ModalKind::Workbench,
    ModalKind::Autotune,
    ModalKind::HowToUse,
    ModalKind::Shortcuts,
    ModalKind::About,
    ModalKind::Updater,
    ModalKind::MapProperties,
];

impl ModalKind {
    pub const fn tool_window_id(self) -> Option<u64> {
        match self {
            Self::Telemetry => Some(2),
            Self::Flash => Some(3),
            Self::Toolkit => Some(4),
            Self::Catalogue => Some(5),
            Self::BinDiff => Some(6),
            Self::Workbench => Some(7),
            Self::Autotune => Some(8),
            Self::HowToUse => Some(9),
            Self::Shortcuts => Some(10),
            Self::About => Some(11),
            Self::Updater => Some(12),
            Self::MapProperties => Some(13),
            Self::CommandPalette
            | Self::MultiRomCompare
            | Self::SmartOpen
            | Self::ExportChecksum
            | Self::SessionScope
            | Self::UnsavedChanges
            | Self::Preferences => None,
        }
    }

    pub const fn window_title(self) -> &'static str {
        match self {
            Self::Telemetry => "ECU Telemetry Replay (Offline)",
            Self::Flash => "ECU Flash & Diagnostics",
            Self::Toolkit => "Engineering Toolkit",
            Self::Catalogue => "ECU Reference Catalogue",
            Self::BinDiff => "BIN Diff & Change Ledger",
            Self::Workbench => "Calibration Workbench",
            Self::Autotune => "AFR Auto-Tune Assistant",
            Self::HowToUse => "How To Use kiviTuner",
            Self::Shortcuts => "Keyboard Shortcuts",
            Self::About => "About kiviTuner",
            Self::Updater => "Software Updates",
            Self::MapProperties => "Map Properties",
            Self::CommandPalette => "Command Palette",
            Self::MultiRomCompare => "Multi-ROM Compare",
            Self::SmartOpen => "Smart Open Preview",
            Self::ExportChecksum => "Export Checksum Guard",
            Self::SessionScope => "Session Scope",
            Self::UnsavedChanges => "Unsaved Calibration Changes",
            Self::Preferences => "Settings & Preferences",
        }
    }

    pub const fn default_window_size(self) -> [u32; 2] {
        match self {
            Self::Telemetry => [1040, 720],
            Self::Autotune => [960, 660],
            Self::Workbench => [960, 660],
            Self::BinDiff => [960, 660],
            Self::Toolkit => [880, 620],
            Self::Catalogue => [900, 600],
            Self::HowToUse => [980, 620],
            Self::Shortcuts => [920, 620],
            Self::MultiRomCompare => [860, 580],
            Self::Flash => [780, 680],
            Self::MapProperties => [660, 590],
            Self::CommandPalette => [660, 480],
            Self::About => [520, 540],
            Self::Updater => [620, 500],
            Self::SmartOpen => [640, 440],
            Self::ExportChecksum => [620, 360],
            Self::SessionScope => [520, 350],
            Self::UnsavedChanges => [500, 260],
            Self::Preferences => [620, 400],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutotuneFilter {
    #[default]
    All,
    Eligible,
    Clamped,
    Insufficient,
    OnTarget,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlossaryCategory {
    #[default]
    All,
    Formats,
    Reverse,
    Editing,
    Ecu,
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DragTarget {
    #[default]
    None,
    Surface3D {
        start_x: i32,
        start_y: i32,
        last_x: i32,
        last_y: i32,
        moved: bool,
    },
    Split3D {
        container_left: i32,
        container_w: i32,
    },
    SplitWave {
        container_top: i32,
        container_h: i32,
    },
    WaveformPan {
        last_x: i32,
        start_offset: usize,
        plot_w: i32,
    },
    ExplorerEdge,
    InspectorEdge,
}

/// Three detached native workspace pop-out views mapped to OS `CpuWindow` IDs `14..=16`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetachedView {
    Map2D,
    Waveform,
    Surface3D,
}

pub const DETACHED_VIEWS: [DetachedView; 3] = [
    DetachedView::Map2D,
    DetachedView::Waveform,
    DetachedView::Surface3D,
];

impl DetachedView {
    pub const fn window_id(self) -> u64 {
        match self {
            Self::Map2D => 14,
            Self::Waveform => 15,
            Self::Surface3D => 16,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Map2D => "kiviTuner - Calibration Map (Detached)",
            Self::Waveform => "kiviTuner - 2D Waveform (Detached)",
            Self::Surface3D => "kiviTuner - 3D Surface (Detached)",
        }
    }

    pub const fn default_size(self) -> [u32; 2] {
        match self {
            Self::Map2D => [860, 560],
            Self::Waveform => [920, 480],
            Self::Surface3D => [840, 580],
        }
    }

    pub fn for_workspace_mode(mode: WorkspaceMode) -> Self {
        match mode {
            WorkspaceMode::Full3D | WorkspaceMode::Split3D => Self::Surface3D,
            WorkspaceMode::FullWaveform | WorkspaceMode::SplitWave => Self::Waveform,
            WorkspaceMode::Table2D | WorkspaceMode::MemoryMap => Self::Map2D,
        }
    }
}

/// Selects whether BIN Diff inspects current user session edits or the
/// separate historical comparison fixture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiffSourceMode {
    #[default]
    SessionShadow,
    DonorFixture,
}

/// Deferred destructive document action guarded by [`ModalKind::UnsavedChanges`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingDocumentAction {
    LoadDocument(Document),
    ResetSession,
    CloseDoc(u64),
    CloseOtherDocs,
    CloseMainWindow,
}

/// Compact inline validation/status message displayed inside editors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditFeedback {
    pub is_error: bool,
    pub message: String,
}

impl EditFeedback {
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            is_error: false,
            message: message.into(),
        }
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self {
            is_error: true,
            message: message.into(),
        }
    }
}

/// Application-local mirror of frameless window chrome state for published
/// `lutara = "=0.1.0-dev.6"` compatibility (before `lutara::WindowState` ships).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowChromeState {
    pub focused: bool,
    pub maximized: bool,
    pub fullscreen: bool,
}

impl Default for WindowChromeState {
    fn default() -> Self {
        Self {
            focused: true,
            maximized: false,
            fullscreen: false,
        }
    }
}

/// OS-adaptive frameless window controls placement and styling.
/// macOS and Linux use left-aligned Tahoe traffic lights; Windows uses right-aligned vector icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowControlsStyle {
    LeftTrafficLights,
    RightWindowsIcons,
}

impl WindowControlsStyle {
    pub const fn for_target_os() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::RightWindowsIcons
        }
        #[cfg(not(target_os = "windows"))]
        {
            Self::LeftTrafficLights
        }
    }
}
