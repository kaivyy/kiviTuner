# Changelog

All notable changes to kiviTuner are documented in this file.

## [0.1.12] - 2026-12-07

### Added & Changed
- **Zero-Conflict Single-XDF & Blind+XDF Canonical Reconciliation:** Eliminated false self-conflicts across overlapping definitions from the same XDF source (verified on large 4,084-map OEM XDF definitions), distinguished `dtype`/`endian` canonical keys without boolean collisions, upgraded Blind inferred axes cleanly into ROM-backed XDF definitions without duplicate conflicts, avoided orthogonal bitmask flag collisions on shared bytes, and hardened three-way `resolve_map_conflict` scrubbing across Rust (`workspace_reconcile.rs`) and browser fallback (`workspaceReconcileLocal.ts`).
- **Cross-Document Write Guards, Lock Ordering & Authoritative Outcomes:** Added `expected_doc_id` / `with_expected_doc_guard` (`RomDocumentStore::check_expected_active`) across ROM mutation, checksum repair, XDF patch, and project snapshot/savepoint commands (`window_io/`, `rom.rs`, `definitions.rs`, `ecu_tools.rs`, `project.rs`) so stale tab requests cannot mutate a newly switched document; fixed `xdf_definitions`-before-`undo` lock ordering in `undo_rom_edit_inner`/`redo_rom_edit_inner`; and returned `PatchCommitOutcome` from `update_map_matrix_inner` (`bridgeUpdateMapMatrixWithOutcome`).
- **Read/Write Integrity, Matrix Bounds & UI Hardening:** Fixed signed `i8`/`i16`/`i32` bitmask conversion (`unsignedBitsToDtypeRaw` in `scalarFlagModel.ts` / `ScalarFlagEditor.tsx`), enforced strict cell bounds, `dtypeNumericBounds`, `checkedCellByteOffset`, and monotonic axis resampling checks in `matrixRom.ts`, hardened `searchSyntax.ts` Simple/Adv literal & `status:` queries, added `Surface3DView` `handlePointerCancel`, fixed `KiviWaveform` endian/slice cache invalidation (`waveformCanvasRender.ts`), and resolved edge-case bugs across `FloatingWindow`, `StandaloneWindowHost`, `BinDiffModal`, `MultiRomCompareModal`, `CalibrationWorkbenchModal`, and toolkit/diagnostics controllers.
- **Store Race-Condition Elimination & Desktop/Browser Parity:** Isolated async sequences (`fixChecksumSeq`, `docListSeq`, `safetySeq`, `connectionEpoch`, `defLoadSeqRef`, `remoteRefreshCountRef`), split `hydrateAndSyncMaps` (`pushDefsToBackend`) to prevent ROM edits or tab switches from clobbering backend definitions, deferred browser slot mutations until post-await staleness checks pass, and rejected `NaN`/negative/out-of-bounds writes in `patchRomBytes`.
- **Bounded RAM Budgets & Zero-Copy Flash Streaming:** Added `64 MiB` byte-budget eviction for Rust undo (`DEFAULT_MAX_UNDO_BYTES`), browser undo (`MAX_BROWSER_UNDO_BYTES`), and project savepoints (`MAX_SAVEPOINTS_BYTES`), capped frontend matrix cache at `262_144` cells (`MAX_MATRIX_CACHE_CELLS`), reconstructed project snapshots on borrowed slices (`reconstruct_rom_at_commit`), removed duplicate ROM cloning in `flash_ecu_workspace_stream` and desktop `FlashPanel` zero-copy streaming/dump cleanup, and trimmed heavy transient fields from `buildUiSessionSnapshot`.
- **Documentation, Path Hygiene & Version Bump (`0.1.12`):** Replaced local corpus path literals in `map_explorer_reconciliation_test.rs` with `kivi_core::corpus_test_support`, updated `README.md`, `docs/guides/`, and in-app help copy (`howToUseData.ts`), and bumped all workspace, frontend, Tauri, updater, and installer metadata to `0.1.12`.

## [0.1.11] - 2026-12-07

### Added & Changed
- **Pre-Flash Safeguards, Recovery Vault & ECU Read/Write Hardening:** Strengthened end-to-end ECU read/write workflows across `kivi-flashing`, `src-tauri/src/flash_commands/`, and `FlashPanel` / `flashController.ts`, adding structured pre-flight safety checks (`PreFlightSafetyChecks`, battery and recovery context enforcement, `SafetyContext`, `FlashExtendedPolicy`), crash recovery journal/vault state (`RecoveryJournalManager` / `FlashRecoveryStatusPayload`), and UDS/K-Line/J2534 protocol hardening.
- **OEM Checksum Registry (`56` Engines: `25 Full`, `17 Partial`, `14 Experimental`):** Added `subaru_hitachi_rh850` (`4 MiB` Hitachi RH850 LE16 word sum = `0x5AA5` with balance compensation `@0x3EFF7E`, `Experimental` tier) and reclassified `bmw_ms45` (`BMW Siemens MS45 / MS45.1`) from `Full` to `Partial` (`flasher_may_be_required: true`) so OEM RSA-512 regions are explicitly preserved.
- **Diagnostic Terminal Protocol Firewall & Active `0x2F` IO-Control Cleanup:** Added explicit Protocol Firewall blocking/alerts in `RawTerminalSubtab` and automatic ECU return cleanup for active UDS `0x2F` InputOutputControlByIdentifier overrides when exiting or switching tabs in `UdsServiceSubtab`.
- **Editor Validation, Export Guard & Dead-Code Pruning:** Enforced stricter 2D heatmap cell validation, synchronized Export Checksum Guard preflight handling, and removed dead internal modules in `crates/kivi-defs`.
- **Documentation & Version Bump (`0.1.11`):** Bumped all workspace, frontend, Tauri, updater, and installer metadata to `0.1.11` and updated `README.md`, `docs/guides/`, and in-app help copy (`howToUseData.ts`, `howToUseI18n.ts`) to reflect the `56` OEM checksum engines and pre-flash safeguards.

## [0.1.10] - 2026-12-06

Persisted Blind Auto V3 discovery state across panel toggles and Workbench sessions, unified zero-duplicate incremental reconciliation across definitions and Blind scans, reduced desktop IPC and Blind scanner peak memory allocations, and polished narrow-width layouts in Map Explorer, Provenance drawers, and Calibration Workbench ([v0.1.10 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.10)).

### Added & Changed
- **Persistent Blind Auto V3 Cache (`useBlindScanStore`) & Workbench Sync:** Moved Blind V3 progress, reports, discovered tables, active tab, and filter state out of `ScannerDrawer` local component state into a single-active-ROM Zustand store (`src/stores/useBlindScanStore.ts`) shared with `CalibrationWorkbenchModal`, retaining scan progress and results across panel closes/reopens while automatically cancelling and clearing cache on ROM switch or unload.
- **Zero-Duplicate Incremental Reconciliation (`ReconcileMode::MergeIncremental`) & Definition Cross-Match:** Added incremental merge reconciliation across Rust (`workspace_reconcile.rs`, `rom_xdf_workspace.rs`, `rom.rs`) and browser fallback parity (`workspaceReconcileLocal.ts`), plus Blind-to-Definition cross-match indicators (`blindDefinitionMatch.ts`) linking discovered candidates directly to matching loaded definitions without nested `Auto-Detected` folder duplicates.
- **Low-Memory Desktop IPC, Rulepack Caching & Heap Compaction:** Switched desktop Smart Import payloads to chunked base64 (`bytes_b64` with `bytes: null` in `smartImport.ts` / `smart_import.rs`), reused shared `Arc<[u8]>` ROM snapshots (`shared_rom_snapshot()`), omitted empty `BlindTable.matrix` buffers from Blind V3 IPC responses, cached `rulepack_v3_distilled.json` via `OnceLock` (`default_v3_db_ref`), tallied `MapConfirmationCounts` via `record_confirmation_outcome` without cloning full reports, shrunk Blind V2 prefix-index tiles to `128 KiB` with sequential per-kind and per-endian lifetimes, capped Rayon scanner workers (`configure_scanner_thread_pool(4)`), and added Windows `HeapCompact`/`K32EmptyWorkingSet` calls in `src-tauri/src/procwatch.rs` unlocked after ROM loads, Smart Imports, and Blind V3 scans.

### Fixed
- **Map Explorer Conflict/Action Collisions & Category Placement:** Resolved horizontal overlap between conflict status pills and Split/Edit/Delete controls in `MapTreeSidebar`, and imported Blind V3 tables cleanly into unified category groups without redundant nested `Auto-Detected` folders.
- **12-Dimension Confidence Profile & Workbench Responsive Alignment:** Wrapped long target keys and fixed grid overflow inside `EvidenceProvenanceDrawer`, and aligned Calibration Workbench Blind V3 action bars (`Provenance`, review actions, import, draft actions) cleanly across `520 px` to `960 px` viewports (`BlindScanTab.tsx`, `BlindDefinitionDraftPanel.tsx`, `BlindReviewActionControls.tsx`).

### Security & Safety
- **Offline Workbench Scope & Live Hardware Fail-Closed Posture:** Preserved `verified_for_live_hardware: false` across all `12/12` registered Seed-Key engines and unconditional hard-blocking on `AFR Auto-Tune Apply` across all 6 compatibility grades.

## [0.1.9] - 2026-12-06

Unified and hardened `Map Explorer` with beginner-friendly `Simple`/`Adv` modes and Rust-authoritative canonical definition reconciliation, fixed startup and transition `ActivityRail` active-state synchronization, compacted the bottom `StatusBar` from `34 px` to `26 px`, introduced restrained `--kivi-border-subtle` shell separators across dark and light themes, eliminated drawer resize animation flicker, and sanitized repository paths and docs for clean portable distribution ([v0.1.9 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.9)).

### Added & Changed
- **Map Explorer Unification & Canonical Reconciliation:** Redesigned `MapTreeSidebar` with beginner-friendly `Simple` mode and full-featured `Adv` mode, consolidated filters into a single `Filters` popover with active-filter badge, removable filter chips, and one-click reset (`MapExplorerFiltersPopover`), retained responsive `180..520 px` virtualized category trees with keyboard navigation, added discriminated workspace/explorer empty states (`mapExplorerEmptyState.ts`), and established Rust-authoritative canonical map identity with `ReconcileMode::Merge` across XDF, A2L, DAMOS, ECU XML, INI, KP, OLS, Blind V3, and Custom sources (including explicit conflict records, `InspectorSidebar` conflict resolution, verification stamps invalidated on edit, and per-ROM draft isolation).
- **Desktop Shell Polish (`ActivityRail`, `StatusBar`, Restrained Borders):** Fixed startup and panel-transition `ActivityRail` active-state desynchronization (`activityRailModel.ts`, strict single-active invariant, roving keyboard navigation); compacted bottom `StatusBar` from `34 px` to `26 px` (`--kivi-statusbar-h: 26px`, `statusBarModel.ts`, subtle hairline dividers, `>= 11 px` typography, borderless ghost Undo/Redo buttons, and `React.memo`-isolated `EcuStatusBarIndicator`); added restrained neutral border tokens (`--kivi-border-subtle`) across Carbon Dark and Lab Light workspace panels; and bumped all 14 workspace crates, frontend manifests, installers, and bilingual guides cleanly to `0.1.9`.
- **Repository & Test Portability Hygiene:** Ignored `docs/report/` in `.gitignore`, removed dead links to ignored local reports in `README.md`, and replaced hardcoded local host paths across documentation, `corpus_test_support.rs`, Rust corpus integration tests, and scanner examples with environment variables (`ECU_MASTER_DB`, `KIVI_ECU_REPOS_DIR`, `KIVI_CHECKSUM_DLL_DIR`, `KIVI_TUNING_SUITES_DIR`).

### Fixed
- **Drawer Resize Animation Flicker:** Extracted shared `useDrawerAnimClass` (`src/hooks/useAnimatedPresence.ts`) across `MapTreeSidebar`, `ScannerDrawer`, and `InspectorSidebar` so dragging drawer resize handles never restarts `opacity: 0` mount animations.

### Security & Safety
- **Offline Workbench Scope & Live Hardware Fail-Closed Posture:** Preserved `verified_for_live_hardware: false` across all `12/12` registered Seed-Key (`SecurityAccess 0x27`) engines (untested on physical ECU hardware, fail-closed blocked before frame TX) and kept `AFR Auto-Tune Apply` hard-blocked across all 6 compatibility grades.

## [0.1.8] - 2026-12-05

Closed Waves 1–5 product gaps on top of `v0.1.7`: fail-closed OEM checksum error handling, persistent step-by-step Undo/Redo and Blind V3 `ManualReviewed` Confirm/Reject lifecycles across desktop restarts and `.kiviproj`, opt-in `virtual_simulator` isolation with hardware Read/Flash blocking, Rust-unified `compute_z_histogram`, pruned IPC surface (`290` registered handlers with AST allowlist CI enforcement), read-only `DifferentialFlashPreview` sector/silicon previews, PII-scrubbed panic crash diagnostics under `crashes/`, responsive long-name truncation across `7` viewports, `macos-x64` CI test compilation parity, and aligned bilingual documentation ([v0.1.8 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.8)).

### Security & Safety
- **Fail-Closed Desktop OEM Checksum Handling:** Eliminated silent catch-block fallback from desktop OEM checksum detection into 8-bit Keihin sum (`src/stores/slices/mapDefsAndRomSlice.ts`) and non-missing-handler fallback in `ecuCapabilitiesBridge.ts`; real OEM backend failures now reset `checksumStatus` to `null` (`unchecked`) and `checksumCoverage` to `'unverified'`, blocking silent unverified exports.
- **Simulated Telemetry Isolation:** Added opt-in `virtual_simulator` (`virtual_simulator`, `:dyno`, `:street`, `:low_battery`) with `# simulated: true|false` CSV metadata round-tripping, conditional `SIMULATED BENCH DATA — NO PHYSICAL ECU` banner (displayed only for active simulator/playback sessions), and hard Read / UDS `0x23` / Flash blocking in both Rust (`guard_physical_flash_against_simulator`) and React (`FlashPanel.tsx`).
- **Bounded PII-Free Panic Crash Diagnostics:** Installed a deadlock-safe `std::panic::set_hook` writer (`src-tauri/src/crash_diagnostics.rs`) with non-blocking `try_lock` session preservation, home/username path redaction, 20-report retention capping under `app_data_dir/crashes/`, and read-only **Export Diagnostic Bundle** in `AboutModal.tsx`.
- **IPC & Bridge Surface Audit:** Pruned 22 superseded/unmounted Tauri IPC commands from `generate_handler![]` and 7 unused bridge exports, while adding `src/__tests__/lib/ipcAllowlist.test.ts` as an automated CI gate keeping `ostrich_write_range_cmd` as the sole intentionally isolated command.

### Added & Changed
- **Step-by-Step Undo/Redo & Manual Blind V3 Persistence:** Added bounded step-by-step Undo/Redo history snapshots (`export_bounded_snapshot` / `restore_validated`) across desktop restarts (`history.json`), plus persisted **Confirm / Reject / Clear** Blind V3 manual reviews (`EvidenceOrigin::ManualReviewed`) across `ScannerDrawer`, `BlindScanTab`, desktop sessions, multi-ROM tab switching, and `.kiviproj` bundles with zero ROM byte mutation.
- **Unified Z-Histogram & Calibration Utilities:** Consolidated Z-histogram evaluation onto Rust `compute_z_histogram` (upgrading `HistogramTracer::find_axis_index` for ascending/descending axes & equidistant tie-breaking parity), exposed masked `??`/`?` wildcard hex search (`search_rom_masked_pattern` via `MaskedSignatureScanner`), added `merge_partial_read_cmd` (`merge_partial_read_into_full_bin`) and escaped `export_ecu_xml_cmd` UI workflows, and routed multi-PID diagnostic polling through `diag_read_live_pids_batched`.
- **Read-Only Differential Sector & Silicon Preview:** Exposed `DifferentialFlashPreview` in `FlashPanel` and `BinDiffModal` surfacing JEDEC silicon layouts, Boot protection badges, `AMD Am29F400BT` `0x40000..0x70000` partition-gap disclosures, and modified sector plans without hardware writes.
- **CI, Installer & Responsive UI Hygiene:** Fixed `WorkspaceViewport` `Active:` long-name truncation verified across 7 viewports (`1920x1080`..`640x480`), synchronized `packaging/linux/kivituner-setup` preview version formatting, resolved all non-protected Rust Clippy warnings, and enabled `macos-x64` test compilation/execution parity in `.github/workflows/build-desktop.yml`.

## [0.1.7] - 2026-12-04

Hardened Seed-Key correctness and live-hardware safety boundaries (`12/12` `verified_for_live_hardware: false`, not physically hardware-tested), added per-ROM isolated workspace tabs and desktop session/Recent ROM recovery, closed the Windows in-app update close/relaunch lifecycle with dark/light WebView2 scrollbars, closed TS↔Rust Legacy `v1.11` XDF and equation parity gaps, accelerated `4–8 MiB` scanner and hex/checksum paths, resolved compact `640x480` responsive/hover viewport regressions, and consolidated TS and offline CI test suites ([v0.1.7 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.7)).

### Security & Safety

- **Seed-Key Wave S1/S2 Remediation & Physical Hardware Disclosure:** Fixed Honda Shindengen active-workspace ROM signature extraction (`honda_shindengen_rom`, `honda_shindengen_recovery`), eliminated silent `algo_param` truncation and hex/opcode parser fallbacks, aligned `VAG SA2` VM parity (verified `2/2` MIT known-answer vectors offline), labeled `bosch_edc16` and `KawasakiKdsProtocol::calculate_kds_key` explicitly as simulated placeholders, and strengthened fail-closed guards in live transport `KernelSession` implementations so unverified writes block before transmitting frames. **None (`0 / 12`) of the registered Seed-Key engines have been tested on physical ECU hardware (`verified_for_live_hardware: false`).**
- **Rust Bounds, `EvalContext`, & Savepoint Sync:** Enforced bounded table/axis allocation caps (`MAX_TABLE_CELLS`, `MAX_AXIS_POINTS`) in `crates/kivi-defs/src/xdf/legacy_v111.rs`, strict `EvalContext` & equation checks, bounded project savepoints (`MAX_SAVEPOINTS = 64`), serialized session persistence locking (`session_disk_lock`), and synchronized frontend/backend workspace documents and savepoints (`phase1c_tauri_parity_test`).
- **Windows Updater & Installer Process Hardening (`kivi-win-setup`):** Added single-flight update download locking (`DOWNLOAD_IN_FLIGHT`), idempotent multi-window shutdown (`SHUTTING_DOWN`), explicit `%SystemRoot%\System32` paths (`taskkill.exe`, `cmd.exe`), `QueryFullProcessImageNameW` image path verification (`\kivituner.exe`) excluding own PID, symlink metadata checks (`is_safe_regular_file`), hardened elevated staging nonces, non-`C:` Windows drive protection (`is_forbidden_install_dir` / `targets_privileged_location`), and verified-path `LaunchExe`.
- **Auto-Tune Apply & Corpus Read-Only Guarantees:** Retained unconditional hard-blocking on `AFR Auto-Tune Apply` across all `6` compatibility grades (`AutoTuneReviewModal`) and verified external corpus fixtures remain strictly read-only.

### Added & Changed

- **Per-ROM Isolated Tabs & Desktop Session Recovery:** Added `tabsByDocId` and per-document `detachedTabs` snapshots in `useWorkspaceTabsStore` so multi-ROM tabs never bleed across open binaries, added atomic desktop session recovery (`history.json` + content-addressed `blobs/<sha256>.bin`, pre-hydration shutdown guard via `session_hydrated`, `MAX_PERSISTED_DOCS = 32`, `MAX_TOTAL_RESTORED_BYTES`, and cross-window `flush-session` sync), and persistent `Recent ROMs` history across desktop and browser sessions.
- **Windows Updater Handoff & Theme Scrollbars:** Added `--update --wait-pid` installer handoff (`exit_for_installer`), install-target preservation (`resolve_initial_install_target`), automatic running-instance close/wait/relaunch in `kivi-win-setup`, and custom Chromium 121+ WebView2 dark/light scrollbars across both the desktop workbench (`globals.css`) and Windows installer (`ui_html.html`) with `DWMWCP_ROUND` (`8px`) corner alignment.
- **TS↔Rust XDF Legacy `v1.11`, Equation & Checksum Parity:** Added `src/lib/xdf/xdfLegacyV111.ts` matching Rust `legacy_v111.rs`, supported `$` hex literals in `parseIntXdf`, preserved strict `<datasize>` / `<sumsize>` / bit-width diagnostics without cross-field error clobbering, enabled 2-pass `repairXdfChecksumsTs`, clamped `vis_level` to `0..=10`, and replaced silent equation inversion fallback with strict throwing `invertEquation` + optional `tryInvertEquation`.
- **Corpus Profiling & Expanded Offline CI Gates:** Added stratified offline/corpus regression profiles (`tests/scripts/run_corpus_profile.sh` Profiles A/B), `tests/scripts/ecu_corpus_tools.py`, Stage 3–9 real-corpus stress/XDF/BlindV3/GUI/performance gates (`stage8_real_corpus_gui_e2e.py`), consolidated frontend test suites under `src/__tests__/` (`0` outside, `0` test files bundled into `dist/`), and expanded `tests/scripts/run_serial_ci_suite.sh` & `.github/workflows/ci-regression.yml`.

### Fixed

- **Multi-ROM Tab Isolation, Session Sync & Updater Races:** Pruned deleted/unloaded map tabs cleanly (`pruneMissingMapTabs`), prevented `'__unscoped__'` tab bleed when closing the last ROM, isolated `importSmartFiles` / `refreshRomSession` / inactive `closeRomDocument` / `clearRecentRoms` against stale async responses, prevented empty `history.json` overwrites before startup hydration completes, and surfaced up-to-date/error feedback in the updater modal.
- **Responsive & Hover Viewport Remediation:** Fixed `RomMemoryMapBar` hover height jitter, cached DOM hover HUD geometry in `KiviWaveform`, added viewport-adapting `fillHeight` + `h-dvh` root containers, converted `HeatmapDialogs` into validated accessible fixed modals, widened inline hex editors, wrapped narrow modal toolbars (`BinDiffModal`, Workbench tabs, `FlashTransportSection`), and fixed compact `640x480` waveform canvas starvation by collapsing redundant embedded banner/map-bar chrome below `600px` viewport height.
- **Rust Hygiene:** Resolved `clippy::manual-clamp` in `legacy_v111.rs` and `clippy::needless_borrow` in `blind_v2/mod.rs`.

### Performance

- **Ingest, Verification, Checksum & Blind V3 Scaling (`4–8 MiB`):** Replaced per-byte `BTreeMap` in `crates/kivi-core/src/hex_ingest.rs` with contiguous coalescing `SparseMemoryBuffer` + shared `decode_hex_bytes`, delegated `ChipVerifier` to `kivi_core::verify`, switched VAG Bosch `crc32_vw_mpeg2` to LUT `crc32_mpeg2`, parallelized `classify_rom_blocks_v2` via Rayon, reused `cal_ranges` and `xref_report` across `blind_v3`, replaced linear XREF/rule lookups with binary search and `RuleMcuConstraintIndex`, removed telemetry per-frame clones, and moved heavy XDF inspection off `AppState` locks in `smart_import.rs` (reducing `Stage 9` `--release` 4–8 MiB `BlindV3` times: `4 MiB` `8.90s -> 6.95s`, `7.5 MiB` `9.11s -> 8.03s`, `8 MiB` `11.31s -> 10.75s`, with `0 KiB` net RSS growth across 20 open/close cycles).

### Documentation

- Updated workspace version to `v0.1.7`, refreshed [README.md](README.md), packaging guides, Indonesian user guides (`docs/guides/how-to-use-id/`), in-app tutorial data (`howToUseData.ts`), Seed-Key audit/evidence docs (`docs/security/seed-key-audit/`), and added [KIVITUNER_COMPREHENSIVE_REMEDIATION_REPORT.md](docs/report/quality/KIVITUNER_COMPREHENSIVE_REMEDIATION_REPORT.md) with explicit notices that all `12/12` Seed-Key algorithms remain untested on physical ECU hardware.

## [0.1.6] - 2026-12-01

Improved ROM discovery ergonomics, preserved Blind Scan and Custom maps alongside external XDF overlays with independent definition unloading, fixed direct `2D Table` switching from `Map Explorer`, and eliminated white corner artifacts around rounded sub-windows on Windows ([v0.1.6 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.6)).

### Added

- **Independent XDF Definition Unloading (`Unload Definitions (Keep ROM)`):** Added backend command `unload_workspace_definitions`, frontend store action `unloadDefinitions`, native/top menu item **`Unload Definitions (Keep ROM)`** (`def.unload-xdf`), and inline **`Unload Defs`** control inside `Map Explorer -> Defs` so external XDF/definition overlays can be removed cleanly without closing the active ROM or clearing `Blind` / `Custom` maps.

### Fixed

- **Non-Destructive `Defs` Overlay Over `Blind` & `Custom` Maps:** Updated `parse_xdf_content`, `load_xdf_workspace`, `import_files_batch_smart_cmd`, `loadXdfString`, and `importSmartFiles` with `merge_preserving_non_definition_maps` / `mergePreservingNonDefinitionMaps` so loading an external `.xdf` only replaces `definition`-origin entries while preserving all `Blind Scan` and `Custom` maps in `Map Explorer`.
- **`ROM Discovery Scanner` Scrollable `Auto-Scan V3` Panel:** Moved sensitivity controls, `BlindV3SummaryBar`, search filter, dimension toggles (`ALL`/`2D`/`1D`), `Import Visible Tables to Explorer`, and discovered table cards inside a single `min-h-0 flex-1 overflow-y-auto` scroll area in `ScannerDrawer.tsx` so the import button never gets clipped on compact heights; clarified `Save .xdf` / `Save .ols` export actions and documented persistent AppData rule distillation on `Learn Rules from Defs`.
- **Direct `2D Table` Opening From `Map Explorer`:** Updated `syncMapTab` in `App.tsx` so selecting a table in `Map Explorer` or importing Blind tables while viewing `ROM Memory Map` or `Full Waveform` exits immediately to `'standard'` (`2D Table`) instead of only highlighting the tab pill.
- **Windows Sub-Window Rounded Corner Transparency:** Set `.background_color(tauri::window::Color(0, 0, 0, 0))` and `.shadow(false)` on secondary webviews (`window_manager.rs`, `lib.rs`), applied transparent desktop canvas styles on initial load (`main.tsx`, `globals.css`, `useDesktopWindowFrame.ts`), removed root scale-in shrinking on standalone hosts (`kivi-anim-fade-in` in `FloatingWindow.tsx` & `StandaloneWindowHost.tsx`), and matched Windows 11 DWM `DWMWCP_ROUND` `8px` corners (`rounded-lg`).

### Documentation

- Updated [README.md](README.md), [getting-started.md](docs/guides/getting-started.md), [building-and-packaging.md](docs/guides/building-and-packaging.md), and in-app `How to Use` chapters (`howToUseData.ts`) covering source lenses (`All | Defs | Blind | Custom`), `Unload Defs`, `Learn Rules from Defs` vs `Save .xdf`, `ROM Discovery Scanner` vs `Calibration Workbench`, and direct multi-width Hex editing.

## [0.1.5] - 2026-11-30

Replaced legacy Windows setup wizards with a self-contained dark workstation installer featuring the official KT icon, dropped separate `.msi` packages, separated **Software Updates** into an independent desktop window, and upgraded the in-app changelog viewer with structured Markdown rendering ([v0.1.5 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.5)).

### Added

- **Windows Dark Workstation Setup (`crates/kivi-win-setup`):** Built a self-contained Rust + WebView2 (`tao` + `wry`) GUI installer matching the dark two-column studio wizard (`#07111D`, `#080F1A`, **KT** monogram, `ECU_MODULE // BENCH_LINK` schematic, and 4-step progress tracker) with the official `src-tauri/icons/icon.ico` embedded as both the Win32 executable resource (`tauri-winres`) and window icon.
- **Verified Payload & Dual-Scope Windows Installation:** Added `scripts/packaging/build_win_payload.py` (`KIVIPKG1` zlib + SHA-256 streaming extractor with path-traversal protection and staging rollback), supporting **Current User** (`HKCU`) and UAC-elevated **System Install** (`HKLM`), native folder picker, `uninstall.exe`, Start Menu/Desktop shortcuts, ECU file associations, `/S` + `/D=` silent automation, and `%APPDATA%\com.kivituner.app` user data & Blind V3 rulepack preservation.
- **Detached Software Updates Window (`kivi-updater`):** Added `ToolWindowKind::Updater` (`"updater"` -> `kivi-updater`) across `src-tauri/src/window_manager.rs`, `toolWindowRegistry.ts`, `windowControlsBridge.ts`, and `StandaloneWindowHost.tsx` so checking for updates opens a standalone OS window independent of the main studio frame, with automatic check-on-open and non-duplicating inline download progress from banner triggers.
- **Structured Changelog Viewer (`ReleaseNotesView` & `releaseNotesParser`):** Replaced plain `<pre>` release note dumps with an XSS-safe React Markdown block and inline token renderer formatting headings, highlight callouts, dividers, nested lists, inline code pills, bordered platform tables, and clickable `https://` release/comparison links without leaking raw `###`, `***`, `---`, `<details>`, or `<summary>` tags.

### Changed

- **Unified Windows Release Artifact (`*-setup.exe` only):** Removed legacy WiX `.msi` targets from `src-tauri/tauri.conf.json` and updated `.github/workflows/build-desktop.yml` so Windows CI builds `kiviTuner_<version>_<arch>-setup.exe` directly via `kivi-win-setup` (bundling `kivi-j2534-bridge-x86.exe` on `x64`), publishes it alongside Linux/macOS bundles and `SHA256SUMS.txt`, and auto-populates GitHub Release notes directly from `CHANGELOG.md`.
- Updated [building-and-packaging.md](docs/guides/building-and-packaging.md), [releasing.md](docs/guides/releasing.md), and [README.md](README.md) for `v0.1.5` and `kivi-win-setup`.

## [0.1.4] - 2026-11-30

Relicensed future releases to `GPL-3.0-or-later`, unlocked dynamic uncapped Blind Auto V3 discovery, expanded OEM checksum coverage to `55` engines, overhauled multi-window pop-outs & 3D free-pan navigation, unified desktop light/dark surfaces & offline `Google Sans` typography, and redesigned the branded installers and Linux GUI workstation setup ([v0.1.4 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.4)).

### Added

- Expanded native OEM checksum coverage in `crates/kivi-checksum` to **`55` registered engines** (`26 Full`, `16 Partial`, `13 Experimental`): added `yamaha_aerox_rh850`, `suzuki_denso_rh850`, `bmw_mss54` (`32 KiB`, `64 KiB`, `512 KiB`, and `1 MiB` Master/Slave CRC-16/ARC boot & cal), `ford_sid208_209` (TriCore `CRC-32/MPEG-2` descriptors + 64-bit accumulator MAC verified on Ford Ranger 2.2 & Everest 3.2 `SID209` dumps), `volvo_m44` (`128 KiB` dual-bank BE16 byte sum verified on Volvo S90 `M4.4`), `saab_trionic7` (`512 KiB` backward TLV footer `0xFB` BE32 + `0xF2` keyed XOR sum verified on `t7.s19`), plus `0x0081_0000` flash-base mapping, interior & contiguous edge-row flanking detection, and self-covering additive repair in `bosch_multipoint` covering `BMW ME7.2` `64 KiB` and `MED9` dumps.
- Added static external checksum plugin inspection (`crates/kivi-checksum/src/external_dll.rs`) classifying `DEV###.dll` PE32 files without execution (`OpenDefDll`, `PackedUpx`, `HostAuthRequired` including MSVC/MFC80 `GetTickCount`/`IsDebuggerPresent` markers, `CliExecutable`) with `50` verified `DEV###` -> native-engine equivalence links, clean-room GPL-3.0 Win32 bridge C source (`tools/winols_bridge/main.c` for unprotected open plugins without any auth bypass), safe sandboxed Tauri commands (`scan_external_checksum_plugins_cmd`, `run_external_checksum_plugin_cmd`), Calibration Workbench filterable catalog + External Plugins UI (`ChecksumsTab.tsx`), Blind Auto V3 card `unit`/`category` badges (`ScannerDrawer.tsx`), updated `ExportChecksumModal`, `HowToUse` chapters/search, and developer guides including `docs/guides/maintenance-and-enhancement.md`.
- Branded cross-platform installer assets and packaging workflows (`scripts/packaging/generate_installer_assets.py`, Windows NSIS header/sidebar/upgrade hooks, macOS DMG background & entitlements, Linux `.deb` maintainer scripts preserving user XDG directories, and redesigned two-column dark workstation GTK3/Tkinter Linux GUI installer `packaging/linux/kivituner-setup` with vector KT emblem, ECU schematic blueprint, real progress/log telemetry, disk-space validation, and adjustable top-right window controls).
- One-click **Pop Out** controls for active workspace tabs (`2D Table`, `Split 3D`, `Full 3D`, `Hex`, `Waveform`) in `WorkspaceTabBar` and `WorkspaceViewport`, plus **Pan View Mode (Free Move)**, Middle/Right/`Shift+Drag` free panning, and persistent camera pan offsets across presets and `Split 3D <-> Full 3D` toggles in `Surface3DView` & `Surface3DOverlayHud`.

- Full extended XDF XML definition specification parity across Rust (`crates/kivi-defs`, `crates/kivi-checksum`) and TypeScript (`src/lib/xdfParser.ts`, `src/lib/exportHelpers.ts`, `src/stores/useMapStore.ts`): `<XDFLOOKUPTABLE>` (`<TABLEENTRY>`/`<ROW>`), `<VALUELOOKUPREF>` (including strict `Lookup Only` `0x04` lock), `<SYNCGROUP>`/`<SYNCEDITEM>`, `<INCLUDE>`/`<INCLUDEOVERRIDE>`, `<MERGE>`, `vis_level` (`0..10`), `fine_step`/`coarse_step`, `read_only` (`base_flags 0x02`), `PLUGINMODULEID`/`FILENAME` checksum metadata, `Default Def Signature` patch verification, and bitwise patch operations (`lor`/`land`/`lxor`/`lclr`).
- Character-delimited CSV/TSV XDF importer and auto-detection (`crates/kivi-defs/src/csv_import.rs`, `src/lib/csvXdfImport.ts`) supporting canonical `ObjType` (`0` header reset, `5` Scalar, `6` Flag, `7` Table, `8` Function) and header aliases.
- Full `.adx` definition parser, XML attribute unescaping, stream framer, auto-linking helper, and script evaluator (`crates/kivi-telemetry/src/adx` and local `src/lib/workbenchBridge.ts` preview), surfaced inside Calibration Workbench `DefinitionsTab`.
- Boolean & prefix Map Explorer search engine (`src/components/editor/searchSyntax.ts`), interactive `Vis` filter (`All | <=Lv | =Lv` + `0..10`), atomic `SYNCGROUP` peer propagation with in-DOM confirmation banner across `HeatmapTable` & `ScalarFlagEditor`, `Fine`/`Coarse` step presets, Calibration Workbench `Batch Tools` (`Shift Address`, `Set Visibility`, `Set Endian`, `Set Signed`, `Set Category`, `Force RO`, `Check Circular Refs`), float round-trip check, and updated Chapters 1-4 of `How To Use` (`howToUseData.ts`).
- Bitwise `NOR` (`!|`), `NAND` (`!&`), and semicolon (`;`) argument separator parity across both Rust (`crates/kivi-defs/src/ast.rs`) and TypeScript (`src/lib/equationEval.ts`).

- Shared Ford `.phf` container parser in `crates/kivi-core/src/phf.rs` and `crates/kivi-formats/src/phf.rs` wired into `kivi-flashing` and `Smart Import` (`SmartFileKind::Phf`), removing duplicate binary record parsing.
- MIT `openremap-core` MCU instruction-set architecture detector (`crates/kivi-scanner/src/mcu_arch.rs`: `C166` DPP/MOV/JMPR, `MCS-51` DPTR/LJMP/LCALL, `MCS-96` LDB/JBS) integrated into ECU fingerprinting alongside `TriCore` scoring.
- Structured 12-Domain Multi-ECU Capability Matrix (`crates/kivi-flashing/src/ecu_capabilities.rs`, `get_ecu_capability_matrix_cmd`, `ecuCapabilitiesBridge.ts`, `EcuCapabilitiesPanel.tsx`) surfaced inside `Calibration Workbench -> ECU Tools` with explicit `BlockedHardwareUnavailable` gating for live physical flashing.
- `XdfMergeControls` UI (`<INCLUDE>` / `<MERGE>` preview & apply) inside `Calibration Workbench -> DefinitionsTab`, case-exact `AND`/`OR`/`NOT` boolean search filter wired into `BinDiffModal`, and CSV importer support for `DType::F32` (`*FloatingPt`), scalar `X*` column fallback, and `ObjType == 0` headers.
- Live `AdxDriver` (`src-tauri/src/adx_driver.rs`), extended `.adx` parser (`BYTESTRING`, `PORTDEF`, dashboard/list/histogram/monitor metadata, 32-bit `ADXCScript` `checksum(start, end, mode)`, 1-arg `text_append_num`, `text_append_hex`, `buf_save`), `SmartBatchImportOutcome.adx_links`, and browser preview support in `smartImport.ts`.

- Native **Blind Auto V3** discovery orchestrator (`crates/kivi-scanner/src/blind_v3.rs`, `src-tauri/src/commands/scanner_v3.rs`, `ScannerDrawer.tsx`, `BlindV3SummaryBar.tsx`) uniting `ecu_fingerprint`, `code_xref` priors, `blind_discover_v2`, distilled clean-room `rulepack_v3_distilled.json` classification, RPM/speed limiter & SAE DTC table scanning, TriCore RSA/TPROT advisory warnings, XDF/OLS export, and AppData custom rule training.
- English ECU sign-off matrix, modern (`2–8+ MiB`) ECU benchmarks, EcuFlash v1.44.4870 ecosystem audit, and UI-to-Backend sync verification report in `docs/guides/ecu-signoff-and-capabilities.md`.
- Enhanced OEM checksum suite (`crates/kivi-checksum`, now `43` registered engines): real Bosch `MED17`/`EDC17`/`MEVD17` `FADECAFE`/`CAFEAFFE` block verification (`CRC32`, `ADD32`, `ADD16`) and analytical `GF(2)` 32x32 matrix CRC/ADD repair (`bosch_tricore_med17_auto`), `bosch_multipoint` self-describing `[start][end][val][~val]` multi-pass verifier/repairer for ME7.x and MED9, `bmw_ms42` (`0110C6`) + `bmw_ms43` (`430069`) dual background `SUM32` checks, and `continental_m3c` (`CRC-16/MODBUS` over MC9S12X PPAGE descriptors).

### Improved

- Eliminated O(N_tables * ROM_len) rule rescans during Blind Auto V3 classification (`PreparedMapClassifier`), unlocked **dynamic uncapped** discovery (`max_tables: None` default with `is_acceptable_uncapped_candidate` adaptive pruning, `scan_generation` live cancellation, and toggleable UI cap), tuned `M68k` NMS shapes + `<= 128 KiB` 8-bit scans, bundled `@fontsource-variable/google-sans` UI typography (reserving `JetBrains Mono` for the hex byte grid), unified light-mode window header/bar surfaces across `Calibration Workbench` and secondary windows, fixed tab view-mode transition & background tab auto-focus glitches, and enabled full `16px` rounded transparent desktop window corners (`window_manager.rs`, `useDesktopWindowFrame.ts`).

### Fixed

- Fixed `crates/kivi-checksum/src/xdf_checksum.rs` (streaming `CData`/chunked text accumulation, `invalid_width` reset, and multi-pass `repair_xdf_checksums` for interdependent `<XDFCHECKSUM>` ranges), hardened per-document `checksumStatus`/`checksumNotice` isolation, stale-operation cancellation, and multi-window sync across `useMapStore`, `StatusBar.tsx`, `KiviMenuBar.tsx`, `StandaloneWindowHost.tsx`, `HeatmapRow.tsx`, and `WorkspaceViewport.tsx`.
- Fixed Blind Auto V3 `Load All` workspace synchronization in `ScannerDrawer.tsx` and `AppWorkspaceDrawers.tsx` so backend-hydrated limiters, DTC tables, and XDF checksums loaded via `load_blind_v3_into_workspace_cmd` are pulled via `bridgeGetWorkspaceMaps` and `setMaps(wsMaps, false)` without being overwritten by partial table-only state.
- Fixed three checksum verification bugs uncovered during real-binary empirical validation:
  1. `bosch_edc17.rs`: Rejected degenerate `[0..=0]` `0xDEADBEEF` zero-tuple false matches on `MG1CS003` and stopped emitting empty `MG1C`/`MD1C` marker auto-detect stubs that could block pre-flash handling.
  2. `simos_vag_dsg.rs`: Tightened `auto_detect_dq250_jamcrc` signatures (`0D9300`, `0D9927`, `DQ250`, `MQB_DSG_SBOX`) to eliminate 3-byte `0D9` ASCII false positives on `MG1CS024`, `MED9`, and `Simos 18.1`.
  3. `bosch_edc15.rs`: Fixed `tdi41_2002_calc` post-rotation carry (`var1 & 1` after `rotate_left`) and replaced the colliding `0x4FFFB + 13 == "V4.1"` check in `detect_edc15_variant` with empirical `Tdi41`/`Tdi41V2`/`Tdi41_2002` disambiguation across VAG `038906019DF`/`GC`/`NT`/`KD`/`ET` binaries.
  4. `bosch_multipoint.rs` & `external_dll.rs`: Enabled verification/repair of self-covering additive descriptor rows (`BMW ME7.2` `@0xEB16`), self-covering boot block trailer descriptors (`record + 16 == end + 1`, e.g. `@0x001FF0` on `Audi Q7 EDC16`, `Audi S5/S6/R8 MED9.1`), and `>= 2`-peer 3-row edge detection (`Audi A3 MED17.5` `@0x40078`, `MED9` `@0x11000`/`@0x1D000`), and flagged MSVC/MFC80 host-challenge `DEV###.dll` binaries accurately as `HostAuthRequired`.
  5. `ols_project.rs`: Preserved full 32-bit `(d[3], d[4])` segment addresses when unmasked spans fit `MAX_SEG_SIZE`, fixing `.ols` round-trip parsing on TriCore `0x8000_0000`-crossing (`8 MiB` `BMW G80 S58`) and Simos `0xA000_0000` images (`ols_export_roundtrip_test.rs`).

### Changed

- Changed repository license for future releases from `MIT` to `GPL-3.0-or-later` across `LICENSE`, `Cargo.toml`, `package.json`, `README.md`, and `CONTRIBUTING.md` while preserving upstream MIT / 0BSD attribution notices.

- Refactored `TelemetryManager` (`src-tauri/src/telemetry_manager.rs`) and `DatalogManager` (`src-tauri/src/datalog_manager.rs`) to drop locks before async I/O or lock acquisitions, eliminated remaining runtime `.unwrap()` panics across backend crates, added generation-tracked inflight maps in `HexdumpView.tsx`, and cleared stale `zoomSlice` buffers on zoom-out in `KiviWaveform.tsx`.
- Aligned `menuModel.ts` layout preset IDs (`standard`, `split_3d`, `split_waveform`, `full_waveform`, `full_3d`, `memory_map`), aligned ECU driver profile IDs (`obd2:auto`, `ini_serial`, `obd2_wifi`, `adx_serial`, `j2534`), wired `onCellMath(op)` operations (`add`/`subtract`/`scale`/`set`), wired global `Ctrl+Shift+C` (Commit Snapshot) & `Ctrl+Alt+Z` (Rollback Changes) shortcuts, and synced `howToUseData.ts`, `getting-started.md`, and detached `StandaloneWindowHost` XDF metadata.

- Refactored all source files strictly exceeding 1,500 lines into cohesive submodules with unchanged formulas, algorithms, race-condition sequence guards, and re-exported public APIs across `useMapStore`, `xdf`, `App.tsx`, `window_io`, `HeatmapTable`, `flash_commands`, `scan_oem_structs`, `xdfParser`, `Surface3DView`, and `adx`.

## [0.1.3] - 2026-11-28

Multi-document detachable studio tabs, resizable panels and split views, floating 3D HUD controls, horizontal scroll strips, and table/hex editing polish ([v0.1.3 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.3)).

### Added

- Detachable studio tabs (`useWorkspaceTabsStore`, `DetachedWorkspaceWindow`, `WorkspaceTabContent`, `open_workspace_tab_window` in `src-tauri/src/window_manager.rs`, and `?window=tab` support in `StandaloneWindowHost`) allowing individual map, Hex, and Waveform tabs to pop out into floating workspace windows or standalone desktop OS windows with live cross-window map and ROM synchronization (`sync_workspace_maps` / `get_workspace_maps` and echo-guarded `rom-updated` events).
- Draggable panel and split resizers (`SplitResizeHandle`, `resizeModel.ts`) across `Map Explorer` (180 to 440 px, auto-collapse below 140 px), right dock (`Inspector` / `Discovery Scanner`, 220 to 480 px, auto-collapse below 160 px), `Split 3D`, `Split Wave`, and side-by-side `Workspace Split` with double-click reset.
- Reusable `HorizontalScrollStrip` (`useHorizontalStripScroll`) with wheel scrolling, compact slim scrollbar (`.kivi-tab-scrollbar`), and clean borderless, backgroundless prev/next chevron steppers wired across `WorkspaceTabBar`, `WorkspaceViewport`, `HeatmapToolbar`, `HeatmapAnalysisBar`, `HowToUseModal`, `EngineeringToolkit`, `CalibrationWorkbenchModal`, `CataloguePanel`, `FlashPanel`, `FlashDiagnosticsSection`, and `StatusBar`.
- Overhauled `Surface3DView` with map-style click-to-expand floating overlays (`ViewportOverlayControls`): compact single-line top-left cell readout pill, top-right Camera menu (`Iso`, `Top`, `Front`, `Side`, `Reset`) and Layers popover (`Mesh`, `Solid`, `Wire`, `Cage`, `Ghost`, `Color Scale`, `Palette`, `Z-Scale`), bottom-right vertical zoom/reset capsule, and bottom-left compact horizontal color scale pill while preserving centered geometry and clear Z-axis elevation ticks across zoom levels and detached split windows.
- Unified right dock state resolver (`rightDockModel.ts`) eliminating alternating toggle glitches and overlap frames when switching between `Inspector` and `ROM Discovery Scanner`.
- Wired live inline hex byte editing (`onPatchByte`) into `HexdumpView` alongside synchronized multi-window updates.
- Updated user and architecture documentation (`README.md`, `DESIGN.md`, `docs/guides/getting-started.md`, and `howToUseData.ts`).

### Fixed

- Fixed desktop menubar and floating window dragging lockups (`data-tauri-drag-region="deep"`, `"core:window:allow-internal-toggle-maximize"` capability, and 4-direction pointer-capture dragging on `FloatingWindow`).
- Fixed 2D table column width expansion during inline cell editing (`HeatmapRow.tsx`) and inline hex byte editing (`HexdumpView.tsx`) by keeping the formatted cell span in flow and mounting `<input size={1}>` as an `absolute inset-0` overlay.
- Fixed `Map Explorer` and right dock auto-collapse visual jump where drawers briefly snapped back to default width during slide-out exit animations.
- Fixed `WorkspaceViewport` secondary split pane rendering the primary selected map instead of its independent split map (`useMapMatrix`, `resolveEffectiveMapAxes`).

## [0.1.2] - 2026-11-28

UI refinement, macOS menu bar integration, responsive layout parity, and WebView memory optimization release ([v0.1.2 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.2)).

### Added

- Native global macOS top menu bar (`src-tauri/src/native_menu.rs` and `src/lib/nativeMenuBridge.ts`) placing `File`, `Edit`, `XDF`, `View`, `Reverse`, `ECU`, and `Help` in the system bar next to the Apple icon with verified 1-to-1 action parity and race-free listener cleanup, while keeping status pills and window controls inside the app titlebar without menu duplication.
- Horizontal scrollbar, wheel scrolling, and overflow arrow controls in `WorkspaceTabBar` alongside fixed `h-8` ROM strip and `h-10` editor tab bar heights so opening `Full Waveform` in empty mode causes zero vertical layout jump.
- Exclusive single-active navigation state resolver (`activityRailModel.ts`) with accent indicator bar, docked panel indicator dot, and smooth GPU transitions across `ActivityRail`, `MobileBottomNav`, and interactive workspace buttons.
- Borderless outer-rounded window chrome across all main, floating, and standalone tool windows (`FloatingWindow`, `KiviMenuBar`, `WindowTrafficLights`, `CommandPalette`, and Windows `DWMWA_WINDOW_CORNER_PREFERENCE` / border-none styling) with pure soft elevation shadows and sharp `rounded-none` docked/overlay workspace drawers (`Map Explorer`, `ROM Discovery Scanner`, `Inspector`).
- Unified `36px` (`h-9`) borderless workspace headers across `Map Explorer`, `Inspector`, `ROM Discovery Scanner`, `Split` pane, and the center view-mode bar plus fixed `32px` (`h-8`) menubar height so small viewport resizes never inflate bar heights or wrap buttons awkwardly.
- Consistent non-wrapping analysis bar controls in `2D Table` and `Split 3D`, fixed minimum widths on loading buttons across tool dialogs to prevent width jitter, softened borders on `HexdumpView`, `KiviWaveform`, `Surface3DView`, `ScalarFlagEditor`, and reduced WebView2 RAM overhead with lazy-loaded heavy tool panels.

### Fixed

- Fixed stuck active background highlights on `ActivityRail` buttons when moving between `Search`, `Hex Viewer`, `Waveform`, and modal tools, and made `Discovery Scanner` and `Inspector` mutually exclusive on the right side.
- Fixed responsive drawer clipping where `Map Explorer` and its filter input were covered by the menubar or blocked clicks on `ActivityRail`, and auto-refitted floating windows cleanly inside narrowed viewports.
- Fixed submenu hover gap and nested `role="menuitem"` ARIA collisions in `KiviMenuBar`, plus GPU-composited open/close/minimize transitions (`useAnimatedPresence`).

## [0.1.1] - 2026-11-28

Maintenance and usability release ([v0.1.1 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.1)) covering multi-transport diagnostics, structural `blind_v2` discovery upgrades, desktop windowing stability, 3D surface overhaul, and built-in app updates.

### Added

- Built-in desktop update checker and installer (`src-tauri/src/updater.rs`, `UpdateModal`, `Help -> Check for Updates...`) verifying downloaded packages against `SHA256SUMS.txt` and supporting one-click restart, plus optional Tauri updater signature bundles.
- Expanded `blind_v2` structural discovery (`crates/kivi-scanner`) with `u8`-header OEM 2D/1D struct scanners, signed `i16`/`i8` zero-crossing detection, Fisher-Yates Twin-ROM null-control audit benchmarks (`modern_ecu_blind_audit_test`), and enriched starter classifier rules.
- Full 5-tab OBD-II, UDS, and motorcycle diagnostic cockpit (54+ Mode `01` PIDs, Mode `02` freeze frames, Mode `06` monitors, Mode `0A` permanent DTCs, UDS `0x10`/`0x22`/`0x31`/`0x2F` active tests, Honda 4-pin / Euro 5 CAN / Yamaha / Kawasaki KDS / Suzuki SDS, and interactive Modified DLC Pinout Guide).
- Upgraded `Surface3DView` with camera-aware 3D wireframe bounding cage, adaptive non-overlapping X/Y/Z axis ticks, right-edge calibrated color-scale legend, Lambertian quad shading, drop skirts, base ROM ghost overlay, bottom Z-Scale bar, and flex-wrapping toolbar controls.
- Replaced flat Map Explorer text entries with recursive collapsible category folders (`Auto-Detected / 2D Tables`, `Auto-Detected / 1D Curves`, plus definition folders), `Expand all` / `Collapse all` actions, and clean parameter naming.
- Added a 32-entry LRU matrix extraction cache (`useMapStore`) and cross-window state synchronization (`workspaceSyncBridge`) with full 10-tool desktop pop-out support and bottom `StatusBar` restore chips for minimized in-app tool windows.

### Fixed

- Fixed Windows WebView2 freeze / Not Responding and missing titlebar dragging when opening standalone tool windows (`How to Use kiviTuner` and siblings) by dispatching `open_tool_window` asynchronously, removing DWM blur layers, eliminating broadcast self-echoes, lazy-loading tool bundles, and adding native `startDragging` coverage across the entire titlebar.
- Fixed crushed/overlapping 2D table columns inside `Split 3D` and `Split Wave` layouts by enforcing readable minimum cell widths and horizontal table scrolling.
- Fixed runaway vertical canvas height / infinite downward scrollbar growth in `Full 3D` mode by isolating `ResizeObserver` to a fixed-bounds host container.
- Fixed layout state lock preventing switching directly back from `Split 3D` or `Full 3D` to `2D Table`.

## [0.1.0] - 2026-11-27

Initial public open-source release under the MIT License ([v0.1.0 Release](https://github.com/kaivyy/kiviTuner/releases/tag/v0.1.0)).

### Added

- Desktop and browser-safe React 18 workbench (`src/`) with Carbon Dark and Lab Light themes, 2D heatmap grid, 1D curve and row-slice chart, GPU 3D surface view, 2D binary waveform, virtualized 4 KiB LRU hex inspector, and immutable stock baseline isolation (`original_memory` / `originalRomData`).
- Definition and firmware codecs (`crates/kivi-defs`, `crates/kivi-formats`, `crates/kivi-diff`) supporting `.bin`, `.rom`, Intel `.hex`, Motorola `.s19`, `.vbf`, `.xdf`, `.a2l`, DAMOS/SPZ/UMP, `.kp`, `.kivi.json`, Speeduino/MegaSquirt `.ini`, CSV export, and address-gated binary diffing.
- Structural map discovery (`crates/kivi-scanner`) including `blind_v2` 2D/1D statistical discovery, heuristic detector, 16-bit window scanner, pointer-stride snapping, masked calibration signature scripts, and stock SHA-256 index.
- Multi-OEM checksum suite (`crates/kivi-checksum`) covering Keihin, Honda, Yamaha MT, Bosch MSE6/MSE8/MG1/EDC15/EDC16/ME3/ME7/M7.9.7, Siemens BMW MS41/MS43/GS20/SMG2/EMS2000, GM Delco P01 to E92, Subaru Denso/Hitachi, VAG Haldex/Simos, Mitsubishi TCU, XDF checksum blocks, and declarative JSON checksum plugins.
- Hardware flashing, diagnostics, and telemetry stack (`crates/kivi-flashing`, `crates/kivi-j2534-bridge`, `crates/kivi-protocol`, `crates/kivi-telemetry`) supporting SAE J2534 (plus out-of-process 32-bit bridge helper on Windows 64-bit), Tactrix OpenPort 2.0 USB-CDC, ELM327/STN/OBDLink, DoIP ISO 13400-2, VAG TP 2.0, Linux SocketCAN (`CAN_RAW`), Moates Ostrich 2.0, Speeduino/MegaSquirt INI serial, OBD-II CSV datalogging/playback, Auto-Tune review modal, Bus Flight Recorder, and default live-hardware Write Lock.
- Automated 5-target GitHub Actions release pipeline (`.github/workflows/build-desktop.yml`) building Windows x64/x86 (`.exe`, `.msi`), Linux (`.deb`, `.rpm`, `.AppImage`), and macOS ARM64/x64 (`.dmg`, `.app.tar.gz`).
- Public engineering documentation (`README.md`, `DESIGN.md`, `docs/hardware/drivers-and-interfaces.md`, `docs/guides/building-and-packaging.md`, `docs/guides/hardware-bench-validation.md`, `docs/hardware/obd_serial_compatibility.md`).
