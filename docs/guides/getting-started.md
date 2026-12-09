# Getting Started with kiviTuner

This guide walks through a complete calibration workflow in kiviTuner: opening a ROM image, loading or discovering map definitions, editing 2D/1D/3D and scalar tables safely against a stock baseline, inspecting binary differences, verifying checksums, and saving your modified image.

## 1. Install or Launch kiviTuner

Download the native desktop installer for Windows (`*-setup.exe`), Linux (`.deb` / `.rpm` / `.AppImage` or `kivituner-setup`), or macOS (`.dmg` / quarantine-free `packaging/macos/install.sh`) from [GitHub Releases](https://github.com/kaivyy/kiviTuner/releases), or run the browser preview locally with `npm ci && npm run dev`.

Native hardware adapters (SAE J2534 with automatic Win64-to-Win32 bridging, Tactrix OpenPort 2.0 USB-CDC, SocketCAN with software ISO 15765-2 segmentation, ELM327 USB/Bluetooth SPP/Wi-Fi TCP, Raw K-Line USB FTDI/CH340, DoIP Ethernet, Ostrich 2.0, Speeduino/MegaSquirt INI serial) and **Blind Auto V3** ECU-guided discovery run in the desktop application. The browser preview supports offline `.bin`/`.rom`/`.hex`/`.s19` editing, Keihin 8-bit checksum repair, heuristic scanning, and project export.

## 2. Open a ROM and Load Map Definitions

1. Press `Ctrl+O` (or `Cmd+O` on macOS — primary `Ctrl`/`Alt` shortcuts listed across this guide map automatically to `Cmd`/`Option` on macOS via `keyboardPlatform.ts`) or open `File -> Open ROM...` (on macOS, use the global menu bar next to the Apple icon) to load a firmware image (`.bin`, `.rom`, Intel `.hex`, Motorola `.s19`, `.vbf`, or Ford `.phf`).
2. Press `Ctrl+D` or open `Definition (XDF) -> Load XDF...` (or use `Smart Open / Import...` / `Calibration Workbench -> Definitions`) to load a definition lens (`.xdf` including `<INCLUDE>` / `<MERGE>`, `.csv`/`.tsv` XDF, `.adx` telemetry definitions, `.a2l`, `.kp`, `.ini`, or `.kivi.json`). XDF `Default Def Signature` patches, lookup tables, sync groups, includes, merges, visibility levels, and read-only locks load automatically **without removing** any existing `Blind` or `Custom` maps. To remove loaded XDF definitions while keeping your ROM and scanned maps open, click `Unload Defs` inside the `Defs` chip in `Map Explorer` or choose `Definition (XDF) -> Unload Definitions (Keep ROM)`.
3. Confirm both the checksum indicator in the top menu bar and any `Def Signature` badge in `Map Explorer` / `Smart Import` show healthy status before making calibration edits.
4. Open the Command Palette (`Ctrl+K`) at any time to run menu actions without searching through submenus. Any toolbar or tab strip with overflow buttons (`WorkspaceTabBar`, view modes, toolkit tools, and tutorial steps) supports mouse-wheel scrolling, slim themed scrollbars, and borderless chevron steppers. Bottom studio tabs and popped-out floating/standalone OS windows (`?window=tab`) are isolated per open ROM document with live ROM sync, and desktop builds automatically persist open workspace buffers (`history.json` + content-addressed binary blobs) and `Recent ROMs` across restarts.

When a ROM loads, kiviTuner keeps an immutable snapshot of the original bytes (`original_memory` on desktop, `originalRomData` in browser mode) separate from the editable working buffer.

## 3. Browse and Organize Maps in Map Explorer

Use the `Map Explorer` sidebar on the left to locate tables inside your loaded definition or discovery scan:

| Control | Purpose |
|---|---|
| Collapsible Category Folders | Organizes parameters into nested `/` folders (`Fuel / Main Injection`, `Auto-Detected / 2D Tables`, etc.) with `Expand all` and `Collapse all` buttons |
| Search & Source Chips (`All \| Defs \| Blind \| Custom`) | Filters tables with boolean/prefix syntax (`AND`, `OR`, `NOT`, `cat:`, `unit:`) and isolates loaded definitions (`Defs`), Blind Auto-Scan tables (`Blind`), and user/diff tables (`Custom`) |
| `VIS` filter (`All` / `<=Lv` / `=Lv` + `0..10`) | Filters parameters by XDF `vis_level` (`0-10`) without hiding your active workspace |
| `All` / `2D` / `1D` / `1x1` pills | Narrows the tree to 2D matrices, 1D curves, or single-value scalars/flags |
| Read-Only Lock & `Def Signature` | Marks `baseflags 0x02` parameters with a padlock icon (blocking accidental edits) and displays `Default Def Signature` verification results |
| `+` button or `Definition (XDF) -> Create New...` | Creates a `Table 2D/3D`, `Axis 1D`, `1x1 Scalar`, or `Bitmask Flag` manually with `unique_id`, `vis_level`, `fine_step`/`coarse_step`, and `lookup_ref_id` metadata |
| `Candidate Regions` drawer | Lists heuristic and structural map candidates with jump-to-hex and one-click promote |

Right-click or click the Split icon on any map in `Map Explorer` (or toggle Split View in `WorkspaceTabBar`) to inspect two independent maps side by side, or click the Detach icon on a tab to pop it out into a floating window or standalone OS window. Drag the vertical divider edge on `Map Explorer` or the right dock (`Inspector` / `Discovery Scanner`) to resize panels smoothly, drag past the narrow threshold to auto-collapse, or double-click any divider to restore its default width.

## 4. Discover Maps Without a Definition

If you open an undefined binary image, combine `Discovery Scanner`, `Hexdump Pro`, and `KiviWaveform`:

1. Open `Discovery Scanner` from the left `ActivityRail` (`Ctrl+F`) to run **Blind Auto V3** ECU-guided structural 2D/1D/limiter/DTC discovery (desktop) alongside MCU instruction-set architecture detection (`C166`, `M68k`, `TriCore`, `PowerPcBookE`, `PowerPcVle`, `SuperH`, `Rh850V850`, `ArmCortex`), TriCore RSA/TPROT advisory correlation, **Dynamic (No Cap)** uncapped discovery (`max_tables = None` by default with adaptive noise-floor gating and live scan cancellation), Heuristic scan, or the 16-bit Window scanner (`Discovery Scanner` focuses on scanning the active binary, while `Calibration Workbench` handles cross-ROM migration, A2L/DAMOS merge, bulk matrix math, and 56 checksum engines). Use **Learn Rules from Defs** to train local AppData `kivi_custom_rules.json` patterns from known `.xdf`/`.a2l`/`.damos` files, click **Save .xdf** / **Save .ols** to export discovered maps to a new definition file, or click **Import Visible Tables to Explorer** / **Load All** and select any table in `Map Explorer` to jump directly from `ROM Memory Map` into the 2D table editor.
2. Switch to the `Hex` tab from `WorkspaceTabBar` or `ActivityRail` (or detach it into its own window) when you want to edit raw bytes directly without definitions.
3. Toggle `8b` / `16b` / `32b` / `f32` word width and `Hex` / `Dec` display (plus custom `Factor` / `Offset`), double-click any hex cell for inline editing with Undo/Redo and green diff highlights, and adjust column alignment with `-` / `+` (or `W` / `M`) until repeating row patterns line up vertically.
4. Enable `Diff` to highlight bytes changed relative to stock in green, and press `F` / `Shift+F` to jump across amber `Potential Maps` blocks.
5. Select a byte range (`Click` then `Shift+Click`) and click **`Create Map (K)`** (or **`Promote Map`** on a scanner mark) to turn any hex region into an editable 2D/1D table definition. Check the bottom Data Inspector bar to read `u8`, `i8`, `u16`, `i16`, `u32`, `i32`, and `f32` values in both Big Endian and Little Endian at the cursor.

## 5. Edit Tables, 1D Curves, 3D Surfaces, and Scalars

### 2D Matrices, Sync Groups, and 1D / 3D Views

1. Select any 2D map or `1xN` / `Nx1` curve from `Map Explorer` (tables marked `Read-Only` lock all cell/axis/revert mutations automatically).
2. Drag across cells (or use `Arrows` / `Shift+Arrows`) to select a working range.
3. Modify values inline by double-clicking any cell (table column widths stay locked during editing), or with `Enter`, `+` / `-` (`fine_step`), `Shift + +/-` (`coarse_step`), `=` (set constant), or `%` / `*` (percentage/factor scale), or use `Edit & Table Math` / `Calibration Workbench -> Batch Tools` (`Shift Address`, `Set Visibility`, `Force RO`, `Check Circular Refs`). If a map belongs to an XDF `SYNCGROUP`, an inline confirmation banner prompts once before propagating edits atomically across writable peer maps.
4. Smooth transitions with `S` (3x3 Gaussian smooth) or fill between boundary cells with `I` (bilinear), `H` (horizontal), or `V` (vertical). Equations support bitwise `!|` (`NOR`), `!&` (`NAND`), and semicolon (`;`) argument separators, plus float round-trip checks.
5. Switch display modes between `Engineering`, `Raw Hex`, `Raw Dec`, `Delta`, and `% Delta` against the immutable stock baseline.
6. Press `Ctrl+\` (or choose `Split 3D` / `Full 3D` in the workspace toolbar) to inspect a calibrated 3D surface mesh with floating click-to-expand Camera angle menu (`Isometric` (`Iso`) / `Top Plan` (`Top`) / `Front Profile` (`X`) / `Side Profile` (`Y`) / `Reset View`), **`Pan View Mode (Free Move)`** (`Hand` toggle, Middle-Click drag, Right-Click drag, or `Shift+Drag` to pan freely without resetting on preset angle changes or `Split 3D <-> Full 3D` toggles), **`Drag Z Vertex Mode`** (`Alt+Drag`), Layers popover (`Mesh` / `Solid` / `Wire`, `Cage`, `Ghost`, `Color Scale`, `Palette`, `Z-Scale`), vertical zoom capsule, and compact cell telemetry pill; drag split dividers to resize or click **`Pop Out`** in the toolbar/tab strip to open any `2D Table`, `Split 3D`, or `Full 3D` tab in a separate OS window. Maps sized `1xN` or `Nx1` automatically display the draggable `CurveProfileChart` with a dashed stock reference curve.

### 1x1 Scalars, Value Lookups, and Bitmask Flags

Select a `1x1` scalar or bitmask entry to open `ScalarFlagEditor`, which keeps calibrated Engineering units, Raw Hex, Binary bit switches (`Bit 0..Bit 7` or `16-bit`), and any linked `<XDFLOOKUPTABLE>` dropdown synchronized. When flag `0x04` (`disable_arbitrary_input`) is set, freeform typing is locked to valid lookup entries (`Lookup Only`). Click `Grid View` in the upper-right corner of the card if you prefer editing in single-cell table mode.

### Undo, Redo, and Revert to Stock

Use `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) to step through edit history (bounded step-by-step Undo/Redo persists across desktop restarts in `history.json`), `Ctrl+Shift+C` to record a named project delta checkpoint, and `Ctrl+Alt+Z` (`Edit -> Project History -> Rollback Changes`) to revert all modified calibration bytes back to stock. Press `Backspace` or `Delete` inside a selection to revert selected cells to their original stock values, or click `Revert Map to Stock` inside the `Inspector` sidebar to reset an entire map cleanly. When promoting Blind Auto V3 candidates in `ScannerDrawer` or `Calibration Workbench -> Auto-Scan`, mark items **Confirm** or **Reject** (`ManualReviewed`), which persists across restarts and `.kiviproj` archives.

## 6. Inspect Diffs, Repair Checksums, and Save

1. Open `InspectorSidebar` and review `Change Ledger (vs Original)` to inspect clustered modified byte ranges; click any ledger entry to jump straight to that address in Hex, or use `HexdumpView` masked hex search (`DE ?? 10`) to match wildcard byte patterns.
2. Press `Ctrl+B` or open `Reverse Engineer -> Binary Diff Engine -> Open Diff Modal` to compare modified vs reference images, filter diff blocks with boolean/prefix queries (`AND`, `OR`, `NOT`, `addr:`, `cat:`), inspect **Differential Sector & Flash Silicon Preview** (JEDEC flash erase blocks and non-contiguous layout gap warnings), and extract changed blocks as new definitions.
3. Verify and repair integrity blocks from the top status pill, `Reverse Engineer -> Checksum & Integrity`, or `Calibration Workbench -> Checksums` (**56** built-in OEM/Moto engines across `Full` / `Partial` / `Experimental` tiers, XDF `<XDFCHECKSUM>`, Custom JSON plugins, Blind Checksum Sweep, and the zero-execution **External Checksum Plugins** inspector + open CLI JSON runner; see [Checksum Engines & JSON Plugins](checksum-plugins.md) and the [Maintenance & Enhancement Guide](maintenance-and-enhancement.md)). Use `Calibration Workbench -> Definitions` for entity-escaped `.xml` export and `Calibration Workbench -> ECU Tools` for **Partial-Read BIN Merging**.
4. Press `Ctrl+Shift+S` (`File -> Save As...`) to review the synchronized `Export Checksum` guard (with per-document checksum isolation across multi-ROM tabs) and write your tuned file to a separate path so the original stock backup stays untouched.

## 7. Next Steps for Live Telemetry, Diagnostics & Hardware Flashing

1. Open `Acquisition & ECU -> Driver Profile` and select `obd2:auto` (serial/Bluetooth SPP), `ini_serial`, `obd2_wifi`, `adx_serial` (for imported `.adx` packet streams), or the explicit opt-in `virtual_simulator` profiles (`virtual_simulator`, `:dyno`, `:street`, `:low_battery`) for offline bench UI simulation, then open `Telemetry Dashboard (20Hz)` (`F9` to record datalogs or replay CSV logs; Z-histogram overlay uses the unified Rust `compute_z_histogram` engine). Simulated sessions always display the `SIMULATED BENCH DATA — NO PHYSICAL ECU` banner and hard-block physical Read / UDS `0x23` / Flash operations.
2. Open `Calibration Workbench -> ECU Tools` to inspect the **12-Domain Multi-ECU Capability Matrix** and verify explicit support status across identification, parsing, discovery, XDF, checksum verify/repair, diagnostics, telemetry, read, flash planning, and offline physical flashing.
3. Open `Acquisition & ECU -> Flash ECU` and attach an interface (auto-detect or manual ELM327 USB/BT/Wi-Fi, Raw K-Line FTDI, OpenPort 2.0, SAE J2534, DoIP, or SocketCAN), then use **Probe Clone** on low-cost ELM327 dongles to verify `ATSH`/`ATCAF0`/`ATTP5` support.
4. Inside the **Diagnostics** tab, switch across the 5 sub-tabs:
   - **Overview & DTCs**: Scan multi-ECU addresses (`0x7E0..0x7E7` + 29-bit), read/clear DTCs with offline lookup descriptions, inspect I/M Readiness + Mode `0A` Permanent DTCs + Mode `02` Freeze Frames, or send UDS `0x11` ECU resets.
   - **Live OBD PIDs**: Poll 54+ supported SAE Mode `01` PIDs and Mode `06` on-board monitor tests.
   - **UDS Service & Active Tests**: Switch `0x10` sessions, read `0x22` DIDs, execute `0x31` service resets/routines, or run `0x2F` actuator tests (always click **Return Control to ECU (0x00)** when done).
   - **Motorcycle Lab**: Connect to Honda 4-pin PGM-FI K-Line (`0x72` Table `0x11`/`0x73`/`0x74`/`0x60`), Euro 5 CAN, Yamaha 3/4-pin K-Line, Kawasaki KDS, or Suzuki SDS using the built-in **Modified DLC Pinout Guide**.
   - **Raw Terminal**: Send direct `AT`, OBD, or K-Line hex commands interactively.
5. Before writing any tuned image to physical hardware, install the required interface driver from [Drivers and Hardware Interfaces](../hardware/drivers-and-interfaces.md) and complete every item in [Hardware Bench Validation Guide](hardware-bench-validation.md). Remember that ELM327 adapters are read/diagnostic-only and cannot flash ECU ROMs.

## 8. Keep kiviTuner Up to Date

1. Desktop builds check GitHub Releases asynchronously shortly after startup and display an update pill in the top menu bar when a newer tag is available.
2. Open `Help -> How to Use` for the interactive 8-chapter guide featuring an English / Bahasa Indonesia flag switcher in the dialog header (persisted in `kivituner-howto-lang`), localized SVG callouts, safety limit callouts, and instant topic search. Open `Help -> Check for Updates...` at any time to inspect release notes, verify package integrity against `SHA256SUMS.txt`, download the platform installer, and upgrade cleanly: on Windows, kiviTuner flushes session history, closes automatically for the installer (`--update --wait-pid`), preserves your install location, theme and Help language preferences, and saved workspace history, and relaunches straight into the updated release. If troubleshooting an unexpected panic or diagnostic issue, open `Help -> About kiviTuner` and click **Export Diagnostic Bundle** to save PII-scrubbed crash logs (`app_data_dir/crashes/`, bounded to 20 files).
