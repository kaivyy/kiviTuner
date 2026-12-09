import {
  buildEcuAndHelpMenus,
  findMenuNode,
  collectShortcuts,
  calculateFlyoutPosition,
  type RectLike,
  type PositionResult,
} from './menuModelHelpers.ts';
export { findMenuNode, collectShortcuts, calculateFlyoutPosition, type RectLike, type PositionResult };

import React from 'react';
import { formatShortcutCombo, isMacOS } from '../../lib/keyboardPlatform.ts';

export type MenuNodeType = 'action' | 'submenu' | 'checkbox' | 'radio' | 'separator';

export interface MenuNode {
  id: string;
  label: string;
  type?: MenuNodeType;
  shortcut?: string;
  icon?: React.ReactNode;
  checked?: boolean;
  disabled?: boolean;
  children?: MenuNode[];
  onSelect?: () => void;
}

export interface MenuBarCallbacks {
  onSmartImport?: () => void;
  onOpenRom?: () => void;
  onOpenRomTab?: () => void;
  onCompareRomTabs?: () => void;
  onOpenRecent?: (entryId: string) => void;
  onClearRecentRoms?: () => void;
  onReferenceSlot?: (slot: number) => void;
  onClearReferences?: () => void;
  onSaveRom?: () => void;
  onSaveAsRom?: () => void;
  onExportCsv?: () => void;
  onExportReport?: () => void;
  onCloseRom?: () => void;

  onUndo?: () => void;
  onRedo?: () => void;
  onCommitProject?: () => void;
  onRollbackProject?: () => void;
  onViewLedger?: () => void;
  onCopy?: () => void;
  onPaste?: () => void;
  onPasteSpecial?: (mode: 'add' | 'multiply' | 'hex') => void;
  onSelectAll?: () => void;
  onInvertSelection?: () => void;
  onClearSelection?: () => void;
  onCellMath?: (op: 'add' | 'subtract' | 'scale' | 'set') => void;
  onSmooth3x3?: () => void;
  onInterpolate?: (mode: 'bilinear' | 'horizontal' | 'vertical') => void;

  onLoadXdf?: () => void;
  onUnloadXdf?: () => void;
  onVerifyDefinitions?: () => void;
  onPortDefinitions?: () => void;
  onSaveKiviJson?: () => void;
  onExportDef?: (format: 'xdf' | 'json' | 'ini' | 'kp') => void;
  onImportDef?: () => void;
  onCreateParameter?: (type: 'table' | 'axis' | 'scalar' | 'flag') => void;
  onXdfHeader?: () => void;

  onLayoutChange?: (layout: string) => void;
  onDisplayModeChange?: (mode: string) => void;
  onPaletteChange?: (palette: string) => void;
  onToggleSplitView?: () => void;
  onOpenCommandPalette?: () => void;
  onToggleTheme?: () => void;
  onResetLayout?: () => void;

  onExtractWaveformMap?: () => void;
  onRunScanner?: () => void;
  onScannerSensitivityChange?: (sens: 'strict' | 'balanced' | 'aggressive') => void;
  onClearScanner?: () => void;
  onOpenDiffModal?: () => void;
  onQuickDiff?: (target: 'base' | 'stage1') => void;
  onExtractDiffs?: () => void;
  onVerifyChecksum?: () => void;
  onFixChecksum?: () => void;

  onDriverChange?: (driver: string) => void;
  onConnectEcu?: () => void;
  onDisconnectEcu?: () => void;
  onReadEcuId?: () => void;
  /** Opens reference catalogue. */
  onOpenCatalogue?: () => void;
  /** Opens calibration workbench modal. */
  onOpenWorkbench?: () => void;
  onToggleTelemetry?: () => void;
  onToggleCrosshairSync?: () => void;
  onAfrAutoTune?: () => void;
  onStartLogging?: () => void;
  onStopLogging?: () => void;
  onExportLogCsv?: () => void;
  onReadFlash?: () => void;
  onWriteFlash?: () => void;

  onOpenHowToUse?: () => void;
  onOpenShortcuts?: () => void;
  onResetSettings?: () => void;
  onCheckForUpdates?: () => void;
  onAbout?: () => void;
}

export interface MenuBarRecentRom {
  id: string;
  label: string;
  size: number;
  sha256: string;
}

export interface MenuBarState {
  romLoaded?: boolean;
  hasDefinitions?: boolean;
  canUndo?: boolean;
  canRedo?: boolean;
  currentLayout?: string;
  displayMode?: string;
  palette?: string;
  scannerSensitivity?: 'strict' | 'balanced' | 'aggressive';
  ecuDriver?: string;
  theme?: 'dark' | 'light';
  crosshairSync?: boolean;
  ecuConnected?: boolean;
  isLogging?: boolean;
  recentRoms?: MenuBarRecentRom[];
}

function applyPlatformShortcuts(nodes: MenuNode[], mac: boolean): MenuNode[] {
  if (!mac) return nodes;
  return nodes.map((node) => ({
    ...node,
    ...(node.shortcut ? { shortcut: formatShortcutCombo(node.shortcut, true) } : {}),
    ...(node.children ? { children: applyPlatformShortcuts(node.children, true) } : {}),
  }));
}

/**
 * Builds the complete 7-menu calibration studio hierarchy.
 */
export function buildDefaultMenuTree(
  cb: MenuBarCallbacks = {},
  state: MenuBarState = {},
  mac = isMacOS()
): MenuNode[] {
  const currentLayout = state.currentLayout ?? 'standard';
  const displayMode = state.displayMode ?? 'eng';
  const palette = state.palette ?? 'thermal';
  const sensitivity = state.scannerSensitivity ?? 'balanced';
  const ecuDriver = state.ecuDriver ?? 'obd2:auto';
  const romLoaded = state.romLoaded ?? false;
  const recentRoms = state.recentRoms ?? [];
  const recentChildren: MenuNode[] =
    recentRoms.length > 0
      ? [
          ...recentRoms.map((entry, idx) => ({
            id: `file-recent-${idx + 1}`,
            label: `${entry.label} (${Math.max(1, Math.round(entry.size / 1024))} KiB)`,
            type: 'action' as const,
            onSelect: () => cb.onOpenRecent?.(entry.id),
          })),
          { id: 'file-recent-sep', label: '', type: 'separator' as const },
          {
            id: 'file-recent-clear',
            label: 'Clear Recent ROMs',
            type: 'action' as const,
            onSelect: cb.onClearRecentRoms,
          },
        ]
      : [
          {
            id: 'file-recent-empty',
            label: 'No recent ROMs yet',
            type: 'action' as const,
            disabled: true,
          },
        ];

  const tree: MenuNode[] = [
    // 1. FILE MENU
    {
      id: 'file',
      label: 'File',
      type: 'submenu',
      children: [
        {
          id: 'file-smart-import',
          label: 'Smart Open / Import...',
          type: 'action',
          shortcut: 'Ctrl+Shift+O',
          onSelect: cb.onSmartImport,
        },
        {
          id: 'file-open',
          label: 'Open ROM...',
          type: 'action',
          shortcut: 'Ctrl+O',
          onSelect: cb.onOpenRom,
        },
        {
          id: 'file-open-tab',
          label: 'Open ROM Tab...',
          type: 'action',
          shortcut: 'Ctrl+T',
          onSelect: cb.onOpenRomTab,
        },
        {
          id: 'file-open-recent',
          label: 'Recent ROMs',
          type: 'submenu',
          children: recentChildren,
        },
        {
          id: 'file-reference-slots',
          label: 'Reference Slots',
          type: 'submenu',
          children: [
            {
              id: 'file-ref-1',
              label: 'Compare Against ROM File...',
              type: 'action',
              onSelect: () => cb.onReferenceSlot?.(1),
            },
            {
              id: 'file-ref-2',
              label: 'Compare Open ROM Tabs...',
              type: 'action',
              disabled: !romLoaded,
              onSelect: () => cb.onReferenceSlot?.(2),
            },
            {
              id: 'file-ref-clear',
              label: 'Clear References',
              type: 'action',
              onSelect: cb.onClearReferences,
            },
          ],
        },
        { id: 'file-sep-1', label: '', type: 'separator' },
        {
          id: 'file-save',
          label: 'Save',
          type: 'action',
          shortcut: 'Ctrl+S',
          disabled: !romLoaded,
          onSelect: cb.onSaveRom,
        },
        {
          id: 'file-save-as',
          label: 'Save As...',
          type: 'action',
          shortcut: 'Ctrl+Shift+S',
          disabled: !romLoaded,
          onSelect: cb.onSaveAsRom,
        },
        {
          id: 'file-export-csv',
          label: 'Export CSV / Deltas...',
          type: 'action',
          disabled: !romLoaded,
          onSelect: cb.onExportCsv,
        },
        {
          id: 'file-export-report',
          label: 'Export Calibration Report...',
          type: 'action',
          disabled: !romLoaded,
          onSelect: cb.onExportReport,
        },
        { id: 'file-sep-2', label: '', type: 'separator' },
        {
          id: 'file-close',
          label: 'Close ROM',
          type: 'action',
          disabled: !romLoaded,
          onSelect: cb.onCloseRom,
        },
      ],
    },

    // 2. EDIT & TABLE MATH MENU
    {
      id: 'edit',
      label: 'Edit & Table Math',
      type: 'submenu',
      children: [
        {
          id: 'edit-undo',
          label: 'Undo',
          type: 'action',
          shortcut: 'Ctrl+Z',
          disabled: !(state.canUndo ?? true),
          onSelect: cb.onUndo,
        },
        {
          id: 'edit-redo',
          label: 'Redo',
          type: 'action',
          shortcut: 'Ctrl+Y',
          disabled: !(state.canRedo ?? false),
          onSelect: cb.onRedo,
        },
        { id: 'edit-sep-1', label: '', type: 'separator' },
        {
          id: 'edit-history',
          label: 'Project History',
          type: 'submenu',
          children: [
            {
              id: 'edit-history-commit',
              label: 'Commit Project...',
              type: 'action',
              shortcut: 'Ctrl+Shift+C',
              onSelect: cb.onCommitProject,
            },
            {
              id: 'edit-history-rollback',
              label: 'Rollback Changes',
              type: 'action',
              shortcut: 'Ctrl+Alt+Z',
              onSelect: cb.onRollbackProject,
            },
            {
              id: 'edit-history-ledger',
              label: 'View Delta Ledger',
              type: 'action',
              onSelect: cb.onViewLedger,
            },
          ],
        },
        {
          id: 'edit-clipboard',
          label: 'Clipboard Special',
          type: 'submenu',
          children: [
            {
              id: 'edit-clip-copy',
              label: 'Copy Selection',
              type: 'action',
              shortcut: 'Ctrl+C',
              onSelect: cb.onCopy,
            },
            {
              id: 'edit-clip-paste',
              label: 'Paste',
              type: 'action',
              shortcut: 'Ctrl+V',
              onSelect: cb.onPaste,
            },
            {
              id: 'edit-clip-paste-add',
              label: 'Paste & Add',
              type: 'action',
              onSelect: () => cb.onPasteSpecial?.('add'),
            },
            {
              id: 'edit-clip-paste-mult',
              label: 'Paste & Multiply',
              type: 'action',
              onSelect: () => cb.onPasteSpecial?.('multiply'),
            },
            {
              id: 'edit-clip-paste-hex',
              label: 'Paste Raw Hex',
              type: 'action',
              onSelect: () => cb.onPasteSpecial?.('hex'),
            },
          ],
        },
        { id: 'edit-sep-2', label: '', type: 'separator' },
        {
          id: 'edit-selection',
          label: 'Selection Tools',
          type: 'submenu',
          children: [
            {
              id: 'edit-sel-all',
              label: 'Select All',
              type: 'action',
              shortcut: 'Ctrl+A',
              onSelect: cb.onSelectAll,
            },
            {
              id: 'edit-sel-invert',
              label: 'Invert Selection',
              type: 'action',
              onSelect: cb.onInvertSelection,
            },
            {
              id: 'edit-sel-clear',
              label: 'Clear Selection',
              type: 'action',
              shortcut: 'Esc',
              onSelect: cb.onClearSelection,
            },
          ],
        },
        {
          id: 'edit-math',
          label: 'Cell Math & Scaling',
          type: 'submenu',
          children: [
            {
              id: 'edit-math-add',
              label: 'Add Constant',
              type: 'action',
              shortcut: '+',
              onSelect: () => cb.onCellMath?.('add'),
            },
            {
              id: 'edit-math-sub',
              label: 'Subtract Constant',
              type: 'action',
              shortcut: '-',
              onSelect: () => cb.onCellMath?.('subtract'),
            },
            {
              id: 'edit-math-scale',
              label: 'Scale Percentage',
              type: 'action',
              shortcut: '%',
              onSelect: () => cb.onCellMath?.('scale'),
            },
            {
              id: 'edit-math-set',
              label: 'Set Fixed Value',
              type: 'action',
              shortcut: '=',
              onSelect: () => cb.onCellMath?.('set'),
            },
          ],
        },
        {
          id: 'edit-smooth',
          label: 'Smooth 3x3',
          type: 'action',
          shortcut: 'S',
          onSelect: cb.onSmooth3x3,
        },
        {
          id: 'edit-interpolate',
          label: 'Interpolate',
          type: 'submenu',
          children: [
            {
              id: 'edit-interp-bilinear',
              label: 'Bilinear 2D',
              type: 'action',
              shortcut: 'I',
              onSelect: () => cb.onInterpolate?.('bilinear'),
            },
            {
              id: 'edit-interp-h',
              label: 'Horizontal',
              type: 'action',
              shortcut: 'H',
              onSelect: () => cb.onInterpolate?.('horizontal'),
            },
            {
              id: 'edit-interp-v',
              label: 'Vertical',
              type: 'action',
              shortcut: 'V',
              onSelect: () => cb.onInterpolate?.('vertical'),
            },
          ],
        },
      ],
    },

    // 3. DEFINITION (XDF) MENU
    {
      id: 'definition',
      label: 'Definition (XDF)',
      type: 'submenu',
      children: [
        {
          id: 'def-load',
          label: 'Load XDF...',
          type: 'action',
          shortcut: 'Ctrl+D',
          onSelect: cb.onLoadXdf,
        },
        {
          id: 'def-unload',
          label: 'Unload Definitions (Keep ROM)',
          type: 'action',
          disabled: state.hasDefinitions === false,
          onSelect: cb.onUnloadXdf,
        },
        {
          id: 'def-verify',
          label: 'Verify Definitions Against ROM',
          type: 'action',
          disabled: !romLoaded,
          onSelect: cb.onVerifyDefinitions,
        },
        {
          id: 'def-port',
          label: 'Auto-Port Definitions...',
          type: 'action',
          disabled: !romLoaded,
          onSelect: cb.onPortDefinitions,
        },
        {
          id: 'def-save-kivi',
          label: 'Save .kivi.json',
          type: 'action',
          onSelect: cb.onSaveKiviJson,
        },
        {
          id: 'def-io',
          label: 'Import / Export Definitions',
          type: 'submenu',
          children: [
            {
              id: 'def-export-xdf',
              label: 'Export as XDF (.xdf)',
              type: 'action',
              onSelect: () => cb.onExportDef?.('xdf'),
            },
            {
              id: 'def-export-json',
              label: 'Export as .kivi.json',
              type: 'action',
              onSelect: () => cb.onExportDef?.('json'),
            },
            {
              id: 'def-export-ini',
              label: 'Export as ECU INI (.ini)',
              type: 'action',
              onSelect: () => cb.onExportDef?.('ini'),
            },
            {
              id: 'def-export-kp',
              label: 'Export as KP Map Pack (.kp)',
              type: 'action',
              onSelect: () => cb.onExportDef?.('kp'),
            },
            {
              id: 'def-import-json',
              label: 'Import .kivi.json',
              type: 'action',
              onSelect: cb.onImportDef,
            },
          ],
        },
        { id: 'def-sep-1', label: '', type: 'separator' },
        {
          id: 'def-new-table',
          label: 'Create New Table 2D/3D',
          type: 'action',
          onSelect: () => cb.onCreateParameter?.('table'),
        },
        {
          id: 'def-new-axis',
          label: 'Create 1D Axis',
          type: 'action',
          onSelect: () => cb.onCreateParameter?.('axis'),
        },
        {
          id: 'def-new-scalar',
          label: 'Create 1x1 Scalar',
          type: 'action',
          onSelect: () => cb.onCreateParameter?.('scalar'),
        },
        {
          id: 'def-new-flag',
          label: 'Create Bitmask Flag',
          type: 'action',
          onSelect: () => cb.onCreateParameter?.('flag'),
        },
        { id: 'def-sep-2', label: '', type: 'separator' },
        {
          id: 'def-header',
          label: 'XDF Header & Properties...',
          type: 'action',
          onSelect: cb.onXdfHeader,
        },
      ],
    },

    // 4. VIEW & WORKSPACE MENU
    {
      id: 'view',
      label: 'View & Workspace',
      type: 'submenu',
      children: [
        {
          id: 'view-layout-presets',
          label: 'Layout Presets',
          type: 'submenu',
          children: [
            {
              id: 'view-layout-2d',
              label: 'Standard 2D',
              type: 'radio',
              checked: currentLayout === 'standard',
              onSelect: () => cb.onLayoutChange?.('standard'),
            },
            {
              id: 'view-layout-split-3d',
              label: 'Split 2D+3D',
              type: 'radio',
              shortcut: 'Ctrl+\\',
              checked: currentLayout === 'split_3d',
              onSelect: () => cb.onLayoutChange?.('split_3d'),
            },
            {
              id: 'view-layout-split-wave',
              label: 'Split 2D+Waveform',
              type: 'radio',
              checked: currentLayout === 'split_waveform',
              onSelect: () => cb.onLayoutChange?.('split_waveform'),
            },
            {
              id: 'view-layout-wave',
              label: 'Full Waveform',
              type: 'radio',
              checked: currentLayout === 'full_waveform',
              onSelect: () => cb.onLayoutChange?.('full_waveform'),
            },
            {
              id: 'view-layout-3d',
              label: 'Full 3D',
              type: 'radio',
              checked: currentLayout === 'full_3d',
              onSelect: () => cb.onLayoutChange?.('full_3d'),
            },
            {
              id: 'view-layout-memory-map',
              label: 'ROM Memory Map',
              type: 'radio',
              checked: currentLayout === 'memory_map',
              onSelect: () => cb.onLayoutChange?.('memory_map'),
            },
          ],
        },
        { id: 'view-sep-1', label: '', type: 'separator' },
        {
          id: 'view-cell-display',
          label: 'Cell Display Mode',
          type: 'submenu',
          children: [
            {
              id: 'view-disp-eng',
              label: 'Engineering Values',
              type: 'radio',
              checked: displayMode === 'eng',
              onSelect: () => cb.onDisplayModeChange?.('eng'),
            },
            {
              id: 'view-disp-hex',
              label: 'Raw Hex',
              type: 'radio',
              checked: displayMode === 'hex',
              onSelect: () => cb.onDisplayModeChange?.('hex'),
            },
            {
              id: 'view-disp-dec',
              label: 'Raw Dec',
              type: 'radio',
              checked: displayMode === 'dec',
              onSelect: () => cb.onDisplayModeChange?.('dec'),
            },
            {
              id: 'view-disp-delta',
              label: 'Delta vs Base',
              type: 'radio',
              checked: displayMode === 'delta',
              onSelect: () => cb.onDisplayModeChange?.('delta'),
            },
            {
              id: 'view-disp-pct-delta',
              label: '% Delta vs Base',
              type: 'radio',
              checked: displayMode === 'pct-delta',
              onSelect: () => cb.onDisplayModeChange?.('pct-delta'),
            },
          ],
        },
        { id: 'view-sep-2', label: '', type: 'separator' },
        {
          id: 'view-palette',
          label: 'Heatmap Color Palette',
          type: 'submenu',
          children: [
            {
              id: 'view-pal-classic',
              label: 'Classic Tuner',
              type: 'radio',
              checked: palette === 'classic',
              onSelect: () => cb.onPaletteChange?.('classic'),
            },
            {
              id: 'view-pal-thermal',
              label: 'Thermal Ramp',
              type: 'radio',
              checked: palette === 'thermal',
              onSelect: () => cb.onPaletteChange?.('thermal'),
            },
            {
              id: 'view-pal-spectrum',
              label: 'Spectrum Gradient',
              type: 'radio',
              checked: palette === 'spectrum',
              onSelect: () => cb.onPaletteChange?.('spectrum'),
            },
            {
              id: 'view-pal-mono',
              label: 'Monochrome',
              type: 'radio',
              checked: palette === 'mono',
              onSelect: () => cb.onPaletteChange?.('mono'),
            },
          ],
        },
        { id: 'view-sep-3', label: '', type: 'separator' },
        {
          id: 'view-split-toggle',
          label: 'Toggle Split Workspace',
          type: 'action',
          onSelect: cb.onToggleSplitView,
        },
        {
          id: 'view-command-palette',
          label: 'Command Palette...',
          type: 'action',
          shortcut: 'Ctrl+K',
          onSelect: cb.onOpenCommandPalette,
        },
        {
          id: 'view-theme-toggle',
          label: state.theme === 'light' ? 'Switch to Carbon Dark Theme' : 'Switch to Lab Light Theme',
          type: 'action',
          onSelect: cb.onToggleTheme,
        },
        {
          id: 'view-reset',
          label: 'Reset Layout',
          type: 'action',
          onSelect: cb.onResetLayout,
        },
      ],
    },

    // 5. REVERSE ENGINEER MENU
    {
      id: 'reverse',
      label: 'Reverse Engineer',
      type: 'submenu',
      children: [
        {
          id: 'rev-extract-waveform',
          label: 'Extract Map from Waveform',
          type: 'action',
          onSelect: cb.onExtractWaveformMap,
        },
        {
          id: 'rev-scanner',
          label: 'Heuristic Map Scanner',
          type: 'submenu',
          children: [
            {
              id: 'rev-scan-run',
              label: 'Run Auto-Scan',
              type: 'action',
              shortcut: 'Ctrl+F',
              onSelect: cb.onRunScanner,
            },
            {
              id: 'rev-scan-sens',
              label: 'Sensitivity',
              type: 'submenu',
              children: [
                {
                  id: 'rev-scan-sens-strict',
                  label: 'Strict',
                  type: 'radio',
                  checked: sensitivity === 'strict',
                  onSelect: () => cb.onScannerSensitivityChange?.('strict'),
                },
                {
                  id: 'rev-scan-sens-balanced',
                  label: 'Balanced',
                  type: 'radio',
                  checked: sensitivity === 'balanced',
                  onSelect: () => cb.onScannerSensitivityChange?.('balanced'),
                },
                {
                  id: 'rev-scan-sens-aggressive',
                  label: 'Aggressive',
                  type: 'radio',
                  checked: sensitivity === 'aggressive',
                  onSelect: () => cb.onScannerSensitivityChange?.('aggressive'),
                },
              ],
            },
            {
              id: 'rev-scan-clear',
              label: 'Clear Scan Results',
              type: 'action',
              onSelect: cb.onClearScanner,
            },
          ],
        },
        {
          id: 'rev-diff',
          label: 'Binary Diff Engine',
          type: 'submenu',
          children: [
            {
              id: 'rev-diff-modal',
              label: 'Open Diff Modal',
              type: 'action',
              shortcut: 'Ctrl+B',
              onSelect: cb.onOpenDiffModal,
            },
            {
              id: 'rev-diff-base',
              label: 'Compare Against Reference ROM...',
              type: 'action',
              onSelect: () => cb.onQuickDiff?.('base'),
            },
            {
              id: 'rev-diff-stage1',
              label: 'Compare Open ROM Tabs (Multi-ROM)...',
              type: 'action',
              disabled: !romLoaded,
              onSelect: () => cb.onQuickDiff?.('stage1'),
            },
            {
              id: 'rev-diff-extract',
              label: 'Extract All Diffs to Maps',
              type: 'action',
              onSelect: cb.onExtractDiffs,
            },
          ],
        },
        { id: 'rev-sep-1', label: '', type: 'separator' },
        {
          id: 'rev-checksum',
          label: 'Checksum & Integrity',
          type: 'submenu',
          children: [
            {
              id: 'rev-cs-verify',
              label: 'Verify Checksum',
              type: 'action',
              onSelect: cb.onVerifyChecksum,
            },
            {
              id: 'rev-cs-fix',
              label: 'Auto-Fix Checksum',
              type: 'action',
              onSelect: cb.onFixChecksum,
            },
          ],
        },
        {
          id: 'rev-workbench',
          label: 'Calibration Workbench',
          type: 'action',
          shortcut: 'Ctrl+Shift+W',
          onSelect: cb.onOpenWorkbench,
        },
      ],
    },

    ...buildEcuAndHelpMenus(ecuDriver, state, cb),
  ];
  return applyPlatformShortcuts(tree, mac);
}
