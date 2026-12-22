use std::sync::Arc;

use lutara::{ElementId, GridSemantic, HexSemantic, Rect, RgbaImage, SemanticTreeNode, Theme, Ui};

use crate::fixture::{PilotFixture, PilotMapGridSource, PilotRomHexSource};
use crate::{shell, theme};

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
            Self::Config => "Config & Definitions",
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

pub struct PilotApp {
    pub active_tab: PilotTab,
    pub dark_mode: bool,
    pub bounds: Rect,
    pub explorer_open: bool,
    pub inspector_open: bool,
    pub logo: RgbaImage,
    pub grid_state: Option<GridSemantic>,
    pub hex_state: Option<HexSemantic>,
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
            bounds: Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32),
            explorer_open: true,
            grid_state: None,
            hex_state: None,
            inspector_open: true,
            logo: RgbaImage::new(32, 32, include_bytes!("../assets/kivi-mark.rgba"))
                .expect("checked-in 32×32 RGBA icon"),
            fixture,
            grid_source,
            hex_source,
        }
    }

    pub fn active_theme(&self) -> Theme {
        theme::theme(self.dark_mode)
    }

    pub fn set_view(&self, ui: &mut Ui) {
        ui.set_view(shell::view(self));
    }

    pub fn resize(&mut self, bounds: Rect, ui: &mut Ui) {
        if bounds == self.bounds {
            return;
        }
        self.remember_view(ui);
        self.bounds = bounds;
        self.set_view(ui);
    }

    pub fn activate(&mut self, id: ElementId, ui: &mut Ui) -> bool {
        let action = match id.scope() {
            "workspace_tabs" | "explorer_links" => PilotTab::from_key(id.key()).map(Action::View),
            "menus" => ui
                .menu_change(id)
                .and_then(|change| Action::from_key(change.key)),
            "activity_rail" => match id.key() {
                "explorer" => Some(Action::Explorer),
                "inspector" => Some(Action::Inspector),
                "hex" => Some(Action::View(PilotTab::Hex)),
                "telemetry" => Some(Action::View(PilotTab::Telemetry)),
                _ => None,
            },
            _ => None,
        };
        let Some(action) = action else { return false };
        if matches!(action, Action::View(view) if view == self.active_tab) {
            return false;
        }
        self.remember_view(ui);
        match action {
            Action::View(view) => self.active_tab = view,
            Action::Theme => self.dark_mode = !self.dark_mode,
            Action::Explorer => self.explorer_open = !self.explorer_open,
            Action::Inspector => self.inspector_open = !self.inspector_open,
        }
        self.set_view(ui);
        true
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

#[derive(Clone, Copy)]
pub enum Action {
    View(PilotTab),
    Theme,
    Explorer,
    Inspector,
}

impl Action {
    pub const fn key(self) -> u64 {
        match self {
            Self::View(view) => 1 + view as u64,
            Self::Theme => 7,
            Self::Explorer => 8,
            Self::Inspector => 9,
        }
    }

    fn from_key(key: u64) -> Option<Self> {
        PilotTab::ALL
            .into_iter()
            .map(Self::View)
            .chain([Self::Theme, Self::Explorer, Self::Inspector])
            .find(|action| action.key() == key)
    }
}
