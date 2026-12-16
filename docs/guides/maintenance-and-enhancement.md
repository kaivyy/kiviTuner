# Maintenance, ROM Extraction, Blind V3 Testing & Enhancement Guide

This engineering manual documents how to extract firmware images and calibration definitions in **kiviTuner**, how **Blind Auto V3** and its benchmark suites operate, and exactly where to implement future enhancements across the Rust crates, Tauri runtime, React UI, and desktop installers.

---

## 1. Repository Architecture Overview

kiviTuner is organized into four clean layers with single-owner ROM session guarantees:

| Layer | Location | Core Responsibilities |
|---|---|---|
| **Frontend Workbench** | `src/` | React 18 + TypeScript + Zustand UI, Tailwind CSS (`Google Sans Variable` UI typography, `JetBrains Mono` strictly for the hex byte grid), virtualized 2D/1D/3D/Waveform/Hex editors, `Calibration Workbench`, `Discovery Scanner`, detachable tabs, and multi-window sync. |
| **Desktop Runtime & IPC** | `src-tauri/src/` | Tauri 2 host, multi-document `AppState` (`memory` + immutable `original_memory`), `scan_generation` / `romRevision` race guards, `window_manager.rs` (frameless transparent rounded windows), `native_menu.rs`, `updater.rs`, and Tauri IPC command wrappers. |
| **Calibration & Protocol Crates** | `crates/*` (12 crates) | Pure Rust engines: `kivi-core`, `kivi-defs`, `kivi-checksum`, `kivi-scanner`, `kivi-diff`, `kivi-formats`, `kivi-project`, `kivi-physics`, `kivi-telemetry`, `kivi-flashing`, `kivi-protocol`, and `kivi-j2534-bridge`. |
| **Packaging & CI** | `packaging/`, `scripts/packaging/`, `.github/workflows/` | Windows NSIS graphics & upgrade hooks (`src-tauri/windows/`), macOS DMG/entitlements (`src-tauri/macos/`), Linux `.desktop` / MIME / `.deb` maintainer scripts, `kivituner-setup` GTK3 wizard, and 5-target release pipeline (`build-desktop.yml`). |

---

## 2. How to Ingest & Extract ECU ROMs and Definitions

All firmware ingestion and static analysis paths in kiviTuner operate **strictly offline** on read-only byte buffers without executing untrusted target binaries or vendor DLLs (`src-tauri/src/commands/external_dll.rs`, `crates/kivi-checksum/src/external_dll.rs`).

### 2.1 Extracting Firmware Containers & Hex Images (`crates/kivi-formats/` & `crates/kivi-scanner/`)

| Input Format | Parser / Extractor Module | What It Extracts |
|---|---|---|
| Raw binary dumps (`.bin`, `.rom`, `.ori`, `.mpc`, `.e2p`) | `crates/kivi-core/src/` & `src-tauri/src/commands/window_io/` | Loads flat flash images with configurable virtual flash base offset (`set_rom_base_address`), immutable `original_memory` stock baseline, bounded partial-read BIN merging (`merge_partial_read_cmd`), and masked wildcard pattern search (`search_rom_masked_pattern`). |
| Intel HEX (`.hex`) & Motorola S-Record (`.s19`, `.srec`, `.mot`) | `crates/kivi-formats/src/` & `src-tauri/src/commands/formats.rs` | Parses non-contiguous address records, reconstructs sparse flash layout & base address (disclosing `0xFF` gaps and `>64 MiB` cluster truncation limits), and supports lossless export (`export_intel_hex_cmd`, `export_srec_cmd`). |
| Ford / Mazda / Volvo / JLR `.vbf` & `.phf` | `crates/kivi-formats/src/{vbf.rs,phf.rs}` | Extracts VBF payloads/headers (with sparse gap / 32 MiB cap disclosures in `smart_import.rs`) and re-packs kiviTuner's simplified ASCII-header + CRC16-CCITT `.vbf` dialect (`AUD-INFO-03`: OEM extended key descriptors are outside this subset). `.phf` is **import/convert-only** (`convert_phf_to_bin`; no `.phf` export). |
| VAG `.sgo`, `.frf`, `.odx` & Honda `.rwd` | `crates/kivi-formats/src/{sgo_frf_pack.rs,odx_flash.rs,honda_rwd.rs}` | Unpacks container flash blocks (rolling-XOR / VW-LZSS / ZIP DEFLATE) with sparse gap warnings and re-packs updated calibration blocks cleanly; Honda HDS `.rwd` inspects TLV headers/part numbers while honestly reporting encrypted payloads as `EncryptedUnsupported`. |
| GM E92 RLE & BMW SP-Daten / `.bcb` | `crates/kivi-formats/src/{gm_e92_rle.rs,bmw_spdaten.rs,bcb.rs}` | Inspects/decompresses GM RLE segments and parses BMW SP-Daten (`0pa`/`0da`) & `.bcb` firmware containers (**import/inspection only**). |
| `.ols` Project Containers | `crates/kivi-formats/src/{ols_project.rs,ols_export.rs}` | Extracts embedded stock/modified ROM version images, segments, base addresses, and defined maps cleanly, or exports Blind V3 results into open `.ols` projects. |

### 2.2 Static "Mini-Ghidra" Container & Cross-Reference Extraction (`code_xref.rs` & `firmware_containers.rs`)

When inspecting an undocumented binary (`ECU -> Open ROM`, **ROM Memory Map**, or **Blind Auto V3**), `crates/kivi-scanner/src/code_xref.rs` and `crates/kivi-scanner/src/firmware_containers.rs` run static reverse-engineering passes directly on the ROM slice:

1. **Multi-Word ISA Fingerprinting (`CpuArch`):** Scans executable regions for sequential multi-word opcode pairs (avoiding single-word false positives inside shuffled calibration arrays) across:
   - `Tricore` (Infineon TriCore `TC17xx`/`TC2xx`/`TC3xx`)
   - `PowerPcVle` / `PowerPcBookE` (Freescale/NXP `MPC5xx`/`MPC55xx`/`MPC56xx`/`SPC5x`)
   - `SuperH` (Renesas `SH705x` / `SH725xx`)
   - `Rh850V850` (Renesas `V850` / `RH850`)
   - `C166` (Infineon `C166`/`C167`)
   - `ArmCortex` (ARM Cortex-M/R Thumb-2)
   - `M68k` (Motorola `68000` / ColdFire)
   - `None` (clean fallback for partial calibration-only OBD reads)
2. **Deterministic OEM Container & Descriptor Extraction (`extract_firmware_containers`):** Recognizes known structural signatures without executing machine code:
   - Bosch `MG1` / `MD1`: `00090002` (BE PowerPC) and `09000002` (LE TriCore) descriptor headers + `12345678` footer fill boundaries.
   - Bosch `MED17` / `EDC17`: `FADECAFE` / `CAFEAFFE` block descriptors + `FEEDAFFE` RSA-1024 read-only zones (`rsa_signature_ranges`).
   - Siemens `MSS60`: `5A5A5A5A` IGN/INJ program block boundaries.
   - Siemens `MPC555` / `TriCore` (`MS4x`, `SID803`, `SID208/209`, `SIM2K`): `FFFFFFFF`-prefixed flash region tables.
   - Denso (`5AA5A55A` SuperH/RH850 calibration descriptors), Hitachi (`0x5555..0xAAAA`), and Keihin (`0xAAAAAAAA` trailers).
3. **Virtual Base & Pointer-Table Recovery (`CodeXrefReport`):** Uses container priors + statistical matching against calibration zones to infer `inferred_flash_base`, extract deduplicated `target_offsets`, and detect constant-stride virtual pointer arrays (`virtual_pointer_arrays`) pointing straight to 2D/1D tables.
4. **Memory Map Partitioning (`rom_memory_map.rs`):** Synthesizes Boot, Program, Calibration, DescriptorTable, RsaSignature, and TrailerChecksum blocks shown in the desktop **Memory Map** tab (`src/components/workspace/RomMemoryMapView.tsx`).

### 2.3 Parsing & Exporting Map/Telemetry Definitions

| Definition Format | Parser / Exporter Path | Key Capabilities |
|---|---|---|
| Extended TunerPro `.xdf` / `.csv` / `.tsv` | `crates/kivi-defs/src/xdf/` | `<XDFTABLE>`, `<XDFAXIS>` breakpoints, `<XDFLOOKUPTABLE>`, `VALUELOOKUPREF` (`0x04` lookup-only), `<XDFPATCH>`, `<SYNCGROUP>`, `<INCLUDE>`/`<MERGE>`, circular reference checks, bitwise `!|`/`!&`, and `<XDFCHECKSUM>`. |
| ASAM MCD-2 MC `.a2l` & Bosch/ETAS DAMOS | `crates/kivi-scanner/src/{a2l_parse.rs,a2l_blocks.rs,damos_parse.rs}` | **Import/read-only:** extracts `CHARACTERISTIC` (MAP/CURVE/VALUE), `AXIS_PTS`, `COMPU_METHOD` conversion formulas, and `RECORD_LAYOUT` sizes/endianness (`SPZ`/`UMP`/text DAMOS). |
| `.kp` Map Packs | `crates/kivi-scanner/src/kp_parse.rs` | Reads open plaintext/binary map pack definitions (`parse_kp_any`) and round-trips exported tables (`export_kp_ar_text`). |
| Speeduino / MegaSquirt `.ini` & `.adx` | `crates/kivi-defs/src/` & `crates/kivi-telemetry/src/adx/` | Calibration `.ini` pages (read/export) and `.adx` telemetry definitions (**import/read-only**): runtime telemetry channels, bitmasks, lookup tables, framing, and acquisition scripts. |
| Blind V3 Export (`.xdf` / `.xml` / `.ols`) | `crates/kivi-scanner/src/xdf_export.rs`, `crates/kivi-defs/src/ecu_xml.rs`, `crates/kivi-formats/src/ols_export.rs` | Exports discovered 2D maps, limiters, DTC tables, and advisory checksum stubs to TunerPro XML (`export_blind_v3_xdf_xml`), entity-escaped ECU XML (`export_ecu_xml_cmd`), or open `.ols` (`export_ols_project`). |

> **Security & Licensing Boundary:** Never add binary extraction or DRM/dongle bypass code for encrypted/proprietary tuning tools (UPX-packed or Host-Auth vendor plugins are explicitly flagged as `HostAuthRequired`/`PackedUpx` in `crates/kivi-checksum/src/external_dll.rs` and never bypassed).

---

## 3. How Blind Auto V3 Works & How to Run Blind Tests

### 3.1 Blind Auto V3 Architecture (`crates/kivi-scanner/src/blind_v3.rs`)

Blind Auto V3 runs automatically via the Rust desktop backend (`start_blind_v3_scan` in `src-tauri/src/commands/scanner_v3.rs`) using 4 coordinated stages:

1. **Stage 1 — Hardware & Family Priors (`infer_blind_v3_priors`):**
   Combines `identify_ecu_rom(rom)` (`ecu_fingerprint.rs`) and `analyze_code_xrefs_for_rom(rom)` (`code_xref.rs`) to infer architecture, `inferred_flash_base`, endianness preference, bit widths (`preferred_include_8bit: true`, `preferred_include_32bit` for `>= 256 KiB` or 32-bit MCUs), motorcycle vs automotive heuristic flag, and scoped `preferred_shapes` (avoiding oversized M68k or TriCore square grid priors that cause NMS to swallow adjacent smaller GT tables).
2. **Stage 2 — Structural & Statistical Discovery (`blind_discover_v2`):**
   Executes parallel candidate discovery across `crates/kivi-scanner/src/blind_v2/`:
   - Calibration range segmentation (`prefilter.rs`)
   - Axis-anchored table recovery (`axis_anchored.rs`, `axes.rs`, `scan_anchored.rs`)
   - Byte-width prefiltered 2D grid sweeps (`scan_prefiltered.rs`, `scan_32bit.rs`)
   - 1D curves, breakpoint ramps, and short xref-seeded curves (`curve_scan.rs`, `scan_curves_v2.rs`, `scan_curves_v2_oem.rs`)
   - Manufacturer-specific table/descriptor patterns (`scan_oem_denso.rs`, `scan_oem_denso_rh850.rs`, `scan_oem_structs.rs`, `scan_pointer_stride.rs`)
   - Quality gates using smoothness & Geary's *c* metrics (`blind_v2/gates.rs`, `crates/kivi-scanner/src/{map_quality.rs,nms_score.rs}`)
3. **Stage 3 — Dynamic Uncapped Candidate Selection (`select_top_blind_v2_candidates`):**
   - `BlindV3ScanOptions::default()` and `default_for_rom_len(...)` set **`max_tables: None`** (uncapped).
   - When `max_tables` is `None`, `is_acceptable_uncapped_candidate` preserves **100% of structured Tier-2/Tier-3 and axis-attached tables** while pruning only weak unanchored Tier-1 micro-fragments so 4–8 MiB TriCore/PowerPC binaries retain full coverage without flooding micro-noise.
   - Callers can still supply an explicit numeric limit from the UI if desired by unchecking **`Dynamic (No Cap)`**.
4. **Stage 4 — Semantic Classification, Limiters & DTCs:**
   Evaluates every retained table once against `PreparedMapClassifier` using the merged rule hierarchy (`user custom_rules_json > rulepack_v3_distilled.json > builtin_starter_db`), runs `scan_limiters` + `scan_dtc_tables`, and returns a `BlindAutoCoreReport`.

### 3.2 Desktop UI Usage & Concurrency Guarantees

- **Launching:** Open **Discovery Scanner** (`Ctrl+F`) -> **Auto-Scan V3** (`Run Blind V3 Auto-Scan`) or **Calibration Workbench** (`Ctrl+Shift+W`) -> **Auto-Scan**. Leave **Dynamic (No Cap)** enabled for complete coverage of small vintage (8–128 KiB) and large modern (2–8+ MiB) ECUs.
- **Cancelling & Stale Protection:** Clicking **Cancel** triggers `cancel_blind_v3_scan_cmd`, bumping `scan_generation: AtomicU64` in `src-tauri/src/commands/mod.rs`. Switching or modifying a ROM calls `bump_rom()` / `bump_both()`, automatically invalidating in-flight scans and preventing stale results from loading into `Map Explorer`.
- **Large Result Rendering:** `src/components/workspace/ScannerDrawer.tsx` (`+60 More` / `Show All`, windowed at `60` items) and `src/components/modals/workbench/BlindScanTab.tsx` (`Show +80` / `Show All`, windowed at `80` items) render results in progressive chunks inside `React.memo`-isolated panels with instant filtering so 3,000–5,000+ discovered tables keep the UI responsive.
- **Multi-Window Focus & 3D Inspection:** Any discovered table tab (`2D Table`, `Split 3D`, `Full 3D`) can be popped out in 1 click via the **Pop Out** arrow button (`src/components/workspace/WorkspaceTabBar.tsx` / `WorkspaceViewport.tsx`) into an independent OS window (`?window=tab`). Inside `src/components/editor/Surface3DView.tsx` and `Surface3DOverlayHud.tsx`, use Left-Drag to orbit 360°, **`Pan View Mode (Free Move)`** (`Hand` toggle) / Middle-Drag / Right-Drag / `Shift+Drag` to pan freely without re-centering on camera preset changes or `Split 3D <-> Full 3D` toggles, and **`Drag Z Vertex Mode`** (`Alt+Drag`) to sculpt cells vertically.

### 3.3 Running Blind V3 Tests & Benchmarks

Always run unit checks locally after any scanner change (`RUSTUP_TOOLCHAIN=stable` required on systems without a default rustup alias, and `CARGO_INCREMENTAL=0` avoids bloating `target/`):

```bash
# 1. Fast unit tests (synthetic & self-contained; always run everywhere)
CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test -p kivi-scanner --lib

# 2. Backend commands, revision guards, updater, and workspace integration suites
CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test -p kivituner
```

External ROM/XDF benchmark integration tests in `crates/kivi-scanner/tests/` auto-skip cleanly when the optional local ROM corpus is absent on a machine, and should be executed in `--release` mode (around 4–8x faster on 2–8 MiB TriCore/PowerPC/RH850 dumps):

```bash
# 14 held-out BIN+XDF pairs (V3 vs V2 baseline, semantic accuracy, XDF/OLS roundtrip verification)
CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test -p kivi-scanner --release --test blind_v3_ecu_master_test -- --nocapture

# 32 cross-era bike & car ECUs (1995-2026, 128 KiB - 8 MiB)
CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test -p kivi-scanner --release --test blind_v3_supercomplete_test -- --nocapture

# 12 diverse raw/.hex/.s19/.mpc/.ori formats
CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test -p kivi-scanner --release --test blind_v3_diverse_roms_test -- --nocapture

# 20 multi-brand ECUs + Mini-Ghidra segment audit
CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test -p kivi-scanner --release --test real_other_ecus_xdf_kp_a2l_test -- audit_other_brand_ecus --nocapture
```

**Reading the Benchmark Table Columns:**
- `Tables` / `Cls`: total discovered tables vs semantically classified tables (non-flat).
- `DTC` / `Lim`: candidate DTC arrays and RPM/speed limiters detected.
- `GT Recall` / `XDF Recall`: matched ground-truth spans vs the paired reference XDF/KP/A2L (`-` indicates no paired ground-truth definition exists in the test corpus for that ECU — not an error or negative score).
- Check `sha256_bytes` assertions remain green: benchmark tests assert read-only integrity of disk fixtures before and after scanning.

---

## 4. Future Enhancement Map ("Where to Enhance Next")

Use this reference table to locate the exact files and guardrails for upcoming engineering work.

### 4.1 Code Extension Locations by Domain

| Target Area | Exact File Locations | Current Gap / Opportunity & Engineering Guidance |
|---|---|---|
| **MCU ISA & Mini-Ghidra Recovery** | `crates/kivi-scanner/src/code_xref.rs`<br>`crates/kivi-scanner/src/mcu_arch.rs`<br>`crates/kivi-scanner/src/firmware_containers.rs` | Add `M32R` (e.g., Mitsubishi Evo X `52370024`), `H8` / `68HC16`, and multi-bank virtual base segments for `BMW EDC17CP09` / `Simos 18` / `BMW B58 Gen2` / `G80 S58`. Keep multi-word opcode validation strict so calibration data is never misclassified as instructions. |
| **Table/Curve Discovery Recall** | `crates/kivi-scanner/src/blind_v3.rs`<br>`crates/kivi-scanner/src/axis_anchored.rs`<br>`crates/kivi-scanner/src/blind_v2/*.rs`<br>`crates/kivi-scanner/src/curve_scan.rs` | Focus on improving recall on `BMW_EDC17CP09_2M` (`15%`), `BMW_E60_545i_ME9_128K` (`42%`), `BMW_B58_Gen2_8M` (`42%`), `BMW_G80_M3_S58_8M` (`42%`), and pointer-indirect TriCore/ME9 tables (`scan_pointer_stride.rs`). **Guardrail:** Always run `blind_v3_ecu_master_test` after tuning `preferred_shapes_for_family` — oversized speculative grids hurt adjacent small-table NMS (e.g., GM `M68k`). |
| **Rulepack & Semantic Naming** | `crates/kivi-scanner/src/rule_distiller.rs`<br>`crates/kivi-scanner/src/map_identity.rs`<br>`crates/kivi-scanner/src/map_classifier.rs`<br>`crates/kivi-scanner/src/map_classifier_identity.rs`<br>`src/lib/classifier/localRuleEvaluator.ts` | Improve semantic category accuracy beyond `724 / 1878` semantic hits without copying proprietary strings (`rule_distiller::tests::distills_clean_room_rules_without_leaking_proprietary_strings`). Keep `has_ascii_word` category normalization in `map_identity.rs`, N/A motorcycle Boost suppression (`is_naturally_aspirated_moto_family`) mirrored between Rust and TS, and multi-ISA `expected_cpu_arches_for_family` mappings (`Honda PGM-FI / Keihin` -> `SuperH` + `PowerPcVle`/`BookE`) current. See [blind-v3-cross-brand-benchmark-report.md](blind-v3-cross-brand-benchmark-report.md). |
| **Modern OEM Checksums & RSA Advisories** | `crates/kivi-checksum/src/multi_ecu.rs`<br>`crates/kivi-checksum/src/oem/registry.rs`<br>`crates/kivi-checksum/src/oem/` | Complete `Partial`/`Experimental` coverage where vendor docs/captures expand (e.g., `yamaha_aerox_rh850` full multi-zone balance, `suzuki_denso_rh850` Field B/C, Porsche/Ducati trailer blocks, Mazda SkyActiv/Subaru Hitachi verification, Toyota SECOC advisory detection). **Important:** When registering a new engine in `multi_ecu::list_supported_checksum_engines()`, update `list_checksum_engines_inner` assertions in `src-tauri/tests/map_parity_commands_test.rs` and the sign-off table in [ecu-signoff-and-capabilities.md](ecu-signoff-and-capabilities.md). |
| **Hardware Flashing & Protocols** | `crates/kivi-flashing/src/`<br>`crates/kivi-protocol/src/`<br>`crates/kivi-j2534-bridge/src/` | Extend seed-key providers, UDS/TP2.0/K-Line bench profiles, and SocketCAN timing tests. Keep physical flash gates (`Bench / Expert Write Unlock` + `verify_and_prepare_checksums` stock-backup requirement in `src-tauri/src/flash_commands/ops.rs`) intact. |
| **Desktop Shell, Multi-Window & 3D UX** | `src/components/editor/Surface3DView.tsx`<br>`src/components/workspace/{WorkspaceViewport,WorkspaceTabBar}.tsx`<br>`src/components/layout/FloatingWindow.tsx`<br>`src/components/layout/toolWindowRegistry.ts`<br>`src-tauri/src/window_manager.rs` | Further 3D enhancements (e.g., perspective FOV option, mouse-cursor zoom anchoring, 1-click camera pan reset pill); per-monitor DPI persistence for detached `?window=tab` OS windows; live verification of Windows NSIS & DWM `transparent(true)`/`set_shadow(false)` 16px corners once built in GitHub Actions. |
| **Updater, Installers & CI Matrix** | `src-tauri/src/updater.rs`<br>`scripts/packaging/generate_installer_assets.py`<br>`packaging/linux/kivituner-setup`<br>`.github/workflows/build-desktop.yml` | Add automated Windows NSIS / macOS DMG CI screenshots or smoke installs in GitHub Actions runners when signing secrets (`TAURI_SIGNING_PRIVATE_KEY`, Apple notarization) are configured; add `.AppImage` self-update integration tests when `appimagetool` is present. |

---

## 5. Runtime Performance Architecture & Future Code Maintenance Guardrails

Sections 5.1–5.3 document the GPUI, Rune, and egui performance optimizations landed across the workspace and the mandatory invariants every future pull request must preserve.

### 5.1 Implemented Performance Architecture

| Area | Exact Files & Key Symbols | Mechanism & Measurable Benefit |
|---|---|---|
| **4 KiB Paged CoW ROM Buffer** | `crates/kivi-core/src/memory_map.rs` (`MemoryMap`, `MEMORY_PAGE_SIZE = 4096`, `read_window_vec`, `diff_bytes_against`, `drop_flat_cache`)<br>`src-tauri/src/commands/mod.rs` (`shared_rom_snapshot` using `shared_flat_arc`) | Stores active & baseline ROM images as 4 KiB `Arc<Vec<u8>>` page vectors so cloning snapshots/parked tabs duplicates zero unmodified pages, dirty mutations COW only touched 4 KiB pages, window/delta IPC reads skip contiguous materialization, and lazy `flat_cache` (`OnceLock<Arc<[u8]>>`) drops on idle without reallocating. |
| **Region Dirty Range Tracking (`dirty_ranges`)** | `src-tauri/src/commands/window_io/types.rs` (`coalesce_dirty_ranges`)<br>`src-tauri/src/commands/window_io/session.rs` (`commit_patch_transaction_locked`, `apply_slice_patches_locked`)<br>`src/stores/mapStoreState.ts` (`computeMapByteRanges`, `invalidateMatrixCacheForRanges`), `HexdumpView.tsx`, `KiviWaveform.tsx` | All cell/raw/hex/coupled/axis/matrix/undo/redo mutations emit sorted coalesced `[start, end)` byte intervals (`dirty_ranges`). Disjoint cached map matrices promote cleanly across `romRevision`, `HexdumpView` preserves stock `origPagesRef` and evicts only touched 4 KiB pages, and `KiviWaveform` skips bucket refetch when the visible viewport is untouched. |
| **Native OS WebView Memory Controls & Zero-IPC VBF** | `src-tauri/src/webview_memory.rs`, `src-tauri/tauri.conf.json` (`backgroundThrottling: "throttle"`), `window_manager.rs`, `lib.rs`, `crash_diagnostics.rs` (`DomainMemoryGauges`)<br>`src-tauri/src/commands/rom.rs` (`serialize_workspace_vbf`), `commands/scanner_v3.rs` | Tunes WebKitGTK (`DocumentViewer` cache model, disabled page cache, memory pressure settings) on Linux, `BackgroundThrottlingPolicy` on macOS, and COM `ICoreWebView2_19::SetMemoryUsageTargetLevel` on Windows focus/idle transitions without altering frozen `Cargo.toml`; adds lazy 0-byte `BoundedDatalogBuffer` + `shrink_to_fit`, `serialize_workspace_vbf`, workspace ROM fallback in `train_blind_rules_from_defs_cmd`, and single-allocation Browser CoW snaps (`new Uint8Array`). |
| **Canvas 0x0 Lifecycle, Pools, `useVirtualRows` & `O(1)` Matching** | `src/lib/canvasLifecycle.ts` (`BoundedEffectCache`, `shrinkCanvasBackingStore`, `subscribeVisibilityAndDpr`, `trimAllCanvasEffectCaches`)<br>`src/lib/surface3d.ts` (`Surface3DScratchPool`)<br>`src/hooks/useVirtualRows.ts` (`computeVirtualRowWindow`, `useVirtualRows`)<br>`src/lib/blindDefinitionMatch.ts` (`buildWorkspaceMapMatchIndex`) | Shrinks `Surface3DView`/`KiviWaveform` canvas backing stores to `0x0` when hidden (`visibilitychange`) or collapsed (`0x0`), bounds offscreen caches to 16 LRU entries with DPR invalidation, reuses typed projection/sort scratch arrays, dirty-checks `SupercarCluster` DOM refs with sparkline scratch reuse, caches `CurveProfileChart` SVG bounds on pointer-down, and virtualizes `BinDiffModal`, `CataloguePanel` (all 5 tabs), and `ScannerDrawer` window lists. |
| **Compact Serde & Precompiled Scaling** | `crates/kivi-defs/src/model.rs` (`AxisDef`, `MapDef`, `skip_serializing_if`)<br>`crates/kivi-defs/src/{ast,ast_functions,expr}.rs` (`CompiledEquation`, `CompiledScaling`, `eval_tokens_with_context`) | Skips empty/zero/false default fields in JSON IPC payloads and precompiles scaling formulas once per extraction instead of re-parsing AST expressions for every cell. |
| **Binary Matrix IPC & Diffed Codec** | `src-tauri/src/commands/rom_matrix_codec.rs` (`extract_map_matrix_f64_raw_inner`, `KMS\x01` `extract_map_matrix_with_status_raw_inner`, `extract_original_map_matrix_f64_raw_inner`)<br>`src/lib/bridge/romBridge.ts` (`MAX_BINARY_MATRIX_CELLS = 65_536`, `decodeBinaryF64Matrix`, `decodeBinaryMatrixWithStatus`) | Transfers matrices with `>= 64` up to `65_536` cells (`256x256`) over little-endian `f64` binary responses (and `KMS\x01` two-plane status buffers with `f64::NAN` sentinel for failed cells) without JSON nested-array overhead or `eval` map cloning. |
| **`axes_changed` Selective Refresh** | `src-tauri/src/commands/window_io/types.rs` (`PatchCommitOutcome`, `UndoRedoOutcome`)<br>`src-tauri/src/commands/rom_mutation_guard.rs` (`hydrate_workspace_axes_if_affected`)<br>`src/stores/slices/mapCellEditsSlice.ts`, `src/stores/useMapStore.ts` | Prefilters ROM-backed axis byte spans in O(1); when edits do not overlap axis breakpoints (`axes_changed: false`), the frontend skips redundant `get_workspace_maps` XDF/axis re-hydration IPC. |
| **Lazy Workers, Lock-Free Telemetry & Windows** | `src-tauri/src/worker_pool.rs` (`ensure_workers_started`, `active_worker_count`)<br>`crates/kivi-protocol/src/model.rs` (`Copy` on `TelemetryFrame`, `TelemetryStatusFlags`)<br>`src-tauri/src/telemetry_manager.rs`, `datalog_manager.rs`, `commands/telemetry.rs`, `window_manager.rs` (`workarea_to_logical`), `commands/window_io/session.rs`, `commands/rom_xdf_workspace.rs` | Spawns background worker threads lazily on first job, moves `latest_frame` to `std::sync::Mutex` without `.await` clones, runs `AutoTuneEngine::compute` on `spawn_blocking`, caps datalog playback emissions to 20Hz (`should_emit_coalesced`), converts multi-monitor workareas cleanly for HiDPI windows, replaces O(N^2) sync lookups with a `HashMap`, and removes 20 unregistered dead `#[tauri::command]` wrappers. |
| **Leaf Runtime, Lazy Popups & Vendor Chunks** | `src/lib/tauriRuntime.ts` (`isDesktopApp`, `isMissingTauriHandlerError`)<br>`src/components/layout/StandaloneWindowHost.tsx`<br>`vite.config.ts` (`lucide-icons`, `ecu-domain` manual chunks) | Separates Tauri runtime detection into a tiny leaf module, lazy-loads `WorkspaceTabContent` and `bridgeConvertDiffToMap` in standalone popup windows (~`10.8 kB` entry chunk), and consolidates `lucide-react` icons into one dedicated bundle chunk. |
| **Store Selector & Telemetry Ring Isolation** | `src/App.tsx`, `src/components/modals/UpdateModal.tsx`, `src/components/workspace/BlindDefinitionDraftPanel.tsx`, `src/hooks/useAppRomSyncEffects.ts`<br>`src/stores/useTelemetryStore.ts` (`TelemetryRingBuffer`, `getHistorySnapshot`, `historyVersion`)<br>`src/components/telemetry/{TelemetryDevPanel,SupercarCluster,supercarClusterModel}.tsx` | Eliminates whole-store Zustand subscriptions via narrow `useShallow` selectors and `.getState()` actions, backs telemetry history with an O(1) circular ring buffer, and paints `SupercarCluster` via direct DOM/SVG refs without 20Hz–60fps React re-renders. |
| **Rune-Style Flat Explorer & Virtual Grid** | `src/components/editor/mapTreeModel.ts` (`buildFlatTreeIndex`, `collectVisibleFlatRows`, `buildTreeAncestorIndex`)<br>`src/components/workspace/MapTreeSidebar.tsx` (`clustersOverlapRange`)<br>`src/components/editor/HeatmapTable.tsx`, `src/components/editor/heatmap/{HeatmapRow,HeatmapTableExtras,HeatmapTableBody,HeatmapToolbar,useHeatmapActions}.tsx`, `src/lib/colorRamp.ts` (`resolveHeatmapCellStyle`) | Flattens visible sidebar rows and ancestor trails for O(k) viewport slicing with binary-search ROM-overlap matching and quantized scroll buckets; virtualizes Heatmap rows AND columns above `24`, stabilizes action callbacks cleanly, and skips expensive transforms when hit-tracing is idle (`totalHits === 0`). |
| **Dual-Canvas 3D / Waveform & `rAF` Fix** | `src/lib/surface3d.ts` (`findClosestCellFromProjected`)<br>`src/components/editor/surface3d/{surface3dCanvasRenderer.ts,Surface3DOverlayHud.tsx,ViewportOverlayControls.tsx}`, `src/components/editor/Surface3DView.tsx`<br>`src/components/waveform/{waveformCanvasRender.ts,KiviWaveform.tsx}` | Splits heavy base mesh/signal layers from hover crosshair and selection overlay `<canvas>` layers, reuses projected vertex buffers for hover hit-testing, fixes React 18 deferred-updater infinite-`rAF` loops in `animateCameraTo`/`applyPreset` using `cameraRef`, adds `dragRafRef` throttling on waveform drags, and replaces 8 GPU-heavy `backdrop-blur-*` overlays with `bg-kiviSurface/95`. |

---

### 5.2 Mandatory Rules When Adding or Modifying Code

Follow every rule below whenever adding commands, React views, store slices, or Rust crates:

1. **Adding or Changing Tauri IPC & Bridges:**
   - Never leave dead `#[tauri::command]` wrappers or unused exported `bridge*` helpers: `src/__tests__/lib/ipcAllowlist.test.ts` fails CI if a command in `src-tauri/src/lib.rs` lacks a non-test string reference in `src/` or if a non-pinned `bridge*` export has no non-test caller.
   - Always propagate `expected_doc_id` (`with_expected_doc_guard`), `rom_revision`, and accurate `axes_changed` flags (`hydrate_workspace_axes_if_affected`) across ROM mutation endpoints so stale tabs never overwrite newer documents and ordinary cell edits never trigger full XDF re-hydration.
   - Also propagate `dirty_ranges` (`coalesce_dirty_ranges` via `commit_patch_transaction_locked`) across any new mutating command so frontend matrix, hexdump, and waveform caches invalidate only overlapping byte regions (`invalidateMatrixCacheForRanges`) rather than calling blanket `clearMatrixCache()`.
   - Preserve lazy `flat_cache` discipline in Rust (`read_window_vec` and `diff_bytes_against` instead of eager `.as_slice()` on paginated views) and use `try_lock()` only inside non-blocking health/idle paths (`collect_domain_memory_gauges`, `IdleTrimCoordinator`).
   - Use `useVirtualRows` + `BoundedEffectCache` / `subscribeVisibilityAndDpr` whenever adding new multi-row tables, lists (>50 rows), or offscreen `<canvas>` layers so hidden/collapsed tabs release backing stores to `0x0`.
2. **Adding or Modifying Zustand Stores & Hooks:**
   - Always subscribe to narrow slices using `useShallow` and fetch stable action callbacks via `.getState()` rather than bare whole-store hooks like `useMapStore()`.
   - Never define ES own-property getters on Zustand store state (`useCorrelationStore.test.ts` enforces clean plain objects so shallow equality and spread updates work identically everywhere).
   - Never bind React component trees directly to 20Hz `latestFrame` updates or rolling telemetry arrays—use imperative `.subscribe()` + DOM/Canvas refs or explicit snapshot readers like `getHistorySnapshot()`.
   - Keep frontend Tauri detection imported from the lightweight `src/lib/tauriRuntime.ts` leaf module so standalone windows or modals do not accidentally drag heavy domain chunks into small entry bundles.
3. **Modifying Hot Editors (`HeatmapTable`, `Surface3DView`, `KiviWaveform`):**
   - In `src/components/editor/HeatmapTable.tsx`, **never** insert a `useEffect(...)` before the `[tableId, activeDocId]` `setPreviewState(null)` effect (`smoothingDataConsistency.test.ts` asserts this ordering), and keep `areHeatmapRowCallbacksEqual` working whenever adding row handlers.
   - In `Surface3DView.tsx` and `KiviWaveform.tsx`, keep the interactive base `<canvas>` **FIRST** in DOM order (`querySelector('canvas')` contract in `phase1cG11_3_1ResidualContractClosure.test.ts`) and keep the `pointer-events-none` overlay `<canvas>` **SECOND**. Preserve `max-w-[calc(100%-156px)]` on `[data-testid="surface3d-cell-pill"]`.
   - Whenever adding Canvas2D calls to hot paths, guard methods outside `createTypedCanvas2dStub` (`strokeRect`, `measureText`, `drawImage`) so DOM unit tests continue running cleanly without native bindings, never stack `backdrop-blur-*` utilities over live updating canvases, and never determine animation loop termination inside deferred `setState(prev => ...)` callbacks (`useRef` + explicit `settled` stop).
4. **Protected / Frozen Files & Verification Discipline:**
   - Do **not** modify `ROADMAP.md`, `src-tauri/Cargo.toml`, or `crates/kivi-scanner/src/{mcu_arch,ecu_fingerprint,ecu_families_ext,rom_identity}.rs` unless formally unfrozen.
   - Execute Cargo workspace test commands **serially** (one manifest at a time) with `CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable`. Update `CHANGELOG.md` under `[Unreleased]` and this guide whenever architecture or IPC contracts change, then run `graphify update .` when using the local knowledge graph.
5. **Modularity, Lock Order & Flash-Guard Invariants:**
   - Keep every production and test source file in `src/`, `src-tauri/src/`, and `crates/` at **`<= 1,500` lines** (see [large-files-inventory.md](./large-files-inventory.md)).
   - Preserve the canonical backend lock hierarchy (`documents -> memory -> original_memory -> maps -> xdf_definitions -> undo -> project_commits -> savepoints -> blind_reviews -> generated_definition_draft -> pending_a2l_source -> ui_session_cache`) and **never** acquire `app.memory` while holding `flash_session`.
   - Guard every flash session/policy/detach mutation through `FlashEngineState::lock_session_for_mutation` (pre-lock fast-fail + under-lock TOCTOU re-check) and pass `expected_doc_id` (`with_expected_doc_guard`) on document-scoped commands including `verify_definition_draft_cmd`, `corroborate_definition_telemetry_cmd`, `export_definition_draft_cmd`, and `create_savepoint_cmd`.

---

### 5.3 Cross-Platform Idle Memory Trimming Reference (`procwatch.rs` & WebView Lifecycle)

kiviTuner implements both post-operation gentle heap compaction (`HeapTrimMode::Gentle` after ROM loads, closes, Smart Imports, and Blind V3 scans in `rom_session_lifecycle.rs`, `window_io/session.rs`, `smart_import.rs`, `scanner_v3.rs`) and **event-driven idle auto-trim** (`IdleTrimCoordinator` in `src-tauri/src/procwatch.rs` wired into `WindowEvent::Focused` / `Destroyed` in `src-tauri/src/lib.rs`, paired with `shouldTrimFrontendCachesOnIdle` in `src/stores/useTelemetryStore.ts` and `clearMatrixCache()` on `document.visibilitychange` in `src/hooks/useAppRomSyncEffects.ts`):

- **Linux (`target_os = "linux"`, `glibc`):** Sets `MALLOC_ARENA_MAX=2` at single-threaded process startup (`src-tauri/src/main.rs`) when unset so multi-threaded Tokio/Rayon/WebKitGTK pools do not fragment `glibc` arenas, and invokes `libc::malloc_trim(0)` on both `Gentle` and `IdleDeep` passes.
- **Windows (`target_os = "windows"` — both `x86_64` and `x86`):** Win32 `kernel32.dll` APIs operate natively on both 64-bit x64 and 32-bit x86 builds. `HeapTrimMode::Gentle` compacts only the default process heap (`GetProcessHeap` + `HeapCompact`) to avoid mid-session working-set stutter, while `HeapTrimMode::IdleDeep` (after `IDLE_TRIM_DELAY_MS = 30_000` with `IDLE_TRIM_COOLDOWN_MS = 60_000`) runs `HeapCompact` plus `K32EmptyWorkingSet(GetCurrentProcess())`.
- **macOS (`aarch64` & `x86_64`):** Invokes `malloc_zone_pressure_relief(NULL, 0)` in `src-tauri/src/procwatch.rs` to purge free Rust host allocator zones without disrupting system `WKWebView` / VM compression behavior.

**Safety Interlock & Future WebView2 Notes:**
1. **6-Signal Hardware & Worker Safety Gate (`IdleSafetySnapshot::capture`):** `IdleTrimCoordinator::execute_if_idle_and_safe` cancels immediately if any app window regains focus (`CancelledByFocus`) and blocks (`BlockedByActiveWork`) whenever any non-blocking signal is active: `flash_in_progress`, `transport_attached`, `telemetry_active`, `datalog_or_playback_active`, `analysis_busy` (`BoundedWorkerPool::has_active_work`), or `session_disk_busy` (`session_disk_lock`). Only regenerable `rom_snapshot_cache` and frontend decoded matrix caches (`clearMatrixCache()`) are dropped—authoritative `memory`, `original_memory`, `maps`, `undo`, `documents`, and `savepoints` remain untouched.
2. **Cross-Platform WebView & `flat_cache` Memory Tuning (`webview_memory.rs` + `procwatch.rs`):** While `src-tauri/Cargo.toml` stays minimal/frozen without direct `webkit2gtk` or `webview2-com` dependencies, `src-tauri/src/webview_memory.rs` configures WebKitGTK memory pressure thresholds + `DocumentViewer` cache model via already-linked C symbols on Linux, macOS `BackgroundThrottlingPolicy` in `window_manager.rs`/`tauri.conf.json`, and Windows `ICoreWebView2_19::SetMemoryUsageTargetLevel(Low/Normal)` via raw COM vtable slot `120` on focus/idle transitions (never calling `TrySuspend` while telemetry/flashing/scripts may run). When `execute_if_idle_and_safe` returns `IdleTrimOutcome::Trimmed`, `procwatch.rs` also drops regenerable `flat_cache` allocations across active and parked `MemoryMap`s via `try_lock` while keeping authoritative 4 KiB pages intact.

---

## 6. Maintenance & Pre-Release Checklist

Before tagging or releasing changes:

1. **Workspace Lint & Unit Tests (Run Serially):**
   ```bash
   CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo clippy -p kivituner --no-deps --all-targets -- -D warnings
   CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test --manifest-path crates/kivi-core/Cargo.toml
   CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test --manifest-path crates/kivi-defs/Cargo.toml
   CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test --manifest-path crates/kivi-physics/Cargo.toml
   CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test --manifest-path crates/kivi-protocol/Cargo.toml
   CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test -p kivi-scanner --lib --test map_classifier_test --test map_confirmation_test --test map_identity_and_dedup_test --test definition_generator_and_verifier_test --test phase1d2_strict_rule_matching_test --test phase2_blind_v3_benchmark_test
   CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable cargo test -p kivituner --lib --test map_explorer_reconciliation_test --test windows_identity_definition_wave6_test
   find src src-tauri/src crates -type f \( -name '*.ts' -o -name '*.tsx' -o -name '*.rs' \) -exec wc -l {} + | awk '$1 > 1500 && $2 != "total" {print}'
   ```
   *(Note: all non-protected Rust library and binary code passes `cargo clippy --workspace --lib --bins` with zero code warnings; 2 advisory Rust code lints remain inside the protected files `crates/kivi-scanner/src/ecu_fingerprint.rs` and `crates/kivi-scanner/src/rom_identity.rs`, while `Cargo.toml` manifest `unused_workspace_package_fields`/`unused_dependencies` advisories are resolved in `v0.1.16`.)*
2. **Frontend TypeScript, Tests (`ipcAllowlist` + `perfEnhancements`), Bundle & Packaging Checks:**
   ```bash
   npx tsc --noEmit
   npm test
   npm run build
   python3 packaging/linux/kivituner-setup --self-check
   python3 packaging/linux/test_kivituner_setup.py -v
   bash -n packaging/macos/install.sh
   bash packaging/macos/install.sh --self-check
   python3 packaging/macos/test_install_macos.py -v
   ```
3. **Typography, Theme & View-Switch Invariants:**
   - Keep `font-mono` restricted strictly to the virtualized byte rows inside `HexdumpView.tsx` (`div.font-mono`); keep all menus, drawers, labels, buttons, toolbars, modals, and charts using `Google Sans Variable` (`font-sans`).
   - Keep floating/standalone window headers, toolbars, tab strips, and footers on `bg-kiviSurface` (`#FFFFFF` in Lab Light, `#11161F` in Carbon Dark) so every secondary window matches the main window shell.
   - Keep interactive base canvases first and opaque `bg-kiviSurface/95` overlays free of `backdrop-blur-*` inside `Surface3DView` and `KiviWaveform`.
4. **Disk & Repo Hygiene:**
   - Keep `CARGO_INCREMENTAL=0` when running large Rust test matrices so `target/debug` incremental artifacts do not exhaust root filesystem space.
   - Keep signing keys, release certificates, and local test-corpus paths out of tracked files (`docs/`, `src-tauri/`, `packaging/`).
   - If using `graphify` locally, run `graphify update .` after source edits (`graphify-out/` stays gitignored).
