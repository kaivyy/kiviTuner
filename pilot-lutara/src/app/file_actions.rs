//! Multi-document lifecycle, async file open/import, native drop, Explorer paging,
//! and safe Offline Save As actions for [`PilotApp`].

use std::path::PathBuf;

use lutara::Ui;

use super::{Document, EditFeedback, ModalKind, PendingDocumentAction, PilotApp, PilotTab};
use crate::document::DocumentSession;
use crate::file_workflow::{
    build_synthetic_xdf_with_categories, list_directory_entries, save_shadow_as, sniff_format,
    LoadPayload, SniffedKind, MAX_RECENT_FILES,
};
use crate::xdf_import::parse_xdf_bytes_validated;

/// Maximum flattened Explorer rows rendered per virtualized viewport window.
pub const EXPLORER_WINDOW_ROWS: usize = 18;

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

    /// Opens a fresh document as the active session while retaining prior open documents.
    pub fn open_new_document(&mut self, doc: DocumentSession) {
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
        self.explorer_scroll = 0;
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

    /// Switches active editing focus to an already-open document by `doc_id`.
    pub fn switch_to_doc(&mut self, doc_id: u64) -> bool {
        if self.session.doc_id == doc_id {
            return false;
        }
        let Some(pos) = self.other_docs.iter().position(|d| d.doc_id == doc_id) else {
            return false;
        };
        let target = self.other_docs.swap_remove(pos);
        let prev = std::mem::replace(&mut self.session, target);
        self.other_docs.push(prev);
        self.document = if self.session.defs.is_empty() {
            Document::Rom
        } else {
            Document::Defined
        };
        self.selected_map = 0;
        self.explorer_scroll = 0;
        self.category_filter = None;
        self.synced_revision = u64::MAX;
        self.sync_sources();
        self.matrix_focused_cell = (0, 0);
        self.matrix_selection = None;
        self.refresh_edit_inputs();
        if let Some(p) = self.session.source_path.clone() {
            self.save_path_input = default_save_destination(&p);
        }
        true
    }

    /// Closes the active document (respecting `other_docs` fallback cleanly).
    #[cfg(test)]
    pub fn close_active_document_immediate(&mut self) {
        if let Some(next) = self.other_docs.pop() {
            self.session = next;
            self.document = if self.session.defs.is_empty() {
                Document::Rom
            } else {
                Document::Defined
            };
            self.selected_map = 0;
            self.explorer_scroll = 0;
            self.synced_revision = u64::MAX;
            self.sync_sources();
            self.refresh_edit_inputs();
        } else {
            self.session.reset_clean();
            self.synced_revision = u64::MAX;
            self.sync_sources();
            self.load_document_immediate(Document::Empty);
        }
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
        self.recent_files.truncate(MAX_RECENT_FILES);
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
                let rom_bytes = self.session.original().as_slice().to_vec();
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Importing XDF: {}",
                    path.display()
                )));
                self.file_loader.start_load_defs(path, rom_bytes, false);
            }
            SniffedKind::KiviJson => {
                if !self.document.has_rom() {
                    self.file_feedback = Some(EditFeedback::err(
                        "Open a BIN/ROM file before importing JSON definitions",
                    ));
                    return;
                }
                let rom_bytes = self.session.original().as_slice().to_vec();
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Importing JSON: {}",
                    path.display()
                )));
                self.file_loader.start_load_defs(path, rom_bytes, true);
            }
            SniffedKind::DeferredFormat(tag) => {
                self.file_feedback = Some(EditFeedback::err(format!(
                    "Format {tag} is not enabled in Phase 6B-2 offline pilot"
                )));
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
            Ok(LoadPayload::Defs { path, defs, report }) => {
                self.record_recent_file(path.clone());
                let summary = report.summary_line();
                self.session.replace_definitions(defs, Some(report));
                self.document = if self.session.defs.is_empty() {
                    Document::Rom
                } else {
                    Document::Defined
                };
                self.selected_map = 0;
                self.explorer_scroll = 0;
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
    pub fn execute_save_as(&mut self) {
        self.session.ensure_checksums();
        let dest = PathBuf::from(self.save_path_input.trim());
        match save_shadow_as(
            self.session.shadow(),
            self.session.source_path.as_deref(),
            &dest,
            self.save_overwrite,
        ) {
            Ok(written) => {
                self.session.last_saved_path = Some(dest.clone());
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Saved offline copy ({} KiB): {}",
                    written / 1024,
                    dest.display()
                )));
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
                self.session.ensure_checksums();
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
                    if self.session.doc_id == id {
                        return self.request_document_transition(
                            PendingDocumentAction::LoadDocument(Document::Empty),
                        );
                    }
                    self.other_docs.retain(|d| d.doc_id != id);
                    return true;
                }
                false
            }
            ("exp_pager", "exp_prev") => {
                self.explorer_scroll = self.explorer_scroll.saturating_sub(EXPLORER_WINDOW_ROWS);
                true
            }
            ("exp_pager", "exp_next") => {
                self.explorer_scroll = self.explorer_scroll.saturating_add(EXPLORER_WINDOW_ROWS);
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
