import { registerTutorialChapters } from './howToUseRegistry.ts';
import type { TutorialChapter } from './howToUseTypes.ts';

export const TUTORIAL_CHAPTERS_EN: readonly TutorialChapter[] = [
  {
    id: 'workspace',
    index: 1,
    shortTitle: 'Quick Start',
    title: 'Quick Start, Multi-ROM Tabs, Smart Import & App Modes',
    subtitle: 'Open ROM binaries, load XDF/A2L definitions, tell Desktop vs Web Preview apart, and arrange docked or floating views.',
    menuPath: 'File -> Open ROM... / Smart Open / Import... / Definition (XDF) -> Load...',
    figureCaption: 'Main Menu Bar, Checksum pill, Left Activity Rail, Split-View panes, and Workspace Tab Bar.',
    figureAriaLabel:
      'Workspace overview showing Menu Bar, Checksum status pill, Activity Rail, and split-pane editor.',
    shortcuts: [
      { keys: ['Ctrl', 'O'], action: 'Open ROM BIN file' },
      { keys: ['Ctrl', 'Shift', 'O'], action: 'Smart Open / Import package' },
      { keys: ['Ctrl', 'D'], action: 'Load XDF definition' },
      { keys: ['Ctrl', 'Shift', 'W'], action: 'Open Calibration Workbench' },
      { keys: ['Ctrl', 'K'], action: 'Open Command Palette' },
      { keys: ['F1'], action: 'Open Keyboard Shortcuts' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Menu Bar, Checksum & Update Checker',
        detail: 'Provides 7 top menus (File, Edit, XDF, View, Reverse, ECU, Help), CS status pill (CHK/OK/PART/BAD), active Delta counter, Dark/Light theme toggle, and release Updates checker.',
      },
      {
        pin: 2,
        label: 'Left Activity Rail & Calibration Workbench',
        detail: 'Quick-toggle Map Explorer, Discovery Scanner, Hex Viewer, 2D Waveform, ROM Memory Map, 6-tab Calibration Workbench, Read & Flash Panel, Binary Diff, Inspector, and 12 read-only Toolkit calculators.',
      },
      {
        pin: 3,
        label: 'Multi-ROM Tabs, Smart Import & Provenance',
        detail: 'Switch independent ROM documents per tab, enable Split View or Split 3D, review Smart Import Confirmation + Evidence Provenance (Grade A-F), and Pop Out or Detach views cleanly.',
      },
    ],
    steps: [
      'Use File -> Open ROM... (Ctrl+O) or Smart Open / Import... (Ctrl+Shift+O) to load .bin, .ori, .rom, .phf, Intel HEX, Motorola S19/SREC, VBF, .kiviproj workspaces, or definition packs (.xdf, .a2l, .damos, .kp, .ols, .ini, XML).',
      'When importing definitions, kiviTuner reconciles ECU Identity (Confirmed, Unknown, or Conflict), scores compatibility, decrypts password-protected XDFs if prompted, and shows Smart Import Confirmation with Evidence Provenance.',
      'Open Reverse Engineer -> Calibration Workbench (Ctrl+Shift+W) for the 6-tab engineering hub: Auto-Scan, A2L/DAMOS/XDF, Similar & Migration, Auto Checksums, Edit & Scaling, and ECU Tools.',
      'Understand runtime modes: Web Preview handles local ROM & XDF editing, while 56 OEM checksums, full Blind Auto V3, Super-Catalogue, backend Toolkit, and hardware Flash/OBD require the native Desktop build.',
    ],
    tip: 'Unloading definitions (Unload Defs) removes active maps cleanly while preserving your loaded ROM buffer and edit history; re-exporting .xdf keeps headers, lookup refs, visibility levels, and Read-Only flags intact.',
    keywords: ['open', 'rom', 'bin', 'ori', 'phf', 'srec', 's19', 'xdf', 'a2l', 'damos', 'ini', 'xml', 'include', 'merge', 'csv', 'adx', 'signature', 'theme', 'dark', 'light', 'command palette', 'workspace', 'multi-rom', 'tab', 'pop out', 'detach', 'split', 'update', 'smart import', 'provenance', 'calibration workbench', 'workbench', 'toolkit', 'memory map', 'shortcuts', 'desktop', 'web preview', 'f1'],
    termIds: ['rom-bin', 'xdf-a2l-damos', 'srec-hex-vbf', 'provenance-grade', 'calibration-workbench'],
  },
  {
    id: 'explorer',
    index: 2,
    shortTitle: 'Map Explorer',
    title: 'Map Explorer Simple/Adv, Filters, Conflicts & Blind Auto V3',
    subtitle: 'Search calmly in beginner Simple mode, understand Conflict and Stale badges, and review Heuristic / Blind V3 candidates.',
    menuPath: 'Left Sidebar (Map Explorer -> Filters / Simple|Adv) -> Inspector -> Sources & Conflicts',
    figureCaption: 'Map Explorer with beginner Simple mode, Filters trigger, canonical status pills, and Candidate Regions.',
    figureAriaLabel:
      'Map Explorer diagram illustrating beginner search, Filters drawer, Simple/Adv toggle, Read-Only locks, and Candidate Regions.',
    shortcuts: [
      { keys: ['Ctrl', 'F'], action: 'Run Heuristic Auto-Scanner' },
      { keys: ['Up', 'Down'], action: 'Navigate tree rows (Enter opens map)' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Beginner Simple Default, Filters Popover & VisLevel',
        detail: 'Starts clutter-free with plain-text search and a single Filters button (Source All/Defs/Blind/Custom, Type 2D/1D/1x1, Status Conflicts/Stale/Modified/Verified, Modified-only toggle, Visibility Level 0-10). Switch Simple -> Adv for boolean AND/OR/NOT and prefixes.',
      },
      {
        pin: 2,
        label: 'Canonical Key, Conflict & Stale Status',
        detail: 'Reconciles XDF, A2L, DAMOS, ECU XML, KP, INI, .kivi.json, and Blind V3 into one Canonical Key without duplicates; flags disagreeing sources with Conflict badges resolved inside Inspector -> Sources & Conflicts.',
      },
      {
        pin: 3,
        label: 'Heuristic Scanner, Blind V3 & Manual Reviews',
        detail: 'Heuristic and Blind Auto-Scan V3 uncover candidate 2D/1D tables directly from raw ROM bytes, save Confirm/Reject decisions per ROM SHA-256, distill custom rules, and export to .xdf/.ols/.kivi.json.',
      },
    ],
    steps: [
      'Use beginner Simple mode for quick name, folder, or 0x offset filtering, and open Filters when narrowing by Source, Geometry (2D/1D/1x1), Status (Conflicts/Stale/Modified), or VisLevel (0-10).',
      'Click Simple -> Adv when you want inline syntax hints and advanced expressions such as kind:2d AND cat:fuel or status:conflict unit:deg.',
      'Whenever multiple definitions disagree at an address, select the Conflict-badged map and use Inspector -> Sources & Conflicts to inspect diffs, copy Canonical Key, re-verify, or choose an active source.',
      'Navigate folders and maps with Arrow keys + Enter, or click Unload Defs to clear external definitions while keeping your ROM and Blind/Custom maps intact.',
    ],
    tip: 'ROM byte, axis, or source changes automatically stamp affected verification checks as Stale so prior results never mislead you; use Re-verify Workspace anytime after editing.',
    keywords: ['explorer', 'folder', 'filter', 'filters', 'simple', 'advanced', 'boolean', 'and', 'or', 'not', 'vislevel', 'visibility', 'readonly', 'lock', '2d', '1d', '1x1', 'candidate', 'potential maps', 'category', 'xdf', 'conflict', 'stale', 'canonical', 'reconcile', 'unload', 'coupled', 'multi-rom', 'kiviproj', 'heuristic', 'blind v3', 'reviews', 'provenance', 'properties'],
    termIds: ['conflict', 'canonical-key', 'stale', 'vislevel', 'heuristic', 'blind-v3'],
  },
  {
    id: 'tables',
    index: 3,
    shortTitle: 'Tables & 3D',
    title: '2D Heatmap Matrix, 1D Curves, Axis Rescale, Sync Groups & 3D Surface',
    subtitle: 'Edit tables using fine/coarse steps, math transforms, interpolation, axis breakpoint resampling, and interactive 3D surfaces.',
    menuPath: 'Workspace Center -> 2D Matrix / Row Slice Chart / 1D Curve / Split 3D / Edit ROM Axis',
    figureCaption: '2D Heatmap Matrix editor with step controls, math transforms, Sync Group indicator, and 3D Surface preview.',
    figureAriaLabel:
      '2D Heatmap table editor showing selected range, interpolation/smoothing toolbar, Sync Group guard, and 3D Surface graph.',
    shortcuts: [
      { keys: ['+'], action: 'Increment selection by Fine Step' },
      { keys: ['PageUp'], action: 'Increment selection by Coarse Step' },
      { keys: ['S'], action: 'Smooth 3x3 selected region' },
      { keys: ['I'], action: 'Bilinear 2D interpolation' },
      { keys: ['O'], action: 'Outer linear interpolation' },
      { keys: ['C'], action: 'Cubic Catmull-Rom interpolation' },
      { keys: ['Ctrl', '\\'], action: 'Toggle Split 3D (2D + Surface 3D)' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Fine/Coarse Steps, Read-Only & Sync Groups',
        detail: 'Keyboard +/- and PageUp/PageDown honor table Fine/Coarse step sizes; Sync Group tables confirm before propagating edits across parallel cylinder or bank maps.',
      },
      {
        pin: 2,
        label: 'Table Math (+, -, %, =, Smooth, Interpolate) & Axis Rescale',
        detail: 'Apply offset, percentage scaling (P), 3x3 smoothing, Bilinear/Horizontal/Vertical/Outer/Cubic interpolation, Paste Special, and Axis Breakpoint edits with optional Z-table resampling.',
      },
      {
        pin: 3,
        label: '3D Surface HUD, Row Slice Chart & Engineering Toolkit',
        detail: 'Rotate 3D Mesh/Wireframe/Bar views (Iso/Top/Front/Side), drag Z-vertices with Alt+Drag, inspect 2D row slice curves, or run 12 Read-Only calculators in the Engineering Toolkit (desktop build).',
      },
    ],
    steps: [
      'Select a 2D map or 1D curve from Map Explorer; if the map belongs to a Sync Group, confirm propagation on first edit (or enable Always Auto-Sync for that session).',
      'Drag across cells and apply Fine/Coarse steps (+/- or LSB, PageUp/PageDown), Percentage Adjust (% / P), Math formulas, Smoothing (S), or Interpolation (I / O / C), or press Delete/Backspace to revert cells.',
      'Click Edit Axes to modify ROM X/Y breakpoints linearly or cell-by-cell in Axis Rescale Dialog, optionally resampling Z values along the updated axis grid.',
      'Toggle Split 3D or Full 3D (Ctrl+\\) for interactive vertex inspection, open the 2D Row Slice Profile chart, or open Toolkit (desktop build, Read-Only) for fueling, airflow, timing, torque, sensor, and DTC calculators.',
    ],
    tip: 'All store mutations serialize through an ordered backend queue so concurrent table edits, axis updates, and checksum verification never race. Read-Only maps block edits across both UI controls and store writes.',
    keywords: ['table', 'heatmap', '2d', '3d', 'surface', 'curve', '1d', 'smooth', 'interpolation', 'math', 'sync group', 'fine step', 'coarse step', 'readonly', 'lsb', 'toolkit', 'engineering toolkit', 'calculator', 'rescale', 'axis', 'outer', 'cubic', 'paste special', 'revert'],
    termIds: ['sync-group', 'fine-coarse-lsb', 'smooth-interp', 'axis-rescale', 'engineering-toolkit'],
  },
  {
    id: 'scalar-flag',
    index: 4,
    shortTitle: 'Scalar & Flag',
    title: '1x1 Scalar Editor, Value Lookup Selectors & Bitmask Flag Switches',
    subtitle: 'Select calibrated enum entries from Lookup Tables, respect Lookup-Only locks, adjust scalar constants, and toggle flags.',
    menuPath: 'Map Explorer -> Filter 1x1 / Definition (XDF) -> Create 1x1 Scalar / Bitmask Flag',
    figureCaption: 'Scalar and Bitmask Flag editor with Value Lookup selector, Decimal, Raw Hex, Binary, and individual bit toggles.',
    figureAriaLabel:
      'Scalar and Flag Editor diagram displaying Value Lookup selector, decimal value, raw hex, binary bit readout, and toggle switches.',
    shortcuts: [
      { keys: ['Ctrl', 'Z'], action: 'Undo last edit' },
      { keys: ['Ctrl', 'Y'], action: 'Redo edit' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Value Lookup Selector & Lookup-Only Lock',
        detail: 'Parameters referencing XDFLOOKUPTABLE display named dropdown options automatically; flag 0x04 enforces Lookup-Only selection and locks arbitrary numeric entry.',
      },
      {
        pin: 2,
        label: 'Synced Decimal, Raw Hex & Bitmask Switches',
        detail: 'Engineering values, Raw Hex bytes, Binary representation, Fine/Coarse stepping (Shift for Coarse), and clickable 8/16/32-bit flag buttons stay synchronized.',
      },
      {
        pin: 3,
        label: 'Delta vs Base & Revert Stock Control',
        detail: 'Compares active scalar/bit states directly against loaded stock baseline with one-click Revert to Stock and Sync Group guards.',
      },
    ],
    steps: [
      'Select the 1x1 tab in Map Explorer or create a new parameter via Definition -> Create 1x1 Scalar / Create Bitmask Flag.',
      'If a Value Lookup Table is linked, choose a validated option from the Lookup dropdown; Lookup-Only parameters disable raw free-form entry to prevent invalid constants.',
      'For numerical scalars, type calibrated engineering values, hold Shift while stepping for Coarse Step increments, or apply exact Raw Hex bytes directly.',
      'Toggle individual bitmask switches for hardware/diagnostic configuration flags, and use Check Float Roundtrip / Revert Stock whenever verifying encoding.',
    ],
    tip: 'If scaling formula evaluation fails on an invalid expression or out-of-range ROM axis, raw values remain readable while engineering editing is safely locked until corrected in Map Properties.',
    keywords: ['scalar', '1x1', 'bitmask', 'flag', 'switch', 'bit', 'hex', 'binary', 'grid view', 'lookup', 'lookup only', 'float', 'read-only', 'delta'],
    termIds: ['scalar-bitmask', 'value-lookup', 'read-only', 'delta-base'],
  },
  {
    id: 'hex-reverse',
    index: 5,
    shortTitle: 'Hex, Wave & MemMap',
    title: 'Hexdump Pro, 2D Waveform, ROM Memory Map & Change Ledger',
    subtitle: 'Inspect 8/16/32/f32 words, sweep 2D Waveform Pitch, audit Memory Map regions (Entropy/Code XREF/RSA), and track Change Ledger.',
    menuPath: 'Activity Rail -> Hex / Waveform / Memory Map & Inspector -> Change Ledger',
    figureCaption: 'Hexdump toolbar, Diff & Potential Map highlights, Data Inspector, and Change Ledger jump list.',
    figureAriaLabel:
      'Hexdump Pro diagram highlighting word-width controls, green diff bytes, candidate spans, Data Inspector, and Change Ledger.',
    shortcuts: [
      { keys: ['W'], action: 'Narrow Hex byte columns' },
      { keys: ['M'], action: 'Widen Hex byte columns' },
      { keys: ['F'], action: 'Jump to next Potential Map' },
      { keys: ['K'], action: 'Create Map from Hex selection' },
      { keys: ['['], action: 'Decrease 2D Waveform Pitch' },
      { keys: [']'], action: 'Increase 2D Waveform Pitch' },
    ],
    callouts: [
      {
        pin: 1,
        label: '8b/16b/32b/F32 Controls, Wildcard Search & Endianness',
        detail: 'Switch word widths, Hex/Dec formatting, scale/offset display, 8B-32B widths, masked byte search (DE ?? 10) or ASCII search, and inspect Little/Big Endian decodes.',
      },
      {
        pin: 2,
        label: '2D Waveform & ROM Memory Map (Entropy & XREF)',
        detail: 'In Waveform adjust Pitch ([ / ]), toggle 8/16-bit (B) & LE/BE (E), then Select Range -> Extract Map. In ROM Memory Map audit Executable Code, Calibration Zones, Boot/Pointers, High Entropy, Blank 0xFF, Code XREF, and RSA/Sig.',
      },
      {
        pin: 3,
        label: 'Change Ledger, Savepoints & Report Export',
        detail: 'Inspector Change Ledger lists modified byte clusters with one-click Hex jumps, Map Annotations, Quick Savepoints, and HTML/Calibration report export.',
      },
    ],
    steps: [
      'Open Hex Viewer, 2D Binary Waveform, or ROM Memory Map from the Left Activity Rail or View -> Layout Presets.',
      'In Hex Viewer, configure word width, Hex/Dec display, and column pitch (W / M), double-click any cell for guarded Undo/Redo edits, or press K on a range to promote it into a map.',
      'In 2D Waveform, sweep Pitch ([ / ]) until periodic 2D structures align vertically, toggle 8/16-bit (B) and Endianness (E), drag Select Range, and click Extract Map.',
      'In ROM Memory Map, hover the layout bar smoothly, filter Structural Segments (All / Calibration / Code / Boot & Pointers / High Entropy / Blank), and inspect Code XREF / RSA regions.',
    ],
    tip: 'High Entropy zones typically hold compressed payloads, encrypted blocks, or keys rather than plain calibration maps; the Data Inspector continuously decodes BE/LE u8, i8, u16, i16, u32, i32, and IEEE f32 at your cursor.',
    keywords: ['hex', 'hexdump', 'hex editor', '8b', '16b', 'diff', 'wildcard', 'masked search', 'create map', 'promote map', 'change ledger', 'inspector', 'waveform', 'memory map', 'xref', 'code xref', 'entropy', 'high entropy', 'endian', 'rsa', 'pitch', 'segments'],
    termIds: ['memory-map', 'high-entropy', 'code-xref', 'waveform-pitch', 'endianness', 'change-ledger'],
  },
  {
    id: 'diff-checksum',
    index: 6,
    shortTitle: 'Diff, Workbench & CS',
    title: 'Binary Diff, Calibration Workbench (6 Tabs), Checksum 56 Suite & Save',
    subtitle: 'Compare 2-4 ROMs, navigate the 6-tab Calibration Workbench, audit 56 OEM Checksum/CRC engines & RSA/TPROT, and save safely.',
    menuPath: 'Reverse Engineer -> Binary Diff / Calibration Workbench (Ctrl+Shift+W) / File -> Save As...',
    figureCaption: 'Binary Diff cluster view, 56-engine OEM Checksum verification status, and guarded File -> Save As export flow.',
    figureAriaLabel:
      'Binary Diff and Checksum diagram illustrating diff extraction, OEM verification badges, and guarded ROM export.',
    shortcuts: [
      { keys: ['Ctrl', 'B'], action: 'Open Binary Diff Modal' },
      { keys: ['Ctrl', 'Shift', 'W'], action: 'Open Calibration Workbench' },
      { keys: ['Ctrl', 'Shift', 'C'], action: 'Commit delta snapshot' },
      { keys: ['Ctrl', 'Alt', 'Z'], action: 'Rollback to stock ROM' },
      { keys: ['Ctrl', 'S'], action: 'Save active ROM' },
      { keys: ['Ctrl', 'Shift', 'S'], action: 'Save As guarded copy' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Binary Diff, JEDEC Sector Preview & Multi-ROM',
        detail: 'Diff active ROM against a reference file (Ctrl+B, including VBF) with JEDEC flash sector warnings (e.g. Am29F400BT), or compare 2-4 open ROM tabs and copy cell deltas.',
      },
      {
        pin: 2,
        label: '56 OEM Checksums (CRC/SUM), RSA/TPROT & Export Guard',
        detail: 'Runs 56 native OEM engines (Full, Partial, Experimental covering BMW MSS54/MSV80, Bosch MED17/EDC17/MG1, Ford SID208, Volvo M4.4, Saab T5/T7), CRC-16 ARC/CCITT/CRC-32, XDF checksums, CLI JSON plugins, and RSA/TPROT notices without false OK.',
      },
      {
        pin: 3,
        label: 'Calibration Workbench (6 Tabs) & Ostrich 2.0',
        detail: 'Calibration Workbench unifies Auto-Scan, A2L/DAMOS/XDF import, Similar & Migration map porting, Auto Checksums, Edit & Scaling/Scripts, and ECU Tools (HEX/SREC Inspect, BSL Multi-BIN Stacker, TriCore CRC, Ostrich 2.0 SRAM socket).',
      },
    ],
    steps: [
      'Open Reverse Engineer -> Binary Diff (Ctrl+B) to inspect changed blocks against a reference file, or click Multi-ROM Compare when 2-4 ROM tabs are open to copy selective cell differences.',
      'Open Calibration Workbench (Ctrl+Shift+W): use A2L/DAMOS/XDF for advanced definitions, Similar & Migration to port maps across software revisions, or Auto Checksums (56 OEM + Moto).',
      'Check Checksum coverage tiers (Full vs Partial vs Experimental) and any RSA/TPROT advisories; for specialized workflows use ECU Tools (BSL Multi-BIN Stacker, HEX/SREC Inspect, TriCore CRC, or Ostrich 2.0 at 921600 baud).',
      'On File -> Save / Save As... (Ctrl+Shift+S), Export Checksum Modal checks ROM checksum integrity first so you can Verify, Fix Checksum & Export, or Export Unrepaired intentionally without overwriting stock.',
    ],
    tip: 'Partial checksum engines repair calibration CRC/SUM blocks but cannot re-sign OEM RSA/TPROT signatures (flasher correction may still apply). Encrypted/packed DLL plugins remain blocked; prefer native engines or cross-platform CLI JSON plugins.',
    keywords: ['diff', 'binary diff', 'search', 'boolean', 'checksum', 'crc', 'crc16', 'crc32', 'auto-fix', '56 oem', 'mss54', 'sid209', 'volvo', 'm4.4', 'trionic', 'med17', 'edc17', 'mg1', 'simos', 'plugin', 'export guard', 'commit', 'rollback', 'save', 'save as', 'revert', 'stock', 'oem', 'multi-rom', 'ostrich', 'similarity', 'calibration workbench', 'workbench', 'bsl', 'partial', 'rsa', 'tprot'],
    termIds: ['calibration-workbench', 'checksum-crc', 'rsa-tprot', 'similarity-migration', 'ostrich-2'],
  },
  {
    id: 'telemetry-ecu',
    index: 7,
    shortTitle: 'Telemetry & Flash',
    title: 'Live Telemetry (ARC/TRACK), 15,752-Entry Catalogue & ECU Flash',
    subtitle: 'Monitor 20Hz gauges in ARC or TRACK mode, query Super-Catalogue, verify Differential JEDEC & Write-Boundary Guard, and respect safety locks.',
    menuPath: 'Acquisition & ECU -> Driver Profile / Connection / Telemetry / Hardware Flash / Dump',
    figureCaption: '20Hz Telemetry Dashboard, ELM327 / J2534 multi-transport connection, and guarded ECU Read & Flash panel.',
    figureAriaLabel:
      'Telemetry and ECU Flash diagram showing cockpit gauges, transport controls, and hardware safety gating.',
    shortcuts: [
      { keys: ['F9'], action: 'Start/Stop Datalog when ECU Connected' },
      { keys: ['Esc'], action: 'Close active top window' },
    ],
    callouts: [
      {
        pin: 1,
        label: '20Hz Telemetry (ARC / TRACK) & CSV/XDL Playback',
        detail: 'Streams RPM, shift LEDs, gear, speed, TPS, MAP, AFR, ECT, and IAT in curved ARC or linear TRACK cockpit layouts across 5 driver profiles, with F9 Datalog recording (requires Connected ECU) and CSV/ADX/XDL replay.',
      },
      {
        pin: 2,
        label: 'Read-Only Super-Catalogue & Auto-Tune Lock',
        detail: 'Read-only Reference Super-Catalogue indexes 15,752 ECU families, vehicles, JEDEC flash chips, and capability matrices. AFR Auto-Tune Assistant stays recommendation-only with Apply blocked across all 6 compatibility grades.',
      },
      {
        pin: 3,
        label: 'Differential JEDEC, Write-Boundary Guard & 0/12 Seed-Key Block',
        detail: 'Virtual Simulator streams show SIMULATED BENCH DATA and block physical flash. Flash panel includes Read-Only Differential JEDEC Sector Preview, Write-Boundary Guard against bootloader overwrites, and fails closed on all 12 unverified Seed-Key engines.',
      },
    ],
    steps: [
      'Choose a driver profile (obd2:auto, ini_serial, obd2_wifi, adx_serial, or j2534) in Acquisition & ECU and connect on the desktop build (Web Preview keeps hardware adapters safely disabled).',
      'Use Import CSV/XDL for log replay or select virtual_simulator (:dyno, :street, :low_battery) to test ARC/TRACK gauges under SIMULATED BENCH DATA labeling while physical read/write stays locked.',
      'Open Live Telemetry & Auto-Tune -> AFR Auto-Tune Assistant strictly to review candidate cell deltas while Phase 1D.3 safety blocks live auto-apply.',
      'Before desktop hardware Read/Write via OpenPort 2.0, SAE J2534, SocketCAN, DoIP, or FTDI K-Line: verify a full stock backup, inspect Differential Sector & Silicon Preview (JEDEC ID), respect Write-Boundary Guard / BSL recovery rules, and type FLASH.',
    ],
    tip: 'Never attempt live flashing through an ELM327 OBD diagnostic dongle (ELM327 is strictly Read/Diagnostics-Only), and never rely on unverified Seed-Key algorithms against a live vehicle.',
    keywords: ['telemetry', 'rpm', 'arc', 'track', 'afr', 'tps', 'map', 'ect', 'iat', 'adx', 'capability', 'matrix', 'multi-ecu', 'elm327', 'bluetooth', 'wifi', 'auto-baud', 'probe', 'flash', 'differential sector', 'virtual_simulator', 'simulated', 'openport', 'j2534', 'socketcan', 'k-line', 'ftdi', 'com', 'bsl', 'bootloader', 'write-boundary', 'recovery', 'window', 'catalogue', 'jedec', 'autotune', 'seed-key', 'read-only'],
    termIds: ['arc-track', 'afr-tps-map', 'seed-key', 'differential-jedec', 'write-boundary-bsl', 'virtual-simulator'],
  },
  {
    id: 'diag-moto-uds',
    index: 8,
    shortTitle: 'Diagnostics & Moto',
    title: 'Multi-ECU Diagnostics, UDS Active Tests, Moto Lab & Protocol Firewall',
    subtitle: 'Scan 0x7E0..0x7E7 ECM/TCM modules, decode VINs & DTCs, execute UDS routines safely, and use Raw Terminal behind Protocol Firewall.',
    menuPath: 'Acquisition & ECU -> Connection & Session -> Read ECU ID (Diagnostics -> 5 Sub-Tabs)',
    figureCaption: '5 Diagnostics sub-tabs: Overview & DTCs, Live OBD PIDs, UDS Service & Active Tests, Motorcycle Lab, and Raw Terminal.',
    figureAriaLabel:
      'Diagnostics and Motorcycle Lab diagram showing multi-ECU scan, UDS IOControl return button, motorcycle DLC wiring, and terminal console.',
    shortcuts: [
      { keys: ['Enter'], action: 'Send command in Raw Terminal' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Multi-ECU Overview, VIN Decode & 54+ OBD-II PIDs',
        detail: 'Read ECU ID opens Overview & DTCs directly: scan 0x7E0..0x7E7 plus 29-bit CAN, read Mode 02 Freeze Frames, I/M Readiness, offline DTC tables (ISO 3779 VIN check digit), and Mode 01/06 PIDs.',
      },
      {
        pin: 2,
        label: 'UDS Session, DID, Routine & Active Tests (0x10/0x22/0x31/0x2F)',
        detail: 'Enter UDS session 0x10, query DIDs 0x22, invoke RoutineControl 0x31, and run IOControl 0x2F actuator tests always paired with Return Control to ECU (0x00).',
      },
      {
        pin: 3,
        label: 'Motorcycle Lab, DLC Pinouts & Protocol Firewall',
        detail: 'Supports Honda 4-pin K-Line (Tables 11/73/74/60), Euro 5 CAN, Yamaha 3/4-pin, Kawasaki KDS, and Suzuki SDS diagnostics with Modified DLC Pinout diagrams, plus Raw Terminal protected by Protocol Firewall.',
      },
    ],
    steps: [
      'Select Acquisition & ECU -> Connection & Session -> Read ECU ID on a desktop build with compatible OBD/K-Line/J2534 hardware connected.',
      'Run Scan All ECUs (0x7E0-0x7E7) to inspect battery voltage, VIN, DTC fault memory, I/M Readiness, and Freeze Frame snapshots, or switch to Live OBD PIDs for streaming Mode 01/06 channels.',
      'In UDS Service & Active Tests, test actuators strictly with engine conditions verified safe and always click Return Control to ECU (0x00) before disconnecting.',
      'For motorcycles, verify the Modified DLC Pinout Guide (GND P4/5, K-Line P7, +12V P16) carefully; when inspecting raw bus traffic in Raw Terminal, Protocol Firewall intercepts unsafe raw commands automatically.',
    ],
    tip: 'ELM327 adapters that fail Legacy K-Line Init often still work cleanly on Euro 5 CAN motorcycles, whereas Honda 4-pin (70ms/120ms wakeup) and KDS/SDS bikes are far more reliable over FTDI Raw K-Line or OpenPort 2.0.',
    keywords: ['diagnostics', 'multi-ecu', 'dtc', 'vin', 'freeze frame', 'readiness', 'pid', 'did', 'uds', '0x31', '0x2f', 'active test', 'motorcycle', 'moto', 'honda', 'yamaha', 'kawasaki', 'kds', 'suzuki', 'sds', 'pinout', 'dlc', 'terminal', 'raw', 'protocol firewall', 'firewall', 'euro5', 'read ecu id', 'j2534', 'doip', 'socketcan'],
    termIds: ['obd-pid-dtc', 'uds-services', 'protocol-firewall', 'kline-j2534-doip'],
  },
];

registerTutorialChapters('en', TUTORIAL_CHAPTERS_EN);
