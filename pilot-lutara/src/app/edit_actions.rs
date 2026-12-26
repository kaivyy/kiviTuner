//! Editing, undo/redo, revert, widget event drain, and unsaved-changes actions for [`PilotApp`].

use std::sync::Arc;

use kivi_defs::map_ops::CellSelection;
#[cfg(test)]
use lutara::Input;
use lutara::{GridEvent, HexEvent, Role, TouchGesture, Ui, WindowAction};

use super::{
    AutotuneFilter, EditFeedback, GlossaryCategory, GuideMode, ModalKind, PendingDocumentAction,
    PilotApp, PilotTab,
};
use crate::document::{EditError, EditOutcome};
use crate::fixture::{PilotMapGridSource, PilotRomHexSource};

impl PilotApp {
    /// Refreshes pull-based `DataGrid`/`HexView` source wrappers via O(1) CoW clone
    /// only when the authoritative [`DocumentSession`] revision advances.
    pub fn sync_sources(&mut self) {
        let rev = self.session.revision();
        if self.synced_revision == rev {
            return;
        }
        let shadow = self.session.shadow().clone();
        let original = self.session.original().clone();
        let modified_offsets = Arc::clone(self.session.changed_offsets());
        self.grid_source = Arc::new(PilotMapGridSource {
            original,
            modified: shadow.clone(),
            entries: self.fixture.entries.clone(),
            revision: rev,
        });
        self.hex_source = Arc::new(PilotRomHexSource::from_rom(
            shadow.clone(),
            modified_offsets,
            rev,
        ));
        self.plain_hex_source = Arc::new(PilotRomHexSource::from_rom(
            shadow,
            Arc::new(Default::default()),
            rev,
        ));
        self.synced_revision = rev;
        if self.session.checksums_dirty() && self.session.is_dirty() {
            self.hash_worker
                .submit(self.session.doc_id, rev, self.session.shadow());
        } else {
            self.hash_worker.cancel();
        }
        self.refresh_edit_inputs();
    }

    /// Polls the single-thread deferred checksum worker only when a job is active,
    /// routing completed hashes strictly to the matching `(doc_id, revision)` and
    /// rescheduling any remaining dirty document whose job was coalesced away.
    pub fn poll_hash_worker(&mut self) -> bool {
        if !self.hash_worker.is_busy() {
            return self.schedule_next_dirty_hash();
        }
        let Some(res) = self.hash_worker.poll_any_current() else {
            return false;
        };
        let mut applied = false;
        if self.session.doc_id == res.key.doc_id && self.session.revision() == res.key.revision {
            self.session.apply_verified_hashes(res.crc32, res.sha256);
            applied = true;
        } else if let Some(other) = self
            .other_docs
            .iter_mut()
            .find(|d| d.doc_id == res.key.doc_id && d.revision() == res.key.revision)
        {
            other.apply_verified_hashes(res.crc32, res.sha256);
            applied = true;
        }
        self.schedule_next_dirty_hash();
        applied
    }

    /// Submits the next dirty document (active session first, then background open docs)
    /// when the bounded 1-slot hash worker is idle.
    fn schedule_next_dirty_hash(&mut self) -> bool {
        if self.hash_worker.is_busy() {
            return false;
        }
        if self.session.checksums_dirty() && self.session.is_dirty() {
            self.hash_worker.submit(
                self.session.doc_id,
                self.session.revision(),
                self.session.shadow(),
            );
            return true;
        }
        if let Some(other) = self
            .other_docs
            .iter()
            .find(|d| d.checksums_dirty() && d.is_dirty())
        {
            self.hash_worker
                .submit(other.doc_id, other.revision(), other.shadow());
            return true;
        }
        false
    }

    /// Synchronizes toolbar editor inputs with the currently focused cell/offset/scalar.
    pub fn refresh_edit_inputs(&mut self) {
        let (r, c) = self.matrix_focused_cell;
        if let Some(txt) =
            self.session
                .format_cell_for_edit(self.selected_map, r, c, self.display_mode)
        {
            if !self.matrix_edit_dirty {
                self.matrix_edit_input = txt;
            }
        }
        if let Some(txt) = self.session.format_hex_word_for_edit(
            self.hex_tools.address,
            self.hex_tools.kind,
            self.hex_tools.endian,
            self.hex_tools.decimal,
        ) {
            if !self.hex_edit_dirty {
                self.hex_edit_input = txt;
            }
        }
        if let Some(txt) =
            self.session
                .format_cell_for_edit(self.selected_map, 0, 0, super::DisplayMode::Eng)
        {
            self.scalar_edit_input = txt;
        }
    }

    pub fn active_matrix_selection(&self) -> CellSelection {
        if let Some(sel) = self.matrix_selection {
            return sel;
        }
        let (r, c) = self.matrix_focused_cell;
        CellSelection {
            row_start: r,
            row_end: r,
            col_start: c,
            col_end: c,
        }
    }

    /// Drains proposals emitted by native `DataGrid` and `HexView` widgets and
    /// routes them into the authoritative [`DocumentSession`], plus any queued
    /// shortcuts/gestures (for standalone callers and tests).
    pub fn drain_widget_events(&mut self, ui: &mut Ui) -> bool {
        let mut changed = self.drain_grid_and_hex_events(ui);
        while let Some(cmd) = ui.take_command_shortcut() {
            if self.handle_command_shortcut(cmd) {
                changed = true;
            }
        }
        while let Some(key) = ui.take_shortcut() {
            if self.handle_global_shortcut(key) {
                changed = true;
            }
        }
        while let Some(gesture) = ui.take_gesture() {
            changed |= self.handle_gesture(gesture);
        }
        changed
    }

    /// Drains `DataGrid`/`HexView` proposals and pending window actions without
    /// re-polling shortcut queues already drained by `dispatch_shortcuts_first`.
    pub(crate) fn drain_grid_and_hex_events(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;

        let grid_id = ui
            .semantics()
            .find(|n| n.role == Role::DataGrid && n.id.key() == "matrix")
            .map(|n| n.id);
        if let Some(id) = grid_id {
            for ev in ui.take_grid_events(id) {
                match ev {
                    GridEvent::SelectionChanged { focus, ranges } => {
                        if let Some(coord) = focus {
                            if coord.col >= 1 {
                                self.matrix_focused_cell = (coord.row, coord.col - 1);
                                self.matrix_edit_dirty = false;
                                self.matrix_feedback = None;
                                if let Some(txt) = self.session.format_cell_for_edit(
                                    self.selected_map,
                                    coord.row,
                                    coord.col - 1,
                                    self.display_mode,
                                ) {
                                    self.matrix_edit_input = txt;
                                }
                                changed = true;
                            }
                        }
                        if let Some(last) = ranges.last() {
                            let (r0, r1, c0, c1) = last.bounds();
                            if c1 >= 1 {
                                self.matrix_selection = Some(CellSelection {
                                    row_start: r0,
                                    row_end: r1,
                                    col_start: c0.saturating_sub(1),
                                    col_end: c1 - 1,
                                });
                            }
                        }
                    }
                    GridEvent::EditCommitted { coord, value, .. } => {
                        if coord.col >= 1 {
                            let res = self.session.edit_map_cell_text(
                                self.selected_map,
                                coord.row,
                                coord.col - 1,
                                &value,
                                self.display_mode,
                            );
                            self.apply_matrix_result(res);
                            changed = true;
                        }
                    }
                    GridEvent::EditCancelled { .. } => {
                        self.matrix_edit_dirty = false;
                        self.matrix_feedback = None;
                        self.refresh_edit_inputs();
                        changed = true;
                    }
                    GridEvent::CopyRequested { text, .. } if !text.is_empty() => {
                        self.parity.clipboard_tsv = text;
                        self.push_toast(
                            super::ToastSeverity::Success,
                            "Copied grid selection to clipboard",
                        );
                        changed = true;
                    }
                    _ => {}
                }
            }
        }

        let hex_id = ui
            .semantics()
            .find(|n| n.role == Role::HexView && n.id.key() == "rom_hex")
            .map(|n| n.id);
        if let Some(id) = hex_id {
            for ev in ui.take_hex_events(id) {
                match ev {
                    HexEvent::CaretMoved { offset, .. } => {
                        let addr = offset as usize;
                        if addr != self.hex_tools.address {
                            self.hex_tools.address = addr;
                            self.hex_tools.input = format!("{addr:04X}");
                            self.hex_edit_dirty = false;
                            self.hex_feedback = None;
                            self.refresh_edit_inputs();
                            changed = true;
                        }
                    }
                    HexEvent::ByteEdited { offset, new, .. } => {
                        let res = self.session.edit_hex_byte(offset as usize, new);
                        self.apply_hex_result(res);
                        changed = true;
                    }
                    HexEvent::EditCancelled { .. } => {
                        self.hex_edit_dirty = false;
                        self.hex_feedback = None;
                        self.refresh_edit_inputs();
                        changed = true;
                    }
                    HexEvent::CopyRequested { text, .. } if !text.is_empty() => {
                        self.parity.clipboard_tsv = text;
                        self.push_toast(
                            super::ToastSeverity::Success,
                            "Copied hex bytes to clipboard",
                        );
                        changed = true;
                    }
                    _ => {}
                }
            }
        }

        if let Some(win_act) = self.pending_window_action.take() {
            ui.request_window_action(win_act);
        }

        changed
    }

    pub(crate) fn handle_gesture(&mut self, gesture: TouchGesture) -> bool {
        if self.active_modal.is_some() {
            return false;
        }
        if let TouchGesture::Pinch { delta, .. } = gesture {
            if self.workspace_mode == super::WorkspaceMode::Full3D
                || self.workspace_mode == super::WorkspaceMode::Split3D
            {
                let factor = f64::from((1.0 + delta).clamp(0.7, 1.4));
                self.surface_3d.zoom_by(factor);
                return true;
            } else if self.workspace_mode == super::WorkspaceMode::FullWaveform
                || self.workspace_mode == super::WorkspaceMode::SplitWave
            {
                let cmd = if delta > 0.0 { "zoom_in" } else { "zoom_out" };
                return self.waveform.change(cmd, self.session.shadow().len());
            }
        }
        false
    }

    /// Dispatches one input through pointer observers, `Ui::dispatch`, app actions,
    /// and widget event draining (keeping cross-view state synchronized).
    #[cfg(test)]
    pub fn dispatch_and_sync(&mut self, ui: &mut Ui, input: Input<'_>) -> bool {
        let mut dirty = self.handle_pointer(input, ui);
        let id = ui.dispatch(input);
        let mut consumed_cmd = false;
        if let Some(cmd) = ui.take_command_shortcut() {
            consumed_cmd = true;
            dirty |= self.handle_command_shortcut(cmd);
        }
        if let Some(sc) = ui.take_shortcut() {
            consumed_cmd = true;
            dirty |= self.handle_global_shortcut(sc);
        }
        if let Some(g) = ui.take_gesture() {
            dirty |= self.handle_gesture(g);
        }
        if !consumed_cmd {
            if let Some(id) = id {
                dirty |= self.activate_no_rebuild(id, ui);
            }
        }
        dirty |= self.drain_widget_events(ui);
        if dirty {
            self.set_view(ui);
        }
        dirty
    }

    pub(super) fn apply_matrix_result(&mut self, res: Result<EditOutcome, EditError>) {
        match res {
            Ok(EditOutcome::Applied {
                changed_bytes,
                label,
                ..
            }) => {
                self.matrix_edit_dirty = false;
                self.hex_edit_dirty = false;
                self.matrix_feedback =
                    Some(EditFeedback::ok(format!("{label} ({changed_bytes} B)")));
                self.sync_sources();
            }
            Ok(EditOutcome::NoOp) => {
                self.matrix_edit_dirty = false;
                self.matrix_feedback = Some(EditFeedback::ok("No change"));
                self.refresh_edit_inputs();
            }
            Err(err) => {
                self.matrix_feedback = Some(EditFeedback::err(err.to_string()));
            }
        }
    }

    pub(super) fn apply_hex_result(&mut self, res: Result<EditOutcome, EditError>) {
        match res {
            Ok(EditOutcome::Applied {
                changed_bytes,
                label,
                ..
            }) => {
                self.hex_edit_dirty = false;
                self.matrix_edit_dirty = false;
                self.hex_feedback = Some(EditFeedback::ok(format!("{label} ({changed_bytes} B)")));
                self.sync_sources();
            }
            Ok(EditOutcome::NoOp) => {
                self.hex_edit_dirty = false;
                self.hex_feedback = Some(EditFeedback::ok("No change"));
                self.refresh_edit_inputs();
            }
            Err(err) => {
                self.hex_feedback = Some(EditFeedback::err(err.to_string()));
            }
        }
    }

    pub(super) fn apply_scalar_result(&mut self, res: Result<EditOutcome, EditError>) {
        match res {
            Ok(EditOutcome::Applied {
                changed_bytes,
                label,
                ..
            }) => {
                self.matrix_edit_dirty = false;
                self.hex_edit_dirty = false;
                self.scalar_feedback =
                    Some(EditFeedback::ok(format!("{label} ({changed_bytes} B)")));
                self.sync_sources();
            }
            Ok(EditOutcome::NoOp) => {
                self.scalar_feedback = Some(EditFeedback::ok("No change"));
                self.refresh_edit_inputs();
            }
            Err(err) => {
                self.scalar_feedback = Some(EditFeedback::err(err.to_string()));
            }
        }
    }

    pub(crate) fn request_document_transition(&mut self, action: PendingDocumentAction) -> bool {
        let needs_guard = match action {
            PendingDocumentAction::CloseMainWindow => self.any_dirty_doc_count() > 0,
            PendingDocumentAction::CloseOtherDocs => self.other_docs.iter().any(|d| d.is_dirty()),
            PendingDocumentAction::CloseDoc(id) => {
                if self.session.doc_id == id {
                    self.session.is_dirty()
                } else {
                    self.other_docs
                        .iter()
                        .any(|d| d.doc_id == id && d.is_dirty())
                }
            }
            PendingDocumentAction::LoadDocument(_) | PendingDocumentAction::ResetSession => {
                self.document.has_rom() && self.session.is_dirty()
            }
        };
        if needs_guard {
            self.pending_discard = Some(action);
            self.active_modal = Some(ModalKind::UnsavedChanges);
            self.open_menu = None;
            return true;
        }
        self.execute_document_transition(action);
        false
    }

    pub(super) fn execute_document_transition(&mut self, action: PendingDocumentAction) {
        self.pending_discard = None;
        self.active_modal = None;
        self.modal_maximized = false;
        match action {
            PendingDocumentAction::LoadDocument(doc) => {
                self.session.reset_clean();
                self.synced_revision = u64::MAX;
                self.sync_sources();
                self.load_document_immediate(doc);
            }
            PendingDocumentAction::ResetSession => {
                self.session.reset_clean();
                self.synced_revision = u64::MAX;
                self.matrix_edit_dirty = false;
                self.hex_edit_dirty = false;
                self.matrix_feedback = Some(EditFeedback::ok("Session reset to clean stock ROM"));
                self.hex_feedback = None;
                self.scalar_feedback = None;
                self.sync_sources();
            }
            PendingDocumentAction::CloseDoc(id) => {
                self.close_doc_by_id_immediate(id);
            }
            PendingDocumentAction::CloseOtherDocs => {
                self.close_other_docs_immediate();
            }
            PendingDocumentAction::CloseMainWindow => {
                self.persist_workspace();
                self.pending_window_action = Some(WindowAction::Close);
            }
        }
    }

    pub(super) fn handle_edit_text_change(
        &mut self,
        scope: &str,
        key: &str,
        value: &str,
    ) -> Option<bool> {
        let trimmed: String = value.chars().take(64).collect();
        match (scope, key) {
            ("matrix_edit", "cell_value") => {
                self.matrix_edit_input = trimmed;
                self.matrix_edit_dirty = true;
                self.matrix_feedback = None;
                Some(true)
            }
            ("hex_edit", "word_value") => {
                self.hex_edit_input = trimmed;
                self.hex_edit_dirty = true;
                self.hex_feedback = None;
                Some(true)
            }
            ("scalar_edit", "scalar_value") => {
                self.scalar_edit_input = trimmed;
                self.scalar_feedback = None;
                Some(true)
            }
            _ => None,
        }
    }

    pub(crate) fn handle_edit_action(
        &mut self,
        scope: &str,
        key: &str,
        item: Option<u64>,
        ui: &mut Ui,
    ) -> bool {
        match (scope, key) {
            ("matrix_edit", "apply_cell") => {
                let (r, c) = self.matrix_focused_cell;
                let text = self.matrix_edit_input.clone();
                let res = self.session.edit_map_cell_text(
                    self.selected_map,
                    r,
                    c,
                    &text,
                    self.display_mode,
                );
                self.apply_matrix_result(res);
                true
            }
            ("matrix_edit", "cancel_cell") => {
                self.matrix_edit_dirty = false;
                self.matrix_feedback = None;
                self.refresh_edit_inputs();
                true
            }
            ("matrix_edit", "revert_cell") => {
                let (r, c) = self.matrix_focused_cell;
                let res = self.session.revert_cell(self.selected_map, r, c);
                self.apply_matrix_result(res);
                true
            }
            ("matrix_tools", "undo") | ("hex_edit", "undo") | ("inspector_edit", "undo") => {
                let res = self.session.undo();
                self.apply_global_edit_result(res);
                true
            }
            ("matrix_tools", "redo") | ("hex_edit", "redo") | ("inspector_edit", "redo") => {
                let res = self.session.redo();
                self.apply_global_edit_result(res);
                true
            }
            ("matrix_tools", "inc_cell") => {
                let sel = self.active_matrix_selection();
                let res = self.session.apply_map_selection_step(
                    self.selected_map,
                    sel,
                    0.25,
                    self.display_mode,
                );
                self.apply_matrix_result(res);
                true
            }
            ("matrix_tools", "dec_cell") => {
                let sel = self.active_matrix_selection();
                let res = self.session.apply_map_selection_step(
                    self.selected_map,
                    sel,
                    -0.25,
                    self.display_mode,
                );
                self.apply_matrix_result(res);
                true
            }
            ("matrix_tools", "bilinear_sel") => {
                let sel = self.active_matrix_selection();
                let res = self
                    .session
                    .apply_map_selection_interpolate(self.selected_map, sel);
                self.apply_matrix_result(res);
                true
            }
            ("matrix_tools", "smooth3_sel") => {
                let res = self.session.apply_map_smooth_3x3(self.selected_map);
                self.apply_matrix_result(res);
                true
            }
            ("matrix_tools", "revert_map") | ("inspector_edit", "revert_map") => {
                let res = self.session.revert_map(self.selected_map);
                self.apply_matrix_result(res);
                true
            }
            ("matrix_tools", "revert_all") | ("inspector_edit", "revert_all") => {
                let res = self.session.revert_all();
                self.apply_global_edit_result(res);
                true
            }
            ("hex_edit", "apply_word") => {
                let text = self.hex_edit_input.clone();
                let res = self.session.edit_hex_word_text(
                    self.hex_tools.address,
                    &text,
                    self.hex_tools.kind,
                    self.hex_tools.endian,
                    self.hex_tools.decimal,
                );
                self.apply_hex_result(res);
                true
            }
            ("hex_edit", "cancel_word") => {
                self.hex_edit_dirty = false;
                self.hex_feedback = None;
                self.refresh_edit_inputs();
                true
            }
            ("hex_edit", "revert_byte") => {
                let sz = self.hex_tools.kind.byte_size();
                let res = self.session.revert_hex_range(self.hex_tools.address, sz);
                self.apply_hex_result(res);
                true
            }
            ("scalar_hdr", "sc_revert") => {
                let res = self.session.revert_map(self.selected_map);
                self.apply_scalar_result(res);
                true
            }
            ("sc_stepper", "sc_minus") => {
                let sel = CellSelection {
                    row_start: 0,
                    row_end: 0,
                    col_start: 0,
                    col_end: 0,
                };
                let res = self.session.apply_map_selection_step(
                    self.selected_map,
                    sel,
                    -1.0,
                    super::DisplayMode::Eng,
                );
                self.apply_scalar_result(res);
                true
            }
            ("sc_stepper", "sc_plus") => {
                let sel = CellSelection {
                    row_start: 0,
                    row_end: 0,
                    col_start: 0,
                    col_end: 0,
                };
                let res = self.session.apply_map_selection_step(
                    self.selected_map,
                    sel,
                    1.0,
                    super::DisplayMode::Eng,
                );
                self.apply_scalar_result(res);
                true
            }
            ("sc_stepper", "sc_apply") => {
                let text = self.scalar_edit_input.clone();
                let res = self.session.edit_map_cell_text(
                    self.selected_map,
                    0,
                    0,
                    &text,
                    super::DisplayMode::Eng,
                );
                self.apply_scalar_result(res);
                true
            }
            ("bit_inner", "bit_toggle") => {
                if let Some(bit_idx) = item.and_then(|i| u8::try_from(i.checked_sub(1)?).ok()) {
                    let res = self.session.toggle_flag_bit(self.selected_map, bit_idx);
                    self.apply_scalar_result(res);
                    return true;
                }
                false
            }
            ("unsaved_actions", "stay_editing") => {
                self.pending_discard = None;
                self.pending_after_save = None;
                self.active_modal = None;
                self.modal_maximized = false;
                true
            }
            ("unsaved_actions", "save_as_continue") => {
                self.pending_after_save = self.pending_discard.take();
                self.file_feedback = None;
                self.active_modal = Some(ModalKind::ExportChecksum);
                true
            }
            ("up_footer", "up_verify_local") => {
                let raw = crate::updater_model::synthetic_up_to_date_manifest();
                let outcome = crate::updater_model::validate_local_manifest_and_payload(
                    raw.as_bytes(),
                    crate::updater_model::synthetic_payload_bytes(),
                    crate::updater_model::CURRENT_APP_VERSION,
                    crate::updater_model::DEFAULT_PREVIEW_CHANNEL,
                    crate::updater_model::MAX_SUPPORTED_PROJECT_SCHEMA,
                    crate::updater_model::TEST_ONLY_SYNTHETIC_PUBKEY_B64,
                );
                let msg = crate::updater_model::format_outcome(&outcome);
                self.updater_outcome = Some(outcome);
                self.push_toast(super::ToastSeverity::Info, msg);
                true
            }
            (_, "flash_write") => {
                if let Err(err) = crate::document::DocumentSession::reject_hardware_write() {
                    let fb = EditFeedback::err(err.to_string());
                    self.matrix_feedback = Some(fb.clone());
                    self.hex_feedback = Some(fb.clone());
                    self.scalar_feedback = Some(fb);
                }
                true
            }
            ("unsaved_actions", "discard_continue") => {
                if let Some(action) = self.pending_discard.take() {
                    let is_close = matches!(action, PendingDocumentAction::CloseMainWindow);
                    self.execute_document_transition(action);
                    if is_close {
                        ui.request_window_action(WindowAction::Close);
                    }
                    return true;
                }
                false
            }
            ("unsaved_actions", "revert_continue") => {
                let _ = self.session.revert_all();
                self.sync_sources();
                if let Some(action) = self.pending_discard.take() {
                    let is_close = matches!(action, PendingDocumentAction::CloseMainWindow);
                    self.execute_document_transition(action);
                    if is_close {
                        ui.request_window_action(WindowAction::Close);
                    }
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    pub(super) fn apply_global_edit_result(&mut self, res: Result<EditOutcome, EditError>) {
        match res {
            Ok(EditOutcome::Applied {
                changed_bytes,
                label,
                ..
            }) => {
                self.matrix_edit_dirty = false;
                self.hex_edit_dirty = false;
                let fb = EditFeedback::ok(format!("{label} ({changed_bytes} B)"));
                match self.active_tab {
                    PilotTab::Hex => self.hex_feedback = Some(fb),
                    _ => {
                        self.matrix_feedback = Some(fb.clone());
                        self.scalar_feedback = Some(fb);
                    }
                }
                self.sync_sources();
            }
            Ok(EditOutcome::NoOp) => {
                let fb = EditFeedback::ok("No change");
                self.matrix_feedback = Some(fb.clone());
                self.hex_feedback = Some(fb);
                self.refresh_edit_inputs();
            }
            Err(err) => {
                let fb = EditFeedback::err(err.to_string());
                match self.active_tab {
                    PilotTab::Hex => self.hex_feedback = Some(fb),
                    _ => {
                        self.matrix_feedback = Some(fb.clone());
                        self.scalar_feedback = Some(fb);
                    }
                }
            }
        }
    }

    /// Routes secondary reference-modal actions (`guide`, `glossary`, `autotune`).
    pub(super) fn handle_secondary_modal_action(
        &mut self,
        scope: &str,
        key: &str,
        item: Option<u64>,
    ) -> bool {
        match scope {
            "guide_side" | "g_mode_r" | "g_ch_row" | "guide_lang" | "guide_nav" => match key {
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
                                self.guide_mode = GuideMode::Guide;
                                return true;
                            }
                        }
                    }
                    false
                }
            },
            "glossary_cats" => match key {
                "gl_all" => {
                    self.glossary_category = GlossaryCategory::All;
                    true
                }
                "gl_fmt" => {
                    self.glossary_category = GlossaryCategory::Formats;
                    true
                }
                "gl_rev" => {
                    self.glossary_category = GlossaryCategory::Reverse;
                    true
                }
                "gl_edt" => {
                    self.glossary_category = GlossaryCategory::Editing;
                    true
                }
                "gl_ecu" => {
                    self.glossary_category = GlossaryCategory::Ecu;
                    true
                }
                _ => false,
            },
            "autotune_filters" => match key {
                "at_all" => {
                    self.autotune_filter = AutotuneFilter::All;
                    true
                }
                "at_elig" => {
                    self.autotune_filter = AutotuneFilter::Eligible;
                    true
                }
                "at_clamp" => {
                    self.autotune_filter = AutotuneFilter::Clamped;
                    true
                }
                "at_insuf" => {
                    self.autotune_filter = AutotuneFilter::Insufficient;
                    true
                }
                "at_ontgt" => {
                    self.autotune_filter = AutotuneFilter::OnTarget;
                    true
                }
                "at_sel_all" => {
                    self.autotune_selected_mask = 0b0001_1111;
                    true
                }
                "at_desel_all" => {
                    self.autotune_selected_mask = 0;
                    true
                }
                _ => false,
            },
            "autotune_rows" => {
                if key == "at_chk" {
                    if let Some(idx) = item.and_then(|i| usize::try_from(i.checked_sub(1)?).ok()) {
                        if idx < 5 {
                            self.autotune_selected_mask ^= 1u8 << idx;
                            return true;
                        }
                    }
                }
                false
            }
            _ => false,
        }
    }
}
