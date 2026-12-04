# Cross-Crate & Desktop Integration Tests Index

Integration tests stay in their Cargo-discovered package locations (`crates/*/tests/*.rs` and `src-tauri/tests/*.rs`) without modifying protected `Cargo.toml` manifests:

- **Tauri Backend Integration (`src-tauri/tests/`, `51` binaries):**
  - Core, parity & smart import: `commands_core_test.rs`, `phase1c_tauri_parity_test.rs`, `phase1d2_classifier_commands_test.rs`, `smart_import_and_race_test.rs`, `concurrency_race_test.rs`
  - ROM / XDF / Diff / Interpolation / Checksums: `rom_base_address_test.rs`, `rom_isolation_3c_test.rs`, `rom_value_decode_test.rs`, `rom_verification_test.rs`, `checksum_commands_test.rs`, `interpolation_commands_test.rs`, `xdf_axis_interpolation_test.rs`, `xdf_bin_end_to_end_test.rs`
  - Flashing & Telemetry: `flash_commands_test.rs`, `e2e_ecu_flash_lifecycle_test.rs`, `datalog_commands_test.rs`, `telemetry_commands_test.rs`, `correlation_commands_test.rs`, `adx_driver_and_sync_test.rs`
- **Crate Integration (`crates/*/tests/`, `214` binaries):**
  - `kivi-checksum` (`18`), `kivi-core` (`12`), `kivi-defs` (`20`), `kivi-diff` (`4`), `kivi-flashing` (`44`), `kivi-formats` (`8`), `kivi-j2534-bridge` (`1`), `kivi-physics` (`7`), `kivi-project` (`2`), `kivi-protocol` (`17`), `kivi-scanner` (`80`), `kivi-win-setup` (`1`).
- **E2E Browser UI (`tests/e2e/`):**
  - `tests/e2e/playwright_release_audit.py` exercises built `dist/` interactively in headless Chromium.
