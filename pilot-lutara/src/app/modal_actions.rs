//! Modal tab, filter, calculator, and solver action handlers for [`PilotApp`].

use super::*;

impl PilotApp {
    pub(super) fn handle_modal_action(
        &mut self,
        scope: &str,
        key: &str,
        item: Option<u64>,
    ) -> bool {
        match scope {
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
            "wb_scan_opts" => match key {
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
            "cat_search" => {
                if key == "cat_go" {
                    let q = self.catalogue_query.trim().to_ascii_lowercase();
                    let entries: &[(&str, &str)] = match self.catalogue_tab {
                        CatalogueTab::EcuFamilies => &[
                            ("Bosch ME17 / MED17", "TriCore TC17xx"),
                            ("Bosch BMS46 / BMSK", "MPC5xx / C167"),
                            ("Keihin SH705x / RH850", "Honda Moto"),
                            ("Denso SH7058 / SH725xx", "Subaru / Suzuki"),
                        ],
                        CatalogueTab::Vehicles => &[
                            ("Honda CBR600RR / CBR1000RR", "Keihin ECU"),
                            ("BMW S1000RR / R1250", "BMS-K / BMS-X"),
                            ("Subaru WRX / STI", "Denso 32-bit"),
                            ("VW Golf GTI (EA888)", "Bosch MED17.5"),
                        ],
                        CatalogueTab::MemoryChips => &[
                            ("EF / 4018", "Winbond W25Q128JV"),
                            ("C2 / 2016", "Macronix MX25L3206E"),
                            ("01 / 0219", "Spansion S25FL256S"),
                            ("20 / BA18", "Micron N25Q128A"),
                        ],
                        CatalogueTab::FlasherCaps => &[
                            ("J2534 PassThru", "Desktop only"),
                            ("ELM327 / OBDLink", "USB / BT / Wi-Fi"),
                            ("K-Line ISO 9141/14230", "Serial FTDI"),
                        ],
                        CatalogueTab::RefModules => &[
                            ("kivi-defs", "XDF / A2L / DAMOS / JSON"),
                            ("kivi-checksum", "CRC32 / Mod-256 / OEM"),
                            ("kivi-scan", "Blind V3 / Entropy"),
                        ],
                    };
                    let matches = entries
                        .iter()
                        .filter(|(a, b)| {
                            q.is_empty()
                                || a.to_ascii_lowercase().contains(&q)
                                || b.to_ascii_lowercase().contains(&q)
                        })
                        .count();
                    let msg = if q.is_empty() {
                        format!("Showing all {matches} reference entries in this tab.")
                    } else {
                        format!("Found {matches} matching entry/entries for '{q}'.")
                    };
                    self.push_toast(
                        if matches > 0 {
                            ToastSeverity::Info
                        } else {
                            ToastSeverity::Warning
                        },
                        msg,
                    );
                    true
                } else {
                    false
                }
            }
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
                "wb_solver" => {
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
                if let Some(idx) = item.and_then(|i| usize::try_from(i.checked_sub(1)?).ok()) {
                    let diff = self.compute_bindiff_view();
                    if let Some(cl) = diff.clusters.get(idx) {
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
            _ => false,
        }
    }
}
