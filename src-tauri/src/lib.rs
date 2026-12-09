pub mod adx_driver;
pub mod catalogue_commands;
pub mod commands;
pub mod crash_diagnostics;
pub mod datalog_manager;
#[cfg(debug_assertions)]
pub mod debug_http;
pub mod flash_commands;
pub mod flash_diag;
pub mod flash_stream;
pub mod native_menu;
pub mod procwatch;
pub mod telemetry_manager;
pub mod toolkit;
pub mod updater;
pub mod webview_memory;
pub mod window_manager;
pub mod worker_pool;
pub mod workspace_session;

use tauri::Manager;

pub use commands::AppState;
pub use datalog_manager::{DatalogManager, DatalogRecorderStatus};
pub use flash_commands::FlashEngineState;
pub use telemetry_manager::TelemetryManager;

pub fn run() {
    webview_memory::configure_process_webview_memory_pressure();
    kivi_scanner::configure_scanner_thread_pool(4);
    let context = tauri::generate_context!();
    let enable_signed_updater = context
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty());

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .manage(AppState::default())
        .manage(FlashEngineState::default())
        .manage(procwatch::IdleTrimCoordinator::default());

    if enable_signed_updater {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }

    builder
        .setup(|app| {
            crash_diagnostics::install_panic_hook(app.handle().clone());
            #[cfg(debug_assertions)]
            debug_http::maybe_spawn_loopback_inspector(app.handle().clone());
            let recovery_root = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("kivituner"))
                .join("flash_recovery");
            app.state::<FlashEngineState>().set_recovery_dir(recovery_root);
            if let Some(main_win) = app.get_webview_window("main") {
                let _ = main_win.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
                window_manager::apply_native_window_chrome(&main_win);
                webview_memory::apply_webview_low_mem_tuning(&main_win);
                if main_win.is_focused().unwrap_or(true) {
                    app.state::<procwatch::IdleTrimCoordinator>()
                        .on_window_focused("main");
                }
            }
            #[cfg(target_os = "macos")]
            {
                let menu = native_menu::build_macos_menu(app.handle())?;
                app.set_menu(menu)?;
            }
            Ok(())
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            #[cfg(target_os = "macos")]
            if native_menu::is_native_file_dialog_action(id) {
                native_menu::dispatch_macos_file_dialog(app, id);
                return;
            }
            if native_menu::is_known_menu_id(id) {
                use tauri::Emitter;
                let _ = app.emit(native_menu::NATIVE_MENU_EVENT, id.to_string());
            }
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                if window.label() == "main" {
                    let app = window.app_handle();
                    if app
                        .try_state::<flash_commands::FlashEngineState>()
                        .is_some_and(|s| s.is_flash_in_progress())
                    {
                        api.prevent_close();
                        return;
                    }
                    workspace_session::save_workspace_session_best_effort(app);
                    for (label, w) in app.webview_windows() {
                        if label != "main" {
                            let _ = w.destroy();
                        }
                    }
                }
            }
            tauri::WindowEvent::Focused(true) => {
                let app = window.app_handle();
                if let Some(coord) = app.try_state::<procwatch::IdleTrimCoordinator>() {
                    coord.on_window_focused(window.label());
                }
                for w in app.webview_windows().values() {
                    webview_memory::set_webview_memory_usage_low(w, false);
                }
            }
            tauri::WindowEvent::Focused(false) | tauri::WindowEvent::Destroyed => {
                let app = window.app_handle().clone();
                let armed_epoch = app
                    .try_state::<procwatch::IdleTrimCoordinator>()
                    .and_then(|coord| coord.on_window_unfocused_or_closed(window.label()));
                if let Some(idle_epoch) = armed_epoch {
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(
                            procwatch::IDLE_TRIM_DELAY_MS,
                        ))
                        .await;
                        let (Some(coord), Some(app_state), Some(flash_state)) = (
                            app.try_state::<procwatch::IdleTrimCoordinator>(),
                            app.try_state::<AppState>(),
                            app.try_state::<FlashEngineState>(),
                        ) else {
                            return;
                        };
                        let outcome = coord.execute_if_idle_and_safe(
                            idle_epoch,
                            &app_state,
                            &flash_state,
                            procwatch::IDLE_TRIM_COOLDOWN_MS,
                        );
                        if matches!(outcome, procwatch::IdleTrimOutcome::Trimmed { .. }) {
                            for w in app.webview_windows().values() {
                                webview_memory::set_webview_memory_usage_low(w, true);
                            }
                        }
                    });
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::parse_xdf_content,
            commands::extract_map_matrix,
            commands::extract_map_matrix_f64_raw,
            commands::extract_map_matrix_with_status,
            commands::extract_map_matrix_with_status_raw,
            commands::extract_original_map_matrix,
            commands::extract_original_map_matrix_f64_raw,
            commands::update_map_matrix,
            commands::verify_checksum_keihin,
            commands::fix_checksum_keihin,
            commands::get_rom_base_address,
            commands::set_rom_base_address,
            commands::verify_rom_against_reference,
            commands::describe_flash_target,
            commands::compute_checksum,
            commands::interpolate_map_at,
            commands::interpolate_map_at_index,
            commands::analyze_map_smoothing,
            commands::ingest_firmware_data,
            commands::compare_rom_binaries_with_address,
            commands::compare_rom_binaries,
            commands::scan_rom_heuristics,
            commands::scan_rom_heuristic_windows,
            commands::scan_rom_curves,
            commands::scan_rom_denso_interleaved,
            commands::blind_automap_rom,
            commands::blind_automap_v2_rom,
            commands::parse_vbf,
            commands::serialize_vbf,
            commands::serialize_workspace_vbf,
            commands::translate_address,
            toolkit::compute_fuel_pulse,
            toolkit::compute_air_mass,
            toolkit::compute_spark_timing,
            toolkit::describe_flash_target_view,
            toolkit::compute_histogram,
            toolkit::compute_torque,
            toolkit::decode_sensor,
            toolkit::compute_blend,
            toolkit::compute_compressor,
            toolkit::compute_transient,
            toolkit::rescale_injector,
            toolkit::resample_axis,
            toolkit::parse_dtc,
            toolkit::patch_dtc_disable,
            toolkit::compute_throttle_flow,
            commands::convert_diff_to_map,
            commands::list_ecu_drivers,
            commands::connect_ecu,
            commands::disconnect_ecu,
            commands::get_connection_status,
            commands::get_latest_telemetry,
            commands::start_datalog_recording,
            commands::stop_datalog_recording,
            commands::get_datalog_status,
            commands::export_datalog_csv,
            commands::export_datalog_xdl,
            commands::import_datalog_csv,
            commands::load_datalog_playback,
            commands::start_datalog_playback,
            commands::pause_datalog_playback,
            commands::seek_datalog_playback,
            commands::set_playback_speed,
            commands::set_playback_loop,
            commands::stop_datalog_playback,
            commands::unload_datalog_playback,
            commands::get_playback_status,
            commands::correlate_telemetry,
            commands::compute_autotune_recommendations,
            flash_commands::list_flash_devices,
            flash_commands::list_j2534_drivers,
            flash_commands::list_serial_ports,
            flash_commands::attach_j2534_transport,
            flash_commands::attach_openport2_transport,
            flash_commands::attach_serial_transport,
            flash_commands::attach_elm_wifi_transport,
            flash_commands::attach_kline_serial_transport,
            flash_commands::attach_doip_transport,
            flash_commands::attach_socketcan_transport,
            flash_commands::reconfigure_transport_protocol,
            flash_commands::detach_transport,
            flash_commands::selected_transport,
            flash_commands::auto_connect_flash_transport,
            flash_commands::list_hardware_verification_matrix,
            flash_commands::get_experimental_write_unlock,
            flash_commands::set_experimental_write_unlock,
            flash_commands::get_bus_flight_log,
            flash_commands::export_bus_flight_log_asc,
            flash_commands::export_bus_flight_log_jsonl,
            flash_commands::clear_bus_flight_log,
            flash_diag::diag_read_ecu_info,
            flash_diag::diag_read_dtcs,
            flash_diag::diag_clear_dtcs,
            flash_diag::diag_ecu_reset,
            flash_diag::diag_probe_elm_capabilities,
            flash_diag::diag_send_raw_command,
            flash_diag::diag_lookup_dtc,
            flash_diag::diag_lookup_dtc_with_tsv,
            flash_diag::diag_read_live_pids,
            flash_diag::diag_read_live_pids_batched,
            flash_diag::diag_decode_kw1281_hex,
            flash_diag::diag_parse_slcan_line,
            flash_diag::diag_read_im_readiness,
            flash_diag::diag_read_freeze_frame,
            flash_diag::diag_read_mode06_monitors,
            flash_diag::diag_scan_ecu_modules,
            flash_diag::diag_uds_enter_session,
            flash_diag::diag_uds_read_dids,
            flash_diag::diag_uds_routine_control,
            flash_diag::diag_uds_io_control,
            flash_diag::diag_uds_return_all_io_controls,
            flash_diag::diag_moto_list_pinouts,
            flash_diag::diag_moto_read_live_sensors,
            flash_diag::diag_moto_read_dtcs,
            flash_diag::diag_moto_clear_dtcs,
            flash_diag::diag_moto_honda_ecm_id,
            catalogue_commands::catalogue_stats,
            catalogue_commands::super_catalogue_stats,
            catalogue_commands::list_ecu_families,
            catalogue_commands::list_vehicle_models,
            catalogue_commands::list_chip_catalogue,
            catalogue_commands::lookup_chip_by_jedec,
            catalogue_commands::list_flasher_capabilities,
            catalogue_commands::list_reference_modules,
            commands::parse_a2l_content,
            commands::import_a2l_definitions_cmd,
            commands::parse_damos_content,
            commands::import_damos_definitions_cmd,
            commands::apply_map_selection_edit,
            commands::interpolate_map_region,
            commands::solve_factor_offset,
            commands::find_similar_maps,
            commands::find_migrated_maps,
            commands::classify_blind_tables,
            commands::list_checksum_engines,
            commands::auto_detect_checksums,
            commands::repair_checksum,
            commands::parse_xdf_full_details,
            commands::apply_xdf_patch,
            commands::inspect_xdf_patches_cmd,
            commands::parse_adx_definition_cmd,
            commands::parse_delimited_xdf_cmd,
            commands::bulk_edit_workspace_maps_cmd,
            commands::detect_xdf_circular_refs_cmd,
            commands::resolve_xdf_includes_cmd,
            commands::preview_xdf_merge_cmd,
            commands::apply_xdf_merge_cmd,
            commands::fingerprint_ecu_rom,
            commands::check_ecu_coherence_cmd,
            commands::verify_bin_eof_crc32_cmd,
            commands::decode_vin_cmd,
            commands::scan_denso_sh_descriptors,
            commands::scan_dtc_tables_cmd,
            commands::list_oem_checksum_engines,
            commands::auto_detect_oem_checksums_cmd,
            commands::verify_oem_checksum_cmd,
            commands::repair_oem_checksum_cmd,
            commands::sweep_blind_checksums_cmd,
            commands::verify_xdf_checksums_cmd,
            commands::repair_xdf_checksums_cmd,
            commands::verify_xdf_checksum_specs_cmd,
            commands::repair_xdf_checksum_specs_cmd,
            commands::list_seed_key_algorithms_cmd,
            commands::compute_oem_seed_key_cmd,
            commands::list_moto_ecu_profiles_cmd,
            commands::check_moto_write_boundaries_cmd,
            commands::get_ecu_capability_matrix_cmd,
            commands::sample_custom_checksum_plugin_cmd,
            commands::verify_custom_checksum_plugin_cmd,
            commands::repair_custom_checksum_plugin_workspace_cmd,
            commands::scan_external_checksum_plugins_cmd,
            commands::run_external_checksum_plugin_cmd,
            commands::ostrich_probe_cmd,
            commands::ostrich_write_range_cmd,
            commands::ostrich_upload_active_rom_cmd,
            commands::ostrich_verify_active_rom_cmd,
            commands::sample_calibration_script_cmd,
            commands::dry_run_calibration_script_cmd,
            commands::apply_calibration_script_workspace_cmd,
            commands::match_stock_rom_registry_cmd,
            commands::parse_ecu_xml_cmd,
            commands::export_ecu_xml_cmd,
            commands::parse_ecu_ini_cmd,
            commands::parse_kp_file_cmd,
            commands::parse_ols_project_cmd,
            commands::import_ols_project_cmd,
            commands::export_ols_project_cmd,
            commands::export_tuning_report_cmd,
            commands::parse_hex_or_srec_cmd,
            commands::export_intel_hex_cmd,
            commands::export_srec_cmd,
            flash_commands::dump_ecu,
            flash_commands::dump_ecu_uds23,
            flash_commands::flash_ecu,
            flash_commands::configure_flash_session,
            flash_commands::confirm_flash_safety_context,
            flash_commands::get_flash_recovery_status,
            flash_commands::clear_flash_recovery_journal,
            flash_stream::dump_ecu_stream,
            flash_stream::dump_ecu_uds23_stream,
            flash_stream::flash_ecu_workspace_stream,
            commands::load_bin_raw,
            commands::open_rom_document_raw,
            commands::open_rom_document_file,
            commands::switch_rom_document,
            commands::close_rom_document,
            commands::rename_rom_document,
            commands::get_rom_session_summary,
            commands::sync_workspace_maps,
            commands::get_workspace_maps,
            commands::save_bin_raw,
            commands::save_bin_file,
            commands::get_rom_export_preflight,
            commands::read_rom_window,
            commands::read_original_rom_window,
            commands::get_rom_delta_ledger,
            commands::get_waveform_buckets,
            commands::search_rom_pattern,
            commands::search_rom_masked_pattern,
            commands::load_xdf_workspace,
            commands::unload_workspace_definitions,
            commands::resolve_map_conflict_cmd,
            commands::reconcile_workspace_maps_cmd,
            commands::hydrate_workspace_axes,
            commands::extract_map_raw_matrix,
            commands::patch_map_cells,
            commands::patch_map_raw_cells,
            commands::patch_coupled_map_cells,
            commands::patch_map_axis_and_resample,
            commands::extract_map_from_document,
            commands::copy_map_cells_from_document,
            commands::project_commit_snapshot,
            commands::project_checkout_snapshot,
            commands::export_kiviproj_bundle,
            commands::import_kiviproj_bundle,
            commands::create_savepoint_cmd,
            commands::list_savepoints_cmd,
            commands::restore_savepoint_cmd,
            commands::set_map_annotation_cmd,
            commands::list_map_annotations_cmd,
            toolkit::compute_z_histogram,
            commands::revert_map_cells_to_original,
            commands::patch_rom_bytes,
            commands::undo_rom_edit,
            commands::redo_rom_edit,
            commands::get_undo_status,
            commands::repair_checksum_workspace,
            commands::apply_xdf_patch_workspace,
            commands::verify_edc17_crc32c_cmd,
            commands::repair_edc17_crc32c_cmd,
            commands::sweep_blind_checksums_stream,
            commands::scan_rom_heuristics_workspace,
            commands::scan_rom_heuristic_windows_workspace,
            commands::scan_rom_curves_workspace,
            commands::blind_automap_workspace,
            commands::blind_automap_v2_workspace,
            commands::blind_v3_scan_workspace_stream,
            commands::cancel_blind_v3_scan_cmd,
            commands::export_blind_v3_definition_cmd,
            commands::generate_blind_definition_draft_cmd,
            commands::verify_definition_draft_cmd,
            commands::export_definition_draft_cmd,
            commands::corroborate_definition_telemetry_cmd,
            commands::load_blind_v3_into_workspace_cmd,
            commands::train_blind_rules_from_defs_cmd,
            commands::get_blind_rulepack_summary_cmd,
            commands::clear_custom_blind_rules_cmd,
            commands::set_blind_candidate_review_status,
            commands::get_blind_candidate_reviews_cmd,
            commands::scan_rom_denso_interleaved_workspace,
            commands::classify_blind_tables_workspace,
            commands::find_migrated_maps_workspace_raw,
            commands::discover_workspace_twin_maps_cmd,
            commands::inspect_code_xref_cmd,
            commands::compute_workspace_checksum,
            commands::compare_loaded_rom_raw,
            commands::plan_differential_flash_raw,
            commands::export_xdf_xml_cmd,
            commands::export_ecu_ini_cmd,
            commands::export_kp_ar_cmd,
            commands::parse_bsl_layout_cmd,
            commands::stack_bins_with_bsl_cmd,
            commands::swap_16bit_words_cmd,
            commands::split_odd_even_eprom_cmd,
            commands::merge_odd_even_eprom_cmd,
            commands::merge_partial_read_cmd,
            commands::inspect_file_smart_cmd,
            commands::import_files_batch_smart_cmd,
            commands::verify_workspace_definitions_cmd,
            commands::analyze_workspace_memory_map_cmd,
            commands::port_definitions_across_roms_cmd,
            commands::get_workspace_safety_overview_cmd,
            window_manager::open_tool_window,
            window_manager::open_workspace_tab_window,
            window_manager::set_current_window_always_on_top,
            window_manager::broadcast_workspace_event,
            updater::check_app_update,
            updater::download_and_install_update,
            updater::exit_for_installer,
            updater::restart_app,
            workspace_session::save_workspace_session_cmd,
            workspace_session::restore_workspace_session_cmd,
            workspace_session::clear_workspace_recent_roms_cmd,
            crash_diagnostics::get_crash_diagnostics_summary_cmd,
            crash_diagnostics::export_diagnostic_bundle_cmd,
            crash_diagnostics::get_process_health_cmd,
        ])
        .run(context)
        .expect("error while running tauri application");
}
