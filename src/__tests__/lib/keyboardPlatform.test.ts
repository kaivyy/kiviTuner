import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import type { ReactNode } from 'react';
import {
  formatShortcutCombo,
  formatShortcutKeys,
  formatShortcutText,
  getShortcutSearchAliases,
  isMacOS,
  isPrimaryModifierPressed,
  isWindowsOS,
  matchesShortcutKey,
  shouldJoinShortcutWithPlus,
} from '../../lib/keyboardPlatform.ts';
import { buildDefaultMenuTree, collectShortcuts } from '../../components/layout/menuModel.ts';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../testUtils/reactDomHarness.ts';
import type { HeatmapTableProps } from '../../components/editor/HeatmapTable.tsx';
import type { BuildCommandPaletteParams } from '../../lib/workspaceActions.ts';

let ReactMod: typeof import('react');
let HeatmapTable: React.FC<HeatmapTableProps>;
let buildCommandPaletteActions: (
  params: BuildCommandPaletteParams
) => Array<{ id: string; shortcut?: string }>;
let dom: DomEnvironmentHandle | null = null;
const mounts: MountedComponentHandle[] = [];

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  ({ HeatmapTable } = await import('../../components/editor/HeatmapTable.tsx'));
  ({ buildCommandPaletteActions } = await import('../../lib/workspaceActions.ts'));
});

beforeEach(() => {
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
});

afterEach(async () => {
  while (mounts.length > 0) {
    const h = mounts.pop();
    if (h) await h.unmount();
  }
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
});

after(async () => {
  if (dom) {
    await dom.teardown();
    dom = null;
  }
});

test('isMacOS detects macOS platform/userAgent without matching Windows or Linux', () => {
  assert.equal(isMacOS({ platform: 'MacIntel', userAgent: '' }), true);
  assert.equal(isMacOS({ userAgentDataPlatform: 'macOS' }), true);
  assert.equal(
    isMacOS({ platform: '', userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)' }),
    true
  );
  assert.equal(isMacOS({ platform: 'Win32', userAgent: 'Mozilla/5.0 (Windows NT 10.0)' }), false);
  assert.equal(isMacOS({ platform: 'Linux x86_64', userAgent: 'Mozilla/5.0 (X11; Linux)' }), false);
  assert.equal(isMacOS({ platform: '', userAgent: '' }), false);
});

test('isWindowsOS detects Windows without Darwin false-positives or leaking host navigator', () => {
  assert.equal(
    isWindowsOS({ platform: 'Win32', userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)' }),
    true
  );
  assert.equal(
    isWindowsOS({ platform: '', userAgent: 'Mozilla/5.0 (Windows NT 10.0; ARM64)' }),
    true
  );
  assert.equal(isWindowsOS({ platform: 'Win32' }), true);
  assert.equal(isWindowsOS({ platform: 'Win64' }), true);
  assert.equal(isWindowsOS({ userAgentDataPlatform: 'Windows' }), true);

  // Word-boundary guard: "Darwin" must never match Windows.
  assert.equal(isWindowsOS({ platform: 'Darwin', userAgent: 'Darwin Kernel Version 24.0' }), false);
  assert.equal(isWindowsOS({ platform: 'MacIntel' }), false);
  assert.equal(
    isWindowsOS({ platform: 'Linux x86_64', userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' }),
    false
  );
  assert.equal(isWindowsOS({ platform: '', userAgent: '' }), false);

  // Mutual exclusivity if OS strings ever conflict, and isolation from host navigator.
  assert.equal(isWindowsOS({ platform: 'MacIntel', userAgent: 'Windows NT 10.0' }), false);
  assert.equal(isMacOS({ platform: 'Win32' }), false);
});

test('isPrimaryModifierPressed enforces exclusive Cmd on macOS and exclusive Ctrl on Win/Linux', () => {
  assert.equal(isPrimaryModifierPressed({ ctrlKey: false, metaKey: true }, true), true);
  assert.equal(isPrimaryModifierPressed({ ctrlKey: true, metaKey: false }, true), false);
  assert.equal(isPrimaryModifierPressed({ ctrlKey: true, metaKey: true }, true), false);

  assert.equal(isPrimaryModifierPressed({ ctrlKey: true, metaKey: false }, false), true);
  assert.equal(isPrimaryModifierPressed({ ctrlKey: false, metaKey: true }, false), false);
  assert.equal(isPrimaryModifierPressed({ ctrlKey: true, metaKey: true }, false), false);
});

test('matchesShortcutKey handles Option dead-keys, Slash, Backslash, and rejects Dvorak/QWERTZ/AZERTY layout mismatches', () => {
  assert.equal(matchesShortcutKey({ key: 'Ω', code: 'KeyZ' }, 'z', 'KeyZ'), true);
  assert.equal(matchesShortcutKey({ key: 'Dead', code: 'KeyZ' }, 'z', 'KeyZ'), true);
  assert.equal(matchesShortcutKey({ key: 'x', code: 'KeyZ', altKey: true }, 'z', 'KeyZ'), true);
  assert.equal(matchesShortcutKey({ key: 'y', code: 'KeyZ', altKey: false }, 'z', 'KeyZ'), false);
  assert.equal(matchesShortcutKey({ key: ';', code: 'KeyZ', altKey: false }, 'z', 'KeyZ'), false);
  assert.equal(matchesShortcutKey({ key: 'w', code: 'KeyZ', altKey: false }, 'z', 'KeyZ'), false);
  assert.equal(matchesShortcutKey({ key: '/', code: 'Slash' }, '/', 'Slash'), true);
  assert.equal(matchesShortcutKey({ key: '\\', code: 'Backslash' }, '\\', 'Backslash'), true);
  assert.equal(matchesShortcutKey({ key: 'k', code: 'KeyK' }, 'z', 'KeyZ'), false);
});

test('formatShortcutKeys, shouldJoinShortcutWithPlus, formatShortcutCombo, formatShortcutText & search aliases', () => {
  assert.deepEqual(formatShortcutKeys(['Ctrl', 'Shift', 'S'], false), ['Ctrl', 'Shift', 'S']);
  assert.deepEqual(formatShortcutKeys(['Ctrl', 'Shift', 'S'], true), ['⇧', '⌘', 'S']);
  assert.deepEqual(formatShortcutKeys(['Ctrl', 'Alt', 'Z'], true), ['⌥', '⌘', 'Z']);
  assert.deepEqual(formatShortcutKeys(['Ctrl', 'Y'], true, 'nav-redo'), ['⇧', '⌘', 'Z']);
  assert.deepEqual(formatShortcutKeys(['F1'], true, 'nav-shortcuts'), ['⌘', '/']);
  assert.deepEqual(formatShortcutKeys(['Alt', 'Drag'], true), ['⌥', 'Drag']);

  assert.equal(shouldJoinShortcutWithPlus(['⇧', '⌘', 'S'], true), false);
  assert.equal(shouldJoinShortcutWithPlus(['⌥', 'Drag'], true), true);
  assert.equal(shouldJoinShortcutWithPlus(['Ctrl', 'Shift', 'S'], false), true);

  assert.equal(formatShortcutCombo('Ctrl+K', true), '⌘K');
  assert.equal(formatShortcutCombo('Ctrl+Shift+O', true), '⇧⌘O');
  assert.equal(formatShortcutCombo('Ctrl+Y', true), '⇧⌘Z');
  assert.equal(formatShortcutCombo('Ctrl+Alt+Z', true), '⌥⌘Z');
  assert.equal(formatShortcutCombo('Ctrl+\\', true), '⌘\\');
  assert.equal(formatShortcutCombo('F1', true), '⌘/');
  assert.equal(formatShortcutCombo('Alt+Drag', true), '⌥+Drag');
  assert.equal(formatShortcutCombo('Alt+Click', true), '⌥+Click');
  assert.equal(formatShortcutCombo('Ctrl+Scroll', true), '⌘+Scroll');
  assert.equal(formatShortcutCombo('Ctrl+Shift+O', false), 'Ctrl+Shift+O');

  const prose = 'Open Workbench (Ctrl+Shift+W), Diff (Ctrl+B), Help (F1), or Alt+Drag vertex.';
  assert.equal(
    formatShortcutText(prose, true),
    'Open Workbench (⇧⌘W), Diff (⌘B), Help (⌘/), or ⌥+Drag vertex.'
  );
  assert.equal(formatShortcutText(prose, false), prose);

  const aliases = getShortcutSearchAliases(['Ctrl', 'Shift', 'S'], true);
  assert.ok(aliases.includes('cmd'));
  assert.ok(aliases.includes('⌘'));
  assert.ok(aliases.includes('⇧'));
  assert.ok(aliases.includes('ctrl'));

  const compactMacAliases = getShortcutSearchAliases(['⇧⌘Z'], true);
  assert.ok(compactMacAliases.includes('cmd'));
  assert.ok(compactMacAliases.includes('command'));
  assert.ok(compactMacAliases.includes('shift'));
  assert.ok(compactMacAliases.includes('z'));

  const cmdKAliases = getShortcutSearchAliases(['⌘K'], true);
  assert.ok(cmdKAliases.includes('cmd'));
  assert.ok(cmdKAliases.includes('command'));
  assert.ok(cmdKAliases.includes('k'));

  const comboWinAliases = getShortcutSearchAliases(['Ctrl+Shift+S'], false);
  assert.ok(comboWinAliases.includes('ctrl'));
  assert.ok(comboWinAliases.includes('control'));
  assert.ok(comboWinAliases.includes('shift'));
  assert.ok(comboWinAliases.includes('s'));
});

test('buildDefaultMenuTree and buildCommandPaletteActions adapt shortcuts cleanly for macOS vs Windows', () => {
  const macMenuShortcuts = new Map(
    collectShortcuts(buildDefaultMenuTree({}, {}, true)).map((s) => [s.id, s.shortcut])
  );
  assert.equal(macMenuShortcuts.get('file-open'), '⌘O');
  assert.equal(macMenuShortcuts.get('file-save-as'), '⇧⌘S');
  assert.equal(macMenuShortcuts.get('edit-undo'), '⌘Z');
  assert.equal(macMenuShortcuts.get('edit-redo'), '⇧⌘Z');
  assert.equal(macMenuShortcuts.get('edit-history-rollback'), '⌥⌘Z');
  assert.equal(macMenuShortcuts.get('view-command-palette'), '⌘K');
  assert.equal(macMenuShortcuts.get('view-layout-split-3d'), '⌘\\');
  assert.equal(macMenuShortcuts.get('rev-workbench'), '⇧⌘W');
  assert.equal(macMenuShortcuts.get('help-shortcuts'), '⌘/');

  const winMenuShortcuts = new Map(
    collectShortcuts(buildDefaultMenuTree({}, {}, false)).map((s) => [s.id, s.shortcut])
  );
  assert.equal(winMenuShortcuts.get('file-open'), 'Ctrl+O');
  assert.equal(winMenuShortcuts.get('edit-redo'), 'Ctrl+Y');
  assert.equal(winMenuShortcuts.get('help-shortcuts'), 'F1');

  const noop = () => {};
  const paletteBase: BuildCommandPaletteParams = {
    hasRom: true,
    selectedMap: undefined,
    undoStatus: {
      can_undo: true,
      can_redo: true,
      undo_count: 1,
      redo_count: 1,
      last_label: 'Edit',
      revision: 1,
    },
    splitTabId: null,
    mapsCount: 1,
    theme: 'dark',
    onSmartImport: noop,
    onOpenRom: noop,
    onOpenRomTab: noop,
    onSaveRom: noop,
    onCreateMap: noop,
    onRevertToOriginal: noop,
    onUndo: noop,
    onRedo: noop,
    onOpenHex: noop,
    onJumpHexMap: noop,
    onOpenWaveform: noop,
    onToggleSplit: noop,
    onRunScanner: noop,
    onOpenWorkbench: noop,
    onOpenFlash: noop,
    onOpenDiff: noop,
    onFixChecksum: noop,
    onExportDef: noop,
    onToggleTheme: noop,
  };
  const macPalette = new Map(
    buildCommandPaletteActions({ ...paletteBase, mac: true }).map((a) => [a.id, a.shortcut])
  );
  assert.equal(macPalette.get('smart-import'), '⇧⌘O');
  assert.equal(macPalette.get('open-rom'), '⌘O');
  assert.equal(macPalette.get('undo'), '⌘Z');
  assert.equal(macPalette.get('redo'), '⇧⌘Z');
  assert.equal(macPalette.get('workbench'), '⇧⌘W');

  const winPalette = new Map(
    buildCommandPaletteActions({ ...paletteBase, mac: false }).map((a) => [a.id, a.shortcut])
  );
  assert.equal(winPalette.get('smart-import'), 'Ctrl+Shift+O');
  assert.equal(winPalette.get('redo'), 'Ctrl+Y');
});

test('HeatmapTable handleContainerCopy writes TSV synchronously on native DOM copy events', async () => {
  let asyncWriteCalls = 0;
  const origClipboard = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: {
      writeText: async () => {
        asyncWriteCalls += 1;
      },
      readText: async () => '',
    },
  });

  try {
    const el: ReactNode = ReactMod.createElement(HeatmapTable, {
      title: 'Copy Test',
      tableId: 'copy_tbl',
      matrix: [
        [10.5, 20.5],
        [30.5, 40.5],
      ],
      onChangeMatrix: async () => {},
      decimals: 1,
    });
    const mounted = await mountComponent(el);
    mounts.push(mounted);

    const rootDiv = mounted.container.firstElementChild as HTMLElement;
    const copiedPayloads: Array<{ format: string; data: string }> = [];
    const copyEvent = new window.Event('copy', { bubbles: true, cancelable: true });
    Object.defineProperty(copyEvent, 'clipboardData', {
      value: {
        setData: (format: string, data: string) => {
          copiedPayloads.push({ format, data });
        },
      },
    });

    await flushAct(async () => {
      rootDiv.dispatchEvent(copyEvent);
    });

    assert.equal(copyEvent.defaultPrevented, true);
    assert.equal(asyncWriteCalls, 0, 'native copy event should write clipboardData synchronously');
    assert.equal(copiedPayloads.length, 1);
    assert.equal(copiedPayloads[0].format, 'text/plain');
    assert.equal(copiedPayloads[0].data, '10.5');
  } finally {
    if (origClipboard) {
      Object.defineProperty(navigator, 'clipboard', origClipboard);
    } else {
      delete (navigator as unknown as Record<string, unknown>).clipboard;
    }
  }
});
