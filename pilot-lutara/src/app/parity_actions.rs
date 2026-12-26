//! Stage E & F action handlers: Preferences, Toast notifications, Axis editing,
//! editable Map Properties / New Map, Workbench live offline tools, AFR Auto-Tune,
//! JEDEC silicon lookup, TSV clipboard, and Phase 6B-6A simulated hardware controls.

use std::collections::VecDeque;

use kivi_core::types::{DType, Endian};
use kivi_defs::map_ops::SelectionEditOp;
use kivi_defs::model::{MapDef, MapKind, Scaling};
use lutara::{Key, Ui};

use super::{Document, EditFeedback, ModalKind, PilotApp, PilotTab};
use crate::file_save::write_bytes_atomic;
use crate::formats_import::{export_defs_to_json_atomic, export_defs_to_xdf_atomic};
use crate::hw_sim::{SimFault, SimTelemetryTick, TransportKind};
use crate::offline_tools::{
    analyze_autotune_offline, decode_vin_iso3779, format_selection_tsv, lookup_jedec_silicon,
    parse_selection_tsv, run_auto_port_summary, run_dtc_scan, run_ecu_fingerprint,
    run_similarity_lookup, AutotuneReport,
};
use crate::theme::HeatmapPalette;
use crate::xdf_import::validate_and_dedup_maps;

/// Toast severity shown in the global dismissible notification strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastSeverity {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct ToastMessage {
    pub severity: ToastSeverity,
    pub text: String,
}

/// Editable draft metadata for Map Properties and Create New Map.
#[derive(Clone, Debug)]
pub struct MapPropsDraft {
    pub creating_new: bool,
    pub name: String,
    pub category: String,
    pub address_hex: String,
    pub rows: String,
    pub cols: String,
    pub dtype: DType,
    pub endian: Endian,
    pub equation: String,
    pub unit: String,
    pub decimals: String,
    pub feedback: Option<EditFeedback>,
}

impl MapPropsDraft {
    pub fn from_def(def: &MapDef) -> Self {
        Self {
            creating_new: false,
            name: def.name.clone(),
            category: def.category.clone(),
            address_hex: format!("0x{:04X}", def.address),
            rows: def.rows.to_string(),
            cols: def.cols.to_string(),
            dtype: def.dtype,
            endian: def.endian,
            equation: def.scaling.equation.clone(),
            unit: def.scaling.unit.clone(),
            decimals: def.scaling.decimals.to_string(),
            feedback: None,
        }
    }

    pub fn new_blank() -> Self {
        Self {
            creating_new: true,
            name: "New Calibration Table".to_owned(),
            category: "Custom".to_owned(),
            address_hex: "0x0100".to_owned(),
            rows: "4".to_owned(),
            cols: "4".to_owned(),
            dtype: DType::U16,
            endian: Endian::Big,
            equation: "X * 0.1".to_owned(),
            unit: "unit".to_owned(),
            decimals: "2".to_owned(),
            feedback: None,
        }
    }
}

/// Consolidated Stage E/F state attached to `PilotApp` (keeps `app/mod.rs` compact).
pub struct ParityState {
    pub toast: Option<ToastMessage>,
    pub axis_index_input: String,
    pub axis_value_input: String,
    pub axis_is_y: bool,
    pub map_draft: MapPropsDraft,
    pub clipboard_tsv: String,
    pub autotune_report: Option<AutotuneReport>,
    pub ecu_tools_summary: String,
    pub sim_result_summary: String,
    pub jedec_result: String,
    pub confirm_checksum_repair: bool,
    pub hw_sim: crate::hw_sim::SimulatedTransport,
    pub last_sim_tick: Option<SimTelemetryTick>,
    pub datalog_recording: bool,
    pub datalog_frames: VecDeque<SimTelemetryTick>,
    pub datalog_status: String,
}

pub const MAX_DATALOG_FRAMES: usize = 512;

impl Default for ParityState {
    fn default() -> Self {
        Self {
            toast: None,
            axis_index_input: "0".to_owned(),
            axis_value_input: String::new(),
            axis_is_y: false,
            map_draft: MapPropsDraft::new_blank(),
            clipboard_tsv: String::new(),
            autotune_report: None,
            ecu_tools_summary: "Click Identify ROM, Scan DTCs, or Decode VIN.".to_owned(),
            sim_result_summary: "Click Search Similar or Run Auto-Port.".to_owned(),
            jedec_result: String::new(),
            confirm_checksum_repair: true,
            hw_sim: crate::hw_sim::SimulatedTransport::default(),
            last_sim_tick: None,
            datalog_recording: false,
            datalog_frames: VecDeque::new(),
            datalog_status: "Idle (bounded 512-frame offline buffer)".to_owned(),
        }
    }
}

impl PilotApp {
    pub fn push_toast(&mut self, severity: ToastSeverity, text: impl Into<String>) {
        self.parity.toast = Some(ToastMessage {
            severity,
            text: text.into().chars().take(128).collect(),
        });
    }

    pub fn open_map_properties_editor(&mut self, create_new: bool) {
        if create_new || !self.document.has_defs() {
            self.parity.map_draft = MapPropsDraft::new_blank();
        } else if let Some(def) = self.session.defs.get(self.selected_map) {
            self.parity.map_draft = MapPropsDraft::from_def(def);
        }
        self.active_modal = Some(ModalKind::MapProperties);
    }

    pub fn commit_map_properties_draft(&mut self) -> Result<(), String> {
        if !self.document.has_rom() {
            return Err("Open a ROM before saving map definitions".to_owned());
        }
        let d = self.parity.map_draft.clone();
        let name = d.name.trim().to_owned();
        if name.is_empty() {
            return Err("Map name cannot be empty".to_owned());
        }
        let addr_clean = d
            .address_hex
            .trim()
            .trim_start_matches("0x")
            .trim_start_matches("0X");
        let address = usize::from_str_radix(addr_clean, 16)
            .map_err(|_| format!("Invalid hex address '{}'", d.address_hex))?;
        let rows = d
            .rows
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&v| (1..=512).contains(&v))
            .ok_or_else(|| "Rows must be 1..=512".to_owned())?;
        let cols = d
            .cols
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&v| (1..=512).contains(&v))
            .ok_or_else(|| "Cols must be 1..=512".to_owned())?;
        let decimals = d
            .decimals
            .trim()
            .parse::<u8>()
            .ok()
            .filter(|&v| v <= 6)
            .ok_or_else(|| "Decimals must be 0..=6".to_owned())?;
        let span = rows
            .checked_mul(cols)
            .and_then(|n| n.checked_mul(d.dtype.byte_size()))
            .ok_or_else(|| "Map dimensions overflow".to_owned())?;
        let end = address
            .checked_add(span)
            .ok_or_else(|| "Map end offset overflows".to_owned())?;
        if end > self.session.shadow().len() {
            return Err(format!(
                "Map [0x{address:X}..0x{end:X}] exceeds ROM size 0x{:X}",
                self.session.shadow().len()
            ));
        }
        let eq = if d.equation.trim().is_empty() {
            "X".to_owned()
        } else {
            d.equation.trim().to_owned()
        };
        let test_val = kivi_defs::expr::evaluate_scaling(&eq, 10.0)
            .map_err(|e| format!("Invalid scaling equation: {e}"))?;
        if !test_val.is_finite() {
            return Err("Scaling equation returned non-finite value".to_owned());
        }
        let kind = if rows == 1 && cols == 1 {
            MapKind::Constant
        } else if rows == 1 {
            MapKind::Function
        } else {
            MapKind::Table
        };
        let mut defs = self.session.defs.clone();
        if d.creating_new || self.selected_map >= defs.len() {
            let new_def = MapDef {
                id: format!("custom_{}_{address:X}", defs.len() + 1),
                name: name.clone(),
                category: if d.category.trim().is_empty() {
                    "Custom".to_owned()
                } else {
                    d.category.trim().to_owned()
                },
                address,
                rows,
                cols,
                dtype: d.dtype,
                endian: d.endian,
                scaling: Scaling {
                    equation: eq,
                    unit: d.unit.trim().to_owned(),
                    decimals,
                },
                kind,
                origin: Some("custom".to_owned()),
                read_only: false,
                ..MapDef::default()
            };
            defs.push(new_def);
            let mut report = crate::xdf_import::XdfValidationReport::default();
            let validated = validate_and_dedup_maps(defs, self.session.shadow().len(), &mut report);
            let idx = validated.len().saturating_sub(1);
            self.session.replace_definitions(validated, Some(report));
            self.document = Document::Defined;
            self.selected_map = idx;
            self.push_toast(ToastSeverity::Success, format!("Created map '{name}'"));
        } else {
            let m = &mut defs[self.selected_map];
            m.name = name.clone();
            m.category = if d.category.trim().is_empty() {
                "Custom".to_owned()
            } else {
                d.category.trim().to_owned()
            };
            m.address = address;
            m.rows = rows;
            m.cols = cols;
            m.dtype = d.dtype;
            m.endian = d.endian;
            m.scaling.equation = eq;
            m.scaling.unit = d.unit.trim().to_owned();
            m.scaling.decimals = decimals;
            m.kind = kind;
            m.read_only = false;
            let mut report = crate::xdf_import::XdfValidationReport::default();
            let validated = validate_and_dedup_maps(defs, self.session.shadow().len(), &mut report);
            self.session.replace_definitions(validated, Some(report));
            self.push_toast(ToastSeverity::Success, format!("Updated map '{name}'"));
        }
        self.sync_sources();
        self.refresh_edit_inputs();
        self.parity.map_draft.creating_new = false;
        self.parity.map_draft.feedback = Some(EditFeedback::ok("Saved definition offline"));
        Ok(())
    }

    pub fn run_autotune_reanalyze(&mut self) {
        let rep = analyze_autotune_offline(&self.session, self.selected_map);
        let msg = format!(
            "Auto-Tune analyzed {} frames ({} valid, {} eligible)",
            rep.scanned_frames, rep.valid_frames, rep.eligible_count
        );
        self.parity.autotune_report = Some(rep);
        self.push_toast(ToastSeverity::Info, msg);
    }

    pub fn copy_matrix_selection_tsv(&mut self) -> Result<String, String> {
        let sel = self.active_matrix_selection();
        let tsv = format_selection_tsv(&self.session, self.selected_map, sel)?;
        self.parity.clipboard_tsv = tsv.clone();
        self.push_toast(
            ToastSeverity::Success,
            format!(
                "Copied {}x{} selection as TSV",
                sel.row_end - sel.row_start + 1,
                sel.col_end - sel.col_start + 1
            ),
        );
        Ok(tsv)
    }

    pub fn paste_matrix_selection_tsv(&mut self, tsv: &str) -> Result<(), String> {
        let rows = parse_selection_tsv(tsv)?;
        let (r0, c0) = self.matrix_focused_cell;
        let mut applied = 0usize;
        for (dr, rvals) in rows.iter().enumerate() {
            for (dc, &v) in rvals.iter().enumerate() {
                let res = self.session.edit_map_cell_text(
                    self.selected_map,
                    r0 + dr,
                    c0 + dc,
                    &format!("{v}"),
                    super::DisplayMode::Eng,
                );
                if let Err(err) = res {
                    return Err(err.to_string());
                }
                applied += 1;
            }
        }
        self.sync_sources();
        self.refresh_edit_inputs();
        self.push_toast(
            ToastSeverity::Success,
            format!("Pasted {applied} TSV cell(s) offline"),
        );
        Ok(())
    }

    pub(crate) fn handle_parity_text_change(&mut self, scope: &str, key: &str, val: &str) -> bool {
        let v: String = val.chars().take(128).collect();
        match (scope, key) {
            ("matrix_edit", "axis_idx") => self.parity.axis_index_input = v,
            ("matrix_edit", "axis_val") => self.parity.axis_value_input = v,
            ("mp_edit", "name") => self.parity.map_draft.name = v,
            ("mp_edit", "category") => self.parity.map_draft.category = v,
            ("mp_edit", "address") => self.parity.map_draft.address_hex = v,
            ("mp_edit", "rows") => self.parity.map_draft.rows = v,
            ("mp_edit", "cols") => self.parity.map_draft.cols = v,
            ("mp_edit", "equation") => self.parity.map_draft.equation = v,
            ("mp_edit", "unit") => self.parity.map_draft.unit = v,
            ("mp_edit", "decimals") => self.parity.map_draft.decimals = v,
            ("fl_term_bar", "term_cmd") => self.parity.hw_sim.terminal_input = v,
            _ => return false,
        }
        true
    }

    pub(crate) fn handle_global_shortcut(&mut self, key: Key) -> bool {
        match key {
            Key::Undo if self.active_modal.is_none() => {
                let res = self.session.undo();
                self.apply_global_edit_result(res);
                true
            }
            Key::Redo if self.active_modal.is_none() => {
                let res = self.session.redo();
                self.apply_global_edit_result(res);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn handle_command_shortcut(&mut self, cmd: &str) -> bool {
        if self.active_modal.is_some() && cmd != "escape" {
            return false;
        }
        match cmd {
            "open" | "import" => {
                self.active_modal = Some(ModalKind::SmartOpen);
                true
            }
            "save" | "save_as" if self.document.has_rom() => {
                self.active_modal = Some(ModalKind::ExportChecksum);
                true
            }
            "search" => {
                self.explorer_open = true;
                true
            }
            "toggle_explorer" => {
                self.explorer_open = !self.explorer_open;
                self.persist_workspace();
                true
            }
            "preferences" => {
                self.active_modal = Some(ModalKind::Preferences);
                true
            }
            "palette" => {
                self.active_modal = Some(ModalKind::CommandPalette);
                true
            }
            "help" => {
                self.active_modal = Some(ModalKind::Shortcuts);
                true
            }
            "undo" => {
                let res = self.session.undo();
                self.apply_global_edit_result(res);
                true
            }
            "redo" => {
                let res = self.session.redo();
                self.apply_global_edit_result(res);
                true
            }
            "escape" => {
                if self.active_modal.take().is_some() {
                    self.modal_maximized = false;
                    true
                } else {
                    self.open_menu.take().is_some()
                }
            }
            _ => false,
        }
    }

    /// Polls active simulator operations cleanly (zero idle wakeups when disconnected).
    pub fn poll_hw_sim(&mut self) -> bool {
        if !self.parity.hw_sim.state.is_busy() && !self.parity.hw_sim.has_worker() {
            return false;
        }
        self.parity.hw_sim.poll()
    }

    pub(crate) fn handle_parity_action(&mut self, scope: &str, key: &str, _ui: &mut Ui) -> bool {
        match (scope, key) {
            ("toast_bar", "toast_dismiss") => {
                self.parity.toast = None;
                true
            }
            ("matrix_edit", "axis_toggle_xy") => {
                self.parity.axis_is_y = !self.parity.axis_is_y;
                true
            }
            ("matrix_edit", "axis_apply") => {
                let idx = self.parity.axis_index_input.trim().parse::<usize>().ok();
                let val = self.parity.axis_value_input.trim().parse::<f64>().ok();
                match (idx, val) {
                    (Some(i), Some(v)) => {
                        let res = self.session.edit_axis_breakpoint(
                            self.selected_map,
                            self.parity.axis_is_y,
                            i,
                            v,
                        );
                        self.apply_matrix_result(res);
                        if let Some(ref fb) = self.matrix_feedback {
                            self.push_toast(
                                if fb.is_error {
                                    ToastSeverity::Error
                                } else {
                                    ToastSeverity::Success
                                },
                                fb.message.clone(),
                            );
                        }
                    }
                    _ => self.push_toast(ToastSeverity::Error, "Enter numeric axis index & value"),
                }
                true
            }
            ("mp_edit", "mp_cycle_dtype") => {
                self.parity.map_draft.dtype = match self.parity.map_draft.dtype {
                    DType::U8 => DType::I8,
                    DType::I8 => DType::U16,
                    DType::U16 => DType::I16,
                    DType::I16 => DType::U32,
                    DType::U32 => DType::I32,
                    DType::I32 => DType::F32,
                    _ => DType::U8,
                };
                true
            }
            ("mp_edit", "mp_toggle_endian") => {
                self.parity.map_draft.endian = match self.parity.map_draft.endian {
                    Endian::Big => Endian::Little,
                    Endian::Little => Endian::Big,
                };
                true
            }
            ("mp_btns", "mp_save") => {
                if let Err(err) = self.commit_map_properties_draft() {
                    self.parity.map_draft.feedback = Some(EditFeedback::err(err.clone()));
                    self.push_toast(ToastSeverity::Error, err);
                }
                true
            }
            ("mp_btns", "mp_new") => {
                self.open_map_properties_editor(true);
                true
            }
            ("explorer_header", "new_map") => {
                self.open_map_properties_editor(true);
                true
            }
            ("pref_theme_btns", "pref_dark") => {
                self.dark_mode = true;
                self.persist_workspace();
                true
            }
            ("pref_theme_btns", "pref_light") => {
                self.dark_mode = false;
                self.persist_workspace();
                true
            }
            ("pref_pal_btns", k) => {
                self.palette = match k {
                    "pal_thermal" => HeatmapPalette::Thermal,
                    "pal_spectrum" => HeatmapPalette::Spectrum,
                    "pal_mono" => HeatmapPalette::Monochrome,
                    _ => HeatmapPalette::Classic,
                };
                self.persist_workspace();
                true
            }
            ("pref_mode_btns", k) => {
                self.display_mode = match k {
                    "dm_raw" => super::DisplayMode::RawDec,
                    "dm_hex" => super::DisplayMode::RawHex,
                    "dm_delta" => super::DisplayMode::Delta,
                    _ => super::DisplayMode::Eng,
                };
                self.refresh_edit_inputs();
                self.persist_workspace();
                true
            }
            ("pref_cs_confirm", "pref_toggle_cs_confirm") => {
                self.parity.confirm_checksum_repair = !self.parity.confirm_checksum_repair;
                if !self.parity.confirm_checksum_repair {
                    self.domain.checksum_repair_armed = None;
                }
                self.persist_workspace();
                true
            }
            ("pref_actions", "pref_prune") => {
                let removed = self.prune_missing_recents();
                self.push_toast(
                    ToastSeverity::Info,
                    format!("Pruned {removed} missing recent file(s)"),
                );
                true
            }
            ("pref_actions", "pref_reset_layout") => {
                self.reset_workspace_layout();
                self.push_toast(ToastSeverity::Success, "Workspace layout reset to defaults");
                true
            }
            ("at_trail", "at_reanalyze") => {
                self.run_autotune_reanalyze();
                true
            }
            ("cat_jedec", "jedec_lk") => {
                match lookup_jedec_silicon(&self.jedec_mfr, &self.jedec_dev) {
                    Ok(msg) => {
                        self.parity.jedec_result = msg.clone();
                        self.push_toast(ToastSeverity::Success, msg);
                    }
                    Err(err) => {
                        self.parity.jedec_result = err.clone();
                        self.push_toast(ToastSeverity::Warning, err);
                    }
                }
                true
            }
            ("wb_exp_btns", "ex_xdf") => {
                let dest = std::env::temp_dir().join("kivituner-export-defs.xdf");
                match export_defs_to_xdf_atomic(
                    &dest,
                    self.session.source_path.as_deref(),
                    &self.session.name,
                    &self.session.defs,
                    true,
                ) {
                    Ok(n) => self.push_toast(
                        ToastSeverity::Success,
                        format!("Exported {} B XDF offline", n),
                    ),
                    Err(e) => self.push_toast(ToastSeverity::Error, e.to_string()),
                }
                true
            }
            ("wb_exp_btns", "ex_json") => {
                let dest = std::env::temp_dir().join("kivituner-export-defs.json");
                match export_defs_to_json_atomic(
                    &dest,
                    self.session.source_path.as_deref(),
                    &self.session.defs,
                    true,
                ) {
                    Ok(n) => self.push_toast(
                        ToastSeverity::Success,
                        format!("Exported {} B JSON offline", n),
                    ),
                    Err(e) => self.push_toast(ToastSeverity::Error, e.to_string()),
                }
                true
            }
            ("op_row", "apply_ed") => {
                let delta = self.workbench.edit_delta.parse::<f64>().unwrap_or(0.0);
                let op = match self.workbench.edit_op {
                    1 => SelectionEditOp::ScalePercent(delta),
                    2 => SelectionEditOp::SetAbsolute(delta),
                    _ => SelectionEditOp::AddDelta(delta),
                };
                let sel = self.active_matrix_selection();
                let res = self
                    .session
                    .apply_map_selection_op(self.selected_map, sel, op);
                self.apply_matrix_result(res);
                self.push_toast(ToastSeverity::Info, "Applied bulk op to shadow RAM");
                true
            }
            ("wb_ops", "interp") => {
                let sel = self.active_matrix_selection();
                let res = self
                    .session
                    .apply_map_selection_interpolate(self.selected_map, sel);
                self.apply_matrix_result(res);
                true
            }
            ("op_row", "copy_tsv") => {
                if let Err(e) = self.copy_matrix_selection_tsv() {
                    self.push_toast(ToastSeverity::Error, e);
                }
                true
            }
            ("op_row", "paste_tsv") => {
                let tsv = self.parity.clipboard_tsv.clone();
                if let Err(e) = self.paste_matrix_selection_tsv(&tsv) {
                    self.push_toast(ToastSeverity::Error, e);
                }
                true
            }
            ("port_f", "run_port") => {
                let target = self
                    .other_docs
                    .first()
                    .map(|d| d.shadow().as_slice().to_vec())
                    .unwrap_or_else(|| self.fixture.modified.as_slice().to_vec());
                let min_r = self.workbench.sim_pearson.parse::<f64>().unwrap_or(0.9);
                let max_n = self.workbench.sim_nrmse.parse::<f64>().unwrap_or(0.2);
                let summary = if self.workbench.sim_cross_rom {
                    run_auto_port_summary(
                        self.session.original().as_slice(),
                        &self.session.defs,
                        &target,
                        min_r,
                        max_n,
                    )
                } else if let Some(def) = self.session.defs.get(self.selected_map) {
                    run_similarity_lookup(
                        self.session.original().as_slice(),
                        &target,
                        def,
                        min_r,
                        max_n,
                    )
                } else {
                    "Load definitions before similarity search".to_owned()
                };
                self.parity.sim_result_summary = summary.clone();
                self.push_toast(ToastSeverity::Info, summary);
                true
            }
            ("fp_b", "id_rom") => {
                let (_, summary) = run_ecu_fingerprint(self.session.shadow().as_slice());
                self.parity.ecu_tools_summary = summary.clone();
                self.push_toast(ToastSeverity::Info, summary);
                true
            }
            ("fp_b", "scan_dtc") => {
                let (_, summary) = run_dtc_scan(self.session.shadow().as_slice());
                self.parity.ecu_tools_summary = summary.clone();
                self.push_toast(ToastSeverity::Info, summary);
                true
            }
            ("fp_vin", "dec_vin") => {
                let msg = match decode_vin_iso3779(&self.workbench.vin_input) {
                    Ok(s) => s,
                    Err(e) => e,
                };
                self.parity.ecu_tools_summary = msg.clone();
                self.push_toast(ToastSeverity::Info, msg);
                true
            }
            ("wb_scan_run", "run_scan") => {
                if !self.document.has_rom() {
                    self.push_toast(ToastSeverity::Warning, "Open a ROM before scanning");
                    return true;
                }
                let rom = self.session.shadow().as_slice().to_vec();
                self.domain
                    .scanner_worker
                    .start_scan(self.scanner_tab, 70, rom);
                self.push_toast(ToastSeverity::Info, "Started bounded offline scan");
                true
            }
            ("fl_sim_faults", fk) => {
                if let Some(f) = SimFault::ALL.into_iter().find(|f| f.key() == fk) {
                    self.parity.hw_sim.fault = f;
                    return true;
                }
                false
            }
            ("fl_c1_b", "sim_connect") | ("tel_sim_btns", "sim_connect") => {
                let sz = self.session.shadow().len().max(65_536);
                self.parity.hw_sim.transport = TransportKind::SimulatorBench;
                if let Err(e) = self.parity.hw_sim.connect_simulator(sz) {
                    self.push_toast(ToastSeverity::Error, e.to_string());
                } else {
                    self.push_toast(ToastSeverity::Info, "Connecting offline simulator...");
                }
                true
            }
            ("fl_c1_b", "sim_disconnect") | ("tel_sim_btns", "sim_disconnect") => {
                self.parity.hw_sim.disconnect();
                self.parity.last_sim_tick = None;
                self.parity.datalog_recording = false;
                self.push_toast(ToastSeverity::Info, "Simulator disconnected");
                true
            }
            ("fl_c1_b", "sim_cancel") => {
                self.parity.hw_sim.cancel_active();
                self.push_toast(ToastSeverity::Warning, "Simulator operation cancelled");
                true
            }
            ("tel_sim_btns", "sim_step") => {
                match self.parity.hw_sim.step_telemetry() {
                    Ok(tick) => {
                        self.parity.last_sim_tick = Some(tick);
                        if self.parity.datalog_recording {
                            if self.parity.datalog_frames.len() >= MAX_DATALOG_FRAMES {
                                self.parity.datalog_frames.pop_front();
                            }
                            self.parity.datalog_frames.push_back(tick);
                            self.parity.datalog_status = format!(
                                "Recording: {} / {MAX_DATALOG_FRAMES} frames",
                                self.parity.datalog_frames.len()
                            );
                        }
                        self.push_toast(
                            ToastSeverity::Info,
                            format!("Sim #{}: {:.0} RPM", tick.seq, tick.rpm),
                        );
                    }
                    Err(e) => self.push_toast(ToastSeverity::Warning, e.to_string()),
                }
                true
            }
            ("log_btns", "rec") => {
                self.parity.datalog_recording = true;
                if let Some(tick) = self.parity.last_sim_tick {
                    if self.parity.datalog_frames.len() >= MAX_DATALOG_FRAMES {
                        self.parity.datalog_frames.pop_front();
                    }
                    self.parity.datalog_frames.push_back(tick);
                }
                self.parity.datalog_status = format!(
                    "Recording: {} / {MAX_DATALOG_FRAMES} frames (click Step Sim)",
                    self.parity.datalog_frames.len()
                );
                self.push_toast(ToastSeverity::Info, "Offline datalogger recording armed");
                true
            }
            ("log_btns", "stop") => {
                self.parity.datalog_recording = false;
                self.parity.datalog_status = format!(
                    "Stopped ({} buffered frames)",
                    self.parity.datalog_frames.len()
                );
                self.push_toast(ToastSeverity::Info, "Offline datalogger stopped");
                true
            }
            ("log_btns", "exp_csv") => {
                if self.parity.datalog_frames.is_empty() {
                    self.push_toast(
                        ToastSeverity::Warning,
                        "No recorded frames yet; connect sim, Record, and Step Sim",
                    );
                    return true;
                }
                let mut csv = String::from("seq,rpm,map_kpa,afr,ect_c,tps_pct,batt_v\n");
                for t in &self.parity.datalog_frames {
                    csv.push_str(&format!(
                        "{},{:.1},{:.1},{:.2},{:.1},{:.1},{:.2}\n",
                        t.seq, t.rpm, t.map_kpa, t.afr, t.ect_c, t.tps_pct, t.batt_v
                    ));
                }
                let dest = std::env::temp_dir().join("kivituner-offline-datalog.csv");
                match write_bytes_atomic(csv.as_bytes(), None, &dest, true) {
                    Ok(n) => {
                        self.parity.datalog_status = format!(
                            "Exported {} frames ({n} B CSV)",
                            self.parity.datalog_frames.len()
                        );
                        self.push_toast(
                            ToastSeverity::Success,
                            format!("Exported offline CSV ({n} B)"),
                        );
                    }
                    Err(e) => self.push_toast(ToastSeverity::Error, e.to_string()),
                }
                true
            }
            ("fl_rw_btns", "sim_read") => {
                let len = self.session.shadow().len();
                match self.parity.hw_sim.start_simulated_read(len) {
                    Ok(_) => {
                        self.push_toast(ToastSeverity::Info, "Simulated read-only dump started")
                    }
                    Err(e) => self.push_toast(ToastSeverity::Error, e.to_string()),
                }
                true
            }
            ("fl_rw_btns", "sim_dryrun") => {
                match self.parity.hw_sim.policy.check_dry_run_plan(
                    &self.parity.hw_sim.state,
                    self.parity.hw_sim.battery_mv,
                    self.session.original().as_slice(),
                    self.session.shadow().as_slice(),
                    None,
                ) {
                    Ok(msg) => {
                        self.parity.hw_sim.last_message = msg.clone();
                        self.push_toast(ToastSeverity::Success, msg);
                    }
                    Err(e) => {
                        self.parity.hw_sim.last_message = e.to_string();
                        self.push_toast(ToastSeverity::Warning, e.to_string());
                    }
                }
                true
            }
            ("fl_c2_b", "exp_asc") => {
                let dest = std::env::temp_dir().join("kivituner-sim-flight.asc");
                match self.parity.hw_sim.recorder.export_asc_atomic(&dest, true) {
                    Ok(n) => self.push_toast(
                        ToastSeverity::Success,
                        format!("Exported redacted .ASC ({n} B)"),
                    ),
                    Err(e) => self.push_toast(ToastSeverity::Error, e.to_string()),
                }
                true
            }
            ("fl_c2_b", "exp_jsonl") => {
                let dest = std::env::temp_dir().join("kivituner-sim-flight.jsonl");
                match self.parity.hw_sim.recorder.export_jsonl_atomic(&dest, true) {
                    Ok(n) => self.push_toast(
                        ToastSeverity::Success,
                        format!("Exported redacted .JSONL ({n} B)"),
                    ),
                    Err(e) => self.push_toast(ToastSeverity::Error, e.to_string()),
                }
                true
            }
            ("fl_c2_b", "clr_log") => {
                self.parity.hw_sim.recorder.clear();
                self.push_toast(ToastSeverity::Info, "Flight recorder cleared");
                true
            }
            ("fl_term_bar", "send_diag") => {
                let (proto, sid) = match self.flash_tab {
                    super::FlashTab::Uds => ("UDS-SIM", 0x22u8),
                    super::FlashTab::Moto => ("MOTO-SIM", 0x03u8),
                    super::FlashTab::Terminal => {
                        let first_hex = self
                            .parity
                            .hw_sim
                            .terminal_input
                            .split_whitespace()
                            .next()
                            .and_then(|t| u8::from_str_radix(t.trim_start_matches("0x"), 16).ok())
                            .unwrap_or(0x01);
                        ("TERM-SIM", first_hex)
                    }
                    _ => ("OBD2-SIM", 0x01u8),
                };
                let cmd = self.parity.hw_sim.terminal_input.clone();
                if let Err(e) = self.parity.hw_sim.send_diag_query(proto, sid, &cmd) {
                    self.parity.hw_sim.last_message = e.to_string();
                    self.push_toast(ToastSeverity::Warning, e.to_string());
                }
                true
            }
            ("mm_hdr", "mm_reanalyze") => {
                self.open_view(PilotTab::MemoryMap);
                self.push_toast(ToastSeverity::Info, "Memory Map regions refreshed");
                true
            }
            _ => false,
        }
    }
}
