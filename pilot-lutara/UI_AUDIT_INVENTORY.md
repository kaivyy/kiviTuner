# kiviTuner Tauri/React v0.1.16 to Lutara Full UI Audit Inventory

- **Reference Source:** `kiviTuner` `main` (`f25511810163dbcf82f96327cab5e9a30da5e8c6`, `v0.1.16`)
- **UI Codebase Size:** `92` `.tsx` component files (`src/components/**`), `8` stores (`src/stores/**`), `src-tauri/src/window_manager.rs`, `src-tauri/src/native_menu.rs`
- **Target Migration Workspace:** `pilot-lutara/` on `migration/lutara` pinning `lutara = "=0.1.0-dev.6"` (`desktop-cpu`, `visualization`)
- **Safety Boundary:** Strictly read-only (`HexView::editable(false)`, zero ROM writes, zero ECU/serial/J2534/CAN/flash I/O)

## Status Legend

- **Visual Complete:** Layout hierarchy, design tokens, typography, icons, and responsive structure implemented in native Lutara and visually qualified.
- **Read-Only Complete:** Visual presentation complete plus working read-only interaction over real `kivi-*` backend crates (`kivi-core`, `kivi-defs`, `kivi-checksum`, `kivi-telemetry`) and deterministic synthetic fixture.
- **Functionally Complete:** Full production parity (none claimed for hardware/disk write workflows in Phase 6B-0C).
- **Functional Deferred:** Presentation structure exists honestly (disabled write controls or bounded read-only state), with production behavior deferred to Phase 6B-1..6B-4.
- **Framework Blocked:** Requires a generic Lutara API enhancement outside `0.1.0-dev.6`.
- **Platform Pending:** Requires physical Linux DRI3/Wayland, Windows Console Session 1+, or macOS Metal runtime qualification.

## 1. Windows & Window Chrome

| # | Window / Surface | Source File(s) | Dimensions / Min | Lutara Equivalent | Status | Deferred / Platform Notes |
|---|---|---|---|---|---|---|
| W1 | Main application window | `src-tauri/tauri.conf.json`, `src/App.tsx` | `1280x800`, min `640x480`, frameless transparent | `run_responsive_cpu_window` OS frame | Read-Only Complete / Platform Pending | OS window decorations active in `dev.6`; custom frameless chrome deferred to Phase 6B-3. |
| W2 | Custom titlebar & traffic lights | `KiviMenuBar.tsx`, `WindowTrafficLights.tsx` | `32px` height; macOS/Linux left dots, Windows right icons | Native OS chrome + integrated `32px` menubar | Visual Complete / Platform Pending | OS-native min/max/close retained to avoid fake duplicate window chrome. |
| W3 | Secondary OS window: Telemetry | `window_manager.rs`, `toolWindowRegistry.ts` | `580x740`, min `380x440` | Centered `FloatingModal` (`ModalKind::Telemetry`) | Visual Complete / Functional Deferred | Live hardware transport deferred; replays deterministic `LiveEmulator`. |
| W4 | Secondary OS window: Flash | `window_manager.rs`, `FlashPanel.tsx` | `700x740`, min `420x460` | Centered `FloatingModal` (`ModalKind::Flash`) | Visual Complete / Functional Deferred | All connect/read/write/flash controls strictly `disabled(true)`. |
| W5 | Secondary OS window: Toolkit | `window_manager.rs`, `EngineeringToolkit.tsx` | `880x640`, min `460x420` | Centered `FloatingModal` (`ModalKind::Toolkit`) | Read-Only Complete | 10 pure read-only engineering calculation tabs implemented. |
| W6 | Secondary OS window: Catalogue | `window_manager.rs`, `CataloguePanel.tsx` | `880x640`, min `460x420` | Not yet mounted in modal stack | Functional Deferred | Offline reference DB deferred to Phase 6B-3. |
| W7 | Secondary OS window: Diff | `window_manager.rs`, `BinDiffModal.tsx` | `960x720`, min `520x440` | Centered `FloatingModal` (`ModalKind::BinDiff`) | Read-Only Complete | Real diff clusters between stock & modified synthetic ROM; VBF/disk load deferred to 6B-2. |
| W8 | Secondary OS window: Workbench | `window_manager.rs`, `CalibrationWorkbenchModal.tsx` | `960x720`, min `520x440` | Centered `FloatingModal` (`ModalKind::Workbench`) | Visual Complete / Functional Deferred | 6-tab shell with real CRC/definitions/scan readouts; apply/merge/plugin writes disabled. |
| W9 | Secondary OS window: AutoTune | `window_manager.rs`, `AutoTuneReviewModal.tsx` | `960x700`, min `520x440` | Disabled menu entry | Functional Deferred | AFR correction proposal writes deferred to Phase 6B-1/6B-4. |
| W10 | Secondary OS window: Map Props | `MapPropertiesModal.tsx` | `640x580`, min `400x380` | Centered `FloatingModal` (`ModalKind::MapProperties`) | Read-Only Complete | Displays full `MapDef`, scaling, and X/Y axis breakpoints; save disabled. |
| W11 | Secondary OS window: Guide | `HowToUseModal.tsx` | `880x620`, min `460x420` | Centered `FloatingModal` (`ModalKind::HowToUse`) | Read-Only Complete | Interactive EN/ID toggle, chapter navigation, safety banner. |
| W12 | Secondary OS window: Shortcuts | `ShortcutsModal.tsx` | `820x620`, min `440x400` | Centered `FloatingModal` (`ModalKind::Shortcuts`) | Read-Only Complete | Category-filtered keyboard reference table. |
| W13 | Secondary OS window: About | `AboutModal.tsx` | `480x585`, min `360x400` | Centered `FloatingModal` (`ModalKind::About`) | Read-Only Complete | Brand mark (`32x32`), version, Lutara pin, active ROM SHA-256. |
| W14 | Secondary OS window: Updater | `UpdateModal.tsx` | `640x600`, min `460x420` | Disabled menu entry | Functional Deferred | Auto-update network transport excluded from read-only pilot. |
| W15 | Detached workspace tab windows | `StandaloneWindowHost.tsx`, `DetachedWorkspaceWindow.tsx` | `860x620` / `960x580`, min `420x340` | In-window Split Pane | Functional Deferred | Multi-OS-window lifecycle deferred to Phase 6B-3. |

## 2. Application Shell & Navigation Chrome

| Component | Source File | Parent | Lutara Implementation | Status | Visual / Functional Notes |
|---|---|---|---|---|---|
| `KiviMenuBar` | `src/components/layout/KiviMenuBar.tsx` | `App.tsx` | `shell.rs` `menubar()` (`32px`) + `Stack` flyout menus | Read-Only Complete | Flat chevron-free triggers, `16x16` RGBA mark, `v0.1.16` badge, CRC/Delta/ROM/Read-only pills, compact `"Menu"` `<768px`. |
| `WorkspaceTabBar` (ROM Strip) | `src/components/workspace/WorkspaceTabBar.tsx` | `App.tsx` | `shell.rs` `rom_strip()` (`38px`) | Read-Only Complete | Active ROM chip with `2px` bottom accent bar, KiB size, delta badge, `+ Open ROM` button. |
| `WorkspaceTabBar` (Editor Tabs) | `src/components/workspace/WorkspaceTabBar.tsx` | `App.tsx` | `shell.rs` `tab_strip()` (`40px`) | Read-Only Complete | Content-sized icon tabs, inline Pin + Close `X`, `Split` pane toggle, `Ctrl+K` Command Palette button. |
| `ActivityRail` | `src/components/workspace/ActivityRail.tsx` | Workspace row | `shell.rs` `activity_rail()` (`44px`) | Read-Only Complete | 9 top + 2 bottom custom SVG `VectorIcon`s, exclusive active indicator with `2px` left accent bar. |
| `MobileBottomNav` | `src/components/workspace/ActivityRail.tsx` | Root `<768px` | `shell.rs` `mobile_nav()` (`44px`) | Read-Only Complete | Replaces rail below `768px` (`Maps`, `Hex`, `Wave`, `Map`, `Info`, `Theme`). |
| `AppStatusBanners` | `src/components/workspace/AppWorkspaceOverlays.tsx` | `App.tsx` | Contextual notice bars inside editors | Visual Complete | Update banner deferred; read-only & verification banners active. |
| `SplitResizeHandle` | `src/components/layout/SplitResizeHandle.tsx` | Workspace row | `1px` structural hairline divider | Functional Deferred | Interactive drag resizing deferred to Phase 6B-3. |
| `StatusBar` | `src/components/workspace/StatusBar.tsx` | `App.tsx` | `shell.rs` `status_bar()` (`26px`) | Read-Only Complete | Ready dot, active map, ECU disconnected, ROM SHA short, undo/redo counters, mode, diffs, pitch, read-only badge. |

## 3. Application Menus

- **Desktop 7 Menus (`menuModel.ts`):** `File`, `Edit`, `XDF`, `View`, `Reverse`, `ECU`, `Help` -> **Read-Only Complete** via `Stack`-anchored flat flyouts with real keyboard/click activation and disabled states for unimplemented write/device actions.
- **Compact `<768px` Menu:** Single `"Menu"` trigger opening grouped navigation popover -> **Read-Only Complete**.
- **macOS Native Global Menu Bar (`native_menu.rs`, 9 menus / 47 canonical IDs):** -> **Platform Pending** (macOS hardware/Metal/`dispatch 0.2.0` gate open).

## 4. Workspace Views & Layout Modes

| Mode / View | Source File(s) | Lutara Module | Status | Notes |
|---|---|---|---|---|
| Empty / Welcome Dropzone | `WorkspaceViewport.tsx` | `views.rs` | Read-Only Complete | Centered card icon, supported format pills, `Open Sample + Definitions`, `ROM Only`, `Scan` (disabled). |
| 2D Calibration Matrix (`standard`) | `HeatmapTable.tsx`, `HeatmapRow.tsx`, `HeatmapToolbar.tsx`, `HeatmapFooterBar.tsx` | `matrix.rs` | Read-Only Complete | Real X/Y engineering axis breakpoints (RPM/kPa/%TPS/Gear), 4 exact `colorRamp.ts` palettes (`Classic`/`Thermal`/`Spectrum`/`Mono`), `Eng`/`Raw`/`Hex`/`Δ`/`%Δ` display modes, `Stock`/`Compare`, `Slice` curve toggle, `Cells` flat adapter, footer min/avg/max + shortcut keycaps. |
| 1D Curve Profile (`CurveProfileChart`) | `CurveProfileChart.tsx` | `matrix.rs` | Read-Only Complete | Auto-renders for `Cranking Fuel Curve` (`1x12`) or via `Slice` toggle on 2D maps using anti-aliased `Canvas`. |
| 1x1 Scalar & 16-Bit Flag Editor | `ScalarFlagEditor.tsx` | `matrix.rs` | Read-Only Complete | Auto-renders for `Rev Limit Hard Cut` & `Launch Control Enable Bitmask` with 4x4 decoded bitmask grid and `[Grid View]` escape hatch. |
| Split 2D + 3D (`split_3d`) | `WorkspaceViewport.tsx`, `Surface3DView.tsx` | `surface3d.rs` | Read-Only Complete | Side-by-side 2D matrix + projected CPU isometric 3D quad mesh (`Canvas`), wireframe toggle, camera presets (`Iso`/`Top`/`Front`/`Side`). |
| Full 3D Surface (`full_3d`) | `Surface3DView.tsx`, `Surface3DOverlayHud.tsx`, `ViewportOverlayControls.tsx` | `surface3d.rs` | Read-Only Complete | Painter's-algorithm CPU 3D mesh with projected X/Y/Z ticks, zoom/preset HUD, color legend; hardware WebGL vertex dragging deferred. |
| Split 2D + Waveform (`split_waveform`) | `WorkspaceViewport.tsx`, `KiviWaveform.tsx` | `waveform.rs` | Read-Only Complete | Vertical split pairing 2D matrix on top with connected binary waveform below. |
| Full Waveform (`full_waveform`) | `KiviWaveform.tsx` | `waveform.rs` | Read-Only Complete | Anti-aliased connected polyline + min/max peak envelope, `8-bit`/`16-bit`, `LE`/`BE`, pitch/pan/zoom, hex axes, ROM Layout bar. |
| Hex Viewer (`hex`) | `HexdumpView.tsx`, `HexdumpToolbar.tsx` | `hex_tools.rs` | Read-Only Complete | `HexView` (`editable = false`), offset goto, byte pattern search, `8b/16b/32b/F32`, `BE/LE`, `Hex/Dec`, `8/16 B/row`, diff toggle, ROM Layout card, full multi-type monospace Data Inspector footer. Monospace byte-grid font slot logged as generic Lutara gap (`HexStyle::font_family`). |
| ROM Memory Map (`memory_map`) | `RomMemoryMapView.tsx`, `RomMemoryMapBar.tsx` | `memory_map.rs` | Read-Only Complete | Entropy-classified `64 KiB` segments, 6-color legend bar, 4 summary cards, filter chips, working `Hex`/`Wave` jump buttons. |
| Workspace Split Pane | `WorkspaceTabContent.tsx` | `shell.rs` | Read-Only Complete | Side-by-side primary + secondary pane (`width >= 760` editor area) with independent secondary header & close. |
| Overview / Config / Replay / Safety | Legacy pilot slices | `views.rs` | Read-Only Complete | Preserved as secondary tabs/views for SHA-256/CRC32, definition table, deterministic `LiveEmulator` charts, and safety policy. |

## 5. Drawers, Sidebars & Inspection Panels

| Panel | Source File(s) | Lutara Module | Status | Notes |
|---|---|---|---|---|
| `MapTreeSidebar` | `MapTreeSidebar.tsx`, `MapExplorerFiltersPopover.tsx`, `searchSyntax.ts` | `shell.rs` | Read-Only Complete | `264px` desktop, live search, `Simple`/`Adv` toggle, `Filters` popover (source/dimension/category), `Verified` banner, collapsible category groups with custom folder/chevron icons, lock badges, `R×C` dims, empty states. Disk import & create map disabled. |
| `InspectorSidebar` | `InspectorSidebar.tsx`, `InspectorProjectTools.tsx` | `panels.rs` | Read-Only Complete | `280px`, mutually exclusive right dock: ROM Project, Selected Map, Project Versions, Checksum Health, Change Ledger (clickable clusters jumping to Hex). Savepoint/note edits disabled. |
| `ScannerDrawer` | `ScannerDrawer.tsx`, `BlindV3SummaryBar.tsx`, `BlindDefinitionDraftPanel.tsx`, `BlindReviewActionControls.tsx` | `panels.rs` | Read-Only Complete | Mutually exclusive right dock: 3 mode tabs (`Blind V3`, `Heuristics`, `16-bit Win`), sensitivity selector, real read-only smoothness scan candidates with `Hex`/`Wave` jumps. Promote/export disabled. |
| `EvidenceProvenanceDrawer` | `EvidenceProvenanceDrawer.tsx` | `panels.rs` / `modals.rs` | Visual Complete / Functional Deferred | Provenance summary integrated in Inspector & Verification banner; full rulepack diff viewer deferred to Phase 6B-2. |

## 6. Overlays, Dialogs & Popovers (All 22 React Surfaces)

- **Implemented in `modal_telemetry.rs`, `modal_workbench.rs`, `modal_toolkit.rs`, `modals.rs`, and `shell.rs` (15 interactive modals + anchored flyout menus + Explorer Filters popover):** `CommandPalette`, `EngineeringToolkit` (12 tabs + 3-col inputs + real pure-Rust compute), `BinDiffModal` (4 KPI cards, filters, search, sector preview), `CalibrationWorkbenchModal` (6 full tabs matching React), `TelemetryDevPanel` + `SupercarCluster` (3-column cockpit, 16 skewed shift LEDs, ARC/TRACK, 6 annunciators, 100-frame oscilloscope, disabled datalogger, `Dyno`/`Street`/`Idle`/`Fault` scenarios), `FlashPanel` (cable/J2534, safety matrix + lock icon, `Read & Flash ROM | Diagnostics`), `CataloguePanel` (5 tabs + JEDEC lookup, offline sample), `MapPropertiesModal` (2-col form), `MultiRomCompareModal` (delta matrix), `ShortcutsModal` (search + 7 category pills + 2-col cards), `HowToUseModal` (EN/ID, 8 chapters, diagram, glossary mode), `AboutModal` (7-row info + 2 capability tiles + diagnostics), `SmartImportConfirmationModal` (sample open + disk disabled), `ExportChecksumModal` (pre-save checklist preview), `SessionScopeModal`.
- **Deferred (not applicable in read-only synthetic pilot):** `AutoTuneReviewModal`, `UpdateModal`, `HeatmapDialogs` (cell math/scale/paste-special mutations -> Phase 6B-1), `AxisRescaleDialog` (axis mutation -> Phase 6B-1), `WindowDragDropOverlay` (OS file drop -> Phase 6B-2), `Surface3DView` portaled settings popover (inline HUD buttons used instead).

## 7. Complete React Store Mapping (`src/stores/`)

| Store | Purpose | Pilot State Owner |
|---|---|---|
| `useMapStore` | ROM bytes, maps, matrices, XDF metadata, filters, checksums, diffs | `app.rs` + `fixture.rs` (`Arc<PilotFixture>`) |
| `useWorkspaceTabsStore` | Open tabs, active tab, split tab, pinned tabs | `app.rs` (`open_views`, `pinned_views`, `split_tab`) |
| `useThemeStore` | Carbon Dark / Lab Light toggle | `app.rs` (`dark_mode`) + `theme.rs` |
| `useBlindScanStore` | Scanner tab, sensitivity, candidates | `app.rs` + `fixture.scan_candidates` |
| `useTelemetryStore` | Connection state, replay buffer | `fixture.telemetry` (offline deterministic replay only) |
| `useCorrelationStore` | Live crosshair / AutoTune | Deferred to Phase 6B-4 |
| `useUpdateStore` | Auto-updater state | Excluded (read-only pilot) |
| `useFloatingWindowStore` | In-app floating window z-stack / minimize | `app.rs` (`active_modal: Option<ModalKind>`) |

## 8. Assets & Fonts

- **Logo / Brand Mark:** `src-tauri/icons/32x32.png` -> `pilot-lutara/assets/kivi-mark.rgba` (`32x32`, `4096 B`) and `pilot-lutara/assets/kivi-mark-16.rgba` (`16x16`, `1024 B`, Lanczos downscale).
- **Icons:** React uses `lucide-react`. Native pilot uses custom zero-dependency `Arc<VectorIcon>` paths (`pilot-lutara/src/icons.rs`, `VectorIcon::from_svg_path`, cached via `OnceLock`).
- **Fonts:** React bundles `Google Sans Variable` (OFL-1.1 WOFF2; Lutara `dev.6` `TextEngine::load_font` expects TTF/OTF, no WOFF2 decoder). Native pilot loads system **Liberation Sans Regular/Bold** + **Liberation Mono Regular/Bold** cleanly with zero extra dependencies.

## 9. Generic Lutara Framework Gaps (Tracked on `feat/phase6b0c-ui-ergonomics`)

1. `HexStyle::font_family(&'static str)`: allows `HexView` to paint byte/offset/ASCII columns in true monospace (`Liberation Mono`).
2. `GridStyle::font_family(&'static str)`: allows `DataGrid` numeric matrices to use tabular/monospace glyphs.
3. `Overlay::hide_chevron(bool)` & `Overlay::min_width(u16)`: enables native chevron-free flat desktop menubar triggers and configurable dialog widths without custom `Stack` wrappers.
