# Tauri to Lutara parity inventory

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
