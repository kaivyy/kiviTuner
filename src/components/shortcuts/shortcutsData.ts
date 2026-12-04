export interface ShortcutItem {
  id: string;
  category:
    | 'Navigation & Workspace'
    | '2D Heatmap Matrix'
    | '3D Surface View'
    | '2D Waveform'
    | 'Hex Viewer'
    | 'Acquisition';
  keys: string[];
  action: string;
  description: string;
}

export type CategoryFilter =
  | 'All'
  | 'Navigation & Workspace'
  | '2D Heatmap Matrix'
  | '3D Surface View'
  | '2D Waveform'
  | 'Hex Viewer'
  | 'Acquisition';

export const SHORTCUTS_REGISTRY: ShortcutItem[] = [
  // 1. Navigation & Workspace
  {
    id: 'nav-smart-import',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'Shift', 'O'],
    action: 'Smart Open / Import',
    description: 'Auto-detect and load BIN, HEX, S19, VBF, XDF, A2L, DAMOS, OLS, or CSV files',
  },
  {
    id: 'nav-command-palette',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'K'],
    action: 'Command Palette',
    description: 'Search workspace commands and jump directly to calibrated maps',
  },
  {
    id: 'nav-close-tab',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'W'],
    action: 'Close Active Tab',
    description: 'Close the active editor or tool workspace tab',
  },
  {
    id: 'nav-open-workbench',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'Shift', 'W'],
    action: 'Calibration Workbench',
    description: 'Open 6-tab Calibration Workbench (Blind V3, Defs, Similarity, Checksums, Solver, Tools)',
  },
  {
    id: 'nav-undo',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'Z'],
    action: 'Undo Calibration Edit',
    description: 'Revert the most recent calibration byte or table change',
  },
  {
    id: 'nav-open-rom',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'O'],
    action: 'Open Binary ROM',
    description: 'Browse and load binary calibration file (.bin, .rom)',
  },
  {
    id: 'nav-save-rom',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'S'],
    action: 'Save Modified ROM',
    description: 'Export and download modified binary calibration image',
  },
  {
    id: 'nav-save-as',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'Shift', 'S'],
    action: 'Save As...',
    description: 'Save calibration under a new filename or revision',
  },
  {
    id: 'nav-load-xdf',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'D'],
    action: 'Load XDF Definition',
    description: 'Import definition file with table, axis, and scalar addresses',
  },
  {
    id: 'nav-open-diff',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'B'],
    action: 'Binary Diff Engine',
    description: 'Open diff modal to compare against base or reference ROM',
  },
  {
    id: 'nav-open-scan',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'F'],
    action: 'Heuristic Map Scanner',
    description: 'Run automatic table and axis detector across binary data',
  },
  {
    id: 'nav-split-view',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', '\\'],
    action: 'Toggle Split 2D+3D View',
    description: 'Switch between single table, split 2D+3D, or full surface view',
  },
  {
    id: 'nav-commit-project',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'Shift', 'C'],
    action: 'Commit Project Snapshot',
    description: 'Record a named checkpoint of current binary byte deltas',
  },
  {
    id: 'nav-rollback-project',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'Alt', 'Z'],
    action: 'Rollback Changes',
    description: 'Revert modified calibration bytes back to original loaded ROM',
  },
  {
    id: 'nav-redo',
    category: 'Navigation & Workspace',
    keys: ['Ctrl', 'Y'],
    action: 'Redo Calibration Edit',
    description: 'Reapply undone calibration changes (Ctrl+Shift+Z also supported)',
  },
  {
    id: 'nav-shortcuts',
    category: 'Navigation & Workspace',
    keys: ['F1'],
    action: 'Keyboard Shortcuts',
    description: 'Open this keyboard shortcuts quick reference modal',
  },
  {
    id: 'nav-escape',
    category: 'Navigation & Workspace',
    keys: ['Esc'],
    action: 'Close / Cancel',
    description: 'Close active modal, flyout menu, or clear cell selection',
  },

  // 2. 2D Heatmap Matrix
  {
    id: 'mat-increment',
    category: '2D Heatmap Matrix',
    keys: ['+'],
    action: 'Increment Value',
    description: 'Add 1 to all cells within the current selection',
  },
  {
    id: 'mat-decrement',
    category: '2D Heatmap Matrix',
    keys: ['-'],
    action: 'Decrement Value',
    description: 'Subtract 1 from all cells within the current selection',
  },
  {
    id: 'mat-scale',
    category: '2D Heatmap Matrix',
    keys: ['%'],
    action: 'Scale Percentage',
    description: 'Multiply selected cells by a percentage factor',
  },
  {
    id: 'mat-set',
    category: '2D Heatmap Matrix',
    keys: ['='],
    action: 'Set Constant',
    description: 'Assign a fixed value directly to all selected cells',
  },
  {
    id: 'mat-smooth',
    category: '2D Heatmap Matrix',
    keys: ['S'],
    action: 'Smooth 3x3',
    description: 'Apply Gaussian smoothing filter across selected region',
  },
  {
    id: 'mat-interp-2d',
    category: '2D Heatmap Matrix',
    keys: ['I'],
    action: 'Bilinear 2D Interpolation',
    description: 'Interpolate cell values bilinearly between selection corners',
  },
  {
    id: 'mat-interp-h',
    category: '2D Heatmap Matrix',
    keys: ['H'],
    action: 'Horizontal Interpolate',
    description: 'Interpolate each row linearly between left and right bounds',
  },
  {
    id: 'mat-interp-v',
    category: '2D Heatmap Matrix',
    keys: ['V'],
    action: 'Vertical Interpolate',
    description: 'Interpolate each column linearly between top and bottom bounds',
  },
  {
    id: 'mat-select-all',
    category: '2D Heatmap Matrix',
    keys: ['Ctrl', 'A'],
    action: 'Select All Cells',
    description: 'Select the entire active 2D table grid',
  },
  {
    id: 'mat-copy',
    category: '2D Heatmap Matrix',
    keys: ['Ctrl', 'C'],
    action: 'Copy Selection',
    description: 'Copy selected cell matrix to clipboard buffer',
  },
  {
    id: 'mat-paste',
    category: '2D Heatmap Matrix',
    keys: ['Ctrl', 'V'],
    action: 'Paste Cells',
    description: 'Paste clipboard values starting at active cursor',
  },
  {
    id: 'mat-arrows',
    category: '2D Heatmap Matrix',
    keys: ['Arrow Keys'],
    action: 'Navigate Cursor',
    description: 'Move active cell selection up, down, left, or right',
  },
  {
    id: 'mat-shift-arrows',
    category: '2D Heatmap Matrix',
    keys: ['Shift', 'Arrow Keys'],
    action: 'Extend Selection',
    description: 'Expand or contract rectangular multi-cell selection block',
  },
  {
    id: 'mat-coarse-inc',
    category: '2D Heatmap Matrix',
    keys: ['PageUp'],
    action: 'Coarse Step Increment',
    description: 'Increase selected cells by configured Coarse Step multiplier',
  },
  {
    id: 'mat-coarse-dec',
    category: '2D Heatmap Matrix',
    keys: ['PageDown'],
    action: 'Coarse Step Decrement',
    description: 'Decrease selected cells by configured Coarse Step multiplier',
  },
  {
    id: 'mat-interp-outer',
    category: '2D Heatmap Matrix',
    keys: ['O'],
    action: 'Outer Linear Interpolation',
    description: 'Interpolate selection interior linearly from outer boundary values',
  },
  {
    id: 'mat-interp-cubic',
    category: '2D Heatmap Matrix',
    keys: ['C'],
    action: 'Cubic Catmull-Rom Interpolation',
    description: 'Smoothly fit selected cells using Catmull-Rom cubic splines',
  },
  {
    id: 'mat-paste-special',
    category: '2D Heatmap Matrix',
    keys: ['Ctrl', 'Shift', 'V'],
    action: 'Paste Special',
    description: 'Open Paste Special modal (Add, Multiply, or Raw Hex)',
  },
  {
    id: 'mat-edit-cell',
    category: '2D Heatmap Matrix',
    keys: ['Enter'],
    action: 'Edit Active Cell',
    description: 'Start inline numeric editing at the active cursor cell',
  },
  {
    id: 'mat-revert-sel',
    category: '2D Heatmap Matrix',
    keys: ['Delete'],
    action: 'Revert Selection to Stock',
    description: 'Restore selected cells back to original baseline values (Backspace also supported)',
  },

  // 3. 3D Surface View
  {
    id: 'sur-rotate',
    category: '3D Surface View',
    keys: ['Left Click', 'Drag'],
    action: 'Rotate Camera',
    description: 'Orbit camera around calibration mesh center (Yaw & Pitch)',
  },
  {
    id: 'sur-pan',
    category: '3D Surface View',
    keys: ['Right Click', 'Drag'],
    action: 'Pan View',
    description: 'Translate camera perspective across X and Y axes',
  },
  {
    id: 'sur-zoom',
    category: '3D Surface View',
    keys: ['Scroll Wheel'],
    action: 'Zoom In / Out',
    description: 'Smoothly zoom camera distance toward mesh focus',
  },
  {
    id: 'sur-reset',
    category: '3D Surface View',
    keys: ['R'],
    action: 'Reset Camera Preset',
    description: 'Restore default 3D isometric calibration perspective',
  },
  {
    id: 'sur-top',
    category: '3D Surface View',
    keys: ['T'],
    action: 'Top-Down Preset',
    description: 'Switch camera to orthographic 2D contour overhead angle',
  },
  {
    id: 'sur-side',
    category: '3D Surface View',
    keys: ['S'],
    action: 'Side Profile Preset',
    description: 'View calibration surface curvature along the RPM axis',
  },
  {
    id: 'sur-front',
    category: '3D Surface View',
    keys: ['F'],
    action: 'Front Profile Preset',
    description: 'View calibration surface curvature along the load/TPS axis',
  },
  {
    id: 'sur-vertex-drag',
    category: '3D Surface View',
    keys: ['Alt', 'Drag'],
    action: 'Drag Z Vertex',
    description: 'Pull selected surface mesh vertices up or down along the Z axis',
  },
  {
    id: 'sur-step-z',
    category: '3D Surface View',
    keys: ['+'],
    action: 'Adjust Selected Z Up/Down',
    description: 'Use + / - keys (with Shift/Alt modifiers) to step selected Z cell values',
  },

  // 4. 2D Waveform
  {
    id: 'wav-pitch-dec',
    category: '2D Waveform',
    keys: ['['],
    action: 'Decrease Pitch',
    description: 'Decrease bytes per row scanline in waveform viewer',
  },
  {
    id: 'wav-pitch-inc',
    category: '2D Waveform',
    keys: [']'],
    action: 'Increase Pitch',
    description: 'Increase bytes per row scanline in waveform viewer',
  },
  {
    id: 'wav-select-range',
    category: '2D Waveform',
    keys: ['Shift', 'Drag'],
    action: 'Select Binary Range',
    description: 'Highlight address span for map candidate extraction',
  },
  {
    id: 'wav-zoom',
    category: '2D Waveform',
    keys: ['Ctrl', 'Scroll'],
    action: 'Waveform Zoom',
    description: 'Zoom waveform byte amplitude resolution',
  },
  {
    id: 'wav-inspect',
    category: '2D Waveform',
    keys: ['Double Click'],
    action: 'Inspect Address',
    description: 'Pin binary offset and inspect hex/dec values in status bar',
  },
  {
    id: 'wav-bitwidth',
    category: '2D Waveform',
    keys: ['B'],
    action: 'Toggle 8-Bit / 16-Bit',
    description: 'Switch waveform byte decoding between 8-bit and 16-bit words',
  },
  {
    id: 'wav-endian',
    category: '2D Waveform',
    keys: ['E'],
    action: 'Toggle Endianness (LE/BE)',
    description: 'Switch 16-bit waveform decoding between Little and Big Endian',
  },

  // 5. Hex Viewer
  {
    id: 'hex-cols-dec',
    category: 'Hex Viewer',
    keys: ['W'],
    action: 'Decrease Hex Columns',
    description: 'Narrow bytes per row in Hexdump Pro for structural pattern alignment',
  },
  {
    id: 'hex-cols-inc',
    category: 'Hex Viewer',
    keys: ['M'],
    action: 'Increase Hex Columns',
    description: 'Widen bytes per row in Hexdump Pro',
  },
  {
    id: 'hex-mark-next',
    category: 'Hex Viewer',
    keys: ['F'],
    action: 'Next Candidate Mark',
    description: 'Jump to the next Auto-Scan / Potential Map block in Hex viewer (Shift+F for previous)',
  },
  {
    id: 'hex-create-map',
    category: 'Hex Viewer',
    keys: ['K'],
    action: 'Create Map from Selection',
    description: 'Promote selected byte range in Hex viewer directly into a new Map definition',
  },

  // 6. Acquisition & ECU
  {
    id: 'acq-toggle-record',
    category: 'Acquisition',
    keys: ['F9'],
    action: 'Toggle Datalog Recording',
    description: 'Start or stop high-speed ECU datalog recording session',
  },
];
