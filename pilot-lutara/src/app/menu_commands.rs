use super::*;

impl PilotApp {
    pub(super) fn handle_tab_action(&mut self, key: &str, item: Option<u64>) -> bool {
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
            "pin_tab" => {
                if let Some(idx) = item.and_then(|i| usize::try_from(i.checked_sub(1)?).ok()) {
                    if let Some(&tab) = self.open_views.get(idx) {
                        if let Some(pos) = self.pinned_views.iter().position(|v| *v == tab) {
                            self.pinned_views.remove(pos);
                        } else {
                            self.pinned_views.push(tab);
                        }
                        return true;
                    }
                }
                false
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

    pub(super) fn handle_menu_command(&mut self, key: &str) -> bool {
        self.open_menu = None;
        if let Some(rest) = key.strip_prefix("cmd_map_") {
            if let Ok(idx) = rest.parse::<usize>() {
                if idx < self.session.defs.len() && self.document.has_defs() {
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
                self.request_document_transition(PendingDocumentAction::LoadDocument(
                    Document::Defined,
                ));
                true
            }
            "load_rom" => {
                self.active_modal = None;
                self.request_document_transition(PendingDocumentAction::LoadDocument(
                    Document::Rom,
                ));
                true
            }
            "close_active_rom" => {
                self.active_modal = None;
                let id = self.session.doc_id;
                self.request_document_transition(PendingDocumentAction::CloseDoc(id));
                true
            }
            "close_other_roms" => {
                self.active_modal = None;
                self.request_document_transition(PendingDocumentAction::CloseOtherDocs);
                true
            }
            "close_rom" => {
                self.active_modal = None;
                self.request_document_transition(PendingDocumentAction::LoadDocument(
                    Document::Empty,
                ));
                true
            }
            "cmd_reset_session" => {
                self.active_modal = None;
                self.request_document_transition(PendingDocumentAction::ResetSession);
                true
            }
            "cmd_undo" => {
                let res = self.session.undo();
                self.apply_global_edit_result(res);
                true
            }
            "cmd_redo" => {
                let res = self.session.redo();
                self.apply_global_edit_result(res);
                true
            }
            "cmd_revert_map" => {
                let res = self.session.revert_map(self.selected_map);
                self.apply_matrix_result(res);
                true
            }
            "cmd_revert_all" => {
                let res = self.session.revert_all();
                self.apply_global_edit_result(res);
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
                self.persist_workspace();
                true
            }
            "toggle_inspector" => {
                self.right_dock = if self.right_dock == RightDock::Inspector {
                    RightDock::None
                } else {
                    RightDock::Inspector
                };
                self.persist_workspace();
                true
            }
            "toggle_scanner" => {
                self.right_dock = if self.right_dock == RightDock::Scanner {
                    RightDock::None
                } else {
                    RightDock::Scanner
                };
                self.persist_workspace();
                true
            }
            "cmd_reset_layout" => {
                self.reset_workspace_layout();
                self.active_modal = None;
                true
            }
            "toggle_theme" => {
                self.dark_mode = !self.dark_mode;
                self.active_modal = None;
                self.persist_workspace();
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
                self.open_map_properties_editor(false);
                true
            }
            "new_map" => {
                self.open_map_properties_editor(true);
                true
            }
            "open_preferences" => {
                self.active_modal = Some(ModalKind::Preferences);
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
            "open_autotune" => {
                self.active_modal = Some(ModalKind::Autotune);
                true
            }
            "open_updater" => {
                self.active_modal = Some(ModalKind::Updater);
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
                        if idx < self.session.defs.len() {
                            self.category_filter = Some(idx);
                            return true;
                        }
                    }
                }
                false
            }
        }
    }
}
