use std::sync::Arc;

use lutara::{ElementId, GridSemantic, HexSemantic, Rect, RgbaImage, SemanticTreeNode, Theme, Ui};

use crate::fixture::{PilotFixture, PilotMapGridSource, PilotRomHexSource};
use crate::{hex_tools::HexTools, shell, theme, waveform::Waveform};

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
    Waveform,
}

impl PilotTab {
    pub const ALL: [Self; 7] = [
        Self::Overview,
        Self::Config,
        Self::Maps,
        Self::Hex,
        Self::Telemetry,
        Self::Safety,
        Self::Waveform,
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
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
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

pub struct PilotApp {
    pub active_tab: PilotTab,
    pub open_views: Vec<PilotTab>,
    pub document: Document,
    pub selected_map: usize,
    pub collapsed_maps: u8,
    pub find_map: String,
    pub category_filter: Option<usize>,
    pub matrix_raw: bool,
    pub matrix_compare: bool,
    pub matrix_detail: bool,
    pub hex_tools: HexTools,
    pub waveform: Waveform,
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
            active_tab: PilotTab::Overview,
            open_views: vec![PilotTab::Overview],
            document: Document::Defined,
            selected_map: 0,
            collapsed_maps: 0,
            find_map: String::new(),
            category_filter: None,
            matrix_raw: false,
            matrix_compare: false,
            matrix_detail: false,
            hex_tools: HexTools::default(),
            waveform: Waveform::default(),
            dark_mode: true,
            bounds: Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32),
            explorer_open: true,
            grid_state: None,
            hex_state: None,
            inspector_open: false,
            logo: RgbaImage::new(32, 32, include_bytes!("../assets/kivi-mark.rgba"))
                .expect("checked-in 32×32 RGBA icon"),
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

    pub fn definition_matches(&self, index: usize) -> bool {
        let def = &self.fixture.defs[index];
        self.category_filter
            .is_none_or(|category| self.fixture.defs[category].category == def.category)
            && self.find_map.split_whitespace().all(|term| {
                let term = term.to_ascii_lowercase();
                def.name.to_ascii_lowercase().contains(&term)
                    || def.category.to_ascii_lowercase().contains(&term)
                    || format!("0x{:04x}", def.address).contains(&term)
            })
    }

    pub(crate) fn open_view(&mut self, view: PilotTab) {
        self.active_tab = view;
        if !self.open_views.contains(&view) {
            self.open_views.push(view);
        }
    }

    pub(crate) fn load_document(&mut self, state: Document) {
        self.document = state;
        self.open_views.clear();
        self.open_view(if state.has_defs() {
            PilotTab::Maps
        } else if state.has_rom() {
            PilotTab::Waveform
        } else {
            PilotTab::Overview
        });
        self.selected_map = 0;
        self.collapsed_maps = 0;
        self.find_map.clear();
        self.category_filter = None;
        self.grid_state = None;
        self.hex_state = None;
        self.hex_tools = HexTools::default();
        self.waveform = Waveform::default();
    }

    pub fn activate(&mut self, id: ElementId, ui: &mut Ui) -> bool {
        if let Some(change) = ui.take_text_change(id) {
            let field = match (id.scope(), id.key()) {
                ("explorer_query", "query") => &mut self.find_map,
                ("hex_nav", "offset") => &mut self.hex_tools.input,
                ("hex_nav", "pattern") => &mut self.hex_tools.needle,
                _ => return false,
            };
            *field = change.value.chars().take(96).collect();
            self.remember_view(ui);
            self.set_view(ui);
            return true;
        }
        let key = id.key();
        let scope = id.scope();
        let action = match scope {
            "workspace_tabs" | "workspace_modes" => PilotTab::from_key(key).map(Action::View),
            "menus" | "rom_document" | "definition_filter" => ui
                .menu_change(id)
                .and_then(|change| Action::from_key(change.key)),
            "explorer_query" if key == "clear" => Some(Action::ClearMapSearch),
            "activity_rail" | "rail_utilities" => match key {
                "explorer" => Some(Action::Explorer),
                "inspector" => Some(Action::Inspector),
                "hex" => Some(Action::View(PilotTab::Hex)),
                "waveform" => Some(Action::View(PilotTab::Waveform)),
                "theme" => Some(Action::Theme),
                _ => None,
            },
            "empty_actions" => match key {
                "load_sample" => Some(Action::Load(Document::Defined)),
                "load_rom" => Some(Action::Load(Document::Rom)),
                _ => None,
            },
            "explorer_group" | "map_entries" => id
                .item()
                .and_then(|item| usize::try_from(item.checked_sub(1)?).ok())
                .map(|index| {
                    if key == "group" {
                        Action::Collapse(index)
                    } else {
                        Action::SelectMap(index)
                    }
                }),
            "workspace_close" => Some(Action::CloseView),
            "matrix_tools" => match key {
                "raw" => Some(Action::Raw),
                "compare" => Some(Action::Compare),
                "detail" => Some(Action::Detail),
                _ => None,
            },
            "hex_display" | "hex_nav" => Some(Action::Hex(key)),
            "wave_tools" => Some(Action::Wave(key)),
            _ => None,
        };
        let Some(action) = action else { return false };
        if matches!(action, Action::View(view) if view == self.active_tab ||
            (!self.document.has_rom() && matches!(view, PilotTab::Maps|PilotTab::Hex|PilotTab::Waveform|PilotTab::Telemetry)))
        {
            return false;
        }
        self.remember_view(ui);
        match action {
            Action::View(view) => self.open_view(view),
            Action::Theme => self.dark_mode = !self.dark_mode,
            Action::Explorer => self.explorer_open = !self.explorer_open,
            Action::ClearMapSearch => self.find_map.clear(),
            Action::Inspector => self.inspector_open = !self.inspector_open,
            Action::Load(state) => self.load_document(state),
            Action::Collapse(index) if index < self.fixture.defs.len() => {
                self.collapsed_maps ^= 1 << index
            }
            Action::SelectMap(index)
                if index < self.fixture.defs.len() && self.document.has_defs() =>
            {
                if self.selected_map != index {
                    self.selected_map = index;
                    self.grid_state = None;
                }
                self.open_view(PilotTab::Maps);
            }
            Action::Category(category) if category.is_none_or(|i| i < self.fixture.defs.len()) => {
                self.category_filter = category
            }
            Action::CloseView => {
                self.open_views.retain(|view| *view != self.active_tab);
                if let Some(view) = self.open_views.last() {
                    self.active_tab = *view;
                } else {
                    self.open_view(PilotTab::Overview);
                }
            }
            Action::Raw => self.matrix_raw = !self.matrix_raw,
            Action::Compare => self.matrix_compare = !self.matrix_compare,
            Action::Detail => {
                self.matrix_detail = !self.matrix_detail;
                self.grid_state = None;
            }
            Action::Hex(key) => {
                let old_offset = self.hex_tools.address;
                if !self.hex_tools.navigate(key, &self.fixture.original) {
                    return false;
                }
                if matches!(key, "goto" | "search")
                    && (self.hex_tools.address != old_offset
                        || matches!(self.hex_tools.message, "" | "Match"))
                {
                    self.hex_state = None;
                }
            }
            Action::Wave(key) => {
                if !self.waveform.change(key, self.fixture.original.len()) {
                    return false;
                }
            }
            _ => return false,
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
    Load(Document),
    Collapse(usize),
    SelectMap(usize),
    Category(Option<usize>),
    ClearMapSearch,
    CloseView,
    Raw,
    Compare,
    Detail,
    Hex(&'static str),
    Wave(&'static str),
}

impl Action {
    pub fn key(self) -> u64 {
        match self {
            Self::View(view) => 1 + view as u64,
            Self::Theme => 10,
            Self::Explorer => 11,
            Self::Inspector => 12,
            Self::Load(Document::Empty) => 13,
            Self::Load(Document::Rom) => 14,
            Self::Load(Document::Defined) => 15,
            Self::Category(None) => 20,
            Self::Category(Some(idx)) => 21 + idx as u64,
            _ => unreachable!("local action has no menu key"),
        }
    }

    fn from_key(key: u64) -> Option<Self> {
        match key {
            1..=7 => PilotTab::ALL
                .get((key - 1) as usize)
                .copied()
                .map(Self::View),
            10 => Some(Self::Theme),
            11 => Some(Self::Explorer),
            12 => Some(Self::Inspector),
            13 => Some(Self::Load(Document::Empty)),
            14 => Some(Self::Load(Document::Rom)),
            15 => Some(Self::Load(Document::Defined)),
            20 => Some(Self::Category(None)),
            21..=24 => Some(Self::Category(Some((key - 21) as usize))),
            _ => None,
        }
    }
}
