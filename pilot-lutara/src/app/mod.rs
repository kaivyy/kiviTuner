use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use lutara::{GridSemantic, HexSemantic, Rect, RgbaImage, SemanticTreeNode, Theme, Ui};

use crate::document::DocumentSession;
use crate::file_workflow::{AsyncFileLoader, BrowserEntry};
use crate::fixture::{PilotFixture, PilotMapGridSource, PilotRomHexSource};
use crate::hex_tools::HexTools;
use crate::theme::{self, HeatmapPalette, KiviTokens};
use crate::waveform::Waveform;
use crate::{
    shell,
    surface3d::{Surface3DState, SurfaceRenderMode},
};

mod actions;
mod domain_actions;
mod edit_actions;
mod file_actions;
mod menu_commands;
mod parity_actions;
mod pointer;
mod state;
mod toolkit_math;

use crate::workspace_persist::{self, DocViewState, PersistedWorkspace};
pub use domain_actions::DomainParityState;
pub use file_actions::EXPLORER_ROW_HEIGHT;
pub use parity_actions::{ParityState, ToastSeverity};
pub use state::*;

pub struct PilotApp {
    pub active_tab: PilotTab,
    pub workspace_mode: WorkspaceMode,
    pub open_views: Vec<PilotTab>,
    pub pinned_views: Vec<PilotTab>,
    pub split_tab: Option<PilotTab>,
    pub document: Document,
    pub selected_map: usize,
    pub collapsed_categories: HashSet<String>,
    pub explorer_scroll_px: i32,
    pub find_map: String,
    pub explorer_advanced: bool,
    pub dim_filter: DimFilter,
    pub category_filter: Option<usize>,
    pub display_mode: DisplayMode,
    pub palette: HeatmapPalette,
    pub matrix_compare: bool,
    pub matrix_detail: bool,
    pub matrix_compact: bool,
    pub matrix_fit: bool,
    pub show_slice_chart: bool,
    pub force_scalar_grid: bool,
    pub inspector_scroll_px: i32,
    pub scanner_scroll_px: i32,
    pub surface_3d: Surface3DState,
    pub split_3d_ratio: f32,
    pub split_wave_ratio: f32,
    pub drag_target: DragTarget,
    pub memory_filter: Option<&'static str>,
    pub diff_filter: &'static str,
    pub hex_tools: HexTools,
    pub waveform: Waveform,
    pub dark_mode: bool,
    pub controls_style: WindowControlsStyle,
    pub window_state: WindowChromeState,
    pub bounds: Rect,
    pub explorer_open: bool,
    pub explorer_width: u16,
    pub inspector_width: u16,
    pub right_dock: RightDock,
    pub open_menu: Option<MenuGroup>,
    pub active_modal: Option<ModalKind>,
    pub modal_maximized: bool,
    pub pending_window_request: Option<lutara::WindowRequest>,
    pub pending_window_action: Option<lutara::WindowAction>,
    pub pending_discard: Option<PendingDocumentAction>,
    pub pending_after_save: Option<PendingDocumentAction>,
    pub hash_worker: crate::hash_worker::DeferredHashWorker,
    pub updater_outcome: Option<crate::updater_model::UpdateCheckOutcome>,
    pub diff_source: DiffSourceMode,
    pub domain: DomainParityState,
    pub parity: ParityState,
    pub session: DocumentSession,
    pub other_docs: Vec<DocumentSession>,
    pub doc_view_states: HashMap<u64, DocViewState>,
    pub next_doc_id: u64,
    pub recent_files: Vec<PathBuf>,
    pub state_path: Option<PathBuf>,
    pub file_loader: AsyncFileLoader,
    pub file_browser_dir: PathBuf,
    pub file_browser_entries: Vec<BrowserEntry>,
    pub file_path_input: String,
    pub save_path_input: String,
    pub save_overwrite: bool,
    pub file_feedback: Option<EditFeedback>,
    synced_revision: u64,
    pub matrix_focused_cell: (usize, usize),
    pub matrix_selection: Option<kivi_defs::map_ops::CellSelection>,
    pub matrix_edit_input: String,
    pub matrix_edit_dirty: bool,
    pub matrix_feedback: Option<EditFeedback>,
    pub hex_edit_input: String,
    pub hex_edit_dirty: bool,
    pub hex_feedback: Option<EditFeedback>,
    pub scalar_edit_input: String,
    pub scalar_feedback: Option<EditFeedback>,
    pub last_grid_click: Option<(i32, i32, std::time::Instant)>,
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
    pub glossary_category: GlossaryCategory,
    pub autotune_filter: AutotuneFilter,
    pub autotune_selected_mask: u8,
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
        let session = DocumentSession::from_fixture(&fixture, 1);
        let init_matrix_input = session
            .format_cell_for_edit(0, 0, 0, DisplayMode::Eng)
            .unwrap_or_default();
        let init_hex_tools = HexTools::default();
        let init_hex_input = session
            .format_hex_word_for_edit(
                init_hex_tools.address,
                init_hex_tools.kind,
                init_hex_tools.endian,
                init_hex_tools.decimal,
            )
            .unwrap_or_default();
        let grid_source = Arc::new(PilotMapGridSource {
            original: session.original().clone(),
            modified: session.shadow().clone(),
            entries: fixture.entries.clone(),
            revision: session.revision(),
        });
        let hex_source = Arc::new(PilotRomHexSource::from_rom(
            session.shadow().clone(),
            Arc::clone(session.changed_offsets()),
            session.revision(),
        ));
        let plain_hex_source = Arc::new(PilotRomHexSource::from_rom(
            session.shadow().clone(),
            Arc::new(Default::default()),
            session.revision(),
        ));
        let state_path = if cfg!(test) {
            std::env::var_os("KIVITUNER_STATE_DIR")
                .filter(|v| !v.is_empty())
                .and_then(|_| workspace_persist::state_file_path())
        } else {
            workspace_persist::state_file_path()
        };
        let persisted: PersistedWorkspace = state_path
            .as_deref()
            .map(workspace_persist::load_workspace_state)
            .unwrap_or_default();
        Self {
            active_tab: PilotTab::Maps,
            workspace_mode: WorkspaceMode::Table2D,
            open_views: vec![PilotTab::Waveform, PilotTab::Hex, PilotTab::Maps],
            pinned_views: Vec::new(),
            split_tab: None,
            document: Document::Defined,
            selected_map: 0,
            collapsed_categories: HashSet::new(),
            explorer_scroll_px: 0,
            find_map: String::new(),
            explorer_advanced: false,
            dim_filter: DimFilter::All,
            category_filter: None,
            palette: persisted.heatmap_palette,
            display_mode: persisted.display_mode,
            matrix_compare: false,
            matrix_detail: false,
            matrix_compact: false,
            matrix_fit: false,
            show_slice_chart: false,
            force_scalar_grid: false,
            inspector_scroll_px: 0,
            scanner_scroll_px: 0,
            surface_3d: Surface3DState::default(),
            split_3d_ratio: persisted.split_3d_ratio,
            split_wave_ratio: persisted.split_wave_ratio,
            drag_target: DragTarget::None,
            memory_filter: None,
            diff_filter: "all",
            hex_tools: init_hex_tools,
            waveform: Waveform::default(),
            dark_mode: persisted.dark_mode,
            controls_style: WindowControlsStyle::for_target_os(),
            window_state: WindowChromeState::default(),
            bounds: Rect::new(0, 0, WINDOW_WIDTH as i32, WINDOW_HEIGHT as i32),
            explorer_open: persisted.explorer_open,
            explorer_width: persisted.explorer_width,
            inspector_width: persisted.inspector_width,
            right_dock: persisted.right_dock,
            open_menu: None,
            active_modal: None,
            modal_maximized: false,
            pending_window_request: None,
            pending_window_action: None,
            pending_discard: None,
            pending_after_save: None,
            hash_worker: crate::hash_worker::DeferredHashWorker::new(),
            updater_outcome: None,
            diff_source: DiffSourceMode::SessionShadow,
            domain: DomainParityState::default(),
            parity: ParityState {
                confirm_checksum_repair: persisted.confirm_checksum_repair,
                ..ParityState::default()
            },
            synced_revision: session.revision(),
            matrix_focused_cell: (0, 0),
            matrix_selection: None,
            matrix_edit_input: init_matrix_input.clone(),
            matrix_edit_dirty: false,
            matrix_feedback: None,
            hex_edit_input: init_hex_input,
            hex_edit_dirty: false,
            hex_feedback: None,
            scalar_edit_input: init_matrix_input,
            scalar_feedback: None,
            last_grid_click: None,
            session,
            other_docs: Vec::new(),
            doc_view_states: HashMap::new(),
            next_doc_id: 2,
            recent_files: persisted.recent_files,
            state_path,
            file_loader: AsyncFileLoader::default(),
            file_browser_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            file_browser_entries: Vec::new(),
            file_path_input: String::new(),
            save_path_input: std::env::temp_dir()
                .join("kivituner-offline-modified.bin")
                .display()
                .to_string(),
            save_overwrite: false,
            file_feedback: None,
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
            glossary_category: GlossaryCategory::All,
            autotune_filter: AutotuneFilter::All,
            autotune_selected_mask: 0b0001_1111,
            logo_16: RgbaImage::new(16, 16, include_bytes!("../../assets/kivi-mark-16.rgba"))
                .expect("checked-in 16x16 RGBA icon"),
            logo_32: RgbaImage::new(32, 32, include_bytes!("../../assets/kivi-mark.rgba"))
                .expect("checked-in 32x32 RGBA icon"),
            grid_state: None,
            hex_state: None,
            plain_hex_source,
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

    pub fn take_window_request(&mut self) -> Option<lutara::WindowRequest> {
        self.pending_window_request.take()
    }

    pub fn standalone_modal_view(
        &self,
        kind: ModalKind,
        bounds: Rect,
        window_state: WindowChromeState,
    ) -> lutara::Column {
        let [l, t, r, b] = bounds.edges();
        let w = r.saturating_sub(l).clamp(0, i32::from(u16::MAX)) as u16;
        let h = b.saturating_sub(t).clamp(0, i32::from(u16::MAX)) as u16;
        let card = crate::modals::render_standalone_modal(self, kind, w, h, window_state);
        lutara::Column::shell("kivi_tool", kind.window_title(), bounds)
            .theme(self.active_theme())
            .spacing(0, 0)
            .card(card)
    }

    /// Renders a live detached workspace view sharing the active `DocumentSession`
    /// without duplicating ROM buffers.
    pub fn standalone_detached_view(
        &self,
        view: DetachedView,
        bounds: Rect,
        _window_state: WindowChromeState,
    ) -> lutara::Column {
        let [l, t, r, b] = bounds.edges();
        let w = r.saturating_sub(l).clamp(320, i32::from(u16::MAX)) as u16;
        let h = b.saturating_sub(t).clamp(240, i32::from(u16::MAX)) as u16;
        let k = self.tokens();
        let body = match view {
            DetachedView::Map2D => {
                if self.document.has_defs() {
                    crate::matrix::view(self, w.saturating_sub(16), h.saturating_sub(16))
                } else {
                    lutara::Column::nested("det_empty").label(
                        lutara::Label::themed("de_t", "No calibration map loaded")
                            .text_style(theme::sans(12, k.muted)),
                    )
                }
            }
            DetachedView::Waveform => {
                crate::waveform::view(self, w.saturating_sub(16), h.saturating_sub(16))
            }
            DetachedView::Surface3D => {
                crate::surface3d::view(self, w.saturating_sub(16), h.saturating_sub(16))
            }
        };
        lutara::Column::shell("kivi_detached", view.title(), bounds)
            .theme(self.active_theme())
            .spacing(6, 6)
            .column(body)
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

    #[allow(dead_code)]
    pub fn definition_matches(&self, index: usize) -> bool {
        let Some(def) = self.session.defs.get(index) else {
            return false;
        };
        let cat_ok = self.category_filter.is_none_or(|c| {
            self.session
                .defs
                .get(c)
                .is_some_and(|cd| cd.category == def.category)
        });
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

    pub fn unique_categories(&self) -> Vec<(usize, String, usize)> {
        let mut out: Vec<(usize, String, usize)> = Vec::new();
        for (idx, def) in self.session.defs.iter().enumerate() {
            let label = if def.category.trim().is_empty() {
                "Uncategorized".to_owned()
            } else {
                def.category.clone()
            };
            if let Some(entry) = out.iter_mut().find(|e| e.1 == label) {
                entry.2 += 1;
            } else {
                out.push((idx, label, 1));
            }
        }
        out.sort_by(|a, b| a.1.cmp(&b.1));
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
        self.load_document_immediate(state);
    }

    pub fn load_document_immediate(&mut self, state: Document) {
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
        self.collapsed_categories.clear();
        self.explorer_scroll_px = 0;
        self.find_map.clear();
        self.category_filter = None;
        self.dim_filter = DimFilter::All;
        self.force_scalar_grid = false;
        self.matrix_focused_cell = (0, 0);
        self.matrix_selection = None;
        self.matrix_edit_dirty = false;
        self.matrix_feedback = None;
        self.hex_edit_dirty = false;
        self.hex_feedback = None;
        self.scalar_feedback = None;
        self.grid_state = None;
        self.hex_state = None;
        self.hex_tools = HexTools::default();
        self.waveform = Waveform::default();
        self.refresh_edit_inputs();
    }

    pub fn jump_hex(&mut self, address: usize) {
        self.hex_tools.address = address.min(self.session.shadow().len().saturating_sub(1));
        self.hex_tools.input = format!("{:04X}", self.hex_tools.address);
        self.hex_tools.message = "";
        self.hex_edit_dirty = false;
        self.hex_feedback = None;
        self.hex_state = None;
        self.refresh_edit_inputs();
        self.open_view(PilotTab::Hex);
    }

    pub fn jump_wave(&mut self, address: usize) {
        let len = self.session.shadow().len();
        let span = self.waveform.range(len).len();
        self.waveform.offset = address.min(len.saturating_sub(span)) & !1;
        self.open_view(PilotTab::Waveform);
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
