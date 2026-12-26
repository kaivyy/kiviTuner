//! Multi-document lifecycle, async file open/import, native drop, Explorer paging,
//! and safe Offline Save As actions for [`PilotApp`].

use std::path::PathBuf;

use lutara::Ui;

use super::{
    Document, EditFeedback, ModalKind, PendingDocumentAction, PilotApp, PilotTab, RightDock,
};
use crate::document::DocumentSession;
use crate::file_workflow::{
    build_synthetic_xdf_with_categories, list_directory_entries, save_shadow_as, sniff_format,
    DefImportKind, LoadPayload, SniffedKind,
};
use crate::workspace_persist::{self, DocViewState, PersistedWorkspace, PERSIST_MAX_RECENTS};
use crate::xdf_import::parse_xdf_bytes_validated;

/// Fixed logical row height (px) for continuous `lutara::List` Map Explorer virtualization.
pub const EXPLORER_ROW_HEIGHT: u16 = 26;

/// Lightweight tab descriptor for open ROM documents in `rom_strip`.
#[derive(Clone, Debug)]
pub struct OpenDocSummary {
    pub doc_id: u64,
    pub name: String,
    pub size_kib: usize,
    pub changed_bytes: usize,
    pub active: bool,
}

impl PilotApp {
    /// Returns metadata for all open documents (active first or in stable order).
    pub fn open_doc_summaries(&self) -> Vec<OpenDocSummary> {
        let mut out = Vec::with_capacity(self.other_docs.len() + 1);
        out.push(OpenDocSummary {
            doc_id: self.session.doc_id,
            name: self.session.name.clone(),
            size_kib: self.session.shadow().len().div_ceil(1024),
            changed_bytes: self.session.changed_byte_count(),
            active: true,
        });
        for doc in &self.other_docs {
            out.push(OpenDocSummary {
                doc_id: doc.doc_id,
                name: doc.name.clone(),
                size_kib: doc.shadow().len().div_ceil(1024),
                changed_bytes: doc.changed_byte_count(),
                active: false,
            });
        }
        out.sort_by_key(|d| d.doc_id);
        out
    }

    pub fn next_doc_id(&mut self) -> u64 {
        let id = self.next_doc_id;
        self.next_doc_id = self.next_doc_id.saturating_add(1);
        id
    }

    pub fn save_current_doc_view_state(&mut self) {
        let id = self.session.doc_id;
        let snap = DocViewState {
            selected_map: self.selected_map,
            explorer_scroll_px: self.explorer_scroll_px,
            matrix_focused_cell: self.matrix_focused_cell,
            hex_address: self.hex_tools.address,
            waveform_offset: self.waveform.offset,
            open_views: self.open_views.clone(),
            active_tab: self.active_tab,
            workspace_mode: self.workspace_mode,
            collapsed_categories: self.collapsed_categories.clone(),
        };
        self.doc_view_states.insert(id, snap);
    }

    pub fn restore_doc_view_state(&mut self, doc_id: u64) {
        let snap = self
            .doc_view_states
            .get(&doc_id)
            .cloned()
            .unwrap_or_else(|| DocViewState {
                active_tab: if self.session.defs.is_empty() {
                    PilotTab::Hex
                } else {
                    PilotTab::Maps
                },
                ..DocViewState::default()
            });
        let max_map = self.session.defs.len().saturating_sub(1);
        self.selected_map = snap.selected_map.min(max_map);
        self.explorer_scroll_px = snap.explorer_scroll_px.max(0);
        self.matrix_focused_cell = snap.matrix_focused_cell;
        self.hex_tools.address = snap
            .hex_address
            .min(self.session.shadow().len().saturating_sub(1));
        self.hex_tools.input = format!("{:04X}", self.hex_tools.address);
        self.waveform.offset = snap
            .waveform_offset
            .min(self.session.shadow().len().saturating_sub(1));
        if !snap.open_views.is_empty() {
            self.open_views = snap.open_views;
        }
        self.active_tab = snap.active_tab;
        self.workspace_mode = snap.workspace_mode;
        self.collapsed_categories = snap.collapsed_categories;
    }

    pub fn any_dirty_doc_count(&self) -> usize {
        usize::from(self.document.has_rom() && self.session.is_dirty())
            + self.other_docs.iter().filter(|d| d.is_dirty()).count()
    }

    pub fn persist_workspace(&self) {
        let Some(ref path) = self.state_path else {
            return;
        };
        let ws = PersistedWorkspace {
            explorer_open: self.explorer_open,
            explorer_width: self.explorer_width,
            inspector_width: self.inspector_width,
            right_dock: self.right_dock,
            split_3d_ratio: self.split_3d_ratio,
            split_wave_ratio: self.split_wave_ratio,
            dark_mode: self.dark_mode,
            heatmap_palette: self.palette,
            display_mode: self.display_mode,
            confirm_checksum_repair: self.parity.confirm_checksum_repair,
            recent_files: self.recent_files.clone(),
            window_positions: self.window_positions.clone(),
        };
        let _ = workspace_persist::save_workspace_state(path, &ws);
    }

    pub fn saved_window_position(&self, window_id: u64) -> Option<[i32; 2]> {
        self.window_positions
            .iter()
            .find(|&&(id, _)| id == window_id)
            .map(|&(_, pos)| pos)
    }

    pub fn record_window_position(&mut self, window_id: u64, pos: [i32; 2]) {
        if !(-32_768..=32_768).contains(&pos[0]) || !(-32_768..=32_768).contains(&pos[1]) {
            return;
        }
        if let Some(slot) = self
            .window_positions
            .iter_mut()
            .find(|(id, _)| *id == window_id)
        {
            if slot.1 == pos {
                return;
            }
            slot.1 = pos;
        } else if self.window_positions.len() < workspace_persist::PERSIST_MAX_WINDOW_POSITIONS {
            self.window_positions.push((window_id, pos));
        } else {
            return;
        }
        self.persist_workspace();
    }

    pub fn reset_workspace_layout(&mut self) {
        let def = PersistedWorkspace::default();
        self.explorer_open = def.explorer_open;
        self.explorer_width = def.explorer_width;
        self.inspector_width = def.inspector_width;
        self.right_dock = RightDock::None;
        self.split_3d_ratio = def.split_3d_ratio;
        self.split_wave_ratio = def.split_wave_ratio;
        self.persist_workspace();
    }

    pub fn prune_missing_recents(&mut self) -> usize {
        let removed = crate::workspace_persist::prune_missing_paths(&mut self.recent_files);
        if removed > 0 {
            self.persist_workspace();
        }
        removed
    }

    /// Scrolls the continuous Map Explorer `List` so `selected_map` stays visible.
    pub fn scroll_explorer_to_selected(&mut self) {
        let cats = self.unique_categories();
        let cat_filter = self
            .category_filter
            .and_then(|i| cats.get(i))
            .map(|(_, name, _)| name.as_str());
        let rows = self.session.def_index.build_visible_rows_ref(
            &self.session.defs,
            &self.find_map,
            cat_filter,
            self.dim_filter,
            &self.collapsed_categories,
        );
        if let Some(pos) = rows.iter().position(
            |r| matches!(r, crate::search_index::ExplorerRow::Map(i) if *i == self.selected_map),
        ) {
            let target = (pos as i32).saturating_mul(i32::from(EXPLORER_ROW_HEIGHT));
            let viewport_px = 360i32;
            if target < self.explorer_scroll_px {
                self.explorer_scroll_px = target;
            } else if target + i32::from(EXPLORER_ROW_HEIGHT)
                > self.explorer_scroll_px + viewport_px
            {
                self.explorer_scroll_px =
                    (target + i32::from(EXPLORER_ROW_HEIGHT) - viewport_px).max(0);
            }
        }
    }

    /// Opens a fresh document as the active session while retaining prior open documents.
    pub fn open_new_document(&mut self, doc: DocumentSession) {
        if let Some(ref src) = doc.source_path {
            if self.session.source_path.as_ref() == Some(src) && self.document.has_rom() {
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Already open: {}",
                    self.session.name
                )));
                return;
            }
            if let Some(existing) = self
                .other_docs
                .iter()
                .find(|d| d.source_path.as_ref() == Some(src))
                .map(|d| d.doc_id)
            {
                self.switch_to_doc(existing);
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Switched to open tab: {}",
                    self.session.name
                )));
                return;
            }
        }
        if self.document.has_rom() {
            self.save_current_doc_view_state();
        }
        let has_defs = !doc.defs.is_empty();
        let prev = std::mem::replace(&mut self.session, doc);
        if self.document.has_rom() {
            self.other_docs.push(prev);
        }
        self.document = if has_defs {
            Document::Defined
        } else {
            Document::Rom
        };
        self.selected_map = 0;
        self.explorer_scroll_px = 0;
        self.collapsed_categories.clear();
        self.category_filter = None;
        self.synced_revision = u64::MAX;
        self.sync_sources();
        self.matrix_focused_cell = (0, 0);
        self.matrix_selection = None;
        self.matrix_feedback = None;
        self.hex_feedback = None;
        self.scalar_feedback = None;
        self.hex_tools.address = 0;
        self.hex_tools.input = "0000".to_owned();
        if let Some(p) = self.session.source_path.clone() {
            self.save_path_input = default_save_destination(&p);
        } else {
            self.save_path_input = std::env::temp_dir()
                .join(format!("kivituner-offline-{}", self.session.name))
                .display()
                .to_string();
        }
        self.refresh_edit_inputs();
        if has_defs {
            self.open_view(PilotTab::Maps);
        } else {
            self.open_view(PilotTab::Hex);
        }
    }

    /// Switches active editing focus to an already-open document by `doc_id`,
    /// preserving each document's selection, scroll offset, tabs, and history.
    pub fn switch_to_doc(&mut self, doc_id: u64) -> bool {
        if self.session.doc_id == doc_id {
            return false;
        }
        let Some(pos) = self.other_docs.iter().position(|d| d.doc_id == doc_id) else {
            return false;
        };
        self.save_current_doc_view_state();
        let target = self.other_docs.swap_remove(pos);
        let prev = std::mem::replace(&mut self.session, target);
        self.other_docs.push(prev);
        self.document = if self.session.defs.is_empty() {
            Document::Rom
        } else {
            Document::Defined
        };
        self.category_filter = None;
        self.restore_doc_view_state(doc_id);
        self.synced_revision = u64::MAX;
        self.sync_sources();
        self.matrix_selection = None;
        self.refresh_edit_inputs();
        if let Some(p) = self.session.source_path.clone() {
            self.save_path_input = default_save_destination(&p);
        }
        true
    }

    /// Closes a specific open document by `doc_id`, preserving remaining documents.
    pub fn close_doc_by_id_immediate(&mut self, doc_id: u64) {
        self.hash_worker.cancel_doc(doc_id);
        self.doc_view_states.remove(&doc_id);
        if self.session.doc_id == doc_id {
            if let Some(next) = self.other_docs.pop() {
                let next_id = next.doc_id;
                self.session = next;
                self.document = if self.session.defs.is_empty() {
                    Document::Rom
                } else {
                    Document::Defined
                };
                self.restore_doc_view_state(next_id);
                self.synced_revision = u64::MAX;
                self.sync_sources();
                self.refresh_edit_inputs();
            } else {
                let fresh_id = self.next_doc_id();
                self.session = DocumentSession::from_fixture(&self.fixture, fresh_id);
                self.synced_revision = u64::MAX;
                self.sync_sources();
                self.load_document_immediate(Document::Empty);
            }
        } else {
            self.other_docs.retain(|d| d.doc_id != doc_id);
        }
    }

    /// Closes all non-active open documents immediately (after unsaved-changes guard).
    pub fn close_other_docs_immediate(&mut self) {
        for d in self.other_docs.drain(..) {
            self.hash_worker.cancel_doc(d.doc_id);
            self.doc_view_states.remove(&d.doc_id);
        }
    }

    /// Closes the active document (respecting `other_docs` fallback cleanly).
    #[cfg(test)]
    pub fn close_active_document_immediate(&mut self) {
        let id = self.session.doc_id;
        self.close_doc_by_id_immediate(id);
    }

    pub fn refresh_browser_dir(&mut self) {
        match list_directory_entries(&self.file_browser_dir, 256) {
            Ok(entries) => {
                self.file_browser_entries = entries;
            }
            Err(err) => {
                self.file_browser_entries.clear();
                self.file_feedback = Some(EditFeedback::err(err));
            }
        }
    }

    pub fn record_recent_file(&mut self, path: PathBuf) {
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(PERSIST_MAX_RECENTS);
        self.persist_workspace();
    }

    /// Sniffs and starts loading a user-selected path (BIN/ROM, XDF, or kivi-JSON).
    pub fn start_open_path(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.file_browser_dir = path;
            self.refresh_browser_dir();
            self.file_feedback = None;
            return;
        }
        let mut head = [0u8; 512];
        let head_n = std::fs::File::open(&path)
            .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
            .unwrap_or(0);
        let kind = sniff_format(&path, &head[..head_n]);
        match kind {
            SniffedKind::Bin => {
                let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                if self.document.has_rom() && self.session.source_path.as_ref() == Some(&canon) {
                    self.active_modal = None;
                    self.file_feedback = Some(EditFeedback::ok(format!(
                        "Already open: {}",
                        self.session.name
                    )));
                    return;
                }
                if let Some(existing) = self
                    .other_docs
                    .iter()
                    .find(|d| d.source_path.as_ref() == Some(&canon))
                    .map(|d| d.doc_id)
                {
                    self.switch_to_doc(existing);
                    self.active_modal = None;
                    self.file_feedback = Some(EditFeedback::ok(format!(
                        "Switched to open tab: {}",
                        self.session.name
                    )));
                    return;
                }
                self.file_feedback =
                    Some(EditFeedback::ok(format!("Loading BIN: {}", path.display())));
                self.file_loader.start_load_bin(path);
            }
            SniffedKind::Xdf => {
                if !self.document.has_rom() {
                    self.file_feedback = Some(EditFeedback::err(
                        "Open a BIN/ROM file before importing an XDF definition",
                    ));
                    return;
                }
                let rom_map = self.session.original().clone();
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Importing XDF: {}",
                    path.display()
                )));
                self.file_loader.start_load_xdf_map(path, rom_map);
            }
            SniffedKind::KiviJson => {
                if !self.document.has_rom() {
                    self.file_feedback = Some(EditFeedback::err(
                        "Open a BIN/ROM file before importing JSON definitions",
                    ));
                    return;
                }
                let rom_len = self.session.original().len();
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Importing JSON: {}",
                    path.display()
                )));
                self.file_loader
                    .start_load_defs_len(path, rom_len, DefImportKind::KiviJson);
            }
            SniffedKind::A2l
            | SniffedKind::Kp
            | SniffedKind::Damos
            | SniffedKind::EcuXml
            | SniffedKind::EcuIni
            | SniffedKind::CsvDefs => {
                if !self.document.has_rom() {
                    self.file_feedback = Some(EditFeedback::err(format!(
                        "Open a BIN/ROM file before importing {} definitions",
                        kind.label()
                    )));
                    return;
                }
                let def_kind = match kind {
                    SniffedKind::A2l => DefImportKind::A2l,
                    SniffedKind::Kp => DefImportKind::Kp,
                    SniffedKind::EcuXml => DefImportKind::EcuXml,
                    SniffedKind::EcuIni => DefImportKind::EcuIni,
                    SniffedKind::CsvDefs => DefImportKind::CsvDefs,
                    _ => DefImportKind::Damos,
                };
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Importing {}: {}",
                    kind.label(),
                    path.display()
                )));
                if def_kind == DefImportKind::EcuXml {
                    let rom_bytes = self.session.original().as_slice().to_vec();
                    self.file_loader
                        .start_load_defs_kind(path, rom_bytes, def_kind);
                } else {
                    let rom_len = self.session.original().len();
                    self.file_loader
                        .start_load_defs_len(path, rom_len, def_kind);
                }
            }
            SniffedKind::FirmwareHex => {
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Parsing firmware HEX/SREC: {}",
                    path.display()
                )));
                self.file_loader.start_load_firmware(path);
            }
            SniffedKind::Ols => {
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Importing OLS: {}",
                    path.display()
                )));
                self.file_loader.start_load_ols(path);
            }
            SniffedKind::KiviProj => {
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Loading .kiviproj: {}",
                    path.display()
                )));
                self.file_loader.start_load_kiviproj(path);
            }
            SniffedKind::OemContainer(tag) => {
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Inspecting {tag} (read-only): {}",
                    path.display()
                )));
                self.file_loader.start_inspect_container(path);
            }
            SniffedKind::Unknown => {
                self.file_feedback = Some(EditFeedback::err(format!(
                    "Unsupported or empty file: {}",
                    path.display()
                )));
            }
        }
    }

    /// Polls the background worker and applies completed payloads if still current.
    pub fn poll_file_loader(&mut self) -> bool {
        let Some(outcome) = self.file_loader.poll() else {
            return false;
        };
        match outcome {
            Ok(LoadPayload::Bin { name, path, rom }) => {
                let id = self.next_doc_id();
                self.record_recent_file(path.clone());
                let doc = DocumentSession::from_loaded_bin(
                    name.clone(),
                    Some(path),
                    rom,
                    Vec::new(),
                    None,
                    id,
                );
                self.open_new_document(doc);
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Loaded {name} (read-only baseline)"
                )));
                self.active_modal = None;
                true
            }
            Ok(LoadPayload::Defs {
                path,
                defs,
                report,
                xdf_checksums,
            }) => {
                self.record_recent_file(path.clone());
                let summary = report.summary_line();
                self.session.replace_definitions(defs, Some(report));
                if !xdf_checksums.is_empty() {
                    self.domain
                        .xdf_checksums
                        .insert(self.session.doc_id, xdf_checksums);
                }
                self.document = if self.session.defs.is_empty() {
                    Document::Rom
                } else {
                    Document::Defined
                };
                self.selected_map = 0;
                self.explorer_scroll_px = 0;
                self.collapsed_categories.clear();
                self.sync_sources();
                self.refresh_edit_inputs();
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Imported {}: {summary}",
                    path.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "defs".to_owned())
                )));
                self.active_modal = None;
                if !self.session.defs.is_empty() {
                    self.open_view(PilotTab::Maps);
                }
                true
            }
            Ok(LoadPayload::Ols { path, outcome }) => {
                self.mount_ols_import(path, outcome);
                true
            }
            Ok(LoadPayload::KiviProj { path, project }) => {
                self.mount_kiviproj_import(path, project);
                true
            }
            Ok(LoadPayload::Firmware { path, image }) => {
                self.mount_firmware_import(path, image);
                true
            }
            Ok(LoadPayload::Container { summary, .. }) => {
                self.mount_container_summary(summary);
                true
            }
            Err(err) => {
                self.file_feedback = Some(EditFeedback::err(err));
                true
            }
        }
    }

    pub fn cancel_file_load(&mut self) {
        self.file_loader.cancel();
        self.file_feedback = Some(EditFeedback::ok(
            "Loading cancelled (active document preserved)",
        ));
    }

    /// Loads a clearly labeled deterministic synthetic dataset (`SYNTHETIC`) for large-dataset work.
    pub fn load_synthetic_dataset(&mut self, rom_bytes: usize, map_count: usize, label: &str) {
        let (rom_vec, xdf_xml) = build_synthetic_xdf_with_categories(rom_bytes, map_count);
        match parse_xdf_bytes_validated(xdf_xml.as_bytes(), &rom_vec) {
            Ok((defs, report)) => {
                let summary = report.summary_line();
                let id = self.next_doc_id();
                let doc = DocumentSession::from_loaded_bin(
                    label,
                    None,
                    kivi_core::memory_map::MemoryMap::new(rom_vec),
                    defs,
                    Some(report),
                    id,
                );
                self.open_new_document(doc);
                self.file_feedback = Some(EditFeedback::ok(format!("Loaded {label}: {summary}")));
                self.active_modal = None;
            }
            Err(err) => {
                self.file_feedback = Some(EditFeedback::err(err));
            }
        }
    }

    /// Executes safe offline Save As writing an isolated copy without mutating source.
    /// Automatically selects Intel HEX (`.hex`/`.ihex`), S-Record (`.s37`/`.s19`/`.srec`),
    /// or raw `.bin` export while requiring an explicit base address for HEX/SREC.
    pub fn execute_save_as(&mut self) {
        self.session.ensure_checksums();
        // Capture an immutable CoW page snapshot so export reflects exact current state.
        let snapshot = self.session.shadow().clone();
        let dest = PathBuf::from(self.save_path_input.trim());
        let ext = dest
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let result = match ext.as_str() {
            "hex" | "ihex" => {
                let base = self.session.base_address.unwrap_or(0);
                let flat = snapshot.read_window_vec(0, snapshot.len());
                crate::hex_srec::export_shadow_to_ihex_atomic(
                    &dest,
                    self.session.source_path.as_deref(),
                    &flat,
                    base,
                    self.save_overwrite,
                )
            }
            "s19" | "s28" | "s37" | "srec" | "mot" => {
                let base = self.session.base_address.unwrap_or(0);
                let flat = snapshot.read_window_vec(0, snapshot.len());
                crate::hex_srec::export_shadow_to_srec_atomic(
                    &dest,
                    self.session.source_path.as_deref(),
                    &flat,
                    base,
                    self.save_overwrite,
                )
            }
            _ => save_shadow_as(
                &snapshot,
                self.session.source_path.as_deref(),
                &dest,
                self.save_overwrite,
            ),
        };
        match result {
            Ok(written) => {
                self.session.last_saved_path = Some(dest.clone());
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Saved offline copy ({} KiB): {}",
                    written.div_ceil(1024),
                    dest.display()
                )));
                if let Some(action) = self.pending_after_save.take() {
                    let is_close = matches!(action, PendingDocumentAction::CloseMainWindow);
                    self.execute_document_transition(action);
                    if is_close {
                        self.pending_window_action = Some(lutara::WindowAction::Close);
                    }
                }
            }
            Err(err) => {
                self.file_feedback = Some(EditFeedback::err(err.to_string()));
            }
        }
    }

    /// Consumes a dropped file proposed by Lutara `FileUpload::native_drop(true)`.
    pub fn handle_dropped_file(&mut self, ui: &mut Ui) -> bool {
        let drop_id = ui
            .semantics()
            .find(|n| n.id.scope() == "drop_file" && n.id.key() == "browse")
            .or_else(|| ui.semantics().find(|n| n.id.key() == "drop_file"))
            .map(|n| n.id);
        let Some(id) = drop_id else {
            return false;
        };
        let Some(path) = ui.take_dropped_file(id) else {
            return false;
        };
        self.file_path_input = path.display().to_string();
        self.start_open_path(path);
        true
    }

    pub(crate) fn handle_file_action(&mut self, scope: &str, key: &str, item: Option<u64>) -> bool {
        match (scope, key) {
            ("file_open_bar", "open_path") => {
                let raw = self.file_path_input.trim();
                if raw.is_empty() {
                    self.file_feedback = Some(EditFeedback::err("Enter a file path first"));
                } else {
                    self.start_open_path(PathBuf::from(raw));
                }
                true
            }
            ("file_open_bar", "dir_up") => {
                if let Some(parent) = self.file_browser_dir.parent().map(PathBuf::from) {
                    self.file_browser_dir = parent;
                    self.refresh_browser_dir();
                }
                true
            }
            ("file_open_bar", "cancel_load") => {
                self.cancel_file_load();
                true
            }
            ("file_browser_row", "pick_entry") => {
                if let Some(idx) = item.and_then(|i| usize::try_from(i.checked_sub(1)?).ok()) {
                    if let Some(ent) = self.file_browser_entries.get(idx).cloned() {
                        self.file_path_input = ent.path.display().to_string();
                        self.start_open_path(ent.path);
                        return true;
                    }
                }
                false
            }
            ("recent_item", "open_recent") => {
                if let Some(idx) = item.and_then(|i| usize::try_from(i.checked_sub(1)?).ok()) {
                    if let Some(path) = self.recent_files.get(idx).cloned() {
                        self.file_path_input = path.display().to_string();
                        self.start_open_path(path);
                        return true;
                    }
                }
                false
            }
            ("empty_actions", "synth_1m") => {
                self.load_synthetic_dataset(1024 * 1024, 512, "SYNTH-1MiB.bin");
                true
            }
            ("empty_actions", "synth_4m") => {
                self.load_synthetic_dataset(4 * 1024 * 1024, 1024, "SYNTH-4MiB.bin");
                true
            }
            ("empty_actions", "synth_16m") => {
                self.load_synthetic_dataset(16 * 1024 * 1024, 2000, "SYNTH-16MiB.bin");
                true
            }
            ("save_as_actions", "toggle_overwrite") => {
                self.save_overwrite = !self.save_overwrite;
                true
            }
            ("save_as_actions", "verify_crc") | ("inspector_csum", "verify_crc") => {
                self.verify_active_checksums();
                true
            }
            ("save_as_actions", "save_offline") => {
                self.execute_save_as();
                true
            }
            ("rom_strip", "save_as_open") => {
                self.file_feedback = None;
                self.active_modal = Some(ModalKind::ExportChecksum);
                true
            }
            ("rom_tab_item", "switch_rom") => {
                if let Some(id) = item {
                    return self.switch_to_doc(id);
                }
                false
            }
            ("rom_tab_item", "close_rom_id") => {
                if let Some(id) = item {
                    return self.request_document_transition(PendingDocumentAction::CloseDoc(id));
                }
                false
            }
            ("recent_row_ctrl", "prune_recents") => {
                let removed = self.prune_missing_recents();
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Pruned {removed} missing recent file(s)"
                )));
                true
            }
            _ => false,
        }
    }
}

fn default_save_destination(src: &std::path::Path) -> String {
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "rom".to_owned());
    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_else(|| "bin".to_owned());
    let parent = src.parent().unwrap_or_else(|| std::path::Path::new("."));
    parent
        .join(format!("{stem}-offline-mod.{ext}"))
        .display()
        .to_string()
}
