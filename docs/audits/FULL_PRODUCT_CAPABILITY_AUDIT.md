# kiviTuner — Full Product Capability, Feature Integration & End-to-End Audit (`v0.1.7`)

- **Target Repository:** `/root/kiviTuner` (`main` @ `8ff4b716d4946bbec6543923b9f6941672a27f10`, tag `v0.1.7`)
- **Read-Only Corpus Baseline:** `/root/ecu_master_database` (`HEAD` @ `84a25f59ed431d2eca295e4ec9bb798fda27328c`, `17,627` manifest entries; `0` modified files)
- **Audit Scope:** Read-only code, IPC, domain, UI, performance, corpus, and platform audit (`0` source code, test, manifest, config, CI, or corpus modifications; only new deliverables under `docs/audits/`).
- **Evidence Scale (Section 7):** `L0` UI/doc claim | `L1` Source implementation | `L2` Application integration | `L3` Automated & E2E verified | `L4` Real hardware / independent external evidence.

---

## 1. Executive Summary

**kiviTuner (`v0.1.7`)** is a substantially developed, architecturally cohesive **offline ECU calibration workbench** backed by `14` Rust packages (`405` `src/*.rs` files / `165,074` LOC + `273` Rust integration test files), `306` Tauri IPC handlers, and `228` React/TypeScript source files + `99` Vitest suites.

Its **offline calibration core works end-to-end (`L3`)**: multi-ROM workspace management with per-ROM editor tab isolation (`v0.1.7`), Blind V3 automatic map discovery built atop Blind V2's geometry layer (`WS1`–`WS6`), strict ECU fingerprinting & MCU verification separation (`ecu_identity` vs `mcu_hypothesis` vs `HardwareMcuArch` vs physical silicon), Modern + Legacy v1.11 XDF parsing/merging/export with `SYNCGROUP`, virtualized Hex/1D/2D/3D-Canvas/Waveform editors, binary comparison with `BASEOFFSET` translation, `55` OEM/moto checksum verification & repair engines (`26 Full` / `16 Partial` / `13 Experimental`), CSV/XDL datalog playback with cell correlation, `.kiviproj` savepoints, and cross-platform CI installers (`8/8` checks green across `10` `v0.1.7` assets).

Its **live vehicle/bench hardware features remain unvalidated on real ECUs (`L0` hardware, `EXPERIMENTAL`)**: `17 / 17` targets in `hardware_matrix.rs` are explicitly classified `ExperimentalUntested`, `12 / 12` Seed-Key families remain locked `verified_for_live_hardware: false` fail-closed before live security-access TX, `AutoTune` Apply is permanently blocked (`PATH_B_MUTATION_BLOCKER_REASON` + 6-grade safety gate), native Windows/macOS installers did not run interactively in this Linux-hosted audit, and six `P2` software/integration gaps require targeted follow-up (most importantly `AUD-P2-01` OEM checksum catch fallback in `mapDefsAndRomSlice.ts:88,838` and `AUD-P2-03` Blind V3 persistent manual confirmation).

---

## 2. Actual Product Maturity

- **Overall Classification:** **`READY_FOR_OFFLINE_WORKBENCH_USE_WITH_UNVERIFIED_HARDWARE`** (unchanged from `POST_WAVE_S1_PROGRAM_FINAL_REPORT.md` posture, with `v0.1.7` regressions cleanly resolved on multi-ROM tab isolation, hydration ordering, and Windows setup dark scrollbars).
- **What is Production-Grade (`L3`):** Offline binary import/export (BIN/HEX/S19/SP-Daten/BSL), Blind V3 auto-discovery + classification + strict negative filtering, XDF v1.11–modern ecosystem + `SYNCGROUP`, calibration visualization & math editors, diff/address translation, `26 Full` OEM checksum engines + export modal gate, CSV/XDL datalog playback & Auto-Tune preview.
- **What is Explicitly Unvalidated (`L0` Hardware / Native OS):** Physical ECU flashing/reading (`J2534` incl. x86 bridge, `OpenPort 2.0`, `K-Line`, `ELM327`, `SocketCAN`, `DoIP`, `Ostrich 2.0`), live Seed-Key challenge-response (`0 / 12`), live OBD/ADX/K-Line vehicle telemetry, and native Windows `WebView2` / macOS `WKWebView` installer/updater relaunch flows.
- **Why Blind V2 Exists Alongside Blind V3:** `kivi-scanner/src/blind_v2/*.rs` (`15` submodules) is NOT duplicate dead code — it functions as Blind V3's structural geometry candidate generator (`v2_guided` phase in `blind_v3.rs`), consuming `7.433s / 9.929s` on `8 MiB BMW_S63`. Only direct standalone V2 UI bridge endpoints (`4` exports) sit unused at `0` callers because `ScannerDrawer` / `BlindScanTab` route through V3.
- **All 6 Phase 2 Workstreams Integrated inside `blind_v3.rs`:**
  1. Layout detection (`blind_v2`, `table_detector`, `table_split`, `boundary_snap`, `pointer_snap`)
  2. Axis detection (`axis_detector`, `axis_anchored`, `axis_pair`)
  3. Datatype detection (`map_classifier*` datatype inference)
  4. Semantic classification (`map_classifier_rules`, `map_classifier_strict`, `rulepack_v3_distilled.json`)
  5. ECU identification (`ecu_fingerprint`, `ecu_families_ext`, `mcu_arch`, `mcu_verification`, `rom_identity`)
  6. Confidence & confirmation (`confidence_provenance*`, `map_confirmation*`, `code_xref`, `nms_score`) — preserving crisp separation between `DetectedCandidate`, `Confirmed`, `Probable`, `Ambiguous`, `Contradicted`, and `Unknown` (`audit` confirmed `0` conflations; `stage5` historical `sample_fast` kept `confirmed=0` vs `probable=23,240` without ground-truth upgrade!).

---

## 3. Complete Feature Inventory

A complete **82-row inventory** spanning Areas **A–O** (with backend/frontend/Tauri status, test coverage, dual `L0`–`L4` evidence levels, and strict Deliverable A enums) is maintained in [FEATURE_INVENTORY.md](file:///root/kiviTuner/docs/audits/FEATURE_INVENTORY.md):

| Status Token (Deliverable A) | Count | Representative Domains |
|---|---:|---|
| `IMPLEMENTED_AND_VERIFIED` | 54 | Offline ROM I/O, Multi-ROM tabs, ECU ID, Blind V3/V2 scan, 1D/2D/3D/Hex/Waveform editors, `SYNCGROUP`, XDF/KP/OLS, Diff, Checksum UI & gate, Datalog Playback, Auto-Tune compute, `.kiviproj`, Perf |
| `IMPLEMENTED_BUT_LIMITED` | 7 | Read-only A2L (`E-05`), DAMOS (`E-06`), EcuFlash XML/ADX (`E-08`), `55` OEM checksums (`16 Partial` + `13 Experimental` + `AUD-P2-01` `G-02`), Linux/Win/macOS CI builds (`N-01`..`N-03`) |
| `PARTIALLY_IMPLEMENTED` | 6 | Restart undo collapse (`A-12`), VBF/PHF/FRF/SGO (`A-13`), Blind V3 Confirm/Reject persist (`C-05`), Hex literal-only UI search (`F-03`), `306`/`18` IPC unused commands (`M-01`), updater conditional pubkey (`N-04`) |
| `EXPERIMENTAL` | 8 | Flash Engine (`H-01`), Transport drivers (`H-02`), UDS/K-Line/RAM kernel (`H-03`), Ostrich 2.0 (`H-04`), `12` Seed-Key families & SA2 VM (`I-01`, `I-02`), Live OBD/ADX telemetry (`J-01`), UDS/Moto Diag (`J-07`) — **all `L0` hardware** |
| `IMPLEMENTED_NOT_INTEGRATED` | 2 | `DifferentialFlashPlanner` / `FlashSiliconClassifier` (`F-02`), unmounted XCP/LiveEmulator/OnboardLogger IPC (`J-09`) |
| `BACKEND_ONLY` | 3 | `SimulatorDriver` excluded from UI (`J-02`), `kivi-flashing` unmounted modules (`H-06`), `FloatMap`/`bcb`/advanced physics (`D-08`) |
| `BLOCKED` | 1 | `AutoTune` Commit to ROM (`J-06` — `PATH_B_MUTATION_BLOCKER_REASON` + 6-grade lock) |
| `NOT_IMPLEMENTED` | 1 | Unhandled Rust panic / crash report collector (`N-05` — zero `std::panic::set_hook`) |

---

## 4. Major Verified Capabilities (`L3` Automated & End-to-End Verified)

- **Multi-ROM Isolation & Sub-Tab State:** Separate `AppState` document registry synced with `tabsByDocId` and `activeDocKey` (`useWorkspaceTabsStore.ts`); switching ROMs isolates editor tabs, maps, memory layout, and undo stacks without cross-ROM contamination.
- **Blind V3 Automatic Discovery & ECU Identification:** Unified `WS1`–`WS6` scan discovers maps (`973` candidates on `Honda_CBR250RR_K64_N04`, `497` on `GM_P01_Silverado_12212156`, `3,874` on `8 MiB BMW_S63`), tracks 12 confidence dimensions, and enforces strict zero-leak family matching.
- **Calibration Editors (`1D`/`2D`/`3D`/`Hex`/`Waveform`/`Scalar`):** Virtualized `HeatmapTable`, windowed `HexdumpView`, interactive `Surface3DView` canvas vertex drag, `KiviWaveform` curve editor with hover HUD, bilinear/Gaussian math, and `SYNCGROUP` peer synchronization (`HeatmapTable` & `Surface3DView`).
- **XDF Ecosystem:** Modern + Legacy v1.11 XDF parser (`isLegacyXdfV111` in TS + `legacy_v111.rs` in Rust), UTF-16 BOM, encrypted XDF password fail-closed gate, conflict merge, axis hydration, `exact` compatibility gating, and `.xdf` export.
- **Checksums & Export Gate:** `55` OEM/moto checksum algorithms (`26 Full` / `16 Partial` / `13 Experimental`) + XDF `<CHECKSUM>` + rolling tables + pre-export modal gating (`valid`/`partial`/`invalid`/`unchecked`).
- **Datalog Playback & Hit-Map Analysis:** CSV/XDL import/export, timeline playback (speed/seek/loop), live cell crosshair correlation, Z-histogram distribution, `AutoTuneEngine` filtered AFR recommendations, and `12` Rust physics calculators.

---

## 5. Partially Implemented Capabilities

1. **Blind V3 Candidate Review Lifecycle (`AUD-P2-03`):** Provenance drawer & scanner list inspect `AutoInferred` status accurately, **but UI lacks `Confirm`/`Reject` actions persisting `EvidenceOrigin::ManualReviewed`**.
2. **Desktop Restart Undo Granularity (`AUD-P2-04`):** `workspace_session.rs` + `useWorkspacePersistence.ts` cleanly restore open ROM tabs, bytes, and blobs across restarts/updates (`session_hydrated`), **but collapse pre-restart undo/redo stacks into `"Restored session edits"` (`workspace_session.rs:734-740`)**.
3. **OEM Definition & Container Formats (`AUD-INFO-03`):** `.a2l`, `.dam`, EcuFlash `.xml` (`export_ecu_xml_cmd` unwired), `.phf`, and `.adx` are import/stream only; `.vbf` targets a simplified dialect (`L1`).
4. **OEM Checksum Fallback & Partial Coverage (`AUD-P2-01`):** `16 Partial` engines preserve external RSA signatures; `mapDefsAndRomSlice.ts:88,838` catches OEM failures and silently falls back to Keihin 8-bit sum (`bridgeVerifyChecksum`).
5. **Updater & Cross-Platform Installers (`AUD-INFO-02`):** `.AppImage` self-swap & Win `--update --wait-pid` exist in code, signed replace depends on `TAURI_UPDATER_PUBKEY` CI secret, and Windows/macOS interactive flows did not execute natively on Linux.

---

## 6. Disconnected or Unused Capabilities

Detailed end-to-end tracing across `306` Tauri handlers, `337` bridge exports, and `14` Rust crates (full list in [FEATURE_INTEGRATION_MATRIX.md](file:///root/kiviTuner/docs/audits/FEATURE_INTEGRATION_MATRIX.md)) identified:
- **`18` Zero-Caller Registered Tauri Commands (`288 / 306` active):**
  - `8` genuinely disconnected implemented features (`build_xcp_session_frames_cmd`, `inspect_live_emulator_trace_cmd`, `parse_onboard_flash_log_cmd`, `export_ecu_xml_cmd`, `gm_e92_rle_compress`, `gm_e92_rle_decompress`, `pack_sgo_container_cmd`, `pack_frf_odx_cmd`).
  - `1` deliberately safety-gated write primitive (`ostrich_write_range_cmd` at `ecu_tools.rs:734`).
  - `9` superseded/internal wrappers (`import_file_smart_cmd`, `parse_a2l_file`, `parse_damos_file`, `match_xdf_signatures_cmd`, `parse_xdf_checksums_cmd`, `plan_differential_flash`, `list_flash_modules_catalog_cmd`, `chip_catalogue_count`, `close_tool_window`).
- **`34 / 337` Zero-Caller Bridge Exports:** Including `bridgeComputeZHistogram` (UI recalculates in TS `telemetryHistogram.ts`), `bridgeDiagReadLivePidsBatched`, `bridgeUnpackFrfOdx`, `bridgeAppendBinEofCrc32`, `bridgePlanDifferentialFlash`, `bridgeImportDatalogCsv`, and legacy V2 wrappers.
- **Crate-Only Modules (`0` Callers in `src-tauri/src`):** `SimulatorDriver` (`kivi-protocol`), `DifferentialFlashPlanner` & `FlashSiliconClassifier` (`kivi-core`), `ecu_cloning`, `nissan_hitachi`, `simos_uds_protocol`, `tp20_transport`, `universal_dumper`, `honda_bike_probe`, `bench_protocol`, `RamHook`, `bcb.rs`, `merge_partial_read_into_full_bin`, `export_vbf_to_full_bin`, `FloatMap`, masked `??` `pattern_search`, and `kivi-physics` `{motorsport,multi_cylinder,stage2,supercar}`.

---

## 7. Critical & Active Defects Summary

- **`0` Open P0/P1 Blockers** for offline calibration, XDF editing, or build safety.
- **`6` P2 Defects:** `AUD-P2-01` (OEM checksum catch fallback to Keihin 8-bit), `AUD-P2-02` (`SimulatorDriver` excluded from UI), `AUD-P2-03` (Blind V3 manual Confirm/Reject persistence missing), `AUD-P2-04` (Desktop restart undo collapse), `AUD-P2-05` (`18` unused cmds / `34` orphan bridges + TS/Rust Z-histogram split), `AUD-P2-06` (Crate-only flashing/cloning & `DifferentialFlashPlanner` unmounted).
- **`4` P3 Defects:** `AUD-P3-01` (`WorkspaceViewport.tsx:379` `Active:` long-name truncation), `AUD-P3-02` (No `std::panic::set_hook` crash dump), `AUD-P3-03` (`kivituner-setup:2548` stale `0.1.4` preview log + clippy/fmt backlog), `AUD-P3-04` (Unexposed `??` wildcard / `bcb` / `FloatMap`).
- **`3` INFO Boundaries:** `AUD-INFO-01` (`0/17` physical HW targets & `0/12` Seed-Key live checks), `AUD-INFO-02` (Native Win/macOS UI runtime & signing unexecuted here + `macos-x64` CI skips `cargo test`), `AUD-INFO-03` (Read-only A2L/DAMOS/PHF/ADX & simplified VBF).

Full 10-field records are in [REMAINING_GAPS_AND_PRIORITIES.md](file:///root/kiviTuner/docs/audits/REMAINING_GAPS_AND_PRIORITIES.md).

---

## 8. Hardware and Platform Limitations

- **Zero Physical Hardware Validation (`AUD-INFO-01`):** Every target in `crates/kivi-flashing/src/hardware_matrix.rs` (`17 / 17`) carries `ExperimentalUntested`, and all `12 / 12` registered Seed-Key providers carry `verified_for_live_hardware: false` (fail-closed before physical `0x27` TX; `0` Honda Shindengen signatures in vault; `vag_sa2` has `2/2` MIT synthetic KAT vectors only). Real J2534 DLLs, Tactrix OpenPort 2.0, K-Line FTDI, ELM327, SocketCAN, DoIP, Ostrich 2.0, and live vehicle buses have never been connected to this software (`L0` hardware).
- **Platform Matrix Summary ([PLATFORM_COMPATIBILITY_MATRIX.md](file:///root/kiviTuner/docs/audits/PLATFORM_COMPATIBILITY_MATRIX.md)):** Linux Vite/Chromium UI (`6` viewports, `12/12` GUI E2E) and Linux setup checks passed locally; CI `build-desktop.yml` (`47381769897`, `47381789254`, `8/8` success) compiled all `10` `v0.1.7` assets (`.exe` x64+x86 incl. bundled 32-bit `kivi-j2534-bridge-x86.exe`, `.deb`, `.rpm`, `.AppImage`, `arm64`/`x64` `.dmg`+`.app.tar.gz`, `SHA256SUMS.txt`). Native Windows `WebView2` (`--update --wait-pid` relaunch, custom HTML scrollbar, unsigned SmartScreen) and macOS `WKWebView` / notarization remain unexecuted locally (`L0` native OS runtime; `macos-x64` CI also skips `cargo test` at `build-desktop.yml:174`).

---

## 9. Performance Findings (`stage9` `--release` on `HEAD 8ff4b71`)

Executed `ECU_MASTER_DB=/root/ecu_master_database cargo test --release -j 1 --offline -p kivituner --test stage8_real_corpus_workflow_e2e_test --test stage9_real_corpus_performance_test -- --include-ignored --nocapture --test-threads=1` (`75.73s` total execution across `4/4` passing tests):

- **Blind V3 ROM Scaling Across 9 Sizes (`stage9`):**
  - `Tiny_20B`: `0.004s` | `48 KB Scoopy`: `0.235s` (`94` V3) | `256 KB Suzuki 41G00`: `1.387s` (`501` V3) | `512 KB GM P01`: `1.098s` (`497` V3) | `1 MB VAG ME7`: `1.134s` (`528` V3) | `2 MB Suzuki 48L20`: `1.576s` (`480` V3) | `4 MB Ford SID209`: `6.373s` (`3,820` V3) | `7.5 MB BMW B58`: `8.083s` (`3,631` V3) | **`8 MB BMW S63`: `9.929s` (`3,874` V3)**.
- **8 MiB Stage Profile (`BMW_S63`):** `priors = 1.038s`, `v2_guided = 7.433s` (`~75%` hotspot), `select = 0.005s`, `context_and_memmap = 0.202s`, `classify = 0.147s`, `confirm = 0.279s`.
- **XDF Parse & Compat Speed:** `32990-48L20-EU.xdf` (`3,830,586 B`, `791` maps) parses in **`32.6ms`** + hydrates/compat-checks in **`61.5ms`** (`ExactVerifiedMatch`).
- **Memory & RSS Leak Soak:** `20x 8 MiB BMW_S63` open/close cycles complete in **`1.573s`** (`78.6ms/cycle`) with **`0 KiB` net RSS growth (`VmRSS: 288,284 KiB -> 288,284 KiB`)**.

---

## 10. Test and Corpus Results (Strictly Separated by Section 6 Dimensions)

External corpus `/root/ecu_master_database` (`17,627` manifest entries, `validate-manifest --sample 25` `ok: true` with `25` SHA-256 spot-checks on `8ff4b71`, `0` modified tracked files) is treated strictly as a **regression and compatibility corpus, NOT automatic ground truth**. Where a metric comes from the earlier baseline report rather than this session's local execution, it is explicitly marked `[Historical @ 3ed1c8d]`.

| Section 6 Dimension | Dataset Size & Sample Selection | Ground-Truth Availability | TP | FP | FN | TN | Abstentions | Unsupported Confirmations | Limitations & Execution Epoch |
|---|---|---|---:|---:|---:|---:|---:|---:|---|
| **1. File parsing correctness** | **Live `8ff4b71`:** `Honda_CBR250RR`, `GM_P01`, `9` Stage-9 ROMs + `3.83 MB` XDF (`stage8`/`9`).<br>**`[Historical @ 3ed1c8d]`:** `609` ROMs (`1.87 GB`, `stage3`), `3,947` `.xdf` (`3,605` XML + `172` v1.11 + `2` UTF-16 + `165` enc + `1` empty + `2` corrupt), `9` A2L, `7` DAMOS, `11` KP, `10` OLS, `19` EcuFlash XML (`stage4`). | Structural well-formedness & manifest SHA-256 (`0` corrupted reads accepted). | Live: `100%` loaded.<br>`[Hist]`: `609` ROMs, `3,779` XDF OK, `9/9` A2L, `7/7` DAMOS, `11/11` KP, `10/10` OLS, `14/19` XML | `0` malformed XDF/ROM silent loads (`2` corrupt `BUEIA_V5.xdf` rejected) | `0` known valid files rejected (`5` non-`<rom>` XML templates skipped) | `168` (`165` enc + `1` empty + `2` corrupt rejected cleanly) | `165` encrypted XDFs (need password) | `0` | Only `Honda`, `GM_P01`, `9` perf ROMs & `1` XDF re-executed live on `8ff4b71`; full `609`-ROM / `3,947`-XDF sweep from `[3ed1c8d]`. |
| **2. ECU identification correctness** | **Live `8ff4b71`:** `stage8` (`Honda`, `GM_P01`), `stage8_real_corpus_gui_e2e.py`.<br>**`[Historical @ 3ed1c8d]`:** `238` `sample_deep` + noise controls (`stage5`). | Manifest ECU folder labels (`sample_deep` real ROMs + synthetic null controls). | `[Hist @ stage5]`: `121` Confirmed (`Honda`/`GM` also pass live `stage8`) | **`0` OEM family false positives** | `116` Unknown (unmapped ECU variants/partial rules) | Synthetic null/noise controls `0` leaks | `116` Unknown + `1` Conflict | **`0`** | Half of `sample_deep` conservatively abstains (`Unknown`) rather than guessing. |
| **3. Map discovery correctness (Blind V3+V2)** | **Live `8ff4b71`:** `9` perf ROMs + `stage8` (`973` Honda, `497` GM, `3,874` B63/S63).<br>**`[Hist @ 3ed1c8d]`:** `43` `sample_fast` (`9` scorable pairs, `1,973` XDF maps) & `14` held-out pairs (`1,983` maps). | Reference XDF table offsets in paired corpus subsets (**unverified against factory A2L/disassembly outside pairs**). | `[Hist]`: `1,339 / 1,973` (`67.87%` `sample_fast`), `1,864 / 1,983` (`94.00%` held-out, `703` sem matches) | Unmatched blind windows not auto-confirmed (classified `Probable`/`Ambiguous` or `Unknown`) | `634` (`sample_fast`), `119` (held-out) | N/A (dense binary address space) | `6,060` `Unknown` + `2,793` `Contradicted` + `1,208` `Ambiguous` (`sample_fast` `33,301` cands) | **`0`** (`confirmed = 0 / 33,301` on `sample_fast` — strict gate blocks blind auto-promotion) | **Pair XDFs are compatibility references, not oracle factory truth;** only `stage8`/`9` ran live on `8ff4b71`. |
| **4. Definition compatibility correctness** | **Live `8ff4b71`:** `32990-48L20-EU.xdf` (`stage9`) -> `ExactVerifiedMatch`.<br>**`[Hist @ 3ed1c8d]`:** `2,980` paired ROM↔XDF (`stage4`). | Structural address bounds, ROM axis monotonicity, and size parity (NOT live ECU verification). | `6` `Exact`, `51` `StrongProbable`, `1,126` `Partial` (`[Hist]`) | `0` OOB XDFs marked `ExactVerifiedMatch` | Unmeasured across all `2,980` (`1,546` Incompatible / `20` Insufficient) | `79` OOB pairs + `1,546` incompatible cleanly flagged | `231` `Ambiguous` + `20` `Insufficient` | `0` | Many corpus folders intentionally bundle multi-revision mismatches yielding `Partial`/`Incompatible`. |
| **5. Datatype & scaling correctness** | Unit/parity suites (`ci-regression.yml`) + `stage8` (`Honda`, `GM_P01`) & `stage9` hydration (`8ff4b71`). | Known synthetic test vectors & TunerPro equation reference evaluator. | Verified across `u8`–`f32`, BE/LE, `BASEOFFSET`, RPN/infix AST | `0` observed in parity tests (`kivi-defs`) | Ambiguous unlabeled axes without XDF keep conservative `Unknown` dims | Null-axis checks fail cleanly | Unchecked `axis_valid_fraction` preserved as `null` | `0` | Standalone `FloatMap` (`AUD-P3-04`) remains unmounted from Tauri/UI. |
| **6. Checksum correctness** | **Live `8ff4b71`:** `stage8` (`Honda_CBR250RR`, `GM_P01` `1` OEM csum each).<br>**Workspace:** `55` OEM engines + XDF `<CHECKSUM>` across `18` `kivi-checksum` suites. | Factory stock ROM hashes / stored checksum words + `ChecksumCoverage` metadata. | `26 Full` engines repair & verify offline (`16 Partial` CRC-only, `13 Exp` mock/unverified HW) | `0` Partial/Exp marked `Full` in `registry.rs`, **EXCEPT `AUD-P2-01` fallback risk in TS store** | Unsupported OEM variants stay `Unverified` unless `AUD-P2-01` catch fires | Unsupported algorithms return error in Rust | `flasher_may_be_required: true` on `16 Partial` | **`0` in Rust**; `AUD-P2-01` risk in `mapDefsAndRomSlice.ts:88,838` | `16` RSA-protected ECU families still require external flasher re-signing (`L0` flasher verification). |
| **7. Binary integrity** | **Live `8ff4b71`:** `20x 8 MiB` RSS cycle (`0 KiB` leak, `stage9`), Stage 8 export/diff.<br>**Repo:** `9/9` protected SHA-256 + `validate-manifest --sample 25`. | Cryptographic SHA-256 verification before/after operations. | `100%` SHA-256 preservation across non-edited buffers & corpus (`0` edits) | `0` cross-tab corruptions (`v0.1.7` `tabsByDocId` fix) | Post-restart per-step Undo granularity lost (`AUD-P2-04`) | Out-of-bounds patches rejected | Export modal gates `invalid`/`unchecked`/`partial` | `0` | Simplified VBF dialect (`AUD-INFO-03`) & unmounted `merge_partial_read_into_full_bin`. |
| **8. Cross-family false positives** | `[Hist @ 3ed1c8d]` `phase1d2`, `phase1d3`, `phase2b`, `stage5` `238` ROMs + `8ff4b71` `stage8`. | Strict family rulepacks (`rulepack_v3_distilled.json`, `303` rules) + negative ROMs. | Verified isolation across distinct families | **`0` cross-family OEM leaks reported** | Strictly gated families conservatively stay `Unknown` | Confirmed negative rejections cleanly recorded | Unknown variants abstain | **`0`** | Full `238`-ROM sweep executed at `3ed1c8d`; only `Honda`/`GM`/`stage9` ran on `8ff4b71`. |
| **9. Cross-generation leakage** | `[Hist @ 3ed1c8d]` `phase1d1_variant_verify_test` & `phase1d2_strict_rule_matching_test`. | Variant/generation discrimination unit + corpus suites. | Verified isolation (e.g. KEIHIN/Shindengen/BMW/GM gens) | `0` cross-generation leaks observed | Generation mismatches fall back safely to lower grade / `Unknown` | Cleanly separated | `Unknown` / `PartialCompatibility` | `0` | Dependent on ongoing rulepack curation for new OEM variants. |
| **10. Unsupported confirmation** | Live `stage8`/`9` (`8ff4b71`), `stage5` `[Hist]`, `AUD-INFO-01` (`Seed-Key 0/12`, `HW 0/17`), `AutoTune` 6-grade lock. | Fail-closed invariants in `confidenceProvenanceContract.ts`, `seed_key_registry.rs`, `map_confirmation*.rs`. | All `12/12` Seed-Key locked; Auto-Tune Apply locked; Blind `confirmed=0` on unverified `sample_fast` | **`0` unverified auto-confirmations** (`AUD-P2-03` notes UI doesn't let users promote `ManualReviewed` yet) | N/A | Fail-closed confirmed on synthetic adversarial tests | High conservative abstention rate | **`0`** | Zero unsupported auto-promotions found across offline corpus or hardware gates. |

**Browser & Viewport Verification Executed on `HEAD 8ff4b71`:**
- `tests/e2e/stage8_real_corpus_gui_e2e.py --dist-dir dist`: **`12/12` `true`**, `corpus_files_unmodified: true`, `0` console/page errors.
- `audit_ui_viewports.py` across **`1920x1080`, `1440x900`, `1280x720`, `1024x768`, `900x560`, `640x480`**: `horizOverflow: false`, `vertOverflow: false`, `RomMemoryMapBar` `top_delta: 0, height_delta: 0`, `KiviWaveform` non-zero canvas + `hover_hud_visible: true` on all `6`, `0` console/page errors (`AUD-P3-01` spotted via code inspection at `WorkspaceViewport.tsx:379`).

---

## 11. Explicit Answers to Mandatory Section 9 Questions

1. **What can kiviTuner actually do today?**
   Act as a fast, deterministic, desktop & offline **ECU calibration workbench**: open/edit/compare/export BIN/HEX/S19/SP-Daten/BSL ROMs across multiple isolated tabs, identify ECUs/MCUs cleanly, run Blind V3 (+ V2 geometry) map discovery, import/merge/export Modern & Legacy v1.11 XDFs (plus `.kp`/`.ols`/`.ini` and read-only `.a2l`/`.dam`/`.xml`/`.adx`), edit in Hex/1D/2D/3D-Canvas/Waveform with `SYNCGROUP`, verify/repair `55` OEM/XDF checksum engines with export gating, replay CSV/XDL logs for cell hit-maps & filtered Auto-Tune AFR preview, run 12 physics calculators, and save `.kiviproj` savepoints.
2. **Which features work end-to-end?**
   Journeys 1 (`Basic ROM editing`) and 3 (`XDF + SYNCGROUP`) plus offline Checksums (with `AUD-P2-01` caveat), Datalog CSV/XDL Playback -> Hit-Map -> Auto-Tune preview, Two-ROM Binary Diff, Project `.kiviproj` savepoints, `12` Engineering Physics tabs, and Linux CI/Web responsive UX (`6` viewports).
3. **Which features exist but are not integrated?**
   `SimulatorDriver` (`AUD-P2-02` excluded from `TelemetryManager`), Blind V3 persistent `ManualReviewed` Confirm/Reject (`AUD-P2-03`), `18` registered Tauri commands (`8` genuine features like XCP frames, `inspect_live_emulator_trace_cmd`, `parse_onboard_flash_log_cmd`, `export_ecu_xml_cmd`, `gm_e92_rle_*`, `pack_sgo_container_cmd`, `pack_frf_odx_cmd`, plus `1` safety-gated `ostrich_write_range_cmd` and `9` legacy helpers), `34/337` orphan TS bridges (`bridgeComputeZHistogram`, `bridgeDiagReadLivePidsBatched`, `bridgeUnpackFrfOdx`, etc.), `DifferentialFlashPlanner`/`FlashSiliconClassifier`, and `7+` crate-only `kivi-flashing` protocol modules (`ecu_cloning`, `nissan_hitachi`, `simos_uds_protocol`, `tp20_transport`, `universal_dumper`, `honda_bike_probe`, `bench_protocol`).
4. **Which features are only simulator-tested?**
   All `17` flashing profiles (`UDS`, `Honda K-Line`, `RAM Kernel`, `J2534` + x86 bridge, `OpenPort 2.0`, `K-Line FTDI`, `ELM327`, `SocketCAN`, `DoIP`), `Ostrich 2.0`, all `12` Seed-Key algorithms (`vag_sa2` has 2 MIT KAT vectors), live OBD/ADX/INI vehicle telemetry drivers, UDS/Moto diagnostics (`FlashDiag`), and `SimulatorDriver` itself.
5. **Which features have no meaningful tests?**
   Live physical hardware execution (`0` tests possible without physical rigs), interactive native Windows `WebView2` / `--update --wait-pid` upgrade relaunch / unsigned SmartScreen & macOS `WKWebView` / signing runtime (`L0` on this Linux host), `macos-x64` CI `cargo test` (explicitly skipped at `build-desktop.yml:174`), crash dump persistence (`NOT_IMPLEMENTED`), and GUI-level Playwright coverage specifically asserting `MapProperties` XDF re-export or `AUD-P2-01` OEM catch rejection.
6. **Which features produce potentially incorrect results?**
   - **`mapDefsAndRomSlice.ts:88,838` (`AUD-P2-01`)** can silently fall back from a failed/throwing OEM checksum call into generic Keihin 8-bit checksum (`bridgeVerifyChecksum`), risking misleading status prior to `.bin` export.
   - **`13 Experimental` OEM checksum engines** remain unconfirmed on physical hardware and **`16 Partial`** engines leave vendor RSA bootloader signatures untouched (`flasher_may_be_required: true`).
   - **Auto-discovered Blind V3 candidates** are unconfirmed heuristics (`Probable`/`Ambiguous`, not oracle ground truth) and **must not** be flashed blindly.
7. **Which workflows are reliable enough for daily offline use?**
   ROM opening/multi-tab switching (`v0.1.7`), ECU ID, Blind V3 scanning + 3D/2D/1D/Hex calibration editing, XDF v1.11–modern parsing/merging/`SYNCGROUP`/export, Binary Diff comparing offsets, verified `26 Full` OEM & XDF checksum workflows (using `ChecksumsTab` directly to bypass `AUD-P2-01` fallback risk), CSV/XDL datalog playback + Hit-Map analysis, and `.kiviproj` savepoints.
8. **What is still unverified on physical ECU hardware?**
   **100% of live hardware & vehicle features (`AUD-INFO-01`):** `0/17` ECU flashing targets, `0/12` Seed-Key challenge-response unlocks (`0` Honda Shindengen signatures in vault), `J2534` (32-bit bridge & DLLs), `Tactrix OpenPort 2.0`, `K-Line`, `ELM327`, `SocketCAN`, `DoIP`, `RAM` kernel upload/dump/flash execution, `Ostrich 2.0` live SRAM emulation, and real car/dyno OBD/ADX telemetry capture.
9. **What should be developed next?**
   (See Section 12 & `REMAINING_GAPS_AND_PRIORITIES.md`): (1) Fix `AUD-P2-01` silent OEM checksum catch fallback immediately (`0.5` day); (2) Add Blind V3 human Confirm/Reject persistence (`AUD-P2-03`) & desktop step-by-step Undo/Redo serialization across restart (`AUD-P2-04`); (3) Mount opt-in `[SIMULATED]` `SimulatorDriver` (`AUD-P2-02`) and clean up the `18` unused cmds / `34` orphan bridges (`AUD-P2-05`); (4) Add `std::panic::set_hook` crash logs (`AUD-P3-02`) + tiny polish (`AUD-P3-01`, `AUD-P3-03`); (5) Execute external native Windows/macOS QA (`AUD-INFO-02`) + supervised physical ECU bench & Seed-Key captures (`AUD-INFO-01`).
10. **Which areas should no longer receive development effort because they are already sufficiently mature?**
    Do **not** rewrite core ROM ingestion/multi-tab isolation, Blind V3 + V2 core discovery pipeline & strict classification contracts, Modern/Legacy v1.11 XDF parser/hydrator/exporter, 1D/2D/3D/Hex/Waveform calibration editors & math primitives, or the conservative fail-closed safety gates (`AutoTune` 6-grade lock, Ostrich `'V'` isolation, Seed-Key `verified_for_live_hardware: false`).

---

## 12. Recommended Roadmap & Release Readiness Assessment

### Recommended Roadmap Summary
Detailed 8-field milestones across all 6 required buckets reside in [REMAINING_GAPS_AND_PRIORITIES.md](file:///root/kiviTuner/docs/audits/REMAINING_GAPS_AND_PRIORITIES.md#L48):
- **Next Patch (`v0.1.8` Priority):** `AUD-P2-01` (OEM checksum catch fix), `AUD-P3-01`/`03` UI & script hygiene, `AUD-P3-02` panic crash log, `AUD-P2-02` UI Virtual Simulator toggle (`[SIMULATED]`).
- **Next Feature / Stabilization Cycle:** `AUD-P2-03` (Blind V3 `ManualReviewed` persistence), `AUD-P2-04` (restart undo/redo stack persistence), `AUD-P2-05` (dead IPC/bridge cleanup & Z-histogram single authority), `AUD-P3-04` (wildcard search & `DifferentialFlashPlanner` read-only diff preview).
- **External Hardware & Release QA Gate:** Native Windows `WebView2` / `--update --wait-pid` / Authenticode + macOS `WKWebView` / notarization + `macos-x64` `cargo test` (`AUD-INFO-02`), and target-by-target physical bench captures (`AUD-INFO-01`) before removing `ExperimentalUntested` from any ECU family.

### Final Release Readiness Verdict
- **Offline Calibration Workbench Release (`v0.1.7`):** **APPROVED FOR OFFLINE WORKBENCH USE** (backed by `8/8` CI green builds, `4/4` Stage 8/9 `--release` benchmarks on `8ff4b71`, `0 KiB` memory leak soak, `12/12` Playwright GUI checks, `0` viewport overflows across 6 sizes, and fail-closed safety guards).
- **Live Flashing / Physical ECU Programming Release:** **BLOCKED UNTIL PHYSICAL HARDWARE BENCH VERIFICATION (`L4`)** (`0/17` targets and `0/12` Seed-Key families verified physically).

---

## Conclusion

**kiviTuner (`v0.1.7`)** already possesses the full engineering foundation of a serious multi-platform ECU tuning suite — not a prototype. Across offline ROM manipulation, Blind V3 + V2 automatic map discovery, XDF v1.11–modern ecosystems, multi-view calibration editors, differential comparison, and `55` checksum algorithms, the implementation is genuinely deep, integrated (`288/306` Tauri commands wired, `0` IPC signature breaks, `0` `: any`), and empirically verified (`L3`). **What remains to be done** is NOT rebuilding any core engine — it is closing six concrete software integration/reliability gaps (`AUD-P2-01`..`06`, led by removing the silent Keihin checksum catch fallback at `mapDefsAndRomSlice.ts:88,838` and persisting Blind V3 Confirm/Reject & restart undo stacks), pruning orphan IPC wrappers, adding crash logging, and completing **external native OS runtime QA (`AUD-INFO-02`) plus supervised physical ECU bench & Seed-Key captures (`AUD-INFO-01`)**.

---

## Audit Integrity Verification & Supporting Deliverables

### Protected File SHA-256 Verification (Disk == `HEAD`, `ROADMAP.md` Gitignored)
All 9 protected files below remained byte-for-byte unchanged before and after this audit:
- `ROADMAP.md`: `2ce0b2020dfbfed763f578ab17bdc38f5a8e793181000a0c905930b0f0d470de`
- `Cargo.toml`: `e14968f8effac470ddd5cb7c9e0c23aac63073ba1d6bf872032d9dcc367306e6`
- `Cargo.lock`: `3c084764fb83283511dae3de56883a5af7da19bee82aa990ba99ea57f6d873a0`
- `package.json`: `2848e633b0c8a22b3f0ff9561e5e3f02b1cddba2857f28f254cb07a0897ce7c0`
- `package-lock.json`: `48d419db67ffa32ed4251d4e5c9e8b39c91e56b458481ca39d9afcbe11fb4c92`
- `crates/kivi-scanner/src/mcu_arch.rs`: `3dc0a7c17765a177e06c6ede06645ab0765ca0b9698957747e7501eafc68a3ab`
- `crates/kivi-scanner/src/ecu_fingerprint.rs`: `38122963d5aa3f0790b9a7bdb6700825ae17dade10556ecd6977c468e296a174`
- `crates/kivi-scanner/src/ecu_families_ext.rs`: `af76331afaa8d499969dfc80c47280c2441316eeeb29127c1c4c9e752aa26cb0`
- `crates/kivi-scanner/src/rom_identity.rs`: `ccd166fa6ddf4f0f2fbffcb8bb783514d58d6d2c4a0847f47ce12d428af4dcd9`

### Audit Artifact Suite (`docs/audits/`)
1. [FULL_PRODUCT_CAPABILITY_AUDIT.md](file:///root/kiviTuner/docs/audits/FULL_PRODUCT_CAPABILITY_AUDIT.md) — Executive report, Section 6 evaluation separation, Section 9 10 questions, and release readiness assessment.
2. [FEATURE_INVENTORY.md](file:///root/kiviTuner/docs/audits/FEATURE_INVENTORY.md) — 82-row capability inventory across Areas A–O + Section 4H protocol/device 6-stage matrix.
3. [FEATURE_INTEGRATION_MATRIX.md](file:///root/kiviTuner/docs/audits/FEATURE_INTEGRATION_MATRIX.md) — UI -> Store -> Bridge -> Tauri IPC -> Rust -> Storage -> Refresh wiring, `306` commands, `337` bridges, lock hygiene.
4. [END_TO_END_WORKFLOW_AUDIT.md](file:///root/kiviTuner/docs/audits/END_TO_END_WORKFLOW_AUDIT.md) — Section 5 Journeys 1–10 trace, test evidence, failure points, and missing coverage.
5. [PLATFORM_COMPATIBILITY_MATRIX.md](file:///root/kiviTuner/docs/audits/PLATFORM_COMPATIBILITY_MATRIX.md) — Linux, Windows x64/x86, macOS `arm64`/`x64`, Browser Preview, `v0.1.7` 10 assets, updater, signing, and crash gaps.
6. [REMAINING_GAPS_AND_PRIORITIES.md](file:///root/kiviTuner/docs/audits/REMAINING_GAPS_AND_PRIORITIES.md) — Historical verification, 10-field Defect Register (Deliverable D), Area A–O Maturity Scorecard (Deliverable E), and 6-bucket Next Roadmap (Deliverable F).
