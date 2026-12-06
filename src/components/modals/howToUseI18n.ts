import type { TutorialChapter } from './howToUseData.ts';

export type HowToUseLanguage = 'en' | 'id';

export const HOW_TO_USE_LANG_STORAGE_KEY = 'kivituner-howto-lang';

export interface HowToUseUiCopy {
  windowTitle: string;
  windowBadge: string;
  closeLabel: string;
  switcherGroupLabel: string;
  langNameEn: string;
  langNameId: string;
  switchToEnAria: string;
  switchToIdAria: string;
  searchLabel: string;
  searchPlaceholder: string;
  clearSearchLabel: string;
  chapterListAriaLabel: string;
  matchingTopicsCount: (matched: number, total: number) => string;
  topicNotFoundTitle: (query: string) => string;
  topicNotFoundHint: string;
  resetSearchButton: string;
  stepOfTotal: (index: number, total: number) => string;
  workflowStepsHeading: string;
  shortcutsHeading: string;
  tipHeading: string;
  safetyBannerHeading: string;
  safetyBannerItems: readonly string[];
  chapterCounter: (index: number, total: number) => string;
  escLabel: string;
  closeKeyLabel: string;
  prevButton: string;
  nextButton: string;
  doneButton: string;
}

export const HOW_TO_USE_UI_COPY: Record<HowToUseLanguage, HowToUseUiCopy> = {
  en: {
    windowTitle: 'How to Use kiviTuner',
    windowBadge: 'Interactive Guide',
    closeLabel: 'Close How to Use window',
    switcherGroupLabel: 'Guide language switcher',
    langNameEn: 'English',
    langNameId: 'Indonesia',
    switchToEnAria: 'Switch How to Use guide language to English',
    switchToIdAria: 'Switch How to Use guide language to Indonesian',
    searchLabel: 'Search kiviTuner guide topics',
    searchPlaceholder: 'Search workflows (Blind V3, 55 OEM, XDF, Waveform, ELM327, UDS, Seed-Key)...',
    clearSearchLabel: 'Clear guide search',
    chapterListAriaLabel: 'Guide chapter list',
    matchingTopicsCount: (matched, total) => `${matched} of ${total} topics`,
    topicNotFoundTitle: (query) => `No topics matching "${query}"`,
    topicNotFoundHint: 'Try keywords such as ROM, Blind V3, Provenance, Checksum, Multi-ROM, Seed-Key, or UDS.',
    resetSearchButton: 'Reset Search',
    stepOfTotal: (index, total) => `Chapter ${index} of ${total}`,
    workflowStepsHeading: 'Workflow Steps',
    shortcutsHeading: 'Shortcuts:',
    tipHeading: 'Practical Note:',
    safetyBannerHeading: 'Safety & Verification Boundaries:',
    safetyBannerItems: [
      'ECU Identity distinguishes Confirmed, Unknown, and Conflict honestly',
      '12 Seed-Key engines remain bench/simulated only (blocked on live ECU)',
      'AFR Auto-Tune Apply is blocked across all compatibility grades',
    ],
    chapterCounter: (index, total) => `Chapter ${index} / ${total}`,
    escLabel: 'Esc',
    closeKeyLabel: 'Close',
    prevButton: 'Previous',
    nextButton: 'Next',
    doneButton: 'Done',
  },
  id: {
    windowTitle: 'Cara Menggunakan kiviTuner',
    windowBadge: 'Panduan Interaktif',
    closeLabel: 'Tutup jendela Panduan',
    switcherGroupLabel: 'Pengalih bahasa panduan',
    langNameEn: 'English',
    langNameId: 'Indonesia',
    switchToEnAria: 'Ubah bahasa panduan ke Bahasa Inggris',
    switchToIdAria: 'Ubah bahasa panduan ke Bahasa Indonesia',
    searchLabel: 'Cari topik panduan kiviTuner',
    searchPlaceholder: 'Cari alur kerja (Blind V3, 55 OEM, XDF, Waveform, ELM327, UDS, Seed-Key)...',
    clearSearchLabel: 'Hapus pencarian panduan',
    chapterListAriaLabel: 'Daftar bab panduan',
    matchingTopicsCount: (matched, total) => `${matched} dari ${total} topik`,
    topicNotFoundTitle: (query) => `Topik "${query}" tidak ditemukan`,
    topicNotFoundHint: 'Coba kata kunci seperti ROM, Blind V3, Provenance, Checksum, Multi-ROM, Seed-Key, atau UDS.',
    resetSearchButton: 'Reset Pencarian',
    stepOfTotal: (index, total) => `Langkah ${index} dari ${total}`,
    workflowStepsHeading: 'Urutan Penggunaan',
    shortcutsHeading: 'Pintasan:',
    tipHeading: 'Catatan Praktis:',
    safetyBannerHeading: 'Batas Keamanan & Verifikasi:',
    safetyBannerItems: [
      'Identitas ECU membedakan Confirmed, Unknown, dan Conflict secara jujur',
      '12 algoritma Seed-Key masih mode bench/simulasi (diblokir untuk ECU live)',
      'Tombol Apply AFR Auto-Tune dikunci di seluruh compatibility grade',
    ],
    chapterCounter: (index, total) => `Bab ${index} / ${total}`,
    escLabel: 'Esc',
    closeKeyLabel: 'Tutup',
    prevButton: 'Sebelumnya',
    nextButton: 'Berikutnya',
    doneButton: 'Selesai',
  },
};

export interface TutorialSceneStrings {
  explorerSearchPlaceholder: string;
  explorerAddTitle: string;
  explorerReviewTitle: string;
  explorerReviewLine1: string;
  explorerReviewLine2: string;
  explorerReviewLine3: string;
  tablesCurveHint: string;
  scalarEditSync: string;
  scalarUndoHint: string;
  hexClickCluster1: string;
  hexClickCluster2: string;
  diffExtractHint: string;
  diffSaveSafeHint: string;
  telemetryLayoutHint: string;
  telemetryDtcHint: string;
  telemetryFloatHint: string;
}

export const TUTORIAL_SCENE_STRINGS: Record<HowToUseLanguage, TutorialSceneStrings> = {
  en: {
    explorerSearchPlaceholder: 'Filter map name or offset...',
    explorerAddTitle: '+ ADD DEFINITION',
    explorerReviewTitle: 'REVIEW SCAN CANDIDATES',
    explorerReviewLine1: 'Click amber items in Explorer',
    explorerReviewLine2: 'to jump to the ROM offset,',
    explorerReviewLine3: 'then choose Promote Map.',
    tablesCurveHint: '1D Curve: Stock (dashed)',
    scalarEditSync: 'Decimal / Hex / Binary stay synced',
    scalarUndoHint: 'Undo (Ctrl+Z) / Redo (Ctrl+Y) ready',
    hexClickCluster1: 'Click a delta cluster row',
    hexClickCluster2: 'to jump directly in Hex.',
    diffExtractHint: 'Extract changed blocks into a new map',
    diffSaveSafeHint: 'Ctrl+Shift+S keeps your stock file untouched',
    telemetryLayoutHint: '0.0 px locked cockpit layout during sweep',
    telemetryDtcHint: 'Read, clear DTCs, & confirmed ECU reset',
    telemetryFloatHint: 'Drag, Pin to top, 8-edge Resize window',
  },
  id: {
    explorerSearchPlaceholder: 'Cari nama map atau offset...',
    explorerAddTitle: '+ TAMBAH DEFINISI',
    explorerReviewTitle: 'TINJAU KANDIDAT SCAN',
    explorerReviewLine1: 'Klik item amber di Explorer',
    explorerReviewLine2: 'untuk lompat ke offset ROM,',
    explorerReviewLine3: 'lalu pilih Promote Map.',
    tablesCurveHint: '1D Curve: Stock (putus)',
    scalarEditSync: 'Edit Decimal / Hex / Binary sinkron',
    scalarUndoHint: 'Undo (Ctrl+Z) / Redo (Ctrl+Y) tersedia',
    hexClickCluster1: 'Klik baris klaster untuk',
    hexClickCluster2: 'melompat ke offset Hex.',
    diffExtractHint: 'Ekstrak blok diff langsung ke peta baru',
    diffSaveSafeHint: 'Ctrl+Shift+S menjaga file stok tetap aman',
    telemetryLayoutHint: 'Layout terkunci stabil 0.0px saat sweep',
    telemetryDtcHint: 'Baca, hapus DTC, & reset ECU terkonfirmasi',
    telemetryFloatHint: 'Geser bebas, Pin ke atas, Resize 8 sisi',
  },
};

export const TUTORIAL_CHAPTERS_EN: readonly TutorialChapter[] = [
  {
    id: 'workspace',
    index: 1,
    shortTitle: 'Quick Start',
    title: 'Quick Start, Multi-ROM Tabs, Smart Import & Workspace Layout',
    subtitle: 'Open ROM binaries, load definitions cleanly, switch dark/light themes, and arrange docked or floating views.',
    menuPath: 'File -> Open ROM... / Smart Open / Import... / Definition (XDF) -> Load...',
    figureCaption: 'Main Menu Bar, Checksum pill, Left Activity Rail, Split-View panes, and Workspace Tab Bar.',
    figureAriaLabel:
      'Workspace overview showing Menu Bar, Checksum status pill, Activity Rail, and split-pane editor.',
    shortcuts: [
      { keys: ['Ctrl', 'O'], action: 'Open ROM BIN file' },
      { keys: ['Ctrl', 'Shift', 'O'], action: 'Smart Open / Import package' },
      { keys: ['Ctrl', 'D'], action: 'Load XDF definition' },
      { keys: ['Ctrl', 'K'], action: 'Open Command Palette' },
      { keys: ['F1'], action: 'Open Keyboard Shortcuts' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Menu Bar, Checksum & Update Pill',
        detail: 'Provides 7 top menus (File, Edit, XDF, View, Reverse, ECU, Help), CS status pill (CHK/OK/PART/BAD), active Delta counter, Dark/Light theme switcher, and Updates checker.',
      },
      {
        pin: 2,
        label: 'Left Activity Rail & Engineering Toolkit',
        detail: 'Quick-toggle Map Explorer, Discovery Scanner, Hex Viewer, 2D Waveform, ROM Memory Map, Calibration Workbench, Read & Flash Panel, Binary Diff, Inspector, and 12 read-only Toolkit calculators.',
      },
      {
        pin: 3,
        label: 'Multi-ROM Tabs, Split Panes & Pop-Out Windows',
        detail: 'Switch independent ROM documents per tab, enable side-by-side Split View or Split 3D, and use Pop Out or Detach to move tools or tables into independent floating windows.',
      },
    ],
    steps: [
      'Use File -> Open ROM... (Ctrl+O) or Smart Open / Import... (Ctrl+Shift+O) to load .bin, .ori, .rom, .phf, Intel HEX, Motorola S19, VBF, .kiviproj workspaces, or definition packs (.xdf, .a2l, .damos, .kp, .ols, .ini, XML).',
      'When importing a definition pack, kiviTuner reconciles ECU Identity (Confirmed, Unknown, or Conflict), scores compatibility, decrypts password-protected XDFs if prompted, and opens Smart Import Confirmation with Evidence Provenance before applying.',
      'Drag vertical/horizontal SplitResizeHandles to resize Explorer or Right Dock (double-click resets width; drag past collapse threshold to close) and switch Dark/Light themes from the rail or View menu.',
      'Press Ctrl+K for Command Palette search across workspace actions, or F1 for the searchable Keyboard Shortcuts cheatsheet.',
    ],
    tip: 'Unloading definitions (Unload Defs) removes active maps cleanly while preserving your loaded ROM buffer and edit history; re-exporting .xdf keeps headers, lookup refs, visibility levels, and Read-Only flags intact.',
    keywords: ['open', 'rom', 'bin', 'ori', 'phf', 'xdf', 'a2l', 'damos', 'ini', 'xml', 'include', 'merge', 'csv', 'adx', 'signature', 'theme', 'dark', 'light', 'command palette', 'workspace', 'multi-rom', 'tab', 'pop out', 'detach', 'split', 'update', 'smart import', 'provenance', 'toolkit', 'memory map', 'shortcuts', 'f1'],
  },
  {
    id: 'explorer',
    index: 2,
    shortTitle: 'Map Explorer',
    title: 'Map Explorer Simple/Advanced, Filters Popover, Reconciliation & Coupled Maps',
    subtitle: 'Search calmly in beginner Simple mode, open structured Filters or toggle Adv syntax, resolve source conflicts in Inspector, and navigate with Arrow keys.',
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
        label: 'Beginner Simple Default, Filters Popover & Adv Mode',
        detail: 'Starts clutter-free with plain-text search and a single Filters trigger (Source All/Defs/Blind/Custom, Type 2D/1D/1x1, Status Conflicts/Stale/Modified/Verified, Modified-only toggle, Visibility Level 0-10). Toggle Simple -> Adv for boolean help and prefixes like cat:, kind:, unit:, addr:, source:, status:.',
      },
      {
        pin: 2,
        label: 'Canonical Identity & Inspector Sources & Conflicts',
        detail: 'Merges XDF, A2L, DAMOS, ECU XML, KP, INI, .kivi.json, and Blind V3 without duplicating compatible maps; flags incompatible definitions with Conflict badges and surfaces Canonical Key copy, Stale check status, and explicit source resolution in Inspector.',
      },
      {
        pin: 3,
        label: 'Blind V3 Discovery, Reviews & Candidate Promotion',
        detail: 'Open Discovery Scanner -> Auto-Scan V3 to detect unmapped tables, review Confirm/Reject decisions persisted per ROM SHA-256, distill custom rules from verified defs, or export discovered maps to .xdf/.ols/.kivi.json.',
      },
    ],
    steps: [
      'Use beginner Simple mode for quick name, folder, or 0x offset filtering, and open Filters when narrowing by Source, Geometry (2D/1D/1x1), Status (Conflicts/Stale/Modified), or Visibility Level (0-10).',
      'Click Simple -> Adv when you want inline syntax hints and advanced expressions such as kind:2d AND cat:fuel or status:conflict unit:deg.',
      'Whenever multiple definitions disagree at an address, select the Conflict-badged map and use Inspector -> Sources & Conflicts to inspect field diffs, copy Canonical Key, re-verify, or choose an active source.',
      'Navigate folders and maps with Arrow keys + Enter, hover any row for Split/Properties/Remove actions, or click Unload to clear external defs while keeping your ROM and Blind/Custom maps intact.',
    ],
    tip: 'ROM byte, axis, or source changes automatically stamp affected verification checks as Stale so prior results never mislead you; use Re-verify Workspace anytime after editing.',
    keywords: ['explorer', 'folder', 'filter', 'filters', 'simple', 'advanced', 'boolean', 'and', 'or', 'not', 'vislevel', 'visibility', 'readonly', 'lock', '2d', '1d', '1x1', 'candidate', 'potential maps', 'category', 'xdf', 'conflict', 'stale', 'canonical', 'reconcile', 'unload', 'coupled', 'multi-rom', 'kiviproj', 'blind v3', 'reviews', 'provenance', 'properties'],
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
        detail: 'Keyboard +/- and PageUp/PageDown honor table Fine/Coarse step settings; Sync Group tables confirm before propagating edits across parallel cylinder/bank maps.',
      },
      {
        pin: 2,
        label: 'Table Math (+, -, %, =, Smooth, Interpolate) & Axis Rescale',
        detail: 'Apply offset, percentage scaling (P), 3x3 smoothing, Bilinear/Horizontal/Vertical/Outer/Cubic interpolation, Paste Special, and Axis Breakpoint edits with optional Z-table resampling (serialized write queue).',
      },
      {
        pin: 3,
        label: '3D Surface HUD, Row Slice Chart & Read-Only Toolkit',
        detail: 'Rotate 3D Mesh/Wireframe/Bar views (Iso/Top/Front/Side), drag Z-vertices with Alt+Drag, inspect 2D row slice curves, or run 12 Read-Only calculators in the Engineering Toolkit.',
      },
    ],
    steps: [
      'Select a 2D map or 1D curve from Map Explorer; if the map belongs to a Sync Group, confirm propagation on first edit (or enable Always Auto-Sync for that session).',
      'Drag across cells and apply Fine/Coarse steps (+/-, PageUp/PageDown), Percentage Adjust (% / P), Math formulas, Smoothing (S), or Interpolation (I / O / C), or press Delete/Backspace to revert selected cells to stock.',
      'Click Edit Axes to modify ROM X/Y breakpoints linearly or cell-by-cell in Axis Rescale Dialog, optionally resampling Z values along the updated axis grid.',
      'Toggle Split 3D or Full 3D (Ctrl+\\) for interactive vertex inspection, open the 2D Row Slice Profile chart, or open Toolkit (desktop build, Read-Only) for fueling, airflow, timing, torque, sensor, and DTC calculations.',
    ],
    tip: 'All store mutations serialize through an ordered backend queue so concurrent table edits, axis updates, and checksum verification never race. Read-Only maps block edits across both UI controls and store writes.',
    keywords: ['table', 'heatmap', '2d', '3d', 'surface', 'curve', '1d', 'smooth', 'interpolation', 'math', 'sync group', 'fine step', 'coarse step', 'readonly', 'lsb', 'toolkit', 'calculator', 'rescale', 'axis', 'outer', 'cubic', 'paste special', 'revert'],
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
        label: 'Baseline Delta & Revert Stock Control',
        detail: 'Compares active scalar/bit states directly against loaded stock baseline with one-click Revert to Stock and Sync Group guards.',
      },
    ],
    steps: [
      'Select the 1x1 tab in Map Explorer or create a new parameter via Definition -> Create 1x1 Scalar / Create Bitmask Flag.',
      'If a Value Lookup Table is linked, choose a validated option from the Lookup dropdown; Lookup-Only parameters disable raw free-form entry to prevent invalid constants.',
      'For numerical scalars, type calibrated engineering values, hold Shift while stepping for Coarse Step increments, or apply exact Raw Hex bytes directly.',
      'Toggle individual bitmask switches for hardware/diagnostic configuration flags, and use Check Float Roundtrip / Revert Stock whenever verifying encoding.',
    ],
    tip: 'If scaling formula evaluation fails on an invalid expression or out-of-range ROM axis, raw values remain readable while engineering editing is safely locked until the equation is corrected in Map Properties.',
    keywords: ['scalar', '1x1', 'bitmask', 'flag', 'switch', 'bit', 'hex', 'binary', 'grid view', 'lookup', 'lookup only', 'float'],
  },
  {
    id: 'hex-reverse',
    index: 5,
    shortTitle: 'Hex, Wave & MemMap',
    title: 'Hexdump Pro, 2D Waveform, ROM Memory Map & Change Ledger',
    subtitle: 'Inspect 8/16/32/f32 words, sweep 2D Waveform Pitch, audit Structural Segments & Code XREF, and jump via Change Ledger.',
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
        label: '8b/16b/32b/F32 Controls, Wildcard Search & Diff Highlight',
        detail: 'Switch word widths, Hex/Dec formatting, display scale/offset, 8B-32B column widths, masked byte search (e.g. DE ?? 10) or ASCII search, and stock diff highlighting.',
      },
      {
        pin: 2,
        label: '2D Waveform Viewer & ROM Memory Map',
        detail: 'In Waveform adjust Pitch ([ / ]), toggle 8/16-bit (B) and LE/BE (E), then Select Range -> Extract Map; in ROM Memory Map filter Structural Segments, inspect Code XREF & RSA zones, and jump straight to Hex or Waveform.',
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
      'In 2D Waveform, sweep Pitch ([ / ]) until periodic 2D structures align vertically, toggle 8/16-bit and Endianness, drag Select Range, and click Extract Map.',
      'In ROM Memory Map, hover the ROM Layout bar to inspect offsets smoothly (clicking jumps cleanly to Hex), filter Structural Segments (All / Calibration / Code / Boot / High Entropy / Blank), and review Code XREF / RSA regions.',
    ],
    tip: 'The Hex Data Inspector continuously decodes big-endian and little-endian u8, i8, u16, i16, u32, i32, and IEEE f32 interpretations at the active cursor address.',
    keywords: ['hex', 'hexdump', 'hex editor', '8b', '16b', 'diff', 'wildcard', 'masked search', 'create map', 'promote map', 'change ledger', 'inspector', 'waveform', 'memory map', 'xref', 'rsa', 'pitch', 'segments'],
  },
  {
    id: 'diff-checksum',
    index: 6,
    shortTitle: 'Diff & Checksum',
    title: 'Binary Diff, Multi-ROM Compare, Checksum 55 Engine Suite & Guarded Save',
    subtitle: 'Compare 2-4 ROMs, audit Full/Partial/Experimental checksums and RSA/TPROT blocks, and export safely via Checksum Guard.',
    menuPath: 'Reverse Engineer -> Binary Diff / Checksum & Integrity / File -> Save As...',
    figureCaption: 'Binary Diff cluster view, 55-engine OEM Checksum verification status, and guarded File -> Save As export flow.',
    figureAriaLabel:
      'Binary Diff and Checksum diagram illustrating diff extraction, OEM verification badges, and guarded ROM export.',
    shortcuts: [
      { keys: ['Ctrl', 'B'], action: 'Open Binary Diff Modal' },
      { keys: ['Ctrl', 'Shift', 'C'], action: 'Commit delta snapshot' },
      { keys: ['Ctrl', 'Alt', 'Z'], action: 'Rollback to stock ROM' },
      { keys: ['Ctrl', 'S'], action: 'Save active ROM' },
      { keys: ['Ctrl', 'Shift', 'S'], action: 'Save As guarded copy' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Binary Diff, JEDEC Sector Preview & Multi-ROM Compare',
        detail: 'Diff active ROM against any reference file (Ctrl+B, including VBF) with JEDEC flash sector warnings (e.g. Am29F400BT), or compare 2-4 open ROM tabs in Multi-ROM Map Compare and copy cell deltas.',
      },
      {
        pin: 2,
        label: '55 Engine OEM Checksums, Outcome Breakdown & External CLI Plugins',
        detail: 'Runs 55 native OEM engines (Full, Partial, and Experimental tiers covering BMW MSS54/MSV80, Bosch MED17/EDC17/MG1, GM E38/E39/E92, VAG Simos/DQ250/DQ381, Ford SID208, Volvo M4.4, Saab T5/T7), separating recognition, structural validity, match, and repair permission cleanly without false OK.',
      },
      {
        pin: 3,
        label: 'Export Checksum Guard, Stock Registry & Calibration Workbench',
        detail: 'Calibration Workbench adds Similarity & Migration porting, Calibration Scripting, Stock ROM Hash Registry verification, Moates Ostrich 2.0 (SRAM socket only), and Save As pre-export checksum gating.',
      },
    ],
    steps: [
      'Open Reverse Engineer -> Binary Diff (Ctrl+B) to inspect changed blocks against a reference binary, or click Multi-ROM Compare when 2-4 ROM tabs are open to copy selective cell differences from a donor ROM.',
      'Open Calibration Workbench -> Auto Checksums to auto-detect automotive OEM (55) or Motorcycle algorithms; check Coverage (Full vs Partial vs Experimental) and inspect any RSA/TPROT or PKI signature advisories before repair.',
      'For custom checksums, evaluate XDF <XDFCHECKSUM>, Blind Checksum Sweep, Custom JSON rules, or external CLI JSON / statically inspected PE32 plugins (encrypted/packed DLLs remain safely blocked from auto-execution).',
      'On File -> Save / Save As... (Ctrl+Shift+S), Export Checksum Modal checks ROM checksum integrity first so you can Verify, Fix Checksum & Export, or Export Unrepaired intentionally without overwriting stock.',
    ],
    tip: 'kiviTuner never claims false OK on unsupported families (such as Toyota 2GD, VAG PCR2.1, DQ400E) or partial OBD reads missing descriptors (such as PPD1.5); flasher hardware checksum calculation still applies for RSA-signed blocks.',
    keywords: ['diff', 'binary diff', 'search', 'boolean', 'checksum', 'auto-fix', '55 oem', 'mss54', 'sid209', 'volvo', 'm4.4', 'trionic', 'med17', 'edc17', 'mg1', 'simos', 'plugin', 'export guard', 'commit', 'rollback', 'save', 'save as', 'revert', 'stock', 'oem', 'multi-rom', 'ostrich', 'similarity', 'partial', 'rsa', 'tprot'],
  },
  {
    id: 'telemetry-ecu',
    index: 7,
    shortTitle: 'Telemetry & Flash',
    title: 'Live Telemetry, 15,752-Entry Catalogue, Safety Locks & ECU Read/Flash',
    subtitle: 'Monitor 20Hz live or simulated bench telemetry, browse the read-only Super-Catalogue, verify safety locks, and flash cautiously.',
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
        label: '20Hz Telemetry Cockpit & CSV/XDL Playback',
        detail: 'Streams RPM, shift LEDs, gear, speed, TPS, MAP, and AFR across 5 driver profiles with F9 Datalog recording (requires live Connected ECU) and CSV/ADX/XDL replay.',
      },
      {
        pin: 2,
        label: 'Read-Only Super-Catalogue & Auto-Tune Lock',
        detail: 'Read-only Reference Super-Catalogue indexes 15,752 ECU families, vehicles, JEDEC flash chips, and flasher capability matrices. AFR Auto-Tune Assistant remains recommendation-only: Apply is blocked across all 6 compatibility grades.',
      },
      {
        pin: 3,
        label: 'Hardware Flash Gates, Simulator Banner & 0/12 Live Seed-Key Block',
        detail: 'Virtual Simulator streams display SIMULATED BENCH DATA: NO PHYSICAL ECU and disable flashing. All 12 Seed-Key engines are marked verified_for_live_hardware: false and stay blocked on live ECUs; Bench/BSL recovery requires verified stock backup & confirmation word FLASH.',
      },
    ],
    steps: [
      'Choose a driver profile (obd2:auto, ini_serial, obd2_wifi, adx_serial, or j2534) in Acquisition & ECU and connect via the desktop build (Web Preview keeps hardware adapters safely disabled).',
      'Use Import CSV/XDL for log replay or select virtual_simulator (:dyno, :street, :low_battery) to test gauges under clear SIMULATED BENCH DATA labeling while physical read/write stays locked.',
      'Open Live Telemetry & Auto-Tune -> AFR Auto-Tune Assistant only to review candidate cell deltas; do not expect one-click Apply while Phase 1D.3 safety blocks live auto-tuning.',
      'Before hardware Read/Write via OpenPort 2.0, SAE J2534, SocketCAN, DoIP, or FTDI/COM K-Line: confirm ECU Identity, verify a full stock backup, verify checksums, review JEDEC sector bounds, type FLASH, and follow bench/bootloader recovery procedures if interrupted.',
    ],
    tip: 'Never attempt live flashing through an ELM327 OBD diagnostic dongle (ELM327 is strictly Read/Diagnostics-Only), and never rely on unverified Seed-Key algorithms against a vehicle in service.',
    keywords: ['telemetry', 'rpm', 'arc', 'track', 'adx', 'capability', 'matrix', 'multi-ecu', 'elm327', 'bluetooth', 'wifi', 'auto-baud', 'probe', 'flash', 'differential sector', 'virtual_simulator', 'simulated', 'openport', 'j2534', 'socketcan', 'k-line', 'ftdi', 'com', 'bootloader', 'recovery', 'window', 'catalogue', 'jedec', 'autotune', 'seed-key', 'read-only'],
  },
  {
    id: 'diag-moto-uds',
    index: 8,
    shortTitle: 'Diagnostics & Moto',
    title: 'Multi-ECU OBD-II Cockpit, UDS Active Tests & Motorcycle Lab',
    subtitle: 'Scan 0x7E0..0x7E7 ECM/TCM modules, decode VINs & DTCs, execute UDS routines safely, and follow Motorcycle DLC pinouts.',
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
        detail: 'Read ECU ID opens Overview & DTCs directly: scan 0x7E0..0x7E7 plus 29-bit CAN, read Mode 02 Freeze Frames, I/M Readiness, offline DTC tables (ISO 3779 VIN check digit decode), and Mode 01/06 PIDs.',
      },
      {
        pin: 2,
        label: 'UDS Session, Reset & Active Tests (0x10/0x22/0x31/0x2F)',
        detail: 'Enter UDS session 0x10, query DIDs 0x22, invoke RoutineControl 0x31, and run IOControl 0x2F actuator tests always paired with Return Control to ECU (0x00).',
      },
      {
        pin: 3,
        label: 'Motorcycle Lab, DLC Pinouts & Raw Terminal',
        detail: 'Supports Honda 4-pin K-Line (Tables 11/73/74/60), Euro 5 CAN, Yamaha 3/4-pin, Kawasaki KDS, and Suzuki SDS diagnostics with Modified DLC Pinout diagrams and raw AT/OBD hex console.',
      },
    ],
    steps: [
      'Select Acquisition & ECU -> Connection & Session -> Read ECU ID with a desktop build and compatible OBD/K-Line/J2534 hardware connected.',
      'Run Scan All ECUs (0x7E0-0x7E7) to inspect battery voltage, VIN, DTC fault memory, I/M Readiness, and Freeze Frame snapshots, or switch to Live OBD PIDs for streaming telemetry.',
      'In UDS Service & Active Tests, test actuators strictly with engine conditions verified safe and always click Return Control to ECU (0x00) before disconnecting.',
      'For motorcycles, consult the Motorcycle Lab Modified DLC Pinout Guide carefully (confirming GND P4/5, K-Line P7, +12V P16) before powering the cable and inspecting raw frames in Raw Terminal.',
    ],
    tip: 'ELM327 v2.1 adapters that fail Legacy K-Line Init often still communicate cleanly on Euro 5 CAN motorcycles, whereas Honda 4-pin (70ms/120ms wakeup) and KDS/SDS bikes are far more reliable over FTDI Raw K-Line or OpenPort 2.0.',
    keywords: ['diagnostics', 'multi-ecu', 'dtc', 'vin', 'freeze frame', 'readiness', 'pid', 'uds', '0x31', '0x2f', 'active test', 'motorcycle', 'moto', 'honda', 'yamaha', 'kawasaki', 'kds', 'suzuki', 'sds', 'pinout', 'dlc', 'terminal', 'raw', 'euro5', 'read ecu id'],
  },
];

export function resolveInitialHowToUseLanguage(): HowToUseLanguage {
  try {
    const saved =
      typeof localStorage !== 'undefined'
        ? localStorage.getItem(HOW_TO_USE_LANG_STORAGE_KEY)
        : null;
    if (saved === 'en' || saved === 'id') {
      return saved;
    }
    if (typeof navigator !== 'undefined' && typeof navigator.language === 'string') {
      return navigator.language.toLowerCase().startsWith('id') ? 'id' : 'en';
    }
  } catch {
    // Storage/navigator may be unavailable in restricted sandboxes.
  }
  return 'en';
}

export function persistHowToUseLanguage(lang: HowToUseLanguage): void {
  try {
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(HOW_TO_USE_LANG_STORAGE_KEY, lang);
    }
  } catch {
    // Non-fatal in private browsing or test DOM without persistence.
  }
}
