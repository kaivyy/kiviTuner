# kiviTuner — Comprehensive Gap Closure & Verification Report (`v0.1.8`)

**Repository:** `.` (baseline `main` @ `8ff4b716d4946bbec6543923b9f6941672a27f10`)  
**Product Version:** `v0.1.8` (release notes in `CHANGELOG.md` `[0.1.8] - 2026-12-05`)  
**Host Toolchain:** `rustc 1.99.1`, `cargo 1.99.1` (`x86_64-unknown-linux-gnu`), `node v26.13.1`, `npm 11.20.0`, `python3 3.13.5`  
**Consolidation Scope:** Unifies all Wave 0 planning/reconciliation baselines and Wave 1–5 implementation, technical verification, code-documentation alignment, and real-corpus benchmark evidence while leaving the 6 pre-program historical audit files untouched (`FULL_PRODUCT_CAPABILITY_AUDIT.md`, `FEATURE_INVENTORY.md`, `FEATURE_INTEGRATION_MATRIX.md`, `END_TO_END_WORKFLOW_AUDIT.md`, `PLATFORM_COMPATIBILITY_MATRIX.md`, `REMAINING_GAPS_AND_PRIORITIES.md`).

---

## 1. Executive Summary

All verified software, IPC synchronization, state persistence, safety isolation, build-parity, and documentation gaps tracked from the pre-program audit (`AUD-P2-01` through `AUD-P3-04` and code/doc items in `AUD-INFO-01`..`AUD-INFO-03`) are implemented and verified in the working tree:

- **Production Binary & Strict Lint Cleanliness:** `cargo clippy -j 1 -p kivi-protocol -p kivituner --no-deps --lib --bins -- -D warnings`, `cargo check -j 1 -p kivituner --bin kivituner`, and `cargo check -j 1 -p kivi-flashing -p kivi-protocol --no-default-features` pass with `0` warnings and `0` errors. Across the entire workspace (`cargo clippy --workspace --all-targets`), `0` warnings remain in non-protected files; only `2` pre-existing advisory lints remain inside checksum-protected baseline files (`ecu_fingerprint.rs:253` and `rom_identity.rs:181`).
- **Protected Files & External Corpus Untouched:** All `4` protected `kivi-scanner` identity files (`mcu_arch.rs`, `ecu_fingerprint.rs`, `ecu_families_ext.rs`, `rom_identity.rs`) and `ROADMAP.md` remained untouched byte-for-byte, manifests cleanly bumped to `0.1.8`, and external `$ECU_MASTER_DB` (`17,627` manifest entries) remains strictly read-only and unmodified (`sha_mismatches=0`).

---

## 2. Wave 0 Reconciliation & Cross-Wave Remediation Log (`Waves 0–5`)

| Wave | Audit IDs | Baseline Defect Reconciled & Implemented Closure | Risk / Guardrail Enforced |
|---|---|---|---|
| **Wave 0** | Baseline & Planning | Audited `HEAD` `8ff4b716`, recorded `9/9` protected SHA-256 digests, verified `306` baseline IPC handlers (`268` UI-reachable, `18` `0`-caller, `20` behind dead bridges), and baseline checks (`npm test` `731` pass, `--workspace --lib` `152` pass + `1` ignored, `11` baseline clippy warnings). | Protected-file hash lock + read-only corpus invariant (`RISK-01`). |
| **Wave 1** | `AUD-P2-01` | Removed silent OEM checksum catch fallback into Keihin 8-bit (`mapDefsAndRomSlice.ts`); separated desktop IPC/parse failure (`checksumStatus: null`, `checksumCoverage: 'unverified'`) from non-matching empty OEM detection; aligned Web Preview reporting (`ecuCapabilitiesBridge.ts`, `EcuCapabilitiesPanel.tsx`); added `checksumErrorHandling.test.ts`. | Never fabricate a passing or Keihin checksum state on failed OEM IPC (`RISK-02`). |
| **Wave 2** | `AUD-P2-04`, `AUD-P2-03`, `AUD-P2-02` | **Undo/Redo Restart Persistence (`AUD-P2-04`):** Bounded `export_bounded_snapshot` / `restore_validated` in `crates/kivi-core/src/undo_history.rs` persisted in `history.json` (`src-tauri/src/workspace_session.rs`) and `.kiviproj` with bounds/corruption fallback (`workspace_session_persistence_test` `4` pass).<br>**Blind V3 Review Lifecycle (`AUD-P2-03`):** Persistent `BlindCandidateReviewRecord` (`ManualReviewed`, `Confirm` / `Reject` keyed by immutable table geometry/hash) in `blind_v3.rs`, `commands/{scanner_v3.rs,project.rs}`, `kiviProject.ts`, `blindReviewModel.ts`, `BlindReviewActionControls.tsx`, `ScannerDrawer.tsx`, `BlindScanTab.tsx`, `EvidenceProvenanceDrawer.tsx` (`blindReviewPersist.test.ts`).<br>**Opt-In `virtual_simulator` (`AUD-P2-02`):** Registered `virtual_simulator` (`:dyno`, `:street`, `:low_battery`) in `telemetry_manager.rs`; exposed `kivi-protocol::simulator` without `test-doubles` while gating `SimFault`/`MockClock`/`MockObdTransport` strictly test-only (`RISK-03`); added `# simulated: true|false` CSV provenance (`datalogger/csv.rs`, `datalogCsv.ts`); made `SIMULATED BENCH DATA — NO PHYSICAL ECU` banner conditional (`TelemetryDevPanel.tsx`); hard-blocked Read/UDS `0x23`/Flash in Rust (`flash_commands/mod.rs`, `flash_stream.rs`) and React (`FlashPanel.tsx`); aligned `commands_core_test.rs`. | Schema `#[serde(default)]` + pre-hydration shutdown guard (`RISK-04`); non-test binaries cannot instantiate `SimFault`. |
| **Wave 3** | `AUD-P2-05`, `AUD-P2-06`, `AUD-P3-04` | **Unified Z-Histogram & IPC Pruning (`AUD-P2-05`):** Upgraded `HistogramTracer::find_axis_index` (`crates/kivi-telemetry/src/histogram.rs`) for ascending/descending/midpoint-tie parity (`4 passed`) and routed desktop Z-histogram through `compute_z_histogram` (`toolkitBridge.ts`, `telemetryHistogram.ts`, `useHeatmapTelemetryHistogram.ts`); pruned `22` legacy/superseded Tauri handlers from `src-tauri/src/lib.rs` (plus JSON wrapper `plan_differential_flash` in `commands/analysis.rs`, preserving `_inner` tests) and `7` dead bridges; wired `diag_read_live_pids_batched` (`flashController.ts`); added CI AST parity gate (`ipcAllowlist.test.ts`).<br>**Differential Sector Preview (`AUD-P2-06`):** Built read-only `DifferentialFlashPreview.tsx` + `differentialPreviewModel.ts` in `FlashReadWriteTab.tsx` and `BinDiffModal.tsx` surfacing JEDEC sectors, boot lock, and `Am29F400BT` `0x40000..0x70000` unmapped gap.<br>**Offline Utilities (`AUD-P3-04`):** Wired masked `??` hex search (`search_rom_masked_pattern` via `MaskedSignatureScanner` in `HexdumpView.tsx` / `HexdumpToolbar.tsx`), `merge_partial_read_cmd` (`HexAndBslSection.tsx`), and entity-escaped `export_ecu_xml_cmd` (`DefinitionsTab.tsx`, `exportHelpers.ts`). | Read-only flash preview with explicit safety disclosure (`RISK-06`); CI AST check prevents unallowlisted dead IPC (`RISK-08`). |
| **Wave 4** | `AUD-P3-01`, `AUD-P3-02`, `AUD-P3-03` | **Responsive Truncation (`AUD-P3-01`):** Added `min-w-0 max-w-[200px] xl:max-w-[260px] 2xl:max-w-[320px] truncate` and full `title` on `workspace-active-map-indicator` (`WorkspaceViewport.tsx:378-388`), Playwright-verified across 7 viewports (`aud_p3_01_long_name_7viewports_ok`).<br>**Panic Diagnostics (`AUD-P3-02`):** Added `src-tauri/src/crash_diagnostics.rs` (`Once` panic hook, PII path scrubbing, atomic write to `app_data_dir/crashes/`, max 20 files, `get_crash_diagnostics_summary_cmd`, `export_diagnostic_bundle_cmd`) + `try_save_workspace_session_non_blocking` + `AboutModal.tsx` UI + `toolWindowRegistry.ts` height `510 -> 585` (`def08_about_no_overflow`).<br>**Setup & Lint Hygiene (`AUD-P3-03`):** Fixed hardcoded `0.1.4` version in `packaging/linux/kivituner-setup:2548` (`{app_version}` + `test_kivituner_setup.py`) and removed all non-protected Clippy warnings workspace-wide. | Non-blocking `try_lock` in panic hook prevents mutex deadlock (`RISK-07`); `0` edits to protected baseline files. |
| **Wave 5** | `AUD-INFO-01`, `AUD-INFO-02`, `AUD-INFO-03` | Enabled `cargo test --no-run` + conditional `arch -x86_64` execution on `macos-x64` in `.github/workflows/build-desktop.yml`; reconciled `README.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `docs/guides/*`, and `src/components/modals/howToUseData.ts`; bumped manifests and docs to `v0.1.8`; consolidated reporting into 2 clean documents. | Preserved `0/17` `ExperimentalUntested`, `0/12` Seed-Key `false`, and Auto-Tune hard-block. |

---

## 3. IPC Parity, Z-Histogram & Persistence Technical Details

- **Current Audited IPC Surface (`src/__tests__/lib/ipcAllowlist.test.ts`):**
  - Registered `#[tauri::command]` entries in `src-tauri/src/lib.rs`: **`290`**
  - Commands referenced in non-test `src/` code: **`289`**
  - Intentionally safety-isolated (`INTENTIONALLY_ISOLATED_COMMANDS`): **`1`** (`ostrich_write_range_cmd` — raw SRAM range write isolated from general UI button wiring)
  - Unallowlisted orphan commands or dead `bridge*` wrappers (`TEST_PINNED_PARITY_BRIDGES` = `7` test parity bridges): **`0`**
- **Z-Histogram Single Authority:** Desktop heatmap Z-histogram computation routes through Rust `compute_z_histogram` (`HistogramTracer::find_axis_index`), handling ascending, descending, and equidistant midpoint tie-breaks deterministically, while TypeScript preserves parity fallback in Web Preview.
- **Simulated vs Physical Separation & Diagnostics:** `virtual_simulator` marks live frames `is_simulated: true` and CSV headers `# simulated: true`, removes synthetic `SimFault` from non-test builds, triggers Rust + React flash/dump blockers, and leaves crash bundles under `app_data_dir/crashes/` redacted of user/home path segments.

---

## 4. Code-to-Documentation Alignment Matrix

| Document / Copy Location | Pre-Program Drift Reconciled | Current Aligned State |
|---|---|---|
| `README.md`, `CHANGELOG.md` | Lacked Wave 1–4 features (`virtual_simulator` opt-in, `crashes/`, Undo persistence, Blind review, `compute_z_histogram`, Diff sector preview, masked search, Partial BIN merge, XML export) | Accurately documents all implemented capabilities, `[0.1.8] - 2026-12-05` release entry, and `0/12` / `0/17` HW locks |
| `CONTRIBUTING.md`, `docs/guides/maintenance-and-enhancement.md`, `docs/guides/building-and-packaging.md` | Claimed strict workspace `-- -D warnings` passed unconditionally; implied broader `.vbf`/`.phf`/`.a2l`/DAMOS round-tripping and skipped `macos-x64` testing | Separates `--no-deps -D warnings` (`kivituner`) from workspace Clippy (noting `2` protected baseline lints), clarifies `.phf`/`.a2l`/DAMOS/`.adx`/SP-Daten/`.bcb` import-only scope + simplified `.vbf` dialect, and documents `macos-x64` `--no-run` + conditional `arch -x86_64` CI |
| `docs/guides/ecu-signoff-and-capabilities.md`, `docs/guides/releasing.md` | Reported `293 / 293` IPC commands and stale `rulepack_custom_v3.json` filename | Updated to **`290`** registered commands (`289` active + `1` safety-isolated), Z-histogram Rust unification, batched PID polling, `DifferentialFlashPreview`, `kivi_custom_rules.json`, and `crashes/` |
| `docs/guides/getting-started.md`, `docs/guides/how-to-use-id/{README.md,03-panduan-fitur.md}`, `src/components/modals/howToUseData.ts` | Claimed simulator was hidden from production UI; claimed browser mode ran generic Keihin fallback; omitted Undo persistence, Confirm/Reject persistence, masked `??`, sector preview, partial merge, `.xml` export, and Diagnostic Bundle | Synchronized Chapters 5–7 (`howToUseData.ts`, preserving `"55 Engine"`, `"Quick Savepoints"`, `0` em-dashes) and Indonesian/English manuals with exact implemented UI and safety locks |
| `packaging/linux/kivituner-setup:2548` | Hardcoded `"0.1.4"` AppImage preview label | Uses `{app_version}` dynamically (`test_kivituner_setup.py` verified) |

---

## 5. End-to-End Workflow, Test & Real-Corpus Verification Evidence

*Note: Physical live-vehicle ECU flashing was NOT executed (`0/17`). Automated evidence covers Rust unit/integration/PTY/loopback tests, Vitest/Node contract tests, Playwright Chromium E2E, and read-only `$ECU_MASTER_DB` corpus suites.*

### 5.1 Core User Workflows (9 / 9 Software Workflows Verified)
1. **ROM Import, Multi-ROM Tabs & Export Guard:** `stage3_corpus_rom_stress_test` (`609` files, `1.87 GB`, `0` failures); `stage8_real_corpus_gui_e2e.py` (`reopen_exported_bin_ok`); `checksumErrorHandling.test.ts`.
2. **2D/1D/3D Editing & Restart Undo/Redo Persistence:** `workspace_session_persistence_test` (`4 passed` incl. corrupt blob fallback); `wave3_commands_test` (`3`); `wave4_commands_test` (`4`); `playwright_release_audit.py`.
3. **Blind Auto V3 & `ManualReviewed` Confirm/Reject:** `blindReviewPersist.test.ts`; `stage5_blind_v3_corpus_benchmark_test`; `blind_v3_ecu_master_test --release`.
4. **Checksum Engines (`55` OEM, XDF, JSON, CLI External):** `checksum_commands_test` (`8 passed`); `checksumErrorHandling.test.ts`.
5. **Binary Diff, Differential Sector Preview & Multi-ROM Compare:** `flash_planning_test`; `wave3ParityAndTools.test.ts`; `wave4_integration_test` (`9 passed`).
6. **Hexdump Wildcard `??` Search, Partial BIN Merge & Escaped XML Export:** `wave3_gap_closure_test` (`4 passed`).
7. **20Hz Telemetry, CSV/XDL Playback, Opt-In `virtual_simulator` & Z-Histogram:** `telemetrySafetyGate.test.ts`; `telemetry_commands_test` (`7 passed`); `commands_core_test` (`8 passed`); `datalog_commands_test` (`6 passed`); `kivi-telemetry` (`4 passed`).
8. **Flash Prep, Capability Matrix, Ostrich 2.0 & Diagnostics (Mock/Offline):** `ostrich_safety_boundary_test` (`2 passed`); `ecu_tools_seed_key_test`; `phase1d1_safety_gates_test` (`2 passed`); `flash_commands_test`; `uds_dump_commands_test`.
9. **Crash Diagnostics & Multi-Viewport Shell:** `wave4UiAndDiagnostics.test.ts`; `crash_diagnostics::tests` (`2 passed`); `test_kivituner_setup.py` (`4 passed`); `playwright_release_audit.py` (`28/28` assertions `true`).

### 5.2 Executed Suite & `--release` Corpus Metrics
- **Frontend & Static Checks:** `./node_modules/.bin/tsc --noEmit` (`0` errors), `npm test` (**`753 passed, 0 failed, 0 skipped`**), `npm run build` (`1,827` modules), `playwright_release_audit.py` (**`28/28` true**, `7` viewports `1920x1080`..`640x480` incl. 128-char long-name truncation, `console_errors: []`, `page_errors: []`), `stage8_real_corpus_gui_e2e.py` (clean, `corpus_files_unmodified: true`).
- **Workspace Rust & Packaging (`Profile C` + Remaining Targets):**
  - `run_corpus_profile.sh --profile C`: exited `0` — **`240`** Rust test blocks (**`2,428 passed, 0 failed, 9 ignored, 14 filtered out`**; ignored/filtered cases are corpus tests run in `Profile B`), Linux `test_kivituner_setup.py` (`4/4` OK), `kivituner-setup --self-check` OK, Windows `test_build_win_payload.py` (`1/1` OK).
  - Remaining targets omitted from `run_serial_ci_suite.sh`: `kivituner --lib` (`30`) + `blind_automap_commands_test` (`8`) + `real_stride_rom_test` (`5`) + `wave3_gap_closure_test` (`4`) + `xdf_bin_end_to_end_test` (`5`) = **`52 passed, 0 failed`**.
  - Post-final-edit re-verification (`tsc`, `npm test`, targeted `kivituner` `--lib` / Wave 3–4 / Ostrich / Core tests, `graphify update .`): **`0` failures**.
- **Read-Only Corpus & `--release` Benchmarks (`Profile B --require-corpus`):**
  - Manifest check: `17,627` entries, `200` SHA-256 spot-checks, `0` mismatches.
  - `Stage 3` (`stage3_corpus_rom_stress_test`): `609` files (`1,869,581,006 B`) in `62.964s`, `0` parse/open failures.
  - `Stage 4` (`stage4_xdf_corpus_validation_test`): `3,947` `.xdf` files in `90.961s` (`3,605` XML, `172` ASCII 1.11, `2` UTF-16, `165` encrypted rejected safely, `2` broken syntax XMLs), `2,980` BIN+XDF pairs graded, `610,976 / 611,462` ROM-backed axes finite.
  - `Phase 2B` (`phase2b_identity_closure_benchmark_test`): `ZC-01`..`ZC-20` **`100.00%`** (`foreign_leaks=0`, `5jcz_leaks=Some(0)`, `Auto-Tune=6/6` blocked, `Seed-Key=12/12 false`).
  - `Stage 5` (`--release`): `sample_deep` (`238` ROMs, `32.396s`, `Confirmed=121, Conflict=1, Unknown=116, suspected_cross_oem_leaks=[]`) + `sample_fast` (`43` ROMs, `102.648s`, `33,301` tables).
  - `Blind V3 Held-Out 14 Pairs` (`blind_v3_ecu_master_test --release`, `23.83s`): `1 passed; 0 failed` (`GT=1983 | V2 recall=1864/1983 (88.4%) | V3 recall=1864/1983 sem_all=703 (82.9%)`).
  - `Stage 8 Workflow` (`--release`, `4.89s`): `Honda_CBR250RR_K64_N04` (`973` blind tables) & `GM_P01_Silverado_12212156` (`497` blind tables) passed.
  - `Stage 9 Perf & Memory` (`--release`, `71.48s`): `48KB` BlindV3 `0.30s`; `2MB` `1.57s` (`3.83 MB` XDF `34.3ms` parse + `66.1ms` compat); `8MB BMW_S63` `10.10s` (`3,874` tables); `8 MiB Open/Close x20` `1.570s`, RSS `417,816 -> 417,832 KiB` (`+16 KiB`).

---

## 6. Frozen `v0.1.7` Baseline Checksums vs `v0.1.8` Release Bump

- Protected scanner & roadmap files kept unchanged across Waves 0–5:
  - `ROADMAP.md`: `2ce0b2020dfbfed763f578ab17bdc38f5a8e793181000a0c905930b0f0d470de`
  - `crates/kivi-scanner/src/mcu_arch.rs`: `3dc0a7c17765a177e06c6ede06645ab0765ca0b9698957747e7501eafc68a3ab`
  - `crates/kivi-scanner/src/ecu_fingerprint.rs`: `38122963d5aa3f0790b9a7bdb6700825ae17dade10556ecd6977c468e296a174`
  - `crates/kivi-scanner/src/ecu_families_ext.rs`: `af76331afaa8d499969dfc80c47280c2441316eeeb29127c1c4c9e752aa26cb0`
  - `crates/kivi-scanner/src/rom_identity.rs`: `ccd166fa6ddf4f0f2fbffcb8bb783514d58d6d2c4a0847f47ce12d428af4dcd9`
- Package manifests (`Cargo.toml`, `Cargo.lock`, `package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`) preserved their pre-release baseline hashes throughout Waves 0–5 and were explicitly bumped solely for the authorized **`0.1.8`** version release.
