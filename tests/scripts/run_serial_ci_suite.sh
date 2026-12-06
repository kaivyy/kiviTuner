#!/usr/bin/env bash
# Serial offline/mock regression verification matching `.github/workflows/ci-regression.yml`
# plus Ostrich boundary tests and Linux/Windows packaging checks.
# Never communicates with physical ECUs or overwrites historical scorecards.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO_ROOT"

export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_BUILD_JOBS=1

echo "=== 1/6 Frontend TypeScript, Node Tests & Production Build ==="
./node_modules/.bin/tsc --noEmit
npm test
npm run build

echo "=== 2/6 Cargo Check, Clippy & Desktop Binary Check ==="
cargo check -j 1 --workspace --all-targets
cargo clippy -j 1 --workspace --lib --bins
cargo build -j 1 --manifest-path src-tauri/Cargo.toml --bin kivituner

echo "=== 3/6 Core Crates, Flashing Safety, Seed-Key Offline & OBD PTY Tests ==="
cargo test -j 1 --workspace --lib -- --test-threads=1
cargo test -j 1 -p kivi-core -p kivi-diff -p kivi-project -p kivi-physics -p kivi-j2534-bridge -p kivi-win-setup --tests -- --test-threads=1
cargo test -j 1 -p kivi-checksum \
  --test arithmetic_checksum_test --test bin_eof_crc32_test --test checksum_test \
  --test crc_parity_test --test denso_sh7xxx_descriptor_test --test modern_ecu_wave1_checksum_test \
  --test plugin_contract_v1_test --test rolling_rom_table_test --test unified_oem_registry_test \
  --test xdf_checksum_safety_test \
  -- --test-threads=1
cargo test -j 1 -p kivi-defs \
  --test base_offset_semantics_test --test csv_import_extended_test --test equation_extended_parity_test \
  --test float_map_twin_maps_test --test interp_parity_test --test map_ops_test --test modern_ecu_wave3_defs_test \
  --test phase1c_axis_orientation_parity_test --test projection_test --test smoothing_parity_test \
  --test xdf_axis_breakpoints_test --test xdf_base_offset_test --test xdf_ext_and_mgflasher_test \
  --test xdf_merge_parity_test --test xdf_parity_wave1_test --test xdf_password_decrypt_test \
  --test xdf_phase1b_fidelity_test --test xdf_test \
  -- --test-threads=1
cargo test -j 1 -p kivi-formats \
  --test bcb_test --test frf_container_structure_test --test modern_ecu_wave2_ingestion_test \
  --test odx_flash_test --test ols_wave2_test --test ols_export_roundtrip_test \
  --test phase3_formats_test --test vbf_test \
  -- --test-threads=1
cargo test -j 1 -p kivi-flashing \
  --test adaptations_test --test bench_bus_test --test bus_bench_test --test catalogue_test \
  --test chain_integration_test --test chip_catalogue_test --test device_test --test ecu_capabilities_test \
  --test ecu_cloning_test --test elm_device_test --test flash_engine_test --test flash_safety_test \
  --test flash_writer_test --test flashing_core_test --test honda_bike_probe_test --test honda_nissan_test \
  --test j2534_abi_test --test j2534_device_test --test j2534_ffi_test --test j2534_loader_test \
  --test j2534_types_test --test kernel_session_test --test lzss_test --test module_registry_test \
  --test obd_batch_mode0a_test --test oem_checksum_test --test passthru_discovery_test \
  --test protocol_uds_canfd_test --test quick_diag_test --test ram_kernel_dtc_test \
  --test recovery_journal_test --test reference_flasher_logic_test --test reference_modules_test \
  --test region_overlap_test --test sa2_seed_key_test --test security_vm_test --test seed_key_ext_test \
  --test simos_uds_protocol_test --test transport_test --test uds_dump_test --test uds_pid_ext_test \
  --test universal_dumper_test --test vehicle_catalogue_test --test vid_block_test \
  -- --test-threads=1
cargo test -j 1 -p kivi-protocol --tests -- --test-threads=1

echo "=== 4/6 Scanner Synthetic Phase 1D.1-1D.4 & Phase 2 / 2A / 2B Gates (No External Corpus) ==="
cargo test -j 1 -p kivi-scanner \
  --test kp_parse_test --test differential_regression_gate_test --test a2l_kp_fidelity_test --test damos_ols_fidelity_test \
  --test boundary_snap_test --test code_xref_ext_test --test curve_scan_snap_integration_test \
  --test curve_scan_test --test decode_consistency_test --test denso_interleaved_test \
  --test float_and_twin_maps_test --test heuristic_scan_test --test heuristic_score_test \
  --test limiter_scan_test --test map_quality_gate_test --test multibrand_fast_blind_test \
  --test nms_quality_score_test --test p23_synthetic_validation_test --test pattern_search_test \
  --test real_rom_boundary_test --test scan_metrics_test --test scanner_test \
  --test table_split_test --test xdf_real_format_test --test xdf_scanner_base_offset_test \
  --test xdf_stride_test --test zero_xdf_prefilter_test \
  -- --test-threads=1
cargo test -j 1 -p kivi-scanner --test damos_parse_test --test damos_wave2_parity_test --test pair_verify_detailed_test -- --test-threads=1 --skip parses_real_audi_s4_ --skip real_audi_s4_ --skip real_factory_pairs_
cargo test -j 1 -p kivi-scanner --test mcu_arch_and_phf_test --test mcu_arch_ext_test --test ecu_fingerprint_ext_test --test phase1d1_ecu_identity_test --test phase1d2_rule_conflict_test --test phase1d2_rule_precedence_test --test phase1d2_parity_vectors_test --test confidence_provenance_test --test phase1d3_parity_vectors_test --test phase1d4_regression_benchmark_test -- --test-threads=1
cargo test -j 1 -p kivi-scanner --test rom_identity_test --test phase1d2_strict_rule_matching_test --test mcu_verification_test --test definition_compatibility_test --test map_confirmation_test -- --test-threads=1 --skip the_cbr_ --skip a_matching_pair_ --skip a_definition_without_ --skip a_full_part_number_ --skip real_suzuki_32990_ --skip honda_seven_rom_ --skip real_corpus_ --skip real_ecu_master_
cargo test -j 1 -p kivi-scanner --test map_classifier_test --test modern_ecu_wave1_identity_test --test modern_ecu_wave3_kp_a2l_test --test modern_ecu_wave4_blind_test --test phase2_blind_v3_benchmark_test --test phase2a_identity_closure_test --test phase2b_identity_closure_benchmark_test -- --test-threads=1

echo "=== 5/6 Tauri Backend & Ostrich Safety Boundary Integration Tests ==="
cargo test -j 1 -p kivituner \
  --test address_diff_commands_test \
  --test adx_driver_and_sync_test \
  --test base_address_serde_test \
  --test catalogue_ui_test \
  --test checksum_commands_test \
  --test commands_core_test \
  --test concurrency_race_test \
  --test correlation_commands_test \
  --test curve_scan_commands_test \
  --test datalog_commands_test \
  --test denso_commands_test \
  --test device_selection_test \
  --test e2e_ecu_flash_lifecycle_test \
  --test ecu_tools_seed_key_test \
  --test editor_stride_test \
  --test emulator_xcp_wiring_test \
  --test firmware_ingest_test \
  --test flash_commands_test \
  --test flash_planning_test \
  --test gap_closure_commands_test \
  --test interpolation_commands_test \
  --test map_parity_commands_test \
  --test ostrich_safety_boundary_test \
  --test phase1c_tauri_parity_test \
  --test phase1d2_classifier_commands_test \
  --test rom_base_address_test \
  --test rom_isolation_3c_test \
  --test rom_value_decode_test \
  --test rom_verification_test \
  --test security_hardening_test \
  --test smart_import_and_race_test \
  --test smoothing_commands_test \
  --test stage3_corpus_rom_stress_test \
  --test stage4_xdf_corpus_validation_test \
  --test stage5_blind_v3_corpus_benchmark_test \
  --test stage9_real_corpus_performance_test \
  --test telemetry_commands_test \
  --test toolkit_integration_test \
  --test uds_dump_commands_test \
  --test wave1_commands_test \
  --test wave1_safety_test \
  --test wave2_commands_test \
  --test wave3_commands_test \
  --test wave3_gap_closure_test \
  --test wave4_commands_test \
  --test wave4_integration_test \
  --test workspace_session_persistence_test \
  --test xdf_axis_interpolation_test \
  -- --test-threads=1
cargo test -j 1 -p kivituner --test phase1d1_safety_gates_test -- --test-threads=1 --skip real_corpus_k64_and_suzuki_variant_gates
python3 tests/scripts/ecu_corpus_tools.py validate-manifest --sample 50

echo "=== 6/6 Packaging & Host E2E Verification ==="
python3 packaging/linux/test_kivituner_setup.py -v
python3 packaging/linux/kivituner-setup --self-check
CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu PYTHONPATH=scripts/packaging python3 scripts/packaging/test_build_win_payload.py -v
python3 tests/e2e/playwright_release_audit.py

echo "=== ALL SERIAL OFFLINE CI & PACKAGING GATES PASSED ==="
