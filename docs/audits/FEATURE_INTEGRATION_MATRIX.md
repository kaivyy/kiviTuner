# kiviTuner Feature Integration Matrix & IPC Architecture Audit — v0.1.7

- **Target Repository:** `/root/kiviTuner` (`main` @ `8ff4b716d4946bbec6543923b9f6941672a27f10`)
- **Static Audit Methodology:** Python AST/regex verification across `src-tauri/src/` (`306` `#[tauri::command]` handlers in `src-tauri/src/lib.rs`) and `228` non-test `.ts/.tsx` files in `src/` (`337` bridge function exports).

---

## 1. End-to-End Integration Paths (UI -> React -> Bridge -> IPC -> Rust -> Core -> Storage -> Refresh)

| Workflow Domain | UI Trigger Component | React State / Hook / Controller | TypeScript Bridge | Tauri Command (`invoke`) | Rust Orchestrator & Core Crate | Storage / Buffer Effect | UI Refresh Mechanism | Sync & Integrity Verdict |
|---|---|---|---|---|---|---|---|---|
| **ROM Open & Multi-Tab Switching** | `KiviMenuBar.tsx`, `WorkspaceTabBar.tsx` | `useAppDocumentActions.ts`, `useWorkspaceTabsStore.ts`, `mapDefsAndRomSlice.ts` | `tauriBridge.ts`, `windowBridge.ts`, `sessionHistoryBridge.ts` | `load_bin_*`, `select_rom_tab_*`, `get_rom_memory_map` (`rom_session_lifecycle.rs`, `rom.rs`) | `AppState` multi-doc registry + `kivi-core::ingest`, `rom_memory_map`, `ecu_fingerprint` | Loads active doc bytes into `AppState`, mirrors snapshot metadata into atomic `history.json` + `blobs/<sha256>.bin` | Zustand active tab + `maps` + `memoryMap` + `InspectorSidebar` + `RomMemoryMapBar` re-render | **WIRED & ISOLATED** (Per-tab `openEditors` fixed in `v0.1.7`) |
| **Smart Import (`BIN` + `XDF` Pairing)** | `SmartImportConfirmationModal.tsx` | `useAppDocumentActionsBridge.ts`, `src/lib/smartImport.ts` | `romBridge.ts`, `ecuAnalysisExtBridge.ts` | Commands in `smart_import.rs`, `rom_xdf_safety_gate.rs` | `kivi-scanner::definition_compatibility*`, `ecu_fingerprint`, `kivi-defs::xdf` | Binds active XDF definition + compatibility grade (`ExactVerifiedMatch` .. `IncompatibleDefinition`) | Opens confirmation modal -> updates `maps`, `compatibilityReport`, `MapTreeSidebar` | **WIRED** (`import_file_smart_cmd` @ `smart_import.rs:865` superseded by split steps) |
| **Blind V3 Auto-Scan (`WS1`–`WS6`)** | `BlindScanTab.tsx`, `ScannerDrawer.tsx` | `useAppScannerActions.ts`, `mapDefsAndRomSlice.ts` | `scannerV3Bridge.ts` | Commands in `scanner_v3.rs` | `kivi-scanner::blind_v3` -> `blind_v2`, `axis_detector`, `map_classifier*`, `map_confirmation*`, `confidence_provenance*` | Read-only ROM scan; populates scan candidates & provenance store in UI | Updates `BlindV3SummaryBar`, `ScannerDrawer`, `EvidenceProvenanceDrawer`, `RomMemoryMapView` | **PARTIAL CONF/PERSIST** (`AUD-P2-03`: lacks persistent `ManualReviewed` confirm/reject toggle) |
| **Map Cell / Hex / 3D / Curve Edit + Undo** | `HeatmapTable.tsx`, `HexdumpView.tsx`, `CurveProfileChart.tsx`, `ScalarFlagEditor.tsx` | `useMapMatrix.ts`, `mapCellEditsSlice.ts` | `romMathBridge.ts`, `windowBridge.ts` | `write_rom_bytes_*`, `interpolate_map_*`, `apply_map_selection_edit` (`rom_matrix_codec.rs`, `window_io/*`, `analysis.rs`) | `kivi-core::undo_history`, `kivi-defs::{interp,smoothing,bulk_edit,expr}` | Mutates active ROM buffer in Rust `AppState`, triggers debounced `250ms` `useWorkspacePersistence.ts` -> `workspace_session.rs` flush | Refreshes active matrix, delta highlights, `Surface3DView`, `deltaLedgerModel`, and detached windows via sync events | **PARTIAL RESTART UNDO** (`AUD-P2-04`: restart collapses steps to `"Restored session edits"`) |
| **XDF Parse / Hydrate / Merge / Export** | `DefinitionsTab.tsx`, `XdfMergeControls.tsx`, `MapPropertiesModal.tsx` | `mapDefsAndRomSlice.ts`, `xdfHydrate.ts`, `xdfMerge.ts`, `xdfParser.ts` | `romBridge.ts`, `ecuToolsBridge.ts` | Commands in `definitions.rs`, `rom_xdf_workspace.rs`, `formats.rs` | `kivi-defs::xdf::{parser,legacy_v111,crypto,hydrate,merge}`, `xdf_export` | Parses XML/legacy v1.11 XDF in Rust; writes merged `.xdf` on user Export action | Rebuilds `MapTreeSidebar`, axis breakpoints, conversion units, and checksum blocks | **WIRED** (Legacy v1.11 parity verified TS ↔ Rust) |
| **A2L / DAMOS / KP / OLS / EcuFlash / INI** | `DefinitionsTab.tsx` | `mapDefsAndRomSlice.ts`, `calibrationWorkbenchController.ts` | `diffScanBridge.ts`, `ecuToolsBridge.ts` | `parse_*` / `import_ols_project_cmd`, `export_*` (`formats.rs`, `definitions.rs`) | `kivi-scanner::{a2l_parse,damos_parse,kp_parse}`, `kivi-formats::ols_project`, `kivi-defs::{ecu_xml,ecu_ini}` | Imports definitions or OLS ROM images into `AppState`; exports `.ols`, `.kp`, `.ini` | Updates `DefinitionsTab` summary rows & workspace `maps` | **PARTIAL** (`A2L`/`DAMOS` read-only; `export_ecu_xml_cmd` unused; legacy `parse_a2l_file`/`parse_damos_file` superseded) |
| **OEM & XDF Checksums + Export Gate** | `ChecksumsTab.tsx`, `ExportChecksumModal.tsx` | `mapDefsAndRomSlice.ts`, `src/lib/exportChecksumGuard.ts` | `ecuToolsBridge.ts`, `romBridge.ts` | `verify_*` / `repair_*` (`ecu_tools.rs`, `analysis.rs`, `external_dll.rs`) | `kivi-checksum::{multi_ecu,oem/registry,xdf_checksum,rolling_rom_table,external_dll}` | Repairs checksum blocks inside active ROM buffer when user authorizes Fix & Export | Updates `checksumStatus`, `checksumCoverage` (`full`/`partial`/`experimental`), badge & modal | **FALLBACK RISK (`AUD-P2-01`)** (`mapDefsAndRomSlice.ts:88,838` falls back silently to Keihin 8-bit check on OEM error) |
| **ROM Binary Diff & Differential Compare** | `BinDiffModal.tsx`, `MultiRomCompareModal.tsx` | `useAppDocumentActions.ts`, `Diff` modal state | `diffScanBridge.ts` | `compare_rom_binaries_with_address`, `compare_loaded_rom_raw`, `plan_differential_flash_raw` (`analysis.rs`) | `kivi-diff::{engine,address,report,convert}`, `kivi-core::sector` | Read-only comparison between loaded ROM or external file | Renders regional diff clusters, address translation deltas, and clickable jump offsets | **PARTIAL** (`DifferentialFlashPlanner` & `FlashSiliconClassifier` in `kivi-core` remain unused by Tauri) |
| **Live Telemetry, Playback & Hit-Map** | `TelemetryDevPanel.tsx`, `SupercarCluster.tsx`, `HeatmapTable.tsx` | `useTelemetryStore.ts`, `useCorrelationStore.ts` | `telemetryBridge.ts`, `datalogBridge.ts`, `correlationBridge.ts` | Commands in `telemetry.rs` -> `TelemetryManager`, `DatalogManager` | `kivi-protocol::{obd/*,ini_serial,datalogger/*,correlation/*}`, `kivi-telemetry::adx/*` | Streams serial/WiFi/playback frames in `AppState::datalog` (`tokio::sync::Mutex`) | Emits live telemetry ticks -> updates `SupercarCluster`, table crosshair & `telemetryHistogram.ts` | **GAP (`AUD-P2-02`/`05`)** (`SimulatorDriver` excluded; Z-histogram recomputed in TS while `bridgeComputeZHistogram` unused) |
| **Auto-Tune AFR Review & Commit Gate** | `AutoTuneReviewModal.tsx` | `useCorrelationStore.ts`, `autotuneEligibility.ts`, `confidenceProvenanceContract.ts` | `correlationBridge.ts` | `compute_autotune_recommendations` (`telemetry.rs:547`) | `kivi-protocol::autotune::{engine,aggregator,filter}` | Read-only calculation against `MemoryMap` & `datalog` snapshot | Displays cell AFR stats & recommendations; **Commit button permanently blocked** | **HARD-BLOCKED** (`PATH_B_MUTATION_BLOCKER_REASON` & policy gate) |
| **ECU Flashing, Seed-Key & UDS/Moto Diag** | `FlashPanel.tsx`, `FlashReadWriteTab.tsx`, `FlashDiagnosticsSection.tsx` | `flashController.ts`, `useFlashTransportHandlers.ts`, `dtcController.ts` | `flashBridge.ts`, `flashDiagBridge.ts` | `flash_*`, `attach_*`, `diag_*` (`flash_commands/*.rs`, `flash_diag.rs`, `flash_stream.rs`) | `kivi-flashing::{flash_engine,flash_safety,seed_key_registry,hardware_matrix,j2534_*,uds,honda_kline,ram_kernel}` | Writes recovery journal (`kivi-flashing/src/recovery_journal.rs`) and flight recorder; hardware TX fail-closed if Seed-Key unverified | Streams progress & activity log via Tauri events | **HW UNVERIFIED (`0/17`, `0/12`)** + `bridgeDiagReadLivePidsBatched` & 7 `kivi-flashing` engines unmounted |
| **Project (`.kiviproj`), Savepoints & Pop-Out Windows** | `InspectorProjectTools.tsx`, `DetachedWorkspaceWindow.tsx`, `StandaloneWindowHost.tsx` | `mapSessionProjectSlice.ts`, `useDesktopWindowFrame.ts` | `projectBridge.ts`, `windowBridge.ts`, `workspaceSyncBridge.ts` | Project & window commands (`project.rs`, `window_manager.rs`) | `kivi-project::{delta,savepoints}`, `window_manager` | Serializes `.kiviproj` ZIP/JSON savepoints & annotations | Syncs savepoints & detached windows | **WIRED** (`bridgeProjectListSnapshots`, `close_tool_window` unused) |
| **In-App Update Check, Download & Relaunch** | `UpdateModal.tsx` | `useUpdateStore.ts` | `updaterBridge.ts` | Update commands (`updater.rs:378,761`) | `updater.rs` + conditional `tauri_plugin_updater` | Downloads release installer, verifies SHA-256, spawns setup, flushes `workspace_session`, exits via `exit_for_installer` | Updates progress bar & prompt modal in `UpdateModal` | **CONDITIONAL PUBKEY** (Signed replace depends on `TAURI_UPDATER_PUBKEY` secret in CI) |

---

## 2. Tauri Command Surface Verification (`306` Total Commands)

- **Registration Parity:** `306` `#[tauri::command]` definitions in `src-tauri/src/` == `306` entries in `tauri::generate_handler![]` (`src-tauri/src/lib.rs`).
- **Frontend Consumption:** `288` commands (`94.1%`) are referenced by string literal in non-test `src/` TypeScript files.
- **Unreferenced Commands (`18` / `5.9%` with `0` non-test `src/` callers):**

| Category | Count | Exact Command & Source Location | Architectural Assessment |
|---|---:|---|---|
| **Genuine Disconnected Features (`AUD-P2-05`)** | 8 | `build_xcp_session_frames_cmd` (`commands/ecu_tools.rs:930`)<br>`inspect_live_emulator_trace_cmd` (`commands/ecu_tools.rs:1003`)<br>`parse_onboard_flash_log_cmd` (`commands/ecu_tools.rs:888`)<br>`export_ecu_xml_cmd` (`commands/formats.rs:193`)<br>`gm_e92_rle_compress` (`commands/formats.rs:596`)<br>`gm_e92_rle_decompress` (`commands/formats.rs:606`)<br>`pack_sgo_container_cmd` (`commands/formats.rs:617`)<br>`pack_frf_odx_cmd` (`commands/formats.rs:670`) | Backend commands + crate engines are implemented and tested (`kivi-telemetry`, `kivi-defs`, `kivi-formats`), compiled into the binary, and exported in `generate_handler![]`, but have no React UI surface or active trigger. |
| **Safety-Gated Primitive** | 1 | `ostrich_write_range_cmd` (`commands/ecu_tools.rs:734`) | Deliberately disconnected from UI live-write paths pending physical Ostrich 2.0 write gating (`ECU_TOOLS` only exposes attach/read/verify). |
| **Superseded / Internal Helpers** | 9 | `import_file_smart_cmd` (`commands/smart_import.rs:865`)<br>`parse_a2l_file` (`commands/definitions.rs:152`)<br>`parse_damos_file` (`commands/definitions.rs:283`)<br>`match_xdf_signatures_cmd` (`commands/definitions.rs:725`)<br>`parse_xdf_checksums_cmd` (`commands/ecu_tools.rs:328`)<br>`plan_differential_flash` (`commands/analysis.rs:135`)<br>`list_flash_modules_catalog_cmd` (`commands/ecu_tools.rs:1023`)<br>`chip_catalogue_count` (`catalogue_commands.rs:173`)<br>`close_tool_window` (`window_manager.rs:325`) | Replaced by richer workspace/unified IPC commands (`smart_import` multi-stage commands, `plan_differential_flash_raw`, `catalogue_stats`, Tauri `WebviewWindow::close()`). Safe dead-surface cleanup candidates after deprecation check. |

---

## 3. TypeScript Bridge Zero-Caller Exports (`34 / 337`)

Across `src/lib/bridge/*.ts` and top-level bridge files (`337` exported functions), **`34` exported functions** have `0` non-test callers in `src/`:

| Bridge Module | Unreferenced Export(s) (with line) | Significance |
|---|---|---|
| `src/lib/bridge/ecuToolsBridge.ts` | `bridgeUnpackFrfOdx` (`:721`) | Exposes `unpack_frf_odx_cmd` at bridge layer, never called by `DefinitionsTab.tsx` or `EcuToolsTab.tsx`. |
| `src/lib/bridge/ecuAnalysisExtBridge.ts` | `bridgeAppendBinEofCrc32` (`:86`) | Utility to append EOF CRC-32 unused by export modal or checksum workbench. |
| `src/lib/bridge/toolkitBridge.ts` | `bridgeComputeZHistogram` (`:459`) | Calls Rust `compute_z_histogram` silently; returns `null` on error while UI uses TS `telemetryHistogram.ts`. |
| `src/lib/flashDiagBridge.ts` | `bridgeDiagReadLivePidsBatched` (`:505`) | Batched OBD/UDS live PID poller built in bridge & Rust, never mounted in diagnostic tabs. |
| `src/lib/bridge/datalogBridge.ts` | `resetLocalDatalogState` (`:140`), `bridgeImportDatalogCsv` (`:201`) | Browser CSV helper unused because store invokes import/playback path directly. |
| `src/lib/bridge/projectBridge.ts` | `bridgeProjectListSnapshots` (`:35`) | Superseded by snapshot list returned inside loaded project state. |
| `src/lib/bridge/romBridge.ts` | `bridgeParseXdf` (`:64`), `bridgePlanDifferentialFlash` (`:558`), `bridgeDescribeFlashTarget` (`:707`) | Legacy direct wrappers superseded by workspace/raw variants. |
| `src/lib/bridge/diffScanBridge.ts` | `bridgeCompareLoadedRomRaw` (`:22`), `bridgeCompareRomBinaries` (`:134`), `bridgeBlindAutomap` (`:593`), `bridgeScanDensoInterleaved` (`:646`), `bridgeScanRomCurves` (`:711`) | Superseded by Blind V3 & `romMathBridge` diff wrappers. |
| `src/lib/workbenchBridge.ts` | `bridgeBlindAutomapV2Stream` (`:331`) | Legacy streaming V2 entry replaced by V3. |
| `src/lib/bridge/windowBridge.ts` | `parseWaveformBucketsBinary` (`:133`), `computeWaveformBucketsFromSlice` (`:156`), `searchPatternInSlice` (`:191`), `bridgeSaveBinFile` (`:332`) | Local helpers/legacy save helper left over after `HexdumpView` and `tauriBridge` consolidation. |
| `src/lib/bridge/sessionHistoryBridge.ts` | `normalizeRecentRomEntries` (`:85`), `toRustRecentRom` (`:150`), `fromRustRecentRom` (`:161`), `toRustTabsSnapshot` (`:172`), `fromRustTabsSnapshot` (`:191`) | Schema helpers retained in `sessionHistoryBridge.ts` with 0 runtime callers outside tests. |
| `src/lib/bridge/telemetryBridge.ts` | `bridgeGetConnectionStatus` (`:67`), `bridgeGetLatestTelemetry` (`:77`) | Superseded by event subscription / store polling. |
| `src/lib/bridge/ecuCapabilitiesBridge.ts` | `buildFallbackEcuCapabilityMatrix` (`:91`) | Test/fallback builder unused at runtime. |
| `src/lib/bridge/romMathBridge.ts` | `isStrictlyAscendingAxis` (`:127`) | Utility export tested only. |
| `src/lib/nativeMenuBridge.ts` | `dispatchNativeMenuAction` (`:57`) | Handled via `appMenuCallbacks.ts`. |
| `src/lib/updaterBridge.ts` | `parseSemverTuple` (`:80`), `isNewerVersion` (`:97`) | Unit-tested in vitest; Rust backend performs authoritative semver check (`updater.rs`). |
| `src/lib/windowControlsBridge.ts` | `bridgeWindowStartDragging` (`:275`) | Tauri `data-tauri-drag-region` attribute used directly instead of programmatic drag call. |
| `src/lib/workspaceSyncBridge.ts` | `unwrapSyncEnvelope` (`:66`) | Event unwrapper superseded by typed listener callback. |

---

## 4. Crate-Only Modules (`0` Callers in `src-tauri/src`)

| Crate | Unmounted Modules / Symbols | Notes |
|---|---|---|
| `kivi-flashing` | `ecu_cloning`, `nissan_hitachi`, `simos_uds_protocol`, `tp20_transport`, `universal_dumper`, `honda_bike_probe`, `bus_transmuter`, `bytecode_security_vm` (direct), `can_fd` (standalone) | Compiled and unit-tested in `kivi-flashing`, but never invoked from `src-tauri/src` (`AUD-P2-06`). (Note: `j2534_*`, `sa2_seed_key`, `flash_writer`, `region_overlap`, `chip_verifier`, `doip_transport`, `bench_hardware/protocol`, `uds_obd_pids`, `lzss_container`, `elm_device`, `serial_elm_wifi`, `specialized_flasher` ARE referenced internally by other `kivi-flashing` modules; `bench_hardware`, `bench_protocol`, `bus_silencing` also remain unreachable from Tauri). |
| `kivi-core` | `DifferentialFlashPlanner` (`sector.rs`), `FlashSiliconClassifier` (`flash_target.rs`), `kivi-core::hex_export` | `formats.rs` uses `kivi-formats::bmw_spdaten::{export_intel_hex, export_motorola_s3}` instead of `kivi-core::hex_export`; `DifferentialFlashPlanner` / `FlashSiliconClassifier` are only instantiated inside `kivi-core` tests and unmounted `nissan_hitachi`/`bench_protocol`. |
| `kivi-formats` | `bcb.rs` (`parse_bcb` / `read_bcb`), `merge_partial_read_into_full_bin`, `export_vbf_to_full_bin` | Tested in `kivi-formats/tests/bcb_test.rs` & `vbf_test.rs`; zero Tauri commands expose them (`AUD-P3-04`). |
| `kivi-telemetry` | `ram_hook.rs` (`RamHook`) | Unit-only; `xcp.rs`, `live_emulator.rs`, and `onboard_logger.rs` are imported by `ecu_tools.rs` only for 3 unreferenced commands. |
| `kivi-defs` | `float_map.rs` (`FloatMap`) | Separate float-map module unmounted in Tauri (standard XDF `f32` maps work via `kivi-defs::xdf`). |
| `kivi-scanner` | `pattern_search` masked wildcard (`??`) mode | Hexdump exposes literal search (`window_io/mod.rs`), not masked wildcard bytes (`AUD-P3-04`). |
| `kivi-physics` | `motorsport.rs`, `multi_cylinder.rs`, `stage2.rs`, `supercar.rs` | Physics domain submodules not mounted into `toolkit.rs` (`12` toolkit tabs cover fuel/air/airflow/rescale/timing/torque/transient/chemistry/sensor/chip/histogram/dtc). |

---

## 5. Desktop Authoritative Rust vs. Browser Fallback Parity Matrix

When kiviTuner runs in Vite browser preview (`!isTauri()`), `src/lib/` falls back to TypeScript implementations:

| Subsystem | Desktop Authoritative Path | Browser Preview Fallback (`src/lib/`) | Divergence / Silent Fallback Risk |
|---|---|---|---|
| **XDF Parsing & Legacy v1.11** | `kivi-defs::xdf::{parser,legacy_v111}` via `definitions.rs` | `src/lib/xdfParser.ts` -> `src/lib/xdf/{xdfLegacyV111,xdfHydrate,xdfMerge,xdfFinalizers}.ts` | **LOW** — Wave 3 aligned `isLegacyXdfV111` parity (`v0.1.7`), though large XDF DOMParser is slower than Rust quick-xml. |
| **Memory Map & Region Classification** | `kivi-scanner::rom_memory_map` & `kivi-core::memory_map` | `src/lib/memoryMapLocal.ts` | **LOW** — Layout matches; browser lacks raw disassembly/xref enrichment from V3. |
| **ECU Identity & Rule Matching** | `kivi-scanner::{ecu_fingerprint,rom_identity,map_classifier*}` | `src/lib/{romIdentityLocal,pairVerifyLocal}.ts`, `src/lib/classifier/*` | **LOW** — Shared schema in `ruleMatchingContract.ts` & `confidenceProvenanceContract.ts` enforces identical conservative states. |
| **OEM Checksum Verification** | `kivi-checksum::oem::registry` + `multi_ecu` (`ecu_tools.rs`) | `bridgeVerifyChecksum` (`Keihin 8-bit sum`) | **HIGH (`AUD-P2-01`)** — `mapDefsAndRomSlice.ts:88` (`detectDesktopOemSummary`) and `:838` (`verifyChecksum`) catch desktop OEM engine failures and silently fall back to `bridgeVerifyChecksum` without failing closed! |
| **Telemetry & Z-Histogram** | `TelemetryManager` + `DatalogManager` (`telemetry.rs`) | `telemetryHistogram.ts` (used in BOTH Desktop & Browser!), `datalogCsv.ts`, `datalogXdl.ts` | **MEDIUM (`AUD-P2-05`)** — Z-histogram is computed in TS even on Desktop (`bridgeComputeZHistogram` in `toolkitBridge.ts` unused); `SimulatorDriver` excluded from `TelemetryManager` on Desktop too (`AUD-P2-02`). |
| **Flash & Seed-Key Execution** | `kivi-flashing` (`flash_commands/*`) | None (Desktop Tauri-only; gracefully shows hardware-unavailable / preview status in UI) | **NONE** — Safe fail-closed separation. |

---

## 6. Concurrency, Type Safety & IPC Contract Audit Results

1. **Strict TypeScript Hygiene:** `0` occurrences of explicit `: any` or `as any` across all `228` non-test `.ts` / `.tsx` files in `src/`.
2. **Parameter Name & Arity Parity:** Across all `288` invoked Tauri commands verified by AST/regex inspection of `.ts` `invoke()` objects vs `#[tauri::command]` parameter lists, **`0` real mismatches or broken IPC calls** exist (`4` initial parser hits in `toolkit.rs:474`, `window_io/mod.rs:303,323`, and `analysis.rs:850` are valid optional `Option<T>` / serde-default fields).
3. **Rust Mutex & `.await` Safety:** Asynchronous telemetry and datalogging managers (`telemetry_manager.rs`, `datalog_manager.rs`) isolate I/O behind `tokio::sync::Mutex` or clone snapshots cleanly before `.await` (`connect().await` lock-free). No `std::sync::MutexGuard` is held across any `.await` suspension point. Single-instance updater cancellation (`DOWNLOAD_IN_FLIGHT` + `SHUTTING_DOWN` atomics in `updater.rs`) and `session_hydrated` write guard (`workspace_session.rs`) prevent shutdown overwrite races.
4. **Silent-Catch Inspection:** `src/stores/slices/mapDefsAndRomSlice.ts:88,838` contains silent fallback swallows on OEM checksum calls (`AUD-P2-01`); `src/lib/bridge/toolkitBridge.ts:459` logs warning and returns `null` (benign while unused).
