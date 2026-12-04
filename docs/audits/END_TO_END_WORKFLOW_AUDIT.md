# kiviTuner End-to-End Workflow Audit (Section 5 Journeys 1–10) — v0.1.7

- **Target Repository:** `/root/kiviTuner` (`main` @ `8ff4b716d4946bbec6543923b9f6941672a27f10`)
- **Methodology:** Traces Section 5 Journeys `1`–`10` verbatim across `UI -> React Store -> Hook -> TS Bridge -> Tauri IPC -> Rust Domain -> Storage/Hardware/Export`, separating live `HEAD 8ff4b71` execution from unit/mock suites and historical corpus runs `[Historical @ 3ed1c8d]`.
- **Evidence Scale (Section 7 Verbatim):** `L0` UI/doc claim | `L1` Source impl | `L2` App integration | `L3` Automated & E2E verified | `L4` Physical hardware / independent external validation.

---

## Executive Journey Summary (Section 5 Order)

| Journey | Prompt Section 5 Workflow | Overall Result | Evidence Level | Key Findings |
|---|---|---|---|---|
| **Journey 1** | **Basic ROM editing** (Open BIN -> ID -> scan -> open map -> edit -> validate -> save/export -> reopen -> compare) | **PASS** | `L3` | Verified in Stage 8 `--release` + Chromium GUI E2E (`8ff4b71`) |
| **Journey 2** | **Automatic mapping** (Open BIN -> Blind V3 -> classify -> confidence -> inspect -> confirm/reject -> persist -> reopen) | **PARTIAL** | `L3` (Scan/Inspect) / `L1` (Confirm Persist) | `AUD-P2-03`: No UI Confirm/Reject control persisting `EvidenceOrigin::ManualReviewed` across project reopen |
| **Journey 3** | **XDF workflow** (Import BIN + XDF -> compat -> parse -> inspect -> edit -> `SYNCGROUP` -> checksum -> export -> reopen) | **PASS** | `L3` | Legacy v1.11–modern XDF, `SYNCGROUP` sync (`resolveWritableSyncPeers`), & `3.83 MB` `32.6ms` benchmark verified |
| **Journey 4** | **Binary comparison** (Open 2 ROMs -> compare -> changed regions -> classify -> navigate -> export analysis) | **PARTIAL** | `L3` (UI Diff) / `L1` (`DifferentialFlashPlanner`) | UI diff & compare work; `AUD-P2-06` `DifferentialFlashPlanner`/`FlashSiliconClassifier` unmounted |
| **Journey 5** | **Checksum workflow** (Open ROM -> detect -> inspect -> repair -> verify -> export -> reopen -> independently verify) | **PASS WITH FALLBACK RISK** | `L3` | `AUD-P2-01`: `mapDefsAndRomSlice.ts:88,838` catches OEM errors & silently falls back to Keihin 8-bit |
| **Journey 6** | **Flash preparation and execution architecture** (Open ROM -> compat -> device -> session -> safety gates -> frames -> fail handling; NO physical writes) | **UNVERIFIED ON PHYSICAL HARDWARE** | `L3` (Mock/KAT) / **`L0` (Physical ECU)** | `AUD-INFO-01`: `0/17` matrix targets & `0/12` Seed-Key verified on silicon; fail-closed TX gate enforced |
| **Journey 7** | **Virtual ECU workflow** (Open virtual bench -> connect mock driver -> telemetry -> record -> stop -> replay -> export; simulated vs physical separated) | **PARTIAL** | `L3` (Playback/Correlation) / `L1` (`SimulatorDriver` Crate Only) | `AUD-P2-02`: `SimulatorDriver` excluded from `TelemetryManager::list_drivers()`; CSV/XDL playback works (`J-03`) |
| **Journey 8** | **Multi-document workflow** (ROM A + maps + savepoints -> ROM B edit -> switch A -> isolation -> restart -> reopen -> verify) | **PARTIAL** | `L3` (Isolation) / `L2` (Restart Persistence) | `v0.1.7` fixes multi-ROM tab mixing (`tabsByDocId`), **but** `AUD-P2-04` collapses restart undo history |
| **Journey 9** | **Definition import and management** (Import -> validate -> compat -> edit -> merge -> export -> reopen -> compare) | **PASS FOR XDF/KP/OLS (RO A2L/DAMOS)** | `L3` (XDF/KP/OLS) / `L2` (RO A2L/DAMOS) | A2L/DAMOS import-only; `export_ecu_xml_cmd` (`AUD-P2-05`) & VBF dialects (`AUD-INFO-03`) limited |
| **Journey 10** | **Cross-platform installation** (Build installer -> install -> launch -> project -> edit -> export -> close -> restart -> verify) | **PARTIAL (CI Build + Linux UI PASS / Win+macOS UNEXECUTED)** | `L3` (CI + Linux Web) / **`L0` (Native Win/macOS Runtime)** | `AUD-INFO-02` native Win/macOS UI/updater unexecuted locally; `AUD-P3-01..03` minor UX/crash-log gaps |

---

## Detailed Trace — Prompt Section 5 Journeys 1–10

### Journey 1: Basic ROM Editing
- **Expected Behavior:** Open `.bin` -> auto-identify ECU -> scan ROM -> discover maps -> open map -> edit values -> validate -> save -> export -> reopen exported `.bin` -> compare results.
- **Actual Implementation:** `KiviMenuBar.tsx` / `WorkspaceTabBar.tsx` -> `useAppDocumentActions.ts` -> `tauriBridge.ts` -> `commands/rom.rs` + `rom_session_lifecycle.rs` (`kivi-core::ingest`, `ecu_fingerprint`, `rom_memory_map`) -> `ScannerDrawer` / `BlindScanTab` -> `HeatmapTable` / `HexdumpView` (`rom_matrix_codec.rs`, `window_io/*`) -> `ExportChecksumModal` -> `kivi-core::bin_export` -> `BinDiffModal` (`kivi-diff`).
- **Test Performed:** `stage8_real_corpus_workflow_e2e_test` (`--release` on `8ff4b71`), `stage8_real_corpus_gui_e2e.py` (`8ff4b71`), `audit_ui_viewports.py` (`8ff4b71` across `1920x1080`..`640x480`).
- **Result:** **PASS** (`4/4` release workflow/perf tests, `12/12` Playwright GUI checks, `0` viewport overflow, `0` console/page errors).
- **Failure Points:** None blocking offline `.bin` editing; `AUD-P3-01` risks `Active:` header overflow on ultra-long map names at `>=1536px` (`WorkspaceViewport.tsx:379`).
- **Missing Coverage:** End-to-end GUI Playwright script chaining live cell edit -> save `.bin` -> reload -> automated byte diff assertion.
- **Evidence:** `L3`.

### Journey 2: Automatic Mapping (Blind V3 + Confirmation Persistence)
- **Expected Behavior:** Open `.bin` -> Blind V3 scan (`WS1`–`WS6`) -> candidate classification -> confidence evaluation -> inspect map -> confirm or reject -> edit -> persist confirmation -> reopen project -> verify persistence.
- **Actual Implementation:** `BlindScanTab.tsx` / `ScannerDrawer.tsx` -> `useAppScannerActions.ts` -> `scannerV3Bridge.ts` -> `commands/scanner_v3.rs` -> `kivi-scanner::blind_v3` (`blind_v2` geometry, `axis_detector`, `map_classifier*`, `map_confirmation*`, `confidence_provenance*`, `code_xref`) -> `EvidenceProvenanceDrawer.tsx` + `BlindV3SummaryBar.tsx` -> imports selected candidate into `useMapStore`.
- **Test Performed:** `stage8_real_corpus_workflow_e2e_test` (`973` tables on `Honda_CBR250RR_K64_N04`, `497` on `GM_P01_Silverado_12212156`), `stage9_real_corpus_performance_test` (`9` ROM sizes up to `8 MiB`), `stage8_real_corpus_gui_e2e.py`, plus crate corpus suites `[Historical @ 3ed1c8d]`.
- **Result:** **PARTIAL** — Blind V3 discovery, classification, 12-dimension confidence provenance display, and opening candidates into 2D/3D editors pass end-to-end, **but manual Confirm/Reject confirmation does not persist**.
- **Failure Points:** **`AUD-P2-03`** — Grepping `src-tauri/src/` for `ManualReviewed` / `confirm_candidate` returns `0` matches; UI offers opening/editing candidates (`EvidenceOrigin::AutoInferred`) without dedicated Confirm/Reject controls writing `EvidenceOrigin::ManualReviewed` back to Rust state & `.kiviproj` / `history.json`.
- **Missing Coverage:** Full project roundtrip test asserting human-reviewed `Confirmed` / `Rejected` status surviving save & reopen.
- **Evidence:** `L3` (Blind V3 discovery & inspection) / `L1` (Confirmation provenance model; `0` UI/IPC persistence callers).

### Journey 3: XDF Workflow (Compat, `SYNCGROUP`, Checksum, Export & Reopen)
- **Expected Behavior:** Import `.bin` + `.xdf` -> validate ROM compatibility -> parse definitions -> inspect maps -> edit -> `SYNCGROUP` peer update -> checksum check/repair -> export `.xdf` and `.bin` -> reopen and verify.
- **Actual Implementation:** `SmartImportConfirmationModal.tsx` / `DefinitionsTab.tsx` -> `commands/{smart_import*,rom_xdf_safety_gate,definitions,formats}.rs` (`kivi-defs::xdf/*`, incl. `legacy_v111`, `hydrate`, `xdf_export`; `kivi-scanner::definition_compatibility*`) -> `HeatmapTable.tsx` & `Surface3DView.tsx` (`resolveWritableSyncPeers` + `HeatmapSyncConfirmBanner` propagate synchronized writes across `SYNCGROUP` peers) -> `ChecksumsTab.tsx` / `ExportChecksumModal.tsx` -> `.bin` & `.xdf` export.
- **Test Performed:** `stage9_real_corpus_performance_test` (`3.83 MB` `32990-48L20-EU.xdf` `791` maps parsed in `32.6ms`, hydrated/compat `61.5ms`, `ExactVerifiedMatch` on `8ff4b71`), `stage8_real_corpus_gui_e2e.py` (`8ff4b71`), plus unit/corpus tests (`phase1c1_xdf_provenance_persistence_test`, `xdf_roundtrip_export_test`, `xdf_parity_wave1_test`, `3,947` XDFs & `2,980` pairs `[Historical @ 3ed1c8d]`).
- **Result:** **PASS** (`SYNCGROUP` exists across `5` files in `kivi-defs/src` and `24` files in `src/` including `HeatmapTable` & `Surface3DView` interactive edits).
- **Failure Points:** `export_xdf_xml_cmd` works cleanly; `AUD-P2-01` fallback risk can still mask OEM checksum detection exceptions before `.bin` export.
- **Missing Coverage:** Automated GUI Playwright test toggling a `SYNCGROUP` peer edit in `Surface3DView` and asserting simultaneous `.xdf` + `.bin` export & reopen.
- **Evidence:** `L3`.

### Journey 4: Binary Comparison
- **Expected Behavior:** Open two ROMs -> compare -> identify changed regions -> inspect differences -> classify changes -> navigate to affected maps -> export analysis.
- **Actual Implementation:** `BinDiffModal.tsx` / `MultiRomCompareModal.tsx` -> `diffScanBridge.ts` / `romMathBridge.ts` -> `commands/analysis.rs` (`compare_rom_binaries_with_address`, `compare_loaded_rom_raw`, `convert_diff_to_map`, `plan_differential_flash_raw`) -> `kivi-diff::{engine,address,convert,report}` + `kivi-core::address_translation` -> click-to-jump inside `HexdumpView` / `MapTreeSidebar` + CSV/report export (`exportHelpers.ts`, `export_tuning_report_cmd`).
- **Test Performed:** `kivi-diff` (`4` integration suites: `diff_test`, `address_diff_test`, `base_address_diff_test`, `report_export_test`) & `kivi-core` (`me7_address_translation_test`, `sector_parity_test`).
- **Result:** **PARTIAL** — Two-ROM comparison, base-address offset translation, regional difference grouping, map mapping (`convert_diff_to_map`), and diff report export work (`L2`/`L3`), while advanced erase-sector planning (`DifferentialFlashPlanner`) and `FlashSiliconClassifier` remain unmounted in UI (`AUD-P2-06`).
- **Failure Points:** `plan_differential_flash` (`analysis.rs:135`) & `bridgePlanDifferentialFlash` (`romBridge.ts:558`) have 0 UI callers; `DifferentialFlashPlanner` / `FlashSiliconClassifier` live inside unmounted flashing modules (`AUD-P2-06`).
- **Missing Coverage:** End-to-end Playwright script comparing two mismatched-base-offset ROMs and verifying exported diff CSV/HTML.
- **Evidence:** `L3` (Unit/Integ Diff) / `L1` (`DifferentialFlashPlanner`).

### Journey 5: Checksum Workflow
- **Expected Behavior:** Open ROM -> detect OEM/XDF checksums -> inspect regions -> repair supported checksum -> verify -> export -> reopen -> independently verify binary integrity.
- **Actual Implementation:** `ChecksumsTab.tsx` / `ExportChecksumModal.tsx` -> `mapDefsAndRomSlice.ts` + `exportChecksumGuard.ts` -> `ecuToolsBridge.ts` -> `commands/{ecu_tools,analysis,external_dll}.rs` -> `kivi-checksum::{multi_ecu,oem/registry,xdf_checksum,rolling_rom_table,external_dll}` (`55` engines: `26 Full` / `16 Partial` / `13 Experimental`).
- **Test Performed:** `stage8_real_corpus_workflow_e2e_test` (`Honda_CBR250RR_K64_N04` + `GM_P01_Silverado_12212156` on `8ff4b71`), `stage8_real_corpus_gui_e2e.py`, plus `18` `kivi-checksum` integration test suites.
- **Result:** **PASS WITH FALLBACK RISK** — Repair and pre-export coverage gating (`Full`/`Partial`/`Experimental`/`Unchecked`) work accurately in offline corpus runs, **except** an error-handling regression in `mapDefsAndRomSlice.ts`.
- **Failure Points:** **`AUD-P2-01`** (`src/stores/slices/mapDefsAndRomSlice.ts:88` `detectDesktopOemSummary` & `:838` `verifyChecksum`): wrapping OEM detection in `try { ... } catch {}` causes failures to silently fall through to `bridgeVerifyChecksum` (Keihin 8-bit sum); additionally, `16 Partial` engines omit RSA bootloader signatures (`flasher_may_be_required: true`) and `13 Experimental` engines lack hardware verification.
- **Missing Coverage:** Vitest asserting rejected `bridgeAutoDetectOemChecksums` transitions to `unchecked`/error instead of calling `bridgeVerifyChecksum`; native Windows execution of external `.dll` checksum plugins.
- **Evidence:** `L3` (Offline OEM/XDF repair) / `L1` (External Windows DLLs).

### Journey 6: Flash Preparation and Execution Architecture
- **Expected Behavior:** Open ROM -> validate target compatibility -> identify device -> establish session -> evaluate safety prerequisites -> construct protocol operations -> verify implementation and failure handling (NO physical flash execution).
- **Actual Implementation:** `FlashPanel.tsx` / `FlashTransportSection.tsx` / `FlashReadWriteTab.tsx` / `FlashSafetyChecklist.tsx` / `FlashSafetyFlightCard.tsx` -> `flashController.ts` -> `flashBridge.ts` -> `flash_commands/{attach,drivers,ops,mod,state}.rs` + `flash_diag.rs` + `flash_stream.rs` -> `kivi-flashing::{hardware_matrix,ecu_capabilities,seed_key_registry,flash_engine,flash_safety,hardware_kernel_session,uds,honda_kline,ram_kernel,j2534_*,openport2_serial,elm_device,socketcan_device,doip_*}`.
- **Test Performed:** `44` `kivi-flashing` integration suites (`j2534_*`, `sa2_seed_key_test` `2/2` MIT KAT, `kernel_session_test`, `recovery_journal_test`, `chain_integration_test`) + `flash_commands` & `ostrich_safety_boundary_test` Tauri integration tests. **`0` physical ECUs or adapters tested.**
- **Result:** **UNVERIFIED ON PHYSICAL HARDWARE** — Software safety gates fail-closed cleanly (`verified_for_live_hardware: false` on `12/12` Seed-Key algorithms; `17/17` targets marked `ExperimentalUntested`; `FlashSafetyChecklist` enforces 3-checkbox acknowledgement; recovery journal logs pre-flight steps).
- **Failure Points:** **`AUD-INFO-01`** (`0/17` HW targets & `0/12` Seed-Key families verified physically); **`AUD-P2-06`** (`ecu_cloning`, `nissan_hitachi`, `simos_uds_protocol`, `tp20_transport`, `universal_dumper`, `honda_bike_probe`, `bench_protocol` unreachable from Tauri/UI); **`AUD-P2-05`** (`bridgeDiagReadLivePidsBatched` & `ostrich_write_range_cmd` unexposed).
- **Missing Coverage:** Supervised physical ECU bench traces, real J2534 DLL runs on Windows, OpenPort/SocketCAN hardware roundtrips, Honda Shindengen challenge captures (`0` signatures in vault).
- **Evidence:** `L2` (IPC) / `L3` (Mock Bus & SA2 KAT) / **`L0` (Physical ECU & Transport Hardware)**.

### Journey 7: Virtual ECU Workflow (Simulated vs Physical Distinction)
- **Expected Behavior:** Open virtual bench -> connect mock driver -> start session -> acquire telemetry -> record -> stop -> replay -> export; cleanly separate simulated vs physical data.
- **Actual Implementation:** `TelemetryDevPanel.tsx` / `SupercarCluster.tsx` -> `useTelemetryStore.ts` -> `telemetryBridge.ts` / `datalogBridge.ts` -> `commands/telemetry.rs` + `telemetry_manager.rs` + `datalog_manager.rs` -> `kivi-protocol::{simulator,datalogger/*,correlation/*,autotune/*}`.
- **Test Performed:** `kivi-protocol` unit/integration tests (`simulator_deterministic_test`, `datalogger_session_test`, `datalog_xdl_test`, `datalogger_csv_test`, `datalogger_playback_test`, `correlation_test`, `autotune_test`), `datalog_commands` & `telemetry_commands` Tauri integration suites.
- **Result:** **PARTIAL** — Datalog recording infrastructure, CSV/XDL import/export, session playback (`load`/`start`/`pause`/`seek`/`speed`/`loop`), `getSourceBadgeInfo` distinction, correlation crosshair, and Auto-Tune preview work cleanly (`L3`), **but** connecting the built-in `SimulatorDriver` from UI is disconnected!
- **Failure Points:**
  1. **`AUD-P2-02`:** `SimulatorDriver` (`kivi-protocol/src/simulator.rs`) is omitted from `TelemetryManager::list_drivers()` (`telemetry_manager.rs` exposes only `obd2`, `ini_serial`, `adx_serial`, `obd2_wifi`), preventing an interactive virtual bench connection from `TelemetryDevPanel` without pre-loading a CSV/XDL log.
  2. **Blocked Auto-Tune Commit (`J-06`):** `AutoTuneReviewModal` Apply remains disabled (`PATH_B_MUTATION_BLOCKER_REASON`).
  3. **`AUD-P2-05`:** XCP frames, `inspect_live_emulator_trace_cmd`, and `parse_onboard_flash_log_cmd` have 0 UI callers.
- **Missing Coverage:** Playwright E2E driving virtual telemetry or CSV/XDL playback -> live crosshair cell highlight -> CSV/XDL re-export verification.
- **Evidence:** `L3` (CSV/XDL Playback & Correlation) / `L1` (`SimulatorDriver` Crate Unit Only) / **`L0` (UI Virtual Bench)**.

### Journey 8: Multi-Document Workflow (Savepoints, Tab Isolation & Restart Recovery)
- **Expected Behavior:** Open ROM A -> create maps and savepoints -> open ROM B -> edit ROM B -> switch to ROM A -> verify state isolation -> restart application -> reopen project -> verify persistence.
- **Actual Implementation:** `useWorkspaceTabsStore.ts` (`tabsByDocId`, `activeDocKey`, `tabs`) + `mapSessionProjectSlice.ts` + `InspectorProjectTools.tsx` -> `projectBridge.ts` (`commands/project.rs`, `kivi-project::{delta,savepoints}`) + `useWorkspacePersistence.ts` (`AUTO_SAVE_DEBOUNCE_MS = 250`, `hasHydratedRef`) -> `sessionHistoryBridge.ts` -> `workspace_session.rs` (`history.json` + `blobs/<sha256>.bin`, `session_hydrated` guard) + `lib.rs` `CloseRequested`.
- **Test Performed:** `stage8_real_corpus_gui_e2e.py` (multi-ROM workflow & definition unload keeping ROM), `stage9_real_corpus_performance_test` (`20x 8 MiB` cycle `0 KiB` net RSS growth), `kivi-project` (`delta_test`, `savepoints_and_annotations_test`), `workspace_session.rs` unit tests.
- **Result:** **PARTIAL** — Tab isolation (`v0.1.7` fix: per-doc `openEditors`), `.kiviproj` savepoints/annotations, and atomic `history.json` restart restore work without cross-ROM contamination, **but undo granularity collapses on desktop restart**.
- **Failure Points:** **`AUD-P2-04`** — `workspace_session.rs:734-740` squashes all byte differences against baseline into a single `"Restored session edits"` `UndoHistory` item and drops redo history across restarts; docs above `32` files / `256 MiB` total size hit persistence eviction bounds.
- **Missing Coverage:** Full Tauri desktop multi-process launch -> edit A & B -> kill/close -> relaunch E2E test verifying per-step undo and savepoints together.
- **Evidence:** `L3` (Tab Isolation & `.kiviproj`) / `L2` (Desktop Restart Session).

### Journey 9: Definition Import and Management
- **Expected Behavior:** Import definition -> validate -> inspect compatibility -> edit definition -> merge -> export -> reopen -> compare metadata and map integrity.
- **Actual Implementation:** `DefinitionsTab.tsx` / `XdfMergeControls.tsx` / `MapPropertiesModal.tsx` -> `definitions.rs`, `rom_xdf_safety_gate.rs`, `rom_xdf_workspace.rs`, `formats.rs` (`kivi-defs::{xdf/*,xdf_export,ecu_xml,ecu_ini,csv_import}`, `kivi-scanner::{definition_compatibility*,a2l_parse,damos_parse,kp_parse}`, `kivi-formats::{ols_project,vbf,phf,odx_flash}`).
- **Test Performed:** `stage9_real_corpus_performance_test` (`8ff4b71`), `kivi-defs` (`20` test suites incl. `xdf_merge_parity_test`, `xdf_roundtrip_export_test`, `phase1b_cross_format_test`), `kivi-formats` (`8` test suites), plus `[Historical @ 3ed1c8d]` corpus sweeps (`3,947` `.xdf`, `9/9` A2L, `7/7` DAMOS, `11/11` KP, `10/10` OLS, `14/19` EcuFlash XML).
- **Result:** **PASS FOR XDF/KP/OLS (LIMITED FOR A2L/DAMOS/XML/VBF)** — XDF (v1.11 & modern), `.kp`, and `.ols` support import/merge/edit/export/reopen cleanly; A2L and DAMOS are read-only import; EcuFlash XML export & VBF/SGO/FRF pack commands sit disconnected.
- **Failure Points:** **`AUD-INFO-03`** (read-only A2L/DAMOS/PHF/ADX; simplified VBF dialect); **`AUD-P2-05`** (`export_ecu_xml_cmd`, `pack_sgo_container_cmd`, `pack_frf_odx_cmd`, `bridgeUnpackFrfOdx`, `gm_e92_rle_{compress,decompress}` have 0 UI callers).
- **Missing Coverage:** GUI Playwright test exercising XDF Merge + `MapPropertiesModal` edit + XDF Export + re-import byte comparison.
- **Evidence:** `L3` (XDF/KP/OLS) / `L2` (A2L/DAMOS/INI/VBF).

### Journey 10: Cross-Platform Installation, Launch, Persistence & Update
- **Expected Behavior:** Build installer -> install -> launch -> open project -> edit ROM -> export -> close -> restart -> verify persisted state (plus in-app updater handoff).
- **Actual Implementation:** `.github/workflows/build-desktop.yml` (creates `10` `v0.1.7` assets + `SHA256SUMS.txt` via `tauri-action@v1` & `kivi-win-setup`) + `packaging/linux/kivituner-setup` + `updater.rs` (`check_app_update`, `--update --wait-pid`, `shutdown_all_windows_and_exit`, `replace_appimage_atomic`, `tauri_plugin_updater` when `TAURI_UPDATER_PUBKEY` present) + `workspace_session.rs`.
- **Test Performed:** `v0.1.7` CI checks `47381769897` + `47381789254` (`8/8` success), `test_kivituner_setup.py` + `--self-check`, `test_build_win_payload.py`, `kivi-win-setup` unit tests (in CI Win/Linux), Playwright `dist/` `6`-viewport audit (`8ff4b71`). **Native Windows & macOS installers were NOT interactively run during this Linux-hosted audit.**
- **Result:** **PARTIAL** — CI packaging succeeds cleanly across all 5 targets (`L3` CI build), Linux scripts & payload builders pass unit checks (`L3`), **but native Windows WebView2 / `--update --wait-pid` relaunch and macOS `WKWebView` bundle launch remain unverified interactively here**.
- **Failure Points:**
  1. **`AUD-INFO-02`:** Native Windows WebView2 scrollbar render, Authenticode unsigned SmartScreen UX, `--update --wait-pid` relaunch, macOS `WKWebView`/signing/notarization unexecuted locally; `build-desktop.yml:174` skips `cargo test` on `macos-x64`.
  2. **`AUD-P3-01`:** `WorkspaceViewport.tsx:379` `Active:` span unbounded on long map names (`>=1536px`).
  3. **`AUD-P3-02`:** No `std::panic::set_hook` crash log / minidump persistence.
  4. **`AUD-P3-03`:** `packaging/linux/kivituner-setup:2548` shows stale `0.1.4` preview string.
- **Missing Coverage:** End-to-end interactive test installing `.exe` on Windows 10/11 and `.dmg` on macOS, editing a ROM, exporting, updating via `--update --wait-pid`, and reopening with persisted session verified.
- **Evidence:** `L3` (CI Build & Linux Web UI) / `L1`–`L2` (Updater & Setup Unit) / **`L0` (Native Windows/macOS Runtime)**.
