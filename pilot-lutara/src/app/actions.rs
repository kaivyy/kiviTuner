use lutara::{ElementId, Ui};

use super::*;

impl PilotApp {
    pub fn activate(&mut self, id: ElementId, ui: &mut Ui) -> bool {
        if let Some(next_offset) = ui.scroll_change(id) {
            let slot = match id.scope() {
                "exp_list" => &mut self.explorer_scroll_px,
                "insp_scroll" => &mut self.inspector_scroll_px,
                "scn_scroll" => &mut self.scanner_scroll_px,
                _ => return false,
            };
            *slot = next_offset.max(0);
            self.remember_view(ui);
            self.set_view(ui);
            return true;
        }
        if let Some(change) = ui.take_text_change(id) {
            if self.handle_parity_text_change(id.scope(), id.key(), &change.value) {
                self.remember_view(ui);
                self.set_view(ui);
                return true;
            }
            if let Some(handled) = self.handle_edit_text_change(id.scope(), id.key(), &change.value)
            {
                self.remember_view(ui);
                self.set_view(ui);
                return handled;
            }
            let field = match (id.scope(), id.key()) {
                ("explorer_query", "query") => &mut self.find_map,
                ("file_open_bar", "file_path") => &mut self.file_path_input,
                ("save_as_bar", "save_path") => &mut self.save_path_input,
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
            let is_explorer_query = (id.scope(), id.key()) == ("explorer_query", "query");
            *field = change.value.chars().take(96).collect();
            if is_explorer_query {
                self.explorer_scroll_px = 0;
            }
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
                self.modal_maximized = false;
                true
            }
            "win_controls" => {
                match key {
                    "close" => {
                        if !self.request_document_transition(PendingDocumentAction::CloseMainWindow)
                        {
                            self.pending_window_action = None;
                            ui.request_window_action(lutara::WindowAction::Close);
                        }
                    }
                    "minimize" => ui.request_window_action(lutara::WindowAction::Minimize),
                    "maximize" => ui.request_window_action(lutara::WindowAction::ToggleMaximize),
                    _ => return false,
                }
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
                    self.handle_file_action(scope, key, id.item())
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
                    self.persist_workspace();
                    true
                }
                _ => false,
            },
            "vb_outer" if key == "popout_workspace" => {
                if self.document.has_rom() {
                    let dv = DetachedView::for_workspace_mode(self.workspace_mode);
                    self.pending_window_request = Some(lutara::WindowRequest::Open(dv.window_id()));
                    true
                } else {
                    false
                }
            }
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
                    self.request_document_transition(PendingDocumentAction::LoadDocument(
                        Document::Defined,
                    ));
                    true
                }
                "load_rom" => {
                    self.request_document_transition(PendingDocumentAction::LoadDocument(
                        Document::Rom,
                    ));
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
                    self.explorer_scroll_px = 0;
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
                "expand_all" => {
                    self.collapsed_categories.clear();
                    self.explorer_scroll_px = 0;
                    true
                }
                "collapse_all" => {
                    let cats = self.unique_categories();
                    self.collapsed_categories = cats.into_iter().map(|(_, n, _)| n).collect();
                    self.explorer_scroll_px = 0;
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
                    if key == "cat_toggle" {
                        let cats = self.unique_categories();
                        if let Some((_, name, _)) = cats.get(idx) {
                            if !self.collapsed_categories.remove(name) {
                                self.collapsed_categories.insert(name.clone());
                            }
                            self.explorer_scroll_px = 0;
                            true
                        } else {
                            false
                        }
                    } else if key == "map" && idx < self.session.defs.len() {
                        if self.selected_map != idx {
                            self.selected_map = idx;
                            self.matrix_focused_cell = (0, 0);
                            self.matrix_selection = None;
                            self.matrix_edit_dirty = false;
                            self.matrix_feedback = None;
                            self.scalar_feedback = None;
                            self.force_scalar_grid = false;
                            self.grid_state = None;
                            self.scroll_explorer_to_selected();
                            self.refresh_edit_inputs();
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
                    self.matrix_edit_dirty = false;
                    self.refresh_edit_inputs();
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
                "compact_toggle" => {
                    self.matrix_compact = !self.matrix_compact;
                    true
                }
                "fit_toggle" => {
                    self.matrix_fit = !self.matrix_fit;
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
                _ => {
                    self.handle_file_action(scope, key, id.item())
                        || self.handle_edit_action(scope, key, id.item(), ui)
                }
            },
            "surface_hud" | "surface_cam_pop" | "surface_opt_pop" | "op_modes" | "op_ov"
            | "op_pal1" | "op_pal2" | "op_z" | "surface_zoom" => {
                use crate::surface3d::{CameraPreset, Surface3DPopover};
                use crate::theme::HeatmapPalette;
                match key {
                    "pan_mode" => {
                        self.surface_3d.pan_mode = !self.surface_3d.pan_mode;
                        true
                    }
                    "cam_menu" => {
                        self.surface_3d.popover =
                            if self.surface_3d.popover == Some(Surface3DPopover::Camera) {
                                None
                            } else {
                                Some(Surface3DPopover::Camera)
                            };
                        true
                    }
                    "opt_menu" => {
                        self.surface_3d.popover =
                            if self.surface_3d.popover == Some(Surface3DPopover::Layers) {
                                None
                            } else {
                                Some(Surface3DPopover::Layers)
                            };
                        true
                    }
                    "iso" => {
                        self.surface_3d.apply_preset(CameraPreset::Iso);
                        self.surface_3d.popover = None;
                        true
                    }
                    "top" => {
                        self.surface_3d.apply_preset(CameraPreset::Top);
                        self.surface_3d.popover = None;
                        true
                    }
                    "front" => {
                        self.surface_3d.apply_preset(CameraPreset::Front);
                        self.surface_3d.popover = None;
                        true
                    }
                    "side" => {
                        self.surface_3d.apply_preset(CameraPreset::Side);
                        self.surface_3d.popover = None;
                        true
                    }
                    "mode_shaded" => {
                        self.surface_3d.render_mode = SurfaceRenderMode::Shaded;
                        true
                    }
                    "mode_smooth" => {
                        self.surface_3d.render_mode = SurfaceRenderMode::Smooth;
                        true
                    }
                    "mode_wire" => {
                        self.surface_3d.render_mode = SurfaceRenderMode::Wireframe;
                        true
                    }
                    "toggle_cage" => {
                        self.surface_3d.show_cage = !self.surface_3d.show_cage;
                        true
                    }
                    "toggle_ghost" => {
                        self.surface_3d.show_ghost = !self.surface_3d.show_ghost;
                        true
                    }
                    "toggle_scale" => {
                        self.surface_3d.show_color_scale = !self.surface_3d.show_color_scale;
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
                    "z_dec" => {
                        self.surface_3d.adjust_elevation(-0.2);
                        true
                    }
                    "z_inc" => {
                        self.surface_3d.adjust_elevation(0.2);
                        true
                    }
                    "zoom_in" => {
                        self.surface_3d.zoom_by(1.15);
                        true
                    }
                    "zoom_out" => {
                        self.surface_3d.zoom_by(0.85);
                        true
                    }
                    "reset" => {
                        self.surface_3d.reset_camera();
                        self.surface_3d.popover = None;
                        true
                    }
                    _ => false,
                }
            }
            "hex_display" | "hex_nav" => {
                let old_offset = self.hex_tools.address;
                if self.hex_tools.navigate(key, self.session.shadow()) {
                    if matches!(key, "goto" | "search")
                        && (self.hex_tools.address != old_offset
                            || matches!(self.hex_tools.message, "" | "Match"))
                    {
                        self.hex_state = None;
                    }
                    self.hex_edit_dirty = false;
                    self.refresh_edit_inputs();
                    true
                } else {
                    false
                }
            }
            "wave_tools" => self.waveform.change(key, self.session.shadow().len()),
            "memory_filters" | "memory_rows" => {
                if let Some(idx) = id
                    .item()
                    .and_then(|i| usize::try_from(i.checked_sub(1)?).ok())
                {
                    if let Some(seg) = crate::memory_map::compute_segments(&self.session).get(idx) {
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
            | "inspector_ver_2"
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
                    self.open_map_properties_editor(false);
                    true
                }
                "view_hex" => {
                    if let Some(d) = self.session.defs.get(self.selected_map) {
                        let addr = d.address;
                        self.jump_hex(addr);
                    }
                    true
                }
                "diff_modal" => {
                    self.active_modal = Some(ModalKind::BinDiff);
                    true
                }
                _ => {
                    if self.handle_domain_action(scope, key, id.item()) {
                        return true;
                    }
                    if let Some(idx) = id
                        .item()
                        .and_then(|i| usize::try_from(i.checked_sub(1)?).ok())
                    {
                        let list = match self.diff_source {
                            DiffSourceMode::SessionShadow => self.session.diff_clusters(),
                            DiffSourceMode::DonorFixture => &self.fixture.diff_clusters,
                        };
                        if let Some(cl) = list.get(idx) {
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
                        let addr_opt = self
                            .domain
                            .scanner_results
                            .get(idx)
                            .map(|c| c.address)
                            .or_else(|| self.fixture.scan_candidates.get(idx).map(|c| c.address));
                        if let Some(addr) = addr_opt {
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
            "modal_controls" => match key {
                "close" | "minimize" => {
                    self.active_modal = None;
                    self.modal_maximized = false;
                    true
                }
                "maximize" => {
                    self.modal_maximized = !self.modal_maximized;
                    true
                }
                _ => false,
            },
            "modal_chrome" | "modal_footer_close" => match key {
                "close" => {
                    self.active_modal = None;
                    self.modal_maximized = false;
                    true
                }
                "popout" => {
                    if let Some(win_id) = self.active_modal.and_then(ModalKind::tool_window_id) {
                        self.active_modal = None;
                        self.modal_maximized = false;
                        self.pending_window_request = Some(lutara::WindowRequest::Open(win_id));
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            },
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
                    let (list, _, _, _) = self.compute_bindiff_view();
                    if let Some(cl) = list.get(idx) {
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
            "guide_controls" | "guide_side" | "g_mode_r" | "g_ch_row" | "guide_lang"
            | "guide_nav" | "glossary_cats" | "autotune_filters" | "autotune_rows" => {
                self.handle_secondary_modal_action(scope, key, id.item())
            }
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
            _ => {
                self.handle_parity_action(scope, key, ui)
                    || self.handle_domain_action(scope, key, id.item())
                    || self.handle_file_action(scope, key, id.item())
                    || self.handle_edit_action(scope, key, id.item(), ui)
            }
        };

        if handled {
            self.set_view(ui);
        }
        handled
    }
}
