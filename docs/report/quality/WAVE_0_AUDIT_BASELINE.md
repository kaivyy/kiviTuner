# kiviTuner — Wave 0 Comprehensive Audit Baseline & Prioritized Defect Register

- **Date:** `2026-12-04`
- **Target Repository:** `kiviTuner` (`branch: main`, `HEAD: 3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31`)
- **Audit Mode:** Strictly Read-Only Wave 0 + Headless Chromium Reproduction (`antislop` active: `during`)
- **Read-Only External Corpus:** `$ECU_MASTER_DB` (`HEAD: 84a25f59ed431d2eca295e4ec9bb798fda27328c`, `0` tracked modifications)

---

## 1. Initial Repository State & Protected SHA-256 Baseline

- **Staged Changes (`git diff --cached --stat`):** `0` files.
- **Unstaged Modified Tracked Files:** `27` files (`+1,354 / -273` lines from Wave S1 & Post-Wave S1 Stages 1–12).
- **Untracked New Paths:** `docs/report/`, `docs/security/`, `src-tauri/tests/{ecu_tools_seed_key_test,stage3,4,5,8,9}`, `src/lib/bridge/ecuToolsBridge.test.ts`, `src/components/modals/workbench/ecuToolsAndFlashSafety.test.ts`, `tests/{e2e/stage8*,fixtures/ecu_master_database/*,scripts/{ecu_corpus_tools.py,run_corpus_profile.sh}}`.
- **Protected Files Verified (`9 / 9` Unchanged):**
  - `ROADMAP.md`: `2ce0b2020dfbfed763f578ab17bdc38f5a8e793181000a0c905930b0f0d470de`
  - `Cargo.toml`: `6975c3c773fbdc4fa259a18e6784b85096c37dea9768c90610ab2e6fc6e699da`
  - `Cargo.lock`: `55fda6d54dc38123e1436393578641fefdc531ecaadd716e99d2d1fc4548cc74`
  - `package.json`: `b1e8d487c5b7222ca9d4e54fd7d4b9f5820822e7715d19de4776535559a9f7c4`
  - `package-lock.json`: `ceda408aed0390320d1f0cc8afa2f1fc9a01cf277e53098d61fd8a788111bdcf`
  - `crates/kivi-scanner/src/mcu_arch.rs`: `3dc0a7c17765a177e06c6ede06645ab0765ca0b9698957747e7501eafc68a3ab`
  - `crates/kivi-scanner/src/ecu_fingerprint.rs`: `38122963d5aa3f0790b9a7bdb6700825ae17dade10556ecd6977c468e296a174`
  - `crates/kivi-scanner/src/ecu_families_ext.rs`: `af76331afaa8d499969dfc80c47280c2441316eeeb29127c1c4c9e752aa26cb0`
  - `crates/kivi-scanner/src/rom_identity.rs`: `ccd166fa6ddf4f0f2fbffcb8bb783514d58d6d2c4a0847f47ce12d428af4dcd9`

---

## 2. Source & IPC Architecture Baseline

- **Rust Workspace:** `13` crates + `src-tauri` (`358` `.rs` files in `crates/*/src/`, `46` in `src-tauri/src/`).
- **Tauri IPC Coverage:** `302 / 302` `#[tauri::command]` registered (`0` missing/duplicate; `18` backend commands unused in non-test UI; `29 / 320` exported TS bridges unused in non-test UI).
- **Mutex Lock Ordering:** `0` AB-BA cycles (`documents -> memory -> original_memory -> maps -> xdf_definitions -> undo -> project_commits`); zero `MutexGuard` held across `.await`.
- **Frontend Modules:** `225` production `.ts`/`.tsx` files + `97` `.test.ts` + `1` test harness (`src/testUtils/reactDomHarness.ts`). **`0`** `.test.ts` imports in production code and **`0`** test artifacts in `dist/` (`50` files checked).

---

## 3. Prioritized Defect Register (Evidence-Backed)

### Critical / High — State Synchronization & Data Integrity (Wave 1)

| ID | Sev | Location & Symbol | Defect & Root Cause | Target Wave |
|---|---|---|---|---|
| **DEF-SYNC-01** | **CRIT** | `mapSessionProjectSlice.ts:268-286` (`switchRomDocument`) | Uses process-local JS `desktopDocMeta` (defaults `[]`) instead of Rust `RomDocumentEntry.maps`, then pushes `sync_workspace_maps` and wipes backend `state.maps` (affecting cross-window, smart-imported, and `.kiviproj`-imported docs). | Wave 1 |
| **DEF-SYNC-02** | **CRIT** | `mapSessionProjectSlice.ts:476-540` (`refreshRomSession`) + `mapCellEditsSlice.ts:381,639,732,990` + `FlashPanel.tsx:416,494` + `ScannerDrawer.tsx:257-266` | `refreshRomSession` clears `matrixCache` without re-extracting `activeMatrix`, skips map sync when `map_count === curState.maps.length`, and leaves `desktopDocMeta`/`romDocuments` stale on desktop cell/axis/hex/undo/redo edits. `BlindV3` load omits `xdfChecksums`; Flash dump leaves checksum/safety stale. | Wave 1 |
| **DEF-SYNC-03** | **CRIT** | `ScannerDrawer.tsx:140,251`, `scanner_v3.rs:377` (`BlindV3`), `useMapStore.ts`, `useAppWorkspaceNavigation.ts:317-370`, `StandaloneWindowHost.tsx:330-345` | React `useMapStore.romRevision` (starts at `0`) never syncs with authoritative Rust `AppState.rom_revision`; `handleLoadFullBlindProject` lacks `activeDocId`/`docOpSeq` guard; `rom-updated` broadcast lacks `sourceWindowId` causing self-echoes; fire-and-forget `setRomBaseAddress` drifts revisions. | Wave 1 |
| **DEF-SYNC-04** | **HIGH** | `rom_mutation_guard.rs:81-99, 161-196` | Unregistered `MapDef` with `rows * cols > 65_536` causes `collect_map_cell_ranges_for_overlap` to return `Vec::new()`, bypassing `read_only` & axis protection checks. | Wave 1 |
| **DEF-SYNC-05** | **HIGH** | `flash_commands/ops.rs:23-48`, `flash_stream.rs:143-191`, `flash_engine.rs:83-90, 236-241`, `hardware_kernel_session.rs:326,337`, `specialized_kernel_sessions.rs` | `dump_ecu*` lacks `MAX_BINARY_SIZE` bound before `Vec::with_capacity(length)` (`4 GiB` OOM risk) and truncates `length as u32` silently (`0x1_0000_0000 -> 0`). | Wave 1 |
| **DEF-SYNC-06** | **HIGH** | `commands/mod.rs:107`, `project.rs:538-585`, `mapSessionProjectSlice.ts:668-688` | `savepoints` & `annotations` sit globally outside `RomDocumentEntry` (restoring Doc A's savepoint can overwrite Doc B's ROM); `restoreSavepoint` fails to refresh `romSize`/`romDocuments`. | Wave 1 |
| **DEF-SYNC-07** | **HIGH** | `ecuToolsBridge.ts:118-132`, `ChecksumsTab.tsx:1012-1013` + `365,441`, `rom_session_lifecycle.rs:111-121` | `XdfChecksumResult` omits `stored_u64`/`computed_u64` (truncates 64-bit checksums to `u32`); `ChecksumsTab` sets `reverifyWorkspace = false` leaving `checksumStatus === null` after XDF/plugin repair; `fix_checksum_keihin_inner` always returns `Ok(true)`. | Wave 1 |
| **DEF-SYNC-08** | **HIGH** | `smartImport.ts:90-126`, `DefinitionsTab.tsx:730-757`, `XdfMergeControls.tsx:52-79`, `definitions.rs:493,600` | `SmartBatchImportOutcome.compatibility_report` dropped in TS; Workbench `DefinitionsTab`/`XdfMergeControls` call `parse_xdf_full_details` / `parse_delimited_xdf_cmd` bypassing Safety Gate and wiping blind maps. | Wave 1 |
| **DEF-SYNC-09** | **HIGH** | `window_io/patching.rs:38`, `coupled_resample.rs:320,521,683`, `coupledMaps.ts:110-165`, `useMapMatrix.ts:629-642`, `CalibrationScriptCard.tsx:96-115` | Cell, coupled, and axis-resample mutators pass empty `all_maps`/`that_reader` to `EvalContext` (breaking `THAT()` / linked `<VAR>`); `onPatchAxis` omits `writeOpSeqRef`; `CalibrationScriptCard` aborts refresh after Rust mutation. | Wave 1 |
| **DEF-SYNC-10** | **HIGH** | `kivi-defs/src/definition.rs:92-99, 279-289, 408`, `kp_parse.rs:169,191,724-751`, `definition_compatibility_rom_eval.rs:141-181` | 32-bit `offset as u32` truncation, `-1` overflow sentinel masking, `from_utf8_lossy` XDF corruption in `definition.rs`; unchecked `with_capacity`/inflate in `kp_parse.rs` & `definition_compatibility_rom_eval.rs`. | Wave 1 / 3 |

### Critical / High — Memory Map & UI Hover/Responsive (Stage C + Stage G, Wave 1 & Wave 5)

| ID | Sev | Location | Reproduced Symptom & Root Cause | Target Wave |
|---|---|---|---|---|
| **DEF-UI-01** | **HIGH** | `src/components/workspace/RomMemoryMapBar.tsx:127-214` | **Reproduced in Chromium (`1024x768`: `height_jump_px = +24.0 px`):** Hover text (`"0x... \| Pointer & Descriptor Tables \| H=..."`) causes flex-wrap onto line 2, shifting the bar vertically under the cursor -> hover bounce/flicker; `128–240` `shrink-0` bordered `<button>`s with `border-r border-black/15` collapse to `1.2–3.4 px` stripes ("binary dotted lines") and exceed `100%` width via `Math.max(0.25, ...)`, clipping tail (`+0.53px..` at `1920x1080`, `900x560`). | Wave 1 |
| **DEF-UI-02** | **HIGH** | `src/components/waveform/KiviWaveform.tsx:204, 387, 544, 741, 795` | Hover HUD (`min-w-[236px] whitespace-nowrap` + unbounded candidate name) overflows left edge of narrow split viewports; `handleMouseMove` calls `setHoverInfo` without rAF throttling; root & compact strip wrapper miss `min-w-0`; zoom slice calls `bridgeReadRomWindow(..., null)` instead of `activeDocId`. | Wave 1 |
| **DEF-UI-03** | **MEDIUM** | `src/components/editor/heatmap/CurveProfileChart.tsx:120-146, 247` | Dashed Stock `<path strokeDasharray="4 3">` & `<circle>` markers retain stuck `hoverIndex` (no leave clear); header mounts hover readout inside `flex-wrap` without truncation/height reservation. | Wave 1 |
| **DEF-UI-04** | **MEDIUM** | `src/components/workspace/RomMemoryMapView.tsx:609`, `Surface3DOverlayHud.tsx:94` | `text-kiviDanger` is undefined in `tailwind.config.ts` (silent unstyled XREF errors); `Surface3DOverlayHud` `max-w-[calc(100%-84px)]` overlaps top-right 4 buttons (`~140px`). | Wave 1 |
| **DEF-UI-05** | **MEDIUM** | `HeatmapDialogs.tsx:41,132`, `BinDiffModal.tsx:734,868`, `EcuToolsTab.tsx:394,618,676`, `ChecksumsTab.tsx:831,942`, `DefinitionsTab.tsx:719`, `FlashTransportSection.tsx:526,545`, `FlashDiagnosticsSection.tsx:515`, `App.tsx:508` | `HeatmapDialogs` uses `absolute` inside table instead of `fixed inset-0` portal/dialog; non-wrapping action rows & `min-w-0`-less inputs overflow narrow panels (`640x480` / `900x560`); `h-screen` instead of `h-dvh`. Also silent `.catch(() => ...)` in 6 calls (`[D4.5]`). | Wave 5 |

### Domain, Parser & Performance Gaps (Waves 2–4)

| ID | Sev | Location | Issue & Plan | Target Wave |
|---|---|---|---|---|
| **DEF-TEST-01** | **HIGH** | `.github/workflows/ci-regression.yml`, `run_serial_ci_suite.sh`, `src/**/*.test.ts`, `tests/README.md` | `176 / 266` Rust integration targets (`122` synthetic!) not run by `run_serial_ci_suite.sh` or `ci-regression.yml`; `97` `.test.ts` files scattered inside production dirs (`tests/frontend/` outside `src/` blocked by protected `package.json` -> cleanly centralize inside `src/__tests__/...` with zero `package.json` change + consolidate `reactDomHarness`/`fixtures` + eliminate `setTimeout` flakes & toy probe test + refresh `tests/README.md`). | Wave 2 |
| **DEF-XDF-01** | **HIGH** | `src/lib/xdfParser.ts`, `xdfChecksumPatch.ts`, `equationEval.ts:871`, `xdfBulkEdit.ts:60` | TS `parseXdfFull`/`parseXdfBytesFull` fails `0/26` legacy `XDF 1.11` (`silent empty` / `<tag>` errors) and omits `<DEFAULTS>`/`$HEX`; `xdfChecksumPatch` uses 1-pass vs Rust 2-pass & silent 8-bit fallback; `invertEquation` returns raw `physicalValue` on solver failure; `bulkEditMapsTs` clamps `vis_level` to `255` vs `10`. Also `xdf/types.rs` clamps underflowed addresses to `0`; `legacy_v111.rs` misses `MAX_TABLE_CELLS`; `xdf_export.rs` omits `0x01` flag on `F32`. | Wave 3 |
| **DEF-PERF-01** | **HIGH** | `telemetry.rs`, `smart_import.rs`, `hex_ingest.rs`, `blind_v2/mod.rs`, `map_confirmation_*`, `blind_v3.rs` | `telemetry.rs` / `smart_import.rs` clone 64 MiB ROMs & perform disk I/O + double compat + hashing inside `AppState` locks; `hex_ingest.rs` uses per-byte `BTreeMap<u32, u8>` (>16x RAM); `kivi-scanner` retains `O(N^2)` scans (`attach_adjacent_pool_axes_to_2d`, `assess_rom_xref_for_map`, `find_rule_mcu_constraints`, `dominant_region_overlap`, duplicate `classify_rom_blocks_v2` / `code_xref` passes). | Wave 4 |

---

## 4. Target Test Organization Plan (Stage B / Wave 2 Decision)

- **Blocker Recorded:** Protected `package.json` locks `"test": "node --test --test-concurrency=2 \"src/**/*.test.ts\""` and `tsconfig.json` includes `["src"]`, so moving tests outside `src/` to `tests/frontend/` **cannot** be performed without explicit authorization to edit `package.json`.
- **Clean Solution Within Immutable Manifest:** Move all `97` `.test.ts` files from production component/lib folders into a clean mirrored hierarchy inside **`src/__tests__/`** (`src/__tests__/{components,hooks,lib,stores}/...`), keeping shared utilities cleanly in `src/testUtils/` (`reactDomHarness.ts` + new `fixtures.ts`). This preserves 100% `npm test` discovery, `tsc` typechecking, `reactDomHarness.ts` TSX/extensionless hooks, and `0`-test-code `dist/` bundles while leaving every production folder (`src/components/`, `src/lib/`, `src/stores/`, `src/hooks/`) completely free of test clutter.
- Simultaneously wire unexecuted synthetic Rust integration targets into `run_serial_ci_suite.sh` and `.github/workflows/ci-regression.yml`, and refresh `tests/README.md` with exact on-disk counts.
