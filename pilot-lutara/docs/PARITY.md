# Tauri to Lutara parity inventory

Reference UI is the v0.1.16 React source at `f255118` (`306` Tauri commands,
`228` non-test `.ts/.tsx` files, `337` bridge exports per
`docs/audits/FEATURE_INTEGRATION_MATRIX.md`), plus the
[production user guide](../../docs/guides/how-to-use-id/README.md) and
[UI_AUDIT_INVENTORY.md](UI_AUDIT_INVENTORY.md).

## Canonical Full-Application Parity Matrix (Post-Stage D/E/F/I/M/Q)

Allowed statuses: `COMPLETE`, `PARTIAL`, `MISSING`, `CANDIDATE-QUALIFIED`, `BLOCKED`, `NOT RUN`, `DEFERRED`.
Updated after official **`crates.io` `lutara = "=0.1.0-dev.10"`** promotion (zero `[patch.crates-io]`, zero hardware/network crates). The dependency-only update leaves the parity classifications unchanged. All `3` Lutara framework feedback items (`FB-1`, `FB-2`, `FB-3`) are now adopted on published `0.1.0-dev.8` (`29 COMPLETE, 0 PARTIAL, 2 BLOCKED, 1 DEFERRED`), while physical desktop/input/multi-monitor/macOS/Windows/hardware/packaging gates remain explicitly open.

| Feature ID | Tauri Ref | Native Ref (`pilot-lutara/src/`) | Functional Requirements | Visual Requirements | Backend Deps | Test Coverage | Status | Known Limitations | Missing Work |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `PAR-01` Main shell & layout | `App.tsx`, `AppWorkspaceDrawers.tsx`, `ActivityRail.tsx`, `StatusBar.tsx` | `shell/chrome.rs`, `shell/mod.rs`, `views.rs` | Rail, resizable Explorer/Inspector/Scanner docks, status bar, layout reset | Dark/Light, `640x480`..`1920x1080`, HiDPI, WCAG AA `border_strong` | `lutara = "=0.1.0-dev.8"` | `tests.rs`, `workspace_tests.rs`, `theme::tests` | `COMPLETE` | Owner visual sign-off pending; `5/5` + `8s` Xvfb `windowclose` fixed on `0.1.0-dev.8` | Physical desktop & owner review |
| `PAR-02` Menus & command palette | `KiviMenuBar.tsx`, `CommandPalette.tsx`, `nativeMenuBridge.ts` | `shell/menus.rs`, `modals/palette.rs`, `app/menu_commands.rs` | 7 menu groups, compact menu, searchable palette, Preferences entry, Escape close | Borderless flyouts, trailing shortcut keys | `lutara` Overlay/Button | `tests.rs`, `parity_workflows_tests.rs` | `COMPLETE` | Global macOS native menu bar (`NSMenu`) awaits Lutara Batch 2 | Track under Lutara Batch 2 |
| `PAR-03` Project lifecycle (`.kiviproj`) | `project.rs`, `mapSessionProjectSlice.ts` | `project_bundle.rs`, `app/domain_actions.rs`, `panels.rs` | v1 manifest load/save, base64 ROM, `base_address`, commits, savepoints, annotations, atomic write | Inspector project controls | `kivi-project::{delta, savepoints}` | `domain_parity_tests.rs`, `parity_workflows_tests.rs` | `COMPLETE` | None for offline scope | Maintain regression tests |
| `PAR-04` Multi-ROM workflows | `WorkspaceTabBar.tsx`, `rom_session_lifecycle.rs` | `app/file_actions.rs`, `shell/chrome.rs` | Multi-tab ROM strip, per-doc view state, unsaved-change guard (`Save As & Continue`) | Active cyan underline, dirty marker | `DocumentSession` | `workspace_tests.rs`, `interaction_tests.rs` | `COMPLETE` | `FB-2` placement API adopted; physical multi-monitor validation open | Physical multi-monitor gate |
| `PAR-05` File import/export | `formats.rs`, `definitions.rs`, `smart_import.rs` | `file_workflow.rs`, `formats_import.rs`, `hex_srec.rs`, `xdf_import.rs`, `modals/file_dialog.rs` | BIN/HEX/SREC/XDF/XML/INI/CSV/JSON/A2L/KP/DAMOS/OLS/KIVIPROJ/VBF/FRF/SGO/ODX + Smart Open + Save As | Dropzone, progress, error banner | `kivi-core`, `kivi-defs`, `kivi-scanner`, `kivi-formats` | `file_workflow_tests.rs`, `domain_parity_tests.rs`, `parity_workflows_tests.rs` | `COMPLETE` | Encrypted `.frf` decryption intentionally deferred | Physical OS file drop gate |
| `PAR-06` Calibration maps (2D/1D) | `HeatmapTable.tsx`, `CurveProfileChart.tsx`, `useMapMatrix.ts` | `matrix.rs`, `app/edit_actions.rs`, `offline_tools.rs` | Virtualized heatmap, Eng/RawDec/RawHex/Delta/PctDelta, edit/smooth/interp, TSV clipboard | Thermal/Classic/Spectrum/Mono, legend, amber deltas, compact/fit toggles | `kivi-defs::{expr, map_ops, smoothing}` | `edit_tests.rs`, `parity_workflows_tests.rs` | `COMPLETE` | None for offline scope | Maintain regression tests |
| `PAR-07` Scalar & flag editing | `ScalarFlagEditor.tsx` | `scalar.rs`, `app/edit_actions.rs` | 1x1 value edit, 16-bit bitmask toggles, undoable | Compact toggle matrix | `DocumentSession` | `edit_tests.rs` | `COMPLETE` | None for offline scope | Maintain regression tests |
| `PAR-08` Axis editing | `AxisEditor`, `rom_matrix_codec.rs` | `matrix.rs`, `document.rs`, `app/parity_actions.rs` | Edit ROM-backed X/Y breakpoints with strict monotonicity check and undo | Inline axis selector & `Set BP` bar (hidden `< 640px`) | `kivi-defs`, `DocumentSession` | `parity_workflows_tests.rs` | `COMPLETE` | Non-ROM axes stay read-only | Maintain regression tests |
| `PAR-09` Hex editor | `HexdumpView.tsx`, `window_io/mod.rs` | `hex_tools.rs`, `views.rs`, `app/edit_actions.rs` | Lazy bounded read, BE/LE word edit, goto, search, diff highlight, copy | Aligned hex/ASCII (`JetBrains Mono` via `FB-1`), compact Data Inspector `< 780px` | `lutara::HexView`, `DocumentSession` | `edit_tests.rs`, `tests.rs`, `workspace_tests.rs` | `COMPLETE` | None for offline scope (owner visual sign-off pending) | Owner visual review |
| `PAR-10` Waveform viewer | `KiviWaveform.tsx` | `waveform.rs` | Min/max peak bins, zoom, pan, pinch, changed-range overlay | Live amber delta markers, direct `rect` bars | `lutara` scene, `DocumentSession` | `tests.rs`, `workspace_tests.rs` | `COMPLETE` | Physical touch/trackpad hardware untested | Physical input gate |
| `PAR-11` 3D visualization | `Surface3DView.tsx` | `surface3d/` (`nonplanar.rs`, `render.rs`) | Drag orbit, pan, wheel zoom, vertex pick, ghost wireframe, skirt walls | Nonplanar `12x16` VE dome, Split/Full/Pop-Out 3D, separated corner ticks | `lutara` custom canvas | `tests.rs`, `surface3d::nonplanar::tests` | `COMPLETE` | CPU software path only (no GPU shader offload) | Owner visual review |
| `PAR-12` Memory map | `RomMemoryMapView.tsx` | `memory_map.rs`, `app/parity_actions.rs` | Dynamic bounded-sampled 8x8 swatches (`64 KiB..64 MiB`), enabled `Re-analyze` | Vivid region colors, Hex/Wave jumps | `DocumentSession` | `workspace_tests.rs`, `parity_workflows_tests.rs` | `COMPLETE` | None for offline scope | Maintain regression tests |
| `PAR-13` Search & navigation | `MapTreeSidebar.tsx`, `MapExplorerFiltersPopover.tsx` | `search_index.rs`, `panels.rs`, `modals/map_props.rs` | Precomputed `DefinitionIndex`, `lutara::List` virtualization (`10k` maps), filters, `+ New Map` | Left-aligned tree, `*n` dirty badges | `DefinitionIndex` | `file_workflow_tests.rs`, `workspace_tests.rs` | `COMPLETE` | None for offline scope | Maintain regression tests |
| `PAR-14` Map scanner | `BlindScanTab.tsx`, `ScannerDrawer.tsx`, `scanner_v3.rs` | `scanner_engine.rs`, `panels.rs`, `modals/workbench.rs` | Bounded 2-thread pool, Blind V3/Heuristics/16-bit Win, timeout, deterministic sort, cancel, Add Map | Confidence badges, progress status, unclipped empty text | `kivi-scanner` | `domain_parity_tests.rs` | `COMPLETE` | 3 corpus tests `#[ignore]` on `fix/kivi-scanner-portable-tests` (`50b264e`) | Maintain regression tests |
| `PAR-15` BIN diff | `BinDiffModal.tsx`, `analysis.rs` | `domain_diff.rs`, `modals/bindiff.rs` | `kivi-diff` classification, Session/Donor/Doc compare, address check | Regional cluster table, jump offsets | `kivi-diff` | `domain_parity_tests.rs` | `COMPLETE` | None for offline scope | Owner visual review |
| `PAR-16` Multi-ROM compare | `MultiRomCompareModal.tsx` | `modals/multi_rom.rs`, `modals/workbench.rs`, `app/domain_actions.rs` | Multi-ROM comparison + Similarity migration tab wired to domain logic | Side-by-side summary | `kivi-diff` | `domain_parity_tests.rs`, `parity_workflows_tests.rs` | `COMPLETE` | None for offline scope | Owner visual review |
| `PAR-17` Checksums & offline repair | `ChecksumsTab.tsx`, `ExportChecksumModal.tsx`, `ecu_tools.rs` | `checksum_engine.rs`, `modals/workbench.rs`, `panels.rs`, `hash_worker.rs` | XDF + multi-ECU + full OEM registry (`66` engines) verify; two-step arm/confirm shadow repair | Coverage badges, `CRC (edited)` amber pill, `CRC PENDING` freshness | `kivi-checksum::{xdf_checksum, multi_ecu, oem::registry}` | `domain_parity_tests.rs`, `parity_workflows_tests.rs`, `hash_worker::tests` | `COMPLETE` | Shadow RAM only; never writes ECU | Maintain regression tests |
| `PAR-18` Checkpoints / savepoints | `InspectorProjectTools.tsx`, `savepoints.rs` | `project_bundle.rs`, `app/domain_actions.rs` | Delta commits + named `SavepointManager` snapshots + map annotations | Checkpoint list & checkout buttons | `kivi-project::{delta, savepoints}` | `domain_parity_tests.rs`, `parity_workflows_tests.rs` | `COMPLETE` | None for offline scope | Maintain regression tests |
| `PAR-19` Undo / redo | `undo_history.rs`, `useAppDocumentActions.ts` | `document_undo.rs`, `document.rs` | Bounded 256-depth/16 MiB CoW undo/redo, deferred hashing (`> 256 KiB`), `flat_cache_b=0` | Toolbar/menu enable state + `Ctrl+Z`/`Ctrl+Y` | `kivi-core::undo_history` | `edit_tests.rs`, `reliability_tests.rs` | `COMPLETE` | Restart session undo stays in-memory only | Documented offline scope |
| `PAR-20` Workspace persistence | `useWorkspacePersistence.ts`, `workspace_session.rs` | `workspace_persist.rs`, `modals/preferences.rs` | Versioned config, layout widths, split ratios, palette, display mode, recents, window positions, corrupt recovery | Restored on launch | `std::fs` atomic temp write + `FB-2` | `workspace_tests.rs`, `parity_workflows_tests.rs` | `COMPLETE` | Wayland intentionally ignores absolute client coordinates | Physical multi-monitor gate |
| `PAR-21` Toolkits & calculators | `ToolkitModal`, `toolkit.rs` | `modals/toolkit.rs`, `app/toolkit_math.rs` | 12-tab engineering calculators backed by `kivi-physics` | Dense input/output layout | `kivi-physics` | `domain_parity_tests.rs` | `COMPLETE` | `motorsport`/`stage2`/`supercar` unused in Tauri too | Maintain regression tests |
| `PAR-22` Telemetry replay | `TelemetryDevPanel.tsx`, `SupercarCluster.tsx` | `modals/telemetry.rs`, `modals/telemetry_canvas.rs`, `hw_sim.rs` | Offline replay buffer, 3-col supercar cluster, scenario switch, simulated bus connect/disconnect | `SIM BUS`/`REPLAY`/`"Disconnect"`, RPM/AFR/time ticks | Deterministic replay + `hw_sim` | `tests.rs`, `hw_sim_tests.rs`, `interaction_tests.rs` | `COMPLETE` | Simulator bus only; physical serial/CAN blocked (`6B-6B`) | Physical transport gate (`6B-6B`) |
| `PAR-23` Diagnostics | `FlashDiagnosticsSection.tsx`, `dtcController.ts` | `modals/flash.rs`, `hw_sim.rs` | OBD2/UDS/Moto/Terminal simulator read-only queries + write/security SID (`0x27`) firewall | Section toggle, response log | `hw_sim`; physical blocked | `hw_sim_tests.rs` | `COMPLETE` | Simulator only; physical diagnostics blocked (`6B-6B`) | Physical transport gate (`6B-6B`) |
| `PAR-24` Reverse-engineering tools | `EcuToolsTab.tsx`, `SimilarMapsTab.tsx`, `CatalogueModal.tsx` | `offline_tools.rs`, `modals/workbench.rs`, `modals/catalogue.rs` | `ecu_fingerprint`, `dtc_table_scan`, ISO 3779 VIN, `similar_maps`/`auto_port`, JEDEC lookup | Tabbed Workbench & Catalogue | `kivi-scanner`, `kivi-core::flash_target` | `parity_workflows_tests.rs` | `COMPLETE` | None for offline scope | Maintain regression tests |
| `PAR-25` Settings & preferences | `SettingsModal`, theme store | `modals/preferences.rs`, `workspace_persist.rs` | Theme, default palette, display mode, confirm repair, prune recents, reset layout | Centered dialog, real persistence (Dark/Light verified) | `workspace_persist.rs` | `parity_workflows_tests.rs` | `COMPLETE` | None for offline scope | Owner visual review |
| `PAR-26` Notifications / toasts | Status banners / toast store | `shell/chrome.rs`, `app/state.rs` | Dismissible bounded severity banner (`Info`/`Success`/`Warning`/`Error`) | Compact non-intrusive chrome strip | App state | `parity_workflows_tests.rs` | `COMPLETE` | None for offline scope | Maintain regression tests |
| `PAR-27` Keyboard shortcuts | `ShortcutsModal`, global key handlers | `windows.rs`, `app/edit_actions.rs`, `app/parity_actions.rs` | Unified `ShortcutMap` (`Ctrl/Cmd+O/Shift+O/S/Shift+S/K/B/F/Comma`, `F1`, `Escape`, Undo/Redo) without stealing input focus | Keycaps in menus & Shortcuts modal | `lutara` `ShortcutMap` + `ui.take_command_shortcut()` (`FB-3`) | `edit_tests.rs`, `parity_workflows_tests.rs`, `workspace_tests.rs` | `COMPLETE` | Physical macOS `Cmd` / Windows `Ctrl` key delivery open | Physical desktop key gate |
| `PAR-28` Additional windows & dialogs | `12` `ToolWindowKind`, `DetachedWorkspaceWindow.tsx`, `MapPropertiesModal.tsx` | `windows.rs`, `modals/*.rs` | 16 `CpuWindow`s, 3 detached views, `run_cpu_windows_with_placement` + `ui.window_position()`, editable Map Properties & New Map, live offline `VeAutoTuneEngine` | Centered borderless dialogs, Dark/Light | `lutara::run_cpu_windows_with_placement`, `kivi-physics::autotune` (`FB-2`) | `tests.rs`, `parity_workflows_tests.rs`, `workspace_tests.rs` | `COMPLETE` | Physical multi-monitor placement open (Wayland ignores absolute coords) | Physical multi-monitor gate |
| `PAR-29` Hardware configuration views | `FlashPanel.tsx`, `HardwareMatrix` | `modals/flash.rs`, `hw_sim.rs` | Simulator bench config, fault injection, target/safety inspection, compact `J2534 (Locked)` control | `SIMULATOR ONLY · PHYSICAL HW BLOCKED` | `hw_sim.rs`, `kivi-core::{sector, flash_target}` | `hw_sim_tests.rs`, `tests.rs` | `COMPLETE` | Simulator only; physical device selection blocked (`6B-6B`) | Physical transport gate (`6B-6B`) |
| `PAR-30` Connection management | `useFlashTransportHandlers.ts`, `kivi-protocol` | `hw_sim.rs` | Simulated connect/disconnect/timeout/cancel/fault transitions; physical blocked | Live state badge, cancel button | `hw_sim.rs` (zero `tokio`/`serialport`) | `hw_sim_tests.rs` | `BLOCKED` | Phase `6B-6A` simulator complete; physical J2534/CAN/BLE/Serial remains blocked (`6B-6B`) | Explicit `6B-6B` safety approval |
| `PAR-31` Flashing-related workflows | `FlashReadWriteTab.tsx`, `kivi-flashing::flash_safety` | `modals/flash.rs`, `hw_sim.rs` | Dry-run sector plan + safety policy + redacted `.ASC`/`.JSONL` flight recorder; write hard-blocked | Locked write controls, policy checklist | `kivi-core::sector`, `hw_sim.rs` | `edit_tests.rs`, `hw_sim_tests.rs` | `BLOCKED` | Phase `6B-6A` dry-run/recorder complete; live flashing/writes forbidden (`6B-6C`) | Explicit `6B-6C` safety approval |
| `PAR-32` Update & distribution | `UpdateModal.tsx`, `updater.rs` | `modals/updater.rs`, `updater_model.rs`, `docs/PACKAGING_AND_ROLLBACK.md` | Offline JSON manifest validator (`64 KiB` limit, SHA-256 + Ed25519 hex + downgrade guard); online check disabled | Honest offline message, verified banner (`31`) | `updater_model.rs` (zero network) | `updater_model::tests`, `interaction_tests.rs` | `DEFERRED` | Auto-update download/install deferred until Phase `6C` packaging approval | Phase `6C` authorization |

Note on Lutara framework feedback items (now PUBLISHED in `crates.io` `lutara = "=0.1.0-dev.8"`, `main` @ `7e822d4`, tag `v0.1.0-dev.8`, adopted in `pilot-lutara`):
- `FB-1` (`DataGrid::font_family`, `HexView::font_family`, `Overlay::{hide_chevron, min_width}` keeping `GridStyle`/`HexStyle` `0.1.0-dev.7` literal-compatible): `ADOPTED` (`matrix.rs`, `hex_tools.rs`, `workspace_tests.rs`, `78/78` PASS; `JetBrains Mono` visual diff inspected).
- `FB-2` (`Ui::window_position`, `MonitorWorkArea`, overflow-safe `sanitize_window_position`, `WindowPlacement::sanitize_for_monitors`, `run_cpu/gpu_windows_with_placement`): `ADOPTED` (`workspace_persist.rs`, `app/mod.rs`, `app/file_actions.rs`, `windows.rs`; physical multi-monitor placement open; Wayland intentionally ignores absolute coordinates).
- `FB-3` (`ShortcutChord` `3 B`, `ShortcutMap`, focus/IME/modal priority, window isolation, `map_shortcut_chord`, exact-once `Key::Undo`/`Key::Redo`, zero `Input::Paste` duplication): `ADOPTED` (`windows.rs`, `app/parity_actions.rs`, `app/edit_actions.rs`; physical macOS/Windows key delivery open).

## Three-Layer Final Migration Qualification Summary (`383fa73`..`e94242e`)

Distinguishes implementation completeness from offline/simulated qualification and physical hardware/production readiness:

| Group | Categories | Layer 1: Implementation Parity | Layer 2: Offline / Simulated Qualification | Layer 3: Physical Hardware / Production Qualification |
| --- | --- | --- | --- | --- |
| Core Workspace, Editing, Visualization & Tools | `PAR-01`..`PAR-21`, `PAR-24`..`PAR-28` (`26` categories) | `COMPLETE` | `VERIFIED` (`82/82` default, `86/86` `hardware-sim-backend`, Xvfb lifecycle `rc=0`) | `NOT RUN` (physical Wayland/DRI3/touch/IME/multi-monitor/Windows/macOS desktop & owner sign-off pending) |
| Hardware Verification Matrix, Sim Connections & Sim Flash Workflow | `PAR-22`, `PAR-23`, `PAR-29`, `PAR-30`, `PAR-31` (`5` categories) | `COMPLETE` (sim + optional `kivi-flashing` `hw_backend.rs` + `hw_workflow.rs`) | `VERIFIED` (`hw_sim_tests`, `hw_backend::tests`, `MockDevice`/`MockKernelSession`, fault injection, journal, redacted `.ASC`/`.JSONL` + CSV datalogger) | `BLOCKED` (all `kivi-flashing` targets `ExperimentalUntested`, write-locked; physical ECU/J2534/flashing/`0x27`/`0x2F` disabled) |
| Updater & Distribution | `PAR-32` (`1` category) | `COMPLETE` (real Ed25519 Minisign via `minisign-verify 0.3.0`, OS config paths) | `VERIFIED` (synthetic `TEST-ONLY` keypair; fail-closed negative tests) | `DEFERRED` (production signing key, CDN, signed OS installers, Windows `mingw-w64`/MSVC build, macOS `dispatch 0.2.0` fix) |

---

## Historical Phase Summaries (Preserved)

Reference UI is the v0.1.16 React source at `f255118` plus the
[production user guide](../../docs/guides/how-to-use-id/README.md).
The 6B-0 evidence distinguishes a fresh Chromium capture of that frontend,
retained guide captures, and new native Lutara captures. Browser mode and
the native fixture have different data and desktop capabilities.

| Production owner | Native strategy | 6B-0 coverage and remaining work |
| --- | --- | --- |
| `KiviMenuBar`, `WindowTrafficLights`, native menu bridge | Styled `Row::menu_bar` + `Overlay` and native OS window frame | Seven groups and compact nested menu. Read-only commands, keyboard routing and Escape. Global macOS menus, traffic lights and native frame behavior remain platform gates. |
| `WorkspaceTabBar`, `useWorkspaceTabsStore` | Composed `Row::tabs` + application enum | One known synthetic ROM. Overview, Maps, Hex and Replay are tabbed. Pinning, detachable tabs, user files and multidocument restore remain open. |
| `ActivityRail`, `AppWorkspaceDrawers` | Compact buttons + responsive panel composition | Explorer, Hex, Replay and Inspector. Native rail uses labeled text. Dragging, separate Scanner/Workbench drawers and a command palette remain application work. |
| `MapTreeSidebar`, `MapExplorerFiltersPopover` | Composed explorer and keyed definition metadata | Real synthetic definitions, offsets and navigation. Search, tree expansion, filters, definition import and candidate workflows are deferred. |
| `InspectorSidebar`, `StatusBar` | Composed inspection panel + `Row::status_bar` | ROM size, computed CRC, fixture differences and disconnected read-only state. Versioning, checksum repair, live connection and undo/redo remain gated. |
| `WorkspaceViewport`, `HeatmapTable`, `Surface3DView` | Styled `DataGrid` with existing pull adapter | Read-only cell data and deltas, selectable virtualized grid. The existing flattened map-cell representation does not match the browser's full matrix editor, split modes or 3D view. |
| `HexdumpView` | Styled `HexView` | Aligned bounded hex/ASCII, address, highlights and selection. At narrow widths ASCII can fold away. Data Inspector formats, search, cross-navigation and byte editing remain open. |
| `KiviWaveform`, Telemetry modal and telemetry store | Lutara line and heatmap views | Existing deterministic replay and cell activity. No live acquisition or calibration write proposals. |
| `AppSecondaryModals`, `CommandPalette`, status banners | Native `Overlay::dialog`, dropdowns and existing status tokens | Read-only scope dialog, close/Escape, disabled unavailable commands. Production command search, workflow dialogs, notifications, loading and errors remain open where the underlying native workflow is absent. |
| File/project/definition workflows and hardware tools | Deferred domain workflows | Real production Tauri remains the operational entry point. Native makes no file import, repair, device, or flash operations available. |
| Theme store and CSS | Typed kiviTuner theme | Dark/light toggle, retained for the process. Persisted theme and matching font/label styles remain to qualify. |
| Contextual menus and tooltips | Existing Lutara components | The production view-specific actions and keyboard shortcuts require app wiring. The pilot only exposes actions it implements. |

Source paths are under [`src/components`](../../src/components),
[`src/App.tsx`](../../src/App.tsx), [`src/stores`](../../src/stores) and
[`src/styles`](../../src/styles). Component colors and optical rendering stay
behind the published Lutara facade.


## Phase 6B-0B follow-through

| Surface | Qualified scope and differences |
| --- | --- |
| Chrome and rail | Compact menu palette, application version, CRC and delta indicators, and icon rail. Native window decorations remain OS-owned. Top-menu hover switching and the production command palette are open. |
| Explorer and tabs | Empty, ROM-only and ROM-plus-definitions states. Live search, category filter, collapsible groups, selected metadata, open and close of view tabs. One fixture document. |
| Matrix | Virtualized selection by row and column, stock and comparison, raw and engineering units. Ordinal axes follow the fixture. Live calibration edits and advanced axis workflows are gated. |
| Hex | Same stock ROM at offset 0x0400, 8-bit initial display and 16-byte pitch. Goto, hex search, BE/LE interpretation, type selection, ASCII, diff, range and ROM ruler. Visible row count depends on chrome and row height. Decimal applies to interpreted numeric readout. |
| Waveform | Same ROM, range 0–1024 and 8-bit initial interpretation. Uses min/max bins for peaks, with 16-bit BE, pan, zoom and ROM map. Production path drawing, direct plot manipulation and split views differ. |
| Platform/reference | React runtime captures are valid comparison inputs. The desktop Tauri probe produced black pixels in both root and correct-window captures. |

## Phase 6B-0C full UI coverage

See [UI_AUDIT_INVENTORY.md](UI_AUDIT_INVENTORY.md) for the complete surface-by-surface mapping across all `92` `.tsx` files, `12` tool windows, and menu entries. Key upgrades over 6B-0B:

| Surface | 6B-0C status (read-only pilot) |
| --- | --- |
| Workspace modes | Recessed `k.bg` Viewbar pill tray with icons across `2D Table`, `Split 3D` (horizontal side-by-side with draggable `split_3d_handle`, stacked below `760px`), `Split Wave` (vertical with draggable `split_wave_handle`), `Full Waveform` (`Pitch - 16 +`, `[Select|Pan]` drag-pan, wheel zoom, centered square icon buttons), `Full 3D` (real drag orbit, free pan, wheel zoom, click-to-pick vertex with cyan needle & readout pill, camera-aware calibration cage, Lambertian shading, CAD skirt walls, Base ROM ghost wireframe, Camera & Options popovers, zoom/reset capsule), `Memory Map` (vivid 8x8 segment swatches, disabled `Re-analyze`, icons on `Hex`/`Wave`). |
| Matrix & scalar | Real X/Y engineering axes (`kPa/RPM`), `1D` curve profile chart, `1x1` scalar + decoded `16-bit` bitmask grid, `Compare`, `Thermal`/`Spectrum`/`Mono` palettes, keyboard shortcut keycaps. |
| Chrome & tabs | Unified `k.surface` top chrome (`menu_bar` + `rom_strip` + `tab_bar`) with zero inner horizontal dividers; only 2 horizontal hairline `Separator`s on desktop (3 on compact) plus single vertical dividers around rail/explorer/dock. `rom_strip` matches `WorkspaceTabBar.tsx` (active ROM card + `2px` cyan underline + left-grouped `+ Open ROM`). `tab_bar` shows view icons, active `k.bg` + `1px k.border` + `2px` cyan/amber underline, genuinely borderless inactive tabs (`border: Some(bg)`), integrated `pin`/`x`, right-aligned `Split` + `Ctrl+K`. |
| Explorer & right dock | `MAP EXPLORER` borderless header + count + disabled `+`, search bar, `Filters`/`Simple`/`Adv` + working expand/collapse all, dim pills hidden in `Simple` mode, green `Verified (7/7)` banner + disabled `Re-verify`/`Unload`, left-aligned folders (cyan open / amber closed) and map rows (green verified dot + amber lock + plain right-aligned `RxC` dims, zero bordered `[2D]`/`[BIT]` chips), exclusive `Inspector` (with clickable Change Ledger) and `Map Scanner` (`Blind V3`, `Heuristics`, `16-bit Win`). |
| Menus & modals | Borderless floating flyout menus (`elevation: 14`, `TextAlign::Start`, trailing `Button::shortcut(...)`, transparent full-viewport click-catcher scrim with zero menubar dark stripe) + `17` centered borderless `Stack` modals (`elevation: 16`, `border: Some(k.surface)`, full-viewport dim scrim) covering **12/12** Tauri `ToolWindowKind` windows (`CommandPalette`, `12`-tab `Toolkit`, `BinDiff`, `6`-tab `Workbench`, `Telemetry` 3-col `SupercarCluster`, read-only `Autotune` with locked Apply, locked `Flash` + `Diagnostics`, `Catalogue`, `MapProperties`, `MultiRomCompare`, `Shortcuts`, refined `HowToUse` EN/ID with borderless inactive chapters `2..8` + diagram pins + callout cards + Glossary category filters, `About`, offline `Updater` with disabled Check Again, `SmartOpen`, `ExportChecksum`, `SessionScope`). |
| Responsive & HiDPI | Verified across `640x480`, `1280x800`, `1440x900`, `1920x1080`, and `1.0x`/`1.25x`/`1.5x`/`2.0x`. |
| Still deferred | Production disk file dialogs/save/project import, large XDF/BIN streaming index (Phase 6B-2), live ECU/serial/CAN/J2534/flashing, multi-window pop-out/docking persistence (Phase 6B-3). |

## Phase 6B-1 offline calibration editing

See [EDITING_ARCHITECTURE.md](EDITING_ARCHITECTURE.md) for ownership, CoW shadow memory, and `0.1.0-dev.6` dispatch workarounds.

| Surface | Phase 6B-1 status (offline synthetic editing) |
| --- | --- |
| Document session | Authoritative `DocumentSession` (`kivi_core::memory_map::MemoryMap` 4 KiB CoW + `UndoHistory::with_limits(256, 16 MiB)`). Clean session (`0` edited B) strictly separated from donor 119-byte fixture diff. |
| Matrix & Scalar/Flag | Editable cells (`Eng`, `RawDec`, `RawHex` two's-complement, `Delta`, `PctDelta`), `+0.25`/`-0.25`, `Bilinear`, `Smooth 3x3`, inline editor bar with full-width validation banner, interactive 16-bit `bit_toggle` switches, amber delta highlight. |
| Hex Viewer | Editable `HexView` with endian-safe BE/LE word editor (`U8`/`I8`/`U16`/`I16`/`U32`/`I32`/`F32`), live `[Orig: 0xXX]`, atomic EOF straddle rejection. |
| Cross-view sync | O(1) CoW `Arc` refresh syncs Matrix, Scalar/Flag, Hex, Waveform, 3D Surface, Inspector (`CoW Shadow` + `CHANGE LEDGER`), Explorer (`*n` badges), ROM strip, Tab bar, Status bar, and BIN Diff (`Session Edits` vs `Donor Fixture`). |
| Revert & safety | Atomic `revert_cell`, `revert_hex_range`, `revert_map`, `revert_all` (with undo-of-revert), `UnsavedChanges` modal (`Keep Editing` / `Revert & Continue` / `Discard & Continue`), active runtime `reject_hardware_write()` guard. |
| Tests & review | `32/32` `pilot-lutara` tests (12 new in `src/edit_tests.rs` covering all 14 categories), `54/54` domain tests, 14-scene `kiviTuner-Phase6B1-Editing-Review.zip` (`4.14 MiB`). |

## Phase 6B-2 large dataset & file workflows

See [FILE_WORKFLOW_ARCHITECTURE.md](FILE_WORKFLOW_ARCHITECTURE.md) for format support, validation, incremental diff/lazy checksums, and Save As safety boundaries.

| Surface | Phase 6B-2 status (offline file workflows on `=0.1.0-dev.6`) |
| --- | --- |
| Smart Open & native drop | `FileUpload::native_drop(true)` dropzone, path bar + `Up`/`Cancel`, directory browser (`4` visible rows), recent files, progress bar, clearly labeled `SYNTHETIC` presets (`64 KiB`, `1 MiB`, `4 MiB`, `16 MiB`). |
| BIN & XDF/JSON import | Bounded `256 KiB` chunked BIN loader (max `64 MiB`); `kivi_defs` XDF & kivi-JSON validation with duplicate `id`/`unique_id` tracking and `read_only = true` lock on OOB/invalid maps; A2L/OLS/KP/DAMOS explicitly deferred. |
| Async loading | Lightweight `std::thread` `AsyncFileLoader` with `AtomicBool` cancel, progress counters, and `active_job_id` stale-job discard. |
| Search & virtualization | Precomputed `DefinitionIndex` + virtualized Map Explorer (`EXPLORER_WINDOW_ROWS = 18`, fixed top `exp_pager`). `2,000`-map layout median `1.79 ms` (`241` semantic nodes). |
| Multi-document ROMs | O(1) `session` + `other_docs` swap with keyed `rom_strip` tabs, independent dirty/undo state, and `UnsavedChanges` guard. |
| Safe Offline Save As | Atomic sibling temp + `sync_all()` + `fs::rename`; refuses source overwrite even with `overwrite = true`; rejects traversal/symlinks/dirs; lazy CRC32/SHA-256 verification above `256 KiB`. |
| Tests & review | `39/39` `pilot-lutara` tests (`0` Clippy warnings), 14-scene `kiviTuner-Phase6B2-File-Workflow-Review.zip` (`4.08 MB`, SHA-256 `bd3334d3...5c313`), `9,505,488 B` stripped. |

## Phase 6B-3 six-state feature parity matrix

Explicit 6-state classification (`Implemented and verified`, `Implemented but not fully qualified`, `Partial`, `Missing`, `Deferred`, `Hardware-blocked`) as of `pilot-lutara` commit `9b25191` pinned to published `crates.io` `lutara = "=0.1.0-dev.6"`.

| Feature / Workflow | Status | Evidence & Notes |
| --- | --- | --- |
| Multi-ROM document tabs, `DocViewState`, dedup & per-ROM `x` close | Implemented and verified | `workspace_tests.rs`, scenes `02`/`03`; zero cross-doc edit leakage, `doc_switch_us = 13 us`. |
| Multi-dirty shutdown & `UnsavedChanges` guard | Implemented and verified | `Keep Editing` / `Revert & Continue` / `Discard & Continue` with accurate offline overwrite wording. |
| Continuous Map Explorer (`lutara::List`) up to `10,000` maps | Implemented and verified | `mounted_rows = 19` constant (`285` sem nodes) across `2k`/`5k`/`10k`, scenes `04`/`05`. |
| Resizable Explorer/Inspector docks & layout reset | Implemented and verified | `explorer_width` `200..=420`, `inspector_width` `240..=420`, `cmd_reset_layout`, scene `13`. |
| Workspace persistence (`schema_version = 1`) + corrupt recovery | Implemented and verified | `workspace_persist.rs` honoring `KIVITUNER_STATE_DIR`, recent `Prune` action (scene `16`). |
| Deferred undo/redo hashing + `ChecksumFreshness` | Implemented and verified | `16/32/64 MiB` undo `2 us` median, `"CRC PENDING"` / `"PENDING (Verify)"`, exact reference hash check. |
| Hardened `save_shadow_as` (ancestor symlink, hard-link `(dev, ino)`, no-clobber) | Implemented and verified | `reliability_tests.rs`, zero `unsafe`, original ROM immutable. |
| Single bounded `AsyncFileLoader` + XML depth guard (`64`) | Implemented and verified | `spawn_count == 1`, `Drop` join, `MAX_XML_NESTING_DEPTH = 64`, `64 MiB` boundary tests. |
| Calibration Matrix legend, `*N chg` footer & narrow-col min width `56 px` | Implemented and verified | Scenes `06`, `08`, `18`; zero leading-digit clipping in `Split 3D` and `800x600 @ 1.25x`. |
| Dynamic bounded-sampled Memory Map (`64 KiB..64 MiB`) | Implemented and verified | `memory_map.rs`, scene `09` (`4 MiB`). |
| Waveform live `defs` + amber `changed_ranges()` overlay | Implemented and verified | `waveform.rs`, scenes `07`, `15`. |
| `XdfValidationReport` in Map Properties & offline Telemetry Replay labels | Implemented and verified | `"ECU Telemetry Replay (Offline)"` / `"Offline Replay Buffer"`, no fake live stream. |
| 16 native `CpuWindow`s & 3 detached pop-outs (`Map2D`, `Waveform`, `Surface3D`) | Implemented but not fully qualified | Shared `Rc<RefCell<PilotApp>>`, scenes `14`/`15` lossless renders; physical multi-monitor OS window placement & drag-reorder unverified on desktop. |
| Detached OS window `(x, y)` position restoration | Missing | Not exposed by published `lutara = "=0.1.0-dev.6"` `CpuWindow` API; tracked as framework feedback. |
| Native OS file dialogs & physical drag-and-drop | Implemented but not fully qualified | Headless `Smart Open` + `FileUpload::native_drop` wired; physical Wayland/X11/Win32 OS drops open. |
| Carbon Dark / Lab Light themes across `800x600 @ 1.25x` to `1920x1080` | Implemented but not fully qualified | `47/47` tests + 18-scene `kiviTuner-Phase6B3-Professional-Workspace-Review.zip` verified technically; owner visual acceptance pending. |
| Live `DataGrid`/`HexView` `Ui::dispatch` return & `Key::{Undo, Redo}` | Implemented and verified | Shipped in published `crates.io` `lutara = "=0.1.0-dev.7"`; `pilot-lutara` (`abcf198`) consumes native `ui.take_shortcut()` and `ui.take_gesture()` (`TouchGesture::Pinch`). |
| Proprietary definition formats (`.a2l`, `.ols`, `.kp`, `.damos`), `.kiviproj` v1, & read-only containers (`.vbf`/`.frf`/`.sgo`/`.odx`) | Implemented and verified (Phase 6B-5) | See [DOMAIN_PARITY_6B5.md](DOMAIN_PARITY_6B5.md): offline importers lock OOB/invalid/unsupported maps `read_only = true`; `.kiviproj` v1 round-trips atomically; `.vbf` verifies CRC16 read-only. `.hex`/`.s19`/`.srec` and encrypted `.frf` decryption remain deferred. |
| `kivi-diff` + Multi-ROM compare, bounded `kivi-scanner` (2 threads), `kivi-physics` Toolkit, & opt-in shadow-only `kivi-checksum` repair | Implemented and verified (Phase 6B-5) | `53/53` pilot tests, `54/54` core domain tests, `0` Clippy warnings, `12.90 MiB` stripped, `5` `ldd` libs, `14,467 KiB` median PSS, `0` Xvfb idle redraws. Checksum repair mutates shadow RAM only (undoable, original ROM immutable). |
| Matched Tauri vs Lutara runtime benchmark (Phase 6B-4) | Implemented and verified (Linux Xvfb scope) | [QUALIFICATION_6B4.md](QUALIFICATION_6B4.md): `Pss` `18,087 KiB` vs `251,579 KiB` (`13.91x`), `map_ms` `57.26` vs `324.57` (`5.67x`), stripped `9.19` vs `24.45 MiB` (`2.66x`), `5` vs `169` shared libs, Rollback Drills 1 & 2 PASS. Physical composited desktop parity remains open. |
| Live ECU / J2534 / CAN / serial / flashing / autotune writes | Hardware-blocked | Actively blocked by `DocumentSession::reject_hardware_write()`; zero live device I/O. |
| Windows Console Session `1+` (`EXP-6`) & macOS Metal physical desktop | Hardware-blocked | Requires authorized physical hardware/session outside Linux CI/headless host. |

## Pre-`0.1.0-dev.8` Verification Delta (`a782d42`)

- **31-scene RGBA pixel diff vs Closure ZIP:** `30/31` scenes `0`-pixel identical; `1/31` scene changed (`31-updater-manifest-verified-dark.png`, `21,436 px`, `2.093%`, amber warning banner explicitly noting `signature NOT cryptographically verified offline; live updates disabled`).
- **Offline updater (`PAR-32`):** Uses vetted `kivi_core::hash::compute_hashes(payload_bytes).sha256` with `signature_crypto_verified: false` and `8` unit tests (tampered manifest, tampered payload, invalid signature format, channel mismatch, downgrade, unsupported project schema, oversized manifest, malformed JSON). Cryptographic signature verification and live downloads remain `DEFERRED` to Phase 6C.
- **Physical gates:** ECU/J2534/CAN/flashing remain `BLOCKED` by safety boundary; Linux DRI3/Wayland/IME/Orca, Windows Session `1+`, macOS Metal, and physical energy metering remain `NOT RUN` (Linux headless Xvfb only).

## `0.1.0-dev.8` Local Release Preflight Delta (`087b368`)

- **31-scene RGBA diff vs Closure ZIP:** **`SAME=31 CHANGED=0`** (0-pixel identical across all 31 scenes after `OnceLock` telemetry trend caching and last-doc drop fix).
- **Consumer candidate compatibility (Lutara `f61c5ea`, zero source patches):** `77/77` pilot unit tests + `dev8_fb123_consumer_behavior` (`3/3` verifying `FB-1` typography & `dev.7` literals, `FB-2` placement/DPI/off-screen recovery, `FB-3` shortcuts/focus/IME/modal/Undo-Redo/Paste) + release build + Xvfb (`WM_DELETE`, `Escape`, `5/5 xdotool windowclose`, `8s windowclose` all exit `0`, `released=True`). Committed pin stays published `=0.1.0-dev.7`.

## Cross-Platform Native Qualification Delta (`70ced94`, `56baece`)

- **Qualification labels:** `IMPLEMENTED`, `COMPILE VERIFIED`, `LINK VERIFIED`, `RUNTIME VERIFIED`, `SIMULATOR VERIFIED`, `OWNER ACCEPTANCE PENDING`, `PHYSICAL QUALIFICATION PENDING`, `BLOCKED`, `DEFERRED`.
- **Windows x64 GNU portable `.exe`:** `LINK VERIFIED`, `RUNTIME VERIFIED` (Wine 10.0 bench/PPM/Xvfb window open), `OWNER ACCEPTANCE PENDING` (native Windows 10/11 PC & SmartScreen). Unsigned MinGW-w64 GNU (`12,169,368 B`, `lutara = "=0.1.0-dev.8"`).
- **Linux x64 Type-2 `.AppImage`:** `LINK VERIFIED`, `RUNTIME VERIFIED` (direct FUSE + `3x --appimage-extract-and-run` + Xvfb `WM_DELETE_WINDOW`/`5x`/`8s` idle), `OWNER ACCEPTANCE PENDING`. Physical Wayland/DRI3/touch/IME/Orca remain open.
- **macOS arm64 / x64:** Published `lutara-platform 0.1.0-dev.8` stays `BLOCKED` (`dispatch 0.2.0`). Isolated Lutara candidate `e0e9cd0` (`winit 0.31.0-beta.5` / `dispatch2 0.3.1`) is `COMPILE VERIFIED` from Linux (`85/85` Linux pilot tests), while `.dmg` link/sign/runtime remains `BLOCKED` pending macOS/Xcode build host.
- **Offline hardware backend (`hw_backend.rs` + `hw_workflow.rs` + `modals/flash.rs`):** `SIMULATOR VERIFIED` (`89/89` `--features hardware-sim-backend` tests, `+22,448 B` stripped delta); physical `6B-6B`/`6B-6C` remain `PHYSICAL QUALIFICATION PENDING` (`BLOCKED`).
- **Overall milestone status:** **PARTIAL** (macOS `.dmg` unavailable without macOS/Xcode host; no fake artifacts generated).

## Native Windows 11 Qualification Delta (`647d16a`, `722e987`)

- **Windows x64 GNU & MSVC (`=0.1.0-dev.8`, `desktop-cpu` + `visualization`):** `LINK VERIFIED` and `RUNTIME VERIFIED` on native Windows 11 Session `0` (pre-`722e987`: `3.99/4.01 MiB` idle `WorkingSetPrivate`, `12/12` `max_rgb_delta=0` parity, `534/534` core domain tests) and Console Session `1` (`722e987` frameless fix `window_decorations_for_id` eliminating duplicate OS titlebar; GNU `12,170,392 B`, MSVC `14,865,920 B`).
- **Session `1` interactive desktop results (`1920x1080`, `96` DPI):** Empty idle `WorkingSetPrivate` `12.18 MiB` (GNU) / `12.25 MiB` (MSVC), `0.00 ms` 10s idle CPU delta, `GPU = 0 B`, byte-identical `1280x800` idle captures (`01-msvc-welcome-idle.png` vs `09-gnu-welcome-idle.png`), populated 7-map `Main Fuel Injection` edit (`+0.25` x2, `12.00 -> 12.50`) and `Ctrl+Z` undo (`12.50 -> 12.00`, `Undo (0) Redo (2)`), shortcuts/modals (`Ctrl+K`, `F1`, `Ctrl+,`, `Ctrl+B`, `Ctrl+O`, `Ctrl+S`, `Escape`), resize/maximize/minimize (`24 KiB` trimmed)/restore, populated `Pop Out` detached window (`876x604`, `2 -> 1` HWNDs), and clean `WM_CLOSE` (`ExitCode = 0`, `window_state=true`).
- **Tauri `v0.1.15` preservation & caveat:** Installed production Tauri (`27,146,240 B`, `32` DLLs + `WebView2`) remains intact and untouched. Read-only v1 reference auto-reopened 2 prior owner ROM tabs (not an identical-content comparison; personal filenames and screenshot excluded).
- **Updated verification counts (`722e987` / `d26ded2`):** Default `86/86` (`check-lutara-pilot.sh` PASS), `hardware-backend` `89/89`, `hardware-sim-backend` `90/90` (`SIMULATOR VERIFIED`), core domain `--lib` `54/54`, `rustfmt` & Clippy (`-D warnings`) clean, `cargo-audit` `0` vulnerabilities (`1` allowed unmaintained `RUSTSEC-2026-0192`).
- **Open gates:** Windows DX12 `desktop-gpu` / `EXP-6`, optional Windows `hardware-*` DNS retry, macOS `.dmg` (isolated candidate `e0e9cd0` `COMPILE VERIFIED` only), Linux physical Wayland/DRI3/touch/IME/Orca, physical ECU (`6B-6B`/`6B-6C`), code signing, live updater, and `.frf` decryption.
