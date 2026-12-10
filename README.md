<div align="center">

<img src="public/icon-192.png" alt="kiviTuner" width="84" height="84" />

# kiviTuner

Cross-platform ECU binary calibration, structural map discovery, multi-OEM checksum workbench, and hardware flashing studio built with Rust, Tauri, and React.

[![Build Desktop Installers](https://github.com/kaivyy/kiviTuner/actions/workflows/build-desktop.yml/badge.svg)](https://github.com/kaivyy/kiviTuner/actions/workflows/build-desktop.yml)
[![Release v0.1.15](https://img.shields.io/badge/release-v0.1.15-0369A1)](https://github.com/kaivyy/kiviTuner/releases)
[![License GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-166534)](LICENSE)
[![Stack Rust Tauri React](https://img.shields.io/badge/stack-Rust%20%7C%20Tauri%202%20%7C%20React%2018-1E293B)](Cargo.toml)

[Screenshots](#screenshots) · [Installers](#installers) · [Capabilities](#capabilities) · [Hardware Support](#hardware-support) · [Architecture](#architecture) · [Development](#development) · [Documentation](#documentation)

</div>

---

<p align="justify">kiviTuner pairs a Rust calibration and flashing engine (<code>src-tauri</code> and 13 workspace crates) with a single-owner React workbench (<code>src/</code>) in both Carbon Dark and Lab Light themes. All calibration edits isolate against an immutable stock baseline so live deltas, differential sector flash plans, and one-key rollbacks stay exact.</p>

## Screenshots

### Main Workspace
![kiviTuner Main Workspace](docs/screenshots/kivituner-main.png)

### Loaded ROM (`.bin`) & 2D Calibration Heatmap
![kiviTuner Loaded BIN and 2D Heatmap](docs/screenshots/kivituner-loaded-bin.png)

### 3D Surface Mesh Viewer
![kiviTuner 3D Surface Mesh Viewer](docs/screenshots/kivituner-3d-surface.png)

### Split 3D Side-by-Side (2D Table + 3D Surface)
![kiviTuner Split 3D View](docs/screenshots/kivituner-split-3d.png)

## Installers

<p align="justify">Prebuilt desktop bundles are published on <a href="https://github.com/kaivyy/kiviTuner/releases">GitHub Releases</a> from tag builds (<code>v*</code>) via <a href=".github/workflows/build-desktop.yml">build-desktop.yml</a>.</p>

| Platform | Target Architecture | Package Formats | Notes |
|---|---|---|---|
| Windows 64-bit | `x86_64-pc-windows-msvc` | `*-setup.exe` (`kivi-win-setup`) | Recommended on Windows. Self-contained dark workstation installer with embedded KT icon, `KIVIPKG1` verified archive, and `kivi-j2534-bridge-x86.exe` so 64-bit direct and legacy 32-bit J2534 vendor DLLs both work. |
| Windows 32-bit | `i686-pc-windows-msvc` | `*-setup.exe` (`kivi-win-setup`) | Native 32-bit self-contained workstation setup build for x86 Windows systems or direct in-process 32-bit J2534 DLL loading. |
| Linux | `x86_64-unknown-linux-gnu` | `.deb`, `.rpm`, `.AppImage` | Uses `libwebkit2gtk-4.1`, `libudev`, SocketCAN, and USB-CDC serial transports. |
| macOS (Apple Silicon) | `aarch64-apple-darwin` | `.dmg`, `.app.tar.gz` | Native ARM64 desktop bundle (macOS 10.15+). Use `packaging/macos/install.sh` below for one-line quarantine-free install. |
| macOS (Intel) | `x86_64-apple-darwin` | `.dmg`, `.app.tar.gz` | Native x86_64 desktop bundle (macOS 10.15+). Use `packaging/macos/install.sh` below for one-line quarantine-free install. |

**macOS Quick Install (avoids Gatekeeper browser quarantine prompt):**

```bash
curl -fsSL https://raw.githubusercontent.com/kaivyy/kiviTuner/main/packaging/macos/install.sh | bash
```

This verifies the matching `.app.tar.gz` against `SHA256SUMS.txt` and installs `/Applications/kiviTuner.app` without browser quarantine attributes. *(If you downloaded a `.dmg` manually via browser while builds are unsigned, run `xattr -cr /Applications/kiviTuner.app` once.)*

<p align="justify">Running <code>npm run dev</code> also provides a browser-safe workspace fallback for <code>.bin</code>/<code>.rom</code>/<code>.hex</code>/<code>.s19</code> editing, Keihin 8-bit checksum repair, heuristic map scanning, 2D/1D/3D/Waveform/Hex views, and Undo/Redo without native hardware drivers.</p>

## Capabilities

| Domain | Included Functionality |
|---|---|
| Map & Curve Editing | Unified `Map Explorer` with beginner-friendly `Simple` mode and `Adv` mode, single primary search input with boolean/prefix syntax (`AND`, `OR`, `NOT`, `cat:`, `unit:`, `status:`), consolidated `Filters` popover (active-filter badge, removable chips, reset), virtualized category tree (`180..520 px` with keyboard navigation and auto-collapse), discriminated empty states, zero-conflict single-XDF & Blind+XDF Rust-authoritative canonical map identity (including `dtype`/`endian` isolation, orthogonal bitmask non-collision, and `Merge` / `MergeIncremental` reconciliation across XDF, A2L, DAMOS, ECU XML, INI, KP, OLS, Blind V3, and Custom sources with Inspector conflict resolution, non-overlapping action badges, and verification stamps), independent **`Unload Defs (Keep ROM)`**, direct `Memory Map -> 2D Table` transitions, XDF visibility filtering (`0..10`), read-only lock (`baseflags 0x02`), signed bitmask/matrix bounds enforcement, `PatchCommitOutcome` matrix writes, `Fine`/`Coarse` step presets, atomic `SYNCGROUP` propagation, `XDFLOOKUPTABLE`/`VALUELOOKUPREF` dropdowns, per-ROM isolated `WorkspaceTabBar` strips (`tabsByDocId` + per-document detached tabs), `Pop Out` floating or standalone OS studio windows (`?window=tab`), draggable `Split 3D` / `Split Wave` / side-by-side map splits, width-locked inline 2D cell editing, interactive `1xN` / `Nx1` curves, and map-style floating 3D HUD controls (`Pan View Mode`, `Camera`, `Layers`, `Zoom`, color scale, base ROM ghost wireframe) with bounded `262k`-cell LRU matrix caching. |
| Binary & Map Discovery | Virtualized 4 KiB LRU `JetBrains Mono` hex inspector (preserving unmodified baseline pages & range-scoped eviction on edits) with inline multi-width editing (`u8`/`i8`/`u16`/`i16`/`u32`/`i32`/`f32` LE/BE, custom Factor/Offset, masked `??` wildcard signature search via `MaskedSignatureScanner`, and `Create Map (K)`) inside a `Google Sans` interface, 2D binary waveform scrubber with viewport-aware fetch skipping, scrollable **Blind Auto V3** ECU-guided dynamic uncapped (`max_tables: None`) 2D/1D/limiter/DTC discovery (`ecu_fingerprint`, non-circular `code_xref` Mini-Ghidra priors & multi-ISA Keihin support, suffix `[Z][X]`/`[Z][X][Y]` axis recovery, linear-time `scan_dtc_tables`, `OnceLock` cached rulepacks, `baselineRomSha256`-scoped `useBlindScanStore` progress & result cache across drawer close/reopen & Workbench, single-winner relationship dedup parity across Rust/TS, Blind-to-Definition `O(1)` cross-match indicators, persisted **Confirm / Reject / Clear** `ManualReviewed` decisions in sessions & `.kiviproj` with dual `baseline_sha`/`current_sha` draft binding, `Learn Rules from Defs` custom AppData training with desktop ROM snapshot fallback, live `scan_generation` cancellation, and `Save .xdf` / `Save .ols` export), low-RAM Smart Import (`bytes_b64` IPC, shared ROM snapshots, zero-IPC desktop `serialize_workspace_vbf`, stripped empty matrices, `128 KiB` sequential tiles, bounded 4-thread Rayon pool, and OS heap compaction), unified resizable right dock (`Discovery Scanner` / `Inspector`) with smooth close transitions, virtualized diff/catalogue/candidate lists (`useVirtualRows`), address-gated binary diff with read-only scrollable **Differential Sector & Flash Silicon Preview** (`Am29F400BT` gap warnings, zero hardware TX), partial-read BIN merger (`merge_partial_read_into_full_bin`), and stock SHA-256 registry. |
| Checksum Engines | `56` registered OEM verify/repair engines split explicitly into **`Full`** (`25` offline sign-off engines: Keihin, Yamaha MT, MSE6/MSE8, Dell'Orto/Italjet/QH250, Continental M3C, BMW MS42/MS43/MSS54/GS20/SMG2/Classic, Volvo M4.4, GM P01..E54, EDC15/EDC16, VAG ME7/Haldex, Subaru/Mazda Denso SH, Saab T5/T7, Isuzu Transtron), **`Partial`** (`17` CRC-only/RSA-guarded engines: Bosch TriCore `MEVD17`/`MED17`/`EDC17`, Automotive `MG1/MD1`, Simos/DQ250/DQ381, PSA SID803/803A, Ford SID208/209, BMW MSS60/MSD80/MS45/MS41, Mini EMS2000, Suzuki RH850, Bosch MG1CA094 GF(2), SIMK4x/SIM2K-250), and **`Experimental`** (`14` engines: Yamaha Aerox RH850, Subaru Hitachi RH850, Hitachi SH725xx, TCU & legacy targets), plus XDF `<XDFCHECKSUM>` and declarative JSON plugins. |
| Formats & Definitions | Reads and exports `.bin`, `.rom`, `.ori`, `.mpc`, multi-region sparse Intel `.hex` & Motorola `.s19` (cluster preservation > 64 MiB), `.vbf`, `.sgo`, BMW `.0pa` (`0x10` header & ASCII HEX), encrypted Honda `.rwd` header inspection, `.frf`/`.odx`, `.ols` (version-preserving export), extended XDF XML (including `INCLUDE`/`MERGE`/`XDFLOOKUPTABLE`/`SYNCGROUP`/`XDFPATCH`, entity decoding, and malformed `<indexcount>` diagnostics), ECU/EcuFlash XML (`<include>`, `address=`, `<ecus><ecu_struct>`, `export_ecu_xml_cmd`), `.a2l` (`EXTENDED_LIMITS`, `COMPUTATION`, `ROW_DIR`), DAMOS/SPZ/UMP, `.kp` (`0x83`/v1/v2/v3), `.kivi.json`, Speeduino/MegaSquirt `.ini`, CSV/TSV delimited XDF definitions, `.adx` telemetry definitions (lookup tables, bitmask channels, state trackers, framing & scripting), plus Calibration Workbench bulk editing, partial calibration BIN merge, and circular reference detection. |
| Desktop Shell, Installers & Updates | OS-adaptive native window controls (right-aligned borderless pure vector icons on Windows; enlarged left traffic lights on macOS & Linux with multi-window focus/maximize sync), native global macOS top menu bar with synchronized multi-ROM switching (`native_menu.rs`), OS-aware `Cmd` / `Ctrl` shortcut abstraction (`keyboardPlatform.ts`), single-active `ActivityRail` with startup active-state synchronization and keyboard roving navigation, compact `26 px` hairline-divided `StatusBar` (`>= 11 px` typography, borderless Undo/Redo triggers, memoized ECU indicator), borderless menubar/panel chrome with restrained neutral surface tokens across Carbon Dark and Lab Light themes, flicker-free drawer resizing (`DockDrawerAside` + `useAnimatedPresence`), deep `data-tauri-drag-region` borderless outer-rounded OS windows with soft shadows (`transparent(true)`, transparent backdrop initialization, DWM `8px` Windows corners) plus 4-direction draggable floating windows, unified `Google Sans Variable` typography with Chromium 121+ dark/light WebView2 scrollbars, horizontal scroll strips with borderless prev/next buttons, interactive **bilingual How to Use (`English` / `Bahasa Indonesia`)** modal with searchable **Glossary / Kamus Istilah**, key-term chips & borderless unified sidebar, cross-platform `wry` WebView memory controls (`webview_memory.rs` + `DomainMemoryGauges` & safe focus/idle allocator trimming), responsive `RomMemoryMap` hover continuity + `<740 px` stacked cards, `useDialogFocusTrap` keyboard focus isolation, cross-document `expected_doc_id` write guards, `64 MiB` undo & savepoint RAM budgets with atomic savepoint restoration, region-scoped `dirty_ranges` & link-aware (`THAT`/`ADDRESS`) matrix cache invalidation, `0x0` offscreen canvas backing-store shrinking, zero-copy desktop flash streaming (`flash_ecu_workspace_stream`) + active-flash fast-fail/atomic interlocks, persistent desktop workspace session recovery (`history.json` + content-addressed `blobs/<sha256>.bin`, bounded Undo/Redo restoration, persisted `Recent ROMs`, per-ROM Blind draft isolation), PII-scrubbed Rust panic crash reports (`app_data_dir/crashes/`, bounded to 20 files), opt-in `virtual_simulator` telemetry with strict `[SIMULATED]` banner & hardware isolation, single-authority Rust `compute_z_histogram`, multi-transport ELM327/K-Line/OBD/UDS/Motorcycle diagnostics, Auto-Tune review, branded cross-platform installers (`kivi-win-setup`/DMG+`install.sh`/`.deb`/`.AppImage` + `kivituner-setup`), detached `kivi-updater` window with JSX Markdown release notes, and built-in GitHub Releases updater (`SHA256SUMS.txt` verification, macOS quarantine cleanup, `--update --wait-pid` relaunch). |

## Hardware Support

<p align="justify">kiviTuner communicates over SAE J2534 PassThru adapters, native USB serial interfaces, Ethernet DoIP gateways, and Linux SocketCAN. See the <a href="docs/hardware/drivers-and-interfaces.md">Drivers and Hardware Interfaces Guide</a> for Windows 32/64-bit bridging, Linux <code>udev</code>/SocketCAN setup, and vendor driver details.</p>

| Interface / Protocol | Transport Layer | Driver / Setup Requirement | OS Support |
|---|---|---|---|
| SAE J2534 PassThru (`op20pt64`, `op20pt32`, `smj2534`, `mvci`) | `libloading` FFI + Win64-to-Win32 NDJSON IPC bridge | Vendor PassThru DLL installed on host | Windows 64-bit, Windows 32-bit |
| Tactrix OpenPort 2.0 USB-CDC | Built-in `serialport` protocol stack | Linux kernel `cdc_acm` inbox (`/dev/ttyACM*`); Tactrix Windows INF or USB serial driver | Windows, Linux, macOS |
| ELM327 / STN11xx / OBDLink | Async `tokio-serial` (`115,200` / `38,400` bps) | Standard OS FTDI/CP210x/CH340 USB-UART driver | Windows, Linux, macOS |
| DoIP (ISO 13400-2) | Native TCP/UDP sockets (port `13400`) | Standard OS TCP/IP networking | Windows, Linux, macOS |
| Linux SocketCAN (`CAN_RAW`) | Kernel `AF_CAN` sockets via `libc` (`can0`, `vcan0`) | Linux SocketCAN kernel modules (`ip link set can0 up`) | Linux |
| Moates Ostrich 2.0 | High-speed USB serial emulator | Standard FTDI VCP serial driver | Windows, Linux, macOS |
| Speeduino / MegaSquirt INI Serial | Typed binary page telemetry/tuning serial driver | Standard USB-UART serial port | Windows, Linux, macOS |

> [!WARNING]
> **Live Hardware & Seed-Key Validation Status (`0 / 12` Verified on Physical Silicon):**
> All **`12 / 12`** registered Seed-Key (`SecurityAccess 0x27`) engines in [`crates/kivi-flashing/src/seed_key_registry.rs`](crates/kivi-flashing/src/seed_key_registry.rs) currently enforce **`verified_for_live_hardware: false`** and **have NOT been tested on physical vehicle or bench ECU hardware**. Only offline software/spec validation has been performed (`vag_sa2` matches `2/2` published offline known-answer vectors; `bosch_edc16` and `KawasakiKdsProtocol::calculate_kds_key` are simulated placeholders). Real hardware `KernelSession` writes and live ECU unlock paths remain **fail-closed (`blocked` before frame transmission)**, and `AFR Auto-Tune Apply` remains unconditionally hard-blocked across all compatibility grades. See [`SEED_KEY_COMPREHENSIVE_AUDIT.md`](docs/security/seed-key-audit/SEED_KEY_COMPREHENSIVE_AUDIT.md) and [`SEED_KEY_WAVE_S2_EVIDENCE_REPORT.md`](docs/security/seed-key-audit/SEED_KEY_WAVE_S2_EVIDENCE_REPORT.md).

## Architecture

```mermaid
flowchart LR
    UI["React 18 + Zustand Workbench (src/)"] --> IPC["Tauri 2 Commands & ROM Session State (src-tauri/)"]
    IPC --> Core["Core Calibration (kivi-core, kivi-defs, kivi-scanner, kivi-checksum, kivi-diff, kivi-formats, kivi-physics, kivi-project)"]
    IPC --> Runtime["Protocol & Flashing (kivi-protocol, kivi-telemetry, kivi-flashing)"]
    Runtime --> Bridge["Out-of-Process Win32 J2534 Bridge (kivi-j2534-bridge)"]
    Runtime --> Hardware["J2534 DLLs / OpenPort 2.0 / ELM327 / DoIP / SocketCAN / Ostrich"]
    Bridge --> Hardware
```

| Crate / Module | Responsibility |
|---|---|
| `src/` | React 18 UI: `KiviMenuBar` (native macOS bridge & deep drag regions), single-active `ActivityRail` (`activityRailModel`), compact `26 px` `StatusBar` (`statusBarModel`), `HorizontalScrollStrip` with borderless chevron steppers, lazy-chunked detachable studio tabs (`StandaloneWindowHost`, `?window=tab`) & bilingual How to Use chapters/glossary, `useShallow`-isolated stores with region-scoped `dirty_ranges` invalidation & Browser CoW `Uint8Array` sharing, O(1) `TelemetryRingBuffer` + direct-paint `SupercarCluster`, indexed flat `MapTreeSidebar` (`Simple`/`Adv`, virtualized tree), `SplitResizeHandle`, column/row virtualization (`useVirtualRows`), `HeatmapTable`, `CurveProfileChart`, dual-canvas `Surface3DView` (`Surface3DScratchPool`) & `KiviWaveform` (`BoundedEffectCache` & `0x0` offscreen canvas lifecycle), `HexdumpView`, unified right dock, and synchronized tool windows. |
| `src-tauri/` | Single-owner multi-document ROM session state (`memory` + immutable `original_memory`), 4 KiB hex/waveform paging (`read_window_vec`/`diff_bytes_against`), unified `commit_patch_transaction_locked` with coalesced `dirty_ranges`, zero-IPC `serialize_workspace_vbf`, binary `f64`/`KMS\x01` matrix IPC (`rom_matrix_codec.rs`) with selective `axes_changed` hydration, lazy worker pool, `webview_memory.rs` (`wry` WebView2/WebKitGTK/macOS throttling), `procwatch.rs` (`DomainMemoryGauges` & safe `IdleTrimCoordinator`), `sync_workspace_maps` / `get_workspace_maps` cross-window map bridge, macOS global native menu builder (`native_menu.rs`), HiDPI `workarea_to_logical` window manager (`window_manager.rs`), GitHub Releases updater (`updater.rs`), and streaming IPC commands. |
| `crates/kivi-core` | 4 KiB paged Copy-on-Write (`Arc<Vec<u8>>`) `MemoryMap` with lazy `flat_cache` (`OnceLock`), signed/unsigned int & `f32` LE/BE decoders, rounded write-back, affine scaling, SHA-256 chunk hashing, and bounded undo/redo patch stack. |
| `crates/kivi-defs` | Parsers and exporters for extended `.xdf` XML (lookup tables, sync groups, includes/merges, read-only/visibility metadata, `Default Def Signature` patches), `.a2l`, DAMOS/SPZ/UMP, `.ini`, `.kivi.json`, CSV/TSV delimited XDF, bulk definition transformations, circular reference detection, compact `skip_serializing_if` schemas, precompiled `CompiledScaling` AST equations (`!&`/`!|`), interpolation, and smoothing math. |
| `crates/kivi-scanner` | **Blind Auto V3** (`blind_v3`, `PreparedMapClassifier` rulepacks, custom trainer), `blind_v2` structural map/curve/Denso RH850/SH discovery, `code_xref` architecture priors, limiter/DTC scanners, 16-bit window scanner, heuristic detector, signature scripts, and stock ROM index. |
| `crates/kivi-checksum` | Multi-OEM checksum verification/repair, XDF checksum evaluator (`PLUGINMODULEID`/`FILENAME` + legacy aliases), and declarative JSON checksum plugins. |
| `crates/kivi-diff` | Address-gated firmware binary diff engine across raw BIN, Intel HEX, S-Record, and VBF images. |
| `crates/kivi-formats` | VBF, multi-region sparse Intel HEX/S-Record containers, BMW `.0pa` (`0x10` header), Honda `.rwd` inspection, `.ols` export/import, and GM E92 RLE compression codecs. |
| `crates/kivi-physics` & `crates/kivi-telemetry` | Engine/injector/VE calculators, OBD/CAN correlation, `.adx` telemetry/script/framer engine, histogram hit tracing, and Auto-Tune recommendation filtering. |
| `crates/kivi-project` & `crates/kivi-protocol` | Project workspace serialization, read-only OBD-II codec/session state machine, Speeduino/MegaSquirt INI serial driver, and CSV datalog playback. |
| `crates/kivi-flashing` & `crates/kivi-j2534-bridge` | Unified `Device` / `KernelSession` pipeline, J2534 FFI + 32-bit IPC bridge executable, OpenPort 2.0 USB-CDC, ELM327, DoIP, TP 2.0, SocketCAN, Bus Flight Recorder, differential flash safety gates, Write Lock, and fail-closed OEM Seed-Key registry (`12/12` `verified_for_live_hardware: false`). |

## Development

<p align="justify">Prerequisites: <strong>Node.js 24+</strong> (or Node 22.18+ for native TypeScript test execution) and the <strong>Rust stable</strong> toolchain. On Linux, desktop Tauri builds also require the GTK/WebKit system packages listed in the <a href="docs/guides/building-and-packaging.md">Building and Packaging Guide</a>.</p>

```bash
# 1. Install frontend dependencies
npm ci

# 2. Run browser preview (Vite dev server)
npm run dev

# 3. Verify Rust workspace & native hardware/protocol crates
# Note: only the protected frozen baseline files (`ecu_fingerprint.rs`, `rom_identity.rs`) retain two advisory Clippy items alongside three Cargo manifest advisories; all other Rust modules run warning-free under `--lib --bins`.
cargo clippy --workspace --lib --bins
cargo test -p kivi-core -p kivi-defs -p kivi-checksum -p kivi-formats -p kivi-telemetry -p kivi-flashing -p kivi-protocol -p kivi-j2534-bridge -p kivituner

# 4. Verify frontend types, unit tests, and production bundle
npx tsc --noEmit
npm test
npm run build

# 5. Build native desktop installer on current host OS
npx --yes @tauri-apps/cli@2 build
```

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `F1` / `Ctrl+K` | Keyboard Shortcuts modal / Command Palette |
| `Ctrl+O` / `Ctrl+D` | Open ROM image / Load definition file |
| `Ctrl+S` / `Ctrl+Shift+S` | Save ROM / Save As |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo edit |
| `Ctrl+F` / `Ctrl+B` / `Ctrl+\` | Discovery Scanner / Binary Diff / Split 3D view |
| `Arrows` / `Shift+Arrows` / `Enter` | Move grid cursor, extend selection, edit cell |
| `+` / `-` / `=` / `%` / `*` | Step cell values, set constant, or scale selection |
| `S` / `I` / `H` / `V` | Smooth 3x3 / Bilinear, Horizontal, Vertical interpolate |
| `Backspace` / `Delete` | Revert selected cells to stock baseline |

> On macOS, `Ctrl` / `Alt` primary combinations automatically map to `Cmd` (`⌘`) / `Option` (`⌥`) via `keyboardPlatform.ts` (including inside `ShortcutsModal` and `How to Use`).

## Documentation

| Document | Contents |
|---|---|
| [Getting Started Guide](docs/guides/getting-started.md) | End-to-end ROM opening, definition loading, discovery scanning, table editing, diffing, checksums, and saving. |
| [Maintenance, Performance & Enhancement Guide](docs/guides/maintenance-and-enhancement.md) | Clean-room ROM/container extraction (`Mini-Ghidra`), Blind Auto V3 testing, GPUI/Rune/egui performance architecture, future-code guardrails, and cross-OS idle memory trimming reference. |
| [Tauri Enhancement Blueprint (`wry` / Slint / Rune)](docs/guides/tauri-enhancement-from-rune-and-slint.md) | Architecture blueprint covering `MemoryMap` 4 KiB CoW paging, `dirty_ranges`, `wry` WebView memory controls, ZRC, canvas `0x0` lifecycle, and virtualization. |
| [Checksum Engines & JSON Plugins](docs/guides/checksum-plugins.md) | `56` OEM checksum algorithms (`Full` / `Partial` / `Experimental` tiers) and declarative JSON custom checksum plugin schema. |
| [ECU Sign-Off Matrix, V3 Benchmarks & Sync Audit](docs/guides/ecu-signoff-and-capabilities.md) | English OEM sign-off matrix, Blind Auto V3 uncapped benchmarks (`128 KiB–8 MiB`), EcuFlash audit, and UI-to-Backend sync status. |
| [Blind Auto V3 Cross-Brand Benchmark Report](docs/guides/blind-v3-cross-brand-benchmark-report.md) | Latest Blind Auto V3 held-out scorecard, 14-ECU `.bin + .xdf` Map Explorer verification, `.kp`/`.a2l`/XDF parser results, and post-fix accuracy notes. |
| [Design System & Workspace Architecture](DESIGN.md) | Visual tokens (Carbon Dark / Lab Light AA ratios), single-owner shell, and store concurrency model. |
| [Drivers and Hardware Interfaces](docs/hardware/drivers-and-interfaces.md) | OS vs built-in vs vendor J2534 drivers, Linux `udev` / SocketCAN, Win64 32-bit bridge, and troubleshooting. |
| [Building and Packaging Installers](docs/guides/building-and-packaging.md) | 5-target GitHub Actions release matrix, local Windows/Linux/macOS build commands, and CI cache/CLI setup. |
| [Release Process](docs/guides/releasing.md) | Version-bump checklist across workspace manifests, tagged auto-publish flow, and manual draft workflow runs. |
| [Repository Source-Size Inventory](docs/guides/large-files-inventory.md) | Tracks the `<= 1,500` lines-per-file modularity budget across `src/`, `src-tauri/src/`, and `crates/`. |
| [Hardware Bench Validation Guide](docs/guides/hardware-bench-validation.md) | Mandatory stock-first read/diff/checksum/verify checklist and bench power supply bounds. |
| [Seed-Key Security Audit & Validation Roadmap](docs/security/seed-key-audit/SEED_KEY_COMPREHENSIVE_AUDIT.md) | Engine-by-engine Seed-Key (`SecurityAccess`) audit, trust boundaries, offline KAT ledger, and physical bench sign-off prerequisites (`0/12` live-verified). |
| [Gap Closure & Verification Report (`v0.1.8`)](docs/audits/GAP_CLOSURE_AND_VERIFICATION_REPORT.md) | Waves 0–5 closure log, IPC allowlist (`290` commands), Z-histogram Rust unification, session/Blind review persistence, and `--release` corpus benchmarks. |
| [Platform, Hardware Bench & Release Decision (`v0.1.8`)](docs/audits/PLATFORM_HARDWARE_AND_RELEASE_DECISION.md) | Cross-OS build/verification boundaries, `0/17` hardware targets, `0/12` Seed-Key guards, open items register, and release gate decision. |
| [Comprehensive Quality & Remediation Report (`v0.1.7`)](docs/report/quality/KIVITUNER_COMPREHENSIVE_REMEDIATION_REPORT.md) | Historical `v0.1.7` Waves 0–6 remediation summary, CI/corpus regression ledger, XDF parity, Stage 9 benchmarks, and safety verification. |
| [OBD-II Serial Compatibility Matrix](docs/hardware/obd_serial_compatibility.md) | ELM327 / STN compatibility matrix, PID decoding rules, and physical acceptance test protocol. |
| [Contributing Guide](CONTRIBUTING.md) | Development prerequisites, required Rust and TypeScript test suite commands, and engineering invariants. |
| [Changelog](CHANGELOG.md) | Version history and release summary starting from `v0.1.0`. |

## Safety Notice

<p align="justify">Automated software tests validate protocol encoding, offline seed-key math/bounds, checksum repair, and safety interlocks against mock transports and offline ECU binary fixtures — <strong>NOT physical silicon on real vehicles</strong>. All <code>12 / 12</code> Seed-Key algorithms remain <code>verified_for_live_hardware: false</code> (not physically hardware-tested, with live ECU writes fail-closed blocked). Always verify voltage with a stabilized <code>12.6 V</code> to <code>13.8 V</code> bench supply (<code>&gt;= 10 A</code>), capture and hash a stock ECU readback before making edits, run checksum verification prior to flashing, and follow the <a href="docs/guides/hardware-bench-validation.md">Hardware Bench Validation Guide</a>. Hardware operations remain the operator's responsibility.</p>

## License

Released under the [GNU General Public License v3.0 or later (`GPL-3.0-or-later`)](LICENSE). Prior releases (`v0.1.0`–`v0.1.3`) remain available under their original MIT terms; adapted permissive components retain their original MIT / 0BSD copyright notices in their respective source headers.
