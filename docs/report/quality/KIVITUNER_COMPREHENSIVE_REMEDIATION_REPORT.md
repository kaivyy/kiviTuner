# kiviTuner — Comprehensive Remediation Report (Waves 0–6)

- **Repository:** `kiviTuner`
- **Baseline Commit (`HEAD`):** `3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31`
- **External Corpus (`READ-ONLY`):** `$ECU_MASTER_DB` (`HEAD: 84a25f59ed431d2eca295e4ec9bb798fda27328c`)
- **Audit / Remediation Completion Date:** `2026-12-04`
- **Commit Policy:** Working tree changes remain unstaged/uncommitted per the program no-auto-commit safety constraint; an advisory multi-commit staging plan is provided in Section 7.

---

## 1. Executive Summary

Across Waves 0–6, kiviTuner underwent an evidence-driven remediation spanning UI responsiveness and hover stability, Tauri IPC state synchronization, Rust domain/XDF safety and bounds checking, TS↔Rust Legacy `v1.11` & equation/checksum parity, test architecture consolidation, CI offline gate expansion, hot-path performance and memory optimization, and real-corpus regression verification.

**Final Release-Readiness Determination:** All offline CI, packaging, Playwright headless Chromium UI (across `1920x1080` through `640x480`), TypeScript unit/integration suites (`723/723`), Rust workspace CI suites (`239` suites / `2,412` passed / `0` failed), and external-corpus Profile B benchmarks (`stage3`, `stage4`, `stage5`, `stage8` Rust + Playwright E2E, `stage9` `--release`) passed with exit code `0` after the final code edit. All 9 immutable protected files match the Wave 0 SHA-256 baseline, `$ECU_MASTER_DB` has zero modifications, and `12/12` registered Seed-Key algorithms remain `verified_for_live_hardware: false`.

---

## 2. Repository Baseline, Protected Integrity & Safety Verification

### 2.1 Immutable Protected Files (SHA-256 Verified Post-Wave 6)

| File Path | Wave 0 Baseline SHA-256 | Current Verified SHA-256 | Status |
| :--- | :--- | :--- | :--- |
| `ROADMAP.md` | `2ce0b2020dfbfed763f578ab17bdc38f5a8e793181000a0c905930b0f0d470de` | `2ce0b2020dfbfed763f578ab17bdc38f5a8e793181000a0c905930b0f0d470de` | UNCHANGED |
| `Cargo.toml` | `6975c3c773fbdc4fa259a18e6784b85096c37dea9768c90610ab2e6fc6e699da` | `6975c3c773fbdc4fa259a18e6784b85096c37dea9768c90610ab2e6fc6e699da` | UNCHANGED |
| `Cargo.lock` | `55fda6d54dc38123e1436393578641fefdc531ecaadd716e99d2d1fc4548cc74` | `55fda6d54dc38123e1436393578641fefdc531ecaadd716e99d2d1fc4548cc74` | UNCHANGED |
| `package.json` | `b1e8d487c5b7222ca9d4e54fd7d4b9f5820822e7715d19de4776535559a9f7c4` | `b1e8d487c5b7222ca9d4e54fd7d4b9f5820822e7715d19de4776535559a9f7c4` | UNCHANGED |
| `package-lock.json` | `ceda408aed0390320d1f0cc8afa2f1fc9a01cf277e53098d61fd8a788111bdcf` | `ceda408aed0390320d1f0cc8afa2f1fc9a01cf277e53098d61fd8a788111bdcf` | UNCHANGED |
| `crates/kivi-scanner/src/mcu_arch.rs` | `3dc0a7c17765a177e06c6ede06645ab0765ca0b9698957747e7501eafc68a3ab` | `3dc0a7c17765a177e06c6ede06645ab0765ca0b9698957747e7501eafc68a3ab` | UNCHANGED |
| `crates/kivi-scanner/src/ecu_fingerprint.rs` | `38122963d5aa3f0790b9a7bdb6700825ae17dade10556ecd6977c468e296a174` | `38122963d5aa3f0790b9a7bdb6700825ae17dade10556ecd6977c468e296a174` | UNCHANGED |
| `crates/kivi-scanner/src/ecu_families_ext.rs` | `af76331afaa8d499969dfc80c47280c2441316eeeb29127c1c4c9e752aa26cb0` | `af76331afaa8d499969dfc80c47280c2441316eeeb29127c1c4c9e752aa26cb0` | UNCHANGED |
| `crates/kivi-scanner/src/rom_identity.rs` | `ccd166fa6ddf4f0f2fbffcb8bb783514d58d6d2c4a0847f47ce12d428af4dcd9` | `ccd166fa6ddf4f0f2fbffcb8bb783514d58d6d2c4a0847f47ce12d428af4dcd9` | UNCHANGED |

### 2.2 Corpus Read-Only & Hardware Safety Checks

- `$ECU_MASTER_DB` (`HEAD: 84a25f59ed431d2eca295e4ec9bb798fda27328c`): `git -C "$ECU_MASTER_DB" status -uno --short` returned zero modified tracked files (`corpus_files_unmodified: true` in `stage8_real_corpus_gui_e2e.py`).
- External corpus manifest validation (`ecu_corpus_tools.py validate-manifest`): `{"ok": true, "external_corpus_status": "VERIFIED_EXTERNAL_CORPUS", "entries": 17627, "batch_targets": 200, "sha256_spot_checked": 200}`.
- Missing-corpus graceful degradation check (`ECU_MASTER_DB=/nonexistent bash tests/scripts/run_corpus_profile.sh --profile B`): exited `0` with `NOT_RUN_EXTERNAL_CORPUS: External corpus directory missing at /nonexistent — Profile B external benchmarks skipped.`
- Hardware Safety Invariant (`run_corpus_profile.sh --profile A`): `Seed-Key registry safety invariant OK: 12/12 verified_for_live_hardware=false, 0 live enabled.`
- Auto-Tune Apply safety guard: hard-blocked across compatibility grades (`AutoTuneReviewModal` verified in TS suite).
- Knowledge graph synced post-final-edit: `graphify update .` completed cleanly (`16546 nodes, 41097 edges, 632 communities`).

---

## 3. Wave-by-Wave Remediation & Classification Matrix

Status tags follow program policy: `FIXED_AND_VERIFIED`, `PARTIAL`, `BLOCKED`, `DEFERRED`, `NOT_RUN_EXTERNAL_CORPUS`.

| Wave / Workstream | Scope & Key Changes | Primary Touched Components | Classification |
| :--- | :--- | :--- | :--- |
| **Wave 0** | Established immutable SHA-256 baseline, working-tree inventory, and defect reproduction log. | `docs/report/quality/WAVE_0_AUDIT_BASELINE.md` | `FIXED_AND_VERIFIED` |
| **Wave 1A** | Fixed hover layout jitter and DOM crosshair coordinate drift. | `RomMemoryMapBar.tsx`, `KiviWaveform.tsx` | `FIXED_AND_VERIFIED` |
| **Wave 1B** | Rust bounds hardening, `EvalContext` enforcement, and OOM guards on malformed/oversized inputs. | `kivi-defs`, `kivi-flashing`, `kivi-scanner`, `kivi-checksum` | `FIXED_AND_VERIFIED` |
| **Wave 1C** | Frontend↔Backend workspace state synchronization, document isolation, and savepoints parity. | `src-tauri/src/commands/window_io/*`, `crates/kivi-project/src/savepoints.rs`, `useMapStore.ts`, `phase1c_tauri_parity_test.rs` | `FIXED_AND_VERIFIED` |
| **Wave 2** | Consolidated all TS test suites into `src/__tests__/` (`98` suites, `0` outside), extracted shared `tauriTestHelpers.ts` & `reactDomHarness.ts`, verified `0` test artifacts in `dist/`, and wired synthetic offline suites into CI. | `src/__tests__/`, `src/testUtils/`, `tests/scripts/run_serial_ci_suite.sh`, `.github/workflows/ci-regression.yml` | `FIXED_AND_VERIFIED` |
| **Wave 3** | Added TS Legacy `v1.11` XDF parser (`xdfLegacyV111.ts`), `$`-hex handling, strict bit/byte checksum validation without cross-field error clobbering, 2-pass XDF checksum repair, `0..=10` `vis_level` clamping, strict `invertEquation` throwing (plus non-throwing `tryInvertEquation`), Rust `legacy_v111.rs` cell/axis caps (`MAX_TABLE_CELLS`/`MAX_AXIS_POINTS`), trailing UTF-16 byte handling, and Rust/TS fidelity tests. | `src/lib/xdf/{xdfLegacyV111.ts, xdfHelpers.ts, xdfFinalizers.ts}`, `src/lib/{xdfParser.ts, xdfChecksumPatch.ts, xdfBulkEdit.ts, equationEval.ts}`, `crates/kivi-defs/src/xdf/{legacy_v111.rs, parser.rs, attrs.rs}`, `crates/kivi-checksum/src/xdf_checksum.rs`, `xdf_phase1b_fidelity_test.rs` | `FIXED_AND_VERIFIED` |
| **Wave 4** | Replaced per-byte `BTreeMap` in `hex_ingest.rs` with contiguous coalescing `SparseMemoryBuffer` + shared `decode_hex_bytes`; deduplicated `ChipVerifier` onto `kivi_core::verify`; switched `crc32_vw_mpeg2` to LUT `crc32_mpeg2`; parallelized `classify_rom_blocks_v2` with Rayon and eliminated redundant whole-ROM scans in `blind_v3`; replaced `O(N*P)`/linear XREF scans with sorted binary-search & `RuleMcuConstraintIndex`; removed telemetry per-frame `clone()` and lock-held XDF analysis in `smart_import.rs`. | `hex_ingest.rs`, `chip_verifier.rs`, `vag_bosch.rs`, `blind_v3.rs`, `blind_v2/{mod.rs, prefilter.rs}`, `rom_memory_map.rs`, `definition_compatibility_rom_helpers.rs`, `map_confirmation*.rs`, `telemetry_manager.rs`, `smart_import.rs` | `FIXED_AND_VERIFIED` |
| **Wave 5 (+ Wave 6 Visual Catch)** | Enabled `KiviWaveform` viewport `fillHeight`, `h-dvh` root containers, accessible fixed/validated `HeatmapDialogs`, responsive hex editor cell width, filter/search wrapping (`BinDiffModal`, Workbench tabs, `FlashTransportSection`), and fixed a `640x480` Playwright-detected waveform starvation bug where embedded `RomMemoryMapBar` + subtitle starved the canvas inside `KiviWaveform`'s `overflow-hidden` container (remediated with `min-h-[96px] sm:min-h-[140px] flex-1`, `shrink-0` minimap, and `[@media(max-height:600px)]:hidden` on embedded map bar/subtitle). Extended `playwright_release_audit.py` across 6 viewports (`1920x1080`..`640x480`). | `KiviWaveform.tsx`, `WorkspaceViewport.tsx`, `WorkspaceTabContent.tsx`, `App.tsx`, `FloatingWindow.tsx`, `HeatmapDialogs.tsx`, `HexdumpView.tsx`, `BinDiffModal.tsx`, `ChecksumsTab.tsx`, `DefinitionsTab.tsx`, `EcuToolsTab.tsx`, `FlashTransportSection.tsx`, `responsiveHoverLayout.test.ts`, `playwright_release_audit.py` | `FIXED_AND_VERIFIED` |
| **Wave 6 (Code Hygiene)** | Fixed `clippy::manual-clamp` in `legacy_v111.rs:601` and `clippy::needless_borrow` (`4` sites) in `blind_v2/mod.rs`. Workspace `clippy --no-deps --workspace --lib --bins` passes across all `14` workspace packages with `0` warnings in all modified crates except `2` pre-existing `blind_v2/mod.rs` warnings and `1` Wave-1 8-arg helper in `window_io/types.rs`. | `crates/kivi-defs/src/xdf/legacy_v111.rs`, `crates/kivi-scanner/src/blind_v2/mod.rs` | `FIXED_AND_VERIFIED` |
| **Pre-existing Clippy/Fmt Debt** | Upstream `clippy` lints inside untouched/immutable `kivi-scanner` files (`ecu_fingerprint.rs`, `rom_identity.rs`, `map_classifier_signature.rs`, `pair_verify.rs`, `phase2b_closure.rs`, `rule_distiller.rs`, `blind_v2/mod.rs:254,773`), `window_io/types.rs:151`, and non-enforced repo-wide `rustfmt --check` line wrapping. Left untouched to avoid mutating protected files or unrelated code. | `crates/kivi-scanner/src/*`, `src-tauri/src/commands/window_io/types.rs` | `DEFERRED` |
| **Live Hardware ECU Unlock** | Live bus Seed-Key validation (`verified_for_live_hardware: false` for all `12/12` algorithms) intentionally blocked offline until physical bench capture hardware testing. | `crates/kivi-flashing/src/seed_key_registry.rs` | `DEFERRED` |

---

## 4. Test & Build Hygiene Inventory

- **Frontend tests (`src/__tests__/`):** `98` `.test.ts`/`.test.tsx` files (`0` stray test files under `src/` outside `src/__tests__/`).
- **Rust integration tests:** `265` top-level `*_test.rs` files + `crates/kivi-protocol/tests/obd_transport_test/main.rs` (`266` integration binaries total: `kivi-checksum` `18`, `kivi-core` `12`, `kivi-defs` `20`, `kivi-diff` `4`, `kivi-flashing` `44`, `kivi-formats` `8`, `kivi-j2534-bridge` `1`, `kivi-physics` `7`, `kivi-project` `2`, `kivi-protocol` `17` + `obd_transport_test`, `kivi-scanner` `80`, `kivi-telemetry` `0`, `kivi-win-setup` `1`, `src-tauri` `51`).
- **Production `dist/` bundle check:** `0` matching `.test.*`, `.spec.*`, `__tests__`, or `testUtil` files inside `dist/`.

---

## 5. Stage 9 `--release` Performance & Memory Comparison

All timings below compare the Wave 4 baseline (`stage9_real_corpus_performance_test --release`) with the fresh post-final-edit Profile B `--release` run:

| Metric / Workload | Baseline (Pre-Wave 4) | Final Post-Edit (`Profile B`) | Notes |
| :--- | :--- | :--- | :--- |
| `VeryLarge_4MB_Ford_SID209` (`BlindV3`) | `8.90s` | `6.95s` (`-21.9%`) | Exact table count preserved (`3820`) |
| `Extended_7.5MB_BMW_B58` (`BlindV3`) | `9.11s` | `8.03s` (`-11.9%`) | Exact table count preserved (`3631`) |
| `Extended_8MB_BMW_S63` (`BlindV3`) | `11.31s` | `10.75s` (`-5.0%`) | Exact table count preserved (`3874`) |
| `8 MiB` stage: `v2_guided` | `8.675s` | `7.404s` (`-14.7%`) | Reused `cal_ranges` + `xref_report` |
| `8 MiB` stage: `context_and_memmap` | `0.269s` | `0.244s` (`-9.3%`) | Shared stats & XREF pass |
| `8 MiB` stage: `confirm(3874 tables)` | `0.310s` | `0.285s` (`-8.1%`) | Indexed `RuleMcuConstraintIndex` + binary search |
| `8 MiB` open/close `x20` RSS (`VmRSS, VmSize` KiB) | `289,320` -> `289,320` | `(297148, 519356)` -> `(297148, 519356)` | `0 KiB` net RSS growth (`78.6ms/cycle`) |

---

## 6. Post-Final-Edit Verification Ledger

Every check below executed cleanly **after the final code edit**:

1. **`tests/scripts/run_corpus_profile.sh --profile A`** — **PASSED** (`exit 0`, `2m15s`):
   - `sample_fast.json` + `sample_deep.json` schema/integrity verified.
   - `ecu_corpus_tools.py validate-manifest --sample 50`: `entries=17627, sha256_spot_checked=50, ok=true`.
   - Seed-Key safety gate: `12/12 verified_for_live_hardware=false`.
   - `npm test`: `723/723 passed`.
   - Targeted flashing/ingest/offline Stage 3, 4, 5, 9 gates passed (`stage*` `external_corpus_*` tests properly marked `ignored` in Profile A).

2. **`tests/scripts/run_serial_ci_suite.sh`** — **PASSED** (`exit 0`, `9m45s`):
   - **Frontend (`1/6`)**: `./node_modules/.bin/tsc --noEmit` exit `0`; `npm test` `723/723 passed, 0 failed, 0 skipped` across `3` suites; `npm run build` succeeded.
   - **Check / Clippy / Bin (`2/6`)**: `cargo check --workspace --all-targets`, `cargo clippy --workspace --lib --bins`, and `cargo build --manifest-path src-tauri/Cargo.toml --bin kivituner` exit `0`.
   - **Rust Test Suites (`3/6–5/6`)**: `239` test suites run sequentially (`--test-threads=1`), **`2,412` passed, `0` failed**, `9` ignored (`external_corpus_*` gated for Profile B), `14` filtered out (`--skip real_audi_s4_`, `--skip real_corpus_`, `--skip honda_seven_rom_`, etc. outside external corpus).
   - **Manifest & Packaging & Playwright (`5/6–6/6`)**: `ecu_corpus_tools.py validate-manifest --sample 50` (`ok: true`); `packaging/linux/test_kivituner_setup.py -v` (`4/4 ok`) + `kivituner-setup --self-check` ok; `scripts/packaging/test_build_win_payload.py -v` (`1/1 ok`); `tests/e2e/playwright_release_audit.py` **all `27` assertions/counts green** (`def14_split3d_single_banner_count: 1`, all `26` booleans `true` including `wave5_waveform_hover_hud_all_viewports_ok`, `wave5_waveform_no_horiz_overflow`, `wave5_memmap_bar_hover_stable_all_viewports`, `def03_640x480_no_horiz_overflow`), `console_errors: []`, `page_errors: []`.

3. **`ECU_MASTER_DB=/nonexistent bash tests/scripts/run_corpus_profile.sh --profile B`** — **PASSED** (`exit 0`):
   - Cleanly degraded with `NOT_RUN_EXTERNAL_CORPUS`.

4. **`ECU_MASTER_DB=<path> bash tests/scripts/run_corpus_profile.sh --profile B`** — **PASSED** (`exit 0`, `15m42s`):
   - `ecu_corpus_tools.py validate-manifest`: `entries=17627, batch_targets=200, sha256_spot_checked=200, ok=true`.
   - `stage3_corpus_rom_stress_test`: `609` files (`1,869,581,006 B`), `sha_mismatches=0`, `parse_failures=[]`, `tauri_open_failures=[]` (`61.92s`).
   - `stage4_xdf_corpus_validation_test`: `3,947` XDFs (`3,605` XML + `172` Legacy `v1.11` + `2` UTF-16 + `1` empty + `165` encrypted `05 22` rejections + `2` malformed `BUEIA_V5.xdf` errors), `paired_rom_xdf_checked=2980`, `610,976/611,462` ROM-backed axes finite.
   - `stage5_blind_v3_corpus_benchmark_test`: Part A (`sample_deep` `238` ROMs, `Confirmed=121`, `Unknown=116`, `Conflict=1`, `suspected_cross_oem_leaks=[]`); Part B (`sample_fast` `43` ROMs, `33,301` tables, `24,170` accepted, `1,796` limiters, `28,964` DTC tables, `confirmed=0, probable=23240, ambiguous=1208, unknown=6060, contradicted=2793`, scorable recall `1339/1973`).
   - `stage8_real_corpus_workflow_e2e_test` (Rust): `Honda_CBR250RR_K64_N04` (`oem_csums=1, blind_tables=973, xdf_maps=61`) + `GM_P01_Silverado_12212156` (`oem_csums=1, blind_tables=497, xdf_maps=1230`) passed (`4.74s`).
   - `stage8_real_corpus_gui_e2e.py --dist-dir dist` (Playwright): all `12` booleans `true` (`corpus_files_unmodified: true`), `console_errors: []`, `page_errors: []`.
   - `stage9_real_corpus_performance_test --release`: `3/3` passed (`72.81s`), `0` RSS leak across `x20` 8 MiB open/close cycles.

5. **`cargo clippy -j 1 --no-deps --workspace --lib --bins`** — exit `0` across all `14` workspace packages (`0` warnings introduced in Waves 3–6; `10` pre-existing warnings in `kivi-scanner` and `1` pre-existing Wave-1 warning in `src-tauri/src/commands/window_io/types.rs`).

6. **Blind V2 Retention Audit Note (Architectural Verification):**
   Confirmed `blind_v2` remains intentionally integrated because `blind_v3` (`discover_blind_v3_with_db` in `crates/kivi-scanner/src/blind_v3.rs`) builds directly atop `blind_discover_v2_with_context` + `select_top_blind_v2_candidates` + `classify_rom_blocks_v2` as its core geometry discovery layer, while primary GUI drawers (`ScannerDrawer.tsx`, `calibrationWorkbenchController.ts`) already dispatch `bridgeBlindV3ScanWorkspaceStream` when a desktop workspace is active and retain `bridgeBlindAutomapV2` for raw buffer / non-workspace compatibility.

---

## 7. Advisory Multi-Commit Staging Plan (Not Executed)

Do **not** bundle all changes into one commit. When ready to commit manually, stage cleanly by logical wave:

1. **Commit 1 — Seed-Key Wave S1 & S2 Evidence, Safety Hardening & Docs**
   - Stage: `crates/kivi-flashing/src/`, `crates/kivi-flashing/tests/`, `src-tauri/tests/ecu_tools_seed_key_test.rs`, `docs/security/seed-key-audit/`.
2. **Commit 2 — ECU Master Database Corpus Infrastructure, Fixtures & Stage Reports**
   - Stage: `tests/fixtures/ecu_master_database/`, `tests/scripts/ecu_corpus_tools.py`, `tests/scripts/run_corpus_profile.sh`, `tests/e2e/stage8_real_corpus_gui_e2e.py`, `src-tauri/tests/stage3_*.rs` .. `stage9_*.rs`, `docs/security/ecu-master-database/`, `docs/report/feature-integration/`, `docs/report/release/`.
3. **Commit 3 — Wave 1 & Wave 3 Correctness: Workspace Sync, XDF Legacy v1.11, Equation & Checksum Parity**
   - Stage: `crates/kivi-project/src/savepoints.rs`, `crates/kivi-defs/`, `crates/kivi-checksum/src/xdf_checksum.rs`, `src-tauri/src/{flash_stream.rs, lib.rs, flash_commands/*, commands/definitions.rs, commands/ecu_tools.rs, commands/formats.rs, commands/project.rs, commands/rom*.rs, commands/window_io/*}`, `src-tauri/tests/{commands_core_test.rs, phase1c_tauri_parity_test.rs}`, `src/lib/`, `src/hooks/`, `src/stores/`.
4. **Commit 4 — Wave 4 Performance & Deduplication**
   - Stage: `crates/kivi-core/src/hex_ingest.rs`, `crates/kivi-flashing/src/{chip_verifier.rs, oem_checksum_crypto/vag_bosch.rs}`, `crates/kivi-scanner/src/`, `src-tauri/src/{telemetry_manager.rs, commands/smart_import.rs}`.
5. **Commit 5 — Wave 5 & Wave 6 Responsive UI, Waveform Compact Fix & Hover Polish**
   - Stage: `src/App.tsx`, `src/components/`, `tests/e2e/playwright_release_audit.py`.
6. **Commit 6 — Wave 2 & Wave 6 Test Organization, CI Workflows & Quality Reports**
   - Stage: `.github/workflows/ci-regression.yml`, `tests/scripts/run_serial_ci_suite.sh`, `tests/README.md`, `tests/*/README.md`, `src/__tests__/`, `src/testUtils/`, removed old `src/**/*.test.ts` paths, `docs/report/quality/`.
